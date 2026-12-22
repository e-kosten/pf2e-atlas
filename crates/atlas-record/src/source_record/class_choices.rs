//! Bounded source patterns used in a class reference, without applying rules to an actor.
use super::{ItemSourceView, kind_query::choice_skill};
use atlas_foundry_model::{SourceContext, SourcePresence, SourceValue, generated::*};

pub(crate) fn unconditional(
    ignored: &SourcePresence<bool>,
    predicate: &SourcePresence<AlternativeDenialNand>,
    equipped: &SourcePresence<bool>,
    invested: &SourcePresence<bool>,
) -> bool {
    [ignored, equipped, invested].into_iter().all(|flag| {
        matches!(
            flag,
            SourcePresence::Missing | SourcePresence::Null | SourcePresence::Value(false)
        )
    }) && (matches!(predicate, SourcePresence::Missing)
        || predicate.as_value().is_some_and(Vec::is_empty))
}

pub(crate) fn pending_choice(choice: &ChoiceSetRule) -> bool {
    pending_on_branch(choice)
        && (matches!(choice.predicate, SourcePresence::Missing)
            || choice.predicate.as_value().is_some_and(Vec::is_empty))
}

pub(crate) fn pending_on_branch(choice: &ChoiceSetRule) -> bool {
    pending_item_selection(choice) && !matches!(choice.actor_flag, SourcePresence::Value(true))
}

/// A ChoiceSet always writes the item selection. actorFlag additionally
/// publishes it on the actor. Observing the local binding is sufficient for
/// discovery, while established award proof keeps its stricter scope.
pub(crate) fn pending_item_selection(choice: &ChoiceSetRule) -> bool {
    pending_selection(choice) && !matches!(choice.allow_no_selection, SourcePresence::Value(true))
}

pub(crate) fn pending_selection(choice: &ChoiceSetRule) -> bool {
    unconditional(
        &choice.ignored,
        &SourcePresence::Missing,
        &choice.requires_equipped,
        &choice.requires_investment,
    ) && matches!(
        choice.selection,
        SourcePresence::Missing | SourcePresence::Null
    )
}

pub(crate) fn decode(index: usize, rule: &RuleElementSource) -> Option<RuleSource> {
    rule.interpret(SourceContext::new(
        "item rules",
        "checked item",
        format!("$.system.rules[{index}]"),
    ))
    .ok()
}

fn rules(item: ItemSourceView<'_>) -> Option<Vec<RuleSource>> {
    item.rules()
        .value()?
        .iter()
        .enumerate()
        .map(|(i, r)| decode(i, r))
        .collect()
}

pub(crate) fn unaltered_grant(grant: &SourceFromSchemaGrantItemSchema) -> bool {
    unconditional(
        &grant.ignored,
        &grant.predicate,
        &grant.requires_equipped,
        &grant.requires_investment,
    ) && matches!(grant.alterations, SourcePresence::Missing)
        && matches!(grant.preselect_choices, SourcePresence::Missing)
        && grant.in_memory_only.as_value() != Some(&true)
        && grant.additional_fields.fields().is_empty()
}

/// Fixed, unconditional source references from a class feature.
pub fn literal_feature_grants(item: ItemSourceView<'_>) -> Vec<String> {
    rules(item)
        .into_iter()
        .flatten()
        .filter_map(|rule| match rule {
            RuleSource::GrantItem(grant) if unaltered_grant(&grant) => {
                let SourcePresence::Value(uuid) = grant.uuid else {
                    return None;
                };
                uuid.starts_with("Compendium.").then_some(uuid)
            }
            _ => None,
        })
        .collect()
}

