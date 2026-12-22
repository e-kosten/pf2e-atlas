//! Permanent and temporary capability changes verified on the provider.
use super::outcomes::{CATALOG, admission::Capability as Review};
use crate::source_record::{ItemSourceView, SourceNodeView, class_choices};
use atlas_domain::{
    ActivationCondition, Advancement, Capability as Target, CapabilityChange,
    CapabilityGuard as Guard, ChangeOperation as Operation, Effect, Grant, GrantLifetime,
    GuardTest, Step,
};
use atlas_foundry_model::{
    RuleSource, SourcePresence,
    generated::{JSONValue, PredicateStatement as Atom, SourceFromSchemaAELikeSchemaMode as Mode},
};

// Reconcile conflicting source evidence before admitting a step.
struct Change {
    effect: CapabilityChange,
    condition: Option<Guard>,
}

fn change(field: String, target: Target, operation: Operation) -> Change {
    Change {
        effect: CapabilityChange {
            field,
            target,
            operation,
            level: None,
            lifetime: GrantLifetime::Permanent,
            imprecise_range_feet: None,
            written: None,
        },
        condition: None,
    }
}

/// The caller supplies a single verified source decision. Same-level effects
/// of that decision share their step, including signature spells with slots.
pub(super) fn schedule(
    provider: Option<u8>,
    mut entries: Vec<(Advancement, Option<Guard>)>,
) -> Grant {
    entries.sort_by_key(|(a, _)| a.level());
    let key = entries[0].0.field().to_owned();
    let mut steps: Vec<Step> = vec![];
    let mut stage = None;
    for (a, guard) in entries {
        let condition = guard.map(|test| ActivationCondition::Test(GuardTest::Capability { test }));
        let timing = super::timing::advancement(provider, &a);
        let level = a.level();
        let effect = Effect::Advancement(Box::new(a));
        if let Some(step) = steps.last_mut()
            && stage == level
            && step.condition == condition
            && step.timing == timing
        {
            step.effects.push(effect);
        } else {
            steps.push(Step {
                timing,
                condition,
                option: None,
                slot: None,
                effects: vec![effect],
            });
            stage = level;
        }
    }
    Grant {
        key,
        steps,
        choice: None,
        prompts: vec![],
        inherited_from: None,
        equipment: vec![],
    }
}

mod senses;

pub fn from_record(rules: &super::RuleInputs) -> Vec<Grant> {
    let record = rules.record;
    let SourceNodeView::Item(item) = SourceNodeView::from(record.source()) else {
        return vec![];
    };
    let ItemSourceView::FeatSource(feat) = item else {
        return vec![];
    };
    let Some(system) = feat.system.as_value() else {
        return vec![];
    };
    let Ok(catalog) = CATALOG.as_ref() else {
        return vec![];
    };
    let review = catalog
        .get(record.key())
        .and_then(|e| e.capability.as_ref());
    let text = super::access::description_text(record).unwrap_or_default();
    let features = system.subfeatures.as_value();
    let mut changes = senses::prepare(
        features.and_then(|f| f.senses.as_value()),
        rules,
        review,
        text,
    );
    if let Some(features) = features {
        if let Some(languages) = features.languages.as_value() {
            for (i, language) in languages
                .granted
                .as_value()
                .into_iter()
                .flatten()
                .enumerate()
            {
                if let Ok(serde_json::Value::String(language)) = serde_json::to_value(language) {
                    changes.push(change(
                        format!("/system/subfeatures/languages/granted/{i}"),
                        Target::Language { language },
                        Operation::Grant,
                    ));
                }
            }
        }
        for (i, uuid) in features
            .suppressed_features
            .as_value()
            .into_iter()
            .flatten()
            .enumerate()
        {
            let Ok(serde_json::Value::String(reference)) = serde_json::to_value(uuid) else {
                continue;
            };
            if !reference.starts_with("Compendium.pf2e.classfeatures.Item.")
                || reference.contains('{')
            {
                continue;
            }
            let mut row = change(
                format!("/system/subfeatures/suppressedFeatures/{i}"),
                Target::ClassFeature {
                    reference: reference.clone(),
                },
                Operation::Suppress,
            );
            if let Some(Review::Replacement {
                feature,
                with,
                clause,
            }) = review
                && &reference == feature
                && text.matches(clause).count() == 1
            {
                row.effect.operation = Operation::Replace { with: with.clone() };
                row.effect.written = Some(clause.clone());
            }
            changes.push(row)
        }
    }
    if let Some(Review::DailyLanguage {
        clause,
        restriction,
    }) = review
        && text.matches(clause).count() == 1
    {
        let mut row = change(
            "/system/description/value".into(),
            Target::LanguageChoice,
            Operation::Choose { count: 1 },
        );
        row.effect.lifetime =
            GrantLifetime::daily(vec![atlas_domain::ProhibitedUse::PermanentOption]);
        row.condition = Some(Guard::Restriction {
            text: restriction.clone(),
        });
        row.effect.written = Some(clause.clone());
        changes.push(row)
    }
    let provider = super::timing::provider_level(record);
    let entry = |c: Change| (Advancement::Capability(c.effect), c.condition);
    let mut grants: Vec<_> = changes
        .drain(..)
        .map(|c| schedule(provider, vec![entry(c)]))
        .collect();
    for (i, rule) in rules.indexed() {
        append_rule(
            &mut changes,
            format!("/system/rules/{i}"),
            review,
            text,
            rule,
        );
        if !changes.is_empty() {
            grants.push(schedule(provider, changes.drain(..).map(entry).collect()));
        }
    }
    grants
}

