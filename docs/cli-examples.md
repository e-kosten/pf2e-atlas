# PF2e Atlas CLI examples

These examples assume you have run `atlas setup`. Run setup after installation
and after upgrading Atlas. Commands normally print text for reading; add `--json`
when passing results to a script or agent. To use a different workspace, add
`--index /path/to/workspace.sqlite` to each command that reads or changes it.

## Exact lookup and reading

Find an entry by name, then read it using the returned `pack:id` key:

```bash
atlas record resolve 'Treat Wounds' --pack-name actionspf2e
atlas record get actionspf2e:1kGNdIIhuglAjIp9
```

Names and verified aliases can resolve to more than one entry. Choose the intended
result and use its key for later commands. Treat Wounds has kind `action`. Use `--kind general_feat` to select the general feat named Shield Block when a class feature shares its name.

Choose how much to read, or request several entries as JSON:

```bash
atlas record resolve 'Shield Block' --kind general_feat --alternatives 5 --json
atlas record get equipment-srd:s1vB3HdXjMigYAnY --detail full
atlas record get actionspf2e:1kGNdIIhuglAjIp9 equipment-srd:s1vB3HdXjMigYAnY --json
```

Detail levels are `summary`, `standard` (the default), and `full`. Full includes
supported entries contained in the record, such as a creature's spells or journal
pages. It does not open every linked record. For a spell, `record get SPELL_KEY
--rank 5` previews its facts at that rank without spending resources; a creature's
included spells keep their own casting details.

For a single-page journal, standard detail reads the page inline. For example,
`atlas record get criticaldeck:Toz2ZIpy7N4pDmyi` shows all four outcomes.
Multi-page journals such as Ancestries show their page titles grouped in Foundry
order. Read a specific page using its navigation address.

Use the same detail options with `--json`. Standard returns readable rules
and facts with a source and a reusable address. Summary returns identity. Full
includes the detailed semantic facts and prepared fields. Select a specific
question with repeatable sections:

```bash
atlas record get PACK:ID --section defenses --section strikes --json
```

