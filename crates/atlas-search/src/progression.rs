use crate::{AtlasRetrievalService, SearchError};
use atlas_domain::RecordKey;
use atlas_index::{CheckedProgressionGrant, PrerequisiteDependent, ProgressionPage};
use atlas_record::progression::ProgressionRecord;
use std::collections::BTreeMap;
use std::sync::Arc;

impl AtlasRetrievalService {
    pub fn checked_progression_grants(
        &self,
        key: &RecordKey,
        direction: atlas_index::SourceRelationshipDirection,
    ) -> Result<Arc<[CheckedProgressionGrant]>, SearchError> {
        Ok(self.index.checked_progression_grants(key, direction)?)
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

    pub fn read_skill_grant_paths(
        &self,
        record: Option<&RecordKey>,
        subject: Option<&str>,
        offset: usize,
        limit: usize,
    ) -> Result<ProgressionPage<atlas_index::SkillGrantPath>, SearchError> {
        Ok(self
            .index
            .read_skill_grant_paths(record, subject, offset, limit)?)
    }

    pub fn read_declared_grant_paths(
        &self,
        record: &RecordKey,
        direction: atlas_index::SourceRelationshipDirection,
        offset: usize,
        limit: usize,
    ) -> Result<ProgressionPage<atlas_index::DeclaredGrantPath>, SearchError> {
        Ok(self
            .index
            .read_declared_grant_paths(record, direction, offset, limit)?)
    }

    pub fn spell_access_exists(&self, key: &RecordKey) -> Result<bool, SearchError> {
        self.index.spell_access_exists(key).map_err(Into::into)
    }

    pub fn spell_access_from(
        &self,
        key: &RecordKey,
        subjects_only: bool,
        offset: usize,
        limit: usize,
    ) -> Result<ProgressionPage<atlas_record::progression::spell_access::SpellAccess>, SearchError>
    {
        self.index
            .spell_access_from(key, subjects_only, offset, limit)
            .map_err(Into::into)
    }

    pub fn spell_access_to(
        &self,
        key: &RecordKey,
    ) -> Result<Vec<atlas_record::progression::spell_access::SpellAccess>, SearchError> {
        self.index.spell_access_to(key).map_err(Into::into)
    }

    pub fn spell_access_subject(
        &self,
        subject: &str,
        outgoing: bool,
        offset: usize,
        limit: usize,
    ) -> Result<ProgressionPage<atlas_record::progression::spell_access::SpellAccess>, SearchError>
    {
        self.index
            .spell_access_subject(subject, outgoing, offset, limit)
            .map_err(Into::into)
    }

    pub fn feat_access_from(
        &self,
        key: &RecordKey,
    ) -> Result<Vec<atlas_record::progression::access::FeatAccess>, SearchError> {
        Ok(self.index.feat_access_from(key)?)
    }

    pub fn feat_access_to(
        &self,
        keys: &[RecordKey],
    ) -> Result<Vec<atlas_record::progression::access::FeatAccess>, SearchError> {
        Ok(self.index.feat_access_to(keys)?)
    }

    pub fn feat_access_exists(&self, key: &RecordKey) -> Result<bool, SearchError> {
        Ok(self.index.feat_access_exists(key)?)
    }

    /// Return the admitted roots that can be offered as class and ancestry context.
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

    pub fn progression_availability(&self, key: &RecordKey) -> Result<Option<bool>, SearchError> {
        Ok(self.index.progression_availability(key)?)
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

    pub fn read_ancestry_feat_access(
        &self,
        key: &RecordKey,
        offset: usize,
        limit: usize,
    ) -> Result<ProgressionPage<RecordKey>, SearchError> {
        Ok(self.index.read_ancestry_feat_access(key, offset, limit)?)
    }
}

impl AtlasRetrievalService {
    pub fn companion_evidence(
        &self,
        keys: &[RecordKey],
        declared_sources: &std::collections::BTreeSet<&RecordKey>,
    ) -> Result<
        std::collections::BTreeMap<
            RecordKey,
            atlas_record::progression::companions::CompanionEvidence,
        >,
        SearchError,
    > {
        use atlas_index::{SourceRelationshipDirection, SourceRelationshipRequest};
        use atlas_record::progression::companions::CompanionEvidence;
        let mut evidence = std::collections::BTreeMap::new();
        let reference = self.artifact_context().reference_preparation.as_ref();
        let keys = keys
            .iter()
            .filter(|key| {
                atlas_index::reference_pack_applies(reference, "pf2e", key.pack().as_str())
            })
            .cloned()
            .collect::<Vec<_>>();
        for record in self.index.read_source_records(&keys)? {
            let relationships = if declared_sources.contains(record.key()) {
                self.index
                    .read_non_content_relationships(&SourceRelationshipRequest {
                        record: record.key().clone(),
                        owners: Some(vec![]),
                        fields: vec![],
                        direction: SourceRelationshipDirection::Outgoing,
                        limit: 128,
                    })?
                    .occurrences
            } else {
                Vec::new()
            };
            if let Some(facts) = CompanionEvidence::from_record(
                &record,
                relationships
                    .iter()
                    .filter(|link| link.kind == "DeclaredGrant")
                    .map(|link| (link.locator.field.as_str(), &link.resolution)),
            ) {
                evidence.insert(record.key().clone(), facts);
            }
        }
        Ok(evidence)
    }
}
