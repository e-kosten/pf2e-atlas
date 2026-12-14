# ADR 0047: Semantic Record Presentation

Status: accepted.
Date: 2026-10-10

## Context

CLI, reference browsing, and encounters need the same authored facts, with different
layouts and density. A generic section/value/profile contract dictates layout
while obscuring family meaning. Sending an encounter stat block alongside that
surface duplicates facts and leaves consumers to reconcile two presentations.

Checked Foundry DTOs remain the sole stored authored authority under ADR0046.
This decision changes transient application responses, not the artifact schema,
ingest admission, search projections, embeddings, or local-state schema.

## Decision

App-service projects selected records into explicit semantic family responses
exported by app-model. Each presentation contains selected identity, prepared
content, useful immediate owned-document navigation, and a tagged family body.
The detail envelope retains the root summary and complete selected address.
Creature, hazard, spell, activity, physical-reference, ancestry, heritage, class,
deity, vehicle, army, and table responses carry only facts needed by current
consumers. Other families intentionally use content
and owner links until a useful family presentation is designed.

Reference and encounter composition share authored actor extraction. Encounters
apply existing bounded runtime policy to those facts and send one composed
presentation beside durable participant state. Modifier explanations accompany
the actual adjusted facts. There is no public duplicate stat-block transport.
The private encounter arithmetic workspace supports existing bounded rules; it
is not another response or an authored reference projection owner.

Authored inline Item inclusions are composed at selected-read time in app-service,
using record-owned field/option policy and the checked prepared caches. Flat,
occurrence-local binding namespaces retain each included field's source locator,
controls and exact relationships; they are not another public document tree.
The composed HTML is shared by browser and terminal readers. Request-wide limits
bound inclusions, depth, fields, references and HTML size. Cycles or unsupported
insertions retain a local unavailable explanation and exact navigation where
resolved; artifact/generation failures keep canonical recovery. Ordinary links
are not expanded. Stored HTML, search text and graph occurrences stay unchanged.
Prepared reading composition can link an immediately preceding heading for one
inclusion, or promote an authored standalone action-title/glyph line. It uses
checked same-target reference ordinals and structural adjacency, never name-based
matching. Existing heading IDs and local reading landings retain their meaning;
source navigation uses the inclusion's exact reference namespace. Description-only
insertions add neither a heading nor a source shortcut. Existing Related records
provides secondary access to the underlying record.

Explicit declared-grant destinations use the canonical graph and navigation in
Explore's References. Non-actor item documents also expose a bottom Grants section
for recipient destinations not already linked in prose, inline inclusions or
feature lists. Sisterhood Orphan links to Inflict Punishment; Eagle Hunter links
to Pet and Train Animal. Show every projected destination in normal reading flow,
without a search action or result-preview cap. Preserve unavailable and bounded
states. App-service owns eligibility and exact-destination deduplication for both
browser and terminal readers.

These links refer to rules; they do not say that an actor qualifies for or has
received the grant. Preserve authored restrictions and existing links in prose,
without matching ability names in text or executing choices and predicates.
Conditional or altered grants can still identify a reference record; its ordinary
preview does not represent an applied, altered copy. Actor roots and actor-owned
selections describe internal composition and do not receive the inline recipient
section. Their Explore references remain available. Encounter application and
lifecycle of internal grants belong to the encounter workflow, not this projection.

Borrowed record views remain storage and presentation neutral. They preserve
availability and typed values; app-service owns labels and semantic composition.
Hazard routine headers use a bounded record-owned reading projection for explicit
leading parenthesized action budgets and optional trait lists. Numeric and written
counts, ranges and alternatives remain turn budgets; individual ability costs keep
their separate action glyphs. Unsupported headers remain authored. App-service
removes a fully recognized prefix only from transient reading copies after canonical
section annotation, preserving paragraph topology and attributed interaction markers.
CLI readers retain the extracted budget and traits beside the routine prose.

Check detail metadata resolves explicit traits with immediate owning Item traits,
respecting the pinned `overrideTraits` semantics. Actor and routine traits never
supply implicit Item context. Each inline inclusion resolves its own namespace.
Generated labels retain basic/secret context; authored custom labels remain intact.
The browser uses the shared explanation popup for additional check traits and the
existing trait-definition navigation. It neither parses macro options nor offers a
save roll through that information control. Unknown identifiers remain visible.

