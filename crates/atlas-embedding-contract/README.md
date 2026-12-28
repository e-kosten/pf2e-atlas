# atlas-embedding-contract

Use this crate when reading or validating an existing embedding. It owns the
pinned BGE Base and EmbeddingGemma profiles, asset catalog, input budgets,
document reuse keys, layout and token-count descriptors, vector checks and
centroid aggregation. The shared passage recipe binds the full BGE segmentation
tokenizer digest even for a Gemma-only workspace.

Readiness checks stream each pinned file through the same checksum policy that
verifies bytes at load time. The contract depends on neither a native model
runtime nor a tokenizer. It opens no SQLite connections and acquires no assets.

The application supplies a `QueryInference` implementation when a request can
embed new text. [atlas-embedding](../atlas-embedding/README.md) implements the
native provider. Runtime manages its lifetime and search checks the prepared
query against the consuming snapshot. [atlas-index](../atlas-index/README.md)
owns persisted identities and compatibility checks. See
[ADR0066](../../docs/architecture/decisions/0066-embedding-compatibility.md)
for the numerical and layout guarantees.

Run `cargo test -p atlas-embedding-contract` to check the pinned profiles,
input identities, checksums and vector math without model downloads.
