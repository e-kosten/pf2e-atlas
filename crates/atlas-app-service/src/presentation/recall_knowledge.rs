use atlas_app_model::{
    CreatureRecallKnowledgeDcView, CreatureRecallKnowledgeView, RecordSummaryView,
    ReferenceValueView,
};
use serde_json::Number;
use std::collections::BTreeSet;

use crate::encounters::mechanics::integer;

// GM Core's level-based DCs (0–25), with Foundry's level −1 and the
// Archives of Nethys values for a Weak level −1 creature and an Elite level 25 creature.
const LEVEL_DCS: [u8; 29] = [
    12, 13, 14, 15, 16, 18, 19, 20, 22, 23, 24, 26, 27, 28, 30, 31, 32, 34, 35, 36, 38, 39, 40, 42,
    44, 46, 48, 50, 52,
];
const MIN_LEVEL: i32 = -2;

pub(super) fn project(
    identity: &RecordSummaryView,
    level: Option<&Number>,
) -> Option<CreatureRecallKnowledgeView> {
    if identity.source_type.as_deref() != Some("npc") {
        return None;
    }

    let skills: Vec<_> = identity
        .traits
        .iter()
        .flat_map(|badge| identification_skills(&badge.value).iter().copied())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .map(|(token, label)| ReferenceValueView {
            value: token.into(),
            label: label.into(),
            help: None,
        })
        .collect();
    let dc = level
        .zip(identity.rarity.as_ref())
        .and_then(|(level, rarity)| difficulty_class(level, rarity));
    (!skills.is_empty() || dc.is_some()).then_some(CreatureRecallKnowledgeView { skills, dc })
}

fn difficulty_class(
    level: &Number,
    rarity: &ReferenceValueView,
) -> Option<CreatureRecallKnowledgeDcView> {
    let level = i32::try_from(integer(level)?).ok()?;
    let index = usize::try_from(i64::from(level) - i64::from(MIN_LEVEL)).ok()?;
    let base_dc = *LEVEL_DCS.get(index)?;
    let (rarity_adjustment, unique) = match rarity.value.as_str() {
        "common" => (0, false),
        "uncommon" => (2, false),
        "rare" => (5, false),
        "unique" => (10, true),
        _ => return None,
    };
    let adjusted_dc = base_dc + rarity_adjustment;
    Some(CreatureRecallKnowledgeDcView {
        level,
        base_dc,
        rarity_label: rarity.label.clone(),
        rarity_adjustment,
        value: if unique { base_dc } else { adjusted_dc },
        unique_dc: unique.then_some(adjusted_dc),
    })
}

// GM Core, Creature Identification Skills.
fn identification_skills(trait_id: &str) -> &'static [(&'static str, &'static str)] {
    match trait_id {
        "aberration" | "astral" | "dream" | "ethereal" | "ooze" | "spirit" | "time" => {
            &[("occultism", "Occultism")]
        }
        "animal" | "fey" | "fungus" | "plant" => &[("nature", "Nature")],
        "beast" | "elemental" => &[("arcana", "Arcana"), ("nature", "Nature")],
        "celestial" | "fiend" | "monitor" | "shade" | "undead" => &[("religion", "Religion")],
        "construct" => &[("arcana", "Arcana"), ("crafting", "Crafting")],
        "dragon" => &[("arcana", "Arcana")],
        "humanoid" => &[("society", "Society")],
        _ => &[],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::encounters::mechanics::adjusted_npc_level;
    use atlas_local_state::ParticipantVariant::{Elite, Weak};
    use serde_json::json;

    #[test]
    fn published_examples_match_identification_dcs_and_variant_endpoints() {
        for (level, rarity, expected) in [
            (8, "common", (24, None)),
            (8, "uncommon", (26, None)),
            (adjusted_npc_level(8, Weak), "uncommon", (25, None)),
            (adjusted_npc_level(8, Elite), "uncommon", (28, None)),
            (1, "rare", (20, None)),
            (25, "unique", (50, Some(60))),
            (adjusted_npc_level(25, Elite), "unique", (52, Some(62))),
            (-1, "common", (13, None)),
            (adjusted_npc_level(-1, Weak), "common", (12, None)),
        ] {
            let dc = difficulty_class(&level.into(), &rarity.into()).unwrap();
            assert_eq!((dc.value, dc.unique_dc), expected, "{level} {rarity}");
        }
    }

    #[test]
    fn common_dc_matches_the_level_table_throughout_the_supported_range() {
        let common = "common".into();
        for (level, expected) in [
            (-2, 12),
            (-1, 13),
            (0, 14),
            (1, 15),
            (2, 16),
            (3, 18),
            (4, 19),
            (5, 20),
            (6, 22),
            (7, 23),
            (8, 24),
            (9, 26),
            (10, 27),
            (11, 28),
            (12, 30),
            (13, 31),
            (14, 32),
            (15, 34),
            (16, 35),
            (17, 36),
            (18, 38),
            (19, 39),
            (20, 40),
            (21, 42),
            (22, 44),
            (23, 46),
            (24, 48),
            (25, 50),
            (26, 52),
        ] {
            let dc = difficulty_class(&level.into(), &common).unwrap();
            assert_eq!(dc.value, expected, "level {level}");
        }
    }

    #[test]
    fn levels_must_be_supported_integers_and_rarity_must_be_known() {
        let common = "common".into();
        assert_eq!(
            difficulty_class(json!(8.0).as_number().unwrap(), &common)
                .unwrap()
                .value,
            24
        );
        for level in [json!(8.5), json!(-3), json!(27), json!(i64::MAX)] {
            assert!(difficulty_class(level.as_number().unwrap(), &common).is_none());
        }
        assert!(difficulty_class(&8.into(), &"unknown".into()).is_none());
    }
}
