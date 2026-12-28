# ADR 0046: Source-backed reference artifact and query projections

Status: Accepted. [ADR0051](0051-persistent-workspace.md) amends the physical
artifact and saved-database lifetimes. [ADR0067](0067-remaster-relationships.md)
amends remaster pairs and opaque aliases with source-backed declarations, derived
bindings/supports and explicit consumer policy. The other source authority and
query boundaries remain.

## Decision

The generated reference artifact stores one compressed checked Foundry snapshot
per root. Canonical record identity remains the Foundry pack plus source `_id`.
Readable route slugs are decorative and do not become identity or alias history.
Embedded documents remain in their parent snapshot, including local customizations.
Navigation through snapshot-local owner positions carries the source fingerprint
and rejects a stale generation; a saved ordinal is never remapped to a new child.
Runtime decoding uses the versioned atlas-foundry-model codec without admission,
defaults, repair or an original-JSON fallback. Complete original JSON bytes are
not duplicated in the database; developer inspection reads the source checkout.

Named relational query projections accelerate selected useful filters. They are
rebuildable facts, not separately authoritative Actor/Item models. Root and
immediate embedded Item projections use the same typed extractor. The initial
query catalog covers shared traits/rarity/publication and applicable level/rank,
Actor defenses/saves/IWR/movement and representative Item-family facts.
Unselected fields remain source data. Generic metric EAV, inferred taxonomy,
guessed gameplay totals and synthetic canonical affliction records are retired.

Selected query values distinguish value, missing, null, invalid and
not-applicable. Known zero, false and empty collections remain values. Logical
composition preserves unknown; only true roots match. Exists shares one child
witness, admits one collection level, and preserves uncertainty when there is
no true witness. Only known typed IWR parents receive the upstream-backed
omission-only empty query default. Source presence is unchanged.

atlas-domain owns the shared predicate and passage-address vocabulary. atlas-index
owns executable field bindings, catalog statistics, parameterized SQL, artifact
validation and narrow readers/writers. CLI CEL and structured app filters lower
independently into the same predicate; no CEL/editor translation is required.
The maintained CEL parser owns grammar. Atlas compiles the supported AST subset
to SQL rather than interpreting expressions over source bodies. Unsupported
syntax, fields, types, nesting and excessive complexity fail before execution.
Availability uses an explicitly declared literal-key metadata map.

Accepted-root eligibility has a relational lowering for positive scalar and set
leaves, composed through conjunctions. It uses the same executable descriptors,
literal conversion and family applicability as nullable truth compilation;
direct columns and uncorrelated owner relations expose existing partial/range
indexes. Broad positive grant, advancement and prerequisite collections select
owner IDs from prepared members, with every sibling test bound to one member.
Each prerequisite occurrence carries its own ordered array of searchable
operands. The cited requirement retains alternatives and qualification context.
Explicit key scopes, saved-list membership and lexical candidate checks keep
the correlated collection test. Discovery binds eligibility to its current root
and applies the remaining same-member predicates after removing the edited clause.

Feat exploration separates literal source traits from the effective cost
of a pick. Foundry supplies category defaults even when a trait is absent.
The explicit Skill trait and archetype listings on Crusader’s Masquerade
and I Knew the Heroes establish their Skill cost despite their Class category.
Preparing one interpretation for selectors and offered routes keeps access
consistent while literal Search filters remain reproducible. A scheduled
opportunity describes when to choose. Making every candidate a grant from
every class would obscure the sources that actually provide the feat.

Positive progression traversal uses its directed record membership directly.
Each hop selects one of the requested roles, independently of which Graph
section presents the receipt. Other Boolean shapes, negative membership and
relationship proof use the general three-valued compiler. A root is accepted
only when the complete predicate is true. Relationship proof generation retains
that general truth tree, so query planning does not change attributed evidence.
Unit-price comparisons retain exact SQLite copper-to-gold division rather than
inverting a floating-point threshold. Key scope and lexical/vector eligibility consume the same accepted-root relation.

The root common Level / rank field selects authored spell rank/state for spells
and record level/state for other applicable families, without unavailable-value
fallback or new storage. Its executable catalog identity requires rebuilding.
Product editor labels/group order decorate that catalog in app-service.

