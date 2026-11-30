# Creature family review notes

Use these notes with the [creature family review procedure](../../../docs/development/source-research.md#creature-family-review-during-a-source-upgrade). The [family TOMLs](creatures/) record accepted relationships and their sources. Entries here record reviewed exceptions and open questions.

The entries below were reviewed against Foundry PF2e revision
`28d9d156f252d084371d994dc359509b49eadf18`. The accepted families and remaining
comparisons in the later same-publication pass were checked against
`52dfeee703b887237f5e454747bcae45b136f9af`. Actor names are exact Foundry titles.

## Keep separate

### King Stankus and Poppy

*The Dragon's Crown* uses the placeholder token name `NPC` for unrelated
creatures. King Stankus is a goblin aberration and Poppy is an animal with a
different stat block. Revisit if the actor set changes or the source establishes
a relationship.

- King Stankus (`dawn-of-the-frogs:YPyw9jQlFnb5iHwq`)
- Poppy (`dawn-of-the-frogs:rB5PGOKN1b8SukWs`)

### The Dead God’s Hand NPC token

The four actors share the placeholder token name `NPC`. Their source
descriptions and stat blocks identify an apprentice armorer, an Azlanti
noble, an anadi torturer, and a hryngar cleric. Revisit if the actor set
changes or the source establishes a relationship.

- Blostin (`the-dead-gods-hand-bestiary:GEMV5dcsfSfExOkY`)
- Lord Pandelay (`the-dead-gods-hand-bestiary:O7dYMUmjENgExuFr`)
- Shulgurk (`the-dead-gods-hand-bestiary:oFK6kZAsaCe2Th41`)
- Zulgara (`the-dead-gods-hand-bestiary:zFTfx1Q0oJxk8Bno`)

### Sandpoint bards

*Seven Dooms for Sandpoint* identifies Arika Avertin as a mercenary working
for Kaleb Valdemar and Jordus Munt as the leader of the Devil's Disciples.
The two actors share a class and ancestry descriptor. Their biographies,
affiliations, and stat blocks support keeping the records separate.
[Published adventure](https://pt.scribd.com/document/862240884/A1-Seven-Dooms-for-Sandpoint-Campanha-Nivel-4-a-12-PF2E)

- Arika Avertin (`seven-dooms-for-sandpoint-bestiary:LKg7AOq8OsUp0Ulm`)
- Jordus Munt (`seven-dooms-for-sandpoint-bestiary:icF60MINRdmMu5Li`)

### Reviewed cross-publication comparisons

- **Human Bandit.** The *Lost on the Spirit Road* actor
  (`pfs-season-1-bestiary:Gs2zYE86QGrDzCrv`) shares a generic role with
  both *A Curious Claim* blocks (`pfs-season-1-bestiary:aWiBgV5B9sIO7UtN`
  and `pfs-season-1-bestiary:mWzScgUiWAGEb0RE`). Their strikes and abilities
  differ. Keep separate unless a source or a distinctive stat-block match
  establishes a relationship.

### Additional descriptor matches that stay separate

The PF2e 8.7.0 audit matched these descriptions. Reopen the cases if the
publication establishes a specific affiliation or a distinctive shared
stat block.

| Publication and case | Exact Foundry actors | Evidence and next check |
| --- | --- | --- |
| Pathfinder Adventure Path: Gatewalkers · 46 | The Guest (`gatewalkers-bestiary:FGOMsKi1Z0a7uJJy`)<br>Ilakni (`gatewalkers-bestiary:PAQHiQqCcfFo8koZ`) | The Guest and Ilakni share the fleshwarp ancestry descriptor. The Guest uses Fall Apart and Trigger Memory, while Ilakni has a different combat kit and no shared signature abilities. Keep separate unless encounter or lore text establishes a specific connection. |
| Pathfinder Kingmaker · 71 | Grigori (`kingmaker-bestiary:Bq2eST0Ke4MnKXgR`)<br>Quintessa Maray (`kingmaker-bestiary:VEWrS5u71szMrhs4`)<br>Annamede Belavarah (`kingmaker-bestiary:hLvxvLere6DruDLJ`) | Kingmaker identifies Grigori as Pitax’s infiltrator and orator. Quintessa Maray and Annamede Belavarah have their own titles, weapons and action kits. Their shared human bard descriptor supplies neither a common stat block nor one specific role. Revisit if the published adventure establishes a more specific affiliation. |
| Pathfinder Kingmaker · 72 | Foras (`kingmaker-bestiary:2mkfF43tP8IGVfBz`)<br>False Priestess (`kingmaker-bestiary:ZPm7WqgQTjysuTiT`) | Kingmaker identifies Foras as the occult leader who founded the Candlemere cult. False Priestess is a different actor at a different level, with independent spellcasting and no matching signature ability. Revisit if source lore establishes an affiliation. |
| Pathfinder Kingmaker · 73 | Eobald (`kingmaker-bestiary:3xHHKI7PGQN218aL`)<br>Imeckus Stroon (`kingmaker-bestiary:XydYK1C7RFDqKine`) | Eobald and Imeckus Stroon have different strikes, spell kits, and signature actions in Kingmaker. Shared ancestry and spellcasting class alone leave these actors separate. Revisit if the adventure establishes a more specific affiliation. |

## Open source questions

### Guardian’s Covenant

The pinned PF2e revision `52dfeee703b887237f5e454747bcae45b136f9af`
has four Flaming Animated Armor actors with different weapons or attack
effects. Their titles say 1–2. Paizo lists the scenario for party levels 3–6.
The encounter and scaling tables would establish where each armor is used,
whether multiple armors appear together, and which party ranges apply.
[Paizo scenario listing](https://store.paizo.com/pfs-scenario-3-13-guardians-covenant/)

- Flaming Animated Armor (Ashgrip) (1-2) (`pfs-season-3-bestiary:9RI0biNpRaZBU1de`)
- Flaming Animated Armor (Firecutter) (1-2) (`pfs-season-3-bestiary:dYcDARPuNmLlGNuG`)
- Flaming Animated Armor (Holy Hand) (1-2) (`pfs-season-3-bestiary:4paPYhdN4HHT3Orz`)
- Flaming Animated Armor (Leadroar) (1-2) (`pfs-season-3-bestiary:PhnmHglnmoiIb3Al`)

The same encounter material would clarify the roles and selection conditions
for the other shared-token groups from the scenario.

- [Cinder Rat](creatures/cinder-rat.toml) (Ashgrip `S9v8OCktGEL0k6sC`, Leadroar `ATBFj4El0uLXDrjb`)
- [Ghast](creatures/ghast.toml) (Arctic `uJe5OEPDuvIG6eg6`, Heretical `3eowuKJaQ99K8Ofp`)
- [Peryton](creatures/peryton.toml) (Arctic `wqJDAf89wSAdG0qy`, Heretical `ffzfTw9KfaJopkCx`, Rifle Mutation `WpdOwEpoWwxrBUpF`)
- [Thundering Wihsaak](creatures/thundering-wihsaak.toml) (Arctic `gzMCaAr2Bd2gbhrF`, Heretical `BcSac9voqpoDjMTy`, Rifle Mutation `hGu2JDWOAHHMLYeH`)
- [Wasp Swarm](creatures/wasp-swarm.toml) (Arctic `xShj7KlFATzm397y`, Heretical `JZtLQye4QlfFjrYT`, PFS 3-13 `dCljcVK6RAc0Y8Z7`)

All of these scenario actors use the `pfs-season-3-bestiary` pack.

### Risen Runelord of Envy (Prison)

The pinned actor `revenge-of-the-runelords-bestiary:TCnACzhKgO1NB0Zv`
is a level 16 risen runelord. It shares Manifest Runelord's Polearm and
Vanishing Death with the named risen runelords. The prison encounter in
*Crypt of Runes* would establish whose legacy the actor represents and
whether Atlas should present it alongside another block for that individual.
[Paizo adventure listing](https://store.paizo.com/pathfinder-adventure-path-220-crypt-of-runes-revenge-of-the-runelords-2-of-3-p2/)

### Other open cases from the PF2e 8.7.0 audit

The audit uses Foundry revision `52dfeee703b887237f5e454747bcae45b136f9af`.
The case numbers refer to the exact actor sets in the review ledger. The
table records the evidence needed to decide each remaining relationship.
When a grouped case already has a partially verified family, the listed
source question is about the remaining member identity or encounter use.

| Publication and case | Exact Foundry actors | Evidence and next check |
| --- | --- | --- |
| Pathfinder #195: Heavy is the Crown · 19 | Heartbroken Dream (`sky-kings-tomb-bestiary:WDvKBcA5rQKzEwqH`)<br>Enraged Dream (`sky-kings-tomb-bestiary:g7rVihECWjZ7ehDc`) | The two Animate Dream blocks share the Nightmare Tendril, Endless Nightmare, and exact combat statistics. Heavy is the Crown must establish whether they are separately encountered dream spirits or emotion-driven versions of one spirit. |
| Pathfinder Society Quest #17: Escorting a Mirage · 99 | Two-Headed Goat Eidolon (`pfs-season-5-bestiary:FQI8cKxD4A6bG8sJ`)<br>Three-Headed Goat Eidolon (`pfs-season-5-bestiary:tVEpi32axSPlmIjL`) | The Two-Headed and Three-Headed Goat Eidolons share the Markhor and Saanen bites. The encounter text in Escorting a Mirage would show whether the third head is a higher-tier version of the same eidolon or a distinct summoned peer. |
| Pathfinder Society Scenario #3-17: Dreams of a Dustbound Isle · 244 | Smoldering Nightmare (`pfs-season-3-bestiary:2wV0Yv8uQpmRs2E5`)<br>Horrid Nightmare (`pfs-season-3-bestiary:sfStaEmGGvXWftsn`) | The smoldering and horrid blocks share the same strike IDs, Smoke, and Flaming Gallop. Dreams of a Dustbound Isle must establish when a nightmare uses each version, including whether the dream replaces one during the same encounter. |
| Pathfinder Society Scenario #5-11: The Hidden Current · 281 | Salted Ghost Pirate Captain (`pfs-season-5-bestiary:5b0fdcM8fB8DZMz7`)<br>Ulfen Ghost Pirate Captain (`pfs-season-5-bestiary:yDoN1wYdKb3Wlp22`) | The Salted and Ulfen ghost pirate captains share strike IDs, Combat Current, and Savvy Joinin’ Me Crew. The Hidden Current encounter must establish whether these are separate captains or authored weak-to-standard choices. |
| Pathfinder Society Scenario #6-15: Lost and Forgotten · 304 | Azlanti-Altered Lion (Additional Legs) (`pfs-season-6-bestiary:FdyZQfDxEvO7MnJR`)<br>Azlanti-Altered Lion (Armor Plating) (`pfs-season-6-bestiary:I7TDVCaFyCewtz2U`)<br>Azlanti-Altered Lion (Chameleon Fur) (`pfs-season-6-bestiary:ISimjXutJ21dMAef`)<br>Azlanti-Altered Lion (Additional Head) (`pfs-season-6-bestiary:VlIiU3VbBE5Nugfw`) | The four blocks share the lion’s species and combat kit. The Lost and Forgotten encounter and scaling text must establish whether the modifications are separate creatures in one encounter or alternate forms in the same role. |
| Pathfinder Society Scenario #6-15: Lost and Forgotten · 305 | Azlanti-Altered Tiger (Additional Head) (`pfs-season-6-bestiary:1sUmGns35zHA3nyu`)<br>Azlanti-Altered Tiger (Chameleon Fur) (`pfs-season-6-bestiary:MlCk8CjQzR1e1s5g`)<br>Azlanti-Altered Tiger (Armor Plating) (`pfs-season-6-bestiary:b0QDFxRb41HUcG0C`)<br>Azlanti-Altered Tiger (Additional Legs) (`pfs-season-6-bestiary:qmn4OTfp1olFDDfR`) | The four blocks share the tiger’s Pounce and Wrestle kit. The Lost and Forgotten encounter and scaling text must establish whether the modifications are separate creatures in one encounter or alternate forms in the same role. |
| Pathfinder Society Scenario #6-15: Lost and Forgotten · 308 | Elite Congealed Magic (`pfs-season-6-bestiary:XMtgZP2i1lttMf15`)<br>Congealed Magic (`pfs-season-6-bestiary:gjeL6QJBoniPAm4M`) | The String Slime pair has the same Split and Tag Team kit. The Lost and Forgotten encounter must explain how ordinary and Concentrated Congealed Magic relate before grouping them as versions of one role. |
| Pathfinder Society Scenario #6-15: Lost and Forgotten · 309 | Concentrated Congealed Magic (`pfs-season-6-bestiary:agYSQuaxGkFQVBus`)<br>Elite Concentrated Congealed Magic (`pfs-season-6-bestiary:tiPPgdHWXNWE7LKF`) | The Tomb Jelly pair has the same Flesh-Dissolving Acid and Bound in Death kit. The Lost and Forgotten encounter must explain how ordinary and Concentrated Congealed Magic relate before grouping them as versions of one role. |
| Pathfinder #154: Siege of the Dinosaurs · 327 | Sodden Sentinel (`extinction-curse-bestiary:f4H9d0b1vJvxeFqs`) | Siege of the Dinosaurs cites the general Bestiary zombie entry on p. 340 and uses this stat block for five shrine revenants. It does not identify which particular zombie template to link. |
| Pathfinder #174: Shadows of the Ancients · 362 | Aspect of Hunger (`strength-of-thousands-bestiary:wz2788pDzWe52BBE`) | Shadows of the Ancients cites Bestiary p. 59 for the Crimson Worm and p. 6 for the adjustment rules. The pinned corpus contains the different Crimson Worm Statue and lacks an exact Crimson Worm actor for the base link. |
| Pathfinder #191: The Destiny War · 399 | Guardian Aluum (`stolen-fate-bestiary:KPwAtJ0wFmMTFfWV`) | The Destiny War provides a complete stand-alone Guardian Aluum block for the aluum construct. The pinned corpus has no separate Aluum NPC exact key. The charm is an item and cannot serve as the creature’s base. |
| Pathfinder #191: The Destiny War · 402 | Vehanezhad (`stolen-fate-bestiary:6z5AD99UV8IWMtRU`) | The Destiny War, area E2, explicitly cites Bestiary 2 p. 91 for a crystal dragon great wyrm. Vehanezhad’s Reflect Spell and Crystallize Flesh establish the adaptation. The indexed Draconic Codex stages do not contain the cited legacy Great Wyrm actor. An exact compatible pinned source key is required for a base link. |
| Pathfinder #195: Heavy is the Crown · 442 | Heartbroken Dream (`sky-kings-tomb-bestiary:WDvKBcA5rQKzEwqH`) | The two Animate Dream blocks share the Nightmare Tendril, Endless Nightmare, and exact combat statistics. Heavy is the Crown must establish whether they are separately encountered dream spirits or emotion-driven versions of one spirit. |
| Pathfinder #195: Heavy is the Crown · 443 | Enraged Dream (`sky-kings-tomb-bestiary:g7rVihECWjZ7ehDc`) | The two Animate Dream blocks share the Nightmare Tendril, Endless Nightmare, and exact combat statistics. Heavy is the Crown must establish whether they are separately encountered dream spirits or emotion-driven versions of one spirit. |
| Pathfinder #199: To Bloom Below the Web · 450 | Variant Dread Wraith (`season-of-ghosts-bestiary:BQvtFFZIfICblybJ`) | The variant has Draining Presence, Absorb Wraith, and Wraith Spawn. The indexed ordinary wraith does not give an exact Dread Wraith base key. The legacy Dread Wraith citation and an exact indexed equivalent are needed. |
| Pathfinder #200: Seven Dooms for Sandpoint · 459 | Fiendish Flock (`seven-dooms-for-sandpoint-bestiary:RDgoqD06xZDjwPpS`) | The Raven Swarm and Fiendish Flock share swarm mind. The pinned attack and action names differ. The Sandpoint stat block or encounter needs to identify the raven swarm mechanically or establish a more specific shared role. |
| Pathfinder #201: Pactbreaker · 462 | Bystander (`wardens-of-wildwood-bestiary:aUSYu3w1TSufTlLP`) | The exact Guard candidates do not retain the Bystander’s attack kit and represent different publications. Pactbreaker needs to identify the referenced Elite Guard or the encounter relationship. |
| Pathfinder #205: Singer, Stalker, Skinsaw Man · 487 | Silverhand Salvo (`curtain-call-bestiary:ftKv0WsRlX7uasez`) | Singer, Stalker, Skinsaw Man confirms Silverhand Salvo’s identity as the casino’s powerful gambling devil. The pinned corpus contains a Gambling Companion NPC with different traits and no exact Gambling Devil creature block. |
| Pathfinder #210: Whispers in the Dirt · 509 | Ulugurnix (`spore-war-bestiary:mp4ovsYcXGRncFCR`) | The description combines the horned dragon and ghoul templates. The print needs to establish which age and form of horned dragon, and which ghoul mechanics, are actually referenced. |
| Pathfinder #211: The Secret of Deathstalk Tower · 515 | Boggard Cultist (`spore-war-bestiary:E976If3eDLtsZfdB`) | Boggard is a general ancestry. Scout, Warrior, and Swampseer are indexed as distinct roles. The Deathstalk Tower source needs to identify a role before linking an exact donor. |
| Pathfinder #211: The Secret of Deathstalk Tower · 525 | Pukwudgie Scribe (`spore-war-bestiary:lXy7rMV1QMT37xTp`) | The Secret of Deathstalk Tower area H1 gives two distinct scribe NPCs using this one assistant-cleric stat block. There is no separate generic Pukwudgie Cleric NPC in the pin. The adjacent generic Pukwudgie has a different role. |
| Pathfinder #214: The Broken Palace · 537 | Dero Punk (`shades-of-blood-bestiary:7xaJIYGhyJD31lfG`) | The pin has several distinct dero roles and no actor titled simply Dero. The Broken Palace citation or a signature mechanical match needs to establish the donor. |
| Pathfinder #214: The Broken Palace · 542 | Vikandian (`shades-of-blood-bestiary:PdbSy7QbpzOL6TaZ`) | The descriptor identifies a nosferatu swashbuckler. Thrall, Malefactor, and Overlord are separate indexed roles. The source needs to establish which template applies. |
| Pathfinder #214: The Broken Palace · 543 | Idebilor (`shades-of-blood-bestiary:2CTbUmwKQUL2Wlqm`) | The descriptor identifies a vrykolakas cleric. Spawn, Master, and Ancient have different kits. The source needs to identify the underlying template for Idebilor. |
| Pathfinder #214: The Broken Palace · 544 | Vool (`shades-of-blood-bestiary:NDX3PsmoxgHuLdVN`) | The descriptor identifies a morlock rogue. The legacy Morlock and modern Morlock Tinkerer do not establish an exact rogue base. The adventure’s citation or a signature match would resolve it. |
| Pathfinder #214: The Broken Palace · 547 | Losko (`shades-of-blood-bestiary:vJAoejqZeIlf27Mw`) | Losko retains void healing but has different attacks and ghost-like routines from the indexed champions. The Broken Palace text needs to identify its intended legacy skeletal champion relationship. |
| Pathfinder #216: The Acropolis Pyre · 550 | Enraged Spirit (`myth-speaker-bestiary:UtrPweFaxQSDsST9`) | The Enraged Spirit copies the Fisher’s public lore, but the exact records have no matching signature action or strike. The Acropolis Pyre text needs to establish which encounter role the fisher template contributes. |
| Pathfinder #218: Titanbane · 558 | Merfolk Wavecaller (`myth-speaker-bestiary:XXWSvVIZ4HuAFGTX`) | Both indexed actors are titled Merfolk Wavecaller. The Titanbane block uses Drowning Melody, Storm Song, and a claw. The Monster Core block uses Hydraulic Asphyxiation and a dagger. The source must establish a relationship beyond the shared ancestry and role label. |
| Pathfinder #218: Titanbane · 563 | Ungkore Bounty Hunter (`myth-speaker-bestiary:zBkMFaZZAHvivVnh`) | The satyr comparison shares a dagger record but does not retain the Satyr’s Play the Pipes and Sylvan Wine kit. The Titanbane stat block needs to establish whether it has a particular satyr donor. |
| Pathfinder #219: Lord of the Trinity Star · 565 | Kandirvek (`revenge-of-the-runelords-bestiary:YQti84LNgXtaYASl`) | Kandirvek retains the distinctive Omen Dragon kit. The variant blurb does not establish a stage or form. The Lord of the Trinity Star stat block needs to identify the exact donor before adding a named-base link. |
| Pathfinder #220: Crypt of Runes · 580 | Kraken Caller (`revenge-of-the-runelords-bestiary:lY8sJYRA3P6Honx4`) | Sedacthy is an ancestry with several exact role templates. The Kraken Caller’s role or source citation in Crypt of Runes needs to identify the donor independent of the prison excerpt. |
| Pathfinder #221: Into the Apocalypse Archive · 585 | Lythazossa (`revenge-of-the-runelords-bestiary:jcWh8ro0ZSDmVw3N`) | The description combines a cairn linnorm with a ghost body. Into the Apocalypse Archive needs to establish whether its linked origin is the linnorm, the ghost template, or a particular previous individual’s block. |
| Pathfinder Adventure Path #225: Vaultlines · 600 | Echo of Phreygia (`vaultlines-bestiary:MKK1SVHr691Lptrr`) | The Echo shares Ghostly Hand and Rejuvenation with Ghost Mage, common ghost mechanics. The Vaultlines encounter needs to identify the exact prior creature or the ghost role the Echo represents. |
| Pathfinder Adventure Path #225: Vaultlines · 606 | Yig's Faithful (`vaultlines-bestiary:DeHq6FQO3ESrLvsP`) | No exact Last Guardian NPC with an independently verified match was identified. The Vaultlines stat block’s source citation or a precise template comparison would resolve this. |
| Pathfinder Adventure Path #225: Vaultlines · 615 | Skeletal Guardian (`vaultlines-bestiary:k1JfPqmv1M8pJFD9`) | Skeleton is a category. The Vaultlines text needs to identify a specific guard, soldier, or champion donor, or establish a connection to another authored skeleton role. |
| Pathfinder Adventure Path #225: Vaultlines · 623 | Risen Ydrei (`vaultlines-bestiary:lelcAEPz7TWgSZBN`) | Zombie is an undead category. The Vaultlines material needs to identify which zombie template makes the named Risen Ydrei, if any. |
| Pathfinder Adventure Path #225: Vaultlines · 624 | Ghost Mold Zombie (`vaultlines-bestiary:nQMyNbz4dNTN6Ij6`) | Zombie is an undead category. The Vaultlines material needs to identify the template used by the Ghost Mold Zombie before assigning an exact relationship. |
| Pathfinder Adventure Path: Bastion of Blasphemies · 649 | Augsten Arudora (`bastion-of-blasphemies-bestiary:gbuh5CHc7mr2YU2A`) | The published adventure identifies Augsten as a named ogre. It does not resolve which indexed ogre role underlies his Bullying Command and associated abilities. The specific source page for that donor would resolve it. |
| Pathfinder Adventure: Crown of the Kobold King · 707 | Dismemberment Table (`crown-of-the-kobold-king-bestiary:4kAU6bQdEZYCqEh7`) | Animated Object is a family of object templates. The Crown of the Kobold King source needs to establish which base actor, if any, governs this table’s role. |
| Pathfinder Adventure: Prey for Death · 714 | Gorumite Infantry (`prey-for-death-bestiary:VUnzeDyz7gkJbS15`) | City guard is a role covering distinct individuals and troops. The Prey for Death reference needs to establish which indexed guard template underlies Gorumite Infantry. |
| Pathfinder Adventures: Troubles in Grayce · 732 | Animated Wardrobe (`troubles-in-grayce-bestiary:WPP72z4n7z7qTbkq`) | The label refers to the animated object category. Troubles in Grayce needs to identify the specific construct template before connecting the Wardrobe to another actor. |
| Pathfinder Claws of the Tyrant · 755 | Omelia (`claws-of-the-tyrant-bestiary:M2Co6b3pKO3TOWQj`) | Claws of the Tyrant Event 18 explicitly cites Monster Core p. 162 for Ghoul Hunter. No exact Ghoul Hunter record has been identified in this pin. The Stalker and Soldier on that page have distinct combat kits. |
| Pathfinder Kingmaker · 761 | Ankou Assassin (`kingmaker-bestiary:m8kwG6NskYDlBSCy`) | The exact generic Ankou actor is not identified in the pin. Kingmaker’s stat-block citation would establish whether another indexed name covers it. |
| Pathfinder Kingmaker · 801 | Werendegar (`kingmaker-bestiary:qLfHY6uNUQ99NZei`) | The blurb identifies Werendegar as a glimmerling. An exact indexed Glimmerling comparison or the Kingmaker source citation is needed for a named-base link. |
| Pathfinder Kingmaker · 806 | The Wriggling Man (`kingmaker-bestiary:NMCee869vhJjP5Ri`) | The legacy Worm That Walks Cultist is indexed. The named Wriggling Man is described as a wizard with a different spellcalling kit. The Kingmaker citation needs to establish an exact base. |
| Pathfinder Kingmaker · 820 | Skeletal Tiger Lord (`kingmaker-bestiary:vs8QT4LYEcQfA6Us`) | The wording names the Skeleton category. The Kingmaker encounter needs to identify a specific skeleton template or a group of Tiger Lord skeletons. |
| Pathfinder Season of Ghosts Hardcover Compilation · 846 | Animated Axe (`season-of-ghosts-bestiary:V67VC975O8iC1Yq2`) | Animated Object is a category. Season of Ghosts needs to identify the exact object template, if one is cited, or a relationship to another animated object in the encounter. |
| Pathfinder Season of Ghosts Hardcover Compilation · 864 | Kalen Bray (`season-of-ghosts-bestiary:m9A7aYawYu0zkSFY`) | The source identifies Kalen Bray as a named zombie. The published scene needs to identify the zombie template or another actor block belonging to Kalen Bray. |
| Pathfinder Society Quest #17: Escorting a Mirage · 876 | Two-Headed Goat Eidolon (`pfs-season-5-bestiary:FQI8cKxD4A6bG8sJ`) | The source blurb identifies the chimera adaptation. The higher form retains Three-Headed and Three-Headed Strike, and both substitute elemental goat bites for the chimera body kit. The role placement question remains open in case 99. |
| Pathfinder Society Quest #17: Escorting a Mirage · 877 | Three-Headed Goat Eidolon (`pfs-season-5-bestiary:tVEpi32axSPlmIjL`) | The source blurb identifies the chimera adaptation. The higher form retains Three-Headed and Three-Headed Strike, and both substitute elemental goat bites for the chimera body kit. The role placement question remains open in case 99. |
| Pathfinder Society Scenario #3-12: Fury's Toll · 937 | Animated Cookware (`pfs-season-3-bestiary:9FB0dIfsZSk6bdKt`) | The cookware shares construct armor with Animated Armor. It instead uses slam and pot attacks. Fury’s Toll needs to explain the use of the armor template or a separate cookware base. |
| Pathfinder Society Scenario #3-17: Dreams of a Dustbound Isle · 959 | Smoldering Nightmare (`pfs-season-3-bestiary:2wV0Yv8uQpmRs2E5`) | Both blocks retain the Nightmare’s Smoke aura and Flaming Gallop. The scenario placement and selection remain open in grouped case 244. |
| Pathfinder Society Scenario #3-17: Dreams of a Dustbound Isle · 960 | Horrid Nightmare (`pfs-season-3-bestiary:sfStaEmGGvXWftsn`) | Both blocks retain the Nightmare’s Smoke aura and Flaming Gallop. The scenario placement and selection remain open in grouped case 244. |
| Pathfinder Society Scenario #4-08: Battle for Star's Fate · 982 | Bandit Skullcracker (`pfs-season-4-bestiary:ntw6udZsknaAx6Ra`) | The Bandit candidates share Dread Striker but no corresponding strike names. Battle for Star’s Fate needs to identify the exact legacy Bandit base for this role. |
| Pathfinder Society Scenario #5-01: Intro: Year of Unfettered Exploration · 1024 | Baby Brine Shark (`pfs-season-5-bestiary:xtIoQWKv3xBd2gqZ`) | Baby Brine Shark retains a jaw strike but uses Disorienting Dance rather than the ordinary shark’s signature kit. The encounter must identify whether it is an authored life-stage version or a distinct role. |
| Pathfinder Society Scenario #5-11: The Hidden Current · 1048 | Steadied Dohv-Dranna (`pfs-season-5-bestiary:R110GkevjeNDEfNb`) | The blurb names a brain collector and the block has Brain Collector Venom and Collect Brain. No exact living Brain Collector actor has been identified in the pin. The Hidden Current needs to identify the precise cited prototype or indexed alias. |
| Pathfinder Society Scenario #5-11: The Hidden Current · 1049 | Salted Ghost Pirate Captain (`pfs-season-5-bestiary:5b0fdcM8fB8DZMz7`) | Both blocks retain the Book of the Dead ghost pirate captain’s Combat Current and Rejuvenation and share its exact strike IDs. The scenario selection or identity relationship remains open in group case 281. |
| Pathfinder Society Scenario #5-11: The Hidden Current · 1050 | Ulfen Ghost Pirate Captain (`pfs-season-5-bestiary:yDoN1wYdKb3Wlp22`) | Both blocks retain the Book of the Dead ghost pirate captain’s Combat Current and Rejuvenation and share its exact strike IDs. The scenario selection or identity relationship remains open in group case 281. |
| Pathfinder Society Scenario #7-03: A Foot in the Door · 1159 | Naiad Water Guardian (`pfs-season-7-bestiary:UEz33lWdku8n0Mhr`) | The Naiad Water Guardian shares Reactive Strike and public notes with the Unsanctioned Sheriff. Its aqueous attacks and other signature actions differ. A Foot in the Door needs to establish a specific donor or shared role. |

## Deferred decisions

### Authored scaling

**Anatomical Model.** The [family](creatures/anatomical-model.toml) presents
the three pinned actors by party levels. Laboratory A11 on p. 22 of *The
Seven Secrets of Dacilane Academy* prints the 3–4 Elite model at creature
level 5. Foundry reports level 4 for both the ordinary and Elite 3–4
blocks. The printed level 3 Elite for party levels 1–2 has no pinned
actor. Recheck when the source changes.
[Published scenario](https://www.scribd.com/document/704766987/PF2-S02-09-the-Seven-Secrets-of-Dacilane-Academy)

**Alystair Caskwater.** The [family](creatures/alystair-caskwater.toml) uses
both party tiers from encounter A8 of *In the Footsteps of Horror*. Its lower
Vengeful block (`pfs-season-5-bestiary:nMMRUST4ow0kcbTy`) is outside the
available printed excerpt. The lower substitution uses 14–15 Challenge
Points or 16–18 with five or more players. Keep that block selectable by
party tier and revisit its statistics when the lower printed block is available.
[Published quest](https://www.studocu.com/pt-br/document/universidade-federal-do-estado-do-rio-de-janeiro/lingua-portuguesa-na-educacao/pf2-quest-15-in-the-footsteps-of-horror-adventure-guide/149792260)

**The Warden.** The [family](creatures/the-warden.toml) uses the tiers in
the Foundry actor names. Keep both moods selectable. Add selection guidance
if the printed encounter in *The Winter Queen's Dollhouse* is available.

### Source identity and publication

**Quickling.** The [family](creatures/quickling.toml) retains both the
Bestiary 2 and *The King in Thorns* actors as selectable members. Their
Foundry stats match. The printed encounter adds 10 HP at 10–11 and 14–15
Challenge Points. Revisit the scenario guidance if Foundry supplies an
authored variant or Atlas can represent that encounter condition.

**Nuglub.** The [family](creatures/nuglub.toml) includes both scenario
records and Bestiary 2. Foundry encodes the same alignment for both
scenario actors. *The King in Thorns* prints CN, while Bestiary 2 and
*Dacilane Academy's Delightful Disaster* print CE. The existing canonical
link applies to the Dacilane actor. Revisit if the source resolves the
alignment discrepancy.

**Jinkin.** The [family](creatures/jinkin.toml) includes the Monster Core
actor, the two older scenario actors, and the ordinary and Lesser blocks
from Quest 20. The older actors have the same Crafting bonus for traps,
with predicates `trap` and `action:craft:trap`. Monster Core has AC 15
instead of AC 17. Revisit canonical links if the source establishes an
equivalent target for either scenario actor.

**Boggard Swampseer.** The [family](creatures/boggard-swampseer.toml) includes
the Monster Core actor and the three *Lost Legend* actors. The publication,
pack paths, and printed encounter A identify scenario 1-20. The Foundry
titles say 1-24. Pages 21 and 26 document the staff loadouts. The printed
Elite block's level 4, 65 HP, AC 20 and staff attack +12 match the effective
values of both typed Elite actors. Encounter A uses those loadouts as
5–6 scaling substitutions, with the ordinary actor available in both tiers.
Keep both loadouts selectable and recheck the source titles when the pin changes.
[Published scenario](https://www.scribd.com/document/655349423/PF2-S01-20-The-Lost-Legend)

**Rimesnap.** The [family](creatures/rimesnap.toml) uses the two party tiers
printed for encounter A1 of *Upon Wheels and Rime*. The Foundry level 2
Rimesnap (`pfs-season-6-bestiary:GMKVSvtmRxBacSKH`) has AC 21. Both printed
level 2 branches have AC 17 (pp. 19–20). King Rimesnap
(`pfs-season-6-bestiary:MuYMHGLDgd3qBaMB`) has AC 21 and Pine Spray damage
matching Rimesnap's Forces, with Reflex +14 and Will +8 matching Rimesnap
Abandoned (pp. 25–26). Recheck the pinned records if Foundry supplies separate
blocks for the encounter branches.
[Published scenario](https://www.scribd.com/document/863958584/08-Upon-Wheels-and-Rime)

**Gosterion.** The [Phistophilus family](creatures/phistophilus.toml) links
the *Things Go to Hell* actor to the *Monster Core* base as a named
variant. The published encounter names Gosterion and gives him two
escape artifacts. The pinned Foundry actor is titled Phistophilus and
keeps the base combat stat block with Unique rarity.
[Published adventure, Spanish edition](https://es.scribd.com/document/1070186623/Esto-Se-Va-Al-Infierno)

### Marcien's Shadow Doubles

The [Marcien Blakros family](creatures/marcien-blakros.toml) groups the
summoner and his copies by party tier. Encounter A3 gives the copies the
Summoned trait. The pinned 9–10 Shadow Double
(`pfs-season-3-bestiary:xVmDwoBxjKyCihYz`) omits that trait. Recheck if
the pinned Foundry source changes.

### Published adjustments and scaling

**Possessed Clockworks.** The [family](creatures/possessed-clockworks.toml)
uses the tier assignments in encounter C3. In *Signal from the Electric
Laboratory*, p. 16 and the upper-tier stat block on p. 24 name the Possessed
Clockwork Heap (`pfs-season-4-bestiary:c3YWo3zyPsybTYhC`). The 9–10 scaling
sidebar on p. 24 calls the extra heaps Infested Clockwork Heaps
(`pfs-season-4-bestiary:zmOYvFVhxA6zDEBg`). The declaration records the
encounter’s listed tier uses.
[Published scenario](https://www.scribd.com/document/911522564/PF2-S04-06-Signal-From-the-Electric-Laboratory)

**Suhko’s Scrits.** The [family](creatures/suhkos-scrit.toml) uses the
two published blocks from *Within the Prairies*. The encounter introduction
lists Troublesome Scrit (`pfs-season-4-bestiary:tihsW2usCLrMwa2Y`) as
level 3 on p. 14. Both the appendix on p. 27 and the pinned actor report
level 1. The scaling table also adds Meddlesome Scrits at 28–32 Challenge
Points in the upper tier.
[Published scenario](https://www.scribd.com/document/911522548/PF2-S04-13-Within-the-Prairies)


**Cosmic Amoeba.** The [family](creatures/cosmic-amoeba.toml) records both
tiers for the ordinary block (encounter B) and 1–2 for the Weak block
(encounter D). The typed Weak adjustment projects level −1, 35 HP, AC 6
and Pseudopod +6 with 1d4 acid, matching print. The authored Weak attack
already has different damage dice from the standard block. Constrict and
Envelop also differ in the source prose. Keep the Weak block selectable and
revisit the Elite form if Foundry adds the printed actor.
[Published scenario](https://www.scribd.com/document/820438906/PF2-S05-17-Stranded-on-Yesterday-s-Tide)

**Hound Echo.** The [family](creatures/hound-echo.toml) presents the
four records from *Stranded on Yesterday's Tide*. Foundry stores the Weak
blocks as typed adjustments on creature levels 2 and 4. The reader and
summary currently show those source levels, while the encounter applies Weak
and yields the printed levels 1 and 3 with 15 and 23 HP, respectively. The
lower Weak actor has different authored strike dice, and the encounter can
use ordinary and Weak blocks together. Keep all four selectable.
[Published scenario](https://www.scribd.com/document/820438906/PF2-S05-17-Stranded-on-Yesterday-s-Tide)

**Congealed Magic.** The [family](creatures/congealed-magic.toml) presents
ordinary and Concentrated forms with typed Elite counterparts. The typed
adjustments project levels 4 and 6 with 105 and 170 HP, compared to
ordinary levels 3 and 5 with 90 and 150 HP. Keep all four selectable until
the printed encounter verifies when the upper forms and Elite blocks apply.

**Student Exchange.** [Commodore Sticky Fingers](creatures/commodore-sticky-fingers.toml),
[Sewer Ooze](creatures/sewer-ooze.toml), and [Sprite](creatures/sprite.toml)
show their quest blocks individually. The ordinary Sprite has 11 HP and
different attack and Stealth bonuses from the 7 HP Monster Core Sprite.
The quest Sewer Oozes are authored Weak and Elite blocks with different
stats from the Monster Core block. Keep the quest blocks selectable until
the *Student Exchange* encounter confirms which blocks can substitute.

**Lesser Jinkin.** The [Jinkin family](creatures/jinkin.toml) presents the
Quest 20 ordinary and Lesser blocks. The Lesser Jinkin
(`pfs-season-6-bestiary:D7XibY38wx9AjopU`) has Thievery +7 in Foundry and +5
on p. 16. The balcony scaling instructions add the Lesser block in specific
bands. Recheck Thievery if the pinned source changes.

**Friends in Need.** [Gluttonous Geode](creatures/gluttonous-geode.toml)
and [Wood Scamp](creatures/wood-scamp.toml) show their quest blocks
individually. Compared with Rage of Elements, the ordinary quest Geode omits
Petran. The ordinary quest Wood Scamp omits the climb Speed and regeneration
text and changes its language and traits. Keep the quest blocks selectable
until the *Friends in Need* encounter confirms which blocks can substitute.

**Animated Flame.** The [family](creatures/animated-flame.toml) presents
the ordinary, Weak, and Elite blocks separately. The Elite actor has
distinct task-related abilities. Keep the authored blocks selectable and
add party ranges if confirmed by the printed encounter.

**Animate Dream.** The [family](creatures/animate-dream.toml) includes the
Monster Core 2, Gatewalkers, Lesser, Faded, and Elite records. The two
unqualified blocks have different resistance exceptions. Keep the authored
blocks selectable until the printed encounter establishes the conditions
that select the Faded and Elite blocks.

## Discovery and grouping gaps

**Missing token names.** The [Spellskein](creatures/spellskein.toml),
[Wizard Sponge](creatures/wizard-sponge.toml), and
[Hesla](creatures/hesla-the-broken-ember.toml) families include
same-publication actors the token audit missed. Use them to check future
discovery passes.

**Fasiel Ibn Sazadin.** *Freedom for Wishes* introduces Fasiel as a survivor
and social NPC (p. 7). Its pinned encounter pack has no separate Fasiel
actor. The [family](creatures/fasiel-ibn-sazadin.toml) uses the three indexed
blocks from his later appearances. Revisit if a separate playable stat block
from *Freedom for Wishes* is added to the source.
[Published scenario](https://www.scribd.com/document/696240121/PF2-S02-16-Freedom-For-Wishes)

**The Overthrow of Ambition.** The higher [Hesla](creatures/hesla-the-broken-ember.toml)
and [Harbinger of Ingalor](creatures/harbinger-of-ingalor.toml) titles specify
11–12. The scenario listing establishes levels 9–12 for the adventure as a
whole. Show both actors by creature level until the encounter appendix
confirms the assignments for the unsuffixed blocks.
[Paizo scenario listing](https://paizo.com/products/btq0anbx)

### Same-publication actor pairs

The [Champion of Asmodeus](creatures/champion-of-asmodeus.toml) and
[Rival Corpsekiller](creatures/rival-corpsekiller.toml) relationships rely on
the pinned Foundry actors. Their exact roles in the printed encounters remain
unverified. Keep the reviewed family relationships and revisit party context
if the corresponding encounters become available.

#### Pathfinder Society Quest #15: In the Footsteps of Horror

The [Arisen Pixies family](creatures/arisen-pixies.toml) uses the reviewed
party levels 1–2 for the Shadow pair. The two Umbral blocks share the
signature ability and strike kit. The available encounter excerpt verifies
only the Shadow pair's party range. Keep both Umbral blocks selectable and
add their party use when the matching encounter is available.

The [Shadow Draugr family](creatures/shadow-draugr.toml) retains both
published blocks as selectable variants. Foundry gives both actors a
greataxe, and the printed blocks use greatswords. Recheck the weapon if the
pinned source changes.
[Published quest](https://www.studocu.com/pt-br/document/universidade-federal-do-estado-do-rio-de-janeiro/lingua-portuguesa-na-educacao/pf2-quest-15-in-the-footsteps-of-horror-adventure-guide/149792260)

#### Pathfinder Society Quest #17: Escorting a Mirage

The [Mercenary Squad](creatures/mercenary-squad.toml),
[Foolhardy Mercenary](creatures/foolhardy-mercenary.toml),
[Trained Vulkariki Eidolon](creatures/trained-vulkariki-eidolon.toml), and
[Div Worshipper](creatures/div-worshipper.toml) families use the pinned
Foundry stat blocks. The standard-to-Weak or standard-to-Elite pairs differ
by two creature levels. The families show the authored Weak and Elite blocks
as selectable records. Verify the encounter's scaling instructions before
declaring a scoped adjustment.

#### Pathfinder Society Quest #21: Infernal Infiltration

The [Silver Devil Hooligan family](creatures/silver-devil-hooligan.toml)
presents both authored blocks.

*Infernal Infiltration* prints the Elite Silver Devil Hooligan at level 1
(p. 14), while Foundry reports level 2. The ordinary block's ranged dagger
bonus is +9 in print and +6 in Foundry. The upper-tier Hideout replaces the
ordinary block with Elite at 19–22 and 33+ Challenge Points. Recheck both
blocks if the pinned source changes.
[Published quest](https://www.scribd.com/document/1039010466/21-Infernal-Infiltration)

- Elite Silver Devil Hooligan (`pfs-season-6-bestiary:MjckZs5NKL35d8QL`) ↔ Silver Devil Hooligan (`pfs-season-6-bestiary:XRecLPsSrHHFwWHI`)

#### Pathfinder Society Scenario #1-18: Lodge of the Living God

The [Glass River Midge family](creatures/glass-river-midge.toml) presents
the standard and authored Elite blocks. Verify the published tier and scaling
conditions before defining an override.

#### Pathfinder Society Scenario #4-15: In Glorious Battle

The [Smokesight Wights family](creatures/smokesight-wights.toml) groups the
Hunter, Stalker, Prowler, Captain, Deadeye, and Commander by role and by
standard or Elite stat block. The scaling tables determine which blocks to use
in each encounter. The [Combustive Zombie family](creatures/combustive-zombie.toml)
presents its standard and Elite blocks separately.

Recheck these pairs when their pinned Foundry records change.

- The ordinary Combustive Zombie has 125 HP in Foundry and 175 in print
  (pp. 31 and 36).
- Elite Deadeye uses its base AC and saves in Foundry (AC 27, Fort +16,
  Ref +20, Will +17). The printed Elite has AC 29 and saves +18, +22, +19
  (p. 34).
- Elite Commander has AC 33 in Foundry and AC 34 before raising its shield in
  print (p. 39).

[Published scenario](https://www.scribd.com/document/669037731/Pathfinder-Society-Season-4-Year-of-Boundless-Wonder-Scenario-15)

- Elite Combustive Zombie (`pfs-season-4-bestiary:2N9DhnUedzp3FHhM`) ↔ Combustive Zombie (`pfs-season-4-bestiary:vA5VwmGb7xZ0WQdM`)
- Elite Smokesight Deadeye Wight (`pfs-season-4-bestiary:4G6VvfIsceXfEZBB`) ↔ Smokesight Deadeye Wight (`pfs-season-4-bestiary:4r7haYeUSxjW3wtR`)
- Elite Smokesight Wight Commander (`pfs-season-4-bestiary:KV2LmRMc9ho9mBPy`) ↔ Smokesight Wight Commander (`pfs-season-4-bestiary:Q6BTF30qgInYi2BA`)

#### Pathfinder Society Scenario #4-99: Blessings of the Forest

The [Animated Dagger family](creatures/animated-dagger.toml) presents both
published blocks as selectable variants. Cathedral Event 4 uses the Elite
block at party levels 1–2 and 3–4 under different Challenge Point bands. Revisit
an override if Atlas can represent those encounter conditions accurately.
[Published scenario](https://www.scribd.com/document/911522567/PF2-S04-99-Blessings-of-the-Forest)

#### Pathfinder Society Scenario #5-03: Heidmarch Heist

The [Krosovahn Mendesil family](creatures/krosovahn-mendesil.toml) shows
both reviewed party ranges and the source creature levels.

*Heidmarch Heist* (pp. 17, 22, 25) uses creature levels 5 and 7 at party
levels 5–6 and 7–8. Both Foundry records report level 5, including the upper
block with evasion and 111 HP. Recheck if the pinned Foundry source changes.
[Published scenario](https://www.scribd.com/document/870508711/PZOPFS0503E)

- Krosovahn Mendesil (`pfs-season-5-bestiary:H5lFXWXFl7vKrugU`) ↔ Krosovahn Mendesil (7-8) (`pfs-season-5-bestiary:TWsApxv2Bx0n7M3i`)

#### Pathfinder Society Scenario #6-09: The Power of Legends

The [Penumbra family](creatures/penumbra.toml) uses the 11–12 range from
the stronger Foundry actor's title and infers 9–10 for the unsuffixed
block from the adventure's full 9–12 range. Check the inferred assignment
against the printed encounter when available.
[Paizo scenario listing](https://store.paizo.com/pfs-scenario-6-09/)

#### Pathfinder Society Scenario #7-03: A Foot in the Door

The [Timonithaea family](creatures/timonithaea.toml) presents both blocks
under the friendly name. The level 9 Foundry title says 7–9, outside the
published scenario's party levels 5–8. Verify both assignments before
declaring scenario uses.
[Paizo scenario listing](https://store.paizo.com/pathfinder-society-scenario-7-03-a-foot-in-the-door/)

- Timonithaea (7-9) (`pfs-season-7-bestiary:Idl8zxFPu9dyRA5h`) ↔ Timonithaea (`pfs-season-7-bestiary:UG5iXBqsLxRifjSW`)

### Exact stat-block templates

The PF2e 8.7.0 recheck found the template comparisons below. Actor keys
and rules refer to the pinned Foundry revision above. An earlier adventure
can contain the legacy rules of a creature that Foundry later reprinted in
Monster Core, NPC Core, or Monster Core 2. Find the original source and
confirm the exact indexed template before adding an Adapted from link.

[Verified adaptations and source notes](creature-adaptations.toml)

| Audit case | Exact adapted actor | Compared records | Evidence and next check |
| --- | --- | --- | --- |
| 373 | Glass Sentry (`outlaws-of-alkenstar-bestiary:RgGijwS8Z9fNFFO3`) | Sand Sentry (`pathfinder-monster-core-2:wpu3AsCPAKMSvDqN`) | The Smoking Gun area F22, p. 54, cites Bestiary 2 p. 109. Its older Sand Sentry rules include Blinding Sand, Earth Glide, and Glass Armor. The pinned equivalent is the later Monster Core 2 record. The template-based membership was removed. |
| 374 | Skeletal Crocodile (`outlaws-of-alkenstar-bestiary:3BFECcR5ggVH69Gu`) | Skeletal Hulk (`pathfinder-monster-core:V4rVnbjJbcOIdC4Z`) | The Smoking Gun area D20, p. 37, cites Bestiary p. 299 for the elite skeletal hulk. The crocodile shares the legacy Skull Shot and Broad Swipe chassis. The pinned equivalent is from the later Monster Core. The template-based membership was removed. |
| 375 | Clockwork Shambler Horde (`outlaws-of-alkenstar-bestiary:WwDdD9FI3ololycu`) | Shambler Troop (`pathfinder-monster-core-2:WQYzPF4cN4msA8lw`) | The Smoking Gun area D3, pp. 31–32, cites Bestiary 3 p. 302. The clockwork troop keeps Grave Tide and Shambling Onslaught. The pinned equivalent is from the later Monster Core 2. The template-based membership was removed. |
| 379 | Clockwork Shambler (`outlaws-of-alkenstar-bestiary:V3la31QNaidyHUnU`) | Zombie Shambler (`pathfinder-monster-core:Xo4IGzw28hivgMmM`) | The Smoking Gun area D2, p. 31, cites Bestiary p. 340. The construct retains the zombie shambler's Slow, Grab, fist and jaws. The pinned equivalent is from the later Monster Core. The template-based membership was removed. |
| 382 | Animated Fireplace (`blood-lords-bestiary:DIDEV6UK5S5jQunK`) | Animated Furnace (`pathfinder-monster-core-2:P3jFBFnHhjl6VsLd`) | Fan the Flames and Swallow Whole identify the animated furnace chassis. The indexed Monster Core 2 actor postdates Graveclaw. The template-based membership was removed. |
| 383 | Mechanical Laborer (`blood-lords-bestiary:c8OrFlroChWV6ad4`) | Animated Statue (`pathfinder-monster-core:yQ2mosomuAPiLMkU`) | The Variant line and fist, construct armor and Grab support the animated statue template. Monster Core postdates Graveclaw. The template-based membership was removed. |
| 400 | The Shadow Prince (`stolen-fate-bestiary:jXjo59pIAMteUtUD`) | Brainchild (`pathfinder-monster-core-2:6WgGNVcmuwNlGDJP`) | The Destiny War cites Bestiary 3 p. 38 for The Shadow Prince, who has Urban Legend and Universal Language. The pin has the later Monster Core 2 Brainchild and lacks the cited Bestiary 3 endpoint. The supported creature membership remains. |
| 405 | Demongate Colossus (`stolen-fate-bestiary:2crt0oeOnu3G3Nhw`) | Radiant Warden (`pathfinder-monster-core-2:qF9hjssrMjHuVFYK`) | Hammer, Radiant Beam and the corrupted versions of the warden's actions identify the radiant warden chassis. The indexed Monster Core 2 record postdates The Destiny War. The template-based membership was removed. |
| 411 | Svaryr Soldier (`stolen-fate-bestiary:c5PsLzWosNiKXU6o`) | Einherji (`pathfinder-monster-core-2:jgTjzUA2nJKYY2Tu`) | Worst of All Possible Worlds areas G4–G5, pp. 42–43, identifies the Svarýr soldiers as einherjar and cites Bestiary 3 p. 89. The exact Bestiary 3 actor is absent from the pin. The supported creature membership remains. |
| 432 | Svaryr Commander (`stolen-fate-bestiary:qHCZeqTMADZcqqBp`) | Valkyrie (`pathfinder-monster-core-2:PC6i1eCbQgWBvi7U`) | Worst of All Possible Worlds areas G4–G5, pp. 42–43, identifies the Svarýr lieutenants as valkyries and cites Bestiary 3 p. 281. The exact Bestiary 3 actor is absent from the pin. The supported creature membership remains. |
| 436 | Sporeborn Skull (`sky-kings-tomb-bestiary:YZAlF4mBzvVB4WBU`) | Flaming Skull (`pathfinder-monster-core-2:UfiWHXnDg13Gqyyu`) | The source names the flaming skull template. The adapted skull has fungal spore effects. The Monster Core 2 actor postdates Mantle of Gold. The template-based membership was removed. |
| 444 | Hryngar Officer (`sky-kings-tomb-bestiary:RWXhwi8R7t3l7T1k`) | Captain Of The Guard (`pathfinder-npc-core:vEdg4AXGWfet1Cgy`) | Aura of Command, Shield Warden and Shielded Advance are retained. The cited legacy Captain of the Guard needs an exact endpoint because NPC Core was published after Heavy is the Crown. The template-based membership was removed. |
| 445 | Hryngar Skull Collector (`sky-kings-tomb-bestiary:MhJrVjr9SjFv9WZy`) | Executioner (`pathfinder-npc-core:pHaQew7IEmk198Wz`) | Behead and Mark for Death are retained. NPC Core was published after Heavy is the Crown. Identify the legacy Executioner record. The template-based membership was removed. |
| 446 | Hryngar Veteran (`sky-kings-tomb-bestiary:VW3r97IFCEGZwHo5`) | Gang Leader (`pathfinder-npc-core:AdZ4EklEmpHViycl`) | Brutal Rally, Gang Up and Quick Draw are retained. NPC Core was published after Heavy is the Crown. Identify the matching legacy Gang Leader. The template-based membership was removed. |
| 451 | Statue of Alaznist (`seven-dooms-for-sandpoint-bestiary:RM9NdjSOuLqKwWPn`) | Animated Statue (`pathfinder-monster-core:yQ2mosomuAPiLMkU`) | Seven Dooms for Sandpoint area B4c, p. 19, cites Bestiary p. 21 for this animated statue. The Foundry variant carries a ranseur and uses Hardness 7. The exact Bestiary actor is absent from the pin. The supported creature membership remains. |
| 452 | False Devil (`seven-dooms-for-sandpoint-bestiary:RRXHzISbHxLnvQ3q`) | Chupacabra (`pathfinder-monster-core:Hl1Nnnda8KSf0Obp`) | Seven Dooms for Sandpoint area F1, p. 83, cites Bestiary 2 p. 52 for this winged chupacabra. It retains Chupar and Pounce and adds Wing Flurry. The exact Bestiary 2 actor is absent from the pin. The supported creature membership remains. |
| 453 | Angry Townsfolk (`seven-dooms-for-sandpoint-bestiary:zrS9TBd2Tp3YIykQ`) | City Guard Squadron (`pathfinder-npc-core:jAdRgBHut1h1et10`) | The variant retains the legacy City Guard Squadron's Urban Chasers. The later NPC Core block lacks that action. Bestiary 3 is the historical match but its exact record is absent in the pin. The template-based membership was removed. |
| 465 | Wraithvine Offshoot (`wardens-of-wildwood-bestiary:xV8QIBCeKOm2GQXL`) | Mandragora (`pathfinder-monster-core-2:V96EY8vLy7alnun9`) | Blood Scent and Piercing Shriek identify the mandragora template. The indexed Monster Core 2 actor postdates Pactbreaker. The template-based membership was removed. |
| 472 | Rancorous Druids (`wardens-of-wildwood-bestiary:bO3DhcY4fumsjnW4`) | Rancorous Priesthood (`pathfinder-npc-core:uFQsIRC0zz3sNNIW`)<br>Rancorous Priesthood (`spore-war-bestiary:BnlWZqGoniFXnDnk`) | Bestiary 3 p. 213 supplies the legacy Rancorous Priesthood chassis including Wild Swing and troop spells. The indexed NPC Core and Spore War records both postdate Shepherd of Decay. The template-based membership was removed. |
| 473 | Living Nightmare (`curtain-call-bestiary:WFZpAABKj85MK8y8`) | Animate Dream (`gatewalkers-bestiary:l64HY5lbpITe0WHZ`)<br>Animate Dream (`pathfinder-monster-core-2:r3PNRpEir4BVjnCC`) | Stage Fright pp. 24–25 identifies the Living Nightmares as animate dreams and cites Bestiary 2 p. 18. The indexed Gatewalkers and Monster Core 2 entries share Endless Nightmare and its spell kit. Locate the exact Bestiary 2 donor. The supported creature membership remains. |
| 474 | Nemesis (`curtain-call-bestiary:d4uqDeZ03CKl43zF`) | Brainchild (`pathfinder-monster-core-2:6WgGNVcmuwNlGDJP`) | Stage Fright p. 93 identifies Nemesis as a brainchild and cites Bestiary 3 p. 38. The pin has the later Monster Core 2 Brainchild and lacks the cited Bestiary 3 endpoint. The supported creature membership remains. |
| 477 | Animated Boiler (`curtain-call-bestiary:SGWcXt1bqMh09qab`) | Animated Furnace (`pathfinder-monster-core-2:P3jFBFnHhjl6VsLd`) | Fan the Flames and Swallow Whole identify the animated furnace chassis. The indexed Monster Core 2 actor postdates Singer, Stalker, Skinsaw Man. The template-based membership was removed. |
| 494 | Skinsaw Trophy (`curtain-call-bestiary:Mmg3SDdcpcgX311I`) | Kuchisake-Onna (`pathfinder-bestiary-3:LjpOnADaKe9ormfL`)<br>Kuchisake-Onna (`pathfinder-dark-archive:OmN5yYg61HqlTcgW`) | The two earlier Kuchisake-Onna references share the same six distinctive actions and the same equipment and action item IDs. Identify which publication the adventure cites. The supported creature membership remains. |
| 526 | Unrisen Slithermaw (`spore-war-bestiary:rIoJXbPU9sqw9lm5`) | Unrisen (`pathfinder-monster-core-2:n40ubwOuMGF7HHZ6`) | The named unrisen template has Death Grip, Meant to Live, and Rise Again. The indexed Monster Core 2 actor postdates The Secret of Deathstalk Tower. The supported creature membership remains. |
| 529 | Fungal Abomination (`spore-war-bestiary:bwU58Qns7TzR43Jj`) | Shoggoth (`pathfinder-monster-core-2:p4GHJGguGRp5ucHV`) | All-Around Vision, Constrict, Eat Away, and Engulf support the named shoggoth template. Monster Core 2 postdates A Voice in the Blight. Identify the exact older shoggoth. The template-based membership was removed. |
| 541 | Web Grub (`shades-of-blood-bestiary:1xZBbOp6wBPjwTIf`) | Giant Maggot (`pathfinder-monster-core-2:e0Jxg2AHeQSDGNnV`) | The source names the giant maggot and retains Gnaw Flesh, Grab, and tremorsense. The indexed Monster Core 2 actor postdates The Broken Palace. The template-based membership was removed. |
| 584 | Phantom of Desire (`revenge-of-the-runelords-bestiary:AfmWLF5xxPJtrmua`) | Brainchild (`pathfinder-monster-core-2:6WgGNVcmuwNlGDJP`) | Urban Legend and Universal Language support the brainchild adaptation. Its exact donor needs confirmation across the indexed generic and scenario brainchildren. The template-based membership was removed. |
| 591 | Bone Gladiator (`abomination-vaults-bestiary:rketcmqDQJbFFYfq`) | Skeletal Hulk (`pathfinder-monster-core:V4rVnbjJbcOIdC4Z`) | The legacy skeletal hulk shares Broad Swipe. Identify the exact legacy record if present and confirm the authored Bone Gladiator changes. The template-based membership was removed. |
| 666 | Demonic Muckrager (`gatewalkers-bestiary:SbJe7zmuevvBFhad`) | Earthen Destrier (`pathfinder-monster-core-2:WrczIpL6U4KotDD0`) | The authored Variant earthen destrier shares Earth Glide, Lancing Charge, and Tilting Strike. The indexed Monster Core 2 actor postdates Gatewalkers. The template-based membership was removed. |
| 706 | Scented Candle Homunculus (`one-shot-bestiary:8BMVxqhcdNtdStUj`) | Homunculus (`pathfinder-monster-core:9wNjq9BirBoxyJVH`) | Master Link and its jaws support the homunculus adaptation. The indexed Monster Core actor postdates A Fistful of Flowers. The supported creature membership remains. |
| 711 | The Disciples (`crown-of-the-kobold-king-bestiary:IYrz3P4rsRr0TnmK`) | Unrisen (`pathfinder-monster-core-2:n40ubwOuMGF7HHZ6`) | The legacy unrisen comparison retains Rise Again and Awful Approach. The indexed Monster Core 2 actor postdates Crown of the Kobold King. The template-based membership was removed. |
| 712 | Roc Rider (`prey-for-death-bestiary:ll6U1Rcxz6LBLfId`) | Adlet (`pathfinder-monster-core-2:Zaixy2G1NHnaYhEo`) | The authored Variant adlet shares Avenging Bite, Frozen Weapons and Pack Attack. The indexed Monster Core 2 actor postdates Prey for Death. The supported creature membership remains. |
| 720 | Valkyrie of Gorum (`prey-for-death-bestiary:JONtxbGJqM0Vpake`) | Valkyrie (`pathfinder-monster-core-2:PC6i1eCbQgWBvi7U`) | Ravenspeaker, Recall the Fallen and Storm of Battle support the valkyrie template. The indexed Monster Core 2 actor postdates Prey for Death. The supported creature membership remains. |
| 721 | Clockwork Belimarius (`rusthenge-bestiary:romVSuOVkSVFwsN4`) | Clockwork Mage (`pathfinder-monster-core-2:wHtddmyDuL1l2E6I`) | Clockwork Wand, Energize Clockwork Wand, and Wind-Up identify the clockwork mage chassis. The indexed Monster Core 2 actor postdates Rusthenge. The template-based membership was removed. |
| 722 | Clockwork Serpent Spy (`rusthenge-bestiary:DetuCfGXs1UGdVdz`) | Clockwork Spy (`pathfinder-monster-core-2:9Uc7T3x3cxNo7lvY`) | Record Audio, Self-Destruct and Wind-Up identify the clockwork spy chassis. The indexed Monster Core 2 actor postdates Rusthenge. The template-based membership was removed. |
| 723 | Vlorian Cythnigot (`rusthenge-bestiary:heYhZGnVa9XSFuUN`) | Cythnigot (`pathfinder-monster-core:YhVYGhzNrOFQROui`) | The authored cythnigot variant keeps its display and touch telepathy. The indexed Monster Core actor postdates Rusthenge. The supported creature membership remains. |
| 823 | Chew Spider (`kingmaker-bestiary:1upVC05DY7YzxNsr`) | Spider Swarm (`pathfinder-monster-core:NcYbJS5PWBGdNDqh`) | The source names spider swarm and retains Web Sense and swarm mind. The indexed Monster Core actor postdates the Kingmaker conversion. The template-based membership was removed. |
| 834 | Cyclops Zombie (`kingmaker-bestiary:8cRXmQ9vd93T0m2N`) | Zombie Hulk (`pathfinder-monster-core:EDYKUdYmilw3rgJg`) | Corpse Throwing and Wide Swing identify the zombie hulk template. Monster Core postdates Kingmaker. Search for the exact legacy hulk. The template-based membership was removed. |
| 836 | Whalesteed (`lost-omens-bestiary:MQBH5svYUyhd3RsK`) | Bottlenose Dolphin (`pathfinder-monster-core:YZ4G7eRQ49dTVtjb`) | Deep Breath and Ramming Speed identify the dolphin template. The Monster Core record postdates the Travel Guide Whalesteed. The template-based membership was removed. |
| 838 | Vulture Rat (`lost-omens-bestiary:yRhCsQsoz1Uqvkmk`) | Giant Rat (`pathfinder-monster-core:iIJPJcDT8wlJ8z5M`) | The Variant line and the copied jaws and renamed disease item IDs identify a giant rat chassis. Monster Core postdates the Travel Guide. Verify the exact legacy record. The template-based membership was removed. |
| 839 | Baccali Alpaca (`lost-omens-bestiary:mpT2AbFjoyDBDN5l`) | Riding Pony (`pathfinder-monster-core:F3ungAqpGjFotwUK`) | Buck and Gallop are retained from the riding pony template. The Monster Core record postdates the Travel Guide alpaca. The template-based membership was removed. |
| 921 | Iron Ring Deckhand (`pfs-season-3-bestiary:ips7faBeWNAqpByM`) | Dockhand (`pathfinder-npc-core:Wv4jaiD6X8negvH2`) | Heft Crate and Swig carry the dockhand chassis. The indexed NPC Core donor postdates Foundation's Price. The template-based membership was removed. |
| 922 | Iron Ring Pirate (`pfs-season-3-bestiary:h2vnwOGmGFcKVGYq`) | Pirate (`pathfinder-npc-core:55Hb1FTqRGtoGuJt`) | Boarding Action and Bravery carry the pirate chassis. The indexed NPC Core record postdates Foundation's Price. The template-based membership was removed. |
| 928 | Bloody Beetle Exoskeleton (`pfs-season-3-bestiary:AIO9Hug8KBesUfxI`) | Skeletal Giant (`pathfinder-monster-core:sEgjgitJmwYYa4mV`) | Terrifying Charge and void healing identify the skeleton template. The indexed Monster Core skeletal giant postdates Delve the Pallid Depths. The template-based membership was removed. |
| 932 | Ninth Army Bodyguard (`pfs-season-3-bestiary:phgXSggQiGRNn4Yr`) | Bodyguard (`pathfinder-npc-core:3jkmJgV4zwygUqLy`) | The source names the bodyguard chassis and the actor retains Bodyguard's Defense. The indexed NPC Core bodyguard postdates No Time for Treason. The template-based membership was removed. |
| 933 | Ninth Army Burglar (`pfs-season-3-bestiary:4XlfENtBfF9GB2fy`) | Burglar (`pathfinder-npc-core:sSa18Ra6zGc4Mp71`) | The variant retains Deny Advantage and Mobility. The indexed NPC Core burglar postdates No Time for Treason. The template-based membership was removed. |
| 934 | Ninth Army Fence (`pfs-season-3-bestiary:njJCv6ItwIzwO3Xj`) | Fence (`pathfinder-npc-core:HBcKkBXyGaWXZxSs`) | The source labels the actor Variant fence. The indexed NPC Core fence postdates No Time for Treason. The template-based membership was removed. |
| 936 | Ninth Army Ruffian (`pfs-season-3-bestiary:RLBOKSaMrOCA4fdZ`) | Ruffian (`pathfinder-npc-core:MNb1Hjd2gKimnfvV`)<br>Ruffian (`pfs-season-1-bestiary:anjyGCh5n1fj2kn3`) | The legacy Ruffian kit includes Brutal Beating, Sneak Attack, Attack of Opportunity, and Snagging Strike. The earlier Society Ruffian is also a scenario actor. Establish whether the adventure used that exact block or an earlier Gamemastery Guide source. The template-based membership was removed. |
| 953 | Ninth Army Soldier (`pfs-season-3-bestiary:FfhpuXIxjhWGVnv2`) | Bounty Hunter (`pathfinder-npc-core:dNATu2RQLFYY3hYn`) | Hunt Prey and Precision Edge establish bounty hunter mechanics. The indexed NPC Core donor postdates Escape from Oppara. The template-based membership was removed. |
| 954 | Ninth Army Guard (`pfs-season-3-bestiary:byhh6wysf9MdM7LM`) | Guard (`pathfinder-npc-core:Aktz95gNNzfAiTzk`)<br>Guard (`pfs-season-1-bestiary:MJtndSx73zEx8702`) | Items match the legacy guard's equipment but do not distinguish an exact published Guard. NPC Core postdates Escape from Oppara. The template-based membership was removed. |
| 958 | Ninth Army Operative (`pfs-season-3-bestiary:AffE7EuKLFijoJzG`) | Watch Officer (`pathfinder-npc-core:thDJ5N0wUvI1JOa6`) | Air of Authority, Bravery and Shield Block are retained. NPC Core postdates Escape from Oppara, so verify the legacy watch officer. The template-based membership was removed. |
| 962 | Grim Rictus Robber (`pfs-season-4-bestiary:r77a464nSqsntQnv`) | Commoner (`pathfinder-npc-core:APn9B54hhRtr0oCQ`) | Return to the Grave cites Gamemastery Guide p. 214. The later indexed NPC Core Commoner is not the source block for the robber. The template-based membership was removed. |
| 965 | Grim Rictus Bridge Guard (`pfs-season-4-bestiary:jJwEeklWJu49aXi7`) | Guard (`pathfinder-npc-core:Aktz95gNNzfAiTzk`)<br>Guard (`pfs-season-1-bestiary:MJtndSx73zEx8702`) | Return to the Grave cites Gamemastery Guide p. 232, but the pin's older Society Guard predates that book and NPC Core is later. Identify an exact matching GMG record. The template-based membership was removed. |
| 978 | Bloody Barber Thief (`pfs-season-4-bestiary:WET7yEJxJmqQUMmn`) | Burglar (`pathfinder-npc-core:sSa18Ra6zGc4Mp71`) | The source misspells Burglar as burgler, with matching trap and sneak actions. NPC Core postdates A Most Wondrous Exchange. The template-based membership was removed. |
| 980 | Bloody Barber Gang Leader (`pfs-season-4-bestiary:YcSoXBR5lacVKYzX`) | Gang Leader (`pathfinder-npc-core:AdZ4EklEmpHViycl`) | Brutal Rally and Gang Up identify the Gang Leader chassis. NPC Core postdates A Most Wondrous Exchange. The template-based membership was removed. |
| 981 | Bloody Barber Ruffian (`pfs-season-4-bestiary:7yap6E0QQkY0N9HO`) | Ruffian (`pathfinder-npc-core:MNb1Hjd2gKimnfvV`)<br>Ruffian (`pfs-season-1-bestiary:anjyGCh5n1fj2kn3`) | The legacy Ruffian kit includes Brutal Beating, Sneak Attack, Attack of Opportunity, and Snagging Strike. The earlier Society Ruffian is also a scenario actor. Establish whether the adventure used that exact block or an earlier Gamemastery Guide source. The template-based membership was removed. |
| 1009 | Ambush Assassin (`pfs-season-4-bestiary:2rEw46Ye8jWPkXys`) | Assassin (`pathfinder-npc-core:jOASgCgSyk3enLfP`) | Assassin's sneaking actions match, but NPC Core postdates Blessings of the Forest. Check the legacy Assassin source citation. The template-based membership was removed. |
| 1010 | Ambush Observer (`pfs-season-4-bestiary:OXhYQYaXtFRHj0EG`) | Burglar (`pathfinder-npc-core:sSa18Ra6zGc4Mp71`) | Deny Advantage, Mobility and the trap save indicate a Burglar. The indexed NPC Core record postdates Blessings of the Forest. The template-based membership was removed. |
| 1011 | Elven Grave Robber (`pfs-season-4-bestiary:4bGcT950NIM36Pmn`) | Grave Robber (`pathfinder-npc-core:sYcMzx8RcgaIxyLu`) | Blessings of the Forest cites Gamemastery Guide p. 208. The pin's NPC Core Grave Robber postdates the adventure. The template-based membership was removed. |
| 1012 | Elven Hunter (`pfs-season-4-bestiary:4NyzLWjptheUAbgW`) | Hunter (`pathfinder-npc-core:XqIKuHK4R6yFOKbs`) | The source uses the Hunter role and retains Forest Walker. NPC Core postdates Blessings of the Forest. The template-based membership was removed. |
| 1013 | Recon Scout (`pfs-season-4-bestiary:7NNuVN0DwPvmZLN9`) | Monster Hunter (`pathfinder-npc-core:3qDYEHtyAobpCg5r`) | The variant names the Monster Hunter role and retains its greataxe, longbow and charge. NPC Core postdates Blessings of the Forest. The template-based membership was removed. |
| 1014 | Recon Patroller (`pfs-season-4-bestiary:0x30gt2GzALItGAh`) | Poacher (`pathfinder-npc-core:6CRUvM2p9csP735v`) | Snare Crafting ties to the Poacher chassis. NPC Core postdates Blessings of the Forest. The template-based membership was removed. |
| 1015 | Ambush Scout (`pfs-season-4-bestiary:MJd091LyUYQR2cK0`) | Ruffian (`pathfinder-npc-core:MNb1Hjd2gKimnfvV`)<br>Ruffian (`pfs-season-1-bestiary:anjyGCh5n1fj2kn3`) | The legacy Ruffian kit includes Brutal Beating, Sneak Attack, Attack of Opportunity, and Snagging Strike. The earlier Society Ruffian is also a scenario actor. Establish whether the adventure used that exact block or an earlier Gamemastery Guide source. The template-based membership was removed. |
| 1017 | Ambush Spy (`pfs-season-4-bestiary:8OzYnoDXrQcSL0GD`) | Spy (`pathfinder-npc-core:PXukrrvpLA40chXN`) | Hidden Blade and Noble's Ally identify the spy chassis. NPC Core postdates Blessings of the Forest. The template-based membership was removed. |
| 1019 | Ambush Raider (`pfs-season-4-bestiary:RpDO2ClbBiAUfQCL`) | Tomb Raider (`pathfinder-npc-core:Yl6pxCXAoFECt89L`) | Hazard Spotter and Trick Attack identify the Tomb Raider chassis. NPC Core postdates Blessings of the Forest. The template-based membership was removed. |
| 1020 | Elven Torchbearer (`pfs-season-4-bestiary:U5pmX9DX9Xk7zrJj`) | Torchbearer (`pathfinder-npc-core:xjJV1G5FBeLV4KPQ`) | Torch Combatant identifies the Torchbearer. The scenario cites Gamemastery Guide and predates NPC Core. The template-based membership was removed. |
| 1021 | Elven Tracker (`pfs-season-4-bestiary:55XJegJx3b5MoB2s`) | Tracker (`pathfinder-npc-core:CFBDZzfWCANLJcpF`) | Master Tracker identifies the base role. NPC Core postdates Blessings of the Forest. The template-based membership was removed. |
| 1056 | Sezelrian Warg (`pfs-season-5-bestiary:0dQiQc0E38o6Yvmd`) | Witchwarg (`pathfinder-monster-core:diU0V2M3LiMDMsS0`) | The source names Winter Wolf. Matching actions in the indexed Witchwarg suggest shared source rules, but the exact Winter Wolf must be established. The template-based membership was removed. |
| 1160 | Greater Demonologist (`pfs-season-7-bestiary:wFQyPlsanAsARNJf`) | Demonologist (`pathfinder-npc-core:hR9n5d0tfyOkeZFb`)<br>Demonologist (`pfs-season-7-bestiary:61BHReqSkicuE8Dz`) | The NPC Core and Draconic Folly demonologists share the same distinctive spells, equipment and item IDs. The Greater Demonologist retains those elements with stronger spells. Consult the encounter's source citation to establish the exact donor. The template-based membership was removed. |
| 1172 | Orthux Guard (`the-dead-gods-hand-bestiary:Ytp0kRaG8iexmPfN`) | Hryngar Sharpshooter (`pathfinder-monster-core:Ytp0kRaG8iexmPfN`) | The blurb names the hryngar ancestry and the Sharpshooter shares equipment and weaknesses. There is insufficient source evidence to identify that specific role as the donor. The template-based membership was removed. |

### Captain Conziva

Audit case 1147 (`pfs-season-7-bestiary:rooOa7FSBuJhAm9Z`). The Variant bosun line is supported by copied item IDs for Naval Pike, Pike and Strike and Sailing Lore, plus the original Bosun's Command item renamed Captain's Command. The actor adds a claw strike and a horn. The existing [named-base declaration](creatures/bosun.toml) links to Bosun (`pathfinder-npc-core:XrXTfNGxEWLE9Qqb`).
