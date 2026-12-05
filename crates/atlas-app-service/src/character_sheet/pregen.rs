pub(super) mod actor_facts;
mod spells;

use super::*;
use atlas_app_model::{
    ActorActivityKindView, ActorActivityView, ActorPresentationView, EmbeddedRecordLinkView,
    SheetShieldView, SheetStatusView, SheetTotalBasis, SheetTotalView,
};
use atlas_domain::OwnedContentLocator;
use atlas_foundry_model::{SourcePresence, SourceValue, generated::*};
use atlas_record::source_record::{ItemSourceView, SourceBackedRecord, SourceNodeView};
use checks::{ATTRIBUTE_LABELS, AttributeValue, Checks, SAVES, SKILLS};
use std::collections::BTreeSet;

type Attribute = PhysicalSystemSourceApexAttribute;

fn number(field: &SourcePresence<serde_json::Number>) -> Option<i64> {
    field.as_value()?.as_i64()
}

pub(super) struct ActorMechanics {
    pub(super) level: Option<i64>,
    pub(super) abilities: [Option<i64>; 6],
    pub(super) skill_ranks: [Option<i64>; SKILLS.len()],
    recorded_skill_ranks: [Option<i64>; SKILLS.len()],
    pub(super) save_ranks: [Option<i64>; SAVES.len()],
    pub(super) status: SheetStatusView,
}