The encounter inspector and selected-document reader both project inline DCs
from the participant's current encounter revision and the checked source
generation. The inspector uses the existing bounded batch selection under
participant ownership. Rust returns the effective values and generated label as
transient check metadata. Authored labels and section anchors remain available
during refresh. See [ADR0055](0055-encounter-condition-evaluation.md) for eligibility.

Renderers format those values independently, including signs and units. Neither
renderer parses source DTOs or prose to recover mechanics.

The browser renders effect references in prepared content as ordinary links in
their authored positions. Prepared content uses the explicit label when supplied
and the resolved destination name for implicit references. Contextual destinations
retain their selection, including a verified spell rank. App-service still
supplies the compact `effect_label` wire field for compatibility with existing
readers.

For whole root records, app-service can promote a standalone final UUID
paragraph from the description to a journal overview link. A dedication feat,
mythic destiny feat or archetype artifact must resolve to a direct page of
the Archetypes journal. An ancestry must resolve to a direct Ancestries page
whose name and displayed link text match the ancestry. Only this redundant
ancestry name may also be wrapped in emphasis. Mixed prose, grouped whole-page
options and section references stay in place.

The transient `journal_link` carries the semantic kind, displayed label, exact
destination and authored occurrence. The browser omits just that paragraph
when the shared header is present in ordinary reading. Canonical content,
source selection, relationships and terminal reading retain the authored
location. Classes reuse their checked class journal destination for the same
header position and keep their separate chapter navigation.

Strike attack effects retain each authored token and resolve to checked reading
destinations. The normalized token first matches immediate non-melee Items on
the actor, using their authored slug or Foundry's name-derived slug when absent.
A local miss compares the original token to Foundry's build-derived slugs in the
PF2e Bestiary Ability Glossary. That tier requires retained pack scope evidence
and a complete bounded read of existing record names and keys. The shared read
operation prepares the lookup on demand and reuses it across participants.
Ambiguous matches stay unresolved, including an ambiguous owned match with a
glossary candidate. These links carry reading context only.

Authored action and casting costs carry a readable label and an optional typed
glyph for one, two or three actions, reaction and free action. Variable, timed
and passive costs retain text; unavailable costs retain their fact state. Physical
usage instructions remain separate from action costs. Spell form/heightening
patches preserve explicit clears. Optional baseline spell requirements, cost and
casting-entry facts omit missing/null and empty or whitespace-only prose only
under a known typed system. Nonempty authored values are preserved verbatim;
unavailable parents and invalid facts remain explicit. The checked source retains
all original values. This baseline presentation policy does not omit spell patch
clears or normalize source data.

Baseline spell area and defense are absent only when a known typed system
explicitly supplies null, meaning no authored area or defense. Missing or invalid
fields and unavailable system parents retain explicit facts; area and defense
patches independently preserve clears. The baseline web reader omits the raw
casting-entry identifier; checked parent context supplies product grouping;
the source fact and JSON contract retain it. Human CLI reading omits technical
casting-entry IDs and command lists; checked associations supply compact spell
rosters, while exact owner navigation remains available in JSON.
Human CLI summary shows identity without reading source bodies at the root;
standard reads the selected reference with inline actor abilities and compact
spell rosters. Full expands supported owned documents with their parent context,
including spells, journal pages and table results, without following graph links.
Explicit field or passage selections remain focused rather than expanding the
surrounding record. JSON supports the same detail selectors. Standard projects
readable rules and semantic facts. Full retains prepared fields and detailed
semantics for the selection. `record source` separately
exports the entire root's checked Foundry DTO, including embedded documents,
retained additional fields, invalid members and presence/union tags, with source
path/hash and codec identity. It reads the existing artifact through retrieval
and app-service, without presentation projection, source admission or a source
clone. Product eligibility applies; excluded tooling remains developer-only.
Original-file inspection remains `atlas-dev index record --original`, which
verifies the configured clone's file against indexed provenance.
Reference readers omit missing optional price units and IWR exception/double
qualifiers, and absent baseline damage categories. Null/invalid IWR qualifiers
and required magnitudes remain visible. Damage captions use presentation order,
while authored component IDs remain unchanged for correlation.
Known-empty optional Notes and heightening damage-increment text have no reading
row; unavailable facts and patch clears remain explicit. Spell forms use authored
names or ordered captions, preserving their IDs for identity and invalid/null
name facts for inspection. Missing optional baseline heightening and forms under
a known typed spell system project not-applicable; unavailable system parents
retain missing/null/invalid. This narrow applicability decision uses typed parent
presence, preserves raw DTOs and does not apply to authored patches.

