# ADR 0029: Local Web App Boundary

## Status

Accepted.

[ADR0064](0064-optional-web-distribution.md) makes web hosting an optional CLI
build feature, enabled by default. The web/app ownership and compatibility
contract below applies to full builds.

The app-layer ownership and pooled web execution decision remain current.
ADR0046 replaces capability-trait retrieval with the concrete search service;
[ADR0049](./0049-search-lifetimes-and-pages.md) supersedes result-window state and
per-call command opens with stateless pages and coherent reader lifetimes.
[ADR0051](./0051-persistent-workspace.md) supersedes retained readers with bounded
workspace sessions. Current runtime and command capabilities are described in
[the runtime architecture](../runtime.md#retrieval-and-application-workflows).

## Context

PF2e Atlas is adding a local interactive web surface on top of the existing Rust search/runtime stack. The web UI needs TypeScript DTOs, HTTP routes, long-lived search/result-window state, and record detail loading, but it should not duplicate CLI internals or leak SQLite/index ownership into the app layer.

The CLI has an explicit no-query-inference capability for short-lived commands,
including stored-vector Similar. Interactive web execution retains pooled,
query-capable execution; it does not automatically fall back to this command mode.

## Decision

Add three app-layer crates:

- `atlas-app-model` for app DTOs, serde contracts, app error codes, readiness views, basic filter state, result-window contracts, record view wrappers.
- `atlas-app-service` for native workflow orchestration over `atlas-runtime` and `atlas-search`; the web service uses it as a long-lived pooled service, while short-lived local CLI clients may choose explicit on-demand modes.
- `atlas-web` for the Axum local HTTP surface, its OpenAPI contract, and embedded frontend assets.

Add `web/atlas-ui` as the TypeScript/React frontend package. It consumes generated app DTOs through a local aggregation file, uses an Orval-generated HTTP client over `/api/*` with an Atlas Fetch transport, and renders the search-to-detail workflow with the selected Ant Design component library.

`atlas web` starts the local service from the CLI. `atlas-web` serves the built
frontend as embedded static assets while reserving `/api/*` for app-service JSON
routes. App-service starts a bounded pool sharing one resolved runtime. Each job
opens a bounded workspace session. Runtime resolution, reference readiness and query
inference retain their own error boundaries; worker startup only creates threads.

Short-lived CLI clients select `OnDemandNoQueryInference` for record/list/filter/graph
reads and stored-vector Similar, or `OnDemandEmbeddings` when text queries need
inference. These are explicit construction capabilities, with no automatic fallback
for `atlas web`. Stored vectors and part inventory remain available without query assets.

`atlas-app-service` must not import or assemble `atlas-index` internals. It adapts app DTOs into `atlas-search` request types and uses narrow retrieval capability traits where practical.

The app-service handle is cloneable for Axum request handlers, but it must not funnel all frontend requests through one unbounded synchronous lane. Shared mutable UI workflow state, such as result-window metadata, stays guarded by explicit app-service synchronization, while retrieval work is submitted to the bounded worker pool and rejected with a retryable busy error when the queue is full.

The annotated HTTP handlers and Rust DTO schemas own the browser contract.
Orval generates Fetch operations and TypeScript models from the exported document.
The frontend uses the generated wire types directly. JSON integers travel as
numbers, and the API boundary checks safe integer bounds in both directions.
The URL supplies resource targets for path-addressed edits and queries. Handlers
pass the target and command to the service separately. The CLI supplies the same
targets directly. Commands carry operation intent and preconditions. Views carry
projected facts and any reusable value needed for a subsequent operation, such
as an authored roll offer or a prepared damage draft.

Request schemas account for what Serde accepts, including omissions and explicit
nulls. Response schemas account for what Serde emits. When a value travels in
both directions and the shapes differ, declare its emitted shape on the Rust
type and record the input differences in `atlas-web/src/schema_directions.rs`.
The export uses separate component names for these shapes and fails if a rule
names a missing or unreachable component or a missing field. See the
[frontend contribution workflow](../../../web/atlas-ui/README.md) for regeneration
and freshness commands.

## Managed local service

The web-enabled CLI launches or attaches to one backend per canonical workspace.
Each foreground launcher holds a mutually authenticated loopback control
connection. Browser tabs use the embedded same-origin HTTP application and carry
no lifecycle credentials. An owner-only discovery file publishes the ready
endpoint and instance credential. Discovery uses the installed Atlas data
directory independently of the selected workspace. The launcher passes its
canonical database path to the worker. A workspace file lock prevents duplicate
backends, and control connection loss handles launcher crashes. The backend
drains accepted work within a bounded interval after the last owner leaves.
A required workspace format upgrade acquires the same service lock before
changing a supported predecessor. Ordinary startup checks without upgrading.

Once the workspace is ready, the backend warms the active profile through the
same retained inference session used by search. Compatible web-enabled CLI
semantic and hybrid requests can borrow that service through the existing search
route. The CLI still performs direct search when discovery or compatibility
fails before dispatch. CLI-only builds use direct execution. Browser Host and
Origin checks and native instance authentication are independent of the
generated API compatibility fingerprint.

## macOS desktop host

The Tauri host on macOS and Windows bundles the matching Atlas CLI and uses the managed web
launcher to hold a single service lease for all desktop windows. The host owns
a pipe whose closure ends the launcher even during startup. The launcher
authenticates the worker and checks the API contract before returning a
versioned endpoint and workspace identity to the host. Foreground
`atlas web` sessions hold independent leases. The served product uses the
same origin and API as the browser. Browser clients read readiness through
the shared API.

The desktop host reserves one startup attempt and publishes the verified
lease only while that attempt is current. An exit must match both the
attempt and the process. During install handoff keep the current lease
until the switch is saved and reconcile any exit during that wait. Close
pipes and wait for children outside the slot lock. Quit rejects late starts.

The bundled setup page reads a versioned, source-free readiness report and invokes
the existing CLI setup path after an explicit user action. Progress comes from
runtime events, and the runtime continues to own setup exclusion, workspace
maintenance and published state. The bundled document submits startup work through an idempotent, document-scoped
admission request. The host reports progress and authorizes the exact verified
destination through targeted events. The bundled document drains its outstanding
IPC replies before navigating, so replacing that document cannot cause the
launch or prepare command to replay. The host admits the matching navigation and
waits for the product shell to render.
The host retains the requested destination and returns to setup with a retry
action if the initial render fails. Retry uses the published workspace.
Fresh managed setup opens the primary window on a verified keyword publication
receipt from the setup child. The child continues semantic preparation under
the same setup guard. Desktop Settings and the workspace toolbar subscribe
to the host's setup and update snapshot. The host validates the WebView,
loopback origin, service instance, current document attachment and job on each
action. The desktop product document registry owns attachment, token rotation,
capabilities and pending Settings intent. Staged setup uses that registry and
owns the reference status it sends to attached documents. Product documents
disallow child frames. Settings displays stored
reference metadata and the bundled source pin. The bundled setup child checks
the offered workspace identity, published generation and requested
configuration under setup and publication ownership before updating the
current-format workspace. The host owns one active setup job across all windows
and setup entry points. A staged command checks the workspace selection before
claiming the job. The same job owns cancellation and the child pipe until
completion. The host reconciles the committed generation after it ends. A generation change tells
mounted product views to refresh reference queries in place. Asset repairs
with the same generation refresh readiness. The bundled surface handles first
launch, workspace upgrades and recovery. Terminal access remains available
from the native menu during bootstrap. After attachment, Settings offers
command linking on macOS and the bundled PowerShell command on Windows.
The shared managed worker can warm the model on first attachment or after
receiving an authenticated publication notification without adding a lease.

Application updates are owned by the desktop host. An authenticated product
Settings document can request a fresh check of the installed channel, read the
offered version, and request its installation. Manual and background checks
share the host's discovery and offer state. The host pins the candidate to its
tagged GitHub release, and verifies its full version against the package signature
before releasing its launcher lease. Tauri replaces the application and its
bundled CLI together. Workspace readiness and setup continue through the
bundled CLI after restart.

The host refreshes one display snapshot of workspace selection through the
bundled CLI on a blocking worker. Product attachment, opening Updates,
selection changes and existing update checks request the refresh. A burst of
requests shares the active read. A change to the selection or pinned workspace
invalidates an older result and queues a fresh read. Setup and download
progress reuse the displayed selection. If a read fails, the host withholds
selection-derived offers and channel information while continuing to deliver
setup and active install progress. If an update check detects a workspace
selection change, an older display probe cannot republish its sampled state.
Installer handoff suspends display probes and waits for the running probe to
finish on the installer worker before replacing the bundled CLI. Actions still
freshly verify workspace selection and signed update identity.

Native Atlas URLs encode a typed entity identity in a versioned path independent
of the local service address. The desktop host and CLI share the codec, including
legacy v1 record URLs. The host projects each identity onto the existing web
detail route. Saved lists and encounters use stable keys and existing owner-scoped
reads. The entity header supplies the current identity and title to its copy
action. The native host checks the attached product document before writing the
clipboard. Browsers copy the corresponding HTTP(S) detail URL.

macOS uses AppKit window groups for workspaces and a single modeless Settings
window outside those groups. The host remembers the selected Settings pane.
Workspace links and copy-link commands target workspace documents. Windows
keeps one Settings tab per window, with its own internal route and a return
tab. The frontend mounts Settings independently of gameplay routes. The
internal Settings routes are valid in tab snapshots. Native entity links
continue to use the entity codec. The Windows tabs implementation uses one WebView2
per product window and forwards protocol activations to the existing host
process. Each Windows tab has a window-independent identity and a TanStack
memory history over the shared route tree. The React tab shell owns live tab
state. The host validates tab snapshots against the attached product document
and uses them for native commands and acknowledged protocol-link delivery.
Both platforms use the same workspace service lease.

Desktop workspace navigation uses the selected tab's existing history. On
Windows the native View menu targets a verified tab activation in the React
shell. On macOS each native WebView owns its back/forward list and gestures.
Atlas paints the native window and WebKit's overscroll area separately from the
opaque page so WebKit can record the themed canvas with each swipe image. The
native opening canvas covers the provisional WebView until the themed document
has painted. WebKit can use the recorded color when a preview image is absent.
The host bounds traversal to the attached product document and leaves WebKit
gesture snapshot recording enabled after the matching renderer attaches.
While a traversal is pending, the host admits a return only after the Router
explicitly requests rollback for that traversal. The host returns to the
original native history entry once. The renderer waits for the actual return
before committing intervening history writes. A committed in-app navigation can
supersede a draft decision while it is still pending. The injected macOS history
revision gates attachment to this local IPC contract so a reused worker with a
different renderer revision leaves native history disabled. The desktop
attachment exposes the history controls in the workspace header.

## Browser/backend compatibility

Progression projects the same prepared decisions into browser and CLI JSON.
Protocol revision 49 adds scheduled feat choices to class advancement, a
Feats finder category and grouped and toggle inputs. The class Graph can
send lightweight schedule links without expanding their membership. A
resolved scheduled step binds the selected member to that exact pick.
When a later archetype feat is selected the service also supplies its
archetype provider and matching offer. An older client cannot verify
this distinction and must reload with the matching backend.

Protocol revision 48 interprets a browsable multi-slot feat offer as
separate destinations. It also removes `direct_choice`. Follow the scoped
link in `choices` and read the choice overview and subsequent choice
pages even for a source with a single shared decision. The record's
`direct_options` read is reserved for local alternatives, initial feat
offers. Immediate spell selections use their qualified spell lists.
Checked answer rows identify their supplying offer, including independent
slots from a single source. A path edit can return an ordinary pool when a
maximum widens past the offer. The response envelope echoes the request
scope and the returned context identifies the resulting visit. Only
projected inputs accept manual answers. A stale link that relies on a
retired manual answer uses the existing unavailable-path response.

Protocol revision 47 ranks exact companion subjects alongside matching records
in the Progression finder. The browser requests immediate companion relations
and browsable ancestry choices. Record clients can still request the complete
companion directory and expanded selectable feats.

Protocol revision 46 uses the domain grant, its ordered steps and the same
effect variants for complete decisions and focused links. The server resolves
shared prompt definitions for the selected grants. A focused rank binds the
selected member and its guards. An award carries its receipt, including any
earlier choice. Receipt proof stays private. Prerequisite leaves and access
selections use the same typed operands as qualification. Labels, source links
and ordered starting skill groups remain part of the response. A grant block
identifier describes coverage in the current response only. A client keeps
a focused connection visible even if it has no matching block.

The web transport owns a compatibility check independent of workspace readiness.
`GET /api/compatibility` responds without opening a database or using an app-service
worker. The browser completes this check before mounting feature components. Missing
support in an older server, or a different contract, blocks feature requests.
An installed frontend automatically reloads the current URL once during startup.
A session-storage marker is written before reloading and cleared only after a
successful handshake. A persistent mismatch or unavailable storage leaves a manual
Reload page action. Development/Vite frontends show a backend/proxy diagnostic and
Retry instead of automatically reloading a pair that cannot repair itself.

`crates/atlas-web/api-contract.json` owns an explicit positive `protocol_revision`.
The annotated Axum router exports `crates/atlas-web/openapi.json` and Orval
generates the browser HTTP client from it. Vite and Rust hash the OpenAPI
document as UTF-8 with CRLF normalized to LF, prefixed with
`atlas-web-openapi`, NUL, the decimal protocol revision and NUL. The identifier
is `atlas-web-v3-<sha256>`. The Rust and TypeScript tests use the same known
vector. OpenAPI description and formatting changes can change the identifier
even when the request and response shapes agree.

Increment the revision when browser-visible behavior changes without a
corresponding OpenAPI change. Examples include changed request interpretation,
defaults, or error behavior. Keep focused Serde and transport regressions
alongside the generated artifact freshness checks.

Revision 50 pairs the browser and backend for corrected encounter retry
and saved-list edit behavior. A matching concurrent retry can return the
committed receipt, and edits to restored signed positions can succeed.
The wire shapes and workspace schema stay unchanged. Reload an older tab
to use the matching frontend.

This identifies a declared wire contract, not semantic equivalence or exact build
identity. Revision discipline and behavioral review are necessary; the guard does
not automatically inspect arbitrary Rust logic for protocol changes. Commit,
platform and executable/UI checksums remain separate artifact provenance. The API
identifier does not depend on the Git commit, checkout path, platform, UI styles,
or build profile.

Vite embeds the expected identifier in the browser bundle and writes
`dist/api-contract.txt`. The Rust build rejects a missing or mismatched bundle
identifier before embedding it. Vite watches only the protocol metadata and
OpenAPI document for compatibility-triggered restarts.
This catches incompatible dist output and a Vite frontend pointed at an
incompatible backend. The separate frontend build receipt establishes freshness;
a compatible frozen backend may still run older implementation code.

The browser sends `x-atlas-api-contract` on every API request; transport middleware
returns HTTP 409 before executing an advertised incompatible request, including
mutations. Every API response carries the backend identifier and `no-store`.
The browser checks the header before interpreting successful DTOs or a conflict.
Non-browser clients may omit the request header. This is a local compatibility
guard, not authentication or database-generation validation. Existing source and
revision checks still apply independently.

The service derives build choices and counts from the browser read. Search
evidence can skip the choice domain on an unscoped visit. The ancestry
directory includes counts. CLI reads retain their own projection and budget.
A choice uses the subject endpoint for its overview and independent pages
of sources and options. A fact uses a requirement read. A returned
`visit_scope` belongs to that visit and travels with its continuation,
history entry and copied URL. The server checks the binding against the
active reference. A client must never recover an unavailable restriction by
silently opening the unscoped subject. Explicit general visits clear it.
The same bound choice or requirement overview serves both views. A Graph
connection slice and a visit restriction are independent. A record's first
unsliced Graph page carries decisions for that direction. The ordinary
connection cursor never advances a choice collection.

A pool has a canonical key independent of the offer that opens it. A
spell list retains its requirement key and editable Search action. Both
use the choice overview, member and source paging contract. A checked
multi-pool selector uses a choice subject with an opaque key. Record links
carry the offers. The path context supplies controls and typed navigation
exits, a collection marker and one level selection. A source can identify
an authored feature, an intervening choice and its answer. A comparison
targets a different offer and cannot serve as evidence for the current one. A comparison
row retains its Read destination and can carry separate `actions`. Each
action binds one progression destination and occurrence to its applicable
conditions and count. Draw and navigation use that same destination.

Within a generation, the service can issue a `step` with opaque comparison
keys for a selection purpose, effective pool and provider occurrence.
The `proposition` on a fact link identifies its meaning and bound member.
These keys serve display comparisons only. Keep the original subjects and
visit scopes for reads, even after two paths converge. A `choice_members`
read checks up to 72 distinct record keys against one offer before applying
a browsing level filter. It echoes the requested keys and returns matching rows
without a continuation. The browser must check the generation, visit,
request and offer before attaching that support. Verify the checked
provider and slot on later pages against the first page. A grouped trace
without an active supplier carries no provider authority. A subject's `related`
links open other views without adding a progression relationship.

`path_context` accepts the current subject and an optional edit. The
request key must match the subject. The response echoes the requested
scope. The nested context supplies the resolved destination and scope to
prepare before switching. A picker uses `input_options` with its own query
and offset. It never changes a visit. These reads check the generation
and validate canonical bindings, roles and membership on the server.
The browser stores no authority to infer a grant. The generated contract
fingerprint covers the new variants and fields. No workspace state is
written by exploring a path.

Standalone and embedded Progression share the same subject reads. A record
List requests a generation-bound Overview with `list_page`, a header and
reverse ancestry evidence. The same admitted record and binding supply the
List family details. Embedded summaries and CLI reads omit those details.
An outgoing Graph access occurrence carries any provider-specific section
heading. A focused contribution identifies its provider and decision field
directly. Decision and group IDs are opaque. The browser may start the
focused read alongside a known root and must admit the root first.

For visible graph cards, `POST /api/progression/graph-directions` accepts
`artifact_generation` and up to 32 distinct `visits`. Each visit identifies
a `record_key` and its optional opaque `visit_scope`. Echo these addresses in
request order. The [shared read](../runtime.md) verifies each binding. The
browser compares the returned occurrences with the current drawing because
the same visit can have different connections left to draw.

A missing record or rejected binding omits `evidence` for that visit.
Malformed requests and duplicate addresses fail the batch. Within verified evidence, an
omitted family means its first page was incomplete. A present family covers
the first page, including an empty one. Graph connections and nested
`direct_options` have independent `next_offset` values. Omit entire families
when the batch reaches its work or byte limit. A stale generation or a
cancelled read fails the batch. Keep these results separate from full
record pages, which own inspection and edits.

Use `list_page` for List reads that support it, including continuations.
Respect the returned `next_offset` and keep optional connection failures
local. List requests later pages automatically for the active selection.
Live collection visits filter by offered levels for archetype offers and
printed levels for class feats. GraphRoot supplies prerequisite branch
evidence. A tree with fewer than two comparable facts returns an empty branch
list. Focused trees can still match inherited facts. An omitted branch supplies
no proof of overlap. Only the service marks mandatory leaves as `shareable`.
CLI requests default to ordinary reads without this evidence. Both
record graphs use the focused Graph root for the header and prerequisite tree.
The incoming Records page uses a separate scoped read and can recover
independently. Opening the reader loads record detail and uses its own
presentation contract.

A spell pool’s `spell_search` action carries an editable predicate.
A spell list is a shared Progression subject. Its own `spell_search`
action opens the base list from the subject or the selected graph node.
Both use the same predicates as the class reader. Only verified named
awards have record destinations. The class advancement
and the bound feature expose the same `casting` projection. Scoped feature
reads include it on the first outgoing Outcomes page. The class uses its
existing advancement view. A schedule adds no drawable rows.

The casting projection pairs each journal table with a typed track.
Each level identifies changes to cantrip and rank totals in table order.
The table remains the source of the displayed totals. Each footnote
identifies the first level it applies to.
A spell offer can identify its applicable track, pick count and rank label.
Match the checked provider and track before placing the offer on the
schedule. Keep unplaced and conditional rules distinct. The generated
contract identifier covers these additional fields and requires a matching
client and service. Existing saved data and visit tokens are unaffected.

Protocol 55 distinguishes the operation on a spell allowance from a
benefit for a specific spell. Use the generated alternatives for each
operation. A choice can offer several ranks or several results under a
single allowance. A grant can also change capacity without a choice.
Build the service and client together. If a previous visit no longer
resolves, reopen its provider and choose the path again.

Protocol 54 coordinates spell selection amounts, earlier-choice dependencies,
rank-specific Search and acquisition display identities. Reopen a stale
Progression visit at its source. A copied ordinary Search filter still has
the same meaning.

Protocol 53 hands a spell choice to Search as ordinary editable filters.
The user can remove every filter. The dedicated `spell_offer` request and
`?offer=` link are invalid, even alongside a valid filter. Reopen the
choice in Progression for a fresh link. Progression keeps visit identities
for its own scoped reads. Back returns through the originating history entry.
Build the client and service together and reload open tabs.

The progression subject endpoint distinguishes two prerequisite reads.
`spell_paths` requires a checked spell choice. `tradition_spell_paths`
takes a canonical, indexed spell-list key and requires an omitted
`visit_scope`. Explicit null is invalid for this read. Both return
`spell_paths` with per-spell rank or cantrip identity, named dependents
and their complete requirements. An invalid offer cannot broaden into
a tradition lookup. The unscoped read creates no choice actions.

The generic spellcasting capability keys group effects by tradition.
These effects can change slots, grant an innate spell or add a book
entry. They do not imply the same qualification. Both Finder modes request
`omit_spellcasting_indexes` on search so the service excludes those
keys before paging. An overview marked `spellcasting_index` provides
recovery for old links. Source effects, scoped spell choices, spell
lists and casting requirements stay distinct.

For Graph, `SpellOfferView.graph` describes a browsable rank bound to
an actual source occurrence. Recheck that rank and source on every
visit. The book rank narrows a range to a printed rank. A learned rank
can still include lower printed ranks. Keep the original allowance and
evidence. Compare compatible sources at that rank before paging. Old
visits without this restriction retain their full scope. The onward
count covers distinct relevant spells, while the offer count covers
the entire scoped Search. Neither measures remaining picks.

An offer can include a short `casting_branch` label to distinguish choices
with the same count, tradition and rank. Use the offer identity when
switching between them. For instance, a Cathartic Mage can explore a
prepared caster’s extra daily cantrip or a spontaneous caster’s repertoire
addition. The trigger, mode and conditions on the rule carry that distinction
independently of the label.

Outgoing List and Graph record reads can include `presentation.spell_placement`
on spell advancements. The service classifies prepared facts for display
without changing the effect, its address or its evidence. A reference-only
instruction remains available for explicit visits. Independent learning can
link to the published activity only when the current generation confirms
both permission and success on that activity. Missing proof omits the
optional link. No declaration lookup or acquisition edge is needed at
read time. Graph also uses placement to avoid repeating acquisitions already
represented by a ranked choice. CLI retains the underlying effects.

Scoped `spell_paths` requests with `list_order` and the unscoped
`tradition_spell_paths` read order cantrips before ranked spells.
The service can identify a plain casting leaf by `casting_path` in the
complete dependent requirement tree. List can show the leaf once and
label the other mandatory leaves **Also requires**. With no match path,
show the original expression. Both request flags default to false on
omission and reject null. The generated API identifier pairs these
changes with the browser. Persisted visits, the workspace schema and
the explicit protocol revision remain unchanged.

Browser native ancestry links carry the pool name in the ancestry mechanism.
Keep distinct pools and notes visible and retain the full pool name in connection
details. CLI reads keep the existing pool note. The Finder directory supplies
a separate archetype feat title only when the ordinary dedication name would
lose information.

Progression consumers read tagged requirement bodies and complete access
occurrences. Scoped Graph links also admit relationships such as references
and rank increases. Keep these distinct from acquisition when changing the
wire types. One occurrence may have several declaration witnesses. Preserve
them when projecting an award in either direction. Keep choice operands,
guarded alternatives and route levels typed so consumers never need to parse
labels or opaque keys. Regenerate the HTTP client, update the CLI and
exercise the focused reads together.

Protocol revision 44 uses the same access page for ancestry and other
pools, including the overview preview. Read `pool` for identity and `page`
for entries. Overview, Pool, FeatGroups, AvailableThrough, AccessProviders
and AncestryRoutes default to `requirements.kind = omitted` on embedded rows.
Set `include_entry_requirements` on the read to receive `included` with a
tree, witnesses and any condensable match. An empty tree is a complete answer.
Keep this flag in the query key and every continuation, independently of page
size and ancestry evidence. A selected muse uses a `class_option` condition
with selector `bard_muse`.

The [runtime description](../runtime.md) covers the identity and evidence
each read preserves.

Participant PATCH permits an explicit Elite or Weak variant only for creatures.
On a legacy hazard or PC, omitting the variant preserves it and an explicit
Normal repairs it while preserving HP values and origin. These request checks
also run for clients that omit the compatibility header.

The startup check is cached for this loaded frontend. Ordinary background connection
failures must not unmount the app and discard editor drafts. Later API requests
continue to advertise/check the fingerprint. A detected mismatch becomes sticky in
the shared API client and stops subsequent feature requests. AppShell subscribes to
this failure and offers Reload page while keeping the existing page and editor
drafts mounted. No automatic reload or mutation replay occurs during use. Supported
backends reject incompatible requests before executing mutations; the startup
handshake detects legacy servers without that guard. This cannot make a legacy
server enforce the new request header after an in-flight backend replacement.

HTML remains `no-cache` so page loads validate the entry document. Content-hashed
JavaScript/CSS/font assets retain long-lived immutable caching; recovery does not
clear browser storage or require a cache purge.

A saved encounter's record-addition preview returns the reference generation
that supplied its difficulty. The browser submits that generation and the
reviewed encounter revision with the write. A confirmed conflict refreshes
the preview while preserving the draft. An uncertain response retries the
original request ID, guards and addition.

## Browser error presentation

The thin API client preserves structured app errors and diagnostic messages. Browser
presentation does not render these messages verbatim: the shared feedback owner
selects reviewed task-specific copy from error codes, with safe fallbacks. This
keeps the diagnostic contract useful without exposing SQL, paths, response bodies
or decoding internals. Detailed product rules and examples live in the
[frontend error policy](../../../web/atlas-ui/docs/frontend-guidelines.md#error-feedback-and-recovery).

Transport outages have a distinct browser error type. The root QueryClient reports
read failure only after bounded retries, and reports failed writes without replay.
AppShell owns connection/reference availability and the compatibility notice.
The shared feedback host moves this single notice into the active modal or drawer
so recovery stays reachable inside its focus boundary. Shared Atlas overlay
compositions preserve Ant behavior and release their host when closed. Local
feedback suppresses that classified shared read failure, while independent task
failures and unconfirmed write outcomes remain local and visible. A successful read clears connection status; a ready readiness response clears
reference unavailability. The QueryClient invalidates failed reads only, refreshing
active reads without replaying mutations. App error responses such as a busy
service or unavailable model remain distinct from transport outages.

These presentation decisions do not change Rust error codes, operation ownership,
transaction/receipt semantics, revision guards or the wire compatibility contract.
Browser recovery preserves mounted drafts and distinguishes a failed action,
an unconfirmed write and a successful save whose follow-up read failed.

## Consequences

- Web and future TUI workflows share Rust app contracts and service semantics without forcing the web frontend into WASM.
- TypeScript contracts are generated from Rust DTOs, reducing duplicate frontend interface maintenance.
- The app-service boundary stays native-only and does not need WASM compatibility.
- Web retains pooled query-capable execution. Short-lived CLI clients may explicitly
  prohibit query inference while retaining model-free operations; web never
  automatically adopts that command capability.
- Vite remains the frontend development server and build tool. Normal installed `atlas web` usage does not require Node at runtime because the built frontend is embedded into `atlas-web`; during prototyping, contributors may still run `web/atlas-ui` through Vite and proxy API calls to the local Axum service for hot reload.
- Component-library choice remains a frontend implementation detail above the app-service boundary. The prototype compared Ant Design and Mantine against the same app workflow, then selected Ant Design for the current web UI.