pub(super) fn prepare_mechanics(actor: &CharacterSource, authored_pregen: bool) -> ActorMechanics {
    use ItemSourcePF2e as Item;
    let system = actor.system.as_value();
    let level = system
        .and_then(|s| s.details.as_value())
        .and_then(|details| number(&details.level.as_value()?.value));
    let items = actor
        .items
        .as_value()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let ancestry = unique(items.iter().filter_map(|item| match item {
        Item::AncestrySource(item) => item.system.as_value(),
        _ => None,
    }));
    let background = unique(items.iter().filter_map(|item| match item {
        Item::BackgroundSource(item) => item.system.as_value(),
        _ => None,
    }));
    let class = unique(items.iter().filter_map(|item| match item {
        Item::ClassSource(item) => item.system.as_value(),
        _ => None,
    }));
    let mut abilities = [None; 6];
    if let Some(a) = system.and_then(|s| s.abilities.as_value()) {
        abilities = [&a.str, &a.dex, &a.con, &a.int, &a.wis, &a.cha]
            .map(|slot| number(&slot.as_value()?.r#mod));
    } else if authored_pregen
        && let (Some(s), Some(ancestry), Some(background), Some(class), Some(level @ 1..=4)) =
            (system, ancestry, background, class, level)
    {
        abilities = first_level_attributes(s, ancestry, background, class, level)
            .map_or(abilities, |modifiers| modifiers.map(Some));
    }

    let hp = system
        .and_then(|s| s.attributes.as_value())
        .and_then(|a| a.hp.as_value());
    let max_hp = level
        .filter(|_| authored_pregen)
        .zip(ancestry)
        .zip(class)
        .and_then(|((level, ancestry), class)| {
            super::preparation::maximum_hp(
                level,
                number(&ancestry.hp)?,
                number(&class.hp)?,
                abilities[2]?,
                0,
                0,
            )
        });
    let armor_class = (|| {
        if !authored_pregen || level != Some(1) {
            return None;
        }
        base_armor_class(items, class?.defenses.as_value()?, abilities[1]?)
    })();
    let status = SheetStatusView {
        current_hp: hp.and_then(|hp| number(&hp.value)),
        temporary_hp: hp.and_then(|hp| number(&hp.temp)),
        max_hp: max_hp.map(|value| SheetTotalView {
            value,
            basis: if has_prepared_hp(actor, items) {
                SheetTotalBasis::Prepared
            } else {
                SheetTotalBasis::Base
            },
        }),
        armor_class: armor_class.map(base_total),
        shield: active_shield(items),
    };

    let save_ranks = class
        .filter(|_| authored_pregen && level == Some(1))
        .and_then(|class| {
            let saves = class.saving_throws.as_value()?;
            Some([
                number(&class.perception),
                number(&saves.fortitude),
                number(&saves.reflex),
                number(&saves.will),
            ])
        })
        .unwrap_or([None; 4]);
    let rules = if authored_pregen {
        skill_rank_rules(actor, items)
    } else {
        [SkillRankRule::default(); SKILLS.len()]
    };
    let standard = standard_skill_ranks(system, rules, authored_pregen);
    let recorded_skill_ranks = standard.map(|(recorded, _)| recorded);
    use SkillSlug as Skill;
    let slugs = [
        Skill::Acrobatics,
        Skill::Arcana,
        Skill::Athletics,
        Skill::Crafting,
        Skill::Deception,
        Skill::Diplomacy,
        Skill::Intimidation,
        Skill::Medicine,
        Skill::Nature,
        Skill::Occultism,
        Skill::Performance,
        Skill::Religion,
        Skill::Society,
        Skill::Stealth,
        Skill::Survival,
        Skill::Thievery,
    ];
    let class_trained = class.and_then(|c| c.trained_skills.as_value()?.value.as_value());
    let background_trained = background.and_then(|b| b.trained_skills.as_value()?.value.as_value());
    let skill_ranks = std::array::from_fn(|index| {
        let at_least_trained = authored_pregen
            && [class_trained, background_trained]
                .into_iter()
                .flatten()
                .any(|taken| taken.contains(&slugs[index]));
        standard[index]
            .1
            .map(|rank| if at_least_trained { rank.max(1) } else { rank })
    });

    ActorMechanics {
        level,
        abilities,
        skill_ranks,
        recorded_skill_ranks,
        save_ranks,
        status,
    }
}

pub(super) fn project(
    record: &SourceBackedRecord,
    actor: &CharacterSource,
    source_fingerprint: &str,
    mechanics: &ActorMechanics,
    publication: Option<(&ActorPresentationView, &[EmbeddedRecordLinkView])>,
) -> Vec<SheetSectionView> {
    let ActorMechanics {
        level,
        abilities,
        skill_ranks,
        recorded_skill_ranks,
        save_ranks,
        ..
    } = *mechanics;
    let system = actor.system.as_value();
    let activities = publication
        .and_then(|(actor, _)| actor.activities.value.as_deref())
        .unwrap_or_default();
    let mut private = BTreeSet::new();
    record.visit_immediate_actor_items(|_, locator, item| {
        if !public_item(item) {
            private.insert(locator.clone());
        }
    });
    let activities: Vec<_> = activities
        .iter()
        .filter(|entry| {
            entry
                .navigation
                .owners
                .first()
                .is_none_or(|owner| !private.contains(owner))
        })
        .collect();
    let rendered_activities: BTreeSet<_> = activities
        .iter()
        .filter(|entry| {
            matches!(
                entry.kind,
                ActorActivityKindView::Strike
                    | ActorActivityKindView::Spell
                    | ActorActivityKindView::CastingEntry
            ) || (entry.kind == ActorActivityKindView::Ability && entry.family == "action")
        })
        .filter_map(|entry| entry.navigation.owners.first())
        .collect();
    let publication_actor = publication.map(|(actor, _)| actor);
    let saves = SAVES
        .iter()
        .zip(save_ranks)
        .map(|(&(_, label, ability), rank)| check(label, level, rank, abilities[ability]))
        .filter(|row| !row.facts.is_empty())
        .collect();
    let skills = std::array::from_fn(|index| {
        let (_, label, ability) = SKILLS[index];
        let mut skill = check(label, level, skill_ranks[index], abilities[ability]);
        if let Some(recorded) = recorded_skill_ranks[index]
            && Some(recorded) != skill_ranks[index]
        {
            skill
                .facts
                .push(fact_value("Recorded rank", super::rank(recorded * 2)));
        }
        (!skill.facts.is_empty()).then_some(skill)
    });

    let mut sections = PregenSections::default();
    let mut nested = Vec::new();
    record.visit_immediate_actor_items(|index, locator, item| {
        if private.contains(locator) {
            return;
        }
        let owners = vec![locator.clone()];
        let navigation = crate::definitions::record_navigation(
            record.key().clone(),
            owners.clone(),
            source_fingerprint,
        );
        if has_owned_children(item) {
            nested.push((
                owners,
                crate::presentation::node_title(SourceNodeView::Item(item)),
            ));
        }
        sections.add(
            index,
            locator,
            item,
            mechanics,
            navigation,
            rendered_activities.contains(locator),
        );
    });
    add_nested_items(&mut sections, record, source_fingerprint, nested);
    if let Some((_, owned)) = publication {
        // Character roots can carry externally admitted child links beyond the Items array.
        for link in owned.iter().filter(|link| {
            !(link.navigation.record_key == record.key().to_string()
                && link
                    .navigation
                    .owners
                    .first()
                    .is_some_and(|owner| owner.collection == "/items"))
        }) {
            let mut row = row(&link.title, Vec::new());
            row.navigation = Some(link.navigation.clone());
            row.action_cost.clone_from(&link.action_cost.value);
            if let Some(usage) = &link.usage {
                row.facts.push(fact_value("Usage", usage));
            }
            sections.other.push(row);
        }
    }
    let gear = sections.inventory_groups();
    let checks = Checks {
        attributes: abilities.map(|modifier| AttributeValue {
            modifier,
            score: None,
        }),
        defenses: actor_facts::defenses(publication_actor),
        saves,
        skills,
        lores: sections.lores,
        bonuses: Vec::new(),
    };
    let mut profile_rows = sections.identity;
    if let Some(key) = system.and_then(|s| {
        s.details
            .as_value()?
            .keyability
            .as_value()?
            .value
            .as_value()
    }) {
        profile_rows.push(compact_row(
            "Key ability",
            Some(ATTRIBUTE_LABELS[attribute_index(*key)].into()),
            Vec::new(),
        ));
    }
    profile_rows.extend(actor_facts::profile(system, publication_actor));
    let [stats, profile] = checks.sheet(profile_rows);
    let actions = project_actions(
        record,
        &activities,
        source_fingerprint,
        sections.weapon_attacks,
    );
    let spellcasting = spells::project(record, &activities);
    vec![
        stats,
        profile,
        section(SheetSectionKind::Actions, actions),
        section(
            SheetSectionKind::Progression,
            vec![
                group("Feats & features", sections.feats),
                group("Effects & conditions", sections.effects),
                group("Other entries", sections.other),
            ],
        ),
        section(SheetSectionKind::Inventory, gear),
        section(SheetSectionKind::Magic, spellcasting),
    ]
}

fn unique<T>(mut items: impl Iterator<Item = T>) -> Option<T> {
    items.next().filter(|_| items.next().is_none())
}

fn base_total(value: i64) -> SheetTotalView {
    SheetTotalView {
        value,
        basis: SheetTotalBasis::Base,
    }
}

fn check(label: &str, level: Option<i64>, rank: Option<i64>, ability: Option<i64>) -> SheetRowView {
    let rank = rank.and_then(|rank| rank.checked_mul(2));
    let (_, base) = super::preparation::check_components(level, rank, ability, true);
    let facts = [
        rank.map(|value| fact_value("Rank", super::rank(value))),
        base.map(|value| fact_value("Base modifier", format!("{value:+}"))),
    ]
    .into_iter()
    .flatten()
    .collect();
    compact_row(label, base.map(|value| format!("{value:+}")), facts)
}

fn standard_skill_ranks(
    system: Option<&CharacterSystemSource>,
    rules: [SkillRankRule; SKILLS.len()],
    authored_pregen: bool,
) -> [(Option<i64>, Option<i64>); SKILLS.len()] {
    let Some(system) = system else {
        return [(None, None); SKILLS.len()];
    };
    let default = authored_pregen.then_some(0);
    let skills = match &system.skills {
        SourcePresence::Missing => return rules.map(|rule| (None, rule.apply(default))),
        SourcePresence::Value(skills) => skills,
        _ => return [(None, None); SKILLS.len()],
    };
    let source = [
        &skills.acrobatics,
        &skills.arcana,
        &skills.athletics,
        &skills.crafting,
        &skills.deception,
        &skills.diplomacy,
        &skills.intimidation,
        &skills.medicine,
        &skills.nature,
        &skills.occultism,
        &skills.performance,
        &skills.religion,
        &skills.society,
        &skills.stealth,
        &skills.survival,
        &skills.thievery,
    ];
    std::array::from_fn(|index| {
        let recorded = source[index]
            .as_value()
            .and_then(|skill| number(&skill.rank))
            .filter(|rank| (0..=4).contains(rank));
        let initial = match source[index] {
            // Foundry initializes omitted standard skills at rank zero.
            SourcePresence::Missing => default,
            SourcePresence::Value(skill) => match &skill.rank {
                SourcePresence::Missing => default,
                _ => recorded,
            },
            _ => None,
        };
        (recorded, rules[index].apply(initial))
    })
}

#[derive(Clone, Copy, Default)]
struct SkillRankRule {
    minimum: i64,
    unresolved: bool,
}

impl SkillRankRule {
    fn apply(self, source: Option<i64>) -> Option<i64> {
        source
            .filter(|_| !self.unresolved)
            .map(|rank| rank.max(self.minimum))
    }
}

fn skill_rank_rules(
    actor: &CharacterSource,
    items: &[ItemSourcePF2e],
) -> [SkillRankRule; SKILLS.len()] {
    use atlas_record::source_record::SourceFieldView;

    let unknown = [SkillRankRule {
        minimum: 0,
        unresolved: true,
    }; SKILLS.len()];
    if !matches!(actor.effects, SourcePresence::Missing)
        && !matches!(&actor.effects, SourcePresence::Value(effects) if effects.is_empty())
    {
        return unknown;
    }
    let mut ranks = [SkillRankRule::default(); SKILLS.len()];
    for item in items {
        let item = ItemSourceView::from(item);
        let rules = match item.rules() {
            SourceFieldView::Missing => continue,
            SourceFieldView::Value(rules) => rules,
            _ => return unknown,
        };
        for rule in rules {
            if matches!(rule.ignored.as_value(), Some(JSONValue::Boolean(true))) {
                continue;
            }
            match rule.key.as_value().map(String::as_str) {
                Some("ActiveEffectLike") => {
                    let Ok(Some(SourceValue::String(path))) = rule_field(rule, "path") else {
                        return unknown;
                    };
                    if matches!(path.as_str(), "system" | "system.skills") || path.starts_with('{')
                    {
                        return unknown;
                    }
                    let Some(path) = path.strip_prefix("system.skills.") else {
                        continue;
                    };
                    if !path.ends_with(".rank") && path.contains('.') && !path.contains('{') {
                        continue;
                    }
                    let slug = path.strip_suffix(".rank").unwrap_or(path);
                    let Some(index) = SKILLS.iter().position(|(key, _, _)| *key == slug) else {
                        return unknown;
                    };
                    let rank = &mut ranks[index];
                    if let Some(minimum) = fixed_skill_upgrade(item, rule, path) {
                        rank.minimum = rank.minimum.max(minimum);
                    } else {
                        rank.unresolved = true;
                    }
                }
                Some("GrantItem")
                    if !matches!(
                        rule_field(rule, "inMemoryOnly"),
                        Ok(None | Some(SourceValue::Boolean(false)))
                    ) =>
                {
                    return unknown;
                }
                None => return unknown,
                _ => {}
            }
        }
    }
    ranks
}

fn fixed_skill_upgrade(
    item: ItemSourceView<'_>,
    rule: &RuleElementSource,
    path: &str,
) -> Option<i64> {
    if !path.ends_with(".rank")
        || !matches!(
            item,
            ItemSourceView::FeatSource(_)
                | ItemSourceView::ClassSource(_)
                | ItemSourceView::BackgroundSource(_)
        )
        || !matches!(
            rule.ignored,
            SourcePresence::Missing | SourcePresence::Value(JSONValue::Boolean(false))
        )
        || !matches!(rule.predicate, SourcePresence::Missing)
        || !matches!(rule.requires_equipped, SourcePresence::Missing)
        || !matches!(rule.requires_investment, SourcePresence::Missing)
        || !matches!(rule.remove_upon_create, SourcePresence::Missing)
        || !rule
            .additional_fields
            .fields()
            .iter()
            .all(|(key, _)| matches!(key.as_str(), "mode" | "path" | "value"))
    {
        return None;
    }
    if !matches!(rule_field(rule, "mode"), Ok(Some(SourceValue::String(mode))) if mode == "upgrade")
    {
        return None;
    }
    let Ok(Some(SourceValue::Number(rank))) = rule_field(rule, "value") else {
        return None;
    };
    rank.as_i64().filter(|rank| (0..=4).contains(rank))
}

fn attribute_index(attribute: Attribute) -> usize {
    match attribute {
        Attribute::Str => 0,
        Attribute::Dex => 1,
        Attribute::Con => 2,
        Attribute::Int => 3,
        Attribute::Wis => 4,
        Attribute::Cha => 5,
    }
}

fn first_level_attributes(
    system: &CharacterSystemSource,
    ancestry: &AncestrySystemSource,
    background: &BackgroundSystemSource,
    class: &ClassSystemSource,
    level: i64,
) -> Option<[i64; 6]> {
    let attributes = system.build.as_value()?.attributes.as_value()?;
    if !matches!(
        attributes.manual,
        SourcePresence::Missing | SourcePresence::Value(false)
    ) {
        return None;
    }
    let boosts = attributes.boosts.as_value()?;
    // Reuse the first-level boosts at subsequent standard levels only if
    // no later, variant or apex boost changes the authored progression.
    if level > 1
        && (!matches!(
            attributes.apex,
            SourcePresence::Missing | SourcePresence::Null
        ) || !boosts.additional_fields.fields().is_empty()
            || [&boosts._5, &boosts._10, &boosts._15, &boosts._20]
                .iter()
                .any(|boosts| {
                    !matches!(boosts, SourcePresence::Missing)
                        && !matches!(boosts, SourcePresence::Value(entries) if entries.is_empty())
                }))
    {
        return None;
    }
    let mut result = [0; 6];
    let mut apply = |attribute: Attribute, amount: i64| {
        result[attribute_index(attribute)] += amount;
    };
    if let Some(boosts) = ancestry.alternate_ancestry_boosts.as_value() {
        for &boost in boosts {
            apply(boost, 1);
        }
    } else {
        for (_, slot) in &ancestry.boosts.as_value()?.entries {
            if let Some(boost) = selected_attribute(slot)? {
                apply(boost, 1);
            }
        }
        for (_, slot) in &ancestry.flaws.as_value()?.entries {
            if let Some(flaw) = selected_attribute(slot)? {
                apply(flaw, -1);
            }
        }
    }
    for (_, slot) in &background.boosts.as_value()?.indexed_fields.entries {
        if let Some(boost) = selected_attribute(slot)? {
            apply(boost, 1);
        }
    }
    let class_slot = class.key_ability.as_value()?;
    let key_ability = system
        .details
        .as_value()
        .and_then(|details| details.keyability.as_value()?.value.as_value())
        .copied()
        .or_else(|| selected_attribute(class_slot).flatten());
    apply(key_ability?, 1);
    for &boost in boosts._1.as_value()? {
        apply(boost, 1);
    }
    Some(result)
}

fn selected_attribute(slot: &SourceFromSchemaAttributeSlotSchema) -> Option<Option<Attribute>> {
    let options = slot.value.as_value()?;
    match slot.selected {
        SourcePresence::Value(value) if options.contains(&value) => Some(Some(value)),
        SourcePresence::Missing | SourcePresence::Null => match options.as_slice() {
            [] => Some(None),
            [only] => Some(Some(*only)),
            _ => None,
        },
        _ => None,
    }
}

fn base_armor_class(
    items: &[ItemSourcePF2e],
    defenses: &SourceFromSchemaClassDefenseProficienciesSchema,
    dexterity: i64,
) -> Option<i64> {
    use ArmorSystemSourceCategory as Category;
    let mut worn = Vec::new();
    for item in items {
        if let ItemSourcePF2e::ArmorSource(armor) = item {
            let system = armor.system.as_value()?;
            let equipped = system.equipped.as_value()?;
            if equipped.carry_type.as_value()? == &EquippedDataCarryType::Worn
                && equipped.in_slot.as_value().copied() == Some(true)
            {
                worn.push(system);
            }
        }
    }
    let (rank, dexterity, bonus) = match worn.as_slice() {
        [] => (number(&defenses.unarmored)?, dexterity, 0),
        [armor] => {
            let rank = match armor.category.as_value()? {
                Category::Unarmored => &defenses.unarmored,
                Category::Light => &defenses.light,
                Category::Medium => &defenses.medium,
                Category::Heavy => &defenses.heavy,
                _ => return None,
            };
            let runes = armor.runes.as_value()?;
            let bonus = number(&armor.ac_bonus)?.checked_add(number(&runes.potency)?)?;
            (number(rank)?, dexterity.min(number(&armor.dex_cap)?), bonus)
        }
        _ => return None,
    };
    10_i64
        .checked_add(super::preparation::proficiency_bonus(
            1,
            rank.checked_mul(2)?,
            true,
        )?)?
        .checked_add(dexterity)?
        .checked_add(bonus)
}

// Foundry collects HP and HP-per-level modifiers from owned rule preparation.
// Treat unknown or potentially relevant effects as a base-only calculation.
fn has_prepared_hp(actor: &CharacterSource, items: &[ItemSourcePF2e]) -> bool {
    let Some(system) = actor.system.as_value() else {
        return false;
    };
    let no_custom_modifiers = match &system.custom_modifiers {
        SourcePresence::Missing => true,
        SourcePresence::Value(modifiers) => modifiers.entries.is_empty(),
        _ => false,
    };
    let no_level_bump = match &system.pfs {
        SourcePresence::Missing => true,
        SourcePresence::Value(pfs) => matches!(
            pfs.level_bump,
            SourcePresence::Missing | SourcePresence::Value(false)
        ),
        _ => false,
    };
    let no_effects = match &actor.effects {
        SourcePresence::Missing => true,
        SourcePresence::Value(effects) => effects.is_empty(),
        _ => false,
    };
    no_custom_modifiers
        && no_level_bump
        && no_effects
        && items.iter().all(|item| {
            use atlas_record::source_record::SourceFieldView;
            let view = ItemSourceView::from(item);
            if matches!(
                view,
                ItemSourceView::ConditionSource(_)
                    | ItemSourceView::EffectSource(_)
                    | ItemSourceView::AfflictionSource(_)
            ) {
                return false;
            }
            match view.rules() {
                SourceFieldView::Missing => true,
                SourceFieldView::Value(rules) => rules.iter().all(hp_disjoint_rule),
                _ => false,
            }
        })
}

fn rule_field<'a>(rule: &'a RuleElementSource, name: &str) -> Result<Option<&'a SourceValue>, ()> {
    let mut fields = rule
        .additional_fields
        .fields()
        .iter()
        .filter(|(key, _)| key == name);
    let first = fields.next();
    if fields.next().is_some() {
        return Err(());
    }
    Ok(first.map(|(_, value)| value))
}

