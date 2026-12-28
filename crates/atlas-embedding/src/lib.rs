//! Pinned model acquisition, tokenization and native embedding execution.
#![deny(unsafe_code)]
#[cfg(test)]
mod historical_passages;
mod inference;
mod model_cache;
mod passage_reuse;
mod passages;
mod prepared_batch;
mod query_sessions;
#[cfg(test)]
mod tests;
mod tokenization;

pub use inference::{NativeInferenceRunner, TextEmbedder};
pub use model_cache::{prepare_baseline_tokenizer_cache, prepare_embedding_model_cache};
pub use passage_reuse::reuse_embedding_section;
pub use passages::{PassageSection, PreparedEmbeddingInput, prepare_embedding_section};
pub use prepared_batch::{PreparedEmbeddingBatch, PreparedNativeInput};
pub use query_sessions::SharedQueryInference;
pub use tokenization::TextEmbeddingTokenizer;