/// The selected research field supplies variant references to the scheduled Alchemist discoveries.
pub fn alchemist_discovery_grant(
    chooser: ItemSourceView<'_>,
    field: ItemSourceView<'_>,
) -> Option<String> {
    let mut grants = rules(chooser)?.into_iter().filter_map(|rule| match rule {
        RuleSource::GrantItem(grant) => Some(grant),
        _ => None,
    });
    let grant = grants.next()?;
    if grants.next().is_some() || !unaltered_grant(&grant) {
        return None;
    }
    let key = grant
        .uuid
        .as_value()?
        .strip_prefix("{actor|flags.system.alchemist.")?
        .strip_suffix('}')?;
    if !matches!(key, "fieldDiscovery" | "greaterFieldDiscovery") {
        return None;
    }
    let mut bindings = rules(field)?.into_iter().filter_map(|rule| match rule {
        RuleSource::ActiveEffectLike(effect)
            if effect.path.as_value().is_some_and(|path| {
                path == "flags.system.alchemist" || path.starts_with("flags.system.alchemist.")
            }) =>
        {
            Some(effect)
        }
        _ => None,
    });
    let binding = bindings.next()?;
    if bindings.next().is_some()
        || binding.path.as_value()?.as_str() != "flags.system.alchemist"
        || binding.mode.as_value() != Some(&SourceFromSchemaAELikeSchemaMode::Override)
        || binding.merge.as_value() == Some(&true)
        || !matches!(
            binding.phase,
            SourcePresence::Missing
                | SourcePresence::Value(SourceFromSchemaAELikeSchemaPhase::ApplyAEs)
        )
        || !binding.additional_fields.fields().is_empty()
        || !unconditional(
            &binding.ignored,
            &binding.predicate,
            &binding.requires_equipped,
            &binding.requires_investment,
        )
    {
        return None;
    }
    let SourcePresence::Value(JSONValue::Object(SourceValue::Object(values))) = &binding.value
    else {
        return None;
    };
    let mut matching = values.fields().iter().filter(|(name, _)| name == key);
    let (_, SourceValue::String(uuid)) = matching.next()? else {
        return None;
    };
    (matching.next().is_none() && uuid.starts_with("Compendium.")).then(|| uuid.clone())
}

/// Recognizes a single other-tag choice whose selection is granted by the same feature.
pub fn class_option_tag(item: ItemSourceView<'_>) -> Option<String> {
    let rules = rules(item)?;
    let (index, flag, tag) = class_option_selector(rules.iter().enumerate())?;
    selected_grant(&rules[index + 1..], flag).then(|| tag.to_owned())
}

pub(crate) fn class_option_selector<'a>(
    rules: impl Iterator<Item = (usize, &'a RuleSource)>,
) -> Option<(usize, &'a str, &'a str)> {
    use SourceFromSchemaChoiceSetSchemaChoices::ChoiceSetPackQuery;
    let mut choices = rules.filter_map(|(index, rule)| {
        let RuleSource::ChoiceSet(choice) = rule else {
            return None;
        };
        if !pending_choice(choice) {
            return None;
        }
        let ChoiceSetPackQuery(query) = choice.choices.as_value()? else {
            return None;
        };
        let [PredicateStatement::String(tag)] = query.filter.as_value()?.as_slice() else {
            return None;
        };
        if !matches!(query.pack, SourcePresence::Missing)
            || !matches!(
                query.item_type,
                SourcePresence::Missing | SourcePresence::Value(ChoiceSetPackQueryItemType::Feat)
            )
            || matches!(query.slugs_as_values, SourcePresence::Value(true))
        {
            return None;
        }
        Some((
            index,
            choice.flag.as_value()?.as_str(),
            tag.strip_prefix("item:tag:")?,
        ))
    });
    let choice = choices.next()?;
    choices.next().is_none().then_some(choice)
}

pub(crate) fn selected_grant<'a>(
    rules: impl IntoIterator<Item = &'a RuleSource>,
    flag: &str,
) -> bool {
    let selected = format!("{{item|flags.system.rulesSelections.{flag}}}");
    rules.into_iter().filter(|rule| {
        matches!(rule, RuleSource::GrantItem(grant)
            if grant.uuid.as_value() == Some(&selected)
            && grant.in_memory_only.as_value() != Some(&true)
            && matches!(grant.alterations, SourcePresence::Missing)
            && matches!(grant.preselect_choices, SourcePresence::Missing)
            && unconditional(&grant.ignored, &grant.predicate, &grant.requires_equipped, &grant.requires_investment))
    }).count() == 1
}

pub fn class_option_key_attributes<'a>(
    item: ItemSourceView<'a>,
    tag: &str,
) -> Option<&'a [PhysicalSystemSourceApexAttribute]> {
    let ItemSourceView::FeatSource(feat) = item else {
        return None;
    };
    let system = feat.system.as_value()?;
    if system.category.as_value() != Some(&FeatSystemSourceCategory::Classfeature)
        || !system
            .traits
            .as_value()?
            .other_tags
            .as_value()?
            .iter()
            .any(|entry| entry == tag)
    {
        return None;
    }
    let values = &system.subfeatures.as_value()?.key_options;
    values.as_value().map(Vec::as_slice)
}

/// The class reader and discovery share the background filter's checked
/// literal or nested skill value. Additional selectors stay out of that filter.
pub(crate) fn literal_skill_option(value: &StringOrNumberOrObject, nested: bool) -> Option<String> {
    let skill = choice_skill(value, nested)?;
    let serde_json::Value::String(slug) = serde_json::to_value(skill).ok()? else {
        return None;
    };
    Some(slug)
}

