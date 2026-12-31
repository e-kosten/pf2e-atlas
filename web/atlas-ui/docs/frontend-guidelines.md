# Frontend Guidelines

The Atlas web UI is a React frontend over generated Rust app DTOs. It uses Ant Design for general application UI and a small first-party shared UI layer for Atlas-specific interaction patterns.

For cross-surface interaction and copy policy, including text projected by Rust,
read [product presentation](../../../docs/product-guidelines.md). The
[development sequence](../../../CONTRIBUTING.md#development-loop) owns preview,
independent review and PR timing; this guide owns frontend implementation detail.

The application shell owns navigation, product theme, system-following appearance, and reference availability. It receives readiness facts, not the search workspace. Healthy availability needs no status control. Connection failures show an actionable error with Retry; search failures and generation recovery belong beside search results.

The persistent AtlasLayout owns one tab-local search-profile selection from the generated readiness
catalog. An explicit `search_profile` URL parameter wins over the browser's launch
preference, which wins over the server default. Retrieval waits for initial
metadata; while it is pending, the same selection owner supplies the incoming URL
literal to every workspace serializer so reader or criterion updates retain link
authority. This literal does not enable retrieval. Unavailable explicit choices
remain visible. Native Similar See-more links preserve the same pending literal
for copying or opening another tab while their requests still wait for metadata.
A shared Search settings icon button beside the search input opens one Ant modal.
Its draft includes the model and the applicable text-ranking or Similar controls;
Apply commits their complete effective state in one search update. Compare parts
expands within that modal, rather than opening another overlay. Model selection
is inherited by search pickers and Similar previews, including their native
See-more links. General preferences persist in one versioned localStorage object;
the existing model preference migrates once. Explicit URLs override launch defaults
without implicitly saving them. Cancel discards drafts and Apply remembers the
active general preferences. Exact part selections remain seed/generation-specific.
Browser preferences are optional and never switch another live tab. Missing query assets block text
inference while stored-vector Similar and reference reading remain available.
An artifact with one stored profile has no chooser or model-choice copy, including
invalid incoming links. Those links retain their explicit error until the user
chooses `Reset search link`, which removes the unsupported selection while keeping
criteria and reading state. Stale unavailable browser preferences are optional
defaults and resolve to the valid server or sole stored default on launch.
Unbuilt catalog entries are never offered as choices in the comparison UI.
`FilterControls` owns one search row with its trailing settings control. Size that
row to the natural filter-control row below it, bounded by the available width;
applied chip contents do not widen the controls. Let the search field shrink so
settings stays beside it. Similar uses the same normal
control height as text search; truncate its source title to one line while
retaining the complete linked title and source-preview interaction. Filter
controls follow on their own row at their natural widths with the same spacing
at every width; wrap when they no longer fit instead of stretching into a grid.
Toolbar range and choice editors share the arrowless filter popover and use a chevron on their triggers.
Place the outlined Clear button after the range bounds.
Keyboard and mouse opening focus Minimum. On touch, tapping a bound begins editing.
Escape closes the range editor and returns focus to its trigger within the current Search or picker.
Keep trigger labels stable as choices change. Common selections, numeric ranges
and link conditions share a separate wrapping area, so values do not create holes
beneath individual controls. Use compact joined edit/remove link chips; keep each
remove action attached to its chip and its complete title available from the
link-scope popover. Conditions that cannot be represented as independent chips
show a filled dot beside Advanced. Its hover/focus tooltip and accessible
description say “Additional filters applied.” Applied chips
share a neutral surface, border and height; include/exclude color belongs to
the +/- marker rather than changing the whole chip. Do not print the boolean
expression in the toolbar or count groups as though they were individual choices.
Clear filters uses the same outlined control treatment as its neighbors.
The settings icon has a normal-sized button target, accessible Search settings
name and a tooltip summarizing effective values. Model and method controls live
inside the shared dialog; ordinary
filters and result order remain in the main search flow.
Search without committed criteria shows “Search or choose filters.”; committed
text, a Similar seed or a non-null predicate uses the shared executable-search
policy. No-data requests show centered Ant loading feedback, completed empty
requests show “No matching records.”, and local errors remain distinct. Pagination
requires a returned nonempty page, including in search pickers.

A profile switch resets retrieval paging to 1 in the same render and isolates
request/cache/response identity. It preserves submitted criteria, unfinished
controls, exact reference reading, scroll positions and explicit picker candidates
and Add forms. It does not advance the artifact epoch or retire shared detail,
graph, catalog, vocabulary, saved-list or encounter caches. Contextual discovery
carries profile and known generation; option counts load only for active pickers.

A pending default profile belongs to the submission that requested it.
Back, another submission, an explicit profile choice (even the same
value), or closing the picker ends its authority. Opening another
consumer of the current reference generation preserves existing history.

After a saved write use `invalidateSavedReads` to cancel affected reads before
publishing or invalidating, including inactive first reads. Each domain owns
the affected keys. A late first page for an old list sort must never make
the cache fresh. On reference retirement or full publication, refresh saved
projections in place so the character or encounter editor keeps its owner
and drafts. A semantic-only update refreshes readiness.

Browser titles use `page name · Atlas`, with no query, result count, section
hierarchy or secondary-preview name. Primary route components use `usePageTitle`;
list and encounter readers keep their host's saved name. Standalone records and
traits use their displayed title. Index pages use Search, Lists or Encounters.

Saved-list contents use lexical text filtering and structured filters, preserving
saved order. Main search and Add records retain semantic discovery.

## Error feedback and recovery

Show the effect on the user's task, the next useful action and any consequence
for their work. Severity follows impact; placement follows scope. A failed
background request is not automatically a prominent red alert.

| Situation                                           | Presentation and recovery                                                                                                                                                                                                          |
| --------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Connection loss or browser/backend version mismatch | One compact shell notice, with Retry or Reload page. Suppress local notices caused by that same typed failure. Keep independent failures visible.                                                                                  |
| A page or reader cannot open                        | One unavailable state in the affected region, with recovery. A failed read must not become an empty collection.                                                                                                                    |
| A same-identity update fails                        | Retain valid content, drafts, focus and scroll; explicitly identify previous content and put Retry beside it. Never retain another identity or an invalidated generation.                                                          |
| Auxiliary gameplay choices cannot refresh           | Compact status beside the affected controls: for example, Recovery choices unavailable with Retry. Disable actions that require the missing or stale data; do not imply there are no conditions, consequences or recovery choices. |
| Optional suggestions or counts fail                 | Keep the task usable without the enrichment. Counts disappear rather than becoming zero. Add local status only when the missing capability matters to the current task.                                                            |
| A submitted action fails                            | Persistent local error beside the action or inside its open editor. Preserve the draft and selection. Red is appropriate when the task is blocked or needs correction.                                                             |
| A submitted action needs a decision                 | Use a focused review dialog when comparing values or choosing a resolution needs room. Keep the underlying layout stable and offer a way back from the originating action while the decision is unresolved.                        |
| A field needs correction                            | Specific field-associated validation using the field's vocabulary, such as Enter a name. A service failure is not a validation error.                                                                                              |

### Shared implementation owners

Use `src/shared/feedback/ErrorNotice.tsx` for local failure feedback. Pass the
original error as `error`, an authored task-specific `title`, and a working
recovery `action` where available. Use `compact` for secondary read availability.
The component suppresses typed compatibility, reference-readiness and connection
read failures owned by the shell. An unconfirmed write keeps its outcome beside the action, including
inside an open editor; it never claims that the change was unsaved. It renders compact feedback with polite status semantics and blocking
feedback as an Ant Alert. Do not add a feature-local error-banner component.

`src/shared/feedback/errorMessages.ts` owns reviewed explanations selected by
structured app error code. Use `userErrorMessage` when an action stores display
text. Unknown errors receive a contextual safe fallback; they do not expose the
exception. `Error.message`, `AppError.message`, response bodies, HTTP wording,
SQL, file paths, internal identifiers and decoder errors are diagnostic data.
Never interpolate them into product UI or assume a 4xx response is safe copy.
Keep the original error/code/details/cause available for diagnosis separately.
Do not strip diagnostic information from the API error merely to change its copy.
A finite locally authored validation error may display its reviewed text; this
exception does not permit arbitrary API or native exception messages.

The API client classifies transport outages separately from app failures such as
Service busy or an unavailable search model. `app/queryClient.ts` reports exhausted
read retries and failed writes to the owning QueryClient's availability store.
The shell shows one notice, prioritizing connection, workspace and reference
failures in that order. Retry checks readiness. Any successful read can restore
the connection. A working workspace releases saved reads even when the
reference index remains blocked. Ready status also releases reference reads.
Retry eligible active reads once per transition and mark inactive ones stale
for their next mount. Never replay a mutation automatically.

Startup compatibility has its own owner before
feature screens mount. During use, a version mismatch preserves mounted editors
and offers deliberate reload with a reminder to copy unsaved edits.

`GlobalFeedbackProvider` keeps one shared notice. It renders in the shell or moves
inside the active dialog/drawer so its recovery action stays visible and reachable
by keyboard and pointer. Use `AtlasModal` and `AtlasDrawer` for ordinary overlays;
`useConfirmDangerAction` hosts contextual confirmations. Keep this host outside
scrolling modal forms and sticky in drawer bodies. Do not duplicate shell recovery
inside each feature, unmount editors, steal focus or obscure an action behind a mask.

For example, an update may make encounter, turn reminders and condition choices
fail together. Show one Reload Atlas to continue notice, not three Retry panels.
A separate rejected edit still needs local feedback even when a shell notice is
present: suppress by the error's classified cause, never by hiding every alert
under a global CSS selector or a global boolean.

### Copy, timing and outcome safety

- Open a review dialog in response to a submitted action that needs a decision.
  For an action submitted inside a dialog, keep review in that editor. Announce
  background status without interrupting the current task.
- Use the task's vocabulary. Say Knockout options unavailable rather than naming
  an HP lifecycle endpoint. Prefer a short sentence and one useful recovery action.
  Avoid generic headings such as Something went wrong when the affected task is known.
- Bound automatic retries for reads and avoid flashing errors during those retries.
  Preserve existing delayed, non-shifting loading feedback. Do not introduce a
  new fixed delay before reporting a failed submitted action.
- A known successful save followed by a failed refresh must say it was saved and
  offer read recovery. Never invite repeating damage, spell use or a roll merely
  because its display did not refresh.
  Pass the known `outcome` to ErrorNotice so the saved/changed fact and canonical
  read recovery stay accessible during a shared outage, including in an open
  editor. This preserves the action outcome without repeating technical causes.
- A lost response does not establish that a write failed. Say the change could
  not be confirmed and ask the user to check current values before trying again.
  Preserve the workflow's request IDs, revision guards and receipt recovery.
  Existing receipt-aware roll recovery may retry the same request; it must not
  create a new roll accidentally.
- Essential action failures remain available until resolved or the task is
  deliberately dismissed. Let the updated control or content confirm routine
  success when it can. Brief success feedback can supplement that state.
- Use polite status announcements for secondary availability. Reserve assertive
  alerts for important blocked work, associate field errors with inputs, and do
  not move focus merely to announce a background failure. Color alone is insufficient.

### Clipboard feedback

Confirm a copy only after the clipboard write succeeds. For a dedicated icon
button, briefly replace its icon with a checkmark and keep the button size,
position and accessible name stable. A tooltip can show the result next to the
control. For a copy command in an actions menu, keep the menu icon and anchor
the confirmation tooltip to its trigger after the menu closes. Keep confirmation
out of the action row and announce it through a polite live region. Report a
failed write and preserve a manual copy path when one is available.

### Acceptance checks

Exercise one shared failure across multiple requests and confirm one shell
notice with the correct recovery. Exercise an independent local failure at the
same time and confirm it remains visible. Restore the connection and confirm
failed reads recover without submitting writes. Check malformed/unstructured
responses and native network errors for diagnostic leakage. Check an unknown
write outcome and a successful-save/failed-refresh separately. Verify retained
content, drafts, focus, scroll and disabled dependent actions, including at a
narrow viewport and with keyboard navigation. Inspect announcement roles as well
as visible styling; successful automated checks do not establish screen-reader
or physical-device acceptance.

The policy applies these primary references to Atlas's task-based UI:
[GOV.UK error messages](https://design-system.service.gov.uk/components/error-message/),
[Carbon notifications](https://www.carbondesignsystem.com/building-blocks/core/components/notification/guidelines),
[W3C status messages](https://www.w3.org/WAI/WCAG22/Understanding/status-messages.html),
[W3C alerts](https://www.w3.org/WAI/ARIA/apg/patterns/alert/),
[W3C modal dialogs](https://www.w3.org/WAI/ARIA/apg/patterns/dialog-modal/), and
[OWASP error handling](https://cheatsheetseries.owasp.org/cheatsheets/Error_Handling_Cheat_Sheet).

## Design principles

Choose by the user's task and the content's meaning. Each rule below has an
intended use and a concrete failure case; existing UI is not automatically a
positive example. Linked sections define detailed behavior and shared owners.

| Decision                 | Rule                                                                                                                                                                           | Use                                                                                                                                                                                                                               | Avoid                                                                                                                                                                                           |
| ------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Component ownership      | Use Ant for generic UI, shared Atlas compositions for repeated behavior, and product-specific layouts for game facts.                                                          | Reuse `RecordReferenceDrawer` for linked records. See [Shared UI Layer](#shared-ui-layer).                                                                                                                                        | A feature-local record overlay or a custom button that recreates Ant behavior.                                                                                                                  |
| Padding and spacing      | Give each boundary one inset owner; children own internal gaps. Align header, body and footer insets.                                                                          | Drawer body padding around flush record content; 8px control, 16px group and 24px section gaps; normal gutters 24px desktop/16px phone. See [Padding and control-group ownership](#padding-and-control-group-ownership).          | A padded Card inside a padded Drawer, missing body inset, or negative margins to repair nesting.                                                                                                |
| Control groups           | Adjacent inputs and buttons share size and aligned height; importance uses variant.                                                                                            | Default-sized toolbar controls; a separate dense row may be uniformly small.                                                                                                                                                      | A small secondary icon button beside a default-sized text action, or local pixel-height repairs.                                                                                                |
| Fact groups and tables   | Group facts by what the user reads together; use tables for a repeated comparison axis.                                                                                        | Hidden Pit separates durability, saves and IWR; Fighter uses Level → Advancement rows. See [Grouping reference facts](#grouping-reference-facts).                                                                                 | One wrapping run of unrelated facts, a card for every number, or a table for a short price/bulk/usage group.                                                                                    |
| Reading width            | Bound the complete single-column document; keep workspace chrome attached to its pane.                                                                                         | Allfood title, traits, facts and prose share a readable column within the full search pane. See [Styling](#styling).                                                                                                              | Capping prose alone under a wider identity block, stretching prose across the screen, or adding filler to occupy space.                                                                         |
| Entity hierarchy         | Lead a single-entity page with its identity; group related metadata below it.                                                                                                  | Allfood's name, classification/rank, aligned traits and attribution.                                                                                                                                                              | A generic Reference bar above the name or detached trait pills floating beside unrelated controls.                                                                                              |
| Reading and editing      | Keep compact editable values readable. Use an outline on hover, keyboard focus and touch. Keep fields visible when entry is the primary task.                                  | Current page, roster initiative, participant name and current/temp HP share the inline edit cue. Spell rank has a visible dropdown arrow. See [Reading and editing values](#reading-and-editing-values).                          | Filled controls throughout a reading view, or touch targets that depend on hover.                                                                                                               |
| Actions and copy         | Keep frequent actions near their context. Use named icons for familiar compact actions and text for unfamiliar choices; each note must add a fact, consequence or next action. | An accessible icon with a concise tooltip; base rank shown inside the picker. See [Choosing an interaction surface](#choosing-an-interaction-surface).                                                                            | Cryptic unfamiliar icons, tooltips repeating clear labels, duplicate Base rank captions or a checkmark repeating selected-row fill.                                                             |
| Disclosures              | Keep essential rules inline; disclose secondary material only for a selective-reading task, with a clear title and enclosing boundary.                                         | Bordered Ant Prepared at export around a character’s spell preparations. See [Record presentation](#record-presentation).                                                                                                         | Bare expanding text, nested accordions, hiding essential rules, or adding a disclosure merely because another section uses one.                                                                 |
| Rules and current values | Distinguish selected results from their rules; preserve qualifiers, clears and unavailable facts.                                                                              | Fireball's current damage changes with rank; its per-rank increase stays constant.                                                                                                                                                | Presenting a constant increase as current damage, or inferring that Animal Form's replacement statistics stack like Sound Body's benefits.                                                      |
| Updates and failures     | Preserve controls, focus, drafts, scroll and valid same-identity content; keep loading/failure local and allow deliberate content growth.                                      | Initial filter placeholders occupy control slots; rank changes preserve the trigger; retained content has a local refresh error and Retry.                                                                                        | Replacing search chrome with a spinner, remounting on value changes, treating unavailable data as empty, borrowing another identity's content, or clipping substantial detail to freeze height. |
| Navigation and focus     | Reuse shared navigation and exact native destinations; restore the initiating context.                                                                                         | Linked records open one Drawer with local nested history; full-page/modified links stay native; initial focus goes to the heading and close returns to the opener. See [In-place reference reading](#in-place-reference-reading). | Stacked document Drawers, guessed destinations, a separate reader mode, focus jumping to Add to list, or resetting host scroll.                                                                 |

For affected rules, verify the result in the running UI:

- Inspect computed insets and actual adjacent control heights; matching props or
  token names alone do not establish alignment. Check wrapping at intermediate
  widths as well as desktop and phone, in both appearances.
- Edit a small value and delay or fail its refresh. Confirm the same control,
  draft, focus, reading anchor and surrounding geometry survive where identity
  permits retention; show retained content distinctly from successful updates.
- Open optional details and substantial content. Confirm essential facts remain
  visible and all expanded content and actions remain reachable.
- Exercise keyboard activation, nested Escape, close/return and exact native links.
  An editable value needs an accessible action name and visible focus treatment.

These rules do not prescribe a universal character count or force complex kinds
into a prose layout. Creature and roll-table layouts require individual review.
The usefulness of a particular optional section remains a separate decision from
its styling. Review overlay dismissal in ordinary, dirty, pending and nested
states; do not remove a mutation guard to make every overlay dismiss identically.
Inline-expression evaluation belongs to its separate workstream.

## Boundaries

- `web/atlas-ui` owns browser presentation, local browser state, URL state, API calls, and component composition.
- Rust `atlas-app-model` and `atlas-app-service` own product DTOs and workflow semantics.
- Frontend code should not recreate filter catalogs, retrieval semantics, saved-list behavior, encounter mutation rules, or record presentation contracts that already come from the backend.
- Shared family presentation components render the same generated semantic facts
  in detail, previews, comparisons and encounters. Feature modules compose their
  controls around those components; they do not copy the family layout.

## Routing and navigation

TanStack Router owns global matching, typed destinations, location subscriptions
and browser history. Thin files in `src/routes` compose feature views;
`src/routeTree.gen.ts` is generated by the Vite plugin and `routes:generate`.
Change route files and regenerate the tree. `main.tsx` creates the browser
or macOS router with `createAtlasRouter`. On Windows, `DesktopTabs` creates
one router per tab. Read the current router from context and pass it to
helpers that build URLs. Feature imports must leave the route tree unloaded.
`app/destinations.ts` supplies typed native destinations and
`app/navigation.ts` owns exact embedded-owner return.
Use Router Link (or the Ant `AtlasLink`) for page navigation. Shared reading
controls may intercept an ordinary click to preview locally while retaining the
same typed native href for modified clicks. Do not introduce a second pathname
parser, custom route event or direct browser-history writer.

`AtlasLayout` retains Search through React Activity while a different route is
visible; its workspace disables reads outside Search. The layout retains the last
checked Search destination for the shell Search and brand links, including its
criteria, page, exact reading, fragment and history context. Returning through
those links preserves local drafts and bounded scroll; copying or modifying the
link opens that same committed URL in a new document. A tab that has not visited
Search links to bare Search. Query owns requests and caches. Route components pass checked URL inputs to existing feature owners;
loaders and link preloading must not initiate semantic inference. Transport values
remain strings, with repeated sort parameters in priority order. Existing filter
codecs and backend validation keep their responsibilities. Criteria, exact
selection/landing and section fragments remain distinct. Use `rank` for explicit
casting rank, `at` for exact selection and `focus` for independent landing; the
path owns record identity. Search `page` and both saved directories' `q`, repeated `tag` and
`exclude_tag`, and `view` are URL state. Omit Active, write `view=archived` or
`view=all`, and normalize legacy `/lists?include_archived=true` to All unless
a valid view is explicit. Keep literal case variants in filters. Push a history
entry for a tab switch and replace it for live filter changes. Owner-return context and transient
recovery notices use history state. Each route accepts only its own query schema;
normalization replaces history, omits automatic defaults and retains explicit
sort priority. Unknown paths show Link not found with Open Search. A page/profile-only change must preserve local reading
and unfinished editors rather than restoring them from unchanged URL criteria.
Root link errors reuse the existing themed application shell and disable retained
Search requests. After in-app recovery, focus the destination content container
without focusing an input or opening a phone keyboard. Modified links retain
native behavior.
Router owns page scroll and the history entries for contextual Back. An explicit
view change with a Back control creates one reversible step. Browser and desktop
Back reverse the latest step. A named return control can traverse directly to its
verified origin. Preserve a direct destination for a view opened by a link
without that history. Feature owners restore bounded scroll, focus and live
drafts. Forward restores eligible view state without repeating the action that
opened it. In narrow Search, Results retains the selected row and its URL while
history distinguishes the results pane from the reader.

Selected text in record and trait reading uses the shared `SelectionSearch` action.
Reading articles opt in with `data-selection-search`; editable fields and disabled
picker content are excluded. The Ant popover leaves native selection/copying intact
and links to a fresh Search with the text and chosen model. Primary activation
carries an explicit Router history intent to dismiss reading overlays; modified
links preserve the original reader. Model/page continuation updates preserve
unfinished editors and do not carry a new dismissal intent.

## Shared UI Layer

Use `src/shared/ui` for repeated Atlas interaction primitives over Ant Design. Shared primitives should normally compose Ant components instead of recreating generic control behavior with plain elements and local CSS. Current shared primitives include:

- `PrimaryToolbar.tsx`: top-aligned wrapping primary control rows that inherit the root Ant sizes.
- `tables/IndexTable.tsx`: clickable table rows with native title links for keyboard navigation.
- `pages/EntityIndexPage.tsx`: common index page structure for title, summary, actions, and table content.
- `forms/EditableCommitField.tsx`: inline draft fields that commit on blur or Enter and revert on Escape.
- `pickers/SearchPickerModal.tsx`: modal record browsing and preview, with an explicit candidate and feature-owned Add form.
- `overlays/AtlasModal.tsx` and `overlays/AtlasDrawer.tsx`: ordinary overlays that
  keep shared recovery reachable within the active focus boundary.
- `actions/PaneAction.tsx`: pane-header icon buttons and links.
- `actions/EntityActionsMenu.tsx`: entity-header action menus with shared keyboard
  entry, dismissal and focus handoff.
- `InlineIconButton`, `InlineIconLink` and `InlineContext`: text-adjacent context actions and their wrapping. See [Inline context actions](#inline-context-actions).
- `actions/DangerActionButton.tsx`: destructive button plus confirmation modal.
- `actions/useConfirmDangerAction.tsx`: confirmation helper for cases that are not naturally buttons.

Feature modules should pass feature-specific labels, requests, mutations, and DTOs into these primitives. They should not copy the primitive behavior into local components.

Create components for a clear responsibility or actual reuse need. Keep repeated
fact formatting and family layouts in shared presentation owners, and reuse those
owners across features. Avoid both feature-local copies of the same design and
trivial component proliferation that adds indirection without reuse or meaning.
Check visual consistency across surfaces, density modes, themes and viewport sizes.

Search and saved-list browsing compose `shared/records/BrowseReader` with their
own rows, requests and actions. `RecordBrowseSummary` owns shared record identity
and activation; `ReferenceReader` owns the reader controls and reading position,
for the selected result. Linked documents use RecordReferenceDrawer. Keep match explanations in search
and membership/order/unresolved snapshots in lists. Do not fabricate search DTOs
to reuse a layout or copy the browsing interaction into another feature.

Saved-list and encounter detail use `WorkspaceContextBar` for their title,
surface, divider and spacing. Each feature supplies its own actions. Saved
lists keep the labelled Saved lists parent link and Add records in this bar,
with description and full tags available under About. The list pane
owns two compact rows above its scrolling items: search and Filters, then the
result count and current sort. The Filters disclosure uses the shared filter
editor, shows the committed structured-condition count and clears criteria while
keeping the text query and order. Selected choices appear inside their fields,
and record links are created and edited in Advanced. Add to encounter belongs
with the selected creature’s record actions. The index owns
list-name and local include/exclude tag filters and preserves its position on return. Reuse
`ChoicePicker` for the interaction without manufacturing backend filter metadata.
On narrow screens, show results or the reader and preserve the initiating row's focus and position on return.
Collection indexes reuse `EntityIndexPage` and `IndexTable`, with common insets,
wrapping toolbars, navigation actions and date formatting. The table surface
grows with its rows and scrolls locally when it reaches the available height. Keep table overflow
inside its container and record names readable. Loading, an empty collection,
filtered emptiness and a failed read are distinct states; preserve existing data
on failed refresh and provide local Retry.

### Inline context actions

Use `InlineIconButton` or `InlineIconLink` with `InlineContext` for an action
attached to prose, a fact value, or a standalone text label. Use Lucide Info for
explanations and the dice glyph for rolls. For example,
a remaster explanation beside a former name and a conditional-skill explanation
beside its modifier belong to this pattern. `PaneIconButton` and `PaneIconLink`
belong to pane headers and toolbars; their control-box baseline is not an inline
text-alignment policy.

The shared inline treatment owns its geometry: text-relative middle alignment,
a glyph around one text em, a click/focus target of at least 24 CSS pixels, and
an inset focus outline. The inset around the glyph supplies the gap beside the
label. Preserve authored whitespace after the action and leave alignment and
spacing to the shared control. Keep theme colors, hover and focus
feedback with the shared Ant control.

Let `InlineContext` keep the action attached to the final content fragment when
wrapping. The complete sentence must still wrap. Do not set a whole long sentence
to nowrap, duplicate a native anchor into extra focus stops, or insert hidden
characters into copied text to force the layout. Preserve a rich content element's
identity and allow its own text to wrap without leaving the action on a line alone.
Literal text attaches the action to its last word. Prepared content uses the same
layout around the existing formula or rich check label and its portal host.
Rich content such as a record link stays in one wrapping group, with the action
aligned to the final line. The whole group may move to the next line.

The caller owns what activation does. Preserve controlled help/popover state,
content, dismissal and focus restoration when changing a trigger's geometry.
Give icon controls an accessible name identifying their action or target, and mark
the glyph decorative. Use real hrefs for destinations, intercept only ordinary
activation for the reference drawer, and retain modified/native navigation. A
short hover/focus tooltip labels the action and dismisses on Escape without moving
focus; substantial or interactive context belongs in the existing popover or drawer.

Reuse an existing higher-level composition when it already fits the task. For
example, search-setting help belongs in `SearchSettingLabel` with `HelpTooltip`;
its centered label group can retain its established layout. An Info icon beside Roll/Reroll in a control
row is a toolbar action, not a prose annotation. `ValueExplanation` owns readable
value/check explanations; do not replace its state machine just to obtain icon
geometry. Choose by the surrounding task, not by the icon's name.

Check the rendered result at 14px and 16px text, larger text/zoom, short desktop
and 320/390px reading widths, in both appearances. Confirm optical alignment,
24px target size, no orphan action or horizontal overflow with long words and
links, keyboard tooltip dismissal, and the original overlay/native-link/focus
behavior. Matching component props alone do not establish visual alignment.

### Reading and editing values

Use the shared `inline-editable` style for compact values in reading and
scanning views. Keep the surrounding typography and reserve border space so
hover and focus do not move adjacent content. For pointer users the idle value
reads as text, with a neutral border on hover. Give keyboard focus a distinct
ring. On devices without hover, show the neutral border at rest. Apply this
treatment only to enabled edit targets.

Choose the control based on how the value is used:

- Use a directly editable input for compact values that users enter in place,
  such as the current page and PC initiative. Give the field an accessible
  name and show a visible placeholder when an empty field would otherwise
  disappear into the layout.
- Use `EditableValue` for values primarily read at a glance, such as the
  participant name and current and temporary HP. The value is the button and
  opens `EditableCommitField` on activation. Use an explicit action for adding
  an absent value when appropriate, as with Add temp HP.
- Use standard form controls when entry is the primary task, such as an HP
  change amount or an encounter setup form. Group related edits in a form or
  overlay.

Place an editor row’s static detail and validation below its controls. The row
leads with the field and actions, and the detail describes their current selection.

Preserve keyboard activation, an accessible Edit label for value buttons,
Enter or blur to commit, and Escape to cancel. Keep validation and mutation
feedback local and preserve drafts during pending reads. When reviewing a
change, check rest, hover, keyboard focus and touch with both appearances.
Keep adjacent static values visually distinct.

For a discrete choice that describes the record being read, the readable value
can itself open an anchored menu. Spell rank uses its classification chip, such
as Spell 4, with a persistent dropdown arrow; the menu identifies the base rank.
Keep the chip aligned with neighboring document actions and the traits directly
below the natural title row. Do not turn identity into a permanently visible
Select or add a second Change rank row that pushes unrelated metadata down.
This does not make every classification editable: noneditable kinds remain static,
and multi-field data entry still belongs in a form.

### Primary toolbars

Compose primary input, selector and action rows with `PrimaryToolbar`. Controls
inherit the default size from the existing root Ant configuration; adjacent
search inputs, model selectors, filter triggers and primary actions use that same
size. Reserve explicit small controls for dense inline facts, table actions and
secondary metadata. Keep dimensions in Ant tokens; do not compensate for size
mismatches with local pixel heights or additional configuration providers.

The shared owner aligns controls at the top, with consistent gaps and responsive
wrapping. Feature composition supplies meaningful widths: let search shrink
before a primary action wraps, and use a full search row on phone where needed.
Toolbar filter selections occupy their shared applied-filter area instead of
extending beneath individual triggers. Compact Search exposes the same criteria
through Filters with the applied count. Keep the query and search settings
reachable while the disclosure is closed. Standalone choice controls may keep values
beneath their trigger without centering neighboring controls against that group. Verify actual input, selector and button
alignment together at wide, intermediate and phone widths in both themes.

Lists, Encounters, Parties and Characters use the shared directory header. Align the
title and primary action with the directory body. The Characters dropdown in the main toolbar contains All characters,
Parties and Progression. Keep the Characters trigger active on these routes and
mark the corresponding current page in its menu. The directories and details
use their contextual navigation for records, sheets and rosters. In standalone
Progression, keep one finder whose query, results position and focus follow its
visit. Align the category index with the title and search with the directory.
On compact panes, use category and group menus. Keep group jumps, selected
rows and focus intact through a resize. Selecting a category clears search.
Use the directory group key and complete set of entries to decide which
facts can move into a shared heading. Keep skill rank and rules links
individually accessible. On short screens let the controls scroll with
the results. Keep subject navigation, graph inspection and contextual
record reading distinct actions.

On a compact selected-party view, put
the roster identity and Add PC ahead of the roster. Keep New party in the
directory view. Add PC identifies its menu with a chevron and transfers keyboard
focus into the chosen editor. On compact rosters, put level and reference source
beneath the character name, between the reorder and remove controls. A manual
character with only an empty Stats section shows the import action directly below
its identity header. The encounter runner keeps its combat toolbar. Use the toolbar below a directory heading for filters or archive
views.

When an index has insufficient width for its detailed columns, keep the linked name,
identifying facts and row actions together in a compact row. Measure the table's
available width. The title link is the keyboard stop for opening a row. Keep
other links and actions independently reachable. At intermediate widths, Saved
Lists retain a short Updated date and one line of description when available.
Keep a single set of interactive controls and preserve focus when a
settings dialog spans a resize. List and encounter tags retain their measured
disclosure. Offer Edit and a menu with Archive or Restore followed by Delete.
Confirm deletion. After a row disappears, return focus to a nearby row action
or the selected tab if there are no results.

Filter inclusive summaries locally by archive tab before deriving counts and
tag choices. Tag editors can suggest labels from both inclusive queries while
open. Keep manual entry usable on a failed suggestion read. Keep ordinary add
destinations active-only and clear stale selections on a successful refresh.
Show a duplicate list name beside its field with a link to the conflicting list,
including its archived status. Opening that list preserves the draft. Offer a
reorder handle when the saved order contains at least two movable entries.

Shared Ant button and link primitives pass native event props and React refs to
the underlying Ant control, preserving its DOM target for Tooltip and Popover
triggers. Keep the Atlas accessible label and default styling while retaining
library-injected events and classes.

## Ant Design

Start with [Choosing a role](theme-design.md#choosing-a-role) for control props and shared owners.

Ant Design 6 is the selected component library. Generic application UI should use Ant components and component tokens before adding custom controls or local state styling. This keeps hover, focus, selected, disabled, loading, contrast, and light/dark behavior in the same design system.

- `Table` for table mechanics, usually through `IndexTable` for entity indexes.
- `Form`, `Input`, `InputNumber`, `Select`, `Checkbox`, and `Button` for forms and edits.
- `Button`, including `icon`, `type="text"`, `type="link"`, `danger`, and loading states, for generic actions.
- `Typography.Link` or Ant `Button type="link"` for link-colored actions.
- `Menu`, `Tabs`, or `Segmented` for generic navigation or mode selection.
- `Modal`, `Popover`, `Tooltip`, `Alert`, `Empty`, `Tag`, and `Pagination` for standard application states.
- Ant Design loading, disabled, empty, and error affordances where they fit.

Use `literalInputProps` for fields that should preserve what the user types,
including search queries, names, tags, numbers, formulas, and imported text.
Use `searchableSelectProps` for editable Ant Select controls, including tag and
multi-select search, so the policy reaches the native input. Keep Atlas matches
and suggestions available. Leave notes and descriptions to their editor's
typing settings.

Wrap or compose Ant Design when Atlas has a repeated product interaction that should behave consistently across surfaces. Keep custom Atlas components for product-specific surfaces such as record presentation, PF2e stat/rendering layouts, rich result summaries when Ant list/table primitives cannot express the layout cleanly, and encounter-runtime panels. Do not hand-roll generic buttons, icon buttons, links, navigation controls, table selection states, overlays, or form controls when an Ant component exists.

When styling Ant components, prefer `ConfigProvider` component tokens such as `Table.rowSelectedBg` and semantic global tokens such as `colorPrimaryBg`, `colorPrimaryBgHover`, `colorPrimaryBorder`, `colorPrimaryText`, `colorLink`, and `controlItemBgActive`. Avoid using `colorPrimary` directly as a foreground text color or low-opacity highlight fill.

Calculation explanations use the shared `CalculationTable`: cause on the left,
value on the right, with the resulting value emphasized at the bottom. Column
alignment separates cause and value without colons. Keep overridden effects
visible but muted with a dash in the value column; use the backend classification
rather than recomputing stacking rules in the browser. Preserve useful modifier
types and contextual notes alongside their cause.

## Styling

[Theme design](theme-design.md) records the product palette and semantic roles.
Both appearances use brass primary actions and red destructive confirmations.
Use flat surfaces, subtle separators, the existing interface typography and the
shared 6px base radius. Generic controls retain Ant component/token ownership.

Reader hosts share the document type scale in `record-reference.css`, including
related-record content shown inside Tabs. Inline links and text inherit their
local fact, heading or metadata size rather than Ant Typography's UI default.
Controls retain their own scale. Display chips for record metadata and saved-list
tags use 12px text at weight 400 with a 20px line height. Linked chip labels
inherit those metrics and offer a visible keyboard focus indicator in every
host. Use the semantic rarity colors at the same weight as other chips.
Keep kind and level as a separate semibold label alongside the title.

Use the [shared title and control roles](theme-design.md#choosing-a-role).
Apply Fine rules once at a principal heading, with no left stripe. Keep body
and reference ink together. Mark prose links, linked trait names, structured
references and linked ability headings with a persistent thin solid underline.
Strengthen it on hover or keyboard focus and preserve a distinct focus ring.
Keep button-like actions and whole interactive rows in their control styles.

For a phrase that opens a small context popover, such as a save DC in a sentence,
keep the original words as the trigger and use a subtle dotted underline. Keep
the phrase in the flow of the text without adding an icon or button chrome.

`themeDefinitions.ts` owns the authored light/dark anchors and shared semantic
roles. `atlasTheme.ts` projects them into the Ant configuration and document-level
CSS variables. Use the root provider so portaled content receives the same colors.
Generic selected/hover/pressed contrast belongs to these shared tokens and the
root provider's public Button/Radio semantic hooks, not feature-local providers.
Keep solid action fills separate from readable selected-control ink; check settled
interaction states rather than sampling during their color transition.
The shell stores only the optional appearance preference; changing it must preserve
the active route, reader and drafts. Native `color-scheme` follows the resolved
appearance. Pass that resolved appearance to Ant components with documented
light/dark modes, including the shell `Menu`. The shared shell draws one current-route marker across menu items and dropdown launchers.

Every application color comes from `themeDefinitions.ts` or Ant's derivation from
those roles. The small startup fallback in `styles/theme.css` mirrors light-mode
anchors before React applies the resolved appearance, and a parity test keeps that
fallback aligned with the runtime projection. The style guard rejects raw literals,
named colors and undefined CSS-variable references elsewhere. Authored rules, table
borders and highlights use shared reading tokens.

The central color definitions own status foreground/background/border sets, solid-control foregrounds,
HP current/bloodied/critical/temporary/missing fills, shadows and overlay masks as
well as neutral and interaction roles. HP presentation consumes its dedicated
variables, never a fixed green/red or a generic primary accent. Temporary HP is
opaque and separated from the adjacent fill; labels and values retain meaning
without color. Dice, encounter selection and portaled controls use the same
semantic variables/provider. Shaded dice express facets with fill contrast and
draw the visible silhouette once; do not stroke every face and double shared
edges at small sizes. Do not add component-local palettes. Rarity uses
dedicated text/background/border roles for neutral common, copper uncommon,
oxblood rare and purple unique, independently of primary interaction colors.
Keep every known rarity label visible and unknown rarities neutral. Success,
warning and error retain their semantic meanings through theme-owned Ant tokens.

- Use Atlas CSS variables and Ant Design theme tokens; avoid raw color values.
- Atlas CSS variables should describe semantic app states, such as active background, active border, active text, muted text, and panel surfaces. They should be derived from Ant semantic tokens rather than raw brand tokens where possible.
- Put shared primitive styles under `src/styles/ui`.
- Keep feature-specific styles in the feature stylesheet.
- Do not create nested cards or duplicate pane/index/table styles in feature modules.
- Prefer stable layout dimensions for repeated controls so dynamic labels, icons, loading states, and validation text do not shift the page.

### Page and workspace composition

Choose one of three shared layout hosts according to the user's task. Entity
indexes use the inset `EntityIndexPage` composition: identity and actions, an
optional control row, and one restrained table surface. Reading and editing pages
use one bounded document column, with hierarchy supplied by typography, spacing
and rules rather than a card around each section.

Search, saved-list browsing and encounter runtime are continuous workbenches.
Their context or filter strip is separated from the workspace by a rule, and the
workspace panes form one continuous surface. Search and encounter workbenches
may center and cap the complete pane system at 100rem on very wide displays; the
cap applies to the whole workspace, never to each pane or reader independently.
Pane headers inherit that surface and use a bottom rule; pane boundaries use a
visible divider while preserving a larger resize target. Do not give persistent
workbench panes an inset card frame, shadow or separately filled heading cap. A
card remains appropriate for a genuinely independent object or transient
elevated surface, not for the primary regions of a split workspace.

The host types share semantic surfaces, spacing roles and header hierarchy, but
they do not have identical geometry. Do not make an entity index edge-to-edge
merely to resemble Search, and do not put Search or the encounter runtime inside
an inset index sheet. A wide-screen workbench cap is whitespace management, not
a card treatment. Verify the selected host in both appearances and at wide,
intermediate and phone widths; inspect scroll ownership, divider alignment and
resize/focus behavior as well as the static screenshot.

Use `--document-measure` (78ch) as the maximum width for reading prose. Text
wraps naturally in narrower panes. In mixed layouts, apply the measure to the
reading block so controls and structured data can use the available space.
Give single-column record pages one document width, including their toolbar,
identity, traits, facts, prose, lists and horizontal rules. Bound the whole sheet
instead of cutting the prose short inside a wider sheet. Search/list browsing
has a different host: its selected-reader pane fills its split region, with a
continuous background and workspace toolbar attached to the results divider.
Center the complete single-column document inside that pane with a readable
maximum width and one content inset. Identity, traits, facts, prose and related
content share this document width. The pane background and workspace toolbar
continue to fill their region; do not center or constrain the pane itself as a
floating sheet. Use the same shared reader policy for search and saved lists.
Most record kinds retain a simple reading flow; wider panes do not justify filler
or a permanent supporting column. Complex kinds such as creatures and roll tables
may use their width for meaningful structures after individual review.
Variant comparison bounds the whole two-document modal, including both document
insets and their gap. Do not leave that host unbounded when moving reading-width
ownership out of prose; titles, facts and prose must keep the same alignment.
Long journal pages can use a narrow sticky outline to the right when the host can
fit it beside the existing prose measure. The outline supplies a real navigation
task; it does not justify stretching prose. Keep the outline above the content in
narrow hosts, including Drawers, and preserve exact native section links and local
focus/scroll behavior. Decide fit from the actual host: a wide desktop viewport
can still contain a narrow search reader or Drawer. Check the outline after
scrolling, not only at the top; its links must remain keyboard reachable, and a
tall outline must remain usable within the viewport. Keep focus on the target
heading after a jump and preserve the exact section destination for native links.
Do not reserve an empty outline column on short pages.
This follows the [USWDS in-page navigation pattern](https://designsystem.digital.gov/components/in-page-navigation/);
Atlas chooses the responsive fit and keeps its established reading hosts.
In a reference Drawer the document fills its body.
Simple records use one identity flow: title/action glyph with classification/rank
at the trailing edge, followed by document actions, then traits on their own row
and source attribution. A control that changes classification, such as spell
rank, sits below the classification without moving it; text-only activation facts
belong in the document body. At narrow pane widths the classification stack wraps
beneath the title and aligns to its leading edge rather than squeezing it. Use this
identity structure across non-creature kinds and reading hosts, rather than
maintaining spell/equipment exceptions. Put this default in
DocumentIdentityHeader, not a family-name allowlist or a remembered opt-in flag.
Treat this as an identity composition, not a requirement to force result summaries
or encounter roster rows into the same vertical stack. The spell classification
chip opens its rank menu and shows a persistent dropdown arrow.
Do not reserve an invisible reset slot or repeat base-rank copy outside the rank
menu. Let the title and action group share a row when they fit, including on phone; wrap for
actual content rather than forcing every narrow header into separate rows.
Use the same muted `Source: <publication>` caption for every record kind and
reading host; do not invent a separate equipment or Drawer attribution style.

Equipment puts supplied price, bulk and usage before subtype facts and complete
authored rules. Longsword shows base damage; Frost Brand keeps base damage and
runes separate rather than implying a calculated attack. Preserve Steel Shield's
authored durability table; omit duplicate numeric summaries only when the service
confirms matching table values. Kit contents retain nesting, while their prose
keeps qualifications such as rope length and ration duration. These compositions
own internal gaps; the page, pane or Drawer still owns the outer inset.

Spell reading order is identity, supplied casting facts and damage, authored prose,
then structured heightening/forms. For example, Allfood's Cast and Target are
available before its description and authored Heightened paragraphs. Preserve
both authored prose and typed heightening; do not parse or deduplicate one against
the other.

Use `ValueExplanation` for readable values with optional calculation or source
context. A thin dotted underline is the persistent cue. Hover and keyboard focus
change the value and line to Ant's semantic link-hover color. Click, tap, Enter or
Space opens the anchored explanation. Hover and focus alone do not open it.
Escape closes this explanation before a surrounding Drawer; close returns focus
unless the user deliberately moved elsewhere. Opening it must not reflow the fact.

For example, adjusted AC and condition-modified saves open their existing
cause/value tables. Keep applied, overridden and contextual entries even when
modifiers cancel or the final number is unchanged. The cue means explanation
available, not necessarily a net change. Keep a useful calculation title, but do
not repeat a neighboring fact heading above a one-line explanation. Unavailable
facts remain explicit; the underline is not a substitute for an error or choice.
Do not wrap another control in `ValueExplanation`: condition names and trait pills
keep their native rule links, HP retains its editing cue, and action-spending
chips remain direct actions. A changed trait group can use an adjacent underlined
"Trait changes" explanation rather than hijacking each trait's destination.

Use `SpellRankValue` around facts with backend-supplied rank-change provenance.
Fireball's rank-5 damage reads 10d6 fire; activating it shows only
"Base rank: 6d6 fire". Allfood's changed target uses the same cue. Compare against
the selected copy's base, not the previously viewed rank or a replacement
compendium record. Do not underline an unchanged spell fact merely because rank
was selected, imply complete heightening coverage through color, or hide an
unresolved choice in the explanation. Prose remains authored even when a nearby
structured fact changes. Casting-form differences use the selected rank; raw
form patches with an unavailable preview retain their local explanation.

Selected casting rank also travels through backend-supplied contextual effect
links. For Animal Form at rank4, Bear opens the existing reference Drawer at
rank4, with Large size, 15 temporary HP, AC18 + your level and the supplied
strikes before the full rules. Changed effect facts use `ValueExplanation` with
brief base context. Preserve qualifiers such as using your own modifier if
higher; expressions involving a caster stay symbolic. Keep these source facts
read-only: inspecting a form neither selects it nor changes an encounter actor.

Render supported effect statistics with `SpellEffectPreview`; do not reproduce
them from spell prose, infer links by animal names, or select the largest choice.
Enlarge at rank6 shows both eligible size options, each with its supplied facts.
A source reach override is labeled fixed reach, not a relative increase. When
statistics and full authored rules are both present, a Rules heading distinguishes
that complete text from the rank-specific facts above it. Source rules remain
unchanged. Native links and the Drawer's full-page action retain the same selected
rank; normal close/Back behavior still belongs to the shared reference reader.

Omit the renderer-added Description heading when a simple record has
one principal description field. Battle Medicine then reads Prerequisites,
authored Requirements and prose without a competing generic heading. Keep all
authored headings and other content-field labels, and label multiple description
fields separately. Retain the field label for unavailable prose so the affected
content remains clear. Hazards keep the constrained document flow with essential
rules inline. Creature grouping and width require their own review; a shared
actor data family does not justify reusing a wide creature layout for hazards.
Wide authored tables retain deliberate
local overflow rather than widening the page. Compact density changes spacing,
not the available record information.

### Padding and control-group ownership

Use the [content spacing roles](#content-spacing) for reading content. Ant-derived
`--space-micro`, `--space-control`, `--space-group` and `--space-section` provide
4px, 8px, 16px and 24px. Comfortable bodies normally use 24px insets, reduced to
16px on narrow screens. Full-bleed workspaces delegate the inset to their
toolbar/pane bodies rather than adding a second page inset.

Every boundary has one owner. DocumentPagePane owns a standalone page's inset
around its composed identity and flush detail. RecordDetailPane owns the body
inset inside a selected-results reader. A reference Drawer body owns its inset
and the contained detail is flush. The
page/pane host owns the surface background, border and shadow: reusable detail
content must not bring another card into an overlay. For example, Battle Medicine
in a Drawer has one reading surface, not a padded surround and nested card. The
shared RecordPresentation arranges facts/prose and adds no outer padding. An
encounter pane owns the inset around its product-specific content. Header/footer
insets align with their body: encounter pane bars and bodies inherit
`--encounter-pane-inset`; browse headers and content inherit `--browse-pane-inset`.
Include decorative borders inside that total inset, so selected and unselected
result titles align with Results. Do not give a header its own smaller gutter.
A section supplies internal gaps, not another body
inset. Do not repair nesting with negative margins or arbitrary local padding.

A single-entity page starts with the entity name and its actions. Do not put a
generic Reference or Details bar above Allfood's title or a trait definition.
Keep the action component mounted while the identity arrives or refreshes, so an
open saved-list dialog survives the read. Use pane labels where they distinguish
actual regions, such as encounter roster and turn details.

Standalone record and trait pages use native document scrolling. DocumentPagePane
and its card grow with the content; do not constrain the card to viewport height
or give it an independent vertical scrollbar. Wheel scrolling over the surrounding
margin and PageDown must move the same page, and the end of a long record must
remain reachable. Search results/readers and reference Drawers retain bounded
scroll regions because they coexist with other reading context; preserve their
landing, close and Back boundaries. A wide authored table may scroll horizontally
inside its own region without moving the surrounding prose.

Apply Ant region insets through its documented semantic styles, using the shared
spacing variables. An Atlas class alone can lose to the library's selector. The
reference Drawer's content-sized header must not flex-shrink: its bounded overflow
keeps a long identity reachable while the body scrolls independently. Verify the
title, close action and computed body/header insets after opening on phone and
desktop; DOM presence and focus assertions do not establish visible geometry.

BrowseReader uses one shared BrowsePaneHeader composition for wide and narrow
results. Its explicit workspace background, insets, control sizes and centered
vertical alignment remain consistent across that breakpoint. The desktop Search
toolbar spans the split and groups results controls with reader navigation and
status. Saved-list results put both rows inside their own pane. The saved-list
reader starts with its document and uses a local action or status row when
needed. Both panes retain independent scrolling. On narrow layouts, the visible pane owns its header and the
reader keeps the Results return control. The browse host supplies a trailing
Clear selection icon when its feature provides a clear callback. Search and
saved lists clear their selected URL; record pickers clear the candidate while
retaining their form draft. Restore focus to the result context and disable clear
during a submitted write. In narrow main Search, Results keeps the selection.
Show Clear selection beside the selected result, falling back to the results
header when its row is absent. Narrow record pickers keep Clear selection in
the results header. Removing an applied filter chip returns keyboard focus to
its filter trigger. Keep Open full page with the document identity while
ordinary browse details load or change, rather than briefly moving it into the
workspace toolbar. Verify pagination, reader navigation and status through
wrapping, pane resizing and loading/empty results.

Give each action group one Ant size and one owner for its gaps. For example,
the hazard badge, reference button and Disable button share one row with
`--space-control` (8px) between each pair. Apply the same rule to an input
beside its actions. Use `.action-group` for wrapping flex rows. A grid or other
existing layout can use the same token directly. Deliberately compact groups,
such as table-row icons and phone saved-list actions, use `--space-micro` (4px)
throughout. Joined controls keep their connected edges.

Choose the button treatment for the group. Use a neutral outlined icon or
labeled button beside a filled primary button, with aligned heights. Quiet
all-icon groups and text-adjacent help can retain their borderless treatment.
Check the visible edges at rest in both themes. At wide and narrow widths,
measure the gaps between adjacent controls on each line, including conditional
actions, links, inputs and any badge in the group. Check the focus target and
wrapping when the available actions change.

Keep essential facts inline. An optional collapse needs a selective-reading task,
such as a long reference list or nonmechanical creature narrative during combat.
Do not hide mixed source prose merely because its label says description. Prefer
ordinary headings/scrolling when the task requires most sections. Use an aligned
full-width Ant header, explicit expanded state and consistent body inset; preserve
open state on refresh. No nested or automatically expanding collapses. Source
narrative normally remains inline on its full reference page.

### Content spacing

Spacing expresses relationships between content. A heading belongs to its content,
entries belong to a collection, and collections belong to sections. A component
wrapper adds no gap unless it represents one of those reading boundaries.

| Relationship                               | Default                    | Example                                                    |
| ------------------------------------------ | -------------------------- | ---------------------------------------------------------- |
| Label and value, or icon and adjacent text | 4px or normal word spacing | AC and 20; an action glyph beside its name                 |
| Additional rows in one fact cluster        | 0–4px beyond line height   | Perception and Senses; continuation rows of wrapped facts  |
| Renderer-owned heading to its content      | 8px                        | Statistics and its first fact; Strikes and its first entry |
| Neighboring items in a small local group   | 8px                        | Controls for one HP task                                   |
| Distinct fact groups or repeated entries   | 16px                       | Ability modifiers and Skills; consecutive strikes          |
| Major reading sections                     | 24px                       | Defenses and Statistics; mechanics and narrative           |

Keep 8px between activity traits and adjacent facts when they stack. When
the trait row directly precedes an embedded ability's authored description,
use the 16px interval for distinct groups. Side-by-side strike facts keep their
existing alignment.

**One boundary has one spacing budget.** Prefer parent grid/flex gaps for sibling
spacing and reset child margins at that boundary. Prose may use block-flow margins
inside its own owner; trim its first and last edges where an enclosing owner
supplies the surrounding space. Measure rendered positions: block margins can
collapse, while margins between grid/flex items do not.

For repeated entries without a divider, use a 16px collection gap. With a divider,
use 8px on each side of the rule: approximately 17px total with a 1px border.
Keep collection edges flush and empty groups quiet. Do not combine 16px bottom
padding and 16px top padding at the same internal boundary. Similarly, an 8px
heading margin plus an 8px parent gap produces 16px, not the intended 8px.
A routine within-section boundary should normally be smaller than the boundary
between comparable major sections; substantially longer independent entries may
use the section interval when their reading structure warrants it.

Use 8px after renderer-owned headings, with their preceding section interval
owned by the parent. Use semantic heading levels and visual emphasis for nesting:
Ability modifiers and Skills are subordinate to Statistics. Preserve authored
headings. Within authored prose, leave more space before a heading than after it,
and trim the first heading's top margin when the host already owns that boundary.

A heading must be at least as large as the body text it introduces. With 16px
reference prose, use 20px bold type for primary sections, 18px bold for
subsections, and 16px with added weight and spacing for deeper headings. In
narrow reference drawers, use a 20px title, 18px primary headings, and 16px for
subsections and deeper headings. Full record titles use 24px.

Assign visual prominence by the heading's role in the reader. A top-level
authored heading may divide the main text or sit inside an existing section.
Keep semantic nesting when adjusting visual prominence. Fact labels use body
size at semibold weight. Preserve emphasis in rule prose and numeric values.

Short facts use 1.5 line height; running prose uses 1.55. Keep labels, values and
essential qualifiers together, with long values wrapping inside their group.
Controls may increase a fact row's natural height. Use `.75em` between short rules
paragraphs and `1em` between paragraphs intended for extended narrative reading.
Paragraph spacing is applied once, with no trailing margin at a composed-content
edge; a wrapped list item does not receive a paragraph margin unless it contains
an actual paragraph. Keep prose spacing relative to type size. Review line-height
changes independently from boundary fixes and reading-width changes.

Use the same reading roles in pages, selected readers, Drawers and encounters.
Hosts retain their existing inset, surface, width and scrolling ownership. An
outer page gutter and a reading sheet's inner inset are distinct boundaries and
can both be legitimate; an already inset Drawer containing a second padded
detail panel duplicates one boundary. Preserve the complete bounded-document
policy rather than constraining prose alone. Do not stretch content or increase
gaps simply to occupy a wide host.

Reference facts, narrative, authored tables and controls need different internal
rhythms. Start authored table cells with 8px vertical padding and retain deliberate
local overflow; long prose cells may need additional room. Generic controls keep
Ant sizing and padding; encounter HP, condition and turn controls keep their
feature owner. A compact reading change must preserve control targets, focus
rings, inline explanations and wrapping. It does not introduce smaller fonts,
additional disclosures, suppressed facts or a selectable density mode.

Keep small relationship intervals stable when a host narrows. Apply the shared
24px/16px body-inset policy and reflow fact groups without distributing related
facts across the pane with `space-between`. Keep major sections at 24px by default.
Both appearances use the same geometry. Inspect wide, intermediate and narrow
hosts, including a narrow reader inside a wide window, with long qualifiers,
repeated entries and short records. Dreshkan, Hidden Pit, Heal, a simple item and
a journal/table provide useful distinct cases. Check actual content-box gaps and
screenshots together: font leading and control height affect perceived whitespace.
Use a few representative behavioral geometry checks rather than assertions for
every CSS declaration. Follow responsive acceptance below for enlargement, reflow,
keyboard/pointer use and real-device evidence.

Spacing must tolerate user overrides without clipping: line height of at least
1.5, paragraph spacing of 2em, letter spacing of .12em and word spacing of .16em
together. These are override-tolerance checks, not mandatory authored defaults.
Do not reduce interactive targets while tightening reading gaps; the pointer
criterion has a 24px minimum with defined exceptions, and larger existing Atlas
targets should remain intact.

These are Atlas product choices, informed by
[Ant proximity](https://ant.design/docs/spec/proximity/),
[Carbon parent-owned spacing](https://www.carbondesignsystem.com/building-blocks/foundations/spacing/overview),
[NNG heading association](https://www.nngroup.com/articles/gestalt-proximity/),
[USWDS typography](https://designsystem.digital.gov/components/typography/) and
[GOV.UK responsive spacing](https://design-system.service.gov.uk/styles/spacing/).
Atlas deliberately uses a smaller interval for brief rules paragraphs than the
USWDS long-reading recommendation. Accessibility checks follow
[W3C text spacing](https://www.w3.org/WAI/WCAG22/Understanding/text-spacing.html) and
[pointer targets](https://www.w3.org/WAI/WCAG22/Understanding/target-size-minimum.html);
those sources do not establish an optimal density for Atlas stat blocks.

## Responsive design and acceptance

Preserve the user's task as available space changes. Width, height, orientation
and text size may change composition; selected references, criteria, unfinished
fields, Add candidates and pending mutations retain their identity. Use the shared
browse/reader, picker and preview owners and Ant breakpoints. Choose layout from
available space rather than device names or feature-local mobile implementations.

- Keep prose, headings, traits and controls readable through wrapping and reflow.
  Wide authored tables may scroll locally. Clipping is acceptable only with a
  working way to reach the complete content; hiding page overflow is not proof.
- Check short height as well as narrow width. Primary actions, validation,
  pagination and dismissal remain reachable through ordinary scrolling and
  activation. A visible heading or a nonzero pane height is insufficient.
- Use the same controls for touch and keyboard. Essential actions cannot require
  hover, dragging or precise pointer placement. Preserve visible focus, native
  links and adequate target size/spacing using the shared Ant controls; follow
  [WCAG target-size guidance](https://www.w3.org/WAI/WCAG22/Understanding/target-size-minimum.html).
- Keep scrolling in the intended container. Exact activity landing, nested Back,
  overlay dismissal and Results restore the appropriate position and focus.
  Repositioning, breakpoint changes and reduced motion must not restart landing,
  strand focus or lose a pending/draft state. After reflow, check the same content
  anchor rather than demanding an unchanged absolute pixel position.
- Preserve browser zoom. Review 200% text enlargement and reflow at 320 CSS pixels
  without losing content or function, allowing genuinely two-dimensional tables.
  See [resize text](https://www.w3.org/WAI/WCAG22/Understanding/resize-text.html)
  and [reflow](https://www.w3.org/WAI/WCAG22/Understanding/reflow.html).

The maintained `playwright.devices.config.ts` suite samples these contexts:

| Context                             | Appearance/input             | Coverage                                                                                                        |
| ----------------------------------- | ---------------------------- | --------------------------------------------------------------------------------------------------------------- |
| Desktop Chromium                    | Light, mouse/keyboard        | Core journeys, native tab order, 320px reflow, open-reader breakpoint transitions and unavailable query assets. |
| Phone Chromium, Pixel 7 descriptor  | Dark, touch                  | Filter drawer, reader/Results, list editing/Add and encounter reference/recovery.                               |
| Phone WebKit, iPhone 13 descriptor  | Light, touch, reduced motion | The same core journeys with compact height and native drawer lifecycle.                                         |
| Tablet WebKit, iPad Mini descriptor | Dark, touch                  | Core journeys plus fresh result selection and retained Add drafts after resizing an open picker to 844×390.     |

These are representative test contexts, not product breakpoints or certification
of physical devices. Device descriptors come from the pinned Playwright version.
Resize tests prove layout behavior; touch projects must actually tap controls.
Viewport reflow and CSS enlargement proxies do not prove actual browser text
zoom, software-keyboard avoidance, safe-area insets or mobile browser chrome.

For presentation changes, independently review the affected journeys in actual browser
screenshots and interactions across wide/intermediate/phone layouts, both themes
and the relevant input methods. Review hierarchy, density, readability, action
reachability and recovery, alongside automated geometry assertions. Report the
exact candidate, browsers, viewports and interactions exercised. Actual-device
checks, when available, cover typing with the software keyboard, rotation with
an open draft/overlay, browser chrome changes and enlargement; record device/OS/
browser and mark unavailable checks NOT RUN. Browser emulation, visual review,
hosted CI and human acceptance are distinct evidence.

## Validation

Use the package gate for frontend changes:

```bash
npm --prefix web/atlas-ui run verify
```

For refactors, run focused tests for touched surfaces first, then the full verify.

Run affected device-suite flows before PR creation; broaden coverage for shared
layout, navigation, overlay, form or responsive changes, including relevant touch
and focus behavior. CI owns the full applicable browser/device matrix by default.
Use the [validation guide](../../../docs/development/validation.md#local-browser-checks-and-the-ci-matrix)
for focused commands and circumstances that justify a full local matrix.
The suite starts the real Rust app over a small
checked-source fixture with isolated mutable state; it needs no source clone or
model download. Stored fixture vectors are structural data, not search-quality
evidence. Filter browsing is real; text-inference unavailability stays explicit.
Do not fake readiness/DTOs or introduce a production fallback to pass tests.
Selected network aborts may test recovery while retaining real durable writes.
The existing corpus-backed `test:e2e` suite remains separate. See the
[validation guide](../../../docs/development/validation.md) for browser
installation, CI execution, evidence and resource ownership.

Condition refinement checkpoints always compare tracked platform/project pixel
references in the normal device suite. Keep references frozen during refactors;
inspect actual/expected/diff evidence before changing them for an approved visual
change. Use the [focused Linux runner](../../../docs/development/validation.md#focused-linux-browser-diagnosis) to reproduce WebKit
failures against the same candidate without repeating full gates. Pixel checks
supplement the interaction, focus, anchor and transition assertions.

### Shared-control verification

For a shared control or theme change, identify callers by their implementation
owner as well as their visible role. A decrement button that removes a condition
at one and a separate row Remove action can have the same accessible name while
using different owners. Exercise each affected family, including native links,
semantic selections and disabled/pending variants, against the existing
[interaction roles](theme-design.md#selected-controls-and-interaction-contrast).

Inspect compact labels and values within the text space left after borders,
padding and trailing icons. Include signed and multi-digit values, digit-boundary
updates and the narrowest supported host. Check the resting surface and cursor
separately from hover/focus feedback, preserving text-entry and disabled cursors.

Use actual browser keyboard activation for changed controls. A synthetic key
event can omit native button activation. When a focused chip or editor disappears,
verify the surviving focus target after queued updates and the overlay's closing
lifecycle. Review open/close motion with normal motion as well as settled captures.

## Source-backed records and filters

Render generated app DTOs. Prepared content is sanitized HTML with field-local reference and interaction sidecars; use DOMPurify at the browser boundary and make supported markers keyboard accessible. Unknown commands and unavailable targets remain visible inert labels. Never execute Foundry commands, scripts, or rules. Selected owner and passage routes carry backend navigation, including its source fingerprint for snapshot-local addresses.

Use react-querybuilder with its maintained Ant integration for structured predicates.
Backend descriptors supply fields, human labels and groups, operators, units,
choices, discovery policy and the ordered common Kind, Level / rank, Rarity and
Traits fields. Common and advanced controls edit one shared builder tree and
project executable QueryPredicates from it.
Common categorical controls cycle each value through neutral, included and
excluded in a compact searchable Ant Popover or mobile Drawer, allowing both
included and excluded values in one field. Menu rows show a name and a small
plus/minus marker; their accessible name states the current value and next action.
Included states use the theme's sage filter roles and excluded states use its
error/oxblood filter roles; do not collapse polarity into the generic primary
interaction color.
Closed controls show only active choices with individually removable selections.
Keep the menu open and its native button nodes stable during edits; changing a
row's Ant variant between text and filled remounts its node, so use a consistent
variant with documented semantic token styles. Search/page changes keep bounded
server discovery, while selection-only requests retain the same suggestion rows.
Initial selections and values edited during the open session remain reachable in
stable edit order outside the current suggestion page, including after clearing
them to neutral. Reset that transient history when the menu closes.
Do not represent exclusion as checkbox indeterminate or a boolean aria-pressed.
They recognize simple conditions through positive conjunctions and exact numeric
range groups. Advanced displays the complete expression. Individual conditions
combine polarity with the operator, stored in the builder's rule metadata. Group
match controls combine combinator and exclusion while retaining group identities;
complex expressions
remain editable through the full builder. Structural true/false conditions have
explicit editor controls and lower to boolean constants, never synthetic backend
catalog fields. Preserve clause/scope identities and unrelated clauses. An
unconfigured condition or a cleared scalar or selection contributes no predicate.
The row stays editable, and search, compatibility and counts use the remaining
conditions. Invalid input remains a local draft with local guidance, retaining
committed results.
Successful edits retain the builder tree rather than reconstructing it from the
executable predicate. External changed criteria reset drafts; preview navigation
and local URL updates preserve them. Operator input shapes come from app-service
metadata; apply value transitions atomically before rendering a different input.
Editor metadata remains available for invalid criteria. Narrow new conditions
only when the draft is a valid positive conjunction and the backend applicability
hints match the current committed filter. Field replacements, OR and negated groups,
invalid drafts, and pending applicability use the complete catalog for their scope.
Keep displayed options/counts during refresh within the same artifact,
profile and membership scope, replacing them in place when responses arrive.
Do not retain counts after an actual unavailable/error response. The drawer is the
root expression surface; reserve group framing for nested expressions and put
Add condition/group after the group's entries.

Browser-local remembered Kind is only a default for a fresh bare search visit.
An incoming search URL is authoritative, and clearing Kind clears the preference.
Search and encounter selection share `ReferenceBrowser` and `useReferenceReading`.
A compact common-filter toolbar sits above results and the generous reader. Search
occupies its own row; common pickers and Advanced/Clear actions share a wrapping,
top-aligned row underneath, including when selected chips add height. Use
an icon beside the Advanced label. When additional applied conditions have no
chip representation, place one filled dot after Advanced with the shared soft
selection treatment. Keep the button the same width in both states and center
the visible icon, label and optional dot as a group. Clear is an icon with an accessible label and
tooltip, shown when criteria or unfinished drafts can be cleared; clearing returns
keyboard focus to the retained Advanced control. Use
native Ant Splitter on desktop; below the lg breakpoint show results or the reader,
with Results returning focus to the initiating row or match control. Keep the
Search workspace's profile notice with its results and controls when drilling
into a record. Recovery actions return with Results. Keyword
`SearchEntry` edits stay local until Enter or the Search button; filters commit
independently. Advanced filters always use the native Drawer, full catalog and
complete in-progress expression. Common controls edit recognized conditions in that
same query; never hide their conditions in a separate residual editor. Recognize
simple conditions through positive AND wrappers without rewriting unrelated
groups. Conditions whose branching cannot be represented by a quick control use
its `Kind: Advanced`-style opener at the same native Ant size as peer controls. Preserve unrelated unfinished rules
when a common control changes. Incomplete drafts stay local and do not execute
or enter URLs.

Search filter URLs use one versioned, self-contained compact tuple encoding of
the existing predicate, compressed with lz-string. Version 3 uses short node tags,
a bare key for root-record selections, and fixed optional slots for exact embedded
addresses and reading context. Trailing empty slots are omitted; direction, scope,
passages, source fingerprints and spell ranks retain their full meaning. Use a
URL-safe alphabet so compression output needs no additional percent escaping. Omit clause/scope editor identities and reconstruct
distinct deterministic identities on restore, preserving exact groups, literals
and collection scopes. Field/operator eligibility and query limits stay backend
owned. Keep query text, similarity seed and nondefault page size as ordinary
parameters; derive retrieval mode rather than serializing it. No CEL translation,
saved-token registry or separate simple-filter URL dialect is introduced.
Malformed or unsupported filter transport replaces the broken entry with empty,
idle Search. Clear all criteria, page, selected reading, Explore and local editor
drafts together; suppress remembered kind defaults for this recovery entry. Show
one dismissible inline Ant notice: “This link couldn’t be restored. Search has
been reset.” Carry it in transient navigation state. Do not execute a partial or
unfiltered search during recovery. Saved-list failures use the same destination
without altering saved data. Decoded predicates remain subject to backend
validation; field/record errors, stale source addresses and retrieval/network
failures never trigger this reset. Invalid reading links instead retain their
criteria and offer an explicit Open record or Return to results action.

Result ordering uses one shared Ant Sort popover beside count and paging,
including in search pickers and the Trait Similar tab. Browse defaults to Name
A–Z, text/Similar to Relevance, and saved lists to Saved order. Keep requested
order optional: a response's effective default must not turn into explicit URL
intent. Selecting the displayed default deliberately does record intent.
Explicit attribute orders survive criterion changes.
Order changes reset paging and belong in request identity and native navigation,
but not filter-count context. A sort choice alone leaves an empty search idle.
The backend orders the entire eligible matching set before pagination; never
sort loaded rows in the browser. Semantic totals retain their Top matches basis.
Keep the word Sort visible alongside the active order. The popover has Sort by /
Then by rules with field, direction, removal and accessible priority controls;
reveal additional rules through Add another sort. Each field appears at most once.
Relevance, Random and list-only Saved order replace the attribute sequence.
Random generates a u32 seed on selection. Keep Shuffle beside its seed input
inside the popover, preserving the toolbar anchor when switching modes. Seed
editing/copying also stays inside the popover. Put the Copy seed icon at the
field’s trailing edge and follow [clipboard feedback](#clipboard-feedback). Keep the field
and Shuffle on one row. Commit seed drafts on
Enter/blur. Repeated sort URL tokens preserve rule priority; Random's seed remains
stable through paging, reload and Back. Incoming malformed combinations are errors.
Response identity checks compare complete sort values structurally. Main Search
keeps the last displayed page visible during compatible paging, page-size and
sort changes. Dim those rows slightly when the delayed status names the
requested update. The pager describes the displayed page. Commit criteria
changes immediately in the results pane, including during debounce. Clear
incompatible ranked content and show verified exact matches as they arrive at
normal contrast. Keep current rows at normal contrast and preserve confirmed
empty states during a same-page refresh or match explanation request.
Search announces progress outside the busy results region and delays feedback
for fast requests. Bounded pickers and Trait consumers retain their own loading
presentation within the same seed, criteria, scope, profile and generation.
Keep pager controls wrapped within narrow panes, with Previous/page/Next together.
Saved-list attribute and Random orders are temporary, preserve drafts, and disable
drag reordering. Render supplied unit-price labels verbatim in existing row
metadata whenever any attribute rule orders by price.

Search and saved-list result summaries preview on ordinary activation by click,
tap, Enter or Space. Arrow/j/k move focus without changing selection. Keep native
hrefs, modified clicks and the reader's Open full page link. Results contain scan metadata and wrapping
traits; rarity is separate metadata. Never dump matched content into the row.
Main search results open the selected record reader. Its SearchMatchContext shows
query matches, similarity section/role contributions and paired seed/result excerpts,
and relationship evidence. Preserve coverage, truncated-evidence and averaged-vector
caveats. ReaderMatchNavigation owns checked same-record landing, focus and history;
cross-record seed/reference evidence opens the shared linked-record Drawer. Exact
passage/owner/source addresses come from the backend, with native modified links.
Keep this context scoped to the selected root and matching artifact generation;
returning from a subsection restores it. Bounded related-record previews may retain
the optional N matches Ant Popover for their established reference links. Escape
returns trigger focus; choosing a match closes it. Similarity explanations belong
in the selected reader, without a second result-row explanation control.

Typed parent-visible ability, strike and casting-entry matches land in that parent.
Other owners and precise fields/passages retain the exact addressed reader.
Briefly mark an actual within-parent landing, never the owned document's primary
heading. Search keeps its criteria, page and in-memory result/reader positions
when navigating out and Back. Keep page solely in the `page` query parameter,
omitting page one. Explicit pagination pushes history; Back and Forward restore
visited pages, and copied links/reload request that page. Criteria, order, seed,
profile and size changes reset page one. Continuous edits, rank adjustments and
automatic page correction replace history. Generation and bounded scroll stay
in memory; bookmarks do not freeze results. The search owner remains mounted and ignores non-search routes;
scroll state is independent of query caches and mutable encounter drafts. Fixed
viewport search composition and clipped non-scroll hosts keep native landing
scrolling inside the reader. Saved lists share this browsing interaction;
encounter runtime retains its combat-focused composition.

Saved-list Add records uses the same `SearchPickerModal` as encounters. Keep
search, preview and the explicit candidate open through additions; the list owner
commits membership and reports the API receipt, including Already present. Scope
pending writes and invalidation to the submitted list identity.

The encounter chooser shares browsing/reading without copying search state or
mutation rules. Following references changes the reader, not the Add candidate.
Provide Return to selection, preserve quantity/initiative through retrieval and
Add failures, and disable competing actions during Add. Only the encounter owner
commits the explicit candidate. Successful encounter additions keep the chooser
open with Done, retain the candidate for another addition and reset quantity and
initiative only after canonical refresh. Report the completed addition without
adding selection captions or empty-selection prompt rows. Reset the chooser after
close; a committed-write refresh failure retains the submitted draft until Retry
loads current state. Consume that recovery once rather than resetting later edits.

The web product uses hybrid text retrieval and filter-only browsing. Retrieval
options are not browser criteria or URL overrides; CLI modes remain independent.
Page size belongs with results. The advanced editor uses searchable grouped Ant
fields and readable operator labels; value controls stack at narrow editor widths.
Its narrow Ant Drawer preserves native keyboard behavior and focus return.
Within each rule, top-align operation, value and Remove controls independently
of helper text, validation and counts. Keep messages below their value control.
Load query-builder defaults in their CSS layer before Atlas styles; lazy feature
loading must not override the filter row layout.
At narrow group widths, keep operation and Remove together with a full-width
value beneath; use the group's available width so nested rules also fit.
Do not offer another collection scope inside an existing Exists condition.

Contextual option counts are optional annotations for the active categorical
picker's displayed page and retained selections, bounded by catalog limits.
The Kind picker counts collapsed groups and their children together when the
whole tree fits the limit. Larger trees use fixed batches, read as their rows
are needed. In the unsearched tree, wait for requested counts
before revealing unresolved rows so known-zero options never flash into view.
They count distinct eligible parent records for each replacement value, preserving
other conditions, same-child witnesses and edition preference. A multi-selection's
count is for one replacement literal, rather than the union with current selections.
Count requests retain profile/generation identity and cancellation and use the
committed filter. Text search, Similar mode and unfilled rows under OR or group
negation keep count-free choices. Unsupported target contexts and count errors
leave annotations absent without warnings or disabled choices. Missing counts
never become zero. Catalog loading does not request counts.
Long choice sets use paged contextual vocabulary when supported, with a Show
unavailable option for the full vocabulary. Unsupported contexts use count-free
vocabulary; transport and artifact-identity failures remain errors. Short choice
sets retain declared choices and dim known-zero positive options. Exclusion must
still allow zero-positive-match values. Selected values remain available across
paging and refresh. Small closed selectors use catalog labels locally; long
closed selectors use the same paging path as open vocabulary.
The adapter does not
parse CEL, infer fields from records, or decide contextual capability in React.
Reject unsafe integer input before creating numeric literals.

### Choosing an interaction surface

Use the shared `AtlasTooltip` for short action labels and optional facts. It
uses Ant Design's placement and overlay handling, and keeps the trigger mounted
while the tooltip opens and closes. Give the trigger its own accessible name.
The tooltip follows a visible trigger and dismisses when the trigger is fully
clipped, hidden, or activated. A touch tap on an ordinary action leaves no
caption. Preserve explicit tap-to-read help where the caption is the action.
Let the pointer reach the tooltip, and let Escape dismiss it without moving
focus. Keep open menus, editors, and dialogs ahead of their trigger's caption.
Verify nearby controls, keyboard dismissal, and touch activation.
Reorder grips use accessible names and the sortable list's keyboard and
screen-reader behavior without a tooltip.

Condition actions belong beside their condition's edit/remove controls. Keep
recovery rolls and results anchored to those controls, including when success
clears the condition. Do not introduce general action groups or disclosures
between a participant's identity and HP. Pending damage decisions belong beside
HP controls; shared overnight recovery belongs with participant actions.

Apply the [product control principles](../../../docs/product-guidelines.md#product-ui-controls) first. Start with a direct
action or inline control; use an anchored popover when a small action needs context.
A modal requires a substantial editing or focused-decision need.
Choose the surface by the user's task, then adapt it to available space. Reuse
the shared owner for that interaction rather than choosing independently in each
feature.

| Surface                 | Default use                                               | Examples                                               |
| ----------------------- | --------------------------------------------------------- | ------------------------------------------------------ |
| Tooltip                 | Short, noninteractive explanation                         | Icon labels                                            |
| Popover                 | Small anchored interaction or fact explanation            | Roll results; calculation explanations; match evidence |
| Drawer                  | Contextual document reading or substantial secondary task | Linked references; Original record; Advanced filters   |
| Modal                   | Bounded decision or edit requiring focused attention      | HP settings; condition editing                         |
| Existing reader or page | Sustained reading and browsing                            | Search result reader; full record                      |

Essential content must be available through click/tap and keyboard activation,
not only hover. Escape dismisses the innermost surface, and closing restores
focus to its opener. Preserve the underlying selection, scroll position and
unfinished edits. Use native Ant positioning and lifecycle; keep one shared
record renderer across hosts with navigation appropriate to the context.

Idle read-only dialogs and confirmations close with Escape, the close/Cancel
control, or the backdrop. Backdrop dismissal cancels a destructive confirmation;
it never submits it. During a submitted write, disable dismissal, competing edits
and repeat submission until the write and its required canonical refresh finish.
Make the blocked state visible on Cancel/close as well as the submit button.
Restore dismissal after a failure, retain the relevant draft/choice, and put the
error beside the operation with its retry action. For example, Add to List retains
the chosen list on failure; a destructive confirmation retains its original
consequence alongside the local error instead of also showing a page banner.

For ordinary cancellation, close the form directly. For forms that would lose
substantive input, pass a draft check to `AtlasModal`. Cancel, Close, Escape and
the backdrop run the same check. A draft switches the current footer to Keep
editing and Discard. Keep editing receives focus, and dismissing the prompt
returns to the form. Add to List uses this pattern for a typed note or new list
name. New list and New encounter confirm before discarding a name or list tags.
After Discard, the next opening starts blank. An unconfirmed list creation
still requires the directory check before another attempt. A nested Select or source dialog owns
the first Escape; the containing surface stays open. Closing an anchored popup
returns lost focus to its trigger without overriding focus deliberately moved to
another control. Pass the outgoing popup root to
`restoreOverlayFocus(trigger, popupContent)` for that close-time behavior; dice
surfaces retain `useDicePopoverFocus` for entering and leaving their result task.
Test focus and scroll after animations, including touch activation.

Unavailable choices are not an empty catalog. Add to List shows a local Retry
when lists cannot load and keeps supplied choices on a failed refresh with a
retained-content notice. Only a successful empty catalog shows No saved lists yet
and a link to Lists. Optional tag-suggestion failure does not block New List.
Bound selector tracks (`minmax(0, 1fr)`) so a long chosen name cannot stretch its
modal; the Select menu must still make the complete option reachable. List
forms use `transitionName=""` to avoid measuring a child popup during a scale
animation. Check opening a Select immediately as well as after the dialog settles;
a correctly sized field does not prove its menu fits.

Reference previews follow the policy below, including local Back, one Drawer host and delayed loading feedback. Do not change hosts after loading based on
record length. Extended reading remains available through normal page navigation;
a pinned reader would be a separate product feature.

### Modal layout and placement

`AtlasModal` owns modal geometry, viewport gutters and scrolling. Use its default
form layout for edits and settings. Keep the top anchor stable as tabs, fields,
previews, validation and failure feedback change height. The shared frame computes
its height limit from that same anchor and a 16px bottom gutter. When the
preferred work-area anchor leaves too little editing space, move it toward the
viewport gutter at open or resize. Title and action areas stay outside the
scrolling body when they fit. At extreme heights the frame allows scrolling to
the close control, body and actions. A condition editor can add duration/details
without moving its title or placing Apply below the viewport.

Use `layout="browse"` for sustained record browsing and comparison. It gives the
workspace a stable bounded height. Filters, navigation and actions stay outside
results/reader scroll regions. Long picker fields and summaries have a bounded
secondary scroller so they cannot push Cancel/Add offscreen. Do not restore an
unshrinkable reader minimum to make the content look taller on short screens.
Use the modal frame's actual height for compact picker controls. In the encounter
creature picker, the Options control gives access to quantity, adjustment and
difficulty while leaving the search and results room to work.

Use `layout="document"` for focused document editing that fills the visible app
window within its gutters. Keep the way back outside the scrolling editor.

Compact destructive decisions use the shared confirmation layout: center on first
open, then retain that anchor as retry/error content grows. Cancel receives initial
focus and pending writes retain the existing dismissal and duplicate-submit guards.
Small local removals continue to use anchored Popconfirm.

Encounter dialogs supply their visible work-area element through `EncounterModal`;
the shared frame still owns positioning and scroll policy. A short participant pane
must not shorten the editor. An unusable/offscreen work area falls back to the
visible viewport. Window/visual-viewport resize or pan can reclamp geometry,
including when a software keyboard reduces available space; content growth alone
must not recenter a dialog. Capture work-area bounds when opening; updates behind
the backdrop must not move that anchor when the underlying page shrinks or scrolls.
Shared recovery feedback is included in the same height
budget. Keep the backdrop hit surface full viewport, regardless of work-area bounds.

Desktop tab switching suspends the modal and drawer presentation in inactive
tabs. The logical open session and its draft survive. Only the topmost active
overlay receives Escape. Open and close callbacks belong to the logical session,
including a write that completes while its tab is inactive.

The frame omits scale transitions so initial positioning and child popup measurement
use final layout dimensions. Retain native focus/border feedback. Check desktop,
narrow and short views before focusing footer actions: the actions must already be
visible, not become reachable only because focus scrolls the entire dialog. Also
check expanded fields, failed writes, nested Select/Escape, focus return and viewport
reclamping. Physical keyboard/phone software-keyboard evidence remains distinct from
emulated viewport checks.

Attack modifiers roll directly in an anchored result popover. Show backend-derived
condition hints concisely and distinguish applied from conditional effects. Optional
Attack context switches once to a stable expanded view with internal scrolling; target
selection does not resize the surface again. It retains the original dice through target/context edits and checks;
only an explicit new-roll action rolls again. Do not make target adjudication a
prerequisite for an ordinary at-table roll.

### In-place reference reading

There is one record page and one contextual reference Drawer. There is no separate
Reader mode, companion layout or reader route. Search List results, saved-list members
and Add candidates keep their primary selected-record detail pane. Following a
reference preserves that selection and leaves saved state intact. In Search
Table, give the results the full width at every viewport size. Open result links
in the same contextual Drawer and keep the Table host in place while it loads
eligible pages. If List already has a record open, open its exact record address
in the Drawer and retain the reading bookmark for the return to List.

Use `RecordReferenceDrawer` for linked records, contextual definitions and Original
record links on every viewport outside a compact choice picker. Trait badges and trait Similar seeds with readable
definitions open a contextual definition on primary activation while retaining native typed
trait-page destinations; never coerce definition identities to record keys.
Shared preview sessions retain mixed record, trait and vocabulary Back history.
`ReferenceHelpHost` owns contextual links outside an existing reader; a mounted
Drawer supplies its own session through `ReferenceHelpProvider` so nested
references reuse it. Selected-record and contextual encounter readers keep their
source-scoped owner, actions and return affordances. Route both ordinary record
links and definition help through that reader's handlers; the app-wide fallback
must not take over a nested read or discard explicit host actions. It overlays the host
without reserving an empty column or compressing the underlying layout. It is
full width on narrow screens and has a generous bounded reading width otherwise.
Nested references replace the document in the same Drawer and keep a bounded
local history. Never stack document Drawers or choose a host after seeing content
length. Small fact explanations and short local choices may still use Popover.

Drawer Back restores the prior exact address, selected rank, landing and reading
position. Following a link within the Drawer creates a step in the current tab's
history. The first Back returns to the original reference. Close and Escape finish
the session, retire its nested steps and restore the original opener without
scrolling the host. Native full-page links, modified clicks and middle clicks preserve
browser behavior and exact destinations. Opening a reference does not alter an
Add candidate, saved-list membership, selected participant or unfinished draft.

A reference opened from the progression graph adds its first tab history step as
soon as the reader accepts the link. Back can cancel a pending open and Forward
can restore it. A live same-address drawer keeps the graph on its originating
visit. Primary full-page links return to that exact graph entry before opening
the typed destination, so Back returns to the graph with the drawer closed.

Standalone Progression uses the contextual Drawer for both directory and
subject rules links. An ordinary activation keeps the current finder or
subject in place. Native links still open the exact journal page.

In standalone Progression, a successful switch to List or Graph sets the
default for the next selection from Results. The switch works after browser
Back as well as after the Results breadcrumb. A full reload starts with List.
Existing subject visits and explicit links carry their own presentation. Keep
the switch and subject controls above the scrolling body, and center short
Lists within the wider workspace while the Graph uses its available width.

Progression keeps a bounded bookmark for each recent tab visit. A return keeps
the visit's mode, graph and inspector state while compatible branch reads reload.
After Router restores the page scroll, the progression view restores the saved
reader and inspector positions as their content becomes available. It restores
focus when the saved control is present. Key bookmarks by router, history entry
and reference generation so a separate visit to the same URL gets its own bookmark.

Opening a connection keeps the inspected entry mounted and preserves its first
visible row and scroll offset. Closing returns to the opening row action or
keyboard connector. Connection details have their own bookmark so full-page
reference navigation can return to the same condition or source link. A jump
on a narrow screen also records the outer scroll position for Close.
Show and Follow share one leading row action. Show draws the relationship in the
current visit. Follow frames the related card and starts a new graph visit at the
same record address. Back and Forward restore each visit's branches, camera and
inspector position. The record name still opens its reader. The information icon
opens connection details for offer levels, grants and route sources.

A compact vocabulary field owns one border, hover state and opener focus ring.
Keep its native opener and the inline Ant chip removal or clear actions as
siblings. The label, unused field area and chevron open choices. Give each remove
action an accessible name and independent focus treatment. Preserve the
field’s control height for one line and let chips wrap inside the same border.

In a compact choice picker, Read opens the verified option reference inside the
same surface. Reuse the shared reference session and detail renderers. Keep
selection in the choices view. Back and Escape unwind nested reading first, then
restore the choice list, including its search, page, scroll, selections and
initiating Read action. Keep full-page and modified links native to their exact
destinations. Short Select options remain selection controls.

Keep action tooltips within the Drawer's stationary viewport root. The shared
Drawer supplies Ant's `getPopupContainer` to all its popup descendants, including
feature-provided actions, through a scoped `ConfigProvider`. A body-level tooltip can
follow a closing button offscreen and widen the mobile viewport, rewrapping the
background document. Do not anchor it inside the scrolling header. Check actual
touch dismissal as well as keyboard dismissal; the owner must keep its width,
scroll and focus throughout the transition. Interactive descendants must receive
pointer events: a rank menu that looks correct but cannot be clicked/tapped fails
the shared overlay contract.

Preserve the complete backend address: record key, embedded path, field/passage,
fingerprint, selected spell rank and separate landing. Rank changes update the
current document through their own callback. The page/reading host passes its
landing explicitly; reusable detail content must not reparse the current URL on
local renders and restart landing when a linked Drawer opens or closes.
Opening the full page retains the exact document currently being read, including
its owner and selected rank. Reference navigation follows verified structured
provenance to the general entry; an encounter participant's reference opens its
indexed baseline. Keep these destinations distinguishable without asking users
to understand embedded storage or an "original record" concept. Neither action
replaces a customized copy or guesses a destination by name. Unavailable
references remain explicit inert labels, without invented links.

Record destinations use the same RecordDetailPane and family renderer as full
pages, including authored placeholders and controls in glossary records.
Standalone definitions reuse prepared content and the shared identity/page
primitives. Keep ordinary publication attribution; do not fill reading content with
extraction paths, revisions, declarations or technical provenance. Entries without
a useful definition stay plain facts and filter choices, without an empty definition
page or explanatory banner.

Glossary Drawers follow the trait reading surface: definition content without
Explore or related-filter controls. Put supported related-record sections after the
body on the standalone page, using the trait count/preview/Search convention. Keep
property-specific predicates separate from shared backing records and consume the
supplied relation labels. Numeric configuration belongs in Advanced Filters. Do not
infer a predicate from a visible name or destination.
Its header shows the document title once and its consistent action group remains
reachable while the body scrolls. Use the shared identity composition: title and
glyph, trailing classification, document actions, traits, then source attribution.
Keep Explore, Add, and Open full page together when available. Use the same
outlined icon controls with accessible names and hover/focus tooltips. A verified
general entry uses a direct link. Keep encounter casting controls in their own
area beside the drawer navigation.
Classification is a scan anchor within the title row, not a detached pane control;
the classification and document icon actions share one aligned row. For spells,
the classification chip also opens the rank menu: Spell 2 with a dropdown arrow,
Explore and Add to list share the same control height. Keep traits directly below
the natural title row; do not add a separate rank-action row or reserve its height.
The tools wrap beneath the title when necessary on narrow panes. Action glyphs stay beside the title;
other visible activation facts belong in the document body. Keep
rank selection and exact owner/reference links in this shared identity, without
duplicating them in the body. Phone action groups wrap by row; substantial header
details can scroll within a bounded header so the document body remains
reachable. Transient references omit Explore;
full pages retain relationship discovery. The Drawer body owns one content
inset; the embedded detail/family presentation does not add another.

Start the first reference read on activation. Open the Drawer with its title and
body when ready, or with visible loading feedback if the request is still
pending after 500 ms. A terminal failure opens the Drawer with its recovery
action. During a nested link read, keep the current document and its exact
destination visible. Delay non-shifting feedback by 500 ms. Commit the incoming
title, body and local history together, with Back available after a terminal
failure. Keep editing controls in place and disable them while that link loads.
The compact choice reader uses its existing immediate opening behavior.

Preserve valid same-identity content through fetching and local failure. Retained content must be distinguished from a successful refresh.
Invalidated generations and different sources/owners cannot lend stale content.
Encounter previews keep their separate participant/presentation-bound cache and
Rust-composed facts; they never seed immutable reference caches. Gameplay controls
remain disabled when current context is unavailable.

Keep the Drawer mounted through afterOpenChange(false), then clear the session
and restore focus. Initial focus goes to its document heading, not the first
action button. Updating the displayed record must not move focus from a connected
control. Native source-information dialogs retain innermost Escape and
return focus to their marker before another Escape closes the reference. When
navigation removes the focused link, focus a surviving reading target without
stealing focus from a connected control or nested dialog. Use the real Drawer body
for history restoration and embedded landing; resize/reflow and reduced motion
must not restart landing or discard drafts. Preserve the same content anchor
rather than demanding an identical pixel offset after text reflow.

Prepared HTML links retain the shared semantic link color in both themes,
including visited links. Source effect references retain their supplied meaning;
activity detail links still follow the service has_reference_details decision.
No reader-mode URL adapter or alternate rendering path is retained.

### Record presentation

Search and saved-list cards show source and context as text, followed by a
wrapping row ordered rarity, edition, then traits. Their chips are static
because the card is the navigation target. In the reader, drawer and encounter
inspector, place the same row below the title and classification and above
source attribution. Use definition links where supplied. Put local traits
beside their own heading or immediately below it, and keep check traits in
check details. Preserve the compact layouts of other record summaries.

Show Rust-projected publication edition beside the record identity and in result
metadata. Explicit pre-remaster content is labelled Legacy; unavailable source
metadata receives no inferred era. An edition label does not claim that content
is unusable or has a replacement. Verified counterpart links belong above the
rules text in readers and reference drawers, rather than only under Explore →
Versions. Open them in the shared reference drawer while retaining native links.
Embedded documents use their own publication metadata and do not inherit their
parent's counterpart mappings. Missing indexed mappings do not establish that no
remaster counterpart exists.

Before redesigning a record family, audit its generated Foundry DTO fields through
the borrowed source views, app-service presentation and rendered UI. The current
presentation DTO is not a completeness specification. Check nested facts,
qualifiers and root/embedded variants against populated records; a declared DTO
member does not guarantee a supplied value after admission.

Give relevant field groups an explicit disposition: already presented (including
authored prose or tables), useful but omitted, intentionally excluded from the
current reading task, or requiring new modeling/source support. For example,
Longsword's supplied damage dice/type belong in its reference presentation; source
migration metadata and a character's equipped state do not automatically belong
on its reference page. Preserve missing/null/invalid separately from known zero,
false and empty values. Follow the shared [source absence policy](../../../docs/architecture/overview.md#source-absence-in-record-presentation)
for when a baseline field can be omitted and when a clear or unavailable value
needs to remain visible.

Add needed typed presentation fields under their Rust owner when existing source
facts are in scope. Identify substantial modeling or derived-rule work separately;
do not infer mechanics from prose or render raw rule-element payloads to claim
coverage. Preserve authored structures that already communicate the facts unless
an agreed redesign improves the reading task while retaining their meaning. Steel
Shield's source table remains a table, rather than duplicating it with a custom
stat layout. Treat unavailable or conflicting facts explicitly.

Validate coverage across affected full pages, results/readers, Drawers and lists,
and encounters where applicable. A layout-only preview does not establish field
coverage, and a field census does not establish rendering correctness. Record
findings and decisions in the task's existing audit/plan, with concrete source
examples and any remaining gaps.

Use “Original” in product labels for source values before encounter adjustments.
Keep technical terms such as “authored” in implementation and architecture
discussion rather than user-facing copy.

Use the semantic family union rather than a generic section/value/profile layout
interpreter. Availability belongs to the backend facts; known zero, false and
empty differ from unavailable parents. Omit cosmetic empty or not-applicable
sections while retaining meaningful unknown facts. Authored spell forms are
changes to the base, including explicit clears, not calculated effective forms.
Complete owner/field/passage/fingerprint identity drives shared detail queries
and all reader/preview transitions.

Baseline spell requirements, cost and casting-entry facts arrive as absent when
their known typed system contains missing/null or empty/whitespace-only prose.
The source remains unchanged. Render supplied nonempty values and unavailable
facts; spell patches independently preserve explicit clears and empty changes.

Baseline spell area and defense arrive absent only for explicit no-area/no-defense
under a known system; supplied unavailable facts remain visible. Do not show the
raw baseline spell casting-entry identifier as a web fact; checked casting context
supplies parent membership, while JSON and CLI retain the source fact. In the existing family readers,
omit missing price-per and IWR exception/double qualifiers and baseline missing/null
damage categories. Preserve required magnitudes, null/invalid IWR qualifiers and
patch clears. Baseline damage lists show formulas, types and meaningful qualifiers
directly: use “1d6 spirit” instead of “Damage component 1: 1d6 spirit (damage)”.
Do not discard healing, persistent damage, material distinctions or patch clears
with that cleanup. Keep original component IDs for correlation and React keys;
a simpler caption does not authorize merging components or changing calculations.
Omit headings for known-empty optional content and heightening damage-increment text;
unavailable content/formulas and explicit patch clears remain visible. Spell
forms use their authored names or an ordered “Spell form” caption, retaining
invalid/null name facts separately. Baseline heightening/forms arrive
not-applicable only for a missing optional structure under a known typed system;
unknown system parents retain explicit availability. Do not suppress their
missing state in the browser or apply this exception to patches.

Authored action costs use the shared `ActionCost` renderer over typed Rust facts.
Fixed one/two/three-action, reaction and free-action glyphs are decorative;
their readable label remains accessible. Variable and timed costs keep their
supplied text, and unavailable required costs remain explicit. Omit the explicit
Rust-projected `passive` marker from individual ability displays in readers and
encounters. Keep the existing Passive abilities section heading. Preserve the
projected spell casting label when it is `passive`. Spell patches preserve
clear/empty meanings. Physical usage is separate from action cost. Prepared
inline glyph attributes use the same font styling with an empty CSS content
alternative, so font characters do not add spoken text or enter the
canonical/terminal words. Use the projected glyph and fact state for action
costs. Do not derive action types from authored text or markup.

Use the shared fact reading policy for optional baseline whitespace-only text
and empty lists; omit their row and resulting empty heading. Mark required text
explicitly so empty damage formulas/types and table formula/range/type remain
visible. Preserve meaningful unavailable facts, numeric zero and typed false.
Authored changes omit missing members and show explicit null clears and empty
values, including nested damage qualifiers. Keep existing narrow source defaults
separate from this baseline/change policy; never guess emptiness from prose/HTML.
Physical prices format the supplied currency number facts without inferring free
from empty prices; table results use their one fact-owned link collection.

`DocumentIdentityHeader` supplies shared identity structure for records and traits.
Simple records keep classification and an optional classification-changing action
in a trailing vertical stack, with traits on their own row. Keep the name and
selected activity glyph together and wrap the classification stack to the leading
edge of the next row at narrow pane widths. Record classification labels come from the
service; the trait document uses the title-cased Trait classification.
`DocumentPagePane` provides their common page layout without a generic Reference bar. Record-only actions
such as Add to list stay in the record composition. Full pages use
native browser history for Back; they expose Retry or Reload only with a local
error or changed collection. Recovery rereads the current local reference data. Show the title glyph once and ability modifiers before skills.
Do not infer game semantics from prose or show ordinary technical keys.
Compact result classification uses the supplied kind and level/rank labels;
removing the Level/Rank display prefix does not create a typed fact. Product record
paths use literal colons through the shared serializer; keep API encoding and
complete selection identity intact.

Rituals use the service-provided Ritual display label in summaries and detailed
identity, including selected ranks. Their canonical spell kind, record key and
filter membership stay unchanged. Group casting time/cost and ritual checks
before the authored prose, without nested cards or extra disclosures. Preserve
compound check qualifications and caster counts: Atone's supplied zero remains
0; Borrow Time's null count reads Not specified; an authored empty secondary-check
string reads None listed. Do not infer that no secondary checks are required from
a zero caster count, or replace an unspecified count with zero.

For authored HTML tables, PreparedContent preserves native rows, captions,
headers, source links and controls. Its wrapper owns local horizontal overflow;
cells own their inset: space-control vertically and space-group horizontally,
with space-control on both axes in compact panes. Use semantic row separators.
Only overflowing wrappers add a keyboard stop and labelled region. Do not pan the
whole prose block with the table, force every table into permanent overflow, or
rebuild authored rules as a calculated application table. An unchanged-content
refresh must retain the table nodes, horizontal position and focused source link.

`RecordDetailPane` owns shared detail loading, unavailable-record, refresh-error,
retry and back states. Keep query errors with their affected pane and feature
mutation errors with their action; do not add detail errors to the global banner.
Same-document view updates retain the last successful content through loading and
failure, preserving layout, scroll and focus. The shared `useRetainedRecord` owner
retains display data only, without seeding another query's cache. Rank changes do
not create reading-history entries. Show loading feedback after 500 ms without
inserting a row that shifts the content; errors explicitly label retained content
and offer Retry. Never borrow previous detail across a root, owner, field, passage,
fingerprint, artifact refresh epoch or encounter-context change. An explicit
generation mismatch invalidates retained content. `RelatedRecords` is the shared
secondary disclosure inside that pane.

`recordDetailQueryOptions` owns raw document keys and generation validation for
ordinary previews, readers and candidate preparation. Keys retain every requested
record/embedded owner, field, passage, fingerprint and rank plus any expected
generation. Reader landing, local history and recovery epoch are consumer state,
not raw fetch inputs. A reader first observes its requested parent and, when the
parent does not display the selected activity, observes the exact fallback through
the same raw options. Composed `{detail, parent}` values stay outside the cache.
Participant-context responses keep separate complete context keys and never seed
these raw document queries.

Record pickers prepare a new candidate through those shared raw document queries,
then commit its selection and displayed document together. Keep Goblin selected
and readable while Ogre loads; disable Add until the swap completes. Do not select
Ogre while showing Goblin's facts or borrow Goblin into Ogre's cache. Fast swaps
have no blank loading frame; slow requests show Loading plus the requested name
inside the existing header without changing its height. A local failure offers
Retry and Cancel, which restores access to the current candidate. Preserve form
drafts and deliberately focused inputs through completion. Abandoned, closed or
retired requests cannot commit later; validate the expected collection generation
before caching a prepared document. Ordinary direct navigation still uses its
own initial loading state rather than retaining an unrelated page.

Spell headers show the supplied classification/rank in an Ant Button styled as
the classification chip, with a visible dropdown arrow and an anchored Ant menu.
The accessible name includes the displayed classification and Change rank.
Noneditable classifications remain static. The menu identifies the base rank;
do not repeat a Base rank caption beside the trigger. For an owned spell it exposes
return to its opening casting rank. Preserve the trigger while fetching, return
focus after selection or Escape without scrolling, and close the menu before a
containing Drawer on Escape. Traits occupy a separate aligned row.

Rank selection can update some facts while others retain base values. Preserve
the backend's explicit unavailable note and original-rank identity when a preview
fails; do not add a generic warning to every higher-rank selection. Fly 7 is a concrete partial
case: its duration change is in prose rather than the structured duration fact.
Keep all authored heightening prose inline, including dependencies and choices.
Sound Body inherits earlier benefits, Animal Form replaces statistics, and
Enlarge permits alternative versions; ordinal headings cannot establish their
effective combination. Never parse prose or infer those mechanics in the browser.

Show the selected rank’s supported values with the casting facts. Allfood’s
current Target reflects the selected rank. Fireball shows 6d6 damage at rank 3
and 10d6 at rank 5, while its authored prose gives the per-rank increase.
Provide the base value through existing per-value explanations when the
backend reports a change. Casting forms can show their own sparse changes
when a preview is unavailable.

Spell descriptions stay authored when the selected rank changes. Inline-expression
evaluation is a separate workstream; do not substitute formulas or infer prose
heightening during presentation changes.

Optional reference accordions use a clear title and a visible boundary around
their related content. Use Ant Collapse’s bordered composition so the header
and body read as one section. Avoid a bare chevron or heading that expands unbounded text
into the surrounding document. Do not wrap the Collapse in another Card: the
reading host owns its page/pane inset, Collapse owns header/body insets, and child
content adds only its own internal row spacing. A single bounded section may hold
several related facts; do not create nested accordions or parallel disclosures
for pieces of the same task. Essential rules and frequently used controls stay
inline, and the expanded content must remain keyboard-accessible and scrollable.

Initial filter discovery uses quiet placeholders in the common-filter control
slots. Do not insert a separate loading block above the search row: search input,
model/ranking choices, Links and Advanced filters stay mounted. Placeholder shapes
describe layout only, not available filter definitions or choices. The server's
catalog remains authoritative. During an ordinary refresh, retain the existing
identity-checked catalog through useFilterDiscovery; never retain invalidated
generation or different-catalog definitions to stabilize a layout. Verify a delayed
real response at desktop and phone widths, with an unfinished focused search draft;
the search row, toolbar height and results origin should remain stable.

Reference composition prioritizes the current reading task and groups related
facts/mechanics without separating essential qualifiers. Spell casting facts and
current damage precede prose as described above. Creature references put complete
permitted descriptive prose early; encounters retain it after equipment. Both use
the same mechanical sequence: defenses; Perception/senses; ability modifiers;
skills/Lore with qualifications; movement; languages/communication; strikes;
active/free special abilities then offensive passives; spellcasting; reactions;
supporting passives; unclassified abilities; equipment. For example, Rat Swarm's
statistics stay above Swarming Bites, and Swarming Bites precedes Putrid Plague.
The opening creature notes field reads directly as prose in browsing; omit its
redundant generic Notes heading. Preserve authored subheadings, separate later
notes headings and unavailable/bounded-field labels. This does not remove the
Description outline destination or move encounter lore before mechanics.
Do not move the statistics block below actions to make those actions easier to find.
On wide encounter panes, turn context/conditions occupy an adjacent lane; in a
single column they follow HP/defenses and precede statistics and combat choices.
Conditions
must not stretch nearby HP/stat rows during value edits. Participant edits and
maximum-HP configuration remain secondary tasks.

Hazards keep description early in both contexts because it can contain operating
rules. Follow detection → defenses → disable → initial activation → routine →
strikes/additional active abilities → other abilities → reset → equipment. Only
applicable sections appear; unavailable facts retain their honest state. Shared
app-service metadata groups authored hazard reactions/free actions as activation
before bounded pagination. Do not sort prose or only currently loaded pages to
recover this order. Hazard detection, disable instructions, defenses,
triggers/effects, routine and reset are essential material and stay inline when supplied. Hidden Pit's
Pitfall reaction must not require opening an Abilities accordion. Secondary
provenance may be disclosed; that does not make all owned records or a long spell
catalog essential inline content. Keep bounded continuation for substantial
content instead of clipping it or requiring an unrelated disclosure.
Do not show the generic creature Turn budget for any hazard. Simple hazards keep
their supplied reaction/free action, trigger, effect and reset; complex hazards
keep their complete Routine, including its authored action allotment. The
structured simple/complex flag does not supply a numeric allotment; do not assume
three actions or extract counts from prose in React. For example, Spinning Blade
Pillar's (3 actions) stays in Routine rather than becoming a generic forecast.
Conditions and live HP remain available independently of that budget.

Manual Turn controls share the existing runtime lane with Conditions beside HP
and defenses; in one column they follow defenses and precede statistics. Use the
backend's recorded allowance and remaining resources; a live condition forecast
belongs in Next turn and must not replace them. Keep deterministic regain results
there for the actual turn (Stunned 2 cleared), without an acknowledgment or
ordinary-turn notification. Condition-specific recovery remains beside its condition.
After Stunned is consumed, retain its rules link in the existing action-loss
summary for that turn. Keep cleared effects out of the active Conditions list;
do not preserve an editable inactive row just to make its rules reachable. The
server supplies the rule identity separately from the outcome text.
Do not move the condition lane, HP controls or reading position when a count changes.

Show source-supplied switches and finite choices in Ability states below Conditions
when present, using the same controls and canonical state as the ability text.
Keep the state available whether its resulting condition is active or absent:
Raised Cavalry's Mounted switch stays available after mounting removes Slowed.
Do not attach that switch to the disappearing Slowed row, treat Mounted as a
condition, or make source-granted condition values editable. Keep states inline
beside the ability's activation information as well. Usage counters belong after
their complete ability text; do not repeat them in Ability states. Link the
ability name to its exact source selection for reading the governing rule.

Use explicit, compact action spending and correction controls; attacks and spell-use
buttons never spend actions implicitly. In Turn, available action/reaction chips spend
on activation and spent chips restore; retain the clicked chip's position and focus.
Keep a restricted extra action in that row across a small gap, with its permitted
uses visible below; it must still spend/restore the extra resource. It does not
need a second label menu. Keep Actions as plain text for an unmodified three-action
allowance. When the recorded allowance or forecast differs, or supplied modifiers,
restrictions or uncertainty need explaining, the label opens the backend's Next
turn calculation. Modifiers that cancel to three still need that explanation.
Keep the label aligned with adjacent text. The popover shows the Next turn
calculation; this turn's chips already show its allowance. Do not repeat that count
or add a remaining-actions input inside the explanation.
Reaction stock and permission are independent: a spent reaction remains spent under
Stunned, and an unspent blocked reaction does not appear usable.
Off-turn reactions remain editable. Missing past allocation is unknown, not a successful
3-action/1-reaction regain. Hazards keep their complete authored routines instead.
Keep pending controls mounted and preserve focus through canonical refresh; failure
stays beside Turn and a committed write with failed refresh must not invite spending
again. Verify spend/restore, off-turn reaction, Stunned clear, mid-turn Quickened,
keyboard correction and phone layout with actual transitions.

A workspace has one owner for pane widths at each topology. Within the desktop
encounter topology, shrinking the viewport must not widen its participant pane
and make the runtime lane return to the side. Keep the splitter's roster width
through desktop breakpoints; collapse its own controls inside that width. Do not
apply the search workspace's fixed-width roster override to encounters. For
example, changing the roster from 360px to 290px at 1180px makes the conditions lane
stack, reappear and stack again. Phone roster/participant navigation is a deliberate
topology change. Verify a continuous width sweep as well as fixed viewport samples,
with manually resized and collapsed rosters; a screenshot at each endpoint cannot
establish that intermediate layouts behave predictably.

For inline record inclusions, prioritize reading over occasional source navigation.
Reuse a meaningful existing rule heading or authored prose reference as the link;
keep description-only inclusions in the document flow. For example, Censer
Implement's introductory Censer text needs no invented heading or standalone
“Source record” row; its underlying record remains available in Explore.
Paragon Benefit and Spiritual Scar can link from their existing named rule titles,
while an in-sentence reference stays in its sentence. Do not add a floating icon,
toolbar or repeated card solely to expose an inclusion's provenance. Explicitly
authored inclusion headers remain meaningful content; unavailable or bounded
content still needs local status and a useful recovery/destination link. This rule
does not suppress essential actions or change existing owned-ability permalinks.
Verify the body-only, named-heading, prose-link and unavailable cases when changing
shared inclusion presentation.

Recipient grants use the bottom **Grants** section and the shared reference rows,
with exact native destinations and the usual Drawer behavior. App-service omits
entries already linked in prose, included content or feature lists; the renderer
shows every remaining entry without a search shortcut, five-row cap or nested
card. For example, Sisterhood Orphan needs a link to Inflict Punishment, whereas
Adaptive Anadi already links Adopted Ancestry in its prose. Keep restrictions in
the authored rules. Actor roots and actor-owned abilities describe internal
composition and do not get this recipient section; retain their Explore links.
Do not infer or apply encounter effects from the presence of a grant link.

A selected ability's metadata and prepared prose form one document. The metadata
renderer contributes no separate boundary before its own prose; when the identity
already supplies every metadata fact, it contributes no empty padded row or rule.
Putrid Plague starts with its first source paragraph in a Drawer. Its authored rule
between the saving throw and disease stages remains intact. Preserve real frequency,
duration and other metadata rather than suppressing the whole renderer.

Encounter root actor text uses the actor-content selection in the shared bounded
reading workflow. Add only its prepared fields and exact relationships to the
live presentation; never replace effective encounter facts with reference values.
Cache by full source address and artifact generation, retain same-source text on
transient failures, and discard it on retirement or generation mismatch. Keep
loading feedback out of flow and failure/Retry local; HP, rolls and conditions
remain mounted and usable. A missing read is not an empty description or routine.

Immediate Ability-class activities use the shared bounded embedded-reading
workflow; the optional whole-section Collapse in creature reading is not the
hazard default. Creature composition receives its own review. The existing
activity facts supply the title and action cost once; shared prepared content
supplies authored controls and exact relationships. Keep partial content in its
own full-generation/parent/target cache, never in selected-detail cache. Scroll
progression must use the actual container (including native overlays and comparison),
not viewport visibility alone. Idle visible continuation cannot drain a collection;
collapse halts future requests and late errors retain text with local retry.
Direct late-owner landing loads only its bounded range and exposes earlier/next
continuation honestly. Complete owner anchors and landing state stay distinct
from selected addresses. Native small permalinks and parent breadcrumbs retain
modified clicks and known search/list/reader history context. Compact reference
presentation changes density without suppressing content, facts or availability.

Encounter quick lookup uses the same complete family reader in RecordReferenceDrawer. Its separate contextual cache holds the requested document view,
keyed by participant presentation and exact selection. Rust composes current
participant facts and explanations on each request; presentation changes trigger
a fresh request without seeding immutable reference caches.
The retained visible document uses exact participant, source generation and reading
address identity, separately from the presentation-dependent request key. A resource
refresh must not discard its content, move its anchor or reset reading position.
Replace fresh facts in place; failed refresh keeps readable context with an explicit
error and disabled gameplay actions. Genuine participant/generation/address changes
do not reuse stale context. Disappearance and unresolved sources remain explicit
without baseline-detail fallback. Keep the native full reference link,
ready-lifecycle initial focus, nested source-modal Escape and original trigger
focus recovery. Later encounter facts use visible Languages and compact Ability
modifiers before Skills, with the shared family availability/empty-value policy.
Place these useful reference facts in the early statistics sequence above,
without an opaque catch-all disclosure. Selected casting entries show their checked
parent and associated customized spells; base and authored cast ranks do not imply executed
rank or form changes. A hazard's backend defense-block fact controls its primary
AC/HP/hardness display; keep independent zero saves and unavailable facts intact.

`RecordReadingWorkspace` keeps reading as the default and exposes Explore through
an icon action beside the classification and list action. These header icons share
34px targets. The badge and buttons form one ordinary action group and stay
aligned when Explore switches to Read. Mode changes push URL history (`record_view`); task changes
replace that Explore entry (`record_tab`). Back/Forward restores both. Keep the
reading subtree mounted and restore its scroll when returning from Explore.

`RelatedRecords` composes Referenced by, References, Similar and Versions tabs.
Hide verified-empty reference/version categories; pending, unavailable and failed
checks are distinct from empty and retain local recovery. Reference and Similar
previews request the first five distinct roots from stateless Search. Their
neutral header action opens primary Search with the exact relationship predicate
or Similar seed, preserving applicable Search filters and explicit order. Do not
add inline result pagination or See more. Use `ReferenceResult` for all four
categories, including the shared Matches interaction and Versions Compare action.
Trait pages keep their association tabs below the definition, use the same result
cards and bounded previews, and hand off to primary Search. Membership uses the
existing exact root-trait predicate; references resolve the complete indexed root
scope, and Similar uses the typed stored trait seed. A contained member's trait is
not promoted to its owning record's membership. Never construct a capped key list
from preview rows to simulate a full search. The small Other references list
retains explicit external/unavailable source links outside searchable records.

The active Similar criterion occupies the main search control with its selectable,
read-only human name; clearing it preserves other filters and returns focus to
keyword entry. Trait references display a removable named scope beside keyword
entry. Contextual counts are disabled where the scope is unsupported; count-free
catalog choices remain available. Label bounded semantic results Top matches.

Comparison panes reuse family presentation without recursive exploration. Keep the
comparison mounted through Ant Modal's closing lifecycle so Escape and Close
restore focus to Compare. Exact Matches links use checked source/target navigation;
occurrence ordinals remain attribution metadata, not scroll destinations.
Counterparts and variants apply only to root selections. Similar for an embedded
selection names its parent root explicitly. Exact root references use an empty
owner path, not an all-owners graph query.

Record-link conditions are structural leaves in the same predicate edited by
common controls and Advanced. Use the existing group AND/OR/NOT owner and a Record
links condition choice, not a fabricated catalog field or separate relationship
array. Links with a chevron is a toolbar shortcut. It belongs to FilterControls/
useFilterEditor so adding a root conjunction retains unfinished sibling drafts.
Positive root conjunctions can expose individual editable chips. A chip, the
Links shortcut, and the action beside an Advanced link condition open the same
modal. Direction, exclusion, entry scope, and target are edited together there. Mixed or negated
expressions use one bounded human summary retaining operators and grouping; clicking
opens Advanced. Never extract flat link chips from an OR/NOT expression. Clear filters
clears the complete predicate while retaining text/Similar and result order.

Reuse SearchPickerModal for record selection. Supply its concrete link-condition
composer through a stable app-level component context with a lightweight shared-filter
interface; FilterControls must not import its concrete picker and create a static
cycle back through SearchPickerModal. Each owner retains local open/draft state;
nested lookups use Ant overlays with innermost Escape and focus restoration.
Selection callbacks carry one record summary and artifact generation, or null on
reset. Existing list/encounter forms keep their selection and draft semantics.

Lookup criteria are independent of parent search and membership. Defaults are
Links to / Whole entry. Editing direction/scope preserves an existing exact embedded
selection until an explicit root-row choice, including a row with the same parent
key. Suppress duplicates only in a safe direct conjunction; never rewrite grouped
expressions. Record/Related actions conjoin with the entire active Search expression
or create a leaf-only search outside Search.

Human clause presentations are keyed by clause ID, echoed exact leaf, generation
and recovery epoch, including negative/zero-result conditions. Retained catalog
fields must not lend stale source labels to a new identity. New uncommitted root
choices get human draft labels from the generation-aware picker event. Never display
IDs in labels, errors, tooltips or unavailable fallbacks. Root relationship conditions
are rejected inside authored collection Exists scopes.

Whole entry changes sources: matching result entries for Links to, or the selected
source and its descendants for Linked from. Targets stay exact and descendants
exclude siblings/parents. Related supplies a typed predicate, never a list of keys
reconstructed from previews. Positive proof evidence and occurrence pages use clause
IDs and the full predicate/generation. Negative absence and failed Boolean branches
have no invented occurrence evidence; preview limits do not truncate result roots.
Existing unsupported count states remain honest, with count-free vocabulary retained.

Keep relationship discovery actions inside Explore beside its reference previews
and primary Search links. Result relationship evidence reuses
the shared Matches button/popover and its focus/dismissal behavior; do not expand
a separate disclosure into each row. Source-to-target labels supply the useful
evidence without a repeated Text reference label. Scope options use the existing
source-side semantics, with a concrete example in their explanation popover.

Search page keys include committed criteria, the local page number, the current
artifact generation and the search owner's recovery epoch. An artifact generation
conflict pauses pagination until the user selects Refresh results. Recovery cancels
affected reference-dependent queries before removing them, resets to page 1 and
preserves filter input and mutable encounter/list drafts. Never reuse previous-page
data across that transition or seed caches from an aborted or superseded response.
An initial live response seeds its generation-keyed page before adopting that key,
so adoption does not repeat inference. `useReferenceGeneration` owns these
transitions for each Search/picker surface; URL/history, editing, candidate and
Add-form policy remain local. Closing a picker resets that session before its
close animation finishes, so pending recovery cannot change a reopened picker.

Each reference-derived query declares `referenceQueryMeta` beside its options;
imperative fetches and seeded pages must retain that metadata. `retireReferenceQueries`
snapshots Query instances, cancels them before removing them and leaves queries
created by newer sessions alone. There is no independent family registry.
Reference-derived encounter previews retire while retaining full participant,
revision and serialized presentation identity. Saved encounters/lists, receipts,
drafts and source-free turn reviews/pending consequence reads keep their owners.

Related and Similar recovery reload the
owning record; contextual encounter previews reload their encounter and require the
user to reopen the activity using its current checked selection. Exact source
fingerprints and snapshot-local ordinals are never silently rebound.

Follow the [two-appearance interaction checks](theme-design.md#validation) for controls and state changes.

Live browser checks use the maintained Playwright runner against a separately started real Atlas server and isolated local state:

```sh
npm --prefix web/atlas-ui run test:e2e
```

The default server URL is http://127.0.0.1:8765 (optionally overridden with ATLAS_BROWSER_BASE_URL). Build the real frontend and CLI first, then start `atlas web --port 8765 --index <current-sample-artifact> --embedding-cache-path <verified-model-cache>` with an isolated artifact directory so its local state is temporary.

The browser suite does not manufacture readiness, start a mock API, or substitute screenshot success for interactions. Its artifact must contain the current source-grounded sample records; screenshots and traces stay under ignored scratch/browser-validation.

Reserve the [solid destructive treatment](theme-design.md#choosing-a-role) for the final confirmation that
commits a destructive change. Use quiet danger styling for a trigger that opens
a confirmation, a neutral button for Cancel, and an explicit verb such as Delete
or Discard for the final action. Error messages and badges use status tokens.

Contextual feedback uses the root Ant `App` inside `ConfigProvider`. Destructive
button and callback flows use `useConfirmDangerAction`; prepared source dialogs
use contextual `Modal.useModal`. Do not use static Ant feedback methods. Style
Ant internals through documented `classNames`, `styles` and component tokens;
Atlas-owned classes describe product layout rather than internal Ant DOM.

### Reference table states

Keep a reference table's formula/roll controls, column headings and valid existing
rows in place while reading results. Initial loading is not an empty table:
“Loading results…” belongs in the results region; “No results” requires a
successful empty response. A failed read shows a local unavailable state and
Retry. Preserve meaningful zero ranges and unavailable values separately.

If a reference-table reroll fails, retain the previous confirmed result for the
same table/selection/generation and explicitly identify it as the previous result.
Wellspring Surges is the example: the failure sits beside Reroll and says “Previous
result shown.” The error does not become a new outcome or a successful reroll.
Keep recovery with the existing action; do not add a second competing submission
or automatically roll again. A different table, invalidated generation or changed
selection must not borrow that result. This reading-retention pattern does not
replace an encounter mutation's request/revision/retry contract.

### Grouping reference facts

Place a projected journal overview immediately above Source in the full reader
and reference drawer. Use “Full ancestry rules” or “Full class rules” for the
corresponding rules page. For an archetype or mythic destiny, link the supplied
name after “Archetype” or “Mythic destiny”. Use the spacing and navigation of Family links.
Keep the native page destination and open the contextual drawer on ordinary
activation. Move only the projected occurrence in ordinary reading. Preserve
the authored paragraph for selected fields and source inspection. Keep the
link available in body-only views and preserve class chapter shortcuts.
See [semantic record presentation](../../../docs/architecture/decisions/0047-semantic-record-presentation.md)
for eligibility.

Numeric facts include their calculation context. Reuse `NumberFact` for supplied
adjustments, including applied and overridden modifiers and contextual notes;
formatting a number must not discard that metadata. For example, grouped hazard
AC and saves keep the same explanation access as creature values. A bare effective
number is insufficient when the fact supplies an adjustment. Check original and
effective values, signed/unit formatting, suppression and qualifications when
changing a shared fact renderer or moving facts between reference and encounter
views. The browser renders these facts; it does not recalculate them.

Use one compact inline group for facts read together. Break at a change of
meaning, not wherever a flex row happens to wrap. Keep each label with its value
and essential qualifiers; let a long value wrap inside its group. For example,
Hidden Pit uses a durability row (AC, HP, Hardness), a separate saves row, and
individual Immunities/Weaknesses/Resistances rows when supplied. Do not put all
seven facts into one flowing sentence, and do not create a card for each number.
Apply the same distinction in vehicle defenses and future creature/encounter work;
the exact groups depend on the task, not a universal number of facts per row.

Use an Ant Table when users compare a repeated dimension across rows. In class
readers, advancement is a sequence within the document. Use a semantic table
that shares the reader's spacing.
Class readers open with the authored introduction, then show key attribute, HP
per level and starting proficiencies. Put a choice beside the fact it qualifies
and link to the source rules for its options. Keep the full rules link with the
introduction and the authored advancement table link with the level rows.

The advancement table combines supplied feature grants and feat or skill choices
by level. Use each supplied Progression link for Class, General and Skill picks,
including repeated picks at the same level. Keep the separate Browse class
feats and ancestry Search links. Show unavailable schedules and unplaced features. Link to the
authored spell tables in the class chapter where Atlas can verify their
destinations. Compact table rows suit short progression values; prose-heavy roll
tables need more cell spacing. Keep source-authored tables as tables.

Use the same verified daily totals in class advancement, the spellcasting
feature and the inspector. Stack the full schedule, selected benefit and
named prerequisite links in wide List. Run levels down and ranks across.
Keep cantrips and ranked acquisitions together in **New spells**,
separate from daily totals. Keep the selected benefit and Search
accessible near early rows when space allows. Keep keyboard focus clear
of the docked benefit. When a resize changes layout, reveal a displaced
picker or selected row.
In narrower List columns, show one level with stepping and direct
selection. Keep the
source beside the first track, footnotes outside the scroller, and level,
rank and track in each cell’s accessible label. Scroll wide tables locally.
Sparse rules keep their own timing. Use the service’s track, level and
change metadata. Preserve the exact offer or capacity-only level across
reflow and return. Keep previous paths labeled and inert during a compatible
refresh. Reserve the status area in the heading. Check the first
prerequisite row as well as the picker, selected benefit and scroll
position in the first pending frame, through delayed feedback and after Retry.

In both List hosts, show all named spells and targets with the remaining
requirements. Keep the outline independent of the active result height.
Use the confirmed unscoped list for tradition-wide links. Keep its access
sources and Search link usable during prerequisite loading and recovery.
Use outgoing `spell_placement` to keep independent acquisition
and changes beside their benefits, outside the live level detail and before
prerequisite paths. Keep reference-only instructions in Read. Preserve
explicit evidence visits and any continuation or retry even when no visible
effect remains. Share a read action only for identical landings in the
same context. For casting conditions
use the service’s matched path before separating additional requirements.
Keep alternatives and qualified requirements intact.

In both Graph hosts use the service's ranked offers for exploration.
Use the card’s connection picker for paths in both directions. Put
scoped **Search** beside every broad rank. A rank already drawn or
without onward paths remains searchable and contributes no addition
to the checklist or bulk action. Count drawable connections separately
from onward spells and the full Search results.

Show a spell source beside applied Search filters, including when the
toolbar is collapsed or the last clause is cleared. Keep the source out
of the filter count and editor. Show the original allowance, timing,
conditions, candidate total and **View progression** in its popover.
Keep per-spell qualifications on results. Only explicit source removal
releases the restriction. Preserve the search criteria and order.

Keep the selected record’s description, prerequisites and distinct
material facts in its inspector. Leave source directories in the picker
and schedules in List. Show timing, shared allowance, Search and
**Compare paths** when inspecting a rank. Keep qualifications and
evidence with the relevant connection. Keep finite named options and grants drawable
in both directions even at terminal spells. Group choices by their
shared allowance and let users draw alternatives together.

Keep the casting feature in the class advancement rows
and avoid linking a feature back to itself. Use ordinary subject links
and Graph controls for spell lists. Put the editable Search action on
the list subject and its selected graph node. For a cantrip pool, keep
the editable Search action with its restrictions and source.

### Standalone Progression

List Overview includes the family information used by its sections. Graph
reads the applicable headings from access occurrences. For a focused
record route, start the root and contribution together once the provider,
generation and scope are known. Check the root first. Verify the decision
field and provider directly and treat the group and decision IDs as opaque.
A visit releases its own subscription when abandoned so another open visit
can finish the same read.

List and Graph retain separate display and paging state. Reuse a validated
option continuation only for the same generation, subject, visit scope,
page kind and budget, offset, and provider or complete choice step. Keep
the first page from its parent. A source cursor, a member lookup and a
connection cursor each answer a different question. Check the active
frame again after asynchronous layout before publishing a Graph change.

Feats opens the General, Skill and native class collections. In both hosts,
use the same scheduled choice and filter controls in List and Graph. Keep
**General only** and **Leads to options** beside the level controls. The
inspector groups the schedule by kind and only draws a requested path.
Keep the current drawing when switching the group, level, style or downstream
filter. The server supplies applicable providers, distinct totals and checked
members for each visit. An ordinary scheduled member needs no invented grant.
An archetype member still needs the matching offered route.

Share the subject view with Explore. Only the standalone page owns the finder,
results, page title and Characters menu return. Explore uses the reader’s
reference handler and scroll container. Measure the available pane width
separately from the scroll viewport. Keep the Explore frame and view switch
in place across List and Graph. Center the List and any outline within that
frame. Prepare the selected subject and mode before replacing a usable tab
or view. Cancel preparation on departure.

Titles and **Explore from here** change the subject in the current host.
On drawn cards keep **Explore from here** in the inspector’s **⋯** menu.
Use a native link for each distinct source and return focus to the menu
button after Back. Keep the link in the preview for an undrawn choice.
Keep native progression destinations and expose a separate Read action for
each available record. In Explore, **Read document** and sibling tabs stay
with the original selection. Omit duplicate Read and rules actions when the
reader header already offers the same destination. **Open this path in
Characters** starts an independent standalone visit. Keep the current Explore
subject visible until that page mounts. During import review, open full-page
destinations in new tabs.

In Explore, place the single Progression toolbar beside the tabs when it
fits. Let the toolbar wrap as a unit. Preserve the tab strip’s keyboard
order and available width. Show the active subject on a pivot, another
inspector selection or in fullscreen. Avoid repeating the reader title
when it already identifies the subject.

Show the service’s positive `option_count` as **Leads to 1 option** or
**Leads to 5 options**. Keep it beside the level in List. In Graph quick-add,
give it its own line below the metadata and above **Also adds**, including
in checklist mode. Keep that text searchable. Omit the line for zero or
absent counts. The count is independent of section progress and the path
to the card. Keep onward counts off full and compact Graph cards,
including their accessible descriptions and sizing. Preserve title, rank,
timing and distinguishing context in the accessible name. Distinguish
otherwise identical choice cards by their surviving providers. Keep onward
counts in the picker and applicable inspector summaries.

Preserve `visit_scope` across links, view switches, history, loading and
pagination in both hosts. A choice can have different candidates or benefits
under different sources. Keep the sources together under **Available
through**. List names the destination and identifies the current path.
In Graph, add a provider from quick-add and follow an existing provider
from Connections. Keep comparison actions for different pools explicit.
Preserve authored intermediate features.

Use the service's comparison keys to share a card while retaining each
exact read and the steps that support its outcomes. Show a source on the
first differing outcome. A selection traces only the supporting paths.
Do not qualify an outcome from incomplete reads. A draw preserves the
inspected route. Resolve an ambiguous visit when a single path is needed
for an edit, link or List transfer. Test Back and delayed changes,
including focus on the original link. For multiple ways to take a member keep each action
and its evidence independently accessible. Keep option rows flat. Open the
destination for grants and downstream links. List shows direct prerequisites and
dependents. Keep all terms of the selected subject's own expression together,
including grouped alternatives. Follow a title to visit another subject.

Show each shared decision as a named row in Choices, including a source
whose only decision is shared. Its summary can count all available answers.
Graph draws the decision once and leaves its members for the next step.
Keep a local selection and its instructions together in Options on the source.

When opening a named decision from a source, reveal Options with the
current source, instructions and controls. Keep the source jump beside
Options. When a choice requires a path before it has options, lead with
**Available through** so the reader can select one. Keep keyboard focus on
the canvas when selecting a drawn card.
Drawing alone leaves the inspector in place. Limit this jump to the
forward action. Direct links, view switches and history restores keep their
usual reading positions.

Use the shared choice picker with explicit pages for long path inputs.
Scrolling inside a page leaves the result set unchanged. Keep the short
selector for finite sets. Place the level controls beside Options. When a
pool supports exact and maximum levels, pair **At level** and **Up to**
with a number picker. Keep the number on a mode switch and give each
option its full accessible label. For exact levels alone, use one picker.
The visit supplies the current value, supported values and offer limit.
Keep an uncommitted mode local until the user picks a number.

List has one active path. Place controls with the choices they affect.
Prepare the next visit before committing history, retain the current
answers through a failed edit and ignore superseded results. Keep the
embedded reader's outer URL stable. In both hosts, selecting a card or using
Follow keeps the drawing's address and bookmarks the inspected path. If the
drawing expires, recover the inspected path when unambiguous for that visit
and reference generation. If the path is ambiguous, reopen the root.

Graph can retain several paths through a shared source. Use the service
anchor and the resolved visit for distinct purposes. Drawing a connection
records its path and witness. Changing an answer changes the inspector
without redrawing the canvas. A named offer participates in ordinary group
progress and drawing. Add its members only on the destination. A comparison
draws the other provider and its actual offer. Only a verified membership
can support a connection to a previously drawn answer. Keep the ambiguous
state explicit when arrivals converge without a selected path. Test
switching views before drawing the alternative, removing
one path to a shared member and returning with Back. A maximum edit can
move the inspector from an offer to an undrawn general pool. Keep the
existing frame and camera. Draw adds that origin only when needed.

Register new relationships in `progressionSections.ts` by semantic role and
direction. Use a stable destination, including the trait key for a heritage
pool. Compose sections from the actual results before ordering List and Graph.
List uses the same order regardless of the direction of travel. Start with
parent or previous rank context and prerequisites. Keep a required dedication
distinct. Show effects and changes to the subject, then next rank, dependents
and choices. Put alternative acquisition routes last. Graph keeps its two
direction groups. Show catalogs as named choices. Keep active terms and
controls beside their options. When no options remain, keep the controls
above alternative sources so the reader can revise the selection.
Keep advancement tables, conditional groups and qualifications together.
Keep provider order consistent with List when Graph has the corresponding
typed timing and provider keys. Preserve source order within the other
groups and whenever the comparison is uncertain. Test the new placement against mixed
roles arriving in reverse order, including the outline and compact jumps.

Align headings, ordinary rows, notes and the first table column at one
leading edge. Indent actual children. Put level labels beside their entries
when space permits. Test a singleton beside a group, a link beside a plain
row and a wrapped fact at both widths. Keep a record’s Read action beside
its name. Compare role and timing in aligned columns or stack them with
the row. Distinguish printed, offer, grant and selector levels. Keep separate
conditions and source evidence even when a provider has several routes.

On a cold List, measure the first pages and outline together. Show the
available sections when those reads settle or the loading feedback delay
elapses. A slow optional read cannot block the rest of the page. Keep
prepared views, later pages and retries readable. Never infer that a
pending section is empty or show a final count before all contributors finish.

Open embedded Progression at its final width so the toolbar, List anchors
and Graph camera agree on the layout from the first frame. The inspector
explains the selected entry or connection. Place the Connections, Read
and menu icons beside the wrapping title when available. Keep publication
with type and level. Pair the current path with its supplied exits, such
as **Through Fighter** and **View all sources**. Keep the full prerequisite
expression visible, including alternatives that have yet to be drawn.
Use the card’s plus to browse missing connections in either direction.
Indicate available directions along the drawing axis. Keep quick-add in
place through compatible reads and successful additions, even when its
card moves. Preserve the filter, scroll and keyboard position. Load further
pages automatically and show partial results after the feedback delay
or on error. Preserve visible rows and allow retry.

Place the branching-arrow toggle beside search. Its **Leads to options**
tooltip describes a filter on the positive counts shown in this picker.
Combine it with text search without changing the slot visit. Keep it
available while pressed, even with zero matches. Group actions apply to
the remaining matches after all contributing pages arrive. Count hidden
checks and keep them available in **Show selected**.

The row and plus add a connection. Offer one book to preview the exact
choice. In the [reference drawer](#in-place-reference-reading), reuse
the inspector’s record facts and include any distinct rule for that choice.
Keep the rule separate from printed prerequisites. Keep the full page and
nested references accessible. For a decision without a document, show
its rule in the picker with **Back**. Keep the list mounted and inactive
under either preview. Restore both filters, expansion, scroll and focus on
return. Escape during a pending read cancels that read first.

Keep **Explore from** tied to the opening row’s exact progression destination.
For example, reading Elf can lead to Elf feats for a particular ancestry
choice. Show that action only on the matching record and rank. A nested
reference has its own identity.

After the camera settles, batch visible record visits through the
[direction read](../../../docs/architecture/decisions/0029-local-web-app-boundary.md#browserbackend-compatibility).
Resolve those witnesses against the latest drawing with the same branch
and occurrence logic as quick-add. Cache facts by generation and exact
visit. Recompute the cues when a connection changes or Undo restores it.
Give explicit reads priority and publish each batch together. A verified
full page takes precedence. Only an incomplete first page can trigger a
background repair, one at a time. Leave continuations to active exploration.
Keep the plus usable while availability is uncertain. Hide it only when
both directions are exhausted.

Use the shared feat browser for all four feat families. Start a new visit at
Any level, keep the exact and unlisted selections distinct, and restore the
displayed selection and page when returning to an opener. Show group labels
beside rows in a wide subject pane and above them in a narrow pane. Complete
the selected level and displayed List groups automatically using the next offset
from each bounded page. Pause new demand on inactive tabs. Keep previous rows
readable during a compatible selection change and retain them on retryable
page failures with one local retry control. Reserve **More results** for the finder.

Use the mounted section headings for **On this page**. Long Lists show a sticky
right outline when the subject pane has sufficient width and height. Smaller
panes put the same destinations in the subject header's compact popover. Show
complete counts in the outline or in parentheses beside headings when there
is no persistent outline. For a section with a level picker, keep the
completed count beside its heading at every width. It describes the selected
level and does not repeat in the outline. Keep **On this page** for large groups
even in a single-section List. A jump scrolls the subject pane and focuses its
heading. Keep printed and offered feat levels distinct and leave the displayed
level and rows readable while another selection loads.

List and the selected Graph entry share section keys and level semantics.
The incoming **Granted by** section in List can appear as **Declared grants**
in Graph when every occurrence is a declaration.
Use the real pool for heritage-specific feats. Preserve distinct offers, grants
and prerequisites when they share a connector. In quick-add, let a section action
add the remaining matching entries. Show that action only when all
contributing pages are available. Use the checklist for a custom set.
Identify additional inputs for the combined selection across both
directions. Use the same proposed edit for the preview and the queued
commit. If the graph changes, require a fresh preview unless a single
connection can still be removed without wider effects. Commit each batch
with one Undo.

When a fan of equivalent terminal answers needs space, lay out the named
cards in a compact stack. Keep each card selectable and independently
addressable by keyboard, quick-add, trace and removal. For example, drawing
Dueling Riposte gives Dueling Parry its own path. Once its last extra use
goes away, it can share space with its siblings again. Determine eligibility
from all actual uses, including independent providers. Keep scheduled slots
distinct with their own timing, controls and outgoing ports. Measure and
paint the same card bounds in either direction. Reveal the requested member
even when the stack extends past the viewport. When a member leaves a stack, frame
its new connection without counting an existing offer as a new addition.

Incoming grants can also share space. For example, keep matching automatic
grants of Additional Lore together. If Returned also grants Diehard on the
drawing, give Returned a separate card until that extra connection is cut.
Match the projected grant mechanism, timing, declaration and qualification.
A provider's printed level cannot establish grant timing. Keep conditional,
ambiguous and multi-use providers separate. Protect independent roots.

Try measured stack shapes before moving other branches. Preserve the edited
card's center where routing allows, including when a card enters or leaves a
stack. Keep zoom steady and pan just enough to reveal the change. Earlier
branches may stay offscreen until the reader pans or chooses **Fit View**.

Share a stroke for matching answers from one provider or matching grants
to one recipient. Activating it opens the original connections. Filter by
the varying endpoint. The unfiltered chooser and the stack or schedule
heading share one **Remove N** command. Check the current direction,
common endpoint, members and connection uses again after reflow. Include
offscreen members and exclude extracted cards. A slot with
an outgoing branch can still belong to a schedule. In that case distinguish
the connection count from the cards that will disappear, and keep the
confirmation by its trigger. One Undo restores the whole change.

Removing a connection preserves independently supported cards. Removing
a card cuts every drawn use of that card and any branches left without
support. When pruning after a cut or collapse, follow only visible
inputs. A hidden input cannot keep a disconnected branch on the graph.
Protect the starting card even when another card is selected.
Offer the same removal rule in the menu and checklist for records, slots,
pools, named decisions and prerequisite conditions. ANY and ALL join
related inputs and have no removal checkbox. Explain wider effects beside
the action before committing. Keep authored prerequisites intact and let
the reader restore hidden inputs from the surviving entry.

Show **Also requires** for proven additional conditions on a direct
relationship. Keep alternative and uncertain cases in full. Graph uses
one step of prerequisite evidence to show a proven chain between cards
already present. Keep both source requirements accessible and allow the
direct line to be drawn separately.

Carry a List jump into the matching Graph section when both views share
that section. A jump to Choices, Options or Facts stays in List. Keep the
committed feat level with the visit in both views. Restore the inspector
disclosures, selection and camera when returning to an existing drawing.
Keep the selected path visible during keyboard focus and hover.
Keep the same actions available on touch screens. When the drawing and
inspector stack, let the host scroll both together. Restore the active row
and its control when returning from details or changing orientation.

**Moving around a graph**

Dragging a card, line or gap pans the graph. Keep taps and clicks distinct
from drags. Leave ordinary scrolling and one-finger swipes to the reader
when a graph is embedded in a record. In the Progression workspace and
fullscreen, use the graph's scrolling preference and let one finger pan.
Keep two-finger pan and pinch available on the drawing. Preserve scrolling
inside the picker, inspector and other controls.

Share **Automatic**, **Mouse** and **Trackpad** between the graph controls
and desktop Navigation settings. Apply changes to the next scroll gesture.
In Automatic, pan on ambiguous pixel input and zoom on vertical line or
page deltas. Keep the gesture's owner even if a button moves under the pointer.
Update the camera and minimap during motion and refresh visible branches
once the gesture ends.

Keep one card and its actions in the Tab order, with a separate stop for
connections. Arrow keys move focus spatially. The bracket keys reach every
card in reading order. Preserve selection until activation. Let the reader
find any drawn card, including a single slot or stack member, with **Find in
graph**. Preview the match without changing selection. Escape restores the
starting view unless the reader already moved the camera.

Use **Isolate branch** to follow the paths through one drawn card. Keep all
inputs to a visible ANY or ALL expression for context. Selecting another
card changes the branch. Inspecting a line or reading a record leaves it
in place. Count individual cards, including stack members and slots. Use
the whole drawing for connection details, quick-add and edits. Warn when
removal affects cards or connections outside the branch. Reveal the full
graph if the reader removes the branch’s starting card or adds a connection
that would otherwise be hidden. **Show full graph** returns to the previous
framing with edits intact.

**Upstream** and **Downstream** visit direct neighbors already drawn. Offer
a chooser for multiple destinations or distinct source paths. At the edge
of the canvas, show where visible paths lead offscreen. When the selected
card itself is offscreen, offer a single way back to it. Find searches the
whole drawing. Label outside matches and wait for activation to switch branches.

Show the minimap automatically when a wide drawing overflows. Keep the
toggle available in compact layouts. **Previous view** restores the center
and zoom before a jump from Find, the minimap, Fit View or Focus selected.
Branch and relationship jumps also restore the prior selection and path.
Keep this history through fullscreen and resize. Clear it when the drawing
or visit changes. Keep edits, Follow navigation and their histories separate.

### Character sheets

Saved character pages, encounter PC drawers and import review share the character
sheet renderers. Choose layout from Rust-projected group kinds and fact roles.
Status and Find share the typed armor class and maximum hit points rows, and
Checks uses typed rank and modifier facts. For all sheet sections,
keep source interpretation and acquisition-level grouping in the app service.
Show supplied coin denominations beside the Inventory heading. Put weapons, armor,
loose gear and named containers in one ordered item table with aligned Item, Qty
and Bulk columns. Keep container metadata with its group heading and known formulas
together below equipment. Offer section links for longer inventories and keep the
formula shortcut when the outline is absent.
Progression lists feats by level with the selected option beside the feat name
and its category in secondary text. **Show feat sources** reveals the slot and
selection details on their respective feats. In Pathbuilder sheets, verified
class grants appear alongside feats at their class advancement level. Profile shows
verified class choices beside Class. Other imported features and ability
boosts have separate supporting sections. Use full ability names for known
boosts and flaws.

Bound the saved and published character sheet frame at 60rem. Use a 45rem
reading width for Checks and the Inventory item area. Fit both widths to the
available pane. Align headings and dividers with the region they introduce.
Use extra width for the Inventory outline when both regions fit, and place the
outline above the items in narrow panes. Keep carry state beside the item name,
fundamental runes with the identity, and property runes, material and
proficiency in the same item row. In Actions,
align attack and damage on wide sheets and keep them with the strike name on
narrow sheets. The sheet distinguishes a complete weapon damage expression
from available partial facts and an authored item's base damage. Keep Reactions
immediately after Strikes in reading and keyboard order. Give known formulas one
heading with a plain link from the top of Inventory, and place category groups side by
side when space allows.

Let the sheet flow within its host's one scrolling reading area. Keep the tab
strip on wide sheets and use a section picker beside Find in narrow panes.
Keep that row within reach where height allows it and let it scroll in short
layouts. If opening a section scrolls the focused picker out of view, move
focus to the selected panel. Maintain one panel and Find input as navigation
reflows. Keep saved
Additional import details in Character actions and offer Import summary and
Additional import details in the import review.

Show known HP, AC and Speed as compact peers and let shield durability wrap as
its own group. In PC encounter reference, read current and temporary HP and the
effective maximum from the encounter participant. Keep HP editing in encounter
controls. Show available Base and Bonus values inline as Movement when
the export has no total Speed. Find reveals and highlights the exact occurrence
independently of keyboard focus. Land within the host's scroller, using the
document viewport on a standalone published sheet. A result in Status leaves the active tab
selected. Use the same HP and AC search terms for the corresponding Checks
fallbacks. Index the visible result name, section and context alongside aliases
such as equipment summary text. Keep the selected spell list during a
same-character refresh when the original caster slot still has matching content
that is unique among the prepared casters in both responses.
Keep matches usable while the displayed sheet refreshes. Clear the selected
match when the replacement arrives and restore focus only if the match still
owned it.

Use the [level 20 review characters](../../../dev-tools/review-fixtures/level-20-character-sheets/README.md)
for full-corpus checks. Ilyra's Witch and Pip's Sorcerer and innate casting
show attack +35 and DC 45. Check the breakdowns, the Focus and Innate spells
links, and keyboard section selection in a short viewport. On Mara, use Known
formulas to reach the grouped formulas below the equipment.

Lead Checks with attributes. Place Perception and saves above the alphabetical
skill ledger. Align both dividers, the skills and the Lore divider to the same
reading edge, and keep visible group headings. Show
known untrained modifiers and name the contributing ability in explanations.
Place the key ability and biographical facts in Profile. Keep imported name or
level differences visible when the saved character has been edited.

Group Proficiencies by category and align the ranks. Indent specific
proficiencies below their category when it has a rank row. A standalone entry
keeps its category visible, and Find includes the category for either entry.
Lead Companions with each name, species and role. Use the recorded advancement,
specializations and armor to complete the entry.

In Magic, read each caster’s spells by rank. Default to Prepared spells when
preparations are available and provide a Known spells view when there is also a
known list. Keep projected slot capacity and pooled availability on both views.
Preserve the rank, count and expended state of each preparation. Treat a
confirmed cantrip preparation limit separately from slots. Give focus and
innate spells distinct headings with plain links from the top when the
sections are farther down. Place the known focus pool beside its spells and
put tradition and casting attribute in supporting details. Show innate uses
when the source states them for that spell. Use verified character values
for any spell attack or DC readout.

### Inline checks and areas

Prepared `@Check` and `@Template` content reads as ordinary rules text. Render the
backend's labels and qualifiers as text. When a check has trait details, style its
plain label as a link and use it to open the explanation. Keep a separate
details icon for formatted labels and labels inside a reference so authored
formatting and links remain usable. Area labels and checks without extra details
read as text.
In an encounter, render the current participant's inline DC label and check
details from the backend. Keep the prepared text and loaded ability ranges in
place during refresh. Use the authored label while a matching encounter revision
is pending. Custom labels remain intact and expose the calculated DC through
check details.

Literal damage/inline-roll dice controls keep their explicit rolling behavior.
Context-dependent formulas stay authored rather than acquiring guessed values.

## Mutable workflows

### Stale note and settings edits

For [guarded draft saves](../../../docs/architecture/decisions/0048-atomic-mutable-workflows.md#draft-saves-for-notes-and-settings),
retain each edited field's saved baseline across background reads. Refresh the
conflicting fields by stable document identity and let the user choose which
value to keep. In settings, keeping a draft rebases it to the reviewed value
for a subsequent Save. For list notes, open the comparison in `AtlasModal`
after a rejected Save when the refreshed note differs from the user's version.
If the refreshed note already matches, finish editing without another write.
Let the dialog body scroll and keep choices in its footer.
**Overwrite** submits the user's version against the saved version shown in the
dialog. If it changed again, refresh the comparison for another decision.
Closing review preserves the draft and returns focus to **Review conflict** in
the note's existing action row. Retry loads the saved version. If a list entry
disappears, keep any open note draft available to copy or discard.

### Dice presentation

`shared/dice` renders backend outcomes. `DieFace` owns static Simple/Shaded SVG
drawing and `motion.ts` owns Spin/Tumble/Rock/None lifecycle. Shaded plus Spin is
the product default; drawing and motion are independent options. Reduced motion
bypasses animation. Motion never determines faces, changes totals or submits
requests; strategies settle to their resting transform and cancel on unmount.
The evaluator's arithmetic tree preserves individual faces and discarded dice.
No physics or Three.js runtime is needed for the static projected assets.
`appearance.ts` owns the shared defaults. Nonstandard dice use the d10 drawing
with a visible actual-sides label (for example, d78), preserving the backend's
formula, range and result. Feature consumers do not choose different defaults.
Clicking an encounter attack bonus or damage expression opens its result popover
and rolls immediately. Reroll is explicit; opening via an effect or rerender must
never submit a roll. Fortune/misfortune changes apply to the next deliberate roll.

Dice popovers have one stable, purpose-specific heading before, during and after
rolling, including failures and retries. Use the authored purpose (`Counteract`,
`Recharge Breath Weapon`), the known workflow (`Fire recovery`), or the formula
when no purpose is known. A single damage component uses its type as the heading;
mixed components use Damage/Healing as appropriate and retain their individual
labels. Do not repeat a single component's caption beneath the heading. Exact
authored time-unit captions use Duration with units beside the total (`7 hours`),
not a standalone Hours label. Backend presentation supplies these roles; the
browser must not infer check mechanics from a d20 formula or source prose.

Single-participant initiative names the participant and task (`Goblin · Initiative`);
batch initiative uses Initiative. A dialog's accessible name references its visible
heading. Keep the task name stable rather than appending Result after rolling.
Inline table rolls and flat checks under an existing section retain useful local
labels without acquiring another popover heading.

Initiative uses the encounter mutation owner and backend-resolved choices.
After an uncertain response, reload the current initiative and let the GM review
it before an explicit fresh roll. A batch shows participant-attributed results.
Ordinary manual initiative entry remains valid.

Essential creature ability and hazard rules remain inline through the shared
bounded reading owner; additional reference navigation is explicit. HP mutations
carry an explicit action, raw integer/addition/subtraction input and the read
participant revision. Rust interprets formulas, damage/healing and correction
intent. Inline HP edits accept the same addition/subtraction formulas as Edit HP;
clearing temporary HP submits a blank input that Rust interprets as zero.
Damage and Heal accept signed raw amounts; Rust reverses the operation
for a negative result. Enter in participant HP change submits Heal intent once
(positive heals, negative damages). Enter remains inert in the Damage-only turn
review. Unknown current HP disables amount operations
and remains unknown until explicitly set. Display-only HP meter ratios stay local.

The roster separates current-turn progression from participant management. Keep
the current participant and primary Start/Next turn control together above a
single Add menu and secondary Roll initiative action. The Add menu offers
creatures/hazards, individual PCs and whole saved parties.
The roster presents initiative, participant and HP in compact labelled columns,
with distinct selected, current-turn and defeated states. PC initiative uses a
borderless, centered inline field with a visible focus outline; creature totals
use the same numeric alignment and retain their roll/set popover. Accessible movement
actions disclose the target initiative. Phone layouts drill into a selected
participant and restore roster focus/scroll on Back. The mobile participant toolbar
shows Roll initiative when missing initiative prevents starting and the encounter
has a rollable participant. It opens the roster’s initiative dialog. Closing the
dialog returns focus to the available turn or initiative action. Otherwise the
toolbar uses the roster’s Start/Next turn action.
Following the canonical server-selected participant keeps the reader focused and
both mobile toolbar buttons visible for successive turns. Turn progression skips participants without initiative scores, as well as defeated,
disabled and dead participants. Missing initiative must be explained where it prevents
progression, with a direct way to assign or roll initiative; ordinary selection does
not change the turn. Use distinct Encounter settings, Participant settings and HP
settings. The participant pencil opens name, initiative, side, adjustment and
notes, with subdued Original record access inside that editor. Defeated belongs
beside HP; only applied Elite/Weak appears by classification. Mounted Ant forms need distinct
names so their visible labels focus the correct inputs.

Whole-list deletion and saved-member removal use the shared contextual danger
confirmation and await their action. Keep membership/order semantics in the list
owner; do not reconstruct undo from a partial display snapshot.

An encounter's Add-preview meter can retain its last complete, named what-if
scenario while the next selection loads. Keep its caption and values together
for fast replacements; if the request takes longer, replace only the caption with
Updating… while retaining the bar and total. Do not flash Previous between every
quantity edit, relabel retained values as the new candidate, or reset the bar to
the saved total between selections. A failure identifies the previous scenario
and offers Retry. Start selection requests immediately, debounce typing, and
count the slow-feedback delay from the request rather than the typing pause. Retain
only within the same encounter revision, artifact generation and party settings;
a new basis must not reuse an older calculation. A completed unavailable result
remains unavailable rather than retaining a previous total as if it were current.

Resolve each mounted encounter route once. Once the route binds to a key,
refresh that exact encounter even if the slug changes or another encounter
reuses it. Start the canonical read before refreshing open sibling views
and the directory. Changed revisions rebind review queries. For an unchanged
revision, refresh only the active reviews that still match the new snapshot.

Encounter detail and edit routes use `useEncounterMutations` as their route-local
command owner. Keep controls pending through the write and canonical-key refresh;
do not maintain optimistic HP, condition, or participant copies. A successful
receipt followed by a failed read must show Saved with a read-only Retry and
disable edits until current state loads. Typed participant conflicts refresh
without resubmitting and retain the failed draft. Other errors stay with their
action. Initial encounter and condition reads expose local Retry.

Await Save before navigation and deletion before dismissing confirmation. Return
the action promise to `useConfirmDangerAction`; observe its confirmation promise
so a rejected action stays open with contextual feedback. Index deletion owns its
own asynchronous lifecycle; do not add a detail-route owner to each index row.
Disable competing controls while their action is pending. Failed inline edits
retain their draft, and a successful retry releases the field to canonical props.

Preserve touched same-entity metadata during background refresh, and reset drafts
on entity or editing-session change. Key route owners by identity and prevent old
Save completions from navigating a newer editor. Keep source-backed facts and
gameplay derivation in Rust; the browser submits explicit edit intent and revision.

### Encounter reading context

Encounter roster and participant panes stay available without collapse controls;
the splitter still resizes them. Use the shared pane-header action slot for the
compact text-button difficulty summary, with party settings inside its calculator.
The roster owns one inset around its turn area, scrolling participant region and
persistent Add/Roll initiative footer. Shared `WorkspaceLayout` keeps other
workspaces' explicit collapse choices and browsing defaults.
Encounter reference Drawers explicitly carry encounter context and omit
owner-return captions and Explore; actual
reading-history Back and Original record provenance remain independent. Direct
record pages retain owner context and Explore. Drawers use their native
header and close control, with the document title shown once.
Creature Lore rows use the authored title and signed modifier once. In encounters,
keep variant labels on the Lore row, contextual skill totals beside their skill,
and condition guidance on the condition row. Actor spell lists display known
authored casting rank and identify an unavailable casting rank explicitly. The
opened detail shows base rank and authored heightening.
The browser does not calculate selected-rank spell effects.
Casting-advice retention includes saved conditions and source option identity/state.
Changing Incurable Curse from Stupefied to Clumsy immediately retires the previous
flat-check advice, even if its replacement fails. Spending a use or spell slot keeps
still-valid advice and the Cast control mounted; do not invalidate it for every
participant revision or retain it merely because the spell is unchanged.

Participant settings uses one labeled Save/Cancel form and the complete guarded
participant update. Edit HP shows Current, Maximum and Temporary fields; Save
submits touched raw inputs in one atomic Rust HP action. Omitted fields retain
their values and provenance. HP change submits raw formula text through explicit Damage/Heal
buttons or the participant Enter shortcut described above. Original record opens
immutable authored data through the shared record renderer.

Condition Add defaults to explicit No duration and never requires timing unless
the user enables a round duration. Add and Edit show the whole form, with adjacent
duration amount/unit and Count down at before Whose turn. Numeric controls
validate whole, nonnegative values before conversion; selecting No duration
removes the duration. Full condition drafts retain their opening encounter revision. After a
conflict, explicit Reload condition replaces the draft with canonical remaining
duration and a fresh revision. Do not silently refresh a retained draft's guard.

Next turn commits eligible progression once, then presents the server's separate
end and start reminder contexts. Keep the outgoing participant behind end reminders;
select the incoming participant before showing start reminders. When both have
content, show end first and continue to start without another advance. Closing the
last phase follows the saved current participant; quiet phases are skipped. Match
each phase's frozen source revision to the submitted advance revision before
presenting it, including after read failure or while a stale observer is visible.
Load the boundary's required damage/recovery read models before revealing the dialog;
do not open a short spinner shell and then recenter a larger form. Slow reads show
delayed progress at Next turn, while failed sections open with their local Retry.
Retain canonical refreshes and revision/source guards after opening. Do not
delay the saved progression or freeze stale participant facts to preserve context.
Closing, Escape and backdrop clicks finish
that interaction without changing HP, conditions or initiative. There is no reminder
queue, acknowledgment, selector or reopen action. The browser never ticks durations,
chooses timing anchors or invents outcomes. A failed advance shows its actual failure;
reminder loading cannot masquerade as a progression failure. Empty boundaries do not
open a notification. Position dialogs within the work area using wrapper padding;
keep Ant's wrapper over the full viewport so all backdrop clicks still dismiss it.

Encounter rosters and saved-list members share `shared/ui/sortable/SortableList`
for pointer and keyboard pickup/movement/drop and temporary visual order while a
reorder is saved and refreshed. Keep reorder writes serialized and refresh feedback
outside the row layout. Saved-list handles disappear under active filters; moving
members writes their persisted positions, including unavailable records, without
changing their snapshots or notes. Drag previews retain the complete member layout.
The encounter directory and roster show the saved round and current participant.
With no current participant, show the round only after round one.
Current turn uses the strong filled row treatment with `aria-current` and
an accessible label; preview selection uses a separate outline. Each row's
actions menu offers Set turn. The adjacent removal control acts directly, without
confirmation, for creatures, hazards and PCs. Keep its accessible participant name,
prevent repeat/competing writes, and retain the row on failure. Remove a row only
after canonical refresh; a failed post-write refresh offers Retry without repeating
the removal. When the focused row disappears, focus its next neighbor (previous for
the last row), or Add when the roster is empty; preserve focus moved elsewhere
while waiting. This encounter shortcut does not remove the confirmation for deleting
an entire encounter or saved list. Cancelling a secondary dialog returns focus to
its visible menu trigger. Fade defeated and disabled-hazard names and facts without dimming
controls. Hazard Active/Disabled controls live beside the same participant HP/status
controls; no HP display is required to disable or reactivate a hazard. Encounter-owned section spacing belongs under encounter styles; shared
record CSS must not override HP borders, padding or encounter control spacing.
`ActorEncounterLayout` composes durability, condition/turn context and mechanics
across creatures, hazards and PCs. Each feature owns its controls and requests;
the shared layout owns the responsive tracks and section gaps. A taller runtime
column must not stretch the HP row or move strikes on wide panes. Sparse PCs do
not reserve empty mechanics sections. Creature-level facts, including ability
modifiers before skills, precede embedded activities. In encounters,
the Rust-owned has_reference_details flag controls activity-title links: known
complete summaries stay plain, while additional content/richer views open the
shared preview. Condition-specific manual notices attach by exact condition ID;
do not repeat those notes as generic Runtime diagnostics.

Participant panels do not expose standalone Strike history, Relationships or Action
context disclosures. Optional attack context belongs to the roll interaction; general
relationship editing remains deferred. Condition forms accept incomplete persistent
damage as reminders, without eager required-field errors. Group Add duration and
Add details in the footer opposite Cancel/Apply, wrapping on narrow screens.

Attack assistance shows target-specific reminders and direct optional reference
flat checks. Exclude the attacker from ordinary target choices. Do not require a
detection/relationship questionnaire or a preparatory resolve step to roll these
reference checks. Keep the original attack dice and expanded view geometry stable.
Persistent damage and recovery render the backend's ordered sources and active
source; source comparisons are edited only in Add/Edit precedence. Do not add
another source-selection form to damage or recovery.
Persistent damage uses one roll/table-results selector above its damage types and
one Apply submission below them. Each type owns one labeled damage-control row:
unrolled dice with Roll, the recorded result, or a manual amount. Render the
validated expression supplied by Rust before rolling, with blank dice and visible
arithmetic; never parse the formula in the browser or fabricate a RollOutcome.
Keep a common footprint for the formula, action/loading state and result. Table
inputs retain that formula's natural footprint, not an arbitrary large empty area.
Use one card inset and control-sized internal gaps. Each type has three rows:
identity/formula, Damage, then recovery. Keep related controls together when they
wrap and retain normal action sizes.
State labels on the same action share an intrinsic footprint: Roll recovery and
View result reserve the wider label's width. Do not let a result label wrap its
neighboring Clear effect action and recenter the entire modal.
Manual drafts and prepared dice survive method switches within the active review. A page reload clears unfinished drafts.
Applied outcomes own their recorded facts. A table total without saved protection
must not acquire today's immunity, weakness or resistance attribution; current
IWR advice belongs to editing. An actual recovery check keeps its DC and result
when a later Clear removes the effect.

Resolve each type's damage before optionally preparing its recovery. Successful
recovery and Clear effect show Clears after Apply; their damage remains in this
turn's total. Recovery is optional, and can also follow damage application. Show
the running Rust preview total as Total: N damage, adding named missing types:
Fire, Acid not rolled in Atlas mode, or not entered in table mode. Omit the missing
context once complete. Apply N damage uses that same authoritative total. State
that damage applies as one event beside the complete total. When recovery or Clear
will remove effects, show Clear plus their damage-type names beside the total.
Do not include failed recoveries or independent expired-condition actions in that
summary. The final command applies HP consequences once,
then queued recoveries, atomically. Do not simulate prepared rolls as table totals
or write HP per row. Rust owns IWR, shared Hardness, Dying, source/generation guards
and durable receipts for committed effects. Retain a browser-held raw roll when only protections change;
recalculate protections in Rust rather than rerolling. Changed formulas or active
sources need review and an explicit table result, not reuse of unrelated dice.
If a supplied protection requires table resolution, the shared selector uses table
results and the affected type retains its specific server-provided reason.
Completed reminders retain their identity and confirmed result, replacing obsolete
instructions and actions. Removed conditions show Removed from the canonical
boundary projection, not from a click or an optimistic assumption. Retain results
through refreshes within that boundary; advancing again supersedes them. Return
keyboard focus to the retained result control when its submitted form disappears,
waiting until the canonical update enables that control. Do not leave focus on
the document body or replace a destination the user selected while the write was
pending. Failed actions retain their available retry path.
Damage applied and effect ended are separate facts: an active persistent effect
keeps its permitted recovery/Clear actions after Apply, using the fresh revision.
Recovery uses an anchored DC reminder and Roll; a recorded end-turn check becomes
Recovery result with its actual outcome in the popover, including after successful
condition removal. A completed check does not retain a disabled entry form. Table recovery uses Clear effect.
Support built-in rollers and physical dice equally: adjacent Roll recovery and
Clear effect actions use normal-size buttons with the same outlined emphasis. A table outcome
does not require a DC, a raw die result, or invented roll history. Do not demote
the table path to a faint icon or place it behind the built-in roller. This does
not give every action equal emphasis: Apply damage still submits the displayed
damage entries, and existing timing and one-attempt guards remain in force.
Place general guidance at its broadest useful scope; repeat it beside a selected
action only when it adds a consequence for that task. Confused's attack and
random-target guidance belongs beside Confused, while Stupefied's casting
flat-check DC belongs with the selected spell. Do not repeat the Confused
paragraph on every spell or classify offensive spells in the browser.
Creature dying settings belong at the bottom, revealing compact fields directly
when enabled; avoid nested disclosures and additional save forms.

Turn reminders are one notification for the just-finished turn. Every close path
ends the interaction; no acknowledgment button, past-turn selector, reminder inbox
or reopen action. Conditions and HP remain independently editable on the creature.
Target & checks is present from initial attack loading, disabled until ready, so
revealing that action never shifts the roller. Recovery uses one inline DC input
and shows the DC actually resolved with its result. Dying settings contain the
threshold and an Alive/Dead segmented control, not a general level override.

### Saved-list entry notes

The list feature supplies a footer to the shared browse reader. Show short
Markdown notes under the rules. If the rendered note exceeds the footer's
three-line preview budget, show an excerpt and **Read full note**. Measure the
formatted document at the same reading width as the visible excerpt. Only the visible note exposes links
to keyboard and assistive technology.

The full note and expanded editor use the shared document width inside the
existing reader pane. The full note scrolls independently. Keep **Back to
record** and **Edit** together above its title.
**Back to record** restores the selected record's scroll position and returns
focus to the note opener or its available fallback. Record links open the shared
reference drawer and return focus to the link.

**Expand editor** and **Collapse editor** change the room available to the same
editor without interrupting typing. Editing from the full note starts in the
larger editor. Save and Cancel return focus to Edit or Add note in the relevant
view. Key presentation and draft state by canonical list identity and entry key.
Inspecting another record hides the note while retaining its draft. Note mutations
update their cache from the committed receipt before invalidating list reads.

Use a bound `MarkdownEditor` for prose fields in Atlas form dialogs. For example,
`<Form.Item name="note" label="Notes"><MarkdownEditor label="Notes" /></Form.Item>`
gets the standard **Expand editor** action. The dialog gives the field the
available window and keeps **Collapse editor** reachable while the text scrolls.
Both sizes edit the same draft. Escape dismisses an open picker or formatting
menu first, then returns to the compact form. Submit related fields together
from that form. The encounter GM Note uses the same Write and Preview modes and
record links as list descriptions. Condition Note is a short plain-text field.

Lightweight entry removal uses the shared danger button's controlled popover.
Pending writes block dismissal; failures retain the confirmation and local error
for explicit retry. Whole-list deletion retains its modal confirmation.

Recovery popovers provide short rule hints and optional checks with already known
DCs/modifiers. They never ask for missing DCs, prerequisites, recovery reasons or
elapsed time. Use existing clear/decrement controls unless an action performs a
meaningful coordinated update. Table outcomes use direct buttons; an unknown DC
uses guidance and the existing statistic roller instead of another custom form.

HP values use consistent typography for current, maximum and temporary HP;
Add temp HP belongs beside those values. The status split button keeps the main
defeat/mortality correction direct and opens knockout or dying controls from its
arrow. Pending knockout and initiative decisions share that entry point. Closing
the popover keeps a current decision available; it has no separate Skip action.
Center inline HP number inputs. Preserve
the mounted consequence preview while values are recalculated; stale previews
may remain visible during loading, but must not authorize Apply.

Persistent turn reminders show all sources directly, with the active source first
and superseded entries muted. Recovery and per-type Clear effect buttons share one aligned
action row. Clear records the table outcome without a DC form or dice roll; it
ends that turn's applicable sources and leaves later sources intact. Table damage
is labeled Damage taken. Explain once above the table inputs that amounts include
immunities, weaknesses, and resistances. Incomplete persistent entries
show only supplied details, without an internal Reminder prefix or empty metadata.

Keep persistent turn review organized by damage type: sources, damage entry or
result, then a labelled Recovery row with equally prominent roll/clear buttons. Do not
repeat the types in separate damage and recovery lists. Keep receipts and dice
outcomes with their section/popover rather than adding duplicate modal banners
or footer rolls. Add/Edit presents a compact Damage precedence list using the shared sortable
controls, with the backend default order and the first entry marked Active. Show
it for ambiguity anywhere in the group, including lower fallbacks. Reordering is
a local form edit with pointer/touch and keyboard support. Existing Apply saves
the complete order and condition together; the condition list has
no selection controls or separate confirmation flow.

Damage review shows why a defense changes the amount, including known immunity
before applying damage and recorded defense facts alongside the result. When an
unresolved protection requires table damage, explain it before submission and
select the table-result input. Deterministic turn actions such as reducing
Frightened are direct labelled buttons. Within its named reminder, show the supplied
current value (Frightened 2) and Reduce by 1; retain the condition name on actions
without that visible context. Do not infer a missing effective value in the browser.
A dice icon must initiate a dice/check
interaction rather than hide a plain counter action.

### Connected link picker

The link picker keeps its own search and ordinary filters, within entries connected
to the parent results. Direction and link scope appear above search because they
define the candidate corpus. Keep them in a compact row within the same toolbar
frame, inset and background as search and filters; let the row wrap naturally.
A quiet direction-specific sentence below the controls explains which entries the
user is choosing. Selected direction uses a soft filled Ant radio treatment.
Avoid a separate form section with stacked labels or another inset. The connected
picker omits the nested Links shortcut; its Advanced editor retains link conditions.
Its footer keeps Cancel/Add on one row, with actionable feedback beside the actions.
The preview owns selection identity; do not duplicate its record title in the footer.
Editing initializes that preview once from the exact saved link navigation and
parent generation. Clearing or changing direction/scope must not restore it. Changing
either clears the candidate with a short
explanation while retaining target filters. An untouched edit retains its exact
embedded selection. The parent descriptor carries static filters, saved-list
membership and enclosing picker scope. Parent text, Similar, ranking and paging
apply to Search results rather than picker eligibility. Keep the addressed editing clause in its original
Boolean position. An unconfigured link uses an addressed true placeholder only
for discovery; the backend owns self-exclusion and eligibility. Show the backend's
all-entry explanation for unsupported OR/compound-NOT contexts or incomplete drafts.
Do not prune Boolean wrappers or silently omit unfinished siblings to manufacture
an executable context. Do not filter targets by the parent's record kind or iterate
visible parent result rows. Contextual counts use the same connected descriptor as
results, subject to ordinary count availability for the picker's own search.

For a picker opening, retain the fixed frame and show controls/results together
when metadata and initial data are ready; delay loading feedback through the
shared LoadingStatus. Once initialized, keep search and filters available during
refreshes. Retain the backend's scope classification independently of result rows
when direction, link scope or target criteria change. Invalidate that retained
classification when the static parent context or artifact generation changes;
a pending page must not temporarily imply a connected corpus. If the parent generation changes, offer Close picker and explain that
the parent results must be refreshed before reopening; retrying the unchanged
parent descriptor cannot recover it.
