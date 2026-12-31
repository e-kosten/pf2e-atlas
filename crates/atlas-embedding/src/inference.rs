use crate::{PreparedEmbeddingBatch, TextEmbeddingTokenizer};
use atlas_embedding_contract::{
    EmbeddingError, EmbeddingModelId, EmbeddingModelSpec, EmbeddingRuntimeConfig,
    NATIVE_INFERENCE_BATCH_LIMIT, PoolingStrategy, embedding_model_for_model_id,
    embedding_model_spec, profile_for_model, validate_embedding_vector,
};
use fastembed::{
    InitOptionsUserDefined, OutputKey, Pooling, TextEmbedding, TokenizerFiles,
    UserDefinedEmbeddingModel,
};
use std::path::Path;

pub struct TextEmbedder {
    spec: EmbeddingModelSpec,
    tokenizer: TextEmbeddingTokenizer,
    library: TextEmbedding,
}
impl TextEmbedder {
    pub fn load(config: &EmbeddingRuntimeConfig) -> Result<Self, EmbeddingError> {
        Self::load_from_model_dir(config.model_spec(), config.model_dir())
    }
    pub fn load_from_model_dir(
        spec: EmbeddingModelSpec,
        directory: impl AsRef<Path>,
    ) -> Result<Self, EmbeddingError> {
        let directory = directory.as_ref();
        let onnx_file = spec.read_verified_asset(directory, "onnx/model.onnx")?;
        let tokenizer_file = spec.read_verified_asset(directory, "tokenizer.json")?;
        let config_file = spec.read_verified_asset(directory, "config.json")?;
        let tokenizer_config_file = spec.read_verified_asset(directory, "tokenizer_config.json")?;
        let special_tokens_map_file =
            spec.read_verified_asset(directory, "special_tokens_map.json")?;
        let native_tokenizer = tokenizers::Tokenizer::from_bytes(&tokenizer_file)
            .map_err(|e| load_error(directory, e))?;
        let mut model = UserDefinedEmbeddingModel::new(
            onnx_file,
            TokenizerFiles {
                tokenizer_file,
                config_file,
                special_tokens_map_file,
                tokenizer_config_file,
            },
        )
        .with_pooling(match spec.pooling {
            PoolingStrategy::Cls => Pooling::Cls,
            // FastEmbed preserves a rank-2 export directly; it does not pool
            // the projected sentence output over a token axis.
            PoolingStrategy::ExportedSentenceEmbedding => Pooling::Mean,
        });
        model.output_key = Some(OutputKey::ByName(spec.output_name));
        for &(path, _) in spec.required_assets {
            if let Some(file_name) = path
                .strip_prefix("onnx/")
                .filter(|name| *name != "model.onnx")
            {
                model = model.with_external_initializer(
                    file_name.into(),
                    spec.read_verified_asset(directory, path)?,
                );
            }
        }
        let mut options = InitOptionsUserDefined::new()
            .with_max_length(
                spec.max_input_tokens
                    .ok_or(EmbeddingError::UnsupportedModelContract)?,
            )
            .with_intra_threads(4);
        // Explicit CPU keeps peak memory lower on macOS. It also improves
        // BGE Base indexing throughput and query latency in measured workloads.
        if cfg!(target_os = "macos")
            && (spec == embedding_model_spec(EmbeddingModelId::EmbeddingGemma300M)
                || spec == embedding_model_spec(EmbeddingModelId::BgeBaseEnV15))
        {
            options = options.with_auto_device(fastembed::AutoDevicePolicy::PreferCPU);
        }
        let library = TextEmbedding::try_new_from_user_defined(model, options)
            .map_err(|e| load_error(directory, e))?;
        let tokenizer = TextEmbeddingTokenizer::from_tokenizer(spec, native_tokenizer)?;
        Ok(Self {
            spec,
            tokenizer,
            library,
        })
    }
    pub fn spec(&self) -> EmbeddingModelSpec {
        self.spec
    }
    pub fn tokenizer(&self) -> &TextEmbeddingTokenizer {
        &self.tokenizer
    }
    pub fn embed_query(&mut self, text: &str) -> Result<Vec<f32>, EmbeddingError> {
        let mut vectors = self.embed_queries(&[text])?;
        vectors
            .pop()
            .ok_or(EmbeddingError::UnexpectedEmbeddingOutputCount {
                expected: 1,
                actual: 0,
            })
    }
    /// Embed raw queries. The pinned query prefix is applied exactly once here.
    pub fn embed_queries(&mut self, texts: &[&str]) -> Result<Vec<Vec<f32>>, EmbeddingError> {
        for text in texts {
            self.tokenizer.validate_query_input(text)?;
        }
        let inputs = texts
            .iter()
            .map(|text| self.spec.query_input(text))
            .collect::<Vec<_>>();
        let inputs = inputs.iter().map(String::as_str).collect::<Vec<_>>();
        self.infer(&inputs, 16)
    }
    pub fn embed_document(&mut self, text: &str) -> Result<Vec<f32>, EmbeddingError> {
        let mut vectors = self.embed_documents(&[text])?;
        vectors
            .pop()
            .ok_or(EmbeddingError::UnexpectedEmbeddingOutputCount {
                expected: 1,
                actual: 0,
            })
    }
    /// Embed raw selected documents. Callers must not supply an official prefix.
    pub fn embed_documents(&mut self, texts: &[&str]) -> Result<Vec<Vec<f32>>, EmbeddingError> {
        for text in texts {
            self.tokenizer.validate_document_input(text)?;
        }
        let vectors = self.infer_prepared_documents(texts)?;
        check_outputs(&vectors, texts.len(), self.spec.dimensions)?;
        Ok(vectors)
    }
    fn infer_prepared_documents(
        &mut self,
        texts: &[&str],
    ) -> Result<Vec<Vec<f32>>, EmbeddingError> {
        let inputs = texts
            .iter()
            .map(|text| self.spec.document_input(text))
            .collect::<Vec<_>>();
        let inputs = inputs.iter().map(String::as_str).collect::<Vec<_>>();
        self.infer_backend(&inputs, 16)
    }
    fn infer(
        &mut self,
        texts: &[&str],
        batch_size: usize,
    ) -> Result<Vec<Vec<f32>>, EmbeddingError> {
        let vectors = self.infer_backend(texts, batch_size)?;
        check_outputs(&vectors, texts.len(), self.spec.dimensions)?;
        Ok(vectors)
    }
    fn infer_backend(
        &mut self,
        texts: &[&str],
        batch_size: usize,
    ) -> Result<Vec<Vec<f32>>, EmbeddingError> {
        if texts.is_empty() {
            return Ok(Vec::new());
        }
        // FastEmbed 8 uses its immutable tokenizer's defaults inside embed().
        // Check the complete input against both limits before any batch runs,
        // including prepared documents that bypass the raw-text entry points.
        let tokenizer = &self.library.tokenizer;
        let budget = self.tokenizer.max_input_tokens();
        let max = tokenizer
            .get_truncation()
            .map_or(budget, |t| budget.min(t.max_length));
        let options = inference_tokenizers::EncodeOptions::default().without_truncation();
        for text in texts {
            let native = self
                .tokenizer
                .tokenizer()
                .encode(*text, true)
                .map_err(|e| EmbeddingError::TokenizationFailed(e.to_string()))?;
            if native.len() > max {
                return Err(EmbeddingError::TokenBudgetExceeded {
                    actual: native.len(),
                    max,
                });
            }
            let encodings = tokenizer
                .encode(*text, &options)
                .wait()
                .map_err(|e| EmbeddingError::TokenizationFailed(e.to_string()))?;
            let [configured] = encodings.as_slice() else {
                return Err(EmbeddingError::TokenizationFailed(format!(
                    "expected one inference encoding, got {}",
                    encodings.len()
                )));
            };
            if !same_model_input(&native, configured) {
                return Err(EmbeddingError::TokenizationFailed(
                    "native and inference tokenizer inputs differ".into(),
                ));
            }
        }
        let vectors = self
            .library
            .embed(texts, Some(batch_size))
            .map_err(|e| EmbeddingError::ModelRunFailed(e.to_string()))?;
        Ok(vectors)
    }
}

