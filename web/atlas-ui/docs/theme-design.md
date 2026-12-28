# Atlas product color system

Use brass for committing actions, Sealing wax for destructive confirmations
and warm neutrals for reading. System resolves to light or dark.

## Choosing a role

Decide what the control does before picking its props. Reuse or extend its
shared owner. Keep typography, geometry and behavior consistent between themes.

| Intent                                       | Use                                                                                                                                                | Example or boundary                                                                                                                                          |
| -------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Start or commit a task                       | Ant `<Button type="primary">` with an explicit verb                                                                                                | New list, Save and Create list use brass. Keep Cancel neutral.                                                                                               |
| Delete, discard or end something             | Quiet danger opener and solid danger final action through `DangerActionButton`, `useConfirmDangerAction` or the existing `AtlasModal` discard flow | Delete list keeps safe focus, retry and dismissal. A form changing from Save to End now must change role too. A routine confirmation stays brass.            |
| Show the current route or tab                | Menu selected keys, `TopbarDropdown` active state or Ant Tabs                                                                                      | One underline. Hover and an expanded menu can coexist with the current route.                                                                                |
| Identify the current row                     | Dropdown `menu.selectedKeys`, `reference-result--selected` or shared table selection                                                               | Normal text, tint and leading bar. Hover keeps the bar.                                                                                                      |
| Indicate a committed filter                  | Use `ChoicePicker` through the filter owner. Pass an explicit `applied` from committed criteria if `selected` can include drafts.                  | Kind stays marked beside hovered Rarity. Draft edits only count on commit. Clearing the last criterion removes the edge. Keep polarity in the chip.          |
| Switch between views                         | Ant `Segmented` inherits Neutral raised through the root provider                                                                                  | List/Graph, At level/Up to and Write/Preview keep a neutral edge and lift. Keep icons and text the same size during motion. Never add a local selected fill. |
| Select a category or criterion               | Keep the existing menu, tab, radio, or outlined choice and its accessible state                                                                    | Progression category index, mobile Select and RollModeControl keep their own semantics.                                                                      |
| Introduce a principal title                  | Use DirectoryHeader, DocumentIdentityHeader or a titled AtlasModal form                                                                            | Fine rules adds one Lora title and a brass rule with a diamond. No title stripe. Skip nested headings, compact confirmations, graph nodes and toolbars.      |
| Link to a definition                         | Use TraitBadge and ReferenceHelpLink with the supplied destination                                                                                 | Linked and static traits share one container. Only the linked name carries the solid underline. Dotted underlines open context help.                         |
| Spend a finite turn resource                 | Reuse `EncounterTurnResources` and its `encounter-resource-slot` treatment                                                                         | Available slots stay filled, spent slots outlined. Preserve the glyph and Spend/Restore labels. Do not copy this treatment to arbitrary pressed controls.    |
| Inspect a participant or move keyboard focus | Neutral inspection outline and blue `--focus` ring                                                                                                 | The current turn keeps its bar under inspection. Inset the ring where an ancestor clips it. Preserve graph selection under keyboard focus.                   |

Use `AtlasLink` or `Typography.Link` for links in paragraphs, alerts and status
messages. The shared rule in `theme.css` underlines inline links at rest, including
links in Markdown. Check the underline before hovering. Keep navigation rows,
button links and compact directories distinct from prose.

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

## Shared palette

Both appearances draw from the same three scales, ordered light to dark.
Only `themeDefinitions.ts` uses their indices. For a new raised surface, reuse
`--panel-elevated`. If a role is missing, map it to existing stops in each
appearance. A new stop needs evidence of a gap at the point of use, contrast
checks for both schemes, an inventory update in `scripts/style-roles.mjs`
and this guide.

