# Validation

Run focused checks and inspect the scoped diff before logical commits. Independent
review is required before merge readiness, not before each local commit. Finish
implementation, resolve independent review findings, then run the applicable
final local gates before marking the PR ready for merge. Draft PRs identify
remaining work. Respect the tracked hooks. Reuse successful checks for unchanged
inputs;
a commit alone does not invalidate evidence for identical inputs.

## Early domain and transport checks

Before implementing cross-cutting source-derived rules, identify actual producers
and projection, mutation/admission and event consumers.
Record representative saved, inherited and unknown cases where those distinctions
apply. For example, an inherited condition must reach both displayed permission
and Spend admission; a manual known-empty participant differs from unavailable
source data. Do not require a full Cartesian matrix or invent unsupported workflows.

For changed transport shapes, exercise real Rust serialization and the actual
HTTP/client decoding boundary early. Cover relevant absent/null/default cases.
An optional non-null TypeScript field must not silently serialize `None` as null.
Generated bindings and compatibility fingerprints complement those behavioral
checks. Run these focused tests before expensive suites and retain them as the
regressions for the changed boundary. Independent final review is required before
merge readiness; it does not replace early discovery of domain/transport assumptions.

Review refactors against the intended end state: inspect callers, tests and docs
for obsolete paths and mixed ownership. Use the
[validation ownership and test seams guidance](code-guidelines.md#validation-ownership-and-test-seams)
to check what each runtime guard proves and which tests need a dedicated seam.
For storage, search or ingest changes, account for required migrations,
generated artifacts, fixture/index refreshes and setup notes. Passing tests do
not by themselves prove these obligations complete.

## Progression route audit

Use the private full-corpus workspace to compare route qualifications across
List, Graph, exact selections, grouped offers and incoming provider reads. Run
from the checkout with the matching source pin and a compatible task index.

```sh
export ATLAS_AUDIT_INDEX="$PWD/.atlas/workspace.sqlite"
export ATLAS_AUDIT_SOURCE="/path/to/pinned/pf2e"
export ATLAS_PF2E_SOURCE="$ATLAS_AUDIT_SOURCE"
export ATLAS_PROGRESSION_CORPUS="$ATLAS_AUDIT_INDEX"
export ATLAS_TRAINING_REPORT="$PWD/.atlas/training.json"
export ATLAS_AUDIT_CANDIDATE="$(git rev-parse HEAD)"
export ATLAS_POOL_REPORT="$PWD/.atlas/pool-inventory.json"
export ATLAS_SPELL_REPORT="$PWD/.atlas/lasting-spell-counts.json"
export ATLAS_AUDIT_REPORT="$PWD/.atlas/route-qualification.json"
export ATLAS_AUDIT_EARLIER="$PWD/.atlas/earlier-awards.json"

cargo test --locked -p atlas-record --lib progression:: -- --include-ignored
cargo test --locked -p atlas-ingest --lib audit_prerequisite_declarations -- --ignored
cargo test --locked -p atlas-index --lib progression -- --include-ignored
cargo test --locked -p atlas-cli --test progression -- --include-ignored
cargo test --locked -p atlas-app-service --lib progression:: -- --ignored --nocapture
```

The record tests include `audit_feat_slot_declarations` against the source
pin. The service tests include `audit_feat_slots` against the private index.
Compare the class fields with every emitted occurrence and the positive
filter with an exhaustive walk of unfiltered pages. Check native and
archetype levels independently. In a browser, compare Rogue’s level 3
General and Skill picks, then use the Feats finder to reach Battle Medicine
and follow Medic Dedication beyond the starting maximum. Verify that
changing a style or provider leaves other graph branches intact.

For shared progression choices, compare the service grouping with the
complete declared domains and check both directions. Draw a member before
and after adding another source. Verify that a different pool requires a
separate member draw, including on later pages. Check common and exclusive
outcomes, failed reads, source removal and Undo. Switch between List and
Graph on a followed path and on an ambiguous card in both hosts. Verify
that changing a maximum preserves the other source's browsing settings.

Run these commands in order on the committed candidate. The service compares
rendered training groups with the report written by the record audit. The
ingest audit checks the pin against the prepared index. The index audit walks
reverse pages against all matching witnesses, including lookahead and empty
pages. The earlier-awards report checks that an earlier selection and a
declaration of the same award share one connection in both directions.
Use separate files for each candidate and keep reports outside version control.
The pool inventory records domain members, source occurrences, selector
limits and dependent receipts. The spell report lists the providers whose
totals changed, the added alternatives and any learning or timing conditions.
Compare these with qualified service pages
and their reverse paths. Include both slots for a repeated member, an empty
pool, a conditional spell list and an earlier pick that rules out a later one.
For Improved Flexibility, compare the two offers and the ordinary Fighter
class feats page at the same maximum. Check the visible members, original
limits, drawn connections and Back separately. For Psychic Dedication,
compare a mind alone, a first cantrip from that mind, and the ordinary
spell. Verify the continuation only on the selected cantrip. Compare all
seven causes from Champion Dedication with the different sets of five reached
through Sarenrae and Asmodeus. Check **View all causes** and Back, including
the source and sanctification requirements. Exercise the Ancestral Paragon
picker on **Choose an ancestry feat** through scrolling, paging, failed
searches and Retry. Combine Human and Elf and compare against each alone.
Check that Elf exposes separate heritages and feats.

For spell choices, compare the keys on a filtered page and its continuation
with the corresponding Search predicate. Include a bloodline gift outside
the list and a gift learned at a different rank. Change the bloodline and
verify that only its own gifts follow. From a later level on a class schedule,
open Search and go Back. Check the selected level on the first visible frame
and after loading in both the record and standalone views.

Trace Elven Lore back
through the feat pool and the intermediate Adopted Ancestry choice. Verify
Combat Grab at level 2 from Fighter and level 4 from Wrestler. Exercise
both exact and maximum edits on a daily offer and check Back after widening.

The service audits compare prepared providers and members against the
checked declarations and source packs. They walk List and Graph relationships
in both directions, including restricted visits and pages after the first.
Check the reported membership, binding and contribution totals separately.
A shared choice can have several providers and multiple qualifying paths. Test the browser separately for count placement before and after
drawing, view changes, alternative sources and history restoration.

The ignored tests also compare choice captions to the pinned English catalog
and print SQL and content read counts for representative pages. Compare counts
on the same pages and generation. Inspect new label keys and changes to parent
predicates before accepting a source update. For changed grant choices,
compare the provider's literal or prompt, the receiving choice and the written
grant separately. Inspect both acquisition contexts for every changed
qualification. Check for distinct branch passages and compare award counts
and evidence in both directions, including repeated grants to the same target.

Check List and Graph counts and fact links separately from the existing route comparison.
The ignored service tests compare member sets against the source packs and
walk provider, choice and requirement pages. Check candidates as well as
totals. For example, Makari Lizardfolk offers two cantrips and has three
later dependents. Verify the spell links back to the heritage. For a shared
choice, compare the same member under two sources and confirm that switching
paths preserves the applicable restrictions in both directions.

Pass the prior report path in `ATLAS_AUDIT_BASELINE` for comparison. Check
the same source pin, seed count and occurrence coverage. Compare default
and full access pages for identical routes, order, levels, companion
options and pagination. Full evidence must preserve standalone trees and
match paths. Check response size, SQL counts and source decodes in both
modes. For class selections, compare subject keys, referenced options and
Search pairs separately. A new prerequisite match can come from a verified
selection without introducing a direct record edge in Graph.

For a preparation recipe change, compare an upgraded private copy with a
fresh preparation at the same source pin. Compare records by key and edges
by source and target keys, field, ordinal and occurrence. Local SQLite IDs
can differ. Across generations, match awards by provider, target and their
source witnesses. Account for merged witnesses, distinct repeat awards and
changes to pool membership in both directions, including Search. Check
saved entities, interrupted preparation and retry before refreshing a preview.

Use separate output paths for the two reports. Within one generation the
audit compares occurrence IDs as well as source witnesses. Inspect the exact routes behind changes in predicate
families, runtime automation and unconfirmed remainders. Inspect `details`
by occurrence and surface for differences in printed and offered levels,
selector identity, notes and source navigation. An opt-in reverse ancestry
read includes pool evidence that an ordinary provider summary may omit.
Compare `text_leaves`
by owning record and ordered clause path, including records outside access
routes. Check labels, source locations and the counts of authored and
unavailable leaves separately from route occurrences. The audit checks
projection consistency. It cannot decide tabletop rules from automation alone.

## Focused Rust checks

For a progression change, run only the owning library during iteration.
Use each command separately when checking which dependencies it needs.

```sh
cargo test --locked -p atlas-app-service --lib progression::
cargo test --locked -p atlas-index --lib progression
cargo test --locked -p atlas-cli --test product workspace_recovery::
cargo test --locked -p atlas-dev --test tooling commands::
```

The `product` target groups `source_product`, `workspace_recovery`,
`web_lifecycle` and `native_queries`. The `tooling` target groups `commands`,
`artifact_read_evidence` and `retrieval_evidence`. Select a module with its
`::` prefix in the test name. The web lifecycle module requires the default
web feature. Grouping reduces linked output and may increase relink time for
one edited module. Keep the dedicated desktop and managed preview checks.

For retrieval performance changes, check work counts separately from elapsed
time and memory. The tests below count creature membership lookups, optional
source reads, complete field exports on warm opens and context decodes per
admitted reuse batch. Include changed revisions, incompatible contexts and
malformed profile storage when adjusting reuse.

```sh
cargo test --locked -p atlas-search --lib creature_families
cargo test --locked -p atlas-index --lib reuse_reader
```

For dependency work use `cargo tree --locked -p atlas-search -e normal,build`
and `cargo test --locked -p atlas-search --lib --no-run --message-format=json`.
Inspect compiler artifacts as well as the tree. Repeat separately for index,
runtime and app-service. Workspace builds unify features, including fixture
support. `read-metrics` alone enables diagnostics without publishing test data.
During local iteration `cargo test --tests` may defer building ordinary examples.
Keep the full gates below and the examples they cover for final validation.

## Local Rust gate

Rust workspace tests are the primary validation surface. Add or update behavioral
tests under the owning crate, especially for ingest, indexing, lookup, search,
filter discovery, graph context and artifact validation.

For Rust changes, run the full gate with the compiler pinned in
`rust-toolchain.toml`. Rustup-managed Cargo
selects that toolchain automatically; standalone installations such as Homebrew
use their own compiler. Check `rustc --version` and put the pinned toolchain on
`PATH` when necessary. Validation with a different compiler is separate evidence.

The full Rust gate also requires `cargo-nextest` 0.9.150 or newer. CI installs the
pinned 0.9.150 binary. Install locally from the [official prebuilt binaries](https://nexte.st/docs/installation/pre-built-binaries/),
or compile the same version with:

```bash
cargo install cargo-nextest --locked --version 0.9.150
```

The full gate also lints and tests `atlas-cli --no-default-features` before
preparing the frontend bundle. This keeps CLI-only command availability and agent
behavior covered independently of the default full workspace build.

The full gate checks runner availability and the configured minimum version before
formatting, as ordinary phases in the same Node validation session.

Focused `cargo test -p CRATE FILTER` commands still work without nextest. The full
gate uses nextest for unit, integration and enabled example tests, then runs
`cargo test --workspace --doc --locked` for documentation examples. Nextest schedules cases
across binaries in separate processes; tests retain their real isolated databases.
`.config/nextest.toml` keeps retries disabled and runs the complete selected suite
after a failure. Do not replace process-external resource coordination with an
in-process mutex; tests that truly share an external resource need a bounded
nextest group. A mutex protecting threads inside one test remains ordinary Rust
synchronization. Rust ignore flags are preserved; no additional nextest filters or shared-resource
groups are configured.

```bash
just verify
# or: scripts/verify.sh
```

Validation is quiet by default: successful gates print summaries and detailed
output is replayed on failure. Every phase prints its retained log location and a
heartbeat every 20 seconds. Use `just verify --verbose` or
`scripts/verify.sh --verbose` to stream the complete command output.

Shell entry points retain the shared path classifier and then hand off to one Node
session. `scripts/validation/plan.mjs` defines the maintained phase list;
`verify.mjs` selects execution or inspection; `run-check.mjs`
owns input consistency, evidence, logging and heartbeat timers; `run-process.mjs`
owns each live child and its descendants. Full and changed-path Rust gates use the
same phase list, without nesting another gate process. Mixed full frontend/Rust
selection prepares `verify:bundle` once, then overlaps frontend tests with the
ordered Rust lane. A failure cancels and awaits its peer while preserving the
originating exit; `--serial` is available for diagnosis. Direct Rust developer
commands and baseline init/status/web remain independent of Node.

On macOS/Linux the launcher replaces itself with Node. On Windows a small Git Bash
launcher forwards cancellation through a private channel and waits for owned-child
cleanup: native Windows termination of Node can bypass JavaScript signal handlers.
Use the public shell entry points for that cancellation guarantee. No process is
terminated using a PID read from an old receipt.

Evidence lives in `.atlas/validation/run.*`, outside temporary directories removed
by gate wrappers. `candidate.tsv` records the checkout, starting commit and actual
code-input identity. `checks.tsv` indexes phase results; each phase retains
`result.tsv`, `output.log`, `command.args` and applicable `toolchain.txt`.
Nextest phases record the actual scheduler version alongside Rust and Cargo.
`ATLAS_VALIDATION_OUTPUT_ROOT` selects another evidence directory. Retire obsolete
evidence after its task/review ends under the development-data cleanup policy.

Actual relevant code contents, file modes and paths pin the whole multi-phase
run. A same-content commit or unrelated prose edit does not invalidate it. A
source change during or between checks produces a stale result (exit 78), rather
than combining evidence from different candidates. Interrupted/failed checks keep
their diagnostics. Reuse successful checks only when their inputs still match.

`just web-ui-check` and `just web-ui-verify` also retain this evidence. To wrap
another explicit check without writing a new runner:

```bash
sh scripts/validation/run-check.sh 'frontend verify' npm --prefix web/atlas-ui run verify
```

Developer-only `atlas-dev` changes use the standalone developer gate selected by
`verify-changed --full`: formatting, both Clippy policies, tests for `atlas-dev`
and `atlas-cli-support`, and an `atlas-dev` build. This owner builds independently
of the web UI per ADR0033. The standalone CI job uses the same phase definitions and retains evidence.
On PRs, changes to its packages, their dependency closure, and global Rust
build inputs select it. Main and full nightly verification retain the gate. When CI also runs the workspace gate, the
standalone job runs the build and tests, with formatting and Clippy covered by the
workspace gate. Shared/runtime changes still select the workspace gate.

## Local frontend gate

During frontend iteration and before pushing, run the fast checks and focused
behavioral tests. These catch invalid test APIs and type errors without waiting
for the complete suite:

```bash
just web-ui-check
npm --prefix web/atlas-ui run test -- src/features/encounters/encounterViews.test.tsx
```

Run focused tests for the actual changed owner; the encounter example is not a
universal smoke test. Keep related validated commits in a coherent publication
batch: PR selection uses the complete
base-to-head diff, so another push can repeat gates for earlier unchanged work.
Reuse successful checks while their inputs remain unchanged; after substantive
changes, rerun affected checks and require final-head CI before merge readiness.

At a coherent final candidate, run the full frontend gate:

```bash
just web-ui-verify
# or: npm --prefix web/atlas-ui run verify
```

`verify` prepares routes, checks browser and Node-tool TypeScript in separate
configurations, then runs Vitest and the production bundle. `check`, `test` and `build` remain self-contained
standalone commands. `verify:bundle` performs checks and builds without unit tests;
CI uses it alongside the independent unit-test job. Vite retains its production
router generation/code splitting; the separate Vitest configuration needs no
route watcher or splitter.

For a large cross-cutting candidate, the CI-equivalent split is also valid:
run `verify:bundle` first, then run frontend `test` alongside the Rust gate while
keeping candidate inputs fixed. The checks and bundle are already complete;
unit tests do not rewrite embedded assets, so this avoids a redundant build and
allows independent checks to overlap. Retain evidence for both frontend stages.

`vitest.config.ts` explicitly assigns reviewed value/request tests to the `node`
project. Other tests default to the `dom` project with JSDOM, browser storage and
React Testing Library setup. Review runtime imports and exercised behavior before
moving a file to Node: a URL codec is suitable, but a `.test.ts` suffix alone is
insufficient (storage preferences and `renderHook` tests still need JSDOM).
Run a project directly with
`npm --prefix web/atlas-ui run test -- --project node` or select a file normally.
Both projects share the existing one-worker limit; environment selection does not
relax assertions or remove cases.

## Local browser checks and the CI matrix

Use headless Playwright for automated checks and routine agent inspection.
Point a focused script at the task preview when inspecting a flow that the
maintained tests do not cover. Capture screenshots or a trace alongside the
interaction evidence. Share the preview URL separately for human review.

If a visible Chrome session is needed, reuse one tab and target it directly.
In Chrome DevTools MCP, use `background: true` when creating it and
`bringToFront: false` when selecting it. Use a private browser session or
headless viewport for window resizing and timing-sensitive checks. Give the
user a heads-up before a test needs to take desktop focus. For genuine macOS
window and menu behavior, see [macOS native smoke](../../desktop/README.md#macos-native-smoke).

Chromium projects use Playwright's `chromium` channel to run the full browser in
new headless mode. This avoids the legacy headless shell's
[native-tab regression](https://github.com/microsoft/playwright/issues/42142)
while retaining real modified and middle-click acceptance checks. Install
Chromium normally; `--only-shell` omits the required browser binary.

Local browser validation targets the changed behavior and affected engine/device
combinations. Broaden coverage for shared layout, navigation, overlays, touch/focus
behavior or browser-harness changes. CI owns the full applicable device/browser
and platform matrix by default; a complete local matrix is available for debugging
or changes that specifically require it, rather than a routine pre-PR gate.

Install the browsers needed for the selected local checks, then run the relevant
spec/project. For example, from the repository root:

```bash
npm --prefix web/atlas-ui exec -- playwright install chromium webkit
npm --prefix web/atlas-ui run test:devices -- e2e/devices/turn-reminders.spec.ts --project=phone-webkit
```

This is an example selection, not a universal smoke test. To run the complete
maintained device acceptance suite deliberately:

```bash
npm --prefix web/atlas-ui exec -- playwright install chromium webkit
npm --prefix web/atlas-ui run test:devices
```

Concurrent worktrees must use separate device fixture ports, for example
`ATLAS_DEVICE_PORT=18867 npm --prefix web/atlas-ui run test:devices`. The suite
checks the served frontend against that checkout's build before every test.


The command builds the frontend and launches `atlas-web`'s developer-only
`browser_fixture` example on 127.0.0.1:8796. The first run compiles Rust using the
normal checkout-local target; later runs reuse it. Port 8796 must be free: the
suite never adopts an unrelated running server. It creates a small checked-source
persistent SQLite workspace under `scratch/responsive-validation/runs`.
Graceful SIGINT removes the default temporary run directory. A forced kill may
leave a run directory for inspection; remove only that inactive run after retaining
needed evidence. No Foundry clone or embedding models are downloaded.

The fixture uses real index, retrieval, app-service and web owners. Structural
stored vectors enable browsing/Similar without claiming inference or ranking
quality; query-asset unavailability remains truthful. The bounded Chromium/WebKit
phone/tablet/desktop matrix exercises real touch and keyboard flows. It is separate
from `npm --prefix web/atlas-ui run test:e2e`, whose broader scenarios require a
caller-supplied real corpus server.

Browser project selection is explicit in `playwright.devices.config.ts`:

| Scenarios | Projects | Protection |
| --- | --- | --- |
| `journeys` Search pagination URLs/history, list query/include/exclude tags, encounter archive history, unreadable-filter recovery (`@engine`) | desktop-chromium, phone-webkit | Both engines; reload/copied links, native history and persisted state |
| `list-metadata` measurement/disclosure (`@engine`) | desktop-chromium, phone-webkit; each checks the 390px phone viewport | MutationObserver catches visible measurement chips; complete long tags, popup bounds, Escape and focus |
| Other journeys, feedback, spell effects, conditions/refinement, encounter forms and turn reminders | All four existing desktop/phone/tablet projects | Original touch, geometry, scrolling, focus, theme, motion and visual checks |
| Compatibility and transition specs | desktop-chromium | Original desktop-only integration checks |

Use `@engine` only for an explicitly reviewed scenario whose meaningful failures
are covered on the two selected engines. Keep viewport-sensitive cases on their
existing projects; do not tag a whole spec merely because some tests exercise
URLs. New untagged cases retain the spec's original matrix. Inspect assignments
with `npm --prefix web/atlas-ui exec -- playwright test --config web/atlas-ui/playwright.devices.config.ts --list`
from the repository root, or run the equivalent command inside `web/atlas-ui`
with `--config playwright.devices.config.ts`.

## CI execution and authenticated browser artifacts

CI builds the frontend once after fast checks. When selected, full Rust
verification and a browser-fixture build then run independently. Rust-only changes
build/typecheck the frontend without repeating unchanged frontend formatting/lint
checks. Frontend or browser-spec changes retain those checks. Unit tests can
start alongside the frontend checks/build because they do not consume the bundle.
Three browser shards reuse the compiled fixture. Each runner starts its own
disposable SQLite workspace and one Playwright worker. Shard 1 also runs the
keyword-only cases. Each shard uploads its report and traces under
`device-browsers-SHARD-attempt-N`. The
`validation complete` check requires all three shards, the fixture build, the frontend
checks/build, unit tests and every other selected gate. Main and fresh nightly
verification retain all surfaces; verified main results can satisfy the nightly
verification prerequisite. Frontend `verify` alone does not execute browsers. Browser dependencies
use the Ubuntu HTTPS archive, with a three-minute installation limit; an installer/network failure can rerun just its browser
job with `gh run rerun RUN_ID --job JOB_ID`, reusing the retained compiled fixture.
Use the `databaseId` from `gh run view RUN_ID --json jobs` as `JOB_ID`.

The fixture artifact contains the executable, its expected frontend index and a
versioned manifest with source commit, frontend input/bundle provenance, platform,
architecture and SHA-256 checksums. Old manifests without frontend provenance
require a rebuild. Set
`ATLAS_BROWSER_ARTIFACT` to that directory to run it without Cargo. The runner
rejects another commit/host or corrupted files; every test also checks served
HTML against that artifact's index. CI artifacts expire after three days. Rebuilding the same candidate replaces its
intermediate bundle/fixture; report artifacts include the run attempt so failure
evidence remains available. Local
runs default to the checkout-local Cargo build. Packaging freezes the executable
and expected UI index, but test/configuration files still load from the checkout.
Direct runs must keep that checkout and dependencies fixed: changing HEAD can
trigger the commit guard, and editing tests can mix versions. Use the isolated
candidate command below for final browser validation while development continues.
Never remove the guard or point a candidate test at a frozen preview binary just
because it starts successfully.

## Isolated final browser validation

For ordinary final validation, commit a fixed candidate and use one command:

```sh
just validate-browser --offline -- e2e/devices/turn-reminders.spec.ts --project=phone-webkit
```

It checks prerequisites, reuses a verified frontend (builds only when needed),
packages once, then calls the existing isolated runner. The temporary original
package is removed; the authenticated copy and reports remain in the run output.
After packaging, development can resume while tests use their pinned checkout.
No compiler outputs or installed dependencies are copied between worktrees.

For replay of an existing package or explicit stage diagnosis, the lower-level
commands remain available. Packaging refuses tracked or untracked source changes
and detects source/UI changes during its build; it verifies the frontend receipt,
so a stale but API-compatible bundle cannot be mislabeled:

```bash
just web-ui-build
node scripts/browser-fixture.mjs scratch/browser-artifact
just validate-browser-candidate --artifact scratch/browser-artifact --offline -- e2e/devices/turn-reminders.spec.ts --project=phone-webkit
```

This packaged browser runner supports macOS/Linux, matching the maintained
browser fixtures and visual references. CI owns the wider platform matrix.
Select the relevant spec/project for the change. Install needed Playwright
browsers first. The runner explicitly prepares private dependencies with `npm ci`
from the candidate lockfile; `--offline` uses the existing npm cache and fails
if required packages are missing. It does not download browsers, rebuild Rust,
copy the corpus or touch the human preview database.

The command snapshots the authenticated executable/index, creates an independent
detached Git checkout of its commit, and runs that commit's tests/configuration
with its own dependencies. The original development branch can advance or become
dirty during the run. Existing checksum/host/commit checks still apply inside the
isolated checkout; a result for candidate A validates A even after development
advances to B. `--commit REF` additionally requires that selected commit to match
the artifact, rather than implicitly claiming it validates current HEAD.

The pinned candidate's own frontend identity helper also verifies its production
inputs against the artifact before and after tests. If the build depended on
ignored local environment files or different Vite values, the runner fails with
that mismatch. It does not silently copy local configuration or secrets into the
test checkout; rebuild from the intended committed inputs and matching environment.

Each run prints its result/log directory under `scratch/browser-candidates/`.
`result.json` records source commit/tree, artifact checksums, lockfile hash, runner
identity, Node/Playwright versions, selected command, stage statuses and durations.
Selection accepts spec patterns, `--project`, `--grep`/`-g`, `--grep-invert` and
positive `--repeat-each`. Configuration overrides, listing-only runs, retries,
snapshot updates and assertion-skipping modes are rejected for this final runner.
Logs, browser reports and evidence survive failed runs. The private checkout and
dependencies are removed afterward; retire reports/artifact copies when their
review or investigation ends. The runner selects a private fixture port unless
`ATLAS_DEVICE_PORT` explicitly selects one. It never adopts an unrelated listener.

Rust verification writes a dependency-only cache shared with the fixture build;
the fixture job only restores it. The action keys compiler identity, lockfiles,
Cargo configuration and relevant environment. Workspace crates remain rebuilt,
CI incremental compilation stays disabled, and no Cargo target is transferred as
a test artifact. GitHub's branch scoping and eviction bound retained caches.
Compare job/step timings on cold and warm runs before claiming a speedup.

## Focused Linux browser diagnosis

After a failed device run, repeat the failing spec/project against that run's
compiled candidate instead of rerunning all gates:

```bash
gh workflow run browser-debug.yml --ref feat/my-branch \
  -f browser-run=RUN_ID -f file=turn-reminders.spec.ts \
  -f project=phone-webkit -f grep='recovery' -f repeat=5
```

Use a run from this repository with an unexpired `browser-fixture` artifact. The
manual run checks out the artifact's exact source commit and uses the same Ubuntu
24.04, Node 26 and lockfile-pinned Playwright installation as ordinary CI. It runs
only the selected case, with traces/screenshots/report retained even on failure;
it does not replace the full PR check or emit its `validation complete` result.
The `browser-debug.yml` workflow must be registered on the default branch before
GitHub permits direct dispatch. It owns read-only Actions access for replay;
main/nightly verification keeps its own permissions and checks. For local diagnosis, pass the
same spec, `--project`, `--grep` and `--repeat-each` arguments to Playwright directly.

## Visual references

Device runs always compare the condition refinement checkpoints with tracked
references under `web/atlas-ui/e2e/devices/visual/<platform>/<project>/`. Exact
pixels, viewport, theme and fixture state are preserved; interaction tests also
check focus, geometry, retained anchors and delayed transitions. References are
platform-specific. Missing or changed references fail ordinary runs, and CI
uploads actual/expected/diff images and traces for review. Local evidence lives
under `scratch/responsive-validation/browser`.

To propose Linux references deliberately, dispatch the focused runner with
`-f file=condition-refinement.spec.ts -f project=PROJECT -f repeat=1 -f capture=true`.
Use `-f project=all` to capture every project. This captures candidate files in the evidence
artifact; it never commits them or changes the ordinary gate. Inspect the rendered
states and differences against the accepted reference before copying reviewed
PNGs into Git. For macOS use the same focused command locally with
`--update-snapshots=all`. Do not refresh references to make a refactor pass.
Record source/browser/OS provenance in the visual directory README. A deliberate
CSS perturbation should fail the comparison when verifying this guard.

Follow the frontend guidelines for visual review and actual-device checks;
passing emulation does not certify a physical phone's software keyboard, browser
chrome or text-enlargement behavior.

## OpenAPI freshness

For changes to HTTP routes, wire schemas, generated output, or the generator,
run the same freshness check as the Rust CI job. Prepare the private package's
dependencies first.

```sh
npm --prefix dev-tools/openapi ci --ignore-scripts
npm --prefix dev-tools/openapi run check
```

The check compiles the Rust exporter, generates temporary files, and compares the
tracked OpenAPI document and Fetch client. Use the [generation command](../../web/atlas-ui/README.md#dtos)
to update those files. Run the freshness check explicitly alongside local
changed-path validation.

## Changed-path selection and hooks

For path-sensitive formatting or explicit full validation (the range below assumes a PR against `main`; substitute the actual PR base for integration or stacked work):

```bash
just verify-changed --staged
just verify-changed --range origin/main...HEAD --list
just verify-changed --range origin/main...HEAD --full
```

The selector prints its decisions with `--list` without running checks. Local
`--full` dispatches to the owning validation surface; install that surface's npm
dependencies explicitly first. Rust workspace builds also require the frontend
bundle: the selector prepares it before Rust checks, reusing the frontend gate’s
build when both surfaces are selected. It never installs dependencies as part of
a gate.

| Changed surface | Local full validation / PR CI coverage |
| --- | --- |
| Core Rust | Workspace gate and applicable real-app browsers. Standalone atlas-dev and native Windows storage checks follow their respective dependencies. |
| Developer-only atlas-dev Rust | Standalone developer gate; no frontend bundle or device matrix |
| Known development/validation/hook launchers | Shared tooling regressions; CI includes native Windows cancellation, without application builds |
| Browser packaging/runner scripts | Tooling regressions plus affected local browser flows; CI fixture/browser matrix |
| Frontend | Frontend gate and affected local browser flows; CI builds the real Rust fixture and runs the browser matrix, without unrelated full Rust workspace verification |
| Device browser specs/configuration | Frontend checks/bundle and affected local browser flows. CI runs the authenticated fixture and device matrix. |
| Full-corpus browser specs/configuration | Frontend static checks and Playwright discovery. Execute tests locally against a prepared Atlas server with `npm --prefix web/atlas-ui run test:e2e`. |
| macOS desktop host or bundle | Native Apple Silicon app build, host and CLI tests, and an empty-home bundled CLI smoke check. Release-only scripts select release tooling. Use the nonpublishing packaged DMG check for end-to-end release coverage. |
| Windows desktop host or installer | Native Windows x64 NSIS build, host tests, clean install, bundled CLI probe and protocol registration check. Follow the [Windows desktop smoke steps](../../desktop/README.md#windows-x64) for the native UI. |
| HTTP routes, app-model contracts, or generated client | Rust and frontend gates plus the [OpenAPI freshness check](#openapi-freshness) |
| Foundry model | Rust and source-contract generation |
| Source-contract tooling | Fixture tests and pinned generation |
| Release tooling | Tool tests, notices and installer checks; CI includes three OSes |
| Research datasets, including hash-bound Markdown | Each dataset's offline `verify.ts`, with no inference |
| Prose documentation | Diff/links/examples review; no application builds |
| Workspace release schema or migration fixture | Offline setup smoke and migration tests on all release targets |
| Embedding numerical execution | Compact compatibility probe on affected targets, including actual old/candidate document vectors and cross-version search |
| Cargo manifests/lockfile | Rust, production frontend bundle/typecheck, applicable browsers, native Windows checks, dependency advisories and embedding selection |
| npm manifests/lockfiles | Owning package checks plus dependency advisories |
| Shipped agent skill | Metadata and bundled-file coverage checks (`node scripts/validation/skill.ts`); no application build |
| Unknown paths or workflow infrastructure | All surfaces |

`--list` exposes the shared decisions: `rust`, `web`, `web-format`, `browser`,
`dev`, `source`, `release`, `research`, `skill`, `tooling` and `audit`, plus `desktop`, `windows-desktop`, `corpus`, and `fanout`. PR CI uses this
classifier, then resolves the standalone developer and Windows crate dependencies.
Changes to fan-out exercise all PR surfaces and the compact embedding and offline
workspace platform matrices.
Renames include both paths. Executable mode changes and symlink edits trigger
conservative selection. Main pushes and fresh nightly verification keep full
workspace and tooling checks, with the existing embedding and workspace-upgrade
selection for those events. The native macOS bundle and Windows installer run on selected PRs
and on manual dispatch. Nightly reuses a successful main-push run only for its
exact planned SHA and requires the completed aggregate and lockfile scan.
Otherwise it waits boundedly or verifies afresh.
The `validation complete` job rejects failed or unexpectedly skipped selected jobs;
it is the aggregate required check. Selected PR checks include the native
macOS bundle, Windows installer and dependency advisories. The native checks remain available
for manual dispatch. The Linux repository tooling and Windows checks jobs each
verify their selected steps. Rerunning either job repeats its applicable checks.
CI additionally selects native Windows checks from the transitive workspace
dependencies of storage, index and runtime (including development, build, target
and optional edges). Cargo manifests/lockfile, toolchain and unknown global inputs
retain the native gate. CLI, web and app-service changes outside that closure do
not rerun storage tests; validation tooling still requires native cancellation.
CI selection and local script stages report decisions and timings in the job summary.

`node scripts/validation/tooling.mjs` is the independently bootstrapped tooling gate:
hook/classifier smoke checks plus all maintained `scripts/*.test.mjs`, development
and validation regressions, and `scripts/validation/test-*.py`. Local full
selection appends that same exported list
to its existing session. CI invokes the bootstrap directly, so a broken validation
runner cannot accidentally skip tests of itself. Native Windows runs its dedicated
Bash-to-Node cancellation test; POSIX runs retain their existing signal checks.
Two Clippy passes retain distinct lint policies. Nextest preserves the Cargo
unit/integration/enabled example case set; doctests and normal builds remain separate checks.

`test:devices` builds the frontend for standalone local use. CI invokes Playwright
directly against the authenticated fixture artifact, without rebuilding Rust or
the frontend in each shard.
`just verify-all` validates installed Rust/frontend dependencies without rerunning
`npm ci`; use `just web-ui-install` when the lockfile or installation changes.

Tracked git hooks live in `.githooks/`:

- `pre-commit` and `pre-merge-commit`: check staged whitespace and run path-sensitive formatting checks (Rust and/or frontend). Docs-only changes need only the whitespace check.
- `commit-msg`: require a Conventional Commit subject; an optional body must be blank-line-separated.
- Run the applicable local gates explicitly before marking a PR ready for merge, reuse passing evidence for unchanged code, and require green CI on the published head before merging. CI retains Clippy, typechecking, tests, builds and platform/browser checks.

Formatting checks read files in the working tree; whitespace checks read the staged diff. Review partial staging carefully so local evidence corresponds to the committed candidate. Hooks do not replace code review or CI.

### Windows installer timing

On pull requests, `windows-desktop` selects the native installer check for
desktop host and sidecar integration, installer inputs, and shared build
configuration. Ordinary product Rust and frontend changes retain their own
checks. `desktop` selects the macOS bundle independently. Nightly packaging
checks the Windows installer with the production build profile.

The PR installer uses release optimization level 1 and runs the native host and
CLI tests and the clean-install smoke check. Its workflow caches dependencies
for the CLI and the Tauri host in separate target directories. From the same
ref, compare settings with the standalone workflow and read the two Cargo reports
in the `windows-desktop-cargo-timings-attempt-N` artifact. Compare total job time as
well, including cache restore and save.

```sh
gh workflow run windows-desktop.yml --ref REF -f cold=true
gh workflow run windows-desktop.yml --ref REF -f pr-profile=true -f cold=true
gh workflow run windows-desktop.yml --ref REF -f pr-profile=true
```

Replace `REF` with a branch or tag. Repeat the third run to measure a cache hit
after a successful cache save.

When the Windows workflow, bundle script, Rust toolchain or Cargo build inputs
change on `main`, the standalone Windows workflow runs with the PR build profile.
A successful run seeds the dependency cache that new PRs can restore.
GitHub scopes caches written by a PR to that PR. To verify sharing, compare the
cache key saved on `main` with the key restored in a fresh PR's Windows job.
If the shared entry expires, reseed it with
`gh workflow run windows-desktop.yml --ref main -f pr-profile=true`.

## Database changes

The [artifact contract](../architecture/artifact-contract.md) links to the domain
DDL for the current release checkpoint. Runtime composes the ledger and
captures a saved-state archive under storage’s exclusive migration admission.
Storage executes the SQL and backfills in one validated transaction. Append migrations above the released checkpoint and keep tests for
failed-upgrade rollback and saved-state preservation. Query-only changes can use
the supported DTO-based projection backfill. Physical schema changes alone do
not require source admission or inference.

Docs-only or instruction-only changes do not require the Rust or frontend gates unless they affect executable examples, generated output expectations, or another validated artifact. Inspect the diff and check whitespace and any changed links or examples.

## Merge readiness

The normal landing path is a reviewed GitHub PR, with applicable local gates, CI, and human acceptance reported separately. `scripts/land-worktree.sh` and `just land-worktree` directly fast-forward local `main`; they are not the normal PR workflow and require explicit authorization to use. Do not interpret a passing gate as permission to merge.
