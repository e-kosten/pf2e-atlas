//! Common event guards; domain preparation stays with each workflow and storage owns atomicity.
use crate::{AppServiceResult, AtlasAppService};
use atlas_local_state::{
    ConditionEventBoundary, EncounterEventReceipt, EncounterWithParticipants, LocalStateResult,
    PreparedConditionEvent,
};

/// Preserve persisted intent equality when a request field moves to the route.
pub(super) fn receipt_request(
    request: &impl serde::Serialize,
    target_field: &str,
    target: impl Into<serde_json::Value>,
) -> serde_json::Value {
    let mut value = serde_json::json!(request);
    value[target_field] = target.into();
    value
}

pub(super) fn execute(
    service: &AtlasAppService,
    encounter_ref: &str,
    request_id: &str,
    intent: &serde_json::Value,
    attempt: impl FnOnce(Target<'_>) -> AppServiceResult<EncounterEventReceipt>,
) -> AppServiceResult<atlas_app_model::EncounterMutationView> {
    execute_receipt(service, encounter_ref, request_id, intent, |key| {
        attempt(Target::Key(key))
    })
    .map(mutation)
}

/// Resolve a slug just once. A concurrent retry can commit while this attempt
/// prepares against a later snapshot, so preparation errors need a fresh lookup.
pub(super) fn execute_receipt(
    service: &AtlasAppService,
    encounter_ref: &str,
    request_id: &str,
    intent: &serde_json::Value,
    attempt: impl FnOnce(&str) -> AppServiceResult<EncounterEventReceipt>,
) -> AppServiceResult<EncounterEventReceipt> {
    let (key, receipt) = service.with_state(|session| {
        let store = session.local_state()?.encounters();
        let encounter = store
            .get(encounter_ref)?
            .ok_or_else(|| super::projection::encounter_not_found(encounter_ref))?;
        let receipt =
            store.condition_event_receipt(&encounter.encounter_key, request_id, intent)?;
        Ok((encounter.encounter_key, receipt))
    })?;
    if let Some(receipt) = receipt {
        return Ok(receipt);
    }
    #[cfg(test)]
    after_miss();
    match attempt(&key) {
        Ok(receipt) => Ok(receipt),
        Err(error) => service
            .with_state(|session| {
                Ok(session
                    .local_state()?
                    .encounters()
                    .condition_event_receipt(&key, request_id, intent)?)
            })?
            .ok_or(error),
    }
}

pub(super) enum Target<'a> {
    /// Previews may still address a slug. A command has already resolved its key.
    Reference(&'a str),
    Key(&'a str),
}

impl Target<'_> {
    pub(super) fn roster(
        self,
        store: &atlas_local_state::EncountersRead<'_>,
    ) -> AppServiceResult<EncounterWithParticipants> {
        let (Self::Reference(name) | Self::Key(name)) = self;
        store
            .get_with_participants(name)?
            .filter(|row| matches!(self, Self::Reference(_)) || row.encounter.encounter_key == name)
            .ok_or_else(|| super::projection::encounter_not_found(name))
    }

    pub(super) fn snapshot(
        self,
        service: &AtlasAppService,
        expected: i64,
    ) -> AppServiceResult<EncounterWithParticipants> {
        service.with_state(|session| {
            self.checked_roster(&session.local_state()?.encounters(), expected)
        })
    }

    pub(super) fn checked_roster(
        self,
        store: &atlas_local_state::EncountersRead<'_>,
        expected: i64,
    ) -> AppServiceResult<EncounterWithParticipants> {
        let snapshot = self.roster(store)?;
        if snapshot.encounter.revision != expected {
            return Err(atlas_local_state::LocalStateError::StaleEncounterRevision {
                encounter_key: snapshot.encounter.encounter_key,
                expected_revision: expected,
                actual_revision: snapshot.encounter.revision,
            }
            .into());
        }
        Ok(snapshot)
    }
}

pub(super) struct EncounterEvent<'a> {
    pub condition_sources: &'a [(
        &'a str,
        &'a super::rules::source_conditions::SourceConditions,
    )],
    pub encounter_key: &'a str,
    pub request_id: &'a str,
    pub intent: &'a serde_json::Value,
    pub expected_revision: i64,
    pub reference_revision: Option<u64>,
    pub participant_revision: Option<(&'a str, i64)>,
}
impl EncounterEvent<'_> {
    pub fn commit(
        self,
        service: &AtlasAppService,
        changes: PreparedConditionEvent,
    ) -> AppServiceResult<EncounterEventReceipt> {
        self.evaluate(
            service,
            ConditionEventBoundary {
                claims: &[],
                outgoing_boundary_key: None,
            },
            || Ok(changes),
        )
    }

    pub fn evaluate(
        self,
        service: &AtlasAppService,
        boundary: ConditionEventBoundary<'_>,
        evaluate: impl FnOnce() -> LocalStateResult<PreparedConditionEvent>,
    ) -> AppServiceResult<EncounterEventReceipt> {
        service.with_write(|session| self.evaluate_in(session, boundary, evaluate))
    }

    /// Source-free workflows may already be preparing inside a workspace write.
    pub fn evaluate_in(
        self,
        session: &atlas_runtime::WorkspaceWrite,
        boundary: ConditionEventBoundary<'_>,
        evaluate: impl FnOnce() -> LocalStateResult<PreparedConditionEvent>,
    ) -> AppServiceResult<EncounterEventReceipt> {
        let store = session.local_state()?.encounters();
        // Recover before source checks, even if reference data became unavailable.
        if let Some(receipt) =
            store.condition_event_receipt(self.encounter_key, self.request_id, self.intent)?
        {
            return Ok(receipt);
        }
        if let Some((key, expected_revision)) = self.participant_revision {
            let actual_revision = store
                .event_participant_revision(self.encounter_key, key)
                .map_err(|error| match error {
                    atlas_local_state::LocalStateError::EncounterNotFound(_) => {
                        super::projection::encounter_not_found(self.encounter_key)
                    }
                    other => other.into(),
                })?
                .ok_or_else(|| {
                    crate::AppServiceError::invalid_request("participant no longer exists")
                })?;
            if actual_revision != expected_revision {
                return Err(
                    atlas_local_state::LocalStateError::StaleParticipantRevision {
                        participant_key: key.into(),
                        expected_revision,
                        actual_revision,
                    }
                    .into(),
                );
            }
        }
        if let Some(revision) = self.reference_revision {
            session.require_reference_revision(revision)?;
        }
        // Storage checks the current revision/claims before invoking a callback or RNG.
        let receipt = store.apply_condition_event_with_claims(
            self.encounter_key,
            self.request_id,
            self.intent,
            self.expected_revision,
            boundary,
            evaluate,
        )?;
        super::hp_events::retire_stale_hp_decisions(
            session,
            self.encounter_key,
            if self.reference_revision.is_some() {
                self.condition_sources
            } else {
                &[]
            },
        )?;
        Ok(receipt)
    }
}

