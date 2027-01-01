# ADR0051: Persistent workspace and bounded database operations

Status: accepted; numerical ownership, recovery, captured-input publication and
publication assurance amended by [ADR0065](0065-input-owned-reference-publication.md).

## Context

Replacing a generated reference file separately from mutable state makes upgrades,
reference identity and composed reads harder to keep coherent. Atlas needs a stable
upgrade baseline before release, incremental source processing, reusable expensive
inference and room for additional saved domains. The release upgrade floor is
workspace schema 41. Maintenance downtime is an accepted product tradeoff.

## Decision

Use one persistent SQLite workspace in application-data storage. Source checkouts
and model assets remain external caches. Normal setup and source updates must not
replace the workspace file or recreate user tables.

`atlas-storage` owns connections, process admission, bounded read/write sessions,
migration execution and backups. It does not import domain crates. `atlas-runtime`
composes domain-owned SQL into one ordered, checksum-verified migration ledger.
`atlas-index` owns reference schema, queries and publication validation;
`atlas-local-state` owns saved-domain schema and operations. Both use rusqlite on
the same caller-owned connection for a composed operation. App-service receives
typed capabilities rather than a raw SQL connection.

Each read operation has a bounded transaction. Idle workers retain inference and
configuration, not database snapshots. Source-derived mutations verify reference
and entity revisions inside their write transaction. Durable receipt recovery
precedes stale-preparation checks, so a lost response can be recovered after an
update without rolling again. Receipts have explicit persisted payload versions,
independent of presentation DTOs.

The caller owns final commit. Each multi-statement saved-domain action also has a
savepoint: an error or unwind cannot leave that action's partial changes available
for an enclosing caller to commit. Prior successful actions remain under the
caller's outer transaction. Failure to restore a savepoint abandons that outer
transaction.

### Release schema and migration admission

Fresh workspaces apply the frozen schema 42 baseline and subsequent migrations
through schema 61. Schema 42 is the minimum direct upgrade. The schema 42 checksum
still binds the original domain SQL and the retired cutover inputs, including
the schema 41 ledger fingerprint and bridge identity. Earlier builds can
upgrade an older workspace to schema 42.

Build each PR's new migrations from the schema at its target branch. Fold
schema changes made earlier in the PR into the final migration and preserve
the checksums of migrations already on the target branch.

Under exclusive update and access admission, storage authenticates the applied
ledger and lends runtime the read-only pre-upgrade snapshot. Runtime uses the
versioned workspace archive to capture saved work. It validates and stages the
archive before atomically replacing the previous sibling archive. Only after
capture succeeds does storage apply the SQL, backfills, validation and ledger
updates in one transaction. Failed migration leaves the completed archive
available for explicit restore. The upgrade path operates on the database in
place. Developer snapshots retain their separate full SQLite capture.

Schema 43 owns a typed preferred search model in a singleton workspace settings
table. Runtime reads it on the same admitted snapshot as the published profiles.
A default change updates settings alone. A model membership change publishes the
exact requested configuration, available vectors and preference in one reference
transaction. Ordinary publication clears a removed preference at commit.

Schema 44 adds the saved list archive flag. Existing lists start active. The
flag affects ordinary list enumeration while keeping list identity and
membership available to callers that address a list explicitly.

A referenced-table reconstruction can opt in through its checksum-bound
backfill contract. Storage suspends foreign keys for the whole pending migration
batch and runs a final foreign-key check before commit. All migrations in that
batch must account for skipped foreign-key actions. Enforcement is restored
after the transaction. Schema 45 uses this reconstruction path for encounter
participants.

### Publication and recovery

