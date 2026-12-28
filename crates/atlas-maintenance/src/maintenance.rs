use atlas_runtime::AtlasRuntime;

use crate::setup;
use crate::setup_clean;
use crate::setup_model::{SetupCleanOptions, SetupCleanReport, SetupOptions, SetupReport};

/// Setup and repair use the same resolved workspace as the caller.
pub struct AtlasMaintenance<'a> {
    pub(crate) runtime: &'a AtlasRuntime,
}

impl<'a> AtlasMaintenance<'a> {
    pub fn new(runtime: &'a AtlasRuntime) -> Self {
        Self { runtime }
    }

    pub fn ensure_setup(&self, options: SetupOptions) -> SetupReport {
        setup::ensure_setup(self.runtime.paths(), options)
    }

    pub fn staged_desktop_setup(
        &self,
        options: SetupOptions,
        stage: crate::DesktopSetupStage,
        on_publish: impl FnMut(crate::SetupPublication),
    ) -> SetupReport {
        setup::staged_desktop_setup(self.runtime.paths(), options, stage, on_publish)
    }

    pub fn desktop_setup_stage(&self) -> Option<crate::DesktopSetupStage> {
        setup::eligible_desktop_stage(self.runtime.paths()).ok()
    }

    pub fn desktop_reference_status(&self) -> Result<crate::DesktopReferenceStatus, String> {
        crate::desktop_reference::inspect(self.runtime.paths())
    }

    pub fn refresh_desktop_reference(
        &self,
        build_embeddings_locally: bool,
        offer: &str,
        models: Option<&crate::DesktopModelSelection>,
        on_complete: impl FnMut(crate::DesktopReferenceOutcome),
    ) -> SetupReport {
        setup::refresh_desktop_reference(
            self.runtime.paths(),
            SetupOptions {
                build_embeddings_locally,
                offline: crate::desktop_reference::fixture(self.runtime.paths()),
                ..Default::default()
            },
            offer,
            models,
            on_complete,
        )
    }

    pub fn set_desktop_search_default(
        &self,
        offer: &str,
        selection: &crate::DesktopModelSelection,
    ) -> Result<(), crate::DesktopRefreshError> {
        crate::desktop_reference::set_default(self.runtime, self.runtime.paths(), offer, selection)
    }

    #[cfg(debug_assertions)]
    pub fn holds_desktop_reference_fixture(&self) -> bool {
        crate::desktop_reference::fixture(self.runtime.paths())
            && self
                .runtime
                .paths()
                .managed_source_root
                .join(".hold-reference")
                .is_file()
    }

    pub fn clean_setup(&self, options: SetupCleanOptions) -> SetupCleanReport {
        setup_clean::clean_setup(self.runtime.paths(), options)
    }
}