fn hp_disjoint_rule(rule: &RuleElementSource) -> bool {
    let text = |name| match rule_field(rule, name) {
        Ok(Some(SourceValue::String(value))) => Some(value.as_str()),
        _ => None,
    };
    match rule.key.as_value().map(String::as_str) {
        Some("FlatModifier" | "AdjustModifier") => matches!(
            text("selector"),
            Some("land-speed" | "strike-damage" | "{item|_id}-damage")
        ),
        Some("ActiveEffectLike") => text("path") == Some("flags.system.ragingResistance"),
        Some("ItemAlteration") => {
            text("property") == Some("traits")
                && matches!(text("itemType"), Some("feat" | "action"))
        }
        // Normal grants create owned documents during writes. An in-memory
        // condition can be created during prepare and needs separate coverage.
        Some("GrantItem") => matches!(
            rule_field(rule, "inMemoryOnly"),
            Ok(None | Some(SourceValue::Boolean(false)))
        ),
        Some(
            "ChoiceSet" | "Resistance" | "Note" | "TokenLight" | "Strike" | "RollOption"
            | "TokenEffectIcon",
        ) => true,
        _ => false,
    }
}

fn active_shield(items: &[ItemSourcePF2e]) -> Option<SheetShieldView> {
    let (name, system) = unique(items.iter().filter_map(|item| {
        let ItemSourcePF2e::ShieldSource(shield) = item else {
            return None;
        };
        let system = shield.system.as_value()?;
        let equipped = system.equipped.as_value()?;
        (equipped.carry_type.as_value()? == &EquippedDataCarryType::Held
            && number(&equipped.hands_held).is_some_and(|hands| hands > 0)
            && matches!(
                system.container_id,
                SourcePresence::Missing | SourcePresence::Null
            )
            && publicly_identified(&system.identification))
        .then_some((shield.name.as_value()?, system))
    }))?;
    let hp = system.hp.as_value();
    let max_hp = hp.and_then(|hp| number(&hp.max)).filter(|max| *max > 0);
    Some(SheetShieldView {
        name: name.clone(),
        current_hp: hp.and_then(|hp| number(&hp.value)),
        max_hp,
        hardness: number(&system.hardness),
        broken_threshold: max_hp.map(|hp| hp.div_euclid(2)),
        raised: None,
    })
}

