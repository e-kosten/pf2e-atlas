#![deny(unsafe_code)]
mod bestiary_glossary;
mod configurable_similarity;
mod creature_catalog;
mod creature_link_catalog;
mod creature_source_links;
mod family_axes;
#[path = "family_axes/projection.rs"]
mod family_axis_projection;
#[cfg(test)]
#[path = "family_axes/validation.rs"]
mod family_axis_validation;
pub use family_axis_projection::FamilyGrouping;
mod creature_families;
mod discovery;
pub use creature_families::{
    CreatureAdjustment, CreatureDisplay, CreatureFamilyMember, CreatureFamilyRecord,
    CreatureFamilyRecords, CreatureScenarioUse, NamedCreatureLinks, creature_display,
    creature_displays, creature_token_name,
};
mod error;
mod graph;
mod neighbor_reuse;
mod page;
mod progression;
#[cfg(any(test, feature = "read-metrics"))]
mod read_metrics;
pub use atlas_index::{
    AncestryInnateSpells, BuildCatalog, BuildOptions, BuildRoute, ClassFeatSelection,
    CompanionAnchor, FeatLevelSelection, IndexedFeatAccess, NativeAncestryFeat, OutcomePath,
    PoolCatalog, PoolKey, PoolMembers, PoolOffer, PoolQuery, PoolSource, PoolSpell,
    PrerequisiteBranches, PrerequisiteDependent, ProgressionAccessKind, ProgressionAward,
    ProgressionPage, ProgressionPathNeighbor, ProgressionPathRoute, SelectionDomain, facts,
    validate_query,
};
mod records;
#[cfg(feature = "search-recovery")]
mod search_recovery;
#[cfg(feature = "search-recovery")]
pub use search_recovery::{SearchRecovery, SearchRecoveryRequest, SearchRecoveryVocabulary};
mod reference_resolution;
mod references;
pub use references::{
    OwnedAbilityTarget, ReferenceBacking, ReferenceCoverage, ReferenceEntry, ReferenceNotice,
    ReferenceSummary, ReferenceSummaryBacking,
};
mod service;
pub use neighbor_reuse::{NativeNeighborReuse, NativeNeighborReuseStats};
mod similarity_evaluation;
mod similarity_scoring;
mod similarity_source;
pub use configurable_similarity::{
    ConfigurableSimilarRequest, ConfigurableSimilarResult, SimilarityDiagnostics,
    SimilarityEvidence, SimilarityPair, SimilarityPartScore, SimilarityRoleScore,
    SimilarityTimings,
};
pub use similarity_evaluation::{
    SimilarityEvaluationEvidence, SimilarityEvaluationRequest, SimilarityEvaluationResult,
    SimilarityEvaluationRow, SimilarityEvaluationRun, SimilarityEvaluationVariant,
};
pub use similarity_source::CheckedSimilaritySource;
mod journal_page_catalog;
mod journal_pages;
#[cfg(any(test, feature = "test-support"))]
pub mod test_support;
#[cfg(test)]
mod tests;
pub use journal_pages::{JournalPageSearch, JournalSearchHit};
mod text;
mod variants;
#[cfg(any(test, feature = "read-metrics"))]
pub use atlas_index::SourceReadMetrics;
pub use atlas_index::{
    ArtifactInstance, SourcePreparedContent, SourceStoredRelationship, SourceUnitLocation,
};
pub use atlas_index::{
    SourceRelationshipBundle, SourceRelationshipDirection, SourceRelationshipRequest,
};
pub use discovery::{
    DiscoverFilterCountsRequest, DiscoverFilterValueCountsRequest, DiscoverFilterValuesRequest,
    DiscoverFilterVocabularyRequest, FilterDiscoveryContext, discover_filter_fields,
    filter_field_definition,
};
pub use error::{SearchError, SearchErrorKind};
pub use graph::{GraphContextRequest, GraphContextResult, GraphContextSection};
pub use page::{DEFAULT_SEARCH_PAGE_SIZE, MAX_SEARCH_PAGE_SIZE, SearchPage, SearchPageInfo};
pub use records::{
    GetRecordRequest, GetRecordsRequest, ListRecordsRequest, ListRecordsResult,
    RecordRefResolutionResult, RecordResolutionMatchKind, RecordResolutionResult, RecordScope,
    ResolveRecordRefRequest, ResolveRecordRequest, SourceRecordDetail,
};
pub use service::{AtlasRetrievalService, PreparedQueryEmbedding};
pub use text::{
    RetrievalMode, SearchCoverage, SearchLane, SearchWitness, TextSearchRecord, TextSearchRequest,
    TextSearchResult,
};
pub use variants::{
    EquipmentFamily, EquipmentFamilyOutcome, EquipmentFamilyReference, VariantAxisSlice,
    VariantExploration, VariantFamilyChoice, VariantFamilyContext, VariantGroupOutcome,
    VariantGroupRequest, VariantGroupResult, VariantSuggestionEvidence,
};

mod fusion;

mod traits;
pub use traits::{
    ReferenceSourceLocation, TraitAssociationRequest, TraitDefinition, TraitMembership,
    TraitMembershipResult,
};

pub use atlas_index::query::{
    ActorFilterMetric, actor_filter_metrics, field_definitions, has_award_filter,
};
pub use atlas_index::{RelationshipOccurrencePage, RelationshipOccurrencePageRequest};

#[cfg(test)]
mod relationship_tests;

mod result_order;
pub use atlas_index::SourceUnitPrice;

#[cfg(test)]
mod result_order_tests;

mod relationship_selection;
pub use relationship_selection::{AwardProofPage, CheckedRelationshipSelection};

#[cfg(test)]
mod core_search_tests;
#[cfg(test)]
mod neighbor_reuse_tests;

mod remaster;
