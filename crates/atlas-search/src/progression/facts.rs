//! Generation-bound reads for choice facts.
use super::*;
use atlas_index::BuildCatalog;
use atlas_index::facts::{Contribution, Following, OperandFamily};

impl AtlasRetrievalService {
    pub fn verified_divine_font(&self, provider: &RecordKey) -> Result<bool, SearchError> {
        Ok(self.index.verified_divine_font(provider)?)
    }
    pub fn fact_operands(&self, family: OperandFamily) -> Result<Vec<String>, SearchError> {
        Ok(self.index.fact_operands(family)?)
    }

    pub fn following_dependents(
        &self,
        catalog: &BuildCatalog,
        key: &str,
        filter: Following,
        offset: usize,
        limit: usize,
    ) -> Result<ProgressionPage<PrerequisiteDependent>, SearchError> {
        Ok(self
            .index
            .following_dependents(catalog, key, filter, offset, limit)?)
    }

    pub fn fact_contributions(
        &self,
        catalog: &BuildCatalog,
        subject: &str,
    ) -> Result<Vec<Contribution>, SearchError> {
        Ok(self.index.fact_contributions(catalog, subject)?)
    }

    pub fn local_facts(
        &self,
        catalog: &BuildCatalog,
        owner: &RecordKey,
    ) -> Result<Vec<Contribution>, SearchError> {
        Ok(self.index.local_facts(catalog, owner)?)
    }
}
