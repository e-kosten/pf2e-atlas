//! Requested preparation state survives failed or incompatible reference builds.
use crate::SetupOptions;
use atlas_domain::SearchProfileId;
use atlas_index::RequestedReferenceConfig;
use atlas_runtime::{ResolvedAtlasPaths, WORKSPACE_SCHEMA_VERSION};

#[derive(Debug)]
pub enum ReferenceBuildError {
    InvalidInput(String),
    Environment(String),
}

impl std::fmt::Display for ReferenceBuildError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidInput(message) | Self::Environment(message) => f.write_str(message),
        }
    }
}

impl From<String> for ReferenceBuildError {
    fn from(message: String) -> Self {
        Self::Environment(message)
    }
}

pub(crate) fn resolve_configuration(
    paths: &ResolvedAtlasPaths,
    options: &SetupOptions,
    manifest_override: Option<&std::path::Path>,
) -> Result<RequestedReferenceConfig, ReferenceBuildError> {
    resolve(paths, options, manifest_override, false)
}

pub(crate) fn resolve_setup_configuration(
    paths: &ResolvedAtlasPaths,
    options: &SetupOptions,
) -> Result<RequestedReferenceConfig, ReferenceBuildError> {
    resolve(paths, options, None, true)
}

fn resolve(
    paths: &ResolvedAtlasPaths,
    options: &SetupOptions,
    manifest_override: Option<&std::path::Path>,
    setup: bool,
) -> Result<RequestedReferenceConfig, ReferenceBuildError> {
    let mut requested = std::collections::BTreeSet::new();
    for profile in &options.search_profiles {
        atlas_embedding_contract::search_profile(profile)
            .map_err(|e| ReferenceBuildError::InvalidInput(e.to_string()))?;
        if !requested.insert(profile) {
            return Err(ReferenceBuildError::InvalidInput(format!(
                "duplicate requested search profile: {profile}"
            )));
        }
    }
    if let Some(locale) = &options.locale {
        validate_locale(locale)?;
    }
    let workspace = if options.check {
        if paths.index_path.exists() {
            let workspace =
                atlas_storage::Workspace::existing(&paths.index_path).map_err(|e| e.to_string())?;
            atlas_runtime::check_workspace_history(&workspace).map_err(|e| e.to_string())?;
            Some(workspace)
        } else {
            None
        }
    } else {
        let workspace =
            atlas_runtime::initialize_workspace(&paths.index_path).map_err(|e| e.to_string())?;
        Some(workspace)
    };
    let owner = if !options.check {
        Some(
            workspace
                .as_ref()
                .ok_or_else(|| String::from("workspace initialization did not complete"))?
                .update_owner()
                .map_err(|e| e.to_string())?,
        )
    } else {
        None
    };
    if let Some(owner) = &owner {
        atlas_index::recover_reference_publication(owner, WORKSPACE_SCHEMA_VERSION)
            .map_err(|e| e.to_string())?;
    }
    let existing = if let Some(workspace) = &workspace {
        let read = workspace
            .read(WORKSPACE_SCHEMA_VERSION)
            .map_err(|e| e.to_string())?;
        atlas_index::read_requested_reference_config(&read).map_err(|e| e.to_string())?
    } else {
        None
    };
    let config = effective_config(paths, options, manifest_override, setup, existing)?;
    validate_effective(&config, options.embedding_batch_size)?;
    if owner.is_some() {
        let workspace = workspace
            .as_ref()
            .ok_or_else(|| String::from("workspace initialization did not complete"))?;
        persist_intent(workspace, &config)?;
    }
    Ok(config)
}

