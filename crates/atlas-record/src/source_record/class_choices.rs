//! Bounded source patterns used in a class reference, without applying rules to an actor.
use super::{
    ItemSourceView,
    kind_query::{choice_skill, skill_binding},
};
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

pub(crate) fn rules(item: ItemSourceView<'_>) -> Option<Vec<RuleSource>> {
    let retained = item.rules().value()?;
    retained
        .iter()
        .enumerate()
        .map(|(index, rule)| {
            rule.interpret(SourceContext::new(
                "class reference",
                "checked item",
                format!("$.system.rules[{index}]"),
            ))
            .ok()
        })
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
    class_option_selector(item).map(|(_, tag)| tag)
}

pub fn class_option_selector(item: ItemSourceView<'_>) -> Option<(usize, String)> {
    use SourceFromSchemaChoiceSetSchemaChoices::ChoiceSetPackQuery;
    let rules = rules(item)?;
    let mut choices = rules.iter().enumerate().filter_map(|(index, rule)| {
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
            choice.flag.as_value()?,
            tag.strip_prefix("item:tag:")?,
        ))
    });
    let (index, flag, tag) = choices.next()?;
    if choices.next().is_some() {
        return None;
    }
    (selected_grant(&rules, flag)).then(|| (index, tag.to_owned()))
}

pub(crate) fn selected_grant(rules: &[RuleSource], flag: &str) -> bool {
    let selected = format!("{{item|flags.system.rulesSelections.{flag}}}");
    rules.iter().filter(|rule| {
        matches!(rule, RuleSource::GrantItem(grant)
            if grant.uuid.as_value() == Some(&selected)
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

/// A literal starting skill prompt must drive a corresponding rank write.
pub fn class_skill_choice(item: ItemSourceView<'_>) -> Option<Vec<String>> {
    let rules = rules(item)?;
    let mut prompts=rules.iter().enumerate().filter_map(|(index,rule)|{
        let RuleSource::ActiveEffectLike(effect)=rule else{return None};
        let (flag,false)=skill_binding(effect.path.as_value()?)? else{return None};
        if !unconditional(&effect.ignored,&effect.predicate,&effect.requires_equipped,&effect.requires_investment)
            || !matches!(effect.phase,SourcePresence::Missing|SourcePresence::Value(SourceFromSchemaAELikeSchemaPhase::ApplyAEs))
            || effect.mode.as_value()!=Some(&SourceFromSchemaAELikeSchemaMode::Upgrade)
            || matches!(effect.merge,SourcePresence::Value(true))
            || effect.spinoff.as_value().is_some_and(|s|!s.is_empty())
            || !matches!(effect.test_domains,SourcePresence::Missing)
            || !effect.additional_fields.fields().is_empty()
            || !matches!(effect.value.as_value(), Some(JSONValue::Number(value)) if value.as_u64() == Some(1)) {
            return None;
        }
        let mut writers=rules.iter().enumerate().filter_map(|(ordinal,rule)|{
            let RuleSource::ChoiceSet(choice)=rule else{return None};
            (choice.flag.as_value()?==flag).then_some((ordinal,choice))
        });
        let (producer,choice)=writers.next()?;
        if writers.next().is_some() || producer>=index || !pending_choice(choice)
            || choice.spinoff.as_value().is_some_and(|s|!s.is_empty()){return None}
        let SourceFromSchemaChoiceSetSchemaChoices::Array(options)=choice.choices.as_value()? else{return None};
        options.iter().map(|option|{
            if !matches!(option.predicate,SourcePresence::Missing){return None}
            literal_skill_option(option.value.as_value()?,false)
        }).collect::<Option<Vec<_>>>().filter(|values|!values.is_empty())
    });
    let values = prompts.next()?;
    prompts.next().is_none().then_some(values)
}

/// The simple category AND group-pair condition used by class weapon training.
pub fn class_firearms_and_crossbows(item: ItemSourceView<'_>) -> Vec<(&'static str, u64)> {
    let Some(rules) = rules(item) else {
        return vec![];
    };
    let mut result = Vec::new();
    for (token, label) in [
        ("item:category:simple", "Simple firearms and crossbows"),
        ("item:category:martial", "Martial firearms and crossbows"),
        ("item:category:advanced", "Advanced firearms and crossbows"),
    ] {
        let mut ranks = rules.iter().filter_map(|rule| {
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
    fn literal_skill_choices_require_an_open_choice_and_starting_rank_write() {
        let make_item = |token: &str, selection: serde_json::Value, phase: &str| {
            let source = json!({"type":"class","system":{"rules":[
                {"key":"ChoiceSet","flag":"selectSkill","choices":[{"label":"Skill","value":token}],"selection":selection},
                {"key":"ActiveEffectLike","path":"system.skills.{item|flags.system.rulesSelections.selectSkill}.rank","mode":"upgrade","value":1,"phase":phase}
            ]}});
            parse_item_source_pf2e(
                SourceContext::new("classes", "fixture.json", "$"),
                source.to_string().as_bytes(),
            )
            .unwrap()
        };
        let valid = make_item("athletics", json!(null), "applyAEs");
        assert_eq!(
            class_skill_choice(ItemSourceView::from(&valid)),
            Some(vec!["athletics".into()])
        );
        for (skill, selection, phase) in [
            ("unknown", json!(null), "applyAEs"),
            ("athletics", json!("athletics"), "applyAEs"),
            ("athletics", json!(null), "beforeRoll"),
        ] {
            let item = make_item(skill, selection, phase);
            assert_eq!(
                class_skill_choice(ItemSourceView::from(&item)),
                None,
                "{skill}: {phase}"
            );
        }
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
                class_firearms_and_crossbows(ItemSourceView::from(&make_item(extra))),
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
                class_firearms_and_crossbows(ItemSourceView::from(&item)).is_empty(),
                "{extra:?}"
            );
        }
    }
}
