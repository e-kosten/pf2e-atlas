//! Check receipts against both the actual object-valued prompt and the written,
//! resolved reference. A shared source key alone does not pair an option.
use super::*;
use atlas_domain::RecordKey;
use reviewed::evidence::admission::{PairedTraining, SkillAward};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PairedAward {
    pub field: String,
    pub(crate) training_field: String,
    pub occurrence: Option<String>,
    pub target: RecordKey,
    pub producer: usize,
    pub flag: String,
    pub option: usize,
    pub value: String,
}

impl Context<'_> {
    pub(super) fn paired(&self) -> Option<&'static PairedTraining> {
        let paired = CATALOG
            .as_ref()
            .ok()?
            .get(self.record.key())?
            .paired
            .as_ref()?;
        let text = self.description()?;
        (matches!(self.item, ItemSourceView::BackgroundSource(_))
            && text.matches(&paired.clause).count() == 1
            && text.contains(&format!("<p>{}</p>", paired.clause)))
        .then_some(paired)
    }

    /// Some data uses a bare object where its slug was intended. Only the
    /// reviewed complete object and exact written choice admit that repair.
    pub(super) fn paired_options(
        &self,
        flag: &str,
        entries: &[Entry],
        missing_slug: bool,
    ) -> Option<Vec<&'static SkillAward>> {
        let review = self.paired()?;
        if review.flag != flag
            || review.missing_slug != missing_slug
            || entries.len() != review.options.len()
        {
            return None;
        }
        let mut ordered = Vec::new();
        for entry in entries {
            let Value::Object(SourceValue::Object(obj)) = entry.value.as_value()? else {
                return None;
            };
            let SourceValue::String(skill) =
                member(obj, if missing_slug { "slug" } else { "skill" })?
            else {
                return None;
            };
            let SourceValue::String(uuid) = member(obj, "feat")? else {
                return None;
            };
            let option = review
                .options
                .iter()
                .find(|o| o.uuid == *uuid && skill.eq_ignore_ascii_case(&o.skill))?;
            if ordered
                .iter()
                .any(|other: &&SkillAward| other.skill == option.skill)
                || entry.label.as_value()? != &format!("PF2E.Skill.{}", option.skill)
                || !matches!(entry.predicate, SourcePresence::Missing)
            {
                return None;
            }
            ordered.push(option);
        }
        Some(ordered)
    }

    pub(super) fn complete_choices(
        &self,
        result: &mut ProficiencyEvidence,
        links: &[ProficiencyLink],
        support: &ProficiencySupport,
    ) {
        let Some(review) = self.paired() else { return };
        let mut receipts = self
            .rules
            .slots
            .iter()
            .enumerate()
            .filter_map(|(index, rule)| {
                let RuleSource::GrantItem(rule) = rule.as_ref()? else {
                    return None;
                };
                let reference = PromptRef::parse(rule.uuid.as_value()?)?;
                (reference.flag == review.flag && reference.member == Some("feat"))
                    .then_some((index, rule))
            });
        let (Some((index, rule)), None) = (receipts.next(), receipts.next()) else {
            return;
        };
        if !class_choices::unconditional(
            &rule.ignored,
            &rule.predicate,
            &rule.requires_equipped,
            &rule.requires_investment,
        ) || !rule.additional_fields.fields().is_empty()
            || !matches!(rule.alterations, SourcePresence::Missing)
            || !matches!(
                rule.in_memory_only,
                SourcePresence::Missing | SourcePresence::Value(false)
            )
            || !matches!(
                rule.reevaluate_on_update,
                SourcePresence::Missing | SourcePresence::Value(false)
            )
            || !matches!(rule.spinoff, SourcePresence::Missing)
        {
            return;
        }
        let Some((producer, prompt)) = self.prompt(index, &review.flag) else {
            return;
        };
        let Some(Choices::Array(entries)) = prompt.choices.as_value() else {
            return;
        };
        if !class_choices::pending_choice(prompt) {
            return;
        }
        let Some(options) = self.paired_options(&review.flag, entries, review.missing_slug) else {
            return;
        };
        let mut awards = Vec::new();
        for (option, fact) in options.iter().enumerate() {
            let skill = ProficiencySubject::Skill {
                name: fact.skill.clone(),
            };
            let mut training = result
                .grants
                .iter()
                .flat_map(|g| g.branches())
                .filter(|(_, b)| {
                    let row = &b.effect;
                    row.producer == Some(producer)
                        && row.option == Some(option)
                        && row.subject == skill
                        && row.rank == ProficiencyRank::Trained
                        && row.level.is_none()
                        && row.activation.is_none()
                        && row.eligibility.is_none()
                        && row.availability.is_none()
                        && row.lifetime.supports_permanent_training()
                        && row
                            .field
                            .strip_prefix("/system/rules/")
                            .and_then(|v| v.parse::<usize>().ok())
                            .is_some_and(|i| i < index)
                });
            let (Some((_, branch)), None) = (training.next(), training.next()) else {
                return;
            };
            let mut references = links.iter().filter(|link| {
                link.field == crate::progression::access::description()
                    && link.authored == fact.uuid
            });
            let (Some(link), None) = (references.next(), references.next()) else {
                continue;
            };
            if link.occurrence.is_none()
                || link.target.as_ref() != Some(&fact.target)
                || !support
                    .verified
                    .contains_key(&(self.record.key(), &fact.target))
            {
                continue;
            }
            awards.push(PairedAward {
                training_field: branch.effect.field.clone(),
                field: format!("/system/rules/{index}/uuid"),
                occurrence: link.occurrence.clone(),
                target: fact.target.clone(),
                producer,
                flag: review.flag.clone(),
                option,
                value: fact.skill.to_ascii_lowercase(),
            });
        }
        result.paired_awards = awards;
    }
}
