//! Source-backed fixtures for retrieval and runtime contract tests.
use atlas_domain::{SourceByteRange, SourcePassageAddress};
use atlas_foundry_model::{
    SNAPSHOT_VERSION, SOURCE_CONTRACT_ID, SourceContext, admit_document_source,
};
pub use atlas_index::test_support::publish_input;
use atlas_index::*;
pub use atlas_index::{
    ReferenceAvailability, ReferenceGrantScope, ReferenceGrantUse, ReferencePermission,
    ReferencePermissionDisposition, ReferencePreparation, ReferenceProvenance,
    ReferenceRecordMapping, reference_inventory_identity,
};
pub use atlas_index::{SourceArtifactRecordInput, TraitDefinition};
use atlas_record::{
    source_content::{CONTENT_INTERPRETATION_VERSION, ContentAudience, ContentVisibilityRule},
    source_record::{
        SOURCE_CONTENT_SELECTION_VERSION, SourceBackedRecord, prepare_record_content,
        select_record_search,
    },
};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

#[cfg(test)]
pub(crate) fn baseline_similarity_request(
    seed: &atlas_domain::SimilaritySeed,
) -> crate::ConfigurableSimilarRequest<'_> {
    crate::ConfigurableSimilarRequest {
        seed,
        options: &atlas_domain::SimilarityOptions::Baseline {},
        source_sections: None,
        content_scope: atlas_domain::SearchContentScope::All,
        search_profile: None,
        filter: None,
        scope: crate::RecordScope::All,
        page: crate::SearchPage::default(),
        sort: atlas_domain::ResultSort::Relevance {},
        result_detail: atlas_domain::SearchResultDetail::Evidence,
        cancelled: None,
    }
}

/// Deliberately break only reference readiness to exercise saved-state recovery.
pub fn invalidate_reference(
    path: impl AsRef<std::path::Path>,
    workspace_schema: u32,
) -> Result<(), crate::SearchError> {
    let workspace = atlas_storage::Workspace::at(path)
        .map_err(|e| crate::SearchError::query_failed(e.to_string()))?;
    let owner = workspace
        .update_owner()
        .map_err(|e| crate::SearchError::query_failed(e.to_string()))?;
    let maintenance = owner
        .maintenance(workspace_schema, "invalid reference test fixture")
        .map_err(|e| crate::SearchError::query_failed(e.to_string()))?;
    maintenance.publish(|c| {
        c.execute("DELETE FROM artifact_context", [])?;
        Ok::<_, atlas_index::IndexError>(())
    })?;
    Ok(())
}
/// Owns the source artifact for the lifetime of a fixture service.
pub struct FixtureArtifact {
    directory: tempfile::TempDir,
}
impl FixtureArtifact {
    pub fn path(&self) -> std::path::PathBuf {
        self.directory.path().join("artifact.sqlite")
    }
}
pub fn open_source_fixture(
    records: Vec<SourceArtifactRecordInput>,
    semantic: bool,
) -> Result<(crate::AtlasRetrievalService, FixtureArtifact), crate::SearchError> {
    open_input_fixture(input(records, semantic))
}
/// Allows tests to supply verified alias/pair evidence and selected unit vectors.
pub fn open_input_fixture(
    input: IndexBuildInput,
) -> Result<(crate::AtlasRetrievalService, FixtureArtifact), crate::SearchError> {
    let (reader, artifact) = checked_fixture(input, &[], &[])?;
    Ok((
        crate::AtlasRetrievalService::from_index(
            reader,
            atlas_domain::SearchProfileId::new("bge-base"),
            None,
        )?,
        artifact,
    ))
}

/// Retain only the checked artifact when a runtime owns subsequent reads.
pub fn prepare_source_fixture(
    records: Vec<SourceArtifactRecordInput>,
    semantic: bool,
) -> Result<FixtureArtifact, crate::SearchError> {
    prepare_input_fixture(input(records, semantic))
}