fn publicly_identified(identification: &SourcePresence<IdentificationSource>) -> bool {
    match identification {
        SourcePresence::Missing | SourcePresence::Null => true,
        SourcePresence::Value(value) => {
            value.status.as_value() == Some(&IdentificationStatus::Identified)
        }
        SourcePresence::Invalid(_) => false,
    }
}

// Raw activity rows are not by themselves sufficient evidence for public
// reading: physical identification and authored effect visibility still apply.
fn public_item(item: ItemSourceView<'_>) -> bool {
    macro_rules! physical {
        ($source:expr) => {
            match &$source.system {
                SourcePresence::Missing | SourcePresence::Null => true,
                SourcePresence::Value(system) => publicly_identified(&system.identification),
                SourcePresence::Invalid(_) => false,
            }
        };
    }
    use ItemSourceView as Item;
    match item {
        Item::AmmoSource(source) => physical!(source),
        Item::ArmorSource(source) => physical!(source),
        Item::BookSource(source) => physical!(source),
        Item::ConsumableSource(source) => physical!(source),
        Item::ContainerSource(source) => physical!(source),
        Item::EquipmentSource(source) => physical!(source),
        Item::ShieldSource(source) => physical!(source),
        Item::TreasureSource(source) => physical!(source),
        Item::WeaponSource(source) => physical!(source),
        Item::EffectSource(source) => match &source.system {
            SourcePresence::Missing | SourcePresence::Null => true,
            SourcePresence::Value(system) => {
                matches!(
                    system.unidentified,
                    SourcePresence::Missing | SourcePresence::Value(false)
                )
            }
            SourcePresence::Invalid(_) => false,
        },
        _ => true,
    }
}

fn has_owned_children(item: ItemSourceView<'_>) -> bool {
    macro_rules! subitems {
        ($source:expr) => {
            $source
                .system
                .as_value()
                .and_then(|system| system.subitems.as_value())
                .is_some_and(|items| !items.is_empty())
        };
    }
    use ItemSourceView as Item;
    match item {
        Item::ArmorSource(source) => subitems!(source),
        Item::EquipmentSource(source) => subitems!(source),
        Item::ShieldSource(source) => subitems!(source),
        Item::WeaponSource(source) => subitems!(source),
        Item::ConsumableSource(source) => source
            .system
            .as_value()
            .and_then(|system| system.spell.as_value())
            .is_some(),
        _ => false,
    }
}

fn add_nested_items(
    sections: &mut PregenSections,
    record: &SourceBackedRecord,
    source_fingerprint: &str,
    mut pending: Vec<(Vec<OwnedContentLocator>, String)>,
) {
    let mut next = 0;
    while let Some((owners, title)) = pending.get(next).cloned() {
        next += 1;
        record.visit_immediate_children(&owners, |child, node| {
            let SourceNodeView::Item(item) = node else {
                return;
            };
            if !public_item(item) {
                return;
            }
            let name = crate::presentation::node_title(node);
            let mut row = row(&name, vec![fact_value("Contained in", &title)]);
            row.action_cost = crate::presentation::item_action_cost(item).value;
            row.navigation = Some(crate::definitions::record_navigation(
                record.key().clone(),
                child.to_vec(),
                source_fingerprint,
            ));
            if has_owned_children(item) {
                pending.push((child.to_vec(), name));
            }
            sections.nested.push(row);
        });
    }
}

#[derive(Default)]
struct PregenSections {
    identity: Vec<SheetRowView>,
    feats: Vec<SheetRowView>,
    weapons: Vec<SheetRowView>,
    weapon_attacks: Vec<SheetRowView>,
    armor: Vec<SheetRowView>,
    ammunition: Vec<SheetRowView>,
    effects: Vec<SheetRowView>,
    other: Vec<SheetRowView>,
    nested: Vec<SheetRowView>,
    gear: Vec<(Option<String>, SheetRowView)>,
    containers: Vec<(Option<String>, SheetRowView)>,
    lores: Vec<SheetRowView>,
}