Shared family readers omit known-empty optional baseline text (including
whitespace-only text) and lists, together with headings that would contain no
reading facts. Not-applicable facts have no row. Required numeric and identity
facts, meaningful unavailable states, zero and false retain their typed meaning;
a false optional feature need not add a separate No row. Present damage formula
and type and table formula/range/result type retain required empty information.
Authored changes use a distinct reading policy: missing means no change, while
null clears and explicit empty text/lists remain visible, including nested damage
qualifiers. These policies do not rewrite checked DTOs or stored facts, inspect
HTML for semantic emptiness, or introduce a visibility model.

Physical price responses preserve outer and per-currency availability as typed
number facts. Readers omit missing optional currency leaves, retain null/invalid
members and zero-only prices, and may omit redundant known-zero denominations
beside a nonzero amount. They do not convert currencies; an empty currency object
does not imply a free item.
RollTable results carry collection availability and their sole authoritative
owned-link list in the table body, rather than duplicating it in generic owned
links. Both corrections are transient app-service projections over existing DTOs.

Equipment subtype facts remain typed rather than becoming a generic field-layout
interpreter. Base damage, rune labels, armor, container, ammunition and kit facts
are projected from checked DTOs; UI layout does not calculate effective combat
values. Authored tables remain source content. A narrow record-owned recognition
policy marks a preserved two-row Hardness/HP/BT table as covering shield durability
only when both hardness and maximum HP equal the typed source values. Mismatched
or more complex tables do not suppress summaries, and BT is never synthesized.

Content interpretation recognizes legacy PF2e font letters A/D/T alongside numeric
action glyphs, with the same semantic markup and accessible labels. Its versioned
preparation context requires ordinary reference republication; neither browser
text replacement nor a legacy cached-HTML adapter is a supported update path.

The shared browser identity row uses a compact service-owned classification
caption derived from typed kind and level/rank facts. Known zero is meaningful;
unavailable level/rank uses readable wording while retaining distinct body facts.
The ordinary header omits technical keys, selected activity glyphs appear beside
the title once, and ability modifiers precede skills. Product record-path
serializers retain literal colons and escape other path characters; API encoding
and full selected owner/field/passage/fingerprint identity remain unchanged.

Selected immediate Actor casting entries carry checked parent context and their
associated local spell roster. Association uses the actual typed source location
and unique checked owner identity; duplicate or unavailable associations are not
guessed. Spell activities expose base rank and explicit authored cast rank,
with source-context casting ranks, including automatic cantrip/focus rank. Root activities already carry
the roster and do not duplicate it inside each casting entry. Browser layouts
reuse this meaning in compact spellcasting groups and selected entry pages.

Hazards carry an explicit defense-block display fact. Known AC and maximum HP
both equal to zero make the primary AC/HP/hardness block inapplicable, following
the pinned upstream hazard policy. The original facts remain in the response;
zero saving throws stay valid and independently visible. Atlas additionally omits
the legacy save block from normal reading only when the primary block is known
absent, all three saves are known zero, and all three retained save details are
known blank strings. Missing, null, invalid, duplicate, nonempty and nonzero data
do not satisfy this exception. This is a display policy, not an upstream source
constraint; actor save facts and checked DTOs remain unchanged. Encounter overlays
restore save display whenever an effective save differs or carries any adjustment
explanation. Both CLI and browser use the service decision. Unavailable AC or HP
does not imply the primary block is absent. Detection displays the authored modifier and
prepared details without asserting a fully executed Foundry Stealth DC.

Each relationship occurrence includes source navigation from its actual root,
owner chain and field. Incoming occurrences navigate the referring source, not
the graph seed. Snapshot-local owners carry the current artifact fingerprint;
stable owners do not need one. Repeated occurrence ordinals remain distinct.

Spell rank is an optional part of checked reading navigation. The app-service
projects supported fixed and interval heightening onto a transient copy, retaining
original source data and reporting unsupported calculations. Prose-only spells
remain readable at any valid selected rank; prose headings alone do not establish
which paragraphs cease to apply. Form selection and arbitrary Foundry rules are
not executed. Parent-owned copies retain local customizations and exact navigation
rather than resolving to a canonical replacement. Original-record navigation
carries the selected rank to the catalog record. Rank preview does not spend
resources; encounter casting is a separate mutable workflow under ADR 0048.

