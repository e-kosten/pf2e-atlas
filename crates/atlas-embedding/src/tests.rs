use crate::*;
use atlas_domain::{SourceByteRange, SourcePassageAddress};
use atlas_embedding_contract::*;
use std::path::PathBuf;
use tokenizers::{Tokenizer, models::wordlevel::WordLevel, pre_tokenizers::whitespace::Whitespace};

pub(crate) fn observed_progress<T>(
    action: impl FnOnce() -> T,
) -> (T, Vec<std::collections::BTreeMap<String, String>>) {
    #[derive(Default)]
    struct Fields(std::collections::BTreeMap<String, String>);
    impl tracing::field::Visit for Fields {
        fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
            self.0.insert(field.name().into(), format!("{value:?}"));
        }
        fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
            self.0.insert(field.name().into(), value.into());
        }
    }
    struct Observer(
        std::sync::Arc<std::sync::Mutex<Vec<std::collections::BTreeMap<String, String>>>>,
    );
    impl tracing::Subscriber for Observer {
        fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
            true
        }
        fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
            tracing::span::Id::from_u64(1)
        }
        fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
        fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
        fn event(&self, event: &tracing::Event<'_>) {
            if event.metadata().target() == "atlas_progress" {
                let mut fields = Fields::default();
                event.record(&mut fields);
                self.0.lock().unwrap().push(fields.0);
            }
        }
        fn enter(&self, _: &tracing::span::Id) {}
        fn exit(&self, _: &tracing::span::Id) {}
    }
    let events = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let result =
        tracing::subscriber::with_default(Observer(std::sync::Arc::clone(&events)), action);
    let events = std::mem::take(&mut *events.lock().unwrap());
    (result, events)
}

pub(crate) fn tokenizer() -> TextEmbeddingTokenizer {
    let vocab = [("[UNK]".to_owned(), 0), ("one".to_owned(), 1)]
        .into_iter()
        .collect();
    let model = WordLevel::builder()
        .vocab(vocab)
        .unk_token("[UNK]".to_owned())
        .build()
        .unwrap();
    let mut tokenizer = Tokenizer::new(model);
    tokenizer.with_pre_tokenizer(Some(Whitespace));
    TextEmbeddingTokenizer::from_tokenizer(
        embedding_model_spec(EmbeddingModelId::BgeBaseEnV15),
        tokenizer,
    )
    .unwrap()
}
pub(crate) fn plain<'a>(text: &'a str, context: &'a str) -> PassageSection<'a> {
    PassageSection::Plain {
        text,
        context,
        selection_version: "test/v1",
        section_ordinal: 4,
        label: Some("Fever"),
    }
}

fn layouts(inputs: &[PreparedEmbeddingInput]) -> Vec<PassageLayout> {
    inputs
        .iter()
        .map(|input| PassageLayout {
            address: input.address.clone(),
            input_sha256: input.input_sha256.clone(),
        })
        .collect()
}

#[test]
fn published_layout_replay_matches_fresh_plain_and_html_preparation() {
    let tokenizer = tokenizer();
    let text = "one 🐉 one\n".repeat(400);
    let long_context = "one ".repeat(100);
    for context in ["", "Root / owner", long_context.as_str()] {
        for section in [
            plain(&text, context),
            PassageSection::Html {
                text: &text,
                context,
                prepared_html_sha256: "html-hash",
                selection_version: "test/v1",
                section_ordinal: 7,
                label: Some("Heading"),
            },
        ] {
            let fresh = prepare_embedding_section(&tokenizer, section).unwrap();
            assert!(fresh.len() > 2);
            assert_eq!(
                reuse_embedding_section(&tokenizer, section, &layouts(&fresh)).unwrap(),
                Some(fresh)
            );
        }
    }
}

