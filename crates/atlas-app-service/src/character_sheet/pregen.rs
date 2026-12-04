use super::*;
use atlas_app_model::{SheetShieldView, SheetTotalBasis, SheetTotalView};
use atlas_foundry_model::{SourcePresence, SourceValue, generated::*};
use atlas_record::source_record::{ItemSourceView, SourceBackedRecord, SourceNodeView};
use checks::{ATTRIBUTE_LABELS, AttributeValue, Checks, SAVES, SKILLS};

type Attribute = PhysicalSystemSourceApexAttribute;

fn number(field: &SourcePresence<serde_json::Number>) -> Option<i64> {
    field.as_value()?.as_i64()
}

pub(super) fn project(
    record: &SourceBackedRecord,
    actor: &CharacterSource,
    source_fingerprint: &str,
    activities: &[atlas_app_model::ActorActivityView],
    languages: &[atlas_app_model::ReferenceValueView],
) -> CharacterSheetView {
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
    } else if let (Some(s), Some(ancestry), Some(background), Some(class), Some(1)) =
        (system, ancestry, background, class, level)
    {
        abilities = first_level_attributes(s, ancestry, background, class)
            .map_or(abilities, |modifiers| modifiers.map(Some));
    }

    let hp = system
        .and_then(|s| s.attributes.as_value())
        .and_then(|a| a.hp.as_value());
    let max_hp = level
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
        if level != Some(1) {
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

    let saves = class
        .filter(|_| level == Some(1))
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
    let saves = SAVES
        .iter()
        .zip(saves)
        .map(|(&(_, label, ability), rank)| check(label, level, rank, abilities[ability]))
        .filter(|row| !row.facts.is_empty())
        .collect();

    let standard = standard_skill_ranks(system, skill_rank_rules(actor, items));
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
    let skills = std::array::from_fn(|index| {
        let (_, label, ability) = SKILLS[index];
        let at_least_trained = [class_trained, background_trained]
            .into_iter()
            .flatten()
            .any(|taken| taken.contains(&slugs[index]));
        let rank = standard[index].map(|rank| if at_least_trained { rank.max(1) } else { rank });
        let skill = check(label, level, rank, abilities[ability]);
        (!skill.facts.is_empty()).then_some(skill)
    });

    let mut sections = PregenSections::default();
    record.visit_immediate_actor_items(|index, locator, item| {
        let navigation = crate::definitions::record_navigation(
            record.key().clone(),
            vec![locator.clone()],
            source_fingerprint,
        );
        sections.add(index, locator, item, level, abilities[3], navigation);
    });
    let gear = sections.inventory_groups();
    let checks = Checks {
        attributes: abilities.map(|modifier| AttributeValue {
            modifier,
            score: None,
        }),
        defenses: Vec::new(),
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
    if !languages.is_empty() {
        let labels = languages
            .iter()
            .map(|language| language.label.as_str())
            .collect::<Vec<_>>();
        profile_rows.push(compact_row(
            "Languages",
            Some(labels.join(", ")),
            Vec::new(),
        ));
    }
    let [stats, profile] = checks.sheet(profile_rows);
    let actions = project_actions(
        record,
        activities,
        source_fingerprint,
        sections.weapon_attacks,
    );
    let spellcasting = project_spellcasting(activities);
    let mut sheet = CharacterSheetView {
        name: actor.name.as_value().cloned().unwrap_or_default(),
        level,
        status,
        has_additional_details: false,
        sections: vec![
            stats,
            profile,
            section(SheetSectionKind::Actions, actions),
            section(
                SheetSectionKind::Progression,
                vec![group("Feats & features", sections.feats)],
            ),
            section(SheetSectionKind::Inventory, gear),
            section(SheetSectionKind::Magic, spellcasting),
        ],
    };
    assign_occurrence_ids(&mut sheet.sections);
    sheet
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
    let proficiency = level.zip(rank).and_then(|(level, rank)| {
        super::preparation::proficiency_bonus(level, rank.checked_mul(2)?, true)
    });
    let base = proficiency.zip(ability).and_then(|(p, a)| p.checked_add(a));
    let facts = [
        rank.and_then(|rank| rank.checked_mul(2))
            .map(|value| fact_value("Rank", super::rank(value))),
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
) -> [Option<i64>; SKILLS.len()] {
    let Some(system) = system else {
        return [None; SKILLS.len()];
    };
    let skills = match &system.skills {
        SourcePresence::Missing => return rules.map(|rule| rule.apply(Some(0))),
        SourcePresence::Value(skills) => skills,
        _ => return [None; SKILLS.len()],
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
        let rank = match source[index] {
            // Foundry initializes omitted standard skills at rank zero.
            SourcePresence::Missing => Some(0),
            SourcePresence::Value(skill) => match &skill.rank {
                SourcePresence::Missing => Some(0),
                rank => number(rank),
            },
            _ => None,
        };
        rules[index].apply(rank)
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
) -> Option<[i64; 6]> {
    let attributes = system.build.as_value()?.attributes.as_value()?;
    if !matches!(
        attributes.manual,
        SourcePresence::Missing | SourcePresence::Value(false)
    ) {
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
    for &boost in system
        .build
        .as_value()?
        .attributes
        .as_value()?
        .boosts
        .as_value()?
        ._1
        .as_value()?
    {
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

#[derive(Default)]
struct PregenSections {
    identity: Vec<SheetRowView>,
    feats: Vec<SheetRowView>,
    weapons: Vec<SheetRowView>,
    weapon_attacks: Vec<SheetRowView>,
    armor: Vec<SheetRowView>,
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
        level: Option<i64>,
        intelligence: Option<i64>,
        navigation: atlas_app_model::RecordNavigationView,
    ) {
        use ItemSourceView as Item;
        let Some(name) = SourceNodeView::Item(item).name().value() else {
            return;
        };
        let profile_label = match item {
            Item::AncestrySource(_) => Some("Ancestry"),
            Item::HeritageSource(_) => Some("Heritage"),
            Item::ClassSource(_) => Some("Class"),
            Item::BackgroundSource(_) => Some("Background"),
            _ => None,
        };
        if let Some(label) = profile_label {
            let mut row = compact_row(label, Some(name.clone()), Vec::new());
            row.summary_help = Some(atlas_app_model::ReferenceHelpView {
                definition_key: None,
                destination: atlas_app_model::ReferenceDestinationView::Record {
                    navigation: navigation.into(),
                },
            });
            self.identity.push(row);
            return;
        }
        let mut row = row(name, Vec::new());
        row.navigation = Some(navigation);
        if let Some(bulk) = item.physical_bulk().value() {
            row.facts.push(fact_value("Bulk", bulk));
        }
        let mut parent = None;
        let mut carry = None;
        macro_rules! physical {
            ($source:expr) => {{
                let Some(system) = $source.system.as_value() else {
                    return;
                };
                if !publicly_identified(&system.identification) {
                    return;
                }
                parent = system.container_id.as_value().cloned();
                carry = system
                    .equipped
                    .as_value()
                    .and_then(|eq| eq.carry_type.as_value())
                    .copied();
                if let Some(quantity) = number(&system.quantity) {
                    row.facts
                        .push(role_fact(SheetFactRole::Quantity, "Quantity", quantity));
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
                self.lores.push(check(name, level, rank, intelligence));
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
                        super::row(name, vec![fact_value("Base damage", damage.trim())]);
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
                if let Some(capacity) = system
                    .bulk
                    .as_value()
                    .and_then(|bulk| bulk.capacity.as_value())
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
                let Some(system) = source.system.as_value() else {
                    return;
                };
                if !publicly_identified(&system.identification) {
                    return;
                }
                parent = system.container_id.as_value().cloned();
                if let Some(quantity) = number(&system.quantity) {
                    row.facts
                        .push(role_fact(SheetFactRole::Quantity, "Quantity", quantity));
                }
                None
            }
            _ => return,
        };
        append_carry(&mut row, carry);
        row.occurrence_id = Some(match &locator.identity {
            atlas_domain::OwnedContentIdentity::Stable(id) => id.to_string(),
            _ => format!("item-{index}"),
        });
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
        groups
    }
}

fn project_actions(
    record: &SourceBackedRecord,
    activities: &[atlas_app_model::ActorActivityView],
    source_fingerprint: &str,
    weapons: Vec<SheetRowView>,
) -> Vec<SheetGroupView> {
    use atlas_app_model::ActorActivityKindView as Kind;
    let strikes = activities
        .iter()
        .filter(|activity| activity.kind == Kind::Strike)
        .map(activity_row)
        .chain(weapons)
        .collect();
    let actions = activities
        .iter()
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

fn project_spellcasting(activities: &[atlas_app_model::ActorActivityView]) -> Vec<SheetGroupView> {
    use atlas_app_model::ActorActivityKindView as Kind;
    let entries = activities
        .iter()
        .filter(|activity| activity.kind == Kind::CastingEntry);
    let mut spells: Vec<_> = activities
        .iter()
        .filter(|activity| activity.kind == Kind::Spell)
        .collect();
    let mut groups = Vec::new();
    for entry in entries {
        let mut rows = vec![activity_row(entry)];
        rows.extend(
            spells
                .extract_if(.., |spell| {
                    spell.casting_entry.as_ref() == Some(&entry.navigation)
                })
                .flat_map(casting_rows),
        );
        groups.push(group(&entry.title, rows));
    }
    groups.push(group(
        "Other spells",
        spells.into_iter().flat_map(casting_rows).collect(),
    ));
    groups
}

fn casting_rows(activity: &atlas_app_model::ActorActivityView) -> Vec<SheetRowView> {
    let row = activity_row(activity);
    if activity.casting_ranks.is_empty() {
        return vec![row];
    }
    activity
        .casting_ranks
        .iter()
        .map(|&rank| {
            let mut row = row.clone();
            if let Some(navigation) = &mut row.navigation {
                navigation.spell_rank = Some(rank);
            }
            row.facts.retain(|fact| fact.label != "Rank");
            row.facts.push(fact_value("Rank", rank));
            row
        })
        .collect()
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
        let sheet = project(&record, actor, "test-source", &[], &[]);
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
        let sheet = project(&record, &altered, "test-source", &[], &[]);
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
