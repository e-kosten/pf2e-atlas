//! Authored starting ranks and feat subfeatures specify floors independently
//! of any rank changes selected through the provider's rules.
use super::{ItemSourceView, ProficiencyOutcome, ProficiencySubject as Subject, numeric_rank};
use atlas_domain::{ActorSave, ClassProficiency};

pub(super) fn append(item: ItemSourceView<'_>, results: &mut Vec<ProficiencyOutcome>) {
    let mut add = |field: &str, subject: Subject, rank: Option<u64>| {
        if let Some(rank) = numeric_rank(rank) {
            results.push(ProficiencyOutcome::fixed(
                format!("/system/{field}"),
                subject,
                rank,
            ));
        }
    };
    match item {
        ItemSourceView::FeatSource(feat) => {
            let Some(p) = feat
                .system
                .as_value()
                .and_then(|s| s.subfeatures.as_value())
                .and_then(|s| s.proficiencies.as_value())
            else {
                return;
            };
            for (name, subject, entry) in [
                (
                    "advanced",
                    Subject::ClassCategory {
                        category: ClassProficiency::Advanced,
                    },
                    &p.advanced,
                ),
                (
                    "fortitude",
                    Subject::SavingThrow {
                        save: ActorSave::Fortitude,
                    },
                    &p.fortitude,
                ),
                (
                    "heavy",
                    Subject::ClassCategory {
                        category: ClassProficiency::Heavy,
                    },
                    &p.heavy,
                ),
                (
                    "light",
                    Subject::ClassCategory {
                        category: ClassProficiency::Light,
                    },
                    &p.light,
                ),
                (
                    "martial",
                    Subject::ClassCategory {
                        category: ClassProficiency::Martial,
                    },
                    &p.martial,
                ),
                (
                    "medium",
                    Subject::ClassCategory {
                        category: ClassProficiency::Medium,
                    },
                    &p.medium,
                ),
                ("perception", Subject::Perception, &p.perception),
                (
                    "reflex",
                    Subject::SavingThrow {
                        save: ActorSave::Reflex,
                    },
                    &p.reflex,
                ),
                (
                    "simple",
                    Subject::ClassCategory {
                        category: ClassProficiency::Simple,
                    },
                    &p.simple,
                ),
                ("spellcasting", Subject::Spellcasting, &p.spellcasting),
                (
                    "unarmed",
                    Subject::ClassCategory {
                        category: ClassProficiency::Unarmed,
                    },
                    &p.unarmed,
                ),
                (
                    "unarmored",
                    Subject::ClassCategory {
                        category: ClassProficiency::Unarmored,
                    },
                    &p.unarmored,
                ),
                (
                    "will",
                    Subject::SavingThrow {
                        save: ActorSave::Will,
                    },
                    &p.will,
                ),
            ] {
                if let Some(entry) = entry.as_value() {
                    add(
                        &format!("subfeatures/proficiencies/{name}"),
                        subject,
                        entry.rank.as_value().and_then(|n| n.as_u64()),
                    );
                }
            }
            for (class, entry) in [
                ("alchemist", &p.alchemist),
                ("animist", &p.animist),
                ("barbarian", &p.barbarian),
                ("bard", &p.bard),
                ("champion", &p.champion),
                ("cleric", &p.cleric),
                ("commander", &p.commander),
                ("druid", &p.druid),
                ("envoy", &p.envoy),
                ("exemplar", &p.exemplar),
                ("fighter", &p.fighter),
                ("guardian", &p.guardian),
                ("gunslinger", &p.gunslinger),
                ("inventor", &p.inventor),
                ("investigator", &p.investigator),
                ("kineticist", &p.kineticist),
                ("magus", &p.magus),
                ("mechanic", &p.mechanic),
                ("monk", &p.monk),
                ("mystic", &p.mystic),
                ("necromancer", &p.necromancer),
                ("operative", &p.operative),
                ("oracle", &p.oracle),
                ("psychic", &p.psychic),
                ("ranger", &p.ranger),
                ("rogue", &p.rogue),
                ("runesmith", &p.runesmith),
                ("solarian", &p.solarian),
                ("soldier", &p.soldier),
                ("sorcerer", &p.sorcerer),
                ("summoner", &p.summoner),
                ("swashbuckler", &p.swashbuckler),
                ("technomancer", &p.technomancer),
                ("thaumaturge", &p.thaumaturge),
                ("witch", &p.witch),
                ("witchwarper", &p.witchwarper),
                ("wizard", &p.wizard),
            ] {
                if let Some(entry) = entry.as_value() {
                    add(
                        &format!("subfeatures/proficiencies/{class}"),
                        Subject::ClassDc {
                            class: class.into(),
                        },
                        entry.rank.as_value().and_then(|n| n.as_u64()),
                    );
                }
            }
        }
        ItemSourceView::ClassSource(class) => {
            let Some(s) = class.system.as_value() else {
                return;
            };
            add(
                "perception",
                Subject::Perception,
                s.perception.as_value().and_then(|n| n.as_u64()),
            );
            add(
                "spellcasting",
                Subject::Spellcasting,
                s.spellcasting.as_value().and_then(|n| n.as_u64()),
            );
            if let Some(p) = s.saving_throws.as_value() {
                for (field, save, n) in [
                    ("savingThrows/fortitude", ActorSave::Fortitude, &p.fortitude),
                    ("savingThrows/reflex", ActorSave::Reflex, &p.reflex),
                    ("savingThrows/will", ActorSave::Will, &p.will),
                ] {
                    add(
                        field,
                        Subject::SavingThrow { save },
                        n.as_value().and_then(|n| n.as_u64()),
                    );
                }
            }
            if let Some(p) = s.attacks.as_value() {
                for (field, category, n) in [
                    ("attacks/simple", ClassProficiency::Simple, &p.simple),
                    ("attacks/martial", ClassProficiency::Martial, &p.martial),
                    ("attacks/unarmed", ClassProficiency::Unarmed, &p.unarmed),
                    ("attacks/advanced", ClassProficiency::Advanced, &p.advanced),
                ] {
                    add(
                        field,
                        Subject::ClassCategory { category },
                        n.as_value().and_then(|n| n.as_u64()),
                    );
                }
            }
            if let Some(p) = s.defenses.as_value() {
                for (field, category, n) in [
                    (
                        "defenses/unarmored",
                        ClassProficiency::Unarmored,
                        &p.unarmored,
                    ),
                    ("defenses/light", ClassProficiency::Light, &p.light),
                    ("defenses/medium", ClassProficiency::Medium, &p.medium),
                    ("defenses/heavy", ClassProficiency::Heavy, &p.heavy),
                ] {
                    add(
                        field,
                        Subject::ClassCategory { category },
                        n.as_value().and_then(|n| n.as_u64()),
                    );
                }
            }
        }
        _ => {}
    }
}

