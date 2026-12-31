# Progression rulings

These decisions explain how Atlas resolves questions that span records. Follow the
[source review procedure](source-research.md#resolve-disputed-progression-rules)
when revisiting them.

## Second Adept

In ordinary thaumaturge progression, **Second Adept grants the remaining
adept benefit at level 11.** The player chooses which implement to
upgrade at level 7. The order in which they acquired the implements has no
effect on either upgrade.

In the [remastered thaumaturge class][class],
Implement Adept lets the player upgrade either implement. Second Adept refers
to “your second implement.” Reading this as the implement acquired at level 5
would award the same benefit twice if the player upgraded it at level 7.
The [Paizo FAQ and errata][faq] reviewed for this decision did not resolve
that case.

In [Foundry PF2e 8.7.0][features], `implement-adept.json` and
`second-adept.json` both read `flags.system.thaumaturge.adeptChoices`. Each
implement adds its own benefit with a condition that excludes it once gained.
For example, `shield.json` excludes Shield’s benefit when the character has
`feature:adept-benefit-shield`. That leaves one eligible benefit at level 11.
Atlas follows this reading because it preserves both level 7 options and
gives each implement its upgrade exactly once.

For example, take Regalia at level 1 and Shield at level 5. If you upgrade
Shield at level 7, you gain Regalia’s adept benefit at level 11. If you
upgrade Regalia, you gain Shield’s. Neither case offers another pick at 11.

## Psychic rank 10 slots

Count **one base rank 10 spell slot at both levels 19 and 20.**
Mind Over Matter grants a second slot at level 20 if the psychic takes the feat.

The level 20 row of *Psychic Spells per Day* in
[Foundry’s PF2e 8.7.0 class journal][journal] shows two rank 10 slots. Its
footnote points to Infinite Mind. The [remastered class table][psychic] shows
one slot at both levels. Infinite Mind grants one slot and explicitly ties a
second to Mind Over Matter. The pinned `class-features/infinite-mind.json` and
`feats/class/psychic/level-20/mind-over-matter.json` agree with that rule.

A level 20 psychic who takes another feat keeps one rank 10 slot.
Counting the journal’s two slots as the base and then applying Mind Over
Matter would incorrectly give a psychic with the feat three.

## Deity lists with lower ranks

Use the rank on the deity’s list to describe the cleric list addition. Keep
the spell’s own rank as its minimum casting rank. Display both when they
differ. A list entry alone gives no permission to cast below that minimum.

In [Foundry’s deity records][deities], The Last Breath lists Prismatic Sphere
at rank 7 and Arazni lists Never Mind at rank 5. The corresponding
[spell records][spells] start at ranks 9 and 6 respectively. The structured
lists identify the spell and list rank only. Atlas preserves those values
without changing the base spells, granting slots or assuming a casting exception.

[deities]: https://github.com/foundryvtt/pf2e/tree/52dfeee703b887237f5e454747bcae45b136f9af/packs/pf2e/deities
[spells]: https://github.com/foundryvtt/pf2e/tree/52dfeee703b887237f5e454747bcae45b136f9af/packs/pf2e/spells/spells
[class]: https://2e.aonprd.com/Classes.aspx?ID=69
[faq]: https://cdn.paizo.com/pathfinder/faq
[features]: https://github.com/foundryvtt/pf2e/tree/52dfeee703b887237f5e454747bcae45b136f9af/packs/pf2e/class-features
[journal]: https://github.com/foundryvtt/pf2e/blob/52dfeee703b887237f5e454747bcae45b136f9af/packs/pf2e/journals/classes.json
[psychic]: https://2e.aonprd.com/Classes.aspx?ID=68

## Wizard and Bard spell sources

Use the [pinned class features](https://github.com/foundryvtt/pf2e/tree/52dfeee703b887237f5e454747bcae45b136f9af/packs/pf2e/class-features)
with the class chapter and the four Bard passages in
[the English catalog](https://github.com/foundryvtt/pf2e/blob/52dfeee703b887237f5e454747bcae45b136f9af/static/lang/re-en.json).
A Wizard adds ten cantrips and five rank-1 spells to the book. The
ordinary preparation totals are five and two. A school can add curriculum
choices and restricted preparations. For Rooted Wisdom, combine the
trunk and selected branch before counting picks. A dedication's
qualification alone supplies no school or muse spell.

Keep the advanced school requirement for Tenebrous Freedom even though
the pinned spell prints rank 1. Shadow Veils links Slither to a feat and
Corentyn Armada has no verified Aquatic Arsenal target. Leave those
members unresolved. Breathtaking Influence has its own curriculum, but
the ordinary school selector omits it. Keep the admission gap visible.

For a Bard, only ordinary increases in the class schedule drive the
ordinary repertoire additions. Magnum Opus gives two common rank-10
spells and the table supplies one slot. A heightened version can have
a lower printed rank. A signature designation changes which versions
can be cast without another repertoire entry.

## Archetype spellcasting

Read the [pinned dedication and tier feats](https://github.com/foundryvtt/pf2e/tree/52dfeee703b887237f5e454747bcae45b136f9af/packs/pf2e/feats/archetype)
alongside the [spellcasting benefits](https://github.com/foundryvtt/pf2e/blob/52dfeee703b887237f5e454747bcae45b136f9af/packs/pf2e/journals/archetypes.json).
Keep entry choices, preparation and later additions separate. Wizard
Dedication adds four cantrips to the book and allows preparation of two
from it. Druid Dedication allows preparation of common primal cantrips or
ones learned or discovered. Basic Cleric Spellcasting permits preparation
of deity spells in appropriate archetype slots. It supplies no divine font.

For a Cathartic Mage, the absence of slot casting opens a new repertoire.
A prepared caster can prepare an extra cantrip each day. A spontaneous
caster adds one to the existing repertoire. Each path has its own source
and conditions. Count only the applicable alternative.

Use the Basic feat’s learning terms when a later tier adds a rank.
Keep the printed level threshold even when the feat becomes available
later. For example, Basic Beast Gunner Spellcasting first becomes
available at level 8. Its level 6 milestone cannot be used to display
a level 6 grant from that feat.

## Dependent spell choices

A selection shared by several suppliers has a single allowance. A spell
listed by both a school and its branch still costs one pick. Later
selections of a repeatable feat can have different eligible members.
Reclaimant Plea offers six spells initially, eight on the second selection
from level 14 and nine on the third from level 18. The rank-7 increase
requires the third selection. Reaching level 18 alone does not grant it.

Divine Access borrows a deity’s listed spells through a domain of the
selected mystery. Preserve the original list rank and provider on each
offer. The Oracle schedule supplies the earliest repertoire entry for a
selected spell. A spell already granted by that mystery gives no extra
selection. For a discrepancy between listed and printed rank, leave the
timing unresolved unless another rule explains the difference.
