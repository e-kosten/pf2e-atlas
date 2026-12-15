use crate::{AtlasRetrievalService, SearchError};
use atlas_domain::RecordKey;
use atlas_index::{
    CheckedProgressionGrant, ClassFeatProviders, ClassFeatSelection, FeatLevelSelection,
    PrerequisiteDependent, ProgressionPage,
};
use atlas_record::progression::ProgressionRecord;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

impl AtlasRetrievalService {
    pub fn attribute_modifiers(
        &self,
        attribute: atlas_record::progression::Attribute,
    ) -> Result<BTreeMap<i8, String>, SearchError> {
        Ok(self.index.attribute_modifiers(attribute)?)
    }

    pub fn progression_record_keys(
        &self,
        keys: &[RecordKey],
    ) -> Result<BTreeSet<RecordKey>, SearchError> {
        Ok(self.index.progression_record_keys(keys)?)
    }

    pub fn progression_class_attributes(
        &self,
        keys: &[RecordKey],
    ) -> Result<BTreeMap<RecordKey, Vec<String>>, SearchError> {
        Ok(self.index.progression_class_attributes(keys)?)
    }

    pub fn progression_journal_links(
        &self,
        keys: &[RecordKey],
        journal: Option<&str>,
    ) -> Result<BTreeMap<RecordKey, atlas_index::ProgressionJournalLink>, SearchError> {
        Ok(self.index.progression_journal_links(keys, journal)?)
    }

    pub fn progression_heritages(
        &self,
    ) -> Result<Vec<atlas_index::ProgressionHeritage>, SearchError> {
        Ok(self.index.progression_heritages()?)
    }

    pub fn native_ancestry_connections(
        &self,
        key: &RecordKey,
        direction: atlas_index::SourceRelationshipDirection,
        offset: usize,
        limit: usize,
    ) -> Result<ProgressionPage<atlas_index::NativeAncestryConnection>, SearchError> {
        Ok(self
            .index
            .native_ancestry_connections(key, direction, offset, limit)?)
    }

    pub fn native_ancestry_feat_levels(
        &self,
        key: &RecordKey,
    ) -> Result<Vec<Option<u8>>, SearchError> {
        Ok(self.index.native_ancestry_feat_levels(key)?)
    }

    pub fn native_ancestry_feat_page(
        &self,
        key: &RecordKey,
        selection: FeatLevelSelection,
        offset: usize,
        limit: usize,
    ) -> Result<ProgressionPage<atlas_index::NativeAncestryConnection>, SearchError> {
        Ok(self
            .index
            .native_ancestry_feat_page(key, selection, offset, limit)?)
    }

    pub fn read_prerequisite_dependents_excluding(
        &self,
        key: &RecordKey,
        offset: usize,
        limit: usize,
        excluded: &[RecordKey],
    ) -> Result<ProgressionPage<PrerequisiteDependent>, SearchError> {
        Ok(self
            .index
            .read_prerequisite_dependents_excluding(key, offset, limit, excluded)?)
    }

    pub fn checked_progression_grants(
        &self,
        key: &RecordKey,
        direction: atlas_index::SourceRelationshipDirection,
    ) -> Result<Arc<[CheckedProgressionGrant]>, SearchError> {
        Ok(self.index.checked_progression_grants(key, direction)?)
    }

    pub fn checked_class_schedules(
        &self,
        keys: &[RecordKey],
    ) -> Result<Arc<[CheckedProgressionGrant]>, SearchError> {
        Ok(self.index.checked_class_schedules(keys)?)
    }

    pub fn class_feat_pool_levels(&self, key: &RecordKey) -> Result<Vec<Option<u8>>, SearchError> {
        Ok(self.index.class_feat_pool_levels(key)?)
    }

