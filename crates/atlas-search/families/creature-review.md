# Creature family review notes

Use these notes with the [creature family review procedure](../../../docs/development/source-research.md#creature-family-review-during-a-source-upgrade). The [family TOMLs](creatures/) record accepted relationships and their sources. Entries here record reviewed exceptions and open questions.

Earlier entries were reviewed against Foundry PF2e revision
`28d9d156f252d084371d994dc359509b49eadf18`. The PF2e 8.7.0 audit used revision
`52dfeee703b887237f5e454747bcae45b136f9af`. Actor keys identify exact records
in the pinned source.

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

## Open source questions from the PF2e 8.7.0 audit

These 18 audit cases were reviewed against Foundry PF2e revision
`52dfeee703b887237f5e454747bcae45b136f9af`. They are grouped by the
published evidence needed to decide them. A shared descriptor and an
individual **Variant** blurb can produce separate cases for the same actor.

### Guardian’s Covenant

Use the encounter and scaling appendix to establish which forms are used
together, which substitute for one another, and at what party levels.
All actors in this section use the `pfs-season-3-bestiary` pack.
[Paizo scenario listing](https://store.paizo.com/pfs-scenario-3-13-guardians-covenant/)

- **Flaming Animated Armor (cases 233 and 941–944).** Four weapon and effect
  variants have `(1-2)` in their titles, while Paizo lists party levels 3–6.
  The exact actors are Holy Hand (`4paPYhdN4HHT3Orz`, case 941),
  Ashgrip (`9RI0biNpRaZBU1de`, 942), Leadroar (`PhnmHglnmoiIb3Al`, 943),
  and Firecutter (`dYcDARPuNmLlGNuG`, 944).
- **[Cinder Rat](creatures/cinder-rat.toml) (case 232).** Ashgrip
  (`S9v8OCktGEL0k6sC`) and Leadroar (`ATBFj4El0uLXDrjb`) use different
  abilities. Check whether the two creatures coexist or substitute.
- **[Ghast](creatures/ghast.toml) (case 234).** Check when Arctic
  (`uJe5OEPDuvIG6eg6`) and Heretical (`3eowuKJaQ99K8Ofp`) are used.
- **[Peryton](creatures/peryton.toml) (case 235).** Compare Arctic
  (`wqJDAf89wSAdG0qy`), Heretical (`ffzfTw9KfaJopkCx`), and Rifle Mutation
  (`WpdOwEpoWwxrBUpF`).
- **[Thundering Wihsaak](creatures/thundering-wihsaak.toml) (case 236).**
  Compare Arctic (`gzMCaAr2Bd2gbhrF`), Heretical (`BcSac9voqpoDjMTy`), and
  Rifle Mutation (`hGu2JDWOAHHMLYeH`).
- **[Wasp Swarm](creatures/wasp-swarm.toml) (case 237).** Compare Arctic
  (`xShj7KlFATzm397y`), Heretical (`JZtLQye4QlfFjrYT`), and PFS 3-13
  (`dCljcVK6RAc0Y8Z7`).

### Crypt of Runes

**Risen Runelord of Envy (Prison) (cases 33 and 573).** The level 16 actor
(`revenge-of-the-runelords-bestiary:TCnACzhKgO1NB0Zv`) shares Manifest
Runelord's Polearm and Vanishing Death with the [four named risen
runelords](creatures/crypt-of-runes-risen-runelords.toml). The prison encounter
or its Foundry scene would identify whose legacy the actor represents and
whether it is an alternate block for that individual.
[Paizo adventure listing](https://store.paizo.com/pathfinder-adventure-path-220-crypt-of-runes-revenge-of-the-runelords-2-of-3-p2/)

### Heavy is the Crown

**Heartbroken Dream and Enraged Dream (cases 19, 442, and 443).** Heartbroken
Dream (`sky-kings-tomb-bestiary:WDvKBcA5rQKzEwqH`, case 442) and Enraged
Dream (`sky-kings-tomb-bestiary:g7rVihECWjZ7ehDc`, case 443) share Nightmare
Tendril, Endless Nightmare, and the same combat statistics. The encounter
in *Pathfinder #195: Heavy is the Crown* would establish whether they are
separately encountered spirits or emotion-driven versions of one spirit.

### Into the Apocalypse Archive

**Phantom of Desire (case 584).** The actor
(`revenge-of-the-runelords-bestiary:AfmWLF5xxPJtrmua`) is a verified member
of the [Brainchild family](creatures/brainchild.toml). Its legacy lore matches
the Shadow Prince (`stolen-fate-bestiary:jXjo59pIAMteUtUD`) word for word.
The Urban Legend, Universal Language, and attack item IDs are also shared
with the generic Brainchild (`pathfinder-monster-core-2:6WgGNVcmuwNlGDJP`).
A source citation for the adaptation would distinguish the exact template.

### Vaultlines

**Echo of Phreygia (case 600).** The actor
(`vaultlines-bestiary:MKK1SVHr691Lptrr`) has Ghostly Hand and Rejuvenation.
Foundry PF2e 8.7.1 restores Coiling Essence and Void Healing. The
*Vaultlines* encounter or an exact template citation would identify the
original creature or source stat block.
[Foundry PF2e 8.7.1 release notes](https://github.com/foundryvtt/pf2e/releases/tag/pf2e-8.7.1)

### Season of Ghosts hardcover

**Kalen Bray (case 864).** *Let the Leaves Fall*, area E14 on p. 57,
cites the indexed Husk Zombie from *Book of the Dead*, p. 170.
The hardcover actor (`season-of-ghosts-bestiary:m9A7aYawYu0zkSFY`) shares
Zombie Shambler fist, jaws, and Grab item IDs and lacks the distinctive
Husk Zombie rules. The hardcover encounter would resolve the discrepancy.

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

## Reviewed templates absent from Foundry PF2e 8.7.0

These comparisons refer to revision `52dfeee703b887237f5e454747bcae45b136f9af`.
Earlier adventures can use legacy templates that were later reprinted or
remastered under the same name. Recheck these decisions when the exact
legacy actor becomes available. See the [adaptation catalog](creature-adaptations.toml)
for confirmed links to indexed templates.

### Templates identified in the published source

| Exact Foundry actor | Evidence |
| --- | --- |
| Aspect of Hunger (`strength-of-thousands-bestiary:wz2788pDzWe52BBE`) | Shadows of the Ancients cites Bestiary p. 59 for Crimson Worm and p. 6 for its adjustment. The later Magma Worm shares the inherited worm kit, but the pin lacks the cited Crimson Worm actor. |
| Glass Sentry (`outlaws-of-alkenstar-bestiary:RgGijwS8Z9fNFFO3`) | The Smoking Gun area F22, p. 54, cites Bestiary 2 p. 109 for Sand Sentry. The pinned Monster Core 2 actor is a later publication. [The Smoking Gun](https://pdfcoffee.com/outlaws-of-alkenstar-ap-3-of-3-smoking-gun-3-pdf-free.html) |
| Skeletal Crocodile (`outlaws-of-alkenstar-bestiary:3BFECcR5ggVH69Gu`) | The Smoking Gun area D20, p. 37, cites Bestiary p. 299 for Skeletal Hulk and applies Elite. The pin lacks the cited legacy block. [The Smoking Gun](https://pdfcoffee.com/outlaws-of-alkenstar-ap-3-of-3-smoking-gun-3-pdf-free.html) |
| Clockwork Shambler Horde (`outlaws-of-alkenstar-bestiary:WwDdD9FI3ololycu`) | The Smoking Gun area D3, pp. 31–32, cites Bestiary 3 p. 302 for Shambler Troop. The pinned Monster Core 2 and scenario troop blocks are different editions or adaptations. [The Smoking Gun](https://pdfcoffee.com/outlaws-of-alkenstar-ap-3-of-3-smoking-gun-3-pdf-free.html) |
| Clockwork Shambler (`outlaws-of-alkenstar-bestiary:V3la31QNaidyHUnU`) | The Smoking Gun area D2, p. 31, cites Bestiary p. 340 for Zombie Shambler. The pin's Beginner Box, Monster Core and Society versions do not supply that exact legacy actor. [The Smoking Gun](https://pdfcoffee.com/outlaws-of-alkenstar-ap-3-of-3-smoking-gun-3-pdf-free.html) |
| Animated Fireplace (`blood-lords-bestiary:DIDEV6UK5S5jQunK`) | Graveclaw p. 14 cites Bestiary 3 p. 18 for Animated Furnace. The Monster Core 2 reprint is the pinned comparator. [Graveclaw](https://www.scribd.com/document/885799773/BloodLords-182E) |
| Mechanical Laborer (`blood-lords-bestiary:c8OrFlroChWV6ad4`) | Graveclaw p. 41 cites Bestiary p. 21 for Animated Statue in the Mechanical Laborer entry. The Monster Core actor is a later reprint. [Graveclaw](https://www.scribd.com/document/885799773/BloodLords-182E) |
| The Shadow Prince (`stolen-fate-bestiary:jXjo59pIAMteUtUD`) | The Destiny War cites Bestiary 3 p. 38 for Brainchild. The independently supported Brainchild family remains. The cited Bestiary 3 block is absent from the pin. [Brainchild](creatures/brainchild.toml) [The Destiny War](https://es.scribd.com/document/831986788/PZO90191E) |
| Vehanezhad (`stolen-fate-bestiary:6z5AD99UV8IWMtRU`) | The Destiny War area E2 cites Bestiary 2 p. 91 for Crystal Dragon (Great Wyrm). The Draconic Codex crystal dragons are different stages or editions. [The Destiny War](https://es.scribd.com/document/831986788/PZO90191E) |
| Demongate Colossus (`stolen-fate-bestiary:2crt0oeOnu3G3Nhw`) | The Destiny War p. 11 cites Bestiary 3 p. 220 for Radiant Warden and identifies the colossus as one. The pin has the later Monster Core 2 radiant warden and lacks the cited legacy block. [Radiant Wardens](creatures/radiant-warden.toml) [The Destiny War](https://es.scribd.com/document/831986788/PZO90191E) |
| Svaryr Soldier (`stolen-fate-bestiary:c5PsLzWosNiKXU6o`) | Worst of All Possible Worlds areas G4–G5, pp. 42–43, identify the soldiers as einherjar and cite Bestiary 3 p. 89. The family remains supported. The cited legacy block is absent. [Einherji](creatures/einherji.toml) [Worst of All Possible Worlds](https://www.scribd.com/document/755135225/PF-2e-Stolen-Fate-3-Worst-of-All-Possible-Worlds) |
| Svaryr Commander (`stolen-fate-bestiary:qHCZeqTMADZcqqBp`) | Worst of All Possible Worlds areas G4–G5, pp. 42–43, identify the commanders as valkyries and cite Bestiary 3 p. 281. The family remains supported. The cited legacy block is absent. [Valkyrie](creatures/valkyrie.toml) [Worst of All Possible Worlds](https://www.scribd.com/document/755135225/PF-2e-Stolen-Fate-3-Worst-of-All-Possible-Worlds) |
| Statue of Alaznist (`seven-dooms-for-sandpoint-bestiary:RM9NdjSOuLqKwWPn`) | Seven Dooms for Sandpoint area B4c, p. 19, cites Bestiary p. 21 for Animated Statue. The published encounter independently establishes that it is an animated stone guardian. Its exact legacy donor is absent. [Animated Statue](creatures/animated-statue.toml) [Seven Dooms for Sandpoint](https://pt.scribd.com/document/862240884/A1-Seven-Dooms-for-Sandpoint-Campanha-Nivel-4-a-12-PF2E) |
| False Devil (`seven-dooms-for-sandpoint-bestiary:RRXHzISbHxLnvQ3q`) | Seven Dooms for Sandpoint area F1, p. 83, identifies the False Devil as a winged chupacabra and cites Bestiary 2 p. 52. Monster Core reprints the creature. The cited Bestiary 2 actor is absent from the pin. [Chupacabra](creatures/chupacabra.toml) [Seven Dooms for Sandpoint](https://pt.scribd.com/document/862240884/A1-Seven-Dooms-for-Sandpoint-Campanha-Nivel-4-a-12-PF2E) |
| Angry Townsfolk (`seven-dooms-for-sandpoint-bestiary:zrS9TBd2Tp3YIykQ`) | The adventure's Angry Townsfolk use Urban Chasers, the Bestiary 3 City Guard Squadron's distinctive activity. The pinned NPC Core squadron lacks that activity and postdates the adventure. [Seven Dooms for Sandpoint](https://pt.scribd.com/document/862240884/A1-Seven-Dooms-for-Sandpoint-Campanha-Nivel-4-a-12-PF2E) |
| Fiendish Flock (`seven-dooms-for-sandpoint-bestiary:RDgoqD06xZDjwPpS`) | Seven Dooms for Sandpoint pp. 160–161 cites Bestiary 2 p. 221 for Raven Swarm and describes the flock as a mix of four bird kinds. The Monster Core 2 raven swarm and adventure-specific comparators are different records. [Seven Dooms for Sandpoint](https://pt.scribd.com/document/862240884/A1-Seven-Dooms-for-Sandpoint-Campanha-Nivel-4-a-12-PF2E) |
| Bystander (`wardens-of-wildwood-bestiary:aUSYu3w1TSufTlLP`) | Pactbreaker pp. 26–27 cites Gamemastery Guide p. 232 for Guard, with the Monster Core p. 6 Elite adjustment. None of the pinned Guard actors is that Gamemastery Guide block. [Pactbreaker](https://www.scribd.com/document/1055734887/Pact-Breaker) |
| Wraithvine Offshoot (`wardens-of-wildwood-bestiary:xV8QIBCeKOm2GQXL`) | Pactbreaker areas B1 and B2, pp. 29–30, cite Bestiary 2 p. 170 for Mandragora. The named Wraithvine offshoots belong with their parent in the encounter. The exact legacy Mandragora is absent from the pin. [Wraithvine](creatures/wraithvine.toml) [Pactbreaker](https://www.scribd.com/document/1055734887/Pact-Breaker) |
| Rancorous Druids (`wardens-of-wildwood-bestiary:bO3DhcY4fumsjnW4`) | Shepherd of Decay cites Bestiary 3 p. 213 for Rancorous Priesthood. The pinned NPC Core and Spore War comparators postdate this edition. |
| Living Nightmare (`curtain-call-bestiary:WFZpAABKj85MK8y8`) | Stage Fright pp. 24–25 identifies the Living Nightmares as animate dreams and cites Bestiary 2 p. 18. The pinned Gatewalkers and Monster Core 2 blocks do not supply that exact publication. [Animate Dream](creatures/animate-dream.toml) [Stage Fright](https://www.scribd.com/document/937957606/01-Stage-Fright) |
| Nemesis (`curtain-call-bestiary:d4uqDeZ03CKl43zF`) | Stage Fright p. 93 identifies Nemesis as a brainchild and cites Bestiary 3 p. 38. The cited legacy block is absent. Its Brainchild family remains supported. [Brainchild](creatures/brainchild.toml) [Stage Fright](https://www.scribd.com/document/937957606/01-Stage-Fright) |
| Animated Boiler (`curtain-call-bestiary:SGWcXt1bqMh09qab`) | Singer, Stalker, Skinsaw Man area C13 cites Bestiary 3 p. 18 for Animated Furnace. The Monster Core 2 actor is a later reprint. [Singer, Stalker, Skinsaw Man](https://www.scribd.com/document/937957466/02-Singer-Stalker-Skinsaw-Man) |
| Unrisen Slithermaw (`spore-war-bestiary:rIoJXbPU9sqw9lm5`) | The Secret of Deathstalk Tower area I, pp. 56–57, cites Book of the Dead p. 153 for Unrisen. The pinned Monster Core 2 actor is later. The independently supported family membership remains. [Unrisen](creatures/unrisen.toml) [The Secret of Deathstalk Tower](https://treasure.fractumseraph.net/Games/Paper/AllGGnPathfinder2E/PF2%20-%20Spore%20War%20AP%20-%2002%20-%20The%20Secret%20if%20Deathstalk%20Tower.pdf) |
| Bone Gladiator (`abomination-vaults-bestiary:rketcmqDQJbFFYfq`) | Hands of the Devil area B25, p. 23, cites Bestiary p. 299 for Skeletal Hulk and describes the Bone Gladiator as an assembled hulk. The pinned Monster Core reprint is a family comparator. [Skeletal Hulks](creatures/skeletal-hulk.toml) [Hands of the Devil](https://pdfcoffee.com/abomination-vaults-part-2-of-3-hands-of-the-devil-3-pdf-free.html) |
| Roc Rider (`prey-for-death-bestiary:ll6U1Rcxz6LBLfId`) | Prey for Death p. 23 cites Bestiary 3 p. 9 for Adlet. The pinned Monster Core 2 actor is later, and the adventure separately establishes the Roc Rider as an adlet. [Adlet](creatures/adlet.toml) [Prey for Death](https://www.scribd.com/document/903254129/Pathfinder-2e-Prey-for-Death-ORC) |
| Gorumite Infantry (`prey-for-death-bestiary:VUnzeDyz7gkJbS15`) | Prey for Death area A5, p. 27, cites Bestiary 3 p. 47 for City Guard Squadron. The pinned NPC Core actor is later. This troop is the temple's infantry, with its own authored role. [Prey for Death](https://www.scribd.com/document/903254129/Pathfinder-2e-Prey-for-Death-ORC) |
| Valkyrie of Gorum (`prey-for-death-bestiary:JONtxbGJqM0Vpake`) | Prey for Death p. 36 cites Bestiary 3 p. 281 for Valkyrie. The pinned Monster Core 2 actor is later, and the valkyrie of Gorum is an independently supported peer. [Valkyrie](creatures/valkyrie.toml) [Prey for Death](https://www.scribd.com/document/903254129/Pathfinder-2e-Prey-for-Death-ORC) |
| Clockwork Belimarius (`rusthenge-bestiary:romVSuOVkSVFwsN4`) | Rusthenge pp. 47–48 cites Bestiary 3 p. 50 for Clockwork Mage. The Monster Core 2 mage in the pin is later. [Rusthenge](https://ru.scribd.com/document/896803922/Rusthenge-v1-1) |
| Clockwork Serpent Spy (`rusthenge-bestiary:DetuCfGXs1UGdVdz`) | Rusthenge cites Bestiary 3 p. 48 for Clockwork Spy. The Monster Core 2 spy in the pin is later. [Rusthenge](https://ru.scribd.com/document/896803922/Rusthenge-v1-1) |
| Vlorian Cythnigot (`rusthenge-bestiary:heYhZGnVa9XSFuUN`) | Rusthenge p. 30 cites Bestiary 2 p. 212 for Cythnigot. The Monster Core cythnigot is later, and the Vlorian actor independently belongs to that creature family. [Cythnigot](creatures/cythnigot.toml) [Rusthenge](https://ru.scribd.com/document/896803922/Rusthenge-v1-1) |
| Werendegar (`kingmaker-bestiary:qLfHY6uNUQ99NZei`) | Kingmaker area A3, pp. 488–489, identifies Werendegar as a gimmerling and cites Bestiary p. 177. The pinned Monster Core reprint is a family comparator. The exact legacy actor is absent. [Gimmerlings](creatures/gimmerling.toml) [Kingmaker area A3](https://rpg.korliane.org/Pathfinder%202e/Adventure%20Path/Kingmaker/Adventure%20Path/PZO2020%20478-501%20CH11.pdf) |
| Bloody Beetle Exoskeleton (`pfs-season-3-bestiary:AIO9Hug8KBesUfxI`) | Delve the Pallid Depths p. 22 cites Bestiary p. 299 for Skeletal Giant. The pinned earlier Elite scenario actor and the later Monster Core actor are comparators. [Delve the Pallid Depths](https://pt.scribd.com/document/885683024/PZOPFS0310-Delve-the-Pallid-Depths) |
| Animated Cookware (`pfs-season-3-bestiary:9FB0dIfsZSk6bdKt`) | Fury’s Toll area A4, pp. 9, 18 and 22, cites Bestiary p. 20 for Animated Armor. The exact legacy block is absent. The scene independently puts the cookware alongside Safa’s animated roast. [Fury’s Toll Kitchen](creatures/furys-toll-kitchen.toml) [Fury's Toll](https://treasure.fractumseraph.net/Games/Paper/AllGGnPathfinder2E/PFS03-12%20-%20Fury%27s%20Toll.pdf) |
| Ninth Army Soldier (`pfs-season-3-bestiary:FfhpuXIxjhWGVnv2`) | Escape from Oppara pp. 23–24 cites Gamemastery Guide p. 227 for Bounty Hunter. The NPC Core record is a later reprint. [Escape from Oppara Ninth Army](creatures/escape-from-oppara-ninth-army.toml) [Escape from Oppara](https://www.scribd.com/document/911522617/PF2-S03-16-Escape-From-Oppara) |
| Ninth Army Guard (`pfs-season-3-bestiary:byhh6wysf9MdM7LM`) | Escape from Oppara p. 19 cites Gamemastery Guide p. 232 for Guard. The indexed Society Guard is from Revolution on the Riverside and the NPC Core Guard is later. [Escape from Oppara Ninth Army](creatures/escape-from-oppara-ninth-army.toml) [Escape from Oppara](https://www.scribd.com/document/911522617/PF2-S03-16-Escape-From-Oppara) |
| Ninth Army Operative (`pfs-season-3-bestiary:AffE7EuKLFijoJzG`) | Escape from Oppara pp. 19 and 23 cites Gamemastery Guide p. 234 for Watch Officer. The pinned NPC Core actor is a later reprint. [Escape from Oppara Ninth Army](creatures/escape-from-oppara-ninth-army.toml) [Escape from Oppara](https://www.scribd.com/document/911522617/PF2-S03-16-Escape-From-Oppara) |
| Grim Rictus Robber (`pfs-season-4-bestiary:r77a464nSqsntQnv`) | Return to the Grave cites Gamemastery Guide p. 214 for Commoner. The pinned NPC Core Commoner is a later reprint. |
| Grim Rictus Bridge Guard (`pfs-season-4-bestiary:jJwEeklWJu49aXi7`) | Return to the Grave cites Gamemastery Guide p. 232 for Guard. The indexed Society and NPC Core Guard records do not supply that exact block. |
| Bloody Barber Gang Leader (`pfs-season-4-bestiary:YcSoXBR5lacVKYzX`) | A Most Wondrous Exchange! area C1, p. 35, cites Gamemastery Guide p. 249 for Gang Leader. The NPC Core record is later. [Close Shave Bloody Barbers](creatures/close-shave-bloody-barbers.toml) [A Most Wondrous Exchange!](https://www.scribd.com/document/911522557/PF2-S04-07-a-Most-Wondrous-Exchange) |
| Bloody Barber Ruffian (`pfs-season-4-bestiary:7yap6E0QQkY0N9HO`) | A Most Wondrous Exchange! area C1, p. 25, cites Gamemastery Guide p. 209 for Ruffian. The earlier Society Ruffian is a separate appearance of the same kit. [Close Shave Bloody Barbers](creatures/close-shave-bloody-barbers.toml) [A Most Wondrous Exchange!](https://www.scribd.com/document/911522557/PF2-S04-07-a-Most-Wondrous-Exchange) |
| Bandit Skullcracker (`pfs-season-4-bestiary:ntw6udZsknaAx6Ra`) | Battle for Star's Fate area A, p. 23, identifies the role as a variant bandit from Gamemastery Guide. Its page 245 is a cross-reference mismatch, as that page has the Smith. The original Bandit on p. 209 has Dread Striker and matching AC, HP and saves. The pinned NPC Core Bandit is later. [Battle for Star's Fate](https://www.scribd.com/document/911522558/PF2-S04-08-Battle-for-Stars-Fate) |
| Ambush Assassin (`pfs-season-4-bestiary:2rEw46Ye8jWPkXys`) | Blessings of the Forest area E, pp. 80–81, cites Gamemastery Guide p. 211 for Assassin. The NPC Core record is a later reprint. [Blessings of the Forest Ambushers](creatures/blessings-of-the-forest-ambushers.toml) [Blessings of the Forest](https://www.scribd.com/document/911522567/PF2-S04-99-Blessings-of-the-Forest) |
| Ambush Observer (`pfs-season-4-bestiary:OXhYQYaXtFRHj0EG`) | Blessings of the Forest area E, p. 53, cites Gamemastery Guide p. 210 for Burglar. The NPC Core record is a later reprint. [Blessings of the Forest Ambushers](creatures/blessings-of-the-forest-ambushers.toml) [Blessings of the Forest](https://www.scribd.com/document/911522567/PF2-S04-99-Blessings-of-the-Forest) |
| Elven Grave Robber (`pfs-season-4-bestiary:4bGcT950NIM36Pmn`) | Blessings of the Forest p. 37 cites Gamemastery Guide p. 208 for Grave Robber. The NPC Core record is a later reprint. [Blessings of the Forest](https://www.scribd.com/document/911522567/PF2-S04-99-Blessings-of-the-Forest) |
| Elven Hunter (`pfs-season-4-bestiary:4NyzLWjptheUAbgW`) | Blessings of the Forest area B, pp. 62 and 76, cites Gamemastery Guide p. 219 for Hunter. The NPC Core record is a later reprint. [Blessings of the Forest](https://www.scribd.com/document/911522567/PF2-S04-99-Blessings-of-the-Forest) |
| Recon Scout (`pfs-season-4-bestiary:7NNuVN0DwPvmZLN9`) | Blessings of the Forest area D, p. 65, cites Gamemastery Guide p. 227 for Monster Hunter. The other pinned adventure variants are separate adaptations. [Blessings of the Forest](https://www.scribd.com/document/911522567/PF2-S04-99-Blessings-of-the-Forest) |
| Recon Patroller (`pfs-season-4-bestiary:0x30gt2GzALItGAh`) | Blessings of the Forest areas B and D cite Gamemastery Guide p. 218 for Poacher. The NPC Core record is a later reprint. [Blessings of the Forest](https://www.scribd.com/document/911522567/PF2-S04-99-Blessings-of-the-Forest) |
| Ambush Scout (`pfs-season-4-bestiary:MJd091LyUYQR2cK0`) | Blessings of the Forest area E cites Gamemastery Guide p. 209 for Ruffian. Neither Society Ruffian copy nor the NPC Core version is the exact cited source. [Blessings of the Forest Ambushers](creatures/blessings-of-the-forest-ambushers.toml) [Blessings of the Forest](https://www.scribd.com/document/911522567/PF2-S04-99-Blessings-of-the-Forest) |
| Ambush Spy (`pfs-season-4-bestiary:8OzYnoDXrQcSL0GD`) | Blessings of the Forest area E, p. 66, cites Gamemastery Guide p. 207 for Spy. The NPC Core record is a later reprint. [Blessings of the Forest Ambushers](creatures/blessings-of-the-forest-ambushers.toml) [Blessings of the Forest](https://www.scribd.com/document/911522567/PF2-S04-99-Blessings-of-the-Forest) |
| Ambush Raider (`pfs-season-4-bestiary:RpDO2ClbBiAUfQCL`) | Blessings of the Forest area E, p. 66, cites Gamemastery Guide p. 217 for Tomb Raider. The NPC Core record is a later reprint. [Blessings of the Forest Ambushers](creatures/blessings-of-the-forest-ambushers.toml) [Blessings of the Forest](https://www.scribd.com/document/911522567/PF2-S04-99-Blessings-of-the-Forest) |
| Elven Torchbearer (`pfs-season-4-bestiary:U5pmX9DX9Xk7zrJj`) | Blessings of the Forest area B, p. 49, cites Gamemastery Guide p. 219 for Torchbearer. The pinned NPC Core record is later. [Blessings of the Forest](https://www.scribd.com/document/911522567/PF2-S04-99-Blessings-of-the-Forest) |
| Elven Tracker (`pfs-season-4-bestiary:55XJegJx3b5MoB2s`) | Blessings of the Forest area B, p. 49, cites Gamemastery Guide p. 219 for Tracker. The NPC Core record is a later reprint. [Blessings of the Forest](https://www.scribd.com/document/911522567/PF2-S04-99-Blessings-of-the-Forest) |
| Sezelrian Warg (`pfs-season-5-bestiary:0dQiQc0E38o6Yvmd`) | Cleansing the Flame p. 24 cites Bestiary p. 322 for Winter Wolf. The named Sezelrian Warg has smoky fire breath. The exact legacy endpoint is absent and the Monster Core Witchwarg is a reprint comparator. [Cleansing the Flame](https://www.scribd.com/document/911522398/PF2-S05-15-Cleansing-the-Flame) |

### Templates inferred from the pinned record

| Exact Foundry actor | Evidence |
| --- | --- |
| Sporeborn Skull (`sky-kings-tomb-bestiary:YZAlF4mBzvVB4WBU`) | The exact Flaming Skull name in the blurb, forehead strike, and on-destruction explosion identify the legacy Flaming Skull chassis with high confidence. The spore effects are authored changes. The pin has only a later Monster Core 2 exact-title block. |
| Hryngar Officer (`sky-kings-tomb-bestiary:RWXhwi8R7t3l7T1k`) | The authored Captain of the Guard line and the distinctive Aura of Command, Shield Warden, and Shielded Advance establish the legacy role with high confidence. Heavy is the Crown predates NPC Core. |
| Hryngar Skull Collector (`sky-kings-tomb-bestiary:MhJrVjr9SjFv9WZy`) | The authored Executioner line with Behead and Mark for Death establishes the legacy role with high confidence. Heavy is the Crown predates NPC Core. |
| Hryngar Veteran (`sky-kings-tomb-bestiary:VW3r97IFCEGZwHo5`) | The authored Gang Leader line with Brutal Rally, Gang Up, and Quick Draw establishes the legacy role with high confidence. Heavy is the Crown predates NPC Core. |
| Variant Dread Wraith (`season-of-ghosts-bestiary:BQvtFFZIfICblybJ`) | The variant's title, wraith trait and distinctive Draining Presence, Absorb Wraith and Wraith Spawn establish the legacy Dread Wraith with high confidence. The pin has the later War Wraith without Wraith Spawn. [Wraith](creatures/wraith.toml) |
| Fungal Abomination (`spore-war-bestiary:bwU58Qns7TzR43Jj`) | The Shoggoth blurb with All-Around Vision, Constrict, Eat Away and Engulf identifies the legacy Shoggoth with high confidence. Monster Core 2 is later. |
| Web Grub (`shades-of-blood-bestiary:1xZBbOp6wBPjwTIf`) | The Giant Maggot blurb and the Gnaw Flesh, Grab and tremorsense kit identify the legacy Giant Maggot with high confidence. The Monster Core 2 actor is a later comparator. |
| Vikandian (`shades-of-blood-bestiary:PdbSy7QbpzOL6TaZ`) | The variant reproduces the legacy Nosferatu Malefactor lore, Fast Healing 10, Plague of Ancients, and the full rat-swarm and coffin-restoration kit. This identifies the legacy Malefactor with high confidence. The exact-title Monster Core 2 Malefactor reprint postdates The Broken Palace. [Nosferatus](creatures/nosferatu.toml) |
| Demonic Muckrager (`gatewalkers-bestiary:SbJe7zmuevvBFhad`) | The authored Earthen Destrier line and Earth Glide, Lancing Charge, and Tilting Strike identify the legacy chassis with high confidence. The Monster Core 2 actor postdates Gatewalkers. [Earthen Destriers](creatures/earthen-destrier.toml) |
| Scented Candle Homunculus (`one-shot-bestiary:8BMVxqhcdNtdStUj`) | The authored homunculus name and the retained Master Link and jaws identify the legacy Homunculus chassis with high confidence. The scented candle body remains a genuine homunculus in the family. Monster Core is later. [Homunculus](creatures/homunculus.toml) |
| The Disciples (`crown-of-the-kobold-king-bestiary:IYrz3P4rsRr0TnmK`) | The Unrisen blurb and Agonized Howl, Awful Approach and Rise Again identify the earlier Unrisen chassis with high confidence. The Monster Core 2 actor is a later comparator. [Unrisen](creatures/unrisen.toml) [Crown of the Kobold King](https://app.demiplane.com/nexus/pathfinder2e/creatures/dismemberment-table) |
| Ankou Assassin (`kingmaker-bestiary:m8kwG6NskYDlBSCy`) | The authored Ankou name and Shadow Doubles, wing and claw kit identify the legacy ankou with high confidence. The Monster Core 2 Ozthoom uses the same creature lore under a new name and is a later family comparator. [Ankou and Ozthoom](creatures/ankou.toml) |
| Chew Spider (`kingmaker-bestiary:1upVC05DY7YzxNsr`) | The Spider Swarm blurb alongside copied IDs for Web Sense, swarm mind, bites and poison identifies the legacy Spider Swarm with high confidence. The Monster Core edition postdates the conversion. |
| Cyclops Zombie (`kingmaker-bestiary:8cRXmQ9vd93T0m2N`) | The Zombie Hulk blurb with Corpse Throwing, Slow and Wide Swing establishes the legacy chassis with high confidence. The pinned Monster Core hulk postdates Kingmaker. |
| Whalesteed (`lost-omens-bestiary:MQBH5svYUyhd3RsK`) | The Bottlenose Dolphin blurb with the exact copied IDs for Deep Breath, Ramming Speed, snout and echolocation identifies the legacy dolphin with high confidence. The pinned Monster Core block is later than the Travel Guide. |
| Vulture Rat (`lost-omens-bestiary:yRhCsQsoz1Uqvkmk`) | The Giant Rat line and copied jaws and disease IDs support a legacy Giant Rat adaptation with high confidence. The Travel Guide predates the Monster Core block with Putrid Plague. |
| Baccali Alpaca (`lost-omens-bestiary:mpT2AbFjoyDBDN5l`) | The Riding Pony blurb with Buck and Gallop identifies the old Riding Pony chassis with high confidence. The Travel Guide predates the pinned Monster Core block. |
| Two-Headed Goat Eidolon (`pfs-season-5-bestiary:FQI8cKxD4A6bG8sJ`) | The Variant chimera blurb and converted multiheaded actions establish chimera lineage. The February 2024 quest predates the pinned 2024 Monster Core Chimera, and the older legacy Chimera is absent from the pin. The Goat Eidolon versions are grouped under case 99. [Goat Eidolon](creatures/escorting-a-mirage-goat-eidolon.toml) [Escorting a Mirage](https://store.paizo.com/pathfinder-quest-2-17-escorting-a-mirage) |
| Three-Headed Goat Eidolon (`pfs-season-5-bestiary:tVEpi32axSPlmIjL`) | The Variant chimera blurb and Three Headed and Three-Headed Strike establish legacy chimera lineage. The February 2024 quest predates the pinned 2024 Monster Core Chimera, and the older legacy Chimera is absent from the pin. See case 99 for the family. [Goat Eidolon](creatures/escorting-a-mirage-goat-eidolon.toml) [Escorting a Mirage](https://store.paizo.com/pathfinder-quest-2-17-escorting-a-mirage) |
| Iron Ring Deckhand (`pfs-season-3-bestiary:ips7faBeWNAqpByM`) | The Dockhand blurb and Heft Crate and Swig establish the legacy Dockhand chassis with high confidence. Foundation's Price predates NPC Core. |
| Iron Ring Pirate (`pfs-season-3-bestiary:h2vnwOGmGFcKVGYq`) | The Pirate blurb and Boarding Action and Bravery establish the legacy Pirate chassis with high confidence. Foundation's Price predates NPC Core. |
| Ninth Army Bodyguard (`pfs-season-3-bestiary:phgXSggQiGRNn4Yr`) | The Bodyguard blurb, Bodyguard's Defense and greatclub and sap identify the legacy Bodyguard with high confidence. This scenario predates NPC Core. |
| Ninth Army Burglar (`pfs-season-3-bestiary:4XlfENtBfF9GB2fy`) | The Burglar blurb, Deny Advantage, Mobility and the trap save bonus identify the legacy Burglar with high confidence. This scenario predates NPC Core. |
| Ninth Army Fence (`pfs-season-3-bestiary:njJCv6ItwIzwO3Xj`) | The Fence blurb, Fence's Eye and Quick Rummage identify the legacy Fence with high confidence. This scenario predates NPC Core. |
| Ninth Army Ruffian (`pfs-season-3-bestiary:RLBOKSaMrOCA4fdZ`) | The Ruffian blurb and the retained Brutal Beating, Sneak Attack, Attack of Opportunity and Snagging Strike identify the legacy Gamemastery Guide Ruffian with high confidence. The pinned Society Ruffians are separate scenario uses. |
| Bloody Barber Thief (`pfs-season-4-bestiary:WET7yEJxJmqQUMmn`) | The source blurb and the printed block's trap save bonus, Deny Advantage, Mobility and Sneak Attack identify the legacy Burglar with high confidence. NPC Core is later. [Close Shave Bloody Barbers](creatures/close-shave-bloody-barbers.toml) [A Most Wondrous Exchange!](https://www.scribd.com/document/911522557/PF2-S04-07-a-Most-Wondrous-Exchange) |
| Steadied Dohv-Dranna (`pfs-season-5-bestiary:R110GkevjeNDEfNb`) | The variant name, exact legacy brain collector lore, Brain Blisters, Brain Loss, Collect Brain and Brain Collector Venom establish the earlier Brain Collector with high confidence. The scenario predates Monster Core's Jah-Tohl reprint, and the pin's Undead Brain Collector is a different subtype. [Brain Collectors](creatures/brain-collector.toml) |

## Reviewed actors with no supported link

Revisit these comparisons if new source evidence establishes a specific
relationship.

| Exact Foundry actor | Evidence |
| --- | --- |
| Sodden Sentinel (`extinction-curse-bestiary:f4H9d0b1vJvxeFqs`) | Siege of the Dinosaurs cites the general Bestiary zombie entry, p. 340, and gives five shrine revenants this single Sodden Sentinel block. Its Tainted Guts, Pummel the Fallen and Seawater Retch support a specific authored block. No identified second record or particular zombie variant supports a source link. |
| Silverhand Salvo (`curtain-call-bestiary:ftKv0WsRlX7uasez`) | Singer, Stalker, Skinsaw Man describes Silverhand Salvo as the casino's gambling devil and gives him a full named block. The indexed Gambling Companion has unrelated traits and rules. No matching gambling devil actor is in the pin. [Singer, Stalker, Skinsaw Man](https://www.scribd.com/document/937957466/02-Singer-Stalker-Skinsaw-Man) |
| Merfolk Wavecaller (`myth-speaker-bestiary:XXWSvVIZ4HuAFGTX`) | The two Wavecallers represent separate authored spellcasting concepts for this pin. The Titanbane actor uses song and drowning effects, claws and its own spells, while the Monster Core actor uses a dagger and Hydraulic Asphyxiation. The title and aquatic caster role are the available overlap. |
| Skeletal Guardian (`vaultlines-bestiary:k1JfPqmv1M8pJFD9`) | Vaultlines gives the Skeletal Guardian a separate level 12 role with Fangs and a longsword and shield kit. The general Skeleton blurb and generic Reactive Strike and Shield Block supply category evidence. The pinned guardian shares no owned item IDs with another actor. |
| Risen Ydrei (`vaultlines-bestiary:lelcAEPz7TWgSZBN`) | The Risen Ydrei block has distinct named abilities including Baleful Bite, Impenetrable Scales, Necrotic Venom and Slithering Surge. There is no other indexed Ydrei form. The general zombie rules in the blurb and block supply category evidence without a specific match. |
| Ghost Mold Zombie (`vaultlines-bestiary:nQMyNbz4dNTN6Ij6`) | The ghost-mold actor has its own spore-driven Vitality Spasm and Fearsome Exposure. Its generic zombie rules are Slow, void healing and Grab. No other pinned block shares this authored role or matchable distinctive template. |
| Augsten Arudora (`bastion-of-blasphemies-bestiary:gbuh5CHc7mr2YU2A`) | Bastion of Blasphemies pp. 99–101 identifies Augsten as a person transformed into an ogre and cites the Monster Core ogre material on p. 250. The custom whip, rubble and Bullying Command kit supplies no specific donor or additional block for Augsten. [Bastion of Blasphemies](https://www.scribd.com/document/1072265417/PZO15224E-Bastion-of-Blasphemies) |
| Dismemberment Table (`crown-of-the-kobold-king-bestiary:4kAU6bQdEZYCqEh7`) | Crown of the Kobold King gives the Dismemberment Table its own blade and strap strikes, Haunted trait and Disabling Strike. Its general animated-object Construct Armor reference supplies category rules and does not name another exact creature block. [Crown of the Kobold King](https://app.demiplane.com/nexus/pathfinder2e/creatures/dismemberment-table) |
| Animated Wardrobe (`troubles-in-grayce-bestiary:WPP72z4n7z7qTbkq`) | Troubles in Grayce area A9, pp. 64–65, references Monster Core p. 18's Animated Object heading. The wardrobe independently animates in Thalleus's ritual and has its own door attack, clothes whip and construct armor. The reference establishes the object category. [Troubles in Grayce](https://www.scribd.com/document/1065865074/Pathfinder-2e-Troubles-in-Grayce) |
| Omelia (`claws-of-the-tyrant-bestiary:M2Co6b3pKO3TOWQj`) | Claws of the Tyrant pp. 36–37 refers to Ghoul Hunter on Monster Core p. 162, a page that contains Ghoul Stalker and Ghoul Soldier. Both supply the named ghoul-wide abilities and neither supplies Omelia’s distinctive Hunt Prey or an exact owned-item match. Her in-world ghoul identity supports a family peer. [Ghoul](creatures/ghoul.toml) [Claws of the Tyrant](https://de.scribd.com/document/847004225/PF2-Claws-of-the-Tyrant-OEF-PZO14003E-Bookmarked) |
| Skeletal Tiger Lord (`kingmaker-bestiary:vs8QT4LYEcQfA6Us`) | The skeletal Tiger Lord has an Armag’s Tomb role tied to the trap in area D5, which powers its Rejuvenation. Its greatsword and composite longbow kit is distinct from the living Tiger Lord's axe and shield kit. Its only shared owned item with other skeleton templates is generic Void Healing. [Kingmaker D5 map](https://rpg.korliane.org/Pathfinder%202e/Adventure%20Path/Kingmaker/Maps%20v2.pdf) |
| Animated Axe (`season-of-ghosts-bestiary:V67VC975O8iC1Yq2`) | No Breath to Cry area C20, p. 59, cites the original Bestiary Animated Object entry, and uses the animated broom as the Construct Armor rule reference. The axe's flight, attack, defenses and actor role are bespoke. The legacy broom is absent and the later Monster Core broom is a different comparator. [No Breath to Cry](https://www.scribd.com/document/748047848/3-No-Breath-to-Cry) |
