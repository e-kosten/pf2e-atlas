use crate::setup_model::{
    SetupAction, SetupActionKind, SetupActionStatus, SetupCause, SetupOptions,
};
use atlas_index::ReferenceUpgrade;
use atlas_index::SourceArtifactBuildContext;
use atlas_ingest::{BuildArtifactOptions, CapturedBuildInputs, IngestError};

pub(crate) fn capture_build_inputs(
    options: BuildArtifactOptions,
    evidence: atlas_ingest::SourceEvidence,
) -> Result<CapturedBuildInputs, IngestError> {
    tracing::info!(target:"atlas_progress",phase="check_source_freshness","Capturing source inputs");
    let started = std::time::Instant::now();
    let captured = CapturedBuildInputs::capture_with_evidence(options, evidence);
    let message = if captured.is_ok() {
        "Captured source inputs"
    } else {
        "Source input capture failed"
    };
    tracing::info!(
        phase = "check_source_freshness",
        elapsed_seconds = started.elapsed().as_secs_f64(),
        success = captured.is_ok(),
        "{message}"
    );
    tracing::info!(target: "atlas_progress", complete = true, "Source capture ended");
    captured
}
pub(crate) fn source_is_fresh(
    inputs: &CapturedBuildInputs,
    context: &SourceArtifactBuildContext,
) -> bool {
    mismatch(inputs, context, inputs.indexing_locale()).is_none()
}

pub(crate) fn matches_complete_pin(
    inputs: &CapturedBuildInputs,
    context: &SourceArtifactBuildContext,
) -> bool {
    inputs.is_complete_pin()
        && context.source_revision.as_deref()
            == Some(atlas_foundry_model::generated::REFERENCE_SOURCE_COMMIT)
        && source_is_fresh(inputs, context)
}

fn mismatch(
    inputs: &CapturedBuildInputs,
    context: &SourceArtifactBuildContext,
    locale: &str,
) -> Option<SetupCause> {
    let fingerprint = inputs.fingerprint();
    if fingerprint.value != context.source_fingerprint
        || fingerprint.file_count != context.source_file_count
    {
        return Some(SetupCause::SourceChanged);
    }
    // Locale is also part of the supplemental input hash. A deliberate
    // locale change does not make the source checkout stale.
    if context.indexing_locale != locale {
        return Some(SetupCause::LocaleChanged);
    }
    if !has_current_reference_preparation(context) {
        return Some(SetupCause::PreparationChanged);
    }
    context
        .reference_preparation
        .as_ref()
        .is_some_and(|preparation| preparation.input_hash != inputs.reference_inputs_identity())
        .then_some(SetupCause::SourceChanged)
}

pub(crate) fn matches_requested_profiles(
    context: &atlas_index::SourceArtifactBuildContext,
    requested: &[atlas_domain::SearchProfileId],
) -> bool {
    context.search_profiles.len() == requested.len()
        && requested.iter().all(|id| {
            atlas_embedding_contract::search_profile(id).is_ok_and(|spec| {
                context.search_profile(id).is_ok_and(|stored| {
                    stored == &atlas_index::SourceSearchProfileIdentity::from_spec(spec)
                })
            })
        })
}

pub(crate) fn has_current_reference_preparation(context: &SourceArtifactBuildContext) -> bool {
    context.progression_recipe == atlas_index::PROGRESSION_RECIPE
        && context
            .reference_preparation
            .as_ref()
            .is_some_and(|preparation| {
                preparation.recipe == atlas_ingest::REFERENCE_PREPARATION_RECIPE
                    && preparation.coverage == atlas_index::ReferenceCoverage::Complete
            })
}

/// One assessment drives both read-only planning and publication. A missing
/// checkout can prevent an explicit comparison without invalidating a usable index.
pub(crate) struct ReferencePlan {
    pub analysis: SetupAction,
    pub can_change_models: bool,
    pub refresh_projections: bool,
    rebuild: Option<SetupCause>,
}

