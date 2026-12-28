use crate::EmbeddingError;
use atlas_domain::SearchProfileId;

/// A retained query provider shared by workers. Loading and inference run
/// outside the SQLite read that consumes the resulting vector.
pub trait QueryInference: Send + Sync {
    fn embed_query(&self, id: &SearchProfileId, text: &str) -> Result<Vec<f32>, EmbeddingError>;
    fn preload(&self, id: &SearchProfileId) -> Result<(), EmbeddingError>;
    /// Return a snapshot without blocking behind model loading or inference.
    fn loaded_profiles(&self) -> Vec<SearchProfileId>;
}
