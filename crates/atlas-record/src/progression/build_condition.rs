use atlas_domain::ItemChoiceRequirement;

/// Source values associated with this prerequisite. Foundry stores
/// Tsukumogami material choices as weaknesses and Swimming Animal as a roll option.
fn accepted_values(value: ItemChoiceRequirement) -> &'static [&'static str] {
    match value {
        ItemChoiceRequirement::SwimmingAnimalAquatic => &["aquatic"],
        ItemChoiceRequirement::IruxiFangs => &["fangs"],
        ItemChoiceRequirement::IruxiClaw => &["claw"],
        ItemChoiceRequirement::IruxiTail => &["tail"],
        ItemChoiceRequirement::TsukumogamiMetalOrCeramic => &["electricity", "cold"],
        ItemChoiceRequirement::WitchLivingHair => &["hair"],
    }
}

fn selector_key(value: ItemChoiceRequirement) -> &'static str {
    match value {
        ItemChoiceRequirement::SwimmingAnimalAquatic => "swimming-animal",
        ItemChoiceRequirement::IruxiFangs
        | ItemChoiceRequirement::IruxiClaw
        | ItemChoiceRequirement::IruxiTail => "iruxiArmaments",
        ItemChoiceRequirement::TsukumogamiMetalOrCeramic => "weakness",
        ItemChoiceRequirement::WitchLivingHair => "witchs-armaments",
    }
}

pub(super) fn expected_choices(
    key: &atlas_domain::RecordKey,
    item: crate::source_record::ItemSourceView<'_>,
) -> &'static [ItemChoiceRequirement] {
    use atlas_foundry_model::generated::FeatSystemSourceCategory;
    match (key.pack().as_str(), key.id().as_str()) {
        ("heritages", "nlhVoQDfLKYM3j1l") => &[ItemChoiceRequirement::SwimmingAnimalAquatic],
        ("feats-srd", "VatkAzfBYjA6z6OP") => &[
            ItemChoiceRequirement::IruxiFangs,
            ItemChoiceRequirement::IruxiClaw,
            ItemChoiceRequirement::IruxiTail,
        ],
        ("heritages", "cKgxEWnRVazFPi3M") => &[ItemChoiceRequirement::TsukumogamiMetalOrCeramic],
        ("feats-srd", "XHaxSBOaFMnBbBKt")
            if matches!(item, crate::source_record::ItemSourceView::FeatSource(feat)
                    if feat.system.as_value().and_then(|system| system.category.as_value())
                        == Some(&FeatSystemSourceCategory::Class)) =>
        {
            &[ItemChoiceRequirement::WitchLivingHair]
        }
        _ => &[],
    }
}

pub(super) fn declared_choices(
    evidence: &super::RuleInputs<'_>,
    expected: &[ItemChoiceRequirement],
) -> Vec<ItemChoiceRequirement> {
    use atlas_foundry_model::generated::{
        PredicateStatement, SourceFromSchemaChoiceSetSchemaChoices as Choices,
        StringOrNumberOrObject, WeaponSystemSourceCategory,
    };
    use atlas_foundry_model::{RuleSource, SourcePresence};

    let rules = &evidence.slots;
    expected.iter().copied().filter(|expected| {
            if *expected == ItemChoiceRequirement::WitchLivingHair
                && !rules.iter().flatten().any(|rule| {
                    matches!(rule, RuleSource::Strike(strike)
                        if strike.category.as_value() == Some(&WeaponSystemSourceCategory::Unarmed)
                            && crate::source_record::class_choices::unconditional(
                                &strike.ignored,
                                &SourcePresence::Missing,
                                &strike.requires_equipped,
                                &strike.requires_investment,
                            )
                            && matches!(strike.predicate.as_value().map(Vec::as_slice),
                                Some([PredicateStatement::String(option)]) if option == "witchs-armaments:hair"))
                })
            {
                return false;
            }
            let mut matching = rules.iter().flatten().filter_map(|rule| {
                let RuleSource::ChoiceSet(choice) = rule else { return None };
                if !crate::source_record::class_choices::pending_choice(choice) {
                    return None;
                }
                let selector = if matches!(expected, ItemChoiceRequirement::SwimmingAnimalAquatic | ItemChoiceRequirement::WitchLivingHair) {
                    choice.roll_option.as_value()
                } else {
                    let flag = choice.flag.as_value()?;
                    evidence.pending(flag)?;
                    Some(flag)
                };
                (selector.is_some_and(|selector| selector == selector_key(*expected))).then_some(choice)
            });
            let Some(choice) = matching.next() else { return false };
            let Some(Choices::Array(options)) = choice.choices.as_value() else { return false };
            matching.next().is_none() && accepted_values(*expected).iter().all(|expected| {
                options.iter().filter(|option| {
                    matches!(option.value.as_value(), Some(StringOrNumberOrObject::String(value)) if value == expected)
                }).count() == 1
            })
        }).collect()
}
