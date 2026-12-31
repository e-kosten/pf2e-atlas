//! Sickened inherits the printed hazard object immunity. Checked source can
//! supply an exception. This policy does not project damage immunities.
use super::applicability::ConditionImmunityState;
use atlas_foundry_model::{
    SourceContext, SourcePresence,
    generated::{
        ActorAttributesSourceImmunitiesEntryImmunitySourceExceptionsEntryIWRException as Exception,
        ActorAttributesSourceImmunitiesEntryImmunitySourceType as ImmunityType, IWRChangeMode,
        ImmunityRule, RuleSource, SourceFromSchemaAdjustModifierSchemaSelectors as Selectors,
    },
};
use atlas_record::source_record::{
    ActorIwrEntry, ActorIwrKind, ActorQueryView, ItemSourceView, SourceBackedRecord,
    SourceFieldView,
};
use serde::{Deserialize, de::value::StrDeserializer};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Coverage {
    Absent,
    Immune,
    Exception,
    Uncertain,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Change {
    Add {
        coverage: Coverage,
        has_exceptions: bool,
        conditional: bool,
    },
    Remove,
    PossibleRemove,
    Uncertain,
}

struct RuleChange {
    priority: i64,
    item: usize,
    change: Change,
}

#[derive(Default)]
struct Contribution {
    authored: Option<Coverage>,
    may_have_multiple_entries: bool,
    changes: Vec<RuleChange>,
    incomplete: bool,
}

impl Contribution {
    fn record_authored(&mut self, coverage: Coverage) {
        self.may_have_multiple_entries |= self.authored.is_some();
        self.authored = Some(combine(self.authored.unwrap_or(Coverage::Absent), coverage));
    }

    fn resolve(mut self, default: Coverage) -> Coverage {
        if self.incomplete {
            return Coverage::Uncertain;
        }
        self.changes.sort_by_key(|rule| rule.priority);
        let mut coverage = self.authored.unwrap_or(default);
        let mut may_have_multiple_entries = self.may_have_multiple_entries;
        for group in self.changes.chunk_by(|a, b| a.priority == b.priority) {
            let first = &group[0];
            let crosses_items = group.iter().any(|rule| rule.item != first.item);
            let mixed_changes = group.iter().any(|rule| rule.change != first.change);
            let order_matters = mixed_changes
                && (coverage != Coverage::Immune
                    || group
                        .iter()
                        .any(|rule| !matches!(rule.change, Change::Add { .. })));
            if crosses_items && order_matters {
                coverage = Coverage::Uncertain;
                may_have_multiple_entries = true;
                continue;
            }
            for rule in group {
                coverage = match rule.change {
                    Change::Add {
                        coverage: next,
                        has_exceptions,
                        conditional,
                    } => {
                        let after = if coverage == Coverage::Absent {
                            next
                        } else if has_exceptions {
                            // A distinct exception list can add a second entry.
                            may_have_multiple_entries = true;
                            combine(coverage, next)
                        } else {
                            // An add without exceptions is deduplicated against any matching type.
                            coverage
                        };
                        if conditional && coverage != after {
                            Coverage::Uncertain
                        } else {
                            after
                        }
                    }
                    Change::Remove if !may_have_multiple_entries => Coverage::Absent,
                    Change::Remove => Coverage::Uncertain,
                    Change::PossibleRemove if coverage == Coverage::Absent => Coverage::Absent,
                    Change::PossibleRemove => Coverage::Uncertain,
                    Change::Uncertain => {
                        may_have_multiple_entries = true;
                        Coverage::Uncertain
                    }
                };
            }
        }
        coverage
    }
}

fn combine(prior: Coverage, next: Coverage) -> Coverage {
    match (prior, next) {
        (Coverage::Immune, _) | (_, Coverage::Immune) => Coverage::Immune,
        (Coverage::Absent, other) => other,
        _ if prior == next => prior,
        _ => Coverage::Uncertain,
    }
}

pub(super) fn immunity(
    record: &SourceBackedRecord,
    actor: ActorQueryView<'_>,
) -> ConditionImmunityState {
    let mut object = Contribution::default();
    let mut direct = Contribution::default();
    match actor.iwr(ActorIwrKind::Immunity) {
        SourceFieldView::Value(entries) => {
            for entry in entries.iter() {
                let ActorIwrEntry::SchemaImmunity(source) = entry else {
                    return ConditionImmunityState::Unknown;
                };
                match source.r#type.as_value() {
                    Some(ImmunityType::ObjectImmunities) => {
                        object.record_authored(exception_coverage(&source.exceptions, |value| {
                            match value {
                                ImmunityType::Sickened => Some(true),
                                ImmunityType::Custom => None,
                                _ => Some(false),
                            }
                        }));
                    }
                    Some(ImmunityType::Sickened) => {
                        direct.record_authored(exception_coverage(&source.exceptions, |_| None));
                    }
                    Some(_) => {}
                    None => return ConditionImmunityState::Unknown,
                }
            }
        }
        SourceFieldView::Missing => {}
        _ => return ConditionImmunityState::Unknown,
    }

    let available = record.visit_immediate_actor_items(|index, _, item| {
        let rules = match item.rules() {
            SourceFieldView::Value(rules) => rules,
            SourceFieldView::Missing | SourceFieldView::NotApplicable => return,
            _ => {
                object.incomplete = true;
                direct.incomplete = true;
                return;
            }
        };
        for (ordinal, retained) in rules.iter().enumerate() {
            if retained.key.as_value().map(String::as_str) != Some("Immunity") {
                continue;
            }
            let context = SourceContext::new(
                record.key().to_string(),
                "checked snapshot",
                format!("$.items[{index}].system.rules[{ordinal}]"),
            );
            let Ok(RuleSource::Immunity(rule)) = retained.interpret(context) else {
                object.incomplete = true;
                direct.incomplete = true;
                continue;
            };
            if rule.ignored == SourcePresence::Value(true)
                || rule.spinoff.as_value().is_some_and(|key| !key.is_empty())
            {
                continue;
            }
            let types = match rule.r#type.as_value() {
                Some(Selectors::String(value)) => std::slice::from_ref(value),
                Some(Selectors::Array(values)) => values,
                None => {
                    object.incomplete = true;
                    direct.incomplete = true;
                    continue;
                }
            };
            let checked_types = types.iter().all(|value| {
                ImmunityType::deserialize(StrDeserializer::<serde::de::value::Error>::new(value))
                    .is_ok_and(|kind| kind != ImmunityType::Custom || types.len() == 1)
            });
            for (kind, contribution) in [
                ("object-immunities", &mut object),
                ("sickened", &mut direct),
            ] {
                let matches = types.iter().filter(|value| value.as_str() == kind).count();
                if matches > 0 {
                    if checked_types && matches == 1 {
                        add_change(
                            contribution,
                            index,
                            item,
                            &rule,
                            kind == "object-immunities",
                        );
                    } else {
                        contribution.incomplete = true;
                    }
                } else if types.iter().any(|value| value.contains('{')) {
                    contribution.incomplete = true;
                }
            }
        }
    });
    if !matches!(
        available,
        SourceFieldView::Value(()) | SourceFieldView::Missing
    ) {
        return ConditionImmunityState::Unknown;
    }

    match (
        object.resolve(Coverage::Immune),
        direct.resolve(Coverage::Absent),
    ) {
        (Coverage::Immune, _) | (_, Coverage::Immune) => ConditionImmunityState::Immune,
        (Coverage::Exception, Coverage::Absent) => ConditionImmunityState::Available,
        // A broad source removal can address an unrelated effect. It does not
        // identify a printed Sickened exception on its own.
        _ => ConditionImmunityState::Conditional,
    }
}

