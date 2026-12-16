# Atlas product color system

Atlas uses brass for main actions on parchment and warm ink. Light mode retains
the oxblood wordmark and sage links. Dark mode retains the brass wordmark and
links. System appearance resolves to one of these two themes.

## Choosing a role

Decide what the control does before picking its props. Reuse or extend its
shared owner. Keep typography, geometry and behavior consistent between themes.

| Intent                                       | Use                                                                                                                                                | Example or boundary                                                                                                                                       |
| -------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Start or commit a task                       | Ant `<Button type="primary">` with an explicit verb                                                                                                | New list, Save and Create list use brass. Keep Cancel neutral.                                                                                            |
| Delete, discard or end something             | Quiet danger opener and solid danger final action through `DangerActionButton`, `useConfirmDangerAction` or the existing `AtlasModal` discard flow | Delete list keeps safe focus, retry and dismissal. A form changing from Save to End now must change role too. A routine confirmation stays brass.         |
| Show the current route or tab                | Menu selected keys, `TopbarDropdown` active state or Ant Tabs                                                                                      | One underline. Hover and an expanded menu can coexist with the current route.                                                                             |
| Identify the current row                     | Dropdown `menu.selectedKeys`, `reference-result--selected` or shared table selection                                                               | Normal text, tint and leading bar. Hover keeps the bar.                                                                                                   |
| Indicate a committed filter                  | Use `ChoicePicker` through the filter owner. Pass an explicit `applied` from committed criteria if `selected` can include drafts.                  | Kind stays marked beside hovered Rarity. Draft edits only count on commit. Clearing the last criterion removes the edge. Keep polarity in the chip.       |
| Select a mode or category                    | Segmented, Radio or `variant="outlined"` with `color={selected ? "primary" : "default"}` and the proper accessible state                           | See `ProgressionFinder` and `RollModeControl`. A solid button would look like a command.                                                                  |
| Spend a finite turn resource                 | Reuse `EncounterTurnResources` and its `encounter-resource-slot` treatment                                                                         | Available slots stay filled, spent slots outlined. Preserve the glyph and Spend/Restore labels. Do not copy this treatment to arbitrary pressed controls. |
| Inspect a participant or move keyboard focus | Neutral inspection outline and blue `--focus` ring                                                                                                 | The current turn keeps its bar under inspection. Inset the ring where an ancestor clips it. Preserve graph selection under keyboard focus.                |

Author roles in `src/shared/theme/themeDefinitions.ts` and project them through
`atlasTheme.ts`. Both the desktop tab host and AtlasLayout use
`atlasControlDefaults` for Ant controls and popups. `src/styles/theme.css` owns
the light startup mirror and shared states that need semantic slots. Keep
`action` and `destructive` fills with their own text and edge. Use normal text
for an icon, `--selection-text` for selected ink and `--link` for a link.
Avoid direct `token.colorPrimary` ink and feature-local palettes.

Keep exceptions narrow and test their meaning. Spell rank uses the record-kind
badge on its trigger. Recovery checkboxes indicate inclusion without assigning
the current turn to every selected row. Keep motion and popup host overrides
independent of color.

## Active dark palette and retained references

The product default is **Ink + Bright**. These values are semantic anchors; they
are projected through `atlasTheme.ts` rather than used directly by features.

| Ink neutral role | Value     |
| ---------------- | --------- |
| Shell            | `#090908` |
| Background       | `#0E0D0C` |
| Surface          | `#151311` |
| Elevated         | `#1B1815` |
| Subtle           | `#221D19` |
| Separator        | `#342C25` |
| Border           | `#897967` |

| Bright text role | Value     |
| ---------------- | --------- |
| Primary text     | `#F7F1E7` |
| Muted text       | `#B8AFA1` |

The product exposes one dark palette. Retain the following earlier anchors only
as historical developer references; they are not runtime tokens or selectable
themes. Prior Standard Umber records the original neutral ramp, whose border
predates the current 3:1 control-boundary requirement. Exploratory palettes do
not need permanent documentation unless they are deliberately accepted for
possible reuse.

