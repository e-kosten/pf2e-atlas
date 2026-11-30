use crate::{
    AtlasRetrievalService, SearchError,
    creature_link_catalog::{CreatureAdaptation, CreatureCopyDeclaration, CreatureLinkRecord},
};
use atlas_domain::{RecordKey, RecordKind, SourceRecordSummary};
use std::{collections::BTreeMap, sync::OnceLock};

type AdaptationCatalog = BTreeMap<RecordKey, CreatureAdaptation>;

fn adaptations() -> Result<&'static AdaptationCatalog, SearchError> {
    static CATALOG: OnceLock<Result<AdaptationCatalog, serde_json::Error>> = OnceLock::new();
    CATALOG
        .get_or_init(|| {
            serde_json::from_str(include_str!(concat!(
                env!("OUT_DIR"),
                "/creature_adaptations.json"
            )))
        })
        .as_ref()
        .map_err(|error| {
            SearchError::artifact_contract_violation(format!(
                "invalid bundled creature adaptations: {error}"
            ))
        })
}

fn catalog() -> Result<&'static [CreatureCopyDeclaration], SearchError> {
    static CATALOG: OnceLock<Result<Vec<CreatureCopyDeclaration>, serde_json::Error>> =
        OnceLock::new();
    CATALOG
        .get_or_init(|| {
            serde_json::from_str(include_str!(concat!(
                env!("OUT_DIR"),
                "/creature_copy_links.json"
            )))
        })
        .as_deref()
        .map_err(|error| {
            SearchError::artifact_contract_violation(format!(
                "invalid bundled creature copy links: {error}"
            ))
        })
}

fn matches(expected: &CreatureLinkRecord, summary: &SourceRecordSummary) -> bool {
    summary.key == expected.key
        && summary.name.as_value() == Some(&expected.name)
        && summary.record_kind.as_value() == Some(&RecordKind::Creature)
        && summary
            .source_type
            .as_value()
            .is_some_and(|kind| kind == "npc")
}

impl AtlasRetrievalService {
    pub fn canonical_creature_copy(
        &self,
        summary: &SourceRecordSummary,
    ) -> Result<Option<SourceRecordSummary>, SearchError> {
        let declaration = catalog()?.iter().find(|declaration| {
            declaration.copies.iter().any(|copy| {
                matches(copy, summary)
                    && summary.publication_remaster.as_value() == Some(&declaration.remaster)
            })
        });
        let Some(declaration) = declaration else {
            return Ok(None);
        };
        Ok(self
            .index
            .read_summary(&declaration.canonical.key)?
            .filter(|canonical| {
                matches(&declaration.canonical, canonical)
                    && canonical.publication_remaster.as_value() == Some(&declaration.remaster)
            }))
    }

    pub fn creature_adapted_from(
        &self,
        summary: &SourceRecordSummary,
    ) -> Result<Option<SourceRecordSummary>, SearchError> {
        let Some(entry) = adaptations()?
            .get(&summary.key)
            .filter(|entry| matches(&entry.adapted, summary))
        else {
            return Ok(None);
        };
        Ok(self
            .index
            .read_summary(&entry.template.key)?
            .filter(|template| matches(&entry.template, template)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{open_source_fixture, record};
    use serde_json::json;

    #[test]
    fn adaptation_links_only_current_exact_npcs_in_the_declared_direction() {
        let key = RecordKey::parse("pfs-season-7-bestiary:Boi0rYXIXLQ2gee5").unwrap();
        let entry = &adaptations().unwrap()[&key];
        let fixture = |actor: &CreatureLinkRecord, name: &str, source_type: &str| {
            record(
                actor.key.pack().as_str(),
                "Actor",
                json!({
                    "_id": actor.key.id().as_str(),
                    "name": name,
                    "type": source_type,
                    "system": {"details": {"publicNotes": "<p>Fixture actor.</p>"}}
                }),
            )
        };
        for (adapted_name, template) in [
            (
                entry.adapted.name.as_str(),
                Some((entry.template.name.as_str(), "npc")),
            ),
            (entry.adapted.name.as_str(), None),
            (
                entry.adapted.name.as_str(),
                Some(("Renamed template", "npc")),
            ),
            (
                "Renamed adaptation",
                Some((entry.template.name.as_str(), "npc")),
            ),
            (
                entry.adapted.name.as_str(),
                Some((entry.template.name.as_str(), "hazard")),
            ),
        ] {
            let mut records = vec![fixture(&entry.adapted, adapted_name, "npc")];
            if let Some((name, source_type)) = template {
                records.push(fixture(&entry.template, name, source_type));
            }
            let (retrieval, _artifact) = open_source_fixture(records, false).unwrap();
            let summary = retrieval.index.read_summary(&key).unwrap().unwrap();
            let donor = retrieval.creature_adapted_from(&summary).unwrap();
            let expected = (adapted_name == entry.adapted.name
                && template == Some((entry.template.name.as_str(), "npc")))
            .then_some(&entry.template.key);
            assert_eq!(donor.as_ref().map(|summary| &summary.key), expected);
            if let Some(donor) = donor {
                assert!(retrieval.creature_adapted_from(&donor).unwrap().is_none());
            }
        }
    }

    #[test]
    fn copy_link_requires_both_exact_reviewed_record_names() {
        let declaration = &catalog().unwrap()[0];
        let copy = &declaration.copies[0];
        let canonical = &declaration.canonical;
        let fixture = |entry: &CreatureLinkRecord, renamed: bool| {
            let name = if renamed {
                "Renamed actor"
            } else {
                &entry.name
            };
            record(
                entry.key.pack().as_str(),
                "Actor",
                json!({
                    "_id": entry.key.id().as_str(),
                    "name": name,
                    "type": "npc",
                    "system": {"details": {"publicNotes": "<p>Updated source text.</p>", "publication": {
                        "title": "Fixture", "remaster": declaration.remaster, "license": "OGL"
                    }}}
                }),
            )
        };
        for (missing_canonical, changed_copy, changed_canonical) in [
            (false, false, false),
            (true, false, false),
            (false, true, false),
            (false, false, true),
        ] {
            let mut records = vec![fixture(copy, changed_copy)];
            if !missing_canonical {
                records.push(fixture(canonical, changed_canonical));
            }
            let (retrieval, _artifact) = open_source_fixture(records, false).unwrap();
            let summary = retrieval.index.read_summary(&copy.key).unwrap().unwrap();
            let link = retrieval.canonical_creature_copy(&summary).unwrap();
            let expected = (!missing_canonical && !changed_copy && !changed_canonical)
                .then_some(&canonical.key);
            assert_eq!(link.as_ref().map(|summary| &summary.key), expected);
            if let Some(target) = link {
                assert!(
                    retrieval
                        .canonical_creature_copy(&target)
                        .unwrap()
                        .is_none()
                );
            }
        }
    }
}
