//! Database-independent records backed by the complete admitted Foundry DTO.
//! Views borrow source fields; explicit operations produce interpreted output.
mod actor_presentation;
mod actor_query;
mod availability;
pub(crate) mod class_choices;
pub use class_choices::{
    alchemist_discovery_grant, class_firearms_and_crossbows, class_option_key_attributes,
    class_option_selector, class_option_tag, class_skill_choice, literal_feature_grants,
};
mod content;
mod core_sections;
#[cfg(test)]
mod core_sections_tests;
#[cfg(test)]
mod declared_grant_tests;
mod identity;
mod item_query;
mod kind_query;
mod model;
mod nodes;
mod query;
mod relationships;
mod resolver;
mod search_selection;
mod slug;
pub use slug::foundry_slug;
mod shield_content;
mod similarity;
#[cfg(test)]
mod similarity_tests;
pub use similarity::similarity_content_role;
mod spellcasting;
#[cfg(test)]
mod tests;
mod text;
mod traversal;

pub use actor_presentation::SourceNpcAdjustment;
pub use actor_query::{
    ActorIwrEntries, ActorIwrEntry, ActorIwrKind, ActorIwrType, ActorQueryView, ActorSpeedEntry,
    ActorSpeeds,
};
pub use atlas_domain::{ActorSave, ClassProficiency};
pub use availability::{FieldAvailability, SourceFieldView};
pub use content::{
    RecordLocalizationOccurrence, SourceContentFormat, SourceContentOutcome, SourceContentRole,
    SourceContentSelection, SourceContentStatus, owned_action_localizations,
    prepare_record_content, root_description_localizations,
};
pub use core_sections::{CoreSearchSelection, core_search_selection};
pub use identity::{SourceIdentityError, source_record_key};
pub use item_query::{PhysicalBaseType, spell_casting_form};
pub use kind_query::{
    AttributeSlotFacts, BackgroundSkillChoice, PROFICIENCY_RANKS, SpellRange, hazard_disable_skills,
};
pub use model::{SourceBackedRecord, SourceRecordConstructionError, source_owned_document_count};
pub use nodes::{ItemSourceView, SourceNodeView};
pub use query::{SourceQueryView, source_family_record_kind};
pub use relationships::{
    SourceRelationshipKind, SourceRelationshipOccurrence, resolve_source_relationships,
};
pub(crate) use relationships::{collect_feature_grants, declares_feature_at};
pub use resolver::{SourceReferenceContribution, SourceReferenceIndex};
pub use search_selection::{
    ClassChapterAddresses, SOURCE_CONTENT_SELECTION_VERSION, SourceMatchEvidence,
    SourceMatchPreview, SourceSearchSelection, SourceSelectedField, SourceSelectedIdentity,
    SourceSelectedSection, SourceSelectedSectionKind, SourceSelectionError,
    class_chapter_addresses, mark_source_html_passage, recover_source_match_previews,
    recover_source_passage, reference_section_addresses, searchable_identity_traits,
    section_annotated_prepared_html, select_prepared_html_sections, select_record_search,
    single_section_annotated_prepared_html, without_standalone_reference,
};
pub use spellcasting::casting_slot_fields;
pub use text::{SourceTextKind, SourceTextSource};

mod trait_memberships;
pub use trait_memberships::{SourceTraitMembership, trait_record_memberships};

mod inline_embed;
pub use inline_embed::{InlineEmbedOptions, inline_embed_fields};

mod formula_context;
pub use formula_context::source_formula_labels;
