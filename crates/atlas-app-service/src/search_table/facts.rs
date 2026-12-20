use crate::presentation::{self, hazard_readouts};
use crate::{AppServiceError, AppServiceResult};
use atlas_app_model::{
    AppErrorCode, ReferenceValueView, SearchTableBoost, SearchTableExcerpt, SearchTableFacts,
    SearchTableKind, SearchTableRulesText, SearchTableSkillGroup, SearchTableSkillOption,
};
use atlas_domain::{
    OutcomeTrigger, ProficiencyDecision, ProficiencyGrant, ProficiencySubject, SkillGroup,
};
use atlas_record::progression::{CreationSupplement, StartingGroup};
type Creation = (Option<CreationSupplement>, Vec<ProficiencyGrant>);
use atlas_foundry_model::{ActorSourcePF2e, generated::PhysicalSystemSourceApexAttribute};
use atlas_record::source_content::{
    ContentReferenceResolver, PublicTableRules, SourceContentLocator, hazard_disable_locator,
    public_description_excerpt, public_feat_prerequisites, public_hazard_disable,
};
use atlas_record::source_record::{ItemSourceView, SourceBackedRecord, SourceNodeView};
use serde::Serialize;

pub(super) fn table_facts(
    kind: SearchTableKind,
    source: &SourceBackedRecord,
    unit_price_cp: Option<f64>,
    labels: &dyn ContentReferenceResolver,
    bounded: &[SourceContentLocator],
    creation: Option<&Creation>,
) -> AppServiceResult<SearchTableFacts> {
    use ItemSourceView::*;
    let node = SourceNodeView::from(source.source());
    match (kind, node) {
        (SearchTableKind::Creatures, SourceNodeView::Actor(ActorSourcePF2e::NPCSource(_))) => {
            Ok(presentation::actor::table_creature_facts(node))
        }
        (SearchTableKind::Hazards, SourceNodeView::Actor(ActorSourcePF2e::HazardSource(_))) => {
            let stealth = hazard_readouts::authored_stealth(node);
            let disable = if bounded.contains(&hazard_disable_locator(source)) {
                PublicTableRules::SeeRecord
            } else {
                public_hazard_disable(source, Some(labels))
            };
            Ok(SearchTableFacts::Hazards {
                complex: hazard_readouts::authored_complexity(node),
                detection_dc: hazard_readouts::detection_dc(&stealth),
                stealth,
                disable: table_rules(disable),
            })
        }
        (SearchTableKind::Feats, SourceNodeView::Item(item @ FeatSource(_))) => {
            Ok(SearchTableFacts::Feats {
                action_cost: presentation::item_action_cost(item),
                prerequisites: table_rules(public_feat_prerequisites(source)),
            })
        }
        (SearchTableKind::Ancestries, SourceNodeView::Item(AncestrySource(ancestry))) => {
            let basics = presentation::ancestry_basics(ancestry);
            Ok(SearchTableFacts::Ancestries {
                hit_points: basics.hit_points,
                speed: basics.speed,
                size: basics.size,
                vision: basics.vision,
                boosts: basics.boosts,
                flaws: basics.flaws,
            })
        }
        (_, SourceNodeView::Item(item)) => item_facts(kind, item, creation, unit_price_cp),
        _ => Err(inconsistent_kind()),
    }
}

