#![deny(unsafe_code)]

mod access;
pub use access::{AccessSelection, PrerequisiteLevel};
mod advancement;
pub mod categories;
pub use advancement::{
    Advancement, Capability, CapabilityChange, CapabilityGuard, ChangeOperation,
    ClassTraditionSource, DarkvisionExclusion, Movement,
};
mod proficiency;
pub use proficiency::{
    Expiration, GrantLifetime, ProficiencyChange, ProficiencyState, ProhibitedUse,
    ScopedPermission, SelectionPool,
};
mod build_choice;
pub use build_choice::BuildChoice;
mod decision;
pub use decision::{
    BoundRank, Choice, ContributionGroup, Domain, Effect, EffectAddress, Grant, Literal,
    OptionTerms, Prompt, RankContext, RankRef, Slot, Step, Training,
};
mod outcomes;
pub use outcomes::{
    FeatSubstitution, OutcomeDuration, OutcomeSelection, OutcomeTiming, OutcomeTrigger,
    ProficiencyDecision, ProficiencyEquipment, ProficiencyGate, ProficiencyOutcome,
    ProficiencyReplacement, ProficiencyStage, ReplacementScope, SkillBinding, SkillPickRef,
};
mod prerequisites;
pub use prerequisites::{
    BuildCondition, BuildFact, CastingRequirement, CharacterRequirement, CompanionQualification,
    ConditionReference, CountRequirement, CountedBuildFacts, DivineRequirement, FeatCategory,
    QualifiedCompanionRequirement, QualifiedProficiencySubject, Sanctification,
    SelectionRequirement, Size,
};
mod progression;
pub use progression::{
    ActorSave, AttackScope, Attribute, ChampionReactionEffect, ClassProficiency,
    CompanionAttackName, CompanionKind, DistinctSkillSet, DivineFont, Element, ElementalPhilosophy,
    ItemChoiceRequirement, KitsuneForm, MagaambyanBranch, NecromancerSelector, ProficiencyRank,
    ProficiencySubject, ProgressionRoutePrerequisitePolicy, SelectedClassOption, SkillGroup,
    TraditionSelector, TraditionSkillSource, UnarmedAttack, Werecreature,
};
mod spell_rule;
pub use spell_rule::{
    AdaptedSpell, BookStudy, CapacityTerms, CastingTerms, FocusRefill, FocusSpell, HeightenTerms,
    LearnPermissionTerms, LearnedTerms, ListTerms, PointRecovery, PreparationTerms, PreparedSource,
    ProtectedSpellOrigin, RankStudy, RecallTerms, RepertoireStudy, RepertoireTerms,
    RestrictionTerms, SignatureTerms, SpellAdmission, SpellAmount, SpellChange, SpellContribution,
    SpellDomain, SpellDuration, SpellItemUse, SpellListFilter, SpellOccurrence, SpellOperation,
    SpellOrigin, SpellPick, SpellPool, SpellRank, SpellRecipient, SpellSelection, SpellTrigger,
    SpellUse, StudySource, SubstitutionTerms, SwapTerms, WithdrawalTerms,
};
mod spell_advancement;
pub use spell_advancement::{
    FontPermission, SpellAdvancement, SpellAdvancementEffect, SpellScheduleEvidence,
};
mod casting;
pub use casting::{
    CastingCriterion, CastingMode, InnateSpellOrigin, NamedSpellAccess, RankComparison, SpellGrant,
    SpellQualification, SpellTradition,
};
mod deferred;
pub use deferred::{ContributionMember, Contributor, DeferredGrantScope, PriorPrompt};
mod receipt;
pub use receipt::{
    AwardDeclaration, CastGrant, InnateUses, ListAccess, PreparationGrant, PsiCantripRole, Receipt,
    ReceiptLane, ReceiptRole, RepertoireGrant, Replacement, SpellBenefit, StudyGrant,
};
mod grant;
pub use grant::{
    ActivationCondition, Condition, GrantChoice, GrantComparison, GrantOption, GuardTest,
    ProgressionGrantTriggerTiming, UnsupportedGrantReason,
};

mod name_lookup;
pub mod root_kind;
mod search_profile;
pub use search_profile::SearchProfileId;
pub mod query;
pub mod query_discovery;
mod query_self_exclusion;
pub use query_self_exclusion::{
    QuerySelfExclusion, SelfExcludedQuery, addressed_query_clause, exclude_query_selection,
};
pub mod record_key;
pub use query_discovery::{
    FacetUnavailableReason, QueryFacetOutcome, QueryFieldCounts, QueryStateCount, QueryValueOption,
    QueryValueOptions, QueryVocabulary, QueryVocabularyBasis, QueryVocabularyOption,
};
pub mod source_address;
pub mod source_summary;

pub use source_summary::{SourceLevelBasis, SourceQueryFact, SourceRecordSummary};

pub use query::{
    ProgressionDepth, ProgressionLinkType, QueryCapability, QueryCompare, QueryError,
    QueryExpression, QueryFieldDefinition, QueryFieldState, QueryFieldType, QueryLimits,
    QueryLiteral, QueryPredicate, QuerySetMatch, QueryTruth, QueryValueDiscovery,
};
pub use source_address::{
    InvalidSourceByteRange, OwnedContentIdentity, OwnedContentLocator, SourceByteRange,
    SourcePassageAddress,
};
mod query_relationship;
pub use query_relationship::{
    QueryRecordSelection, QueryRelationship, QueryRelationshipDirection,
    assign_relationship_clause_ids, relationship_clauses, select_relationship_clause_id,
};

pub use categories::RecordKind;
pub use name_lookup::normalize_record_name;
pub use record_key::{PackName, RecordId, RecordKey, RecordKeyParseError};

mod lexical;
pub use lexical::{LexicalFields, LexicalMatch, LexicalOptions};

mod search_ranking;
pub use search_ranking::{SearchRanking, SearchResultDetail};

mod trait_key;
pub use trait_key::{TraitKey, TraitKeyParseError};
mod definition_key;
pub use definition_key::{DefinitionKey, DefinitionKeyParseError, DefinitionNamespace};

mod result_sort;
pub use result_sort::{ResultSort, SortDirection, SortField, SortRule};

mod similarity;
pub use similarity::{
    SIMILARITY_RECIPE, SIMILARITY_ROLE_RECIPE, SimilarityCandidateParts, SimilarityOptions,
    SimilarityPart, SimilarityPartSelector, SimilarityParts, SimilarityRole, SimilaritySeed,
    default_similarity_decay,
};

mod core_sections;
pub use core_sections::{
    CORE_SECTIONS_RECIPE, CoreFallbackReason, CoreSectionFamily, CoreSectionRepresentation,
    CoreSectionSelection, SearchContentScope, SimilaritySourceSections,
};

mod similarity_component;
pub use similarity_component::{
    SIMILARITY_COMPONENT_RECIPE, SimilarityComparisonKey, SimilarityComponent,
};

/// A companion capability referenced by a character option.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum CompanionCapability {
    Familiar,
    AnimalCompanion,
    ConstructCompanion,
}

/// Position relative to a target in an ordered collection.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReorderPlacement {
    Before,
    After,
}

mod encounter_adjustment;
pub use encounter_adjustment::{AdjustmentModifierType, AdjustmentTarget};
