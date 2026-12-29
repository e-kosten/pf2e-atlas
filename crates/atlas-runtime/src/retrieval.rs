use crate::AtlasRuntime;
use atlas_search::SearchError;
pub struct SearchProfileReadiness {
    pub id: atlas_domain::SearchProfileId,
    pub label: &'static str,
    pub stored_vectors: bool,
    pub assets_ready: bool,
    pub usable: bool,
}
impl AtlasRuntime {
    pub(crate) fn resolve_default_search_profile(
        &self,
        index: &atlas_index::SqliteIndexReader,
    ) -> Result<atlas_domain::SearchProfileId, SearchError> {
        let preference =
            atlas_index::preferred_search_profile(index.workspace_session().connection())?;
        Ok(self
            .default_profile
            .clone()
            .or_else(|| preference.filter(|id| index.context().search_profile(id).is_ok()))
            .unwrap_or_else(|| automatic_search_profile(index.context())))
    }
    /// Check stored contracts and verified assets without constructing native sessions.
    pub fn search_profile_readiness(
        &self,
        stored: &[atlas_index::SourceSearchProfileIdentity],
    ) -> Vec<SearchProfileReadiness> {
        let loaded = self
            .inference
            .as_ref()
            .map(|owner| owner.loaded_profiles())
            .unwrap_or_default();
        stored
            .iter()
            .filter_map(|stored_profile| {
                let profile =
                    atlas_embedding_contract::search_profile(&stored_profile.profile_id).ok()?;
                let expected = atlas_index::SourceSearchProfileIdentity::from_spec(profile);
                let assets_ready = self.profile_assets.ready(
                    &atlas_embedding_contract::EmbeddingRuntimeConfig::new(
                        profile.model,
                        self.embedding_cache_root(),
                    ),
                );
                Some(SearchProfileReadiness {
                    id: profile.profile_id(),
                    label: profile.label,
                    stored_vectors: true,
                    assets_ready,
                    usable: (assets_ready || loaded.contains(&profile.profile_id()))
                        && stored_profile.vector_compatible_with(&expected),
                })
            })
            .collect()
    }
    fn query_inference(
        &self,
    ) -> Result<&dyn atlas_embedding_contract::QueryInference, SearchError> {
        self.inference.as_deref().ok_or_else(|| {
            SearchError::vector_readiness_required(
                "query embeddings are unavailable in this runtime mode",
            )
        })
    }

    /// Warm the active profile without retaining a database snapshot during model load.
    pub fn warm_default_search_profile(&self) -> Result<(), SearchError> {
        let inference = self.query_inference()?;
        let profile = self
            .read_workspace()
            .map_err(|e| SearchError::vector_readiness_required(e.to_string()))?
            .retrieval()
            .query_profile(None)?;
        inference
            .preload(&profile.profile_id)
            .map_err(SearchError::query_embedding)?;
        Ok(())
    }

    /// Model work uses only the identity captured by the caller's preflight.
    pub fn prepare_query(
        &self,
        profile: atlas_index::SourceSearchProfileIdentity,
        text: &str,
    ) -> Result<atlas_search::PreparedQueryEmbedding, SearchError> {
        atlas_search::PreparedQueryEmbedding::prepare(self.query_inference()?, profile, text)
    }
}

pub(crate) fn automatic_search_profile(
    context: &atlas_index::SourceArtifactBuildContext,
) -> atlas_domain::SearchProfileId {
    match context.search_profiles.as_slice() {
        [profile] => profile.profile_id.clone(),
        _ => atlas_domain::SearchProfileId::new(atlas_embedding_contract::DEFAULT_SEARCH_PROFILE),
    }
}
