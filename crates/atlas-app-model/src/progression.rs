mod requirements;
pub use requirements::ProgressionRequirementBody;

use crate::{ClassAdvancementView, ContentLocationView, RecordNavigationView};
use atlas_domain::CompanionCapability;
pub use atlas_domain::ProgressionRoutePrerequisitePolicy;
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
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub spell_advancement: bool,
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
    DirectOptions {
        offset: usize,
    },
    Overview {
        /// Include the displayed access records' ordinary prerequisites and matching evidence.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        include_entry_requirements: bool,
        #[serde(default)]
        include_first_pool: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        include_ancestry_evidence: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        include_workspace_header: bool,
    },
    Prerequisites {},
    GraphRoot {},
    /// Page matching paths for one Search result in this reference generation.
    SearchMatches {
        filter: Box<atlas_domain::QueryPredicate>,
        number: u32,
    },
    Contribution {
        contributor: atlas_domain::RecordKey,
        decision: String,
        target: atlas_domain::RecordKey,
        role: atlas_domain::query::ContributionRole,
    },
    RequiredBy {
        offset: usize,
    },
    AvailableThrough {
        /// Include the displayed access records' ordinary prerequisites and matching evidence.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        include_entry_requirements: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        include_ancestry_evidence: bool,
    },
    AccessProviders {
        /// Include the displayed access records' ordinary prerequisites and matching evidence.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        include_entry_requirements: bool,
        offset: usize,
    },
    AncestryRoutes {
        /// Include the displayed access records' ordinary prerequisites and matching evidence.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        include_entry_requirements: bool,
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
        /// Include the displayed access records' ordinary prerequisites and matching evidence.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        include_entry_requirements: bool,
        pool: ProgressionPoolId,
        offset: usize,
    },
}

impl ProgressionRead {
    pub fn include_entry_requirements(&self) -> bool {
        match self {
            Self::Overview {
                include_entry_requirements,
                ..
            }
            | Self::AvailableThrough {
                include_entry_requirements,
                ..
            }
            | Self::AccessProviders {
                include_entry_requirements,
                ..
            }
            | Self::AncestryRoutes {
                include_entry_requirements,
                ..
            }
            | Self::Pool {
                include_entry_requirements,
                ..
            } => *include_entry_requirements,
            Self::DirectOptions { .. }
            | Self::Prerequisites {}
            | Self::SearchMatches { .. }
            | Self::Contribution { .. }
            | Self::GraphRoot {}
            | Self::RequiredBy { .. }
            | Self::Graph { .. } => false,
        }
    }

