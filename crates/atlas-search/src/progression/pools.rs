//! Collection reads share the caller's admitted snapshot.
use super::*;
use atlas_index::{BuildCatalog, PoolCatalog, PoolKey, PoolOffer, PoolQuery, SelectionDomain};

impl AtlasRetrievalService {
    pub fn multiclass_classes(
        &self,
        catalog: &BuildCatalog,
        dedications: &BTreeSet<RecordKey>,
    ) -> Result<BTreeMap<RecordKey, RecordKey>, SearchError> {
        Ok(self.index.multiclass_classes(catalog, dedications)?)
    }

    pub fn selection_receipts(
        &self,
        owner: &RecordKey,
    ) -> Result<
        Vec<(
            atlas_domain::Receipt,
            Option<atlas_domain::ActivationCondition>,
        )>,
        SearchError,
    > {
        Ok(self.index.selection_receipts(owner)?)
    }

    pub fn contributed_paths(
        &self,
        producer: &RecordKey,
    ) -> Result<Vec<atlas_index::OutcomePath>, SearchError> {
        Ok(self.index.contributed_paths(producer)?)
    }
    pub fn contributed_receipts(
        &self,
        producer: &RecordKey,
    ) -> Result<
        Vec<(
            atlas_domain::Receipt,
            Option<atlas_domain::ActivationCondition>,
        )>,
        SearchError,
    > {
        Ok(self.index.contributed_receipts(producer)?)
    }

    pub fn scoped_selection_pool_page(
        &self,
        key: &RecordKey,
        offset: usize,
        limit: usize,
        browse_selections: bool,
        allowed: &BTreeSet<RecordKey>,
    ) -> Result<ProgressionPage<Vec<atlas_index::IndexedFeatAccess>>, SearchError> {
        Ok(self.index.scoped_selection_pool_page(
            key,
            offset,
            limit,
            browse_selections,
            Some(allowed),
        )?)
    }
    #[allow(clippy::too_many_arguments)]
    pub fn scoped_progression_paths(
        &self,
        key: &RecordKey,
        direction: atlas_index::SourceRelationshipDirection,
        offset: usize,
        limit: usize,
        browse_selections: bool,
        choices: Option<&BuildCatalog>,
        allowed: &BTreeSet<RecordKey>,
    ) -> Result<ProgressionPage<atlas_index::ProgressionPathNeighbor>, SearchError> {
        Ok(self.index.scoped_progression_paths(
            key,
            direction,
            (offset, limit),
            browse_selections,
            choices,
            Some(allowed),
        )?)
    }
    pub fn progression_pools(
        &self,
        catalog: &BuildCatalog,
        query: PoolQuery<'_>,
    ) -> Result<PoolCatalog, SearchError> {
        Ok(self.index.progression_pools(catalog, query)?)
    }
    pub fn progression_pool_memberships(
        &self,
        catalog: &BuildCatalog,
        keys: &BTreeSet<RecordKey>,
    ) -> Result<BTreeMap<RecordKey, BTreeSet<PoolKey>>, SearchError> {
        Ok(self.index.progression_pool_memberships(catalog, keys)?)
    }
    pub fn selection_domains(
        &self,
        provider: &RecordKey,
    ) -> Result<Vec<SelectionDomain>, SearchError> {
        Ok(self.index.selection_domains(provider)?)
    }
    pub fn immediate_spell_offers(
        &self,
        providers: &BTreeSet<RecordKey>,
    ) -> Result<Vec<PoolOffer>, SearchError> {
        Ok(self.index.immediate_spell_offers(providers)?)
    }
    pub fn immediate_spell_providers(
        &self,
        member: &RecordKey,
    ) -> Result<Vec<PoolOffer>, SearchError> {
        Ok(self.index.immediate_spell_providers(member)?)
    }
}
