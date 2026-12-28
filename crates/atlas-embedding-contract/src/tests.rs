use crate::*;
use atlas_domain::SourceByteRange;

#[test]
fn vector_validation_rejects_bad_shapes_nonfinite_and_unnormalized_data() {
    assert!(validate_embedding_vector(&[1.0, 0.0], 2).is_ok());
    assert!(validate_embedding_vector(&[1.000025, 0.0], 2).is_ok());
    for (name, vector) in [
        ("zero", &[0.0, 0.0][..]),
        ("nan", &[f32::NAN, 0.0][..]),
        ("infinity", &[f32::INFINITY, 0.0][..]),
        ("wrong dimensions", &[1.0][..]),
        ("nonunit", &[2.0, 0.0][..]),
        ("squared-norm tolerance", &[1.000075, 0.0][..]),
    ] {
        assert!(validate_embedding_vector(vector, 2).is_err(), "{name}");
    }
}
#[test]
fn cache_requires_all_immutable_assets_and_only_verified_models() {
    let config = EmbeddingRuntimeConfig::new(EmbeddingModelId::BgeBaseEnV15, "/not/a/cache");
    let files = required_embedding_model_cache_files(&config);
    assert_eq!(files.len(), 5);
    assert!(files.iter().all(|file| file.source_revision
        == embedding_model_spec(EmbeddingModelId::BgeBaseEnV15).model_revision
        && file.sha256.len() == 64));
    assert_eq!(ALL_EMBEDDING_MODELS.len(), 2);
    assert!("minilm-l12-v2".parse::<EmbeddingModelId>().is_err());
    assert_eq!(
        embedding_model_spec(EmbeddingModelId::BgeBaseEnV15).pooling,
        PoolingStrategy::Cls
    );
    assert_eq!(SourceByteRange { start: 0, end: 0 }.extract(""), Ok(""));
}

#[test]
fn modified_cached_asset_is_rejected_before_model_initialization() {
    let root = tempfile::tempdir().unwrap();
    let config = EmbeddingRuntimeConfig::new(EmbeddingModelId::BgeBaseEnV15, root.path());
    let model_dir = config.model_dir();
    std::fs::create_dir_all(&model_dir).unwrap();
    std::fs::write(model_dir.join("tokenizer.json"), b"modified model metadata").unwrap();
    assert!(matches!(
        config
            .model_spec()
            .read_verified_asset(&model_dir, "tokenizer.json"),
        Err(EmbeddingError::AssetChecksumMismatch { .. })
    ));
    assert!(matches!(
        config
            .model_spec()
            .read_verified_asset(&model_dir, "unknown.json"),
        Err(EmbeddingError::UnsupportedModelContract)
    ));
    assert!(matches!(
        validate_embedding_model_cache(&config),
        Err(EmbeddingError::AssetChecksumMismatch { .. })
    ));
}

#[test]
fn pinned_profiles_preserve_research_identity_prefixes_and_projection() {
    let base = embedding_model_spec(EmbeddingModelId::BgeBaseEnV15);
    let gemma = embedding_model_spec(EmbeddingModelId::EmbeddingGemma300M);
    assert_eq!(base.dimensions, 768);
    assert_eq!(gemma.dimensions, 768);
    assert_eq!(
        base.model_revision,
        "a5beb1e3e68b9ab74eb54cfd186867f64f240e1a"
    );
    assert_eq!(
        gemma.model_revision,
        "5090578d9565bb06545b4552f76e6bc2c93e4a66"
    );
    assert_eq!(base.pooling, PoolingStrategy::Cls);
    assert_eq!(gemma.pooling, PoolingStrategy::ExportedSentenceEmbedding);
    assert_eq!(gemma.output_name, "sentence_embedding");
    let text = "  Résumé\n火 👩‍🚀\n";
    assert_eq!(base.document_input(text), text);
    assert_eq!(
        gemma.document_input(text),
        format!("title: none | text: {text}")
    );
    assert_eq!(
        gemma.query_input(text),
        format!("task: search result | query: {text}")
    );
    for model in ALL_EMBEDDING_MODELS {
        let spec = embedding_model_spec(*model);
        assert_eq!(model.as_str().parse::<EmbeddingModelId>().unwrap(), *model);
        assert_eq!(embedding_model_for_model_id(spec.model_id), Some(*model));
    }
}

#[test]
fn reuse_identity_binds_model_execution_and_all_assets_independently_of_raw_hash() {
    let text = "Ghoul Fever\nSaving Throw DC 15 Fortitude";
    let base = embedding_model_spec(EmbeddingModelId::BgeBaseEnV15);
    let gemma = embedding_model_spec(EmbeddingModelId::EmbeddingGemma300M);
    let expected = base.document_reuse_key(text);
    assert_ne!(expected, gemma.document_reuse_key(text));
    assert_ne!(expected, base.document_reuse_key(&format!("{text}\n")));
    for spec in [
        EmbeddingModelSpec {
            document_prefix: "prefix: ",
            ..base
        },
        EmbeddingModelSpec {
            query_prefix: "query: ",
            ..base
        },
        EmbeddingModelSpec {
            output_name: "other",
            ..base
        },
        EmbeddingModelSpec {
            max_input_tokens: Some(511),
            ..base
        },
        EmbeddingModelSpec {
            required_assets: &[("external", "changed")],
            ..base
        },
    ] {
        assert_ne!(expected, spec.document_reuse_key(text));
        assert!(matches!(
            spec.read_verified_asset(std::path::Path::new("unused"), "tokenizer.json"),
            Err(EmbeddingError::UnsupportedModelContract)
        ));
    }
    assert_eq!(
        hash_document_embedding_input(text),
        hash_document_embedding_input(&base.document_input(text))
    );
    assert_ne!(
        hash_document_embedding_input(text),
        hash_document_embedding_input(&gemma.document_input(text))
    );
}

#[test]
fn gemma_cache_requires_external_weights_and_verified_special_tokens() {
    let config = EmbeddingRuntimeConfig::new(EmbeddingModelId::EmbeddingGemma300M, "/not/a/cache");
    let files = required_embedding_model_cache_files(&config);
    assert_eq!(files.len(), 6);
    assert!(
        files
            .iter()
            .any(|file| file.source_path == "onnx/model.onnx_data"
                && file.sha256
                    == "ef835ae565d8695236652475903078e8ed794c7c35faf1164d78ec3238e8a88d")
    );
    assert!(
        files
            .iter()
            .any(|file| file.source_path == "special_tokens_map.json"
                && file.sha256
                    == "2f7b0adf4fb469770bb1490e3e35df87b1dc578246c5e7e6fc76ecf33213a397")
    );
    for file in &files {
        assert_eq!(file.source_repo, config.model_spec().model_id);
        assert_eq!(file.source_revision, config.model_spec().model_revision);
        assert_eq!(file.sha256.len(), 64);
    }
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    std::fs::create_dir_all(root.join("onnx")).unwrap();
    for source_path in ["onnx/model.onnx_data", "special_tokens_map.json"] {
        std::fs::write(root.join(source_path), b"changed").unwrap();
        assert!(matches!(
            config.model_spec().read_verified_asset(root, source_path),
            Err(EmbeddingError::AssetChecksumMismatch { .. })
        ));
    }
}
