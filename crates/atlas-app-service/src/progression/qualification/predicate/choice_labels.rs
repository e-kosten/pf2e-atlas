//! Exact English choice captions for the pinned source. These are display
//! vocabulary only. Bindings use the producer and literal option identities.
use atlas_record::{progression::STANDARD_SKILLS, source_content::is_intact_prepared_text};

pub(super) fn label(token: &str) -> Option<&str> {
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
    ("PF2E.TraitOccult", "Occult"),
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
            "@UUID[unknown]",
            "<em>Text</em>",
            "{item|name}",
        ] {
            assert_eq!(label(text), None);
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
        for key in CAPTIONS
            .iter()
            .map(|(key, _)| key.to_string())
            .chain(skills)
        {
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