impl ReferencePlan {
    pub fn assess(
        options: &SetupOptions,
        prior: Option<&(SourceArtifactBuildContext, ReferenceUpgrade)>,
        captured: Option<&CapturedBuildInputs>,
        locale: &str,
        refreshing: bool,
        blocked: Option<SetupCause>,
    ) -> Self {
        let drift = match (options.force_rebuild, captured, prior) {
            (true, _, _) => Some(SetupCause::Forced),
            (_, Some(inputs), Some((context, _))) => mismatch(inputs, context, locale),
            (_, Some(_), None) => Some(SetupCause::NoPublication),
            _ => None,
        };
        let analysis = match drift {
            Some(cause) => SetupAction::with_reason(
                SetupActionKind::AnalyzeSource,
                SetupActionStatus::Done,
                if cause == SetupCause::Forced {
                    "source rebuild explicitly requested"
                } else {
                    "reference inputs or glossary preparation differ from the indexed publication"
                },
            )
            .because(cause),
            None if captured.is_none() => SetupAction::with_reason(
                SetupActionKind::AnalyzeSource,
                SetupActionStatus::Blocked,
                "source checkout is unavailable for explicit freshness checking",
            )
            .because(SetupCause::SourceUnavailable),
            None => SetupAction::new(SetupActionKind::AnalyzeSource, SetupActionStatus::Done),
        };

        let pinned = prior.is_some_and(|(context, _)| {
            context.source_revision.as_deref()
                == Some(atlas_foundry_model::generated::REFERENCE_SOURCE_COMMIT)
        });
        let current = prior.is_some_and(|(_, upgrade)| *upgrade == ReferenceUpgrade::Current);
        let locale_matches = prior.is_some_and(|(context, _)| context.indexing_locale == locale);
        let rebuild = drift.or(blocked).or_else(|| {
            let Some((context, upgrade)) = prior else {
                return Some(SetupCause::NoPublication);
            };
            if !locale_matches {
                return Some(SetupCause::LocaleChanged);
            }
            if !matches_requested_profiles(context, &options.search_profiles) {
                return Some(SetupCause::ProfilesChanged);
            }
            if refreshing && !pinned {
                return Some(SetupCause::SourceChanged);
            }
            matches!(
                upgrade,
                ReferenceUpgrade::SourcePreparation | ReferenceUpgrade::SourceReplacement
            )
            .then_some(SetupCause::PreparationChanged)
        });
        Self {
            analysis,
            rebuild,
            refresh_projections: rebuild.is_none() && !current,
            can_change_models: current
                && pinned
                && locale_matches
                && drift.is_none()
                && captured.is_some_and(CapturedBuildInputs::is_complete_pin),
        }
    }

    /// Only inspect the usable index after a possible projection-only upgrade.
    pub fn build_cause(&self, index_ready: bool) -> Option<SetupCause> {
        self.rebuild
            .or_else(|| (!index_ready).then_some(SetupCause::IndexUnavailable))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changed_reference_notice_is_not_fresh_when_foundry_bytes_are_unchanged() {
        let temporary = tempfile::tempdir().unwrap();
        let source = temporary.path().join("source");
        std::fs::create_dir_all(source.join("static/lang")).unwrap();
        std::fs::write(source.join("static/lang/en.json"), "{}").unwrap();
        std::fs::write(
            source.join("module.json"),
            serde_json::json!({
                "id": "pf2e", "version": atlas_foundry_model::generated::REFERENCE_SOURCE_VERSION, "packs": []
            }).to_string(),
        )
        .unwrap();
        let options = || BuildArtifactOptions {
            source_root: source.clone(),
            output_path: temporary.path().join("workspace.sqlite"),
            manifest_path: None,
            locale: "en".into(),
            search_profiles: vec![],
            reuse_passage_layouts: true,
            embedding_batch_size: 32,
        };
        let first = CapturedBuildInputs::capture(options()).unwrap();
        std::fs::create_dir_all(source.join("static/licenses")).unwrap();
        std::fs::write(
            source.join("static/licenses/ORCLicense.md"),
            "TX 9-307-067, fixture notice",
        )
        .unwrap();
        let changed = CapturedBuildInputs::capture(options()).unwrap();
        assert_eq!(first.fingerprint().value, changed.fingerprint().value);
        assert_eq!(
            first.fingerprint().file_count,
            changed.fingerprint().file_count
        );
        let mut published = atlas_search::test_support::context(false);
        published.source_fingerprint = first.fingerprint().value.clone();
        published.source_file_count = first.fingerprint().file_count;
        let (expected_entry_count, entry_keys_sha256) =
            atlas_index::reference_inventory_identity(std::iter::empty::<
                atlas_domain::DefinitionKey,
            >())
            .unwrap();
        published.reference_preparation = Some(atlas_index::ReferencePreparation {
            recipe: atlas_ingest::REFERENCE_PREPARATION_RECIPE.into(),
            input_hash: first.reference_inputs_identity().into(),
            coverage: atlas_index::ReferenceCoverage::Complete,
            source_package: Some("pf2e".into()),
            pack_systems: Default::default(),
            expected_entry_count,
            entry_keys_sha256,
        });
        assert_ne!(
            first.reference_inputs_identity(),
            changed.reference_inputs_identity()
        );
        assert!(source_is_fresh(&first, &published));
        assert!(!source_is_fresh(&changed, &published));
        for old_recipe in ["reference-definitions/v2", "reference-definitions/v3"] {
            published.reference_preparation.as_mut().unwrap().recipe = old_recipe.into();
            assert!(
                !source_is_fresh(&first, &published),
                "changed derived prose must be prepared again even when captured source bytes are unchanged: {old_recipe}"
            );
        }
    }
}
