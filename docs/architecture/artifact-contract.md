# Artifact contract

Reference data and saved state share one persistent SQLite workspace.
`atlas-index` owns checked source snapshots and derived reference tables;
`atlas-local-state` owns lists, encounters and their durable actions.
`atlas-storage` owns admission, transactions and migration execution, while
runtime composes one schema history. Normal reference publication preserves the
workspace file and saved rows. [ADR0051](./decisions/0051-persistent-workspace.md)
defines these ownership and lifetime boundaries.

Developer baseline snapshots use `atlas-storage` admission and SQLite backup,
including committed WAL data. Seed installation accepts only an absent workspace
without orphan SQLite sidecars, verifies a staged clone/copy, and publishes without
replacing an existing path. It preserves workspace identity and all saved state.
`atlas-dev` owns manifests and provenance receipts, not SQL or migration policy.

Explicit `atlas index rebuild` recovery requires a current-schema workspace and
an authenticated migration ledger. It may read saved repair configuration while
normal admission is closed by a maintenance marker. It stages fresh source
preparation and numerical results privately, then rechecks workspace identity,
revision and ledger under exclusive admission. The repair replaces only generated
data and deeply validates the candidate. The single publication commit advances
the reference revision, clears maintenance and persists any source overrides.

## Identity and versions

Record identity is the Foundry pack and source `_id`, serialized as `pack:id`.
Readable route slugs may accompany that identity. They do not introduce another
public identity scheme. Internal `record_identity` rows survive source removal;
saved foreign keys reference that stable registry with restrictive deletion. Embedded documents stay in their parent snapshot, including
customized copies of canonical Items. Checked owner chains use unique source IDs
where available and snapshot-local positions otherwise. Snapshot-local owners
must not reconcile saved state across rebuilds.
Product navigation using snapshot-local positions carries the source fingerprint;
detail rejects missing or stale generation context for those explicit addresses.

