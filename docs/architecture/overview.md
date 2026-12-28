# Architecture overview

PF2e Atlas keeps Foundry reference data and saved lists/encounters in one persistent
SQLite workspace. Product surfaces are the `atlas` CLI, the local web service launched
by `atlas web`, and the first-party agent skill installed by `atlas agent skills`.
Full builds include all three surfaces by default. CLI-only builds disable the
CLI's `web` feature, omitting the web command, transport and frontend assets while
retaining the shared runtime/app services and bundled skill (ADR0064).

Read this document first, then the [runtime architecture](./runtime.md),
[artifact contract](./artifact-contract.md), [tagging architecture](./tagging.md)
and [ADR index](./decisions/README.md) for the relevant owner.

## Crate ownership

[ADR 0071](decisions/0071-reader-dependencies.md) explains which dependencies
a focused reader build can omit and where the CLI adds them.

| Crate                 | Responsibility                                                                                                                                                                                                                                                                   |
| --------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `atlas-foundry-model` | Generated authored Foundry DTOs, admission/field retention and versioned checked snapshots. No ingest/runtime/SQLite dependency.                                                                                                                                                 |
| `atlas-record`        | Minimal source-backed record, checked embedded addressing, consumer-required borrowed source views, content interpretation/selection, progression preparation, attributed relationship policies and pure compact remaster journal interpretation over selected content, and checked spell query facts and casting-form patch semantics. Storage and presentation neutral.|
| `atlas-domain`        | Shared keys, progression decisions, effects, selection terms, typed conditions, exact reference conditions, query vocabulary, summary facts and source addresses. No SQLite or source parser ownership.                                                                                               |
| `atlas-embedding-contract` | Search profiles, pinned assets, compatible inputs, vector validation and the query provider interface. |
| `atlas-embedding` | Model acquisition, tokenization, batching and native query and document inference. |
| `atlas-ingest`        | Source filesystem loading/provenance, admission reporting, compact alias/counterpart/context preparation, explicit content/reference context, index inputs and build-time embedding execution.                                                                                   |
| `atlas-storage`       | Connection admission, bounded read/write sessions, maintenance ownership, transactional migrations and backups. No domain schema ownership.                                                                                                                                      |
| `atlas-index`         | Reference SQL schema, checked publication, prepared progression reads, incremental projections, native-vector reuse and pending inference, row readers, query catalog/bindings/discovery, parameterized filter SQL and vector queries.                                           |
| `atlas-search`        | Concrete retrieval service, strict lookup, browse, lexical/semantic/hybrid root ordering, bounded exact native-neighbor reuse, attributable witnesses, bounded remaster information, graph and Suggested variants.                                                               |
| `atlas-runtime` | Paths, workspace admission, migrations, recovery archives, reference readiness and bounded reads and writes. |
| `atlas-maintenance` | Setup, source acquisition, refresh, manual builds, reference repair, embedding seeds and desktop reference operations. |
| `atlas-local-state`   | Saved-domain SQL and session-bound lists/encounters, revision guards and versioned durable roll receipts.                                                                                                                                                                        |
| `atlas-dice`          | Bounded library-backed dice evaluation and structured outcomes; no source, persistence or UI policy.                                                                                                                                                                             |
| `atlas-app-model`     | Intentional app DTOs and generated TypeScript contracts for filters, search pages, record content, progression, lists and encounters.                                                                                                                                                         |
| `atlas-app-service`   | Cross-layer app workflows, bounded retrieval execution, catalog editor presentation, source-based product projections and local-state hydration.                                                                                                                                 |
| `atlas-web`           | Thin Axum transport over app-service and static frontend serving.                                                                                                                                                                                                                |
| `atlas-cli`           | Product grammar, terminal/JSON presentation, progress/exit behavior, web startup and agent skill installation.                                                                                                                                                                   |
| `atlas-dev`           | Private Rust source discovery/audit/artifact inspection, reproducible similarity evaluation, and development baseline orchestration. Builds independently of the web UI and Node.                                                                                                |
| `atlas-desktop-protocol` | Private subprocess messages, shared workspace-selection DTOs and versioned entity URLs shared by the CLI/runtime and Tauri desktop host. |
| `atlas-cli-support`   | Shared path/progress argument and JSON/output primitives for both Rust CLIs. No runtime/ingest policy.                                                                                                                                                                           |
| `atlas-tags`          | File-owned tag definitions/assignment DTOs and structural validation. Assessment and product filtering are deferred pending demonstrated retrieval gaps (ADR0054).                                                                                                               |
| `atlas-sqlite-vec`    | sqlite-vec registration and capability probing.                                                                                                                                                                                                                                  |