pub fn prepare_input_fixture(
    input: IndexBuildInput,
) -> Result<FixtureArtifact, crate::SearchError> {
    prepare_input_fixture_with_references(input, &[], &[])
}

pub fn prepare_input_fixture_with_references(
    input: IndexBuildInput,
    entries: &[ReferenceEntry],
    notices: &[ReferenceNotice],
) -> Result<FixtureArtifact, crate::SearchError> {
    checked_fixture(input, entries, notices).map(|(_, artifact)| artifact)
}

fn checked_fixture(
    input: IndexBuildInput,
    entries: &[ReferenceEntry],
    notices: &[ReferenceNotice],
) -> Result<(SqliteIndexReader, FixtureArtifact), crate::SearchError> {
    let artifact = FixtureArtifact {
        directory: tempfile::tempdir()
            .map_err(|e| crate::SearchError::query_failed(e.to_string()))?,
    };
    atlas_index::test_support::publish_input_with_references(
        artifact.path(),
        &input,
        entries,
        notices,
    )?;
    let reader = atlas_index::test_support::open_reader(artifact.path())?;
    if !input.context.search_profiles.is_empty() {
        reader.require_vectors()?;
    }
    Ok((reader, artifact))
}

pub fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
pub fn audience() -> ContentAudience {
    ContentAudience {
        include_gm: true,
        include_owner: true,
        implicit_check_dc: ContentVisibilityRule::All,
    }
}
pub fn context(semantic: bool) -> SourceArtifactBuildContext {
    SourceArtifactBuildContext {
        reference_preparation: None,
        selected_sections_recipe: atlas_index::SELECTED_SECTIONS_RECIPE.into(),

        admission: None,
        trait_policy: "trait-definition-centroid/v1".into(),
        format_version: ARTIFACT_FORMAT_VERSION,
        snapshot_version: SNAPSHOT_VERSION,
        source_contract: SOURCE_CONTRACT_ID.into(),
        source_revision: None,
        source_fingerprint: "a".repeat(64),
        source_file_count: 1,
        indexing_locale: "en".into(),
        locale_catalog_sha256: "b".repeat(64),
        english_catalog_sha256: "b".repeat(64),
        localization_policy: LOCALIZATION_POLICY_VERSION.into(),
        audience: audience(),
        content_interpretation_version: CONTENT_INTERPRETATION_VERSION.into(),
        content_selection_version: SOURCE_CONTENT_SELECTION_VERSION.into(),
        asset_policy: ASSET_POLICY_VERSION.into(),
        relationship_policy: RELATIONSHIP_POLICY_VERSION.into(),
        remaster_inputs_identity: atlas_record::remaster::remaster_inputs_identity(),
        progression_recipe: atlas_index::PROGRESSION_RECIPE.into(),
        query_projection_version: SOURCE_PROJECTION_VERSION.into(),
        query_catalog_version: query_capabilities().unwrap().version,
        lookup_version: SOURCE_LOOKUP_VERSION.into(),
        lexical_selection_version: LEXICAL_SELECTION_VERSION.into(),
        core_sections_recipe: atlas_domain::CORE_SECTIONS_RECIPE.into(),
        fts_tokenizer: "unicode61 remove_diacritics 2".into(),
        used_trait_labels: BTreeMap::new(),
        search_profiles: if semantic {
            vec![SourceSearchProfileIdentity::from_spec(
                atlas_embedding_contract::SEARCH_PROFILES[0],
            )]
        } else {
            vec![]
        },
    }
}
pub fn record(pack: &str, kind: &str, value: Value) -> SourceArtifactRecordInput {
    let bytes = serde_json::to_vec(&value).unwrap();
    let source = admit_document_source(kind, SourceContext::new(pack, "fixture", "$"), &bytes)
        .unwrap()
        .model
        .unwrap();
    let record = SourceBackedRecord::new(pack, source).unwrap();
    let content = prepare_record_content(&record, audience(), None, None);
    let relationships = atlas_record::source_record::resolve_source_relationships(&record, None);
    SourceArtifactRecordInput {
        source_path: format!("packs/{pack}/{}.json", value["_id"].as_str().unwrap()),
        content_hash: hash(&bytes),
        preparation_context_hash: String::new(),
        record,
        content,
        relationships,
        progression: None,
        diagnostics: vec![],
    }
}
pub fn input(mut records: Vec<SourceArtifactRecordInput>, semantic: bool) -> IndexBuildInput {
    let mut references = atlas_record::source_record::SourceReferenceIndex::default();
    for record in &records {
        references.insert_source(record.record.key(), record.record.source());
    }
    for record in &mut records {
        record.content =
            prepare_record_content(&record.record, audience(), None, Some(&references));
        record.relationships = atlas_record::source_record::resolve_source_relationships(
            &record.record,
            Some(&references),
        );
    }
    let mut context = context(semantic);
    context.source_file_count = records.len();
    let ctxhash = context.preparation_sha256().unwrap();
    let packs: Vec<IndexBuildPack> = records
        .iter()
        .map(|r| {
            (
                r.record.key().pack().as_str().to_owned(),
                atlas_record::source_record::SourceNodeView::from(r.record.source())
                    .document_kind()
                    .to_owned(),
            )
        })
        .collect::<BTreeMap<_, _>>()
        .into_iter()
        .map(|(pack_id, document_kind)| IndexBuildPack {
            label: pack_id.clone(),
            declared_path: format!("packs/{pack_id}"),
            pack_id,
            document_kind,
        })
        .collect();
    let mut lexical_units = Vec::new();
    let mut semantic_units = Vec::new();
    for (index, r) in records.iter_mut().enumerate() {
        r.preparation_context_hash = ctxhash.clone();
        let selection = select_record_search(
            &r.record,
            &r.content,
            audience(),
            r.record.key().pack().as_str(),
            &BTreeMap::new(),
        )
        .unwrap();
        lexical_units.extend(atlas_index::project_lexical_units(&selection, &[]));
        let mut vector = vec![0.0; 768];
        vector[index % 768] = 1.0;
        if semantic && !selection.identity_required.is_empty() {
            semantic_units.push(SourceSemanticUnitInput {
                profile_id: atlas_domain::SearchProfileId::new("bge-base"),
                record: r.record.key().clone(),
                owners: vec![],
                field: None,
                address: SourcePassageAddress::Identity {},
                chunk_ordinal: 0,
                input_token_count: 8,
                input_hash: hash(
                    format!("{}\n{}", r.record.key(), selection.identity_required).as_bytes(),
                ),
                vector: vector.clone(),
            });
        }
        for field in selection.fields {
            for section in field.sections {
                let range = SourceByteRange {
                    start: 0,
                    end: section.text.len(),
                };
                let address = if let Some(htmlhash) = &field.prepared_html_sha256 {
                    SourcePassageAddress::HtmlSection {
                        prepared_html_sha256: htmlhash.clone(),
                        canonical_text_sha256: hash(section.text.as_bytes()),
                        selection_version: SOURCE_CONTENT_SELECTION_VERSION.into(),
                        section_ordinal: section.section_ordinal,
                        label: section.label.clone(),
                        chunk_bytes: range,
                    }
                } else {
                    SourcePassageAddress::PlainSection {
                        source_text_sha256: hash(section.text.as_bytes()),
                        selection_version: SOURCE_CONTENT_SELECTION_VERSION.into(),
                        section_ordinal: section.section_ordinal,
                        label: section.label.clone(),
                        chunk_bytes: range,
                    }
                };
                if semantic {
                    semantic_units.push(SourceSemanticUnitInput {
                        profile_id: atlas_domain::SearchProfileId::new("bge-base"),
                        record: r.record.key().clone(),
                        owners: field.locator.owners.clone(),
                        field: Some(field.locator.field.clone()),
                        address,
                        chunk_ordinal: 0,
                        input_token_count: 8,
                        // Synthetic vectors vary by root; their native input identity must
                        // include that context even when the body prose is identical.
                        input_hash: hash(
                            format!("{}\n{}", r.record.key(), section.text).as_bytes(),
                        ),
                        vector: vector.clone(),
                    });
                }
            }
        }
    }
    let inventory = atlas_index::CompleteSourceInventory::checked(
        &context.source_fingerprint,
        packs.iter().map(|p| p.pack_id.clone()),
        packs.iter().map(|p| p.pack_id.clone()),
    )
    .unwrap();
    IndexBuildInput {
        inventory,
        traits: vec![],
        records,
        packs,
        context,
        lexical_units,
        semantic_units,
        aliases: vec![],
        remaster_context: vec![],
        remaster_pairs: vec![],
    }
}

