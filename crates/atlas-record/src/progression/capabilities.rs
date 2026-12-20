//! Permanent and temporary capability changes verified on the provider.
use super::outcomes::{CATALOG, admission::Capability as Review};
use crate::source_record::{ItemSourceView, SourceBackedRecord, SourceNodeView, class_choices};
use atlas_domain::{
    Advancement, Capability as Target, CapabilityChange as Change, CapabilityGuard as Guard,
    ChangeOperation as Operation, GrantLifetime,
};
use atlas_foundry_model::{
    RuleSource, SourcePresence,
    generated::{JSONValue, PredicateStatement as Atom, SourceFromSchemaAELikeSchemaMode as Mode},
};

fn change(field: String, target: Target, operation: Operation) -> Change {
    Change {
        field,
        target,
        operation,
        level: None,
        lifetime: GrantLifetime::Permanent,
        condition: None,
        imprecise_range_feet: None,
        written: None,
    }
}

fn sense(name: &str) -> Target {
    Target::Sense { sense: name.into() }
}

pub fn from_record(record: &SourceBackedRecord) -> Vec<Advancement> {
    let SourceNodeView::Item(item) = SourceNodeView::from(record.source()) else {
        return vec![];
    };
    let ItemSourceView::FeatSource(feat) = item else {
        return vec![];
    };
    let Some(system) = feat.system.as_value() else {
        return vec![];
    };
    let mut changes = Vec::new();
    let Ok(catalog) = CATALOG.as_ref() else {
        return vec![];
    };
    let review = catalog
        .get(record.key())
        .and_then(|e| e.capability.as_ref());
    let text = super::access::description_text(record).unwrap_or_default();
    if let Some(features) = system.subfeatures.as_value() {
        if let Some(senses) = features.senses.as_value() {
            use atlas_foundry_model::generated::FeatSystemSourceSubfeaturesSourceFromSchemaSensesPartialBloodsenseSourceFromSchemaAcuity as Acuity;
            // All false means an ordinary grant. Unknown or partial flags
            // cannot justify either half of a conditional vision change.
            let vision = match senses.darkvision.as_value().map(|entry| &entry.special) {
                None | Some(SourcePresence::Missing) => Some((false, false, false)),
                Some(SourcePresence::Value(special))
                    if special.additional_fields.fields().is_empty() =>
                {
                    special
                        .ancestry
                        .as_value()
                        .zip(special.llv.as_value())
                        .zip(special.second.as_value())
                        .map(|((a, l), s)| (*a, *l, *s))
                }
                _ => None,
            };
            for (name, entry) in [
                ("low-light-vision", &senses.low_light_vision),
                ("darkvision", &senses.darkvision),
                ("greater-darkvision", &senses.greater_darkvision),
            ] {
                if let Some(entry) = entry.as_value()
                    && entry.additional_fields.fields().is_empty()
                {
                    let mut row = change(
                        format!("/system/subfeatures/senses/{name}"),
                        sense(name),
                        Operation::Grant,
                    );
                    if name != "darkvision" && !matches!(entry.special, SourcePresence::Missing) {
                        continue;
                    }
                    match (&entry.range, &entry.acuity) {
                        (
                            SourcePresence::Missing | SourcePresence::Null,
                            SourcePresence::Missing | SourcePresence::Value(Acuity::Precise),
                        ) => {}
                        (
                            SourcePresence::Value(range),
                            SourcePresence::Value(Acuity::Imprecise),
                        ) => {
                            let Some(feet) = range
                                .as_u64()
                                .and_then(|n| u16::try_from(n).ok())
                                .filter(|n| *n > 0)
                            else {
                                continue;
                            };
                            row.imprecise_range_feet = Some(feet);
                        }
                        _ => continue,
                    }
                    if name != "greater-darkvision" {
                        let Some((ancestry_low_light, prior_low_light, repeat)) = vision else {
                            continue;
                        };
                        if ancestry_low_light || prior_low_light || repeat {
                            row.condition = Some(Guard::PriorVision {
                                exclude_darkvision: Some(if name == "low-light-vision"
                                    && text.contains("If you don't have low-light vision or darkvision, you gain low-light vision")
                                {
                                    atlas_domain::DarkvisionExclusion::Any
                                } else {
                                    atlas_domain::DarkvisionExclusion::Ancestry
                                }),
                                ancestry_low_light,
                                prior_low_light,
                                repeat,
                                otherwise: name == "low-light-vision",
                            });
                        }
                    }
                    if let Some(Review::Sense {
                        sense,
                        condition,
                        clause,
                    }) = review
                        && name == sense
                        && matches!(condition, Guard::PriorVision { .. })
                    {
                        if text.matches(clause).count() != 1 {
                            continue;
                        }
                        row.condition = Some(condition.clone());
                        row.written = Some(clause.clone());
                    }
                    changes.push(row);
                }
            }
        }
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
                row.operation = Operation::Replace { with: with.clone() };
                row.written = Some(clause.clone());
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
        row.lifetime = GrantLifetime::daily(vec![atlas_domain::ProhibitedUse::PermanentOption]);
        row.condition = Some(Guard::Restriction {
            text: restriction.clone(),
        });
        row.written = Some(clause.clone());
        changes.push(row)
    }
    if let Some(rules) = class_choices::rules(item) {
        for (i, rule) in rules.iter().enumerate() {
            append_rule(
                &mut changes,
                format!("/system/rules/{i}"),
                review,
                text,
                rule,
            );
        }
    }
    changes.into_iter().map(Advancement::Capability).collect()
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
            row.written = Some(clause.clone());
            rows.push(row)
        }
        RuleSource::Sense(s)
            if class_choices::unconditional(
                &s.ignored,
                &SourcePresence::Missing,
                &s.requires_equipped,
                &s.requires_investment,
            ) && s.spinoff.as_value().is_none()
                && s.range.as_value().is_none()
                && s.additional_fields.fields().is_empty() =>
        {
            let Some(selector) = s.selector.as_value() else {
                return;
            };
            let Ok(serde_json::Value::String(name)) = serde_json::to_value(selector) else {
                return;
            };
            let mut row = change(field, sense(&name), Operation::Grant);
            let predicate = singleton(&s.predicate);
            if let Some(Review::Sense {
                sense,
                condition: condition @ Guard::Restriction { .. },
                clause,
            }) = review
                && (name == *sense || predicate == Some("self:effect:rage"))
            {
                // The printed condition is stricter than the predicate. A changed
                // clause or predicate cannot fall back to an unrestricted sense.
                if name != *sense
                    || predicate != Some("self:effect:rage")
                    || text.matches(clause).count() != 1
                {
                    return;
                }
                row.condition = Some(condition.clone());
                row.written = Some(clause.clone());
            }
            match predicate {
                Some("self:low-light-vision:from-ancestry") => {
                    row.condition = Some(Guard::PriorVision {
                        exclude_darkvision: None,
                        ancestry_low_light: true,
                        prior_low_light: false,
                        repeat: false,
                        otherwise: false,
                    })
                }
                Some("self:effect:rage") => {
                    row.condition.get_or_insert_with(|| Guard::Restriction {
                        text: "Only while raging.".into(),
                    });
                    row.lifetime = GrantLifetime::event(atlas_domain::Expiration::WhileActive);
                }
                None if matches!(s.predicate, SourcePresence::Missing)
                    && matches!(
                        name.as_str(),
                        "darkvision" | "low-light-vision" | "greater-darkvision"
                    ) => {}
                _ => return,
            }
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
            if speed.selector.as_value() != Some(movement)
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
                    movement: movement.clone(),
                },
                Operation::SpeedFloor { feet },
            );
            row.condition = Some(Guard::Heritage {
                name: floor.heritage.clone(),
                or_repeat_for: floor.repeat.as_ref().map(|r| r.heritage.clone()),
            });
            row.written = Some(floor.clause.clone());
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
                row.level = level;
                row.condition = Some(Guard::Restriction {
                    text: "For a witch’s familiar.".into(),
                });
                rows.push(row)
            }
        }
        _ => {}
    }
}
