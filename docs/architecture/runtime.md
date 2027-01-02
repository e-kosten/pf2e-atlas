# Runtime architecture

Runtime reads use the source-backed reference portion of a persistent workspace. Build-time admission,
filesystem discovery and developer reports remain separate from product retrieval.
See the [overview](./overview.md) for crate ownership and the
[artifact contract](./artifact-contract.md) for storage/validation.

```mermaid
flowchart TD
    source[Foundry checkout] --> ingest[atlas-ingest: load and prepare]
    model[atlas-foundry-model: authored DTO and checked codec] --> ingest
    record[atlas-record: borrowed facts and content policies] --> ingest
    embedding[atlas-embedding: native model execution] --> ingest
    embedding --> contract[atlas-embedding-contract: model and input identity]
    index --> contract
    ingest --> index[atlas-index: checked writer and read APIs]
    index --> artifact[Persistent SQLite workspace]
    runtime[atlas-runtime: paths and readiness] --> search[atlas-search: retrieval]
    search --> index
    runtime --> contract
    search --> contract
    cli --> maintenance[atlas-maintenance: setup and repair]
    maintenance --> runtime
    maintenance --> ingest
    cli --> embedding
    cli[atlas-cli] --> runtime
    cli --> search
    cli --> app[atlas-app-service]
    web[atlas-web] --> app
    app --> runtime
    app --> search
    app --> local[atlas-local-state]
    local --> artifact
    runtime --> storage[atlas-storage: sessions and migration execution]
    storage --> artifact
    browser[React and Ant UI] --> web
```

## Managed workspace selection

Runtime resolves the active global workspace for desktop and CLI builds.
Explicit index overrides and repository mode bypass that setting. The first
launch can create the original workspace. A missing committed workspace needs
recovery. Ordinary probes inspect only the active path, so a broken inactive
copy cannot prevent opening the selected workspace. Switching checks both
copies. Setup cleanup checks both locations and the effective index, including
aliases, during planning and again under the setup guard before each removal.

The desktop host pins one explicit workspace for its running service. It uses
the bundled CLI for selection and pending switch operations. Recovery of the
original compares the exact state the user reviewed under the selection lock.
An intervening change requires fresh review. Pending switches have their own
guarded recovery path.
[ADR0070](decisions/0070-desktop-release-channel-transitions.md) owns channel
switching, commit timing and recovery. Source and model caches remain independent
of which workspace is selected.

## Pinned reference acquisition

Maintenance acquires the exact PF2e commit emitted by model generation from the
[canonical source pin](decisions/0052-pinned-reference-source.md). Managed
setup downloads the upstream commit archive over HTTPS. It bounds extraction,
checks the packaged tree digest and publishes a commit-keyed cache atomically.
Matching cached trees can be verified without Git. Explicit user directories
remain read-only.

Verification supplies ingest with an owned inventory of paths and content
hashes. Ingest checks the selected manifest, pack membership, migrations,
language catalogs, documents and notices against that evidence as it captures
and consumes inputs. A source's origin and the completeness of the selected
inputs are separate facts. A clean checkout with a custom manifest can publish
a subset. Only a verified tree with the canonical selection qualifies for the
full pinned reference checks. Seed export also requires matching publication
coverage, preparation, locale and model. Developer admission reports remain
available for unsupported sources.

The approved reference supplement is a bundled, normalized subset with its source
pin, mapping/extraction recipe and complete content notices. Normal setup and
check mode pass those bytes directly to ingest, which validates the manifest,
payload and notices and includes their identity in setup freshness.

## Source loading and checked records

Private TypeScript tooling resolves pinned Foundry declarations and emits modular
Rust under `atlas-foundry-model/src/source_model/generated`. Large extracted
graphs are ignored caches; CI regenerates/checks committed Rust. Ordinary builds
need neither Node nor the upstream checkout. The same generation pipeline publishes
standard-condition facts and guarded trait-immunity declarations. Condition pack
bytes have a separate generation digest; adding static rule facts does not change
the DTO decoding contract or require new reference SQL. Encounter evaluation consumes
compiled declarations and checked actor/saved facts under ADR0055. Generation ownership, recursive
identity, templates and authored profiles follow ADR0034–40.

Strict authored parsing and admission are distinct. Admission retains useful
records with explicit invalid members and diagnostics; malformed collection
members are not silently dropped or reordered. Specific rule interpretation stays
atomic and separate from generic Item rule retention. See ADR0041. Ingest's
`load_foundry_documents` preserves file order, bytes/hashes, provenance and explicit
quarantines/unaddressable outcomes; it does not construct product schemas.

`SourceBackedRecord` derives a checked key from an admitted DTO and exposes an
immutable body. Its shared traversal processes borrowed nodes using an active
owner chain, rather than storing a global inventory. Consumers request concrete
owner/content addresses. Family/common query and presentation views borrow actual
typed fields and preserve unavailable states. There is no DTO-to-AtlasRecord
normalization step or separately maintained runtime family authority.

`encode_snapshot`/`decode_snapshot` belong to `atlas-foundry-model`. Decoding reads
the tagged checked representation with version/identity/recursion guards; it runs
no source admission, defaults or repairs. Original complete source JSON is not
duplicated in the artifact. Developer source inspection can read the checkout;
normal runtime reads use the checked codec and work without it.

Glossary reference reads use the canonical reference-entry owner, retained evidence,
prepared definitions and persisted notices without opening Foundry files. A
record-backed definition points to its existing admitted record; it does not copy
that record's body or vectors. Traits retain their typed identities, exact source
memberships/references and stored semantic seeds under
[ADR0056](./decisions/0056-trait-reference-entities.md). Publication and schema
upgrades use the same bounded workspace and state-preserving migration owners.
`atlas record source` explicitly exports a product record's complete checked
snapshot and compact provenance through the existing retrieval/app-service path.
This inspection does not use presentation projections or read the source clone.
The shared model-owned JSON inspection helper preserves the codec's depth guards;
developer original-file inspection remains a separate hash-verified operation.

## Build and preparation

Product preparation requires complete discovery of every declared pack before
loading tokenizers or running inference. Missing or unreadable declared packs
reject the update; readable empty packs remain valid. Developer source diagnosis
continues to report unavailable packs without requiring publication admission.
Typed partial records and quarantined roots keep their existing admission policy.
A nonempty discovered inventory with no addressable records rejects publication;
zero roots are publishable only when complete discovery found no input files.

Ingest first establishes source/reference identity, then supplies explicit locale,
audience and resolver context to record-owned preparation and relationship policies.
The record itself remains a key and DTO. Content outcomes and resolved relationship
occurrences are separate derived outputs. Original bytes/provenance, admission
failures and detailed reports remain ingest/developer concerns.

The record crate compiles reviewed progression declarations once per owner.
Each preparation pass shares the decoded rule positions and checked literal
options for an item. Prerequisite leaves and casting requirements keep
the clause wording and source ranges separate from their domain operands.
Qualification, subject keys and the API use those same operands. A selectable
pool supplies its limits and restrictions in one typed selection. A rule
that cannot be decoded retains its position, so an unrelated failure cannot
renumber a prompt, erase valid awards or enable a duplicate prose fallback.
Conflicting evidence for the same prompt or sense can withhold that award.
For instance, the compiler checks a reviewed vision restriction against the
target across both sense rules and subfeatures before admitting a benefit.

Grant evidence and prerequisite clauses have independent source checks.
A changed prerequisite cannot invalidate training on the same provider.
Structured facts and common prerequisite grammar handle ordinary cases.
Reviewed choices bind to verified paths and prompt flags. The source
position identifies the current witness. A provider declares its dependency
on Additional Lore and inherits the checked schedule from that one target.
Unreviewed wording can withhold permanent qualification without supplying
an inferred expiry or prohibition. Aliases bind only inside a
unique matching clause. A reviewed alias keeps precedence over a record
whose title matches the entire condition, even if the alias target disappears.
The compiler checks that declared subjects are representable. Contributors
review the meaning of ranks and alternatives against the source.
A declared expression preserves the written
grouping and any residual text. A missing named option can remain as text,
while an inferred example disappears if its evidence fails. The underlying
open condition remains available. Access rules apply separately on each route.

Ingest prepares root progression after building a corpus-wide candidate index
with known excluded names. The interpreter preserves source field attribution,
alternative groups and unresolved text. Publication writes the expression and
its derived edges together. The progression edge table indexes record and
non-record subjects in both directions. Each authored prerequisite edge retains
its exact leaf path. Qualified leaves retain their own identity and a separate
association with any referenced record. A later source revision can invalidate
a previously unique target even when the dependent feat's text is unchanged.
The progression recipe participates in reference freshness independently of
passage text and exact numerical reuse. Source-backed verification covers
excluded names, while standalone validation replays the admitted evidence
and checks that the expression and its relationship rows agree. Companion
possession is a typed leaf without a record destination. A bundled catalog
supplies the reviewed routes, using admitted records, literal grants and
checked source choices. Its identity is part of the combined reference inputs.
Browser progression reads omit the companion directory while preserving
the requirements and direct relations. The CLI includes the directory. A capability links to its
immediate providers. The optional directory retains the ordered steps and
terminal edges. The index reads adjacent choices from the published paths
in either direction and skips native class choices with their own occurrences.
A restricted choice supplies navigation only. It cannot establish possession
or add a general offer to Search. A link from a qualified
requirement to a general companion subject is separate from the traversal
edges and supplies no proof about that qualification. Build conditions retain the distinction between selected options,
character facts and deity permissions. Exact positive selections can have
prerequisite edges. Exclusions and affiliations without an equivalent source
record remain conditions. Progression displays these requirements without
checking a character's eligibility.

Atlas also prepares exact feat access from scoped archetype journal listings,
checked class choices and multiclass selectors. Each access fact identifies
the offering source and its evidence. Ingest collects the admitted evidence
before resolving the routes. Publication replaces the full derived access
set in the same transaction as the source records, so a changed journal can
update an unchanged dedication. Index validation replays the access routes
from checked evidence and compares the complete set. The app service uses
the class reader's indexed class feat predicate for native and multiclass
pool membership from typed class keys. Multiclass pool discovery and pagination
use the same selector resolver. Discovery requires one supported selector and a
matching first feat. A valid later page can be empty after the pool is exhausted.
Scheduled and fixed grants share the same checked facts across Progression pages, record hints, and Search. During preparation, verified class slots establish scheduled levels. Readers
use the published class schedule and directed award rows.
The class schedule is also the authority for scheduled feat choices. The
service checks the owning class, field, position and level before opening a
pick. A class overview only lists the occurrences. Opening a pick resolves
its groups in batches. A named archetype offer uses its own level and cost.
Keep each supported witness, count distinct records across groups and apply
the immediate downstream count filter before paging. A required dedication
uses a checked class archetype entry. Changing an answer affects this visit
alone. No scheduled pick adds a reverse grant or contributes to class totals.

For restricted Skill picks, a positive skill proficiency in any branch
can establish a discovery match. Keep the original ranks, other branches
and access conditions. The reviewed exceptions and feature identities live
in [the feat declarations](../../crates/atlas-record/src/progression/feat_slots.json).
Skillful Lessons admits mental skills and Lore. All five verified methodology
skills already qualify. Stylish Tricks admits Acrobatics plus the selected
style skill. Without a style, show which styles support each possibility.
A missing association cannot admit a feat to a restricted pick.

Progression pages keep the offered level, printed feat level and selector
level distinct. In the browser, Adopted Ancestry presents the verified ancestry
choices before their native feat pools. The CLI retains the expanded
potential feats. Reverse access identifies the matching
ancestry pools and preserves the GM condition. Neither view establishes a
character's eligibility.

Versatile heritage feat access is stored with root progression. Checked
`countsAs` rules and explicitly named feat pools in admitted heritage descriptions
supply the access facts and their source locators. The rules take precedence
when both sources name the same pool. The admitted reader applies each fact to
exact trait membership on ancestry feats. The heritage family read lists the
nonempty levels of those pools, and the same membership supplies Graph edges
and the **Has progression** and **Progression from** filters. Heritage choices
from a parent ancestry are independent of these feat pools.

For native ancestry feats, the ancestry provides access in List and both
Graph directions. Atlas cites the eligible heritage with the lowest record
key that supplies the ancestry slug, along with the feat's trait. That
citation never establishes that the player selected the heritage. For
example, Resilient Chassis still requires Defensive Automaton in the
Automaton feat pool. Native feat occurrence IDs now use the ancestry as
provider. Record links and saved records are unchanged. This correction
uses existing indexed facts and requires no additional refresh.

During source preparation, `atlas-record` interprets admitted records
against the complete inventory. A shared condition tree preserves ordered
groups and tests. Entry clauses and award predicates allow different tests.
A provider can grant proficiency, change a capability or award a record.
A checked schedule points to its receipt or rank effect. A choice granting
a skill and a feat together has one step with two effects.

`atlas-index` publishes the [prepared grants and lookup rows](artifact-contract.md)
in the same transaction. Index readers retrieve typed sections and exact
witnesses. Normal reads do no source interpretation. The app service
qualifies a specific route using its prepared terms, the two entry trees and
the relevant choice evidence. It generates standard skill increases only
where the stored subject and matching provider restrictions permit them.
The finder, focused rank pages and both graph directions share these facts.