/// Change a fixture's captured identity together with its checked pack inventory.
pub fn set_input_source_fingerprint(
    input: &mut IndexBuildInput,
    fingerprint: String,
) -> Result<(), crate::SearchError> {
    let inventory = atlas_index::CompleteSourceInventory::checked(
        &fingerprint,
        input.packs.iter().map(|pack| pack.pack_id.clone()),
        input.packs.iter().map(|pack| pack.pack_id.clone()),
    )?;
    input.context.source_fingerprint = fingerprint;
    input.inventory = inventory;
    Ok(())
}

/// Structural same-dimension fixtures for profile isolation and model-free app tests.
pub fn input_with_both_profiles(records: Vec<SourceArtifactRecordInput>) -> IndexBuildInput {
    let mut input = input(records, true);
    let gemma =
        SourceSearchProfileIdentity::from_spec(atlas_embedding_contract::SEARCH_PROFILES[1]);
    let mut units = input.semantic_units.clone();
    for unit in &mut units {
        unit.profile_id = gemma.profile_id.clone();
    }
    input.context.search_profiles.push(gemma);
    input.semantic_units.extend(units);
    input
}

pub fn add_remaster_alias(
    input: &mut atlas_index::IndexBuildInput,
    key: &atlas_domain::RecordKey,
    alias: &str,
) -> Result<(), atlas_index::IndexError> {
    input.aliases.push(atlas_index::SourceAliasInput {
        record: key.clone(),
        alias: alias.into(),
        evidence: "fixture".into(),
    });
    let aliases = input
        .aliases
        .iter()
        .filter(|a| &a.record == key)
        .map(|a| a.alias.clone())
        .collect::<Vec<_>>();
    let record = input
        .records
        .iter()
        .find(|r| r.record.key() == key)
        .unwrap();
    let selection = atlas_record::source_record::select_record_search(
        &record.record,
        &record.content,
        input.context.audience,
        "fixture",
        &input.context.used_trait_labels,
    )
    .map_err(|e| atlas_index::IndexError::Invalid(e.to_string()))?;
    input.lexical_units.retain(|u| &u.record != key);
    input
        .lexical_units
        .extend(atlas_index::project_lexical_units(&selection, &aliases));
    Ok(())
}

pub fn add_remaster_relationship(
    input: &mut atlas_index::IndexBuildInput,
    old: &atlas_domain::RecordKey,
    new: &atlas_domain::RecordKey,
) -> Result<(), atlas_index::IndexError> {
    atlas_index::test_support::add_remaster_relationship(input, old, new)
}

#[cfg(test)]
pub(crate) fn dense_spell_items() -> Vec<serde_json::Value> {
    (0..1050)
        .map(|i| {
            serde_json::json!({
                "_id": format!("{i:016x}"),
                "name": format!("Spell {i}"),
                "type": "spell",
                "system": {"description": {"value": format!("<p>Copied spell body {i}.</p>")}}
            })
        })
        .collect()
}
