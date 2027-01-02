//! Exact English choice captions for the pinned source. These are display
//! vocabulary only. Bindings use the producer and literal option identities.
use atlas_record::{progression::STANDARD_SKILLS, source_content::is_intact_prepared_text};

pub(in crate::progression) fn label(token: &str) -> Option<&str> {
    if let Some(skill) = token.strip_prefix("PF2E.Skill.") {
        return STANDARD_SKILLS.iter().copied().find(|&name| name == skill);
    }
    if token.starts_with("PF2E.") {
        return CAPTIONS
            .iter()
            .find_map(|&(key, label)| (key == token).then_some(label));
    }
    let literal = token.trim();
    (is_intact_prepared_text(literal)
        && !literal.contains(['<', '>', '{', '}', '[', ']', '@', '_'])
        && !literal.contains("://")
        && !literal
            .split_whitespace()
            .any(|word| word.trim_end_matches('.').contains('.'))
        && literal.chars().any(char::is_alphabetic)
        && !literal.chars().any(char::is_control))
    .then_some(literal)
}

const CAPTIONS: &[(&str, &str)] = &[
    ("PF2E.Dragon.Adamantine", "Adamantine Dragon"),
    ("PF2E.Dragon.Arcane", "Arcane Dragon"),
    ("PF2E.Dragon.Barrage", "Barrage Dragon"),
    ("PF2E.Dragon.Black", "Black Dragon"),
    ("PF2E.Dragon.Blue", "Blue Dragon"),
    ("PF2E.Dragon.Bog", "Bog Dragon"),
    ("PF2E.Dragon.Brass", "Brass Dragon"),
    ("PF2E.Dragon.Brine", "Brine Dragon"),
    ("PF2E.Dragon.Bronze", "Bronze Dragon"),
    ("PF2E.Dragon.Cinder", "Cinder Dragon"),
    ("PF2E.Dragon.Cloud", "Cloud Dragon"),
    ("PF2E.Dragon.Conspirator", "Conspirator Dragon"),
    ("PF2E.Dragon.Copper", "Copper Dragon"),
    ("PF2E.Dragon.Coral", "Coral Dragon"),
    ("PF2E.Dragon.Crystal", "Crystal Dragon"),
    ("PF2E.Dragon.Delight", "Delight Dragon"),
    ("PF2E.Dragon.Despair", "Despair Dragon"),
    ("PF2E.Dragon.Diabolic", "Diabolic Dragon"),
    ("PF2E.Dragon.Divine", "Divine Dragon"),
    ("PF2E.Dragon.Empyreal", "Empyreal Dragon"),
    ("PF2E.Dragon.Executor", "Executor Dragon"),
    ("PF2E.Dragon.Forest", "Forest Dragon"),
    ("PF2E.Dragon.Fortune", "Fortune Dragon"),
    ("PF2E.Dragon.Gold", "Gold Dragon"),
    ("PF2E.Dragon.Green", "Green Dragon"),
    ("PF2E.Dragon.Horned", "Horned Dragon"),
    ("PF2E.Dragon.Magma", "Magma Dragon"),
    ("PF2E.Dragon.Mirage", "Mirage Dragon"),
    ("PF2E.Dragon.Mocking", "Mocking Dragon"),
    ("PF2E.Dragon.Oath", "Oath Dragon"),
    ("PF2E.Dragon.Occult", "Occult Dragon"),
    ("PF2E.Dragon.Omen", "Omen Dragon"),
    ("PF2E.Dragon.Phase", "Phase Dragon"),
    ("PF2E.Dragon.Primal", "Primal Dragon"),
    ("PF2E.Dragon.Red", "Red Dragon"),
    ("PF2E.Dragon.Requiem", "Requiem Dragon"),
    ("PF2E.Dragon.Resurrection", "Resurrection Dragon"),
    ("PF2E.Dragon.Rime", "Rime Dragon"),
    ("PF2E.Dragon.Rune", "Rune Dragon"),
    ("PF2E.Dragon.Sage", "Sage Dragon"),
    ("PF2E.Dragon.Sea", "Sea Dragon"),
    ("PF2E.Dragon.Silver", "Silver Dragon"),
    ("PF2E.Dragon.Sky", "Sky Dragon"),
    ("PF2E.Dragon.Sovereign", "Sovereign Dragon"),
    ("PF2E.Dragon.Stormcrown", "Stormcrown Dragon"),
    ("PF2E.Dragon.Time", "Time Dragon"),
    ("PF2E.Dragon.Umbral", "Umbral Dragon"),
    ("PF2E.Dragon.Underworld", "Underworld Dragon"),
    ("PF2E.Dragon.Vizier", "Vizier Dragon"),
    ("PF2E.Dragon.Vorpal", "Vorpal Dragon"),
    ("PF2E.Dragon.Wailing", "Wailing Dragon"),
    ("PF2E.Dragon.Whisper", "Whisper Dragon"),
    ("PF2E.Dragon.White", "White Dragon"),
    ("PF2E.Dragon.Wish", "Wish Dragon"),
    (
        "PF2E.SpecificRule.Dwarf.DwarvenClan.Aringeld",
        "Clan Aringeld",
    ),
    (
        "PF2E.SpecificRule.Dwarf.DwarvenClan.Breakiron",
        "Clan Breakiron",
    ),
    (
        "PF2E.SpecificRule.Dwarf.DwarvenClan.Firecask",
        "Clan Firecask",
    ),
    (
        "PF2E.SpecificRule.Dwarf.DwarvenClan.Gelderon",
        "Clan Gelderon",
    ),
    (
        "PF2E.SpecificRule.Dwarf.DwarvenClan.Grimmark",
        "Clan Grimmark",
    ),
    (
        "PF2E.SpecificRule.Dwarf.DwarvenClan.Ironfist",
        "Clan Ironfist",
    ),
    (
        "PF2E.SpecificRule.Dwarf.DwarvenClan.Molgrade",
        "Clan Molgrade",
    ),
    (
        "PF2E.SpecificRule.Dwarf.DwarvenClan.Oriddus",
        "Clan Oriddus",
    ),
    (
        "PF2E.SpecificRule.Dwarf.DwarvenClan.Runebinder",
        "Clan Runebinder",
    ),
    (
        "PF2E.SpecificRule.Dwarf.DwarvenClan.Stonefist",
        "Clan Stonefist",
    ),
    ("PF2E.SpecificRule.Dwarf.DwarvenClan.Tolorr", "Clan Tolorr"),
    (
        "PF2E.SpecificRule.Dwarf.DwarvenClan.Vanderholl",
        "Clan Vanderholl",
    ),
    (
        "PF2E.SpecificRule.WardenHuman.Fortitude",
        "Expert in Fortitude saves",
    ),
    ("PF2E.SpecificRule.WardenHuman.HitPoints", "4 Hit Points"),
    (
        "PF2E.SpecificRule.WardenHuman.MediumArmor",
        "Trained in Medium Armor",
    ),
    (
        "PF2E.SpecificRule.Automaton.EnhanceableFeats.CoreAttunement",
        "Core Attunement",
    ),
    (
        "PF2E.SpecificRule.Automaton.EnhanceableFeats.ReinforcedChassis",
        "Reinforced Chassis",
    ),
    (
        "PF2E.SpecificRule.Surki.Evolutions.DampeningField",
        "Dampening Field",
    ),
    (
        "PF2E.SpecificRule.Surki.Evolutions.GroundingClawSpikes",
        "Grounding Claw Spikes",
    ),
    (
        "PF2E.SpecificRule.Surki.Evolutions.LanternBeam",
        "Lantern Beam",
    ),
    (
        "PF2E.SpecificRule.Surki.Evolutions.LanternStrobe",
        "Lantern Strobe",
    ),
    (
        "PF2E.SpecificRule.Surki.Evolutions.ResonatingMembranes",
        "Resonating Membranes",
    ),
    ("PF2E.Actor.Speed.Type.Climb", "Climb"),
    (
        "PF2E.Check.Result.Degree.Attack.criticalSuccess",
        "Critical Hit",
    ),
    ("PF2E.Check.Result.Degree.Attack.success", "Hit"),
    (
        "PF2E.Check.Result.Degree.Check.criticalFailure",
        "Critical Failure",
    ),
    (
        "PF2E.Check.Result.Degree.Check.criticalSuccess",
        "Critical Success",
    ),
    ("PF2E.Check.Result.Degree.Check.failure", "Failure"),
    ("PF2E.Check.Result.Degree.Check.success", "Success"),
    (
        "PF2E.NPCAbility.ChangeShape.Form.Humanoid.Large",
        "Large Humanoid",
    ),
    (
        "PF2E.NPCAbility.IruxiMaskedMummer.DonMask.KingOfStorms",
        "King of Storms",
    ),
    (
        "PF2E.NPCAbility.NopperaBo.Impersonator.AttackOfOpportunity",
        "Attack of Opportunity",
    ),
    (
        "PF2E.NPCAbility.NopperaBo.Impersonator.ElementalAttack",
        "Elemental Attack",
    ),
    (
        "PF2E.NPCAbility.NopperaBo.Impersonator.ShieldCarrier",
        "Shield Carrier",
    ),
    (
        "PF2E.NPCAbility.NopperaBo.Impersonator.SneakAttack",
        "Sneak Attack",
    ),
    ("PF2E.SpecificRule.BodyParts.Arms", "Arms"),
    ("PF2E.SpecificRule.BodyParts.Head", "Head"),
    ("PF2E.SpecificRule.BodyParts.Joints", "Joints"),
    ("PF2E.SpecificRule.BodyParts.Muscles", "Muscles"),
    ("PF2E.SpecificRule.BrevicNoble.Garess", "Garess"),
    ("PF2E.SpecificRule.BrevicNoble.Lebeda", "Lebeda"),
    ("PF2E.SpecificRule.BrevicNoble.Lodovka", "Lodovka"),
    ("PF2E.SpecificRule.BrevicNoble.Medvyed", "Medvyed"),
    ("PF2E.SpecificRule.BrevicNoble.Orlovsky", "Orlovsky"),
    ("PF2E.SpecificRule.BrevicNoble.Surtova", "Surtova"),
    (
        "PF2E.SpecificRule.CampfireChronicler.OfferStory.ChoiceLabels.FlickeringStories",
        "Gain the concealed condition",
    ),
    (
        "PF2E.SpecificRule.ClanWeapon.ClanPistol",
        "Clan Pistol (Ancestry Feat)",
    ),
    (
        "PF2E.SpecificRule.Equipment.FuryCocktail.TitanicLabel",
        "Titanic",
    ),
    (
        "PF2E.SpecificRule.Exemplar.Ikon.Physical.Grant",
        "Grant me a new item.",
    ),
    (
        "PF2E.SpecificRule.Kineticist.KineticGate.ExpandThePortal.Label",
        "Expand the Portal",
    ),
    (
        "PF2E.SpecificRule.Kobold.DragonbloodParagon.KoboldBreath.Label",
        "Kobold Breath",
    ),
    ("PF2E.SpecificRule.MusicalShift.Double.Label", "Double"),
    (
        "PF2E.SpecificRule.Rogue.Debilitation.Enfeebled.Label",
        "Enfeebled",
    ),
    (
        "PF2E.SpecificRule.SeasonOfGhosts.Background.Bitter",
        "Bitter",
    ),
    (
        "PF2E.SpecificRule.SeasonOfGhosts.Background.Family",
        "Family",
    ),
    (
        "PF2E.SpecificRule.SeasonOfGhosts.Background.Foundling",
        "Foundling",
    ),
    (
        "PF2E.SpecificRule.SeasonOfGhosts.Background.Mysterious",
        "Mysterious",
    ),
    (
        "PF2E.SpecificRule.SeasonOfGhosts.Background.NoAdjustment",
        "No Adjustment",
    ),
    (
        "PF2E.SpecificRule.SeasonOfGhosts.Background.Typical",
        "Typical",
    ),
    ("PF2E.SpecificRule.SpellEffectTheFourHunters.South", "South"),
    ("PF2E.SpecificRule.Orc.HoldMark.BurningSun", "Burning Sun"),
    ("PF2E.SpecificRule.Orc.HoldMark.DeathsHead", "Death's Head"),
    (
        "PF2E.SpecificRule.Orc.HoldMark.DefiledCorpse",
        "Defiled Corpse",
    ),
    ("PF2E.SpecificRule.Orc.HoldMark.EmptyHand", "Empty Hand"),
    ("PF2E.TraitArcane", "Arcane"),
    ("PF2E.TraitDivine", "Divine"),
    ("PF2E.TraitOccult", "Occult"),
    ("PF2E.TraitPrimal", "Primal"),
    ("PF2E.Weapon.Base.clan-dagger", "Clan Dagger"),
    ("PF2E.condition.clumsy.name", "Clumsy"),
    ("PF2E.condition.dazzled.name", "Dazzled"),
    ("PF2E.condition.deafened.name", "Deafened"),
    ("PF2E.condition.enfeebled.name", "Enfeebled"),
    ("PF2E.condition.off-guard.name", "Off-Guard"),
    ("PF2E.condition.stupefied.name", "Stupefied"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_keys_placeholders_and_markup() {
        for text in [
            "",
            "PF2E.Unknown",
            " PF2E.Unknown ",
            "OTHER.Key",
            "item_slug",
            "https://example",
            "line\nbreak",
            "@UUID[unknown]",
            "<em>Text</em>",
            "{item|name}",
        ] {
            assert_eq!(label(text), None, "{text:?}");
        }
        assert_eq!(label("PF2E.Skill.Society"), Some("Society"));
        assert_eq!(label("House of Storms"), Some("House of Storms"));
    }

    #[test]
    #[ignore = "requires ATLAS_AUDIT_SOURCE pointing to the pinned PF2E checkout"]
    fn check_grant_choice_captions_against_pinned_english() {
        use serde_json::Value;
        let root = std::path::PathBuf::from(std::env::var_os("ATLAS_AUDIT_SOURCE").unwrap())
            .join("static/lang");
        let catalogs = ["en.json", "re-en.json"].map(|file| {
            serde_json::from_slice::<Value>(&std::fs::read(root.join(file)).unwrap()).unwrap()
        });
        let skills = STANDARD_SKILLS
            .iter()
            .map(|&name| format!("PF2E.Skill.{name}"));
        let mut seen = std::collections::BTreeSet::new();
        for key in CAPTIONS
            .iter()
            .map(|(key, _)| key.to_string())
            .chain(skills)
        {
            assert!(seen.insert(key.clone()), "duplicate caption {key}");
            let expected = catalogs
                .iter()
                .find_map(|data| {
                    key.split('.')
                        .try_fold(data, |node, part| node.get(part))?
                        .as_str()
                })
                .unwrap_or_else(|| panic!("missing pinned caption {key}"));
            assert_eq!(label(&key), Some(expected), "{key}");
        }
    }
}