Optional contextual discovery availability is distinct from query validity.
The index's self-exclusion analysis is the sole capability authority; search
consults it before embeddings/ranking. Root conjunction facets exclude the full
edited field selection, including negative leaves. Scoped facets preserve
same-child sibling conditions. Valid compound OR/NOT and scoped-negative limitations
produce typed optional unavailability, while malformed target/type/scope/limits
and real failures remain errors. Explicit count-free vocabulary requests have no
search context and enumerate applicable product values in artifact or saved-list
key scope. Selections are validated and retained
separately from paged suggestions and totals. No surface drops a contextual
predicate silently or substitutes dummy counts.

CEL-spec truth semantics govern compilation. Conformance fixtures execute the
selected parser library's interpreter and require Exists to accept a true witness
regardless of unavailable-child order. The cel 0.15 upgrade corrected the earlier
interpreter's order-dependent error propagation. Independent SQL witness tests
cover Atlas's compiled product execution path. See the
[CEL language definition](https://github.com/cel-expr/cel-spec/blob/master/doc/langdef.md#macros).

## Content and retrieval

Authored markup stays in the DTO. The artifact retains one selected sanitized
HTML cache per field with compact local interaction facts, rather than a
persisted RichDocument, general tree, terminal rendering or complete plain-text
corpus. html2text formats terminal output at read time. Browser controls use the
field's markers and sidecar; neither renderer executes Foundry scripts or rules.
Visible reference markers carry an ordinal and compact binding digest rather
than copying target metadata into HTML attributes. The digest binds the sidecar
fact, field locator and authored-field hash. Offline validation checks exact
marker/edge coverage and coherence, without reparsing localized syntax or needing
the original checkout. It detects component drift, not coordinated artifact
tampering or independently verified localized target resolution.
Interaction validation checks marker ordinals and kinds. It does not independently
bind same-kind control parameters to rendered text; this narrower check must not
be described as verification of every prepared fact against authored markup.
Initial preparation includes GM/owner prose and check DCs. Index locale defaults
to English and can be overridden at build time; changing search locale requires
rebuilding. Initial display uses the artifact locale.

Relationships retain attributed occurrences and verified target identities.
Repeated links, unresolved targets and blocked URLs remain distinct.
RollTable Pack results may resolve into the compendium artifact; Document results
use the world-document namespace and remain unresolved here, regardless of how
their collection string is spelled.
Offline validation reconstructs the existing record resolver's compact identity
and name index from checked snapshots to verify resolved structured destinations.
It does not promote unresolved occurrences, because ingest may have additional
excluded-source ambiguity evidence outside the product artifact.
Verified aliases and exact counterpart mappings require explicit evidence.
[ADR0067](0067-remaster-relationships.md) owns current journal-derived context,
reviewed Atlas counterpart mappings and checked source preparation. Retrieval
retains every independently matching record; a counterpart never substitutes for
an exact selected identity. Checked publication and full validation establish
comprehensive derived-data validity. Ordinary search does not decode unrelated
remaster provenance. Source-backed republication preserves saved domains and
stable identities; opaque old strings do not supply invented evidence.

Possible variants use a bounded same-pack/family lookup with naming evidence.
Atlas also ships reviewed equipment families keyed by existing Foundry records.
Retrieval checks all reviewed members and required compatibility facts against
one reference snapshot before returning verified membership. An incomplete set
falls back to the bounded lookup with reviewed exclusions. A family can define
ordered axes with explicit coordinates for concrete members. Each concrete key
belongs to one family. Explore groups siblings by varying one axis at a time and
keeps combinations that vary several axes separately. An exact general record can
cover the whole family or a subset selected by axis values. Retrieval checks
that record against the same snapshot and derives both directions from the scope. An absent or stale general
record leaves any verified concrete slices available. CLI and audit consumers
continue to use the flat variant outcome. The equipment family page addresses
the same catalog by family ID and verifies its member set without an item seed.
It projects reviewed members, axis groupings, and verified overviews
without creating reference records or persisting a second catalog. Record detail
exposes the family address in the shared header when the exact root record's
reviewed role verifies.
These views preserve
record identity, aliases and independent search results. RollTables are product
records; Macros are
developer-only on all product paths, including exact-key access.

Precision FTS indexes identity, verified aliases, typed vocabulary, owned names
and structurally named definitions. Semantic units independently cover selected
root and owned explanatory prose, plus one compact root identity unit. Body text
is recovered from source/prepared content; vector metadata does not retain a
second prose corpus. A typed passage address binds section ordinal and UTF-8 byte
range to source/preparation hashes, with no fabricated identity range.

Selected source sections have one canonical relational row, including their whole
neutral address, byte extent, role, labels and existing public selector. Lexical
section evidence and semantic chunks reference that row; chunks retain only their
ordinal and byte range. Locations share a row only when the section, chunk ordinal
and exact range agree; profile and native input identities stay on the unit.
Root/alias names, owned names and root semantic identity
remain explicit non-section cases. Trait definitions keep their separate typed
identity and seed addresses. Reading a whole section therefore does not depend
on a lexical heading or active vector coverage. Core and Similar use section
foreign keys instead of matching duplicated JSON addresses.

The canonical-section projection has an independent context marker. It is absent
from historical context serialization and excluded from prepared-content,
native-input and public-selector hashes. A compatible metadata upgrade derives
whole sections from retained checked snapshots and prepared content, preserves
unit IDs and vector bytes, and activates the marker through one validated
reference publication. Retired preparation or the known predecessor source
contract is classified before source decoding. Its numerical registry, published
vectors and forced pending values remain intact; passage section references may
remain explicitly unavailable while product reference reads stay blocked.
Explicit source-backed setup resolves those unavailable locations before final
validation and pruning. It cannot reinterpret them as identity or infer trusted
whole-section extents from old chunk coverage.

The two pinned baseline profiles and their shared artifact/input/session contract
are specified in [ADR0050](./0050-selectable-search-profiles.md). FastEmbed owns
inference, pooling, normalization and generic batching; text-splitter owns generic
tokenizer-aware segmentation. Atlas owns selection, context, exact input/cache
identity, source attribution and final native model-budget checks. UTF-8 and the
official query/document prefixes remain intact. No silent truncation or estimator
fallback is allowed.
Eligible roots constrain FTS and vector units before ranking, including explicit
key scopes. Semantic roots take their maximum accepted unit score; hybrid fuses
one rank per root per lane. Vector candidate windows remain explicitly bounded.

## Build and consumer boundary

The aggregate source fingerprint hashes the deterministic ordered relevant input
set, including manifest/pack definitions and excluded inputs. Revision alone is
insufficient for exports and local edits. Record paths and hashes remain compact
provenance; a duplicate complete manifest inventory is unnecessary. Model,
localization and preparation policy identities remain separate context inputs.
Normal product reads do not rescan source files.
The context retains only the resolved trait labels used by selected vocabulary,
not a complete localization catalog. This compact input lets offline artifact
validation reconstruct exact lexical terms and unbudgeted semantic identity
context without requiring the source checkout. Tokenizer-dependent final input
assembly is ingest-owned: vector reuse regenerates the old selected inputs and
verifies their hash, token count and attribution before accepting cached vectors.
Offline index checks do not claim tokenizer-backed input verification. Verified alias terms are checked against their
evidence relation rather than trusted as arbitrary FTS input.

Generated artifacts are rebuilt with the new writer, readers, search and consumers
together. There is no legacy artifact compatibility reader or second authority
path. Temporary writes publish only after coherence validation; failure preserves
the prior artifact. Under [ADR0051](0051-persistent-workspace.md), each composed read
uses one bounded, verified workspace snapshot; publication cannot mix an older
body with newer caches or query units. Saved lists and encounters share that workspace, with
domain ownership retained by `atlas-local-state`. Unresolved saved keys retain
snapshots. New encounter HP uses known effective typed maxima and one supported source/participant adjustment; saved HP,
explicit overrides and edit intent are preserved.

Missing adjustment within a known typed NPC attributes object uses an unadjusted
local participant default, with separate origin metadata. The authored DTO still
reports Missing; it does not acquire an authored Normal flag. The pinned NPC
implementation tests only explicit elite/weak values before adding an adjustment
(`npc/document.ts:45-51,100-111,134-174`). The corpus has 5,237 such missing flags
among 5,492 NPCs, all with integral authored maxima. Treating all of them as unknown
HP would contradict useful known-maximum initialization. Invalid flags and
unavailable parents remain unavailable; explicit source flags and participant
choices retain their precedence and apply once.

This decision supersedes persisted RichDocument and metric authority in ADR0020
and the older artifact/filter contracts. ADR0023's JSON envelopes and exit classes,
ADR0019's intent separation and ADR0031's app-service composition boundary remain;
their historical payload, hydration and fallback models are replaced. ADR0032's
product-purpose requirement applies to derived projections, while generated DTOs
retain the complete admitted source independently of product selection.
The single interpretation owner and thin product boundaries remain unchanged.