pub(super) fn mutation(receipt: EncounterEventReceipt) -> atlas_app_model::EncounterMutationView {
    atlas_app_model::EncounterMutationView {
        encounter_key: receipt.encounter_key,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_app_model::{AppErrorCode, CreateEncounterRequest};
    use std::cell::Cell;

    #[test]
    fn receipt_recheck_stays_bound_to_the_deleted_key_when_a_slug_is_reused() {
        let service = &crate::test_support::encounter_fixture_worker().worker;
        let create = || {
            service
                .create_encounter(CreateEncounterRequest {
                    tags: vec![],
                    name: "Reused".into(),
                    description: None,
                    note: None,
                })
                .unwrap()
                .encounter
        };
        let old = create();
        let intent = serde_json::json!({ "action": "test" });
        let result = execute(service, &old.slug, "edit", &intent, |target| {
            service.delete_encounter(&old.encounter_key)?;
            let replacement = create();
            assert_eq!(old.slug, replacement.slug);
            assert_ne!(old.encounter_key, replacement.encounter_key);
            let revision = service.encounter(&replacement.encounter_key)?.revision;
            EncounterEvent {
                encounter_key: &replacement.encounter_key,
                condition_sources: &[],
                request_id: "edit",
                intent: &intent,
                expected_revision: revision,
                reference_revision: None,
                participant_revision: None,
            }
            .commit(service, PreparedConditionEvent::default())?;
            let err = target.snapshot(service, revision).unwrap_err();
            Err(err)
        });
        assert_eq!(
            result.unwrap_err().into_app_error().code,
            AppErrorCode::EncounterNotFound
        );
    }

    #[test]
    fn a_matching_commit_recovers_after_reference_preparation_fails() {
        let service = &crate::test_support::encounter_fixture_worker().worker;
        let key = service
            .create_encounter(CreateEncounterRequest {
                tags: vec![],
                name: "Reference".into(),
                description: None,
                note: None,
            })
            .unwrap()
            .encounter
            .encounter_key;
        let intent = serde_json::json!({ "action": "test" });
        let replay = execute(service, &key, "ref", &intent, |_| {
            EncounterEvent {
                encounter_key: &key,
                condition_sources: &[],
                request_id: "ref",
                intent: &intent,
                expected_revision: service.encounter(&key)?.revision,
                reference_revision: None,
                participant_revision: None,
            }
            .commit(service, PreparedConditionEvent::default())?;
            Err(crate::AppServiceError::artifact_generation_changed(
                "before",
                "after",
                atlas_app_model::AppRecoverableAction::RefreshResults,
            ))
        })
        .unwrap();
        assert_eq!(replay.encounter_key, key);
    }

    #[test]
    fn replay_recovers_before_reference_checks_and_guards_precede_evaluation() {
        let fixture = crate::test_support::encounter_fixture_worker();
        let service = &fixture.worker;
        let key = service
            .create_encounter(CreateEncounterRequest {
                tags: vec![],
                name: "Event guards".into(),
                description: None,
                note: None,
            })
            .unwrap()
            .encounter
            .encounter_key;
        let revision = service.encounter(&key).unwrap().revision;
        let intent = serde_json::json!({ "action": "guard-test" });
        let evaluations = Cell::new(0);
        let event = |id, expected_revision, reference_revision| EncounterEvent {
            condition_sources: &[],
            encounter_key: &key,
            request_id: id,
            intent: &intent,
            expected_revision,
            reference_revision,
            participant_revision: None,
        };
        let boundary = || ConditionEventBoundary {
            claims: &[],
            outgoing_boundary_key: None,
        };
        let evaluate = || {
            evaluations.set(evaluations.get() + 1);
            Ok(PreparedConditionEvent::default())
        };
        event("once", revision, None)
            .evaluate(service, boundary(), evaluate)
            .unwrap();
        event("once", revision, Some(u64::MAX))
            .evaluate(service, boundary(), evaluate)
            .unwrap();
        assert_eq!(
            evaluations.get(),
            1,
            "replay must not evaluate again, even with unavailable reference facts"
        );
        assert_eq!(
            event("stale", i64::MIN, None)
                .evaluate(service, boundary(), evaluate)
                .unwrap_err()
                .app_error()
                .code,
            AppErrorCode::EncounterTurnConflict
        );
        assert_eq!(
            event(
                "source",
                service.encounter(&key).unwrap().revision,
                Some(u64::MAX)
            )
            .evaluate(service, boundary(), evaluate)
            .unwrap_err()
            .app_error()
            .code,
            AppErrorCode::ArtifactGenerationChanged
        );
        assert_eq!(
            evaluations.get(),
            1,
            "invalid state must not invoke evaluation or RNG"
        );
        let changed_intent = serde_json::json!({ "action": "different" });
        assert_eq!(
            EncounterEvent {
                condition_sources: &[],
                intent: &changed_intent,
                ..event("once", revision, None)
            }
            .evaluate(service, boundary(), evaluate)
            .unwrap_err()
            .app_error()
            .code,
            AppErrorCode::InvalidRequest
        );
        assert_eq!(evaluations.get(), 1);
    }
}

// A real competing transaction must commit after the initial snapshot is gone.
// A thread-local pause isolates the delayed caller from all other fixture workers.
#[cfg(test)]
thread_local! {
    static MISS: std::cell::RefCell<Option<(std::sync::mpsc::Sender<()>,std::sync::mpsc::Receiver<()>)>> = const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
fn after_miss() {
    if let Some((ready, resume)) = MISS.take() {
        ready.send(()).unwrap();
        resume.recv().unwrap();
    }
}

#[cfg(test)]
pub(super) fn during_miss<T: Send, U>(
    delayed: impl FnOnce() -> T + Send,
    concurrent: impl FnOnce() -> U,
) -> (T, U) {
    std::thread::scope(|scope| {
        let (ready, missed) = std::sync::mpsc::channel();
        let (release, resume) = std::sync::mpsc::channel();
        let caller = scope.spawn(move || {
            MISS.replace(Some((ready, resume)));
            delayed()
        });
        missed
            .recv()
            .expect("delayed command must reach its first receipt miss");
        let result = concurrent();
        release.send(()).unwrap();
        (caller.join().unwrap(), result)
    })
}