use super::{
    Choices, Context, GrantComparison, JSONValue, OutcomeCondition as Condition, OutcomeSelection,
    PredicateInput, ProficiencyDiagnostic, ProficiencyEvidence, ProficiencyIssue, ProficiencyRank,
    RuleSource, SourcePresence, Statement, Value, supported_upgrade,
};
use ClassProficiency::{Heavy, Light, Medium};

pub(super) fn append_rules(context: &Context<'_>, evidence: &mut ProficiencyEvidence) {
    for (index, rule) in context.rules.iter().enumerate() {
        let Some(RuleSource::ActiveEffectLike(effect)) = rule else {
            continue;
        };
        let Some(path) = effect.path.as_value() else {
            continue;
        };
        if !(path.starts_with("system.proficiencies.")
            || path.starts_with("system.saves.")
            || path == "system.perception.rank")
            || !path.ends_with(".rank")
        {
            continue;
        }
        let field = format!("/system/rules/{index}");
        let rows = (|| {
            if !supported_upgrade(effect)
                || !effect.additional_fields.fields().is_empty()
                || !matches!(effect.test_domains, SourcePresence::Missing)
            {
                return None;
            }
            let value = effect.value.as_value()?;
            let activation = context.condition(&effect.predicate, None)?;
            if activation.is_none()
                && let JSONValue::String(v) = value
                && v.starts_with("@actor.system.proficiencies.defenses.")
            {
                return inherited_armor(context, &field, path, v);
            }
            if let Some(key) = path
                .strip_prefix("system.saves.")
                .and_then(|p| p.strip_suffix(".rank"))
                .filter(|p| p.starts_with('{'))
            {
                return selected_save(
                    context,
                    index,
                    key,
                    &field,
                    numeric_rank(number(value))?,
                    activation,
                );
            }
            if path
                == "system.proficiencies.defenses.{item|flags.system.rulesSelections.armorProficiency}.rank"
                && matches!(value,JSONValue::String(s) if s=="ternary(gte(@actor.level,13),2,1)")
                && activation.is_none()
            {
                return armor(context, index, &field);
            }
            let subject = match path.as_str() {
                "system.perception.rank" => Subject::Perception,
                "system.proficiencies.spellcasting.rank" => Subject::Spellcasting,
                "system.proficiencies.classDCs.inventor.rank" => Subject::ClassDc {
                    class: "inventor".into(),
                },
                _ if path.starts_with("system.saves.") => {
                    save(path.strip_prefix("system.saves.")?.strip_suffix(".rank")?)?
                }
                _ => Subject::ClassCategory {
                    category: match path.as_str() {
                        "system.proficiencies.defenses.light.rank" => Light,
                        "system.proficiencies.defenses.medium.rank" => Medium,
                        "system.proficiencies.defenses.heavy.rank" => Heavy,
                        "system.proficiencies.defenses.unarmored.rank" => {
                            ClassProficiency::Unarmored
                        }
                        "system.proficiencies.attacks.simple.rank" => ClassProficiency::Simple,
                        "system.proficiencies.attacks.martial.rank" => ClassProficiency::Martial,
                        "system.proficiencies.attacks.advanced.rank" => ClassProficiency::Advanced,
                        "system.proficiencies.attacks.unarmed.rank" => ClassProficiency::Unarmed,
                        _ => return None,
                    },
                },
            };
            let rank = numeric_rank(number(value))?;
            let mut outcome = ProficiencyOutcome::fixed(field.clone(), subject, rank);
            outcome.activation = activation;
            context.bind_activation(index, &mut outcome)?;
            Some(vec![outcome])
        })();
        if let Some(rows) = rows {
            evidence.outcomes.extend(rows)
        } else {
            evidence.diagnostics.push(ProficiencyDiagnostic {
                field,
                reason: ProficiencyIssue::UnsupportedEffect,
            });
        }
    }
}