#[test]
fn changed_text_context_and_attribution_miss_published_layouts() {
    let tokenizer = tokenizer();
    let text = "one ".repeat(400);
    let original = plain(&text, "Root");
    let previous = layouts(&prepare_embedding_section(&tokenizer, original).unwrap());
    let changed_text = format!("{text}changed");
    let html = |digest| PassageSection::Html {
        text: &text,
        context: "Root",
        prepared_html_sha256: digest,
        selection_version: "test/v1",
        section_ordinal: 4,
        label: Some("Fever"),
    };
    for section in [
        plain(&changed_text, "Root"),
        plain(&text, "Renamed root / pack / localized name"),
        PassageSection::Plain {
            text: &text,
            context: "Root",
            selection_version: "changed/v2",
            section_ordinal: 4,
            label: Some("Fever"),
        },
        PassageSection::Plain {
            text: &text,
            context: "Root",
            selection_version: "test/v1",
            section_ordinal: 5,
            label: Some("Fever"),
        },
        html("changed-html"),
    ] {
        assert!(
            reuse_embedding_section(&tokenizer, section, &previous)
                .unwrap()
                .is_none()
        );
    }
    let published = layouts(&prepare_embedding_section(&tokenizer, html("original-html")).unwrap());
    assert!(!published.is_empty());
    assert!(
        reuse_embedding_section(&tokenizer, html("changed-html"), &published)
            .unwrap()
            .is_none()
    );
}

#[test]
fn incomplete_reordered_or_unfaithful_layouts_never_supply_partial_passages() {
    let tokenizer = tokenizer();
    let text = "one 🐉 ".repeat(400);
    let section = plain(&text, "Root");
    let original = layouts(&prepare_embedding_section(&tokenizer, section).unwrap());
    let mut corruptions = vec![
        vec![],
        original[1..].to_vec(),
        original[..original.len() - 1].to_vec(),
    ];
    let mut duplicate = original.clone();
    duplicate.insert(1, duplicate[0].clone());
    corruptions.push(duplicate);
    let mut reversed = original.clone();
    reversed.reverse();
    corruptions.push(reversed);
    let mut wrong_hash = original.clone();
    wrong_hash[0].input_sha256 = "0".repeat(64);
    corruptions.push(wrong_hash);
    let mut bad_utf8 = original.clone();
    if let SourcePassageAddress::PlainSection { chunk_bytes, .. } = &mut bad_utf8[0].address {
        chunk_bytes.end = text.find('🐉').unwrap() + 1;
    }
    corruptions.push(bad_utf8);
    for invalid in corruptions {
        assert!(
            reuse_embedding_section(&tokenizer, section, &invalid)
                .unwrap()
                .is_none()
        );
    }
}

