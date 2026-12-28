# atlas-runtime

Use `AtlasRuntime::resolve` to select repository, global or explicit source,
model-cache and workspace paths. Runtime composes the reference and saved-state
migration ledger and supplies bounded read and write operations over one
persistent SQLite workspace. It also owns backup, restore, schema upgrades
and authentication of workspace history before repair.

A reader can open records, run lexical searches and compare stored vectors
without a source checkout or native model. Ordinary opening never recomputes
source fingerprints. [Maintenance](../atlas-maintenance/README.md) owns
explicit setup, reference preparation and repair.

For query embeddings, the caller supplies a provider through
`with_query_inference` before sharing the runtime across workers. A short
read resolves the selected profile. The runtime releases that snapshot
before inference and checks the complete prepared identity again in the
consuming read. A missing explicit profile is an error. Without an override
or saved preference, a single stored profile selects itself and a workspace
with both uses BGE Base.

Readiness reports stored vectors, verified assets on disk and current query
usability separately. Runtime caches checksums behind required-file metadata
witnesses. A loaded model can remain usable after its files disappear.
The provider reports loaded profiles without waiting for inference to finish.

Use `check_index_report` for schema, catalog, capability and statistics checks.
Use `validate_index_report` for full snapshot, projection, content and unit
validation. See the [runtime architecture](../../docs/architecture/runtime.md).
