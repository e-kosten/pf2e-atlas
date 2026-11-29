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
