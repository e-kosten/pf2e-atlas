use super::*;
use atlas_foundry_model::{
    ActorSourcePF2e,
    generated::{
        ActorAttributesSourceImmunitiesEntryImmunitySourceExceptionsEntryIWRException as ImmunityQualifier,
        ResistanceSourceDoubleVsEntryIWRException as ResistanceQualifier,
        WeaknessSourceExceptionsEntryIWRException as WeaknessQualifier,
    },
};
use atlas_record::source_record::{
    ActorIwrEntry, ActorIwrKind, ActorIwrType, ActorQueryView, ActorSave,
};

#[cfg(test)]
thread_local! {
    static AUTHORED_PROJECTIONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}
#[cfg(test)]
pub(crate) fn authored_projection_count(reset: bool) -> usize {
    AUTHORED_PROJECTIONS.with(|count| if reset { count.replace(0) } else { count.get() })
}

fn authored_movement(actor: ActorQueryView<'_>) -> FactView<Vec<ActorMovementView>> {
    fact(actor.speeds().map(|speeds| {
        speeds
            .iter()
            .map(|speed| ActorMovementView {
                movement_type: identifier(speed.speed_type()),
                feet: number(speed.value()),
            })
            .collect()
    }))
}

pub(crate) fn table_creature_facts(node: SourceNodeView<'_>) -> SearchTableFacts {
    let actor = ActorQueryView { source: node };
    SearchTableFacts::Creatures {
        size: reference_size(actor.size()),
        armor_class: number(actor.armor_class()),
        hit_points: number(actor.hp_maximum()),
        saves: Box::new(ActorSavesView {
            fortitude: number(actor.save(ActorSave::Fortitude)),
            reflex: number(actor.save(ActorSave::Reflex)),
            will: number(actor.save(ActorSave::Will)),
        }),
        land_speed: number(actor.land_speed()),
        movement: authored_movement(actor),
    }
}