fn same_model_input(
    native: &tokenizers::Encoding,
    configured: &inference_tokenizers::Encoding,
) -> bool {
    // FastEmbed materializes absent masks as ones and absent type IDs as zeros.
    fn matches(native: &[u32], configured: Option<&[u8]>, default: u32) -> bool {
        match configured {
            Some(values) => native
                .iter()
                .copied()
                .eq(values.iter().copied().map(u32::from)),
            None => native.iter().all(|&value| value == default),
        }
    }
    native.get_ids() == configured.ids()
        && matches(native.get_attention_mask(), configured.attention_mask(), 1)
        && matches(native.get_type_ids(), configured.type_ids(), 0)
}

fn check_outputs(
    vectors: &[Vec<f32>],
    expected: usize,
    dimensions: usize,
) -> Result<(), EmbeddingError> {
    if vectors.len() != expected {
        return Err(EmbeddingError::UnexpectedEmbeddingOutputCount {
            expected,
            actual: vectors.len(),
        });
    }
    for vector in vectors {
        validate_embedding_vector(vector, dimensions)?;
    }
    Ok(())
}

fn load_error(directory: &Path, error: impl std::fmt::Display) -> EmbeddingError {
    EmbeddingError::ModelLoadFailed {
        path: directory.display().to_string(),
        message: error.to_string(),
    }
}