fn number(value: &JSONValue) -> Option<u64> {
    if let JSONValue::Number(value) = value {
        value.as_u64()
    } else {
        None
    }
}

fn save(key: &str) -> Option<Subject> {
    Some(Subject::SavingThrow {
        save: match key {
            "fortitude" => ActorSave::Fortitude,
            "reflex" => ActorSave::Reflex,
            "will" => ActorSave::Will,
            _ => return None,
        },
    })
}

fn selected_save(
    context: &Context<'_>,
    index: usize,
    key: &str,
    field: &str,
    rank: ProficiencyRank,
    activation: Option<Condition>,
) -> Option<Vec<ProficiencyOutcome>> {
    let flag = super::awards::binding_flag(key)?;
    let (producer, prompt) = context.prompt(index, flag)?;
    if let Choices::ChoiceSetConfig(config) = prompt.choices.as_value()? {
        if config.config.as_value()?.as_str() != "saves"
            || !config.additional_fields.fields().is_empty()
        {
            return None;
        }
        let [Statement::String(test)] = config.predicate.as_value()?.as_slice() else {
            return None;
        };
        let digit = test.strip_prefix("save:{choice|value}:rank:")?;
        if digit.len() != 1 {
            return None;
        }
        let prior = numeric_rank(Some(digit.parse().ok()?))?;
        let available = context.condition(&prompt.predicate, None)?;
        return ["fortitude", "reflex", "will"]
            .into_iter()
            .enumerate()
            .map(|(option, name)| {
                let subject = save(name)?;
                let mut row = ProficiencyOutcome::fixed(field.into(), subject.clone(), rank);
                row.producer = Some(producer);
                row.option = Some(option);
                row.selection = OutcomeSelection::Named;
                row.availability = available.clone();
                row.activation = activation.clone();
                row.eligibility = Some(Condition::PriorRank {
                    subject,
                    comparison: GrantComparison::Exact,
                    rank: Some(prior),
                });
                Some(row)
            })
            .collect();
    }
    let Choices::Array(options) = prompt.choices.as_value()? else {
        return None;
    };
    let mut rows = Vec::new();
    for (option, entry) in options.iter().enumerate() {
        let Value::String(value) = entry.value.as_value()? else {
            return None;
        };
        let mut row = ProficiencyOutcome::fixed(field.into(), save(value)?, rank);
        row.producer = Some(producer);
        row.option = Some(option);
        row.selection = OutcomeSelection::Named;
        row.availability = context.condition(&prompt.predicate, None)?;
        row.activation = activation.clone();
        if !matches!(entry.predicate, SourcePresence::Missing) {
            if flag != "pathToPerfection" {
                return None;
            }
            let PredicateInput::Array(atoms) = entry.predicate.as_value()? else {
                return None;
            };
            let [atom] = atoms.as_slice() else {
                return None;
            };
            let token = format!("self:path-to-perfection:{value}");
            let mut providers = vec!["classfeatures:1K6m6AVmn3r8XZ9d".into()];
            let exclude = match atom {
                Statement::Negation(n)
                    if n.additional_fields.fields().is_empty()
                        && matches!(n.not.as_value(),Some(Statement::String(t)) if t==&token) =>
                {
                    true
                }
                Statement::String(t) if t == &token => {
                    providers.push("classfeatures:y6qnbUc8y0815QNE".into());
                    false
                }
                _ => return None,
            };
            let prior = Condition::PriorSelection {
                providers,
                flag: flag.into(),
                value: value.clone(),
            };
            row.eligibility = Some(if exclude {
                Condition::Not(Box::new(prior))
            } else {
                prior
            });
        }
        rows.push(row)
    }
    Some(rows)
}