    pub fn class_feat_pool_page(
        &self,
        key: &RecordKey,
        selection: ClassFeatSelection<'_>,
        offset: usize,
        limit: usize,
    ) -> Result<ProgressionPage<RecordKey>, SearchError> {
        Ok(self
            .index
            .class_feat_pool_page(key, selection, offset, limit)?)
    }

    pub fn class_feat_providers(&self, key: &RecordKey) -> Result<ClassFeatProviders, SearchError> {
        Ok(self.index.class_feat_providers(key)?)
    }

    pub fn progression_grant_sources(
        &self,
        keys: &[RecordKey],
    ) -> Result<
        BTreeMap<RecordKey, Arc<atlas_record::source_record::SourceBackedRecord>>,
        SearchError,
    > {
        Ok(self.index.progression_grant_sources(keys)?)
    }

    pub fn progression_class_feat_levels(&self, key: &RecordKey) -> Result<Vec<u64>, SearchError> {
        Ok(self.index.progression_class_feat_levels(key)?)
    }

    pub fn read_progression_paths(
        &self,
        key: &RecordKey,
        direction: atlas_index::SourceRelationshipDirection,
        offset: usize,
        limit: usize,
    ) -> Result<ProgressionPage<atlas_index::ProgressionPathNeighbor>, SearchError> {
        Ok(self
            .index
            .read_progression_paths(key, direction, offset, limit)?)
    }

    pub fn progression_subject_evidence(
        &self,
        subject: Option<&str>,
    ) -> Result<atlas_index::ProgressionSubjectEvidence, SearchError> {
        Ok(self.index.progression_subject_evidence(subject)?)
    }

    pub fn lore_increases_restricted(&self, name: &str) -> Result<bool, SearchError> {
        Ok(self.index.lore_increases_restricted(name)?)
    }

    pub fn has_progression_subject(&self, subject: &str) -> Result<bool, SearchError> {
        Ok(self.index.has_progression_subject(subject)?)
    }

    pub fn read_subject_dependents(
        &self,
        subject: &str,
        offset: usize,
        limit: usize,
    ) -> Result<ProgressionPage<PrerequisiteDependent>, SearchError> {
        Ok(self.index.read_subject_dependents(subject, offset, limit)?)
    }

    pub fn read_subject_references(&self, subject: &str) -> Result<Vec<RecordKey>, SearchError> {
        Ok(self.index.read_subject_references(subject)?)
    }

    pub fn read_outcome_paths(
        &self,
        record: Option<&RecordKey>,
        subject: Option<&str>,
        offset: usize,
        limit: usize,
    ) -> Result<atlas_index::OutcomePage, SearchError> {
        Ok(self
            .index
            .read_outcome_paths(record, subject, offset, limit)?)
    }

    pub fn read_declared_grant_paths(
        &self,
        record: &RecordKey,
        direction: atlas_index::SourceRelationshipDirection,
        checked: &[CheckedProgressionGrant],
        offset: usize,
        limit: usize,
    ) -> Result<ProgressionPage<atlas_index::DeclaredGrantPath>, SearchError> {
        Ok(self
            .index
            .read_declared_grant_paths(record, direction, checked, offset, limit)?)
    }

    pub fn selection_pool_page(
        &self,
        key: &RecordKey,
        offset: usize,
        limit: usize,
    ) -> Result<ProgressionPage<Vec<atlas_index::IndexedFeatAccess>>, SearchError> {
        Ok(self.index.selection_pool_page(key, offset, limit)?)
    }

    pub fn feat_access_from(
        &self,
        key: &RecordKey,
    ) -> Result<Vec<atlas_index::IndexedFeatAccess>, SearchError> {
        Ok(self.index.feat_access_from(key)?)
    }

    pub fn feat_access_from_keys(
        &self,
        keys: &[RecordKey],
    ) -> Result<Vec<atlas_index::IndexedFeatAccess>, SearchError> {
        Ok(self.index.feat_access_from_keys(keys)?)
    }