fn effective_config(
    paths: &ResolvedAtlasPaths,
    options: &SetupOptions,
    manifest_override: Option<&std::path::Path>,
    setup: bool,
    existing: Option<RequestedReferenceConfig>,
) -> Result<RequestedReferenceConfig, ReferenceBuildError> {
    let fresh = existing.is_none();
    let mut config = existing.unwrap_or_else(|| RequestedReferenceConfig {
        source_root: paths.source_root.clone(),
        manifest_path: None,
        indexing_locale: "en".into(),
        search_profiles: vec![],
    });
    if setup && crate::desktop_reference::managed_pin(paths, &config) {
        config.source_root.clone_from(&paths.managed_source_root);
    }
    if paths.source_root_explicit {
        config.source_root = paths.source_root.clone();
    }
    if config.source_root.is_relative() {
        config.source_root = std::env::current_dir()
            .map_err(|e| e.to_string())?
            .join(&config.source_root);
    }
    if let Some(locale) = &options.locale {
        config.indexing_locale.clone_from(locale);
    }
    if let Some(manifest) = manifest_override {
        config.manifest_path = Some(if manifest.is_absolute() {
            manifest.to_owned()
        } else {
            std::env::current_dir()
                .map_err(|e| e.to_string())?
                .join(manifest)
        });
    }
    for profile in &options.search_profiles {
        if !config.search_profiles.contains(profile) {
            config.search_profiles.push(profile.clone());
        }
    }
    if fresh && config.search_profiles.is_empty() && options.target.requires_embeddings() {
        config.search_profiles.push(SearchProfileId::new(
            atlas_embedding_contract::DEFAULT_SEARCH_PROFILE,
        ));
    }
    config.search_profiles.sort();
    Ok(config)
}

fn validate_locale(locale: &str) -> Result<(), ReferenceBuildError> {
    atlas_ingest::validate_locale(locale)
        .map_err(|error| ReferenceBuildError::InvalidInput(error.to_string()))
}

pub(crate) fn validate_effective(
    config: &RequestedReferenceConfig,
    batch_size: usize,
) -> Result<(), ReferenceBuildError> {
    validate_locale(&config.indexing_locale)?;
    for profile in &config.search_profiles {
        atlas_embedding_contract::search_profile(profile)
            .map_err(|e| ReferenceBuildError::InvalidInput(e.to_string()))?;
    }
    if batch_size == 0 && !config.search_profiles.is_empty() {
        return Err(ReferenceBuildError::InvalidInput(
            "Embedding batch size must be greater than zero.".into(),
        ));
    }
    Ok(())
}

