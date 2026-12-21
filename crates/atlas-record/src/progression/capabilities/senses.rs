//! A rule and a subfeature can describe the same sense. Reserve the target
//! even for unsupported evidence so another form cannot bypass its condition.
use super::{
    Change, GrantLifetime, Guard, Operation, Review, RuleSource, SourcePresence, Target, change,
    class_choices, singleton,
};
use crate::progression::RuleInputs;
use atlas_domain::DarkvisionExclusion;
use atlas_foundry_model::generated::{
    FeatSystemSourceSubfeaturesSourceFromSchemaSensesPartial as Senses,
    FeatSystemSourceSubfeaturesSourceFromSchemaSensesPartialBloodsenseSourceFromSchema as Feature,
    FeatSystemSourceSubfeaturesSourceFromSchemaSensesPartialBloodsenseSourceFromSchemaAcuity as Acuity,
    SenseRule,
};

fn grant(field: String, name: &str) -> Change {
    change(
        field,
        Target::Sense { sense: name.into() },
        Operation::Grant,
    )
}

fn feature(name: &str, entry: &Feature) -> Option<Change> {
    if !entry.additional_fields.fields().is_empty() {
        return None;
    }
    let mut row = grant(format!("/system/subfeatures/senses/{name}"), name);
    match (&entry.range, &entry.acuity) {
        (
            SourcePresence::Missing | SourcePresence::Null,
            SourcePresence::Missing | SourcePresence::Value(Acuity::Precise),
        ) => {}
        (SourcePresence::Value(range), SourcePresence::Value(Acuity::Imprecise)) => {
            row.imprecise_range_feet =
                Some(u16::try_from(range.as_u64()?).ok().filter(|n| *n > 0)?);
        }
        _ => return None,
    }
    if !matches!(entry.special, SourcePresence::Missing) {
        let flags = entry.special.as_value()?;
        if name != "darkvision" || !flags.additional_fields.fields().is_empty() {
            return None;
        }
        let ancestry_low_light = *flags.ancestry.as_value()?;
        let prior_low_light = *flags.llv.as_value()?;
        let repeat = *flags.second.as_value()?;
        if ancestry_low_light || prior_low_light || repeat {
            row.condition = Some(Guard::PriorVision {
                exclude_darkvision: Some(DarkvisionExclusion::Ancestry),
                ancestry_low_light,
                prior_low_light,
                repeat,
                otherwise: false,
            });
        }
    }
    Some(row)
}

fn rule(name: &str, i: usize, s: &SenseRule) -> Option<Change> {
    if !class_choices::unconditional(
        &s.ignored,
        &SourcePresence::Missing,
        &s.requires_equipped,
        &s.requires_investment,
    ) || s.spinoff.as_value().is_some()
        || s.range.as_value().is_some()
        || s.force.as_value() == Some(&true)
        || !matches!(
            s.acuity,
            SourcePresence::Missing | SourcePresence::Value(Acuity::Precise)
        )
        || !s.additional_fields.fields().is_empty()
    {
        return None;
    }
    let mut row = grant(format!("/system/rules/{i}"), name);
    match singleton(&s.predicate) {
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
            row.condition = Some(Guard::Restriction {
                text: "Only while raging.".into(),
            });
            row.lifetime = GrantLifetime::event(atlas_domain::Expiration::WhileActive);
        }
        None if matches!(s.predicate, SourcePresence::Missing)
            && matches!(
                name,
                "darkvision" | "low-light-vision" | "greater-darkvision"
            ) => {}
        _ => return None,
    }
    Some(row)
}

fn supports(mut observed: Guard, checked: &Guard) -> bool {
    match (&mut observed, checked) {
        (Guard::Restriction { .. }, Guard::Restriction { .. }) => return true,
        (
            Guard::PriorVision {
                exclude_darkvision: Some(scope),
                ..
            },
            Guard::PriorVision {
                exclude_darkvision: Some(DarkvisionExclusion::Any),
                ..
            },
        ) => *scope = DarkvisionExclusion::Any,
        _ => {}
    }
    observed == *checked
}

pub(super) fn prepare(
    features: Option<&Senses>,
    rules: &RuleInputs,
    review: Option<&Review>,
    text: &str,
) -> Vec<Change> {
    let mut targets: Vec<(String, Option<Change>)> = Vec::new();
    let mut unsupported = Vec::new();
    let mut observe = |name: String, source: Option<Change>| {
        if source.is_none() {
            unsupported.push(name);
        } else if let Some((_, previous)) = targets.iter_mut().find(|(other, _)| *other == name) {
            *previous = None;
        } else {
            targets.push((name, source));
        }
    };
    if let Some(senses) = features {
        for (name, entry) in [
            ("low-light-vision", &senses.low_light_vision),
            ("darkvision", &senses.darkvision),
            ("greater-darkvision", &senses.greater_darkvision),
        ] {
            if !matches!(entry, SourcePresence::Missing) {
                observe(name.into(), entry.as_value().and_then(|e| feature(name, e)));
            }
        }
    }
    for (i, input) in rules.indexed() {
        if let RuleSource::Sense(s) = input
            && let Some(selector) = s.selector.as_value()
            && let Ok(serde_json::Value::String(name)) = serde_json::to_value(selector)
        {
            let evidence = rule(&name, i, s);
            observe(name, evidence);
        }
    }

    if targets.is_empty() {
        return Vec::new();
    }
    for rejected in rules.rejected("Sense") {
        for (field, value) in rejected.additional_fields.fields() {
            if field == "selector"
                && let atlas_foundry_model::SourceValue::String(name) = value
            {
                unsupported.push(name.clone());
            }
        }
    }
    // A separate verified predicate still proves its own guarded award.
    // An unconditional claim cannot establish that a disputed target is free.
    targets.retain(|(name, row)| {
        !unsupported.contains(name) || row.as_ref().is_some_and(|r| r.condition.is_some())
    });

    // The fallback and the upgrade share one set of flags. A declaration
    // can narrow the exclusion, but cannot replace missing or changed flags.
    let dark = targets.iter().find(|(name, _)| name == "darkvision");
    let mut fallback = dark.and_then(|(_, row)| row.as_ref()?.condition.clone());
    if let Some(Guard::PriorVision { otherwise, .. }) = &mut fallback {
        *otherwise = true;
    } else {
        fallback = None;
    }
    let invalid_flags = dark.is_none_or(|(_, source)| source.is_none())
        && features
            .and_then(|f| f.darkvision.as_value())
            .is_some_and(|d| !matches!(d.special, SourcePresence::Missing));
    if let Some((_, low)) = targets
        .iter_mut()
        .find(|(name, _)| name == "low-light-vision")
        && let Some(row) = low
        && row.condition.is_none()
    {
        if invalid_flags {
            *low = None;
        } else {
            row.condition = fallback;
        }
    }

    if let Some(Review::Sense {
        sense,
        condition,
        clause,
    }) = review
        && let Some((_, source)) = targets.iter_mut().find(|(name, _)| name == sense)
        && let Some(row) = source
    {
        if !row
            .condition
            .take()
            .is_some_and(|observed| supports(observed, condition))
        {
            *source = None;
            if matches!(
                condition,
                Guard::PriorVision {
                    otherwise: true,
                    ..
                }
            ) {
                targets.retain(|(name, _)| name != "darkvision");
            }
        } else if text.matches(clause).count() != 1 {
            *source = None;
        } else {
            row.condition = Some(condition.clone());
            row.written = Some(clause.clone());
        }
    }
    targets.into_iter().filter_map(|(_, row)| row).collect()
}