- **Neutral** N0 `#FFFDF7`, N1 `#FAF5EA`, N2 `#EFE5D4`, N3 `#DACBB4`, N4 `#C1B39E`, N5 `#958674`, N6 `#7C6B57`, N7 `#615345`, N8 `#463B32`, N9 `#332B25`, N10 `#28211D`, N11 `#1D1916`, N12 `#12100E`, N13 `#0A0908`.
- **Brass** B0 `#E7CF9F`, B1 `#D6BA86`, B2 `#CBA65F`, B3 `#B78D48`, B4 `#866124`, B5 `#654513`.
- **Sealing wax** O0 `#F7E0D8`, O1 `#DB997A`, O2 `#B0412C`, O3 `#9D3023`, O4 `#771D19`, O5 `#581816`, O6 `#432019`.

| Role                           | Light | Dark |
| ------------------------------ | ----- | ---- |
| Shell                          | N2    | N13  |
| Canvas                         | N2    | N12  |
| Reading panel                  | N1    | N11  |
| Raised surface                 | N0    | N10  |
| Subtle surface                 | N2    | N9   |
| Separator                      | N3    | N8   |
| Body and link ink              | N10   | N1   |
| Secondary text and field hints | N7    | N4   |
| Comparison prose on panel      | N6    | N5   |
| Dim badge text                 | N7    | N4   |
| Wordmark and compass ring      | O4    | B1   |
| Principal heading              | O4    | N1   |
| Fine rule and diamond          | B3    | B2   |
| Link underline                 | O4    | B1   |
| Field and segment edge         | N6    | N5   |
| Neutral trait surface          | N2    | N9   |
| Neutral trait edge             | N3    | N7   |
| Segment track                  | N2    | N12  |
| Raised selection               | N0    | N9   |
| Segment hover                  | N3    | N10  |
| Selection tint                 | O0    | O6   |
| Selection marker               | O4    | O1   |
| Selection text                 | N10   | N1   |
| Hover on ordinary rows         | N2    | N9   |
| Brass button                   | B2    | B1   |
| Brass hover                    | B1    | B0   |
| Brass pressed                  | B3    | B2   |
| Brass ink                      | N10   | N10  |
| Brass edge                     | B4    | B1   |
| Final destructive button       | O4    | O3   |
| Destructive hover              | O3    | O2   |
| Destructive pressed            | O5    | O4   |
| Destructive ink                | N0    | N0   |
| Destructive edge               | O5    | O1   |
| Turn resource fill             | B5    | B1   |
| Turn resource ink              | N0    | N10  |
| Inspection                     | N6    | N5   |
| Tooltip surface                | N10   | N13  |
| Tooltip text                   | N0    | N1   |
| Common rarity fill             | N2    | N9   |
| Common rarity ink              | N7    | N4   |
| Common rarity edge             | N6    | N5   |
| Missing HP                     | N2    | N9   |
| Kind and rank fill             | N2    | N9   |
| Kind and rank edge             | N6    | N5   |
| Kind and rank label            | N10   | N1   |
| Route marker                   | O4    | B1   |
| Pressed neutral                | N3    | N8   |
| Active control accent          | O4    | B1   |
| Compass light                  | N0    | N1   |
| Compass shade                  | N3    | B1   |
| Compass outline                | O5    | B2   |
| Die rim                        | O4    | O5   |
| Die backing                    | N2    | N3   |

The selected hover surface adds 6% body ink to the selection tint and resolves
to an opaque color for sticky cells. The checked glyph uses N0 or N10 against
the control accent. Keep tooltip ink separate. The scrim and shadow use the
same neutral stops with alpha. Shared aliases describe intent even where
the current colors coincide.

### Functional accents

These are the exceptions outside the scales. Keep the game value, icon,
wording and accessible name available independently of color.

