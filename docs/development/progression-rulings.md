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

[class]: https://2e.aonprd.com/Classes.aspx?ID=69
[faq]: https://cdn.paizo.com/pathfinder/faq
[features]: https://github.com/foundryvtt/pf2e/tree/52dfeee703b887237f5e454747bcae45b136f9af/packs/pf2e/class-features
[journal]: https://github.com/foundryvtt/pf2e/blob/52dfeee703b887237f5e454747bcae45b136f9af/packs/pf2e/journals/classes.json
[psychic]: https://2e.aonprd.com/Classes.aspx?ID=68
