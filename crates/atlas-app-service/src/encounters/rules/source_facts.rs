//! Adapt checked record facts without interpreting raw source or display text.
use super::super::stat_block::StatBlockView;
use super::senses::{Precision, SenseFacts};
use atlas_app_model::EncounterSenseView;
use atlas_foundry_model::generated::{
    FeatSystemSourceSubfeaturesSourceFromSchemaSensesPartialBloodsenseSourceFromSchemaAcuity as Acuity,
    SenseConstructorParamsType as SenseType,
};
use atlas_record::source_record::{SourceBackedRecord, SourceFieldView, SourceQueryView};

pub(in crate::encounters) fn adapt_senses(block: &mut StatBlockView, record: &SourceBackedRecord) {
    let actor = SourceQueryView::new(record.source(), record.key().pack().as_str(), "").actor();
    // Vision is an explicit independent source fact; never synthesize it from a name.
    if let Some(vision) = actor.vision().value() {
        block.sense_facts.push(SenseFacts {
            visual: true,
            auditory: false,
            precision: Some(Precision::Precise),
            range_feet: None,
            available: Some(vision),
        });
        block.senses.push(EncounterSenseView {
            sense_type: atlas_app_model::ReferenceValueView {
                value: "vision".into(),
                label: "Vision".into(),
                help: None,
            },
            precision: Some("precise".into()),
            range_feet: None,
            available: Some(vision),
            perception: None,
            reason: None,
        });
    }
    if let Some(senses) = actor.senses().value() {
        block.senses_known = true;
        for sense in senses {
            let kind = SourceFieldView::from(&sense.r#type).value().map(|v| {
                match v {
                    SenseType::Bloodsense => "bloodsense",
                    SenseType::Darkvision => "darkvision",
                    SenseType::Echolocation => "echolocation",
                    SenseType::ElectromagneticSense => "electromagnetic-sense",
                    SenseType::GreaterDarkvision => "greater-darkvision",
                    SenseType::InfraredVision => "infrared-vision",
                    SenseType::Lifesense => "lifesense",
                    SenseType::LowLightVision => "low-light-vision",
                    SenseType::Magicsense => "magicsense",
                    SenseType::MotionSense => "motion-sense",
                    SenseType::Scent => "scent",
                    SenseType::SeeInvisibility => "see-invisibility",
                    SenseType::Spiritsense => "spiritsense",
                    SenseType::Thoughtsense => "thoughtsense",
                    SenseType::Tremorsense => "tremorsense",
                    SenseType::Truesight => "truesight",
                    SenseType::Wavesense => "wavesense",
                }
                .to_owned()
            });
            let Some(kind) = kind else {
                continue;
            };
            let typed_precision = SourceFieldView::from(&sense.r#type)
                .value()
                .and_then(|kind| effective_precision(*kind, SourceFieldView::from(&sense.acuity)));
            let precision = typed_precision.map(|precision| {
                match precision {
                    Precision::Precise => "precise",
                    Precision::Imprecise => "imprecise",
                    Precision::Vague => "vague",
                }
                .to_owned()
            });
            let range = SourceFieldView::from(&sense.range).value().cloned();
            let visual = SourceFieldView::from(&sense.r#type)
                .value()
                .is_some_and(|kind| is_visual(*kind));
            let available = if visual {
                actor.vision().value()
            } else {
                Some(true)
            };
            block.sense_facts.push(SenseFacts {
                visual,
                auditory: SourceFieldView::from(&sense.r#type)
                    .value()
                    .is_some_and(|kind| *kind == SenseType::Echolocation),
                precision: typed_precision,
                range_feet: range.as_ref().and_then(|n| n.as_f64()),
                available,
            });
            block.senses.push(EncounterSenseView {
                sense_type: kind.into(),
                precision,
                range_feet: range,
                available,
                perception: None,
                reason: None,
            });
        }
    }
}

/// Classify checked sense identity, independently of its presentation label.
fn is_visual(kind: SenseType) -> bool {
    matches!(
        kind,
        SenseType::Darkvision
            | SenseType::GreaterDarkvision
            | SenseType::InfraredVision
            | SenseType::LowLightVision
            | SenseType::SeeInvisibility
            | SenseType::Truesight
    )
}

/// Pinned Sense.defineSchema defaults omitted acuity to precise; constructor applies
/// mandatory acuities. Rejected/null authored values stay unknown.
fn effective_precision(kind: SenseType, acuity: SourceFieldView<'_, &Acuity>) -> Option<Precision> {
    let value = match acuity {
        SourceFieldView::Missing => Precision::Precise,
        SourceFieldView::Value(Acuity::Precise) => Precision::Precise,
        SourceFieldView::Value(Acuity::Imprecise) => Precision::Imprecise,
        SourceFieldView::Value(Acuity::Vague) => Precision::Vague,
        _ => return None,
    };
    if is_visual(kind) || kind == SenseType::Echolocation {
        Some(Precision::Precise)
    } else {
        Some(value)
    }
}

pub(in crate::encounters) fn authored_stat_baseline(
    record: &SourceBackedRecord,
    fingerprint: &str,
    selection: Option<(
        &[atlas_domain::OwnedContentLocator],
        &atlas_foundry_model::generated::SpellSource,
    )>,
) -> Option<StatBlockView> {
    use super::super::stat_block::*;
    use atlas_foundry_model::generated::ActorSourcePF2e;
    use atlas_record::source_record::{ActorSave, SourceNodeView};
    let query = SourceQueryView::new(record.source(), record.key().pack().as_str(), "");
    if !matches!(query.source, SourceNodeView::Actor(_)) {
        return None;
    }
    #[cfg(test)]
    super::super::mechanics::record_baseline();
    let actor = query.actor();
    let is_npc = matches!(
        query.source,
        SourceNodeView::Actor(ActorSourcePF2e::NPCSource(_))
    );
    let is_hazard = matches!(
        query.source,
        SourceNodeView::Actor(ActorSourcePF2e::HazardSource(_))
    );
    let mut block = StatBlockView {
        source_conditions: Default::default(),
        level: actor.level().value().cloned(),
        adjusted_level: actor.level().value().cloned(),
        values: vec![],
        replacements: vec![],
        unresolved_stats: vec![],
        senses: vec![],
        senses_known: false,
        sense_facts: vec![],
        contextual_armor_class: vec![],
        speeds: vec![],
        action_budget: None,
        activities: vec![],
        condition_guidance: vec![],
        casting_guidance: None,
    };
    let mut push = |target: StatisticTarget,
                    label: String,
                    ability: Option<Ability>,
                    number: Option<&serde_json::Number>| {
        if let Some(number) = number {
            block.values.push(StatValueView {
                notes: vec![],
                target,
                label,
                ability,
                base_value: number.clone(),
                adjusted_value: number.clone(),
                modifiers: vec![],
                suppressed_modifiers: vec![],
            });
        }
    };
    push(
        StatisticTarget::ArmorClass,
        "AC".into(),
        Some(Ability::Dexterity),
        actor.armor_class().value(),
    );
    push(
        StatisticTarget::HitPointMaximum,
        "Maximum HP".into(),
        None,
        actor.hp_maximum().value(),
    );
    push(
        StatisticTarget::Perception,
        "Perception".into(),
        Some(Ability::Wisdom),
        actor.perception().value(),
    );
    for (key, save, save_kind, ability) in [
        (
            "fortitude",
            ActorSave::Fortitude,
            StatisticSave::Fortitude,
            Ability::Constitution,
        ),
        (
            "reflex",
            ActorSave::Reflex,
            StatisticSave::Reflex,
            Ability::Dexterity,
        ),
        (
            "will",
            ActorSave::Will,
            StatisticSave::Will,
            Ability::Wisdom,
        ),
    ] {
        push(
            StatisticTarget::Save(save_kind),
            key.into(),
            Some(ability),
            actor.save(save).value(),
        );
    }
    push(
        StatisticTarget::HazardStealth,
        "Stealth".into(),
        Some(Ability::Dexterity),
        actor.hazard_stealth().value(),
    );
    push(
        StatisticTarget::Hardness,
        "Hardness".into(),
        None,
        actor
            .hazard_hardness()
            .value()
            .or_else(|| actor.creature_hardness().value()),
    );
    actor.visit_abilities(|key, value| {
        if let Some(ability) = Ability::from_key(key) {
            push(
                StatisticTarget::Ability(ability),
                key.to_uppercase(),
                Some(ability),
                value.value(),
            );
        }
    });
    actor.visit_skills(|key, value| {
        push(
            StatisticTarget::Skill(key.into()),
            key.into(),
            skill_ability(key),
            value.and_then(|value| (&value.base).into()).value(),
        )
    });
    if let Some(speed) = actor.land_speed().value() {
        block.speeds.push(speed_fact("land", speed));
    }
    if let Some(speeds) = actor.speeds().value() {
        for speed in speeds.iter() {
            if let (Some(kind), Some(number)) = (speed.speed_type().value(), speed.value().value())
            {
                let key = match kind {
                    atlas_foundry_model::generated::LabeledSpeedType::Burrow => "burrow",
                    atlas_foundry_model::generated::LabeledSpeedType::Climb => "climb",
                    atlas_foundry_model::generated::LabeledSpeedType::Fly => "fly",
                    atlas_foundry_model::generated::LabeledSpeedType::Swim => "swim",
                };
                block.speeds.push(speed_fact(key, number));
            }
        }
    }
    // Exact embedded identities and source generation are attribution, not arithmetic input.
    let mut entries = std::collections::BTreeMap::new();
    record.visit_immediate_actor_items(|_, _, item| {
        if let atlas_record::source_record::ItemSourceView::SpellcastingEntrySource(entry) = item
            && let Some(id) = SourceFieldView::from(&entry._id).value()
        {
            entries
                .entry(id.as_str())
                .and_modify(|entry| *entry = None)
                .or_insert(Some(item));
        }
    });
    let mut activity_index = 0;
    record.visit_immediate_actor_items(|_, owner, item| {
        use atlas_record::source_record::{ItemSourceView, SourceNodeView};
        let spell_rank_basis = match item {
            ItemSourceView::SpellSource(source) if is_npc => Some(
                crate::presentation::spell_context::rank_basis(record, source, true),
            ),
            _ => None,
        };
        let item = match (item, selection) {
            (ItemSourceView::SpellSource(_), Some((owners, spell)))
                if owners == std::slice::from_ref(owner) =>
            {
                ItemSourceView::SpellSource(spell)
            }
            _ => item,
        };
        let node = SourceNodeView::Item(item);
        let index = activity_index;
        activity_index += 1;
        if let Some(number) = item.lore_modifier().value() {
            block.values.push(StatValueView {
                notes: vec![],
                target: StatisticTarget::Skill(format!("lore.{index}")),
                label: node.name().value().cloned().unwrap_or_default(),
                ability: Some(Ability::Intelligence),
                base_value: number.clone(),
                adjusted_value: number.clone(),
                modifiers: vec![],
                suppressed_modifiers: vec![],
            });
        }
        let kind = match item {
            ItemSourceView::MeleeSource(_) => MechanicActivityKindView::Strike,
            ItemSourceView::SpellSource(_) => MechanicActivityKindView::Spell,
            ItemSourceView::SpellcastingEntrySource(_) => MechanicActivityKindView::CastingEntry,
            _ => MechanicActivityKindView::Other,
        };
        let owners = vec![owner.clone()];
        let navigation = atlas_app_model::RecordNavigationView {
            spell_rank: None,
            record_key: record.key().to_string(),
            source_fingerprint: crate::projection::navigation_fingerprint(&owners, fingerprint),
            owners,
            field: None,
            passage: None,
        };
        let traits = SourceQueryView {
            source: node,
            pack_id: "",
            pack_label: "",
        }
        .traits()
        .value()
        .map(<[String]>::to_vec);
        let ranged = match item {
            ItemSourceView::MeleeSource(source) => {
                match SourceFieldView::from(&source.system).and_then(|s| (&s.range).into()) {
                    SourceFieldView::Value(_) => Some(true),
                    SourceFieldView::Null | SourceFieldView::Missing => Some(false),
                    _ => None,
                }
            }
            _ => None,
        };
        let (attack_ability, damage_ability) = if is_hazard {
            (AbilityDomain::Absent, AbilityDomain::Absent)
        } else {
            strike_abilities(ranged, traits.as_deref())
        };
        let entry = match item {
            ItemSourceView::SpellcastingEntrySource(_) => Some(item),
            ItemSourceView::SpellSource(source) => SourceFieldView::from(&source.system)
                .and_then(|s| (&s.location).into())
                .and_then(|l| (&l.value).into())
                .value()
                .and_then(|id| entries.get(id.as_str()))
                .and_then(|entry| *entry),
            _ => None,
        };
        let casting_ability = entry.and_then(|entry| casting_ability(entry, is_npc));
        let attack = entry
            .and_then(|entry| match entry {
                ItemSourceView::SpellcastingEntrySource(source) => {
                    SourceFieldView::from(&source.system)
                        .and_then(|s| (&s.spelldc).into())
                        .and_then(|s| (&s.value).into())
                        .value()
                }
                _ => None,
            })
            .or_else(|| item.melee_attack().value());
        let dc = entry.and_then(|entry| match entry {
            ItemSourceView::SpellcastingEntrySource(source) => {
                SourceFieldView::from(&source.system)
                    .and_then(|s| (&s.spelldc).into())
                    .and_then(|s| (&s.dc).into())
                    .value()
            }
            _ => None,
        });
        let mut activity = MechanicActivityView {
            attack_unavailable: vec![],
            dc_unavailable: vec![],
            traits_known: traits.is_some(),
            is_ranged: ranged,
            activity_id: node.id().value().cloned().unwrap_or_default(),
            label: node.name().value().cloned().unwrap_or_default(),
            kind,
            traits: traits.unwrap_or_default(),
            navigation,
            notes: vec![],
            rolls: vec![],
            damage: vec![],
            attack_ability: if kind == MechanicActivityKindView::Strike {
                attack_ability
            } else {
                casting_ability.into()
            },
            difficulty_class: dc.map(|n| StatValueView {
                notes: vec![],
                target: StatisticTarget::SpellDc,
                label: "Spell DC".into(),
                ability: casting_ability,
                base_value: n.clone(),
                adjusted_value: n.clone(),
                modifiers: vec![],
                suppressed_modifiers: vec![],
            }),
            spell_usage: spell_usage(item),
            spell_rank_basis,
        };
        if let Some(number) = attack {
            activity.rolls.push(ActivityRollView {
                roll_id: "attack".into(),
                label: "Attack".into(),
                base_value: number.clone(),
                adjusted_value: number.clone(),
                surface: ActivityRollSurfaceView::AttackRoll,
                modifiers: vec![],
                suppressed_modifiers: vec![],
            });
        }
        if let Some(damage) = item.melee_damage().value() {
            let mut primary_seen = false;
            for (source_ordinal, (id, damage)) in damage.entries.iter().enumerate() {
                let category = strike_damage_category(damage);
                let ability = if primary_seen || category.is_ok_and(|category| category.is_some()) {
                    AbilityDomain::Absent
                } else {
                    primary_seen = true;
                    if category.is_err() && damage_ability != AbilityDomain::Absent {
                        AbilityDomain::Unknown
                    } else {
                        damage_ability
                    }
                };
                let Some(formula) = SourceFieldView::from(&damage.damage).value() else {
                    continue;
                };
                if formula.trim().is_empty() {
                    continue;
                }
                let damage_type = SourceFieldView::from(&damage.damage_type).value().copied();
                activity.damage.push(DamageExpressionView {
                    ability,
                    unavailable_reason: None,
                    source_ordinal,
                    damage_id: id.clone(),
                    label: None,
                    formula: formula.clone(),
                    adjusted_formula: None,
                    damage_type: damage_type
                        .map(atlas_foundry_model::generated::ModularConfigDamageType::as_str)
                        .map(str::to_owned),
                    category: category.ok().flatten().map(str::to_owned),
                    effect_kind: DamageEffectKindView::Damage,
                    modifiers: vec![],
                    suppressed_modifiers: vec![],
                });
            }
        }
        if let Some(damage) = item.spell_damage().value() {
            for (source_ordinal, (id, damage)) in damage.entries.iter().enumerate() {
                let Some(formula) = SourceFieldView::from(&damage.formula).value() else {
                    continue;
                };
                let kinds = match SourceFieldView::from(&damage.kinds) {
                    SourceFieldView::Missing => {
                        Some(&[atlas_foundry_model::generated::DamageKind::Damage][..])
                    }
                    SourceFieldView::Value(kinds) if kinds.is_empty() => {
                        Some(&[atlas_foundry_model::generated::DamageKind::Damage][..])
                    }
                    SourceFieldView::Value(kinds) => Some(kinds.as_slice()),
                    _ => None,
                };
                let effect_kind = match kinds {
                    Some([atlas_foundry_model::generated::DamageKind::Damage]) => {
                        DamageEffectKindView::Damage
                    }
                    Some([atlas_foundry_model::generated::DamageKind::Healing]) => {
                        DamageEffectKindView::Healing
                    }
                    Some(kinds) if kinds.len() > 1 => DamageEffectKindView::Mixed,
                    _ => DamageEffectKindView::Unknown,
                };
                let category = SourceFieldView::from(&damage.category)
                    .value()
                    .and_then(|category| match category {
                        atlas_foundry_model::generated::SpellDamageSourceCategory::Empty => None,
                        atlas_foundry_model::generated::SpellDamageSourceCategory::Persistent => {
                            Some("persistent")
                        }
                        atlas_foundry_model::generated::SpellDamageSourceCategory::Precision => {
                            Some("precision")
                        }
                        atlas_foundry_model::generated::SpellDamageSourceCategory::Splash => {
                            Some("splash")
                        }
                    })
                    .map(str::to_owned);
                let apply_ability = match SourceFieldView::from(&damage.apply_mod) {
                    SourceFieldView::Missing => Some(false),
                    SourceFieldView::Value(value) => Some(*value),
                    _ => None,
                };
                let ability = apply_ability.filter(|value| *value).and(casting_ability);
                let ability_value = ability.and_then(|ability| {
                    block
                        .values
                        .iter()
                        .find(|value| value.target == StatisticTarget::Ability(ability))
                        .and_then(|value| value.base_value.as_i64())
                });
                let unavailable_reason = match (apply_ability, ability_value) {
                    (None, _) => Some("Spell damage modifier is unavailable.".into()),
                    (Some(true), None) => {
                        Some("Spellcasting ability modifier is unavailable.".into())
                    }
                    _ => None,
                };
                let ability_modifiers = ability_value
                    .map(|value| super::modifiers::Modifier {
                        source: "spellcasting-ability".into(),
                        label: "Spellcasting ability".into(),
                        modifier_type: super::modifiers::ModifierType::Adjustment,
                        value,
                    })
                    .into_iter()
                    .collect();
                activity.damage.push(DamageExpressionView {
                    ability: AbilityDomain::Absent,
                    unavailable_reason,
                    source_ordinal,
                    damage_id: id.clone(),
                    label: None,
                    formula: formula.clone(),
                    adjusted_formula: None,
                    damage_type: SourceFieldView::from(&damage.r#type)
                        .value()
                        .copied()
                        .map(atlas_foundry_model::generated::ModularConfigDamageType::as_str)
                        .map(str::to_owned),
                    category,
                    effect_kind,
                    modifiers: ability_modifiers,
                    suppressed_modifiers: vec![],
                });
            }
        }

        block.activities.push(activity);
    });
    adapt_senses(&mut block, record);
    Some(block)
}

fn speed_fact(
    kind: &str,
    number: &serde_json::Number,
) -> super::super::stat_block::MovementSpeedView {
    super::super::stat_block::MovementSpeedView {
        movement_type: kind.into(),
        label: kind.into(),
        base_value_feet: number.clone(),
        adjusted_value_feet: number.clone(),
        modifiers: vec![],
        suppressed_modifiers: vec![],
        notes: vec![],
    }
}
fn skill_ability(key: &str) -> Option<super::super::stat_block::Ability> {
    use super::super::stat_block::Ability::*;
    match key {
        "acrobatics" | "stealth" | "thievery" => Some(Dexterity),
        "athletics" => Some(Strength),
        "arcana" | "crafting" | "occultism" | "society" => Some(Intelligence),
        "medicine" | "nature" | "religion" | "survival" => Some(Wisdom),
        "deception" | "diplomacy" | "intimidation" | "performance" => Some(Charisma),
        _ => None,
    }
}
fn strike_damage_category(
    damage: &atlas_foundry_model::generated::MeleeSystemSourceDamageRollsEntrySourceFromSchema,
) -> Result<Option<&'static str>, ()> {
    use atlas_foundry_model::generated::{ModularConfigDamageType, RawModifierDamageCategory};
    let damage_type = SourceFieldView::from(&damage.damage_type);
    if damage_type.value() == Some(&ModularConfigDamageType::Bleed) {
        return Ok(Some("persistent"));
    }
    match SourceFieldView::from(&damage.category) {
        SourceFieldView::Value(category) => Ok(Some(match category {
            RawModifierDamageCategory::Persistent => "persistent",
            RawModifierDamageCategory::Precision => "precision",
            RawModifierDamageCategory::Splash => "splash",
        })),
        SourceFieldView::Missing | SourceFieldView::Null if damage_type.value().is_some() => {
            Ok(None)
        }
        _ => Err(()),
    }
}

fn strike_abilities(
    ranged: Option<bool>,
    traits: Option<&[String]>,
) -> (
    super::super::stat_block::AbilityDomain,
    super::super::stat_block::AbilityDomain,
) {
    use super::super::stat_block::{Ability, AbilityDomain};
    let (Some(ranged), Some(traits)) = (ranged, traits) else {
        return (AbilityDomain::Unknown, AbilityDomain::Unknown);
    };
    let has = |needle: &str| traits.iter().any(|trait_| trait_ == needle);
    let attack = if (ranged && !has("brutal")) || (!ranged && has("finesse")) {
        Ability::Dexterity
    } else {
        Ability::Strength
    };
    let damage = if !ranged
        || has("propulsive")
        || (traits.iter().any(|trait_| trait_.starts_with("thrown-")) && !has("splash"))
    {
        AbilityDomain::Known(Ability::Strength)
    } else {
        AbilityDomain::Absent
    };
    (AbilityDomain::Known(attack), damage)
}

fn casting_ability(
    item: atlas_record::source_record::ItemSourceView<'_>,
    is_npc: bool,
) -> Option<super::super::stat_block::Ability> {
    use super::super::stat_block::Ability;
    use atlas_foundry_model::generated::SpellcastingEntrySystemSourceAbilityValue as SourceAbility;
    let atlas_record::source_record::ItemSourceView::SpellcastingEntrySource(source) = item else {
        return None;
    };
    let system = SourceFieldView::from(&source.system).value()?;
    match SourceFieldView::from(&system.ability).and_then(|ability| (&ability.value).into()) {
        SourceFieldView::Missing if is_npc => Some(Ability::Charisma),
        SourceFieldView::Value(ability) => Some(match ability {
            SourceAbility::Str => Ability::Strength,
            SourceAbility::Dex => Ability::Dexterity,
            SourceAbility::Con => Ability::Constitution,
            SourceAbility::Int => Ability::Intelligence,
            SourceAbility::Wis => Ability::Wisdom,
            SourceAbility::Cha | SourceAbility::Empty => Ability::Charisma,
        }),
        _ => None,
    }
}
pub(crate) fn inline_damage_limited(
    item: atlas_record::source_record::ItemSourceView<'_>,
) -> Option<bool> {
    use super::super::stat_block::SpellUsage;
    use atlas_record::source_record::ItemSourceView;

    fn present<T>(field: SourceFieldView<'_, T>) -> Option<bool> {
        match field {
            SourceFieldView::Value(_) => Some(true),
            SourceFieldView::Missing | SourceFieldView::Null | SourceFieldView::NotApplicable => {
                Some(false)
            }
            _ => None,
        }
    }

    match item {
        ItemSourceView::AbilitySource(ability) => {
            let frequency = present(item.activity_frequency());
            let death_note = match SourceFieldView::from(&ability.system)
                .and_then(|system| (&system.death_note).into())
            {
                SourceFieldView::Value(value) => Some(*value),
                SourceFieldView::Missing | SourceFieldView::Null => Some(false),
                _ => None,
            };
            if frequency == Some(true) || death_note == Some(true) {
                Some(true)
            } else {
                Some(frequency? || death_note?)
            }
        }
        ItemSourceView::SpellSource(_) => {
            spell_usage(item).map(|usage| usage == SpellUsage::Limited)
        }
        _ => Some(false),
    }
}

fn spell_usage(
    item: atlas_record::source_record::ItemSourceView<'_>,
) -> Option<super::super::stat_block::SpellUsage> {
    use super::super::stat_block::SpellUsage;
    let atlas_record::source_record::ItemSourceView::SpellSource(source) = item else {
        return None;
    };
    let system = SourceFieldView::from(&source.system);
    let traits = system
        .and_then(|s| (&s.traits).into())
        .and_then(|t| (&t.value).into())
        .value()?;
    if traits.iter().any(|trait_| trait_ == "cantrip") {
        return Some(SpellUsage::AtWill);
    }
    match system.and_then(|s| (&s.ritual).into()) {
        SourceFieldView::Value(_) if !traits.iter().any(|trait_| trait_ == "focus") => {
            Some(SpellUsage::AtWill)
        }
        SourceFieldView::Value(_) | SourceFieldView::Null | SourceFieldView::Missing => {
            Some(SpellUsage::Limited)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
    fn permanent_scheduled_skills_keep_their_attribute_domain() {
        use crate::encounters::stat_block::Ability::{Intelligence, Wisdom};
        use atlas_domain::{
            ProficiencyRank::{Expert, Trained},
            ProficiencySubject,
        };
        use atlas_record::progression::{STANDARD_SKILLS, proficiency_evidence};
        let path = std::path::PathBuf::from(std::env::var_os("ATLAS_PF2E_SOURCE").unwrap())
            .join("packs/pf2e/heritages/shisk/lorekeeper-shisk.json");
        let item = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        let source = atlas_search::test_support::record("heritages", "Item", item).record;
        let evidence = proficiency_evidence(&source);
        assert_eq!(evidence.grants.len(), 2);
        let mut rows = Vec::new();
        for (_, rank) in evidence.grants.iter().flat_map(|g| g.rank_steps()) {
            rows.extend(rank.outcomes());
        }
        assert_eq!(rows.len(), 18);
        for (rank, level) in [(Trained, None), (Expert, Some(5))] {
            assert!(
                rows.iter().any(|r| matches!(
                    &r.effect.subject,
                    ProficiencySubject::SkillGroup {
                        group: atlas_domain::SkillGroup::AnyLore
                    }
                ) && r.effect.rank == rank
                    && r.effect.level == level),
                "missing {rank:?} Lore grant"
            );
        }
        for &skill in STANDARD_SKILLS {
            let eligible = matches!(
                skill_ability(&skill.to_ascii_lowercase()).unwrap(),
                Intelligence | Wisdom
            );
            for (rank, level) in [(Trained, None), (Expert, Some(5))] {
                assert_eq!(
                    rows.iter().any(
                        |r| matches!(&r.effect.subject, ProficiencySubject::Skill { name } if name==skill)
                            && r.effect.rank == rank
                            && r.effect.level == level
                    ),
                    eligible,
                    "{skill}"
                );
            }
        }
        assert!(
            rows.iter()
                .all(|r| r.effect.lifetime.supports_permanent_training() && r.condition.is_none())
        );
    }

    #[test]
    #[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
    fn consult_the_stars_agrees_with_standard_skill_abilities() {
        use crate::encounters::stat_block::Ability::{Charisma, Intelligence, Wisdom};
        use atlas_domain::ProficiencySubject;
        use atlas_record::progression::{STANDARD_SKILLS, proficiency_evidence};
        let path = std::path::PathBuf::from(std::env::var_os("ATLAS_PF2E_SOURCE").unwrap())
            .join("packs/pf2e/feats/ancestry/lizardfolk/level-1/consult-the-stars.json");
        let item = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        let source = atlas_search::test_support::record("feats-srd", "Item", item).record;
        let mut rows = Vec::new();
        for (_, rank) in proficiency_evidence(&source)
            .grants
            .iter()
            .flat_map(|g| g.rank_steps())
        {
            rows.extend(rank.outcomes());
        }
        assert_eq!(rows.len(), 12);
        assert!(
            rows.iter()
                .all(|r| r.effect.rank == atlas_domain::ProficiencyRank::Trained
                    && !r.effect.lifetime.supports_permanent_training())
        );
        for &skill in STANDARD_SKILLS {
            let ability = skill_ability(&skill.to_ascii_lowercase()).unwrap();
            let offered = rows
                .iter()
                .any(|r| matches!(&r.effect.subject, ProficiencySubject::Skill { name } if name == skill));
            assert_eq!(
                offered,
                matches!(ability, Charisma | Intelligence | Wisdom),
                "{skill}"
            );
        }
    }

    #[test]
    fn infrared_is_visual_but_echolocation_and_motion_sense_are_not() {
        assert!(is_visual(SenseType::InfraredVision));
        assert!(!is_visual(SenseType::Echolocation));
        assert!(!is_visual(SenseType::MotionSense));
    }
    #[test]
    fn source_acuity_defaults_and_mandatory_acuity_preserve_unknowns() {
        assert_eq!(
            effective_precision(SenseType::Darkvision, SourceFieldView::Missing),
            Some(Precision::Precise)
        );
        assert_eq!(
            effective_precision(SenseType::MotionSense, SourceFieldView::Missing),
            Some(Precision::Precise)
        );
        assert_eq!(
            effective_precision(
                SenseType::Echolocation,
                SourceFieldView::Value(&Acuity::Imprecise)
            ),
            Some(Precision::Precise)
        );
        assert_eq!(
            effective_precision(
                SenseType::MotionSense,
                SourceFieldView::Value(&Acuity::Imprecise)
            ),
            Some(Precision::Imprecise)
        );
        assert_eq!(
            effective_precision(SenseType::Darkvision, SourceFieldView::Null),
            None
        );
    }
}

/// Eligibility consumes authored facts, independently of record rendering.
pub(in crate::encounters) fn source_applicability(
    record: &SourceBackedRecord,
    hazard: bool,
) -> super::ConditionApplicabilityFacts {
    use atlas_record::source_record::ActorIwrEntry;
    let query = SourceQueryView::new(record.source(), record.key().pack().as_str(), "");
    let actor = query.actor();
    let effective = super::effective_immunities::effective_immunities(record);
    let immunities = super::ConditionImmunityFacts {
        entries: effective
            .entries
            .into_iter()
            .map(|entry| {
                let coverage = match entry.authored {
                    Some(ActorIwrEntry::Immunity(source)) => {
                        immunity_coverage(&source.exceptions, true)
                    }
                    Some(ActorIwrEntry::SchemaImmunity(source)) => {
                        immunity_coverage(&source.exceptions, false)
                    }
                    Some(_) => super::ImmunityCoverage::Unknown,
                    None => super::ImmunityCoverage::Unconditional,
                };
                super::ConditionImmunity {
                    slug: entry.kind,
                    coverage,
                }
            })
            .collect(),
        authored_complete: effective.authored_complete,
        uncertain_types: effective.uncertain_types,
        hazard_sickened: (query.source.source_type().value() == Some("hazard"))
            .then(|| super::hazard_sickened::immunity(record, actor)),
    };
    // Pinned hazard/document.ts derives BT=floor(max/2) and hasHealth=max>0.
    let maximum = hazard
        .then(|| {
            actor
                .hp_maximum()
                .value()
                .and_then(serde_json::Number::as_f64)
        })
        .flatten();
    super::ConditionApplicabilityFacts {
        immunities,
        broken_threshold_known_absent: maximum.is_some_and(|max| max <= 0.0),
        broken_threshold: maximum
            .filter(|max| *max > 0.0 && *max <= 9_007_199_254_740_991.0)
            .map(|max| serde_json::Number::from((max / 2.0).floor() as i64)),
    }
}

fn immunity_coverage<T>(
    source: &atlas_foundry_model::SourcePresence<Vec<T>>,
    optional: bool,
) -> super::ImmunityCoverage {
    use super::ImmunityCoverage;
    use atlas_foundry_model::SourcePresence;
    match source {
        // Pinned actor/data/iwr.ts defaults omitted optional exceptions with `?? []`.
        SourcePresence::Missing if optional => ImmunityCoverage::Unconditional,
        SourcePresence::Value(values) if values.is_empty() => ImmunityCoverage::Unconditional,
        SourcePresence::Value(_) => ImmunityCoverage::Conditional,
        _ => ImmunityCoverage::Unknown,
    }
}

#[cfg(test)]
mod immunity_tests {
    use super::super::ImmunityCoverage::*;
    use super::*;
    use atlas_foundry_model::SourcePresence;
    #[test]
    fn source_defaults_do_not_turn_unknown_exceptions_into_unconditional_immunity() {
        let missing: SourcePresence<Vec<String>> = SourcePresence::Missing;
        assert_eq!(immunity_coverage(&missing, true), Unconditional);
        assert_eq!(immunity_coverage(&missing, false), Unknown);
        assert_eq!(
            immunity_coverage::<String>(&SourcePresence::Null, true),
            Unknown
        );
        assert_eq!(
            immunity_coverage(&SourcePresence::Value(Vec::<String>::new()), false),
            Unconditional
        );
        assert_eq!(
            immunity_coverage(&SourcePresence::Value(vec!["critical-hits"]), true),
            Conditional
        );
    }
}

#[cfg(test)]
mod strike_default_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn omitted_melee_range_uses_the_source_default_but_invalid_range_stays_unknown() {
        for (range, expected) in [
            (None, Some(false)),
            (Some(json!(null)), Some(false)),
            (Some(json!({"increment":30,"max":null})), Some(true)),
            (Some(json!("invalid")), None),
        ] {
            let mut item = json!({"_id":"bbbbbbbbbbbbbbbb","type":"melee","name":"Claw","system":{"bonus":{"value":12},"traits":{"value":[]},"damageRolls":{"main":{"damage":"1d6+4","damageType":"slashing"}}}});
            if let Some(range) = range {
                item["system"]["range"] = range;
            }
            let source = atlas_search::test_support::record("actors","Actor",json!({"_id":"aaaaaaaaaaaaaaaa","type":"npc","name":"Range actor","system":{"details":{"level":{"value":4}},"attributes":{"adjustment":null}},"items":[item]})).record;
            let baseline = authored_stat_baseline(&source, "fixture", None).unwrap();
            let strike = &baseline.activities[0];
            assert_eq!(strike.is_ranged, expected);
            assert_eq!(
                strike.attack_ability,
                expected
                    .map(|ranged| if ranged {
                        super::super::super::stat_block::Ability::Dexterity
                    } else {
                        super::super::super::stat_block::Ability::Strength
                    })
                    .into()
            );
        }
    }
    #[test]
    fn strength_damage_uses_the_first_classifiable_ordinary_component() {
        use super::super::super::stat_block::{Ability, AbilityDomain};
        for (actor_type, first_damage, first_ability, expected, first_ordinal) in [
            (
                "npc",
                json!({"damage":"1d6","damageType":"bleed"}),
                AbilityDomain::Absent,
                AbilityDomain::Known(Ability::Strength),
                0,
            ),
            (
                "npc",
                json!({"damage":"1d6","damageType":"cold","category":"precision"}),
                AbilityDomain::Absent,
                AbilityDomain::Known(Ability::Strength),
                0,
            ),
            (
                "npc",
                json!({"damage":"1d6","damageType":"cold","category":"invalid"}),
                AbilityDomain::Unknown,
                AbilityDomain::Absent,
                0,
            ),
            (
                "npc",
                json!({"damageType":"cold"}),
                AbilityDomain::Absent,
                AbilityDomain::Absent,
                1,
            ),
            (
                "hazard",
                json!({"damage":"1d6","damageType":"bleed"}),
                AbilityDomain::Absent,
                AbilityDomain::Absent,
                0,
            ),
        ] {
            let source = atlas_search::test_support::record(
                "actors",
                "Actor",
                json!({
                    "_id":"aaaaaaaaaaaaaaaa","type":actor_type,"name":"Attacker",
                    "items":[{"_id":"bbbbbbbbbbbbbbbb","type":"melee","name":"Lash","system":{
                        "bonus":{"value":18},"traits":{"value":["finesse"]},
                        "damageRolls":{
                            "first":first_damage,
                            "second":{"damage":"2d4+9","damageType":"slashing","category":null},
                            "third":{"damage":"1d4","damageType":"cold","category":"splash"}
                        }
                    }}]
                }),
            )
            .record;
            let baseline = authored_stat_baseline(&source, "fixture", None).unwrap();
            let activity = &baseline.activities[0];
            let attack = if actor_type == "hazard" {
                AbilityDomain::Absent
            } else {
                AbilityDomain::Known(Ability::Dexterity)
            };
            assert_eq!(activity.attack_ability, attack);
            assert_eq!(activity.damage[0].source_ordinal, first_ordinal);
            assert_eq!(
                activity.damage[0].ability, first_ability,
                "{actor_type}: {first_damage}"
            );
            assert_eq!(activity.damage.last().unwrap().damage_id, "third");
            assert_eq!(
                activity
                    .damage
                    .iter()
                    .find(|d| d.damage_id == "second")
                    .unwrap()
                    .ability,
                expected
            );
            assert_eq!(
                activity.damage.last().unwrap().ability,
                AbilityDomain::Absent
            );
        }
    }
}