Verified rank changes carry app-service field/component provenance relative to
the same owned spell's authored base. A successful preview is not a statement of
complete heightening coverage; absent patches cannot establish rank independence.
The browser makes the changed fact an underlined explanation button using the
shared Ant Popover composition. Activation by click, tap, Enter or Space opens
brief base context; hover/focus highlights the fact without opening it. Local
Escape dismisses the explanation before its surrounding Drawer. Encounter
calculations use the same explanation cue while retaining their cause/value
tables. This cue indicates available context, including overridden modifiers or
cancellations; rank explanations still require verified changes. Unchanged spell
facts and unavailable calculations do not receive an applied-change cue.

Linked spell effects reuse the selected `spell_rank` navigation context. The
app-service supplies a contextual destination only for an exact resolved effect
with supported rank statistics, retaining the authored target separately. Reading
the effect directly or in the shared Drawer uses the same projection and full-page
address. Effect-to-spell source links preserve the rank when the target admits it.

Battle-form bracket values are interpreted by atlas-foundry-model with its existing
generated override contract; no second source schema or JSON round trip is added.
App-service selects the last eligible source bracket and composes its typed partial
overrides with the baseline, never accumulating every preceding bracket. It compares
against the effect's authored base for per-fact explanation provenance. Known
Foundry defaults such as own-if-higher and armor penalty exemptions are presentation
qualifiers, not changes to a stored actor. Caster-dependent expressions remain
symbolic. Conditional strikes and forms using the character's own unarmed attacks
remain unavailable without that context. Strike range and ability qualifiers stay
beside their attack; unmodeled sense members retain a local Rules reference rather
than implying the displayed senses are complete. Exact pinned localization labels
are presentation vocabulary; unknown labels never become inferred mechanics.
No arbitrary rule execution, effect application or source mutation occurs.

Explicit ChoiceSet values can supply read-only alternatives through their typed
CreatureSize and FlatModifier bindings. Only bounded parent-rank predicates determine
eligibility; unknown actor-dependent predicates remain unavailable. At rank6,
Enlarge exposes both Huge and Large, without choosing one. Reach override values
remain fixed values and must not be described as relative increases. Full authored
rules retain qualifiers such as different increases from a Tiny original size.
The browser and CLI show these transient facts before unchanged authored content.

Read-only casting forms compose supported authored overrides before using the
same heightening owner. Their displayed differences compare against the primary
spell at the selected rank; their rank provenance compares against that form's
own base. Authored sort order is preserved. Unsupported form changes retain their
sparse facts with a local unavailable explanation. These projections neither
select a form for casting nor execute Foundry rules or rewrite descriptions.

Effective fixed-rank traits and rarity drive the displayed identity as well as
mechanics. Rejected rank overrides do not silently fall back to inferred ranks.
Unsupported area increments, changed description patches and patches changing
heightening rules return an explicit preview limitation; cached baseline prose
is never advertised as an executed replacement description. Supporting these
patches requires the same prepared-content and relationship contract.

Prepared sanitized HTML and its field-local marker facts remain the content
contract. CLI uses html2text at read time; the browser uses DOMPurify and native
Ant overlays. No markup AST or alternative stored rendering is introduced.

Human terminal reference reading puts introductory prose before mechanics and
uses the existing bounded embedded-reading workflow for inline ability descriptions.
Spell rosters use checked casting-entry associations and authored ranks without
executing casting. Search renders concise summaries and at most one named excerpt
per result. Match captions use existing indexed owner names without source-body
decoding; whitespace-normalized excerpts end on word boundaries with an ellipsis
when shortened. Exact attribution, scores and coverage remain in JSON; human
output does not mistake a bounded candidate count for a count of strong matches.

Full selected identity, including owner chain, field, passage, and fingerprint,
drives detail requests and query caching. Reader transitions preserve that
identity. Root summaries and search rows stay body-free; richer detail decodes
one root and batches selected content.

## Consequences

Family layouts can evolve without another stored authored model or a generic
layout interpreter. New response facts need a concrete consumer and typed source
evidence. New compact search facts instead require deliberate query/index design.
CLI and browser share meaning without sharing density or display structure.

