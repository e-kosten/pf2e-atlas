//! Borrowed authored Item facts shared by root and immediate Actor Item scopes.
use super::{ItemSourceView, SourceFieldView, SourceNodeView};
use atlas_foundry_model::{SourcePresence, generated::*};
use serde_json::Number;
use std::borrow::Cow;

trait ItemSlugText {
    fn slug_text(&self) -> Option<Cow<'_, str>>;
}

impl ItemSlugText for String {
    fn slug_text(&self) -> Option<Cow<'_, str>> {
        Some(Cow::Borrowed(self))
    }
}

impl ItemSlugText for SourceFromSchemaAfflictionConditionSchemaSlug {
    fn slug_text(&self) -> Option<Cow<'_, str>> {
        // The checked enum serializes to the exact authored string token.
        match serde_json::to_value(self).ok()? {
            serde_json::Value::String(slug) => Some(Cow::Owned(slug)),
            _ => None,
        }
    }
}

/// Borrowed base identifiers retain each family's generated source type.
#[derive(Debug, Clone, Copy, serde::Serialize)]
#[serde(untagged)]
pub enum PhysicalBaseType<'a> {
    Text(&'a str),
    Weapon(&'a WeaponSystemSourceBaseItem),
    Armor(&'a ArmorSystemSourceBaseItem),
    Shield(&'a ShieldSystemSourceBaseItem),
    Ammunition(&'a AmmoSystemSourceBaseItem),
}

/// Exact upstream spell glyph classes; never guess a duration from prose.
pub fn spell_casting_form(value: &str) -> &'static str {
    match value.trim().to_lowercase().as_str() {
        "0" | "free" => "free",
        "reaction" => "reaction",
        "1" => "one_action",
        "2" => "two_actions",
        "3" => "three_actions",
        "1 or 2" => "one_or_two",
        "1 to 3" => "one_to_three",
        "2 or 3" => "two_or_three",
        "2 rounds" => "two_rounds",
        _ => "other",
    }
}

macro_rules! family_field {
    ($name:ident, $ty:ty, [$($family:ident),+], [$($excluded:ident),+], $source:ident, $body:expr) => {
        pub fn $name(self) -> SourceFieldView<'a, $ty> {
            match self { $(Self::$family($source) => $body,)+ $(Self::$excluded(_) => SourceFieldView::NotApplicable,)+ }
        }
    };
    ($name:ident, $ty:ty, [$($family:ident),+], $source:ident, $body:expr) => {
        pub fn $name(self) -> SourceFieldView<'a, $ty> {
            match self { $(Self::$family($source) => $body,)+ _ => SourceFieldView::NotApplicable }
        }
    };
}
impl<'a> ItemSourceView<'a> {
    pub fn physical_base_type(self) -> SourceFieldView<'a, PhysicalBaseType<'a>> {
        macro_rules! base {
            ($source:ident, $variant:ident) => {
                SourceFieldView::from(&$source.system)
                    .and_then(|system| (&system.base_item).into())
                    .map(PhysicalBaseType::$variant)
            };
            ($source:ident) => {
                SourceFieldView::from(&$source.system)
                    .and_then(|system| (&system.base_item).into())
                    .map(|value| PhysicalBaseType::Text(value.as_str()))
            };
        }
        match self {
            Self::WeaponSource(source) => base!(source, Weapon),
            Self::ArmorSource(source) => base!(source, Armor),
            Self::ShieldSource(source) => base!(source, Shield),
            Self::AmmoSource(source) => base!(source, Ammunition),
            Self::ContainerSource(source) => base!(source),
            Self::BookSource(source) => base!(source),
            Self::ConsumableSource(source) => base!(source),
            Self::EquipmentSource(source) => base!(source),
            Self::TreasureSource(source) => base!(source),
            _ => SourceFieldView::NotApplicable,
        }
    }
    /// Retained rule nodes; specific interpretation is atomic and model-owned.
    pub fn rules(self) -> SourceFieldView<'a, &'a [RuleElementSource]> {
        super::nodes::item_fields!(
            self,
            source,
            SourceFieldView::from(&source.system)
                .and_then(|system| (&system.rules).into())
                .map(Vec::as_slice)
        )
    }

    /// Effective key for an immediate Item in Foundry's NPC attack-effect lookup.
    pub fn owned_attack_effect_slug(self) -> Option<Cow<'a, str>> {
        if matches!(self, Self::MeleeSource(_)) {
            return None;
        }
        let slug = super::nodes::item_fields!(self, source, {
            let system = SourceFieldView::from(&source.system).value()?;
            SourceFieldView::from(&system.slug).map(ItemSlugText::slug_text)
        });
        match slug {
            SourceFieldView::Value(value) => value,
            SourceFieldView::Missing | SourceFieldView::Null => SourceNodeView::Item(self)
                .name()
                .value()
                .map(|name| Cow::Owned(super::foundry_slug(name))),
            _ => None,
        }
    }
    pub fn compendium_source(self) -> SourceFieldView<'a, &'a String> {
        super::nodes::item_fields!(
            self,
            source,
            SourceFieldView::from(&source._stats).and_then(|s| (&s.compendium_source).into())
        )
    }

    pub fn granted_by_id(self) -> SourceFieldView<'a, &'a String> {
        super::nodes::item_fields!(
            self,
            source,
            SourceFieldView::from(&source.flags)
                .and_then(
                    |flags| match flags.entries.iter().find(|(key, _)| key == "pf2e") {
                        Some((_, flags)) => SourceFieldView::Value(flags),
                        None => SourceFieldView::Missing,
                    }
                )
                .and_then(|flags| (&flags.granted_by).into())
                .and_then(|grant| (&grant.id).into())
        )
    }

    pub fn has_applied_grant(self, owned_id: &str, flag: Option<&str>) -> bool {
        super::nodes::item_fields!(self, source, {
            let Some((_, flags)) = source
                .flags
                .as_value()
                .and_then(|flags| flags.entries.iter().find(|(key, _)| key == "pf2e"))
            else {
                return false;
            };
            flags.item_grants.as_value().is_some_and(|grants| {
                grants.entries.iter().any(|(key, grant)| {
                    flag.is_none_or(|flag| flag == key)
                        && grant.id.as_value().is_some_and(|id| id == owned_id)
                })
            })
        })
    }

    /// Explicit core provenance in the declared open flag namespace.
    pub fn core_source_id(self) -> SourceFieldView<'a, &'a String> {
        use atlas_foundry_model::SourceValue;
        super::nodes::item_fields!(
            self,
            source,
            SourceFieldView::from(&source.flags).and_then(|flags| {
                let mut core = flags.entries.iter().filter(|(key, _)| key == "core");
                let Some((_, core_value)) = core.next() else {
                    return SourceFieldView::Missing;
                };
                if core.next().is_some() {
                    return projection_invalid("/flags/core", "Duplicate core flag namespace");
                }
                let mut ids = core_value
                    .indexed_fields
                    .entries
                    .iter()
                    .filter(|(key, _)| key == "sourceId");
                let Some((_, value)) = ids.next() else {
                    return SourceFieldView::Missing;
                };
                if ids.next().is_some() {
                    return projection_invalid("/flags/core/sourceId", "Duplicate source identity");
                }
                match value {
                    SourceValue::String(value) => SourceFieldView::Value(value),
                    SourceValue::Null => SourceFieldView::Null,
                    _ => projection_invalid(
                        "/flags/core/sourceId",
                        "Source identity must be a string",
                    ),
                }
            })
        )
    }

    family_field!(
        item_level,
        &'a Number,
        [
            AfflictionSource,
            AmmoSource,
            ArmorSource,
            ContainerSource,
            BookSource,
            ConsumableSource,
            EquipmentSource,
            ShieldSource,
            TreasureSource,
            WeaponSource,
            CampaignFeatureSource,
            EffectSource,
            FeatSource
        ],
        [
            AbilitySource,
            AncestrySource,
            BackgroundSource,
            ClassSource,
            ConditionSource,
            DeitySource,
            HeritageSource,
            KitSource,
            LoreSource,
            MeleeSource,
            SpellSource,
            SpellcastingEntrySource
        ],
        s,
        SourceFieldView::from(&s.system)
            .and_then(|s| (&s.level).into())
            .and_then(|s| (&s.value).into())
    );
    family_field!(
        physical_price,
        &'a PartialPrice,
        [
            AmmoSource,
            ArmorSource,
            ContainerSource,
            BookSource,
            ConsumableSource,
            EquipmentSource,
            ShieldSource,
            TreasureSource,
            WeaponSource
        ],
        [
            AbilitySource,
            AfflictionSource,
            AncestrySource,
            BackgroundSource,
            CampaignFeatureSource,
            ClassSource,
            ConditionSource,
            DeitySource,
            EffectSource,
            FeatSource,
            HeritageSource,
            KitSource,
            LoreSource,
            MeleeSource,
            SpellSource,
            SpellcastingEntrySource
        ],
        s,
        SourceFieldView::from(&s.system).and_then(|s| (&s.price).into())
    );
    family_field!(
        item_quantity,
        &'a Number,
        [
            AmmoSource,
            ArmorSource,
            BookSource,
            ConsumableSource,
            ContainerSource,
            EquipmentSource,
            ShieldSource,
            TreasureSource,
            WeaponSource
        ],
        s,
        SourceFieldView::from(&s.system).and_then(|s| (&s.quantity).into())
    );
    family_field!(
        physical_bulk,
        &'a Number,
        [
            AmmoSource,
            ArmorSource,
            ContainerSource,
            BookSource,
            ConsumableSource,
            EquipmentSource,
            ShieldSource,
            TreasureSource,
            WeaponSource
        ],
        [
            AbilitySource,
            AfflictionSource,
            AncestrySource,
            BackgroundSource,
            CampaignFeatureSource,
            ClassSource,
            ConditionSource,
            DeitySource,
            EffectSource,
            FeatSource,
            HeritageSource,
            KitSource,
            LoreSource,
            MeleeSource,
            SpellSource,
            SpellcastingEntrySource
        ],
        s,
        SourceFieldView::from(&s.system)
            .and_then(|s| (&s.bulk).into())
            .and_then(|s| (&s.value).into())
    );
    pub fn physical_size(self) -> SourceFieldView<'a, &'a PhysicalSystemSourceSize> {
        match self {
            Self::TreasureSource(s) => SourceFieldView::from(&s.system)
                .and_then(|s| (&s.size).into())
                .map(|size| match size {
                    ItemSize::Grg => &PhysicalSystemSourceSize::Grg,
                    ItemSize::Huge => &PhysicalSystemSourceSize::Huge,
                    ItemSize::Lg => &PhysicalSystemSourceSize::Lg,
                    ItemSize::Med => &PhysicalSystemSourceSize::Med,
                    ItemSize::Tiny => &PhysicalSystemSourceSize::Tiny,
                }),
            Self::AmmoSource(s) => SourceFieldView::from(&s.system).and_then(|s| (&s.size).into()),
            Self::ArmorSource(s) => SourceFieldView::from(&s.system).and_then(|s| (&s.size).into()),
            Self::ContainerSource(s) => {
                SourceFieldView::from(&s.system).and_then(|s| (&s.size).into())
            }
            Self::BookSource(s) => SourceFieldView::from(&s.system).and_then(|s| (&s.size).into()),
            Self::ConsumableSource(s) => {
                SourceFieldView::from(&s.system).and_then(|s| (&s.size).into())
            }
            Self::EquipmentSource(s) => {
                SourceFieldView::from(&s.system).and_then(|s| (&s.size).into())
            }
            Self::ShieldSource(s) => {
                SourceFieldView::from(&s.system).and_then(|s| (&s.size).into())
            }
            Self::WeaponSource(s) => {
                SourceFieldView::from(&s.system).and_then(|s| (&s.size).into())
            }
            _ => SourceFieldView::NotApplicable,
        }
    }
    family_field!(
        ancestry_size,
        &'a PhysicalSystemSourceSize,
        [AncestrySource],
        s,
        SourceFieldView::from(&s.system).and_then(|s| (&s.size).into())
    );
    family_field!(
        weapon_category,
        &'a WeaponSystemSourceCategory,
        [WeaponSource],
        s,
        SourceFieldView::from(&s.system).and_then(|s| (&s.category).into())
    );
    family_field!(
        weapon_group,
        &'a WeaponSystemSourceGroup,
        [WeaponSource],
        s,
        SourceFieldView::from(&s.system).and_then(|s| (&s.group).into())
    );
    family_field!(
        weapon_damage_type,
        &'a ModularConfigDamageType,
        [WeaponSource],
        s,
        SourceFieldView::from(&s.system)
            .and_then(|s| (&s.damage).into())
            .and_then(|s| (&s.damage_type).into())
    );
    family_field!(
        weapon_range_increment,
        &'a Number,
        [WeaponSource],
        s,
        SourceFieldView::from(&s.system).and_then(|s| (&s.range).into())
    );
    family_field!(
        weapon_reload,
        &'a WeaponSystemSourceReloadValue,
        [WeaponSource],
        s,
        SourceFieldView::from(&s.system)
            .and_then(|s| (&s.reload).into())
            .and_then(|s| (&s.value).into())
    );
    family_field!(
        armor_category,
        &'a ArmorSystemSourceCategory,
        [ArmorSource],
        s,
        SourceFieldView::from(&s.system).and_then(|s| (&s.category).into())
    );
    family_field!(
        armor_group,
        &'a ArmorSystemSourceGroup,
        [ArmorSource],
        s,
        SourceFieldView::from(&s.system).and_then(|s| (&s.group).into())
    );
    family_field!(
        armor_ac_bonus,
        &'a Number,
        [ArmorSource],
        s,
        SourceFieldView::from(&s.system).and_then(|s| (&s.ac_bonus).into())
    );
    family_field!(
        armor_dex_cap,
        &'a Number,
        [ArmorSource],
        s,
        SourceFieldView::from(&s.system).and_then(|s| (&s.dex_cap).into())
    );
    family_field!(
        shield_hardness,
        &'a Number,
        [ShieldSource],
        s,
        SourceFieldView::from(&s.system).and_then(|s| (&s.hardness).into())
    );
    family_field!(
        shield_hp_maximum,
        &'a Number,
        [ShieldSource],
        s,
        SourceFieldView::from(&s.system)
            .and_then(|s| (&s.hp).into())
            .and_then(|s| (&s.max).into())
    );
    family_field!(
        weapon_damage_dice,
        &'a Number,
        [WeaponSource],
        s,
        SourceFieldView::from(&s.system)
            .and_then(|s| (&s.damage).into())
            .and_then(|d| (&d.dice).into())
    );
    family_field!(
        armor_strength,
        &'a Number,
        [ArmorSource],
        s,
        SourceFieldView::from(&s.system).and_then(|s| (&s.strength).into())
    );
    family_field!(
        armor_check_penalty,
        &'a Number,
        [ArmorSource],
        s,
        SourceFieldView::from(&s.system).and_then(|s| (&s.check_penalty).into())
    );
    family_field!(
        armor_speed_penalty,
        &'a Number,
        [ArmorSource],
        s,
        SourceFieldView::from(&s.system).and_then(|s| (&s.speed_penalty).into())
    );
    family_field!(
        shield_ac_bonus,
        &'a Number,
        [ShieldSource],
        s,
        SourceFieldView::from(&s.system).and_then(|s| (&s.ac_bonus).into())
    );
    pub fn weapon_damage_die_faces(self) -> SourceFieldView<'a, Number> {
        let Self::WeaponSource(source) = self else {
            return SourceFieldView::NotApplicable;
        };
        SourceFieldView::from(&source.system)
            .and_then(|s| (&s.damage).into())
            .and_then(|d| (&d.die).into())
            .and_then(|die| {
                let faces = match die {
                    WeaponDamageDie::D4 => 4,
                    WeaponDamageDie::D6 => 6,
                    WeaponDamageDie::D8 => 8,
                    WeaponDamageDie::D10 => 10,
                    WeaponDamageDie::D12 => 12,
                    WeaponDamageDie::Empty => return SourceFieldView::NotApplicable,
                };
                SourceFieldView::Value(Number::from(faces))
            })
    }
    pub fn shield_broken_threshold(self) -> SourceFieldView<'a, Number> {
        self.shield_hp_maximum()
            .and_then(|value| match value.as_i64() {
                Some(0) => SourceFieldView::NotApplicable,
                Some(value) if value > 0 => SourceFieldView::Value(Number::from(value / 2)),
                _ => SourceFieldView::ProjectionInvalid {
                    source_path: "/system/hp/max",
                    reason: "Broken threshold requires nonnegative integer maximum HP",
                },
            })
    }
    family_field!(
        consumable_damage,
        &'a ConsumableDamageHealing,
        [ConsumableSource],
        s,
        SourceFieldView::from(&s.system).and_then(|s| (&s.damage).into())
    );
    pub fn consumable_damage_kind(self) -> SourceFieldView<'a, &'a DamageKind> {
        self.consumable_damage().and_then(|d| (&d.kind).into())
    }
    pub fn consumable_damage_type(self) -> SourceFieldView<'a, &'a ModularConfigDamageType> {
        self.consumable_damage().and_then(|d| (&d.r#type).into())
    }
    family_field!(
        consumable_category,
        &'a ConsumableSystemSourceCategory,
        [ConsumableSource],
        s,
        SourceFieldView::from(&s.system).and_then(|s| (&s.category).into())
    );
    family_field!(
        action_type,
        &'a AbilitySystemSourceActionTypeSourceFromSchemaValue,
        [AbilitySource, FeatSource, CampaignFeatureSource],
        [
            AfflictionSource,
            AncestrySource,
            AmmoSource,
            ArmorSource,
            BackgroundSource,
            BookSource,
            ClassSource,
            ConditionSource,
            ConsumableSource,
            ContainerSource,
            DeitySource,
            EffectSource,
            EquipmentSource,
            HeritageSource,
            KitSource,
            LoreSource,
            MeleeSource,
            ShieldSource,
            SpellSource,
            SpellcastingEntrySource,
            TreasureSource,
            WeaponSource
        ],
        s,
        SourceFieldView::from(&s.system)
            .and_then(|s| (&s.action_type).into())
            .and_then(|s| (&s.value).into())
    );
    family_field!(
        action_count,
        &'a Number,
        [AbilitySource, FeatSource, CampaignFeatureSource],
        [
            AfflictionSource,
            AncestrySource,
            AmmoSource,
            ArmorSource,
            BackgroundSource,
            BookSource,
            ClassSource,
            ConditionSource,
            ConsumableSource,
            ContainerSource,
            DeitySource,
            EffectSource,
            EquipmentSource,
            HeritageSource,
            KitSource,
            LoreSource,
            MeleeSource,
            ShieldSource,
            SpellSource,
            SpellcastingEntrySource,
            TreasureSource,
            WeaponSource
        ],
        s,
        SourceFieldView::from(&s.system)
            .and_then(|s| (&s.actions).into())
            .and_then(|s| (&s.value).into())
    );
    family_field!(
        action_category,
        &'a AbilitySystemSourceCategory,
        [AbilitySource],
        s,
        SourceFieldView::from(&s.system).and_then(|s| (&s.category).into())
    );
    family_field!(
        feat_category,
        &'a FeatSystemSourceCategory,
        [FeatSource],
        s,
        SourceFieldView::from(&s.system).and_then(|s| (&s.category).into())
    );
    family_field!(
        campaign_feature_category,
        &'a CampaignFeatureSystemSourceCategory,
        [CampaignFeatureSource],
        s,
        SourceFieldView::from(&s.system).and_then(|s| (&s.category).into())
    );
    family_field!(
        heritage_ancestry,
        &'a SourceFromSchemaHeritageAncestrySchema,
        [HeritageSource],
        s,
        SourceFieldView::from(&s.system).and_then(|s| (&s.ancestry).into())
    );
    family_field!(
        heritage_ancestry_slug,
        &'a str,
        [HeritageSource],
        s,
        SourceFieldView::from(&s.system)
            .and_then(|s| (&s.ancestry).into())
            .and_then(|s| (&s.slug).into())
            .map(String::as_str)
    );
    family_field!(
        heritage_ancestry_uuid,
        &'a str,
        [HeritageSource],
        s,
        SourceFieldView::from(&s.system)
            .and_then(|s| (&s.ancestry).into())
            .and_then(|s| (&s.uuid).into())
            .map(String::as_str)
    );
    family_field!(
        effect_duration_unit,
        &'a SourceFromSchemaDurationDataSchemaUnit,
        [EffectSource],
        s,
        SourceFieldView::from(&s.system)
            .and_then(|s| (&s.duration).into())
            .and_then(|s| (&s.unit).into())
    );
    family_field!(
        spell_casting_time,
        &'a str,
        [SpellSource],
        s,
        SourceFieldView::from(&s.system)
            .and_then(|s| (&s.time).into())
            .and_then(|s| (&s.value).into())
            .map(String::as_str)
    );
    family_field!(
        spell_defense_save,
        &'a SpellDefenseSourceSaveStatistic,
        [SpellSource],
        s,
        SourceFieldView::from(&s.system)
            .and_then(|s| (&s.defense).into())
            .and_then(|s| (&s.save).into())
            .and_then(|s| (&s.statistic).into())
    );
    family_field!(
        spell_defense_basic,
        bool,
        [SpellSource],
        s,
        SourceFieldView::from(&s.system)
            .and_then(|s| (&s.defense).into())
            .and_then(|s| (&s.save).into())
            .and_then(|s| (&s.basic).into())
            .map(|v| *v)
    );
    family_field!(
        spell_defense_passive,
        &'a SpellDefenseSourcePassiveStatistic,
        [SpellSource],
        s,
        SourceFieldView::from(&s.system)
            .and_then(|s| (&s.defense).into())
            .and_then(|s| (&s.passive).into())
            .and_then(|s| (&s.statistic).into())
    );
    family_field!(
        spell_area_type,
        &'a SpellAreaType,
        [SpellSource],
        s,
        SourceFieldView::from(&s.system)
            .and_then(|s| (&s.area).into())
            .and_then(|s| (&s.r#type).into())
    );
    family_field!(
        spell_sustained,
        bool,
        [SpellSource],
        s,
        SourceFieldView::from(&s.system)
            .and_then(|s| (&s.duration).into())
            .and_then(|s| (&s.sustained).into())
            .map(|v| *v)
    );
    family_field!(
        spell_duration_text,
        &'a str,
        [SpellSource],
        s,
        SourceFieldView::from(&s.system)
            .and_then(|s| (&s.duration).into())
            .and_then(|s| (&s.value).into())
            .map(String::as_str)
    );
    family_field!(
        spell_damage,
        &'a SpellSystemSourceDamage,
        [SpellSource],
        s,
        SourceFieldView::from(&s.system).and_then(|s| (&s.damage).into())
    );
    family_field!(
        deity_domains_primary,
        &'a [DeitySystemSourceDomainsAlternateEntry],
        [DeitySource],
        s,
        SourceFieldView::from(&s.system)
            .and_then(|s| (&s.domains).into())
            .and_then(|s| (&s.primary).into())
            .map(Vec::as_slice)
    );
    family_field!(
        deity_domains_alternate,
        &'a [DeitySystemSourceDomainsAlternateEntry],
        [DeitySource],
        s,
        SourceFieldView::from(&s.system)
            .and_then(|s| (&s.domains).into())
            .and_then(|s| (&s.alternate).into())
            .map(Vec::as_slice)
    );

    /// Physical usage is authored only; Armor, Shield, Treasure and Kit lack it.
    pub fn physical_usage(self) -> SourceFieldView<'a, &'a str> {
        match self {
            Self::AmmoSource(s) => SourceFieldView::from(&s.system)
                .and_then(|s| (&s.usage).into())
                .and_then(|s| (&s.value).into())
                .map(String::as_str),
            Self::WeaponSource(s) => SourceFieldView::from(&s.system)
                .and_then(|s| (&s.usage).into())
                .and_then(|s| (&s.value).into())
                .map(|v| match v {
                    WeaponSystemSourceUsageValue::HeldInOneHand => "held-in-one-hand",
                    WeaponSystemSourceUsageValue::HeldInOnePlusHands => "held-in-one-plus-hands",
                    WeaponSystemSourceUsageValue::HeldInTwoHands => "held-in-two-hands",
                    WeaponSystemSourceUsageValue::Worngloves => "worngloves",
                }),
            Self::ContainerSource(s) => SourceFieldView::from(&s.system)
                .and_then(|s| (&s.usage).into())
                .and_then(|s| (&s.value).into())
                .map(String::as_str),
            Self::BookSource(s) => SourceFieldView::from(&s.system)
                .and_then(|s| (&s.usage).into())
                .and_then(|s| (&s.value).into())
                .map(String::as_str),
            Self::ConsumableSource(s) => SourceFieldView::from(&s.system)
                .and_then(|s| (&s.usage).into())
                .and_then(|s| (&s.value).into())
                .map(String::as_str),
            Self::EquipmentSource(s) => SourceFieldView::from(&s.system)
                .and_then(|s| (&s.usage).into())
                .and_then(|s| (&s.value).into())
                .map(String::as_str),
            _ => SourceFieldView::NotApplicable,
        }
    }

    pub fn spell_cantrip(self) -> SourceFieldView<'a, bool> {
        if !matches!(self, Self::SpellSource(_)) {
            return SourceFieldView::NotApplicable;
        }
        self.traits().map(|v| v.iter().any(|s| s == "cantrip"))
    }
    /// Pinned Foundry focus semantics, preserving unavailable operands.
    pub fn spell_focus(self) -> SourceFieldView<'a, bool> {
        if !matches!(self, Self::SpellSource(_)) {
            return SourceFieldView::NotApplicable;
        }
        self.traits().and_then(|traits| {
            if traits.iter().any(|s| s == "focus") {
                return SourceFieldView::Value(true);
            }
            if !traits.iter().any(|s| s == "cantrip") {
                return SourceFieldView::Value(false);
            }
            self.spell_traditions().map(|v| v.is_empty())
        })
    }
    pub fn spell_ritual(self) -> SourceFieldView<'a, bool> {
        match self {
            Self::SpellSource(s) => {
                SourceFieldView::from(&s.system).and_then(|s| match &s.ritual {
                    SourcePresence::Null => SourceFieldView::Value(false),
                    p => SourceFieldView::from(p).map(|_| true),
                })
            }
            _ => SourceFieldView::NotApplicable,
        }
    }
    /// Exact glyph-map classes; timed/free text is retained separately.
    pub fn spell_casting_form(self) -> SourceFieldView<'a, &'static str> {
        self.spell_casting_time().map(spell_casting_form)
    }
    pub fn spell_area_size(self) -> SourceFieldView<'a, &'a Number> {
        match self {
            Self::SpellSource(s) => SourceFieldView::from(&s.system)
                .and_then(|s| (&s.area).into())
                .and_then(|s| (&s.value).into())
                .and_then(|v| match v {
                    StringOrNumber::Number(n) => SourceFieldView::Value(n),
                    StringOrNumber::String(_) => SourceFieldView::ProjectionInvalid {
                        source_path: "/system/area/value",
                        reason: "authored String is unavailable to a numeric feet projection",
                    },
                }),
            _ => SourceFieldView::NotApplicable,
        }
    }
    pub fn heritage_versatile(self) -> SourceFieldView<'a, bool> {
        match self {
            Self::HeritageSource(s) => {
                SourceFieldView::from(&s.system).and_then(|s| match &s.ancestry {
                    SourcePresence::Null => SourceFieldView::Value(true),
                    p => SourceFieldView::from(p).map(|_| false),
                })
            }
            _ => SourceFieldView::NotApplicable,
        }
    }
    /// A unit-gated authored value; no conversion and no unlimited sentinel.
    pub fn effect_duration(
        self,
        unit: SourceFromSchemaDurationDataSchemaUnit,
    ) -> SourceFieldView<'a, &'a Number> {
        match self {
            Self::EffectSource(s) => SourceFieldView::from(&s.system)
                .and_then(|s| (&s.duration).into())
                .and_then(|d| {
                    SourceFieldView::from(&d.unit).and_then(|authored| {
                        if matches!(
                            unit,
                            SourceFromSchemaDurationDataSchemaUnit::Unlimited
                                | SourceFromSchemaDurationDataSchemaUnit::Encounter
                        ) || *authored != unit
                        {
                            SourceFieldView::NotApplicable
                        } else {
                            (&d.value).into()
                        }
                    })
                }),
            _ => SourceFieldView::NotApplicable,
        }
    }
    pub fn condition_is_valued(self) -> SourceFieldView<'a, bool> {
        match self {
            Self::ConditionSource(s) => SourceFieldView::from(&s.system)
                .and_then(|s| (&s.value).into())
                .and_then(|v| (&v.is_valued).into())
                .map(|v| *v),
            _ => SourceFieldView::NotApplicable,
        }
    }
    pub fn authored_condition_value(self) -> Option<i64> {
        if self.condition_is_valued().value() != Some(true) {
            return None;
        }
        let Self::ConditionSource(source) = self else {
            return None;
        };
        SourceFieldView::from(&source.system)
            .and_then(|system| (&system.value).into())
            .and_then(|value| (&value.value).into())
            .value()
            .and_then(Number::as_i64)
            .filter(|value| *value >= 0)
    }

    pub fn deity_spells(self) -> SourceFieldView<'a, &'a RecordNumberItemUUID> {
        match self {
            Self::DeitySource(s) => {
                SourceFieldView::from(&s.system).and_then(|s| (&s.spells).into())
            }
            _ => SourceFieldView::NotApplicable,
        }
    }

    pub fn deity_fonts(self) -> SourceFieldView<'a, &'static [&'static str]> {
        match self {
            Self::DeitySource(s) => SourceFieldView::from(&s.system)
                .and_then(|s| (&s.font).into())
                .map(|v| match v {
                    DivineFonts::Array(_) => &[][..],
                    DivineFonts::Alternative2(_) => &["harm", "heal"][..],
                    DivineFonts::Alternative3(_) => &["harm"][..],
                    DivineFonts::Alternative4(_) => &["heal"][..],
                }),
            _ => SourceFieldView::NotApplicable,
        }
    }

    /// Authored bundle copper / positive declared per, rounded once to binary64.
    /// Only optional denomination/per omission defaults; null never becomes zero.
    pub fn physical_price_per_item_cp(self) -> SourceFieldView<'a, f64> {
        self.physical_price().and_then(|price| {
            let coins = SourceFieldView::from(&price.value);
            coins.and_then(|coins| {
                let mut total = SourceFieldView::Value(0u64);
                for (amount, weight) in [
                    (&coins.cp, 1u64),
                    (&coins.sp, 10),
                    (&coins.gp, 100),
                    (&coins.pp, 1000),
                ] {
                    total = total.and_then(|total| {
                        optional_integer(amount, 0, "/system/price/value").and_then(|n| {
                            match n.checked_mul(weight).and_then(|n| total.checked_add(n)) {
                                Some(sum) if sum <= MAX_EXACT_INTEGER => {
                                    SourceFieldView::Value(sum)
                                }
                                _ => projection_invalid(
                                    "/system/price/value",
                                    "bundle copper exceeds the exact binary64 integer domain",
                                ),
                            }
                        })
                    });
                }
                total.and_then(|total| {
                    optional_integer(&price.per, 1, "/system/price/per").and_then(|per| {
                        if per == 0 {
                            projection_invalid(
                                "/system/price/per",
                                "per must be a positive integer",
                            )
                        } else {
                            SourceFieldView::Value(total as f64 / per as f64)
                        }
                    })
                })
            })
        })
    }
}
const MAX_EXACT_INTEGER: u64 = 1 << 53;
fn projection_invalid<'a, T>(
    source_path: &'static str,
    reason: &'static str,
) -> SourceFieldView<'a, T> {
    SourceFieldView::ProjectionInvalid {
        source_path,
        reason,
    }
}
fn optional_integer<'a>(
    p: &'a SourcePresence<Number>,
    initial: u64,
    path: &'static str,
) -> SourceFieldView<'a, u64> {
    match p {
        SourcePresence::Missing => SourceFieldView::Value(initial),
        _ => SourceFieldView::from(p).and_then(|n| {
            let integer = n.as_u64().or_else(|| {
                n.as_f64()
                    .filter(|n| {
                        n.is_finite()
                            && *n >= 0.0
                            && *n <= MAX_EXACT_INTEGER as f64
                            && n.fract() == 0.0
                    })
                    .map(|n| n as u64)
            });
            match integer {
                Some(n) if n <= MAX_EXACT_INTEGER => SourceFieldView::Value(n),
                _ => projection_invalid(path, "requires a nonnegative integer at most 2^53"),
            }
        }),
    }
}

#[cfg(test)]
#[path = "item_query_tests.rs"]
mod tests;
