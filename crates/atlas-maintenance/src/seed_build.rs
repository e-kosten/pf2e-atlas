//! Seed input and publication policy. The developer tool chooses files and profiles.
use crate::{AtlasMaintenance, SetupOptions, SetupReport, setup};
use atlas_domain::SearchProfileId;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeedVerification {
    CompleteCoverage,
    AddToExisting,
}

fn completed_seed_build(report: SetupReport) -> Result<crate::SetupBuildReport, String> {
    use crate::SetupActionKind::{BuildIndex, ValidateIndex};
    use crate::SetupActionStatus::{Blocked, Failed};

    if !report.ready {
        return Err(report
            .actions
            .into_iter()
            .chain(report.checks)
            .filter(|action| matches!(action.status, Failed | Blocked))
            .filter_map(|action| {
                let generic_block =
                    action.status == Blocked && matches!(action.kind, BuildIndex | ValidateIndex);
                action.reason.map(|reason| (generic_block, reason))
            })
            .min_by_key(|(generic_block, _)| *generic_block)
            .map(|(_, reason)| reason)
            .unwrap_or_else(|| "embedding setup did not become ready".into()));
    }
    report
        .build
        .ok_or_else(|| "embedding setup did not run a source build".into())
}

impl AtlasMaintenance<'_> {
    /// Authenticate the source before acquiring the export reader. Validate
    /// the request and publication together in the same admitted snapshot.
    pub fn open_seed_export(
        &self,
        profile: &SearchProfileId,
    ) -> Result<atlas_index::SqliteIndexReader, String> {
        let paths = self.runtime.paths();
        let source = &paths.managed_source_root;
        let tree=crate::source_acquisition::validate(source)
            .map_err(|error|format!("Cannot verify the managed source for seed export. Run atlas setup on the producer workspace and retry. {error}"))?;
        let inputs = crate::setup_freshness::capture_build_inputs(
            atlas_ingest::BuildArtifactOptions {
                source_root: source.clone(),
                output_path: paths.index_path.clone(),
                manifest_path: None,
                locale: "en".into(),
                search_profiles: vec![],
                reuse_passage_layouts: false,
                embedding_batch_size: 32,
            },
            atlas_ingest::SourceEvidence::Verified(tree),
        )
        .map_err(|error| error.to_string())?;
        let index = self
            .runtime
            .open_index()
            .map_err(|error| error.to_string())?;
        let requested = atlas_index::read_requested_reference_config(index.workspace_session())
            .map_err(|error| error.to_string())?
            .ok_or("the producer workspace has no requested configuration")?;
        if requested.source_root != *source || requested.manifest_path.is_some() {
            return Err(
                "export requires a dedicated workspace prepared from the managed source".into(),
            );
        }
        let context = index.context();
        if requested.indexing_locale != "en"
            || !requested.search_profiles.contains(profile)
            || !crate::setup_freshness::matches_requested_profiles(
                context,
                &requested.search_profiles,
            )
            || !crate::setup_freshness::matches_complete_pin(&inputs, context)
        {
            return Err("The published reference does not match the verified managed English source and requested models. Run atlas setup on the dedicated producer workspace and retry.".into());
        }
        Ok(index)
    }

    pub fn verify_local_embedding_seeds(
        &self,
        files: &[crate::LocalEmbeddingSeed],
        verification: SeedVerification,
    ) -> Result<(crate::SetupBuildReport, Vec<SearchProfileId>), String> {
        let existing = self
            .runtime
            .index_path()
            .try_exists()
            .map_err(|error| error.to_string())?;
        match verification {
            SeedVerification::CompleteCoverage if existing => {
                return Err("complete coverage verification requires a new workspace path".into());
            }
            SeedVerification::AddToExisting if !existing => {
                return Err("--add-to-existing requires a disposable existing workspace".into());
            }
            _ => {}
        }

        let mut loaded = Vec::new();
        let mut loaded_assets = 0;
        let report = setup::ensure_setup_with_seed_policy(
            self.runtime.paths(),
            SetupOptions {
                search_profiles: files
                    .iter()
                    .filter(|entry| entry.base_sha256.is_none())
                    .map(|entry| entry.profile.clone())
                    .collect(),
                offline: true,
                ..Default::default()
            },
            &mut |model, scratch, _, part| {
                let seed = crate::embedding_seeds::open_local(files, model, scratch, part)?;
                if seed.is_some() {
                    loaded_assets += 1;
                    if part == atlas_ingest::SeedPart::Base {
                        loaded.push(model.profile_id.clone());
                    }
                }
                Ok(seed)
            },
            atlas_ingest::SeedBuildPolicy::Verify,
        );
        let build = completed_seed_build(report)?;
        if build.inferred_inputs != 0 || loaded_assets != files.len() {
            return Err(
                "verification did not consume every supplied seed with zero corpus inference"
                    .into(),
            );
        }
        Ok((build, loaded))
    }

    pub fn audit_embedding_seed(
        &self,
        options: SetupOptions,
        strict: bool,
    ) -> Result<SetupReport, String> {
        if (!strict && options.search_profiles.len() != 1)
            || (strict && options.search_profiles.is_empty())
            || self
                .runtime
                .index_path()
                .try_exists()
                .map_err(|error| error.to_string())?
        {
            return Err(
                "embedding coverage checks require explicitly selected profiles and a fresh workspace (one profile for advisory)"
                    .into(),
            );
        }
        Ok(setup::ensure_setup_with_seed_policy(
            self.runtime.paths(),
            options,
            &mut crate::embedding_seeds::open_published,
            if strict {
                atlas_ingest::SeedBuildPolicy::Verify
            } else {
                atlas_ingest::SeedBuildPolicy::Audit
            },
        ))
    }

    pub fn refresh_embedding_seeds(
        &self,
        search_profiles: Vec<SearchProfileId>,
        files: &[crate::LocalEmbeddingSeed],
        rebuild: &[SearchProfileId],
    ) -> Result<crate::SetupBuildReport, String> {
        if self
            .runtime
            .index_path()
            .try_exists()
            .map_err(|e| e.to_string())?
        {
            return Err("seed refresh requires a new workspace path".into());
        }
        completed_seed_build(setup::ensure_setup_with_seed_policy(
            self.runtime.paths(),
            SetupOptions {
                search_profiles,
                ..Default::default()
            },
            &mut |model, scratch, _, part| {
                if rebuild.contains(&model.profile_id) {
                    return Ok(None);
                }
                crate::embedding_seeds::open_local(files, model, scratch, part)
            },
            atlas_ingest::SeedBuildPolicy::Refresh,
        ))
    }
}
