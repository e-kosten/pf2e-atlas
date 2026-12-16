use super::*;
use OutcomeCondition as Condition;
use atlas_domain::GrantOption;
use atlas_foundry_model::generated::StringOrNumber;

impl Context<'_> {
    /// Failure to bind a condition withholds the affected outcome. An absent
    /// condition is different from an unrecognized predicate.
    pub(super) fn condition(
        &self,
        input: &SourcePresence<Vec<Statement>>,
        choice: Option<&str>,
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

    fn group(&self, group: &[Statement], choice: Option<&str>) -> Option<Option<Condition>> {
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

    fn atom(&self, atom: &Statement, choice: Option<&str>, depth: usize) -> Option<Condition> {
        use GrantComparison::*;
        if depth >= 24 {
            return None;
        }
        let nested = |a| self.atom(a, choice, depth + 1);
        let rank = |key: &str, n: u64, comparison| {
            let value = key.strip_prefix("skill:")?.strip_suffix(":rank")?;
            let slug = if value == "{choice|value}" {
                choice?
            } else {
                value
            };
            let ProficiencySubject::Skill { name } = named_skill(slug)? else {
                return None;
            };
            Some(Condition::PriorRank {
                subject: atlas_domain::ProficiencySubject::Skill { name },
                comparison,
                rank: if n == 0 {
                    None
                } else {
                    Some(numeric_rank(Some(n))?)
                },
            })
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
            self.record,
            self.item,
            std::slice::from_ref(atom),
            None,
        );
        match &expression {
            GrantExpression::Unsupported { .. } => None,
            GrantExpression::Option {
                family: GrantOption::Runtime,
                ..
            } => None,
            _ => Some(Condition::Grant(expression)),
        }
    }
}

// The selected option already carries its prompt and eligibility. A redundant
// activation can contain a less expressive copy of the same prompt predicate.
pub(super) fn check_activation(row: &mut ProficiencyOutcome) -> bool {
    fn valid_grant(g: &GrantExpression, before: usize) -> bool {
        match g {
            GrantExpression::Unsupported { .. } => false,
            GrantExpression::Choice {
                producer, parent, ..
            } => *producer < before && parent.as_deref().is_none_or(|p| valid_grant(p, *producer)),
            GrantExpression::All { children } | GrantExpression::Any { children } => {
                !children.is_empty() && children.iter().all(|c| valid_grant(c, before))
            }
            GrantExpression::Not { child } => valid_grant(child, before),
            _ => true,
        }
    }
    fn valid(c: &Condition, before: usize) -> bool {
        match c {
            Condition::Grant(g) => valid_grant(g, before),
            Condition::All(parts) | Condition::Any(parts) => {
                !parts.is_empty() && parts.iter().all(|part| valid(part, before))
            }
            Condition::Not(child) => valid(child, before),
            _ => true,
        }
    }
    let Some(index) = row
        .field
        .strip_prefix("/system/rules/")
        .and_then(|v| v.parse().ok())
    else {
        return true;
    };
    if let Some(guard) = row.activation.take() {
        row.activation = match guard {
            Condition::All(mut parts) if !parts.is_empty() => {
                parts.retain(|part| !part.implied_by(row));
                match parts.len() {
                    0 => None,
                    1 => parts.pop(),
                    _ => Some(Condition::All(parts)),
                }
            }
            other => (!other.implied_by(row)).then_some(other),
        };
    }
    row.activation.as_ref().is_none_or(|c| valid(c, index))
        && [&row.eligibility, &row.availability]
            .into_iter()
            .flatten()
            .all(|c| valid(c, row.producer.unwrap_or(index)))
}