An admitted SQLite read lazily loads the permitted selector rows once.
The reader shares immutable membership, declarations and ordering within
that snapshot. Each visit keeps its own answers, candidate sets, local
ordering, deferred providers and evidence. Neither a worker nor a process
retains the catalog across reads. Unscoped Search evidence can go straight
to the witness query. A scoped read must still validate the visit. Measure
full selector scans separately from targeted slot queries.

A [graph direction batch](decisions/0029-local-web-app-boundary.md#browserbackend-compatibility)
shares one admitted read. Query reverse candidates, provider pools and
prerequisite dependents for the requested records together. Project each
record's own matches and apply per-owner page limits. Prepare training
facts, pool membership and wide selector candidates once per compatible
domain in the batch. Keep ancestry restrictions and expansion settings in
the domain key. Each owner still matches its own training and pool keys.
Share immutable routes until a visit restricts its candidates. Reuse a scheduled selection only for the same class, slot
occurrence and browse settings. Positive-only filtering also depends on
the focused record. Check each member's witness and eligibility before
returning evidence, even when its siblings came from the same slot.

The record layer classifies each declared Hag Magic and Merge with the
Source alternative, including unrestricted spells. It also identifies the
implement slot on a checked decision. A specialization offer belongs to
the decision matching its owned grant part, step, option and slot producer.
For example, the School of Thassilonian Rune Magic uses producer 0 even
though its UUID comes from rule 1. Runelord follows the direct school
decision. Missing or ambiguous matches supply no alternatives.

The record interpreter distinguishes choice availability, option eligibility,
effect activation and the provider’s own prerequisites. For example, Captivator
Dedication offers one skill. Deception and Diplomacy each have a Trained and
an Expert branch, keyed to the prior rank of the chosen skill. Discovery can
match each branch. Award proof needs the selected branch or evidence that
covers every valid choice at the relevant time. Temporary proficiency cannot
supply permanent training. Award proof retains its acquisition and recheck
rules independently of discovery. A conflict in a choice cannot establish a
guarantee by removing the disputed alternatives. Compatible destinations
and unrelated grants remain discoverable. A choice between a named Lore
and a school-specific Lore guarantees training in Lore. It cannot prove
training in the named subject alone.

A proficiency minimum grants at least the named rank. A one-step increase
uses the preceding rank as input. Untrained is a known input with value
zero. An absent condition imposes no restriction. An unreadable required
condition withholds its branch. Search and rank pages use positive outputs.

The interpreter binds a choice to its source prompt or written clause.
A pair of sequential prompts needs a link or an explicit shared award to
establish a joint choice. A configured skill selection keeps one effect
per branch and the eligible members with their original option positions.
Only a concrete lookup binds the selected skill into its rank conditions.
Each alternative groups awards and identifies any replacement. A replacement
can cover the entire selection or only the affected award. Independent
awards retain separate grant identities. A second position must have a
valid partner when the source requires distinct skills.

Prior training and simultaneous automatic training have different
triggers. A replacement for prior training tests the original subject
even when the current route points to a substitute. A single choice that
awards several skills binds all of them to the same option. Only a fact
true of every eligible option can establish a prerequisite. A verified
background list and a matching training slot describe one award.

Atlas applies its established interpretation when a Foundry rule disagrees
about the same award. Reviewed corrections are checked against their source
inputs. Developer validation checks for newly conflicting declarations and
obsolete corrections. Only the resolved result reaches consumers.

Timing describes the trigger and earliest supported opportunity. For a
feature choice, the interpreter verifies the feature and the selector.
It combines the applicable selection levels with the provider and stage
thresholds. An unresolved required level leaves the opportunity unknown.
The table, Search and reverse paths use the same result. A scheduled branch
retains earlier required selections for the same benefit alongside the
current selector. This keeps the explicit threshold available even if the
earliest opportunity is unknown.

When a temporary benefit requires a positive rank in another proficiency,
the interpreter checks this provider’s validated fixed permanent awards.
A unique unconditional schedule can supply the first supported level,
including through an inherited grant. A later stage closes an exact rank’s
window. Missing or ambiguous support leaves the upgrade level unknown.
The original eligibility condition still applies. This local check does
not infer a character’s prior selections or trace other providers.

Lifetime
describes retention and expiry. A daily frequency alone says nothing about
the trigger. A temporary benefit can have explicit prohibitions and a
separate permission for one dependent choice. For example, Haunting
Memories permits the paired temporary skill feat with the chosen skill,
new rank and half-level limit. Silence supplies no permission. Neither
temporary nor unknown training proves a permanent prerequisite. Atlas
does not evaluate character choices or enumerate eligible paired feats.

The publication spool collects earlier selection bindings, the checked
archetype journal page and linked proficiency evidence as admitted records
arrive. The record interpreter checks the linked action for Loremaster Lore
and the implement features for Tome. Expert Longevity and Endless Memories
name their expiration source directly. Their daily timing also requires
the linked parent’s verified choice and expiry. A missing witness withholds the affected
stage. Display titles supply no mechanical evidence. Deep verification rebuilds
them in its identity pass. Both passes interpret benefits in the context of
that complete inventory. Retrieval pages distinct neighbors before resolving
their witnesses. It loads the addressed grants and any shared prompts together.
Each contributed award records its immediate input on the receipt. The
provider owns the decision and pick count. A contributed slot derives its
members from the ordered receipt occurrences, keeping separate witnesses
even when the destination is identical. For Psi Development, the earlier
prompt is local to the contributing mind. The exclusion on each standard
cantrip names that prior prompt and value. The surface cantrip has no
prior-pick exclusion. A source picker alone cannot establish a new choice.
See the [progression rulings](../development/progression-rulings.md). If a declaration also supports the same occurrence, the receipt
retains both sources and the step supplies its timing. A spell slot retains its
tradition, source and rank. Replacement and suppression describe a change to
an ordinary class schedule without rewriting that schedule.

Psychic Dedication uses the first prompt on the selected mind. Parallel
Breakthrough uses the reviewed standard and surface entries on a different
mind. The class awards have their own level and class condition. A deity’s
structured spell list produces one offer per resolved entry. The list rank
and the recipient spell’s base rank remain distinct. Other written spell
awards need a reviewed owner, matching description and verified recipients.
A matching literal and clause supply one receipt with both witnesses.

The verified class roster and level 1 feature establish a base spell list.
The feature publishes one Grant targeting a `SpellList` capability. For a
bloodline, patron or eidolon, each automatic step tests the resulting
tradition. Exactly one applies. A choice within the prior option can
determine that result. The steps create no further selection. List access
can stand without a verified daily table. Neither a casting proficiency
nor a spell with a tradition supplies that access.

The class schedule holds daily totals from its checked chapter and binds
them to one verified spellcasting feature. The same projection supplies
the class, the feature and the Graph inspector. It distinguishes a verified
absence from unavailable evidence. Browsing a tradition or a cantrip pool
opens an editable predicate. It leaves the prepared awards unchanged.

The Graph can traverse typed prerequisites, providers and rank steps within a
record visit. The Progression from filter includes verified native ancestry
feats in Offers. Heritage choices keep their
own relationship in Family, Graph and Has progression.

The CLI and browser use the app service's focused progression reads.
The service projects a declaration from the prepared receipt, earlier
selection and referenced names together. It uses the stored evaluation
policy for both the prerequisite proof and the explanation. The service
also supplies selector wording to both clients. Rank tables follow the
effect addresses in the selected page, including when the display order
differs from the source order.

An overview composes the first prerequisite, dependent and access results within
one reference snapshot. List shows direct relationships and the complete
prerequisite expression for the selected subject. Following a link opens
a new subject. Paging continues the current subject's results.

The service supports optional one-step prerequisite evidence for Overview,
Prerequisites and GraphRoot. The browser requests it only for GraphRoot.
The service identifies mandatory leaves with exact typed identities and reads
eligible direct record branches together in the same snapshot. Graph compares
those identities and exact reading destinations to seed a complete connection
between existing cards at creation. The canvas can simplify that path while
the inspector keeps the original direct occurrences. Drawing or removing a connection edits the
visit. Subsequent probes never reseed it.

Graph opens a focused record header and prerequisite tree.
Its first incoming Records page uses the ordinary scoped connection read. Each
paged read carries the same reference generation and an explicit pool or direction. Connection pages accept an optional scope.
Records, native ancestry and declared grants apply to record subjects.
The outgoing Outcomes scope pages complete contributed decisions alongside
proficiency grants. It also returns a separately paged `contributions`
collection for the current input, with the actual provider and only that
input's members. Both sources use the same offset. Either can require a
continuation. A focused contribution read checks the provider, decision
field, role, input and destination against the same award, then returns the
matching group. The List and Graph share route identity in all directions.
A drawn choice joins one provider and one contributing input locally. This
junction has no record identity and makes no prerequisite assertion.
The outcomes scope connects providers to proficiency or capability subjects
and to earlier-dependent awards without declarations. When an earlier choice
also supports a declaration, the declared-grants scope returns the connection
with both pieces of evidence. Companion acquisition keeps
its own scope. References apply to incoming typed subjects, and rank changes apply
to typed skill ranks in either direction. The requirements scope pages outgoing
dependents for either subject type. A record's incoming authored prerequisites
use the focused prerequisite read, which preserves the full grouping tree.

The record interpreter binds a proficiency decision to the source prompt,
rule or written clause that authorizes it. Each alternative owns its pick
count and any distinctness requirement. Fixed awards use no pick. A stage
keeps the position it advances. A substitute identifies the whole choice
or the affected subjects. Finalization validates these decisions and
computes timing before the index expands them into searchable occurrences.

Backgrounds interpret their own training slots. For passive training
that depends on the wording of a grant, `atlas-record` compiles
[per-owner declarations](../development/source-research.md#proficiency-grants)
into the reviewed evidence catalog. Preparation and deep validation verify the
cited passage, prompt and rule inputs against the admitted source.
An award replaces complete decisions at their first claimed position.
Unclaimed decisions keep their order. Awards supported by prose alone
follow in declaration order. If verification fails, withhold affected
decisions, including dependent choices, and retain independent awards.
Do not fall back to interpreting the passage.

A daily choice owns one rank change. Equivalent rules for that choice
share a witness before expansion. A reviewed armor schedule supplies
the conditions for individual ranks and the order of its summary through
the owner and grant identity. Reverse paths retain each rank’s conditions.

A prior-rank replacement checks the original subject. Two simultaneous awards can have separate tests.
A selectable award also requires the matching option to have been chosen.
An eligible substitute does not establish permanent training in that skill.

The app service distinguishes the condition for receiving an award, the
eligibility of a pick and the conditions for a stage to apply. An initial
test shared by several ranks appears once beside the schedule. Each focused
route keeps that test, along with any separate activation condition.

For Additional Lore, the interpreter verifies the linked feat’s single
open choice and its full schedule once. A provider supplies its own Lore
subject, option bindings and conditions. Each increase stays on the same
subject. A higher-level provider can make several stages available at
acquisition while retaining their original thresholds.

The app service uses the verified source key to link the inherited grant
to its provider. For a known start and comparable, unconditional stages,
the overview shows the highest rank reached at each character level. It
combines consecutive levels with the same rank into a range. An unknown
start or a conditional stage keeps its explicit timing. Earlier steps
remain in the response for a focused Graph path and reverse discovery.
The browser and CLI consume this projection without calculating ranks.

The app service uses those same positions for browser and CLI summaries.
Skill Mastery assigns the two increases to different skills with different
starting ranks. Memory of Skill advances one skill from its current rank.
Only explicit restrictions describe an excluded skill. An unverified
option supplies neither a destination nor an exclusion.

A dependent selection can use the chosen rank
for a specific purpose. Other uses require separate evidence. Only checked
co-awards can establish prerequisites. An eligible choice alone proves no
specific skill.

An outgoing outcomes page counts whole proficiency grants first, followed by
distinct remaining destinations. A grant can have several links or none.
Each rank link identifies the block that actually presents it on this page. Incoming pages count providers, with named and
direct matches first. A provider matching both ways keeps every route in
one group. The app service supplies the common table and labels. A skill
directory link allows exploration of an open choice. The selected incoming
route remains available when the provider expands in Graph.

A removal or replacement has a separate incoming
heading. For attribute minima the subject overview returns the exact
selected modifier and canonical sibling keys from indexed prerequisites
in the same generation. Changing the modifier opens another subject visit.

The app service projects each dependent with its exact prerequisite paths.
Every node carries a tagged `body`. Only groups contain children. Mechanical
leaves carry typed operands alongside a readable label, path and source
location. The record layer distinguishes intact authored text
from unresolved markup and placeholders. The API represents these as
`authored_text` and `unavailable` respectively. Matching labels never prove
a prerequisite or create a link.

List, Graph and CLI identify each directed access occurrence within a reference
generation. The same ordered `routes` appear on a neighbor row whether it is
a pool option or a record connection. Each occurrence owns its mechanism,
levels, notes, evidence and qualification. Two offers with the same endpoints
can differ in level or source. The target owns its printed level. The tagged
route level either refers to that value or supplies the level at which the
offer, grant or requirement applies. The selector owns its own level.
The listing of a selector and the expansion of that selector to a concrete
class feat also have distinct identities. A printed feat level cap governs
pool membership. The half-level rule affects prerequisite context. Selector
facts and authored notes are independent. Preparation binds class feat
exclusions to known root traits. An unbound restriction produces a diagnostic
and withholds that pool. The same membership predicate checks a selected
pool and its reverse providers, availability and Search before pagination.
Native class access remains independent.

Finder and Graph share a subject summary. A condition can mention a record
without making that record the subject. Use the opaque requirement key when
present. For record leaves, the qualification describes what the reference
means, independently of display suffixes. The record interpreter resolves a
class choice from the authored clause, owner and tagged option. “Ruffian
racket” and “Ruffian Rogue” share a selection subject. Each keeps its own
path and verified name span. Druid orders, Inventor innovations and Investigator
methodologies also use this selection identity when a class feat names a
verified option by its full title. An explicit record reference or a class
archetype such as Light Mortar Innovation remains distinct. Possessing the
option record alone cannot prove a selection. A muse waiver matches the
typed selector and option.

A spell name resolves against the spell pack and any written cantrip or focus
trait. Once verified, the spell and required access determine the subject.
For example, “ability to cast shield” and “you can cast the shield cantrip”
lead to one condition. Repertoire, slot and specific grant restrictions stay
distinct. Kineticist context validates a kinetic element count at preparation.
Only the comparison and number determine that subject. The source clauses
retain the original typed evidence, owners and paths. For a historical link,
the service checks the exact old key against an occurrence at the proposed
destination before returning the current subject key alongside the request key.

The record layer encodes a subject from typed operands, ordering sets and
preserving ordered arguments. Only context-dependent facts include an owner.
The decoder checks that a virtual skill rank, companion capability or selected
class option round-trips to the same key. A graph visit indexes clauses by
owner and path, access by occurrence ID and other relationships by their own
IDs. Grouping connectors by direction and endpoints preserves these identities
so the inspector can explain a prerequisite and several offers together.
Details and connector inspection resolve the same logical rows from the
current visit. Expanding a branch changes which lines are drawn. A selected
row is resolved again by identity when its underlying evidence changes.

The domain defines the operands shared by the source interpreter and the app.
The record interpreter checks fields, grant declarations and scoped exceptions.
The app service batches the selected evidence, qualifies against the same
requirement bodies it returns, then adds reading destinations. Captions do
not participate in comparisons of choice producers and options.

Each page selects members before loading details. It shares ordinary prerequisite
trees, summaries and attributed journal fields across selected endpoints.
Access rows return the route answer by default. When requested, the companion
directory uses the ordinary trees available for proof. Compute row witnesses
and attach ordinary trees only for `include_entry_requirements`. On reverse
reads the displayed provider owns that tree. A witnessed path must match an
actual clause. Standalone prerequisites, Required By and mixed Graph pages
retain full requirements. No page data survives a reference generation change.

A feat’s normal prerequisites belong to its own record. Each projected
qualification has an independent result and an optional override for taking
the provider normally. For example, Three Clear Breaths already requires the
Constitution score needed for Fast Recovery. A later grant cannot assume that
score still holds. A prerequisite must be established in every alternative
before the route can discharge it. Typed record identity, authored spans and
scoped exceptions determine proof independently of title and link formatting.

For selected native class offers, the service batches prepared schedule and
training evidence in the same snapshot. The shared proof engine can establish
fixed starting training or an exact, unconditional class feature scheduled
before the printed feat level. Choices, dependent features and unresolved
timing leave the requirement in place. Each new fact identifies the original
clause path, level, source field and supporting record. An earlier direct
companion grant from a scheduled feature or dedication can explain a route,
but current possession remains a separate requirement. Reverse reads retain
the independent result.

A source declaration can corroborate an award or specify a selection.
The declared-grant page includes every declaration for each selected neighbor.
A single matching item and a nonduplicating rule can identify one award when
the timing, activation and selected output agree. Keep both witnesses and
qualify the award once. Competing rules, later grants and ambiguous selections
stay separate.

The granting rule owns the selection. Its literal value, reference to a
previous prompt or use of a player-chosen Lore remains independent of
the receiving item's automation. An exact receiver binding can support
award reconciliation. A conflicting written selection prevents that
deduction and suppresses the caption. An unresolved selection retains
the rule location. An evolution or enhancement condition identifies the
specific option added by the provider and the linked branch that grants
the action. Offering the option does not select it.

Scoped exceptions operate on matching prerequisite clauses. A waiver removes
that obligation. An equivalence satisfies a specific premise for one target.
A guarded substitution adds an alternative while retaining the original rank.
These operations affect only the route’s residual tree. Ordinary prerequisite
edges and independent access keep the source requirements.

At grant time a checked award can establish named training from an
unconditional same-actor grant, the same sentence or the same selected branch. The interpreter requires an unambiguous
declaration and linked target and retains the source location. Choice-based
training proves only what every possible outcome supports, unless the grant
condition selects an exact option from the same earlier prompt. For example,
either Arcana or Nature meets a requirement for a Recall Knowledge skill.
These proofs apply at read time and leave the index of fixed training intact.
A later grant cannot rely on acquisition training. A guarded upgrade must hold under the grant's checked predicate and timing.
At acquisition it must precede the award. A rechecked grant can rely on an
upgrade active under the same selection. A linked sentence can establish
training if automation leaves it unstated. Corroborating locations belong to
one proof. Positive ranks yield a guaranteed minimum. For rank predicates the
service checks the
whole provider tree against the ranks allowed by each trigger branch.
If neither arm of an alternative fits, unrelated entry requirements cannot
discharge a target clause.

The checked declaration owns its automation flags and timing independently of
its predicate. Atlas preserves explicitly requested reevaluation even when
the declaration fails Foundry’s joint validation. A checked choice carries
its producer, option and parent predicate. The provider stores the ordered
domain once for each prompt, including prompts used only by a condition or
a recipient’s argument. An earlier choice can supply a pool for a local
selection. Parent choices constrain valid paths without introducing extra
prerequisite premises. A late producer cannot establish a one-time award.
An unsupported option retains its position for display and supplies no proof. The app service resolves
the English captions by exact source key. When an expression cannot be described
faithfully, use a unique attributed passage or open the provider. See the
[route audit](../development/validation.md#progression-route-audit) for checks
when updating the source.

The ordinary family API returns family details and descriptors for grouped
feat reads. Finder opts into named destinations. Its family read keeps class
advancement, parent and heritage identity while omitting member lists and
group descriptors. Its record overview and first unsliced Graph page carry
the same decisions. Search, CLI and the ordinary progression predicate retain
their independent membership and relationship semantics.

The index resolves candidate domains and occurrence evidence from admitted
selectors, class and ancestry families, archetype journals, reviewed
decisions and spells. The app service gives each declaration one owner.
A shared question owns its answers. A selection from an established
collection opens a qualified visit to that collection. A choice of class
or ancestry access across several pools uses one selector visit for all
applicable answers, even after narrowing to a single source. Only local
alternatives without their own destination stay on the provider.

Reverse links trace an actual answer back to the supplying step. A trace
can limit sources without shrinking the browsable set. For example, choosing
Elf through Adopted Ancestry opens Elf feats. Tracing Elven Lore can identify
both that feat and the ancestry answer. The ancestry record remains a
reading destination. Revalidate the provider, occurrence, inputs and member
before applying an arrival. Equal offers can share a display while the
underlying visits keep distinct terms and receipts. A comparison to a
narrower selector uses its own destination and supplies no access to the
broader domain.

Apply feat filters before paging. An exact level uses the archetype's offered
levels where applicable and the printed level otherwise. Preserve multiple
witnesses and an unlisted level. Class, general and skill pools also support
a maximum prefilled from the offer. A tighter filter preserves the offer and
its structural count. Widening beyond the cap or clearing it releases its
dependent terms and opens an ordinary visit. The scoped path stores the
display filter. Offer equality uses the underlying domain before filtering.

The service checks a path against the same reference on every read. It
resolves the applicable provider and typed inputs before paging. Class
identity, access to feats and an ancestry identity are distinct. Multiple
sources of feat access contribute a union within the selector's limits.
The prior cantrip for a mind is checked against the producer, prompt,
option and earlier receipt. A known earlier selection can rule out an
occurrence. An unknown guard stays conditional. Changing a hypothetical
answer rechecks dependent answers before projecting the new visit.
A selection can still matter after a step that has no controls of its
own. Within a verified offer, the service works back from consumers to
retain only the answers needed along that route. Visiting a step twice
with the same input and value adds no new support.

A Finder control identifies a pool, a source of benefits or a condition
that changes the decision itself. Keep exclusions and prior inventory
requirements visible without asking the reader to reconstruct a character.
The receipt of a first cantrip through Psychic Dedication can qualify the
continuation to Psi Development. Keep that evidence local to the path.
The ordinary spell and a manually supplied cantrip have no such effect.

Each earlier-choice input has a checked domain and a selection limit.
A candidate can be excluded by an earlier pick, require a match from
several inputs, or have no dependency on those inputs. For example,
Through the Gate filters impulses by the indicated elements and retains
independent feats. A predicate about equipment or a prerequisite with no
verified link to an earlier choice remains visible as a condition.

List and Graph count distinct next decisions. The index reads the requested record
keys as a set, combines direct and qualified prerequisite references, removes
mandatory awards for that pair, then includes independent offers. A selector
contributes its immediate candidates, except when a declaration offers
independent slots with separate terms. Count each such offer once, even
when the pools overlap. Repeated capacity within one offer leaves it a
single offer. Preserve unrelated routes to the same members.
A shared decision alongside other destinations contributes one link.
For a sole shared decision, the source summary counts distinct candidates
on that path. In both cases the source offers a named choice. Opening
that choice supplies the candidates. Displayed levels, pick limits and independent
qualifications stay on the corresponding route. A member's own count can
change with its provider.

An immediate lasting spell selection contributes the eligible members
of its spell list. Later additions retain their slot trigger and rank.
The base list uses the same spell predicate as editable Search. A slot
alone supplies no selection. Bind the provider and
each spell to their reviewed source revisions. Keep restrictions such as
form, tradition, rank and a different mystery with the pick. A lookup of
an earlier selection, temporary effect or daily spell preparation adds no
new decision. A conditional bloodline tradition needs evidence from its
exemplar selection and retains that condition in either direction.

A class schedule supplies base spell capacity. During preparation,
`atlas-record` resolves source references and binds class and archetype
terms to the existing grants. A receipt describes the benefit for a
specific spell. An advancement describes a choice, change or other
operation. The grant retains its origin, timing and dependencies.
For example, the School of Battle Magic offers Fireball among the rank 3
curriculum spells. The rank has one pick. The school's focus spells
come from separate sections and never consume that pick.

Progression and Search use the same candidate criteria. For an archetype
that offers spells from a selected bloodline, resolve the qualifying
repertoire receipts at the learned rank. Combine the ordinary list and
rank predicate with exact record keys for exceptions using OR. A listed
gift can have a different printed rank. Apply common restrictions and user
filters to the union. Show each qualifying source beside the opportunity
in Progression. Search receives an editable predicate and uses the normal
query compiler. CLI Progression can also page a checked choice directly,
retaining the provider, earlier answers and pick budget.

For a recurring spellbook addition, a Graph rank shows spells printed at
that rank. A repertoire may include lower ranks that can be learned heightened.
A mixed choice such as Adaptive Adept has one allowance across its two rank
views. Keep the original provider and offer identity on each view. Use the
checked visit for source, overview and paged Search actions.

Progression reads the same domain through `spell_paths` and tests named
prerequisites on indexed dependent records. A repertoire requirement can
apply to repertoire acquisition, while a book entry leaves casting and
preparation unproven. Preserve the whole prerequisite expression, including
alternatives. Scoped graph reads use `paths_only` on the choice overview.
Unscoped spell lists compare access sources. Direct awards and named choices
keep their original edges. The indexed effect address identifies duplicate
representations of the same offer. A shared selection budget identifies
alternatives independently of which extension contributed each spell.

`atlas-record` checks provider declarations and prepares typed membership
properties. The reader resolves them under its reference generation and pack
policy. `atlas-app-service` projects links for both views in both directions. A shared
decision has a stable family key. A character fact uses its canonical
requirement key. Each can have a separately checked provider, selected member
or requirement restriction. Matching a fact enables navigation only. A partial
contribution retains the missing test and a related fact's dependents never
enter the decision total. Search and CLI retain their own edge sets.

The first unfiltered record Graph page carries the same decisions and facts
as the corresponding List overview. Instructions for a local pick belong to
the first page of its options. Render them once inside that section, including
when a pool link repeats the rule. The record’s qualifications describe the
visit itself. A record card carries its own forward count even when reached
in reverse. The role of the relationship determines
whether that number belongs on the comparison row. A card can represent several validated visits.
The service compares selection purpose, effective constraints and the
complete member set before paging or filtering by a browsing maximum.
List uses the same comparison for reverse links as Graph uses for cards.
An immediate pick with continuing access shares the full catalog with
ordinary access. The concrete offer alone supplies the immediate subset
and any exception for that pick. Independent daily slots retain their own
identity. A selection of the same member for the same purpose can also
converge across distinct pools.

The browser retains the exact visits on the drawn connections. It checks
members against each participating offer and reads effects in their
respective scopes. It combines the resulting evidence for display only.
Adding a separate pool supplies no support for a member until that
connection is drawn. Removing the last support retracts dependent effects.
Graph counts the named choice once when drawing the source. Only the
choice supplies a selection edge to a member. A direct offer on a record
can independently reach the same member.
Ordinary record links and related views of a fact are navigation. Actual
prerequisites, conditional contributions and grants retain their evidence.

Finder uses 72-entry pages for direct options, shared choices, collection
members and sources in both views, including level-filtered collections.
Ordinary record pages use 72 entries in List and 12 in Graph. Typed
requirement directions use 100. The separate service read for feat groups
retains its 96-entry budget for exact and unlisted class feat levels.
Continuations use the same budget as the initial request. Both List hosts
automatically request subsequent pages for the selected level and displayed
groups, with at most two concurrent continuations per mounted List.
Inactive tabs pause new requests.

The service specifies which level filters each collection supports.
Finder presents Any level, At level, Up to and Unlisted as applicable.
Class, native ancestry, versatile heritage and archetype use the same
collection contract. Membership and printed or offered level are selected
before the service hydrates prerequisites and evidence. A continuation can
extend a group without repeating its heading. Advancement choices use the
class slot's maximum level for Search.
Structured browsing returns complete ordered directory groups per
category. The ancestry directory reports exact heritage counts. Finder
uses the heritage collection to browse members. Mixed subject search
retains its separate continuation.

`BuildArtifactOptions` composes source paths, locale, selected profile configurations, batching/reuse and output paths.
`CapturedBuildInputs` owns those options, the source capture and verified supplement
bytes. Its source fingerprint remains Foundry-only provenance. Setup additionally
compares the reference preparation recipe, complete coverage and combined input
identity, which binds generated glossary metadata, bundled supplement
payload, mappings, notices and locale. It consumes that same owner if a source build is needed.
Direct builds capture once after destination
and requested-configuration admission. An empty profile collection builds lexical
content. Bounded preparation retains compact global resolver/collision evidence,
including excluded roots; unreadable JSON supplies no guessed identity. Traits
use the same complete resolver.

Shared selection runs once per prepared root. Disposable typed files stage checked
snapshot bytes, prepared content, relationships, lexical evidence and semantic
occurrence attribution under one owned attempt. The publication binds workspace/
revision, source, full context and inventory once. Record append seals compact
identity facts while the typed record is in hand; construction does not replay
all rich frames. Private framing checks observed bounds, counts and decoding,
without per-frame checksums. Ownership and expected generation authorize
publication/removals. Index owns the codec and the single
streaming writer; frames carry neutral metadata rather than SQL or internal IDs.
Developer source inspection keeps its separate rich diagnostic loading lifetime.
Developer diagnostics report observed selection/reuse calls, frame counts and
maximum raw frame byte sizes. Production admission reads retained
admission or full prepared records in batches of at most 32 source files. When
target preparation is incompatible, admission-only reads avoid obsolete HTML and
relationship hydration. Compact identities stream through one authenticated
snapshot. Semantic preparation reads layouts
in batches of at most 32 active prepared records after collision and alias
filtering. The public owned reuse API caps requests at 128 and rejects oversized
batches before compatibility checks or I/O. Separate record and layout operations
return results in request order, including repeated keys. Empty requests and
incompatible preparation contexts open no reuse session.
Each batch authenticates the actual workspace, reference revision and complete
context in one snapshot, returns checked owned values, then closes the session
before source processing, tokenization or inference. Record-only reads do not
inspect layouts; layout-only reads do not decode retained source bodies.
Diagnostics count source and layout requests/batches, aggregate live source-buffer
bytes and simultaneously owned raw/retained or prepared/layout payloads at each
phase's batch boundary. These separate phase observations exclude compact sets
and one record's processing temporaries; individual maximum frame sizes are not
added into a claimed live-byte total. The structural batch bounds are not an
observed process peak. Native execution and final process RSS are measured separately.

Compact collections still grow with corpus size: captured path/hash manifests,
resolver destinations/names and collision facts, stable identity/live sets, prior
component digests, retained section/unit IDs, checked publication keys/names/product
facts, and validation trait evidence/offset maps. Rich DTO/HTML/selection and
occurrence payloads reside in disposable streams.
One attempt-local stream pairs native text with occurrence attribution. Each
profile prepares a bounded window once, selects reusable inputs and infers only
its missing subset. Numerical selection deduplicates inputs while every document
occurrence and ordered trait repetition is retained. There is no separate corpus
prevalidation or profile-descriptor stream. A later input error can leave useful
completed recovery results without publishing a partial build.

Only misses load an inference session. Each profile's runner is dropped before the
next profile, and recovery/staging finish before releasing the output batch. No
workspace SQL snapshot or writer is retained during inference. Compact sets and
model memory are measured separately from bounded preparation/numerical buffers.
Normal publication uses the owned facts and SQL constraints rather than a second
source decode/selection audit. Deep audit remains the explicit
`atlas index validate` operation.

Record-owned selection also supplies canonical whole-section addresses. Index
stores each selected section once, with lexical evidence and shared semantic
chunk locations referencing it. Similar, Core, source navigation and neighbor
hydration read those relations without reconstructing section identity from JSON
or combining active vector ranges. Non-section identity units retain their
explicit representation.

A compatible section-storage upgrade uses retained checked snapshots and prepared
content without source acquisition, tokenizers or inference. The independent
projection marker activates through validated metadata publication. Retired
preparation or the known predecessor source contract is classified before source
or normalized-location decoding: product reads remain blocked, while saved-state
upgrades and exact numerical reuse remain possible. Explicit source-backed setup
replaces unavailable passage metadata through normal atomic publication.

The aggregate source fingerprint hashes the ordered actual relevant inputs,
including manifest/pack definitions and excluded records. A Git revision alone
does not capture exported checkouts or local edits. Shared content preparation
identity includes locale/catalogs, audience and content/relationship/selection
policies; it excludes profile model assets and passage recipes. Each profile's
execution/reuse identity binds its complete selected model/native-tokenizer assets,
the full shared BGE segmentation-tokenizer digest and its passage recipe. The full
preparation-context digest binds shared preparation plus the complete profile
manifest. Public generation instead binds workspace key and reference revision.
Index stores each exact model execution contract once in a native-input registry.
Native input metadata binds raw input hash, token count and a published vector
checksum; dimensions derive from the model. Each published input owns one row in
the profile's input-addressed vec0 index. Document occurrences and ordered trait
chunks reference it; removing an occurrence does not move or destroy its numerical
bytes. Trait-only inputs share that native authority and remain excluded from
document KNN without an eligible occurrence. Derived centroids remain separate.

Ingest composes the English catalog from every `lang: en` entry in the chosen
source manifest, in declaration order; later entries override earlier keys.
Package-relative catalog paths resolve directly in packaged sources or beneath
`static/` in source checkouts. Minimal exports without English declarations use
`static/lang/en.json`. Ordered source paths and exact catalog bytes bind the
English preparation hash, including catalogs used only by nested `@Localize`
passages. Undeclared files, such as SF2e overrides in a PF2e checkout, are not
merged. The existing selected-locale file override remains separate; this does
not add translation-module ingestion or multilingual product support.

Admission writes one indexed temporary stream. Compact per-pack frame addresses
preserve declaration order, including packs sharing a physical directory, without
holding a file open for each pack. Global collision/reference knowledge remains
compact. After that inventory is complete, remaster journals use early audience-
selected preparation. Typed declarations and selected source-file captures derive
supported aliases against the complete resolver. Bounded record slices then combine
content, search selection, lexical projection and passage preparation directly
into the owned publication. They do not replay a second full rich-record stream.

Ingest prepares current literal inputs with pinned tokenizers. One concrete
`PreparedPublication` binds context/inventory, expected workspace generation,
metadata streams and compact build-local selection. Selection first reuses its own
chosen checksum, then an exact published value, then valid pending inference for
the exact input, then a compatible published value from a prior layout. Missing
inputs undergo the normal bounded native guard before inference.
Passage-layout reuse is separate. Explicit reference repair infers each distinct
input privately from the configured source and models.

A published hit retains a stable input/checksum handle. A cache hit or newly inferred
result becomes an owned staged value before eviction can affect it. Per-batch SQL
sessions close before inference. Full model keys are immutable; registry IDs are
resolved within each admitted session and released before cache collection. The
recovery cache keeps one value per unpublished exact model/input key and evicts
oldest entries under a coarse 1 GiB raw-payload cap.
This cap limits optional reuse, not required staging or physical disk allocation.
There is no durable target-membership lifecycle or history of failed build targets.

One atomic activation resolves reused handles through its own connection, installs
selected new/forced bytes and reconciles occurrence/trait consumers. Occurrence
metadata references already selected numerical inputs without materializing a
vector per occurrence. Centroids preserve authored chunk order/repetition and f64
accumulation; forced numerical changes invalidate them even with unchanged text.
Reclaim obsolete rows after all consumers, then clear the recovery cache in the
same transaction. Normal publication trusts unchanged committed values and does
not scan their payloads. Failure rolls back the delta and leaves the prior state
readable, including pre-existing defects; saved state and useful committed recovery
results survive. Explicit deep audit checks complete reference health. Startup and
ordinary reads perform no cache or scratch cleanup.

One update-owned attempt directory under the OS temporary location contains all
staging files. Normal completion and error close children before cleanup. A later
explicit update can remove marked abandoned attempts for that same workspace in
the current temporary location. Consumed private frames
retain observed decoding/allocation bounds. These disposable frames use
uncompressed JSON; persistent checked snapshots and prepared HTML retain their
stored compression contracts. Private relationships are
maintained by ownership, without repeated whole-build file authentication.

Publication uses the captured input set. External bytes are checked against their
capture when consumed, then retained as owned data without consulting the original
again. Manifest/catalog path bindings and aliased packs use that same rule; later
changes belong to the next build. No final source/catalog rescan gates publication.
Numerical diagnostics distinguish durable pending bytes, owned selected staged
bytes, file allocation and bounded execution buffers from model/process memory.

Native KNN selects only inputs having eligible occurrences, expands only those
eligible occurrences and caps to the occurrence budget. Profile masks, Core,
exclusions and configured Similar correspondence remain explicit. Exact-distance
cutoff ties may choose different witnesses. Stable rows and supported public vec0
maintenance preserve numerical ownership; no shadow-table writes are permitted.
See [ADR0065](decisions/0065-input-owned-reference-publication.md).

Schema migration performs typed backfills inside the checksum-verified migration
transaction, preserving native values and retry cache entries without requiring
source/model assets. Explicit setup/build reclaims at least 32 MiB of free SQLite
pages through storage-owned maintenance after a successful update. Before closing
admission, storage checks workspace and SQLite temporary-volume capacity against
a conservative budget of twice the database size. Insufficient or unknown capacity skips
optional reclamation with a diagnostic and leaves the update usable. This preflight
does not reserve space. Startup never vacuums. A failed physical reclamation retains
complete reference data and uses validated maintenance recovery, without requiring
inference again.

Unchanged admitted sources reuse checked DTOs and prepared content through bounded
revision-bound reads when source and complete preparation identities agree.
References are checked against the current compact resolver, including previously
unresolved targets, so dependent projections can change without their own source
bytes changing. Retired preparation/source contracts are classified before any
cached DTO decoding. Present snapshot/provenance, cache and stored-reference
attestations are checked before retained payloads enter reuse or metadata
maintenance. These stable checks use stored preparation identity and remain
independent of current query, lexical and Core policy upgrades. Codec-valid
altered payloads cannot be accepted as new input and restamped. Readers require
the attestation storage supplied by supported schemas.

Closed per-root component digests distinguish snapshot/provenance, query rows,
content caches, relationships, canonical sections, lexical evidence, trait
associations and logical Core selection. A per-root bundle derives these identities
and their section/trait/Core inputs once. Missing digests or incompatible policies
mark components changed. Unchanged components skip reconciliation; ordinary ingest
does not incidentally repair their old defects. Core also depends on actual
lexical/location changes, and section pruning is restricted to affected roots.
Trait vocabulary and global source revision provenance remain dependencies even
when root bytes are unchanged. Explicit deep audit reconstructs and checks stored
component identities independently.

Passage preparation can reuse already-published source byte ranges from one
profile with matching passage policy, shared segmentation tokenizer and input
recipe. It reconstructs each section from current selected text and bounded
context, then checks its addresses, exact input hashes, progressive full coverage,
UTF-8 boundaries and token budgets. Missing or incompatible layouts use normal
splitting. Contradictory published metadata remains an integrity error. Identity
selection still runs. Per-profile native input validation can reuse published
counts for exact inputs with a verified digest.
Recipe versions remain explicit and must change with output-affecting preparation
changes; application Git versions and UI changes are not cache identities.
`setup --force` bypasses passage-layout reuse and reruns splitting while retaining
compatible vector reuse.
Pinned historical layout/input-hash fixtures check representative outputs for
each current recipe in the model-free suite. Historical fixtures and their digest
ledger are append-only: changed behavior needs a recipe bump and a new fixture.
These cases detect covered behavior changes, not every possible implementation
change.

The content interpreter produces sanitized HTML and narrow marker/control facts
using the shared HTML parser and sanitizer.
The selected cache is stored once per field; authored markup remains in the DTO.
CLI formatting is derived with html2text at read time. UI controls use field-local
ordinals and intentional app contracts, never arbitrary Foundry JavaScript.
Selected detail and owned-reading batches compose authored inline Item inclusions
within the same read snapshot. Record-owned selection respects the pinned options;
app-service bounds the whole response and preserves field-local reference/control
bindings in transient occurrence namespaces. Each distinct included root decodes
once per composed request. Stored caches and retrieval text remain unexpanded.
Initial indexing includes GM/owner text/DCs and excludes None; English is the
overridable build default. Search/display initially use artifact locale.

Lexical selection uses names, verified aliases, typed vocabulary, actual owned
labels and meaningful structural definition labels. It does not dump descriptive
prose into FTS. Semantic selection independently covers selected explanatory
root/owned passages plus compact root identity. text-splitter segments passages;
the actual tokenizer checks every final input with complete body/tail coverage.
FastEmbed executes pinned BGE Base CLS/L2 and EmbeddingGemma's exported projected
sentence output with L2 normalization. Both profiles share baseline BGE segmentation;
the selected native tokenizer checks every officially prefixed final input.
[ADR0050](./decisions/0050-selectable-search-profiles.md) pins these boundaries.

## Runtime paths and setup

The CLI resolves one `AtlasRuntime` and borrows it through `AtlasMaintenance`
for setup, source refresh and repair. A query-capable command or web service
attaches its native provider before sharing the runtime. Lexical commands,
stored-vector comparisons and status can operate without a provider.
[ADR 0071](decisions/0071-reader-dependencies.md) explains these boundaries.

The workspace lives in platform application-data storage; source checkouts and
model assets remain in platform cache storage. Explicit repo mode uses
`.cache/pf2e/<commit>`, `.cache/hf-models` and `.atlas/workspace.sqlite`. Source path,
manifest, locale and requested profiles are durable configuration independent of
active reference output. Setup merges overrides with the saved request before
checking the locale and embedding batch size. An invalid effective request
leaves the prior one intact. A valid request persists before acquisition, so
a failed download can be retried with the same settings. Adding a profile
retains the others.

Runtime composes reference and saved-domain SQL into the release checkpoint and
one ordered migration ledger. Storage creates new workspaces at schema 61 and
upgrades authenticated schema 42 through 60 workspaces after runtime captures saved
state in a recovery archive. See
[release schema and migration admission](decisions/0051-persistent-workspace.md#release-schema-and-migration-admission).
Supported query-catalog changes rebuild typed projections from retained DTOs and
validated prepared checks without source admission or inference. Other component changes require their corresponding
preparation work; physical schema version alone is not an inference invalidation.
Root spell search facts reuse the typed source interpretation of casting-form
defense and damage patches. The same projection derives Foundry-backed defense,
effective damage and healing, and normalized base duration on new imports,
incremental refreshes, and upgrades from retained source.

The reference-entry migration moves existing trait content/evidence to its canonical
owner without source acquisition or inference. It leaves existing record and trait
reads available. The separate reference preparation coverage remains traits-only
until explicit setup publishes the new definition inventory; startup does not
silently populate it or claim that a physical schema upgrade supplied new content.
Missing new coverage therefore invalidates explicit setup freshness without
invalidating the retained record/trait publication or triggering vector inference.

One update owner serializes configuration/source publication. Normal source
publication uses one immediate transaction. Data-only publication admits existing and
new read snapshots while the writer prepares its commit. A guarded attempt that
requires structural SQL rolls back before retrying under exclusive admission,
with reference-revision advancement committed alongside the reference rows. It
adds no durable maintenance marker:
rollback or process termination leaves SQLite's old-or-new committed state.
Pre-existing markers are rejected by this operation. Schema/metadata upgrades and
physical reclamation retain durable maintenance and validated recovery; a failed
recovery keeps admission closed. Normal setup preserves the workspace file and
saved tables. Existing pre-release formats are rejected explicitly.

`atlas-maintenance` owns source-fetch and offline policy, pinned model preparation and setup checks.
Each executable readiness phase checks records and vectors on one admitted
reference snapshot. Setup reopens the reader after write-capable steps and retains
its separate workspace identity and revision checks for desktop publication.
For managed English source with the bundled manifest, setup requires a published
corpus embedding seed for inputs that miss local reuse. It resolves each
requested profile's base using a compiled tag, checksum and byte count. If a
prepared input misses the base, setup looks in the pinned cumulative delta. Explicit local-build consent allows corpus inference on misses for that
invocation. Query-model preparation remains independent. Custom source and locale
builds retain local inference. Check and offline runs do not fetch seed files.
After assets are prepared, it reads the admitted reference context and chooses a
source build or compatible metadata-only upgrade. It does not backfill projections
just before replacing them through source ingest. Force bypasses the freshness
comparison, retains compatible vector reuse and still consumes one captured set.
Check mode stays read-only. Ordinary startup authenticates existing workspaces and leaves format and projection upgrades to explicit setup.
Records-only operation needs no query embeddings. English is the fresh indexing
default. The embedding crate owns checksum/cache readiness without loading models.
A workspace-scoped setup lock covers configuration through completion and
excludes setup cleanup for the same workspace. Managed service ownership excludes
a required format upgrade until its foreground launchers exit. Data-only setup
uses ordinary publication admission and can coexist with the service.

The paired desktop host and CLI use versioned, operation-specific requests.
Status and committed receipts carry a workspace key and an opaque generation
from the same snapshot. The host checks the workspace even when its path has
stayed the same. A missing completion receipt requires a fresh probe. Typed
busy, cancellation and seed outcomes guide recovery independently of progress
messages.

Managed macOS first-run setup uses the same setup guard across two commits.
The first publishes records and keyword search from the captured source.
The second activates requested semantic profiles against that committed
revision and configuration. An explicit resume rechecks the source against
the committed reference before publication. During either staged job, a
workspace file lock pauses saved-state writes across desktop, web and CLI.
The semantic transaction permits the first-time creation of the requested
vec0 tables while readers remain admitted. Unexpected structural statements
abort the transaction. Existing snapshots retain the keyword publication
until they reopen, and a cancelled job leaves the last committed stage intact.

Fresh semantic setup selects BGE Base. Cache packages use model-ID/revision
directories; missing or corrupt files are repaired through verified temporary
download and rename. Old package revisions remain untouched.

One setup operation shares runtime's profile-asset witness cache across readiness
and per-profile reporting. A cache hit rechecks package metadata; replacement or
repair invalidates the witness. Native model loading still verifies package
bytes independently. This removes repeated hashing within the operation without
persisting checksum trust across processes.

Explicit setup freshness compares the source fingerprint and complete reference
preparation identity. Glossary metadata, scoped role-policy, supplement text,
notice or recipe changes, and an explicit
disabled selection require new atomic publication even when Foundry is unchanged.
A selected asset failure preserves the committed generation and saved state.
Ordinary lookup,
search, lists and encounters do not scan the source checkout. Cheap index checks
validate the executable contract/capability; deep coherence validation is an
explicit diagnostic operation. Model-free lexical and stored
vector workflows remain deliberate modes rather than implicit web fallbacks.

## Retrieval and application workflows

CLI and web operations use bounded read sessions rather than retaining database
snapshots between requests. A composed reference/state read shares one connection
and transaction. Source-free lists and encounters can operate before reference
publication. App-service receives typed `WorkspaceRead`, `StateRead` and
`WorkspaceWrite` capabilities; it does not open databases or coordinate raw SQL.

CLI list creation with initial entries resolves inputs against one reference
revision, then creates the list and applies successful inputs in one bounded write.
Input resolution failures are per-item outcomes; systemic errors roll back the
whole action. Entry-note reads and writes use saved-state sessions without reference
hydration, returning the committed note and canonical list/entry identity. Notes
remain editable when their reference records are unavailable.

The browser can attach a first record in the create request. Creation commits
first, even without reference access. The response identifies the new list
and reports the attachment outcome separately. On failure retry the item by
list key. On a missing reply refresh the directory and check the matching
list for that record before deciding whether to retry. The list filter with
an empty request shares the saved-order read. Header, note and keys-only
lookups remain independent of record hydration.

The CLI and browser submit specific party edits. Local state checks the
owner, party revision, applicable character revisions and membership under
one write transaction. Renames only touch the party. Reorder writes changed
positions and level edits update shared characters. List and encounter
responses give rows in display order. Signed storage positions and initiative
tie breakers stay in the workspace and its backup.

Shell completion uses separate app-service read functions over resolved runtime
paths. It never runs normal service startup migrations or loads inference. Index
owns the bounded product-key prefix SQL; search forwards the typed read. Completion
failures produce no saved-value candidates and never fall back to another workspace.

Command clients choose query-capable `OnDemandEmbeddings` or
`OnDemandNoQueryInference`. The latter prohibits text query inference while retaining
lexical/reference reads, stored-vector Similar and part inventory. Both open the
same bounded workspace reads; stored vectors do not require a separate command mode.

Web retains a bounded worker queue and one already-resolved runtime shared by all
workers. Startup only creates threads; a spawn failure closes the queue and joins
previously started workers before returning the error. Runtime resolution and
per-operation workspace reads report failures at their own boundaries. Idle workers hold
no reader. Each operation observes one coherent reference revision; later
operations can see a completed publication without restarting the service.
Before feature components mount, the browser checks the data-independent web API
fingerprint. HTTP middleware rejects an advertised mismatch before app-service
execution. This transport check is separate from reference readiness and saved-state
revision guards; see [ADR0029](./decisions/0029-local-web-app-boundary.md#browserbackend-compatibility).
A semantic or hybrid text query first admits one short read. It checks the
expected generation, predicate, scope and input before resolving the exact
profile identity. Runtime performs inference after the read and worker are
released. The consuming read checks generation before binding the embedding
to the profile in that snapshot. A replaced generation therefore takes
precedence even if the new index lacks the profile. Lexical Search checks
the generation and resolves scopes in one ordinary read. CLI named filters
and Similar locators share a resolution batch and carry its generation. Default query-profile warming and retained
model sessions are independent of database lifetimes. Lexical/reference reads and
stored-vector Similar remain model-free.

One global native mutex serializes model loading/inference, with four inference
threads and the existing bounded worker queue. It releases before SQL ranking.
Stored-vector Similar and lexical/reference operations do not require query assets.
Profile readiness reports stored vectors, verified assets and query usability
separately for stored profiles only, without constructing a native session for
metadata checks. App-service readiness retains the same runtime as query workers.
Required-file metadata witnesses retain verified availability until the package
changes; normal repair is observed on a later check. Native loading still verifies
actual bytes, and an already-loaded session remains usable after disk changes.
The inference owner publishes its finite loaded-profile snapshot after successful
session insertion, so metadata does not wait behind the native inference lane.
Omitted launch selection remains optional until runtime resolves the manifest:
sole profile selects itself, both select BGE Base. Explicit missing choices error.

Build owners emit existing `atlas_progress` events with profile IDs/names, stages,
completed/total work and separate occurrence/unique/reuse counts. CLI-support owns
TTY in-place and bounded nonTTY stderr rendering, elapsed/rate and supported ETA;
unknown work stays unknown. JSON stdout and disabled progress remain clean.
Workflow completion clears the display before reports or errors are printed.
Nested artifact builds do not complete the enclosing setup workflow's display.

Search and filter discovery, reference and embedded reading, filtered saved
lists, roster and addition comparisons receive a non-serialized
`ReadExecutionContext`. Commands without a canceling caller supply an
uncancellable context. App-service checks abandonment before lazy open
and queue admission, before a worker enters its expensive closure, and after
completed retrieval before app projection. A canceled queued item can retain its
slot and blocking waiter until drained; the contract saves work rather than
promising immediate capacity reclamation.

Web state stores the concrete `AtlasAppService`; handlers call its application
operations directly without a mirrored transport service interface. Real router
tests compose small isolated checked-artifact workspaces and retain their runtime
owners. Narrow test-only handlers and blocking closures exercise the production
HTTP execution adapters for admission, cancellation and disconnect behavior.
These probes complement real saved-state/receipt tests rather than replacing them.

Web's `call_read_service` keeps an abandonment guard in the awaiting handler
future and delegates to the existing bounded blocking-call helper. Dropping the
wait marks the context; the actual blocking closure retains its semaphore permit
until completion. Started SQL/model work can finish before reaching the next
checkpoint. This does not introduce native interruption, deadlines, or a promise
that every browser abort drops its server handler. Durable mutations, transaction
receipts and their reference reads use the normal uncancellable path under
[ADR0048](./decisions/0048-atomic-mutable-workflows.md).

Contextual definition operations use this same workspace/retrieval composition.
Bounded metadata batches omit prepared-body decoding while verifying the existing
canonical-envelope checksum. Exact-owner outgoing occurrences retain field/path
and visibility; SQL target uniqueness considers the complete selected owner scope.
App-service supplies typed help destinations, readable labels, query actions and
scoped attribution/notices. Record backing returns existing navigation and ordinary
prepared record content, including authored placeholders and controls. Traits-only
coverage preserves ordinary reads with explicit setup-required nontrait help.

One record detail request selects the exact root, field, embedded path or
passage. Sheet and Similar family hints are opt-in for eligible roots. Related
uses checked Core family metadata to apply a saved section preference. When
the hint is absent, it can still request the parts inventory on demand.
Explicit part selection and Compare keep their own checked inventory.
Trait pages share definition content and its typed Search predicate. The
five-row preview separately reads exact trait membership.

`AtlasRetrievalService` opens over the index and default profile. Vector
text search binds a checked query to the admitted reader. Narrow inherent
methods own strict name/key lookup, browse, text search,
similar, graph, bounded record/term remaster information, Suggested variants and
catalog discovery. The
service uses the concrete index reader defined by the artifact contract.

The filter editor returns groups for browsing or a generation-bound set of
excluded fields for applicability checks. Rust owns the Kind fallback. The
picker shares one workspace for scope and value discovery. Contextual counts,
independent vocabulary and CLI field inspection keep their separate purposes.

The shared predicate compiles to index-owned parameterized eligibility SQL.
CLI CEL and UI structured requests independently target it. Applicable source
fields retain value/missing/null/invalid/not-applicable states; only true matches.
Same-child Exists preserves one witness. Facets use the same bindings and explicit
self-exclusion semantics. Index analysis returns typed optional unavailability for
valid unsupported suggestion contexts. Discovery uses structured eligibility and
explicit saved-list membership; it never loads query embeddings or ranks search
candidates. Nonempty record-content text returns TextContext unavailability
after request and clause validation, rather than silently dropping that text. Malformed predicates, wrong targets/scopes, invalid types and bounds,
and actual model/SQLite/service failures remain errors. CLI raw discovery presents
unavailable contexts as actionable command failures without another analysis.

Count-free vocabulary is a separate discovery request with artifact or saved-list
membership scope, value-search text, bounded paging and selected literals. It has
no query predicate, query text or retrieval mode. App-service resolves saved-list
keys; search forwards scope without embedding; index enumerates known applicable
product values. Empty membership remains empty, and
retained selections do not inflate suggestion totals. Each vocabulary page
returns the reference generation. On a generation conflict the picker restarts
at offset zero and retains the current draft. The categorical CLI directory
reads counts and values with one membership selection in a single snapshot.
The static field and group directory uses the compiled catalog independently of workspace admission. Contextual counts retain
their exact same-child/counterfactual semantics over structured eligibility.
The app counts operation accepts a bounded explicit literal page, independently
of vocabulary enumeration. It uses the same index-owned counterfactual compiler
and counts distinct displayed roots for each replacement literal. For categorical
prerequisites, contextual values and option counts share a grouped read of
eligible members. The read applies the remaining conditions to the same member
and counts each root once per value. Text context
returns optional unavailability before inference, after field/literal/target
validation. Raw CLI field counts retain availability states and numeric extrema. CLI discovery
accepts structured filters, saved-list scope and value-name `--text`; it has no
record-query, retrieval-mode or search-profile flags. Summaries of semantic search
candidates are deferred as a separate product capability.
Shared browser pickers request optional counts only while open, retaining their
independent vocabulary when counts are unavailable or fail. Saved List
discovery follows list membership and reference readiness. Its counts are
independent of the Search model selected elsewhere in the browser.

Index owns useful human labels alongside executable filter definitions.
App-service adds collection-context prefixes, groups, choice and operator labels
and one ordered common field list: Kind, Level / Rank, Rarity, Traits. Presentation
decoration does not declare executable fields or choices.
Editor catalog discovery is independent of active criteria and saved-list
membership. It remains available to repair invalid URL conditions. Operator
metadata includes the input shape (scalar, list, range, availability or nested
predicate); rendering and value transitions use this contract. Executable search
and contextual counts retain their separate index-owned validation.
The common Level / rank primitive is index-owned and uses existing rank/state
for spells and level/state for other applicable families.

FTS and sqlite-vec apply filters, key scopes and product eligibility before top-k.
Search aggregates matching units to one root result while preserving useful
root/owned/field/passage witnesses. Semantic scoring uses max per root, hybrid
defaults to fixed score fusion, and candidate windows remain bounded.
`SearchRanking` also permits an RRF60 dogfooding alternative (ADR0053).
CLI `--ranking` and the browser's URL-preserved ranking selector carry that choice
independently of the embedding profile; adapters do not implement ranking policy.
Search and discovery retain every independently matching record across publication
eras. Explicit counterpart mappings provide navigation and comparison. Exact keys
and saved selections retain their identity; filtered saved lists keep all
independently matching chosen members. Macros are excluded on every
product path; RollTables remain browse/search/detail records.

Text search uses an exhaustive query-embedding error conversion. Empty input and
exact token-budget overflow remain invalid requests, with useful counts and a shortening instruction; model/cache/inference
failures retain their availability classification. Queries are never truncated or
downgraded to lexical retrieval to conceal semantic input errors. Filter discovery
does not prepare embeddings.

Index summaries and selected cache bundles are body free. Explicit detail decodes
one root and batches required fields. Search result witnesses do not cause
per-field/per-marker body reads. Reader connections stay on one generation while
the writer atomically publishes later artifacts.

App-service search pages reuse browse, text and stored-vector Similar retrieval.
The default `result_detail: records` returns localized summaries, ordering and
query-level metadata. The page reports its effective `result_detail`. Compact
text detail supplies the first witness with a preview, falling back to the first
witness. Compact relationship rows include the occurrence page. For configurable
Similar, compact rows put the candidate in `similarity.pairs` alongside its seed
and leave `matches`, `parts` and `roles` empty. Baseline Similar uses text witnesses.
Evidence detail supplies all returned witnesses, matching sections, and available
part and role contributions. All three projections use the same eligible records,
scoring, sorting and page boundaries. Records-only retrieval skips reads and
comparisons used solely to explain results. The ranking field selects the fusion
method for hybrid text search.

Lexical text searches can select `lexical.fields: record_names` to search
indexed names and verified aliases. With `lexical.match: last_token_prefix`,
the last word being typed can match the start of an indexed word anywhere in a
label. Trailing whitespace completes that word. Each option works independently.
The main Search field and Markdown editor combine them for inline completion
without model inference. Main Search applies its current filter.
`POST /api/search/exact` uses the shared strict name and alias resolver with the
typed filter in one generation-checked workspace read. It returns up to five
distinct root records and the eligible exact count without model inference.
The browser can start this read before workspace-default profile selection
finishes. It renders these records in the results list until the current ranked
page supplies the list, coverage and pagination.
Main Search also requests optional recovery advice from
`POST /api/search/recovery`. The generation-checked read uses exact names and
aliases to compare current and cleared filter eligibility. It can suggest a spelling
from the checked name and trait vocabulary and the bundled English word list.
Search owns candidate selection and eligibility. Equally close prose suggestions
are ordered by typo shape. Bundled English word-pair counts can move a suggestion
to the front when its neighbors support a clear lead. App-service projects the optional
action and the browser applies it only to matching committed criteria. The advice
requires no query inference and does not delay the ranked page.
An omitted Similar method selects Passage matches, Any content and decay 0.5.
Explicit options and record preferences retain their meaning.
Configurable Similar carries typed method, decay, part and candidate-role options
for exact record seeds. The same app workflow projects an exact part inventory and
paired match evidence for CLI and web. Configured responses acknowledge both the
scoring and role-mapping recipes. Browser result caches are ephemeral within the
build contract, which includes the domain recipe constants; recipe changes require
a matching frontend before requests are admitted. The browser does not infer
correspondence roles or calculate scores. Inventory can report missing vectors without requiring
model weights. The index-owned section/role projection is backfilled from retained
checked data by workspace migration 20 and refreshed during publication. Existing
record and trait algorithms remain explicit `baseline` methods, labeled Name and
identity and Trait definition respectively; the new passage and centroid recipes
reuse stored vectors. See
[ADR0059](./decisions/0059-configurable-similarity.md).

Core source presets and result scope are independent typed request choices.
`atlas-record` classifies exact admitted fields/owners; index-owned membership
restricts existing lexical/vector units before bounded admission and scoring.
Core includes one native record identity component plus its selected prose,
with explicit identity-only resolution when no allowed prose exists. Traits keep
their existing definition/label representation. The same scorer handles typed
Identity/Section components; correspondence does not invent an Identity prose
role. Both All and Core source presets include root identity; Custom uses exactly
the selected components. Explicit prose-only Custom and baseline methods retain
their scoring contracts. Query-backed
discovery shares scope, while unsupported browse/membership requests reject it.
Offline Core metadata publication is separately versioned and generation-atomic,
without source/model access or new vector inference. The browser remembers one
result scope across text/Similar and source presets by projected family; exact
Custom selections remain local to a seed/generation. See
[ADR0060](./decisions/0060-core-sections-and-search-scope.md).

Developer similarity evaluation uses `atlas-search`'s direct candidate-scoring
workflow over an explicit eligible key universe. It bypasses KNN and scores every
supplied key, reporting unavailable comparisons rather than silently dropping
records. Restricting a product search with `RecordScope::Keys` is still bounded
retrieval, not an exhaustive scorer. Exact baseline scores use the legacy SQLite
cosine over all semantic units, including identities; content methods use the same
logical-part scorer and role masks as product search. Evaluation batches share
stored vector reads and complete passage maxima across decay variants, then
reselect explanation pairs for each variant. Evidence remains bounded to the raw
top ten scored rows. Evaluation preparation/aggregation timings are not product latency.

Product content-method diagnostics separate seed preparation, candidate generation,
vector reads, scoring, and evidence hydration. Their complete pre-reranking root
union is available to the developer runner for admission-recall measurement. The
legacy baseline reports total latency without claiming a complete candidate union.
The direct scorer reports baseline read-plus-SQL-scoring separately because SQLite
calculates the legacy distance while reading; it is not pure vector I/O. No extra
embedding inference, artifact rebuild, or persistent centroid projection is needed.

For query-backed reader context, app-service projects `matching_sections` from
the ranked witnesses. It folds equivalent evidence at the same checked landing
and retains distinct excerpts and owner identities. The reader and the Matches
menu use these display destinations, while scoring continues to use the original
witnesses and Similar pairs. A bounded `preview` carries text blocks or verified
table headings. Missing evidence leaves a link alone. The same preview appears
on each available Similar witness and in CLI JSON. CLI text renders the structured
preview in compact form. Passage recovery derives this presentation from the
prepared source within the existing batch and keeps canonical text and byte
ranges for ranking and exact navigation. Selected HTML passage
responses mark the checked section start using the same source selection policy;
the reader lands, focuses and briefly highlights that marker while retaining the
complete field. The marker is added only to the response after passage validation;
stored HTML, passage hashes and artifact policy identities remain unchanged.
Match display is a remembered browser preference with Hidden, Matching sections
and Detailed modes. Without a saved choice, Similar uses Matching sections and other searches use Hidden. Enabling either visible mode repeats
the applied search on its current page with evidence, while keeping the current
rows and reading position available. Matching sections shows section links and
excerpts. Detailed also shows Similarity coverage, section/role contributions
and paired seed/result excerpts. Switching between the visible modes or hiding
explanations needs no request. Later searches and pages use the selected detail.
The detailed weight table hides rows rounding to 0.0% unless Show smaller weights
is enabled. That option defaults off and is shown only for Detailed Similar results.
Same-record evidence navigates through the reader; cross-record seed or reference evidence uses the shared linked-record
Drawer, preserving the selected result and its return context.

Search pages enrich row rarity and trait labels with catalog definitions by
default. Clients that discard that decoration can send
`include_summary_definitions: false`. Rarity retains its base display label and
has no catalog help. Trait badges retain their value, key when available, and
the summary’s base label. Record summaries carry numeric `level`, its nullable
basis (actor level, item level, or spell rank), and the display label.

Record Similar carries the exact root seed and canonical filters, and returns a
body-free seed summary beside bounded candidate pages. It uses stored vectors. Every request supplies its complete criteria, page and optional
expected artifact generation. The generation check precedes embedding and ranking;
a mismatch returns `ArtifactGenerationChanged` with HTTP409 and expected/actual
generation identities. There is no app window registry or handle lifecycle. Each
page retains admission and query inference where needed. Ordinary unscoped
TextSearch and baseline record Similar may reuse exact per-k native
neighbors through one runtime-shared search-owned store;
index rehydrates their metadata in the consuming snapshot. Lexical, root/window,
fusion, remaster, order and presentation work still execute independently. Similar
validates the current seed and reads its stored vector before lookup. Explicit key
scopes and configured content/part Similar retain their uncached paths. The API
promises neither frozen results nor
a particular cache speedup. [ADR0062](decisions/0062-exact-text-neighbor-reuse.md)
defines full identity, finite allocation limits, duplicate misses and retirement.
Browser URL state owns the removable seed criterion. Similarity uses catalog
choices and vocabulary without text-scoped contextual facet counts.

Result ordering is separate from candidate admission. An omitted order resolves
to Name A–Z for browsing, Relevance for text/Similar, and Saved order for lists.
Attribute rules and seeded Random order apply to the complete eligible browse/lexical set or the
complete accepted semantic set before pagination. The existing adaptive semantic
unit window and hybrid lexical union do not depend on order or page. Coverage,
witnesses and generation retain their existing meaning; no frozen-window registry
or lexical fallback is introduced. Requests retain optional order intent while
responses report the effective order. Invalid context/order combinations fail
before query inference. Contextual facets remain independent of ordering.

Domain owns the typed order: Relevance, Saved order, an ordered nonempty sequence
of unique name/level/unit-price rules, or Random with a u32 seed. Index owns
comparison over existing typed projections. Each rule places unavailable values
last in either direction, proceeds to the next rule for ties, and finishes with
normalized name ascending then canonical key ascending. Random uses stable
seed/key hashing over the complete eligible key set, with only the page hydrated
for browse. It never changes eligibility or shuffles a loaded page in isolation.
Saved-list attribute and Random ordering are read-time app-service views of hydrated
members and never write positions or notes. Unavailable members retain their saved relative order
at the end of unfiltered views, and explicitly saved edition members remain
present. Unit-price ordering compares stored per-item copper; app-service formats
an optional summary label from one typed batch of visible-root price facts,
without additional source-body reads or an artifact rebuild. Any unit-price rule
in the sequence enables these labels. Requested order, rule priority and Random
seed belong to URL/request identity; only Shuffle or an explicit seed edit changes
the seed. Paging and generation recovery retain it.

The browser search owner keeps the current generation and request epoch. Query
keys include criteria, page and generation; first-response adoption reuses the
completed page without a second inference request. Generation conflicts pause
paging and offer `Refresh results`. Recovery cancels affected immutable queries
before removing their data, advances the epoch and restarts at page1 with the same
criteria. Previous-page data never crosses generations. Saved lists, encounter
aggregates and dirty drafts survive this reset. Signals and epoch checks prevent
late old reads from restoring retired data. Similar previews reload their actual
owning detail before retrying against a new generation, including encounter-owned
reference previews. Snapshot-local owner selections remain exact.

The Related operation checks incoming and outgoing record availability using the
same indexed occurrence scope and product eligibility as relationship Search.
It also returns up to five additional outgoing links for the exact selected
owner and field. The destination filter runs before the limit. Version discovery
retains bounded typed variant and equipment family checks for roots. Explore
reuses the reader's direct remaster and source-origin context. Each category
preserves its empty, unavailable and error outcomes. The explicit CLI graph
operation remains available for callers that need complete occurrence details.

The active direction in Explore requests one five-row Search page with
relationship evidence. Browser cache keys include the selection, direction,
profile and artifact generation. Full-result actions enter primary Search rather than an inline
association pager.
Trait-reference searches obtain complete distinct owning-record eligibility from
index evidence through search, then apply the ordinary predicates, ordering and
paging. Exact contained-source membership remains distinct from a root trait
filter. No browser preview supplies search eligibility.

Relationship predicates share the ordinary AND/OR/NOT query tree and the stateless
search-page workflow. Each exact selection has a direction, source-contents scope
and clause ID. Shared retrieval admission validates every selected record/owner/
field/fingerprint, including negative and unreachable branches, before inference.
App-service owns workflow generation and human DTO projection. Index compiles the
complete tree to parameterized eligibility before lexical/vector candidate selection,
ordering and paging. Saved-list membership intersects that tree.

Root totals are distinct and independent of occurrence caps. Human clause annotations
cover all leaves, including negative/zero-result cases; per-root evidence includes
only positive leaves in successful Boolean proofs using shared SQL truth. Occurrence
pages validate the whole predicate, selected clause/result and generation. Bounded
Related readers remain independent consumers, never capped-key search filters.
Counts/value discovery/statistics retain the full tree and existing self-exclusion/
unsupported-context policies. Count-free vocabulary retains artifact/list scope.
CLI browse/text/Similar, contextual discovery and occurrence paging consume these
same workflows. Web Advanced and common controls edit the same canonical tree.
See [ADR0057](./decisions/0057-relationship-scoped-search.md).

Progression from and Graph share the directed record edges. Named-record
leaves point from the required record to the requiring record. Graph connects
an option record to the selection subject by Reference, then connects that
subject to the dependent by Prerequisite. Required By uses the recorded
reference and occurrence. For Search, Prerequisites also counts a verified
concrete class selection as one step from the option record. The index checks
the subject and referenced key together in the admitted snapshot. The picker
and all traversal depths use this relation. Other references stay excluded.
For a direct offer or conditional grant, `progression_with` can restrict
the immediate contributor and optionally the provider on one award.
Reverse effect queries bind the contributor through the same owner, grant
part, step, effect and member. Traversal never follows that input as a new
hop. Verified offers and grants point from the provider to
the option or granted record. Required dedication edges point from the class
archetype to its required dedication. Class and ancestry pools use indexed membership. Class Family reads distinct
levels and List and CLI page the same member definitions used by Graph and Search.
A multiclass selector expands only to feats inside its checked class pool and
level cap. Native ancestry offers use the same verified membership in the
Search starting-record picker and Graph's native ancestry lane. Preparation resolves declared grants and projects their Search roles.
Graph reads the selected connections and their addressed effects. Search
uses the roles on the edges without decoding the grant bodies.

A Search page with match evidence batches the first three verified progression
paths per result. Each distinct provider, decision, input, role and target
retains one matching positive clause and direction. The query deduplicates
paths before counting and paging. Further pages use the same predicate and
result through a generation-bound `search_matches` Progression read. Opening
a path resolves its logical keys through the ordinary contribution read.
Qualified casting and build conditions retain their authored context in Graph.

Search walks selected connections with a deduplicating recursive read.
It excludes the starting record and gives direct membership precedence.
Final Search criteria and saved-list membership apply to the reachable roots.
The picker finds exact starting records with outgoing connections of the
selected types.

For benefits that rely on an explicit reference, preparation checks the
recorded resolutions against the admitted records. Deep validation repeats
that check. A checked
written reference takes precedence over redundant automation. If the required
reference is ambiguous, independent benefits still apply. A plain written
award can inherit a verified schedule without an explicit reference.

Progression eligibility checks whether a record participates in a verified
relationship. The index probes record endpoints and uses compact membership
sets for checked grants and derived feat pools. Name lookup applies the
predicate to lexical candidates before ranking. List and Graph use the same
relationship kinds and exact evidence for grants, heritage choices and native
ancestry access, with bounded pages of neighbors and their witnesses.
The standalone finder also supports typed roots and three grouped record
directories. The selected standalone List can load separately projected family
facts from the same admitted reference generation. Journals supply published
evidence and exact reading links. Catalog 26 includes verified outcome
participants in `has_progression`. The two outcome collections match a single
row per existential clause before ranking. Search reads no detailed outcome
witnesses. Progression supplies those when the user opens a connection.

Casting prerequisites use the Search members stored on each eligible edge.
A casting collection member corresponds to one casting expression leaf,
including alternatives. Named spell identity and authored access stay on
that member. Slot matching also recognizes the typed named spell and rank
forms that explicitly specify slots. Search and discovery share the same
collection binding.

Companion prerequisites use the same collection binding. Plain companion capabilities and qualified companion clauses each
contribute a member. The searchable categories group dragon companions with
animal companions and phantom eidolons with eidolons. A united companion
contributes to collection presence and has no category value.

App-service owns workflow composition/search pages, catalog-to-editor controls,
semantic family presentation and local-state hydration over runtime/search.
Detail retains a body-free root summary, full selected address, and selected-node
identity beside prepared content, useful owned links and an explicit family body.
Authored reference extraction is independent of encounter composition; the private
encounter arithmetic workspace is never transported. Encounter participants have
one composed presentation beside their durable local state, with explanations
attached to adjusted facts. Fact availability distinguishes missing, null, invalid
and not-applicable parents from known zero, false and empty collections.

Encounter read preparation separates checked roots, bounded rules facts and semantic
presentation. Participant preparation loads each distinct source root once in its
workspace snapshot. Difficulty reads typed level and hazard complexity; condition
and relationship context reads source conditions through their rules owner.
Condition-only reads skip the arithmetic baseline. Pending HP decisions reuse
authored conditions for the same source root in one reference snapshot, then
evaluate saved causes for each participant. Mechanics
consumers retain the shared numerical baseline, including its typed context, without
composing presentation. Full encounter display
adds localized summaries and semantic presentation for each distinct root, then
applies independent participant overlays. Selected reference and strike-context
reads reuse the checked selected root alongside the same roster snapshot; selected
owner paths and spell rank remain inputs to their own projections. This reuse is
request-local and does not retain checked sources between workspace operations.

Both browser paths for adding a reference record to an existing encounter
review one comparison. A single admitted roster supplies current and
projected difficulty. A changed target, adjustment, scenario, quantity,
revision or generation invalidates the review. Apply the prepared choice
and guards from that result. Failed comparisons can be retried. A new
encounter still uses the draft preview and creation receipt.

Encounter detail retains a full roster with participant presentations.
The selected inspector can switch immediately and share the same revision
with turn review. Delayed route reads cannot replace a confirmed edit.
A participant carries a separate record summary only when the checked
presentation cannot supply the same identity.

The encounter index uses a local-state aggregate of saved participant rows. It
preserves encounter owner scope and ordering without decoding roster state or
reading participant condition, ability or spell-resource details.

Transient physical price facts retain availability for each currency, and table
results retain collection availability with one owned-link collection in the
table body. App-service supplies compact kind/level/rank captions from typed
facts. Shared readers omit optional known-empty baseline rows and empty headings
without altering source facts; required/unavailable values and explicit authored
clear/empty changes remain visible. No stored visibility flags or HTML emptiness
parser participates in this policy.

Spells and their owned copies display contextual casting ranks and supported
fixed/interval heightening over a transient checked-source copy. Invalid context
and unsupported calculations remain explicit. Partial form changes remain
reference information; interactive form execution is deferred. An immediate NPC
spell that auto-heightens uses the participant’s current effective level after
checked spell and entry rank overrides. A default encounter link omits the rank
so it follows the participant. Explicit rank selection remains a preview.
Encounter roll offers bind to the checked participant revision when the rank
affects their context. Rank preview is
read-only. Encounter casting separately spends revision-checked participant
resources or toggles manual expenditure markers; it does not roll dice, execute
effects or advance turns. Renderers share semantic responses while independently formatting
terminal and browser layouts. Complete selected navigation drives detail caching
and reader transitions. Root terminal summaries stay body-free.

Selected immediate Actor casting entries obtain associated local spells from the
already-decoded checked parent, preserving complete owner addresses. Root activity
rosters expose base and explicit authored cast ranks without duplicating the
roster in each entry. Hazard defense-block applicability is projected explicitly:
known zero AC and maximum HP suppress the primary block while original facts and
valid zero saves remain retained. Shared reference layouts put prose first;
encounter layouts prioritize combat state. Immediate Ability-class actions, effects and feats read inline by default through
bounded embedded-reading batches: one checked parent decode and one attributed
prepared-content batch, up to 32 entries and 256 fields. Roll-table result reading
uses the same bounded owner with range facts retained in the parent presentation.
A reference table roll checks one source, rolls once and prepares each matching
result from that same source. Browser matches carry the title, navigation,
prepared content and links. The CLI requests standard reading detail for each
match. Both retain overlapping matches and unavailable ranges without consuming rows. Index owns exact
locator SQL and complete relationship attribution for each delivered field.
Fields exceeding the 1024 occurrence response budget have an explicit bounded
outcome; valid rich content is never delivered with silently disabled links.
Multi-field detail selections return their distinct field paths in source order.
Reopening a selection binds those paths to its artifact generation. Field
selection also scopes non-content relationships before their response limit.
Explicit terminal sections share one selected record read and prepare rich
content and actor activity references only for the requested sections. Defense
readings retain the ordinary defense labels and rule definitions. Reading continuations
and browser caches bind the checked reference generation; partial content never
seeds selected-detail caches. Direct late-owner landing loads its bounded range
without predecessor reads and retains explicit backward/forward continuation.

All browser reference consumers render the same family meaning, including native
previews and comparison; compact changes density only. Shared prepared content
renders authored controls and exact links. Scrolling the actual reading container
near continuation starts the next finite batch; an idle visible sentinel and a
collapsed section do not start further batches. Complete checked owner anchors
are distinct from selected-detail addresses. Native permalinks preserve modified
clicks, and parent return retains known search/list/reader context and a checked
reading landing.

Encounter quick lookup requests the same complete selected-document view as other
reference readers. App-service checks the participant against current local state,
decodes one checked parent, reads selected content and composes the bounded runtime
overlay in Rust. Casting entries retain their associated local spell roster;
equipment keeps its customized authored view. Spells retain full authored details
and current runtime notes. Supported spell rank changes, adjusted statistics
and damage components are calculated in the same checked read. The browser
renders the resulting ranks and resource eligibility.
Runtime detail uses a separate cache keyed by participant presentation and complete
selection; it never seeds immutable reference caches. Changed participants, stale
generations and missing selections remain explicit. Content-free
hydration captures the artifact generation in the same deduplicated retrieval;
source-free encounters have no generation and require no artifact open. Invalid
referenced participants remain unresolved rather than becoming manual records.

An embedded reader can offer an Original record link only for a resolved explicit
CompendiumProvenance relationship. It opens the current local catalog record,
while the selected reader and its full-page permalink retain the embedded copy.
There is no name-based pairing or substitution of catalog data into local copies.

Web startup uses
full pooled retrieval; short-lived CLI workflows may choose explicit model-free
or stored-vector modes. The bounded executor preserves parallel SQL retrieval;
the shared native inference owner serializes only model loading and inference.
Web routes are transport glue. App-model generates intentional browser DTOs;
the browser neither receives whole Foundry bodies nor reimplements gameplay rules.

Full builds enable the CLI's default `web` Cargo feature and embed the built
frontend into debug and release binaries. CLI-only builds disable default features,
so `atlas-web` and its frontend build contract are outside the CLI dependency graph.
The web command is absent from parsing, help and completions. Both variants retain
the same app-service/model/runtime ownership and workspace format.
`atlas build-info --json` reports the package version and `full` or `cli-only`
variant without workspace access; `atlas --version` stays unchanged.

Web hosting embeds the built frontend into full debug and release binaries. A running
server retains its compiled frontend/backend pair when later builds change the
checkout's frontend output. Frontend hot reload uses the separate Vite dev server.

Saved lists/encounters preserve unresolved snapshots and explicit user choices.
Actor display uses authored baselines with bounded source/participant/condition
overlays and unapplied-context notes. New HP starts from a known integral effective
maximum; unknown does not become zero. Source adjustments apply once, explicit
participant choices replace them, and saved HP/overrides/edit intent survive
artifact rebuilds. No Foundry world execution or guessed aggregate mechanics is
introduced. Local-state migrations preserve existing ambiguous values.
Adding creatures accepts an optional Normal/Elite/Weak choice. Omission inherits
the source (As listed); an explicit choice replaces it and initializes every added
copy from the same effective HP owner. Hazards cannot receive NPC adjustments.
Record detail projects the resolved encounter adjustment using that same source
default owner. The picker shows Normal/Elite/Weak when known and retains inherited
intent until the user changes the selector; unavailable defaults stay unknown.

Encounter difficulty is an app-service projection of the planned roster, typed
source levels/complexity and the existing effective-level owner. PC levels copied
from parties remain encounter-owned snapshots. Local-state stores only nullable GM
reference level/count overrides, guarded by the encounter revision; it does not
persist calculated XP or ratings. A read-only preview calculates an edited reference
within one workspace snapshot before submission. Defeated/disabled state does not
change the planned rating; sides, participant membership, level/adjustment and the
chosen reference do. Missing facts and creatures above party level +4 remain
unavailable. Creatures below party level −4 use the pinned Foundry calculator's
10 XP floor, including each copy in a prospective addition; this is an explicit
Atlas calculation policy beyond the published table. Hazards keep their existing
zero-XP lower-range policy, while unknown complexity stays unavailable. Mixed-level
suggestions are explained and remain GM choices.

Encounter HP actions carry participant identity, expected revision and one explicit
operation: damage, heal, exact current/temporary/maximum correction, or derived
maximum reset. App-service interprets raw integer addition/subtraction input against
the checked current participant, then reuses provenance policy and the transactional
replacement guard. The bounded shortcut accepts parentheses and one initial
plus/minus sign per grouped expression (for example, `-(10+5-2)`).
Enter sends signed Heal intent (positive heals, negative damages); negative Damage
or Heal amounts reverse the operation in Rust before applying its complete policy.
Exact correction formulas retain their zero floor and never acquire a maximum
clamp. Null explicitly clears
current/maximum availability. Formula length, arithmetic and browser-safe final
input bounds are checked, with at most 512 bytes and 64 nested groups; dice,
multiplication and general expressions are unsupported. Damage
absorbs temporary HP first and floors current HP at zero. Participants tracking
Dying enter the shared mortality/lifecycle planner; untracked participants retain
Defeated/Disabled participation behavior. Healing caps at condition-adjusted maximum
HP and resolves eligible Dying/Unconscious causes without clearing unrelated sources
or participation markers. Missing current HP
rejects damage/healing rather than inventing a value. These actions return the
same durable receipt, independently of subsequent presentation refresh. The
three-field HP editor sends SetValues with only supplied raw inputs; an explicit
null inside a current/maximum wrapper clears availability. All fields parse before
one guarded replacement, preserving omitted values/provenance and same-value
maximum edit intent. The participant read model attaches condition guidance by
saved condition ID or exact authored source identity. Inherent condition rows
belong to the participant, so hazards can show them without turn resources.
The effective Stupefied flat check appears with spellcasting when available and
with its condition otherwise.

Local-state initialization and migrations commit schema and metadata together.
List metadata/tags, quantity additions and removal with replacement turn each
have one write transaction. Next turn chooses from the same locked snapshot it
updates, using pure app-service policy. Next turn checks expected revision and request
identity, applies old-END/new-START duration decrements and saves outgoing boundary
context in the same transaction. It skips participants without initiative. Matching
retries recover their receipt; stale distinct commands conflict. The browser presents
reminders after advancement, and dismissal changes no saved state. The latest
completed turn retains the original participant, round and condition
sources/episodes while its notification is open. A later advancement supersedes
that boundary; closing the notification changes no gameplay state. There is no
acknowledgment or past-turn queue. Every relevant durable encounter mutation advances that revision. Duration rounds store one remaining
amount and explicit participant/event anchor; zero retains the condition until
explicit removal, unresolved anchors never tick, and nonround units are reminders.
Manual Set turn, reorder and removal never tick. Persistent Damage review groups
simultaneous types into an explicit damage event, then offers separate per-episode
recovery. Table-resolved totals bypass mitigation; Atlas rolls use checked damage
protections, with Hardness applied once to the combined event. Rolls and lifecycle
recovery require explicit commands; merely opening a review changes nothing. Participant replacements require an
expected revision and fail with a typed conflict when stale. Condition IDs are
not reused, and condition edits check participant ownership inside the write.
Existing-encounter mutations return the canonical encounter key without
hydrating reference presentation after commit. Durable command receipts support
Next-turn and committed event retries. Initiative and rest/reset use a guarded
write and a read-only refresh after an uncertain response. Saved-list import uses its
precommit resolved summaries for receipt counts. Explicit reads own any later
projection failure. These boundaries are defined by
[ADR0048](./decisions/0048-atomic-mutable-workflows.md).

The browser's detail/edit mutation owner serializes commands through their
canonical-key refresh and populates the route alias from the same response.
There is no private optimistic participant overlay. A failed refresh after a
receipt is a saved-but-unavailable state with read-only Retry, not a failed
write. Typed stale conflicts retain the draft and refresh without resubmission.
Save and deletion confirmations await completion; same-entity dirty metadata
survives background refresh and old route completions cannot navigate a new
editor. The index owns its separate awaited deletion and action-local feedback.

## Deferred work

New query projections are added only for useful product cases, with typed bindings,
catalog/SQL/facet evidence and consumer tests. General character skill eligibility,
nuanced affliction filters,
frequency/aggregate gameplay models and tag-artifact search are deferred. Tag-file
validation remains independent; HasMetric is explicitly unsupported rather than
recreating a metric store.

Macro-inspired UI actions, source-local asset ingestion, independent runtime display
locale, broader label selection, representative root embeddings/reranking and new
embedding models beyond the two pinned baseline profiles require separate bounded design/evidence. Their retained source
data does not imply runtime execution support. See [ADR0046](decisions/0046-source-backed-reference-artifact.md) for the source-backed boundary.

### Encounter participation and regain forecasts

App-service projects current acting/reacting capability separately from a
PF2e 8.6.1 next-regain forecast. Unknown condition values produce an unavailable
forecast. Checked source-owned Slowed/Quickened and supported passive in-memory
grants contribute distinct read-only causes alongside temporary encounter
conditions. They use checked reference resolution and immunity facts; no source
restriction is inferred from prose. Quickened restrictions and overlapping
Stunned/Slowed losses remain visible; reads never recover conditions. Turn start
and explicit regain allocate retained action/reaction stock through the guarded
event owner. Explicit Stunned loss uses that recorded remaining stock or the same
source-backed regain forecast. Turn receipts recover before reference loading;
new source-dependent allocations and Spend check the prepared reference revision.
New Sickened applications to hazards use the printed object immunity default,
checked exceptions and the GM's explicit override. Saved conditions continue to
resolve through the existing cause path. Hazard Stealth adjustments feed both
the Detection DC breakdown and future hazard initiative rolls.
A rules-owned RegainPlan supplies allocation facts and the presentation adapter;
regain and explicit Stunned recovery share one consumption reducer. Ordinary
strikes evaluate display-only dice in a checked workspace read, retain the latest
result in browser component memory, and write no database receipts; ordinary casting records table-resolved use from the spell popover. Casting reminders and optional strike context are read-only, with no durable
action-attempt workflow. Known action traits inform the actual Retch lifecycle action;
unknown table facts remain source-specific reminders without an answer-collection API. Scoped detection effects derive from active conditions, without
a saved relationship baseline or editing API. Spell use, resource corrections and rolls that update state or prepare outcomes
for later application keep their existing guarded write owners. See ADR 0048 and ADR 0055.

Hazards use Active/Disabled in place of creature Active/Defeated. Damage reaching
zero disables a hazard; healing does not reactivate it. HP remains separate. Automatic turns
skip either inactive state and continue from the current roster position. Disabled
hazards remain readable/editable and use the creature roster's subdued fact styling.

## Development baseline workflow

Contributor commands in `atlas-dev baseline` publish frozen executable and
workspace pairs outside linked worktrees. Thin shell launchers use a retained
developer executable; rebuilding that tool is explicit and independent of the
published Atlas app. `atlas-storage` owns consistent SQLite backup and missing-only
seed installation under the normal update/access locks. `atlas-index` reads
reference provenance through its existing reader API; publication requires the
developer tool to understand the seed schema and never migrates it.

Copies include saved state and remain independent. Runtime still owns one database
and one schema ledger; there is no shared-reference attachment. Candidate readiness,
compatibility, deep validation and queries run through the selected Atlas app
executable. Explicit normal setup owns subsequent updates. Source/model caches
remain shared, while compiler targets stay checkout-local. See
[the contributor baseline workflow](../development/setup-and-preview.md#reusable-development-baseline).

For a refreshable candidate preview, `atlas-dev baseline web --managed` owns
one foreground supervisor and a launcher lease. The candidate's read-only check
verifies compatibility, the migration ledger, stored profile readiness and
the embedded frontend while the old service stays available. An unchanged
candidate reuses a healthy worker with the expected identity. For a changed
build the supervisor releases only its lease and waits for the worker to drain.
Another launcher's lease can prevent replacement. Stored process IDs never
authorize signaling.

The replacement must prove its running instance, executable digest, frontend
digest, API contract and readiness at the same URL. After a failed replacement,
the supervisor attempts to restore the previous frozen build if it can acquire
ownership. The task database, source and model selection and review edits stay
in place. See the [refresh procedure](../development/setup-and-preview.md) for
timeouts and recovery.

Normal init/status/web remain build-free. Separate candidate-build orchestration
reuses matching frontend inputs/API identity and verified bundle bytes, then
uses warm checkout-local Cargo output. It records executable/UI checksums and
observed source provenance, rejecting source mutation during compilation before
requesting refresh. These receipts do not replace independent final validation;
the baseline publication's deep validation/inference probes are not repeated on
ordinary preview refresh.

Shared maintenance selects an explicit build profile (release by default), freezes
the source checkout and verified app/tool executables, then stages and upgrades a
controlled seed. Long validation runs against that frozen source; caller edits
may resume after capture. Rust retains deep snapshot validation and per-profile
query probes before atomic publication. Evidence remains in the caller checkout.

### Authored content reference rolls

App-service reopens the selected field and resolves its individual interaction
ordinal with the reader's control preparation. It applies the selected casting
rank and encounter binding, checks the source fingerprint, interpretation version,
authored command mode and exact formula, then
validates every supported instance before rolling. Complete bounded damage
expressions with recognized options receive a roll offer after any supported
variables resolve from checked source, selected rank or encounter context. Literal
`/r`, `/gmr` and `/br` commands share the same source-bound endpoint and transient
local result surface, retaining their original modes without Foundry chat routing. These are authored
base-formula reference rolls with supported encounter level and NPC variant
adjustments. Known traits, domains and roll options remain attributed metadata.
Unknown options or dynamic option values receive no roll offer. Immediate
adjusted damage retains each raw typed outcome. The roll service groups by
damage type, floors each group at zero and the pool at one, and returns an
adjusted total when that calculation changes the result. This endpoint performs
no saved-state writes or HP changes. Numeric context is reread and checked before rolling;
unresolved values receive no executable offer. The reader holds transient
results, reuses them when reopening the popover, and replaces them only on explicit
Reroll; there is no persistent roll history. The browser renders supplied previews
and outcomes using the shared dice surface rather than parsing formulas.
Participant inspector and drawer readings keep canonical markup and source
addresses. Effective generated labels and roll offers are projected alongside
that markup. A retained reading presents the authored damage label while its
runtime result is stale, and a new offer starts with a fresh roll result.

Derived action references back to the containing root action retain their verified
destination in the app projection and carry a self-action fact. Reader surfaces
render those labels without navigation, so a source command such as Seek's
`[[/act seek]]{Perception}` cannot reopen the current action as another reference.

Content-roll heading and unit roles are transient app-service projections over the
checked literal components. Authored purpose captions remain verbatim; exact
English time-unit captions supply Duration plus singular/plural unit labels.
Damage/healing categories come from parsed source tags, not display-string tests.
The browser renders these facts and binds each dialog name to its visible heading.
These presentation changes require no artifact re-preparation or locale changes.

### Compact remaster context preparation

Ingest supplies existing aliases, exact counterpart pairs and per-record context
from selected journals and the small curated mapping. Index publishes them in
one transaction using the existing reference generation. The compiled remaster
input identity requires source-backed metadata preparation when the recipe or
mapping changes. Content/layout/native-input compatibility checks remain separate.

Schema32 removes the experimental declaration framework and keeps only the alias,
pair and context projections. Normal setup preserves saved state and compatible
vectors; ordinary reads keep the normal readiness boundary until required
preparation completes. Search retains all independently matching records.
App-service supplies compact facts and journal destinations through ordinary
record reads. Explore reuses those facts when offering versions. No term catalog, missing-save inspector or dedicated
relationship API is retained. See [ADR0067](decisions/0067-remaster-relationships.md)
and the [artifact contract](artifact-contract.md).
