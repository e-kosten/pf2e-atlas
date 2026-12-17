//! The two daily picks use separate roll options. In particular, the second
//! may never select the same skill as the first. Their level gates also differ.
use super::*;
use atlas_domain::GrantOption;
use atlas_foundry_model::generated::SourceFromSchemaAELikeSchemaPhase::BeforeDerived;

const TOME: &str = concat!(
    "During your daily preparations, you can gain the trained proficiency rank in two skills of your choice until you prepare again. ",
    "You retain the benefit as long as the tome is on your person, even if you aren't holding it. ",
    "At 3rd level, you're an expert in one of the skills and trained in the other, and at 5th level, you're an expert in both skills. ",
    "Since these proficiencies are temporary, you can't use them as a prerequisite for a skill increase or a permanent character option like a feat."
);

impl Context<'_> {
    pub(super) fn tome(
        &self,
        index: usize,
        flag: &str,
        value: &JSONValue,
        field: &str,
        activation: Option<OutcomeCondition>,
    ) -> Option<Vec<ProficiencyOutcome>> {
        if self.record.key().pack().as_str()!="classfeatures" || self.record.key().id().as_str()!="oADE2kM43wpF7MT5"
            || !self.description()?.contains(TOME)
            || self.rules.iter().any(|r|matches!(r,Some(RuleSource::ChoiceSet(c)) if c.flag.as_value().is_some_and(|f|f==flag)))
        {return None}
        let RuleSource::ActiveEffectLike(effect) = self.rules.get(index)?.as_ref()? else {
            return None;
        };
        if effect.phase.as_value() != Some(&BeforeDerived)
            || effect.priority.as_value()?.as_u64() != Some(50)
        {
            return None;
        }
        let second = flag == "secondTomeSkill";
        let first = self.temporary_prompt(index, "first-tome-skill")?;
        let (producer, config) = if second {
            self.temporary_prompt(index, "second-tome-skill")?
        } else {
            first
        };
        let mut eligibility = config.clone();
        if second {
            let [Statement::Negation(exclusion), remaining] =
                config.predicate.as_value()?.as_slice()
            else {
                return None;
            };
            if first.0 >= producer
                || !exclusion.additional_fields.fields().is_empty()
                || !matches!(exclusion.not.as_value()?,Statement::String(s) if s=="first-tome-skill:{choice|value}")
            {
                return None;
            }
            eligibility.predicate = SourcePresence::Value(vec![remaining.clone()]);
        }
        // An unguarded numeric upgrade here would turn an implement benefit
        // into unconditional Master or Legendary training.
        let mut rows = self.configured(&eligibility, producer, field, value)?;
        let adept = reviewed::token(GrantOption::Feature, "adept-benefit-tome");
        let paragon = reviewed::token(GrantOption::Feature, "paragon-benefit-tome");
        let ninth = OutcomeCondition::All(vec![
            adept.clone(),
            OutcomeCondition::Grant(GrantExpression::Level {
                comparison: GrantComparison::AtLeast,
                level: 9,
            }),
        ]);
        for row in &mut rows {
            use ProficiencyRank::*;
            match (row.rank, row.level, &activation) {
                (Trained, None, None) | (Expert, Some(3), None) if !second => {}
                (Trained, None, None) | (Expert, Some(5), None) if second => {}
                (Master, None, Some(guard)) if !second && guard == &adept => {}
                (Master, None, Some(guard)) if second && guard == &ninth => row.level = Some(9),
                (Legendary, None, Some(guard)) if guard == &paragon => {}
                _ => return None,
            }
            let Some(allowed @ OutcomeCondition::Any(_)) = row.eligibility.take() else {
                return None;
            };
            row.eligibility = Some(if second {
                let option = row.option?;
                let prior = OutcomeCondition::Grant(GrantExpression::Choice {
                    producer: first.0,
                    option,
                    value: STANDARD_SKILLS[option].to_ascii_lowercase(),
                    label: Some("First tome skill".into()),
                    label_token: None,
                    parent: None,
                });
                OutcomeCondition::All(vec![OutcomeCondition::Not(Box::new(prior)), allowed])
            } else {
                allowed
            });
            row.activation = activation.clone();
            row.lifetime = super::temporary::daily(TOME, None);
            row.decision = Some(ProficiencyDecision::Pick {
                position: if second { 2 } else { 1 },
                count: 2,
            });
            row.requires_carried = Some("tome".into());
            row.written = Some(TOME.into());
        }
        Some(rows)
    }
}