Workspace migration 25 adds closed SQL constraints and strict decoding for saved
encounter enums. Current-turn participants and participant-owned consequences,
boundary claims and application markers must belong to the same encounter through
composite foreign keys.
Current-turn checking is deferred; participant removal clears its pointer before
deletion. Consumed application markers retain nullable or historical condition
IDs independently of a live condition row. Saved-state reconstruction fails
atomically on invalid history or nonempty retired adjustment data. It retains
configured round length, timed condition progress, manual trackers and saved
baseline/outgoing payloads. The
[workspace decision](decisions/0051-persistent-workspace.md#saved-domain-integrity)
owns its preflight and preservation contract.

The reference format, checked snapshot codec, preparation policies and query
catalog have separate version identities. `artifact_context` contains the typed,
hashed active build context. SQLite `user_version` instead tracks the shared
physical migration ledger composed by runtime.
The source artifact format is not the workspace schema version.

Opening a reference checks that the executable catalog initializes and that
its version and fingerprint match the publication. Listing fields explicitly
exports the catalog. Routine opens can use the version and fingerprint without
constructing a public copy of every field.

Source reuse authenticates and decodes the stored context once per read session.
Classification and passage layout checks in that session share the result.
Each new batch checks workspace identity, reference revision and the actual
stored JSON digest before comparing the canonical build context. Formatting
alone can change the stored digest while leaving the canonical identity intact.
Layout reads also check physical profile storage. A fresh reference repair
starts without reuse.

Workspace migration 11 expands encounter boundary claims to admit receipt-only
persistent-damage/recovery preparation. It copies every existing claim into the
replacement constrained table. Reference rows, saved conditions, HP and prior
receipts remain unchanged; preparation outcomes use the existing versioned receipt
envelope.
Workspace migration 12 adds nullable versioned participant turn-resource state.
Existing allocations remain unknown; it does not synthesize past actions or reaction
expenditure. Saved HP, conditions, parties, reference rows and prior receipts remain
unchanged. Old outgoing snapshots omit this field and decode as an unknown allocation.
App-service owns allocation/spending policy; local-state persists it with the same
atomic revision, receipt and boundary protections as other encounter events.
Workspace migration 13 allows a condition application marker to omit its source
row ID when the application is consumed before insertion. It preserves existing
markers, including those whose source was removed, and all saved state and receipts.
The application identity remains claimed without creating an inactive condition.

Workspace migration 16 adds participant-owned ability-state rows for authored
switches, finite choices and limited-use expenditure. Values use the existing
versioned saved-state codec. Stable owner/rule slots and an optional versioned
declaration identity bind values to supported ability semantics. App-service
ignores legacy or mismatched bindings and uses current authored defaults; it
retains valid bindings across unrelated reference or label changes. The whole-source
fingerprint remains command-navigation provenance, not the saved-value validity
test. Missing declaration identities decode as absent in existing live, baseline
and outgoing snapshots without changing the receipt envelope or released SQL
migrations. Derived conditions remain reads, rather than
materialized saved condition rows. Existing reference data, HP, saved conditions,
action stock and receipts are preserved.

Workspace migration 17 removes obsolete display-only strike rows identified by
both the strike request and strike receipt discriminators in
`encounter_roll_receipts`. Initiative receipts, encounter event/preparation
receipts, boundary claims and all saved gameplay state remain unchanged. New
display-only strike rolls perform no writes; the latest result lives only in
browser component memory.

Workspace migration 18 adds named reference query columns for supplied ability
modifiers, NPC skill modifiers, character skill ranks, hazard Stealth and physical
combat facts. Migration 19 adds the shared physical base-type identifier and its
availability state. Query catalog v8 and authored-query/v5 refresh these projections
from checked snapshots through the existing component upgrade. Saved rows and
embedding inputs/vectors are preserved; no source re-ingest or inference is
required for this projection-only upgrade. Missing, null, invalid and
inapplicable values remain distinct rather than receiving template defaults.

Workspace migration 20 adds the index-owned logical section and role projection;
its typed backfill reuses checked snapshots without changing native vectors.
Workspace migration 21 adds Core eligibility metadata. The separately versioned
Core projection is published from checked snapshots as one reference generation,
without source access, inference or changed lexical coverage.

Workspace migration 22 adds versioned participant creation gameplay baselines and
recovery request identities. Historical participants have no baseline: migration
never treats their current damaged/spent state as creation facts. Local-state
captures final creation HP after source-condition initialization and persists
reset/rest replacements under one encounter revision guard and savepoint. Names,
notes, assigned levels, sides, roster dimming and roster positions are retained.

Workspace migration 28 reconstructs section-backed lexical and semantic metadata
with canonical section references, retaining compatible unit/location IDs, FTS
postings and native bytes. Whole extents come from checked source/prepared
selection, including prose without headings or vectors. The independent
`selected_sections_recipe` marker is omitted when absent and does not affect
prepared-content, model-input or public-selector identity. Its activation uses
normal exact-transaction validation and one reference-generation advance.
Retired preparation and the known predecessor snapshot contract defer section
projection before decoding. Their saved rows, native registry, published vectors
and pending computations remain intact. Missing passage section metadata remains
unavailable under the blocked context; current publication and bounded decoders
reject it. Explicit setup prepares current sections and reuses exact native values
before removing obsolete occurrences. Empty fields have no invented section row.

Workspace migration 29 adds closed index-owned record component digests and root-key
indexes for trait membership/reference reconciliation. Existing trait-key primary
keys remain the trait lookup owner. Removed-root associations are pruned by their
exact old key before parent deletion, preserving live-root rows and saved identities. Schema
upgrade leaves entries absent until actual publication; absence attests nothing.
Migration 29 also retires the obsolete whole-root hash from
`projection_allocations`; allocation identity retains `record_id`, `seed` and
`end_id`. The fixed recipe binds eight named component hashes, with strict typed decoding.
Publication derives them with their dependent outputs and writes changed entries
in the same transaction. Ordinary ingest trusts unchanged components; explicit
deep audit independently reconstructs and checks present hashes. Metadata-only
upgrades refresh existing hashes after their dependent projections change. Saved state,
source/native recipes retain their owners.

The glossary workspace migration moves retained trait definitions into the single
`reference_entries` owner. It preserves the existing trait references, membership,
numerical bytes, identities and saved state without acquiring source or models.
Workspace migration 36 combines root, immediate Actor Item and lookup memberships
in `trait_members`. The row key is the exact authored identifier, stable record key
and canonical owner path. Root filters and summaries use the empty path. Embedded
filters correlate with the exact immediate item path while lookup can return deeper
and unnamed owners. Lookup eligibility applies visibility and trait-key admission
without changing the authored filter values or their collection states. The offline
migration checks all three prior result sets before removing the old tables and
refreshes only the affected query and trait attestations.

Workspace migration 37 advances workspace admission for the manual source-condition
ability-state payload. It preserves the existing tables and saved rows. Older
applications reject the upgraded workspace before decoding its saved state.

The projection upgrade backfills authored sense acuity and range states and armor
group from compatible retained snapshots. Retired or otherwise deferred source
preparation follows its existing setup requirement. Explicit setup prepares new
glossary coverage and owned-ability facts. Missing `reference_preparation` marks
retained traits-only coverage. See [ADR0068](./decisions/0068-contextual-reference-definitions.md).

One owned prepared publication binds workspace/revision, context, complete source
inventory, metadata and selected values. Its private files are disposable attempt
state. Disposable frames contain uncompressed typed JSON with observed allocation
bounds, counts and bounded decoding; they cannot supply SQL or persistent identity.
They carry no per-frame checksum. Typed record append seals compact identities
before serialization, and the owner/expected generation establish deletion
authority. Truncated or structurally invalid consumed data fails publication.

Pre-release separate-file formats have no compatibility reader or conversion
shim. Future workspace upgrades use ordered migrations with recorded checksums,
a saved-state recovery archive before structural changes, and transaction-scoped validation.
Saved-domain and reference migrations share the same ledger and transaction.
Atlas executes and hashes migration SQL with LF line endings and authenticates
the ledger against that single checksum.

The reference DDL begins with
[the index release schema](../../crates/atlas-index/src/release_schema.sql).
The [runtime migration ledger](../../crates/atlas-runtime/src/release_history.rs)
orders subsequent scope-specific SQL.
The [local-state release schema](../../crates/atlas-local-state/src/release/schema.sql)
and its three saved-owner table definitions own saved-domain DDL. The production
paths are direct creation at schema 61 and authenticated upgrades from schema 42 through 60
described in [ADR0051](./decisions/0051-persistent-workspace.md#release-schema-and-migration-admission).
Migrations 1–41 are retained in Git history. Their descriptions here record
the provenance of retained formats. FTS5, sqlite-vec, dynamic eligibility relations and validation
pragmas remain index-owned SQL. Stored data never supplies executable SQL.

## Stored families

The shared header contains `workspace` and `schema_migrations`. Durable intent
lives in `requested_reference_config`; resumable inference uses
`pending_embedding_values`, joined to exact
`embedding_models`/`embedding_inputs` metadata. Ordinary builds reuse the exact
published vector when present and cache completed inference only for unpublished
inputs. They discard legacy overlaps when preparing a publication and treat
malformed pending payloads as cache misses. Successful complete source-ingest
publication removes pending numerical values; schema and metadata-only upgrades
preserve them. Saved-domain
tables include a seeded local principal
and non-null ownership, with owner-scoped slug uniqueness.

| Family | Tables and purpose |
| --- | --- |
| Identity and provenance | `record_identity`, `packs`, `records`: canonical keys, compact source paths/hashes, lookup keys and body-free common summaries. |
| Checked source | `record_bodies`: one gzip-compressed, versioned checked DTO snapshot per root. Invalid members retained by admission remain in that snapshot. No duplicate complete original JSON payload is stored. |
| Query accelerators | `trait_members`, `actor_projection`, `actor_items`, Actor IWR/language/speed/sense rows, and named Spell/physical/weapon/armor/shield/ability/heritage/effect/condition/deity projection tables. Explicit immediate-child `embedded.*` collections use the same typed extractors as the corresponding standalone families. |
| Query catalog | Executable Rust definitions own the public fields. `artifact_context.query_catalog_sha256` binds the published catalog version to the exact definitions. |
| Prepared content | `prepared_content`: selected field outcomes, one compressed sanitized HTML cache, narrow interaction facts and authored/preparation hashes. Plain authored fields are read from the checked source when needed. |
| Contextual definitions | `reference_entries`: one canonical vocabulary/source-rule owner with typed key, readable label, finite availability, checked prepared body or record pointer, source/locale/publication evidence, separate body and label grants. Record pointers contain no copied body or vector. `reference_notices` retains deduplicated required notice text and hashes. |
| Trait membership and owned abilities | `trait_members` retains exact membership, lookup eligibility and source labels. Prepared trait definitions retain inline links. `owned_ability_evidence` records the reading target, declaration presence and matching general ability keys for an exact owner. |
| Developer reports | `developer_diagnostics`: attributed admission/preparation/resolution/projection evidence. Product record responses do not expose these reports. |
| Relationships | `relationship_occurrences`: attributed structured and visible content occurrences, preserving repeated links and resolved/unverified/unresolved/blocked status. |
| Progression | `record_progression` stores the header and complete grants for a record. `progression_edges` links prerequisites, feat access and addressed record awards. `progression_outcomes` indexes individual effect bindings. Literal source evidence remains in `relationship_occurrences`. |
| Remaster context | `verified_aliases`, `remaster_pairs`, `record_remaster_context`: lookup aliases, explicit counterparts and compact per-record relationship/journal context. |
| Selected sections | `selected_sections`: one canonical record/owner/field/ordinal, whole typed address and extent, body hash, role, labels, recipe and public selector. Address components are stored once in named columns. |
| Precision lexical search | `lexical_units`, `lexical_fts`: root names, verified aliases, typed vocabulary, owned names, headings and structural definition labels. |
| Semantic search | `search_profiles` maps active logical slots to canonical identities in `embedding_models`. Profile-specific `native_vectors_<identity hash>` tables retain one active vector per native input. `semantic_locations` references a canonical section plus chunk ordinal/range. `semantic_units` binds each occurrence to its record, profile and native input. |

There is no generic metric EAV store, persisted RichDocument, synthetic canonical
affliction table, copied embedded Item authority or complete plain-text/model-input
corpus. Developer original-source inspection reads the configured Foundry checkout
using compact provenance. Normal product reads do not require that checkout.

Visible prepared reference markers and stored content occurrences must correspond
one to one within each field. A compact marker digest binds the attributed
reference fact to its locator and checked authored-field hash. Validation rejects
missing/duplicate markers, missing edges and changed destinations, alongside the
interaction-marker ordinal and kind checks. Interaction parameters are not
independently rebound to marker text: same-kind parameter mutations are outside
this offline check. These checks establish the specified derived-cache coherence;
they do not
authenticate coordinated changes to an artifact or independently resolve a
localized target without the build-time locale catalog.

Resolved structured destinations are checked with the record-owned resolver over
a compact identity/name index reconstructed from checked snapshots. Destination
existence alone is insufficient. Unresolved occurrences are not promoted during
validation: ingest may have excluded ambiguous names using unaddressable source
evidence that is intentionally absent from the product artifact.

## Query facts and eligibility

Query fields distinguish `value`, `missing`, `null`, `invalid` and
`not_applicable`. Known zero, false and empty sets are values. Numeric storage
preserves integers and finite real numbers without silently narrowing integers
to f64 or coercing quoted numeric strings. Unsupported representations produce
explicit invalid query facts while the checked source remains retained.

`atlas-domain::QueryPredicate` is the shared Boolean/field/set/Exists/reference
vocabulary. Relationship leaves apply to candidate roots and are rejected inside
authored Exists scopes. Neutral owner-address primitives live in atlas-domain;
source selection policy remains atlas-record-owned.
Index validates fields, applicability, operators, literals and bounded complexity
against its catalog, then compiles parameterized SQL. Only true roots match;
unknown remains unknown under NOT. Exists uses one child witness for its complete
predicate and allows one collection level. Missing IWR arrays have an explicit
upstream-backed empty query default only when their typed parent is known.

CLI CEL uses the maintained parser and a documented supported subset. The UI
builder submits structured predicates independently. There is no translation
between CEL and editor state. Field/value discovery shares executable bindings
and user-facing catalog labels. Labels name the useful property; source-family
applicability, stable query IDs and collection scopes remain separate metadata.
CLI numeric discovery uses range/state statistics rather than enumerating values;
collection discovery uses states and directs callers to scoped member descriptors.
Discovery shares query eligibility. Root facets self-exclude all selections of
the edited field through conjunctions, including individual negative selections.
Scoped facets replace the target clause while preserving same-child siblings.
Targets inside OR or compound NOT, and unsupported scoped negatives, can report
typed optional discovery unavailability; the query itself
remains executable. The index validates the complete predicate, target field,
scope, clause identity, value type and request limits before that classification.
Malformed requests and service failures remain errors. Search obtains availability
from the same index analysis before query embeddings or ranking.

Explicit count-free vocabulary discovery has no search predicate or retrieval
context. It enumerates known applicable values in the product artifact or explicit
saved-list key scope, retaining server text search,
bounded paging and separately validated selections. An empty key scope stays empty.
Vocabulary totals describe available matching values, exclude absent selections,
and never masquerade as displayed-root counts. Closed choices remain in the
executable catalog even when absent from the corpus.

Sense type, acuity and range qualify the same `senses` member. Multiple required
sense entries use separate collection predicates. Armor groups use the ordinary
root and immediate equipment fields.

Root `kind` selectors describe reference categories and selectable groups.
Eligibility, facets and result summaries use the same root classification from the
record, spell, ability, and root trait projections. Groups count distinct eligible
roots. All spells groups the mutually exclusive Cantrip, Focus Spell, Ritual, and
Spell choices. The indexed ritual discriminator takes precedence, followed by
the root Cantrip trait and then the indexed focus Boolean. Focus cantrips belong
to Cantrip and remain eligible for the broader `spell.focus` predicate.
The journal group admits all JournalEntry roots. `journal_pack/<pack-id>` selects
a journal pack using source identity. Static discovery describes this namespace.
Workspace discovery supplies present pack IDs and labels. Embedded kind predicates
retain their collection-specific source family semantics. Source document type
and source subtype stay separately queryable.

Query catalog v11 introduces this hierarchy using the existing authored-query/v5
projection. An offline update from v10 rebuilds query rows from retained snapshots
and publishes the new catalog fingerprint. Saved work and stored vectors survive
the update. New list entries snapshot the public record kind for use when the
record is subsequently unavailable.

Workspace migration 52 adds the kind-specific filter rows. Catalog v12 and
`authored-query/v6` populate them from retained checked snapshots and the
published root Disable check sidecar. The refresh preserves saved work and
existing native vectors. Memberships use the same closed vocabularies, source
states and executors as other query projections.

Catalog v13 adds the Cantrip choice using the existing authored-query/v6
projections. The standard offline catalog refresh rebuilds query rows and
publishes the updated fingerprint. Saved work and stored vectors are preserved.

Catalog v14 adds Focus Spell using the same projections and offline refresh.
The Spell selector narrows to ordinary spells. All spells covers the same roots
as before the split.

Catalog v18 exposes two root Boolean fields for listed prerequisite clauses
and resolved dependents. Both read the existing Progression data. The
standard offline catalog refresh republishes the filter catalog and reuses
the retained source snapshots and vectors.

Catalog v19 adds the casting prerequisite collection over the stored Progression
expression. The offline catalog refresh preserves the stored expressions,
saved work, and vectors.

Workspace migration 54 adds the root spell filter fields and their defense and
effective effect rows. Catalog v20 and `authored-query/v7` populate them through
the query projection shared by publication and retained-source backfill. Known
defenses can satisfy inclusion when another form is unavailable. Exclusion
requires known absence. Damage type and damage kind match the same effective
entry. The existing authored spell fields retain their original comparisons.
Fixed and capped durations have distinct numeric bindings. Sustained remains a
separate authored Boolean.

Catalog v21 exposes companion prerequisites over the existing Progression
expression. The offline catalog refresh uses the same stored expressions and
preserves saved work and vectors.

Workspace migration 55 adds the cast-action availability and membership rows.
Catalog v22 and `authored-query/v8` derive them from the checked base casting
time and effective times of structured base-rank forms on non-ritual spells.
Any known supporting form establishes membership. Exclusion requires known
absence, so an unavailable form cannot satisfy a negative condition by itself.
The same membership drives result eligibility and facet counts. Exact authored
casting-form predicates keep their existing comparisons. The standard offline
refresh builds the new query facts from retained snapshots and preserves saved
work and vectors.

Workspace migration 56 creates the progression edge table and retires the old
generated prerequisite and feat-access rows in the general relationship table.
The progression preparation refresh populates the new table before the upgraded
reference can serve reads. It preserves saved work and reuses compatible text
and embeddings. Ordinary relationships retain their authored references and
declared grant evidence.

Progression recipe `record-progression/v12` prepares each checked class
selection as a typed subject with its referenced option and occurrence path.
It retains v11 class selector exclusions. Existing class selection keys and
record links retain their meaning. Newly classified selections have their
own subjects. Search follows verified selections under Prerequisites, so
saved searches can return more matches without changes to the saved filter.
The catalog and workspace schema stay at their existing versions.

A v11 workspace requires source preparation
with compatible PF2e inputs. Run `atlas setup --check` to inspect the plan,
then `atlas setup` to refresh. This can take several minutes. Compatible
passages and embeddings are reusable. The workspace schema and saved entity
IDs stay unchanged. An older reader cannot use the refreshed reference.
Keep a consistent pre-upgrade workspace backup for a downgrade or use a
separate workspace with a compatible reference. Restoring an older workspace
also restores its saved state as of the backup.

Catalog v24 updates **Has progression** to express verified relationship
participation. Heritage choices and native ancestry feat access derive from
admitted heritage, ancestry, category and trait projections. The offline
catalog refresh republishes the field definition and preserves saved work and
compatible embeddings. Existing saved filters can match newly connected
records.

Workspace migration 58 rebuilds `progression_edges` under its original name
and preserves prerequisite and feat-access IDs and witnesses. The released
migration 56 stays unchanged. Fixed skill rows lack the conditions needed
for the new `progression_outcomes` table.

Schema 60 adds a nullable contributor foreign key and a partial lookup index
on generated awards. Existing rows start with no contributor. Run
`atlas setup --check` and then `atlas setup` with compatible PF2e sources.
Preparation advances to `record-progression/v18` and query catalog 27 while
retaining `authored-query/v9`. It resolves the source input and rebuilds
affected grants, preserving stable record IDs, saved work and compatible
vectors. The upgrade archives saved work before applying the migration.
A failed refresh leaves the reference stale until a successful retry.
An older Atlas binary requires a consistent pre-upgrade backup. Restoring
that backup also restores the saved state from that point in time.

The same refresh consolidates spell prerequisites by spell and required access.
A verified cantrip or focus trait stays in the source evidence. Kinetic element
counts share a subject by comparison and count. Owner-relative requirements
retain their context. Old requirement links resolve only when the indexed
evidence supports the exact historical key. No saved identifiers are rewritten.

Saved filter expressions survive. In the pinned source, Second Adept and
Intense Implement move 22 results from Offers to Conditional grants. Their
effect selection changes from `named` to `automatic`. Psychic Dedication
adds 12 named possibilities, Psi Development and Parallel Breakthrough
18 each. The six minds supply 84 separate class awards. The 1,478 deity
list entries use the offer role with no pick. In `record-progression/v18`
the 12 verified spellcasting features publish nine fixed list outcomes and
12 guarded alternatives across three variable casters. The four shared
list subjects are capability targets in the existing outcome index.
Their members add no spell edges.

Spell benefits and the checked source proof are fields in the existing
prepared grant. Daily slot totals live once in the class advancement
section. The linked casting feature reads those same totals. Neither
requires a second migration or a change to the stored spell record.

Schema 59 replaces all three generated layouts together. Run
`atlas setup --check` followed by `atlas setup` with compatible PF2e sources.
The source refresh advances `record-progression/v13` to
`record-progression/v14`, `authored-query/v8` to `authored-query/v9` and
the query catalog from 25 to 26. Setup preserves saved records, their stable
IDs and compatible embeddings. A stale reference cannot serve reads.

`record-progression/v19` adds reviewed decision routes and candidate
properties to the existing selector header. The declaration catalog participates
in reference freshness. Run `atlas setup --check` and `atlas setup` for the
reference refresh. The workspace schema and saved data stay unchanged.
Older binaries reject the refreshed reference.

`record-progression/v20` stores effective feat roles and reviewed skill
associations in the existing membership header. Verified restricted picks
use the class advancement header. The bundled rulings participate in
preparation freshness. Run `atlas setup --check` and `atlas setup` once
to refresh the reference, including previously prepared archetype offers.
This change preserves the workspace schema, saved data and stable record
identities. A binary expecting the previous recipe rejects the new reference.

Schema 61 and `record-progression/v32` require a reference refresh. Run
`atlas setup --check` and then `atlas setup` with the matching executable.
Setup archives saved work and retains compatible embeddings. A downgrade
requires a consistent pre-upgrade workspace backup. Use the frontend built
against the same generated contract as the backend.

The reference refresh includes named spell rosters, conditions on earlier
selections and archetype spell schedules. An existing schema 61 database
prepared with v31 also needs this refresh. Version 32 stores the
operation, recipient and duration of spell benefits on the original grant.
It keeps the schema 61 outcome indexes and query catalog 29. Setup can
commit a schema migration before reference preparation finishes. If
interrupted, rerun setup and verify readiness with `atlas setup --check`
before opening the workspace.

Query catalog 29 exposes `record.key` for exact identity, inequality and
set membership on root records. It reuses the unique key index. A copied
predicate refers to those keys even after a reference refresh.

Query catalog 28 adds `progression_effects[].spell_benefit`. A missing
value means that the address has no searchable spell consequence. Finite
positive spell receipts have both an award edge and an outcome at the same
address. Read them once via the award. The outcome supplies Search evidence.
The operation keys `spellbook_cantrips`, `repertoire_cantrips` and
`innate_cantrip` retain their Search meaning. The index derives them from
the cantrip rank and destination on a spell rule. A `prepare_cantrips`
effect separately carries a count and an eligible pool. Reading the
acquisition count as a preparation allowance would double the number of
cantrips a Wizard Dedication character can prepare.

Open choices use the grant's source, rank and acquisition restrictions to
qualify a catalog visit. Filtering a visit changes its visible members
independently of the pick budget. The reference fingerprint covers the
reviewed spell sources and the English locale input. The class chapter
supplies the base schedule. See [spell rulings](../development/progression-rulings.md#wizard-and-bard-spell-sources).

Migration of the earlier grant layout retains populated legacy header sections and compatible record
edges until preparation. An empty array becomes an absent section. Old
outcome ordinals cannot identify a new effect, so migration discards all
of them. Preparation replaces the previous generation before interpreting
any of its payloads. Failed publication rolls back to the prior state.
Use a consistent pre-upgrade workspace copy for a downgrade. Restoring a
copy also restores its saved state as of that backup.

A provider has one header at part zero and ordered complete grants at positive
parts. Each nullable header section can be selected independently, including
the entry clauses, access, shared prompts, creation supplements, class
schedule, companion routes and restrictions. An inbound-only record needs
no empty header. A grant records the decision, ordered steps and effects.
A step carries its trigger and activation for proficiency, capability and
record effects alike. Several effects can consume one selection, and a later
step can refer back to that selection. A slot identifies a proficiency domain,
an ordered set of records, literal options or a symbolic source of arguments.
A local choice stays with its grant. When several grants use the same prompt,
each references the original producer ordinal. The header's `choices_json`
contains only these shared prompts, or SQL NULL when there are none.
A grant part stores the public decision alongside private receipt evidence
addressed by step and effect. Each receipt requiring proof has exactly one
entry at that address. A missing or mismatched entry invalidates the part.
Parent conditions determine prompt availability. Each restricted literal
retains its eligibility, and unsupported entries preserve their positions.
A background offering both a skill and
a feat through separate prompts has two distinct choices. A pair awarded by
one pick shares a step. A receipt records when its condition is evaluated.
An unresolved evaluation cannot establish an automatic award.

The lookup tables are projections of those facts.

* A prerequisite edge retains its exact occurrence path, subject and eligible
  Search members. Several independent occurrences may point at the same record.
* An award edge runs from provider to recipient. Its role controls Search and
  its section controls paging. A declaration supported by an earlier choice
  occupies a single connection. It remains eligible for effect filtering.
* Each finite binding has a lookup row. Owner, grant part, step, effect and
  member address the exact result. An unbound effect uses member −1.
  Ordinals order one generation only. A symbolic Lore choice can have a
  provider block without an indexed rank. Positive ranks run from 1 to 4.
  An increase to Trained starts at Untrained.
* Stage level, earliest opportunity, trigger, duration and restrictions
  describe different facts. A level 10 feat received at level 12 can grant
  its initial benefit then. A later level 15 upgrade retains its own threshold.

Publication and deep validation compare the complete prepared projections.
They account for changed or removed dependencies even when a provider's own
file is unchanged. Losing support for an inherited Additional Lore schedule
withdraws its stages. Independent training survives. The reader selects
bounded parts and resolves their addresses within one generation. It never
runs the interpreter to reconstruct a grant. See the
[storage decision](decisions/0051-persistent-workspace.md#progression-outcome-storage).

An explicit `progression_from` list keeps its selected roles. New conditions
start with automatic grants. Conditional grants have their own role.
Background skill training includes eligible choices at creation, including
open choices with restrictions. Those changes and newly verified providers
can change saved results. Atlas leaves the authored filters intact.

Hazard Disable skills use the artifact audience
and explicit tagged check alternatives. Spell range recognizes whole-value
distances and Touch, including an explicit Touch or distance alternative.
Ancestry and class fields describe their base source entries. Deity
sanctification separates the requirement from its stated options.

Public filters use domain namespaces, including root `kind`, `traits`,
`level_or_rank` and explicit `embedded.spells`/`embedded.equipment` collections.
Embedded predicates match immediate children only, irrespective of root-kind
filters. Root-or-child queries require explicit OR. Retired Actor/Item paths fail
rather than receiving an implicit translation. Supported query-catalog/projection
upgrades regenerate rows from stored DTOs in one maintenance transaction; they
neither require source admission nor invalidate unchanged embedding inputs.

The root Boolean field `has_description` reuses nonempty, audience-admitted
selected sections. It admits the root's own description or ability text, including
actor prose classified as description by the source role policy, and the text
of journal pages. Embedded mechanics, table results, hazard routines and identity
rows do not qualify on their own. This filter constrains record eligibility;
Core scope independently constrains the parts searched within eligible records.

Filters, explicit key scopes and product-family eligibility constrain lexical and
vector units before ranking. Macros remain available for developer inspection and
are excluded from every product path, including exact lookup, facets, graph
neighbors and similar seeds. RollTables are normal product records.

## Content and references

The DTO retains authored markup. `atlas-record::source_content` owns interpretation
and sanitization; ingest supplies localization, audience and reference resolution
context. Prepared caches bind to the exact authored field hash and preparation
context hash, which excludes the embedding profile manifest. Controls refer to
markers local to that field. The browser renders sanitized HTML with those narrow
facts; html2text formats terminal output at read time. Neither renderer executes
Foundry scripts or reconstructs a general document AST. Terminal formatting is not
FTS text.

Selected reading can compose checked inline Item fields into transient HTML with
separate occurrence binding namespaces. This changes neither persisted prepared
HTML nor interpretation identity: stored embed targets/options remain source
occurrences, and indexed lexical/semantic inputs do not acquire transitive text.

Preparation emits fixed action glyphs as allowlisted semantic HTML attributes
with readable text, retaining nested enrichments rather than flattening them.
Font characters are display decoration, not canonical search or terminal text.
The pinned font aliases lowercase `f`/`r` to uppercase `F`/`R`; both forms produce
the same free-action/reaction attributes and readable labels. Unknown glyphs
remain visible with their source diagnostic.
Prepared unresolved references preserve an explicit authored label or a qualified
authored root name; opaque UUIDs display as unavailable. Their exact authored
targets and unresolved status remain in relationship evidence and diagnostics.
The content interpretation identity is `foundry-content/v25`. Explicit setup
re-prepares older content even when the physical schema is unchanged. Journal
trait and rarity lists keep presentation markers derived from their authored
structure. Their visible text and graph occurrences remain the source of search
and link evidence. Affected HTML fields regenerate passage addresses. Glossary
records retain ordinary authored bodies without special reading annotations.
Exact compatible embedding checkpoints remain reusable.

Static PF2e damage-instance annotations are interpreted in atlas-record, using
atlas-dice's pure preparation to validate bounded arithmetic without rolling.
Preparation marks a formula boundary for inline dice placement.
Inline labels follow the pinned Foundry formula display. They include the
damage type and persistent status, with an empty type label for untyped rolls.
Authored labels and `shortLabel` override that display. Damage/healing kind,
precision, splash, and material annotations remain in the interaction sidecar
and roll details. Adjacent authored prose retains its own wording. Unsupported expressions retain their source.
Dice preview trees are transient app projections, never persisted content ASTs.
Literal `/r`, `/gmr` and `/br` arithmetic uses the same bounded engine. Captions
and authored command modes remain source data; modes do not change audience in
Atlas's local reference roller. Flavored and unsupported inline-roll formulas stay readable without an executable offer.

The pinned SystemActions registry supplies generated literal `/act` identities,
localization keys, costs and variant names. English catalog lookup resolves those
keys during preparation; action costs follow the displayed label. Navigation resolves the registry's exact English name
through the action pack's unique admitted-name index, allowing ASCII case-only
differences for these derived action references; missing or ambiguous
destinations have no usable link. The sidecar retains the original command and
options, and reference facts identify the registry slug and derived target.
No Foundry action code executes. Action reference boundaries contain the label;
costs and option details follow outside the link.

Checks and area templates retain their source options and field-local interaction
identities but render as plain text. Preparation supplies complete check names,
basic/secret qualifiers, opposing DCs and authored area widths; exact custom labels
and audience-filtered DCs remain authoritative. Literal DC adjustments can be
composed without actor context. Authored actor/item formulas remain in the interaction sidecar.
Renderers add no check or area execution control or parameter dialog. Literal
reference dice and verified document links keep their separate capabilities.

Contextual formulas use a bounded transient arithmetic interpreter in atlas-record:
integer/decimal constants, arithmetic, dice, floor/ceil/min/max and resolve, with
an explicit variable allowlist. Canonical preparation supplies source-kind labels
only and emits symbolic prose; neither FTS nor embeddings acquire runtime values.
Symbolic halving and rounding retain compound operand grouping, so their prose
preserves the authored arithmetic order.
The sidecar records generated-label provenance, authored healing units and adjacent
check nouns/secret qualifiers, not an expression AST. An immediately adjacent clause is absorbed
only when it exactly repeats the generated symbolic DC; custom labels stay intact.
Unknown syntax/variables retain authored expressions. Area-template runtime
geometry, general predicates, actor flags and Foundry scripts remain unsupported.

App-service binds selected spell rank (including the spell-only item.level alias),
checked item level and the owning actor's effective source level. Standalone feat
levels never stand in for actor level; generic condition/effect badge defaults
never stand in for a live value. Encounter references can supply their current
participant level or an addressed condition's effective value. Missing context
remains readable prose with no input prompt or parameter dialog. Each field is
resolved before composing inline inclusions, which retain their own source context.
Canonical search passage hashes are validated against the stored field before
read-time substitution. Resolved damage and inline rolls acquire the existing bounded dice capability
only if the entire expression is supported. Roll requests carry source identity,
selected rank and, when needed, encounter/participant revision and condition
identity. The server rereads those facts and validates the complete current offer
before randomness. Results remain stateless; no roll history is written.

Localization preparation uses `selected-source-catalog/english-fallback/v2`.
Its English catalog digest covers all manifest-declared English catalog paths
and bytes in declaration order. Version 1 preparation requires source-backed
re-preparation so unresolved passages are not retained through cache reuse;
unchanged native embedding inputs remain reusable.

App-service derives transient semantic family presentation from these checked
snapshots and selected caches. Those response DTOs are not stored family bodies
or another authored authority. Presentation changes alone require neither an
artifact rebuild nor a schema migration; see [ADR0047](./decisions/0047-semantic-record-presentation.md).

Initial indexing includes GM/owner prose and check DCs, excludes explicit None,
and defaults to English with a build-time locale override. Search uses the indexed
locale until rebuild; initial display also uses it. This does not implement a
Foundry permission engine or runtime localization engine. Local/unavailable image
paths produce safe unavailable-asset placeholders. Safe HTTP(S) assets are
optional; no asset fetch subsystem is part of artifact readiness.

Relationship occurrences retain root, owner chain, field and occurrence ordinal.
Resolved root/owned identities differ from unverified external URLs and unresolved
or blocked targets. Hidden content contributes no product edge. Macro targets do
not become product graph neighbors or interactive tooling links. Authored labels
may still display as plain text. Only verified aliases affect strict name lookup.

Relationship predicates read these same occurrences directly and compose with
ordinary predicates through the shared AND/OR/NOT compiler. Exact destination owner
paths remain distinct from source subtree scope; descendants never include siblings.
No separate relationship eligibility array, stored model or capped neighbor projection
is used. Shared retrieval admission validates all targets/owners/fingerprints even
under negation; missing targets are input errors. This model change does not change
the stored occurrence schema or require artifact re-preparation.

Full result pages count distinct eligible roots before paging and hydrate bounded
positive proof evidence separately. Proof attribution reuses compiled SQL truth;
negative absence and unsuccessful Boolean branches do not fabricate evidence.
Clause IDs associate occurrence pages with exact predicate leaves. Preview truncation
is not an eligibility or root-count limit. Contextual facets, values and statistics
retain the entire expression and optional saved-list keys, applying existing
self-exclusion and unsupported-context availability rules. Count-free vocabulary
remains independent. See [ADR0057](./decisions/0057-relationship-scoped-search.md).

## Lexical and semantic policy

FTS uses `unicode61 remove_diacritics 2` with separate identity, alias, structured
and definition columns. Long explanatory prose and presentation styles are not
precision FTS input. Semantic selection independently covers selected explanatory
root and owned prose plus one compact root identity unit. Embedded/prose affliction
definitions remain attributed to their actual source; they do not become generated
canonical records.

The canonical manifest supports `bge-base` and `embeddinggemma` with exact pinned
assets, tokenizer/configuration, output/pooling, prefixes and baseline recipe.
Each emits 768-dimensional L2-normalized vectors. FastEmbed owns inference;
text-splitter owns generic segmentation. Atlas owns selection, attribution, context,
exact reuse and final native guards. Both profiles use BGE baseline segmentation:
body 256, context 64, overlap at most 32, identity at most 480, assembled baseline
input at most 512 including special tokens. Only owned headers omit pack labels.
The selected native final prefixed limit is 512 for BGE and 2048 for Gemma; Gemma
does not expand passages. No silent truncation or token-estimator fallback is allowed.

Passage metadata addresses a selected section and UTF-8 byte range, with source or
prepared HTML/canonical-text hashes and selection version. Identity units have no
fabricated prose range. Readers recover text from checked source/prepared content.
Vector reuse binds exact model/input identity, token count and the selected
published checksum. Identity-only published reuse retains a handle without reading
the vector payload. Durable recovery bytes are shape/checksum-verified when
consumed; changed prepared text obtains a different input identity. Input reuse
does not merge source attributions. Offline validation checks addresses,
coverage and vector integrity without requiring model assets.
Each stored profile has complete semantic coverage. An empty profile manifest is
lexical-only. Each exact profile identity owns a dimensioned vec0 table; KNN
eligibility remains constrained to eligible roots within the selected profile.
`semantic_locations` holds complete source addresses once across profiles;
`semantic_units` retains each attributable occurrence and references its location
and native-input metadata. Compact digests index full checked addresses; validation
recomputes them and key conflicts compare the complete metadata. Each published input
owns one vector in its model-owned vec0 table, shared by document occurrences.
Reuse verifies the selected checksum binding. Final publication reconciles
active units and clears pending values and unused metadata in the same
transaction, after their consumers are installed. Pending values have priority
for resuming unfinished builds while published readers retain the old generation.

Lexical/reference reads and stored-vector Similar do not require query weights.

Lexical rows keep each root name and verified alias separate with root vocabulary;
embedded names use only their own vocabulary, and section rows contain their label.
No row inherits its parent's identity. The strongest weighted matching row determines
each root's lexical strength (root/alias 1, root section .5, embedded .25).
Exact primary names and verified aliases retain priority ahead of fused results.
Lexical-policy upgrades rebuild these rows from retained records and content in a
maintenance transaction without replacing semantic vectors or saved state.

Text search collapses semantic units by maximum similarity per root. Hybrid offers
one rank per root per lane with RRF60 as a dogfooding alternative. The default
`score` strategy min-max normalizes each candidate lane and combines lexical .25 with semantic .75;
a constant nonempty lane receives its full lane weight. Neither strategy adds
weight for sibling matches. The request-level choice is independent of embedding
profile and requires no persisted projection changes. See ADR0053.
Semantic candidate windows are bounded and reported as such. Selection among
exact equal-distance hits at a KNN cutoff is arbitrary and may change with physical
layout. Existing outer ordering sorts the selected hits, not excluded ties. Do not
enumerate boundary ties or expand windows to enforce reproducibility. Current
baseline Similar uses the stored root identity seed and semantic candidates,
excluding the seed.
No invented trait/graph reranking weights apply.

Configurable Similar also supports passage matching and content averages over
selected existing source sections. Schema 17 adds similarity_parts metadata with
typed comparison roles and exact source/preparation-bound selectors. Its backfill
reads retained checked snapshots and prepared content, without new embeddings.
Publication refreshes this metadata with its owning record. Corresponding-role
eligibility constrains KNN before bounded candidates are selected.

Section inventory and comparison evidence project reader destinations from the
checked lexical and semantic-location metadata. The index combines full-section
addresses and contiguous chunk coverage without loading vectors or source bodies.
App-service preserves authored section headings and supplies field-title fallbacks
such as Description for NPC public notes. These display labels do not rewrite
stored selectors or comparison metadata. Reader destinations retain the exact
owner and field, canonical passage when available, and snapshot-local fingerprint
where required. A section without a canonical passage can open its containing
field; it does not receive an invented section address. The source reader checks
the same artifact generation as the section inventory.

Passage matching averages best allowed chunk matches within each source section
using overlap-adjusted coverage, then combines sorted section scores with
normalized geometric rank decay. Content average either compares global
centroids or keeps separate corresponding-role centroids. Missing counterparts
remain explicit zero contributions under the new positive-cosine score recipe.
Baseline scores remain unchanged. Aggregate scores are ranking values, not
probabilities. App search pages acknowledge effective options, recipes, profile,
generation and diagnostics and project bounded paired source evidence. Evidence
limits do not alter ranking. All methods use stored vectors without query-model
weights. See [ADR0059](./decisions/0059-configurable-similarity.md).

Core eligibility is a separately versioned metadata projection. Migration18 adds
`core_roots`, `core_parts`, `core_lexical_units` and `core_semantic_locations`.
The pure record policy selects exact admitted owners/fields; index binds their
existing section addresses and unit IDs. Root/alias lexical rows retain their
current vocabulary. Composite foreign keys constrain each member to its own
record. Core selected sections are the exact owned text fields eligible for this
scope. Allowed owned names remain eligible even without prose;
section labels require exact section membership. No descriptive prose or other
new term is added to FTS, and both scopes use the same BM25 corpus statistics.

`core_sections_recipe` is excluded from preparation/native-input identity.
Offline maintenance rebuilds membership from retained checked snapshots and
content, validates it and publishes the context/reference generation atomically.
It preserves existing lexical rows/postings, semantic locations/native inputs,
vector bytes and saved state. Source-preparation upgrades take precedence over
metadata upgrades; an unrelated preparation-version change must not be presented
as evidence that Core regenerated embeddings.

Core includes one stored root identity plus the permitted prose for each record
type. Missing/unmodelled prose resolves identity-only with a reason; required
missing vectors remain readiness errors. Traits retain their single existing
definition/label-only representation. Identity components use their native
header address, without a fake section or comparison role. Scoped SQL filters
before candidate limits and final aggregation. All and Core source presets include
root identity once; Custom can select identity or prose independently. Explicit
prose-only Custom scores and baselines retain their original contracts; component-aware requests
acknowledge their effective representation and recipe. See
[ADR0060](./decisions/0060-core-sections-and-search-scope.md).

Attribute ordering uses the existing root name, level/rank and per-item-price
projections. Index shares one comparison contract between complete browse SQL
and ordering an accepted candidate-key set. Keys are bound as data, without a
browse-page cap or independently ordered chunks. Known values precede unavailable
states in both directions for every ordered rule. Equal or mutually unavailable
values proceed to the next rule; final ties use normalized name ascending then
canonical key ascending. Each rule reverses only its value comparison.
Spell rank retains the catalog's level/rank dispatch, and price comparison uses
native stored copper without another currency conversion. Typed batch reads of
visible-root prices support transient labels; these labels are not stored facts.
Random order uses SHA-256 over the ASCII domain
`pf2e-atlas/result-order/random/v1` followed by a zero byte, the u32 seed in
big-endian order, the canonical key's UTF-8 byte length as a big-endian u64, and
the key bytes. Digest bytes compare ascending, with canonical-key ties. This
query-time order needs no stored random column or artifact change. Browse reads
all eligible keys body-free before Random ordering and page hydration; ranked
search orders the unchanged complete accepted set. No cap, chunk-local order,
per-page randomization or unspecified runtime hash participates.
Ordering does not require new schema, source preparation or embedding work.

Public reference generation for search pages, detail envelopes and Related
availability is `workspace_key:reference_revision`. The complete serialized
`SourceArtifactBuildContext` SHA-256 additionally identifies preparation/reuse. It covers
locale, shared preparation policies and the complete sorted profile manifest as
well as source identity. `remaster_inputs_identity` binds the shared remaster
recipe and exact compiled Atlas correspondence bytes. Offline admission classifies
a mismatch as source preparation required, independently of Foundry authorship or
source pin. Shared HTML/content preparation hashes exclude that metadata identity
and the profile manifest, including its model and passage recipe. Raw input hashes identify
unprefixed selected strings. Exact numerical reuse also binds the native token count
and the execution contract, including prefixes and native tokenizer assets. Passage
layout separately binds the full shared BGE segmentation-tokenizer SHA-256, including
for Gemma-only manifests. A layout change can reuse verified vectors for exact inputs
under the same numerical contract. See [ADR0066](./decisions/0066-embedding-compatibility.md).
Snapshot-local navigation continues to use the source fingerprint; these identities
serve different purposes and are not interchangeable.

Ordinary facet values and counts use structured predicates and explicit record-key
scope, with exact clause replacement. A ranked semantic
window is not a membership predicate. Record-content text in discovery returns
typed TextContext unavailability before inference; it cannot produce a candidate
summary through the ordinary facet contract. Candidate summaries are deferred.

Stateless app requests carry criteria, page and an optional expected generation.
Generation mismatch is checked before expensive retrieval and requires deliberate
recovery from page1. Each bounded operation opens its own admitted snapshot;
later operations observe completed publication without restarting. Ordinary
unscoped TextSearch and baseline record Similar can reuse exact per-k unit
IDs/distance bits under the complete publication/context/profile/query/exclusion
identity, rehydrating all neighbors in the
consuming snapshot. Index still owns the masked native query and location decoder;
search owns bounded transient retention. See [ADR0062](decisions/0062-exact-text-neighbor-reuse.md).

Remaster information uses existing alias/pair projections and one compact per-record
context table. Selected journal expressions supply relevant names, exact references
when available and optional journal fields. Scope remains internal to consolidation;
source prose mentioning a link does not establish replacement identity. A small
curated manifest supplies reviewed exact counterparts with family checks.

Schema32 removes the experimental declaration/citation/binding/support/term/capture
framework while retaining its earlier migration checksums. The compiled remaster
input identity in the normal build context requires source-backed preparation.
Content, layout and native-vector reuse depend on their own unchanged contracts.
Setup preserves saved state and exact keys. No-op setup skips publication; normal
row reconciliation avoids rewrites when metadata is unchanged.

App-service projects compact relationship facts and useful current journal links
for record/related reads and CLI presentation. Missing predecessors remain plain
names. Versions depends on actual alternatives, not textual context alone. Ordinary
Search retains all independently matching records and adds no alias annotations.
There is no term-inspection API or remaster-specific unavailable-save action.
See [ADR0068](decisions/0067-remaster-relationships.md).

Suggested variants are bounded evidence-backed same-pack,
family and compatible-category candidates. Verification distinguishes a complete
empty result from unavailable seed/candidate compatibility or an incomplete
bounded check; nonempty results retain ambiguity and truncation. These suggestions
never change identity or remove independently matching results.

## Publication, readers and validation

[Maintenance](../../crates/atlas-maintenance/README.md) requests publication
through the existing ingest, index and storage owners. Readers and native
execution share the [embedding contract](../../crates/atlas-embedding-contract/README.md).
Moving these Rust owners leaves the stored recipes and model identities intact.

Canonical reference publication retains exact namespace/token and source-rule
identities, source catalog/localization evidence, selected prepared definitions
or verified pointers, availability and required notices. Trait publication remains
a specialization of that owner, retaining its external identity and semantics.
Membership retains the actual source owner. Explicit references remain separate
from membership and arbitrary label matches. See
[ADR0056](./decisions/0056-trait-reference-entities.md) and
[ADR0068](./decisions/0068-contextual-reference-definitions.md).

`reference_preparation` independently records the glossary recipe, combined input
identity, coverage and compact selected-key count/digest. It also retains the
captured root package and a sparse typed map of explicit pack-system declarations:
missing map keys inherit the root, explicit matching systems permit association,
and unsupported/null declarations remain distinct from omission. New record
mappings and non-trait localization associations require that captured scope.
Missing new coverage
does not block retained record or trait reads; new glossary reads report an explicit
setup requirement. Traits-only audit preserves the legacy visible-association
contract in both directions: absent hidden rows do not invalidate retained prose,
while any stored hidden row must remain attributable and target-valid. Complete
preparation requires exact visible and hidden evidence. Explicit setup captures approved supplemental data/notices and
publishes complete inventory atomically with ordinary Foundry content. Other
namespaces receive no implicit vectors or ordinary Search candidacy.

Glossary record pointers use ordinary prepared record content. Authored template
placeholders and controls remain part of those records. The Golem Antimagic and
Wind-Up vocabulary entries point to their existing records and share that body.

Ingest fingerprints the deterministic actual relevant input set, including pack
definitions, manifests and excluded inputs. Local edits therefore change identity
even if a Git revision is unchanged. Locale, catalog and preparation/model policy
identities are separate context inputs. Ordinary reads do not rescan source files.
The typed context retains a compact map of resolved trait labels actually used
by selected vocabulary. Exact lexical terms can therefore be reconstructed
offline; there is no duplicate full localization catalog. Root alias terms must
match the verified alias relation, with no arbitrary additional FTS vocabulary.

A new publication carries checked complete-discovery evidence bound to its source
fingerprint and declared pack set. Missing or unreadable declared packs cannot
publish removals. Complete discovery can publish a readable empty pack or an
intentional file/declaration removal. A zero-root publication requires zero
discovered input files; a nonempty wholly quarantined or unaddressable source
fails without replacing the active reference. The authenticated active context retains
admitted/partial/quarantined/excluded counts and excluded input paths/reasons,
without retaining rejected raw source or another complete file manifest.
Historical contexts without this optional summary have unknown admission counts;
metadata-only upgrades preserve that absence. Failed attempts preserve the active
summary and reference revision. Product setup and direct build reports expose the
new publication's counts.

The writer reconciles changed reference rows in one storage-owned immediate
transaction under exclusive access in the existing workspace. Unchanged rows keep
their identity; removed sources become unavailable without deleting saved references.
Typed construction, consumed-input/binding checks and SQL constraints establish
normal publication's write contract. It trusts untouched committed data rather
than reconstructing outputs for a second audit.

Reference publication/profile activation advance the reference revision; user-state
writes do not. Normal source publication adds no durable maintenance marker. Failure
rolls back the whole delta and readers can reopen the old committed state, even if
it already contained defects. Pre-existing markers block this operation; an explicit
update may first recover them through the existing validated recovery path. Schema
and metadata upgrades, physical reclamation and their validated recovery retain their
separate durable maintenance contract. Postcommit reclamation failure is distinct
from publication failure: the new reference may already be committed.

Readers own bounded deferred transactions. One composed operation shares its
snapshot across reference and saved-domain readers; idle CLI/web owners retain no
SQLite session. Saved roster detail reads ability state, conditions, persistent
precedence, expended spells, spell resources and manual trackers through
encounter-scoped batches, preserving owner-specific ordering and unknown values.
Query count is independent of participant count. Writes use immediate transactions
and recheck preparation revisions before applying source-derived changes. Local-state actions use savepoints inside
the outer transaction, so caught action errors cannot leak partial writes into a
later commit. Durable receipt recovery precedes stale-source checks. Receipt JSON
uses explicit storage versions and domain facts rather than application DTOs.

The workspace identity is durable; request generation checks additionally bind the
complete reference context. A later operation can observe a completed update, while
an already admitted read remains coherent. Application-managed sidecar locks
coordinate cooperating processes; external SQLite tools do not participate.

Opening a reader checks format, typed context, executable schema/catalog and active
model metadata. Schema 40 replaces the serialized catalog table with a versioned
SHA-256 of the ordered field IDs and their definitions. The migration hashes the
actual prior definitions. Publication and catalog metadata refresh commit the
catalog version and digest together. Schema 40 also moves the active profile
identity to the canonical model registry and enforces same-record ownership for
Core lexical units, Core semantic locations and semantic occurrences. Explicit full validation checks SQLite integrity/foreign keys,
checked snapshots, exact typed projections, owner addresses, content input/context
hashes, cache/section coverage, sanitized markers, attributed relationships,
identity evidence, FTS postings and vector coverage/dimensions/finiteness/normalization.
Within a validation pass, each root's checked prepared content feeds search
selection directly. Its bytes and sidecars are validated once in the caller's
transaction and discarded after that root. This full diagnostic pass is separate
from ordinary publication; there is no cross-transaction validation cache.
Trait membership and reference evidence is accumulated with the compact checked
record identity traversal. Deep validation does not reconstruct whole-corpus
build inputs for those comparisons. Cached-row metadata, including unpublished
rows, and admission diagnostics remain validated per record; full build-input
reconstruction stays available to projection upgrades that need its output.
Complete vector validation scans published input IDs in storage order rather than
following the input-hash reuse index. Occurrence and trait associations are checked
separately against that shared numerical authority. Workspace sessions use an 8 MiB demand-filled SQLite
page-cache target so sequential vec0 chunks fit without repeated eviction; this
does not change the stored vector format or request-level retrieval policy.
On 64-bit platforms, ordinary storage read sessions may also use SQLite's
connection-local read-only mapping. Storage grants at most two nonblocking mapping
leases per process across all workspaces and callers, including metadata, query
preparation and saved-state readers outside the retrieval pool. Each requests at
most the file size observed at open or 2 GiB, bounding requested address ranges to
4 GiB per process. This ceiling includes headroom for a corpus with both built-in
profiles; it is not a private-memory allocation or a machine-wide bound. Smaller
files request less; larger files use normal SQLite I/O beyond the prefix. Multiple
processes have independent limits. Native model memory is separate.

SQLite's compile-time/VFS/platform limits may clamp or disable mapping; its normal
I/O path remains authoritative when mapping capacity or xFetch is unavailable.
32-bit processes request no mapping. No caller waits for a mapping lease, and no
reader is retained to keep pages mapped. Connections close before releasing their
lease and access admission, including failed validation. WAL pages remain under
SQLite's normal snapshot machinery; file growth does not expand an existing
session's request. A later session sizes its request again.

Write and maintenance sessions, migration connections and backup-source connections
explicitly disable mapping. Reclamation's ordinary preflight reader closes before
exclusive maintenance; publication, migration, backup and reclamation keep their
existing locks and durability contracts. Draining readers before physical maintenance
also releases mapped file handles required for Windows truncation. There is no
persistent PRAGMA, schema, public preference, native extension or custom file-I/O
change. SQLite's documented mapped-I/O error and filesystem constraints still apply;
see [SQLite memory-mapped I/O](https://www.sqlite.org/mmap.html) and
[effective mapping limits](https://www.sqlite.org/pragma.html#pragma_mmap_size).

After reconciliation, the writer flushes dirty SQLite pages within the publication
transaction. This is not a commit or early activation; a flush failure rolls back
the complete publication.
Pending vector inserts borrow prepared vectors and encode one blob at a time;
reconciliation does not retain another full corpus of encoded vectors.
Query summaries and selected cache reads do not decode bodies. Explicit detail
decodes one root and requests bounded batches of selected content; no per-marker
or per-field body reads are permitted.

Exact-locator attributed content reading is an index-owned transient operation;
it changes no stored schema or preparation identity. Requests select at most 256
fields. Delivered rich fields retain complete validated content-origin occurrence
attribution within a 1024 occurrence response budget. A whole field exceeding the
remaining budget has an explicit bounded outcome; readers do not display its HTML
with silently missing links. Non-content relationship discovery stays a separate
bounded operation. App-service embedded-reading batches check one parent, select at
most 32 immediate Ability-class activities or table results and reuse this prepared batch without
recursive detail projection or a second fact authority.

Prepared-content views may carry an optional transient section-rendering HTML
sidecar. `atlas-record` derives record annotations from the same canonical section
partition as search (`structural-source-sections/v4`). Plain fields can use one
logical section. Trait definition HTML retains its reading annotations and
legacy compatibility identifier, while selectable Similar sections belong to records. Reserved authored annotation attributes are stripped from the rendering
copy before canonical annotations are applied. The original prepared HTML, passage
hashes and persisted content remain unchanged. The sidecar preserves container, list and table topology, and
annotates block nodes by ordinal, wrapping substantive bare text only when needed.
App-service reuses each already-computed inline-inclusion insertion map for both
renderings; included foreign content retains its own namespaces without inheriting
source annotations. This adds one bounded, constant-factor rendering string and
linear parsing per selected field, without extra source lookups or stored metadata.
Consumers require the supported selection version and matching seed, generation,
owner and field identity before applying draft-only source emphasis.

Structured ability/feat self-effect UUIDs use the same attributed relationship
preparation and exact identity resolution as other authored links. The relationship
policy version invalidates old preparation when these occurrences are added; no
SQLite schema migration is required. App-service attaches verified navigation to
the shared activity projection with one bounded relationship read per selected
record. Missing targets remain readable references, never inferred name matches.
Strike-effect names remain authored labels without speculative cross-record links.

Feat prerequisite entries are selected as individually addressed rich fields under
`/system/prerequisites/value/<index>/value`, following pinned feat embed semantics.
Selection identity `structural-source-sections/v4` invalidates prepared/search
projections when these fields are added; setup re-prepares from the configured
compatible source before readers admit the new artifact. This requires no schema or snapshot migration. Array positions and
unavailable entries remain explicit; renderers never parse or fall back to raw markup.

Item provenance includes the declared open `flags.core.sourceId` namespace and
`_stats.compendiumSource`. Duplicate or non-string core source identities do not
supply a resolved target. Relationship policy `typed-authored-occurrences/v6`
also retains literal compendium targets from atomically interpreted, non-ignored
GrantItem rules and ancestry/class/background feature lists. These DeclaredGrant
occurrences retain exact owner and source-field attribution; they are references,
not evidence of active or applied grants. Injected targets are not resolved or
expanded. Predicates, alterations, level gates and grant lifecycle behavior are
not evaluated. Actual owned ItemGrant/GrantedBy occurrences remain distinct.
Older relationship preparation requires normal source-backed republication;
the schema and source snapshot codec are unchanged.
Contextual consumable reading is a transient app projection:
`target` preserves the authored citation while optional `contextual_target` points
to the checked embedded spell. It does not replace the stored graph edge.

Consumable query kind/type live on the shared physical projection for root and
immediate actor equipment. Workspace migration 4 adds their state/value columns;
authored-query/v3 and catalog v6 rebuild accelerators from retained typed snapshots.
The migration preserves saved state and does not change the source snapshot codec.

### Encounter status migration

Workspace migration 5 added saved-domain `hazard_disabled`, defaulting existing
participants to false and restricting true to hazards. It preserved HP,
conditions, resources and reference data.

Workspace migration 6 converted defeated hazards to disabled while preserving HP
and creature status. The release schema retains the constraint that prevents
hazards from storing the creature defeated marker.

### Encounter condition system

Workspace migration 9 applies the condition system directly after the published
party (7) and trait vocabulary (8) migrations. It adds scoped condition inputs,
extra-action restrictions, immunity overrides, typed parameters and independent
application origins, plus
participant dying-tracking, mortality, level overrides and death thresholds.
Everyone and selected participants remain distinct scopes; unspecified,
unrestricted and restricted extra actions remain distinct states. Notes are
optional guidance, never executable rule input. No intermediate development
schemas or conversion of prototype fields are part of this migration.

Saved `max_hp` remains pre-condition capacity. Derived condition statistics never
charge persistent consequences on reads. App-service prepares explicit bounded
events; local-state applies their condition/HP changes, pending decisions and
versioned receipts atomically. Application identities stay consumed after removal,
so a retry cannot grant the same consequence again. Consumed condition grants are
recorded application identities that suppress repeated consequences.
Unconscious-created Prone remains after waking. Persistent-damage comparisons retain exact episode/source
membership; boundary claims prevent replaying completed turn processing.

`encounter_command_receipts` retains Next-turn request, intent and boundary
identities alongside committed event outcomes in distinct command families.
`encounter_outgoing_turns` holds at most one typed pre-advance snapshot per
encounter and references its turn receipt. Advancement commits the receipt,
context replacement and next turn together. Migration 26 introduced the compact
turn receipts and retained the latest snapshot per encounter. Migration 35
consolidates the durable receipts and removes the obsolete initiative, rest/reset
and preparation-only records. Rest/reset clears current context and retains
committed event and turn receipts. Retries recover before revision/source guards.
Only the current completed boundary
is actionable. This snapshot represents the current turn review context. Closing
the notification changes no saved state.
There is no acknowledgment queue or persisted action-attempt/relationship workflow.
Spell reminders and optional strike context are read-only projections. Spell
resource writes and retained dice use their existing guarded mutation owners.

Encounter exchange uses a versioned document independent of the workspace
schema. Local-state captures all encounter-owned tables in one read snapshot
and restores a new encounter in one write. Restore remaps participant,
condition and boundary identities, including historical condition IDs, and
keeps committed effects and claims linked to their typed receipt outcomes.
Source-bound request intents remain historical evidence. App-service reports
missing or changed reference data, and the CLI owns file publication.

This saved-domain migration preserves reference artifacts, parties, lists and
existing encounters. Published migrations 1–8 remain unchanged.

### PF2e 8.6.1 reference preparation

The current source contract includes ammunition as an equipment family. NPC skills
are keyed authored entries; character movement is runtime-derived and has no
source-backed movement projection. Table result content uses `/description` and
structured references use `/documentUuid`, resolving only explicit compendium UUIDs.
The initial 8.6.1 preparation used query catalog v9. Its query projections used `authored-query/v5`, content
selection used `structural-source-sections/v4` and relationships used
`typed-authored-occurrences/v5`. Preparation identities govern derived refresh;
workspace migrations 18 and 19 provide the additional query columns. The exact
preceding 6.12.4 model can be replaced from compatible source while preserving
saved state; its snapshots are never decoded by the new model (ADR0052).

### Published native token counts

Each exact `embedding_models` row can carry a digest of its published
input hashes and exact tokenizer counts. The digest excludes pending vectors.
Schema 38 adds the nullable column. A source build earns the digest by checking
the counts before publishing it in the same transaction as the registry. Older
workspaces use fresh tokenization until the first successful source publication.
The migration itself only adds the column.

Ordinary ingest reuses counts from a verified registry snapshot only when the
current raw input hash and full model identity match. A mismatched digest for
the model in use stops the build. Explicit index validation checks active
digests, and explicit index rebuild verifies counts afresh. Maintenance recovery
retains its reference-data checks without consulting the optimization proof.

### Published corpus embedding assets

An asset supplies one profile's published vectors to the existing build
selection path. Its gzip stream starts with the eight-byte format identifier
`ATLSEED1`, followed by a little-endian u32 header size and a JSON header.
The header records the producer commit, source revision and fingerprint,
reference preparation digest (including the bundled supplement), locale, full
model identity, and row count.
Each row contains a 32-byte input hash, little-endian u32 token count and
the model's little-endian f32 vector. Input hashes are unique and strictly
increasing. Asset revisions and format versions are independent.

A version 2 pin manifest selects an immutable base and at most one cumulative
delta per profile. The delta pin names the base SHA-256, and its rows must be
disjoint from those of the base under a compatible numerical contract. The
maintainer refresh accepts older flat manifests as base-only pins. Normal setup
loads the delta when an input misses the base. Release and refresh verification
authenticate every declared asset.

Setup authenticates each compressed file before parsing, checks structure and
numerical values, and uses bounded private build scratch for lookup. The current
prepared input's exact hash and token count must match under a compatible
numerical contract. The build tries local reuse first. Seed values enter private
selection and the existing atomic publication directly, so they do not create a
durable pending cache or require a schema change.

### Native embedding storage

Workspace migration 10 replaces the permanent numerical checkpoint cache, wide
per-profile passage keys and JSON trait-vector arrays in one transactional typed
conversion. It retains exact f32 bytes, model contracts, per-profile token counts,
source addresses, unit IDs, saved-domain rows and pending inference from preparing
jobs. Published and pending values may legitimately differ for a forced rebuild.
The conversion validates retained numerical evidence without decoding source DTOs
that might require a separate source upgrade. Existing migrations remain immutable.

Migration 27 converts occurrence-addressed document vectors and trait-only native
values into input-owned `native_vectors_<model hash>` tables. It validates every
old occurrence, full model/input/token identity, published checksum and f32 bytes
before deduplicating. Pending-only models and independently checksummed forced
results survive in the simple cache. Exact occurrences, trait chunks/centroids,
input IDs and saved state remain. Only after old/new coverage and bytes agree does
the transaction retire old vector tables, trait-only storage and job history.
No inference, source access or intermediate target schema is required.

Migration 34 retires Similar to Trait. It removes the centroid and seed-chunk
tables and deletes published native values whose only consumers were trait seeds.
Inputs shared with documents retain their vectors and IDs. Pending inference
keeps its independent ownership. A populated artifact advances its reference
generation in the same transaction. The migration preserves document vectors,
saved state and the published vocabulary compatibility ID. The
`trait-definition-centroid/v1` label is a historical compatibility identifier for
trait definitions.

One concrete publication owns build-local selection. Same-attempt selections win,
then exact published values, then unpublished cache and compatible published values.
Malformed pending bytes are cache misses. A mismatched input descriptor is also
a miss after confirming it has no published checksum, native vector or consumer.
The cache writer rechecks that condition before replacing the descriptor.
Newly inferred and cache-hit bytes become owned staging independent of eviction.
Reused published vectors remain stable handles. Explicit reference repair uses
only private inference staging. Per-batch sessions close before inference.
Atomic activation installs selected changes and reconciles document/trait consumers
using that same transaction connection. The embedding owner checks inference output
count, dimensions, finiteness and normalization once. Private staging/install reads
retain structural bounds; they do not repeat checksum or numerical scans. Durable
cache/repack reads verify shape and checksum. Numerical calculations and explicit
deep audit decode and check the values they consume. Centroids preserve f64 order
and repeated weights; numerical changes invalidate them even with unchanged text.

The cache retains one value per model/input key, with a 1 GiB logical-payload cap
and coarse oldest-first eviction. Eviction affects future reuse, not already-owned
publication data. This is not a staging quota or physical-space reservation.
Successful complete publication clears recovery data atomically; failure retains
useful committed recovery work. Ordinary publication does not run a complete
post-cleanup audit; `atlas index validate` owns that explicit operation. Ordinary
startup/reads never prune. Temporary selected numerical bytes and durable pending
bytes are reported separately. See
[ADR0065](decisions/0065-input-owned-reference-publication.md).

Vector maintenance reuses stable input rows and packs indexes only when at least
two blocks and 10% of allocation can be reclaimed. It uses supported vec0 public
DDL/inserts and file-backed temporary staging, not extension shadow-table writes.
The existing copy pass verifies durable bytes against their checksums before
replacing the table; untouched profiles are not scanned for this purpose.
Free SQLite pages are reclaimed separately through explicit setup/build maintenance;
this changes neither logical reference revision nor workspace identity.

### Manual encounter countdowns

Workspace migration 23 adds participant-owned manual trackers and saved remaining
rounds for non-round conditions. It rebuilds the saved condition table to permit
explicit turn timing for every supported unit, preserving condition IDs, deleted-ID
high water, source metadata and existing unresolved durations. Old baseline and
outgoing-turn payloads decode absent trackers/progress as empty/unconfigured.
The reference artifact and snapshot codec remain unchanged. See [ADR0055](decisions/0055-encounter-condition-evaluation.md).

Workspace migration 24 adds encounter round length (six seconds by default) and
converts configured non-round progress to exact seconds. Its typed backfill also
converts tracker, creation-baseline and outgoing-turn payloads from migration 23's
six-second representation. Changing round length preserves remaining elapsed time;
round-unit durations continue counting turns. The old remaining-round storage
column and tracker payload path are removed in the same migration.

Workspace migration 41 saves manual tracker positions per participant. It assigns
existing positions in the prior tracker-key order. New trackers append, while
updates retain position. Snapshots continue to carry tracker order through their
existing arrays, which restore uses to assign positions.

### Encounter GM adjustments

Workspace migration 46 adds participant-owned GM adjustments. Current rows
retain their stable IDs, order, original duration and exact remaining progress.
Historical gameplay and turn snapshots decode absent adjustments as empty.
Existing workspaces begin with no GM adjustments. Recovery from the previous
schema captures the saved state before the adjustment table exists.

Historical standalone exports used version 2 and workspace archives required at
least version 3.0 when carrying adjustment state or history. Schema 51 stores
archive membership on live and frozen encounters. Schema 57 adds
`encounter_tags` to live encounters. Tagged encounters require standalone
version 5 or workspace archive 8.0. Untagged encounters retain version 4
and archive 7.0 respectively. Atlas still reads older formats. Encounter import remaps turn anchors with participant identity.
See [ADR0051](decisions/0051-persistent-workspace.md) and
[ADR0055](decisions/0055-encounter-condition-evaluation.md).