`atlas-record` uses atlas-dice's pure preparation for bounded literal damage and inline-roll
arithmetic. App-service owns random reference rolls from these prepared controls.

App-service projects explicit publication metadata into an optional legacy/remaster
edition on record summaries, including selected embedded identities. This era is
separate from compact relationship context and explicit counterpart keys. Missing
publication metadata stays absent; missing relationships do not prove that no
counterpart exists. [ADR0067](decisions/0067-remaster-relationships.md) owns this
distinction and keeps navigation separate from independently matching results.

`web/atlas-ui` renders generated app contracts with React and Ant Design. Its shared
`AtlasModal` frame owns form, browsing, document and confirmation geometry, viewport
gutters, feedback budgeting and scroll boundaries. Encounter presentation supplies
a preferred work-area element, which yields to the viewport's usable height. Destructive
confirmations render through that same frame while retaining their own pending,
retry and focus lifecycle. See the frontend guide's modal layout policy.

Private TypeScript compiler research/generation lives under `dev-tools`; Rust developer
commands do not dispatch those scripts. Product record identity remains Foundry
pack plus source ID. Embedded documents stay in one checked parent snapshot.

Reference vocabulary uses typed definition keys over the pinned system catalogs,
with one canonical definition store owned by index. Existing `TraitKey` values and
`trait:<identifier>` identities retain their public meaning. Other namespaces keep
exact source tokens or package-qualified localization keys. A definition backed by
a real record retains a checked pointer to that record; its body and vectors stay
with the record. Standalone definitions use the shared content interpreter.
Trait membership remains a specialization. Vocabulary entries do not receive
vectors or become Search candidates.
See [ADR0056](./decisions/0056-trait-reference-entities.md) and its scoped amendment.

Definition preparation coverage is separate from the physical workspace schema and
base record/trait readiness. Offline migration retains existing data; explicit
setup prepares additional definitions and atomically publishes their source,
mapping, locale and notice identities. Supplemental reference content is an approved
normalized asset captured and verified directly by ingest, with no upstream polling
or source-file reads during ordinary reference retrieval.

Contextual help retains raw property identity beside its readable label and typed
record or definition destination. App-service supplies executable property filters
for full-page associations. Advanced Filters use the ordinary field catalog and
value discovery, with Read links for values backed by useful content.

## Data flow

1. Ingest captures the source inventory and consumes checked files into bounded
   admission slices, retaining compact global resolver/collision evidence and
   developer diagnostics. `SourceBackedRecord` retains a key and
   one DTO; it does not duplicate or normalize every source field.
2. Pure record policies select content and useful facts. Ingest supplies explicit
   locale, audience and reference resolution inputs, prepares sanitized HTML and
   builds query/search/relationship inputs. Embedding independently covers selected
   explanatory prose and compact identity units.
3. Index consumes one owned prepared publication with bounded typed streams and
   selected native inputs. It reconciles changed record components in one atomic
   transaction, trusting untouched committed data. Typed construction, binding
   checks and SQL constraints establish the write contract; `atlas index validate`
   owns deep consistency checking. Saved state and stable identities survive
   publication.
   Checked snapshots are authoritative; named relational query rows,
   HTML caches, lookup evidence and lexical/vector units are rebuildable projections.
4. Runtime resolves paths and constructs bounded search sessions. Query embeddings
   are prepared before opening the consuming database snapshot.
   Ordinary reads work without the source checkout and never run ingest admission.