    pub fn offset(&self) -> usize {
        match self {
            Self::DirectOptions { offset }
            | Self::RequiredBy { offset, .. }
            | Self::AccessProviders { offset, .. }
            | Self::AncestryRoutes { offset, .. }
            | Self::Graph { offset, .. }
            | Self::Pool { offset, .. } => *offset,
            Self::Overview { .. }
            | Self::Prerequisites {}
            | Self::SearchMatches { .. }
            | Self::Contribution { .. }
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
    Outcomes,
    CompanionAccess,
    Requirements,
    References,
    RankChanges,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ProgressionSubject {
    Pool { key: String },
    Choice { key: String },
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
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProgressionDirectionRequest {
    pub artifact_generation: String,
    pub visits: Vec<ProgressionDirectionTarget>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProgressionDirectionTarget {
    pub record_key: String,
    #[serde(default)]
    pub visit_scope: Option<String>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionDirectionResponse {
    pub artifact_generation: String,
    pub visits: Vec<ProgressionDirectionVisit>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionDirectionVisit {
    pub record_key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub visit_scope: Option<String>,
    /// Absent for a missing record or rejected binding. Never broaden its scope.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub evidence: Option<ProgressionDirectionEvidence>,
}

/// An omitted family needs its first page. A present family covers the whole
/// first page, including empty results. Each independent next_offset indicates
/// further pages only for that stream, including nested direct options.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ProgressionDirectionEvidence {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub prerequisites: Option<Vec<ProgressionRequirementView>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub required_by: Option<ProgressionPageView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub incoming: Option<ProgressionDirectionGraph>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub outgoing: Option<ProgressionDirectionGraph>,
}

/// Only the witnesses consumed by the graph's occurrence resolver. No outcome
/// panels, prompts, grants, source notes, section headings or casting details.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionDirectionGraph {
    pub links: Vec<ProgressionGraphLinkView>,
    pub contributions: Vec<ProgressionGraphLinkView>,
    pub facts: Vec<ProgressionLinkView>,
    pub record_routes: Vec<ProgressionEntryView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub decisions: Option<Box<ProgressionDecisionsView>>,
    pub next_offset: Option<usize>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProgressionRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub visit_scope: Option<String>,
    pub record_key: String,
    pub artifact_generation: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub list_page: bool,
    pub read: ProgressionRead,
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
    Selectable,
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
    /// Occurrence that supplied this answer, even for two slots on one record.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub member_offer: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub actions: Vec<ProgressionLinkView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub option_count: Option<usize>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub qualifications: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub facts: Vec<ProgressionLinkView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub identity: Option<ProgressionRecordIdentityView>,
    pub id: String,
    pub navigation: RecordNavigationView,
    pub title: String,
    /// Printed level of the displayed record. Offers and grants can have different levels.
    pub level: Option<u8>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub has_prerequisite_dependents: bool,
    pub context: Vec<ProgressionAccessContextView>,
    pub requirements: ProgressionRequirementCoverage,
    pub routes: Vec<ProgressionAccessOccurrenceView>,
    /// A selector offered by this record. Concrete choices carry their selector on the route.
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
    /// One complete outgoing set shares its route label, timing and this many
    /// leading notes. Further notes qualify the individual spell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub shared_spell_notes: Option<usize>,
    /// Rules for the options in this section. The first page owns the instructions.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub instructions: Vec<String>,
    /// Omitted option counts are zero only after all members have been counted.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub member_counts_complete: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub step: Option<Box<ProgressionStepView>>,
    /// Referenced definitions, keyed by provider and ordered by producer.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub prompts: std::collections::BTreeMap<String, Vec<atlas_domain::Prompt>>,
    pub entries: Vec<ProgressionAccessEntryView>,
    pub next_offset: Option<usize>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionRequirementView {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub option_count: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub destination: Option<ProgressionLinkView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub identity: Option<ProgressionRecordIdentityView>,
    /// A readable rendering of this whole group is already present in label.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub label_is_summary: bool,
    pub body: ProgressionRequirementBody,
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
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub has_prerequisites: bool,
    /// This mandatory leaf can be matched by its exact subject and reading destination.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub shareable: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub source_location: Option<ContentLocationView>,
}

impl ProgressionRequirementView {
    pub fn children(&self) -> &[Self] {
        match &self.body {
            ProgressionRequirementBody::AllOf { children }
            | ProgressionRequirementBody::AnyOf { children } => children,
            _ => &[],
        }
    }

    pub fn has_unavailable_text(&self) -> bool {
        matches!(self.body, ProgressionRequirementBody::Unavailable {})
    }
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
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub actions: Vec<ProgressionLinkView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub visit_scope: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub option_count: Option<usize>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub qualifications: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub facts: Vec<ProgressionLinkView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub identity: Option<ProgressionRecordIdentityView>,
    pub navigation: RecordNavigationView,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub level: Option<u8>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub has_prerequisite_dependents: bool,
    pub requirements: Vec<ProgressionRequirementView>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub routes: Vec<ProgressionAccessOccurrenceView>,
    pub witnesses: Vec<ProgressionWitnessView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub condensable_match: Option<String>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ProgressionPageView {
    /// Referenced definitions, keyed by provider and ordered by producer.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub prompts: std::collections::BTreeMap<String, Vec<atlas_domain::Prompt>>,
    pub entries: Vec<ProgressionEntryView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub next_offset: Option<usize>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressionAccessRole {
    Offer,
    Grant,
    RequiredDedication,
    DeclaredGrant,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ProgressionPathAccessKind {
    Effect {
        outcome: Box<ProgressionOutcomeView>,
    },
    RankIncrease {},
    Reference {},
    CompanionAccess {
        companion_provider: Box<CompanionOptionView>,
    },
    /// A checked, limited choice along a companion path, never proof of an award.
    CompanionChoice {
        choice: CompanionEdgeView,
    },
    HeritageChoice {},
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionAccessOccurrenceView {
    /// A source-specific heading on an outgoing Graph route.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub section_heading: Option<String>,
    /// Opaque occurrence identity in the response's reference generation.
    pub id: String,
    pub provider: String,
    pub target: String,
    /// The target's level regardless of the direction of the read.
    pub printed_level: Option<u8>,
    /// The level used by this route. Selectors carry their own level and limits.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub route_level: Option<ProgressionRouteLevelView>,
    pub kind: ProgressionAccessRole,
    pub label: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub award: Option<Box<ProgressionAwardView>>,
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
    pub route_requirements: ProgressionResidualView,
    /// Present only when normal entry into the provider supplies additional facts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub normal_entry: Option<ProgressionResidualView>,
    pub prerequisite_policy: ProgressionRoutePrerequisitePolicy,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub waived_requirements: Vec<ProgressionRequirementView>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub evidence: Vec<ProgressionRouteEvidenceView>,
    /// Bound to this occurrence and to paths in its independent requirements.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub entry_evidence: Vec<ProgressionEntryEvidenceView>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressionEntryEvidenceKind {
    ScheduledFeature,
    StartingSkill,
    /// Explains an earlier grant without establishing present possession.
    PriorCompanionGrant,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionEntryEvidenceView {
    pub path: String,
    pub kind: ProgressionEntryEvidenceKind,
    pub level: u8,
    pub label: String,
    pub source: ContentLocationView,
    pub support: RecordNavigationView,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionAwardView {
    /// Fixed or variable allowance read from the referenced decision.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub spell_amount: Option<atlas_domain::SpellAmount>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub spell_picker_heading: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub spell_display_group: Option<String>,
    /// Shared allowance, independent of the extension supplying an alternative.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub spell_budget: Option<String>,
    /// Common instruction for the whole set of alternatives on one provider.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub spell_group: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub spell_group_note: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub spell_selection: Option<atlas_domain::SpellSelection>,
    pub receipt: atlas_domain::Receipt,
    /// The class whose levels govern this spell award, when applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub spell_class: Option<String>,
    pub timing: atlas_domain::OutcomeTiming,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub condition: Option<atlas_domain::ActivationCondition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub description: Option<String>,
}

pub use atlas_domain::ProgressionGrantTriggerTiming;

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ProgressionRouteLevelView {
    /// A native offer at the target's printed level.
    Printed {},
    Offered {
        level: u8,
    },
    Granted {
        level: u8,
    },
    Required {
        level: u8,
    },
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ProgressionAccessMechanismView {
    BuildChoice {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "openapi", schema(nullable = false))]
        choice: Option<String>,
        picks: u8,
    },
    ClassFeat {},
    ArchetypeFeat {
        skill_feat: bool,
    },
    ClassChoice {},
    ClassArchetypeChoice {},
    RequiredDedication {},
    Selectable {
        selection: atlas_domain::AccessSelection,
    },
    MulticlassFeat {
        selector: Box<ProgressionSelectorView>,
    },
    AncestryFeat {
        trait_key: String,
        /// The pool name on browser native ancestry links and opted-in reverse ancestry reads.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "openapi", schema(nullable = false))]
        pool: Option<String>,
    },
    ScheduledGrant {},
    FixedGrant {},
    DeclaredGrant {},
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProgressionSelectorView {
    pub class: String,
    pub dedication: String,
    /// Caption for the exact dedication when projected on a route.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub dedication_title: Option<String>,
    pub selector_level: u8,
    pub maximum_feat_level: Option<u8>,
    pub excluded_traits: Vec<String>,
    pub prerequisite_level: Option<atlas_domain::PrerequisiteLevel>,
    pub repeatable: bool,
    pub option_tag: Option<atlas_domain::SelectedClassOption>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub restrictions: Vec<String>,
    pub facts: Vec<String>,
    pub authored_notes: Vec<String>,
    /// The checked selector declaration, distinct from any listing of the selector.
    pub occurrence_id: String,
    pub evidence: ProgressionRouteEvidenceView,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressionRecordQualification {
    Plain,
    /// The qualifier identifies the record (for example, a named heritage).
    QualifiedIdentity,
    Other,
}

impl ProgressionRecordQualification {
    /// Whether the named record alone establishes this clause.
    pub fn is_identity(self) -> bool {
        matches!(self, Self::Plain | Self::QualifiedIdentity)
    }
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
    Selection,
    AncestryPool,
    Grant,
    RoutePrerequisiteRule,
    Training,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ProgressionPathAccessView {
    Access(Box<ProgressionAccessOccurrenceView>),
    Relation(Box<ProgressionRelatedSubjectView>),
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ProgressionOutcomeLayout {
    Single,
    Schedule { stage: String },
}

/// An earlier spell selected for this path only. Neither alternative creates
/// a named grant or changes the canonical spell list.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ProgressionSpellInputView {
    PreparationSource {
        source: atlas_domain::RecordKey,
        pool: atlas_domain::SpellPool,
    },
    OtherTradition {
        source: atlas_domain::RecordKey,
        spell: atlas_domain::RecordKey,
        from: atlas_domain::SpellTradition,
        cast_as: atlas_domain::SpellTradition,
    },
    AncestryInnate {
        source: atlas_domain::RecordKey,
        spell: atlas_domain::RecordKey,
        /// The named award retains the selection role, frequency and lifetime.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "openapi", schema(nullable = false))]
        receipt: Option<Box<atlas_domain::Receipt>>,
        /// The provider can have several picks with the same member.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "openapi", schema(nullable = false))]
        offer: Option<Box<atlas_domain::SpellAdvancement>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "openapi", schema(nullable = false))]
        condition: Option<Box<atlas_domain::ActivationCondition>>,
    },
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionOutcomeView {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub spell_input: Option<ProgressionSpellInputView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub spell_address: Option<String>,
    /// Editable browsing only. The spells matched by this predicate are not destinations.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub spell_search: Option<crate::ReferenceFilterActionView>,
    /// A focused rank can inherit its schedule without the full provider block.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub inherited_from: Option<ProgressionSubjectView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub rank_context: Option<atlas_domain::RankContext>,
    /// References a proficiency block included in this response that presents
    /// this exact rank. Shared decision identity alone never hides an effect.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub grant_id: Option<String>,
    pub effect: atlas_domain::Effect,
    pub selection: atlas_domain::OutcomeSelection,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub condition: Option<atlas_domain::ActivationCondition>,
    pub timing: atlas_domain::OutcomeTiming,
    pub presentation: ProgressionOutcomePresentation,
}

/// Stable grouping identity, independent of the labels rendered to readers.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressionOutcomeSectionKind {
    Providers,
    SkillChoices,
    ConditionalChoices,
    ConditionalGrants,
    FeatureChoices,
    SpellChoices,
    GrantedFeatures,
    Proficiencies,
    Spellcasting,
    SpellcastingChanges,
    RemovedFeatures,
    RemovedBy,
    ReplacedFeatures,
    ReplacedBy,
    ProficiencyChanges,
    Senses,
    Languages,
    Speeds,
    SpeedChanges,
    FamiliarAbilities,
    FamiliarAbilityLimits,
    InvestedItemLimit,
    InvestmentLimits,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionOutcomeSection {
    pub kind: ProgressionOutcomeSectionKind,
    pub label: String,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionOutcomePresentation {
    pub heading: ProgressionOutcomeSection,
    pub reverse_heading: ProgressionOutcomeSection,
    pub group_id: String,
    pub order: usize,
    pub layout: ProgressionOutcomeLayout,
    /// Normal outgoing List placement only. The original effect and evidence
    /// remain available for addressed visits and other consumers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub spell_placement: Option<SpellPlacement>,
    /// Equivalence keys for composing a complete set of outgoing spell pages.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub spell_display: Option<SpellDisplay>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpellDisplay {
    /// Identical reader destination, independent of the terms of the award.
    pub reading: String,
    /// Equivalent across alternative traditions only. Repeated effects within
    /// one tradition remain separate occurrences.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub alternative: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub group: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub search: Option<String>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SpellPlacement {
    ReferenceOnly,
    Acquisition,
    SelectionTerm,
    Replacement,
    Capacity,
    Change,
    /// One row of a capacity schedule. Totals and increases have different columns.
    SlotSchedule {
        timing: String,
        column: String,
        value: String,
        terms: Vec<String>,
    },
    InitialPool {
        text: String,
    },
    IndependentLearning {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "openapi", schema(nullable = false))]
        activity: Option<Box<ProgressionRecordView>>,
        text: String,
    },
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionRelatedSubjectView {
    pub id: String,
    #[serde(flatten)]
    pub kind: ProgressionPathAccessKind,
    pub label: String,
    #[cfg_attr(feature = "openapi", schema(required))]
    pub level: Option<u8>,
    #[cfg_attr(feature = "openapi", schema(required))]
    pub evidence: Option<RecordNavigationView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub evidence_location: Option<ContentLocationView>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

impl ProgressionRelatedSubjectView {
    pub fn outcome(&self) -> Option<&ProgressionOutcomeView> {
        match &self.kind {
            ProgressionPathAccessKind::Effect { outcome } => Some(outcome),
            _ => None,
        }
    }
}

impl ProgressionAccessMechanismView {
    pub fn selector(&self) -> Option<&ProgressionSelectorView> {
        match self {
            Self::MulticlassFeat { selector } => Some(selector),
            _ => None,
        }
    }
}

impl ProgressionAccessOccurrenceView {
    pub fn level(&self) -> Option<u8> {
        use ProgressionRouteLevelView::*;
        match self.route_level? {
            Printed {} => self.printed_level,
            Offered { level } | Granted { level } | Required { level } => Some(level),
        }
    }

    pub fn distinct_printed_level(&self) -> Option<u8> {
        self.printed_level
            .filter(|value| Some(*value) != self.level())
    }
}

impl ProgressionPathAccessView {
    pub fn id(&self) -> &str {
        match self {
            Self::Access(route) => &route.id,
            Self::Relation(link) => &link.id,
        }
    }

    pub fn occurrence(&self) -> Option<&ProgressionAccessOccurrenceView> {
        match self {
            Self::Access(route) => Some(route),
            Self::Relation(_) => None,
        }
    }

    pub fn into_occurrence(self) -> Option<ProgressionAccessOccurrenceView> {
        match self {
            Self::Access(route) => Some(*route),
            Self::Relation(_) => None,
        }
    }
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionSubjectView {
    /// Non-causal links to a referenced record or another view of a condition.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub related: Vec<ProgressionLinkView>,
    /// Optional editable browse action for a spell list. Its members are not neighbors.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub spell_search: Option<crate::ReferenceFilterActionView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub visit_scope: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub option_count: Option<usize>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub qualifications: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub facts: Vec<ProgressionLinkView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub identity: Option<ProgressionRecordIdentityView>,
    pub subject: ProgressionSubject,
    pub label: String,
    pub level: Option<u8>,
    pub navigation: Option<RecordNavigationView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub fact: Option<ProgressionRequirementBody>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionSourceNoteView {
    pub location: ContentLocationView,
    pub text: String,
    pub heading: ProgressionOutcomeSection,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionContributionView {
    /// The provider's source field for replaying the focused contribution request.
    pub decision_field: String,
    pub role: atlas_domain::query::ContributionRole,
    pub decision_id: String,
    pub group_id: String,
    pub provider: ProgressionSubjectView,
    pub input: ProgressionSubjectView,
    pub instruction: String,
    pub junction: String,
    pub input_label: String,
    pub input_condition: String,
    pub guidance: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub picks: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub member_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub restriction: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub rank: Option<u8>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionGraphLinkView {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub contribution: Option<ProgressionContributionView>,
    pub neighbor: ProgressionSubjectView,
    // OpenApiComponents registers this subtree once for all graph responses.
    #[cfg_attr(feature = "openapi", schema(no_recursion))]
    pub route: ProgressionPathAccessView,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionGrantView {
    pub id: String,
    pub grant: atlas_domain::Grant,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub inheritance: Option<ProgressionInheritanceView>,
    pub heading: ProgressionOutcomeSection,
    pub browse_skills: bool,
    pub notes: Vec<String>,
    pub destinations: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub summary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub table: Option<ProgressionGrantTableView>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionInheritanceView {
    pub source: ProgressionSubjectView,
    /// A single subject moves out of the table header into its caption.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub subject: Option<String>,
    /// Earlier steps covered by an effective rank remain available as graph routes.
    pub folded_routes: Vec<String>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionGrantTableView {
    pub label: String,
    pub columns: Vec<String>,
    pub rows: Vec<ProgressionGrantRowView>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionGrantRowView {
    pub cells: Vec<ProgressionGrantCellView>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionGrantCellView {
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub feature: Option<RecordNavigationView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub route_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub accessible_label: Option<String>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ProgressionGraphPageView {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub casting: Option<Box<crate::ClassCastingView>>,
    /// Outgoing awards of other providers whose immediate input is this record.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub contributions: Vec<ProgressionGraphLinkView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub decisions: Option<Box<ProgressionDecisionsView>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub facts: Vec<ProgressionLinkView>,
    /// Referenced definitions, keyed by provider and ordered by producer.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub prompts: std::collections::BTreeMap<String, Vec<atlas_domain::Prompt>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub grants: Vec<ProgressionGrantView>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub source_notes: Vec<ProgressionSourceNoteView>,
    pub dependents: Vec<ProgressionEntryView>,
    pub links: Vec<ProgressionGraphLinkView>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub record_routes: Vec<ProgressionEntryView>,
    pub next_offset: Option<usize>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressionBrowseCategory {
    Feats,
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
    Search {
        text: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        omit_spellcasting_indexes: bool,
    },
    Browse {
        category: ProgressionBrowseCategory,
    },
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
        node: Box<ProgressionSubjectView>,
        description: Option<String>,
    },
    Skill {
        label: String,
        ranks: Vec<ProgressionSubjectView>,
    },
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionDirectoryEntryView {
    pub node: ProgressionSubjectView,
    pub explorable: bool,
    pub source: Option<String>,
    /// Class key attributes or a distinct archetype feat title, excluding the ordinary dedication name.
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
pub enum ProgressionFamilyDetails {
    Class {
        advancement: Box<ClassAdvancementView>,
        journal: Option<Box<RecordNavigationView>>,
        explorable_features: Vec<String>,
    },
    Ancestry,
    Heritage {
        parent: Option<Box<ProgressionSubjectView>>,
        versatile: bool,
    },
    Archetype,
    Other,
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
    /// Descriptive prerequisites for the ordinary list. Never accepts a visit.
    TraditionSpellPaths {
        offset: usize,
    },
    SpellPaths {
        offset: usize,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        list_order: bool,
    },
    /// Verify a bounded set of drawn selections on one other offer.
    ChoiceMembers {
        members: Vec<String>,
    },
    PathContext {
        subject: ProgressionSubject,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "openapi", schema(nullable = false))]
        edit: Option<ProgressionInputEdit>,
    },
    InputOptions {
        subject: ProgressionSubject,
        input: String,
        query: String,
        offset: usize,
    },
    ChoiceOverview {
        /// In Finder only spell alternatives with a downstream use belong in the graph.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        paths_only: bool,
    },
    ChoiceSources {
        offset: usize,
    },
    ChoiceOptions {
        offset: usize,
    },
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
#[serde(deny_unknown_fields, try_from = "SubjectInput")]
pub struct ProgressionSubjectRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub visit_scope: Option<String>,
    pub artifact_generation: String,
    pub key: String,
    pub read: ProgressionSubjectRead,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SpellPathRank {
    Cantrip,
    Ranked { rank: u8 },
}

// Retain field presence until the read variant is known. Existing visits
// have always accepted null as an omitted scope.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SubjectInput {
    #[serde(default, deserialize_with = "present_scope")]
    visit_scope: Option<Option<String>>,
    artifact_generation: String,
    key: String,
    read: ProgressionSubjectRead,
}

fn present_scope<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Option<Option<String>>, D::Error> {
    Option::<String>::deserialize(d).map(Some)
}

impl TryFrom<SubjectInput> for ProgressionSubjectRequest {
    type Error = &'static str;
    fn try_from(input: SubjectInput) -> Result<Self, Self::Error> {
        if matches!(
            input.read,
            ProgressionSubjectRead::TraditionSpellPaths { .. }
        ) && input.visit_scope.is_some()
        {
            return Err("A tradition list cannot have a visit scope.");
        }
        Ok(Self {
            visit_scope: input.visit_scope.flatten(),
            artifact_generation: input.artifact_generation,
            key: input.key,
            read: input.read,
        })
    }
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionModifierView {
    pub key: String,
    pub minimum: i8,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionAttributeView {
    pub title: String,
    pub minimum: i8,
    pub modifiers: Vec<ProgressionModifierView>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ProgressionSubjectResult {
    SpellPaths {
        ranks: std::collections::BTreeMap<String, SpellPathRank>,
        options: ProgressionAccessPageView,
        targets: std::collections::BTreeMap<String, Vec<SpellDependentView>>,
        total: usize,
    },
    ChoiceMembers {
        members: Vec<String>,
        page: ProgressionAccessPageView,
    },
    PathContext {
        context: Box<ProgressionPathContextView>,
    },
    InputOptions {
        input: String,
        query: String,
        offset: usize,
        total: usize,
        options: Vec<ProgressionInputOptionView>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "openapi", schema(nullable = false))]
        next_offset: Option<usize>,
    },
    ChoiceOverview {
        node: Box<ProgressionSubjectView>,
        sources: ProgressionChoiceSourcesView,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "openapi", schema(nullable = false))]
        options: Option<ProgressionAccessPageView>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "openapi", schema(nullable = false))]
        active: Option<Box<ProgressionChoiceSourceView>>,
    },
    ChoiceSources {
        offset: usize,
        page: ProgressionChoiceSourcesView,
    },
    ChoiceOptions {
        offset: usize,
        page: ProgressionAccessPageView,
    },
    Overview {
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        spellcasting_index: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "openapi", schema(nullable = false))]
        attribute: Option<Box<ProgressionAttributeView>>,
        node: Box<ProgressionSubjectView>,
        context: Option<String>,
        /// A broader directory, never a route to this particular qualification.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "openapi", schema(nullable = false))]
        general_companion: Option<Box<ProgressionSubjectView>>,
        incoming: Box<ProgressionGraphPageView>,
        outgoing: Box<ProgressionGraphPageView>,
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
pub struct ProgressionSubjectResponse {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub visit_scope: Option<String>,
    pub artifact_generation: String,
    /// Exact request key, including for links published by older releases.
    pub key: String,
    /// Set only for a historical key verified against an indexed occurrence.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub canonical_key: Option<String>,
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
    /// Starting option followed by each intermediate destination.
    pub steps: Vec<CompanionOptionView>,
    /// The final destination is the enclosing provider record.
    pub terminal: CompanionEdgeView,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CompanionEdgeView {
    Grant,
    Choice,
    SpecialChoice { level: u8 },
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub identity: Option<ProgressionRecordIdentityView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub incoming: Option<CompanionEdgeView>,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub visit_scope: Option<String>,
    pub record: ProgressionRecordView,
    pub artifact_generation: String,
    pub result: ProgressionResult,
    /// Immediate comparable trees only. A root List with fewer than two comparable leaves
    /// returns an empty list. Omission means the caller did not request evidence.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub prerequisite_branches: Option<Vec<ProgressionPrerequisiteBranchView>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub companion_acquisition: Vec<CompanionAcquisitionView>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionPrerequisiteBranchView {
    pub record_key: String,
    pub prerequisites: Vec<ProgressionRequirementView>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionRecordIdentityView {
    /// Base rank of the record, independent of acquisition level and list rank.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub spell_rank: Option<u8>,
    pub category: ProgressionSourceCategory,
    pub kind: String,
    pub source: String,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressionSourceCategory {
    CharacterBackground,
    Class,
    ClassFeature,
    Feat,
    Ancestry,
    Heritage,
    Other,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionRecordView {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub identity: Option<ProgressionRecordIdentityView>,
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
    SearchMatches(crate::ProgressionMatchesView),
    DirectOptions {
        offset: usize,
        page: ProgressionAccessPageView,
    },
    Overview(Box<ProgressionOverviewView>),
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
        page: ProgressionAccessPageView,
    },
    Graph {
        subject: ProgressionSubject,
        direction: ProgressionPathDirection,
        offset: usize,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        scope: Option<ProgressionConnectionScope>,
        page: ProgressionGraphPageView,
    },
    Pool(ProgressionPoolPageView),
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionOverviewView {
    /// Unscoped list membership, separate from actual acquisition routes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub spell_lists: Vec<ProgressionLinkView>,
    /// Class schedule, heritage parent or family classification for a List visit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub family: Option<ProgressionFamilyDetails>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<ProgressionLinkView>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub facts: Vec<ProgressionLinkView>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub qualifications: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub direct_options: Option<ProgressionAccessPageView>,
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
    /// Exact incoming selection for a graph opened on a scoped member.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub selection: Option<Box<ProgressionChoiceSourceView>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub option_count: Option<usize>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub qualifications: Vec<String>,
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
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<ProgressionLinkView>,
    pub access_providers: ProgressionAccessPageView,
    pub ancestry_routes: ProgressionAccessPageView,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionPoolPageView {
    pub pool: ProgressionPoolId,
    pub page: ProgressionAccessPageView,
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
    /// At least one remaining clause lacks an intact representation.
    Incomplete {
        disposition: ProgressionRequirementDisposition,
        requirements: Vec<ProgressionRequirementView>,
    },
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressionRequirementDisposition {
    Applicable,
    Conditional,
}

impl ProgressionResidualView {
    pub fn applicable(&self) -> &[ProgressionRequirementView] {
        match self {
            Self::Required { requirements }
            | Self::Incomplete {
                requirements,
                disposition: ProgressionRequirementDisposition::Applicable,
            } => requirements,
            _ => &[],
        }
    }
}

impl ProgressionRouteQualificationView {
    pub fn at_normal_entry(&self) -> &ProgressionResidualView {
        self.normal_entry
            .as_ref()
            .unwrap_or(&self.route_requirements)
    }
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionScheduledPickView {
    /// Later feats have a real archetype offer in addition to the scheduled pick.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub archetype: Option<String>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpellGraphRankView {
    /// Zero denotes cantrips. A learned rank can include lower printed ranks.
    pub rank: u8,
    pub label: String,
    pub timing: String,
    pub details: Vec<String>,
    pub onward: usize,
    pub group: String,
    pub provider: String,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpellOfferView {
    /// A local acquisition already explained by this offer, if both rows are loaded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub represented_address: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub learned_rank: Option<atlas_domain::SpellRank>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub search_all: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub instruction_group: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub schedule_level: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub supplier_address: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exceptions: Vec<SpellAlternativeView>,
    /// Provider-qualified schedule row. Source and trigger retain their original thresholds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub scheduled_level: Option<u8>,
    /// Compact alternative name when count and rank alone cannot identify a casting path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub casting_branch: Option<String>,
    /// Required class for a shared choice. A class can have several tradition branches.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub class_branch: Option<String>,
    /// Mutually exclusive views of one casting schedule, never additional picks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub tradition_branch: Option<String>,
    /// Graph-only grouping of a checked spell choice, without consuming picks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub graph: Option<SpellGraphRankView>,
    /// The access clause among the choice qualifications, when supplied.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub access_qualification: Option<String>,
    /// Only attach a class pick to the matching provider's verified table.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub schedule_track: Option<crate::CastingTrack>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub picks: Option<u8>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub on_acquisition: bool,
    pub address: String,
    /// Stable within the projection. Only rank and quantity vary in scheduled rows.
    pub series: String,
    pub summary: String,
    pub cadence: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub browse: Option<crate::ReferenceFilterActionView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub offer_scope: Option<String>,
    pub source: atlas_domain::SpellAdvancement,
    pub conditional_candidates: usize,
    pub structural_count: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub condition: Option<atlas_domain::ActivationCondition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub via: Option<atlas_domain::RecordKey>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub trigger: Option<atlas_domain::SpellAdvancement>,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionStepView {
    /// This decision supplies the next source of spells on a dependent path.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub spell_source: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    // The router registers the shared offer once instead of traversing its rules for every link.
    #[cfg_attr(feature = "openapi", schema(no_recursion, nullable = false))]
    pub spell: Option<Box<SpellOfferView>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub scheduled: Option<ProgressionScheduledPickView>,
    /// Checked occurrences of the traced member on a reverse visit.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    // An occurrence qualification can itself link to another progression step.
    #[cfg_attr(feature = "openapi", schema(no_recursion))]
    pub member_routes: Vec<ProgressionAccessOccurrenceView>,
    /// Equal only for the same choice role, independently of its suppliers.
    pub purpose: String,
    /// Complete effective domain, before browsing or pagination.
    pub pool: String,
    /// One checked source and its relevant inputs, shared in both directions.
    pub offer: String,
    pub provider: String,
    /// Independently assigned positions keep their own member occurrences.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub independent: bool,
    /// Shared destination name when an individual slot has its own title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub pool_title: Option<String>,
    /// An authored intermediate feature on a provider's outgoing choice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub via: Option<ProgressionRecordView>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionLinkView {
    /// The proposition, independently of the path supplying its proof.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub proposition: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub step: Option<Box<ProgressionStepView>>,
    /// Original feat limit on a pool offer, independent of browsing filters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub offer_maximum: Option<u8>,
    /// Stable evidence within a pair of directed endpoints. Shared by both directions.
    pub witness: String,
    pub role: ProgressionLinkRole,
    pub subject: ProgressionSubject,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub visit_scope: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub option_count: Option<usize>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub qualifications: Vec<String>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionChoiceSourceView {
    /// Answer selected on the intermediate choice, distinct from a traced feat.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub member: Option<String>,
    /// Named choice between the provider and this collection.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub through: Option<ProgressionLinkView>,
    pub provider: ProgressionSubjectView,
    pub choice: ProgressionLinkView,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub via: Option<ProgressionSubjectView>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressionChoiceSourcesView {
    pub entries: Vec<ProgressionChoiceSourceView>,
    pub next_offset: Option<usize>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ProgressionDecisionsView {
    /// Independent advancement occasions. They do not count as new grants.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub scheduled: std::collections::BTreeMap<String, Vec<ProgressionLinkView>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<ProgressionLinkView>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub facts: Vec<ProgressionLinkView>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub qualifications: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub direct_options: Option<ProgressionAccessPageView>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressionLinkRole {
    General,
    Broader,
    Continue,
    Comparison,
    Pool,
    Decision,
    Provider,
    Fact,
    Contribution,
    Reference,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressionInputOperation {
    Set,
    Add,
    Remove,
    Clear,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProgressionInputEdit {
    pub input: String,
    pub operation: ProgressionInputOperation,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub value: Option<String>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProgressionInputOptionView {
    pub key: String,
    pub title: String,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProgressionInputView {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub toggle: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub groups: bool,
    pub key: String,
    pub label: String,
    pub placeholder: String,
    pub total: usize,
    pub multiple: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub max_selections: Option<usize>,
    pub options: Vec<ProgressionInputOptionView>,
    pub selected: Vec<ProgressionInputOptionView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub origin: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub next_offset: Option<usize>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProgressionPathContextView {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub empty_reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub traced_member: Option<String>,
    pub target: ProgressionSubject,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub visit_scope: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub anchor: Option<ProgressionLinkView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub option_count: Option<usize>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub controls: Vec<ProgressionInputView>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub collection: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub levels: Vec<ProgressionInputOptionView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub level: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub offer_maximum: Option<u8>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exits: Vec<ProgressionLinkView>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cleared: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub recovery: Option<ProgressionLinkView>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpellDependentView {
    /// The plain casting condition shown separately from its co-requisites.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub casting_path: Option<String>,
    pub title: String,
    pub navigation: RecordNavigationView,
    pub requirements: Vec<ProgressionRequirementView>,
}

/// One conditional alternative in an otherwise open choice.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpellAlternativeView {
    pub record_key: atlas_domain::RecordKey,
    pub title: String,
    pub qualification: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn embedded_evidence_is_explicit_and_independent_of_paging_and_ancestry_navigation() {
        for (mut wire, offset) in [
            (json!({"kind":"overview", "include_first_pool":true}), 0),
            (
                json!({"kind":"available_through", "include_ancestry_evidence":true}),
                0,
            ),
            (json!({"kind":"access_providers", "offset":12}), 12),
            (json!({"kind":"ancestry_routes", "offset":12}), 12),
            (
                json!({"kind":"pool", "pool":{"kind":"ancestry","trait_key":"elf"}, "offset":12}),
                12,
            ),
        ] {
            let compact: ProgressionRead = serde_json::from_value(wire.clone()).unwrap();
            assert!(!compact.include_entry_requirements());
            assert_eq!(serde_json::to_value(&compact).unwrap(), wire);
            wire["include_entry_requirements"] = json!(true);
            let full: ProgressionRead = serde_json::from_value(wire.clone()).unwrap();
            assert!(full.include_entry_requirements());
            assert_eq!(serde_json::to_value(&full).unwrap(), wire);
            assert_eq!(compact.offset(), offset);
            assert_eq!(full.offset(), offset);
            wire["include_entry_requirements"] = json!(null);
            assert!(serde_json::from_value::<ProgressionRead>(wire).is_err());
        }
        for kind in ["prerequisites", "graph_root"] {
            assert!(
                serde_json::from_value::<ProgressionRead>(json!({
                    "kind":kind, "include_entry_requirements":true
                }))
                .is_err()
            );
        }
    }

    #[test]
    fn retired_progression_reads_are_rejected() {
        for wire in [
            json!({"kind":"family"}),
            json!({"kind":"feat_groups", "pool":{"kind":"class"}, "selection":{"kind":"any"}, "offset":72}),
        ] {
            assert!(serde_json::from_value::<ProgressionRead>(wire).is_err());
        }
    }
}