fn singleton(input: &SourcePresence<Vec<Atom>>) -> Option<&str> {
    match input.as_value()?.as_slice() {
        [Atom::String(t)] => Some(t),
        _ => None,
    }
}

fn append_rule(
    rows: &mut Vec<Change>,
    field: String,
    review: Option<&Review>,
    text: &str,
    rule: &RuleSource,
) {
    match rule {
        RuleSource::MartialProficiency(p)
            if class_choices::unconditional(
                &p.ignored,
                &p.predicate,
                &p.requires_equipped,
                &p.requires_investment,
            ) && matches!(p.spinoff, SourcePresence::Missing)
                && matches!(p.value, SourcePresence::Missing)
                && matches!(p.max_rank, SourcePresence::Missing)
                && p.additional_fields.fields().is_empty() =>
        {
            use atlas_foundry_model::generated::{
                SourceFromSchemaMartialProficiencySchemaKind::Attack,
                SourceFromSchemaMartialProficiencySchemaSameAs as SameAs,
            };
            if !matches!(
                p.kind,
                SourcePresence::Missing | SourcePresence::Value(Attack)
            ) {
                return;
            }
            let Some(base) = singleton(&p.definition).and_then(|s| s.strip_prefix("item:base:"))
            else {
                return;
            };
            if p.slug.as_value().is_some_and(|slug| slug != base) {
                return;
            }
            let Some(Review::Weapon {
                weapon,
                category,
                clause,
            }) = review
            else {
                return;
            };
            let actual = match p.same_as.as_value() {
                Some(SameAs::Martial) => atlas_domain::ClassProficiency::Martial,
                Some(SameAs::Simple) => atlas_domain::ClassProficiency::Simple,
                _ => return,
            };
            if weapon != base || *category != actual || text.matches(clause).count() != 1 {
                return;
            }
            let mut row = change(
                field,
                Target::WeaponProficiency {
                    weapon: weapon.clone(),
                },
                Operation::InheritCategory { category: actual },
            );
            row.effect.written = Some(clause.clone());
            rows.push(row)
        }
        RuleSource::BaseSpeed(speed)
            if class_choices::unconditional(
                &speed.ignored,
                &SourcePresence::Missing,
                &speed.requires_equipped,
                &speed.requires_investment,
            ) =>
        {
            let Some(JSONValue::Number(n)) = speed.value.as_value() else {
                return;
            };
            let Some(feet) = n.as_u64().and_then(|n| u16::try_from(n).ok()) else {
                return;
            };
            let Some(Review::Speed { movement, floors }) = review else {
                return;
            };
            let Some(floor) = floors.iter().find(|f| f.feet == feet) else {
                return;
            };
            if speed.selector.as_value().map(String::as_str) != Some(movement.as_str())
                || !text.contains(&floor.clause)
                || floor
                    .repeat
                    .as_ref()
                    .is_some_and(|r| !text.contains(&r.clause))
            {
                return;
            }
            match (
                floor.repeat.as_ref().map(|r| &r.predicate),
                &speed.predicate,
            ) {
                (None, SourcePresence::Missing) => {}
                (Some([first, second]), SourcePresence::Value(atoms)) if matches!(atoms.as_slice(),[Atom::Disjunction(or)] if or.additional_fields.fields().is_empty() && matches!(or.or.as_value().map(Vec::as_slice),Some([Atom::String(a),Atom::String(b)]) if a==first && b==second)) =>
                    {}
                _ => return,
            }
            let mut row = change(
                field,
                Target::Speed {
                    movement: *movement,
                },
                Operation::SpeedFloor { feet },
            );
            row.condition = Some(Guard::Heritage {
                name: floor.heritage.clone(),
                or_repeat_for: floor.repeat.as_ref().map(|r| r.heritage.clone()),
            });
            row.effect.written = Some(floor.clause.clone());
            rows.push(row);
        }
        RuleSource::ActiveEffectLike(effect) if super::subjects::supported_upgrade(effect) => {
            let Some(JSONValue::Number(n)) = effect.value.as_value() else {
                return;
            };
            let Some(count) = n
                .as_u64()
                .and_then(|n| u8::try_from(n).ok())
                .filter(|n| *n > 0)
            else {
                return;
            };
            let op = Operation::BaseCapacity { count };
            match effect.path.as_value().map(String::as_str) {
                Some("system.attributes.familiarAbilities.value")
                    if matches!(effect.predicate, SourcePresence::Missing)
                        && effect.priority.as_value().and_then(|n| n.as_u64()) == Some(9) =>
                {
                    rows.push(change(field, Target::FamiliarAbilities, op))
                }
                Some("system.resources.investiture.max") => {
                    let mut row = change(field, Target::InvestedItems, op);
                    row.condition = match effect.predicate.as_value().map(Vec::as_slice) {
                        Some([Atom::String(s)]) if s == "feat:incredible-investiture" => {
                            Some(Guard::Feat {
                                name: "Incredible Investiture".into(),
                                present: true,
                            })
                        }
                        Some([Atom::Negation(n)]) if matches!(n.not.as_value(),Some(Atom::String(s)) if s=="feat:incredible-investiture") => {
                            Some(Guard::Feat {
                                name: "Incredible Investiture".into(),
                                present: false,
                            })
                        }
                        None if matches!(effect.predicate, SourcePresence::Missing) => None,
                        _ => return,
                    };
                    rows.push(row)
                }
                _ => {}
            }
        }
        RuleSource::ActiveEffectLike(effect)
            if super::subjects::supported_rank_change(effect, Mode::Add)
                && effect
                    .path
                    .as_value()
                    .is_some_and(|s| s == "system.attributes.familiarAbilities.value")
                && singleton(&effect.predicate) == Some("class:witch")
                && matches!(effect.value.as_value(),Some(JSONValue::String(s)) if s=="2 + min(3,floor(@actor.level / 6))") =>
        {
            for (level, count) in [(None, 2), (Some(6), 3), (Some(12), 4), (Some(18), 5)] {
                let mut row = change(
                    field.clone(),
                    Target::FamiliarAbilities,
                    Operation::AdditionalCapacity { count },
                );
                row.effect.level = level;
                row.condition = Some(Guard::Restriction {
                    text: "For a witch’s familiar.".into(),
                });
                rows.push(row)
            }
        }
        _ => {}
    }
}
