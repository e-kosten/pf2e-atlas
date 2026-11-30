//! Bounded source patterns used in a class reference, without applying rules to an actor.
use super::{
    ItemSourceView,
    kind_query::{choice_skill, skill_binding},
};
use atlas_foundry_model::{SourceContext, SourcePresence, generated::*};

fn unconditional(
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

fn rules(item: ItemSourceView<'_>) -> Option<Vec<RuleSource>> {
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

/// Recognizes a single other-tag choice whose selection is granted by the same feature.
pub fn class_option_tag(item: ItemSourceView<'_>) -> Option<String> {
    use SourceFromSchemaChoiceSetSchemaChoices::ChoiceSetPackQuery;
    let rules = rules(item)?;
    let mut choices = rules.iter().filter_map(|rule| {
        let RuleSource::ChoiceSet(choice) = rule else {
            return None;
        };
        if !unconditional(
            &choice.ignored,
            &choice.predicate,
            &choice.requires_equipped,
            &choice.requires_investment,
        ) || matches!(choice.actor_flag, SourcePresence::Value(true))
            || matches!(choice.allow_no_selection, SourcePresence::Value(true))
        {
            return None;
        }
        let ChoiceSetPackQuery(query) = choice.choices.as_value()? else {
            return None;
        };
        let [PredicateStatement::String(tag)] = query.filter.as_value()?.as_slice() else {
            return None;
        };
        if !matches!(query.pack, SourcePresence::Missing)
            || !matches!(query.item_type, SourcePresence::Missing)
            || matches!(query.slugs_as_values, SourcePresence::Value(true))
        {
            return None;
        }
        Some((choice.flag.as_value()?, tag.strip_prefix("item:tag:")?))
    });
    let (flag, tag) = choices.next()?;
    if choices.next().is_some() {
        return None;
    }
    let selected = format!("{{item|flags.system.rulesSelections.{flag}}}");
    let grant_count = rules.iter().filter(|rule| {
        matches!(rule, RuleSource::GrantItem(grant)
            if grant.uuid.as_value() == Some(&selected)
            && matches!(grant.alterations, SourcePresence::Missing)
            && matches!(grant.preselect_choices, SourcePresence::Missing)
            && unconditional(&grant.ignored, &grant.predicate, &grant.requires_equipped, &grant.requires_investment))
    }).count();
    (grant_count == 1).then(|| tag.to_owned())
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

/// A literal starting skill prompt must drive a corresponding rank write.
pub fn class_skill_choice(item: ItemSourceView<'_>) -> Option<Vec<String>> {
    let rules = rules(item)?;
    let mut prompts = rules.iter().filter_map(|rule| {
        let RuleSource::ChoiceSet(choice) = rule else { return None };
        if !unconditional(&choice.ignored, &choice.predicate, &choice.requires_equipped, &choice.requires_investment)
            || matches!(choice.actor_flag, SourcePresence::Value(true))
            || matches!(choice.allow_no_selection, SourcePresence::Value(true))
        {
            return None;
        }
        let SourceFromSchemaChoiceSetSchemaChoices::Array(options) = choice.choices.as_value()? else { return None };
        let flag = choice.flag.as_value()?;
        if !rules.iter().any(|rule| matches!(rule, RuleSource::ActiveEffectLike(effect)
            if effect.path.as_value().and_then(|path| skill_binding(path)) == Some((flag.as_str(), false))
            && unconditional(&effect.ignored, &effect.predicate, &effect.requires_equipped, &effect.requires_investment)
            && effect.mode.as_value() == Some(&SourceFromSchemaAELikeSchemaMode::Upgrade)
            && matches!(effect.value.as_value(), Some(JSONValue::Number(value)) if value.as_u64() == Some(1))))
        {
            return None;
        }
        options.iter().map(|option| {
            if !matches!(option.predicate, SourcePresence::Missing) {
                return None;
            }
            let value = option.value.as_value()?;
            choice_skill(value, false)?;
            let StringOrNumberOrObject::String(value) = value else { return None };
            Some(value.to_owned())
        }).collect::<Option<Vec<_>>>().filter(|values| !values.is_empty())
    });
    let options = prompts.next()?;
    prompts.next().is_none().then_some(options)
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
            ) {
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
    fn choice_tag_requires_the_grant_to_follow_the_selected_option() {
        let make_item = |flag: &str| {
            let source = json!({"type":"feat","system":{"rules":[
                {"key":"ChoiceSet","flag":"example","choices":{"filter":["item:tag:example-options"]}},
                {"key":"GrantItem","uuid":format!("{{item|flags.system.rulesSelections.{flag}}}")}
            ]}});
            parse_item_source_pf2e(
                SourceContext::new("classfeatures", "fixture.json", "$"),
                source.to_string().as_bytes(),
            )
            .unwrap()
        };
        assert_eq!(
            class_option_tag(ItemSourceView::from(&make_item("example"))).as_deref(),
            Some("example-options")
        );
        assert_eq!(
            class_option_tag(ItemSourceView::from(&make_item("other"))),
            None
        );
    }

    #[test]
    fn literal_skill_choices_require_canonical_skills_and_their_rank_write() {
        let make_item = |token: &str| {
            let source = json!({"type":"class","system":{"rules":[
                {"key":"ChoiceSet","flag":"selectSkill","choices":[{"label":"Skill","value":token}]},
                {"key":"ActiveEffectLike","path":"system.skills.{item|flags.system.rulesSelections.selectSkill}.rank","mode":"upgrade","value":1}
            ]}});
            parse_item_source_pf2e(
                SourceContext::new("classes", "fixture.json", "$"),
                source.to_string().as_bytes(),
            )
            .unwrap()
        };
        assert_eq!(
            class_skill_choice(ItemSourceView::from(&make_item("athletics"))),
            Some(vec!["athletics".into()])
        );
        assert_eq!(
            class_skill_choice(ItemSourceView::from(&make_item("unknown"))),
            None
        );
    }
}
