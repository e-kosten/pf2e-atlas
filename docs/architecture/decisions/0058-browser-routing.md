# ADR 0058: Browser Routing

Status: accepted.
Date: 2026-10-25

Schema 34 retired the trait-seeded Similar behavior described here. See the
[artifact contract](../artifact-contract.md#native-embedding-storage) for the migration.

## Context

Route recognition, path construction, native history writes and change events
were maintained separately from application view dispatch and workspace state.
Adding route families required keeping these implementations synchronized. The
existing URL transport and Search/reading lifetimes are product contracts that a
routing library must preserve.

## Decision

TanStack Router owns one generated file-based route tree, typed destinations,
matching, global location subscriptions and browser history. The Vite plugin and
explicit generation command support both development and clean-checkout checks.
Route files delegate to existing feature owners. The handwritten route union,
regex dispatcher and custom change event are removed.

The persistent application layout owns theme, readiness, profile selection and
Search. React Activity keeps Search mounted and hides it across other routes;
Search requests remain disabled outside Search. TanStack Query continues to own
requests, immutable reference caches and generation retirement. Root link errors
reuse the same theme and application shell, disabling retained Search while
showing recovery. Primary recovery navigation focuses the destination content
container; native modified links retain normal browser behavior. Router loaders
and preloading do not introduce a parallel data cache or semantic inference.

The persistent layout retains one last checked Search destination for shell Search
and brand links. It includes the committed URL, fragment and history context;
Router remains the authority for matching and navigation. The hidden Search view
receives its own retained recovery/reset context rather than another route's
history flags, preserving drafts across a return. A new tab opened from these
native links restores the committed URL, not the original tab's local drafts.

Transport codecs retain string values and repeated sort priority. The record key
in the pathname is the sole reading identity. Optional casting rank uses `rank`;
exact selection and independent parent landing use the bounded, versioned compact
`at` and `focus` address codecs. Those addresses omit the repeated record key and
empty trailing values while retaining embedded owner identities, source
fingerprints and passage hashes. Address identity uses canonical tuple values,
independent of object property order; retained document identity omits rank while
requested navigation retains its explicit rank intent. The browser checks transport shape and bounds;
backend policy remains authoritative for source availability and meaning. The
retired JSON `selection`/`landing` parameters are rejected without a legacy
decoder. URL projection retains requested casting ranks without promoting a
backend-resolved source default into an explicit rank. Native section fragments
remain separate from exact addresses. Owner-return links derive whole-parent
reading from validated generated route context, preserving Search/list criteria
even after direct embedded navigation or a field/passage-specific origin. Filter
recovery replaces failed filter transport with empty, idle Search under
[ADR0057](./0057-relationship-scoped-search.md); invalid reading addresses retain
their separate explicit recovery actions. Search pages, list-index filters and
Encounter Active/Archived selection live in route query state. Embedded-owner
return context and transient recovery notices live in Router history state.
Typed destination factories centralize native hrefs; embedded-owner return policy
remains explicit application policy. Modified links retain native behavior.

Each route family owns its accepted query schema. Validate meaningful conflicts,
reading addresses, typed filters and sorting before canonicalizing. Serialization
removes unrelated parameters, trims committed text, omits automatic defaults and
uses deterministic order while preserving explicit repeated sort priority. Equal
duplicate singleton values collapse; conflicting values are recoverable link
errors. Benign invalid page/limit values normalize to defaults. Canonicalization
replaces history without resetting scroll or unfinished editor drafts. A bare
`/` normalizes to Search; unknown paths expose Link not found and Open Search.

Explicit pagination, encounter tabs and page destinations push history. Continuous
edits, rank changes, normalization and automatic page correction replace entries.
Trait Similar links retain an explicit search profile across tab and order changes;
source-default profiles remain implicit. List slugs are created once and remain
stable through ordinary display-name edits.

Router restores page scrolling and owns contextual traversal. Explicit local
view transitions use same-address history entries scoped to the active router
and view session. Standalone Progression commits List or Graph in the route
after the destination view is usable. Its workspace owns the pending switch.
Record List preparation and rendering share section definitions that specify the
initial pool and connection reads. List and Graph use their own record reads at
the same reference generation. Graph's first scoped
connection page keeps its own loading and retry state.
Embedded Progression keeps its own reading-visit mode. A pivot adds a
same-address step identified by an opaque visit marker. Follow adds a separate
inspection step within the current subject. The reader retains its exact
record selection and owns tab changes. The subject and compatible snapshots
belong to the bounded visit cache. A fresh record URL starts at its addressed
record. Copy and full-page links use the active typed subject and mode.
A same-tab handoff seeds a separate standalone visit.

Import review uses its contextual history for these steps. A desktop draft
guard can allow adjacent traversal only when the live review or its nested
preview verifies the exact frame and base. Full-page exits open a new tab so
the draft stays with the importer.

Local owners keep bounded
positions, focus, drafts and the state required to restore an eligible view.
List history restores the displayed feat selection and its paginated opener
within the same visit and reference generation. URL updates restore only changed
criteria or reading addresses, preserving unfinished local editors and in-progress
reading when paging or changing profiles.

## Consequences

New pages are added through route modules and generated type linkage rather than
another pathname parser. Product URL codecs and exact reading policies remain
Atlas-owned. Generated tree output is tracked and regenerated by tests,
typechecking and builds. Routing adds a frontend dependency and build-generation
step; it does not promise a smaller bundle, faster retrieval, SSR, new navigation
prompts or changed product semantics.