pub(super) fn item_facts(
    kind: SearchTableKind,
    item: ItemSourceView<'_>,
    creation: Option<&Creation>,
    unit_price_cp: Option<f64>,
) -> AppServiceResult<SearchTableFacts> {
    use ItemSourceView::*;
    match (kind, item) {
        (SearchTableKind::Spells, SpellSource(_)) => Ok(SearchTableFacts::Spells {
            rank: item.spell_rank().value().cloned(),
            cast: nonempty(item.spell_casting_time().value())
                .map(crate::presentation::casting_cost),
            traditions: item
                .spell_traditions()
                .value()
                .unwrap_or_default()
                .iter()
                .filter_map(label)
                .collect(),
            range: nonempty(item.spell_range().value()).map(str::to_owned),
        }),
        (SearchTableKind::Equipment, _) => {
            let (category, group) = match item {
                WeaponSource(_) => (
                    item.weapon_category().value().and_then(label),
                    item.weapon_group().value().and_then(label),
                ),
                ArmorSource(_) => (
                    item.armor_category().value().and_then(label),
                    item.armor_group().value().and_then(label),
                ),
                ConsumableSource(_) => (item.consumable_category().value().and_then(label), None),
                TreasureSource(treasure) => (
                    treasure
                        .system
                        .as_value()
                        .and_then(|system| system.category.as_value())
                        .and_then(label),
                    None,
                ),
                _ => (None, None),
            };
            Ok(SearchTableFacts::Equipment {
                category,
                group,
                unit_price: unit_price_cp.map(crate::result_order::unit_price_label),
                bulk: item
                    .physical_bulk()
                    .value()
                    .and_then(serde_json::Number::as_f64),
            })
        }
        (SearchTableKind::Backgrounds, BackgroundSource(source)) => {
            let system = source.system.as_value();
            let boosts = system
                .and_then(|system| system.boosts.as_value())
                .map(|boosts| {
                    boosts
                        .indexed_fields
                        .entries
                        .iter()
                        .filter_map(|(_, slot)| {
                            let choices = slot
                                .value
                                .as_value()
                                .filter(|choices| !choices.is_empty())?;
                            Some(SearchTableBoost {
                                attributes: choices.iter().filter_map(attribute).collect(),
                                free: is_free(choices),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            let (supplement, grants) =
                creation.map_or((None, &[][..]), |(s, g)| (s.as_ref(), g.as_slice()));
            let skill_groups = StartingGroup::for_background(supplement, grants)
                .into_iter()
                .map(starting_skill_group)
                .collect();
            let mut lore = starting_lore(grants);
            if let Some(supplement) = supplement {
                for (position, literal) in &supplement.lore {
                    lore.insert((*position).min(lore.len()), literal.clone());
                }
            }
            Ok(SearchTableFacts::Backgrounds {
                boosts,
                skill_groups,
                lore,
            })
        }
        _ => Err(inconsistent_kind()),
    }
}

fn starting_skill_group(group: StartingGroup) -> SearchTableSkillGroup {
    let untrained = group.open
        && !group.options.is_empty()
        && group.options.iter().all(|option| {
            matches!(
                &option.eligibility,
                Some(atlas_domain::ActivationCondition::Test(atlas_domain::GuardTest::PriorRank{
                   comparison:atlas_domain::GrantComparison::Exact,
                   rank:atlas_domain::ProficiencyState::Untrained,
                   subject:ProficiencySubject::Skill{name}
                })) if name==&option.name
            )
        });
    let options: Vec<_> = group
        .options
        .into_iter()
        .map(|option| SearchTableSkillOption {
            skill: option.name,
            branch: option
                .label
                .as_deref()
                .and_then(crate::progression::starting_option_label)
                .map(str::to_owned),
            eligibility: option
                .eligibility
                .as_ref()
                .and_then(crate::progression::starting_guard),
            lore: option.lore,
        })
        .collect();
    let mut notes = group.restrictions.iter().map(String::as_str);
    let mut summary = if group.open {
        notes
            .next()
            .map(str::to_owned)
            .unwrap_or_else(|| match group.picks {
                1 if group.gm => "The GM chooses one skill".into(),
                1 => "Choose one skill".into(),
                n => format!("Choose {n} skills"),
            })
    } else {
        let members = options
            .iter()
            .map(|option| {
                let mut name = option.skill.clone();
                if let Some(branch) = &option.branch {
                    name.push_str(&format!(" ({branch})"))
                }
                if !option.lore.is_empty() {
                    name.push_str(&format!(" and {}", option.lore.join(" and ")))
                }
                if let Some(test) = &option.eligibility {
                    name.push_str(&format!(" if {test}"))
                }
                name
            })
            .collect::<Vec<_>>();
        match group.picks {
            0 => members.join(", "),
            1 if !group.restrictions.is_empty() => members.join(" or "),
            1 => format!("Choose {}", members.join(" or ")),
            n => format!("Choose {n} of {}", members.join(", ")),
        }
    };
    if group.optional {
        summary.push_str(" (optional)");
    }
    if untrained {
        if !summary.ends_with('.') {
            summary.push('.');
        }
        summary.push_str(" You must be untrained in it.");
    }
    for text in notes {
        if !summary.ends_with('.') {
            summary.push('.')
        }
        summary.push(' ');
        summary.push_str(text);
    }
    SearchTableSkillGroup {
        picks: group.picks,
        open: group.open,
        optional: group.optional,
        distinct: group.distinct,
        gm: group.gm,
        options,
        restrictions: group.restrictions,
        summary,
    }
}

fn starting_lore(grants: &[ProficiencyGrant]) -> Vec<String> {
    let mut lore = Vec::new();
    for grant in grants {
        for alt in &grant.alternatives {
            let mut names = Vec::new();
            for branch in &alt.effects {
                let effect = &branch.effect;
                if branch.timing.trigger != OutcomeTrigger::Acquisition
                    || !effect.lifetime.supports_permanent_training()
                    || effect.level.is_some()
                    || effect.activation.is_some()
                    || effect.availability.is_some()
                    || effect.eligibility.is_some()
                    || effect.option.is_some()
                        && alt.effects.iter().any(|b| {
                            matches!(b.effect.subject, ProficiencySubject::Skill { .. })
                                && b.effect.option == effect.option
                                && b.effect.producer == effect.producer
                        })
                {
                    continue;
                }
                let label = match &effect.subject {
                    ProficiencySubject::Lore { name } => name.clone(),
                    ProficiencySubject::SkillGroup {
                        group: SkillGroup::AnyLore,
                    } => {
                        if alt.picks > 1 {
                            format!("{} Lore skills of your choice", alt.picks)
                        } else {
                            "One Lore skill of your choice".into()
                        }
                    }
                    _ => continue,
                };
                if !names.contains(&label) {
                    names.push(label)
                }
                if let Some(ProficiencyDecision::LoreAlternative { restriction }) = &effect.decision
                {
                    names.push(restriction.clone())
                }
            }
            if !names.is_empty() {
                lore.push(names.join(if alt.picks == 1 { " or " } else { ", " }));
            }
        }
    }
    lore
}

fn inconsistent_kind() -> AppServiceError {
    AppServiceError::new(
        AppErrorCode::ArtifactIncompatible,
        "A table row's kind is inconsistent with its checked source record",
    )
}

fn table_rules(rules: PublicTableRules) -> Option<SearchTableRulesText> {
    match rules {
        PublicTableRules::Missing => None,
        PublicTableRules::SeeRecord => Some(SearchTableRulesText::SeeRecord),
        PublicTableRules::Text { text, truncated } => {
            Some(SearchTableRulesText::Text { text, truncated })
        }
    }
}

fn nonempty(value: Option<&str>) -> Option<&str> {
    value.filter(|value| !value.trim().is_empty())
}

fn label(value: &impl Serialize) -> Option<ReferenceValueView> {
    let token = crate::presentation::source_token(value)?;
    let readable = crate::discovery::words(&token);
    Some(ReferenceValueView {
        value: token,
        label: readable,
        help: None,
    })
}

fn attribute(value: &PhysicalSystemSourceApexAttribute) -> Option<ReferenceValueView> {
    let value = crate::presentation::source_token(value)?;
    let label = crate::presentation::attribute_label(&value).to_owned();
    Some(ReferenceValueView {
        value,
        label,
        help: None,
    })
}

fn is_free(values: &[PhysicalSystemSourceApexAttribute]) -> bool {
    use PhysicalSystemSourceApexAttribute::*;
    [Str, Dex, Con, Int, Wis, Cha]
        .iter()
        .all(|attribute| values.contains(attribute))
}

pub(super) fn table_excerpt(
    kind: SearchTableKind,
    source: &SourceBackedRecord,
) -> Option<SearchTableExcerpt> {
    if matches!(
        kind,
        SearchTableKind::Creatures | SearchTableKind::Ancestries
    ) {
        return None;
    }
    let (text, truncated) = public_description_excerpt(source)?;
    Some(SearchTableExcerpt { text, truncated })
}