One publisher owns source/configuration updates. Preparation can run while ordinary
operations continue: publisher ownership does not hold the exclusive access lock
or a long-lived SQLite write transaction. Normal source publication uses one
immediate transaction. Data-only publication admits readers on committed snapshots.
Main-schema changes require exclusive access. SQLite rejects structural SQL during
shared admission, and an attempted structural update rolls back before retrying
under exclusive admission. Recovery and repair use exclusive admission. Publication advances the
reference revision with its writes. It adds no durable maintenance marker; failure
restores the prior committed state and permits readers to reopen it. Pre-existing
markers still block admission. Schema/metadata upgrades and physical reclamation
retain durable maintenance and validated recovery. Expensive inference occurs
outside write transactions, with bounded recovery results. User-state edits do
not advance the reference revision. [ADR0065](0065-input-owned-reference-publication.md)
records why ordinary publication trusts unchanged data and keeps deep audit explicit.

Explicit reference repair can authenticate the workspace and read its requested
configuration while maintenance blocks product sessions. It binds preparation to
that workspace and revision without trusting old generated data. The final
exclusive transaction checks the ledger again, validates the replacement and saved
references, and commits the new revision, marker removal, and corrected source
configuration together.

Index owns one concrete prepared publication binding its context/inventory,
expected generation, prepared metadata and selected numerical data. Published
native values are input-owned; occurrence edits cannot overwrite another input's
bytes. Only new/forced selected values require owned numerical staging. The
publication transaction resolves reused handles through its own connection and
retains values until all document/trait consumers finish.

Unpublished inference results form one recovery cache with simple bounded eviction.
Selection is independent of eviction once owned. Successful complete publication
clears the cache atomically; staging/publication failure retains useful committed
recovery results and the previous publication. Ordinary reads and startup do no
cleanup or inference. [ADR0065](0065-input-owned-reference-publication.md) owns the
numerical lifetime and occurrence-budget rationale.

Startup authenticates an already-current migration ledger under shared admission,
without taking publisher ownership or scanning all foreign-key rows. A new CLI
process can therefore read during preparation. Pending migrations still acquire
exclusive ownership and validate foreign keys before commit.

Keep stable record identities when sources disappear. Remove obsolete current
content/projections and mark identities unavailable; saved references and snapshots
remain. Returning source keys reuse the identity. Requested configuration is
independent of active output. An optional model can prepare while the active
profile remains available, then activate under exclusive maintenance. Maintenance downtime is accepted; a
short final-only interval and continuous availability are not requirements.
Reuse vectors only with exact verified model/input identity. Schema or display
changes alone do not justify inference.

Source preparation binds every consumed file to a captured SHA-256 inventory.
Pack bindings and document/migration discovery use that inventory. A consumed
external file is checked against capture, then its data is owned and the original
is no longer consulted. Manifests/catalogs follow the same rule. Publication uses
that captured set; subsequent edits, additions and removals belong to the next
build. Missing/unreadable declared packs fail discovery before publication.

Public filter names express domain concepts, with explicit `embedded.*`
collections. Embedded predicates match immediate children only; a root-kind filter
never changes their meaning. Standalone-or-embedded matching requires explicit OR.
Preserve same-entry semantics and unavailable values. Retired pre-release paths
fail explicitly rather than silently translating or dropping clauses.

## Consequences

One file enables ordinary joins and coherent cross-domain transactions, but SQLite
still serializes writes. Long computation must not hold a write transaction.
Maintenance can take longer than a few minutes for expensive source changes;
progress and interruption recovery are required, not an assumed timing guarantee.
Application-managed admission must cover CLI and web callers. External SQLite
tools are outside this coordination protocol.

This supersedes ADR0030's separate-file decision and the immutable-file lifetime
parts of ADR0046/0049. Snapshot authority, typed projections, revision checks,
bounded retrieval, receipt idempotency and profile-scoped ranking remain.

Changes to this boundary require production lifecycle integration,
delta/backfill/checkpoint tests, consumer replacement and matching architecture
guidance. Isolated storage tests do not establish those obligations.

## Disposable build staging

Product preparation stages checked record metadata and occurrence attribution in
one owned attempt directory. The concrete publication binds complete source/context
and expected workspace revision. Private child streams retain observed allocation
bounds, counts and fallible typed decoding without per-frame checksums or repeated
whole-file authentication. Update ownership permits safely cleaning recognizable
abandoned attempts for that workspace; live child handles close before cleanup.
This keeps rich source/HTML state bounded without introducing another persistent
store. The writer owns SQL and internal identity allocation, and all input sources
use the same fallible streaming contract. Record append seals compact identity
facts; one per-root bundle supplies component digests and derived write inputs.
Missing digests mark components changed. Ordinary ingest trusts unchanged components;
explicit deep audit reconstructs expected semantics independently.