    pub fn feat_access_to(
        &self,
        keys: &[RecordKey],
    ) -> Result<Vec<atlas_index::IndexedFeatAccess>, SearchError> {
        Ok(self.index.feat_access_to(keys)?)
    }

    pub fn progression_owner_records(
        &self,
    ) -> Result<Vec<atlas_domain::SourceRecordSummary>, SearchError> {
        let reference = self.artifact_context().reference_preparation.as_ref();
        let mut keys = Vec::new();
        for pack in ["ancestries", "classes"] {
            if atlas_index::reference_pack_applies(reference, "pf2e", pack)
                && let Some(records) = self.index.item_names_in_pack(pack, 256)?
            {
                keys.extend(records.into_iter().map(|(key, _)| key));
            }
        }
        self.summaries(&keys)
    }

    pub fn read_progression(
        &self,
        key: &RecordKey,
    ) -> Result<Option<ProgressionRecord>, SearchError> {
        Ok(self.index.read_progression(key)?)
    }

    pub fn read_progressions(
        &self,
        keys: &[RecordKey],
    ) -> Result<BTreeMap<RecordKey, ProgressionRecord>, SearchError> {
        Ok(self.index.read_progressions(keys)?)
    }

    pub fn record_has_progression(&self, key: &RecordKey) -> Result<bool, SearchError> {
        Ok(self.index.record_has_progression(key)?)
    }

    pub fn progression_prerequisite_dependents(
        &self,
        key: &RecordKey,
    ) -> Result<bool, SearchError> {
        Ok(self.index.progression_prerequisite_dependents(key)?)
    }

    pub fn prerequisite_branches(
        &self,
        keys: &[RecordKey],
    ) -> Result<BTreeMap<RecordKey, atlas_index::PrerequisiteBranches>, SearchError> {
        Ok(self.index.prerequisite_branches(keys)?)
    }

    pub fn read_prerequisite_dependents(
        &self,
        key: &RecordKey,
        offset: usize,
        limit: usize,
    ) -> Result<ProgressionPage<PrerequisiteDependent>, SearchError> {
        Ok(self
            .index
            .read_prerequisite_dependents(key, offset, limit)?)
    }

    pub fn read_ancestry_feat_pool(
        &self,
        trait_key: &str,
        offset: usize,
        limit: usize,
    ) -> Result<ProgressionPage<RecordKey>, SearchError> {
        Ok(self
            .index
            .read_ancestry_feat_pool(trait_key, offset, limit)?)
    }

    pub fn read_ancestry_feat_pool_level(
        &self,
        trait_key: &str,
        selection: FeatLevelSelection,
        offset: usize,
        limit: usize,
    ) -> Result<ProgressionPage<RecordKey>, SearchError> {
        Ok(self
            .index
            .read_ancestry_feat_pool_level(trait_key, selection, offset, limit)?)
    }

    pub fn ancestry_feat_pool_levels(
        &self,
        trait_key: &str,
    ) -> Result<Vec<Option<u8>>, SearchError> {
        Ok(self.index.ancestry_feat_pool_levels(trait_key)?)
    }

    pub fn read_ancestry_feat_access(
        &self,
        key: &RecordKey,
        offset: usize,
        limit: usize,
        include_evidence: bool,
    ) -> Result<
        ProgressionPage<(
            RecordKey,
            Vec<atlas_record::progression::AncestryFeatAccess>,
        )>,
        SearchError,
    > {
        Ok(self
            .index
            .read_ancestry_feat_access(key, offset, limit, include_evidence)?)
    }
}

impl AtlasRetrievalService {
    pub fn companion_providers(
        &self,
        capabilities: &std::collections::BTreeSet<atlas_domain::CompanionCapability>,
    ) -> Result<
        BTreeMap<
            atlas_domain::CompanionCapability,
            Vec<atlas_record::progression::companions::CompanionProvider>,
        >,
        SearchError,
    > {
        Ok(self.index.companion_providers(capabilities)?)
    }
}
