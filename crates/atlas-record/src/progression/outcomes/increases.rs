//! Configured picks that depend on another pick or on an existing rank.
use super::*;
use atlas_foundry_model::generated::StringOrNumber;

impl Context<'_> {
    pub(super) fn configured_choice(
        &self,
        config: &ChoiceSetConfig,
        producer: usize,
        field: &str,
        value: &JSONValue,
    ) -> Option<Vec<ProficiencyOutcome>> {
        if !config.additional_fields.fields().is_empty() {
            return None;
        }
        let Some([rank, Statement::Negation(negated)]) =
            config.predicate.as_value().map(Vec::as_slice)
        else {
            return self.configured(config, producer, field, value);
        };
        let Some(Statement::EqualTo(eq)) = negated.not.as_value() else {
            return self.configured(config, producer, field, value);
        };
        if !negated.additional_fields.fields().is_empty()
            || !eq.additional_fields.fields().is_empty()
        {
            return None;
        }
        let (choice, StringOrNumber::String(reference)) = eq.eq.as_value()? else {
            return None;
        };
        if choice != "{choice|value}" {
            return None;
        }
        let (first, prompt) = self.prompt(producer, awards::binding_flag(reference)?)?;
        let Choices::ChoiceSetConfig(prior) = prompt.choices.as_value()? else {
            return None;
        };
        if prior.config.as_value()?.as_str() != "skills"
            || !prior.additional_fields.fields().is_empty()
            || !matches!(prompt.predicate, SourcePresence::Missing)
        {
            return None;
        }
        let mut local = config.clone();
        local.predicate = SourcePresence::Value(vec![rank.clone()]);
        let mut rows = self.configured(&local, producer, field, value)?;
        for row in &mut rows {
            let ProficiencySubject::Skill { name } = &row.subject else {
                return None;
            };
            let earlier = OutcomeCondition::Grant(GrantExpression::Choice {
                producer: first,
                option: row.option?,
                value: name.to_ascii_lowercase(),
                label: None,
                label_token: None,
                parent: None,
            });
            row.eligibility = Some(OutcomeCondition::All(vec![
                row.eligibility.take()?,
                OutcomeCondition::Not(Box::new(earlier)),
            ]));
        }
        Some(rows)
    }

    pub(super) fn increase(
        &self,
        index: usize,
        rule: &ActiveEffectLikeRule,
        path: &str,
    ) -> Option<Vec<ProficiencyOutcome>> {
        use ProficiencyRank::*;
        let flag =
            awards::binding_flag(path.strip_prefix("system.skills.")?.strip_suffix(".rank")?)?;
        let (producer, prompt) = self.prompt(index, flag)?;
        let Choices::ChoiceSetConfig(config) = prompt.choices.as_value()? else {
            return None;
        };
        if config.config.as_value()?.as_str() != "skills"
            || !config.additional_fields.fields().is_empty()
            || !matches!(rule.value.as_value()?,JSONValue::Number(n) if n.as_u64()==Some(1))
        {
            return None;
        }
        let [
            Statement::GreaterThanEqualTo(lower),
            Statement::LessThan(upper),
        ] = config.predicate.as_value()?.as_slice()
        else {
            return None;
        };
        let bound = |entry: &(String, StringOrNumber), n| {
            entry.0 == "skill:{choice|value}:rank"
                && matches!(&entry.1,StringOrNumber::Number(number) if number.as_u64()==Some(n))
        };
        if !lower.additional_fields.fields().is_empty()
            || !upper.additional_fields.fields().is_empty()
            || !bound(lower.gte.as_value()?, 1)
            || !bound(upper.lt.as_value()?, 4)
        {
            return None;
        }
        let mut rows = Vec::new();
        for (option, name) in STANDARD_SKILLS.iter().enumerate() {
            for (prior, rank) in [(Trained, Expert), (Expert, Master), (Master, Legendary)] {
                let subject = named_skill(name)?;
                let mut row = ProficiencyOutcome::fixed(
                    format!("/system/rules/{index}"),
                    subject.clone(),
                    rank,
                );
                row.selection = OutcomeSelection::Open;
                row.producer = Some(producer);
                row.option = Some(option);
                row.change = atlas_domain::ProficiencyChange::IncreaseOne;
                row.availability = self.condition(&prompt.predicate, None)?;
                row.activation = self.condition(&rule.predicate, None)?;
                row.eligibility = Some(OutcomeCondition::PriorRank {
                    subject,
                    comparison: GrantComparison::Exact,
                    rank: atlas_domain::ProficiencyState::Ranked(prior),
                });
                rows.push(row);
            }
        }
        Some(rows)
    }
}