fn add_change(
    contribution: &mut Contribution,
    index: usize,
    item: ItemSourceView<'_>,
    rule: &ImmunityRule,
    object: bool,
) {
    let priority = match &rule.priority {
        SourcePresence::Missing => Some(100),
        SourcePresence::Value(priority) => priority.as_i64(),
        _ => None,
    };
    let Some(priority) = priority else {
        contribution.incomplete = true;
        return;
    };
    let unconditional = matches!(
        item,
        ItemSourceView::AbilitySource(_) | ItemSourceView::MeleeSource(_)
    ) && matches!(
        rule.spinoff,
        SourcePresence::Missing | SourcePresence::Value(_)
    ) && matches!(
        rule.ignored,
        SourcePresence::Missing | SourcePresence::Value(false)
    ) && matches!(
        rule.requires_equipped,
        SourcePresence::Missing | SourcePresence::Null | SourcePresence::Value(false)
    ) && matches!(
        rule.requires_investment,
        SourcePresence::Missing | SourcePresence::Null | SourcePresence::Value(false)
    ) && matches!(
        rule.r#override,
        SourcePresence::Missing | SourcePresence::Value(false)
    ) && matches!(rule.definition, SourcePresence::Missing)
        && (matches!(rule.predicate, SourcePresence::Missing)
            || rule.predicate.as_value().is_some_and(Vec::is_empty))
        && rule.additional_fields.fields().is_empty();
    let has_exceptions = !matches!(rule.exceptions, SourcePresence::Missing)
        && !rule.exceptions.as_value().is_some_and(Vec::is_empty);
    let change = match rule.mode {
        SourcePresence::Missing | SourcePresence::Value(IWRChangeMode::Add) => Change::Add {
            coverage: exception_coverage(&rule.exceptions, |exception| match exception {
                Exception::Alternative84(_) if object => Some(true),
                Exception::Alternative107(_) => None,
                _ if object => Some(false),
                _ => None,
            }),
            has_exceptions,
            conditional: !unconditional,
        },
        SourcePresence::Value(IWRChangeMode::Remove) if unconditional && !has_exceptions => {
            Change::Remove
        }
        SourcePresence::Value(IWRChangeMode::Remove) => Change::PossibleRemove,
        _ => Change::Uncertain,
    };
    contribution.changes.push(RuleChange {
        priority,
        item: index,
        change,
    });
}