fn armor(context: &Context<'_>, index: usize, field: &str) -> Option<Vec<ProficiencyOutcome>> {
    let (producer, prompt) = context.prompt(index, "armorProficiency")?;
    let Choices::Array(options) = prompt.choices.as_value()? else {
        return None;
    };
    let mut rows = Vec::new();
    for (option, entry) in options.iter().enumerate() {
        let Value::String(value) = entry.value.as_value()? else {
            return None;
        };
        let PredicateInput::Array(atoms) = entry.predicate.as_value()? else {
            return None;
        };
        let untrained = |category| Condition::PriorRank {
            subject: Subject::ClassCategory { category },
            comparison: GrantComparison::Exact,
            rank: None,
        };
        let trained = |category| Condition::PriorRank {
            subject: Subject::ClassCategory { category },
            comparison: GrantComparison::AtLeast,
            rank: Some(ProficiencyRank::Trained),
        };
        let light = "defense:light:rank:0";
        let medium = "defense:medium:rank:0";
        let (category, guard) = match (value.as_str(), atoms.as_slice()) {
            ("light", [Statement::String(l)]) if l == light => (Light, untrained(Light)),
            ("medium", [Statement::String(m), Statement::Negation(n)])
                if m == medium
                    && n.additional_fields.fields().is_empty()
                    && matches!(n.not.as_value(),Some(Statement::String(l)) if l==light) =>
            {
                (
                    Medium,
                    Condition::All(vec![trained(Light), untrained(Medium)]),
                )
            }
            ("heavy", [Statement::JointDenial(n)])
                if n.additional_fields.fields().is_empty()
                    && matches!(n.nor.as_value()?.as_slice(),[Statement::String(l),Statement::String(m)] if l==light&&m==medium) =>
            {
                (Heavy, Condition::All(vec![trained(Light), trained(Medium)]))
            }
            _ => return None,
        };
        for (rank, level) in [
            (ProficiencyRank::Trained, None),
            (ProficiencyRank::Expert, Some(13)),
        ] {
            let mut row =
                ProficiencyOutcome::fixed(field.into(), Subject::ClassCategory { category }, rank);
            row.level = level;
            row.selection = OutcomeSelection::Automatic;
            row.producer = Some(producer);
            row.option = Some(option);
            row.availability = context.condition(&prompt.predicate, None)?;
            row.eligibility = Some(guard.clone());
            rows.push(row)
        }
    }
    Some(rows)
}

