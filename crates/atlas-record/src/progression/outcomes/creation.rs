//! A single reading of authored starting fields. Neither a checked rank of
//! zero nor the absence of a rank is a benefit. Keep both for class filters.
use super::*;
use crate::source_record::SourceFieldView as Field;
use atlas_domain::{
    ClassProficiency, OutcomeTrigger, ProficiencyAlternative, ProficiencyChange, ProficiencyGrant,
    ProficiencyState,
};
use atlas_foundry_model::generated::{PhysicalSystemSourceApexAttribute as Attribute, SkillSlug};
use serde::{Deserialize, Serialize};
use serde_json::Number;

pub struct CreationInput<'a> {
    pub skills: Field<'a, &'a [SkillSlug]>,
    pub lore: Field<'a, &'a [String]>,
    pub key_attributes: Field<'a, &'a [Attribute]>,
    pub additional_skills: Field<'a, &'a Number>,
    pub class_ranks: Vec<(
        &'static str,
        ProficiencySubject,
        Field<'a, ProficiencyState>,
    )>,
    pub weapon_group: Field<'a, &'a String>,
    pub weapon_group_rank: Field<'a, ProficiencyState>,
}

pub struct CreationProjection<'a> {
    pub skill_training: Field<'a, Vec<String>>,
    pub key_attributes: Field<'a, &'a [Attribute]>,
    ranks: Vec<(ClassProficiency, Field<'a, ProficiencyState>)>,
}

impl<'a> CreationProjection<'a> {
    pub fn category(&self, category: ClassProficiency) -> Field<'a, ProficiencyState> {
        self.ranks
            .iter()
            .find(|(c, _)| *c == category)
            .map_or(Field::NotApplicable, |(_, rank)| *rank)
    }
}

fn rank<'a>(value: Field<'a, &'a Number>) -> Field<'a, ProficiencyState> {
    value.and_then(|n| {
        n.as_u64().and_then(ProficiencyState::from_value).map_or(
            Field::ProjectionInvalid {
                source_path: "/system",
                reason: "Starting proficiency must be an integer from 0 through 4",
            },
            Field::Value,
        )
    })
}

fn starting_skill_write(effect: &ActiveEffectLikeRule) -> Option<PromptRef<'_>> {
    let reference = PromptRef::skill_path(effect.path.as_value()?)?;
    (matches!(reference.member, None | Some("skill"))
        && supported_upgrade(effect)
        && super::super::subjects::supported_fields(effect)
        && matches!(effect.value.as_value(), Some(JSONValue::Number(n)) if n.as_u64()==Some(1))
        && class_choices::unconditional(
            &effect.ignored,
            &effect.predicate,
            &effect.requires_equipped,
            &effect.requires_investment,
        ))
    .then_some(reference)
}

impl Context<'_> {
    /// Outside the progression universe a table or class reader can still
    /// display a finite prompt from an unverified source.
    fn literal_training_groups(&self) -> Vec<StartingGroup> {
        let mut groups = Vec::new();
        for (index, rule) in self.rules.indexed() {
            let RuleSource::ActiveEffectLike(effect) = rule else {
                continue;
            };
            let Some(reference) = starting_skill_write(effect) else {
                continue;
            };
            let Some((producer, prompt)) = self.skill_prompt(index, reference.flag) else {
                continue;
            };
            let Some(Choices::Array(entries)) = prompt.choices.as_value() else {
                continue;
            };
            let options = entries
                .iter()
                .enumerate()
                .map(|(i, entry)| {
                    let name = class_choices::literal_skill_option(
                        entry.value.as_value()?,
                        reference.member.is_some(),
                    )?;
                    let mut row = ProficiencyOutcome::fixed(
                        format!("/system/rules/{index}"),
                        named_skill(&name)?,
                        ProficiencyRank::Trained,
                    );
                    self.bind(&mut row, producer, i, prompt, entry)?;
                    row.decision = self.choice(&row);
                    StartingOption::from_row(&row)
                })
                .collect::<Option<Vec<_>>>();
            if let Some(options) = options.filter(|o| !o.is_empty()) {
                groups.push(StartingGroup {
                    picks: 1,
                    optional: matches!(prompt.allow_no_selection, SourcePresence::Value(true)),
                    options,
                    ..Default::default()
                });
            }
        }
        groups
    }
}

