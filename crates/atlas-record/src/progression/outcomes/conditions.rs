use super::*;
use ActivationCondition as Condition;
use atlas_domain::GrantOption;
use atlas_domain::GuardTest;
use atlas_foundry_model::generated::StringOrNumber;

impl Context<'_> {
    /// Failure to bind a condition withholds the affected outcome. An absent
    /// condition is different from an unrecognized predicate.
    pub(super) fn condition(
        &self,
        input: &SourcePresence<Vec<Statement>>,
        choice: Option<&ProficiencySubject>,
    ) -> Option<Option<Condition>> {
        match input {
            SourcePresence::Missing => Some(None),
            SourcePresence::Value(group) => self.group(group, choice),
            _ => None,
        }
    }

    pub(super) fn eligibility(&self, entry: &Entry) -> Option<Option<Condition>> {
        match &entry.predicate {
            SourcePresence::Missing => Some(None),
            SourcePresence::Value(PredicateInput::PredicateStatement(atom)) => {
                Some(Some(self.atom(atom, None, 0)?))
            }
            SourcePresence::Value(PredicateInput::Array(group)) => self.group(group, None),
            _ => None,
        }
    }

    fn group(
        &self,
        group: &[Statement],
        choice: Option<&ProficiencySubject>,
    ) -> Option<Option<Condition>> {
        match group {
            [] => Some(None),
            [atom] => self.atom(atom, choice, 0).map(Some),
            atoms => Some(Some(Condition::All(
                atoms
                    .iter()
                    .map(|a| self.atom(a, choice, 0))
                    .collect::<Option<_>>()?,
            ))),
        }
    }

    fn atom(
        &self,
        atom: &Statement,
        choice: Option<&ProficiencySubject>,
        depth: usize,
    ) -> Option<Condition> {
        use GrantComparison::*;
        if depth >= 24 {
            return None;
        }
        let nested = |a| self.atom(a, choice, depth + 1);
        let rank = |key: &str, n: u64, comparison| {
            let value = key.strip_prefix("skill:")?.strip_suffix(":rank")?;
            let subject = if value == "{choice|value}" {
                choice?.clone()
            } else {
                named_skill(value)?
            };
            Some(Condition::Test(GuardTest::PriorRank {
                subject,
                comparison,
                rank: atlas_domain::ProficiencyState::from_value(n)?,
            }))
        };
        let numeric = |input: Option<&(String, StringOrNumber)>, comparison| {
            let (key, StringOrNumber::Number(n)) = input? else {
                return None;
            };
            rank(key, n.as_u64()?, comparison)
        };
        match atom {
            Statement::String(s) if s == "parent:granter:slug:crossblooded-evolution" => {
                return Some(super::reviewed::token(GrantOption::Runtime, s));
            }
            Statement::String(s) if s.starts_with("skill:") => {
                let (key, n) = s.rsplit_once(':')?;
                if n.len() != 1 {
                    return None;
                }
                return rank(key, n.parse().ok()?, Exact);
            }
            Statement::GreaterThanEqualTo(v)
                if v.additional_fields.fields().is_empty()
                    && v.gte.as_value()?.0.starts_with("skill:") =>
            {
                return numeric(v.gte.as_value(), AtLeast);
            }
            Statement::LessThanEqualTo(v)
                if v.additional_fields.fields().is_empty()
                    && v.lte.as_value()?.0.starts_with("skill:") =>
            {
                return numeric(v.lte.as_value(), AtMost);
            }
            Statement::Disjunction(v) if v.additional_fields.fields().is_empty() => {
                return Some(Condition::Any(
                    v.or.as_value()?.iter().map(nested).collect::<Option<_>>()?,
                ));
            }
            Statement::Conjunction(v) if v.additional_fields.fields().is_empty() => {
                return Some(Condition::All(
                    v.and
                        .as_value()?
                        .iter()
                        .map(nested)
                        .collect::<Option<_>>()?,
                ));
            }
            Statement::Negation(v) if v.additional_fields.fields().is_empty() => {
                return Some(Condition::Not(Box::new(nested(v.not.as_value()?)?)));
            }
            _ => {}
        }
        let expression = super::super::grant_predicate::interpret(
            self.rules,
            self.item,
            std::slice::from_ref(atom),
            None,
        );
        match &expression {
            ActivationCondition::Test(GuardTest::Unsupported { .. }) => None,
            ActivationCondition::Test(GuardTest::Option {
                family: GrantOption::Runtime,
                ..
            }) => None,
            _ => Some(expression),
        }
    }
}

// The selected option already carries its prompt and eligibility. A redundant
// activation can contain a less expressive copy of the same prompt predicate.
pub(super) fn check_activation(row: &mut PendingRank) -> bool {
    fn valid(g: &ActivationCondition, before: usize) -> bool {
        match g {
            ActivationCondition::Test(GuardTest::Unsupported { .. }) => false,
            ActivationCondition::Test(GuardTest::Choice {
                producer, parent, ..
            }) => *producer < before && parent.as_deref().is_none_or(|p| valid(p, *producer)),
            ActivationCondition::All(children) | ActivationCondition::Any(children) => {
                !children.is_empty() && children.iter().all(|c| valid(c, before))
            }
            ActivationCondition::Not(child) => valid(child, before),
            _ => true,
        }
    }
    let Some(index) = row
        .effect
        .field
        .strip_prefix("/system/rules/")
        .and_then(|v| v.parse().ok())
    else {
        return true;
    };
    if let Some(guard) = row.activation.take() {
        row.activation = match guard {
            Condition::All(mut parts) if !parts.is_empty() => {
                parts.retain(|part| !part.implied_by(&row.effect));
                match parts.len() {
                    0 => None,
                    1 => parts.pop(),
                    _ => Some(Condition::All(parts)),
                }
            }
            other => (!other.implied_by(&row.effect)).then_some(other),
        };
    }
    row.activation.as_ref().is_none_or(|c| valid(c, index))
        && [&row.effect.eligibility, &row.availability]
            .into_iter()
            .flatten()
            .all(|c| valid(c, row.effect.producer.unwrap_or(index)))
}

impl RuleInputs<'_> {
    /// Literal selections and skill awards share exactly the same check
    /// for eligibility on a ChoiceSet entry.
    pub(in crate::progression) fn checked_literal(
        &self,
        entry: &Entry,
    ) -> Option<atlas_domain::Literal> {
        let Value::String(value) = entry.value.as_value()? else {
            return None;
        };
        if !entry.additional_fields.fields().is_empty() {
            return None;
        }
        let SourceNodeView::Item(item) = SourceNodeView::from(self.record.source()) else {
            return None;
        };
        let context = Context {
            record: self.record,
            item,
            rules: self,
        };
        let eligibility = context.eligibility(entry)?;
        if let Some(guard) = &eligibility {
            // A second prompt or a runtime option requires independent
            // binding evidence. Here only rank restrictions stand alone.
            let mut ranks_only = true;
            guard.visit(&mut String::new(), 0, false, &mut |node, _, _, _| {
                if let Condition::Test(test) = node {
                    ranks_only &= matches!(test, GuardTest::PriorRank { .. });
                }
            });
            if !ranks_only
                || !crate::progression::qualification::Activation::prepare(Some(guard)).supported()
            {
                return None;
            }
        }
        Some(atlas_domain::Literal {
            value: value.clone(),
            eligibility,
        })
    }
}
