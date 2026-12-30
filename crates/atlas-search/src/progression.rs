mod facts;
mod pools;
use crate::{AtlasRetrievalService, SearchError};
use atlas_domain::RecordKey;
use atlas_index::{
    ClassFeatProviders, ClassFeatSelection, FeatLevelSelection, PrerequisiteDependent,
    ProgressionAward, ProgressionPage,
};
use atlas_record::progression::ProgressionRecord;
use std::collections::{BTreeMap, BTreeSet};

impl AtlasRetrievalService {
    pub fn direction_catalogs(
        &self,
        keys: &[RecordKey],
        ancestry: bool,
    ) -> Result<BTreeMap<RecordKey, atlas_index::BuildCatalog>, SearchError> {
        Ok(self.index.direction_catalogs(keys, ancestry)?)
    }

    pub fn build_catalog(
        &self,
        providers: Option<&BTreeSet<RecordKey>>,
        reverse: Option<&RecordKey>,
        ancestry: bool,
    ) -> Result<atlas_index::BuildCatalog, SearchError> {
        Ok(self.index.build_catalog(providers, reverse, ancestry)?)
    }
    pub fn build_options(
        &self,
        keys: &BTreeSet<RecordKey>,
    ) -> Result<BTreeMap<RecordKey, atlas_index::BuildOptions>, SearchError> {
        Ok(self.index.build_options(keys)?)
    }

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

    pub fn ancestry_feat_memberships(
        &self,
        targets: &[&RecordKey],
    ) -> Result<BTreeMap<RecordKey, Vec<String>>, SearchError> {
        Ok(self.index.ancestry_feat_memberships(targets)?)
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

    pub fn progression_grant_kinds(
        &self,
        key: &RecordKey,
    ) -> Result<Vec<atlas_index::ProgressionAccessKind>, SearchError> {
        Ok(self.index.progression_grant_kinds(key)?)
    }

    pub fn checked_progression_grants(
        &self,
        key: &RecordKey,
        direction: atlas_index::SourceRelationshipDirection,
    ) -> Result<Vec<ProgressionAward>, SearchError> {
        Ok(self.index.checked_progression_grants(key, direction)?)
    }

    pub fn normal_entry(
        &self,
        needs: &BTreeMap<RecordKey, atlas_record::progression::qualification::normal::Needs>,
    ) -> Result<
        BTreeMap<RecordKey, Vec<atlas_record::progression::qualification::normal::Support>>,
        SearchError,
    > {
        Ok(self.index.normal_entry(needs)?)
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

    pub fn progression_class_feat_levels(&self, key: &RecordKey) -> Result<Vec<u64>, SearchError> {
        Ok(self.index.progression_class_feat_levels(key)?)
    }

    pub fn read_progression_paths(
        &self,
        key: &RecordKey,
        direction: atlas_index::SourceRelationshipDirection,
        window: (usize, usize),
        browse_selections: bool,
        choices: Option<&atlas_index::BuildCatalog>,
    ) -> Result<ProgressionPage<atlas_index::ProgressionPathNeighbor>, SearchError> {
        Ok(self
            .index
            .read_progression_paths(key, direction, window, browse_selections, choices)?)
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

    pub fn focused_contribution(
        &self,
        provider: &RecordKey,
        input: &RecordKey,
        decision: &str,
        role: atlas_domain::query::ContributionRole,
        target: &RecordKey,
    ) -> Result<Vec<atlas_index::OutcomePath>, SearchError> {
        let (rows, more) = self.index.contributed_outcomes(
            input,
            Some((provider, decision, role, target)),
            0,
            1,
        )?;
        if rows.is_empty() {
            return Err(SearchError::invalid_search_options(
                "This progression path is no longer available.",
            ));
        }
        if more {
            return Err(atlas_index::IndexError::Invalid(
                "ambiguous progression contribution".into(),
            )
            .into());
        }
        Ok(rows)
    }

    pub fn read_declared_grant_paths(
        &self,
        record: &RecordKey,
        direction: atlas_index::SourceRelationshipDirection,
        offset: usize,
        limit: usize,
    ) -> Result<ProgressionPage<ProgressionAward>, SearchError> {
        Ok(self
            .index
            .read_declared_grant_paths(record, direction, offset, limit)?)
    }

    pub fn selection_pool_page(
        &self,
        key: &RecordKey,
        offset: usize,
        limit: usize,
        browse_selections: bool,
        allowed: Option<&BTreeSet<RecordKey>>,
    ) -> Result<ProgressionPage<Vec<atlas_index::IndexedFeatAccess>>, SearchError> {
        Ok(self
            .index
            .selection_pool_page(key, offset, limit, browse_selections, allowed)?)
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

    pub fn has_spell_advancement(&self, key: &RecordKey) -> Result<bool, SearchError> {
        Ok(self.index.has_spell_advancement(key)?)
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

    pub fn first_prerequisite_pages(
        &self,
        keys: &[RecordKey],
        limit: usize,
    ) -> Result<BTreeMap<RecordKey, ProgressionPage<PrerequisiteDependent>>, SearchError> {
        Ok(self.index.prerequisite_pages(keys, 0, limit)?)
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
    pub fn progression_creation(
        &self,
        keys: &[RecordKey],
    ) -> Result<BTreeMap<RecordKey, atlas_index::ProgressionCreation>, SearchError> {
        Ok(self.index.progression_creation(keys)?)
    }
    pub fn companion_grant_notes(
        &self,
        targets: &BTreeSet<&RecordKey>,
    ) -> Result<BTreeMap<(RecordKey, RecordKey), String>, SearchError> {
        Ok(self.index.companion_grant_notes(targets)?)
    }
    pub fn companion_choices(
        &self,
        key: &RecordKey,
        direction: atlas_index::SourceRelationshipDirection,
        offset: usize,
        limit: usize,
        catalog: Option<&atlas_index::BuildCatalog>,
    ) -> Result<ProgressionPage<atlas_index::CompanionChoice>, SearchError> {
        Ok(self
            .index
            .companion_choices(key, direction, offset, limit, catalog)?)
    }
    pub fn companion_page(
        &self,
        anchor: atlas_index::CompanionAnchor<'_>,
        offset: usize,
        limit: usize,
    ) -> Result<
        ProgressionPage<(
            atlas_domain::CompanionCapability,
            atlas_record::progression::companions::CompanionProvider,
        )>,
        SearchError,
    > {
        Ok(self.index.companion_page(anchor, offset, limit)?)
    }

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
