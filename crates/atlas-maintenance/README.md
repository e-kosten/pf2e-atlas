# atlas-maintenance

Use `AtlasMaintenance::new(&runtime)` when a command needs to prepare or
repair reference data. [Runtime](../atlas-runtime/README.md) resolves the
paths once and owns workspace admission, schema history, migrations and
saved data. Maintenance borrows that runtime, including for desktop setup,
refresh offers and default search profile changes.

Explicit setup checks the source fingerprint, manifest and indexing locale
against the prepared reference. It preserves the requested configuration
across retries. A fresh full setup defaults to English and BGE Base. Adding
another profile retains the current set. Even a Gemma-only workspace needs
the shared baseline tokenizer for segmentation. Setup checks fresh file
witnesses and verifies the required pinned assets. A check performs no
downloads or inference.

Manual builds validate their requested source and configuration under the
setup guard. Rebuild uses a separate repair path for an existing workspace
with authenticated history. In both paths ingest prepares inputs, and index
and storage stage and publish the reference while preserving saved data.
See the [artifact contract](../../docs/architecture/artifact-contract.md).

The [release pins](../atlas-runtime/embedding-seeds.json) stay at their
historical path so developer refresh can read earlier commits. Maintenance
owns download checks, base and delta validation, and use of seeds during
setup. The developer CLI chooses the baseline, local files, output and
profiles to rebuild. Coverage verification requires a fresh workspace and
consumption of all supplied seeds with zero corpus inference. Adding a
profile to a disposable existing workspace is a separate verification mode.