One repeatable stream pairs native text and occurrence metadata. Bounded windows
prepare once, select reusable values and infer missing inputs. Every occurrence
and ordered trait repetition survives numerical deduplication. Only misses load
an inference session, whose lifetime ends with its profile. New/forced values are
staged, while published values remain stable input/checksum handles. Compact
capture/resolver identities, live sets and component digests grow with corpus size;
model memory and observed process RSS remain separate measurements.

### Progression outcome storage

Schema 58 separates generated outcomes from prerequisite and feat-access
edges. An outcome can have a target rank, selection, duration, explicit
threshold, timing trigger and earliest supported level, while a prerequisite needs an exact expression path. Separate
constraints keep those checks local to each relationship. In a private
comparison of 1,933 outcomes on the same source, the dedicated table used
220 KiB less than the tuned combined table. Exact search tied and forward
paging was slower. The separate table keeps a compact `WITHOUT ROWID`
owner sequence. These measurements describe the comparison corpus.

In an earlier PF2e 8.7.0 benchmark, the table and its two indexes
used 1,304 KiB for 3,734 occurrences across 1,379 providers. SQLite used the primary key for
provider reads, the subject and rank index for exact filters, and the target
index for reverse navigation. A fresh build and a schema 57 upgrade agreed
on the occurrences and the 7,585 retained relationship witnesses.

The index keeps those finite lookup rows. Direct index probes serve exact
filters, facet counts and reverse reads without decoding sets or combining
overlapping membership predicates. The source grant owns the decision.
Schema 59 keeps the finite index and stores each complete provider decision
once, in a keyed part of `record_progression`. Reads select the requested
parts and use exact effect addresses. Replaying source interpretation on
each visit made linked evidence and declarations a second read-time policy.
A single document per provider would require decoding every grant to display
one page. Keyed parts avoid both costs. An inbound-only target can use the
reverse index without a provider header.

Keeping a prompt on its sole grant makes that grant independently readable.
A prompt shared by several grants needs a single definition on the provider.
For example, Stargazer passes the chosen skill to Assurance. A page containing
only Assurance must still describe the eligible choices without loading the
training grant. A producer ordinal identifies the definition even if an
unrelated prompt was omitted.

Directed awards use the existing edge table. A condition can govern several
effects together and stays on the prepared decision. Readers retain the
effect address through presentation because identical ranks can belong to
different stages or alternatives. Only preparation consults source declarations,
including for schedules displayed as tables. Indexing each finite
result separately keeps exact filters and neighbor discovery inexpensive.
Publication checks the complete projection. A normal page resolves only
its requested witnesses. Deep validation detects damage outside those pages.

