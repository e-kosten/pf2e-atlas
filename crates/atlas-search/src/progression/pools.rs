//! Collection reads share the caller's admitted snapshot.
use super::*;
use atlas_index::{
    BuildCatalog, PoolCatalog, PoolKey, PoolOffer, PoolQuery, SelectionDomain, SpellFacets,
};

impl AtlasRetrievalService {
    pub fn spell_selector(
        &self,
        key: &RecordKey,
    ) -> Result<Option<&atlas_record::progression::SpellSelector>, SearchError> {
        Ok(self.index.spell_selector(key)?)
    }
    pub fn ancestry_innate_spells(
        &self,
    ) -> Result<BTreeMap<RecordKey, atlas_index::AncestryInnateSpells>, SearchError> {
        Ok(self.index.ancestry_innate_spells()?)
    }
    pub fn tradition_cantrips(
        &self,
        tradition: atlas_domain::SpellTradition,
    ) -> Result<BTreeSet<RecordKey>, SearchError> {
        Ok(self.index.tradition_cantrips(tradition)?)
    }
    pub fn spell_facets(
        &self,
        keys: &BTreeSet<RecordKey>,
    ) -> Result<BTreeMap<RecordKey, SpellFacets>, SearchError> {
        Ok(self.index.spell_facets(keys)?)
    }
    pub fn spell_list_choice(
        &self,
        owner: &RecordKey,
    ) -> Result<atlas_index::OutcomePath, SearchError> {
        Ok(self.index.spell_list_choice(owner)?)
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

    pub fn feat_slot_pools(
        &self,
        catalog: &BuildCatalog,
        base: &PoolKey,
    ) -> Result<PoolCatalog, SearchError> {
        Ok(self.index.feat_slot_pools(catalog, base)?)
    }
    pub fn feat_role_keys(
        &self,
        role: atlas_record::progression::feat_slots::Role,
    ) -> Result<BTreeSet<RecordKey>, SearchError> {
        Ok(self.index.feat_role_keys(role)?)
    }
    pub fn skill_associations(
        &self,
        keys: &BTreeSet<RecordKey>,
    ) -> Result<BTreeMap<RecordKey, BTreeSet<String>>, SearchError> {
        Ok(self.index.skill_associations(keys)?)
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
}
