use crate::catalog::BGE_TOKENIZER_SHA256;
use crate::{EmbeddingError, EmbeddingModelSpec, EmbeddingRuntimeConfig};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

/// Immutable execution assets, including the configuration required by the
/// local-file FastEmbed API. Cached files are verified before every load.
pub(crate) const BASE_ASSETS: &[(&str, &str)] = &[
    ("tokenizer.json", BGE_TOKENIZER_SHA256),
    (
        "onnx/model.onnx",
        "9bc579acdba21c253c62a9bf866891355a63ffa3442b52c8a37d75b2ccb91848",
    ),
    (
        "config.json",
        "bc00af31a4a31b74040d73370aa83b62da34c90b75eb77bfa7db039d90abd591",
    ),
    (
        "tokenizer_config.json",
        "9261e7d79b44c8195c1cada2b453e55b00aeb81e907a6664974b4d7776172ab3",
    ),
    (
        "special_tokens_map.json",
        "b6d346be366a7d1d48332dbc9fdf3bf8960b5d879522b7799ddba59e76237ee3",
    ),
];
pub(crate) const GEMMA_ASSETS: &[(&str, &str)] = &[
    (
        "tokenizer.json",
        "4dda02faaf32bc91031dc8c88457ac272b00c1016cc679757d1c441b248b9c47",
    ),
    (
        "onnx/model.onnx",
        "ea91fd315a7c152d427d231746f0f811a1ac93beaba656abfdf2b24e091265e4",
    ),
    (
        "onnx/model.onnx_data",
        "ef835ae565d8695236652475903078e8ed794c7c35faf1164d78ec3238e8a88d",
    ),
    (
        "config.json",
        "6e1f06404b7163e0325ed2ea3e6781cde50f4a50b31780a95ad0d30e8404d77b",
    ),
    (
        "tokenizer_config.json",
        "3ca953eea6c3c9fcda9cf3df22949ff18b216f7c74bd6459230f3f1013953f3a",
    ),
    (
        "special_tokens_map.json",
        "2f7b0adf4fb469770bb1490e3e35df87b1dc578246c5e7e6fc76ecf33213a397",
    ),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmbeddingModelCacheFile {
    pub source_repo: &'static str,
    pub source_revision: &'static str,
    pub source_path: &'static str,
    pub local_path: PathBuf,
    pub sha256: &'static str,
}
/// The shared recipe requires only this BGE tokenizer, including Gemma-only builds.
pub fn baseline_tokenizer_cache_file(cache_root: impl AsRef<Path>) -> EmbeddingModelCacheFile {
    let config =
        EmbeddingRuntimeConfig::new(crate::EmbeddingModelId::BgeBaseEnV15, cache_root.as_ref());
    EmbeddingModelCacheFile {
        source_repo: config.model_spec().model_id,
        source_revision: config.model_spec().model_revision,
        source_path: "tokenizer.json",
        local_path: config.model_dir().join("tokenizer.json"),
        sha256: BGE_TOKENIZER_SHA256,
    }
}
pub fn required_embedding_model_cache_files(
    config: &EmbeddingRuntimeConfig,
) -> Vec<EmbeddingModelCacheFile> {
    let spec = config.model_spec();
    spec.required_assets
        .iter()
        .map(|(source_path, sha256)| EmbeddingModelCacheFile {
            source_repo: spec.model_id,
            source_revision: spec.model_revision,
            source_path,
            local_path: config.model_dir().join(source_path),
            sha256,
        })
        .collect()
}
/// Verify readiness with exactly the same pinned asset policy as inference,
/// without loading a native session or downloading missing files.
pub fn validate_embedding_model_cache(
    config: &EmbeddingRuntimeConfig,
) -> Result<(), EmbeddingError> {
    for file in required_embedding_model_cache_files(config) {
        file.verify()?;
    }
    Ok(())
}

impl EmbeddingModelSpec {
    /// Verify the bytes passed to the native loader, even after an earlier readiness check.
    pub fn read_verified_asset(
        self,
        model_dir: &Path,
        source_path: &str,
    ) -> Result<Vec<u8>, EmbeddingError> {
        crate::catalog::validate_model_spec(self)?;
        let expected = self
            .required_assets
            .iter()
            .find(|(name, _)| *name == source_path)
            .map(|(_, hash)| *hash)
            .ok_or(EmbeddingError::UnsupportedModelContract)?;
        let path = model_dir.join(source_path);
        let bytes = fs::read(&path).map_err(|e| EmbeddingError::ModelLoadFailed {
            path: path.display().to_string(),
            message: e.to_string(),
        })?;
        verify_asset_reader(&path, &mut bytes.as_slice(), expected)?;
        Ok(bytes)
    }
}

impl EmbeddingModelCacheFile {
    /// Stream large external weights during readiness checks and cache repair.
    pub fn verify(&self) -> Result<(), EmbeddingError> {
        let path = &self.local_path;
        let mut input = fs::File::open(path).map_err(|e| EmbeddingError::ModelLoadFailed {
            path: path.display().to_string(),
            message: e.to_string(),
        })?;
        self.verify_reader(path, &mut input)
    }

    /// Check an open temporary file before atomically installing it.
    pub fn verify_reader(
        &self,
        path: &Path,
        input: &mut dyn io::Read,
    ) -> Result<(), EmbeddingError> {
        verify_asset_reader(path, input, self.sha256)
    }
}

fn verify_asset_reader(
    path: &Path,
    input: &mut dyn io::Read,
    expected: &str,
) -> Result<(), EmbeddingError> {
    use sha2::{Digest, Sha256};
    let mut digest = Sha256::new();
    io::copy(input, &mut digest).map_err(|e| EmbeddingError::ModelLoadFailed {
        path: path.display().to_string(),
        message: e.to_string(),
    })?;
    let actual = format!("{:x}", digest.finalize());
    if actual != expected {
        return Err(EmbeddingError::AssetChecksumMismatch {
            path: path.display().to_string(),
            expected: expected.into(),
            actual,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document_input::hash_bytes;
    #[test]
    fn streaming_and_in_memory_hashes_match_standard_sha256_vectors() {
        for (bytes, expected) in [
            (
                "",
                "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
            ),
            (
                "abc",
                "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            ),
            (
                "abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq",
                "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1",
            ),
        ] {
            assert_eq!(hash_bytes(bytes.as_bytes()), expected);
            verify_asset_reader(
                Path::new("known-sha256-vector"),
                &mut io::Cursor::new(bytes.as_bytes()),
                expected,
            )
            .unwrap();
        }
    }
    #[test]
    fn revision_paths_are_isolated_and_gemma_baseline_requires_only_base_tokenizer() {
        let directory = tempfile::tempdir().unwrap();
        let base = crate::embedding_model_spec(crate::EmbeddingModelId::BgeBaseEnV15);
        let mut next = base;
        next.model_revision = "next-revision";
        assert_ne!(
            base.model_cache_path(directory.path()),
            next.model_cache_path(directory.path())
        );
        assert!(
            base.model_cache_path(directory.path())
                .ends_with(base.model_revision)
        );
        let baseline = baseline_tokenizer_cache_file(directory.path());
        assert_eq!(
            baseline.local_path,
            base.model_cache_path(directory.path())
                .join("tokenizer.json")
        );
        assert_eq!(baseline.source_revision, base.model_revision);
        assert_eq!(
            baseline.sha256,
            crate::BASELINE_SEGMENTATION_TOKENIZER_SHA256
        );
    }
}