struct NativeInferenceState<M> {
    config: EmbeddingRuntimeConfig,
    batch_size: usize,
    model: Option<M>,
    inferred_inputs: usize,
    peak_vectors: usize,
}
impl<M> NativeInferenceState<M> {
    fn infer(
        &mut self,
        batch: &PreparedEmbeddingBatch,
        load: impl FnOnce(&EmbeddingRuntimeConfig) -> Result<M, EmbeddingError>,
        mut infer: impl FnMut(&mut M, &[&str]) -> Result<Vec<Vec<f32>>, EmbeddingError>,
        mut checkpoint: impl FnMut(
            &[(&crate::PreparedNativeInput, &[f32])],
        ) -> Result<(), EmbeddingError>,
    ) -> Result<usize, EmbeddingError> {
        if batch.spec() != self.config.model_spec()
            || batch.inputs().len() > NATIVE_INFERENCE_BATCH_LIMIT
        {
            return Err(EmbeddingError::PreparedInputMismatch);
        }
        if batch.inputs().is_empty() {
            return Ok(0);
        }
        if self.model.is_none() {
            self.model = Some(load(&self.config)?);
        }
        generation_progress(batch.spec(), self.inferred_inputs);
        let mut completed = 0;
        for inputs in batch.inputs().chunks(self.batch_size) {
            let texts = inputs
                .iter()
                .map(|input| input.input.as_str())
                .collect::<Vec<_>>();
            let vectors = infer(
                self.model
                    .as_mut()
                    .ok_or(EmbeddingError::PreparedInputMismatch)?,
                &texts,
            )?;
            check_outputs(&vectors, inputs.len(), batch.spec().dimensions)?;
            self.peak_vectors = self.peak_vectors.max(vectors.len());
            let values = inputs
                .iter()
                .zip(&vectors)
                .map(|(input, vector)| (input, vector.as_slice()))
                .collect::<Vec<_>>();
            checkpoint(&values)?;
            completed += inputs.len();
            self.inferred_inputs += inputs.len();
            generation_progress(batch.spec(), self.inferred_inputs);
        }
        Ok(completed)
    }
}
fn generation_progress(spec: EmbeddingModelSpec, durable_inputs: usize) {
    let profile = embedding_model_for_model_id(spec.model_id).map(profile_for_model);
    let label = profile.map_or(spec.model_id, |profile| profile.label);
    let id = profile.map_or(spec.model_id, |profile| profile.id);
    // Distinct future work is unknown while streaming selection. No total is
    // supplied: the existing CLI renders an indeterminate stage, without ETA.
    tracing::info!(target:"atlas_progress",phase=%format!("{id}:inference"),
        current=durable_inputs as u64,unit="unique passages",profile=id,
        "Generating {label} embeddings");
}
/// One model owner per profile. Construction and empty batches never load weights.
/// Outputs live only until the synchronous durable checkpoint returns.
pub struct NativeInferenceRunner {
    state: NativeInferenceState<TextEmbedder>,
}
impl NativeInferenceRunner {
    pub fn new(config: &EmbeddingRuntimeConfig, batch_size: usize) -> Result<Self, EmbeddingError> {
        if batch_size == 0 {
            return Err(EmbeddingError::ModelRunFailed(
                "batch size must be positive".into(),
            ));
        }
        Ok(Self {
            state: NativeInferenceState {
                config: config.clone(),
                batch_size: batch_size.min(NATIVE_INFERENCE_BATCH_LIMIT),
                model: None,
                inferred_inputs: 0,
                peak_vectors: 0,
            },
        })
    }
    pub fn inferred_inputs(&self) -> usize {
        self.state.inferred_inputs
    }
    pub fn peak_output_vectors(&self) -> usize {
        self.state.peak_vectors
    }
    pub fn is_loaded(&self) -> bool {
        self.state.model.is_some()
    }
    pub fn infer(
        &mut self,
        batch: &PreparedEmbeddingBatch,
        checkpoint: impl FnMut(&[(&crate::PreparedNativeInput, &[f32])]) -> Result<(), EmbeddingError>,
    ) -> Result<usize, EmbeddingError> {
        self.state.infer(batch, |config| {
            let profile = profile_for_model(config.model);
            tracing::info!(target:"atlas_progress",phase="load_embeddings",model=config.model_spec().model_id,
                "Loading {} model", profile.label);
            TextEmbedder::load(config)
        }, TextEmbedder::infer_prepared_documents, checkpoint)
    }
}