Schema 60 adds the optional immediate contributor to an award. A provider
can offer one choice whose members come from several other records. For
example, Psi Development offers a second cantrip, and The Tangible Dream
supplies Imaginary Weapon as one possibility. The pick belongs to the
provider. The contributor and member restriction belong to the addressed
receipt. A selector in the source can implement a conditional award without
creating a new pick. See the [Second Adept ruling](../../development/progression-rulings.md#second-adept).

A partial index on contributed awards lets Search constrain both records on
one occurrence and lets Progression page the decisions a record contributes
to. Matching against grant JSON would require decoding unrelated grants.
Adding another directed edge would make ordinary traversal imply access
through the contributor alone. The outcome and its award already share an
address, so the outcome needs no second copy of the contributor.

Schema 61 rebuilds the generated outcomes table and its indexes to allow
`spell_rule` and `spell_receipt` and a checked, nullable spell benefit.
Contributed awards keep their existing operation. Migration carries older
rows with the discriminator absent until reference preparation replaces
them. Search can match target, timing, selection and benefit on one effect
without expanding a spell list into awards or interpreting grant bodies
during filtering. A named curriculum member shares one pick budget with
the other members of its rank. A branch can extend that budget's domain.

Resolve curriculum sections and domain columns from ordered source
references during preparation. Keep reviewed terms for rules the links
cannot express. The grant holds the effect, and the existing selector
header identifies dependencies. A later archetype slot can trigger learning
from an earlier supplier. Preserve both effect addresses when composing
that choice. A slot alone proves capacity. Rebuild the prepared generation
when the interpretation changes so an older address cannot silently bind
to another grant.

Keep `SpellList` separate from `Spellcasting` even when both mention the
same tradition. An innate cantrip, a repertoire increase and a slot benefit
can all target a casting tradition without granting access to its list.
The class feature grants the list once. An earlier option can determine
which list applies. The typed condition travels with the outcome in both
directions. The spell catalog supplies no award witnesses.

Keep the spell benefit on the receipt. For example, a cleric list offer
has a list rank and no decision slot. An innate grant can instead carry
rank changes tied to proficiency. Putting these facts on the target would
change unrelated routes to the same spell. Similarly, store each class’s
daily totals once on its schedule. The casting feature resolves that
schedule by its verified binding. Treating the table cells as additional
awards would overcount slots and obscure ranks a class loses.

Schema 58 accepts destination ranks 1 through 4 for both floors and
increases. The operation determines whether a prior state is implied.
This lets a temporary increase start at Untrained without adding a
zero-rank grant or a separate policy table. Detailed permitted uses are
retained in the prepared grant. The migration checksum includes this constraint.

Source preparation owns these facts. A choice in an individual build would
need its own occurrence identity and the facts applicable at that point.
The generated ordinal is local to a reference publication. The saved-domain
schema and archive contain no choice history.

## Saved-domain integrity

Schema 57 adds `encounter_tags` keyed by parent ID and label. Reads and writes
resolve an owned encounter, and parent deletion cascades. Existing encounters
start untagged. Labels are live metadata, so restoring a turn cannot undo a tag
edit. Lists keep their existing storage. Both domains trim labels, ignore blanks
and preserve the first spelling of each case-insensitive match on one item.
Suggestions combine saved spellings across items without assigning a global identity.

The encounter root has one checked archive flag. Only an explicit archive or restore
edit changes membership during play. Schema 51 maps the former Archived phase to
true and Draft, Running and Complete to false. Each frozen turn snapshot retains
its own membership. Before upgrade, the recovery archive retains the historical
status on each live and frozen root. Participant kind, variant and side are closed SQL enums.
Readers reject unknown saved values, including provenance enums, rather than
interpreting them as defaults. A participant's encounter/key pair is unique;
pending consequences, boundary claims and consumed application markers reference
that pair. Consumed markers may retain a null or historical condition ID after
its live source is removed.

The encounter's current participant references the same pair with deferred
checking. Participant removal clears that pointer before deleting the row;
encounter deletion still cascades through its saved children. Reconstruction
preflight rejects invalid enums and missing or cross-encounter references with
the affected row's identity. It preserves all data on failure and does not infer
a repair. The retired adjustment table is removed only when empty; historical
rows require an explicit preservation decision.

### Saved-state ownership

List and encounter reads accept a key or a slug. Whole-resource deletion
uses the owned stable key within one transaction so a retried deletion cannot
resolve to a new resource after slug reuse. Encounter Settings reads its
metadata and revision from saved state without presenting participant records.

Product access to saved lists, parties and encounters uses an owner bound to the
consuming transaction. The local CLI and web runtime resolve the seeded `local`
principal by key when they request saved-state capabilities. Missing local
ownership fails that access. The caller's document, slug, stable key or child ID
does not establish ownership.

Bind the owner explicitly on root inserts and root lookups and mutations.
Access children through an owned parent in the same transaction, including
list-scoped retrieval and filtering, encounter turn snapshots and receipt
recovery. Verify the parent before inspecting a stored receipt, then preserve
receipt recovery before the existing revision and reference checks. Import uses
the destination scope.

Resolve an encounter event’s slug once. If preparation or the write
fails, check for a concurrent receipt under the same owned encounter key,
request ID and intent. Recover that result only for a match. Retain the
transactional receipt check and revision guards even if preparation
already read the roster.

A restored list can use any distinct signed 64-bit positions. Preserve
their order on import. When rewriting order, stage rows in unoccupied
nonpositive positions before assigning 1 through the item count in the
same transaction. Positive positions can compact directly in ascending
order. Compact on append only if the largest position has no successor.

Roster positions and initiative tie slots are positive and below the signed
64-bit maximum. Participant tracker positions may reach that maximum. Compact
only the exhausted sequence inside the write, preserving identities and relative
order. Keep exact integers in archives. Product responses convey list and roster
order through their arrays so clients can preserve it without rounding a stored
position. Mutations address rows by key.

For a batch of initiative changes, apply the requested moves in order in memory,
including ties among participants without initiative. Preserve an existing tie
slot on edits that leave initiative unchanged. Stage moving rows in distinct
negative slots and persist their final assignments once. Compute revisions
from the logical edits, including intermediate moves, independently of those
temporary slots. Check revision increments against each saved domain's bounds
in Rust. A range failure rolls back the write.

Saved-list display names are unique within the destination owner, including archived
lists. Compare names case-insensitively after trimming surrounding whitespace.
Check creates, renames and portable imports inside the saved write transaction.
An explicit import replacement can retain the destination list's name. Slugs and
stable keys continue to address lists independently of this display-name check.

Public reference-only reads do not acquire a saved owner. Workspace-wide
maintenance, migrations and backups operate on the complete workspace. When
adding saved access paths, cover the scope using a foreign owner's key or child
ID, or a slug shared by two owners as appropriate to the operation.

### Shared characters and party rule references

Every saved PC has an independent owner-scoped character identity, including
manual entries with only a name. Level and an imported Pathbuilder reference are
optional. Parties own ordered memberships, unique per character and party. A
character can appear in several parties or have no memberships. The owner-bound
party write appends a membership without rewriting existing rows. If a restored
roster exhausts the position range, the write renumbers it in the same order. Removing a
membership or deleting a party preserves the character. Character edits and
bulk level changes update its canonical data across all rosters.

A character owns the imported ability labels, choices, automatic record keys and
explicit link corrections. Encounter PCs reference that character directly for
live rule reading. Their name/level snapshots and combat state remain
participant-owned. Explicit character deletion removes memberships and detaches
live references while preserving encounter participants. These writes check
owner and aggregate revisions within one workspace transaction. Adding a party
also checks the reviewed character revisions.

Schema 47 promotes each existing saved party member independently, retaining
its key, name, level and roster position. It adds character-creation
receipts and the typed PC-addition family of encounter receipts. Receipt intent
binds the original normalized request, and replay precedes mutable guards after
owner authentication. Historical receipt targets may have been deleted. A replay
returns its original outcome and never recreates a deleted character.

Workspace archive 4.0 carries independent characters, memberships, associations
and creation/addition receipts. It is required whenever any of that state is
present, including historical receipts with no current character. Older supported
archive members normalize into distinct characters during validation. Standalone
encounter files retain participant state and omit workspace-local character
associations and PC-addition receipts.

Schema 48 adds the optional original Pathbuilder export to the character row.
Re-import replaces the source and the rule reference together under the existing
character revision guard. Rule lookups continue to read the compact reference.
Existing characters receive no synthesized export. The complete source describes
the imported build and retains unfamiliar fields. App-service reads verified
facts on demand, independently of the current character name and level. A save
carries the admitted export and its authored identity together. The saved-state
write compares the resolved rule reference with those authored facts. Older
export shapes may reproduce a legacy receipt intent but cannot create or replace
a saved export.

The shared character sheet prepares a read-time Foundry `CharacterSource` and
its owned items into one sheet view. Manual characters supply their stored name
and optional level. The Pathbuilder loader maps verified export fields and
occurrences into those types within the owner-bound reference snapshot. Atlas
retains original export bytes, occurrence identities, corrections, unresolved
entries and export-level totals alongside the prepared read. Compendium
definitions and owned item state have separate authority. The separate CLI
context uses source evidence and the original presentation labels. Re-import
compares authored facts and formats the changes afterward. It keeps casting
entry identity and spell occurrence counts within the comparison.
A feat without an integer acquisition level keeps its authored identity and
rule link in Feats & features. Import details retain its original level text.

Published pregens use the checked Foundry actor from the same reference snapshot
as the record read. Character preparation applies verified Foundry defaults only
to suitable authored source. Unknown imported values remain unavailable.
Admitted facts and owned items appear in the shared sheet or open at an exact
address through the existing record reader. Sheet preparation stores no additional
character data. Combat HP and conditions belong to the encounter participant.

The shared preparer assembles sections once from the typed actor, admitted item
occurrences, and source evidence. The Pathbuilder loader uses one checked item
definition for base facts and the reference link. The CLI and import comparison
retain their source reports, including comparison against a saved character with
only a compact rule reference. Ordinary prepared spells carry spent state per
occurrence. Ranked slot pools carry a remaining counter when the mode and source
establish it. Pathbuilder's exported capacity and preparations omit runtime state.

Pathbuilder creation and refresh receipts bind the exact accepted export text
through a digest. A version marker selects the full import intent for new
receipts and the original intent for legacy receipts. A refresh records its
request ID and digest in the same transaction as the character update. Multiple
refresh receipts can identify one character. A replay authenticates the owner,
checks the original intent and reports whether the target still exists.

An encounter adds a saved character, creates a linked manual character or
adds a reviewed party. Import a Pathbuilder export or assign a membership in
the character or party workflow first. Preserve the null party slot in the
single-PC intent digest so older equivalent requests still match. A replay
reports the original keys even when the participant has since been removed
or linked to another character. Restore still accepts historical direct-import
and party-assignment receipts and unlinked participants, including their
independent initial current and maximum HP.

Schema 49 extends encounter command receipts with `record_addition`. Its
encounter-owned row acknowledges the batch independently of the participants'
later state. The canonical encounter key supplies the entire acknowledgement.
Both archive formats carry a tagged record-addition outcome. An encounter copy
preserves the opaque request ID under its newly allocated key. A workspace
restore preserves both identities. Readers predating the new outcome reject
the unknown tag during decoding. Existing file versions remain sufficient.

Schema 50 adds owner-scoped receipts for creating an encounter with its first
creature or hazard. Confirmation writes the encounter, the participant batch
and the receipt in one transaction. The receipt binds the request ID and
normalized intent digest to the original encounter key. It survives deletion
so confirming a lost response cannot recreate an encounter. An encounter copy
has an independent creation history. The migration adds an empty table.
Creation with tags binds the normalized nonempty label set to the intent.
An empty set retains the original digest so pre-upgrade retries still match.

### Inline Markdown and custom turns

List descriptions, saved list item notes, encounter GM notes and participant notes store
Markdown in their owning rows. Atlas record links store exact record keys in
Markdown link destinations such as `record:spells:harm`. These are soft references.
Recovery preserves the written destination and the known record identity, and
allows restoration when the target is unavailable.

Custom turns use the `initiative_entry` participant kind and the shared initiative
ordering. Their name, fixed count and note belong to the encounter. They use
the current-turn pointer and do not receive actor state or count toward
difficulty. Schema 45 expands the participant-kind constraint and preserves
the existing IDs and dependent state. The saved prose columns carry forward as
Markdown in their existing storage and wire shape.

## Workspace recovery archives

The runtime captures all saved owners, lists, parties, encounters, referenced
identities and requested reference configuration on one authenticated read
snapshot. Local state owns the saved data, including receipt identity and the
condition ID allocation floor. Index owns requested reference configuration.
For manual backups and schema upgrades, flush and rewind the staged file,
then validate those bytes with the restore reader before syncing the file
and publishing it. Manual backup refuses an existing destination. An upgrade
replaces its previous archive atomically after validation. Report a directory
sync failure separately because the new file is already visible. Restore
validates its input and applies it to an empty saved state in one transaction
on a current-schema workspace. Generated reference data and the SQLite
migration backup have their own storage lifecycles.

Archive versions advance independently of the database schema. A backup with
at least one tagged encounter uses `8.0`. Other current-format encounters use
`7.0`. Capture before schema 57 reads encounters without labels. Without
current-format encounters, capture emits
`6.0` for encounter creation receipts, including deleted encounters, and
`5.0` for original Pathbuilder exports or their versioned receipt history.
Backups that carry complete imports contain the original JSON, including
biography and custom player fields. Capture emits the legacy `4.0` shape for
other shared characters and their creation/addition receipts. Other workspaces
use `3.0` for GM adjustment state or
history, `2.0` for archived lists and `1.1` for other saved state. Readers that
predate a required archive major reject it before restore. Current readers
can restore historical member-owned PC references from version `3.0` and treat
lists in backups from before schema 44 as active.
Version 3 standalone encounter exports and workspace archive 7.0 encode archive
membership as a boolean. Readers import historical standalone v1/v2 and workspace
archives through 6.x by translating their saved phase. Historical standalone
exports with adjustment state or history required version 2.

Standalone encounter exports use version 5 when tagged and version 4 otherwise,
including exports without reference data. Store tags on the document or recovery
entry alongside the snapshot. Omit the field for untagged entries and reject
it in earlier formats. Versions 4 and 5 permit content hashes for records linked
only from encounter or participant notes in the current encounter or its frozen
outgoing turn. Import still accepts versions 1–3 under their original rules,
which permit only participant record hashes.

Custom turns use a detectable participant kind value. Older readers reject
archives and standalone encounter files containing that kind before writing.
Bump the minor version for compatible additions. Older readers can ignore optional data when doing so preserves saved
behavior. Use a detectable behavioral value for new behavior that an older
reader must reject before writing. Bump the major version for incompatible
changes that cannot be represented safely under that contract. Translate
historical values explicitly when their representation changes. New readers
support archives from prior supported releases and published nightlies, across
major versions. Keep frozen format fixtures and exercise them in offline tests
as the format evolves.

## Development snapshots

Whole-workspace developer seeds are storage-owned snapshots, not a second live
reference store. Capture holds shared update/access admission and uses SQLite
backup to include committed WAL contents. Installation verifies a staged clone or
copy before publishing only to an absent path under exclusive admission. It never
migrates, replaces existing saved state, or shares writable pages with the seed.
Developer snapshots use missing-only publication and produce closed standalone
SQLite files.
Developer manifests and tool retention belong to atlas-dev orchestration.

## Implementation evidence

The migration/session APIs, shared schema, state-preserving reference writer,
versioned receipts, durable embedding checkpoints, component classification and
incremental source/preparation reuse are implemented. Requested configuration is
checked under update ownership before preparation; setup permits source
reprocessing when a component needs more than a projection-only backfill.

Storage tests cover cross-process admission, abrupt process exit, interrupted
maintenance and migration while recovery is pending. Runtime regression coverage
exercises automatic query backfill while retaining saved lists, encounter state,
vector bytes and reusable checkpoints. CLI tests protect workspace retention
during cleanup and fail-closed handling of inconsistent schemas. Recorded Rust,
frontend and real-browser gates establish local implementation evidence for their
tested inputs. Native-model inference, full-corpus performance and hosted-CI
acceptance require separate evidence for the candidate under review. The
[database ingest benchmark](../../research/database-ingest-revision.md)
records the dated candidates, corpus observations and their limits.

Physical free-page reclamation runs only during explicit maintenance, outside a
SQL transaction under exclusive admission and a durable recovery marker. It keeps
workspace identity and logical reference revision; interrupted reclamation uses
the existing validated maintenance recovery. Before starting, storage checks free
space on the workspace and SQLite temporary volumes, conservatively budgeting
twice the logical database size on each. Insufficient or uncheckable capacity
skips optional reclamation without setting maintenance or failing the completed
reference update. The preflight cannot reserve capacity against other processes.
Startup never vacuums implicitly.