impl RuleInputs<'_> {
    /// The class reader has room for one plain starting skill choice.
    /// An admitted class always uses the same training as Progression.
    pub(in crate::progression) fn class_skill_choice(
        &self,
        grants: Option<&[ProficiencyGrant]>,
    ) -> Option<Vec<String>> {
        let groups = if let Some(grants) = grants {
            StartingGroup::from_training(
                None,
                grants
                    .iter()
                    .filter(|g| g.alternatives.len() == 1)
                    .flat_map(|g| &g.alternatives),
            )
        } else {
            let SourceNodeView::Item(item) = SourceNodeView::from(self.record.source()) else {
                return None;
            };
            Context {
                record: self.record,
                item,
                rules: self,
            }
            .literal_training_groups()
        };
        let mut prompts = groups.into_iter().filter(|g| g.picks > 0);
        let choice = prompts.next()?;
        (prompts.next().is_none()
            && choice.picks == 1
            && !choice.optional
            && !choice.gm
            && !choice.open
            && choice.restrictions.is_empty()
            && choice
                .options
                .iter()
                .all(|v| v.eligibility.is_none() && v.lore.is_empty()))
        .then(|| {
            choice
                .options
                .into_iter()
                .map(|v| v.name.to_ascii_lowercase())
                .collect()
        })
    }
}

impl<'a> CreationInput<'a> {
    pub fn read(record: &'a SourceBackedRecord) -> Self {
        use ClassProficiency::*;
        use ProficiencySubject::{ClassCategory, Perception, SavingThrow, Spellcasting};
        let mut input = Self {
            skills: Field::NotApplicable,
            lore: Field::NotApplicable,
            key_attributes: Field::NotApplicable,
            additional_skills: Field::NotApplicable,
            class_ranks: Vec::new(),
            weapon_group: Field::NotApplicable,
            weapon_group_rank: Field::NotApplicable,
        };
        match SourceNodeView::from(record.source()) {
            SourceNodeView::Item(ItemSourceView::BackgroundSource(b)) => {
                let training = Field::from(&b.system).and_then(|s| Field::from(&s.trained_skills));
                input.skills = training
                    .and_then(|s| Field::from(&s.value))
                    .map(Vec::as_slice);
                input.lore = training
                    .and_then(|s| Field::from(&s.lore))
                    .map(Vec::as_slice);
            }
            SourceNodeView::Item(ItemSourceView::ClassSource(c)) => {
                let system = Field::from(&c.system);
                let training = system.and_then(|s| Field::from(&s.trained_skills));
                input.skills = training
                    .and_then(|s| Field::from(&s.value))
                    .map(Vec::as_slice);
                input.additional_skills = training.and_then(|s| Field::from(&s.additional));
                input.key_attributes = system
                    .and_then(|s| Field::from(&s.key_ability))
                    .and_then(|k| Field::from(&k.value))
                    .map(Vec::as_slice);
                let saves = system.and_then(|s| Field::from(&s.saving_throws));
                let attacks = system.and_then(|s| Field::from(&s.attacks));
                let defenses = system.and_then(|s| Field::from(&s.defenses));
                let group = attacks.and_then(|a| Field::from(&a.other));
                input.weapon_group = group.and_then(|g| Field::from(&g.name));
                input.weapon_group_rank = rank(group.and_then(|g| Field::from(&g.rank)));
                input.class_ranks = vec![
                    (
                        "perception",
                        Perception,
                        rank(system.and_then(|s| Field::from(&s.perception))),
                    ),
                    (
                        "spellcasting",
                        Spellcasting,
                        rank(system.and_then(|s| Field::from(&s.spellcasting))),
                    ),
                    (
                        "savingThrows/fortitude",
                        SavingThrow {
                            save: ActorSave::Fortitude,
                        },
                        rank(saves.and_then(|s| Field::from(&s.fortitude))),
                    ),
                    (
                        "savingThrows/reflex",
                        SavingThrow {
                            save: ActorSave::Reflex,
                        },
                        rank(saves.and_then(|s| Field::from(&s.reflex))),
                    ),
                    (
                        "savingThrows/will",
                        SavingThrow {
                            save: ActorSave::Will,
                        },
                        rank(saves.and_then(|s| Field::from(&s.will))),
                    ),
                    (
                        "attacks/simple",
                        ClassCategory { category: Simple },
                        rank(attacks.and_then(|a| Field::from(&a.simple))),
                    ),
                    (
                        "attacks/martial",
                        ClassCategory { category: Martial },
                        rank(attacks.and_then(|a| Field::from(&a.martial))),
                    ),
                    (
                        "attacks/unarmed",
                        ClassCategory { category: Unarmed },
                        rank(attacks.and_then(|a| Field::from(&a.unarmed))),
                    ),
                    (
                        "attacks/advanced",
                        ClassCategory { category: Advanced },
                        rank(attacks.and_then(|a| Field::from(&a.advanced))),
                    ),
                    (
                        "defenses/unarmored",
                        ClassCategory {
                            category: Unarmored,
                        },
                        rank(defenses.and_then(|a| Field::from(&a.unarmored))),
                    ),
                    (
                        "defenses/light",
                        ClassCategory { category: Light },
                        rank(defenses.and_then(|a| Field::from(&a.light))),
                    ),
                    (
                        "defenses/medium",
                        ClassCategory { category: Medium },
                        rank(defenses.and_then(|a| Field::from(&a.medium))),
                    ),
                    (
                        "defenses/heavy",
                        ClassCategory { category: Heavy },
                        rank(defenses.and_then(|a| Field::from(&a.heavy))),
                    ),
                ];
            }
            _ => {}
        }
        input
    }