#[cfg(test)]
mod bounded_runner_tests {
    use super::*;
    #[test]
    fn lazy_batches_load_once_and_count_only_durable_checkpoints() {
        let (_, events) = crate::tests::observed_progress(|| {
            let tokenizer = crate::tests::tokenizer();
            let input =
                crate::prepare_embedding_section(&tokenizer, crate::tests::plain("one", "one"))
                    .unwrap()
                    .remove(0);
            let batch = PreparedEmbeddingBatch::prepare(&tokenizer, vec![input.into(); 5]).unwrap();
            let config = EmbeddingRuntimeConfig::new(EmbeddingModelId::BgeBaseEnV15, "/unused");
            let mut state = NativeInferenceState {
                config,
                batch_size: 2,
                model: None,
                inferred_inputs: 0,
                peak_vectors: 0,
            };
            let loads = std::cell::Cell::new(0);
            let calls = std::cell::RefCell::new(Vec::new());
            let load = |_: &EmbeddingRuntimeConfig| {
                loads.set(loads.get() + 1);
                Ok(())
            };
            let infer = |_: &mut (), texts: &[&str]| {
                calls.borrow_mut().push(texts.len());
                Ok(texts
                    .iter()
                    .map(|_| {
                        let mut v = vec![0.; 768];
                        v[0] = 1.;
                        v
                    })
                    .collect())
            };
            let mut checkpoints = 0;
            assert!(
                state
                    .infer(&batch, load, infer, |values| {
                        checkpoints += 1;
                        assert!(values.len() <= 2);
                        if checkpoints == 2 {
                            return Err(EmbeddingError::ModelRunFailed(
                                "durable checkpoint failed".into(),
                            ));
                        }
                        Ok(())
                    })
                    .is_err()
            );
            assert_eq!(state.inferred_inputs, 2);
            assert_eq!(loads.get(), 1);
            assert_eq!(state.infer(&batch, load, infer, |_| Ok(())).unwrap(), 5);
            assert_eq!(loads.get(), 1);
            assert_eq!(state.inferred_inputs, 7);
            assert_eq!(state.peak_vectors, 2);
            assert_eq!(*calls.borrow(), [2, 2, 2, 2, 1]);
        });
        let progress = events
            .iter()
            .filter(|event| {
                event
                    .get("phase")
                    .is_some_and(|phase| phase == "bge-base:inference")
            })
            .collect::<Vec<_>>();
        let counts = progress
            .iter()
            .map(|event| event["current"].parse::<usize>().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(counts, [0, 2, 2, 4, 6, 7]);
        assert!(progress.iter().all(|event| !event.contains_key("total")
            && event["unit"] == "unique passages"
            && event["message"] == "Generating BGE Base embeddings"));
    }
}

#[cfg(test)]
mod compatibility_tests {
    use super::*;

    #[test]
    fn inference_encoding_matches_all_native_fields_including_implicit_defaults() {
        let mut native = crate::tests::tokenizer()
            .tokenizer()
            .encode("one two", true)
            .unwrap();
        let agrees = |ids: &[u32], types, mask| {
            let encoding = inference_tokenizers::Encoding::new(
                ids.iter().copied().map(Into::into).collect(),
                types,
                mask,
            );
            same_model_input(&native, &encoding)
        };
        assert!(agrees(&[1, 0], None, None));
        assert!(agrees(&[1, 0], Some(vec![0, 0]), Some(vec![1, 1])));
        assert!(!agrees(&[0, 1], None, None));
        assert!(!agrees(&[1], None, None));
        assert!(!agrees(&[1, 0], Some(vec![0, 1]), None));
        assert!(!agrees(&[1, 0], None, Some(vec![1, 0])));
        assert!(!agrees(&[1, 0], None, Some(vec![1])));

        // Omitted fields still have to match the native values.
        native.set_type_ids(vec![0, 1]);
        let implicit = inference_tokenizers::Encoding::new(vec![1.into(), 0.into()], None, None);
        assert!(!same_model_input(&native, &implicit));
        native.set_type_ids(vec![0, 0]);
        native.pad(3, 0, 0, "[PAD]", tokenizers::PaddingDirection::Right);
        let padded =
            inference_tokenizers::Encoding::new(vec![1.into(), 0.into(), 0.into()], None, None);
        assert!(!same_model_input(&native, &padded));
    }