impl PregenSections {
    fn add(
        &mut self,
        index: usize,
        locator: &atlas_domain::OwnedContentLocator,
        item: ItemSourceView<'_>,
        mechanics: &ActorMechanics,
        navigation: atlas_app_model::RecordNavigationView,
        has_activity: bool,
    ) {
        use ItemSourceView as Item;
        let name = crate::presentation::node_title(SourceNodeView::Item(item));
        let occurrence_id = Some(match &locator.identity {
            atlas_domain::OwnedContentIdentity::Stable(id) => id.to_string(),
            _ => format!("item-{index}"),
        });
        let profile_label = match item {
            Item::AncestrySource(_) => Some("Ancestry"),
            Item::HeritageSource(_) => Some("Heritage"),
            Item::ClassSource(_) => Some("Class"),
            Item::BackgroundSource(_) => Some("Background"),
            Item::DeitySource(_) => Some("Deity"),
            _ => None,
        };
        if let Some(label) = profile_label {
            let mut row = compact_row(label, Some(name), Vec::new());
            row.occurrence_id = occurrence_id;
            row.summary_help = Some(atlas_app_model::ReferenceHelpView {
                definition_key: None,
                destination: atlas_app_model::ReferenceDestinationView::Record {
                    navigation: navigation.into(),
                },
            });
            self.identity.push(row);
            return;
        }
        let mut row = owned::row_for_item(item, &name);
        row.navigation = Some(navigation);
        row.occurrence_id = occurrence_id;
        if let Some(bulk) = item.physical_bulk().value() {
            row.facts.push(fact_value("Bulk", bulk));
        }
        let mut parent = None;
        let mut carry = None;
        macro_rules! physical {
            ($source:expr) => {{
                let system = $source.system.as_value();
                if let Some(system) = system {
                    parent = system.container_id.as_value().cloned();
                    carry = system
                        .equipped
                        .as_value()
                        .and_then(|eq| eq.carry_type.as_value())
                        .copied();
                }
                system
            }};
        }
        let target = match item {
            Item::FeatSource(feat) => {
                if let Some(taken) = feat
                    .system
                    .as_value()
                    .and_then(|system| system.level.as_value())
                    .and_then(|level| number(&level.taken))
                {
                    row.facts.push(role_fact(
                        SheetFactRole::AcquiredLevel,
                        "Acquired at level",
                        taken,
                    ));
                }
                Some(&mut self.feats)
            }
            Item::LoreSource(lore) => {
                let rank = lore
                    .system
                    .as_value()
                    .and_then(|s| number(&s.proficient.as_value()?.value));
                let mut lore = check(&name, mechanics.level, rank, mechanics.abilities[3]);
                lore.navigation = row.navigation;
                lore.occurrence_id = row.occurrence_id;
                self.lores.push(lore);
                return;
            }
            Item::WeaponSource(source) => {
                physical!(source);
                if matches!(
                    carry,
                    Some(EquippedDataCarryType::Held | EquippedDataCarryType::Worn)
                ) && let (Some(dice), Some(faces)) = (
                    item.weapon_damage_dice().value(),
                    item.weapon_damage_die_faces().value(),
                ) && dice.as_u64().is_some_and(|value| value > 0)
                {
                    let kind = item
                        .weapon_damage_type()
                        .value()
                        .and_then(|kind| serde_json::to_value(kind).ok())
                        .and_then(|value| value.as_str().map(str::to_owned))
                        .unwrap_or_default();
                    let damage = format!("{dice}d{faces} {kind}");
                    let mut attack =
                        super::row(&name, vec![fact_value("Base damage", damage.trim())]);
                    attack.navigation = row.navigation.clone();
                    attack.action_cost = Some(crate::presentation::casting_cost("1"));
                    self.weapon_attacks.push(attack);
                }
                Some(&mut self.weapons)
            }
            Item::ArmorSource(source) => {
                physical!(source);
                Some(&mut self.armor)
            }
            Item::ShieldSource(source) => {
                physical!(source);
                Some(&mut self.armor)
            }
            Item::AmmoSource(source) => {
                physical!(source);
                Some(&mut self.ammunition)
            }
            Item::BookSource(source) => {
                physical!(source);
                None
            }
            Item::EquipmentSource(source) => {
                physical!(source);
                None
            }
            Item::ConsumableSource(source) => {
                physical!(source);
                None
            }
            Item::ContainerSource(source) => {
                let system = physical!(source);
                if let Some(capacity) =
                    system.and_then(|system| system.bulk.as_value()?.capacity.as_value())
                {
                    row.facts.push(fact_value("Capacity", capacity));
                }
                let id = source._id.as_value().cloned();
                row.kind = Some(SheetRowKind::ContainerMetadata);
                if let Some(parent) = parent.take() {
                    row.facts.push(fact_value("Parent container", parent));
                }
                append_carry(&mut row, carry);
                self.containers.push((id, row));
                return;
            }
            Item::TreasureSource(source) => {
                if let Some(system) = source.system.as_value() {
                    parent = system.container_id.as_value().cloned();
                }
                None
            }
            Item::ConditionSource(_) | Item::EffectSource(_) | Item::AfflictionSource(_) => {
                if let Some(value) = item.authored_condition_value() {
                    row.facts.push(fact_value("Value", value));
                }
                Some(&mut self.effects)
            }
            Item::KitSource(_) => None,
            _ if has_activity => return,
            _ => Some(&mut self.other),
        };
        append_carry(&mut row, carry);
        if let Some(target) = target.filter(|_| parent.is_none()) {
            target.push(row);
        } else {
            self.gear.push((parent, row));
        }
    }

    fn inventory_groups(&mut self) -> Vec<SheetGroupView> {
        let mut groups = vec![
            typed_group(
                SheetGroupKind::Weapons,
                "Weapons",
                std::mem::take(&mut self.weapons),
            ),
            typed_group(
                SheetGroupKind::Armor,
                "Armor & shields",
                std::mem::take(&mut self.armor),
            ),
            typed_group(
                SheetGroupKind::Gear,
                "Ammunition",
                std::mem::take(&mut self.ammunition),
            ),
        ];
        for (id, metadata) in std::mem::take(&mut self.containers) {
            let mut container = typed_group(
                SheetGroupKind::Container,
                metadata.label.clone(),
                vec![metadata],
            );
            if let Some(id) = id {
                container.rows.extend(
                    self.gear
                        .extract_if(.., |(parent, _)| parent.as_ref() == Some(&id))
                        .map(|(_, row)| row),
                );
                container.container_id = Some(id);
            }
            groups.push(container);
        }
        groups.push(typed_group(
            SheetGroupKind::Gear,
            "Gear",
            self.gear.drain(..).map(|(_, row)| row).collect(),
        ));
        groups.push(typed_group(
            SheetGroupKind::Gear,
            "Contained items",
            std::mem::take(&mut self.nested),
        ));
        groups
    }
}

fn project_actions(
    record: &SourceBackedRecord,
    activities: &[&ActorActivityView],
    source_fingerprint: &str,
    weapons: Vec<SheetRowView>,
) -> Vec<SheetGroupView> {
    use atlas_app_model::ActorActivityKindView as Kind;
    let strikes = activities
        .iter()
        .copied()
        .filter(|activity| activity.kind == Kind::Strike)
        .map(activity_row)
        .chain(weapons)
        .collect();
    let actions = activities
        .iter()
        .copied()
        .filter(|activity| {
            activity.kind == Kind::Ability
                && (activity.family == "action"
                    || activity.family == "feat"
                        && activity
                            .action_cost
                            .value
                            .as_ref()
                            .is_some_and(|cost| cost.label != "passive"))
        })
        .map(|activity| {
            let mut row = activity_row(activity);
            row.granted_by = grant_origin(record, &activity.navigation.owners, source_fingerprint);
            row
        })
        .collect();
    let mut groups = vec![group("Strikes", strikes)];
    groups.extend(action_groups(actions));
    groups
}

fn grant_origin(
    record: &SourceBackedRecord,
    owners: &[atlas_domain::OwnedContentLocator],
    source_fingerprint: &str,
) -> Option<atlas_app_model::SheetGrantView> {
    let SourceNodeView::Item(ItemSourceView::AbilitySource(action)) = record.node_at(owners)?
    else {
        return None;
    };
    let (_, flags) = unique(
        action
            .flags
            .as_value()?
            .entries
            .iter()
            .filter(|(key, _)| key == "pf2e"),
    )?;
    let granting_id = flags.granted_by.as_value()?.id.as_value()?;
    let target = atlas_domain::OwnedContentLocator {
        collection: "/items".into(),
        identity: atlas_domain::OwnedContentIdentity::Stable(granting_id.clone()),
    };
    let SourceNodeView::Item(ItemSourceView::FeatSource(feat)) =
        record.node_at(std::slice::from_ref(&target))?
    else {
        return None;
    };
    Some(atlas_app_model::SheetGrantView {
        label: feat.name.as_value()?.clone(),
        navigation: crate::definitions::record_navigation(
            record.key().clone(),
            vec![target],
            source_fingerprint,
        ),
    })
}