    /// Admitted backgrounds keep only literals not represented by a grant.
    /// Outside the reference gate, preserve typed slots and finite selectors
    /// for the table without admitting any progression evidence.
    pub fn authored(
        &self,
        rules: &RuleInputs<'_>,
        grants: Option<&[ProficiencyGrant]>,
    ) -> Option<CreationSupplement> {
        let record = rules.record;
        let SourceNodeView::Item(item @ ItemSourceView::BackgroundSource(_)) =
            SourceNodeView::from(record.source())
        else {
            return None;
        };
        let mut lore = Vec::new();
        let mut position = 0;
        for (slot, name) in self.lore.value().unwrap_or_default().iter().enumerate() {
            if name.trim().is_empty() {
                continue;
            }
            let field = format!("/system/trainedSkills/lore/{slot}");
            let represented = grants.is_some_and(|awards| {
                awards.iter().flat_map(|g| g.branches()).any(|(_, branch)| {
                    let effect = &branch.effect;
                    effect.field == field
                        || matches!(&effect.subject, ProficiencySubject::Lore { name: topic } if topic == name)
                })
            });
            if !represented {
                lore.push((position, name.clone()));
            }
            position += 1;
        }
        if grants.is_some() {
            return (!lore.is_empty()).then_some(CreationSupplement {
                groups: vec![],
                lore,
            });
        }
        let mut groups = Vec::new();
        for skill in self.skills.value().unwrap_or_default() {
            if let Some(skill) = skill_name(skill) {
                groups.push(StartingGroup::fixed(skill));
            }
        }
        groups.extend(
            Context {
                record,
                item,
                rules,
            }
            .literal_training_groups(),
        );
        (!groups.is_empty() || !lore.is_empty()).then_some(CreationSupplement { groups, lore })
    }

    pub fn project<'g>(
        &self,
        supplement: Option<&CreationSupplement>,
        alternatives: impl IntoIterator<Item = &'g ProficiencyAlternative>,
    ) -> CreationProjection<'a> {
        let skill_training = if matches!(self.lore, Field::NotApplicable) {
            Field::NotApplicable
        } else {
            let groups = StartingGroup::from_training(supplement, alternatives);
            let skills: Vec<_> = groups
                .iter()
                .flat_map(|g| &g.options)
                .map(|option| option.name.to_ascii_lowercase())
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .collect();
            if skills.is_empty() {
                self.skills.map(|_| skills)
            } else {
                Field::Value(skills)
            }
        };
        let ranks = self
            .class_ranks
            .iter()
            .filter_map(|(_, subject, state)| {
                let ProficiencySubject::ClassCategory { category } = subject else {
                    return None;
                };
                Some((*category, *state))
            })
            .collect();
        CreationProjection {
            skill_training,
            key_attributes: self.key_attributes,
            ranks,
        }
    }
}

pub(in crate::progression) fn skill_name(skill: &SkillSlug) -> Option<String> {
    let serde_json::Value::String(slug) = serde_json::to_value(skill).ok()? else {
        return None;
    };
    let ProficiencySubject::Skill { name } = named_skill(&slug)? else {
        return None;
    };
    Some(name)
}

/// Authored training outside the reference gate, or display-only Lore literals.
/// Interpreted training is represented by the source grants themselves.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreationSupplement {
    pub groups: Vec<StartingGroup>,
    /// Nonblank authored position and the unbound literal.
    pub lore: Vec<(usize, String)>,
}

#[derive(Default, Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct StartingGroup {
    pub picks: u8,
    pub optional: bool,
    pub open: bool,
    pub gm: bool,
    pub distinct: bool,
    pub restrictions: Vec<String>,
    pub options: Vec<StartingOption>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct StartingOption {
    pub name: String,
    pub label: Option<String>,
    pub lore: Vec<String>,
    pub eligibility: Option<ActivationCondition>,
}