#[test]
fn replay_rechecks_body_and_overlap_budgets_even_with_matching_hashes() {
    let tokenizer = tokenizer();
    for (words, ranges) in [(400, vec![(0, 400)]), (300, vec![(0, 200), (100, 300)])] {
        let text = "one ".repeat(words);
        let section = plain(&text, "");
        let hash = hash_document_embedding_input(&text);
        let layouts = ranges
            .into_iter()
            .map(|(start, end)| PassageLayout {
                address: section
                    .address(
                        &hash,
                        SourceByteRange {
                            start: start * 4,
                            end: end * 4,
                        },
                    )
                    .unwrap(),
                input_sha256: hash_document_embedding_input(&text[start * 4..end * 4]),
            })
            .collect::<Vec<_>>();
        assert!(
            reuse_embedding_section(&tokenizer, section, &layouts)
                .unwrap()
                .is_none()
        );
    }
}
fn assert_coverage(
    tokenizer: &TextEmbeddingTokenizer,
    text: &str,
    units: &[PreparedEmbeddingInput],
) {
    let mut covered = 0;
    for unit in units {
        let SourcePassageAddress::PlainSection {
            chunk_bytes: range,
            source_text_sha256,
            selection_version,
            section_ordinal,
            label,
        } = &unit.address
        else {
            panic!("expected plain section")
        };
        assert_eq!(source_text_sha256, &hash_document_embedding_input(text));
        assert_eq!(selection_version, "test/v1");
        assert_eq!(*section_ordinal, 4);
        assert_eq!(label.as_deref(), Some("Fever"));
        assert!(range.start <= covered);
        assert!(range.end > covered);
        assert!(text.is_char_boundary(range.start) && text.is_char_boundary(range.end));
        let overlap = &text[range.start..covered];
        assert!(tokenizer.count_tokens(overlap, false).unwrap() <= OVERLAP_TOKEN_BUDGET);
        assert!(unit.body_token_count <= BODY_TOKEN_BUDGET);
        assert!(unit.token_count <= 512);
        let body = &text[range.start..range.end];
        assert!(unit.input.ends_with(body));
        covered = range.end;
    }
    assert_eq!(covered, text.len());
}
#[test]
fn splitting_covers_all_source_bytes_without_rewriting_unicode() {
    let tokenizer = tokenizer();
    for text in [
        "First paragraph.\n\nSecond paragraph.\n".repeat(100),
        "• Résumé ≥ ½; 2d6[fire] + @item.level.\n火 👩‍🚀 e\u{301}\n".repeat(120),
        "Name | Result\nFailure | Damage\nSuccess | No effect\n".repeat(80),
        "one ".repeat(2100) + "完整 tail",
    ] {
        let units = prepare_embedding_section(&tokenizer, plain(&text, "root owner")).unwrap();
        assert!(units.len() > 1);
        assert_coverage(&tokenizer, &text, &units);
        for unit in &units {
            assert_eq!(
                unit.input_sha256,
                hash_document_embedding_input(&unit.input)
            );
        }
    }
}
#[test]
fn context_shortening_is_explicit_and_never_drops_body() {
    let tokenizer = tokenizer();
    let context = "one ".repeat(300);
    let body = "one ".repeat(800);
    let units = prepare_embedding_section(&tokenizer, plain(&body, &context)).unwrap();
    assert!(units.iter().all(|unit| unit.context_shortened));
    assert_coverage(&tokenizer, &body, &units);
    assert!(
        units
            .iter()
            .all(|unit| unit.token_count <= BODY_TOKEN_BUDGET + CONTEXT_TOKEN_BUDGET + 2)
    );
}
#[test]
fn identity_has_no_invented_byte_range_and_never_silently_clips() {
    let tokenizer = tokenizer();
    let units = prepare_embedding_section(
        &tokenizer,
        PassageSection::Identity {
            text: "Ghoul — creature",
        },
    )
    .unwrap();
    assert_eq!(units.len(), 1);
    assert_eq!(units[0].address, SourcePassageAddress::Identity {});
    let too_long = "one ".repeat(IDENTITY_TOKEN_BUDGET + 1);
    assert!(matches!(
        prepare_embedding_section(&tokenizer, PassageSection::Identity { text: &too_long }),
        Err(EmbeddingError::TokenBudgetExceeded {
            max: IDENTITY_TOKEN_BUDGET,
            ..
        })
    ));
}
#[test]
fn empty_content_is_explicitly_skipped_and_direct_inference_rejects_it() {
    let tokenizer = tokenizer();
    assert!(
        prepare_embedding_section(&tokenizer, plain("", ""))
            .unwrap()
            .is_empty()
    );
    assert!(
        prepare_embedding_section(&tokenizer, plain(" \n\t", ""))
            .unwrap()
            .is_empty()
    );
    assert!(matches!(
        tokenizer.validate_document_input(""),
        Err(EmbeddingError::EmptyInput)
    ));
}
#[test]
fn final_document_and_query_budgets_count_official_prefixes_without_clipping() {
    let native = tokenizer().tokenizer().clone();
    for model in [
        EmbeddingModelId::BgeBaseEnV15,
        EmbeddingModelId::EmbeddingGemma300M,
    ] {
        let spec = embedding_model_spec(model);
        let tokenizer = TextEmbeddingTokenizer::from_tokenizer(spec, native.clone()).unwrap();
        let max = spec.max_input_tokens.unwrap();
        let prefix_tokens = tokenizer.count_tokens(spec.document_prefix, false).unwrap();
        let fits = "one ".repeat(max - prefix_tokens);
        assert_eq!(tokenizer.validate_document_input(&fits).unwrap(), max);
        assert!(
            matches!(tokenizer.validate_document_input(&(fits + "one")), Err(EmbeddingError::TokenBudgetExceeded { max: actual_max, .. }) if actual_max == max)
        );
        assert!(matches!(
            tokenizer.validate_query_input(&"one ".repeat(max)),
            Err(EmbeddingError::TokenBudgetExceeded { .. })
        ));
        assert!(matches!(
            tokenizer.validate_query_input(" \n"),
            Err(EmbeddingError::EmptyInput)
        ));
    }
}

