mod requirements;
pub use requirements::{
    ProgressionAttribute, ProgressionCastingMode, ProgressionCastingRequirementView,
    ProgressionClassOption, ProgressionClassProficiency, ProgressionCompanionAttack,
    ProgressionCompanionKind, ProgressionCompanionQualificationView, ProgressionCompanionSize,
    ProgressionComparison, ProgressionConditionFamily, ProgressionConditionView,
    ProgressionCountSubjectsView, ProgressionDistinctSkillSet, ProgressionDivineFont,
    ProgressionFeatCategory, ProgressionInnateOriginView, ProgressionNamedSpellAccessView,
    ProgressionProficiencySubjectView, ProgressionRequirementFactView, ProgressionSave,
    ProgressionSkillGroup, ProgressionSpellGrant, ProgressionSpellQualification,
    ProgressionSpellTradition, ProgressionTraditionSkillSource,
};

use crate::{ClassAdvancementView, ContentLocationView, RecordNavigationView};
use atlas_domain::CompanionCapability;
use serde::{Deserialize, Serialize};

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionInlineLinkView {
    pub field: String,
    pub text: String,
    /// Display casing when it differs from the written text used to locate the link.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub label: Option<String>,
    pub navigation: RecordNavigationView,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RecordProgressionHintView {
    pub inline_links: Vec<ProgressionInlineLinkView>,
    pub has_prerequisite_dependents: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub archetype_rules: Option<RecordNavigationView>,
}

pub const PROGRESSION_PAGE_SIZE: usize = 12;

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ProgressionRead {
    Overview {
        #[serde(default)]
        include_first_pool: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        include_ancestry_evidence: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        include_workspace_header: bool,
    },
    Family {},
    ArchetypeFeatGroups {
        after_level: Option<u8>,
    },
    Prerequisites {},
    GraphRoot {},
    RequiredBy {
        offset: usize,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        exclude_archetype_offers: bool,
    },
    AvailableThrough {
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        include_ancestry_evidence: bool,
    },
    AccessProviders {
        offset: usize,
    },
    AncestryRoutes {
        offset: usize,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        include_ancestry_evidence: bool,
    },
    Graph {
        direction: ProgressionPathDirection,
        offset: usize,
        #[serde(default)]
        scope: Option<ProgressionConnectionScope>,
    },
    Pool {
        pool: ProgressionPoolId,
        offset: usize,
    },
    FeatGroups {
        pool: ProgressionFeatGroupPool,
        selection: ProgressionFeatGroupSelection,
        offset: usize,
    },
}

impl ProgressionRead {
    pub fn offset(&self) -> usize {
        match self {
            Self::RequiredBy { offset, .. }
            | Self::AccessProviders { offset }
            | Self::AncestryRoutes { offset, .. }
            | Self::Graph { offset, .. }
            | Self::Pool { offset, .. }
            | Self::FeatGroups { offset, .. } => *offset,
            Self::Overview { .. }
            | Self::Family {}
            | Self::ArchetypeFeatGroups { .. }
            | Self::Prerequisites {}
            | Self::GraphRoot {}
            | Self::AvailableThrough { .. } => 0,
        }
    }
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressionPathDirection {
    Incoming,
    Outgoing,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressionConnectionScope {
    Records,
    NativeAncestry,
    DeclaredGrants,
    SkillGrants,
    CompanionAccess,
    Requirements,
    References,
    RankChanges,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ProgressionGraphSubject {
    Record { record_key: String },
    Requirement { key: String },
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ProgressionPoolId {
    Ancestry {
        trait_key: String,
    },
    Access {
        access_pool: ProgressionAccessPoolKind,
    },
    ClassFeatLevel {
        level: Option<u8>,
    },
    NativeAncestryFeatLevel {
        level: Option<u8>,
    },
    ArchetypeFeatLevel {
        level: u8,
    },
    HeritageFeatLevel {
        trait_key: String,
        level: Option<u8>,
    },
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProgressionRequest {
    pub record_key: String,
    pub artifact_generation: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub list_page: bool,
    pub read: ProgressionRead,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ProgressionFeatGroupPool {
    Class {},
    Ancestry {},
    Archetype {},
    Heritage { trait_key: String },
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ProgressionFeatGroupSelection {
    Any {},
    Level { level: u8 },
    Unlisted {},
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressionAccessPoolKind {
    ClassFeats,
    ClassFeatures,
    ClassChoices,
    ClassArchetypeEntries,
    ClassArchetypeDedication,
    FixedGrants,
    ArchetypeFeats,
    MulticlassFeats,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProgressionAccessPoolView {
    pub kind: ProgressionAccessPoolKind,
    pub label: String,
    pub notes: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub selector: Option<Box<ProgressionSelectorView>>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionAccessEntryView {
    pub id: String,
    pub navigation: RecordNavigationView,
    pub title: String,
    /// The route's level, if this is an exact offering or grant.
    pub level: Option<u8>,
    pub slot: String,
    pub feat_level: Option<u8>,
    pub selector_level: Option<u8>,
    pub notes: Vec<String>,
    /// Owner annotation retained in the legacy notes arrays for existing JSON callers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub legacy_prerequisite_note: Option<String>,
    pub context: Vec<ProgressionAccessContextView>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub offerings: Vec<ProgressionAccessOfferingView>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub evidence: Vec<ProgressionAccessEvidenceView>,
    pub requirements: ProgressionRequirementCoverage,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub access_occurrences: Vec<ProgressionAccessOccurrenceView>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub non_selector_notes: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub selector: Option<Box<ProgressionSelectorView>>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ProgressionRequirementCoverage {
    Included {
        tree: Vec<ProgressionRequirementView>,
        witnesses: Vec<ProgressionWitnessView>,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "openapi", schema(nullable = false))]
        condensable_match: Option<String>,
    },
    Omitted,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionAccessOfferingView {
    pub level: u8,
    pub slot: String,
    pub notes: Vec<String>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionAccessEvidenceView {
    pub role: String,
    pub location: ContentLocationView,
    pub navigation: RecordNavigationView,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub occurrence: Option<String>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionAccessContextView {
    pub navigation: RecordNavigationView,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub role: Option<String>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ProgressionAccessPageView {
    pub entries: Vec<ProgressionAccessEntryView>,
    pub next_offset: Option<usize>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionFeatGroupView {
    #[cfg_attr(feature = "openapi", schema(required))]
    pub level: Option<u8>,
    pub entries: Vec<ProgressionAccessEntryView>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ProgressionFeatGroupPageView {
    pub groups: Vec<ProgressionFeatGroupView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub next_offset: Option<usize>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressionRequirementKind {
    AllOf,
    AnyOf,
    Record,
    Proficiency,
    AttributeMinimum,
    Casting,
    Companion,
    Condition,
    Unresolved,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionRequirementView {
    pub kind: ProgressionRequirementKind,
    #[cfg_attr(feature = "openapi", schema(no_recursion))]
    pub children: Vec<ProgressionRequirementView>,
    pub label: String,
    /// Authored text following the linked label, rendered outside the link.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub link_suffix: Option<String>,
    /// Stable typed identity for graph traversal, separate from the authored path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub subject_key: Option<String>,
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub navigation: Option<RecordNavigationView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub companion: Option<CompanionCapability>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub has_prerequisites: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub fact: Option<ProgressionRequirementFactView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub source_location: Option<ContentLocationView>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionWitnessView {
    pub path: String,
    pub alternative: bool,
    /// The linked record alone omits a qualification on this requirement.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub retain_requirement: bool,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionEntryView {
    pub navigation: RecordNavigationView,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub level: Option<u8>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub has_prerequisite_dependents: bool,
    pub requirements: Vec<ProgressionRequirementView>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub access_occurrences: Vec<ProgressionAccessOccurrenceView>,
    pub witnesses: Vec<ProgressionWitnessView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub condensable_match: Option<String>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ProgressionPageView {
    pub entries: Vec<ProgressionEntryView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub next_offset: Option<usize>,
    /// Present only on opted-in reverse ancestry reads.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ancestry_evidence: Vec<ProgressionAncestryEvidenceView>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionAncestryEvidenceView {
    pub provider: String,
    pub trait_key: String,
    pub pool: String,
    pub location: ContentLocationView,
    pub source: RecordNavigationView,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressionPathAccessKind {
    Offer,
    Grant,
    RequiredDedication,
    DeclaredGrant,
    RankIncrease,
    Reference,
    CompanionAccess,
    HeritageChoice,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionAccessOccurrenceView {
    /// Opaque occurrence identity in the response's reference generation.
    pub id: String,
    pub provider: String,
    pub target: String,
    pub printed_level: Option<u8>,
    pub mechanism: ProgressionAccessMechanismView,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub evidence: Vec<ProgressionRouteEvidenceView>,
    /// Conditions for this occurrence. Omitted when the read did not project them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub qualification: Option<Box<ProgressionRouteQualificationView>>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionRouteQualificationView {
    /// Conditions independent of how the provider was acquired.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub route_requirements: Option<ProgressionResidualView>,
    /// Present only when normal entry into the provider supplies additional facts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub normal_entry: Option<ProgressionResidualView>,
    pub prerequisite_policy: ProgressionRoutePrerequisitePolicy,
    pub additional_requirements: Vec<ProgressionRequirementView>,
    /// Complete only when the route policy, requirements and any trigger are known.
    pub complete: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub waived_requirements: Vec<ProgressionRequirementView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub trigger: Option<ProgressionGrantTriggerView>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub evidence: Vec<ProgressionRouteEvidenceView>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressionRoutePrerequisitePolicy {
    Applies,
    Waived,
    Adjusted,
    Unresolved,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionGrantTriggerView {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub expression: Option<Box<ProgressionGrantExpression>>,
    /// Display text only for a fully interpreted trigger.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub description: Option<String>,
    pub condition: ProgressionGrantConditionView,
    /// Temporary grant derived while the rule is active.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub in_memory_only: bool,
    pub timing: ProgressionGrantTriggerTiming,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressionGrantTriggerTiming {
    OnGrant,
    Rechecked,
    Unresolved,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ProgressionAccessMechanismView {
    ClassFeat {},
    ArchetypeFeat {
        offered_level: u8,
        skill_feat: bool,
    },
    ClassChoice {
        offered_level: u8,
    },
    ClassArchetypeChoice {
        offered_level: u8,
    },
    RequiredDedication {
        level: u8,
    },
    MulticlassFeat {
        selector: Box<ProgressionSelectorView>,
    },
    AncestryFeat {
        trait_key: String,
    },
    ScheduledGrant {
        granted_level: Option<u8>,
    },
    FixedGrant {
        granted_level: Option<u8>,
    },
    DeclaredGrant {
        condition: Option<ProgressionGrantConditionView>,
    },
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProgressionSelectorView {
    pub class: String,
    pub dedication: String,
    pub selector_level: u8,
    pub maximum_feat_level: Option<u8>,
    pub prerequisite_level: Option<ProgressionPrerequisiteLevelView>,
    pub repeatable: bool,
    pub requires_bard_muse: bool,
    pub authored_notes: Vec<String>,
    /// The checked selector declaration, distinct from any listing of the selector.
    pub witness: String,
    pub evidence: ProgressionRouteEvidenceView,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ProgressionPrerequisiteLevelView {
    HalfCharacterLevel { authored_text: String },
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressionRank {
    Trained,
    Expert,
    Master,
    Legendary,
}

impl ProgressionRank {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Trained => "trained",
            Self::Expert => "expert",
            Self::Master => "master",
            Self::Legendary => "legendary",
        }
    }
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ProgressionGrantConditionView {
    SkillRank {
        skill: String,
        minimum: ProgressionRank,
    },
    Unmodeled {},
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProgressionRouteEvidenceView {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub navigation: Option<Box<RecordNavigationView>>,
    pub kind: ProgressionRouteEvidenceKind,
    pub location: ContentLocationView,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub occurrence: Option<String>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressionRouteEvidenceKind {
    ArchetypeListing,
    ClassChoice,
    ClassArchetypeRule,
    MulticlassSelector,
    AncestryPool,
    Grant,
    RoutePrerequisiteRule,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionPathAccessView {
    pub id: String,
    pub kind: ProgressionPathAccessKind,
    pub label: String,
    pub level: Option<u8>,
    pub feat_level: Option<u8>,
    pub selector_level: Option<u8>,
    pub evidence: Option<RecordNavigationView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub evidence_location: Option<ContentLocationView>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub additional_evidence: Vec<RecordNavigationView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub occurrence: Option<ProgressionAccessOccurrenceView>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionPathEntryView {
    pub record: ProgressionEntryView,
    pub access: Vec<ProgressionPathAccessView>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionGraphNodeView {
    pub subject: ProgressionGraphSubject,
    pub kind: ProgressionRequirementKind,
    pub label: String,
    pub level: Option<u8>,
    pub navigation: Option<RecordNavigationView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub fact: Option<ProgressionRequirementFactView>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionGraphLinkView {
    pub neighbor: ProgressionGraphNodeView,
    pub route: ProgressionPathAccessView,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ProgressionGraphPageView {
    pub dependents: Vec<ProgressionEntryView>,
    pub links: Vec<ProgressionGraphLinkView>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub record_routes: Vec<ProgressionPathEntryView>,
    pub next_offset: Option<usize>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressionBrowseCategory {
    Skills,
    Classes,
    Ancestries,
    Archetypes,
    Companions,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ProgressionFinderInput {
    Search { text: String },
    Browse { category: ProgressionBrowseCategory },
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProgressionFinderRequest {
    pub artifact_generation: String,
    pub input: ProgressionFinderInput,
    pub offset: usize,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ProgressionMatchView {
    Subject {
        node: Box<ProgressionGraphNodeView>,
        description: Option<String>,
    },
    Skill {
        label: String,
        ranks: Vec<ProgressionGraphNodeView>,
    },
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionDirectoryEntryView {
    pub node: ProgressionGraphNodeView,
    pub explorable: bool,
    pub source: Option<String>,
    pub detail: Option<String>,
    pub journal: Option<RecordNavigationView>,
    pub heritage_count: usize,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionDirectoryGroupView {
    pub key: String,
    pub label: String,
    pub entries: Vec<ProgressionDirectoryEntryView>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ProgressionFamilyView {
    Class {
        advancement: Box<ClassAdvancementView>,
        journal: Option<Box<RecordNavigationView>>,
        feat_pool: ProgressionFeatPoolView,
        explorable_features: Vec<String>,
    },
    Ancestry {
        choices: Vec<ProgressionGraphNodeView>,
        feat_pool: ProgressionFeatPoolView,
    },
    Heritage {
        parent: Option<Box<ProgressionGraphNodeView>>,
        versatile: bool,
        feat_pools: Vec<ProgressionFeatPoolView>,
    },
    Archetype {
        feat_pool: ProgressionFeatPoolView,
    },
    Other,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressionPoolLevelKind {
    Printed,
    Offered,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionFeatPoolView {
    pub key: String,
    pub label: String,
    pub level_kind: ProgressionPoolLevelKind,
    pub groups: Vec<ProgressionPoolId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<Box<ProgressionAccessEvidenceView>>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionArchetypeFeatGroupView {
    pub pool: ProgressionPoolId,
    pub page: ProgressionAccessPageView,
    pub companion_capabilities: Vec<CompanionCapability>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionArchetypeFeatGroupsView {
    pub after_level: Option<u8>,
    pub next_after_level: Option<u8>,
    pub groups: Vec<ProgressionArchetypeFeatGroupView>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionFinderView {
    pub artifact_generation: String,
    pub matches: Vec<ProgressionMatchView>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub directory: Vec<ProgressionDirectoryGroupView>,
    pub next_offset: Option<usize>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ProgressionSubjectRead {
    Overview {},
    Connections {
        direction: ProgressionPathDirection,
        offset: usize,
        #[serde(default)]
        scope: Option<ProgressionConnectionScope>,
    },
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProgressionSubjectRequest {
    pub artifact_generation: String,
    pub key: String,
    pub read: ProgressionSubjectRead,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ProgressionSubjectResult {
    Overview {
        node: Box<ProgressionGraphNodeView>,
        context: Option<String>,
        incoming: ProgressionGraphPageView,
        outgoing: ProgressionGraphPageView,
    },
    Connections {
        direction: ProgressionPathDirection,
        offset: usize,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        scope: Option<ProgressionConnectionScope>,
        page: ProgressionGraphPageView,
    },
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionSubjectView {
    pub artifact_generation: String,
    pub key: String,
    pub result: ProgressionSubjectResult,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionPoolView {
    pub trait_key: String,
    pub label: String,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompanionAcquisitionView {
    pub capability: CompanionCapability,
    pub label: String,
    pub providers: Vec<CompanionProviderView>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompanionProviderView {
    pub record: CompanionOptionView,
    pub special: bool,
    pub routes: Vec<CompanionRouteView>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompanionRouteView {
    pub special: bool,
    pub steps: Vec<CompanionOptionView>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompanionOptionContextView {
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub navigation: Option<RecordNavigationView>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompanionOptionView {
    pub navigation: RecordNavigationView,
    pub title: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub contexts: Vec<CompanionOptionContextView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub level: Option<u8>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionView {
    pub record: ProgressionRecordView,
    pub artifact_generation: String,
    pub result: ProgressionResult,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub companion_acquisition: Vec<CompanionAcquisitionView>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionRecordView {
    pub navigation: RecordNavigationView,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub level: Option<u8>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ProgressionResult {
    Overview(Box<ProgressionOverviewView>),
    Family {
        contents: ProgressionFamilyView,
    },
    ArchetypeFeatGroups(ProgressionArchetypeFeatGroupsView),
    Prerequisites {
        prerequisites: Vec<ProgressionRequirementView>,
    },
    GraphRoot {
        workspace_header: ProgressionWorkspaceHeaderView,
        prerequisites: Vec<ProgressionRequirementView>,
    },
    RequiredBy {
        page: ProgressionPageView,
    },
    AvailableThrough(ProgressionAvailableThroughView),
    AccessProviders {
        page: ProgressionAccessPageView,
    },
    AncestryRoutes {
        page: ProgressionPageView,
    },
    Graph {
        subject: ProgressionGraphSubject,
        direction: ProgressionPathDirection,
        offset: usize,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        scope: Option<ProgressionConnectionScope>,
        page: ProgressionGraphPageView,
    },
    Pool(ProgressionPoolPageView),
    FeatGroups {
        page: ProgressionFeatGroupPageView,
    },
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionOverviewView {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub workspace_header: Option<ProgressionWorkspaceHeaderView>,
    pub prerequisites: Vec<ProgressionRequirementView>,
    pub required_by: ProgressionPageView,
    pub available_through: ProgressionAvailableThroughView,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub incoming: Option<ProgressionGraphPageView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outgoing: Option<ProgressionGraphPageView>,
    pub ancestry_feat_pools: Vec<ProgressionPoolView>,
    pub access_pools: Vec<ProgressionAccessPoolView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub pool_preview: Option<ProgressionPoolPageView>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionWorkspaceHeaderView {
    pub has_progression: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub rules: Option<ProgressionRulesView>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ProgressionRulesView {
    Class { navigation: RecordNavigationView },
    Archetype { navigation: RecordNavigationView },
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionAvailableThroughView {
    pub access_providers: ProgressionAccessPageView,
    pub ancestry_routes: ProgressionPageView,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionPoolPageView {
    pub pool: ProgressionPoolId,
    pub contents: ProgressionPoolContentsView,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ProgressionPoolContentsView {
    Ancestry { page: ProgressionPageView },
    Access { page: ProgressionAccessPageView },
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ProgressionResidualView {
    Covered,
    Waived,
    Required {
        requirements: Vec<ProgressionRequirementView>,
    },
    /// The grant does not state whether these ordinary requirements apply.
    Conditional {
        requirements: Vec<ProgressionRequirementView>,
    },
    Incomplete {
        requirements: Vec<ProgressionRequirementView>,
    },
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressionGrantComparison {
    Exact,
    AtLeast,
    Above,
    Below,
    AtMost,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressionGrantOption {
    Class,
    Feat,
    Feature,
    Heritage,
    Choice,
    Familiar,
    Junction,
    Runtime,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ProgressionGrantExpression {
    SkillRank {
        skill: String,
        comparison: ProgressionGrantComparison,
        rank: ProgressionRank,
    },
    Level {
        comparison: ProgressionGrantComparison,
        level: u8,
    },
    Option {
        family: ProgressionGrantOption,
        value: String,
        producer: Option<usize>,
    },
    All {
        #[cfg_attr(feature = "openapi", schema(no_recursion))]
        children: Vec<Self>,
    },
    Any {
        #[cfg_attr(feature = "openapi", schema(no_recursion))]
        children: Vec<Self>,
    },
    Not {
        #[cfg_attr(feature = "openapi", schema(no_recursion))]
        child: Box<Self>,
    },
    Unsupported {
        reason: String,
    },
}
