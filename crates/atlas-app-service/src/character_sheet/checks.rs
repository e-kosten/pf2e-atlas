use super::*;

pub(super) const ATTRIBUTE_LABELS: [&str; 6] = [
    "Strength",
    "Dexterity",
    "Constitution",
    "Intelligence",
    "Wisdom",
    "Charisma",
];

pub(super) const SKILLS: [(&str, &str, usize); 16] = [
    ("acrobatics", "Acrobatics", 1),
    ("arcana", "Arcana", 3),
    ("athletics", "Athletics", 0),
    ("crafting", "Crafting", 3),
    ("deception", "Deception", 5),
    ("diplomacy", "Diplomacy", 5),
    ("intimidation", "Intimidation", 5),
    ("medicine", "Medicine", 4),
    ("nature", "Nature", 4),
    ("occultism", "Occultism", 3),
    ("performance", "Performance", 5),
    ("religion", "Religion", 4),
    ("society", "Society", 3),
    ("stealth", "Stealth", 1),
    ("survival", "Survival", 4),
    ("thievery", "Thievery", 1),
];
pub(super) const SAVES: [(&str, &str, usize); 4] = [
    ("perception", "Perception", 4),
    ("fortitude", "Fortitude", 2),
    ("reflex", "Reflex", 1),
    ("will", "Will", 4),
];

#[derive(Clone, Copy, Default)]
pub(super) struct AttributeValue {
    pub(super) modifier: Option<i64>,
    pub(super) score: Option<i64>,
}

#[derive(Clone)]
pub(super) struct Checks {
    pub(super) attributes: [AttributeValue; 6],
    pub(super) defenses: Vec<SheetRowView>,
    pub(super) saves: Vec<SheetRowView>,
    pub(super) skills: [Option<SheetRowView>; SKILLS.len()],
    pub(super) lores: Vec<SheetRowView>,
    pub(super) bonuses: Vec<SheetRowView>,
}

impl Checks {
    pub(super) fn sheet(self, mut details: Vec<SheetRowView>) -> [SheetSectionView; 2] {
        let skills = SKILLS
            .into_iter()
            .zip(self.skills)
            .map(|((_, label, _), skill)| skill.unwrap_or_else(|| row(label, Vec::new())))
            .collect();
        let mut lores = self.lores;
        lores.sort_by_cached_key(|row| normalize_record_name(&row.label));
        let order = [
            "Ancestry",
            "Heritage",
            "Class",
            "Background",
            "Key ability",
            "Languages",
            "Size",
            "Age",
            "Gender",
            "Deity",
        ];
        details.sort_by_key(|row| {
            order
                .iter()
                .position(|label| *label == row.label)
                .unwrap_or(order.len())
        });
        [
            section(
                SheetSectionKind::Stats,
                vec![
                    typed_group(
                        SheetGroupKind::Attributes,
                        "Attributes",
                        attribute_rows(self.attributes, AttributeDisplay::Sheet),
                    ),
                    group("Defenses & movement", self.defenses),
                    group("Perception & saves", self.saves),
                    typed_group(SheetGroupKind::Skills, "Skills", skills),
                    group("Lore", lores),
                    group("Other exported bonuses", self.bonuses),
                ],
            ),
            section(
                SheetSectionKind::Profile,
                vec![group("Character details", details)],
            ),
        ]
    }

    pub(super) fn into_context(self) -> Vec<SheetGroupView> {
        let mut skills: Vec<_> = self
            .skills
            .into_iter()
            .flatten()
            .chain(self.lores)
            .collect();
        skills.sort_by_cached_key(|row| normalize_record_name(&row.label));
        vec![
            group("Defenses & movement", self.defenses),
            group("Perception & saves", self.saves),
            group(
                "Ability scores",
                attribute_rows(self.attributes, AttributeDisplay::Context),
            ),
            typed_group(SheetGroupKind::Skills, "Skills", skills),
            group("Other exported bonuses", self.bonuses),
        ]
    }
}

#[derive(Clone, Copy)]
enum AttributeDisplay {
    Sheet,
    Context,
}

fn attribute_rows(values: [AttributeValue; 6], display: AttributeDisplay) -> Vec<SheetRowView> {
    ATTRIBUTE_LABELS
        .into_iter()
        .zip(values)
        .filter_map(|(label, value)| {
            let modifier = value.modifier.map(|modifier| format!("{modifier:+}"));
            let mut facts = Vec::new();
            if let Some(score) = value.score {
                facts.push(fact_value("Score", score));
                if let Some(modifier) = &modifier {
                    facts.push(fact_value("Modifier", modifier));
                }
            }
            let summary = match (display, value.score, modifier) {
                (AttributeDisplay::Context, Some(score), Some(modifier)) => {
                    format!("{score} ({modifier})")
                }
                (AttributeDisplay::Context, Some(score), None) => score.to_string(),
                (_, _, Some(modifier)) => modifier,
                (_, Some(_), None) => "—".into(),
                (_, None, None) => return None,
            };
            Some(compact_row(label, Some(summary), facts))
        })
        .collect()
}