/// The simple category AND group-pair condition used by class weapon training.
pub(crate) fn class_firearms_and_crossbows(
    rules: &[Option<RuleSource>],
) -> Vec<(&'static str, u64)> {
    let mut result = Vec::new();
    for (token, label) in [
        ("item:category:simple", "Simple firearms and crossbows"),
        ("item:category:martial", "Martial firearms and crossbows"),
        ("item:category:advanced", "Advanced firearms and crossbows"),
    ] {
        let mut ranks = rules.iter().flatten().filter_map(|rule| {
            let RuleSource::MartialProficiency(proficiency) = rule else {
                return None;
            };
            if !unconditional(
                &proficiency.ignored,
                &proficiency.predicate,
                &proficiency.requires_equipped,
                &proficiency.requires_investment,
            ) || !matches!(
                proficiency.kind,
                SourcePresence::Missing
                    | SourcePresence::Value(SourceFromSchemaMartialProficiencySchemaKind::Attack)
            ) || !matches!(proficiency.same_as, SourcePresence::Missing)
                || !matches!(proficiency.max_rank, SourcePresence::Missing)
            {
                return None;
            }
            let [
                PredicateStatement::String(category),
                PredicateStatement::Disjunction(groups),
            ] = proficiency.definition.as_value()?.as_slice()
            else {
                return None;
            };
            let [
                PredicateStatement::String(first),
                PredicateStatement::String(second),
            ] = groups.or.as_value()?.as_slice()
            else {
                return None;
            };
            let firearm = "item:group:firearm";
            let crossbow = "item:group:crossbow";
            if category != token
                || !((first == firearm && second == crossbow)
                    || (first == crossbow && second == firearm))
            {
                return None;
            }
            let JSONValue::Number(rank) = proficiency.value.as_value()? else {
                return None;
            };
            rank.as_u64().filter(|rank| (1..=4).contains(rank))
        });
        if let Some(rank) = ranks.next().filter(|_| ranks.next().is_none()) {
            result.push((label, rank));
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_foundry_model::parse_item_source_pf2e;
    use serde_json::json;

    fn slots(item: ItemSourceView<'_>) -> Vec<Option<RuleSource>> {
        item.rules()
            .value()
            .unwrap()
            .iter()
            .enumerate()
            .map(|(i, r)| decode(i, r))
            .collect()
    }

    #[test]
    fn choice_tag_requires_an_open_choice_granted_by_the_same_feature() {
        let make_item = |flag: &str, selection: serde_json::Value| {
            let source = json!({"type":"feat","system":{"rules":[
                {"key":"ChoiceSet","flag":"example","choices":{"filter":["item:tag:example-options"]},"selection":selection},
                {"key":"GrantItem","uuid":format!("{{item|flags.system.rulesSelections.{flag}}}")}
            ]}});
            parse_item_source_pf2e(
                SourceContext::new("classfeatures", "fixture.json", "$"),
                source.to_string().as_bytes(),
            )
            .unwrap()
        };
        assert_eq!(
            class_option_tag(ItemSourceView::from(&make_item("example", json!(null)))).as_deref(),
            Some("example-options")
        );
        assert_eq!(
            class_option_tag(ItemSourceView::from(&make_item("other", json!(null)))),
            None
        );
        assert_eq!(
            class_option_tag(ItemSourceView::from(&make_item(
                "example",
                json!("chosen-option")
            ))),
            None
        );
    }

    #[test]
    fn firearms_exceptions_require_a_literal_starting_attack_rank() {
        let make_item = |extra: Option<(&str, &str)>| {
            let mut rule = json!({
                "key":"MartialProficiency",
                "definition":["item:category:simple",{"or":["item:group:firearm","item:group:crossbow"]}],
                "value":2
            });
            if let Some((field, value)) = extra {
                rule[field] = json!(value);
            }
            let source = json!({"type":"class","system":{"rules":[rule]}});
            parse_item_source_pf2e(
                SourceContext::new("classes", "fixture.json", "$"),
                source.to_string().as_bytes(),
            )
            .unwrap()
        };
        for extra in [None, Some(("kind", "attack"))] {
            assert_eq!(
                class_firearms_and_crossbows(&slots(ItemSourceView::from(&make_item(extra)))),
                [("Simple firearms and crossbows", 2)]
            );
        }
        for extra in [
            ("kind", "defense"),
            ("sameAs", "martial"),
            ("maxRank", "trained"),
        ] {
            let item = make_item(Some(extra));
            assert!(
                class_firearms_and_crossbows(&slots(ItemSourceView::from(&item))).is_empty(),
                "{extra:?}"
            );
        }
    }
}
