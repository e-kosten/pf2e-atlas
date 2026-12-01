use crate::journal_page_catalog::{Catalog, Exposure, Role};
use crate::{AtlasRetrievalService, RecordScope, SearchError};
use atlas_domain::{OwnedContentIdentity, SearchContentScope};
use atlas_index::{JournalTitleMatch, ValidatedQuery};
use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum JournalPageSearch {
    Disabled,
    General,
    JournalOnly,
}

#[derive(Debug, Clone)]
pub struct JournalSearchHit {
    pub page: JournalTitleMatch,
    role: Role,
}

impl JournalSearchHit {
    pub fn label(&self) -> &'static str {
        match self.role {
            Role::Archetype => "Archetype",
            Role::Rules => "Rules page",
            Role::Class => "Class rules",
            Role::Ancestry => "Ancestry rules",
        }
    }
}

fn catalog() -> Result<&'static Catalog, SearchError> {
    static CATALOG: OnceLock<Result<Catalog, serde_json::Error>> = OnceLock::new();
    CATALOG
        .get_or_init(|| {
            serde_json::from_str(include_str!(concat!(
                env!("OUT_DIR"),
                "/journal_page_search.json"
            )))
        })
        .as_ref()
        .map_err(|error| {
            SearchError::artifact_contract_violation(format!(
                "invalid journal page search catalog: {error}"
            ))
        })
}

impl AtlasRetrievalService {
    pub(crate) fn journal_search_hits(
        &self,
        exposure: JournalPageSearch,
        text: &str,
        query: &ValidatedQuery,
        scope: RecordScope<'_>,
    ) -> Result<Vec<JournalSearchHit>, SearchError> {
        if exposure == JournalPageSearch::Disabled {
            return Ok(vec![]);
        }
        let groups: Vec<_> = catalog()?
            .groups
            .iter()
            .filter(|group| {
                (exposure == JournalPageSearch::JournalOnly
                    || matches!(group.exposure, Exposure::General))
                    && scope
                        .keys()
                        .is_none_or(|keys| keys.contains(&group.journal))
            })
            .collect();
        let journals: Vec<_> = groups
            .iter()
            .map(|group| &group.journal)
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
        let wanted: Vec<_> = groups
            .iter()
            .flat_map(|group| group.pages.iter().map(|id| (&group.journal, id.as_str())))
            .collect();
        let pages = self.index.journal_title_matches(
            &journals,
            Some(&wanted),
            text,
            SearchContentScope::All,
        )?;
        if pages.is_empty() {
            return Ok(vec![]);
        }
        // Most queries have no page title match. Apply the complete checked
        // parent predicate only to journals with an admitted title candidate.
        let keys: Vec<_> = pages
            .iter()
            .map(|page| page.journal.clone())
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
        let eligible = self.index.eligible_keys(
            query,
            Some(&keys),
            atlas_domain::ResultSort::attribute(
                atlas_domain::SortField::Name,
                atlas_domain::SortDirection::Asc,
            ),
            0,
            keys.len(),
        )?;
        Ok(pages
            .into_iter()
            .filter(|page| eligible.keys.contains(&page.journal))
            .filter_map(|page| {
                let OwnedContentIdentity::Stable(id) = &page.locator.identity else {
                    return None;
                };
                let role = groups
                    .iter()
                    .find(|group| group.journal == page.journal && group.pages.contains(id))?
                    .role;
                Some(JournalSearchHit { page, role })
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires the pinned ATLAS_PF2E_SOURCE corpus"]
    fn journal_page_search_catalog_resolves_to_pinned_text_pages() {
        let root = std::path::PathBuf::from(std::env::var_os("ATLAS_PF2E_SOURCE").unwrap())
            .join("packs/pf2e/journals");
        let files = [
            "archetypes.json",
            "classes.json",
            "ancestries.json",
            "gm-screen.json",
        ];
        let source: std::collections::BTreeMap<_, serde_json::Value> = files
            .into_iter()
            .map(|file| {
                let journal: serde_json::Value =
                    serde_json::from_slice(&std::fs::read(root.join(file)).unwrap()).unwrap();
                let id = format!("journals:{}", journal["_id"].as_str().unwrap());
                (id, journal)
            })
            .collect();
        for group in &catalog().unwrap().groups {
            let pages = source[&group.journal.to_string()]["pages"]
                .as_array()
                .unwrap();
            for id in &group.pages {
                let mut matches = pages.iter().filter(|page| page["_id"] == *id);
                let page = matches
                    .next()
                    .unwrap_or_else(|| panic!("missing {} / {id}", group.journal));
                assert!(
                    matches.next().is_none(),
                    "duplicate {} / {id}",
                    group.journal
                );
                assert_eq!(page["type"], "text");
                assert!(
                    page["name"]
                        .as_str()
                        .is_some_and(|title| !title.trim().is_empty())
                );
                assert!(
                    page["text"]["content"]
                        .as_str()
                        .is_some_and(|body| !body.trim().is_empty())
                );
            }
        }
    }
}