fn exception_coverage<T>(
    exceptions: &SourcePresence<Vec<T>>,
    is_sickened: impl Fn(&T) -> Option<bool>,
) -> Coverage {
    match exceptions {
        SourcePresence::Missing => Coverage::Immune,
        SourcePresence::Value(values)
            if values.iter().any(|value| is_sickened(value) == Some(true)) =>
        {
            Coverage::Exception
        }
        SourcePresence::Value(values)
            if values.iter().all(|value| is_sickened(value) == Some(false)) =>
        {
            Coverage::Immune
        }
        _ => Coverage::Uncertain,
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::conditions::{ConditionRule, modeled_condition_by_rule};
    use super::*;
    use atlas_app_model::EncounterConditionEligibilityView as Eligibility;
    use serde_json::{Value, json};

    fn hazard(immunities: Value, rules: Value) -> SourceBackedRecord {
        hazard_with_item(immunities, "action", rules)
    }

    fn hazard_with_item(immunities: Value, item_type: &str, rules: Value) -> SourceBackedRecord {
        atlas_search::test_support::record(
            "hazards",
            "Actor",
            json!({
                "_id": "aaaaaaaaaaaaaaaa",
                "name": "Hazard",
                "type": "hazard",
                "system": {"attributes": {"immunities": immunities}},
                "items": [{
                "_id": "bbbbbbbbbbbbbbbb", "type": item_type, "name": "Source rules",
                    "system": {"actionType": {"value": "passive"}, "rules": rules}
                }]
            }),
        )
        .record
    }

    fn state(immunities: Value, rules: Value) -> ConditionImmunityState {
        let record = hazard(immunities, rules);
        record_state(&record)
    }

    fn record_state(record: &SourceBackedRecord) -> ConditionImmunityState {
        let facts = super::super::source_applicability(record, false);
        super::super::applicability::condition_immunity(&facts.immunities, "sickened")
    }

    #[test]
    fn does_not_infer_an_exception_from_inactive_or_invalid_rules() {
        let exact_exception = json!({
            "key":"Immunity", "type":"object-immunities", "exceptions":["sickened"]
        });
        let invalid_removal = json!({
            "key":"Immunity", "type":"object-immunities", "mode":"remove", "exceptions":["spirit"]
        });
        let mut spinoff = exact_exception.clone();
        spinoff["spinoff"] = "other-automation".into();
        assert_eq!(
            state(json!([]), json!([invalid_removal, exact_exception])),
            ConditionImmunityState::Conditional
        );
        assert_eq!(
            state(
                json!([]),
                json!([
                    {"key":"Immunity", "mode":"remove", "type":["object-immunities","invalid-type"]},
                    exact_exception
                ])
            ),
            ConditionImmunityState::Conditional
        );
        assert_eq!(
            state(
                json!([]),
                json!([
                    {"key":"Immunity", "mode":"remove", "type":"object-immunities"}, spinoff
                ])
            ),
            ConditionImmunityState::Conditional
        );
    }

    #[test]
    fn checked_melee_item_can_restore_the_umbrella_with_an_unrelated_exception() {
        // This is the remove/regrant pattern on Void Garden's Void Ray.
        let record = hazard_with_item(
            json!([]),
            "melee",
            json!([
                {"key":"Immunity", "mode":"remove", "type":"object-immunities"},
                {"key":"Immunity", "priority":110, "type":"object-immunities", "exceptions":["vitality"]}
            ]),
        );
        assert_eq!(record_state(&record), ConditionImmunityState::Immune);
    }

    #[test]
    fn applies_the_printed_default_and_resolves_checked_exceptions_and_regrants() {
        use ConditionImmunityState::*;
        let remove_object =
            json!({"key": "Immunity", "type": "object-immunities", "mode": "remove"});
        let conditional_remove = json!({
            "key": "Immunity", "type": "object-immunities", "mode": "remove",
            "predicate": ["unknown-context"]
        });
        let direct = json!({"key": "Immunity", "type": ["poison", "sickened"]});
        for (context, authored, rules, expected) in [
            (
                "default",
                json!([{"type":"precision","exceptions":[]}]),
                json!([]),
                Immune,
            ),
            (
                "exact exception",
                json!([{"type":"object-immunities","exceptions":["sickened"]}]),
                json!([]),
                Available,
            ),
            (
                "an added carve-out does not remove the default umbrella",
                json!([]),
                json!([{"key":"Immunity","type":"object-immunities","exceptions":["sickened"]}]),
                Immune,
            ),
            (
                "identical authored entries still prove immunity",
                json!([
                    {"type":"object-immunities","exceptions":[]},
                    {"type":"object-immunities","exceptions":[]}
                ]),
                json!([]),
                Immune,
            ),
            (
                "a repeated selector can leave immunity after removal",
                json!([]),
                json!([
                    remove_object,
                    {"key":"Immunity","type":["object-immunities","object-immunities"]},
                    remove_object,
                    {"key":"Immunity","type":"object-immunities","exceptions":["sickened"]}
                ]),
                Conditional,
            ),
            (
                "a conditional add cannot remove the default immunity",
                json!([]),
                json!([{"key":"Immunity","type":"object-immunities","exceptions":["sickened"],"predicate":["unknown-context"]}]),
                Immune,
            ),
            (
                "blanket removal",
                json!([]),
                json!([remove_object]),
                Conditional,
            ),
            (
                "direct immunity despite blanket removal",
                json!([]),
                json!([direct, remove_object]),
                Immune,
            ),
            (
                "restored umbrella with a spirit exception",
                json!([]),
                json!([
                    {"key":"Immunity","priority":101,"type":"object-immunities","exceptions":["spirit"]},
                    remove_object
                ]),
                Immune,
            ),
            (
                "restored umbrella with an exact exception",
                json!([]),
                json!([
                    remove_object,
                    {"key":"Immunity","type":["object-immunities"],"exceptions":["sickened"]}
                ]),
                Available,
            ),
            (
                "possible removal of the only contribution",
                json!([]),
                json!([conditional_remove]),
                Conditional,
            ),
            (
                "independent immunity remains after possible removal",
                json!([]),
                json!([direct, conditional_remove]),
                Immune,
            ),
            ("invalid checked facts", Value::Null, json!([]), Unknown),
        ] {
            assert_eq!(state(authored, rules), expected, "{context}");
        }
    }

    #[test]
    fn hazard_grant_checks_immunity_but_saved_sickened_still_resolves() {
        let record = hazard(
            json!([]),
            json!([{
                "key": "GrantItem",
                "inMemoryOnly": true,
                "uuid": "fixture:sickened"
            }]),
        );
        let facts = super::super::source_applicability(&record, true);
        let sources = super::super::source_conditions::source_conditions(&record, |_| {
            Ok(Some(ConditionRule::Sickened))
        })
        .unwrap();
        let mut participant = super::super::numerical_tests::participant();
        participant.participant_kind = atlas_local_state::ParticipantKind::Hazard;
        let sickened = modeled_condition_by_rule(ConditionRule::Sickened).unwrap();
        assert!(matches!(
            super::super::condition_applicability(sickened, &participant, &facts, &sources),
            Some(Eligibility::Immune { .. })
        ));
        assert!(
            !super::super::causes::condition_causes(&participant, None, &sources)
                .known_presence(ConditionRule::Sickened)
                .unwrap()
        );
        participant
            .conditions
            .push(super::super::numerical_tests::condition(
                1,
                ConditionRule::Sickened,
                Some(2),
            ));
        let resolved = super::super::causes::condition_causes(&participant, None, &sources);
        assert_eq!(resolved.known_value(ConditionRule::Sickened).unwrap(), 2);
    }

    #[test]
    fn distinguishes_an_available_grant_from_an_unresolved_exception() {
        let rule = json!({"key":"GrantItem", "inMemoryOnly":true, "uuid":"fixture:sickened"});
        let remove = json!({"key":"Immunity","type":"object-immunities","mode":"remove"});
        let mut actor = super::super::numerical_tests::participant();
        actor.participant_kind = atlas_local_state::ParticipantKind::Hazard;
        let uncertain = hazard(json!([]), json!([rule, remove]));
        let available = hazard(
            json!([{"type":"object-immunities","exceptions":["sickened"]}]),
            json!([rule]),
        );
        let resolve = |record| {
            super::super::source_conditions::source_conditions(record, |_| {
                Ok(Some(ConditionRule::Sickened))
            })
            .unwrap()
        };
        assert!(
            super::super::causes::condition_causes(&actor, None, &resolve(&uncertain))
                .known_presence(ConditionRule::Sickened)
                .unwrap_err()
                .app_error()
                .message
                .contains("Sickened")
        );
        assert!(
            super::super::causes::condition_causes(&actor, None, &resolve(&available))
                .known_presence(ConditionRule::Sickened)
                .unwrap()
        );
    }
}