5. Search applies SQL eligibility before lexical/vector ranking, aggregates roots
   with attributable witnesses and reports bounded semantic coverage honestly.
6. App-service composes product views and saved-list/encounter workflows. Thin CLI
   and web transports present those views; the browser does not infer source rules
   or gameplay values from raw JSON/prose.

The artifact stores selected sanitized HTML/control caches, not RichDocument or
a second plain-text corpus. html2text formats terminal output at read time.
Precision FTS differs from semantic prose selection. GM/owner prose and DCs are
included; explicit None is excluded. Locale defaults to English at indexing and
can be overridden; changing search locale requires a rebuild. Initial display
uses the artifact locale. Macros remain developer-only; RollTables are products.

## Editing guidance

Keep entrypoints focused on module declarations, intentional re-exports and
composition. Put parsing, projection, storage and workflow logic in cohesive
named modules. Promote shared helpers only for an existing stable concern with
at least two owners; avoid generic utility modules.

Keep source DTO generation and snapshot admission in `atlas-foundry-model`.
Runtime readers decode the checked codec without admitting JSON again. Invalid
members retained by admission are explicit unavailable source values, not a
catch-all product raw-JSON fallback. Do not add a separately maintained family
schema or convert DTOs through the retired normalized AtlasRecord model.

Keep record policies storage agnostic. Add borrowed common/family views only for
actual consumers. Do not add a global embedded-node/status/content inventory to
every record. Content preparation and relationship resolution return separate
derived outputs. Authored source stays authoritative for runtime display.

Keep reference schema and SQL in index. The tracked schema is the physical source of truth;
rusqlite executes parameterized statements on the owning session. Focused SQL is appropriate
for FTS5/sqlite-vec/dynamic eligibility/validation. Query catalog metadata must
match executable bindings, never artifact-supplied SQL. CLI CEL and the structured
UI builder lower independently to the shared predicate. Do not invent another
expression parser, filter authority, per-field CLI flag set or metric EAV store.

Creature/hazard reference projections retain authored defense qualifiers beside
numeric facts. AC, HP and save notes are explanations, not modifiers inferred
from prose. Size and meaningful hardness are reference facts; focus capacity appears
only on an authored focus casting entry, and ritual DC remains separate from
ordinary spell DC. Activity frequency presents authored maximum and interval separately
from source remaining uses or saved encounter expenditure. CLI and web readers
render these shared facts; known-empty optional notes remain quiet and malformed
source values retain their unavailable state.

Body-free summaries use the indexed root Kind for spell, cantrip, focus spell,
and ritual labels. All spells groups the four choices. Each retains the spell
source family and numeric spell rank.
Ritual reference facts preserve authored primary/secondary checks and caster counts;
counteraction is a source capability, not a calculated target DC. Feat prerequisites
retain authored alternatives without eligibility evaluation. Each prerequisite is
prepared as an attributed rich field, using its source array index as the checked
field address; CLI and browser render those fields before descriptive prose. Effect reference duration
is separate from saved encounter timing: encounter/unlimited units ignore numeric
sentinels and inapplicable turn-expiry metadata, matching the pinned system policy.
These facts are projected once in app-service for CLI and shared browser readers.

For hazard primary defenses, zero maximum HP with explicit null or zero AC
omits the block. Individual null save values omit their rows. Atlas retains
the separate legacy all-zero, blank-detail save block rule.

Hazard Detection DC and Broken Threshold are bounded readouts derived from the
same displayed Stealth and maximum HP used by the reader. Encounter composition
refreshes them after participant overlays; current HP does not determine BT.
Zero maximum HP has no BT, while unavailable or invalid inputs stay explicit.
Conditional skill summaries retain the authored label and supplied modifier.
Encounter skill rows project the applicable adjustments onto both ordinary and
alternate totals and keep the original numbers in the calculation details.
Checked qualification text is available through Condition details (CLI full
detail). The GM decides when a circumstance applies. Physical base types retain
exact authored identifiers with separate readable labels. Their links open a fresh Search with
the shared `physical.base_type` equality predicate, preserving the selected search
profile. The same field applies to root and immediate embedded equipment.
Consumable reading includes meaningful intrinsic durability and After final use
facts (Consumed/Retained), without interpreting them as mutable inventory state.