fn persist_intent(
    workspace: &atlas_storage::Workspace,
    config: &RequestedReferenceConfig,
) -> Result<(), ReferenceBuildError> {
    let write = workspace
        .write(WORKSPACE_SCHEMA_VERSION)
        .map_err(|e| e.to_string())?;
    atlas_index::write_requested_reference_config(&write, config).map_err(|e| e.to_string())?;
    write.commit().map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resolve_configuration(
        paths: &ResolvedAtlasPaths,
        options: &SetupOptions,
    ) -> Result<RequestedReferenceConfig, ReferenceBuildError> {
        super::resolve_configuration(paths, options, None)
    }

    fn paths(root: &std::path::Path) -> ResolvedAtlasPaths {
        ResolvedAtlasPaths {
            mode: atlas_runtime::ResolvedPathMode::Global,
            repo_root: None,
            source_root: root.join("source"),
            managed_source_root: root.join("managed-source"),
            source_root_explicit: false,
            embedding_cache_root: root.join("models"),
            index_path: root.join("workspace.sqlite"),
        }
    }

    #[test]
    fn setup_uses_the_new_pin_without_changing_a_custom_source() {
        let dir = tempfile::tempdir().unwrap();
        let mut paths = paths(dir.path());
        let cache = dir.path().join("pf2e");
        paths.managed_source_root = cache.join("a".repeat(40));
        paths.source_root = paths.managed_source_root.clone();
        paths.source_root_explicit = false;
        let options = SetupOptions::default();
        let old = super::resolve_setup_configuration(&paths, &options)
            .unwrap()
            .source_root;

        paths.managed_source_root = cache.join("b".repeat(40));
        paths.source_root = paths.managed_source_root.clone();
        let check = SetupOptions {
            check: true,
            ..options.clone()
        };
        assert_eq!(
            super::resolve_setup_configuration(&paths, &check)
                .unwrap()
                .source_root,
            paths.managed_source_root
        );
        assert_eq!(
            resolve_configuration(&paths, &check).unwrap().source_root,
            old
        );
        assert_eq!(
            super::resolve_setup_configuration(&paths, &options)
                .unwrap()
                .source_root,
            paths.managed_source_root
        );

        let custom = dir.path().join("custom-source");
        paths.source_root = custom.clone();
        paths.source_root_explicit = true;
        super::resolve_setup_configuration(&paths, &options).unwrap();
        paths.source_root = paths.managed_source_root.clone();
        paths.source_root_explicit = false;
        assert_eq!(
            super::resolve_setup_configuration(&paths, &options)
                .unwrap()
                .source_root,
            custom
        );
    }

    #[test]
    fn requested_models_and_locale_survive_without_a_reference_build() {
        let directory = tempfile::tempdir().unwrap();
        let paths = paths(directory.path());
        let initial = resolve_configuration(
            &paths,
            &SetupOptions {
                locale: Some("fr".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            initial.search_profiles,
            vec![SearchProfileId::new("bge-base")]
        );
        assert!(atlas_runtime::open_workspace_index(&paths.index_path).is_err());
        let updated = resolve_configuration(
            &paths,
            &SetupOptions {
                search_profiles: vec![SearchProfileId::new("embeddinggemma")],
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(updated.indexing_locale, "fr");
        assert_eq!(
            updated.search_profiles,
            vec![
                SearchProfileId::new("bge-base"),
                SearchProfileId::new("embeddinggemma")
            ]
        );
        let lexical = resolve_configuration(
            &paths,
            &SetupOptions {
                target: atlas_runtime::ReferenceTarget::Records,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(lexical.search_profiles, updated.search_profiles);
    }

    #[test]
    fn stored_source_path_wins_over_defaults_but_explicit_override_wins() {
        let directory = tempfile::tempdir().unwrap();
        let mut paths = paths(directory.path());
        let initial = resolve_configuration(&paths, &SetupOptions::default()).unwrap();
        paths.source_root = directory.path().join("another-default");
        let unchanged = resolve_configuration(&paths, &SetupOptions::default()).unwrap();
        assert_eq!(unchanged.source_root, initial.source_root);
        paths.source_root_explicit = true;
        let updated = resolve_configuration(&paths, &SetupOptions::default()).unwrap();
        assert_eq!(updated.source_root, paths.source_root);
        paths.source_root_explicit = false;
        paths.source_root = initial.source_root;
        assert_eq!(
            resolve_configuration(&paths, &SetupOptions::default()).unwrap(),
            updated
        );
    }

    #[test]
    fn check_does_not_create_workspace_and_incompatible_files_do_not_fall_back() {
        let directory = tempfile::tempdir().unwrap();
        let paths = paths(directory.path());
        resolve_configuration(
            &paths,
            &SetupOptions {
                check: true,
                ..Default::default()
            },
        )
        .unwrap();
        assert!(!paths.index_path.exists());
        std::fs::write(&paths.index_path, b"invalid database").unwrap();
        assert!(matches!(
            resolve_configuration(&paths, &SetupOptions::default()),
            Err(ReferenceBuildError::Environment(_))
        ));
        assert_eq!(
            std::fs::read(&paths.index_path).unwrap(),
            b"invalid database"
        );
    }

    #[test]
    fn invalid_intent_does_not_replace_last_request_and_old_locales_are_repairable() {
        let dir = tempfile::tempdir().unwrap();
        let paths = paths(dir.path());
        let initial = SetupOptions::default();
        let mut saved = resolve_configuration(&paths, &initial).unwrap();
        for options in [
            SetupOptions {
                locale: Some("en_US".into()),
                ..initial.clone()
            },
            SetupOptions {
                locale: Some("fr".into()),
                embedding_batch_size: 0,
                target: atlas_runtime::ReferenceTarget::Records,
                ..initial.clone()
            },
        ] {
            assert!(matches!(
                resolve_configuration(&paths, &options),
                Err(ReferenceBuildError::InvalidInput(_))
            ));
            assert_eq!(resolve_configuration(&paths, &initial).unwrap(), saved);
        }
        let workspace = atlas_storage::Workspace::existing(&paths.index_path).unwrap();
        saved.indexing_locale = "en_US".into();
        persist_intent(&workspace, &saved).unwrap();
        assert!(matches!(
            resolve_configuration(&paths, &initial),
            Err(ReferenceBuildError::InvalidInput(_))
        ));
        let repaired = resolve_configuration(
            &paths,
            &SetupOptions {
                locale: Some("en-US".into()),
                ..initial.clone()
            },
        )
        .unwrap();
        assert_eq!(repaired.indexing_locale, "en-US");
        assert_eq!(resolve_configuration(&paths, &initial).unwrap(), repaired);
    }

    #[test]
    fn records_only_without_inherited_profiles_needs_no_batch() {
        let dir = tempfile::tempdir().unwrap();
        let paths = paths(dir.path());
        let options = SetupOptions {
            embedding_batch_size: 0,
            target: atlas_runtime::ReferenceTarget::Records,
            ..Default::default()
        };
        assert!(
            resolve_configuration(&paths, &options)
                .unwrap()
                .search_profiles
                .is_empty()
        );
    }
}
