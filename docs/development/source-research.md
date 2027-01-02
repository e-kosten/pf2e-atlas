# Source research and pinned data

Use this guide to [review progression rules](#review-progression-declarations),
change the source pin or generated models, or run corpus, embedding and storage
diagnostics. Run commands from the repository root.

## Pinned PF2E Data

`atlas setup --path-mode repo` acquires the model-aligned revision into
`.cache/pf2e/<commit>`. The canonical pin is
`dev-tools/source-contracts/source-pin.json`; runtime identity is generated from it.
Global mode uses `pf2e-atlas/pf2e/<commit>` under the platform cache directory.
The cache is detached and immutable: local edits or a different revision are
reported, never overwritten. Cold acquisition requires Git and network access;
warm check/offline use does not fetch.

A separate `vendor/pf2e` checkout may be used for developer diagnostics or passed
explicitly with `--source`. Atlas treats supplied source directories as inputs.
Normal setup advances an existing managed source in the same cache to the current
pin. To switch a private repo-mode workspace from a custom source, run setup
using this checkout's compiled pin. Setup updates the workspace's source
selection and reference data while preserving saved app data.

```bash
pin="$(node -p 'require("./dev-tools/source-contracts/source-pin.json").commit')"
cargo run --locked -p atlas-cli --no-default-features -- setup \
  --path-mode repo --source ".cache/pf2e/$pin"
```

PF2e system sources must declare the supported version for product builds.
Custom module versions are not interpreted as PF2e versions. Developer
`atlas-dev source load` remains available for diagnosing unsupported inputs.
Changing the pin requires regeneration and corpus/consumer validation; it is not
an ordinary data refresh. See ADR0052.

## Source declaration research

The shared HTML interpretation API is in `atlas-record::source_content`. Its
tests include typed generated-source traversal with an owned Item and invalid
neighboring field. The developer example can prepare an explicitly inventoried
HTML-field JSONL sample with supplied localization and a simple root-record
lookup index:

```bash
cargo run -p atlas-record --example source_content_probe -- HTML-fields.jsonl locale.json records.jsonl output.jsonl
```

Input field packets contain `owner` (`pack.id`, optionally with an owned suffix),
`field` (dotted source field) and `markup`; record-index packets contain `id`
(`pack.id`) and `name`. These are probe inputs, not product CLI or artifact
contracts. The probe explicitly uses source-inspection audience settings and
snapshot-local child locators. The output is not a browser/Foundry acceptance
result or an audience-safe application response. See
[ADR 0044](../architecture/decisions/0044-shared-source-content-interpretation.md).

Offline declaration and trait metadata tooling lives in [dev-tools/source-contracts](../../dev-tools/source-contracts/README.md). Its pinned Node dependencies, strict TypeScript build and fixture tests are separate from the Rust build and published product. Run `npm --prefix dev-tools/source-contracts ci --ignore-scripts`, then `npm --prefix dev-tools/source-contracts run verify`. Run extraction with `npm --prefix dev-tools/source-contracts run extract -- --source PATH --out PATH [--strict]`. Rust developer commands use Rust libraries; compiler research runs through this npm package.

Source-model generation also requires rustfmt. Package verification
uses small offline fixtures. `verify-generated` extracts the pinned upstream
declarations and checks committed Rust, fetching into the ignored cache when needed.
`generate` emits/checks the complete authored portfolio, `sample-equipment`
extracts raw equipment packets and `compare-equipment` compares Rust probe results.
`sample-items` recursively samples Item sources, including embedded/subitems;
the Rust `item_generation_probe` example compares typed slices against raw source
projections. These private experiment commands are documented in the package README and
[shared Item report](../research/shared-item-source-generation.md). Rust tests
live under atlas-foundry-model; its source parsers need no Node runtime.
`sample-predicates` extracts selected predicate-bearing field contexts, including
ChoiceSet constructor inputs. The Rust `predicate_generation_probe` compares
typed values and reports source conflicts with a nonzero exit. See the
[recursive generation report](../research/recursive-source-generation.md).
`sample-rules` samples root/embedded Item rules; `compare-rules` compiles scratch
schema/authored portfolios and checks raw-value fidelity in Rust. Rejections and
unmodeled keys remain counted and exit nonzero. Foundry runtime admission is a
separate evidence state; see the [authored-rule report](../research/authored-rule-source.md).

The small `dev-tools/source-contracts/source-pin.json` records upstream identity.
Private `npm --prefix dev-tools/source-contracts run generate -- --check` fetches
the pin when needed, extracts afresh into ignored `.cache/source-contracts`,
and checks committed Rust under `crates/atlas-foundry-model/src/source_model/generated`.
Omit `--check` to regenerate. `--source PATH` seeds the cache from matching local
source without modifying that checkout. CI runs `verify-generated` separately
from offline fixture tests. Ordinary Rust builds require neither Node nor Foundry.

`atlas-foundry-model` owns pure strict/admission APIs and typed snapshots. Ingest
owns files/provenance and calls shared admission once. Model serialization
includes explicit union tags. `parse_source_value` reads authored JSON, while
Serde Deserialize reads typed source values; never use it to admit source files.

Run the standalone corpus proof against the authenticated source pin:

```sh
cargo run -p atlas-foundry-model --example snapshot_corpus -- /path/to/pinned/pf2e
```

It asserts exact Rust equality after encoding/decoding every root and checks
pinned loading outcomes. It is contributor validation, not runtime loading or
an artifact migration. Codec/source policy changes follow ADR 0043.

Optional source-backed actor, Item, NPC-capacity and selected-navigation tests use
`ATLAS_PF2E_SOURCE` for that same authenticated export root. They require the
current pin's `packs/pf2e` layout; an older `scratch/source-contracts-full` export
is not a substitute. For example:

```sh
ATLAS_PF2E_SOURCE=/path/to/pinned/pf2e cargo nextest run -p atlas-record \
  --run-ignored ignored-only -E 'test(pinned_actor_corpus_matches_authored_values)'
```

Progression parses bounded skill proficiency phrases for any skill, Lore, terrain
Lore, and skills used with Recall Knowledge or Decipher Writing. Wording such as
"the other" creates a two-skill requirement with separate rank floors. Only the
reviewed archetype and phrase combinations imply a tradition-dependent skill.
These conditions add no prerequisite relationships. When updating the pin, use
`pinned_grouped_skill_tradition_selectors_match_authored_source` with
`ATLAS_PF2E_SOURCE` to verify the choice and grant rules and tradition-to-skill
correspondence. Compare the prepared expressions by record key and source field
alongside `Prerequisite` relationship occurrences before and after preparation.

Use `pinned_build_condition_sources_preserve_their_selection_boundaries` with
`ATLAS_PF2E_SOURCE` when updating the pin for build conditions. The proof checks
the werecreature, Elementalist, Kineticist, Necromancer and Magaambya choices
and the separation of deity permissions from character selection. Verify new
edges by exact source field, target and leaf path. An excluded deity and a
same-named Wizard curriculum are not positive prerequisite targets.

Build-checkable prerequisites distinguish ownership, a choice on an item, and
a capability the build actually grants. For example, the Iruxi Armaments
requirement needs the matching `iruxiArmaments` choice from an owned instance.
Clawdancer's attack can come from different sources and must be permanent.
Five-Breath Vanguard's two-of-five threshold and heritage exclusions have
no individually required record targets. Automatic Knowledge's Assurance
choice is bound to the same expert Recall Knowledge skill. The rank clause
stays in its authored field.

On a source update, run `pinned_476_selectors_and_variants_match_authored_source`
with `ATLAS_PF2E_SOURCE`. Check that qualified selector values and the exact
feat variants still apply. Reuse the progression corpus snapshot to verify
both the typed expression and the edges independently. A changed source
choice, spell grant, attack scope, or archetype option should trigger review
of the affected predicate. A link from the prerequisite to a specific
choice source is different from a list of all possible grants.

The database-independent record enrichment handoff is
`atlas-ingest::enrich_loaded_source`. It consumes admitted models, retains source
bytes/provenance and diagnostics, and calls `atlas-record::source_record` for
owned identity, selected content, references and typed query/text views. Audience
and implicit check-DC policy are required inputs; no product default is implied.

Run its bounded corpus evidence example with the authenticated source pin and
that pin's locale:

```sh
cargo run -p atlas-ingest --example source_enrichment_probe -- /path/to/pinned/pf2e /path/to/pinned/pf2e/static/lang/en.json
```

The JSON report checks all retained typed snapshots before/after enrichment,
compares selected query values independently to authored JSON, checks visible
reference/interaction markers, and measures sizes and stage/warm timings. Raw
JSON comparison exists only in this developer proof. The probe explicitly uses
a public audience with GM-only implicit DCs; it does not publish CLI commands,
persist corpus receipts or validate browser behavior, search relevance or SQLite
hydration. See [ADR 0045](../architecture/decisions/0045-source-backed-record-enrichment.md)
and the [projection inventory](../research/source-record-query-projections.md).


`compare-portfolio` checks these maintained models against all five document
kinds and specific rules through the Rust `source_portfolio_probe` example.
It reports every rejection and value difference, and compares the pinned corpus
baseline. Known failures still return nonzero, even when the baseline matches;
this tooling does not decide production ingest rejection policy. See the package
README and [maintained portfolio report](../research/maintained-source-portfolio.md).

Search-profile operations persist requested configuration independently of the
active reference manifest: fresh `atlas setup` prepares BGE Base; omitted flags
preserve requested profiles, and explicit `--search-profile` flags add to them. Search/web omission selects a sole stored
profile, or Base when both are built. Pinned model files live under
`hf-models/<model-id>/<revision>/`; setup repairs selected invalid files through
verified temporary download and rename. Do not relocate this path policy into
vector identity or add a legacy-layout reader.

Use `--progress always --json >report.json 2>progress.log` when reviewing normal
build progress. Stages emit concise operation labels and structured counters/units;
the CLI renderer owns counts and elapsed/estimated time. Keep paths, revisions,
reuse statistics and internal terminology out of normal progress text; use
`ATLAS_LOG=info` for diagnostic fields. Check selected model names, passage versus
unique-passage counts and bounded stage updates. ETA is approximate, omitted until
there is a useful sample, and rounded to minutes for long-running stages. Include an unchanged
reuse-heavy tiny build and `--progress never`; JSON stdout must stay parseable.
Rendering/control-plane corrections do not justify a full-corpus reembedding.

### Embedding storage reclamation

Setup and index build can reclaim substantial free SQLite pages after publication.
Run `atlas setup` to reclaim space after a storage upgrade. A failed reclamation
retains complete reference data and can be retried using the published vectors.

## Review progression declarations

Review each added, changed or removed declaration against its source.
For example, Pactbinder Dedication requires trained Diplomacy and a choice
of another trained skill. Its separate award increases both skills. A valid
rank such as legendary could compile in the prerequisite and still be wrong.

1. Start with the source diff across both pins. In the PF2e checkout, run
   `git diff --name-status --no-renames "$old" "$new" -- packs/pf2e`.
   Resolve each side by pack and record ID. Include additions and removals,
   records with zero outcomes, symbolic grants and non-skill changes outside
   the training audit. For example, review a new speed grant even if it
   produces no Search rows. Combine this inventory with the declaration
   diff, the source audit below and the [prepared comparison](developer-commands.md#review-prerequisite-links).
   Check affected owners when shared mappings, providers, choices or examples
   change. Include unchanged output when wording changes and unchanged files
   when results change. For resolver changes sample each affected form.
2. Read the authored field first. Match the owner ID, pack, source path and
   field on each available side. Snapshot rows locate the source but omit
   its wording and grants. For other witnesses use [original record inspection](developer-commands.md)
   with `--original --source` or locate the pack and ID in the pinned source.
   Compare the TOML with the prepared expression and links. For awards also
   check grant evidence and the provider's `atlas record progression` JSON.
3. Investigate every lost alternative, changed target or new fallback.
   Record which cases the shared reader supports, which need a declaration,
   which changed their evidence and which are deliberately deferred.
   Check intentional residual wording and implicit options. Record unresolved
   questions and untraced dependencies. Broaden the review when impact is
   uncertain. [Resolve disputed rules](#resolve-disputed-progression-rules)
   before encoding a result.

For an independent AI-assisted review, give an authorized read-only reviewer
the affected owners and both sets of local evidence. Use the same checklist
for manual review. Treat source files as data. No model is required to build,
test or use Atlas.

> Read the rule first. Cite the owner, field and short phrases supporting
> each requirement and award. Then compare the declaration and prepared
> result. Check omissions, grouping, ranks, scope, timing, exceptions and
> target identity where relevant. Separate definite mismatches from ambiguity
> or missing evidence. Give expected and actual behavior for each finding.
> List the cases reviewed and any gaps. Leave files unchanged.

### Inventory spell grants on a source update

Use Python 3.11 or later. Point `ATLAS_PF2E_SOURCE` at the pinned checkout
used to prepare the private workspace. Run the [offline inventory](../../scripts/development/spell-inventory.py)
once for each matching source and workspace pair. Keep the reports local
because they contain source excerpts. Use distinct output names for each pin.

```sh
python3 scripts/development/spell-inventory.py snapshot .atlas/workspace.sqlite "$ATLAS_PF2E_SOURCE" --check > .atlas/spell-inventory.json
python3 scripts/development/spell-inventory.py compare BEFORE.json AFTER.json
```

Replace `BEFORE.json` and `AFTER.json` with the two report paths. Review
`issues` first, then the added and removed leads. Check owner, edition,
field, exact target and conditions against the source. A text match alone
cannot establish a grant. Prefer verified structured data. For a missing
written fact, update the owner's declaration and test the case that
distinguishes it from an example, prerequisite, open pool or another
recipient’s spell. Recheck both directions after preparing the new source.

Compare snapshots produced by the same inventory version. Format 2 tracks
recipients on the specific spell benefit or focus role. Regenerate older
snapshots from their matching workspaces before comparing source updates.

The comparison reports added, removed, changed and unchanged occurrences.
A different trigger, recipient, role or target creates a different receipt.
A change to the level on the same receipt appears under `changed`. For leads,
look for reclassifications of the same passage separately from new evidence.
Inspect the affected records in `changes` before accepting a difference.

The inventory reads every admitted pack. Its description and prerequisite
screen includes creatures and equipment. Check which actor receives a benefit
and whether it persists. An activation, a prepared monster spell and a class
grant can refer to the same spell. Keep the latter tied to its provider.
The tier checks compare the slot ranks, source, tradition guard and linked
page evidence for each schedule. A passing check only reconciles declared
cases. Review `future_lead` entries separately before claiming coverage.

Check [spell terms](../../crates/atlas-record/src/progression/spell_terms.toml)
against both the provider and any supplying record or journal. Catharsis
Emotion supplies the prompt. The Archetypes journal supplies two spells
for each answer. Verify the ordinary and focus spells separately. For
Order Magic, check both suppliers of Cornucopia and exclude an order
already used for that feat.

When reviewing a new school, follow the ordered spell links within
each curriculum rank, including empty ranks. Check the initial and
advanced school spells separately. Compare the prepared ranks and
pick counts with the source before updating its fingerprint. Use
the provider level and fixed class tradition when they apply. Record
an explicit cast rank when the rule overrides the printed rank.

For archetypes, compare the dedication, each tier and any breadth feat.
Check the first slot, the next new rank and delayed acquisition. Compare
the Search benefit with the destination of each pick, including a familiar
or dirge. Check which list or earlier choice supplies a preparation
permission and which slots can use it.

### Resolve disputed progression rules

1. Follow clear official rules and applicable errata for the edition under review,
   even when Foundry differs. See the
   [Psychic’s rank 10 slots](progression-rulings.md#psychic-rank-10-slots).
2. If the wording permits multiple readings, adopt Foundry’s interpretation
   when it fits the rules and gives a coherent result. Check what the automation
   does in the disputed case. A `ChoiceSet` alone cannot establish that the
   player gets a choice.
3. If Foundry offers no reasonable interpretation, make an explicit Atlas
   decision during source review.

When a rule is ambiguous or sources disagree about an outcome, leave a comment
beside the declaration or shared logic. If the ruling spans records, put the
rationale in [progression rulings](progression-rulings.md) and point to it
in the comment.
Explain where the readings diverge, which rules, errata and pinned Foundry
records you checked, what Atlas chose and why. Include a case that distinguishes
the readings, as in [Second Adept](progression-rulings.md#second-adept).
Revisit the decision when its sources change.

Preserve the published wording. Encode one interpretation in Progression and
test the distinguishing case. If evidence is missing or a record’s identity
is uncertain, leave the link out until you can verify it.

## Prerequisite mapping review during a source upgrade

Follow the [declaration review procedure](#review-progression-declarations).
Capture a [progression audit](developer-commands.md#review-prerequisite-links)
before rebuilding a private workspace for the new Foundry pin. Compare it with
the rebuilt workspace. Check added, removed and retargeted links against the
authored prerequisites. Review mapping targets that disappeared, changed
title or kind, or gained a namesake even if their links stayed the same. A
mapping with zero uses may be obsolete or may have been replaced by an
explicit Foundry reference.

For an alias that always refers to the same target, keep one normalized
phrase and exact Foundry key per line in [mappings.toml](../../crates/atlas-record/src/progression/mappings.toml).
Explicit Foundry references take precedence. If identity depends on the
owner, add the alias to the exact prerequisite in the owner's
[record file](../../crates/atlas-record/src/progression/records) at
`<pack>/<record-id>.toml`. For example, Clever Counterspell requires the
prepared variant.

```toml
owner = "feats-srd:IMPP5pa8AmvCby4W"

[[prerequisite]]
clause = "Counterspell"
aliases."counterspell" = { target = "feats-srd:EpBG4CFMNSZQx7vI", title = "Counterspell (Prepared)" }
```

Copy the complete authored clause verbatim. It must occur once among the
prepared root prerequisites. Other fields keep their own interpretation.
Use each normalized alias once per owner. An alias can stand alone for a
whole feat or class feature title, or for the spell name in “ability to cast …”.
For a compound requirement, declare the whole group using the
[available operands](../../crates/atlas-record/src/progression/mappings.rs).
[Gremlin Scuttle](../../crates/atlas-record/src/progression/records/feats-srd/T4fzPM7BHasKlI6P.toml)
pairs an explicit feat reference with an alias.
[Reflect Spell](../../crates/atlas-record/src/progression/records/feats-srd/k72W0qMXsX5ekJTF.toml)
accepts either variant. [Pactbinder Dedication](../../crates/atlas-record/src/progression/records/feats-srd/uD8J9wAE3KB2w0Cf.toml)
combines a skill minimum with a choice and separately grants increases.
Retain the author's original wording even when punctuation is missing.
Keep unstructured conditions in their written alternative. Verify the
source field, grouping and link locations with the
[prerequisite audit](developer-commands.md#review-prerequisite-links).

Scoped casting entries name the written spell operand and a verified
`spells-srd` target. They resolve through the typed casting parser. Check
that the owner’s written slot or other access qualification still applies
to the exact spell. A Remaster Changes entry can establish a rename.
Merged entries need owner-specific evidence, such as Wild Lights naming
and modifying Light. For a merged feat that grants a choice, check the
selector flag or roll option, its exact value, and its grant together.
Witch’s Armaments must supply the hair attack through the hair option.

Setup with local Foundry source fingerprints the compiled catalog and refreshes
published prerequisites when mappings change. The progression recipe is checked
when a workspace opens. Advance it for interpretation changes that require
existing workspaces to refresh before reading. Capture the baseline and
candidate with the same catalog when testing a source-only change.

Review the authored grouping and residual wording for owner-scoped mixed
prerequisites. Compare the prerequisite occurrence paths across the full corpus
after a source update. For Avowed Insight, check both exact Yaksha heritage
records and their current Additional Edicts. Each must require confronting its
stated creature types. Keep the general edict condition alongside the verified
options. Those names are inferred routes in Progression, so the authored clause
has no inline link to either heritage.

When updating the Foundry pin, also compare the derived feat access set.
Review renamed or split archetype pages, listed dedication ownership, and
`Additional Feats` level bands and qualifiers. For example, Dual-Weapon Reload
is a level 1 Gunslinger feat and is offered at level 4 by Dual-Weapon Warrior.
Check both levels and the exact journal destination. A feat mentioned in a
description needs an explicit listing or checked grant to establish access.
For a multiclass selector, verify the class named in its prose and any
level cap against its `ChoiceSet` and corresponding `GrantItem`. Check
class-archetype entries against their class restrictions and authored
dedication slot, including the rule that supplies the exact dedication.
Keep the relevant record or page key for unverified references. Follow the
[rule review procedure](#resolve-disputed-progression-rules) for disputed
wording. After refreshing the reference data, run the index validator and
inspect both sides of representative routes in Progression.

For reviewed action mappings, verify the exact title and root action in
`actionspf2e`. Check the dependent feat's wording when an action shares its
name with a class feature or feat. A source record that grants the action can
be a separate character option. Check it independently from the prerequisite.

For [shared decision routes](../../crates/atlas-record/src/progression/decisions.json),
compare the exact provider, receiver and indexed source digest with the
pinned record. Check the rule positions, grant handoff, selection count,
benefits withheld by the provider, and written exceptions before updating
a digest. Verify candidate membership and both directions of each changed
fact on a private refreshed reference. A prompt label or common result set
alone cannot establish that two decisions are the same.

For [class-choice qualifiers](../../crates/atlas-record/src/progression/class_choice.rs),
check that each class feature's `ChoiceSet` still filters on the expected
`item:tag:` and that the paired `GrantItem` still uses that selection's UUID.
Check the option records' class trait, `system.traits.otherTags` and exact names in
the same source revision. Inspect changed prerequisite links and confirm that
each alternative list still preserves the written choices. The link diff may
stay empty when a selector changes, so check the selectors directly.

When proficiency text changes, compare the full prerequisite expressions as well
as the link diff. Check that shared ranks and armor or save qualifiers still
produce the authored conjunction or alternatives. Rank-only changes may have
no record edge. For mixed alternatives, check that any linked operand still
has a matching source title and that its reverse row is marked as alternative.

When casting prerequisites change, confirm the exact spell title in
`spells-srd` and check any written cantrip or focus qualifier against the
spell's traits. Check the full expressions for preserved AND and OR grouping,
including choices that pair a spell with a feat or an attribute threshold.
Review remaster name changes separately, since a renamed or merged spell can
change which record the original wording refers to.

Use `pinned_qualified_casting_uses_the_written_grants_and_separate_casting_facts`
to check the casting source witnesses on the new pin. Verify a qualified
spell's exact identity and the grant's written category, including prose
grants such as Blessed One's devotion spell and Dragon Disciple's bloodline
spells. Check spell-list choice and casting tradition separately. Innate
origins and whether a spell is in a repertoire are facts about the character's
grant or casting entry. Compare both the full expression and its exact target,
since the same destination can occur with different requirements.

### Proficiency grants

Read the description, recipient, structured rules and referenced choices
together. Keep a complete structured award automatic. When passive training
depends on prose, use the [record file](../../crates/atlas-record/src/progression/records)
for the provider under `<pack>/<record-id>.toml`.
For example, [Champion Dedication](../../crates/atlas-record/src/progression/records/feats-srd/0YjetnLVIUz9zQt5.toml)
claims only the Religion rule and adds a fallback. Its other proficiencies
remain independent.

1. Set `owner` to the canonical record key. Put the digest in `[training]`.
   Use `[evidence]` for a separate correction or linked grant. A reviewed
   temporary grant or restriction uses `[grant]` and cannot also claim training
   or evidence. Prerequisites can coexist with either form.
2. Give each `[[training.award]]` a distinct, stable source key and a unique
   verbatim `clause`. List consumed paths in `claim`. If a path occurs
   several times, identify which occurrence to use within that path, starting
   at zero, as in [Automaton Lore](../../crates/atlas-record/src/progression/records/feats-srd/CF43oiymCFVVEkVS.toml).
   Every occurrence participates in the source digest. Claim complete
   decisions once. Identify each prompt in `prompts` by its flag. A shared
   prompt can support several awards. Use `key = { prompt = "flag" }` for
   an award keyed to the prompt itself. If a fixed training rule conflicts
   with a named choice, identify the disputed skill and exact sentence in
   `conflict` as in [Lizardfolk Lore](../../crates/atlas-record/src/progression/records/feats-srd/FhCsnHjdIUyKteCM.toml).
3. Omit `grant` to retain the claimed base. Otherwise describe the
   subjects and any selection, prior rank or later stages using the
   [award fields](../../crates/atlas-record/src/progression/outcomes/evidence/types.rs).
   A lesson's `source` is its zero-based position in the award's `claim`
   list. Use flags for `prompt` and `different`. The initial rank defaults
   to Trained. Use `rank = "trained_or_expert"` for training that becomes
   Expert when the character is already trained. This form replaces explicit
   ranks and stages for that lesson.
   Use `fallback` for a substitute and specify whether it replaces
   the entire award or only affected subjects. Keep independent checks
   in separate awards. For example, [Hellknight Signifer Preferment](../../crates/atlas-record/src/progression/records/feats-srd/62hpJOuvYYSa4X7u.toml)
   replaces Intimidation alone. [Provocator Dedication](../../crates/atlas-record/src/progression/records/feats-srd/VJ3wIsfmabK02SNg.toml)
   replaces Performance and the named choice together. Use a specific name
   like `Warfare Lore` for a named subject and `any_lore` for an open pick.
   For a choice whose label determines the skill, use `options` as in
   [Orc Warmask](../../crates/atlas-record/src/progression/records/feats-srd/1HsH8hE79MDsi8kK.toml).
   Check the entire option set before using it to prove a simultaneous
   feat prerequisite. For a skill substitute tied to one selected option,
   `selected = true` excludes that option. List only additional exclusions
   in `except`.

   When a feat replaces another feat and awards training at the same time,
   use `[training.award.with_replacement]` as in
   [Cataphract Fleshwarp](../../crates/atlas-record/src/progression/records/heritages/PQuJEYI0UFl8W7fH.toml).
   Copy the original GrantItem UUID into `original_uuid` on the parent
   `[[training.award]]`. Keep its authored spelling even if it uses the feat
   name. Put the two record keys and the exact condition in the nested
   table. Check both written links and the original rule in the same corpus.
   The condition describes the branch to readers.
   Keep a duplicate-training fallback inside that branch. Verify both
   directions and confirm the original feat no longer appears unconditional.
4. For a new declaration, start with a digest of 64 zeros. Run the source
   audit below. It reports the computed digest on the left of a mismatch.
   Before accepting it, review the full passage, adjacent conditions, action,
   level, rule values, predicates and option order. Verify that an altered
   witness withholds the claim and leaves independent awards intact.
   Follow the [reference refresh policy](../architecture/artifact-contract.md)
   for any change to replay semantics, including data-only edits.

Start the coverage check from source declarations, including providers
with no current outcomes. For a skill selector, follow the flag to its
consumer and check each path, option predicate and resulting rank.
For daily RollOption training, use `daily_choice` in `[evidence]` as in
[Ancestral Longevity](../../crates/atlas-record/src/progression/records/feats-srd/WoLh16gyDp8y9WOZ.toml).
Check the option identifier, prior rank, written expiry and any explicit
restrictions. If expiry depends on another source, check that parent too.
Check an explicit link against the recorded resolution as well as the
target record. Test an ambiguous name with the original target still present.
A limited award without reviewed terms has unknown duration and cannot
prove permanent training. Test a separate permanent skill in the same record.

For inherited Lore, declare the passage and its evidence in `[lore.inherit]`.
Use `via` to identify a written grant, GrantItem, mirrored schedule or
background slot. List named topics once. Omit topics for an open pick.
Set `either` only for alternatives. Keep the rank schedule on
[Additional Lore](../../crates/atlas-record/src/progression/records/feats-srd/BocFD2KV0qgUC76x.toml).
Check independent awards when the target disappears. For a named background
alternative to a restricted topic, bind both to the clause in `[lore.alternative]`.

Use `[selection]` for a reviewed feat pool. Check the level, category, SHA-256
of the original description and selection rules. Improved Flexibility’s second
pick is derived from both providers. For `[capability]`, check the clause and
the structured operation separately. Change each witness in a fixture and
verify the affected benefit disappears or retains only its independent support.
See the [declaration types](../../crates/atlas-record/src/progression/outcomes/evidence/admission.rs).

Compare all rules that consume the same daily choice. Identical effects
share the first witness. Conflicting effects withhold the choice for review.
For scheduled picks such as [Tome](../../crates/atlas-record/src/progression/records/classfeatures/oADE2kM43wpF7MT5.toml),
compare effects within each pick and rank. Separate choices can grant the
same rank. Record prohibited uses in `rule.prohibited` for either form.
Silence about prerequisites does not grant permission.

For armor ranks that depend on a written condition, use `armor_ranks`.
Check which categories supply the rank, which receive it, and where
the increases stop. Each target cites its own rule digest. Set
`rule.training.kind` to `shared` if the main clause grants training,
`separate` with `rule.training.clause` for another passage, `subfeature`
for independently recorded training, or `none` for upgrades alone. Use
[Avenger](../../crates/atlas-record/src/progression/records/classfeatures/ONKUKCdsbGwhVoUb.toml)
for a class feature trigger and written training, or
[Invulnerable Rager](../../crates/atlas-record/src/progression/records/feats-srd/FGtiEx0yYHu16mN1.toml)
when a subfeature establishes training independently.
[Signifer Armor Expertise](../../crates/atlas-record/src/progression/records/feats-srd/wDo5dsSmyJqfmPgj.toml)
checks a rank the character already has. Keep ordinary structured
proficiencies on the shared interpreter.

For a replacement, verify which picks it replaces, which subjects remain
eligible and whether the condition refers to automatic or prior training.
For conflicting evidence, test a corrected clause, a moved declaration
and an independent award of the same skill. Compare discovery with
qualification at the point of the award.

Before changing the source pin, declarations or training interpreter, capture a local
report with `ATLAS_PF2E_SOURCE` set to the pinned checkout. Keep the old
report and use a new output path for the second run.

```sh
ATLAS_TRAINING_REPORT=/tmp/atlas-training-before.json \
  cargo test --locked -p atlas-record --lib audit_proficiency_sources -- --ignored
# After the change
ATLAS_TRAINING_BASELINE=/tmp/atlas-training-before.json \
  ATLAS_TRAINING_REPORT=/tmp/atlas-training-after.json \
  cargo test --locked -p atlas-record --lib audit_proficiency_sources -- --ignored
```

The scan starts with raw documents, including those with no indexed awards.
It groups leads for review and checks inline replacements and sibling
awards independently. The pack digests cover the original evidence and
resolved branches. A baseline comparison fails on any change and reports
new, changed and lost fields. Compare each fragment with its context,
predicates, options and resulting branches. Check the actual beneficiary.
A bonus that depends on proficiency and a companion's training do not
grant a character a rank. A reference to a skill supplied by a previous
selection needs evidence of that selection. Confirm these limits again
when the source changes.

Resolve gaps, add regression cases and review the remaining differences
before updating the affected digests in
[the developer audit](../../crates/atlas-record/src/progression/outcomes/audit.rs).
Rerun without the old baseline to verify the new pin. Keep the full reports
local.

The pinned Lore check compares written and structured subjects for the
same award before applying reviewed corrections. Check literal targets,
dynamic option labels and values, and background slots. Read the raw
rules even for providers with no interpreted results. For a printed table,
match the original option identifier and compare every column before
applying a correction. Keep unusual source mappings in the checked TOML
catalog. Verify that repairing the automation makes its correction stale.
A rule number locates the evidence. Check the prompt binding and the
actual operation, rank and predicates before replacing it. Change one option at a time
and keep an unrelated award in the fixture. Remove and restore the linked
feat to check that duplicate automation cannot restore independent floors.

Inspect the provider, field and original clause when a check fails. If the source now agrees, remove
the stale correction. Where a shared interpretation cannot resolve an
exception, use a `named_lore` rule in the provider’s `[evidence]` section with the
expected original subject in `replaces`. Verify the written destination
and the Additional Lore dependency before accepting its increases. Check
that the other skill awards survive a change to the disputed field.

Run `cargo test --locked -p atlas-record --lib progression:: -- --include-ignored`
against the pin. Compare the resulting provider grants with the searchable
occurrences and reverse rank pages. A new skill option can change the exact
matches without changing how many choices a character gets. For an unknown
Lore family, keep the written restriction on the provider. Do not add an
unrestricted Lore match to make that source discoverable.

### Companion acquisition routes

Review [the companion catalog](../../crates/atlas-record/src/progression/companions.toml)
alongside the prerequisite link audit when changing the Foundry pin. Use one
exact root key per option that supplies a familiar, animal companion, or
construct companion. Keep conditional choices and special-access paths on
their own entries, and reuse literal grant declarations for the verified
steps. Cite the affected source description or rule in the source-update
review. Keep full prose in the source record.

Compare each catalog key and its authored description against the new pin.
Search new and changed class features, feats and boons for companion grants.
Verify the selector, selected option tag, grant target and any predicate
that controls acquisition. In particular, check Druid Dedication's order
membership against Animal Order's actual feat grant. A link to Pet, an
ability upgrade or access to a companion form alone does not establish the
capability. Confirm the three acquisition lists on the full-corpus preview.
The compiled catalog participates in reference freshness, so ordinary
source-aware setup republishes the private preview when it changes.

## Equipment family review during a source upgrade

The [equipment family files](../../crates/atlas-search/families/equipment) are
maintained with retrieval. Each TOML file declares one family. Its filename stem
is the stable family ID, regardless of its subdirectory. The family page uses
this ID in its public URL, so keep the stem when moving or renaming a family's
display title. Declare the expected
item type and applicable category or weapon group once per family. Each member
has its exact Foundry key, expected name, and display attributes or weapon
compatibility evidence. If the source establishes that a consumable belongs to
the family and Foundry assigns it a different category, declare that exact
member's expected `category` and explain the relationship in the source note.
This only affects verification of the declared member. File order defines the
progression unless `order_by_level = true`.

In [exclusions.toml](../../crates/atlas-search/families/equipment/exclusions.toml),
each entry blocks Possible variants suggestions between its two sides in both
directions. In `between`, use `{ family = "family-id" }` when the rule applies to
every concrete member of that family. Adding a member extends the exclusion.
Use `{ records = [...] }` when the rule applies to specific records. Put the
exact Foundry name beside each listed key as a comment and give every entry a
`source_note` that explains why the sides should stay separate.

Use [shared family axes](#shared-family-axes) when equipment varies along
several independent dimensions. For a source
record that describes a set of variants, add a `general_records` entry with
its exact key, expected name, and an explicit `scope`. A scope that fixes some
axes covers the matching members. Use `scope = {}` for a record that describes
the whole family, including families without axes. Each concrete member can
have at most one overview, so a whole-family overview covers the family on its
own. See [Specialist's Ring](../../crates/atlas-search/families/equipment/options/specialists-ring.toml)
for a whole-family overview and [Potion of Resistance](../../crates/atlas-search/families/equipment/options/potion-of-resistance.toml)
for grade-specific general records and [Alloy Orb](../../crates/atlas-search/families/equipment/options/alloy-orb.toml)
for a family with a missing combination.

Cargo checks the authoring files and bundles them with Atlas. When changing the
source pin, compare names, compatibility fields, and any weapon ammunition
references against the new source. Review new candidates and exclusions before
editing membership. The source note records why the members belong together
for future maintainers. Explore falls back to possible variants when a reviewed
set no longer matches the active reference data. If a general record no longer
matches, Explore omits its links in both directions and still shows any verified
concrete slices.

For a baseline comparison, run the [equipment family audit](developer-commands.md#review-equipment-families)
on a private workspace for each candidate source revision. Compare audit records
by Foundry key. Use the grade proposal report to find progressions where every
member returns the same complete, unambiguous group, the grade labels advance
with item level, and the publication and edition agree. Each proposal includes
the member keys and source paths. Check those records and look for missing
siblings, same-name editions, or related accessories before adding a family file.

## Shared family axes

For families with several independent dimensions, declare ordered `axes` and
their options. Give each concrete member one `coordinates` value per axis.
Use option labels for display and keep the keys and names from the exact
Foundry records. Leave absent combinations out of `members`. Both catalogs
use this declaration. Axes and options appear in file order. Equipment and
compact creature family pages offer **All variants** alongside the grouped
views, using the same verified member list. The first grouping opens by
default. Set `all_variants_by_default = true` to open the flat list. A
creature family with explicit peers lists the members and shows each member's
blocks together.

The optional `alternatives_label` sets the heading for siblings that differ
along just one axis in Explore. [Adamantine Dragon](../../crates/atlas-search/families/creatures/adamantine-dragon.toml)
uses it for age and form. Add coordinates to concrete variants only.
Equipment overviews have their own `scope`. Named creature relationships
have their own `named_base`.

## Creature family review during a source upgrade

The creature family files in [the retrieval catalog](../../crates/atlas-search/families/creatures)
use one stable ID per TOML file. Use the compact form for alternate blocks
of one subject. Define `[[peers]]` with a stable family-local `id` and a
display `name` when the family contains distinct individuals or roles. Assign
each exact block to its `peer`. One block is enough for a member, and
version coordinates distinguish blocks within that member. The
[Kasesh Triarchs](../../crates/atlas-search/families/creatures/kasesh-triarchs.toml)
have one block each. The
[Smokesight Wights](../../crates/atlas-search/families/creatures/smokesight-wights.toml)
have Standard and Elite blocks for each role.

Verify each exact actor key and expected title
against the candidate source. Set a named member's `named_base = { key = "...", name = "..." }`
to connect it to an exact base actor. Atlas shows the link in both record readers.
The base may be in any family or have no family. On a compact family page,
a named member whose base is in the same family appears under **Named creatures**.
An explicit peer keeps its place under **Family members**.

Set `searchable_label = true` on an explicit member label when the reviewed
source establishes that label as the creature's name. Search and strict
resolution match it as a normalized exact alias while preserving the indexed
Foundry title. Set `omit_axis_qualifiers = true` on families whose member names
already describe all their coordinates. Axes still drive the grouped views
where available and the sibling links within each creature member.

A Search page looks up only creature keys in the reviewed catalog. A key
must still have the expected name and kind. A scenario member with no reviewed
label uses its token name when available and otherwise the indexed title.
When checking display changes, include repeated keys and creatures without
tokens. The page should read missing labels in batches and preserve row order.
The focused test `page_projection_skips_non_creatures_and_batches_only_missing_labels`
counts membership lookups, SQL reads and source decodes.

1. Run the [creature audit](developer-commands.md#review-creature-families) against
   the Foundry revision under review. Compare by exact actor key. A shared token
   name within a publication, a shared descriptive blurb within a source
   directory, or an explicit **Variant** blurb can identify a candidate.
   Descriptor grouping ignores a leading Variant marker and recognized leading
   gender descriptors. The report preserves original blurbs and source paths.
   Compare the actor records,
   including signature abilities, strikes, and equipment. Matching stat blocks
   can establish a named-base relationship. Consult the adventure for claims
   about which stat block to use in a specific encounter. Use source evidence
   to distinguish separate individuals or roles from alternate blocks of one
   member. A renamed or unavailable record is omitted until its declaration
   can be verified again.
2. Check the [family TOMLs](../../crates/atlas-search/families/creatures) and
   [review notes](../../crates/atlas-search/families/creature-review.md). A group
   whose actors all belong to one verified family is covered. Carry forward
   recorded decisions while their evidence still applies. Review unresolved
   or cross-family groups that lack a decision. On source upgrades, revisit a
   decision when membership, titles, or relevant source facts change, including
   changes where the actor keys stay the same.
3. Put accepted relationships and their source notes in the TOMLs. For a
   rejection or deferral, record the exact unresolved actor names and keys,
   the reviewed source revision, the reason, and what would reopen the decision
   in the review notes. Link to any accepted family involved in a partial
   decision. Keep concrete discovery gaps there so a later pass can test them.
   Report batch counts and validation in the PR.

Declare party level ranges in the actor's reviewed scenario uses. Each use
has its own identifier and may include a Challenge Point threshold when the
source establishes it. For actors with reviewed scenario uses, Atlas displays
the Foundry token name when available, with the actor title as a fallback.
Keep descriptors that identify the creature or its form in the display title,
such as **Prefect (Fist)** and **Prefect (Electrowhip)**. Put instructions about
when to use the stat block, including party levels and Challenge Point thresholds,
in the reviewed scenario uses. Set a member's `label` when the token name omits a
distinguishing form or the default title includes scenario instructions. The actor's
publication supplies the adventure title, and its source creature level supplies
the level used by Search. Atlas projects one display title for the browser and CLI.
When that title differs from Foundry's, the record summary preserves the exact
name in `source_title`. Family pages
can group verified scenario uses by party level range, with each actor once
per applicable range. If every variant appears in exactly one known party
range, **Party levels** takes the place of any authored grouping with the
same member groups. The authored coordinates still drive sibling links in
Explore. Keep explanations of the relationship and scenario evidence in
the source note.

An override declares a base, a Weak or Elite adjustment, a reviewed use ID,
and an exact published target. Include a source note explaining when the
target applies and any custom mechanics. When adding an override or upgrading
the source, verify that both records belong to the same adventure and check
their usage conditions. Test the target's source adjustment and
effective stats, including published records whose stats already include the
adjustment.

## Review canonical creature links

When a publication repeats a creature without changing its stat block or its
encounter-specific rules, record the relationship in the
[creature copy catalog](../../crates/atlas-search/families/creature-copy-links).
Compare the complete source actors and read the copy's published encounter and
scaling instructions. Follow [Eloko's declaration](../../crates/atlas-search/families/creature-copy-links/eloko.toml)
for the exact keys, titles, edition, and source note.

Atlas checks those facts against the indexed source summaries when opening the
copy. If either record is renamed or disappears, Atlas omits the link. Source
text updates can keep the link as long as the declared identity still matches.
Both records retain their exact identity in discovery and saved references.

## Review creature adaptations

Use [Adapted from](../../crates/atlas-search/families/creature-adaptations.toml)
when an authored creature stat block modifies a verified template. For example,
the Foundry actor for Naiad Water Defender in *A Foot in the Door* has the
`system.details.blurb` value `Variant gang leader`. Its block retains the
NPC Core Gang Leader's Brutal Rally, Gang Up, and Quick Draw and uses aqueous
strikes and Animal Empathy.

Verify the exact actor keys and titles at both ends. Establish the relationship
from a source citation or corroborate the authored Variant line with
distinctive mechanics. Check the source when several records have the same
title or mechanics. Record the audit case, source location, and evidence in the
declaration. Keep unresolved donors in the audit review notes.

The link points from the adaptation to its template in the record reader and
CLI. Family membership needs separate supporting evidence. An existing named
base link to the same actor already gives the reader the source destination.
Use the canonical-copy declaration for unchanged reuse. Recheck an adaptation
when either pinned actor's title, source, or relevant rules change.