/// Evaluate just the candidate skill's initial rank. Other premises stay
/// visible on the choice. Negation must not turn an unknown into proof.
fn untrained_entry(test: &ActivationCondition, candidate: &ProficiencySubject) -> Option<bool> {
    use ActivationCondition as C;
    match test {
        C::Test(GuardTest::PriorRank {
            subject,
            comparison,
            rank,
        }) if subject == candidate => {
            let untrained = *rank == ProficiencyState::Untrained;
            Some(match comparison {
                GrantComparison::Exact | GrantComparison::AtLeast => untrained,
                GrantComparison::Above => false,
                GrantComparison::Below => !untrained,
                GrantComparison::AtMost => true,
            })
        }
        C::All(parts) | C::Any(parts) => {
            let all = matches!(test, C::All(_));
            let mut known = Some(all);
            for part in parts {
                match untrained_entry(part, candidate) {
                    Some(value) if value != all => return Some(value),
                    None => known = None,
                    _ => {}
                }
            }
            known
        }
        C::Not(child) => untrained_entry(child, candidate).map(|value| !value),
        _ => None,
    }
}

impl StartingOption {
    fn from_row(row: &ProficiencyOutcome) -> Option<Self> {
        let ProficiencySubject::Skill { name } = &row.subject else {
            return None;
        };
        // A higher rank requiring prior training cannot supply starting training.
        if row.level.is_some()
            || row.stage.is_some()
            || !row.lifetime.supports_permanent_training()
            || row.change == ProficiencyChange::IncreaseOne && row.rank != ProficiencyRank::Trained
            || row.activation.as_ref().is_some_and(|c| !c.implied_by(row))
        {
            return None;
        }
        let mut terms = Vec::new();
        for test in [&row.availability, &row.eligibility].into_iter().flatten() {
            if untrained_entry(test, &row.subject) == Some(false) {
                return None;
            }
            if !test.implied_by(row) {
                terms.push(test.clone());
            }
        }
        let eligibility = match terms.len() {
            0 => None,
            1 => terms.pop(),
            _ => Some(ActivationCondition::All(terms)),
        };
        let label = match &row.decision {
            Some(ProficiencyDecision::OptionLabel { token, .. }) => Some(token.clone()),
            _ => None,
        };
        Some(Self {
            name: name.clone(),
            label,
            lore: Vec::new(),
            eligibility,
        })
    }
}

impl StartingGroup {
    fn fixed(name: String) -> Self {
        Self {
            options: vec![StartingOption {
                name,
                label: None,
                lore: Vec::new(),
                eligibility: None,
            }],
            ..Default::default()
        }
    }

    pub fn from_training<'g>(
        supplement: Option<&CreationSupplement>,
        alternatives: impl IntoIterator<Item = &'g ProficiencyAlternative>,
    ) -> Vec<Self> {
        if let Some(supplement) = supplement.filter(|s| !s.groups.is_empty()) {
            return supplement.groups.clone();
        }
        let mut groups = Vec::new();
        for alt in alternatives {
            let mut group = Self {
                picks: alt.picks,
                distinct: alt.distinct,
                ..Default::default()
            };
            for branch in &alt.effects {
                if branch.timing.trigger != OutcomeTrigger::Acquisition {
                    continue;
                }
                for row in branch.outcomes() {
                    let Some(mut option) = StartingOption::from_row(&row) else {
                        continue;
                    };
                    if row.option.is_some() {
                        for sibling in &alt.effects {
                            if sibling.effect.producer == row.producer
                                && sibling.effect.option == row.option
                                && sibling.timing.trigger == OutcomeTrigger::Acquisition
                                && sibling.effect.lifetime.supports_permanent_training()
                                && let ProficiencySubject::Lore { name } = &sibling.effect.subject
                            {
                                option.lore.push(name.clone());
                            }
                        }
                    }
                    group.optional |= row.optional_choice;
                    group.open |= row.selection == OutcomeSelection::Open;
                    group.gm |= row.decision == Some(ProficiencyDecision::GameMaster);
                    for text in row.restrictions {
                        if !group.restrictions.contains(&text) {
                            group.restrictions.push(text)
                        }
                    }
                    if !group.options.contains(&option) {
                        group.options.push(option)
                    }
                }
            }
            if !group.options.is_empty()
                && (!group.distinct
                    || group
                        .options
                        .iter()
                        .map(|o| &o.name)
                        .collect::<std::collections::BTreeSet<_>>()
                        .len()
                        >= usize::from(group.picks))
            {
                groups.push(group)
            }
        }
        groups
    }
}

#[cfg(test)]
mod tests;
