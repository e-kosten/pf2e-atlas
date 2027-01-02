//! Supplied reference facts; no character building or actor-runtime calculations.
use crate::{FactView, IwrEntryView, NumberFactView, RecordNavigationView};
use serde::{Deserialize, Serialize};

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReferenceGrantView {
    pub name: FactView<String>,
    pub target: FactView<String>,
    pub level: NumberFactView,
    #[cfg_attr(feature = "openapi", schema(required))]
    pub navigation: Option<RecordNavigationView>,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AttributeChoiceView {
    pub free_choice: bool,
    pub choices: FactView<Vec<crate::ReferenceValueView>>,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HeritageReferenceView {
    pub ancestry: FactView<String>,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AncestryReferenceView {
    pub hit_points: NumberFactView,
    pub speed: NumberFactView,
    pub size: FactView<crate::ReferenceValueView>,
    pub vision: FactView<crate::ReferenceValueView>,
    pub hands: NumberFactView,
    pub reach: NumberFactView,
    pub boosts: FactView<Vec<AttributeChoiceView>>,
    pub flaws: FactView<Vec<AttributeChoiceView>>,
    pub languages: FactView<Vec<crate::ReferenceValueView>>,
    pub language_details: FactView<String>,
    pub additional_languages: FactView<Vec<crate::ReferenceValueView>>,
    pub additional_language_count: NumberFactView,
    pub additional_language_details: FactView<String>,
    pub grants: FactView<Vec<ReferenceGrantView>>,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClassReferenceView {
    pub hit_points: NumberFactView,
    pub standard_hit_points: bool,
    pub key_attributes: FactView<Vec<crate::ReferenceValueView>>,
    pub perception: FactView<String>,
    pub fortitude: FactView<String>,
    pub reflex: FactView<String>,
    pub will: FactView<String>,
    pub simple_weapons: FactView<String>,
    pub martial_weapons: FactView<String>,
    pub advanced_weapons: FactView<String>,
    pub unarmed: FactView<String>,
    pub other_weapons: FactView<String>,
    pub other_weapon_rank: FactView<String>,
    pub unarmored: FactView<String>,
    pub light_armor: FactView<String>,
    pub medium_armor: FactView<String>,
    pub heavy_armor: FactView<String>,
    pub spellcasting: FactView<String>,
    pub trained_skills: FactView<Vec<crate::ReferenceValueView>>,
    pub additional_skills: NumberFactView,
    pub advancement: ClassAdvancementView,
    pub key_attribute_choice: Option<ClassChoiceView>,
    pub starting_skill: Option<ClassChoiceView>,
    pub casting_choice: Option<ClassChoiceView>,
    pub weapon_exceptions: Vec<ClassWeaponProficiencyView>,
    pub class_dc: Option<String>,
    pub journal: Option<ClassJournalView>,
    pub feat_search: Option<crate::ReferenceFilterActionView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub spell_search: Option<ClassSpellSearchView>,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClassSpellSearchView {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub tradition_choice: Option<String>,
    pub traditions: Vec<crate::ReferenceFilterActionView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub focus: Option<crate::ReferenceFilterActionView>,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClassChoiceView {
    pub label: String,
    pub options: Vec<crate::ReferenceValueView>,
    pub navigation: Option<RecordNavigationView>,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClassWeaponProficiencyView {
    pub label: String,
    pub rank: String,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClassAdvancementView {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub casting: Option<Box<ClassCastingView>>,
    pub levels: Vec<ClassLevelView>,
    pub unplaced_features: Vec<ClassFeatureView>,
    pub features_state: atlas_domain::QueryFieldState,
    pub unavailable_schedules: Vec<ClassUnavailableScheduleView>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CastingTrack {
    Primary,
    Apparition,
}

/// Display changes refer to the matching cells, never to extra grants.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CastingLevelView {
    pub level: u8,
    pub cantrip_change: i16,
    pub slot_changes: Vec<i16>,
}

/// Aligned with one journal table. Ranks exclude its level and cantrip columns.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CastingTrackView {
    pub track: CastingTrack,
    pub ranks: Vec<u8>,
    pub levels: Vec<CastingLevelView>,
}

/// Daily totals from the class journal, shared by class and feature visits.
/// They are not additive grants and have no drawable destinations.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClassCastingView {
    pub tracks: Vec<CastingTrackView>,
    pub feature: crate::RecordTitleLinkView,
    pub source: RecordNavigationView,
    pub tables: Vec<crate::ProgressionGrantTableView>,
    pub notes: Vec<ClassCastingNoteView>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClassCastingNoteView {
    /// First level whose daily totals use this note.
    pub from_level: u8,
    /// A named exception attached to a particular milestone, independent of ordinary picks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub addition: Option<CastingAdditionView>,
    pub text: String,
    pub rule: crate::RecordTitleLinkView,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CastingAdditionView {
    pub level: u8,
    pub count: u8,
    pub rank: u8,
    pub track: CastingTrack,
}

impl ClassAdvancementView {
    pub fn features(&self) -> impl Iterator<Item = &ClassFeatureView> {
        self.levels
            .iter()
            .flat_map(|row| &row.features)
            .chain(&self.unplaced_features)
    }

    pub fn features_mut(&mut self) -> impl Iterator<Item = &mut ClassFeatureView> {
        self.levels
            .iter_mut()
            .flat_map(|row| &mut row.features)
            .chain(&mut self.unplaced_features)
    }
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClassLevelView {
    pub level: u8,
    pub features: Vec<ClassFeatureView>,
    pub choices: Vec<ClassScheduleChoiceView>,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClassFeatureView {
    pub grant: ReferenceGrantView,
    pub kind: ClassFeatureKind,
    pub depends_on: Option<ClassChoiceView>,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClassFeatureKind {
    ListedFeature,
    Choice,
    ChoiceBenefit,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClassScheduleKind {
    AncestryFeat,
    ClassFeat,
    GeneralFeat,
    SkillFeat,
    SkillIncrease,
}
impl ClassScheduleKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::AncestryFeat => "Ancestry feat",
            Self::ClassFeat => "Class feat",
            Self::GeneralFeat => "General feat",
            Self::SkillFeat => "Skill feat",
            Self::SkillIncrease => "Skill increase",
        }
    }
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClassScheduleChoiceView {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub progression: Option<crate::ProgressionLinkView>,
    pub kind: ClassScheduleKind,
    pub search: Option<atlas_domain::QueryPredicate>,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClassUnavailableScheduleView {
    pub kind: ClassScheduleKind,
    pub state: atlas_domain::QueryFieldState,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClassJournalView {
    pub navigation: RecordNavigationView,
    pub advancement: Option<RecordNavigationView>,
    pub spell_slots: Option<RecordNavigationView>,
    pub starting_skills: Option<RecordNavigationView>,
    pub choices: Vec<ClassJournalChoiceView>,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClassJournalChoiceView {
    pub label: String,
    pub feature_key: Option<String>,
    pub landing: RecordNavigationView,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeitySanctificationView {
    pub requirement: FactView<String>,
    pub choices: FactView<Vec<String>>,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeityReferenceView {
    pub attributes: FactView<Vec<crate::ReferenceValueView>>,
    pub fonts: FactView<Vec<String>>,
    pub sanctification: FactView<DeitySanctificationView>,
    pub skills: FactView<Vec<crate::ReferenceValueView>>,
    pub primary_domains: FactView<Vec<crate::ReferenceValueView>>,
    pub alternate_domains: FactView<Vec<crate::ReferenceValueView>>,
    pub favored_weapons: FactView<Vec<String>>,
    pub spells: FactView<Vec<ReferenceGrantView>>,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ObjectDefensesReferenceView {
    pub armor_class: NumberFactView,
    pub hit_points: NumberFactView,
    pub hardness: NumberFactView,
    pub immunities: FactView<Vec<IwrEntryView>>,
    pub weaknesses: FactView<Vec<IwrEntryView>>,
    pub resistances: FactView<Vec<IwrEntryView>>,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VehicleReferenceView {
    pub crew: FactView<String>,
    pub passengers: FactView<String>,
    pub speed: FactView<String>,
    pub piloting: FactView<String>,
    pub price_gp: NumberFactView,
    pub length: NumberFactView,
    pub width: NumberFactView,
    pub height: NumberFactView,
    pub size: FactView<crate::ReferenceValueView>,
    pub collision_damage: FactView<String>,
    pub collision_dc: NumberFactView,
    pub fortitude: NumberFactView,
    pub defenses: ObjectDefensesReferenceView,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArmyReferenceView {
    pub army_type: FactView<String>,
    pub armor_class: NumberFactView,
    pub hit_points: NumberFactView,
    pub rout_threshold: NumberFactView,
    pub maneuver: NumberFactView,
    pub morale: NumberFactView,
    pub scouting: NumberFactView,
    pub consumption: NumberFactView,
    pub recruitment_dc: NumberFactView,
    pub ammunition: NumberFactView,
    pub potions: NumberFactView,
    pub melee_weapon: FactView<String>,
    pub ranged_weapon: FactView<String>,
    pub immunities: FactView<Vec<IwrEntryView>>,
    pub weaknesses: FactView<Vec<IwrEntryView>>,
    pub resistances: FactView<Vec<IwrEntryView>>,
}