| Intent                                     | Light                       | Dark                        |
| ------------------------------------------ | --------------------------- | --------------------------- |
| Focus                                      | #185A83                     | #93CFEE                     |
| Success and inclusion (text / fill / edge) | #385C36 / #E9EFDE / #537649 | #B6CD9F / #273126 / #82AA73 |
| Information                                | #345C65 / #E5EEEB / #4E7078 | #A3C9CD / #233235 / #7CAEB7 |
| Unique                                     | #63377D / #ECE0F2 / #855F97 | #D2AFE8 / #35283D / #A17EBE |
| Healthy / bloodied / critical HP           | #327942 / #AC6108 / O2      | #75B475 / #E39B36 / #EB7059 |
| Temporary HP                               | #74877D                     | #A39784                     |

Use `--focus` for keyboard focus and `--selection-border` for a persistent
selection. A selected Progression node keeps its Sealing wax fill. Keyboard
focus replaces the wax edge with one inset blue ring. Restore the wax edge
when focus moves away.

Use `HitPointMeter` for HP and shields. Keep Vivid fills, a 1px neutral edge
at every value, and solid neutral temporary HP with a 2px panel divider.
Keep `--hp-temp` opaque to preserve contrast against missing HP, especially
in light mode. Keep the explicit bonus number. Check
empty, partial, full and single-point bonus states. The XP meter uses its own
low, moderate and high roles (success ink, warning ink, then O3 or #EB7059).
Only the projected XP addition uses stripes.

Common, Uncommon, Rare and Unique keep their labels. Warning and Uncommon use
brass, error, exclusion and Rare use Sealing wax. Open picker rows use their
full polarity colors. Closed chips stay neutral with +/− markers. Dice retain
the selection tint and control accent for the edge and shading. Discarded dice
use a strike and muted digits on a neutral surface.

The shell owns a single route marker across Menu and TopbarDropdown.
Context bars and table headers use the reading panel. Preserve the selected
row's leading bar under hover, inspection and keyboard focus.

## Brand and typography

The header pairs the full `PF2e Atlas` wordmark in bundled Lora with the shared
sans-serif interface typography. `--wordmark-font` owns that narrow brand role;
do not apply it to navigation, headings, controls or reference content. The
wordmark remains visible at every supported width.

The header and browser-tab icons share a four-point ring compass around an
enlarged faceted d20. The inline header mark takes its colors from the
`brand.mark` palette. The title uses its own `--title-font` and `--title-text` roles. Keep `atlas-title-row` on the principal row and `atlas-title` on its heading. The resolved application appearance selects the matching
light or dark favicon SVG.

Pathfinder action glyphs in reference content use the surrounding body-text
color. Glyphs in available resource slots inherit their resource foreground.

## Validation

- Run `npm --prefix web/atlas-ui run check:styles` and the focused theme tests with
  `npm --prefix web/atlas-ui test -- themeDefinitions.test.ts`.
  Check both projections, light fallback and desktop startup when affected.
- Exercise the affected component in light and dark with a selected item and a
  hovered peer, keyboard focus, press, disabled and pending states as applicable.
  Check touch, popups and appearance switches with an open draft. Record owner,
  cases, widths, inputs and exceptions even when only changing props.
  For Segmented changes, check the moving thumb, keyboard ring, forced colors and a hidden editor
  becoming visible. Pair the Markdown editor’s disabled motion with
  `atlas-segmented--instant` so its checked label paints on the first frame.
  Keep motion and sizing overrides independent of color.
- Measure settled rendered colors. Require 4.5:1 for enabled text, 7:1 for normal trait labels and reading
  text and 3:1 for essential boundaries, focus, selection and meaningful glyphs.
  Inspect overlapping states and clipping visually. For branding changes, verify mark and favicon at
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
segmented controls use separate component tokens. Save uses brass. When the same form changes to End now, use the final danger action and keep Cancel available.

Contrast checks cover actual text/background pairs in both appearances, including
hover and pressed states after color transitions finish. Mid-transition samples
can conceal an unreadable final state. The shared browser regression also checks
radio buttons, tabs, segmented choices and outlined-button interaction states on
real product surfaces.