fn activity_row(activity: &atlas_app_model::ActorActivityView) -> SheetRowView {
    let mut row = row(&activity.title, Vec::new());
    row.navigation = Some(activity.navigation.clone());
    row.action_cost = activity.action_cost.value.clone().or_else(|| {
        (activity.kind == atlas_app_model::ActorActivityKindView::Strike)
            .then(|| crate::presentation::casting_cost("1"))
    });
    add_facts(
        &mut row.facts,
        [
            ("Usage", activity.usage.clone()),
            (
                "Attack",
                activity.attack.value.as_ref().map(ToString::to_string),
            ),
            (
                "DC",
                activity
                    .difficulty_class
                    .value
                    .as_ref()
                    .map(ToString::to_string),
            ),
            (
                "Tradition",
                activity
                    .casting_tradition
                    .value
                    .as_ref()
                    .map(|tradition| tradition.label.clone()),
            ),
            ("Preparation", activity.preparation.value.clone()),
            (
                "Rank",
                activity
                    .authored_cast_rank
                    .value
                    .as_ref()
                    .or(activity.base_rank.value.as_ref())
                    .map(ToString::to_string),
            ),
            (
                "Focus pool",
                activity
                    .focus_capacity
                    .value
                    .as_ref()
                    .map(ToString::to_string),
            ),
        ],
    );
    for damage in activity.damage.value.iter().flatten() {
        if let Some(formula) = &damage.formula.value {
            let display = damage.damage_type.value.as_ref().map_or_else(
                || formula.clone(),
                |kind| format!("{formula} {}", kind.label),
            );
            row.facts.push(fact_value("Damage", display));
        }
    }
    row
}

