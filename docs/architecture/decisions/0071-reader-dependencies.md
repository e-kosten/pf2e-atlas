# ADR 0071. Separate reference readers from maintenance and model execution

Accepted December 27, 2026.

## Context

Changing a source downloader rebuilt ordinary search and progression tests.
Checking a stored vector required linking tokenizers and ONNX Runtime because
the model descriptor lived beside the inference engine. Feature selection alone
could hide this coupling in one command and reintroduce it when Cargo unified
features for a test or another workspace member.

## Decision

Keep the concrete SQLite reader and workspace sessions from
[ADR 0021](0021-rust-runtime-index-and-retrieval-boundaries.md) and
[ADR 0046](0046-source-backed-reference-artifact.md). Amend their division of
responsibility at two compilation boundaries.

* **Reading and changing a reference.** `atlas-runtime` resolves paths, owns
  workspace admission and migrations, verifies assets and manages bounded
  reads and saved-state operations. `atlas-maintenance` borrows a resolved
  runtime. It owns source acquisition, setup, explicit refresh, recovery of
  reference content, seeds and desktop reference offers. Ingest prepares the
  input. Index and storage still publish under the same update owner.
  [ADR 0051](0051-persistent-workspace.md) governs workspace transactions and
  [ADR 0065](0065-input-owned-reference-publication.md) governs input reuse.
* **Describing and executing a model.** `atlas-embedding-contract` owns pinned
  descriptors, byte and vector checks, numerical operations and the
  `QueryInference` interface. `atlas-embedding` owns file acquisition,
  tokenization, batch construction and native inference. The CLI supplies one
  provider to a runtime serving query embeddings. Other consumers can inspect
  verified assets and rank stored vectors without creating a model session.
  The provider exposes embedding, preload and a nonblocking snapshot of loaded
  profiles. This keeps live readiness accurate after a cache file disappears.

A semantic query admits a stored profile in a short read, releases the read
before inference, then checks generation, the complete profile and exact text
when consuming the prepared vector. A publication can finish while a query is
running. Search rejects stale or mismatched input before ranking. This preserves
[search lifetimes](0049-search-lifetimes-and-pages.md),
[profile selection](0050-selectable-search-profiles.md) and
[embedding compatibility](0066-embedding-compatibility.md).

## Consequences

Build each of `atlas-index`, `atlas-search`, `atlas-runtime` and
`atlas-app-service` separately to check the boundary, including their library
tests. Their dependency trees exclude maintenance, ingestion, native inference
and tokenizers. Keep SQLite and stored-vector search available to these readers.
The CLI, including its CLI-only build, still supports setup and query inference.
A complete workspace build still includes the native stack.

Developer diagnostics enable `read-metrics`. Only `test-support` opts into
publication fixtures. Put tests that require native execution or real source
acquisition with the executable or library that supplies it. See
[focused checks](../../development/validation.md#focused-rust-checks).
