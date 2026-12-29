//! Bind a decision to the roster the caller is displaying. Only a review
//! that actually uses source facts needs a reference snapshot.
use crate::{AppServiceError, AppServiceResult, AtlasAppService, ReadExecutionContext};
use atlas_app_model::{AppErrorCode, AppRecoverableAction};
use atlas_local_state::{Encounter, EncounterWithParticipants};

pub struct EncounterReviewGuard {
    pub execution: ReadExecutionContext,
    pub expected_revision: Option<i64>,
    pub expected_artifact_generation: Option<String>,
}

impl Default for EncounterReviewGuard {
    fn default() -> Self {
        Self {
            execution: ReadExecutionContext::uncancellable(),
            expected_revision: None,
            expected_artifact_generation: None,
        }
    }
}

pub(super) fn check_saved(
    encounter: &Encounter,
    requested: &str,
    expected_revision: Option<i64>,
) -> AppServiceResult<()> {
    if let Some(expected) = expected_revision {
        if requested != encounter.encounter_key {
            return Err(AppServiceError::new(
                AppErrorCode::EncounterTurnConflict,
                "This review requires the current encounter key.",
            ));
        }
        super::difficulty::guard_revision(encounter, expected)?;
    }
    Ok(())
}

impl AtlasAppService {
    pub(super) fn with_encounter_review<S: Send + 'static, T: Send + 'static>(
        &self,
        encounter_ref: &str,
        guard: EncounterReviewGuard,
        load: impl FnOnce(
            &atlas_runtime::StateRead,
            &EncounterWithParticipants,
        ) -> AppServiceResult<(S, bool)>
        + Send
        + 'static,
        project: impl FnOnce(
            EncounterWithParticipants,
            S,
            Result<Option<&mut atlas_runtime::WorkspaceRead>, atlas_runtime::RuntimeError>,
        ) -> AppServiceResult<T>
        + Send
        + 'static,
    ) -> AppServiceResult<T> {
        let encounter_ref = encounter_ref.to_owned();
        let EncounterReviewGuard {
            execution,
            expected_revision,
            expected_artifact_generation,
        } = guard;
        self.with_saved_detail(
            &execution,
            atlas_runtime::AtlasRuntime::record_detail_read,
            move |state| {
                let snapshot = state
                    .local_state()?
                    .encounters()
                    .get_with_participants(&encounter_ref)?
                    .ok_or_else(|| super::projection::encounter_not_found(&encounter_ref))?;
                check_saved(&snapshot.encounter, &encounter_ref, expected_revision)?;
                let (saved, linked) = load(state, &snapshot)?;
                Ok(((snapshot, saved, linked), linked))
            },
            move |(snapshot, saved, linked), reference| {
                if linked && (expected_revision.is_some() || expected_artifact_generation.is_some())
                {
                    let actual = match &reference {
                        Ok(Some(session)) => Some(session.generation()?),
                        Ok(None) => None,
                        Err(error) if error.reference_unavailable() => None,
                        Err(error) => return Err(error.clone().into()),
                    };
                    if expected_artifact_generation != actual {
                        return Err(AppServiceError::artifact_generation_changed(
                            expected_artifact_generation.as_deref().unwrap_or(""),
                            actual.as_deref().unwrap_or(""),
                            AppRecoverableAction::ReloadRecord,
                        ));
                    }
                }
                project(snapshot, saved, reference)
            },
        )
    }
}

pub(super) fn subject<'a>(
    roster: &'a EncounterWithParticipants,
    key: &str,
) -> AppServiceResult<&'a atlas_local_state::EncounterParticipant> {
    roster
        .participants
        .iter()
        .find(|p| p.participant_key == key)
        .ok_or_else(|| {
            AppServiceError::new(
                AppErrorCode::EncounterParticipantNotFound,
                format!("Encounter participant `{key}` was not found"),
            )
        })
}
