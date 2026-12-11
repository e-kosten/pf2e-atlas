use super::*;

pub(super) const ATTRIBUTE_LABELS: [&str; 6] = [
    "Strength",
    "Dexterity",
    "Constitution",
    "Intelligence",
    "Wisdom",
    "Charisma",
];

pub(super) fn ability_modifier_fact(ability: usize, modifier: i64) -> SheetFactView {
    fact_value(
        format!("{} modifier", ATTRIBUTE_LABELS[ability]),
        format!("{modifier:+}"),
    )
}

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
    pub(super) fn sheet(
        self,
        mut details: Vec<SheetRowView>,
        bonuses_label: &str,
    ) -> [SheetSectionView; 2] {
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
                    typed_group(SheetGroupKind::Defenses, "Defenses", self.defenses),
                    typed_group(
                        SheetGroupKind::PerceptionAndSaves,
                        "Perception & saves",
                        self.saves,
                    ),
                    typed_group(SheetGroupKind::Skills, "Skills", skills),
                    typed_group(SheetGroupKind::Lore, "Lore", lores),
                    group(bonuses_label, self.bonuses),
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

pub(super) fn prepare(
    mechanics: &pregen::ActorMechanics,
    imported: stats::ImportChecks,
    lore: Vec<owned::Lore>,
    authored: bool,
    rules: &skill_rules::Rules,
) -> Checks {
    let mut visible_bonuses = std::collections::HashSet::new();
    let mut prepare_row = |mut row: SheetRowView,
                           rank: Option<i64>,
                           raw_rank: Option<i64>,
                           ability: usize,
                           recorded: Option<i64>,
                           skill: Option<(&str, bool)>| {
        let equipped_rank = raw_rank.or(rank.and_then(|rank| rank.checked_mul(2)));
        let modifier = mechanics.abilities[ability];
        let bonuses = imported.bonuses.get(&row.label);
        let derived = skill.and_then(|(slug, lore)| {
            let rank = equipped_rank.filter(|rank| matches!(rank, 0 | 2 | 4 | 6 | 8))?;
            let baseline = if rank == 0 {
                Some(0)
            } else {
                preparation::proficiency_bonus(mechanics.level?, rank, true)
            };
            let exported_item_bonus = bonuses.and_then(|facts| {
                facts
                    .iter()
                    .find(|fact| fact.label == "Item Bonus")?
                    .value
                    .parse()
                    .ok()
            });
            Some(rules.evaluate(
                skill_rules::Skill {
                    slug,
                    attribute: ability,
                    rank,
                    lore,
                },
                baseline,
                mechanics.abilities[0],
                exported_item_bonus,
            ))
        });
        let (proficiency, base) = if skill.is_some() {
            let proficiency = derived.as_ref().and_then(|derived| derived.proficiency);
            (
                proficiency,
                proficiency
                    .zip(modifier)
                    .and_then(|(p, m)| p.checked_add(m)),
            )
        } else {
            preparation::check_components(mechanics.level, equipped_rank, modifier, authored)
        };
        if let Some(rank) = equipped_rank {
            row.facts
                .push(role_fact(SheetFactRole::Rank, "Rank", super::rank(rank)));
        } else if !authored && modifier.is_some() {
            row.facts
                .push(role_fact(SheetFactRole::Rank, "Rank", "Unavailable"));
        }
        if let Some(recorded) = recorded
            && Some(recorded) != rank
        {
            row.facts.push(role_fact(
                SheetFactRole::RecordedRank,
                "Recorded rank",
                super::rank(recorded * 2),
            ));
        }
        if let Some(base) = base {
            row.facts.push(role_fact(
                SheetFactRole::BaseModifier,
                "Base modifier",
                format!("{base:+}"),
            ));
        }
        let proficiency_fact = proficiency.map(|proficiency| {
            let mut fact = fact_value("Proficiency", format!("{proficiency:+}"));
            if let Some(source) = derived
                .as_ref()
                .and_then(|result| result.proficiency_source)
            {
                fact.display_value = Some(format!("{proficiency:+} ({source})"));
            }
            fact
        });
        let attribute_fact = modifier
            .filter(|_| skill.is_some() || equipped_rank.is_some() || !authored)
            .map(|modifier| ability_modifier_fact(ability, modifier));

        if let Some((_, lore)) = skill {
            let has_input = lore
                || !row.facts.is_empty()
                || attribute_fact.is_some()
                || bonuses.is_some_and(|facts| !facts.is_empty());
            row.facts.extend(attribute_fact);
            row.facts.extend(proficiency_fact);
            if let Some(derived) = &derived {
                row.facts.extend(derived.contributions());
            }
            if let Some(total) = base
                .zip(derived.as_ref())
                .and_then(|(base, result)| result.total(base))
            {
                let (label, suffix) = if total.subtotal {
                    ("Verified subtotal", " subtotal")
                } else {
                    ("Total modifier", "")
                };
                let value = format!("{:+}", total.value);
                row.summary_value = Some(format!("{value}{suffix}"));
                row.facts
                    .push(role_fact(SheetFactRole::Primary, label, value));
            } else if has_input {
                let reason = match equipped_rank {
                    None if recorded.is_some() => {
                        "The effective skill rank could not be verified.".into()
                    }
                    None => "Skill rank is unavailable.".into(),
                    Some(rank) if !matches!(rank, 0 | 2 | 4 | 6 | 8) => {
                        "The recorded skill rank is unrecognized.".into()
                    }
                    Some(_) if proficiency.is_none() && mechanics.level.is_none() => {
                        "Character level is unavailable.".into()
                    }
                    Some(_) if modifier.is_none() => {
                        format!("{} modifier is unavailable.", ATTRIBUTE_LABELS[ability],)
                    }
                    Some(_) => "The available values could not be combined.".into(),
                };
                row.facts.push(role_fact(
                    SheetFactRole::State,
                    "Modifier unavailable",
                    reason,
                ));
            }
            if let Some(derived) = &derived {
                row.facts.extend(derived.uncertainties());
            }
        } else {
            row.facts.extend(proficiency_fact);
            row.facts.extend(attribute_fact);
            if let Some(bonuses) = bonuses {
                visible_bonuses.insert(row.label.clone());
                row.facts.extend(bonuses.iter().cloned());
            }
            row.summary_value = if authored {
                base.map(|base| format!("{base:+}"))
            } else {
                Some(
                    base.or(modifier)
                        .map_or_else(|| "—".into(), |value| format!("{value:+}")),
                )
            };
        }
        row
    };

    let attributes = std::array::from_fn(|index| AttributeValue {
        modifier: mechanics.abilities[index],
        score: imported.scores[index],
    });
    let saves = SAVES
        .into_iter()
        .enumerate()
        .filter_map(|(index, (_, label, ability))| {
            let row = prepare_row(
                row(label, Vec::new()),
                imported.save_ranks[index].or(mechanics.save_ranks[index]),
                imported.nonstandard_saves[index],
                ability,
                None,
                None,
            );
            (!row.facts.is_empty()).then_some(row)
        })
        .collect();
    let skills = std::array::from_fn(|index| {
        let (slug, label, ability) = SKILLS[index];
        let row = prepare_row(
            row(label, Vec::new()),
            mechanics.skill_ranks[index],
            imported.nonstandard_skills[index],
            ability,
            mechanics.recorded_skill_ranks[index],
            Some((slug, false)),
        );
        (!row.facts.is_empty()).then_some(row)
    });
    let lores = lore
        .into_iter()
        .map(
            |owned::Lore {
                 display,
                 rank,
                 slug,
             }| {
                let nonstandard = display
                    .occurrence_id
                    .as_ref()
                    .and_then(|id| imported.nonstandard_lore.get(id))
                    .copied();
                prepare_row(display, rank, nonstandard, 3, None, Some((&slug, true)))
            },
        )
        .collect();
    let bonuses = imported
        .bonuses
        .into_iter()
        .filter(|(label, _)| !visible_bonuses.contains(label))
        .map(|(label, facts)| row(label, facts))
        .collect();
    Checks {
        attributes,
        defenses: Vec::new(),
        saves,
        skills,
        lores,
        bonuses,
    }
}