Within the browser, family presentation components are reused across detail,
preview, comparison, and encounter consumers. Feature components compose their
own controls around that shared presentation. Generic interactions reuse the
shared Ant-based primitives. A new component needs a clear responsibility or
actual reuse need; local copies of the same family layout are not independent
presentation owners.

Reference reading uses family-specific task order: spells put supplied casting
facts and damage before authored prose, followed by structured heightening and forms.
Other reference families use their own task order; encounters
prioritize current combat state and actions. A single principal description in a
simple record needs no renderer-added Description heading; authored headings,
other field labels and multiple description fields remain intact. These are
browser composition rules, not changed projections or source parsing.
Family sections adapt to actual pane
width rather than assuming full-window width. Reference consumers show the same
content and facts; compact density does not suppress sections. Immediate
Ability-class action/effect/feat content reads inline by default through a
separate generation-bound embedded-reading response. Each explicit batch checks one
parent and reads one prepared batch, limited to 32 activities and 256 fields.
An actor-content selection reads only the parent actor's existing authored text
selections and exact attributed relationships. Its availability is independent of
the owned-item collection. The encounter reader caches this text by source address
and artifact generation, adding it to the live presentation without replacing
effective stats, activities, roll context or mutation ownership. Audience and
unavailable/bounded field policy remain with prepared content. This avoids sending
all participants' root prose on every canonical encounter refresh.
The response carries authored content and exact per-activity relationships,
without recursive detail envelopes or duplicated activity facts. Index owns
combined exact-locator prepared/relationship SQL. Every delivered rich field has
complete occurrence attribution; an oversized field is explicitly bounded rather
than shown with missing interactive links. Non-content relationship discovery
remains separate. No artifact schema or admission policy changes.

App-service projects creature ability reading groups from typed authored activation
and category: active/free abilities and explicitly offensive passives are primary,
reactions are separate, and other passives are supporting. Hazard reactions and
free actions form an activation group before routine/additional actions. The same
group is projected for the parent and exact selected owned activity. Missing or
invalid classification remains unclassified. Active/free choices precede offensive passives;
relative source order is retained within those classes. Reading order is separate
metadata: the activity array and checked owner addresses retain source order,
including the ordinals used by runtime modifier composition. Bounded ability reads
filter and order the requested group before cursor/target pagination; an ungrouped
request retains source order. This changes neither stored content nor mechanics.

Owned strike-effect identifiers resolve only to a unique explicitly supplied slug
among that actor's immediate abilities. The projection retains the authored target
alongside its readable name and exact checked navigation. Ambiguous and unresolved
identifiers remain unresolved; neither name matching nor a glossary guess supplies
a destination. Parent and selected-strike projections use the same resolver.
Optional strike range facts preserve authored increment and maximum independently;
a null component means no supplied bound, not an inferred effective distance.

Reading progression follows actual container scrolling near continuation, with
bounded concurrency and identity cancellation. Idle visibility cannot drain a
large collection; collapsing stops future loads and late failures retain already
loaded text with local retry. A direct late owner starts at its bounded range,
with explicit omitted-earlier content and backward/forward continuation. Anchors
encode the complete checked owner address, while a separate landing state keeps
parent return distinct from selected identity. Native permalinks and breadcrumbs
preserve modified clicks and known search/list/record context.

Encounter native quick lookup returns the complete selected-document view through
the shared family renderer in a contextual Drawer. Rust app-service composes the
selected view from one checked parent and the participant's current local state,
retaining adjusted activities, casting rosters, complete spell details and runtime
notes, and customized equipment. Runtime results have a separate participant and
presentation-bound cache and never seed immutable reference detail caches. The
content-free deduplicated hydration captures an optional immutable artifact
generation; no valid source keys means no retrieval or artifact open. Invalid
references remain unresolved. Native source dialogs retain nested Escape and
trigger focus. These are transient workflows, not stored content or family models.

Embedded previews and full-page readers offer Original record only when a resolved
explicit CompendiumProvenance relationship identifies an available catalog record.
The catalog is its current indexed version, not a historical copy. Selected
navigation always retains local ownership and customization; matching names are
not provenance evidence. Overlay controls do not repeat the document title or
display a generic Reference heading; native accessible labels remain available.

