use crate::SearchError;
use atlas_domain::SearchProfileId;
use atlas_embedding_contract::QueryInference;
use atlas_index::SqliteIndexReader;

pub struct AtlasRetrievalService {
    pub(crate) index: SqliteIndexReader,
    pub(crate) bestiary_glossary: std::cell::OnceCell<crate::bestiary_glossary::BestiaryGlossary>,
    pub(crate) prepared_filter: Option<crate::relationship_selection::PreparedFilter>,
    query_embedding: Option<PreparedQueryEmbedding>,
    default_profile: SearchProfileId,
    pub(crate) neighbor_reuse: Option<(
        std::sync::Arc<crate::NativeNeighborReuse>,
        crate::neighbor_reuse::Epoch,
    )>,
}
impl AtlasRetrievalService {
    pub fn has_recognized_search_profiles(&self) -> bool {
        self.artifact_context()
            .search_profiles
            .iter()
            .any(|stored| atlas_embedding_contract::search_profile(&stored.profile_id).is_ok())
    }

    /// Whether the admitted reference corpus declares this record's pack as PF2e.
    pub fn is_pf2e_record(&self, key: &atlas_domain::RecordKey) -> bool {
        self.is_pf2e_pack(key.pack().as_str())
    }

    pub fn is_pf2e_pack(&self, pack: &str) -> bool {
        atlas_index::reference_pack_applies(
            self.index.context().reference_preparation.as_ref(),
            "pf2e",
            pack,
        )
    }

    pub fn source_fingerprint(&self) -> &str {
        &self.index.context().source_fingerprint
    }
    pub fn trait_label(&self, identifier: &str) -> Option<&str> {
        self.index
            .context()
            .used_trait_labels
            .get(identifier)
            .map(String::as_str)
    }
    pub fn from_index(index: SqliteIndexReader, default_profile: SearchProfileId) -> Self {
        Self {
            index,
            bestiary_glossary: std::cell::OnceCell::new(),
            default_profile,
            prepared_filter: None,
            query_embedding: None,
            neighbor_reuse: None,
        }
    }

    /// Return only owned model metadata so inference holds no read session.
    pub fn query_profile(
        &self,
        requested: Option<&SearchProfileId>,
    ) -> Result<atlas_index::SourceSearchProfileIdentity, SearchError> {
        self.index
            .require_vectors()
            .map_err(|e| SearchError::vector_readiness_required(e.to_string()))?;
        self.index
            .context()
            .search_profile(requested.unwrap_or(&self.default_profile))
            .cloned()
            .map_err(|e| SearchError::vector_readiness_required(e.to_string()))
    }

    /// Call only after the consuming snapshot's generation has been admitted.
    pub fn bind_query(&mut self, query: PreparedQueryEmbedding) -> Result<(), SearchError> {
        if !self
            .index
            .context()
            .search_profile(query.profile_id())
            .is_ok_and(|profile| profile == &query.profile)
        {
            return Err(SearchError::vector_readiness_required(
                "query model changed during preparation; retry",
            ));
        }
        self.default_profile = query.profile_id().clone();
        self.query_embedding = Some(query);
        Ok(())
    }
    /// Attach runtime-owned retention without retaining this admitted reader.
    pub fn with_native_neighbor_reuse(
        mut self,
        reuse: std::sync::Arc<crate::NativeNeighborReuse>,
    ) -> Self {
        let epoch = crate::neighbor_reuse::Epoch::admitted(&self.index);
        reuse.observe(epoch);
        self.neighbor_reuse = Some((reuse, epoch));
        self
    }
    /// Connection plumbing for the runtime composition owner. Product consumers
    /// use runtime's typed local-state capability instead of this session.
    #[doc(hidden)]
    pub fn workspace_session(&self) -> &atlas_storage::ReadSession {
        self.index.workspace_session()
    }
    pub fn default_search_profile(&self) -> &SearchProfileId {
        &self.default_profile
    }
    pub fn resolve_search_profile(
        &self,
        requested: Option<&SearchProfileId>,
        required: bool,
    ) -> Result<SearchProfileId, SearchError> {
        let id = requested.unwrap_or(&self.default_profile);
        if requested.is_some() || required {
            self.index
                .context()
                .search_profile(id)
                .map_err(|error| SearchError::vector_readiness_required(error.to_string()))?;
        }
        Ok(id.clone())
    }
    pub(crate) fn embed_query(
        &self,
        id: &SearchProfileId,
        text: &str,
    ) -> Result<Vec<f32>, SearchError> {
        let prepared = self.query_embedding.as_ref().ok_or_else(|| {
            SearchError::vector_readiness_required(
                "semantic query must be prepared before opening the read operation",
            )
        })?;
        if &prepared.profile.profile_id != id || prepared.text != text {
            return Err(SearchError::invalid_search_options(
                "prepared query does not match requested text/profile",
            ));
        }
        Ok(prepared.vector.clone())
    }
    /// Durable workspace identity and the revision of this admitted snapshot.
    pub fn artifact_generation(&self) -> Result<String, crate::SearchError> {
        Ok(self.index.artifact_instance().generation())
    }

    /// Durable identity of the admitted workspace reference revision.
    pub fn artifact_instance(&self) -> &crate::ArtifactInstance {
        self.index.artifact_instance()
    }

    pub fn artifact_context(&self) -> &atlas_index::SourceArtifactBuildContext {
        self.index.context()
    }
    pub(crate) fn predicate(
        &self,
        predicate: Option<&atlas_domain::QueryPredicate>,
    ) -> Result<atlas_index::ValidatedQuery, SearchError> {
        self.validate_filter(predicate.unwrap_or(&atlas_domain::QueryPredicate::boolean(true)))
    }
}

/// Exact query/model binding prepared without an admitted database session.
pub struct PreparedQueryEmbedding {
    profile: atlas_index::SourceSearchProfileIdentity,
    text: String,
    vector: Vec<f32>,
}
impl PreparedQueryEmbedding {
    pub fn profile_id(&self) -> &SearchProfileId {
        &self.profile.profile_id
    }

    #[cfg(test)]
    pub(crate) fn for_fixture(
        profile: atlas_index::SourceSearchProfileIdentity,
        text: &str,
        vector: Vec<f32>,
    ) -> Self {
        Self {
            profile,
            text: text.into(),
            vector,
        }
    }

    pub fn prepare(
        inference: &dyn QueryInference,
        profile: atlas_index::SourceSearchProfileIdentity,
        text: &str,
    ) -> Result<Self, SearchError> {
        if text.trim().is_empty() {
            return Err(SearchError::invalid_search_options(
                "query must not be empty",
            ));
        }
        let id = &profile.profile_id;
        let spec =
            atlas_embedding_contract::search_profile(id).map_err(SearchError::query_embedding)?;
        if !profile
            .vector_compatible_with(&atlas_index::SourceSearchProfileIdentity::from_spec(spec))
        {
            return Err(SearchError::vector_readiness_required(
                "stored query model differs from the executable contract",
            ));
        }
        let vector = inference
            .embed_query(id, text)
            .map_err(SearchError::query_embedding)?;
        atlas_embedding_contract::validate_embedding_vector(&vector, profile.dimensions)
            .map_err(SearchError::query_embedding)?;
        Ok(Self {
            profile,
            text: text.into(),
            vector,
        })
    }
}

#[cfg(test)]
#[path = "query_binding_tests.rs"]
mod query_binding_tests;
