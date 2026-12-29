# ADR 0052: Reference data and model share an immutable upstream pin

Status: Accepted
Date: 2026-10-18

## Decision

`dev-tools/source-contracts/source-pin.json` is the canonical tested PF2e revision
for both declaration generation and default reference data. Generation emits
repository, commit and system version constants beside the model contract digest.
Runtime uses those constants; ordinary Rust builds require neither Node nor an
upstream checkout. A pin update is a coordinated model/data support change.

Runtime owns a commit-keyed reference cache: `.cache/pf2e/<commit>` in repo mode,
or `pf2e-atlas/pf2e/<commit>` under the platform cache directory in global mode.
Setup downloads the archive for the pinned commit into a temporary sibling
directory under a per-pin lock. It verifies a digest over sorted relative file
paths and their content hashes before publishing the cache. Warm caches undergo
the same inventory verification locally. Setup preserves a mismatched directory
for inspection. Check and offline modes leave missing data unacquired.

An explicit source directory stays user-managed unless it selects the known
managed path. Setup follows the bundled pin for a previously managed source.
Explicit custom selections remain in effect until changed.

Ingest validates a PF2e system manifest's version before product preparation,
including direct builds, and checks the manifest against the captured source
inventory. Runtime performs the same preflight for setup. Incompatibility reports
expected version/commit and detected version before inference or reference
publication. Developer loading/admission diagnostics remain available for
unsupported inputs. A custom module's own version is not a PF2e version; modules
continue through ordinary checked admission without claiming verified upstream
version compatibility. Supplied sources can be edited, exported, or custom;
matching a version label is not a proof of byte identity. An official pin in a published reference requires both a verified inventory
and selection of its canonical system manifest. Ingest checks the selected
manifest, pack bindings, membership, catalogs, migrations and separate license
notices against the verified inputs. A clean Git checkout can identify the origin
of an external subset while the subset remains ineligible for full-corpus checks
and managed seed export. Seed producers compare the admitted publication's
selection, preparation, locale and model against the verified managed inputs.

## Consequences

Default data can no longer drift with upstream's default branch. Existing
`vendor/pf2e` directories are preserved and are not default managed caches.
To return from a custom source to managed data, select the current managed
path through `--source`.
Changing the requested source does not replace the published reference until a
successful build commits. Ordinary retrieval continues to work without a checkout.

A newer pin requires generation, admission and product-consumer validation plus
a state-preserving reference rebuild across the model contract change. Multiple
upstream model versions and embedded-document failure isolation are separate
product/architecture decisions; this policy introduces neither adapters nor
relaxed union admission. See ADR0034, ADR0041 and ADR0051.

## PF2e 8.6.1 replacement

The PF2e 8.6.1 pin was
`28d9d156f252d084371d994dc359509b49eadf18`. Its generated model replaced the
6.12.4 model. Index recognizes the exact preceding snapshot contract only as a
source-replacement candidate. It never decodes that contract with the current
model, and ordinary readers reject it until preparation and publication succeed.
Unknown contracts and snapshot versions remain unsupported.

Setup can retain requested configuration and embedding checkpoints while rebuilding
all source snapshots from the new checkout. Publication reconciles the existing
workspace in one transaction, retaining saved lists, encounters and unresolved
record identities. A failed preparation leaves the preceding reference publication
and saved state intact. Maintenance recovery for this replacement checks storage
integrity without admitting retired snapshots to product readers; the next explicit
setup must still complete the replacement. This is a rebuild path, not a second
runtime model or a snapshot conversion layer.

## PF2e 8.7.0 replacement

PF2e 8.7.0 at `52dfeee703b887237f5e454747bcae45b136f9af` follows the
same reference replacement path. Index accepts the exact 8.6.1 source
contract for rebuilding the existing workspace. Saved state and compatible
embedding values survive the rebuild.