| Standard Umber neutral role | Value     |
| --------------------------- | --------- |
| Shell                       | `#111110` |
| Background                  | `#171615` |
| Surface                     | `#211F1C` |
| Elevated                    | `#28241F` |
| Subtle                      | `#302A23` |
| Separator                   | `#4A4136` |
| Border                      | `#5C5144` |

| Warm text role | Value     |
| -------------- | --------- |
| Primary text   | `#F3E9D7` |
| Muted text     | `#C4B6A1` |

When changing the product palette, update the active anchors in
`themeDefinitions.ts` and this section together. A future experiment may start
from either retained direction without changing semantic accents such as brass,
rarity, status or HP colors, but should not add runtime alternatives until the
product requires a user-selectable theme.

## Semantic color

HP is independent of the brand palette. Healthy is green, wounded is amber,
critical is red, and temporary HP is sage in light appearance and parchment in
dark appearance. The missing-HP track keeps at least 3:1 contrast with every fill.

Rarity follows familiar game semantics and is visible for every known rarity:
neutral common, lighter copper uncommon, oxblood rare and purple unique. Unknown
rarities remain neutral rather than inheriting a misleading known-rarity color.

Keep supplied light and dark anchors intact. Add new generic component states via
Ant component or global tokens, and add product-specific roles to the theme
definition. Do not introduce raw color literals in feature components or CSS.

Menu and Tabs receive colors from shared tokens. The shell owns one route
marker across horizontal Menu and TopbarDropdown in `shell.css`. Ant's bar also
marks hover in light mode and disappears in dark mode. Preserve the full wordmark.

Filter polarity is semantic rather than a variation of the primary action color.
Included choices use the sage accent role and excluded choices use the error
oxblood role. Open picker rows use their full semantic color set. Closed applied
chips share a neutral surface and carry polarity through their +/- markers.

The primary search filter region does not introduce a separate tinted surface.
Context bars use the content surface in both appearances, with rules providing
separation from the workbench below. The shared surface keeps the context region
and panes visually continuous; the top-level shell carries the distinct page
chrome. Selected results use normal text on a tint with a leading accent.
Table headers retain a neutral content surface and separators.

## Brand and typography

The header pairs the full `PF2e Atlas` wordmark in bundled Lora with the shared
sans-serif interface typography. `--wordmark-font` owns that narrow brand role;
do not apply it to navigation, headings, controls or reference content. The
wordmark remains visible at every supported width.

The header and browser-tab icons share a four-point ring compass around an
enlarged faceted d20. The inline header mark takes its colors from the
`brand.mark` palette. The resolved application appearance selects the matching
light or dark favicon SVG.

Pathfinder action glyphs in reference content use the surrounding body-text
color. Glyphs in available resource slots inherit their resource foreground.

## Validation

- Run `npm --prefix web/atlas-ui run check:styles` and the focused theme tests.
  Check both projections, light fallback and desktop startup when affected.
- Exercise the affected component in light and dark with a selected item and a
  hovered peer, keyboard focus, press, disabled and pending states as applicable.
  Check touch, popups and appearance switches with an open draft. Record owner,
  cases, widths, inputs and exceptions.
- Measure settled rendered colors. Require 4.5:1 for enabled text, 7:1 for reading
  text and 3:1 for essential boundaries, focus, selection and meaningful glyphs.
  Inspect overlapping states and clipping visually. Verify mark and favicon at
  actual size. Keep visual acceptance separate from automated checks.
- Update both browser suites (`test:e2e` and `test:devices`) for shared roles. See
  [validation](../../../docs/development/validation.md) for run selection.

## Selected controls and interaction contrast

Radio button choices use the complete selection surface/text/border set. The
radio label semantic slot supplies readable ink while the ordinary radio glyph
retains its primary fill and contrasting dot. Disabled states keep Ant's styling.
Quiet primary outlined/filled buttons use the selection pair; text buttons use it
when hovered or pressed, while native link buttons use link ink on transparent
surfaces. Solid action buttons keep their action fill/foreground pair. Tabs and
segmented controls retain their existing readable component tokens.

Contrast checks cover actual text/background pairs in both appearances, including
hover and pressed states after color transitions finish. Mid-transition samples
can conceal an unreadable final state. The shared browser regression also checks
radio buttons, tabs, segmented choices and outlined-button interaction states on
real product surfaces.
