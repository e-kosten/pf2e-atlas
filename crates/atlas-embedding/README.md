# atlas-embedding

This crate acquires pinned assets, tokenizes and splits selected source text,
and runs native query and document inference. The profile specifications, input
budgets, reuse keys and read-only asset checks live in
[atlas-embedding-contract](../atlas-embedding-contract/README.md).

Setup downloads only the requested pinned files into model-ID and revision
directories. It repairs missing or checksum-mismatched files through a verified
temporary download and rename. Every load verifies the bytes passed to the
native library. Inference never downloads files.

Callers supply selected identity or HTML and plain-text sections and keep
root, owner and source-field attribution. The shared BGE tokenizer and
text-splitter preserve all source bytes. The selected native tokenizer checks
each complete prefixed input before batching, with special tokens and no
truncation. Gemma-only builds need the small shared BGE tokenizer asset
without the BGE model weights. See the
[artifact contract](../../docs/architecture/artifact-contract.md#lexical-and-semantic-policy)
for passage limits and vector reuse.

`SharedQueryInference` implements `QueryInference` and retains a FastEmbed
session per loaded profile. All workers share one inference lane. A readiness
snapshot can observe loaded profiles without waiting for that lane. Runtime
limits admission and releases the native lane before SQL ranking.

Run `cargo test -p atlas-embedding` for the ordinary suite. With both pinned
models available, set `ATLAS_TEST_MODEL_CACHE` to their cache root and run
`cargo test -p atlas-embedding --lib -- --ignored --test-threads=1` for the
native execution tests. The `check-fixture-inference` example replays frozen
document inputs independently of workspace loading.