pub(crate) fn authored_actor(
    record: &SourceBackedRecord,
    node: SourceNodeView<'_>,
    fingerprint: &str,
    sections: Option<&[RecordReadSection]>,
) -> ActorPresentationView {
    #[cfg(test)]
    AUTHORED_PROJECTIONS.with(|count| count.set(count.get() + 1));
    let a = SourceQueryView {
        source: node,
        pack_id: record.key().pack().as_str(),
        pack_label: "",
    }
    .actor();
    let save_fact = |save| {
        number(match node {
            SourceNodeView::Actor(ActorSourcePF2e::HazardSource(source)) => {
                hazard_save(source, save)
            }
            _ => a.save(save),
        })
    };
    let full = sections.is_none();
    let defenses = sections.is_none_or(|s| s.contains(&RecordReadSection::Defenses));
    let mut abilities = vec![];
    let mut skills = vec![];
    if full {
        a.visit_abilities(|key, v| {
            abilities.push(ActorModifierView {
                help: None,
                key: key.into(),
                label: key.to_uppercase(),
                modifier: number(v),
            })
        });
        a.visit_skills(|key, v| {
            if matches!(v, SourceFieldView::Missing) {
                return;
            }
            skills.push(ActorSkillView {
                help: None,
                key: key.into(),
                label: key.into(),
                modifier: number(v.and_then(|s| (&s.base).into())),
                note: text(v.and_then(|s| (&s.note).into())),
                conditional: fact(v.and_then(|s| (&s.special).into()).map(|entries| {
                    entries
                        .iter()
                        .map(|e| ConditionalSkillView {
                            qualification: super::skill_qualification::project(
                                (&e.predicate).into(),
                            ),
                            label: text((&e.label).into()),
                            modifier: number((&e.base).into()),
                        })
                        .collect()
                })),
            });
        });
    }
    let movement = if full {
        authored_movement(a)
    } else {
        fact(a.speeds().map(|_| vec![]))
    };
    let (senses, perception_details, language_details) = match node {
        SourceNodeView::Actor(ActorSourcePF2e::NPCSource(s)) if full => {
            let sys = SourceFieldView::from(&s.system);
            let p = sys.and_then(|s| (&s.perception).into());
            let l = sys
                .and_then(|s| (&s.details).into())
                .and_then(|d| (&d.languages).into());
            (
                fact(p.and_then(|p| (&p.senses).into()).map(|s| {
                    s.iter()
                        .map(|s| ActorSenseView {
                            sense: reference_identifier((&s.r#type).into()),
                            acuity: identifier((&s.acuity).into()),
                            range_feet: number((&s.range).into()),
                        })
                        .collect()
                })),
                text(p.and_then(|p| (&p.details).into())),
                text(l.and_then(|l| (&l.details).into())),
            )
        }
        _ => (unavailable(), unavailable(), unavailable()),
    };
    ActorPresentationView {
        size: if full {
            reference_size(a.size())
        } else {
            unavailable()
        },
        hardness: number(a.creature_hardness()),
        ritual_difficulty_class: number(a.ritual_difficulty_class()),
        recall_knowledge: None,
        defense_notes: ActorDefenseNotesView {
            armor_class: fact(a.armor_class_details().map(str::to_owned)),
            hit_points: fact(a.hit_point_details().map(str::to_owned)),
            all_saves: fact(a.general_save_details().map(str::to_owned)),
            fortitude: fact(a.save_details(ActorSave::Fortitude).map(str::to_owned)),
            reflex: fact(a.save_details(ActorSave::Reflex).map(str::to_owned)),
            will: fact(a.save_details(ActorSave::Will).map(str::to_owned)),
        },
        level: number(a.level()),
        armor_class: number(a.armor_class()),
        maximum_hp: number(a.hp_maximum()),
        perception: number(a.perception()),
        saves: ActorSavesView {
            fortitude: save_fact(ActorSave::Fortitude),
            reflex: save_fact(ActorSave::Reflex),
            will: save_fact(ActorSave::Will),
        },
        abilities: fact(a.npc_abilities().map(|_| abilities)),
        skills: fact(a.npc_skills().map(|_| skills)),
        movement,
        movement_details: fact(a.movement_details().map(str::to_owned)),
        land_speed: number(
            a.npc_speed()
                .and_then(|speed| omit_null_leaf((&speed.value).into())),
        ),
        immunities: if defenses {
            iwr(a.iwr(ActorIwrKind::Immunity))
        } else {
            unavailable()
        },
        weaknesses: if defenses {
            iwr(a.iwr(ActorIwrKind::Weakness))
        } else {
            unavailable()
        },
        resistances: if defenses {
            iwr(a.iwr(ActorIwrKind::Resistance))
        } else {
            unavailable()
        },
        senses,
        perception_details,
        languages: if full {
            fact(
                a.languages()
                    .map(|languages| languages.iter().filter_map(token).map(Into::into).collect()),
            )
        } else {
            unavailable()
        },
        language_details,
        embedded_conditions: if full
            && matches!(node, SourceNodeView::Actor(ActorSourcePF2e::NPCSource(_)))
        {
            authored_embedded_conditions(record, fingerprint)
        } else {
            vec![]
        },
        activities: authored_activities(record, node, fingerprint, sections),
        runtime: None,
    }
}
fn authored_embedded_conditions(
    record: &SourceBackedRecord,
    fingerprint: &str,
) -> Vec<ActorEmbeddedConditionView> {
    let mut conditions = vec![];
    record.visit_immediate_actor_items(|_, owner, item| {
        if matches!(item, ItemSourceView::ConditionSource(_)) {
            conditions.push(ActorEmbeddedConditionView {
                name: node_title(SourceNodeView::Item(item)),
                value: item.authored_condition_value(),
                navigation: crate::definitions::record_navigation(
                    record.key().clone(),
                    vec![owner.clone()],
                    fingerprint,
                ),
            });
        }
    });
    conditions
}

/// A reader page needs only checked addresses in reading order. Rich action,
/// damage and casting facts belong to the activity presentation.
pub(crate) fn ability_owners(
    record: &SourceBackedRecord,
    node: SourceNodeView<'_>,
    group: Option<ActorAbilityGroupView>,
) -> Vec<OwnedContentLocator> {
    let mut entries = Vec::new();
    record.visit_immediate_actor_items(|_, owner, item| {
        if activity_kind(item.family()) == ActorActivityKindView::Ability
            && group.is_none_or(|g| ability_group_in_actor(node, item) == Some(g))
        {
            entries.push((
                group == Some(ActorAbilityGroupView::Primary) && item_is_passive(item),
                owner.clone(),
            ));
        }
    });
    if group == Some(ActorAbilityGroupView::Primary) {
        entries.sort_by_key(|(passive, _)| *passive);
    }
    entries.into_iter().map(|(_, address)| address).collect()
}

pub(crate) fn authored_activities(
    record: &SourceBackedRecord,
    node: SourceNodeView<'_>,
    fingerprint: &str,
    sections: Option<&[RecordReadSection]>,
) -> FactView<Vec<ActorActivityView>> {
    if sections.is_some_and(|s| {
        s.iter().all(|section| {
            matches!(
                section,
                RecordReadSection::Rules | RecordReadSection::Defenses
            )
        })
    }) {
        return unavailable();
    }
    let mut casting = std::collections::BTreeMap::<String, Option<RecordNavigationView>>::new();
    if sections.is_none_or(|s| s.contains(&RecordReadSection::Spellcasting)) {
        record.visit_immediate_actor_items(|_, owner, item| {
            if item.family() == "spellcastingEntry"
                && let Some(id) = SourceNodeView::Item(item).id().value()
            {
                let owners = vec![owner.clone()];
                let n = RecordNavigationView {
                    spell_rank: None,
                    record_key: record.key().to_string(),
                    source_fingerprint: navigation_fingerprint(&owners, fingerprint),
                    owners,
                    field: None,
                    passage: None,
                };
                casting
                    .entry(id.clone())
                    .and_modify(|v| *v = None)
                    .or_insert(Some(n));
            }
        });
    }
    let mut activities = vec![];
    let mut primary_order = vec![];
    record.visit_immediate_actor_items(|source_order, o, i| {
        if sections.is_some_and(|s| {
            !s.iter()
                .any(|section| section.includes_activity(&activity_kind(i.family())))
        }) {
            return;
        }
        let owners = vec![o.clone()];
        let navigation = RecordNavigationView {
            spell_rank: None,
            record_key: record.key().to_string(),
            source_fingerprint: navigation_fingerprint(&owners, fingerprint),
            owners,
            field: None,
            passage: None,
        };
        let mut activity = authored_activity(i, navigation);
        activity.ability_group = ability_group_in_actor(node, i);
        if activity.preparation.value.as_deref() == Some("focus") {
            activity.focus_capacity = number(
                SourceQueryView {
                    source: node,
                    pack_id: "",
                    pack_label: "",
                }
                .actor()
                .focus_capacity(),
            );
        }
        if let ItemSourceView::SpellSource(s) = i {
            activity.casting_ranks = spell_context::ranks(record, s);
            if activity.casting_ranks.len() == 1 {
                activity.navigation.spell_rank = activity.casting_ranks.first().copied();
            }
            let entry = SourceFieldView::from(&s.system)
                .and_then(|s| (&s.location).into())
                .and_then(|l| (&l.value).into());
            activity.association = text(entry);
            activity.casting_entry = entry
                .value()
                .and_then(|id| casting.get(id))
                .and_then(Clone::clone);
        }
        if let Some(variants) = i.lore_variants().value() {
            for (_, v) in &variants.entries {
                if let Some(label) = SourceFieldView::from(&v.label).value() {
                    activity.notes.push(RuntimeEffectNoteView {
                        source: activity.title.clone(),
                        label: label.clone(),
                        reason: SourceFieldView::from(&v.options)
                            .value()
                            .cloned()
                            .unwrap_or_else(|| "Lore variant context is unavailable.".into()),
                    });
                }
            }
        }
        activity.reading_order = source_order;
        if activity.ability_group == Some(ActorAbilityGroupView::Primary) {
            let passive = item_is_passive(i);
            primary_order.push((passive, activities.len()));
        }
        activities.push(activity);
    });
    primary_order.sort_by_key(|(passive, _)| *passive);
    for (order, (_, source_index)) in primary_order.into_iter().enumerate() {
        activities[source_index].reading_order = order;
    }
    let items = SourceQueryView {
        source: node,
        pack_id: "",
        pack_label: "",
    }
    .actor()
    .items();
    fact(items.map(|_| activities))
}

pub(super) fn iwr(
    v: SourceFieldView<'_, atlas_record::source_record::ActorIwrEntries<'_>>,
) -> FactView<Vec<IwrEntryView>> {
    fact(v.map(|v| {
        v.iter()
            .map(|e| {
                let (exceptions, double_against) = match e {
                    ActorIwrEntry::Immunity(v) => (
                        qualifiers((&v.exceptions).into(), |q| match q {
                            ImmunityQualifier::Alternative107(v) => text((&v.label).into()),
                            _ => identifier(SourceFieldView::Value(q)),
                        }),
                        unavailable(),
                    ),
                    ActorIwrEntry::SchemaImmunity(v) => {
                        (identifiers((&v.exceptions).into()), unavailable())
                    }
                    ActorIwrEntry::Weakness(v) => (
                        qualifiers((&v.exceptions).into(), |q| match q {
                            WeaknessQualifier::Alternative72(v) => text((&v.label).into()),
                            _ => identifier(SourceFieldView::Value(q)),
                        }),
                        unavailable(),
                    ),
                    ActorIwrEntry::SchemaWeakness(v) => {
                        (identifiers((&v.exceptions).into()), unavailable())
                    }
                    ActorIwrEntry::Resistance(v) => (
                        resistance_qualifiers((&v.exceptions).into()),
                        resistance_qualifiers((&v.double_vs).into()),
                    ),
                    ActorIwrEntry::SchemaResistance(v) => (
                        identifiers((&v.exceptions).into()),
                        identifiers((&v.double_vs).into()),
                    ),
                };
                IwrEntryView {
                    damage_type: reference_value(fact(
                        e.iwr_type()
                            .and_then(|t| match t {
                                ActorIwrType::Immunity(t) => SourceFieldView::Value(t).map(token),
                                ActorIwrType::Weakness(t) => SourceFieldView::Value(t).map(token),
                                ActorIwrType::Resistance(t) => SourceFieldView::Value(t).map(token),
                            })
                            .and_then(|v| {
                                v.map(SourceFieldView::Value).unwrap_or(
                                    SourceFieldView::ProjectionInvalid {
                                        source_path: "$",
                                        reason: "unrepresentable IWR identifier",
                                    },
                                )
                            }),
                    )),
                    magnitude: number(e.value()),
                    exceptions,
                    double_against,
                }
            })
            .collect()
    }))
}
fn resistance_qualifiers(
    v: SourceFieldView<'_, &Vec<ResistanceQualifier>>,
) -> FactView<Vec<String>> {
    qualifiers(v, |q| match q {
        ResistanceQualifier::Alternative69(v) => text((&v.label).into()),
        _ => identifier(SourceFieldView::Value(q)),
    })
}
fn qualifiers<T>(
    v: SourceFieldView<'_, &Vec<T>>,
    label: impl Fn(&T) -> FactView<String>,
) -> FactView<Vec<String>> {
    let state = field_state(v.availability());
    let Some(entries) = v.value() else {
        return FactView { state, value: None };
    };
    let mut labels = Vec::with_capacity(entries.len());
    for e in entries {
        let f = label(e);
        let Some(label) = f.value else {
            return FactView {
                state: f.state,
                value: None,
            };
        };
        labels.push(label);
    }
    FactView {
        state: QueryFieldState::Value,
        value: Some(labels),
    }
}
fn item_is_passive(item: ItemSourceView<'_>) -> bool {
    item.action_type().value() == Some(&atlas_foundry_model::generated::AbilitySystemSourceActionTypeSourceFromSchemaValue::Passive)
}

pub(super) fn ability_group_in_actor(
    node: SourceNodeView<'_>,
    item: ItemSourceView<'_>,
) -> Option<ActorAbilityGroupView> {
    use atlas_foundry_model::generated::AbilitySystemSourceActionTypeSourceFromSchemaValue as Activation;
    let group = ability_group(item);
    if group.is_some()
        && matches!(
            node,
            SourceNodeView::Actor(atlas_foundry_model::generated::ActorSourcePF2e::HazardSource(_))
        )
        && matches!(
            item.action_type().value(),
            Some(Activation::Reaction | Activation::Free)
        )
    {
        Some(ActorAbilityGroupView::Activation)
    } else {
        group
    }
}

fn ability_group(item: ItemSourceView<'_>) -> Option<ActorAbilityGroupView> {
    use atlas_foundry_model::generated::{
        AbilitySystemSourceActionTypeSourceFromSchemaValue as Activation,
        AbilitySystemSourceCategory as Category,
    };
    if !matches!(item.family(), "action" | "feat" | "effect") {
        return None;
    }
    Some(match item.action_type().value() {
        Some(Activation::Reaction) => ActorAbilityGroupView::Reaction,
        Some(Activation::Action | Activation::Free) => ActorAbilityGroupView::Primary,
        Some(Activation::Passive)
            if item.action_category().value() == Some(&Category::Offensive) =>
        {
            ActorAbilityGroupView::Primary
        }
        Some(Activation::Passive) => ActorAbilityGroupView::Supporting,
        _ => ActorAbilityGroupView::Unclassified,
    })
}

pub(super) fn activity_kind(family: &str) -> ActorActivityKindView {
    match family {
        "melee" => ActorActivityKindView::Strike,
        "spell" => ActorActivityKindView::Spell,
        "spellcastingEntry" => ActorActivityKindView::CastingEntry,
        "lore" => ActorActivityKindView::Lore,
        "action" | "effect" | "feat" => ActorActivityKindView::Ability,
        "ammo" | "weapon" | "armor" | "shield" | "equipment" | "consumable" | "backpack"
        | "treasure" => ActorActivityKindView::Gear,
        _ => ActorActivityKindView::Other,
    }
}

pub(super) fn authored_activity(
    item: ItemSourceView<'_>,
    navigation: RecordNavigationView,
) -> ActorActivityView {
    let family = item.family();
    let damage = if family == "spell" {
        spell::damage(item.spell_damage())
    } else {
        fact(item.melee_damage().map(|d| {
            d.entries
                .iter()
                .map(|(id, c)| DamageComponentView {
                    id: id.clone(),
                    formula: text((&c.damage).into()),
                    damage_type: reference_identifier((&c.damage_type).into()),
                    kinds: FactView {
                        state: QueryFieldState::Value,
                        value: Some(vec!["damage".into()]),
                    },
                    // PF2e prepares bleed as persistent, including missing source categories.
                    category: if identifier((&c.damage_type).into()).value.as_deref()
                        == Some("bleed")
                    {
                        FactView {
                            state: QueryFieldState::Value,
                            value: Some("persistent".into()),
                        }
                    } else {
                        identifier((&c.category).into())
                    },
                    materials: unavailable(),
                    apply_modifier: unavailable(),
                })
                .collect()
        }))
    };
    let (attack, difficulty_class, casting_tradition, preparation) = match item {
        ItemSourceView::SpellcastingEntrySource(s) => {
            let s = SourceFieldView::from(&s.system);
            (
                number(
                    s.and_then(|s| (&s.spelldc).into())
                        .and_then(|v| (&v.value).into()),
                ),
                number(
                    s.and_then(|s| (&s.spelldc).into())
                        .and_then(|v| (&v.dc).into()),
                ),
                identifier(
                    s.and_then(|s| (&s.tradition).into())
                        .and_then(|v| (&v.value).into()),
                ),
                identifier(
                    s.and_then(|s| (&s.prepared).into())
                        .and_then(|v| (&v.value).into()),
                ),
            )
        }
        _ => (
            number(item.melee_attack()),
            number(SourceFieldView::NotApplicable),
            unavailable(),
            unavailable(),
        ),
    };
    let mut activity = ActorActivityView {
        help: None,
        spell_effect: None,
        reading_order: 0,
        ability_group: ability_group(item),
        first_level_only: match item {
            ItemSourceView::FeatSource(source) => Some(fact(
                SourceFieldView::from(&source.system)
                    .and_then(|s| (&s.only_level1).into())
                    .map(|v| *v),
            )),
            _ => None,
        },
        is_ranged: fact(match item {
            ItemSourceView::MeleeSource(s) => {
                match SourceFieldView::from(&s.system).and_then(|s| (&s.range).into()) {
                    SourceFieldView::Value(_) => SourceFieldView::Value(true),
                    SourceFieldView::Null => SourceFieldView::Value(false),
                    other => other.map(|_| false),
                }
            }
            _ => SourceFieldView::NotApplicable,
        }),
        strike_range: fact(match item {
            ItemSourceView::MeleeSource(s) => {
                let range = SourceFieldView::from(&s.system).and_then(|s| (&s.range).into());
                match range {
                    SourceFieldView::Null => SourceFieldView::NotApplicable,
                    other => other.map(|range| {
                        let component = |value| {
                            number(match value {
                                SourceFieldView::Null => SourceFieldView::NotApplicable,
                                other => other,
                            })
                        };
                        StrikeRangeView {
                            increment: component((&range.increment).into()),
                            maximum: component((&range.max).into()),
                        }
                    }),
                }
            }
            _ => SourceFieldView::NotApplicable,
        }),
        effect_duration: item_reference::effect_duration(item),
        self_effect: fact(
            match item.self_effect() {
                SourceFieldView::Null => SourceFieldView::NotApplicable,
                other => other,
            }
            .map(|effect| ActivityEffectReferenceView {
                name: text((&effect.name).into()),
                authored_target: text((&effect.uuid).into()),
                navigation: None,
            }),
        ),
        strike_effects: fact(item.strike_effects().map(|effects| {
            effects
                .iter()
                .map(|slug| ActivityEffectReferenceView {
                    name: text(SourceFieldView::Value(slug)),
                    authored_target: text(SourceFieldView::Value(slug)),
                    navigation: None,
                })
                .collect()
        })),
        focus_capacity: number(SourceFieldView::NotApplicable),
        frequency: activity_frequency(item),
        casting_ranks: vec![],
        has_reference_details: has_reference_details(item),
        title: node_title(SourceNodeView::Item(item)),
        family: family.into(),
        kind: activity_kind(family),
        navigation,
        usage: item_usage(item),
        action_cost: item_action_cost(item),
        traits: SourceQueryView {
            source: SourceNodeView::Item(item),
            pack_id: "",
            pack_label: "",
        }
        .traits()
        .value()
        .into_iter()
        .flatten()
        .map(|t| RecordBadgeView {
            help: None,
            kind: "trait".into(),
            trait_key: atlas_domain::TraitKey::new(t.clone())
                .ok()
                .map(|key| key.to_string()),
            label: t.clone(),
            value: t.clone(),
        })
        .collect(),
        attack,
        attack_options: vec![],
        lore_modifier: number(item.lore_modifier()),
        damage,
        difficulty_class,
        casting_tradition: reference_value(casting_tradition),
        preparation,
        casting_entry: None,
        association: unavailable(),
        base_rank: match item {
            ItemSourceView::SpellSource(s) => number(
                SourceFieldView::from(&s.system)
                    .and_then(|s| (&s.level).into())
                    .and_then(|l| (&l.value).into()),
            ),
            _ => number(SourceFieldView::NotApplicable),
        },
        authored_cast_rank: match item {
            ItemSourceView::SpellSource(s) => number(
                SourceFieldView::from(&s.system)
                    .and_then(|s| (&s.location).into())
                    .and_then(|l| (&l.heightened_level).into()),
            ),
            _ => number(SourceFieldView::NotApplicable),
        },
        casting_context: None,
        notes: vec![],
    };
    activity.attack_options = if family == "melee" {
        let traits = SourceQueryView {
            source: SourceNodeView::Item(item),
            pack_id: "",
            pack_label: "",
        }
        .traits();
        super::strike::project_attack_options(
            item.melee_attack()
                .value()
                .and_then(serde_json::Number::as_i64),
            traits
                .value()
                .map(|traits| traits.iter().any(|value| value == "agile")),
        )
    } else {
        vec![]
    };
    activity
}
fn has_reference_details(item: ItemSourceView<'_>) -> bool {
    match selected_item_body(item) {
        SelectedItemBody::Spell(_)
        | SelectedItemBody::Physical
        | SelectedItemBody::Activity {
            casting_context: true,
        } => return true,
        SelectedItemBody::Activity {
            casting_context: false,
        }
        | SelectedItemBody::Content => {}
    }
    let fields = SourceNodeView::Item(item).content_selections();
    // This metadata check preserves content-free/lazy projection: it neither
    // prepares HTML nor reads child content. Markup-only strings remain linked.
    let public = fields
        .iter()
        .find(|field| field.field == "/system/description/value");
    if !matches!(public.map(|field| field.text), Some(SourceFieldView::Value(text)) if text.trim().is_empty())
    {
        // Missing, null or invalid content cannot prove a fully presented summary.
        return true;
    }
    fields
        .iter()
        .filter(|field| field.field != "/name" && field.field != "/system/description/value")
        .any(|field| match field.text {
            SourceFieldView::Value(text) => !text.trim().is_empty(),
            SourceFieldView::Missing | SourceFieldView::NotApplicable => false,
            _ => true,
        })
}

pub(crate) fn compose_participant(
    mut presentation: RecordPresentationView,
    block: &crate::encounters::mechanics::StatBlockView,
    adjustment_unknown: bool,
) -> RecordPresentationView {
    let (a, hazard) = match &mut presentation.body {
        RecordBodyView::Creature(a) => {
            a.recall_knowledge = super::recall_knowledge::project(
                &presentation.identity,
                block.adjusted_level.as_ref(),
            );
            (a.as_mut(), None)
        }
        RecordBodyView::Hazard(h) => (&mut h.actor, Some((&mut h.stealth, &mut h.hardness))),
        _ => return presentation,
    };
    let overlay = |fact: &mut NumberFactView, target: &str| {
        if block
            .unresolved_stats
            .iter()
            .any(|unresolved| unresolved.key() == target)
        {
            *fact = block
                .values
                .iter()
                .find(|stat| stat.target.key() == target)
                .map(|stat| number_with_uncertainty(stat, true))
                .unwrap_or_else(|| {
                    let mut retained = fact.clone();
                    retained.value = None;
                    retained.state = QueryFieldState::Missing;
                    retained
                });
            return;
        }
        if let Some(replacement) = block
            .replacements
            .iter()
            .find(|replacement| replacement.target.key() == target)
        {
            if let Some(authored) = fact.value.clone() {
                fact.adjustment = Some(NumberAdjustmentView {
                    authored,
                    applied: vec![],
                    suppressed: vec![],
                    notes: vec![RuntimeEffectNoteView {
                        source: replacement.source.clone(),
                        label: replacement.condition_name.clone(),
                        reason: format!(
                            "Sets {} to {}.",
                            match target {
                                "ac" => "AC",
                                "hazard.hardness" => "hardness",
                                _ => target,
                            },
                            replacement.value
                        ),
                    }],
                });
            }
            fact.value = Some(replacement.value.clone());
            fact.state = QueryFieldState::Value;
            return;
        }
        if let Some(v) = block.values.iter().find(|v| v.target.key() == target) {
            *fact = number_with_modifiers(v);
        }
    };
    overlay(&mut a.armor_class, "ac");
    overlay(&mut a.maximum_hp, "hp.max");
    overlay(&mut a.hardness, "hazard.hardness");
    overlay(&mut a.perception, "perception");
    overlay(&mut a.saves.fortitude, "save.fortitude");
    overlay(&mut a.saves.reflex, "save.reflex");
    overlay(&mut a.saves.will, "save.will");
    if let (Some(authored), Some(effective)) = (&block.level, &block.adjusted_level) {
        a.level.value = Some(effective.clone());
        if authored != effective {
            a.level.adjustment = Some(NumberAdjustmentView {
                authored: authored.clone(),
                applied: vec![],
                suppressed: vec![],
                notes: vec![],
            });
        }
        presentation.identity.level_label = Some(format!("Level {effective}"));
        presentation.classification = format!("{} {effective}", presentation.identity.kind_label);
    }
    if let Some((stealth, hardness)) = hazard {
        overlay(stealth, "hazard.stealth");
        overlay(hardness, "hazard.hardness");
    }
    for v in a.abilities.value.iter_mut().flatten() {
        overlay(&mut v.modifier, &format!("ability.{}", v.key));
    }
    for skill in a.skills.value.iter_mut().flatten() {
        use crate::encounters::mechanics::StatisticTarget;

        let target = StatisticTarget::Skill(skill.key.clone());
        overlay(&mut skill.modifier, &target.key());
        let ordinary = block.values.iter().find(|stat| stat.target == target);
        for alternate in skill.conditional.value.iter_mut().flatten() {
            let Some(authored) = alternate.modifier.value.as_ref() else {
                continue;
            };
            alternate.modifier = if let Some(stat) = ordinary
                .filter(|_| !adjustment_unknown && !block.unresolved_stats.contains(&target))
                .and_then(|stat| stat.with_alternate_base(authored))
            {
                number_with_modifiers(&stat)
            } else {
                NumberFactView {
                    state: QueryFieldState::Missing,
                    value: None,
                    adjustment: Some(NumberAdjustmentView {
                        authored: authored.clone(),
                        applied: vec![],
                        suppressed: vec![],
                        notes: vec![],
                    }),
                }
            };
        }
    }
    for v in &block.speeds {
        let fact = if v.movement_type == "land" {
            Some(&mut a.land_speed)
        } else {
            a.movement
                .value
                .iter_mut()
                .flatten()
                .find(|s| s.movement_type.value.as_deref() == Some(&v.movement_type))
                .map(|s| &mut s.feet)
        };
        if let Some(f) = fact {
            f.value = Some(v.adjusted_value_feet.clone());
            if v.adjusted_value_feet != v.base_value_feet
                || !v.notes.is_empty()
                || !v.modifiers.is_empty()
                || !v.suppressed_modifiers.is_empty()
            {
                f.adjustment = Some(NumberAdjustmentView {
                    authored: v.base_value_feet.clone(),
                    applied: modifier_views(&v.modifiers),
                    suppressed: modifier_views(&v.suppressed_modifiers),
                    notes: v.notes.clone(),
                });
            }
        }
    }
    for (index, activity) in a.activities.value.iter_mut().flatten().enumerate() {
        overlay(&mut activity.lore_modifier, &format!("skill.lore.{index}"));
        if let Some(v) = block.activities.iter().find(|v| {
            v.navigation.record_key == activity.navigation.record_key
                && v.navigation.owners == activity.navigation.owners
                && v.navigation.source_fingerprint == activity.navigation.source_fingerprint
        }) {
            if let Some(basis @ spell_context::RankBasis::Automatic { .. }) = &v.spell_rank_basis {
                let level = block
                    .adjusted_level
                    .as_ref()
                    .and_then(serde_json::Number::as_i64);
                activity.casting_ranks = basis.ranks(level.map(|level| level as f64));
                activity.navigation.spell_rank = None;
            }
            if let Some(roll) = v.rolls.first() {
                activity.attack.state = QueryFieldState::Value;
                activity.attack.value = Some(roll.adjusted_value.clone());
                if !roll.modifiers.is_empty()
                    || !roll.suppressed_modifiers.is_empty()
                    || !v.attack_unavailable.is_empty()
                {
                    activity.attack.adjustment = Some(NumberAdjustmentView {
                        authored: roll.base_value.clone(),
                        applied: modifier_views(&roll.modifiers),
                        suppressed: modifier_views(&roll.suppressed_modifiers),
                        notes: v.attack_unavailable.clone(),
                    });
                }
            }
            if let Some(dc) = &v.difficulty_class {
                activity.difficulty_class.state = QueryFieldState::Value;
                activity.difficulty_class.value = Some(dc.adjusted_value.clone());
                if !dc.modifiers.is_empty()
                    || !dc.suppressed_modifiers.is_empty()
                    || !v.dc_unavailable.is_empty()
                {
                    activity.difficulty_class.adjustment = Some(NumberAdjustmentView {
                        authored: dc.base_value.clone(),
                        applied: modifier_views(&dc.modifiers),
                        suppressed: modifier_views(&dc.suppressed_modifiers),
                        notes: v.dc_unavailable.clone(),
                    });
                }
            }
            if !v.attack_unavailable.is_empty() {
                activity.attack.value = None;
                activity.attack.state = atlas_domain::QueryFieldState::Missing;
            }
            if !v.dc_unavailable.is_empty() {
                activity.difficulty_class.value = None;
                activity.difficulty_class.state = atlas_domain::QueryFieldState::Missing;
            }
            for damage in activity.damage.value.iter_mut().flatten() {
                if let Some(effective) = v.damage.iter().find(|d| d.damage_id == damage.id) {
                    if effective.unavailable_reason.is_some() {
                        damage.formula.value = None;
                        damage.formula.state = atlas_domain::QueryFieldState::Missing;
                    } else if let Some(formula) = &effective.adjusted_formula {
                        damage.formula.value = Some(formula.clone());
                    }
                }
            }
            for note in v
                .notes
                .iter()
                .chain(&v.attack_unavailable)
                .chain(&v.dc_unavailable)
            {
                if !activity.notes.contains(note) {
                    activity.notes.push(note.clone());
                }
            }
            activity.attack_options = if v.attack_unavailable.is_empty()
                && v.kind == crate::encounters::mechanics::MechanicActivityKindView::Strike
            {
                super::strike::project_attack_options(
                    v.rolls
                        .first()
                        .and_then(|roll| roll.adjusted_value.as_i64()),
                    v.traits_known
                        .then(|| v.traits.iter().any(|value| value == "agile")),
                )
            } else {
                vec![]
            };
        }
    }
    let has_casting = a.activities.value.as_ref().is_some_and(|activities| {
        activities.iter().any(|activity| {
            matches!(
                activity.kind,
                ActorActivityKindView::Spell | ActorActivityKindView::CastingEntry
            )
        })
    }) || !matches!(
        a.ritual_difficulty_class.state,
        QueryFieldState::Missing | QueryFieldState::NotApplicable
    );
    a.runtime = Some(ActorRuntimeView {
        action_budget: block.action_budget.clone(),
        senses: block.senses.clone(),
        contextual_armor_class: block.contextual_armor_class.clone(),
        casting_hint: block
            .casting_guidance
            .as_ref()
            .filter(|_| has_casting)
            .map(|hint| hint.reason.clone()),
    });
    if let RecordBodyView::Hazard(hazard) = &mut presentation.body
        && !hazard.show_saves
    {
        hazard.show_saves = [
            &hazard.actor.saves.fortitude,
            &hazard.actor.saves.reflex,
            &hazard.actor.saves.will,
        ]
        .into_iter()
        .any(|save| {
            save.state != QueryFieldState::NotApplicable
                && (save.state != QueryFieldState::Value
                    || save.value.as_ref().and_then(serde_json::Number::as_f64) != Some(0.0)
                    || save.adjustment.is_some())
        });
    }
    super::hazard_readouts::refresh(&mut presentation.body);
    presentation
}
pub(crate) fn manual_presentation(
    participant: &atlas_local_state::EncounterParticipant,
    block: &crate::encounters::mechanics::StatBlockView,
) -> RecordPresentationView {
    let unknown = || NumberFactView {
        state: QueryFieldState::NotApplicable,
        value: None,
        adjustment: None,
    };
    RecordPresentationView {
        grants: None,
        class_feature_class: None,
        archetype_link: None,
        classification: "PC".into(),
        identity: RecordSummaryView {
            creature_display: None,
            unit_price_label: None,
            edition: None,
            record_key: participant.participant_key.clone(),
            title: participant.display_name.clone(),
            source_title: None,
            kind: Some("pc".into()),
            parent_kind: None,
            journal_pack_kind: None,
            kind_label: "PC".into(),
            source_type: None,
            level_label: None,
            level: None,
            level_basis: None,
            rarity: None,
            traits: vec![],
            publication: None,
            pack: None,
        },
        content: vec![],
        owned: vec![],
        body: RecordBodyView::Creature(Box::new(ActorPresentationView {
            size: unavailable(),
            hardness: number(SourceFieldView::NotApplicable),
            ritual_difficulty_class: number(SourceFieldView::NotApplicable),
            recall_knowledge: None,
            defense_notes: ActorDefenseNotesView {
                armor_class: unavailable(),
                hit_points: unavailable(),
                all_saves: unavailable(),
                fortitude: unavailable(),
                reflex: unavailable(),
                will: unavailable(),
            },
            level: unknown(),
            armor_class: unknown(),
            maximum_hp: unknown(),
            perception: unknown(),
            saves: ActorSavesView {
                fortitude: unknown(),
                reflex: unknown(),
                will: unknown(),
            },
            abilities: unavailable(),
            skills: unavailable(),
            movement: unavailable(),
            movement_details: unavailable(),
            land_speed: unknown(),
            immunities: unavailable(),
            weaknesses: unavailable(),
            resistances: unavailable(),
            senses: unavailable(),
            perception_details: unavailable(),
            languages: unavailable(),
            language_details: unavailable(),
            embedded_conditions: vec![],
            activities: unavailable(),
            runtime: Some(ActorRuntimeView {
                action_budget: block.action_budget.clone(),
                senses: block.senses.clone(),
                contextual_armor_class: block.contextual_armor_class.clone(),
                casting_hint: None,
            }),
        })),
    }
}

fn activity_frequency(item: ItemSourceView<'_>) -> FactView<ActivityFrequencyView> {
    use atlas_foundry_model::generated::AbilitySystemSourceFrequencyPer;
    let source = match item.activity_frequency() {
        SourceFieldView::Null => SourceFieldView::NotApplicable,
        value => value,
    };
    fact(source.map(|frequency| {
        let maximum = number((&frequency.max).into());
        let interval = fact(SourceFieldView::from(&frequency.per).map(|per| {
            match per {
                AbilitySystemSourceFrequencyPer::P1M => "month",
                AbilitySystemSourceFrequencyPer::P1W => "week",
                AbilitySystemSourceFrequencyPer::P1Y => "year",
                AbilitySystemSourceFrequencyPer::PT10M => "10 minutes",
                AbilitySystemSourceFrequencyPer::PT1H => "hour",
                AbilitySystemSourceFrequencyPer::PT1M => "minute",
                AbilitySystemSourceFrequencyPer::PT24H => "24 hours",
                AbilitySystemSourceFrequencyPer::Day => "day",
                AbilitySystemSourceFrequencyPer::Round => "round",
                AbilitySystemSourceFrequencyPer::Turn => "turn",
            }
            .to_owned()
        }));
        let repeats_description = maximum
            .value
            .as_ref()
            .and_then(serde_json::Number::as_u64)
            .zip(interval.value.as_deref())
            .is_some_and(|(maximum, interval)| {
                description_repeats_frequency(item, maximum, interval)
            })
            .then_some(true);
        ActivityFrequencyView {
            maximum,
            interval,
            repeats_description,
        }
    }))
}

fn description_repeats_frequency(item: ItemSourceView<'_>, maximum: u64, interval: &str) -> bool {
    let fields = SourceNodeView::Item(item).content_selections();
    let Some(description) = fields
        .iter()
        .find(|field| field.field == "/system/description/value")
        .and_then(|field| field.text.value())
    else {
        return false;
    };
    let Some(value) =
        atlas_record::source_content::standalone_labeled_paragraph(description, "Frequency")
    else {
        return false;
    };
    let value = value.strip_suffix(['.', ';']).unwrap_or(&value);
    let normalized = value.to_ascii_lowercase();
    let numeric = maximum.to_string();
    if let Some((count, unit)) = normalized.split_once('/') {
        return count == numeric && unit == interval;
    }

    let mut words = normalized.split_whitespace().peekable();
    let count = words.next();
    let times = words.next_if_eq(&"times").is_some();
    let count = match (count, times) {
        (Some("once"), false) | (Some("one"), _) => 1,
        (Some("twice"), false) | (Some("two"), _) => 2,
        (Some("three"), true) => 3,
        (Some("four"), true) => 4,
        (Some("five"), true) => 5,
        (Some("six"), true) => 6,
        (Some("seven"), true) => 7,
        (Some(count), _) if count == numeric => maximum,
        _ => return false,
    };
    count == maximum
        && matches!(words.next(), Some("per" | "every" | "a"))
        && words.eq(interval.split_whitespace())
}

pub(crate) fn number_with_modifiers(
    stat: &crate::encounters::mechanics::StatValueView,
) -> NumberFactView {
    NumberFactView {
        state: QueryFieldState::Value,
        value: Some(stat.adjusted_value.clone()),
        adjustment: (!stat.modifiers.is_empty()
            || !stat.suppressed_modifiers.is_empty()
            || !stat.notes.is_empty())
        .then(|| NumberAdjustmentView {
            authored: stat.base_value.clone(),
            applied: modifier_views(&stat.modifiers),
            suppressed: modifier_views(&stat.suppressed_modifiers),
            notes: stat.notes.clone(),
        }),
    }
}

pub(crate) fn number_with_uncertainty(
    stat: &crate::encounters::mechanics::StatValueView,
    uncertain: bool,
) -> NumberFactView {
    let mut fact = number_with_modifiers(stat);
    if uncertain {
        fact.state = QueryFieldState::Missing;
        fact.value = None;
        fact.adjustment.get_or_insert_with(|| NumberAdjustmentView {
            authored: stat.base_value.clone(),
            applied: modifier_views(&stat.modifiers),
            suppressed: modifier_views(&stat.suppressed_modifiers),
            notes: stat.notes.clone(),
        });
    }
    fact
}

pub(crate) fn modifier_views(
    modifiers: &[crate::encounters::mechanics::Modifier],
) -> Vec<StatModifierView> {
    use crate::encounters::mechanics::ModifierType;
    modifiers
        .iter()
        .map(|modifier| StatModifierView {
            source: modifier.source.clone(),
            label: modifier.label.clone(),
            modifier_type: match modifier.modifier_type {
                ModifierType::Item => StatModifierTypeView::Item,
                ModifierType::Status => StatModifierTypeView::Status,
                ModifierType::Circumstance => StatModifierTypeView::Circumstance,
                ModifierType::Adjustment => StatModifierTypeView::Adjustment,
            },
            value: modifier.value,
        })
        .collect()
}