fn append_carry(row: &mut SheetRowView, carry: Option<EquippedDataCarryType>) {
    if let Some(carry) = carry {
        let label = match carry {
            EquippedDataCarryType::Held => "Held",
            EquippedDataCarryType::Worn => "Worn",
            EquippedDataCarryType::Stowed => "Stowed",
            EquippedDataCarryType::Dropped => "Dropped",
            EquippedDataCarryType::Attached => "Attached",
            EquippedDataCarryType::Implanted => "Implanted",
            EquippedDataCarryType::Installed => "Installed",
        };
        row.facts
            .push(role_fact(SheetFactRole::State, "Carry", label));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_foundry_model::{FoundryDocumentSource, SourceContext, parse_actor_source_pf2e};

    fn test_sheet(record: &SourceBackedRecord, actor: &CharacterSource) -> CharacterSheetView {
        let mechanics = prepare_mechanics(actor, true);
        let mut sections = project(record, actor, "test-source", &mechanics, None);
        assign_occurrence_ids(&mut sections);
        CharacterSheetView {
            name: actor.name.as_value().cloned().unwrap_or_default(),
            level: mechanics.level,
            status: mechanics.status,
            has_additional_details: false,
            sections,
        }
    }

    #[test]
    fn missing_ranks_stay_unknown_for_non_foundry_character_input() {
        let ActorSourcePF2e::CharacterSource(actor) = parse_actor_source_pf2e(
            SourceContext::new("character:manual", "manual.json", ""),
            br#"{"name":"Fern","type":"character","system":{
                "details":{"level":{"value":2}},"skills":{"acrobatics":{"rank":0}}
            }}"#,
        )
        .unwrap() else {
            panic!("character")
        };
        let mechanics = prepare_mechanics(&actor, false);
        let acrobatics = SKILLS
            .iter()
            .position(|(slug, _, _)| *slug == "acrobatics")
            .unwrap();
        assert_eq!(mechanics.skill_ranks[acrobatics], Some(0));
        assert_eq!(mechanics.skill_ranks.iter().flatten().count(), 1);
        assert_eq!(mechanics.save_ranks, [None; SAVES.len()]);
        assert_eq!(mechanics.status, SheetStatusView::default());
    }

    #[test]
    fn unresolved_rank_rules_keep_the_recorded_rank_without_a_modifier() {
        let fixture = br#"{"_id":"rankEvidence0001","name":"Scholar","type":"character",
            "system":{"details":{"level":{"value":5}},"abilities":{"cha":{"mod":2}},
                "skills":{"diplomacy":{"rank":2}}},
            "items":[{"_id":"skillUpgrade0001","name":"Scholar","type":"background",
                "system":{"rules":[{"key":"ActiveEffectLike","mode":"upgrade","value":1,
                    "path":"system.skills.{item|flags.system.rulesSelections.scholar}.rank"}]}}]}"#;
        let admitted = atlas_foundry_model::admit_document_source(
            "Actor",
            SourceContext::new("paizo-pregens:rankEvidence0001", "scholar.json", ""),
            fixture,
        )
        .unwrap();
        let record = SourceBackedRecord::new("paizo-pregens", admitted.model.unwrap()).unwrap();
        let FoundryDocumentSource::Actor(outer) = record.source() else {
            panic!("actor")
        };
        let ActorSourcePF2e::CharacterSource(actor) = outer.as_ref() else {
            panic!("character")
        };
        let sheet = test_sheet(&record, actor);
        let diplomacy = sheet
            .sections
            .iter()
            .flat_map(|section| &section.groups)
            .find(|group| group.kind == Some(SheetGroupKind::Skills))
            .unwrap()
            .rows
            .iter()
            .find(|row| row.label == "Diplomacy")
            .unwrap();
        assert_eq!(diplomacy.summary_value, None);
        assert_eq!(diplomacy.facts, [fact_value("Recorded rank", "Expert")]);
    }

    #[test]
    fn level_two_base_hp_uses_verified_cutie_boosts_and_independent_current_hp() {
        let fixture = br#"{
            "_id":"3CFSogQTXi0GTrpW","name":"Cutie Killstuff","type":"character",
            "system":{
                "details":{"level":{"value":2},"keyability":{"value":"str"}},
                "attributes":{"hp":{"value":34,"temp":0}},
                "build":{"attributes":{"boosts":{"1":["str","dex","con","wis"]}}}
            },
            "items":[
                {"_id":"cutiePoppet00001","name":"Poppet","type":"ancestry","system":{
                    "hp":6,"boosts":{"0":{"value":["con"]},"1":{"value":["cha"]},
                    "2":{"selected":"str","value":["str","dex","con","int","wis","cha"]}},"flaws":{"0":{"value":["dex"]}}}},
                {"_id":"cutieDisciple001","name":"Martial Disciple","type":"background","system":{
                    "boosts":{"0":{"selected":"str","value":["dex","str"]},
                    "1":{"selected":"dex","value":["cha","con","dex","int","str","wis"]}}}},
                {"_id":"cutieBarbarian01","name":"Barbarian","type":"class","system":{
                    "hp":12,"keyAbility":{"value":["str"]}}}
            ]
        }"#;
        let bytes = std::env::var_os("ATLAS_PF2E_SOURCE").map(|root| {
            std::fs::read(
                std::path::Path::new(&root)
                    .join("packs/pf2e/paizo-pregens/the-great-toy-heist/cutie-killstuff.json"),
            )
            .unwrap()
        });
        let mut raw: serde_json::Value =
            serde_json::from_slice(bytes.as_deref().unwrap_or(fixture)).unwrap();
        for (extra, expected) in [(0, 34), (1, 36)] {
            let class = raw["items"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .find(|item| item["type"] == "class")
                .unwrap();
            class["system"]["hp"] = (12 + extra).into();
            let ActorSourcePF2e::CharacterSource(actor) = parse_actor_source_pf2e(
                SourceContext::new("paizo-pregens:3CFSogQTXi0GTrpW", "cutie-killstuff.json", ""),
                &serde_json::to_vec(&raw).unwrap(),
            )
            .unwrap() else {
                panic!("character")
            };
            let mechanics = prepare_mechanics(&actor, true);
            assert_eq!(mechanics.level, Some(2));
            assert_eq!(mechanics.abilities[2], Some(2));
            assert_eq!(mechanics.status.current_hp, Some(34));
            assert_eq!(mechanics.status.max_hp.map(|hp| hp.value), Some(expected));
        }
    }

    fn sheet_destinations(
        sections: &[SheetSectionView],
    ) -> impl Iterator<Item = &atlas_app_model::RecordNavigationView> {
        use atlas_app_model::ReferenceDestinationView;
        let groups = sections.iter().flat_map(|section| &section.groups);
        let rows = groups.clone().flat_map(|group| &group.rows);
        let exact_rows = rows.filter_map(|row| {
            row.navigation.as_ref().or_else(|| {
                let ReferenceDestinationView::Record { navigation } =
                    &row.summary_help.as_ref()?.destination
                else {
                    return None;
                };
                Some(navigation.as_ref())
            })
        });
        let exact_spells = groups
            .flat_map(|group| &group.spell_ranks)
            .flat_map(|rank| rank.known.iter().chain(&rank.prepared))
            .filter_map(|spell| spell.navigation.as_ref());
        exact_rows.chain(exact_spells)
    }

    #[test]
    fn pinned_pregen_owned_facts_remain_reachable() {
        let Some(root) = std::env::var_os("ATLAS_PF2E_SOURCE") else {
            return;
        };
        fn collect_files(path: &std::path::Path, files: &mut Vec<std::path::PathBuf>) {
            for entry in std::fs::read_dir(path).unwrap() {
                let entry = entry.unwrap();
                let path = entry.path();
                if entry.file_type().unwrap().is_dir() {
                    collect_files(&path, files);
                } else if path
                    .extension()
                    .is_some_and(|extension| extension == "json")
                {
                    files.push(path);
                }
            }
        }
        let mut files = Vec::new();
        collect_files(
            &std::path::Path::new(&root).join("packs/pf2e/paizo-pregens"),
            &mut files,
        );
        let mut checked_actors = 0;
        let mut checked_owned = 0;
        let mut checked_higher_level = 0;
        for path in files {
            let bytes = std::fs::read(&path).unwrap();
            let source: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            if source["type"] != "character" {
                continue;
            }
            let id = source["_id"].as_str().unwrap();
            let admitted = atlas_foundry_model::admit_document_source(
                "Actor",
                SourceContext::new(format!("paizo-pregens:{id}"), path.to_string_lossy(), ""),
                &bytes,
            )
            .unwrap();
            let record = SourceBackedRecord::new("paizo-pregens", admitted.model.unwrap()).unwrap();
            let FoundryDocumentSource::Actor(outer) = record.source() else {
                panic!("actor")
            };
            let ActorSourcePF2e::CharacterSource(actor) = outer.as_ref() else {
                panic!("character")
            };
            let checked = crate::presentation::actor::authored_actor(
                &record,
                SourceNodeView::from(record.source()),
                "test-source",
                None,
            );
            let mechanics = prepare_mechanics(actor, true);
            checked_actors += 1;
            checked_higher_level += usize::from(mechanics.level.is_some_and(|level| level > 1));
            let sections = project(
                &record,
                actor,
                "test-source",
                &mechanics,
                Some((&checked, &[])),
            );
            let reached: BTreeSet<_> = sheet_destinations(&sections)
                .map(|destination| destination.owners.as_slice())
                .collect();
            // The generic checked actor provides the baseline destinations independently
            // of sheet placement. Use authored visibility as the public eligibility oracle.
            for activity in checked.activities.value.iter().flatten() {
                let owner = &activity.navigation.owners[0];
                let items = source["items"].as_array().unwrap();
                let item = match &owner.identity {
                    atlas_domain::OwnedContentIdentity::Stable(id) => {
                        items.iter().find(|item| item["_id"] == id.as_str())
                    }
                    atlas_domain::OwnedContentIdentity::SnapshotLocal { index } => {
                        items.get(*index)
                    }
                }
                .unwrap();
                let system = &item["system"];
                let exposed = system["identification"]["status"]
                    .as_str()
                    .is_none_or(|status| status == "identified")
                    && !(item["type"] == "effect" && system["unidentified"] == true);
                assert_eq!(
                    reached.contains(activity.navigation.owners.as_slice()),
                    exposed,
                    "coverage of {id}: {} ({:?})",
                    activity.title,
                    activity.navigation.owners
                );
                if exposed {
                    assert!(
                        record.node_at(&activity.navigation.owners).is_some(),
                        "exact addressed item must exist on the published actor"
                    );
                    checked_owned += 1;
                }
            }
        }
        assert_eq!(checked_actors, 59);
        assert_eq!(checked_higher_level, 40);
        assert!(checked_owned > 1_000);
        eprintln!(
            "checked {checked_actors} pinned pregens ({checked_higher_level} above level 1) and {checked_owned} admitted items"
        );
    }

    #[test]
    fn nested_public_items_keep_exact_addresses_and_inherit_parent_visibility() {
        let fixture = br#"{"_id":"nestedPregen0001","name":"Ownership","type":"character","items":[
            {"_id":"nestedPublic0001","name":"Public pack","type":"equipment","system":{
                "subitems":[
                    {"_id":"nestedCharm00001","type":"equipment","name":"Readable charm","system":{}},
                    {"_id":"nestedShy0000001","type":"equipment","name":"Unidentified charm","system":{
                        "identification":{"status":"unidentified"}
                    }}
                ]
            }},
            {"_id":"nestedHidden0001","name":"Unidentified parent","type":"equipment","system":{
                "identification":{"status":"unidentified"},
                "subitems":[
                    {"_id":"nestedSecret0001","type":"equipment","name":"Hidden descendant","system":{}}
                ]
            }}
        ]}"#;
        let record = SourceBackedRecord::new(
            "paizo-pregens",
            atlas_foundry_model::admit_document_source(
                "Actor",
                SourceContext::new("paizo-pregens:nestedPregen0001", "nested.json", ""),
                fixture,
            )
            .unwrap()
            .model
            .unwrap(),
        )
        .unwrap();
        let FoundryDocumentSource::Actor(actor) = record.source() else {
            panic!("actor")
        };
        let ActorSourcePF2e::CharacterSource(actor) = actor.as_ref() else {
            panic!("character")
        };
        let authored = crate::presentation::actor::authored_actor(
            &record,
            SourceNodeView::from(record.source()),
            "test-source",
            None,
        );
        let sections = project(
            &record,
            actor,
            "test-source",
            &prepare_mechanics(actor, true),
            Some((&authored, &[])),
        );
        let readable: Vec<_> = sheet_destinations(&sections)
            .map(|destination| {
                let exact = record
                    .node_at(&destination.owners)
                    .expect("exact owned source exists");
                (
                    crate::presentation::node_title(exact),
                    destination.owners.len(),
                )
            })
            .collect();
        assert_eq!(
            readable,
            [("Public pack".into(), 1), ("Readable charm".into(), 2)]
        );
    }

    #[test]
    fn complete_generated_item_families_have_one_primary_destination() {
        let families = [
            "action",
            "affliction",
            "ammo",
            "ancestry",
            "armor",
            "background",
            "book",
            "campaignFeature",
            "class",
            "condition",
            "consumable",
            "backpack",
            "deity",
            "effect",
            "equipment",
            "feat",
            "heritage",
            "kit",
            "lore",
            "melee",
            "shield",
            "spell",
            "spellcastingEntry",
            "treasure",
            "weapon",
        ];
        let definitions: Vec<_> = families
            .iter()
            .enumerate()
            .map(|(index, family)| {
                serde_json::json!({
                    "_id": format!("coverage{index:08}"),
                    "type": family,
                    "name": format!("Owned {family}"),
                    "system": {}
                })
            })
            .collect();
        let fixture = serde_json::json!({
            "_id":"coveragePregen01","name":"Coverage roots","type":"character",
            "system":{"attributes":{"resistances":[{"type":"physical","value":4}]}},
            "items": definitions
        });
        let actor = parse_actor_source_pf2e(
            SourceContext::new("paizo-pregens:coveragePregen01", "coverage.json", ""),
            &serde_json::to_vec(&fixture).unwrap(),
        )
        .unwrap();
        let record = SourceBackedRecord::new(
            "paizo-pregens",
            FoundryDocumentSource::Actor(Box::new(actor)),
        )
        .unwrap();
        let FoundryDocumentSource::Actor(actor) = record.source() else {
            panic!("actor")
        };
        let ActorSourcePF2e::CharacterSource(actor) = actor.as_ref() else {
            panic!("character")
        };
        let generic = crate::presentation::actor::authored_actor(
            &record,
            SourceNodeView::from(record.source()),
            "test-source",
            None,
        );
        let sections = project(
            &record,
            actor,
            "test-source",
            &prepare_mechanics(actor, true),
            Some((&generic, &[])),
        );
        let rows = sections
            .iter()
            .flat_map(|section| &section.groups)
            .flat_map(|group| &group.rows);
        let destinations: Vec<_> = sheet_destinations(&sections)
            .map(|destination| destination.owners.as_slice())
            .collect();
        let mut missing = BTreeSet::new();
        for (index, family) in families.iter().enumerate() {
            let locator = OwnedContentLocator {
                collection: "/items".into(),
                identity: atlas_domain::OwnedContentIdentity::Stable(format!("coverage{index:08}")),
            };
            if destinations
                .iter()
                .filter(|owners| **owners == std::slice::from_ref(&locator))
                .count()
                != 1
            {
                missing.insert(*family);
            }
        }
        assert!(
            missing.is_empty(),
            "missing or repeated item destinations: {missing:?}"
        );
        assert!(
            rows.filter(|row| row.label == "Resistances")
                .any(|row| row.summary_value.as_deref() == Some("Physical 4"))
        );
    }

    #[test]
    fn prepares_standard_bases_at_the_authored_level() {
        // The small fixture exercises the same fields as the pinned Amiri
        // actor. An environment with the checked source can use the full actor.
        let fixture = br#"{
            "_id":"mNi2TMNlXcaduR2A","name":"Amiri","type":"character",
            "system":{
                "details":{"level":{"value":1},"keyability":{"value":"str"}},
                "attributes":{"hp":{"value":22,"temp":0}},
                "build":{"attributes":{"boosts":{"1":["dex","str","con","cha"]}}},
                "skills":{"acrobatics":{"rank":1},"nature":{"rank":1},"survival":{"rank":1}}
            },
            "items":[
                {"_id":"he9KU0ohpY2eVI5Y","name":"Human","type":"ancestry","system":{
                    "hp":8,"boosts":{"0":{"selected":"str","value":["str"]},"1":{"selected":"con","value":["con"]}},"flaws":{}}},
                {"_id":"28cztBGmr1ESDMvV","name":"Warrior","type":"background","system":{
                    "boosts":{"0":{"selected":"str","value":["str"]},"1":{"selected":"dex","value":["dex"]}}}},
                {"_id":"YdmDCaMY8uePcU8a","name":"Barbarian","type":"class","system":{
                    "hp":12,"keyAbility":{"value":["str"]},
                    "perception":2,"savingThrows":{"fortitude":2,"reflex":1,"will":2},
                    "defenses":{"unarmored":1,"light":1,"medium":1,"heavy":0}}},
                {"_id":"oh1IXg6intLJLae1","name":"Hide Armor","type":"armor","system":{
                    "acBonus":3,"category":"medium","dexCap":2,"runes":{"potency":0},
                    "equipped":{"carryType":"worn","handsHeld":0,"inSlot":true}}}
            ]
        }"#;
        let bytes = std::env::var_os("ATLAS_PF2E_SOURCE").map(|root| {
            std::fs::read(
                std::path::Path::new(&root)
                    .join("packs/pf2e/paizo-pregens/beginner-box/amiri-beginner-box.json"),
            )
            .unwrap()
        });
        let bytes = bytes.as_deref().unwrap_or(fixture);
        let actor = parse_actor_source_pf2e(
            SourceContext::new("paizo-pregens:mNi2TMNlXcaduR2A", "amiri.json", ""),
            bytes,
        )
        .unwrap();
        let record = SourceBackedRecord::new(
            "paizo-pregens",
            FoundryDocumentSource::Actor(Box::new(actor)),
        )
        .unwrap();
        let FoundryDocumentSource::Actor(actor) = record.source() else {
            panic!("actor")
        };
        let ActorSourcePF2e::CharacterSource(actor) = actor.as_ref() else {
            panic!("character")
        };
        let sheet = test_sheet(&record, actor);
        assert_eq!(
            (sheet.status.current_hp, sheet.status.max_hp),
            (
                Some(22),
                Some(SheetTotalView {
                    value: 22,
                    basis: SheetTotalBasis::Prepared
                })
            )
        );
        assert_eq!(sheet.status.temporary_hp, Some(0));
        assert_eq!(sheet.status.armor_class, Some(base_total(18)));
        assert!(sheet.status.shield.is_none());
        let checks = &sheet.sections[0];
        assert_eq!(checks.kind, SheetSectionKind::Stats);
        let first_groups: Vec<_> = checks
            .groups
            .iter()
            .take(3)
            .map(|group| group.label.as_str())
            .collect();
        assert_eq!(first_groups, ["Attributes", "Perception & saves", "Skills"]);
        let strength = &checks.groups[0].rows[0];
        assert_eq!(
            (strength.label.as_str(), strength.summary_value.as_deref()),
            ("Strength", Some("+4"))
        );
        let saves = &checks.groups[1].rows;
        let fortitude = saves.iter().find(|row| row.label == "Fortitude").unwrap();
        assert_eq!(fortitude.summary_value.as_deref(), Some("+7"));
        let skills = &checks.groups[2].rows;
        assert_eq!(skills.len(), 16);
        let arcana = skills.iter().find(|row| row.label == "Arcana").unwrap();
        assert_eq!(arcana.summary_value.as_deref(), Some("+0"));
        assert!(
            arcana
                .facts
                .iter()
                .any(|fact| fact.label == "Rank" && fact.value == "Untrained")
        );
        let profile = &sheet.sections[1];
        assert_eq!(profile.kind, SheetSectionKind::Profile);
        assert_eq!(profile.groups[0].rows[0].label, "Ancestry");
        assert_eq!(
            profile.groups[0].rows[0].summary_value.as_deref(),
            Some("Human")
        );
        assert!(profile.groups[0].rows[0].summary_help.is_some());
        assert_eq!(
            profile.groups[0]
                .rows
                .iter()
                .find(|row| row.label == "Key ability")
                .and_then(|row| row.summary_value.as_deref()),
            Some("Strength")
        );
        let mut altered = serde_json::from_slice::<serde_json::Value>(bytes).unwrap();
        altered["system"]["skills"]["medicine"] = serde_json::json!({"rank":0});
        altered["items"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!({
                "_id":"otherRule0000001","name":"Unmodeled change","type":"feat",
                "system":{"rules":[
                    {"key":"FlatModifier","selector":"hp-per-level","value":1},
                    {"key":"ActiveEffectLike","path":"system.skills.arcana.rank","mode":"upgrade","value":1},
                    {"key":"ActiveEffectLike","path":"system.skills.medicine.rank","mode":"upgrade","value":1,"predicate":["target:trait:humanoid"]}
                ]}
            }));
        let altered = serde_json::to_vec(&altered).unwrap();
        let ActorSourcePF2e::CharacterSource(altered) = parse_actor_source_pf2e(
            SourceContext::new("paizo-pregens:mNi2TMNlXcaduR2A", "amiri.json", ""),
            &altered,
        )
        .unwrap() else {
            panic!("character")
        };
        let sheet = test_sheet(&record, &altered);
        assert_eq!(sheet.status.max_hp, Some(base_total(22)));
        let skills = &sheet.sections[0].groups[2].rows;
        let arcana = skills.iter().find(|row| row.label == "Arcana").unwrap();
        assert_eq!(arcana.summary_value.as_deref(), Some("+3"));
        let medicine = skills.iter().find(|row| row.label == "Medicine").unwrap();
        assert!(medicine.summary_value.is_none());
        let society = skills.iter().find(|row| row.label == "Society").unwrap();
        assert_eq!(society.summary_value.as_deref(), Some("+0"));
    }
}
