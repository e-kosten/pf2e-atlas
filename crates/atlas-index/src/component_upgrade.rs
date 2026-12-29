//! Rebuild query and lexical accelerators from retained DTOs without re-ingest or inference.
use crate::{
    IndexError, SourceArtifactBuildContext,
    codec::{checked_hash, sha256},
};
use atlas_storage::{UpdateOwner, Workspace};
use rusqlite::{Connection, OptionalExtension};

/// Read authenticated component metadata without requiring the current query
/// catalog. Updaters use this before selecting their supported rebuild path.
pub fn read_stored_reference_context(
    c: &Connection,
) -> Result<Option<SourceArtifactBuildContext>, IndexError> {
    Ok(read_stored_reference_metadata(c)?.map(|(context, _)| context))
}

#[cfg(test)]
thread_local! {pub(crate) static CONTEXT_DECODES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };}

pub(crate) fn read_stored_reference_metadata(
    c: &Connection,
) -> Result<Option<(SourceArtifactBuildContext, String)>, IndexError> {
    let stored: Option<(u32, String, String)> = c
        .query_row(
            "SELECT format_version,context_hash,context_json FROM artifact_context WHERE singleton=1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    let Some((format, hash, json)) = stored else {
        return Ok(None);
    };
    if !checked_hash(&hash) || sha256(json.as_bytes()) != hash {
        return Err(IndexError::Invalid(
            "stored context checksum mismatch".into(),
        ));
    }
    #[cfg(test)]
    CONTEXT_DECODES.with(|count| count.set(count.get() + 1));
    let original: SourceArtifactBuildContext = serde_json::from_str(&json)?;
    if format != crate::ARTIFACT_FORMAT_VERSION || original.format_version != format {
        return Err(IndexError::Unsupported(
            "stored reference format is unsupported".into(),
        ));
    }
    Ok(Some((original, hash)))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReferenceUpgrade {
    Current,
    QueryProjections,
    LexicalProjections,
    CoreProjections,
    SectionProjections,
    SourcePreparation,
    SourceReplacement,
}

/// Known policy namespaces are versioned independently. Older positive versions
/// can be regenerated from compatible source; unknown/newer contracts cannot.
fn older_policy(stored: &str, current: &str) -> Result<bool, IndexError> {
    if stored == current {
        return Ok(false);
    }
    let parse = |value: &str| -> Option<(String, u32)> {
        let (namespace, version) = value.rsplit_once("/v")?;
        Some((namespace.to_owned(), version.parse().ok()?))
    };
    match (parse(stored), parse(current)) {
        (Some((namespace, version)), Some((wanted, latest)))
            if namespace == wanted && version > 0 && version < latest =>
        {
            Ok(true)
        }
        _ => Err(IndexError::Unsupported(format!(
            "unsupported stored policy {stored}; expected {current}"
        ))),
    }
}

/// Metadata authority can require publication while retained source preparation
/// stays valid. This is only reuse admission; product reads still require current metadata.
pub(crate) fn source_preparation_is_current(context: &SourceArtifactBuildContext) -> bool {
    context.snapshot_version == atlas_foundry_model::SNAPSHOT_VERSION
        && context.source_contract == atlas_foundry_model::SOURCE_CONTRACT_ID
        && context.trait_policy == "trait-definition-centroid/v1"
        && context.lookup_version == crate::input::SOURCE_LOOKUP_VERSION
        && context.content_interpretation_version
            == atlas_record::source_content::CONTENT_INTERPRETATION_VERSION
        && context.content_selection_version
            == atlas_record::source_record::SOURCE_CONTENT_SELECTION_VERSION
        && context.localization_policy == crate::input::LOCALIZATION_POLICY_VERSION
        && context.asset_policy == crate::input::ASSET_POLICY_VERSION
        && context.relationship_policy == crate::input::RELATIONSHIP_POLICY_VERSION
}

pub fn classify_reference_upgrade(c: &Connection) -> Result<ReferenceUpgrade, IndexError> {
    Ok(read_reference_upgrade(c)?.map_or(ReferenceUpgrade::Current, |(_, upgrade)| upgrade))
}

/// Observe the stored context and its upgrade classification in the same snapshot.
pub fn read_reference_upgrade(
    c: &Connection,
) -> Result<Option<(SourceArtifactBuildContext, ReferenceUpgrade)>, IndexError> {
    read_stored_reference_context(c)?
        .map(|context| {
            let upgrade = classify_authenticated_context(c, &context)?;
            Ok((context, upgrade))
        })
        .transpose()
}

/// The caller has verified the physical JSON digest in this read session.
pub(crate) fn classify_authenticated_context(
    c: &Connection,
    context: &SourceArtifactBuildContext,
) -> Result<ReferenceUpgrade, IndexError> {
    upgrade_plan(c, context).map(|(upgrade, _)| upgrade)
}

// These exact predecessors are replaced from source.
pub(crate) fn uses_retired_snapshot_contract(context: &SourceArtifactBuildContext) -> bool {
    context.snapshot_version == 1
        && matches!(
            context.source_contract.as_str(),
            "6bf64da835272af22c53db729cb28d18a87e8dee999c11b154fb3e772befdeb8"
                | "c1ee148d16a58ace19114544105ccd50c625ba356d5a79fffd40f49165b68d3b"
        )
}

pub(crate) fn check_snapshot_contract(
    context: &SourceArtifactBuildContext,
) -> Result<(), IndexError> {
    if !uses_retired_snapshot_contract(context)
        && (context.snapshot_version != atlas_foundry_model::SNAPSHOT_VERSION
            || context.source_contract != atlas_foundry_model::SOURCE_CONTRACT_ID)
    {
        return Err(IndexError::Unsupported(
            "stored source snapshot contract is unsupported".into(),
        ));
    }
    Ok(())
}

fn upgrade_plan(
    c: &Connection,
    original: &SourceArtifactBuildContext,
) -> Result<(ReferenceUpgrade, Option<SourceArtifactBuildContext>), IndexError> {
    check_snapshot_contract(original)?;
    let replace_source = uses_retired_snapshot_contract(original);
    let current_catalog = crate::query::QUERY_CAPABILITY_VERSION;
    if original.query_catalog_version == 0 || original.query_catalog_version > current_catalog {
        return Err(IndexError::Unsupported(
            "filter catalog version is not supported by this executable".into(),
        ));
    }
    let query_changed = older_policy(
        &original.query_projection_version,
        crate::input::SOURCE_PROJECTION_VERSION,
    )? || original.query_catalog_version != current_catalog;
    let mut target = original.clone();
    if replace_source {
        target.snapshot_version = atlas_foundry_model::SNAPSHOT_VERSION;
        target.source_contract = atlas_foundry_model::SOURCE_CONTRACT_ID.into();
    }
    target.query_catalog_version = current_catalog;
    target.query_projection_version = crate::input::SOURCE_PROJECTION_VERSION.into();
    let lexical_changed = older_policy(
        &target.lexical_selection_version,
        crate::input::LEXICAL_SELECTION_VERSION,
    )?;
    target.lexical_selection_version = crate::input::LEXICAL_SELECTION_VERSION.into();
    let core_changed = target.core_sections_recipe.is_empty()
        || older_policy(
            &target.core_sections_recipe,
            atlas_domain::CORE_SECTIONS_RECIPE,
        )?;
    target.core_sections_recipe = atlas_domain::CORE_SECTIONS_RECIPE.into();
    let sections_changed = target.selected_sections_recipe.is_empty()
        || older_policy(
            &target.selected_sections_recipe,
            crate::SELECTED_SECTIONS_RECIPE,
        )?;
    target.selected_sections_recipe = crate::SELECTED_SECTIONS_RECIPE.into();
    let remaster_changed =
        target.remaster_inputs_identity != atlas_record::remaster::remaster_inputs_identity();
    target.remaster_inputs_identity = atlas_record::remaster::remaster_inputs_identity();
    let mut source_changed = match target.trait_policy.as_str() {
        "" => true,
        "trait-definition-centroid/v1" => false,
        other => {
            return Err(IndexError::Unsupported(format!(
                "unsupported trait policy {other}"
            )));
        }
    };
    let progression_changed = target.progression_recipe.is_empty()
        || older_policy(&target.progression_recipe, crate::PROGRESSION_RECIPE)?;
    source_changed |= remaster_changed || progression_changed;
    target.progression_recipe = crate::PROGRESSION_RECIPE.into();
    target.trait_policy = "trait-definition-centroid/v1".into();
    for (stored, current) in [
        (
            &mut target.lookup_version,
            crate::input::SOURCE_LOOKUP_VERSION,
        ),
        (
            &mut target.content_interpretation_version,
            atlas_record::source_content::CONTENT_INTERPRETATION_VERSION,
        ),
        (
            &mut target.content_selection_version,
            atlas_record::source_record::SOURCE_CONTENT_SELECTION_VERSION,
        ),
        (
            &mut target.localization_policy,
            crate::input::LOCALIZATION_POLICY_VERSION,
        ),
        (&mut target.asset_policy, crate::input::ASSET_POLICY_VERSION),
        (
            &mut target.relationship_policy,
            crate::input::RELATIONSHIP_POLICY_VERSION,
        ),
    ] {
        source_changed |= older_policy(stored, current)?;
        *stored = current.into();
    }
    // The target must still satisfy every non-upgradable source/model/FTS
    // contract. No current-reader checks are bypassed for product consumers.
    crate::writer::validate_context(&target)?;
    if replace_source {
        return Ok((ReferenceUpgrade::SourceReplacement, None));
    }
    if source_changed {
        return Ok((ReferenceUpgrade::SourcePreparation, None));
    }
    if original.query_catalog_version == current_catalog
        && (query_changed || lexical_changed || core_changed || sections_changed)
    {
        crate::validation::validate_catalog(c)?;
    }
    if lexical_changed {
        return Ok((ReferenceUpgrade::LexicalProjections, Some(target)));
    }
    if query_changed {
        return Ok((ReferenceUpgrade::QueryProjections, Some(target)));
    }
    if core_changed {
        return Ok((ReferenceUpgrade::CoreProjections, Some(target)));
    }
    if sections_changed {
        return Ok((ReferenceUpgrade::SectionProjections, Some(target)));
    }
    crate::validation::validate_context_for_open(c, original)?;
    Ok((ReferenceUpgrade::Current, None))
}

fn upgrade_context(c: &Connection) -> Result<Option<SourceArtifactBuildContext>, IndexError> {
    let Some(context) = read_stored_reference_context(c)? else {
        return Ok(None);
    };
    Ok(upgrade_plan(c, &context)?.1)
}

/// Called by runtime before admitting product sessions. A newer executable may
/// regenerate filter rows from supported stored DTOs, never from user state.
pub fn ensure_reference_projections(
    workspace: &Workspace,
    schema: u32,
) -> Result<bool, IndexError> {
    // Fast path permits concurrent ordinary operations when no work is needed.
    match workspace.read(schema) {
        Ok(read) => {
            if upgrade_context(read.connection())?.is_none() {
                return Ok(false);
            }
        }
        Err(atlas_storage::StorageError::Maintenance(_)) => {}
        Err(error) => return Err(error.into()),
    }
    let owner = workspace.update_owner()?;
    let maintenance = owner.maintenance(schema, "updating reference projections")?;
    let target = upgrade_context(maintenance.connection())?;
    let Some(target) = target else {
        drop(maintenance);
        crate::recover_reference_publication(&owner, schema)?;
        return Ok(false);
    };
    maintenance.publish(|connection| apply_projections(&owner, connection, &target))
}

/// Update projections with the caller's current-workspace publication owner.
/// A pre-existing maintenance marker is an error for this path.
pub fn refresh_reference_projections(
    workspace: &Workspace,
    owner: &UpdateOwner,
    schema: u32,
    check_destination: impl Fn() -> Result<(), IndexError>,
) -> Result<bool, IndexError> {
    if workspace.path() != owner.path() {
        return Err(IndexError::Invalid(
            "projection owner belongs to a different workspace".into(),
        ));
    }
    let target = upgrade_context(workspace.read(schema)?.connection())?;
    let Some(target) = target else {
        return Ok(false);
    };
    owner.publish(schema, |connection| {
        check_destination()?;
        let applied = apply_projections(owner, connection, &target)?;
        check_destination()?;
        Ok(applied)
    })
}

fn apply_projections(
    owner: &UpdateOwner,
    c: &rusqlite::Connection,
    target: &SourceArtifactBuildContext,
) -> Result<bool, IndexError> {
    let scratch = crate::BuildScratch::new(owner)?;
    let stored = read_stored_reference_context(c)?.ok_or_else(|| {
        IndexError::Invalid("projection upgrade lost its reference context".into())
    })?;
    let query_changed = stored.query_catalog_version != target.query_catalog_version
        || stored.query_projection_version != target.query_projection_version;
    let lexical_changed = stored.lexical_selection_version != target.lexical_selection_version;
    let core_changed = stored.core_sections_recipe != target.core_sections_recipe;
    let mut lexical = if lexical_changed {
        Some(crate::BuildFrameStream::<crate::SourceLexicalUnitInput>::new_in(scratch.path())?)
    } else {
        None
    };
    let mut ids = std::collections::BTreeMap::new();
    if query_changed || lexical_changed {
        crate::visit_persisted_inputs(c, target, &mut |source| {
            let (id, label): (i64, String) = c.query_row(
                    "SELECT r.record_id,p.label FROM records r JOIN packs p USING(pack_id) WHERE r.key=?",
                    [source.record.key().to_string()],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )?;
            if let Some(frames) = &mut lexical {
                ids.insert(source.record.key().clone(), id);
                let selection = atlas_record::source_record::select_record_search(
                    &source.record,
                    &source.content,
                    target.audience,
                    &label,
                    &target.used_trait_labels,
                )
                .map_err(|error| IndexError::Invalid(error.to_string()))?;
                let aliases = c
                    .prepare("SELECT alias FROM verified_aliases WHERE record_id=? ORDER BY alias")?
                    .query_map([id], |row| row.get::<_, String>(0))?
                    .collect::<Result<Vec<_>, _>>()?;
                for unit in crate::project_lexical_units(&selection, &aliases) {
                    frames.push(&unit)?;
                }
            }
            if !query_changed {
                return Ok(());
            }
            let mut footprint = crate::projections::ProjectionIds::default();
            let rows = crate::projections::root_rows(
                &source,
                &label,
                id,
                &mut footprint,
                &crate::prepared_progression::creation_projection(c, &source)?,
            )?;
            crate::publication_delta::replace_query_rows(c, id, footprint.end(), rows)?;
            c.execute(
                "DELETE FROM developer_diagnostics WHERE record_id=? AND stage='projection'",
                [id],
            )?;
            for diagnostic in crate::projections::projection_diagnostics(&source.record) {
                crate::writer::write_diagnostic(c, id, &diagnostic)?;
            }
            Ok(())
        })?;
    }
    if let Some(frames) = &lexical {
        crate::publication_delta::lexical_stream(c, &ids, &mut |visitor| {
            frames.visit(&mut |row| visitor(&row))
        })?;
    }
    // Core lexical membership names concrete lexical unit IDs. Rebuilding
    // lexical rows can replace those IDs even when the Core recipe is current.
    if core_changed || lexical_changed {
        crate::core_projection::backfill_core_sections(c, target)?;
    }
    let json = serde_json::to_string(target)?;
    let catalog_changed = stored.query_catalog_version != target.query_catalog_version;
    let catalog_fingerprint = catalog_changed
        .then(crate::catalog_fingerprint::current)
        .transpose()?;
    c.execute("UPDATE artifact_context SET context_hash=?,context_json=?,query_catalog_sha256=coalesce(?,query_catalog_sha256) WHERE singleton=1",
            rusqlite::params![sha256(json.as_bytes()), json, catalog_fingerprint.map(|digest| digest.as_slice())])?;
    crate::component_digests::refresh_present(c, target)?;
    crate::validate_reference(c)?;
    Ok::<_, IndexError>(true)
}

#[test]
fn a_reader_cannot_reinterpret_a_newer_progression_recipe() {
    assert!(older_policy(crate::PROGRESSION_RECIPE, "record-progression/v10").is_err());
}