fn inherited_armor(
    context: &Context<'_>,
    field: &str,
    path: &str,
    value: &str,
) -> Option<Vec<ProficiencyOutcome>> {
    use ProficiencyRank::*;
    let (target, base, highest, text) = match (
        context.record.key().to_string().as_str(),
        path,
        value,
    ) {
        (
            "feats-srd:0XdK3BJBA66jBcbQ",
            "system.proficiencies.defenses.heavy.rank",
            "@actor.system.proficiencies.defenses.medium.rank",
        ) => (
            Heavy,
            Medium,
            Legendary,
            "You are trained in heavy armor. Whenever you gain a class feature that grants you expert or greater proficiency in medium armor, you also gain that proficiency in heavy armor.",
        ),
        (
            "classfeatures:ONKUKCdsbGwhVoUb",
            "system.proficiencies.defenses.medium.rank",
            "@actor.system.proficiencies.defenses.light.rank",
        ) => (
            Medium,
            Light,
            Master,
            "When you gain light armor expertise, you also gain expert proficiency in medium armor, and when you gain light armor mastery, you also gain master proficiency in medium armor.",
        ),
        _ => return None,
    };
    let description = context.description()?;
    if !description.contains(text)
        || (target == Medium
            && !description
                .contains("You're trained in your deity's divine skill and medium armor"))
    {
        return None;
    }
    Some(
        [Trained, Expert, Master, Legendary]
            .into_iter()
            .take(if highest == Master { 3 } else { 4 })
            .map(|rank| {
                let mut row = ProficiencyOutcome::fixed(
                    field.into(),
                    Subject::ClassCategory { category: target },
                    rank,
                );
                row.written = Some(text.into());
                if rank != Trained {
                    row.selection = OutcomeSelection::Automatic;
                    row.activation = Some(Condition::ClassFeatureRank {
                        subject: Subject::ClassCategory { category: base },
                        rank,
                    });
                }
                row
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::progression::{proficiency_outcomes, tests::record};
    use serde_json::json;
    #[test]
    fn source_proficiencies_and_activated_training_have_independent_evidence() {
        let provider = record(
            "classfeatures",
            json!({
                "_id":"lxImO5D0qWp0gXFB","type":"feat","name":"Monk Expertise",
                "system":{"subfeatures":{"proficiencies":{"monk":{"attribute":null,"rank":2}}},
                    "rules":[{"key":"ActiveEffectLike","mode":"upgrade","path":"system.proficiencies.spellcasting.rank","predicate":["feat:qi-spells"],"value":2}]}
            }),
        );
        let outcomes = proficiency_outcomes(&provider);
        assert_eq!(outcomes.len(), 2);
        assert!(
            outcomes
                .iter()
                .any(|o| o.subject == Subject::Spellcasting && o.activation.is_some())
        );
        assert!(outcomes.iter().any(
            |o| matches!(&o.subject, Subject::ClassDc{class} if class=="monk")
                && o.activation.is_none()
        ));
    }

    #[test]
    fn armor_rank_is_bound_to_one_category_through_both_stages() {
        let provider = record(
            "feats-srd",
            json!({
                "_id":"BStw1cANwx5baL6d","name":"Armor Proficiency","type":"feat",
                "system":{"rules":[
                    {"key":"ChoiceSet","choices":[
                        {"label":"Light","value":"light","predicate":["defense:light:rank:0"]},
                        {"label":"Medium","value":"medium","predicate":["defense:medium:rank:0",{"not":"defense:light:rank:0"}]},
                        {"label":"Heavy","value":"heavy","predicate":[{"nor":["defense:light:rank:0","defense:medium:rank:0"]}]}
                    ]},
                    {"key":"ActiveEffectLike","mode":"upgrade","path":"system.proficiencies.defenses.{item|flags.system.rulesSelections.armorProficiency}.rank","value":"ternary(gte(@actor.level,13),2,1)"}
                ]}
            }),
        );
        let outcomes = proficiency_outcomes(&provider);
        assert_eq!(outcomes.len(), 6);
        for (i, stages) in outcomes.as_chunks::<2>().0.iter().enumerate() {
            assert_eq!(stages[0].level, None);
            assert_eq!(stages[1].level, Some(13));
            assert_eq!(stages[0].option, Some(i));
            assert_eq!(stages[0].option, stages[1].option);
            assert_eq!(stages[0].eligibility, stages[1].eligibility);
            assert_eq!(stages[0].selection, OutcomeSelection::Automatic);
        }
    }

    #[test]
    fn warpriest_requires_the_written_class_feature_restriction() {
        let check = |text: &str| {
            proficiency_outcomes(&record(
                "feats-srd",
                json!({
                    "_id":"0XdK3BJBA66jBcbQ","name":"Warpriest's Armor","type":"feat",
                    "system":{"description":{"value":text},"rules":[{"key":"ActiveEffectLike","mode":"upgrade","path":"system.proficiencies.defenses.heavy.rank","priority":41,"value":"@actor.system.proficiencies.defenses.medium.rank"}]}
                }),
            ))
        };
        assert!(check("Medium armor").is_empty());
        let rows = check(
            "You are trained in heavy armor. Whenever you gain a class feature that grants you expert or greater proficiency in medium armor, you also gain that proficiency in heavy armor.",
        );
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[0].activation, None);
        for r in &rows[1..] {
            assert_eq!(
                r.activation,
                Some(Condition::ClassFeatureRank {
                    subject: Subject::ClassCategory { category: Medium },
                    rank: r.rank
                })
            );
        }
    }
}