pub(crate) fn local_model_config() -> EmbeddingRuntimeConfig {
    if let Some(cache_root) = std::env::var_os("ATLAS_TEST_MODEL_CACHE") {
        let config = EmbeddingRuntimeConfig::new(EmbeddingModelId::BgeBaseEnV15, cache_root);
        assert!(
            config.model_dir().join("onnx/model.onnx").is_file(),
            "ATLAS_TEST_MODEL_CACHE must contain pinned BGE assets at {}",
            config.model_dir().display()
        );
        return config;
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .map(|parent| {
            EmbeddingRuntimeConfig::new(
                EmbeddingModelId::BgeBaseEnV15,
                parent.join(".cache/hf-models"),
            )
        })
        .find(|config| config.model_dir().join("onnx/model.onnx").is_file())
        .expect("these ignored execution tests require the verified local BGE asset cache")
}
fn local_model_dir() -> PathBuf {
    local_model_config().model_dir()
}

#[test]
#[ignore = "requires the pinned local BGE model and native runtime; run explicitly"]
fn actual_bge_tokenizer_covers_unicode_long_fields_and_tail() {
    let tokenizer = TextEmbeddingTokenizer::load_from_model_dir(
        embedding_model_spec(EmbeddingModelId::BgeBaseEnV15),
        local_model_dir(),
    )
    .unwrap();
    for body in [
        "Résumé ≥ ½; 2d6[fire] + @item.level.\n".repeat(100),
        "火".repeat(2000),
        "q".repeat(20000),
        "👩‍🚀 e\u{301} ".repeat(1000),
        "First paragraph.\n\nSecond paragraph.\n".repeat(200),
    ] {
        let units = prepare_embedding_section(
            &tokenizer,
            plain(&body, &"Ghoul — Ghoul Fever — ".repeat(100)),
        )
        .unwrap();
        assert_coverage(&tokenizer, &body, &units);
    }
}

#[test]
#[ignore = "requires the pinned local BGE model and native runtime; run explicitly"]
fn actual_bge_batches_reuse_preserves_attribution_and_utf8() {
    let config = local_model_config();
    let mut model = TextEmbedder::load_from_model_dir(
        embedding_model_spec(EmbeddingModelId::BgeBaseEnV15),
        local_model_dir(),
    )
    .unwrap();
    let empty_batch = PreparedEmbeddingBatch::prepare(model.tokenizer(), vec![]).unwrap();
    let mut runner = NativeInferenceRunner::new(&config, 8).unwrap();
    assert_eq!(
        runner
            .infer(&empty_batch, |_| panic!("empty inference checkpoint"))
            .unwrap(),
        0
    );
    assert!(!runner.is_loaded());
    let texts = [
        "Ghoul Fever — Saving Throw DC 15 Fortitude; disease",
        "Résumé ≥ ½; 2d6[fire] + @item.level.",
        "火星",
        "∞ ≠ ≤ ≥",
    ];
    let batch = model.embed_documents(&texts).unwrap();
    assert_eq!(batch.len(), texts.len());
    for (text, expected) in texts.iter().zip(&batch) {
        let single = model.embed_document(text).unwrap();
        assert_eq!(expected.len(), 768, "{text}");
        assert_eq!(single.len(), 768, "{text}");
        assert!(
            single
                .iter()
                .zip(expected)
                .all(|(left, right)| (left - right).abs() < 2e-5)
        );
    }
    assert!(matches!(
        model.embed_document(&"the creature ".repeat(1000)),
        Err(EmbeddingError::TokenBudgetExceeded { .. })
    ));
    assert!(matches!(
        model.embed_query(""),
        Err(EmbeddingError::EmptyInput)
    ));
    let query = model.embed_query("disease from a ghoul").unwrap();
    validate_embedding_vector(&query, 768).unwrap();
    let mut units = prepare_embedding_section(model.tokenizer(), plain(texts[0], "Ghoul")).unwrap();
    let mut duplicate = units[0].clone();
    if let SourcePassageAddress::PlainSection {
        section_ordinal,
        label,
        ..
    } = &mut duplicate.address
    {
        *section_ordinal = 19;
        *label = Some("A separately attributed occurrence".to_owned());
    }
    assert_ne!(duplicate.address, units[0].address);
    assert_eq!(
        PreparedNativeInput::from(duplicate.clone()).descriptor(),
        PreparedNativeInput::from(units[0].clone()).descriptor()
    );
    units.push(duplicate);
    // Attribution remains with the metadata occurrences. The numerical runner
    // receives the one distinct missing input selected by the ingest owner.
    let batch =
        PreparedEmbeddingBatch::prepare(model.tokenizer(), vec![units[0].clone().into()]).unwrap();
    let mut checkpoints = 0;
    for _ in 0..2 {
        assert_eq!(
            runner
                .infer(&batch, |values| {
                    assert_eq!(values.len(), 1);
                    assert_eq!(values[0].0.descriptor(), batch.inputs()[0].descriptor());
                    validate_embedding_vector(values[0].1, 768)?;
                    checkpoints += 1;
                    Ok(())
                })
                .unwrap(),
            1
        );
    }
    assert!(runner.is_loaded());
    assert_eq!(runner.inferred_inputs(), 2);
    assert_eq!(checkpoints, 2);
    units[0].input.push_str("changed");
    assert!(matches!(
        PreparedEmbeddingBatch::prepare(
            model.tokenizer(),
            units.into_iter().map(Into::into).collect()
        ),
        Err(EmbeddingError::PreparedInputMismatch)
    ));
}

#[test]
fn lazy_runner_needs_no_assets_until_actual_missing_inference() {
    let tokenizer = tokenizer();
    let input = prepare_embedding_section(&tokenizer, plain("one one", "one"))
        .unwrap()
        .remove(0);
    let empty = PreparedEmbeddingBatch::prepare(&tokenizer, vec![]).unwrap();
    let batch = PreparedEmbeddingBatch::prepare(&tokenizer, vec![input.clone().into()]).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let config = EmbeddingRuntimeConfig::new(EmbeddingModelId::BgeBaseEnV15, directory.path());
    let mut runner = NativeInferenceRunner::new(&config, 16).unwrap();
    assert_eq!(
        runner
            .infer(&empty, |_| panic!("empty checkpoint"))
            .unwrap(),
        0
    );
    assert!(!runner.is_loaded());
    assert_eq!(runner.inferred_inputs(), 0);
    let wrong = EmbeddingRuntimeConfig::new(EmbeddingModelId::EmbeddingGemma300M, directory.path());
    let mut wrong_runner = NativeInferenceRunner::new(&wrong, 16).unwrap();
    assert!(matches!(
        wrong_runner.infer(&batch, |_| Ok(())),
        Err(EmbeddingError::PreparedInputMismatch)
    ));
    assert!(!wrong_runner.is_loaded());
    assert!(
        matches!(
            runner.infer(&batch, |_| Ok(())),
            Err(EmbeddingError::ModelLoadFailed { .. })
        ),
        "missing input must load verified assets"
    );
    assert_eq!(runner.inferred_inputs(), 0);
    assert!(!runner.is_loaded());
    assert!(NativeInferenceRunner::new(&config, 0).is_err());
    assert!(matches!(
        PreparedEmbeddingBatch::prepare(
            &tokenizer,
            vec![input.into(); NATIVE_INFERENCE_BATCH_LIMIT + 1]
        ),
        Err(EmbeddingError::PreparedInputMismatch)
    ));
}