    #[test]
    #[ignore = "requires verified tokenizer assets for both profiles"]
    fn pinned_query_and_document_token_ids_match_the_compatibility_baseline() {
        let cache = std::env::var_os("ATLAS_TEST_MODEL_CACHE").expect("set ATLAS_TEST_MODEL_CACHE");
        let expected: std::collections::BTreeMap<String, Vec<Vec<u32>>> =
            serde_json::from_str(include_str!("fixtures/embedding-token-ids.json")).unwrap();
        let text = [
            "A frightened creature takes a –1 status penalty.",
            "What heals 2d8 HP? Café, cafe\u{301}, and 𐐀.",
            "First line\n\nSecond line with AC +2.",
        ];
        for (key, model) in [
            ("bge", EmbeddingModelId::BgeBaseEnV15),
            ("gemma", EmbeddingModelId::EmbeddingGemma300M),
        ] {
            let tokenizer =
                TextEmbeddingTokenizer::load(&EmbeddingRuntimeConfig::new(model, &cache)).unwrap();
            let spec = tokenizer.spec();
            let ids: Vec<_> = text
                .iter()
                .flat_map(|raw| [spec.document_input(raw), spec.query_input(raw)])
                .map(|input| {
                    tokenizer
                        .tokenizer()
                        .encode(input.as_str(), true)
                        .unwrap()
                        .get_ids()
                        .to_vec()
                })
                .collect();
            assert_eq!(ids, expected[key], "{key}");
        }
    }

    #[test]
    #[ignore = "requires verified model assets for both profiles"]
    fn mixed_length_unicode_batches_match_single_input_inference() {
        let cache = std::env::var_os("ATLAS_TEST_MODEL_CACHE").expect("set ATLAS_TEST_MODEL_CACHE");
        for model in [
            EmbeddingModelId::BgeBaseEnV15,
            EmbeddingModelId::EmbeddingGemma300M,
        ] {
            let mut embedder =
                TextEmbedder::load(&EmbeddingRuntimeConfig::new(model, &cache)).unwrap();
            let limit = embedder.spec().max_input_tokens.unwrap();
            // Find the longest repeated Unicode input that fits both prefixes.
            // Binary search avoids depending on either tokenizer's word length.
            let fits = |text: &str| {
                let counts = [
                    embedder.tokenizer().validate_document_input(text),
                    embedder.tokenizer().validate_query_input(text),
                ];
                for count in &counts {
                    if let Err(error) = count {
                        assert!(
                            matches!(error, EmbeddingError::TokenBudgetExceeded { .. }),
                            "{error}"
                        );
                        return None;
                    }
                }
                Some(counts.map(Result::unwrap))
            };
            let phrase = "Café 火星 ≥ ½ ";
            let (mut low, mut high) = (1, limit);
            assert!(fits(&phrase.repeat(high)).is_none());
            while low + 1 < high {
                let middle = (low + high) / 2;
                if fits(&phrase.repeat(middle)).is_some() {
                    low = middle;
                } else {
                    high = middle;
                }
            }
            let near_limit = phrase.repeat(low);
            let counts = fits(&near_limit).unwrap();
            assert!(counts.into_iter().max().unwrap() >= limit - 16);
            // The indexing path accepts already-prepared documents. It must
            // reject the entire batch even when only a later input overflows.
            let oversized = phrase.repeat(limit);
            for result in [
                embedder.embed_queries(&[&oversized]),
                embedder.embed_documents(&[&oversized]),
                embedder.infer_prepared_documents(&["Undead", &oversized]),
            ] {
                assert!(
                    matches!(result, Err(EmbeddingError::TokenBudgetExceeded { actual, max })
                    if max == limit && actual > limit)
                );
            }
            let texts = [
                "Undead",
                "Résumé @item.level: 2d8 HP\n\n𐐀 cafe\u{301}.",
                near_limit.as_str(),
            ];
            for queries in [false, true] {
                let batch = if queries {
                    embedder.embed_queries(&texts)
                } else {
                    embedder.embed_documents(&texts)
                }
                .unwrap();
                assert_eq!(batch.len(), texts.len(), "{model:?} query={queries}");
                for (text, batched) in texts.iter().zip(batch) {
                    let single = if queries {
                        embedder.embed_query(text)
                    } else {
                        embedder.embed_document(text)
                    }
                    .unwrap();
                    assert_eq!(single.len(), 768);
                    assert_eq!(single.len(), batched.len());
                    for (left, right) in single.iter().zip(batched) {
                        assert!(
                            (left - right).abs() <= 0.00002,
                            "{model:?} query={queries}: batch padding changed an embedding component"
                        );
                    }
                }
            }
        }
    }
}
