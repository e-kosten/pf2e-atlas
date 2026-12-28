use crate::EmbeddingError;

pub fn validate_embedding_vector(vector: &[f32], dimensions: usize) -> Result<(), EmbeddingError> {
    if vector.len() != dimensions {
        return Err(EmbeddingError::DimensionMismatch {
            expected: dimensions,
            actual: vector.len(),
        });
    }
    let squared = vector.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>();
    if vector.iter().any(|v| !v.is_finite()) || !squared.is_finite() || (squared - 1.0).abs() > 1e-4
    {
        return Err(EmbeddingError::InvalidVector);
    }
    Ok(())
}