Ancestry, class, deity, vehicle and army reference profiles project supplied facts
without character building or gameplay execution. Class proficiencies are initial
ranks; grants retain source levels and deity spells retain granted ranks. Verified
root links reuse record-owned identity/name resolution through bounded summary-only
search reads, without decoding linked bodies. Campaign prerequisites share the
attributed content selection used for feat prerequisites; content/v12 binds that
selection. Existing artifacts require normal republication, not a browser fallback.

Physical reference bodies use a typed subtype union for weapons, armor, shields,
containers, ammunition and kits. App-service projects existing checked source
facts, including base weapon damage and separate rune labels; it does not compute
wearer AC, effective rune damage or inventory expenditure. Kit contents retain
source order, nesting, quantities and availability without creating saved items.
Authored descriptions and tables remain intact. The record-owned shield content
policy recognizes only an exact two-row Hardness/HP/BT table whose hardness and
maximum HP match the typed facts; app-service can then omit duplicate durability
summaries. It never computes BT or suppresses conflicting source values.

App-service owns product filter grouping and editor hints shared by CLI discovery
and the web builder, including compact collection controls and short choice lists.
Product field discovery omits source UUID references and groups unit-specific
effect duration fields into one editor control. The executable artifact catalog
retains technical bindings. Applicability uses the family inventory under the
supplied filter. The browser uses the committed filter for additions. When
replacing a row under unnegated AND groups, it can request editor metadata for
the remaining conditions, preserving fixed picker restrictions. If every field
remains available, a required Kind can still narrow the menu through a second
lookup. Kind choices omit categories absent from the artifact.
The web builder presents authored ability and skill fields through Ability/Skill
entity pickers, with a skill modifier/proficiency-rank choice. Proficiency operands
use Untrained through Legendary labels. These controls retain the concrete typed
field IDs and numeric rank values in saved queries, URLs and CLI predicates;
choosing a UI family alone does not commit a predicate.
These hints reference existing catalog fields; they do not define new predicates
or aliases. Index owns contextual option eligibility and applies matching-only
enumeration before pagination, retaining selected values. Unsupported count
contexts remain browsable through count-free vocabulary.

Keep product retrieval in search. Surfaces do not open SQLite, implement ranking,
scan source clones or load models. Summary reads are body free; explicit detail
decodes one root and batches selected cache reads. Filters and key scopes apply
before KNN/FTS ranking. Search witnesses retain actual owner/field/passage addresses.
Search and discovery retain every independently matching legacy and remaster
record. Explicit reviewed counterpart mappings provide navigation and comparison;
they do not hide results. Exact record reads and saved-member hydration retain the
chosen key. Variants are separate derived suggestions.

Keep application workflows in app-service. It uses runtime/search/local-state,
not index imports or handcrafted SQL readers. Retain the bounded retrieval
executor rather than serializing all read-only web requests behind one lane.
Worker startup compares the actual opened artifact instances and complete build
contexts. Short-lived commands retain one lazy reader across composed operations.
Replaceable page and discovery reads carry an explicit app-owned execution context.
Their awaiting HTTP helper marks abandonment on drop; cooperative checks skip
queued work and later projection. Blocking work retains its permit until it
finishes. Durable mutations and their reference reads remain uncancellable.
Stored-vector Similar is a mode of the stateless search-page request, carrying its
exact record seed and canonical filters. Trait-reference searches use
complete indexed root eligibility before ordinary filtering and paging. Related availability is a bounded app-service
workflow over exact selected-owner graph reads and root-only verified suggestions,
with complete artifact-generation cache identity and truthful empty/unavailable
outcomes. It does not add a retrieval, ranking or stored-record model.

