//! Search profile, model asset and numerical contracts shared by readers and inference.
#![deny(unsafe_code)]
mod catalog;
mod centroid;
mod document_input;
mod error;
mod model_cache;
mod profiles;
mod query;
#[cfg(test)]
mod tests;
mod vector;

pub use catalog::{
    ALL_EMBEDDING_MODELS, DistanceMetric, EmbeddingModelId, EmbeddingModelSpec,
    EmbeddingRuntimeConfig, Normalization, PoolingStrategy, VectorDType,
    embedding_model_for_model_id, embedding_model_spec, supported_embedding_model_ids,
};
pub use centroid::{NormalizedCentroid, normalized_centroid};
pub use document_input::{
    BODY_TOKEN_BUDGET, CONTEXT_TOKEN_BUDGET, EMBEDDING_UNIT_POLICY_VERSION, IDENTITY_TOKEN_BUDGET,
    NATIVE_INFERENCE_BATCH_LIMIT, NativeInputDescriptor, OVERLAP_TOKEN_BUDGET, PassageLayout,
    hash_document_embedding_input,
};
pub use error::EmbeddingError;
pub use model_cache::{
    EmbeddingModelCacheFile, baseline_tokenizer_cache_file, required_embedding_model_cache_files,
    validate_embedding_model_cache,
};
pub use profiles::{
    BASELINE_INPUT_RECIPE, BASELINE_SEGMENTATION_TOKENIZER_SHA256, DEFAULT_SEARCH_PROFILE,
    SEARCH_PROFILES, SearchProfileSpec, profile_for_model, search_profile,
};
pub use query::QueryInference;
pub use vector::validate_embedding_vector;