Sections also include rules, abilities and spellcasting. Creature references
lead with combat statistics. A unique name from `record resolve` gives its
selected key even with `--alternatives 0`. Use that key, or open the exact
[returned navigation](#inspect-a-matching-passage). For the checked source
record, see [source data](#inspect-source-data).

## Search and browse

```bash
atlas search 'walk through walls' --kind spell --limit 8
atlas search 'masked spirit' --kind creature --limit 8
atlas search 'healing spell' --kind spell --where 'level <= 2' --page 2 --limit 10
atlas search --kind all_equipment --rarity uncommon --limit 20
atlas search --kind creature --trait undead --where 'defenses.hp.maximum >= 80'
```

Choose a Kind group to search all its children, or use the specific type shown on a result.
`all_spells` includes `cantrip`, `focus_spell`, `spell`, and `ritual`. Use
`--kind cantrip` to browse cantrips, including focus cantrips. Use
`--kind focus_spell` to browse focus spells such as Lay on Hands. Repeat
`--kind` with both `spell` and `focus_spell` to recover the previous Spell
selection. `all_equipment` includes
`weapon`, `container`, and `general_equipment`. Journal packs are children of
`journal`.
Use the current workspace to find available packs and their counts.

```bash
atlas filters fields --field kind
atlas filters values --field kind --text journal --json
atlas search Champion --kind journal_pack/journals --json
```

For an exact journal page title, the result includes
`exact_journal_pages.pages[].navigation`. Pass the chosen navigation object to
`atlas record get --navigation` to open that page. The journal’s record key
opens its outline.

Omitting query text browses eligible records alphabetically. Repeated `--kind`,
`--pack-name`, and `--rarity` values accept alternatives; repeated `--trait` flags
require every listed trait. Those constraints combine with `--where`.

A creature can match because of text in one of its abilities or spells. Results
identify the matching passage while keeping the creature as the result. Search by
meaning returns a limited set of Top matches; its counts do not describe every
entry that might fit the idea. See [matching passages](#inspect-a-matching-passage)
to open the exact text from JSON results.

## Compare search profiles and ranking

The [search guide](search.md) explains the browser settings. To compare models,
prepare both once (this may download files and take time to process the content):

```bash
atlas setup --search-profile bge-base --search-profile embeddinggemma
```

Then compare without rebuilding:

```bash
atlas search 'masked spirit' --kind creature --search-profile bge-base --json
atlas search 'masked spirit' --kind creature --search-profile embeddinggemma --json
atlas search 'harrowkin' --ranking score --json
atlas search 'harrowkin' --ranking rrf --json
atlas search 'harrowkin' --retrieval fts --json
atlas search 'masked spirit' --retrieval vector --json
```

The default combines keyword and meaning-based matches (`hybrid`) using
score-based ranking. `--ranking rrf` combines those matches by their rank instead.
Ranking options affect hybrid text search; `--retrieval fts` uses keyword search
and `--retrieval vector` searches by meaning alone.

Keyword search covers names, verified aliases, indexed terms, names of contained
entries and named definitions. Meaning-based search covers selected descriptions
and other prose, including text in contained entries. Scores help order matches;
they are not probabilities.

Record Similar defaults to Passage matches. Try `--method baseline` for Name and
identity, or `--method content-average` to compare selected content as a whole.
Start Similar from a record. If its name is ambiguous, resolve it first and use
the returned key. Filters apply to the results. For a trait such as agile, use
`atlas record definition trait:agile` to read its rules or `atlas search --trait agile`
to find records with that trait.

```bash
atlas similar 'Dirge of Doom' --kind cantrip --search-profile embeddinggemma --limit 8
atlas search 'forest guardian' --search-content core
atlas similar 'Lich' --sections core --search-content all
atlas similar 'Brown Mold' --list-parts --sections core --json
atlas search 'healing' --kind all_spells --sort level_asc
atlas search --kind all_equipment --sort level_desc --sort unit_price_asc
atlas search --kind creature --sort random --seed 42
```

Use `--list-parts` to inspect selectable sections. All and Core include the name
and basic details; Core selects the main sections for each type of entry. A
retained random seed keeps ordering consistent between pages; omit `--seed` to
generate one. See [model selection details](#search-model-selection) for defaults,
missing model files and keyword-only setup.

To find backgrounds that offer Medicine and can give a Charisma boost, group the
two boost alternatives.

```bash
atlas search --kind background --where '"medicine" in background.skill_training && ("cha" in background.restricted_attribute_boosts || background.has_free_attribute_boost == true)'
```

## Discover filters

List available fields, inspect a field, or find values to filter by:

```bash
atlas filters fields
atlas filters fields --group movement --json
atlas filters fields --text 'maximum hp' --json
atlas filters fields --field defenses.hp.maximum --json
atlas filters values --field traits --kind spell --text fire --limit 20 --offset 0 --json
```

Discovery shows supported field names, types, units and examples. Use those names
in `--where` expressions instead of guessing paths. Use one `exists` expression
when several requirements must match the same ability, spell or other contained
entry. See [collection expressions](#collection-expressions) for examples and
[discovery details](#filter-discovery-details) for counts and scripting options.

### Filter spells

```bash
atlas search --kind all_spells --where '"will" in spell.recorded_defenses && "occult" in spell.traditions && spell.rank <= 2'
atlas search --kind all_spells --where '"one_action" in spell.cast_actions || "two_actions" in spell.cast_actions'
atlas search --kind all_spells --where '"no_save" in spell.saving_throws'
atlas search --kind all_spells --where 'spell.deals_damage == true && "fire" in spell.damage_types'
atlas search --kind all_spells --where 'spell.duration.minutes >= 10 && spell.sustained == false'
```

Use `atlas filters fields --group spells` to discover choices and units. For an
explicit upper limit, use a field such as `spell.maximum_duration.minutes`.
`spell.duration.kind` selects named choices such as `unlimited` and
`until_daily_preparations`. Existing predicates such as `spell.duration_text`
and `spell.damage.exists(...)` still read the authored base spell fields.

## Read definitions

Discover trait tokens for filtering with `atlas filters values --field traits`.
When a value has a definition key, copy it into `atlas record definition`.

```bash
atlas filters values --field traits --text deadly
atlas record definition trait:deadly-d8
```

## Find possible benefits

```sh
atlas search --kind ancestry_feat --where 'proficiency_grants.exists(g, g.subject == "deception" && g.rank == "expert")'
atlas search --where 'proficiency_grants.exists(g, g.subject == "deception" && g.timing == "acquisition")'
atlas search --kind ancestry_feat --where 'proficiency_grants.exists(g, g.subject == "deception" && g.earliest_level <= 9)'
atlas search --where 'progression_effects.exists(e, e.target == "darkvision" && e.operation == "grant")'
atlas record progression 'Expert Longevity' --direction outgoing-connections --json
atlas record progression 'Haunting Memories' --direction outgoing-connections --json
atlas record progression 'Skill Mastery' --direction outgoing-connections --json
atlas record progression 'Golden League Xun Dedication' --direction outgoing-connections --json
```

**Level / Rank** filters the record. **Timing** describes an opportunity
under its stated conditions. **When acquired** uses the acquisition trigger.
**At level**, **By level** and **After level** compare the earliest supported
character level with `==`, `<=` and `>`. A missing level fails these comparisons.
For example, Twilight Talon Dedication is level 4. Its daily Lore choice
can reach Expert when Espionage Lore reaches Master at level 7, then Master
when Espionage Lore reaches Legendary at level 15. The daily benefit lasts
until the next preparations. **Duration** filters that last part. Existing `g.level` filters still test the explicit stage printed in the
rule, shown as **Explicit stage level**.

Use one `exists` clause to require a subject, rank and duration on the same
outcome. Use `g.rank >= "expert"` for Expert or better. The usual Search
result shape is unchanged. Open the provider’s Progression connections for
conditions and timing.

For an effect route, read `route.outcome.selection` and
`route.outcome.effect`. The effect's `kind` distinguishes `proficiency`,
`advancement` and `receive`. A focused proficiency keeps its rank, change,
prior-rank conditions and lifetime in `effect.value`. An increase to Trained
starts at Untrained. A rank floor can apply to several starting ranks.

Check `route.outcome.condition` for a conditional advancement. For example,
Nocturnal Senses requires low-light vision while raging. The route's notes
give the readable restriction.

An unknown duration cannot establish permanent training.
For a temporary proficiency, check `lifetime.expires`, `prohibited` and
`permission` together. Haunting Memories bars use for permanent options
while allowing the paired temporary skill feat. An empty prohibition list
means Atlas found no explicit bar. It does not establish eligibility.

Skill Mastery increases one skill from Expert to Master and another
from Trained to Expert. Both effects use `increase_one`. A choice that
sets a minimum rank uses `grant_minimum`, even when it checks a prior rank.

Read `route.outcome.timing` for the trigger and earliest supported level. An unknown earliest level is `null`. The nightly JSON keeps grouping and headings
under `route.outcome.presentation`. Use `heading.kind` and `reverse_heading.kind`
to group rows and their `label` fields for display.
Read the optional summary on the provider grant. The former nullable
route presentation summary has been removed. Other route types have no outcome.
The route’s `notes` explain the conditions in words. A connection ID identifies a witness within that reference
generation. Use the record key or subject link to return after a refresh.

## Explore feat progression

```bash
atlas record progression 'Medic Dedication'
atlas record progression 'Enhanced Familiar' --json
atlas record progression 'Battle Medicine' --direction required-by --json
atlas record progression 'Medic Dedication' --direction prerequisites
atlas record progression 'Medic Dedication' --direction pool --pool archetype-feats
atlas record progression 'Wrestler Dedication' --direction pool --pool archetype-feats --json --include-entry-requirements
atlas record progression 'Elven Lore' --direction available-through
atlas record progression Dwarf --direction outgoing-connections
atlas record progression 'Battle Medicine' --direction incoming-connections --json
atlas record progression 'Inventor Dedication' --direction pool --pool fixed-grants
atlas record progression 'Raging Intimidation' --direction outgoing-connections
atlas record progression 'Willowshore Urchin' --direction outgoing-connections --json
atlas record progression Clown --direction outgoing-connections --json
atlas record progression 'Captivator Dedication' --direction outgoing-connections
atlas record progression 'Memory of Skill' --direction outgoing-connections --json
atlas record progression 'Catfolk Lore' --direction outgoing-connections --json
atlas record progression 'Wild Hunter Dedication' --direction outgoing-connections
atlas record progression 'Wizard Dedication' --direction outgoing-connections --json
```

The overview shows prerequisites, direct dependents, routes to the selected record,
and up to one page of its first access pool. Open additional pools with the commands
in the overview. An entry can appear as both a direct dependent and an access
offering, with different evidence in each section. For compact provider summaries,
open the provider to read its prerequisites. The incoming and outgoing connection
previews link to the first page of the corresponding connection routes. Those
routes cover access, grants, and named-record connections. Access rows show the
extra requirements for the stated route. For example, Inventor Dedication grants
Inventor with its usual prerequisite waived, and Raging Intimidation shows when
it grants Intimidating Glare. Open the destination's prerequisite read for its full
normal requirement tree.

For Captivator, compare the results for Deception and Diplomacy at your
current rank. Memory of Skill instead lets you increase one skill temporarily.
In nightly connection JSON, each item in `page.grants` describes one grant.
Follow `grant.steps` in order. Each step has timing and one or more effects.
If present, `step.option` selects an alternative in `grant.choice.options`.
Read its `picks`, `distinct` and `slots` together. The step's `slot` points
into that alternative. A fixed award requires no pick. A prompt referenced
by several awards has the same producer number within that provider.
Look up its definition in `page.prompts` by provider key and producer number.
A focused proficiency includes `outcome.rank_context` for its grant key,
alternative, availability and any earlier pick.

Golden League Xun Dedication offers two of four listed skills. If you’re
already an expert in the listed skills, you can choose two other trained
skills. A `replacement.scope` of `whole` means the two picks must come from
the same alternative. For Android Lore, `affected` means the replacement
applies only to the skill you would automatically learn. Keep the other award.

For Catfolk Lore, look for the Catfolk Lore subject. Its initial training is a
minimum. The increases at levels 3, 7 and 15 apply to that same Lore skill.

Wild Hunter Dedication grants Hunting Lore through Additional Lore.
Taking the dedication at level 8 gives you Master immediately and Legendary
at level 15. In JSON, `grant.inherited_from` identifies the source record.
The `inheritance` object supplies the source link and the earlier routes
covered by the displayed rank. A scheduled route shows the earliest level
this provider can supply the rank. Its effect retains the original threshold.
Use `grant.steps` for the full schedule.

Wizard Dedication trains you in Arcana. If you already have that training,
you can choose a different skill. The substitute still depends on Arcana,
even if you found the dedication through Deception.

Bard Dedication grants Performance and Occultism. Each skill you already
know can give you a replacement. In JSON, follow the original subject in
each replacement slot’s `availability` test. Two routes to the same substitute
can have different conditions.

Armor Proficiency checks your armor training when you take the feat.
The level 13 benefit advances that same armor category. Read `eligibility`
on the rank separately from `condition` on its step or focused outcome.

For Skill Mastery, one trained skill becomes expert and a different expert
skill becomes master. Both picks belong to the same alternative.

The grant's `destinations` and table cells reference route IDs in `page.links`.
An open choice can have no direct links. Count it once when paging forward.
Use the returned `next_args` instead of computing offsets from the number of links.

To find ways to get a familiar, run the Enhanced Familiar example above.
The record’s `companion_acquisition` directory groups options by provider.
Each connection shows the immediate provider in `companion_provider`.
Follow that record to see its upstream choices. For the full path in the
directory, start at the first item in `routes[].steps`. Each later step’s
`incoming.kind` tells you how to reach it. The `terminal` edge leads to the
provider’s `record`. A `special_choice` carries its own selection level. For
example, Leshy Familiar has ordinary paths and a Pathfinder Society option.

For JSON access rows, the default `requirements.kind` is `omitted`. Add
`--include-entry-requirements` to overview, pool or available-through reads
to get the displayed record’s ordinary tree and matching paths alongside
the route answer. On a reverse page this is the provider’s tree. The
`included` result can have an empty `tree` or no matching witnesses.
Pool entries are under `page.entries`, including ancestry pools. Follow
`next_args` to retain the detail setting and generation.

In JSON, inspect each entry’s `routes` array. Use each occurrence’s `id`
to distinguish offers within the returned reference generation. Read
`printed_level` for the feat’s own level. If `route_level.kind` is
`printed`, the route uses that value. For `offered`, `granted` and `required`,
read `route_level.level`. An absent `route_level` supplies no separate
grouping level. For example, Chelaxian Scion Dedication offers Knowledge
is Power at level 4 through Leroung and at level 8 through Charthagnion.
The feat itself is level 6. Each offer has its own notes and evidence and
can link to a specific passage.

For example, Dendrologist grants Terrain Expertise once. Both declarations
appear in `evidence`. The choices in `award.receipt.declaration.choices` include
a literal `forest` for
the `terrain` flag. A `from_choice` selection identifies the producing rule
and its candidate values. For Clown, the literal value `comedy` tells you
which performance the background grants. It makes no promise about whether
Foundry can apply that selection automatically.

A `chosen_lore` selection uses the player's Lore subcategory. A
`kinetic_element` selection identifies the prompt that chooses one of the
character's kinetic elements. For `unresolved`, follow the rule evidence.
The `allow_duplicate` flag describes automation and cannot by itself tell
you how many awards the source grants.

Read `award.condition` for the trigger and `award.timing` for when the
award applies. A receipt that depends on a prior choice includes `earlier`. For example, Lantern Surki grants Lantern Beam while the
`evolution` option with value `lantern-beam` is selected. Lantern Strobe
has its own evolution. The two references have different occurrence paths
within one source section.

Read `qualification.route_requirements` for the route alone. When taking the
provider normally, use `normal_entry` if present. It appears only when that
changes the result. An omitted qualification means the read skipped this step.

For example, a Fighter gets Bravery at level 3, before Resounding Bravery at
level 8. The Fighter offer can therefore show `normal_entry.kind` as
`covered` while the feat still lists Bravery. Follow `entry_evidence` on the
qualification for the original clause path, supporting record, level and
source field. A `prior_companion_grant` explains how a Witch can get a
familiar. Enhanced Familiar still requires you to have one.

| Result | How to read it |
| --- | --- |
| `covered` | The route leaves no additional prerequisites. |
| `waived` | An explicit exception waives the usual prerequisites. |
| `required` | Show the remaining requirements, keeping groups of alternatives together. |
| `conditional` | The source leaves applicability unstated. Keep these clauses separate from mandatory requirements. |
| `incomplete` | Part of the wording is missing. The `disposition` tells you whether the group is applicable or conditional. |

Follow `body.children` on an `all_of` or `any_of` group. A leaf with `body.kind` set to `authored_text` has readable wording in `label`,
such as “a bloodline that corresponds with a creature trait”. A leaf with
`body.kind` set to `unavailable` lacks intact wording. Mechanical leaves carry
typed facts. Each leaf retains its clause path and source location.

For declared grants, `award.receipt.declaration` contains Foundry automation
flags and evaluation timing when a declaration could be checked. Read
`award.condition` for its predicate. Automation flags alone establish neither a character
prerequisite nor a tabletop duration. For Willowshore Urchin, the expression
for Charming Liar preserves the choice between No Adjustment and Family →
Typical. The option identities and parent selection are separate from the
English description.

Use an exact unambiguous name or a canonical record key. On a page with more
results, run the printed continuation or execute that page's JSON `next_args`
array. The command keeps the resolved key, workspace, direction, pool or access
section, and artifact generation. Start the read again if the generation changes.
Use a returned JSON `navigation` object with `atlas record get --navigation` to
open an exact referenced record.

Prerequisite filters find feats with matching leaves in their modeled requirements.

```bash
atlas search --where 'feat.skill_prerequisites.exists(p, p.skill == "medicine" && p.rank == "trained")'
atlas search --trait dedication --where 'feat.attribute_prerequisites.exists(p, p.attribute == "charisma" && p.minimum == 2)'
# Find records at least two prerequisite steps downstream of Battle Medicine.
atlas search --where 'progression_from("feats-srd:wYerMk6F1RZb0Fwt", ["prerequisites"], "indirect")'
# Find the actions Advanced Deed grants depending on your gunslinger way.
atlas search --where 'progression_from("classfeatures:3JLW5vPshsJf3nCY", ["conditional_grants"], "direct")'
```

`progression_from` takes an exact starting record key, a nonempty list of
connection types (`prerequisites`, `offers`, `grants`, `conditional_grants`,
`required_dedications`), and a depth (`direct`, `any_depth`, or `indirect`).
Use `grants` for automatic awards, including scheduled features. Use
`conditional_grants` for awards that depend on a condition or an earlier
choice. Use `offers` for options you can choose, including choices unlocked
by an earlier decision. Each step can use any of the selected types. The indirect mode matches records whose shortest path
under those types takes at least two steps. Prerequisites includes a verified
class selection as one step from the selected option.

Use `progression_with` to find a direct award from a contributor. For
example, The Tangible Dream supplies the cantrip options for Psi Development.
The first command finds offers involving that mind. The second limits the
offers to Psi Development. The third finds the providers that offer Imaginary
Weapon with The Tangible Dream.

```bash
atlas search --where 'progression_with("classfeatures:8dAm3ULUqaK4N5a7", "offers")'
atlas search --where 'progression_with("classfeatures:8dAm3ULUqaK4N5a7", "offers", "feats-srd:HkbP5zbN2meRiP7w")'
atlas search --where 'progression_effects.exists(e, e.operation == "deferred_grant" && e.selection == "named" && e.target == "spells-srd:sUr5KCpeE6AXfvPp" && e.contributor == "classfeatures:8dAm3ULUqaK4N5a7")'
```

The arguments are a contributor key, `offers` or `conditional_grants`, and an
optional provider key. Both records must participate in the same award.
Use `conditional_grants` for a benefit that applies without a new pick, such
as Second Adept. Its effect selection is `automatic`. Effects without a
contributor have `e.availability["contributor"] == "missing"`.

Use `--detail=preview` or `--detail=full` with Search to see the provider,
contributor and result on each matching path. For Similar, use `--explain`.
When a result has more than three paths, run its printed `atlas graph
occurrences --progression` command. JSON output includes the same command
as `progression_matches.next_args` on that row. It keeps the original filter,
result key, workspace and reference generation.

Compare Parallel Breakthrough with the spells The Tangible Dream grants
to a psychic. The first search offers Imaginary Weapon but excludes Astral
Rain. The second includes both. The last command shows the psychic’s daily
totals and the rules for its rank 10 slot.

```bash
atlas search --where 'progression_with("classfeatures:8dAm3ULUqaK4N5a7", "offers", "feats-srd:KgD26HpSrKyciB8f")'
atlas search --where 'progression_from("classfeatures:8dAm3ULUqaK4N5a7", ["grants"], "direct")'
atlas record progression classfeatures:iXwqJyBsjJNrKJae --direction outgoing-connections
```

To see how Fireball gets into a spellbook, compare its sources with the
school's choices. The last command looks up providers by matching both
the benefit and the target on the same effect.

```bash
atlas record progression 'School of Battle Magic'
atlas record progression Fireball --direction available-through --json
atlas record progression 'Wizard Spellcasting' --json
atlas search --detail full --where 'progression_effects.exists(e, e.spell_benefit == "book" && e.target == "spells-srd:sxQZ6yqTn0czJxVd")'
```

For an exact record, use its case-sensitive key. This also distinguishes
records with the same title.

```sh
atlas search --where 'record.key in ["spells-srd:b515AZlB0sridKSq"]'
```

For an open spell choice, run its `open_args` command. Insert
`--spell-name=fire`, `--spell-rank=1`, `--spell-trait=fire` or
`--spell-rarity=common` before the final `--`. Continue with `next_args`.
The `--follow` value belongs to that canonical record and generation.
Use the returned command for the path you are exploring. If a source
update invalidates the visit, start again at the provider. A copied
Search predicate still searches for the records it names.
The offer's `step.spell` retains the source, timing, unfiltered count and
conditions. A curriculum member's `award.spell_selection` identifies
the shared rank budget, including a branch or sin when applicable.

To explore **Divine Access**, run `atlas record progression 'Divine Access' --json`.
Follow the mystery choice’s `open_args`, then the command on **Flames**.
Look for **Moloch** and the shared fire domain. The second command retains
the selected mystery. Spell filters apply when browsing a spell pool.
They do not apply to the mystery and deity steps.

To check a vessel spell, run
`atlas record progression 'Apparition Attunement' --json`. Under
`data.path.controls`, use an option’s `open_args` to attune **Steward of
Stone and Fire**. Use the new result to attune a second apparition, then
choose the Steward as **Primary apparition**. Follow the Steward’s
`open_args` in `data.result.page.decisions.direct_options.entries` to see
**Earth’s Bile**. Choose the other primary and open the Steward again to
compare. Each command explores a hypothetical path. To withdraw an answer,
run its `remove_args` under `selected`. A control’s `next_args` lists more
options with your earlier answers intact.

For **Summoner Spellcasting**, choose **Dragon Eidolon** and then **Arcane**
under the same controls. Open a spell pool from
`data.result.page.decisions.choices`. Its filters and later pages retain
both answers.

An offer can also add a spell to the cleric list. For Sarenrae, inspect
the `cleric_list` benefit and its rank on each receipt. To browse a whole
tradition, filter the spells themselves.

```bash
atlas record progression deities:BNycwu3I21dTh4D9 --direction outgoing-connections --json
atlas search --where 'kind == "cantrip" && "occult" in spell.traditions && spell.focus == false'
```

Find features that give access to the primal spell list. Use `fixed`
for Druid Spellcasting and `automatic` for access that depends on a
bloodline, patron or eidolon. The last query browses the base list.

```bash
atlas search --where 'progression_effects.exists(e, e.operation == "grant" && e.target == "primal spells" && e.selection == "fixed")'
atlas search --where 'progression_effects.exists(e, e.operation == "grant" && e.target == "primal spells" && e.selection == "automatic")'
atlas search --where 'kind in ["cantrip", "spell"] && "primal" in spell.traditions && spell.focus == false'
```

Use `feat.casting_prerequisites` to find authored casting requirements.
Match the exact spell key and its access route in one condition. The
availability checks make absent operands false within that condition, including
when the condition is negated.

```bash
atlas search --trait dedication --where 'feat.casting_prerequisites.exists(p, p.spell_slots == true)'
atlas search --where 'feat.casting_prerequisites.exists(p, p.availability["spell"] == "value" && p.spell == "spells-srd:9WGeBwIIbbUuWKq0" && p.availability["access"] == "value" && p.access == "from_spell_slot")'
```

Use `feat.companion_prerequisites` to find any companion requirement or one
broad category. The availability check makes a requirement with no selectable
category, such as united companion, a false match for the named category.

```bash
atlas search --where 'feat.companion_prerequisites.exists(p, true)'
atlas search --where 'feat.companion_prerequisites.exists(p, p.availability["category"] == "value" && p.category == "animal_companion")'
```

Use the Boolean fields `has_prerequisites` and `has_dependents` to filter by
listed clauses or resolved incoming prerequisite links.

```bash
atlas search --trait dedication --where 'level == 2 && has_prerequisites == false'
atlas search --where 'has_dependents == true'
```

A match can be one branch of an alternative. Read progression to see the full
requirement tree, including any qualifications or unresolved wording.

## Follow references

Find entries that reference a rule, inspect links, or look for other editions and
suggested variants:

```bash
atlas graph links actionspf2e:1kGNdIIhuglAjIp9 --backlinks 4 --json
atlas graph links actionspf2e:1kGNdIIhuglAjIp9 --outgoing 0 --backlinks 8 --json
atlas graph links 'Frightened' --outgoing 0 --backlinks 5 --json
atlas record variants 'Dread Ampoule (Moderate)' --json
```

`links` shows references made by an entry and, with `--backlinks`, references to
it. Set `--outgoing 0` for a backlinks-only preview. Read remaster information in the record reader:

```bash
atlas record get spells-srd:gKKqvLohtrSJj3BM
atlas record get bestiary-ability-glossary-srd:hFtNbo1LKYCoDy2O --json
```

Record reads include former names or replacement links and useful changes-journal
destinations. Search, Similar and filter discovery retain all independently matching
legacy and remaster entries. Suggested variants are
possible alternatives, rather than verified names for the same record. Some
source links have unresolved targets; graph previews retain those links.

Graph commands return limited previews. Use Search to find all entries matching
reference conditions, with ordinary filters and pagination:

```bash
atlas search --kind creature --links-to 'Leather Armor' --json
atlas search --links-to 'Leather Armor' --links-to 'Stunned' --json
atlas search --linked-from 'Skeleton Guard' --json
atlas search --links-to-main-entry 'Leather Armor' --json
atlas similar 'Skeleton Guard' --links-to 'Leather Armor' --json
atlas filters values --field traits --kind creature --links-to 'Leather Armor' --json
```

Repeated link flags require all their conditions. Each accepts a name, verified
alias or canonical key. Resolve ambiguous names before using them.
`--links-to` includes references in a matching entry's contents;
`--links-to-main-entry` checks only the main entry. `--linked-from` follows links
from the chosen entry and its contents; `--linked-from-main-entry` checks only
that entry. A reference to equipment or a condition does not by itself mean the
equipment is worn or the condition is applied.

See [reference expressions](#reference-expressions) for AND/OR/NOT combinations
and [occurrence paging](#search-json-and-occurrence-paging) for individual references.

## Saved lists and dice

These list commands create or change saved state:

```bash
atlas lists create 'Undead Research' --slug undead-research --json
atlas lists add undead-research --record 'Skeleton Guard' --json
atlas lists show undead-research --json
atlas lists export undead-research --output undead-research.json
# In the destination workspace
atlas lists import undead-research.json --index /path/to/destination/workspace.sqlite --json
```

`lists create --json` returns the created key at `data.list_key` and slug at
`data.slug`, including when the list starts empty. The receipt includes ordered
item outcomes and counts. Use `atlas lists show KEY --json` for saved metadata.
Text row numbers start at one in the displayed order. Sorting changes them.
Use the list and record keys to edit a row, including after a Random sort.
Encounter JSON likewise preserves roster order and actual initiative values.
Internal storage positions and tie breakers stay in workspace backups.

To delete a list, take its `list_key` from `lists list --json` and run
`atlas lists delete LIST_KEY`. Use the same key on every retry.

The v2 export preserves saved item order, keys, notes, and snapshots. It can be
written to a new file without loading reference records. An existing output file is preserved. Import accepts v2 files. A new list
imported from one of these files starts active. Replacing a list keeps its current archive status. Use a full workspace backup to
carry archive status between workspaces.

Each list needs a unique name among your active and archived lists. Atlas ignores
capitalization and surrounding whitespace when comparing names. To keep a copy in
the same workspace, give the exported JSON's `list.name` a new name and pass a new
ID with `lists import FILE --id NEW-ID`. To replace the content of the original
list, import the original export with `--replace`.

Archive a list when you want to keep its contents and hide it from the default
list view. You can still open it with `lists show`.

```bash
atlas lists edit undead-research --archive
atlas lists list --include-archived
atlas lists edit undead-research --restore
```

Creation generates a unique slug from the name. Use `--slug` to choose a slug explicitly. An explicit collision fails. Use `lists add` to extend an existing list. Batches report
added, already present and failed inputs. Valid entries are saved together; a failed
input gives a nonzero exit. If every input fails resolution, a new list is empty.
A storage failure rolls back the complete action. A mixed JSON result reports
`partial`. All items failing reports `error`. Check `data.created` and the
returned list key before retrying just the failed inputs with `lists add`.

Notes belong to one entry in one list and survive updates and export/import.
Copy the canonical key from `lists show`, then set or clear its note:

```bash
atlas lists note undead-research PACK:ID --text 'A potential garden sentry'
atlas lists note undead-research PACK:ID --clear
```

Reference updates keep lists and encounters. If an entry disappears from the
reference content, the list keeps its saved name and details and marks it
unavailable.

### Characters and party loadouts

Find your saved party and inspect its actual equipment and build context:

```bash
atlas parties list --json
atlas parties list --detail full --json  # include ordered members and revisions
atlas parties show "Example party" --json
atlas characters list --json
atlas characters show "Mira" --section equipment --section money --json
atlas parties context "Example party" --section equipment --section spellcasting --section proficiencies --json
```

Replace the example names with your party and character names. Read commands
accept an exact unique name or the returned stable key; ambiguous names return
candidates. Use stable keys for edits.

`characters show` returns all interpreted details by default. Select identity,
statistics, proficiencies, character-options, abilities, spellcasting, equipment,
money, crafting or companions with repeated `--section` options. Focused text keeps each selected section grouped, including equipment by container. Use `--detail full` to inspect all imported fields.
`parties context` uses the same selectors and reads the ordered roster and each
member's details together.

`data.character` contains the current name, optional level and revision;
`imported_identity` identifies the last imported build. Changing a canonical level
does not update the statistics in an older export. `source_state` distinguishes
an available complete export, an older rules-only import (`reference_only`), and
a manual PC (`no_import`). Re-import rules-only PCs to obtain their loadouts.

Standard JSON gives typed values under `sections.SECTION.fields`. An omitted
field means the export did not supply it. Explicit null, zero, false and an
empty list retain their distinct meanings. Unrecognized values are tagged.
Equipment groups show stacks, containers and available rule links. Use
`--detail full --json` to inspect the original interpreted field structure and
its explicit availability at every level.

For loot planning, read equipment with money, proficiencies and casting. Resolve
uncertain names, inspect candidate item rules, and save recommendations with
their reasons in a saved list. Use the player's current budget and confirm any
facts absent from the export before treating a recommendation as an upgrade.

#### Review and correct ability links

Find abilities needing attention, then read the intended rule before linking it:

```bash
atlas characters show CHARACTER_KEY --section abilities --needs-review --json
atlas record resolve 'ABILITY NAME' --json
atlas record get PACK:ID --json
```

Copy the stable ability key and character revision from the character read, and
the artifact generation from the inspected record. Replace the uppercase
placeholders below with those returned values:

```bash
atlas characters link CHARACTER_KEY --ability ABILITY_KEY --record PACK:ID --expected-revision REVISION --expected-generation GENERATION --json
atlas characters show CHARACTER_KEY --section abilities --json
```

Ability entries expose `link_state`: automatic, manual, unlinked, ambiguous or
unavailable. A missing linked rule differs from having no link. A manual correction
can resolve an ambiguous automatic match. `--ability-kind` and `--query` also
filter the sole abilities section. Restore an available automatic match with
`characters link CHARACTER_KEY --ability ABILITY_KEY --automatic --expected-revision REVISION`.

#### Review an import before saving it

Export JSON from Pathbuilder, save it to a file, then preview it:

```bash
atlas characters preview character.json --json
```

Inspect `proposed`, then copy `source_sha256` and `artifact_generation` into the
save command. Choose a unique action ID so an identical retry returns the
original creation outcome:

```bash
atlas characters import character.json --request-id IMPORT_ID --expected-source-sha256 SHA256 --expected-generation GENERATION --json
```

To review a replacement for an existing character, use its key:

```bash
atlas characters preview character.json --character CHARACTER_KEY --json
```

Add `--detail full` to inspect explicit availability tags for each fact. The default
uses compact fields for both the proposed and saved character.
This preview includes the current revision/context and import `changes`, including
retained and removed ability corrections. Refresh replaces the canonical name and
level, complete source and rule reference. After review, use its returned guards:

```bash
atlas characters refresh CHARACTER_KEY character.json --expected-revision REVISION --expected-source-sha256 SHA256 --expected-generation GENERATION --json
```

A changed file or stale revision/generation requires another review. `-` reads
UTF-8 export text from stdin, up to 512 KiB. `--rule-link ABILITY_KEY=PACK:ID` on
import/refresh applies reviewed ability choices. To recover from a lost response
across CLI invocations, supply `--request-id REFRESH_ID` on the first refresh
and retry with that same ID, export, choices, revision and generation.

Read or export the original text explicitly, including custom fields:

```bash
atlas characters show CHARACTER_KEY --section source --json
atlas characters show CHARACTER_KEY --section source --output original-character.json
```

The output file must be new and preserves the original accepted bytes. Original
exports can contain player biography and custom data; default context includes
interpreted fields rather than that original text.

#### Edit a reusable roster

Use the reviewed party revision and each selected character revision. `--member`
takes `CHARACTER_KEY=REVISION` and can be repeated:

```bash
atlas parties create "Example party" --json
atlas characters create "Bran" --level 7 --request-id CREATE_ID --json
atlas parties add PARTY_KEY --member CHARACTER_KEY=CHARACTER_REVISION --expected-revision PARTY_REVISION --json
atlas parties set-level PARTY_KEY --member CHARACTER_KEY=CHARACTER_REVISION --level 8 --expected-revision PARTY_REVISION --json
```

Reread the affected roster after each edit to obtain its new revisions. `reorder`
supplies every member once, in the desired order. `remove --character KEY`
removes a membership. `set-level --clear` clears selected canonical levels.
`characters edit` changes a saved name/level; `parties edit` renames a party.
Shared character edits appear in all their rosters. Removing a membership or
deleting a party preserves characters; character deletion detaches encounter
rule references while preserving participant names, levels and combat state.

### Encounters

Create an encounter, add opponents, and inspect the roster and suggested award:

```bash
atlas encounters create "Garden Sentries" --tag Garden --tag Patrol
atlas encounters add garden-sentries --record PACK:ID --quantity 2 --adjustment weak
atlas encounters list
atlas encounters show garden-sentries --party-level 7 --party-size 4
```

To compare an addition before saving it, preview it against the same party:

```bash
atlas encounters preview garden-sentries --record PACK:ID --quantity 2 --adjustment weak --party-level 7 --party-size 4
```

The result compares current and projected difficulty, opposition XP and award
per PC. Run the printed **Add as reviewed** command to save that addition. It
uses the resolved record key, encounter revision, reference generation and a
request ID. Running the same command again confirms the original addition.
A stale preview gives you a command to preview the current encounter. For a
comparison with party overrides, use the original **Repeat preview** command to
keep those assumptions. JSON exposes the invocations as `data.add_args` and,
when overrides are present, `data.repeat_preview_args`.

Level and size report their individual sources. `encounters show` includes
GM notes, initiative, revision and the current roster. Use `--participant KEY`
for one participant's details or `--detail full` for the complete encounter.

Direct `encounters add` invocations generate a request ID when you omit it. For a script that
may retry after losing the response, copy `data.encounter.encounter_key` from
`encounters show garden-sentries --json` and generate a UUID for this intended
addition. Retry with that key, UUID and the same options, even if the encounter
is renamed. A new ID adds another batch. A fresh mutation returns the exact ordered
participant keys. On replay, `already_committed` confirms the original addition
and `participant_keys` is null because its receipt only records the intent.

```bash
atlas encounters add ENCOUNTER_KEY --record PACK:ID --quantity 2 --request-id UUID
```

Use `encounters edit garden-sentries --note 'Starts behind cover'` to change
encounter metadata. `atlas encounters edit garden-sentries --tag Garden --tag Night`
replaces all tags. Use `--clear-tags` to remove them all. Omit both options to
leave tags unchanged. Both `list` and `show` display saved tags.

Copy a participant key from `encounters show` to remove
that instance with `encounters remove garden-sentries --participant KEY`.
To delete the saved encounter, pass the same stable key to `encounters delete ENCOUNTER_KEY`. Keep this key for retries.

The party options preview difficulty and suggested XP per PC for the supplied
party without saving those options to the encounter. Omit them to use the
encounter's saved difficulty reference. Pass `--json` for structured output.

To plan against your saved party, copy the party revision and every member's
key/revision from `parties show`, and the encounter revision from `encounters show`:

```bash
atlas encounters add-party garden-sentries --party PARTY_KEY --expected-party-revision PARTY_REVISION --expected-revision ENCOUNTER_REVISION --member CHARACTER_KEY=CHARACTER_REVISION --request-id ADD_ID --json
atlas encounters show garden-sentries --json
```

Repeat `--member` for the entire reviewed roster in order. Add one saved PC with
`encounters add-character ENCOUNTER --character CHARACTER_KEY --expected-character-revision
CHARACTER_REVISION --expected-revision ENCOUNTER_REVISION --request-id ADD_ID`.
PC additions copy reviewed names/levels and associate live rules; imported sheet
HP, AC and resources are not automatically applied to encounter combat state.
Difficulty then uses the actual encounter roster, including mixed or unknown
levels. For an identical retry, keep the same request ID and all original input
values, even if revisions have since changed. A new intent needs a new ID.

#### Move a saved encounter

Export a saved encounter, including a fight in progress, and import a copy into
an initialized workspace:

```bash
atlas encounters export garden-sentries --output garden-sentries.json
atlas encounters import garden-sentries.json --slug garden-sentries-copy --json
atlas encounters show garden-sentries-copy
```

Export writes JSON to stdout by default. It preserves archive membership, the saved
round and the current participant. Encounters with tags require a reader that
supports version 5. Untagged encounters export as version 4. Atlas still imports
versions 1–4 as untagged encounters.
When reference data is available, the export includes fingerprints for records
linked in GM and participant notes. Detecting a content change on import
requires the record’s original fingerprint.

A named output file must be new. Import uses the exported slug unless you supply `--slug`
and fails if that slug is already in use. The result reports missing or
changed reference records. Saved participants and state survive missing
references, though source-dependent actions may need compatible reference data.

Reopen the imported encounter before continuing play. Pending decisions and
committed effects come with the encounter. Existing action contexts and
uncommitted roll drafts belong to the original encounter. Each file is limited
to 64 MiB and 100,000 entries including historical identity slots.

General dice rolls need no setup and do not change encounter state:

```bash
atlas roll '1d20+12'
atlas roll '2d20kh1+12' --json
atlas roll '2d20kl1+12' --json
atlas roll '(2d6+4)*2' --json
atlas roll -- '-1d6+10'
```

`kh`/`kl` keep high/low dice. JSON retains individual results, kept/dropped states
and intermediate totals. Quote expressions containing shell operators.

To roll a published table from your workspace, supply its key or exact name:

```bash
atlas record roll-table TABLE_KEY --json
```

The result includes the table, the actual roll and each matching entry with its
navigation. A gap can produce no matching entries. Overlapping ranges can produce
several. Invalid ranges are reported separately.

## Back up and restore saved workspace data

```bash
atlas workspace export campaign-recovery.json
```

Export creates a new archive file with saved lists, characters, parties,
encounters, and requested reference configuration. When a character has a
complete Pathbuilder import, the archive includes the original JSON, including
any biography and custom fields supplied by the player. Share these archives
with people who should have access to that character data. It includes archived lists, archived
encounters and the state needed to resume a running encounter. A backup with
any tagged encounter requires a reader that supports workspace archive 8.0.
Backups with only untagged encounters still use 7.0. Backups containing archived lists require a version of Atlas that supports list
archiving. The archive contains saved display
snapshots and record keys. Atlas prepares reference records, indexes, and
embeddings separately.

Keep the original workspace and archive. Choose a new database path and prepare
reference records there. Atlas may download reference data. The
`--no-embeddings` option skips preparing embedding models for the new database.

```bash
atlas setup --no-embeddings --index "campaign-recovered.sqlite"
atlas workspace restore "campaign-recovery.json" --index "campaign-recovered.sqlite"
```

For an upgrade recovery, substitute the path to the
`workspace.sqlite.upgrade-archive.json` file beside the original database.
Restore requires a workspace with empty saved state. It can run offline after
setup and retains saved record keys even when those records are unavailable.

If Atlas reports a difference in requested reference settings, run this command
in an interactive terminal:

```bash
atlas workspace restore "campaign-recovery.json" --index "campaign-recovered.sqlite" --replace-reference-config
```

Atlas displays the settings before prompting. Check that any source and
manifest paths are usable on this computer, especially if the archive came
from a different machine. If the settings are unsuitable, decline the prompt.
Accepting an archive without requested settings clears the destination's
requested settings.

If you need to prepare reference data using the restored settings, run
`atlas setup --index "campaign-recovered.sqlite"`. If your build includes the
web UI, open the recovered workspace with
`atlas web --index "campaign-recovered.sqlite" --open` and check your saved
lists, parties, and encounters. You can also check the saved data by exporting
the recovered workspace with
`atlas workspace export "campaign-recovered-check.json" --index "campaign-recovered.sqlite"`.

## Readiness and JSON

Check whether setup is needed:

```bash
atlas setup --check --json
```

Most JSON commands return `status: "ok"` with `data`, or a top-level `error`.
`record get` and `record resolve` instead return ordered `data.results` entries,
including duplicates, with per-input success/error status. Runtime failures mark
remaining inputs `unprocessed`; keep successful siblings. Their outer status is
`ok`, `partial`, or `error`. Exit codes are 0 success, 1 miss/ambiguity, 2 invalid
input and 3 runtime failure; mixed record failures use the highest code.
Index validation can return `status: "ok"` with `data.valid: false` and exit 3.
Check both exit status and payload before treating output as a successful answer.

See [database diagnostics](#database-diagnostics) for deeper checks.

## Shell completion

Generate completion with `atlas completions zsh` (or `bash`, `fish`, `powershell`,
`elvish`). For the current zsh session:

```sh
source <(atlas completions zsh)
```

Shells that support live completion suggest saved-list IDs and record keys from
the workspace selected by `--index` and `--path-mode`. If the workspace is
unavailable, those suggestions are empty. Completion does not upgrade your data
or load a search model. Regenerate scripts after upgrading Atlas.

## Advanced reference

The following sections cover exact JSON navigation, filter counts and detailed
search options for scripts and tools. JSON field names and CLI flags are shown
literally so you can use them in commands.

### Inspect source data

```bash
atlas record source equipment-srd:s1vB3HdXjMigYAnY --json
```

This exports Atlas's checked, structured copy of the underlying Foundry record,
including contained entries and information outside the usual presentation. It
includes typed presence/union tags; it is not the original source-file JSON.
It works without the original source checkout.

### Inspect a matching passage

Search returns record summaries by default. Read a whole record with
`atlas record get RECORD_KEY`, using the row’s `record.record_key`. For a
specific match, ask for a preview and pass its `navigation` object as one JSON
argument. Use the same workspace for both commands.

```python
import json
import subprocess

workspace = ["--index", "/path/to/workspace.sqlite"]
def atlas(*args):
    output = subprocess.check_output(["atlas", *args, *workspace, "--json"], text=True)
    return json.loads(output)["data"]

rows = atlas("search", "Treat Wounds", "--detail", "preview", "--limit", "1")["rows"]
if rows:
    row = rows[0]
    locator = row.get("best_match", {}).get("navigation")
    selection = ["--navigation", json.dumps(locator)] if locator else [row["record"]["record_key"]]
    print(atlas("record", "get", *selection))
```

An exact locator carries the reference generation and its selected field,
passage, embedded entry or rank. Rerun the search if the library has changed
and you need a fresh match. A record key opens the latest version.

### Filter discovery details

Use `filters fields --json` for group IDs and labels, `--group ID` to inspect one
group, or `--detail full --json` for the complete grouped editor catalog.
`--all`, `--text` and `--field` JSON return field descriptions. Text output
for collections also lists entry fields. `--text movement.speeds --json` discovers
the collection and its members together; `movement.speeds[]` alone is not a field ID.

`filters values` returns counts for categorical/Boolean fields, ranges for numeric
fields, or availability for collections. Fields with a fixed choice list include
choices with no matches; other fields list values found in the reference data.
`--text` searches values, not record prose.

Counts respect supplied filters and count each containing record once per value.
Source-availability statistics describe the applicable artifact or saved-list
vocabulary. A collection may have several occurrences in the same record.
Unavailable counts do not mean zero matches.

`--list ID` restricts results to a saved list. `--artifact-generation` requires the
same reference-data version as an earlier response. Optional `--clause-id` asks
for replacement suggestions for that filter condition. `--query`, `--retrieval`
and `--search-profile` are not discovery options; use ordinary search for ranked
matches.

Additional field and value queries:

```bash
atlas filters fields --all --json
atlas filters fields --field movement.speeds
atlas filters fields --field 'movement.speeds[].type' --json
atlas filters values --field 'movement.speeds[].type' --kind creature --json
atlas filters values --field defenses.hp.maximum --kind creature --json
```

### Collection expressions

Use one `exists` for constraints that must match the same embedded entry:

```bash
atlas search --kind creature --where '"common" in languages'
atlas search --kind creature --where 'movement.speeds.exists(s, s.type == "fly" && s.feet >= 30)'
atlas search --kind creature --where 'defenses.resistances.exists(r, r.type == "fire" && r.value >= 10)'
atlas search --where 'embedded.spells.exists(s, "fire" in s.traits && s.spell.rank >= 3)'
atlas search --where 'kind == "all_spells" && "fire" in traits'
atlas search --where 'defenses.saves.fortitude >= 12' --print-filter --json
```

`embedded.spells` finds records that directly contain spell copies, rather than
standalone spells. It checks only immediate contents. Separate `exists` expressions can match different entries. Value discovery
within a collection can also match a different entry from an existing condition;
use `search --where` to check requirements on the same entry.
Unknown source facts do not become zero. Discover fields and their units rather
than guessing paths; for example, `physical.unit_price_gp` is unit price in gold.

### Reference expressions

Use CEL for AND/OR/NOT combinations. CEL link functions require canonical keys;
resolve names with `atlas record resolve NAME --json` first:

```bash
atlas search --kind creature --where 'links_to("equipment-srd:ARMOR_KEY") || links_to("equipment-srd:OTHER_ARMOR_KEY")' --json
atlas search --where '!links_to("conditionitems:CONDITION_KEY", "main_entry")' --json
atlas search --where 'linked_from({"record_key":"bestiary:CREATURE_KEY","embedded_path":[{"collection":"/items","identity":{"Stable":"OWNED_ID"}}]}, "main_entry")' --json
```

Replace example keys with returned identities. The optional scope is `whole_entry`
(default) or `main_entry`. Exact selection maps accept `record_key`, `embedded_path`,
`field`, `passage`, `source_fingerprint` and optional `spell_rank`. Copy addresses
and fingerprints from returned navigation; do not invent embedded identities.
For a related entry that meets structured conditions, use
`links_to_matching` or `linked_from_matching`. The expression applies to one
standalone entry on the other end of the reference. For example, find entries
that link to a rare spell, or entries linked from a creature of level 5 or higher.

```bash
atlas search --where 'links_to_matching(kind == "all_spells" && rarity == "rare")'
atlas search --where 'linked_from_matching(kind == "creature" && level_or_rank >= 5, "main_entry")'
```

Link functions operate on result roots and cannot appear inside authored
collection `exists` expressions. `--print-filter` works without opening a workspace
and requires canonical keys for exact reference targets, including when using
convenience flags.

### Search JSON and occurrence paging

Browse and text search return rows, pagination, distinct-root coverage, ordering,
profile and artifact generation. Use `atlas search 'healing' --detail records` for the default summaries,
`atlas search 'healing' --detail preview` for the best match and available excerpt,
or `atlas search 'healing' --detail full` for all returned matches. JSON reports
the corresponding `result_detail` as `records`, `compact` or `evidence`.
Page and relationship `next_args` retain the workspace, filter, sort seed and
generation. Similar returns at most one match pair by default.
Use `atlas similar ... --explain --json` for additional pairs and contributions. Semantic
counts describe the bounded candidate window.

Positive link conditions have clause IDs, limited occurrence previews and separate
occurrence totals. Negative conditions and OR branches that did not match do not
contribute evidence.

Page occurrences independently using the complete filter and returned generation:

```bash
atlas graph occurrences RESULT_KEY --links-to 'Leather Armor' --artifact-generation GENERATION --page 2 --limit 20 --json
```

Record relationships and prepared references use a tagged `destination` object
in CLI JSON. For example, `destination.kind` is `resolved_record` when
`destination.target` contains record navigation, or `unverified_url` when
`destination.url` contains an authored external address. Unresolved and blocked
destinations carry only their kind. This shape is shared by record details,
graph output, and relationship evidence in Search and Similar.

When several positive link conditions exist, pass `--clause-id` from the search
relationship summary. Changing the expression can change generated clause IDs;
repeat the original expression. If reference data has changed, the command fails;
rerun the search to obtain current navigation values. Encounter and Related
previews remain limited previews.

### Search model selection

Each command uses one prepared search profile. BGE Base is selected when both
profiles are available; a single prepared profile is selected automatically.
Text searches by meaning need that model's downloaded files. Keyword search
needs no model files. Similar uses comparisons prepared during setup, so it can
run even after model files have been removed.

Setup without profile flags keeps the configured set; explicit `--search-profile`
flags add profiles to it. Setup repairs missing or changed files for selected
models. Selecting a prepared model for a query does not download or rebuild it.

For a new workspace without models:

```bash
atlas setup --no-embeddings
atlas search 'healing' --retrieval fts
```

On an existing workspace, `--no-embeddings` keeps already configured models.

### Database diagnostics

```bash
atlas index check --json
atlas index check --detail full --json  # include storage, relationships and profile statistics
atlas index check --no-embeddings --json
atlas index validate --json
```

A healthy report has `data.valid: true` and exits 0. A completed check that
finds a problem exits 3 with `data.valid: false` and a `data.reason.code`.
If the database cannot be checked, the command exits 3 with a top-level error.

Deep validation scans the reference database; ordinary source ingest does not run
this complete audit. Use it to investigate problems, rather than before every query.
For a workspace without models, also add
`--no-embeddings` to validation.

### Rebuild corrupted reference data

If validation reports damaged reference data, rebuild the Foundry-derived records,
text indexes, and configured embeddings:

```bash
atlas index rebuild
```

The rebuild uses the saved Foundry source, locale, and search profiles. Have the
configured source checkout and model files available locally. A lexical-only
workspace stays lexical-only. Use `--index` to select a specific workspace.
Use `--source PATH` or `--manifest PATH` if a saved path is invalid. Atlas saves
the corrected paths when repair succeeds.

Atlas keeps saved lists, parties, encounters, and stable record IDs. It validates
the replacement before committing and clears any interrupted maintenance marker
in that same commit. This command requires a current-schema SQLite workspace with
an authenticated migration ledger and intact saved data. Physical SQLite damage
and saved-data recovery require a separate recovery process.