Search and saved-list browsing share the browser's results/reader composition and
record-summary activation while retaining feature-owned queries, match evidence,
membership and ordering. Following document links opens one shared contextual
Ant Drawer on every viewport, independently of primary selection or mutation
drafts. Nested links reuse that session; bounded local history restores exact
navigation and scroll. Browser history remains ordinary route navigation.
Full pages use the same family renderer. The separate Reader mode, companion
layout and route are removed without an adapter. Native exact hrefs retain
full-page and modified-click navigation. Original record links use the same
contextual reading session while preserving typed provenance and local identity. These browser rules
live in the frontend guidelines; they do not introduce stored content, a generic
navigation framework or new backend presentation semantics.

This replaces the section/value/profile decision and migration fallback in
ADR0031, while retaining its app-service composition boundary. Old transport,
renderers, profiles, and fixtures are removed together; no compatibility shim
is retained.

Secondary Related composition belongs to app-service and returns bounded exact-owner
references plus root-only verified counterpart and variant categories. The browser
renders content categories and separate unavailable/error states; it does not infer
relationships or run naming/compatibility checks. Detail envelopes carry the full
immutable artifact-context hash for generation-aware secondary queries. This does
not replace source fingerprints in snapshot-local navigation. Similar remains a
root discovery criterion in the stateless search-page workflow of ADR0049, with a
body-free seed summary and truthful bounded pages, rather than a relationship.

Embedded activity summaries expose `has_reference_details` from app-service.
Selected item-body dispatch is shared with that decision: spell, physical and
casting-entry context can add typed facts; summary-only activity/content bodies
need declared additional prose. Known blank public prose with no other supplied
prose can use a plain encounter heading. Missing/invalid/unavailable prose retains
a link conservatively. This bounded metadata check borrows existing typed content
selections without per-row fetches, HTML preparation, cache expansion or browser
parsing. Nonblank markup-only authored strings can retain a link; the flag is not
a new meaningful-HTML classifier. Complete selected navigation remains available.

## Consumable spell association and contextual references

A consumable's `system.spell` is a semantic association even when its description
contains only generic casting instructions. Present it as Spell with its exact
checked navigation and authored casting context. Do not expose it as generic
Contents or reconstruct the association from names/prose.

An inline UUID occurrence and the item's embedded spell remain distinct facts.
When the spell's resolved authored provenance identifies exactly the inline
citation's destination, app-service may attach contextual navigation alongside
the original target. The ordinary inline click opens the contextual spell; the
spell reader retains original-reference access. Suppress the separate Spell row
only when a selected visible rich field supplies that contextual link. Otherwise
keep the explicit Spell association. Conflicting/unavailable provenance does not
choose a winner. This establishes contextual reading, not activation, consumption,
targeting or casting execution semantics. Neither the graph edge nor the authored
source is rewritten to make the display work.

Read-only ancestry, class, deity, vehicle and army reference bodies carry supplied
semantic facts with explicit availability. Class proficiencies are initial ranks,
not an effective character build; army resources are supplied template values,
not saved encounter expenditure. Class/ancestry grants and deity spell grants
retain their supplied level/rank and resolve only verified root destinations.
The record-owned SourceReferenceIndex identity/name policy is shared with a bounded,
body-free search lookup over summaries; detail projection does not decode linked
source documents or guess destinations from labels. Ambiguity remains unresolved.

The class reference groups declared acquisition levels and supplied feat and skill
schedules in the app service for both browser and CLI reading. The presentation
adds choice qualifications from bounded checked rules and exact authored source
evidence. It retains base facts and unavailable schedules. Search key-attribute
filters continue to use the base class's authored attribute array. A verified
authored reference identifies the class's journal page. Section links carry a
checked passage address alongside the whole page address and land only when the
current prepared field has the same identity. These are read-time projections.

Class-feature backlinks use the existing reverse relationship index and the
exact feature lists declared by class records. With no declaring class, one
authored class trait can identify a verified class from the pinned source.
Class spell links open editable Search filters. A focus-spell link uses the
class trait and the indexed focus flag. A base tradition comes from verified
spellcasting rules, so the mapping checks both the class and its granted
spellcasting feature against their reviewed source hashes. For choice-based
classes, the reader offers the tradition options. Character-specific access
and extra grants remain governed by those choices and the individual rules.

Campaign-feature prerequisites share attributed rich-field selection with feat
prerequisites. Content interpretation version 9 includes that selection; existing
artifacts require normal republication. Reference profile additions themselves
are transient app projections and require no schema change or new gameplay rules.