Full relationship results use typed incoming/outgoing eligibility constraints
alongside ordinary predicates and key scope. Index applies exact target and
source-contents scope before browse/FTS/vector selection; occurrence previews never
become capped neighbor-key filters. Ordinary Search returns distinct roots, while
app-service projects human selection labels and separately pageable reference
evidence. Opted-in text Search adds exact page-title targets from the reviewed
journal catalog before ordering and pagination. Each target retains its journal
key and checked page locator. Parent eligibility uses the same predicates and
record scope as the root lanes. Page targets count toward the returned rows,
while static facets and semantic coverage keep their root basis.
The browser keeps active constraints visible beside ordinary filters and never
falls back to record IDs for labels. See
[ADR0057](./decisions/0057-relationship-scoped-search.md).

App-service owns useful catalog control presentation, search pages, semantic
family presentation and hydration. Reference reads project authored facts directly;
encounters compose the existing bounded runtime overlays into one presentation.
Encounter operations select checked-source rules preparation separately from
semantic presentation for display. Composed reads reuse distinct checked
roots within one workspace snapshot while keeping participant and selected-rank
overlays independent. Spell detail, prepared controls and encounter casting
reminders resolve the selected occurrence through the same rank policy. The
encounter reader reuses the effective spell for its stat block and controls.
Local-state supplies encounter-index participant counts without
hydrating roster details.
There is no generic section/value/profile layout interpreter or second encounter
stat-block response. App-service projects checked source locators into app content
addresses. App-model owns transient DTOs without record-interpretation
dependencies. Atlas Web exports the HTTP schema from those DTOs and the
annotated Axum router. See [ADR0029](./decisions/0029-local-web-app-boundary.md#browserbackend-compatibility)
for browser compatibility.

Search-page requests include criteria, page and an optional expected artifact
generation. Mismatches require an explicit browser refresh from page1, preserving
criteria and mutable drafts. See
[ADR0049](./decisions/0049-search-lifetimes-and-pages.md).

Keep saved-domain ownership separate from reference generation within the shared
workspace. Unknown saved keys retain unavailable identity rows and
their snapshots. NPC variants/conditions are read-time participant overlays over
authored baselines. New HP uses known integral effective maxima; saved HP,
explicit overrides and edit intent survive rebuilds. Missing values stay unknown.
Encounter Damage/Heal and exact HP correction inputs are explicit revision-checked
actions interpreted by app-service; the browser sends raw integer formulas and
does not calculate persisted HP. Enter sends a signed Heal action; negative Damage
or Heal amounts reverse the operation in Rust and use its complete HP policy.
The bounded integer addition/subtraction shortcut supports parentheses and one
initial sign per grouped expression. It is not a general expression or dice engine. The HP editor saves its supplied corrections
in one guarded action, preserving omitted fields and explicit unknowns. Condition
manual-effect notes carry their exact condition ID; unrelated diagnostics remain
separate from condition cards.
`atlas-app-service::encounters::rules` is the shared owner for condition numerical,
capability, relationship and lifecycle policy. It consumes typed checked-source
facts and independent saved causes, not outgoing presentation DTOs. Scope resolves
before suppression. Reads derive maintained grants; explicit event plans perform
one-time consequences. Strikes, casting, contextual action previews and display use
this same owner. Directed detection and attitude knowledge retain provenance and
unknown/conflicting states. See [ADR0055](./decisions/0055-encounter-condition-evaluation.md).

Manual encounter trackers are independent saved countdowns. App-service owns
configurable round-length conversion and explicit turn-boundary updates; local-state
persists tracker values and non-round condition progress atomically with advancement.
Frontend controls consume those facts without inferring cooldowns from prose.

Do not implement a Foundry world/rule/macro execution engine through presentation.

Saved characters own their name, optional level and optional imported rule
reference. Parties own ordered memberships and can share the same character.
App-service copies canonical identity and level into independent encounter
participants while linking their rules directly to the character. Party removal
preserves characters. Character deletion detaches live rule references and
preserves encounter combat state. Revision checks cover both membership and the
reviewed characters.

Pathbuilder import projects feats, specials and spells into stable ability
labels and authored choices. App-service resolves names and aliases in the
reference snapshot and projects display sections. Local-state persists the
selected record keys, the GM’s override per ability, and the character’s
complete latest Pathbuilder export. The three character loaders provide the
generated Foundry character and owned items to one Rust sheet preparer. They
supply source completeness, exact occurrence links, and export-only values
alongside those types. The preparer owns section membership, base calculations,
and the available values in the shared sheet view.
The browser renders the same sheet in character pages, import review, public
pregen reading, and the encounter PC rule drawer. Public pregen reads opt in
on the full root record and use the same checked reference snapshot as the
record detail. Encounter HP editing uses the encounter's existing combat
state. See [saved-state ownership](decisions/0051-persistent-workspace.md#saved-state-ownership).

CLI character detail and party-context reads compose canonical metadata, imported
identity, selected source facts and rule links in one owner-bound snapshot.
`characters show --section` and import previews share the source decoder and
semantic section selection. Machine facts retain typed values and field availability.
The import report owns selected source presentation and before/after comparison.
Source JSON remains explicit opt-in. Reviewed imports bind exact source bytes
alongside existing generation and revision guards. Saved edits and encounter
additions retain their existing transactional and replay owners.

Encounter difficulty is an app-service projection of planned opposition, effective
source levels and typed hazard complexity against the encounter PC snapshot and
optional guarded level/count overrides. Defeated/disabled state does not change
planned XP. Missing source facts remain unavailable. The add-record footer uses a
read-only revision-guarded projection; prospective entries have no saved participant
identity. Actual addition and its preview share source/default preparation and the
same effective-level and XP owners. Suggested XP per PC is separate from encounter
budget XP: the pinned Foundry normalization is floor(XP × 4 / effective party size),
with normally zero for trivial encounters. It does not award or persist character XP.

Local-state owns complete atomic user actions and coherent aggregate reads.
Participant replacements require the revision the caller read; stale writes
receive a conflict without changing state. App-service owns pure turn selection
over the local-state transaction snapshot. Next turn checks revision and request
identity, decrements explicitly anchored durations, and retains frozen transition
context with the turn in one transaction. App-service projects separate end/start
reminders with their actor, round and saved source revision. The browser shows end
reminders over the outgoing participant, then start reminders over the incoming
participant. Closing or continuing changes no turn state or gameplay. Zero duration
retains the condition for explicit removal; unanchored durations remain table reminders. Existing-encounter mutations return
a canonical identity receipt without postcommit reference hydration; explicit
reads independently refresh presentation. See
[ADR0048](./decisions/0048-atomic-mutable-workflows.md).

Encounter detail/edit routes have one mutation owner spanning write and refresh.
Committed-write refresh failures block further edits with read-only Retry;
typed conflicts refresh current state without resubmitting the retained draft.
Save and destructive confirmation await their durable action. Background reads
preserve dirty same-entity metadata, while route changes isolate completions.

Keep CLI/web thin and frontend semantics Rust-owned. The browser uses Ant controls
and a maintained structured query builder, generated contracts and backend catalog
operators. It renders sanitized HTML and supported narrow controls, without a
Foundry parser, mechanics inference or CEL editor translation. Follow
[`web/atlas-ui/AGENTS.md`](../../web/atlas-ui/AGENTS.md) and
[frontend guidelines](../../web/atlas-ui/docs/frontend-guidelines.md).

TanStack Router owns browser route matching, generated typed destinations and
history/location subscriptions. Thin route modules compose existing feature
owners under a persistent layout. React Activity retains Search's draft/reading
state outside Search, with requests disabled; TanStack Query remains the request
and cache owner. Route schemas own accepted query state and canonicalization;
URL codecs preserve strings, repeated sort priority and exact compact reading
addresses. Search page, list-index filters and encounter archive selection are
shareable query state. Failed filter transport replaces the entry with empty,
idle Search and a dismissible notice; backend validation failures remain editable.
Browser page scrolling and bounded reader/Drawer restoration
have distinct owners. See [ADR0058](./decisions/0058-browser-routing.md).

Reuse family presentation components across detail, preview, comparison and
encounter surfaces; feature modules compose their own controls around them.
Repeated generic interactions use shared Ant-based primitives. New components
need a clear responsibility or actual reuse need, rather than creating local
copies of the same layout. [ADR0047](./decisions/0047-semantic-record-presentation.md)
defines the transient presentation boundary.

Responsive browser acceptance uses the developer-only `atlas-web`
`browser_fixture` example. It builds a small checked artifact with existing
retrieval test support, then serves the production router and app-service in
stored-vector mode with isolated local state. Structural fixture vectors do not
establish model inference or ranking quality; query assets remain unavailable.
Fixture-only dependencies and composition stay in the example/dev-dependency
boundary. Browser tests use normal APIs rather than test-only product endpoints
or fabricated readiness. Frontend guidance defines the device matrix and the
separate automated, visual-review and actual-device evidence requirements.

Architectural replacements land with every call site and matching docs updated.
The persistent workspace upgrades through one composed migration ledger. Reference
updates preserve saved domains and stable record identities; expensive inference
is reused by exact model/input identity. No legacy adapter, bridge or mixed old/new
authority is retained. See ADR0051 for workspace ownership and ADR0046 for the
source-backed reference decision.

App-service orders journal contents by Foundry page sort and groups entries by
authored title level. Empty text dividers become section headings. Sections with
their own content also have page links. A whole-journal read includes the body
of a sole page inline, retaining its checked content locators, references and
exact page destination. The journal keeps its own identity and actions. A
selected page in a multi-page journal carries the same body-free parent outline
for sibling navigation, independent of the heading outline in its content.
A distinct page title follows the authored display setting. Unavailable page
collections retain their source state, and unsupported media receives a notice.

Roll-table reference rolls are stateless and may repeat, including when a source
specifies no replacement; source drawn flags do not become saved deck history.
All matching valid ranges remain visible with an incomplete-results warning when
other rows have invalid ranges; a gap is not repaired or re-rolled automatically.

Consumable presentation treats its explicit embedded spell as a semantic Spell
association, not generic contents. Inline occurrences retain their authored target
and canonical relationship. App-service may attach a separate contextual reading
destination when the embedded spell's resolved provenance uniquely agrees with
the citation in the exact selected consumable. Conflicting, unresolved or bounded
provenance leaves the association explicit. The browser uses supplied navigation;
it never matches names, interprets casting prose or rewrites graph identity.

Product navigation uses `embedded_path`; presentation child links use `embedded`.
The bounded reader is `/api/records/embedded-reading`, and CLI selection uses
`--embedded-path`. Creature ability groups are app-service presentation metadata;
group filtering and reading order precede bounded pagination. Source activity-array
order and exact owner identities remain unchanged for runtime overlays and direct
navigation; see ADR0047. Product content addresses are `ContentLocationView`; private
source locators retain their persisted ownership vocabulary. There are no legacy
public aliases. Usage labels preserve exact source tokens for filtering and do
not infer a normalized hand-count requirement.

### Source absence in record presentation

Ingest and query facts preserve the source states defined by the
[artifact contract](artifact-contract.md#query-facts-and-eligibility). Decide
visibility in the app-service projection for the specific field and context.
Check the pinned Foundry schema and the consumer of the field. When explicit
null at a leaf of a known parent means the baseline fact is absent, project
`not_applicable` or omit the optional presentation field. Readers can then
omit its row and any section left without content.

Keep the field's unavailable state when a parent is unavailable or a required
fact is missing, null, or invalid. Preserve meaningful zero, false, and empty
values. Apply a default only where the owning policy establishes the default
for that context. In a form or heightening patch, preserve an explicit null
that clears an inherited value. Reading and runtime can use different rules
for the same source field. A hazard with null Stealth has no authored Stealth
or Detection DC to display, while Foundry uses a separate initiative default.
