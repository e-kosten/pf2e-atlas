use atlas_app_model::{
    AddEncounterInitiativeEntryRequest, AddEncounterManualParticipantRequest,
    AddEncounterParticipantConditionRequest, AdvanceEncounterTurnRequest, AdvanceEncounterTurnView,
    AppErrorCode, CreateEncounterRequest, DeleteEncounterView, EncounterCreateView,
    EncounterDetailView, EncounterIndexView, EncounterMutationView, EncounterTurnReviewView,
    ReorderEncounterParticipantRequest, SetEncounterTurnRequest,
    UpdateEncounterParticipantConditionRequest, UpdateEncounterParticipantEdit,
    UpdateEncounterRequest,
};
use atlas_local_state::{
    AddEncounterParticipant, Encounter, EncounterParticipantCondition, EncounterTurnReceipt,
    NewEncounter, ParticipantKind, ParticipantSide, ReorderEncounterParticipant,
    UpdateEncounter as LocalUpdateEncounter, UpdateEncounterParticipant, derive_slug,
};

use crate::error::{AppServiceError, AppServiceResult};
use crate::saved_edit::{SavedEditCheck, require_name};
use crate::service::AtlasAppService;

use super::conditions::{condition_catalog, modeled_condition_by_ref};
use super::hydration::{prepare_participant_records, resolve_record_ref};
use super::mechanics::effective_max;
use super::projection::{
    encounter_detail_view, encounter_not_found, encounter_summary, participant_side,
    participant_variant,
};
use super::timing::{turn_review, turn_update};
use super::turns::next_turn_after_removed;

pub(super) enum ParticipantEdit {
    Metadata(UpdateEncounterParticipantEdit),
    Hp(ParticipantHpEdit),
}

#[derive(Default)]
pub(super) struct ParticipantHpEdit {
    pub(super) current: Option<Option<i64>>,
    pub(super) maximum: Option<MaximumHpEdit>,
    pub(super) temporary: Option<i64>,
}

pub(super) enum MaximumHpEdit {
    Set(Option<i64>),
    Derive,
}

#[derive(Default)]
struct EncounterMetadataEdit {
    slug: Option<String>,
    name: Option<String>,
    description: Option<Option<String>>,
    note: Option<Option<String>>,
    archived: Option<bool>,
    round_duration_seconds: Option<i64>,
}

impl AtlasAppService {
    pub fn encounter_condition_definitions(
        &self,
    ) -> AppServiceResult<atlas_app_model::EncounterConditionCatalogView> {
        Ok(condition_catalog())
    }

    pub fn participant_encounter_condition_definitions(
        &self,
        encounter_ref: &str,
        participant_key: &str,
    ) -> AppServiceResult<atlas_app_model::EncounterConditionCatalogView> {
        let snapshot = self.with_state(|session| {
            session
                .local_state()?
                .encounters()
                .get_with_participants(encounter_ref)?
                .ok_or_else(|| encounter_not_found(encounter_ref))
        })?;
        let participant = snapshot
            .participants
            .iter()
            .find(|p| p.participant_key == participant_key)
            .ok_or_else(|| {
                AppServiceError::new(
                    AppErrorCode::EncounterParticipantNotFound,
                    "encounter participant was not found",
                )
            })?;
        let context = condition_subject_context(self, participant)?;
        let mut catalog = condition_catalog();
        catalog.conditions.retain_mut(|definition| {
            let Some(modeled) = modeled_condition_by_ref(&definition.condition_ref) else {
                return false;
            };
            match super::rules::condition_applicability(
                modeled,
                &context.participant,
                &context.facts,
                &context.source_conditions,
            ) {
                None => false,
                Some(eligibility) => {
                    definition.eligibility = eligibility;
                    true
                }
            }
        });
        Ok(catalog)
    }

    pub fn encounters(&self) -> AppServiceResult<EncounterIndexView> {
        self.with_state(move |session| {
            let store = session.local_state()?;
            let details = store
                .encounters()
                .list_with_participant_counts()?
                .into_iter()
                .map(|row| {
                    encounter_summary(
                        row.encounter,
                        row.participant_count,
                        row.current_turn_participant_name,
                    )
                })
                .collect();
            Ok(EncounterIndexView {
                encounters: details,
            })
        })
    }

    pub fn encounter_settings(
        &self,
        encounter_ref: &str,
    ) -> AppServiceResult<atlas_app_model::EncounterSettingsView> {
        self.with_state(|session| {
            let encounter = session
                .local_state()?
                .encounters()
                .get(encounter_ref)?
                .ok_or_else(|| encounter_not_found(encounter_ref))?;
            Ok(atlas_app_model::EncounterSettingsView {
                revision: encounter.revision,
                note: encounter.note,
                encounter: atlas_app_model::EncounterSettingsMetadataView {
                    encounter_key: encounter.encounter_key,
                    slug: encounter.slug,
                    name: encounter.name,
                    description: encounter.description,
                    archived: encounter.archived,
                    round_duration_seconds: encounter.round_duration_seconds,
                    created_at: encounter.created_at,
                    updated_at: encounter.updated_at,
                },
            })
        })
    }

    pub fn encounter(&self, encounter_ref: &str) -> AppServiceResult<EncounterDetailView> {
        self.encounter_with_reference(encounter_ref, Default::default())
    }

    /// Project temporary party inputs in the same read as the encounter roster and stats.
    pub fn encounter_with_reference(
        &self,
        encounter_ref: &str,
        overrides: atlas_app_model::EncounterDifficultyReferenceInput,
    ) -> AppServiceResult<EncounterDetailView> {
        self.encounter_projected(encounter_ref, overrides, super::EncounterReadDetail::Full)
    }

    pub fn encounter_projected(
        &self,
        encounter_ref: &str,
        overrides: atlas_app_model::EncounterDifficultyReferenceInput,
        scope: super::EncounterReadDetail,
    ) -> AppServiceResult<EncounterDetailView> {
        let encounter_ref = encounter_ref.to_owned();
        self.with_saved_detail(
            atlas_runtime::AtlasRuntime::record_detail_read,
            move |state| encounter_roster(state, &encounter_ref),
            move |mut detail, reference| {
                detail.encounter.difficulty_reference = super::difficulty::with_overrides(
                    detail.encounter.difficulty_reference,
                    overrides,
                )?;
                let reference_error = match reference {
                    Ok(Some(session)) => {
                        return encounter_detail_view(
                            session.retrieval_mut(),
                            detail.encounter,
                            detail.participants,
                            &scope,
                        );
                    }
                    Ok(None) => None,
                    Err(error) if error.reference_unavailable() => {
                        Some(crate::AppServiceError::from(error).into_app_error())
                    }
                    Err(error) => return Err(error.into()),
                };
                let mut view = super::projection::encounter_detail_from_records(
                    detail.encounter,
                    detail.participants,
                    None,
                    Default::default(),
                    Default::default(),
                    &scope,
                );
                if reference_error.is_some() {
                    clear_unavailable_budget(&mut view.difficulty);
                    for participant in &mut view.participants {
                        if participant
                            .record_key
                            .as_deref()
                            .is_some_and(|key| atlas_domain::RecordKey::parse(key).is_ok())
                        {
                            participant.status =
                                atlas_app_model::EncounterParticipantStatusView::Unchecked;
                        }
                    }
                }
                view.reference_error = reference_error;
                Ok(view)
            },
        )
    }

    pub fn create_encounter(
        &self,
        request: CreateEncounterRequest,
    ) -> AppServiceResult<EncounterCreateView> {
        self.with_write(move |session| {
            require_name(&request.name, "Encounter")?;
            let slug = derive_slug(&request.name);
            let encounter = session.local_state()?.encounters().create(NewEncounter {
                slug,
                name: request.name,
                description: request.description,
                note: request.note,
            })?;
            Ok(EncounterCreateView {
                encounter: encounter_summary(encounter, 0, None),
            })
        })
    }

    pub fn delete_encounter(&self, encounter_key: &str) -> AppServiceResult<DeleteEncounterView> {
        self.with_write(|session| {
            let slug = session
                .local_state()?
                .encounters()
                .delete(encounter_key)?
                .ok_or_else(|| encounter_not_found(encounter_key))?;
            Ok(DeleteEncounterView {
                encounter_key: encounter_key.to_owned(),
                slug,
                deleted: true,
            })
        })
    }

    pub fn edit_encounter_metadata(
        &self,
        encounter_ref: &str,
        name: Option<String>,
        description: Option<Option<String>>,
        note: Option<Option<String>>,
    ) -> AppServiceResult<EncounterMutationView> {
        self.save_encounter_metadata(encounter_ref, |_| {
            Ok(EncounterMetadataEdit {
                name,
                description,
                note,
                ..Default::default()
            })
        })
    }

    pub fn update_encounter(
        &self,
        encounter_ref: &str,
        request: UpdateEncounterRequest,
    ) -> AppServiceResult<EncounterMutationView> {
        self.save_encounter_metadata(encounter_ref, |current| {
            if current.encounter_key != encounter_ref {
                return Err(encounter_not_found(encounter_ref));
            }
            let mut check = SavedEditCheck::default();
            let slug = request
                .slug
                .map(|edit| check.value("slug", &current.slug, edit));
            let name = request
                .name
                .map(|edit| check.value("name", &current.name, edit));
            let description = request
                .description
                .map(|edit| check.value("description", &current.description, edit));
            let note = request
                .note
                .map(|edit| check.value("note", &current.note, edit));
            let archived = request
                .archived
                .map(|edit| check.value("archived", &current.archived, edit));
            let round_duration_seconds = request.round_duration_seconds.map(|edit| {
                check.value(
                    "round_duration_seconds",
                    &current.round_duration_seconds,
                    edit,
                )
            });
            check.finish()?;
            Ok(EncounterMetadataEdit {
                slug,
                name,
                description,
                note,
                archived,
                round_duration_seconds,
            })
        })
    }

    fn save_encounter_metadata(
        &self,
        encounter_ref: &str,
        edit: impl FnOnce(&Encounter) -> AppServiceResult<EncounterMetadataEdit>,
    ) -> AppServiceResult<EncounterMutationView> {
        self.with_write(|session| {
            let encounters = session.local_state()?.encounters();
            let current = encounters
                .get(encounter_ref)?
                .ok_or_else(|| encounter_not_found(encounter_ref))?;
            let edit = edit(&current)?;
            if let Some(name) = &edit.name {
                require_name(name, "Encounter")?;
            }
            let round_duration_seconds = edit
                .round_duration_seconds
                .filter(|&seconds| seconds != current.round_duration_seconds);
            if let Some(seconds) = round_duration_seconds {
                let snapshot = encounters
                    .get_with_participants(&current.encounter_key)?
                    .ok_or_else(|| encounter_not_found(encounter_ref))?;
                super::timing::validate_round_clock(&snapshot, seconds)?;
            }
            let changed = round_duration_seconds.is_some()
                || edit.slug.as_ref().is_some_and(|slug| slug != &current.slug)
                || edit.name.as_ref().is_some_and(|name| name != &current.name)
                || edit
                    .description
                    .as_ref()
                    .is_some_and(|description| description != &current.description)
                || edit.note.as_ref().is_some_and(|note| note != &current.note)
                || edit.archived.is_some_and(|value| value != current.archived);
            if changed {
                encounters
                    .update(LocalUpdateEncounter {
                        encounter_key: current.encounter_key.clone(),
                        round_duration_seconds,
                        slug: edit.slug.unwrap_or(current.slug),
                        name: edit.name.unwrap_or(current.name),
                        description: edit.description.unwrap_or(current.description),
                        note: edit.note.unwrap_or(current.note),
                        archived: edit.archived.unwrap_or(current.archived),
                    })?
                    .ok_or_else(|| encounter_not_found(encounter_ref))?;
            }
            Ok(EncounterMutationView {
                encounter_key: current.encounter_key,
            })
        })
    }

    pub fn add_encounter_manual_participant(
        &self,
        encounter_ref: &str,
        request: AddEncounterManualParticipantRequest,
    ) -> AppServiceResult<EncounterMutationView> {
        self.with_write(move |session| {
            let receipt = encounter_receipt(&session.local_state()?.encounters(), encounter_ref)?;
            session.local_state()?.encounters().add_participant(
                &receipt.encounter_key,
                AddEncounterParticipant {
                    level_override: None,
                    spell_resources: Vec::new(),
                    participant_variant: atlas_local_state::ParticipantVariant::Normal,
                    variant_origin: atlas_local_state::ParticipantVariantOrigin::Explicit,
                    hp_origin: atlas_local_state::ParticipantHpOrigin::Explicit,
                    record_key: None,
                    participant_kind: ParticipantKind::Pc,
                    display_name: request.display_name,
                    record_title_snapshot: None,
                    record_kind_snapshot: None,
                    side: ParticipantSide::Pc,
                    initiative: request.initiative,
                    max_hp: request.max_hp,
                    current_hp: request.current_hp.or(request.max_hp),
                    temporary_hp: 0,
                    note: None,
                },
            )?;
            Ok(receipt)
        })
    }

    pub fn add_encounter_initiative_entry(
        &self,
        encounter_ref: &str,
        request: AddEncounterInitiativeEntryRequest,
    ) -> AppServiceResult<EncounterMutationView> {
        if request.display_name.trim().is_empty() {
            return Err(AppServiceError::invalid_request(
                "Enter a custom turn name.",
            ));
        }
        self.with_write(move |session| {
            let encounters = session.local_state()?.encounters();
            let receipt = encounters.add_initiative_entry_once(
                encounter_ref,
                request.expected_revision,
                &request.request_id,
                AddEncounterParticipant {
                    level_override: None,
                    spell_resources: Vec::new(),
                    participant_variant: atlas_local_state::ParticipantVariant::Normal,
                    variant_origin: atlas_local_state::ParticipantVariantOrigin::Explicit,
                    hp_origin: atlas_local_state::ParticipantHpOrigin::Explicit,
                    record_key: None,
                    participant_kind: ParticipantKind::InitiativeEntry,
                    display_name: request.display_name,
                    record_title_snapshot: None,
                    record_kind_snapshot: None,
                    side: ParticipantSide::Neutral,
                    initiative: Some(request.initiative),
                    max_hp: None,
                    current_hp: None,
                    temporary_hp: 0,
                    note: request.note,
                },
            )?;
            Ok(super::event_execution::mutation(receipt))
        })
    }

    pub fn update_encounter_participant(
        &self,
        encounter_ref: &str,
        participant_key: &str,
        request: UpdateEncounterParticipantEdit,
    ) -> AppServiceResult<EncounterMutationView> {
        self.edit_encounter_participant(
            encounter_ref,
            participant_key,
            request.expected_revision,
            || Ok(ParticipantEdit::Metadata(request)),
        )
    }

    pub(super) fn edit_encounter_participant(
        &self,
        encounter_ref: &str,
        participant_key: &str,
        expected_revision: i64,
        prepare: impl FnOnce() -> AppServiceResult<ParticipantEdit>,
    ) -> AppServiceResult<EncounterMutationView> {
        let detail = self.with_state(|session| {
            session
                .local_state()?
                .encounters()
                .get_with_participants(encounter_ref)?
                .ok_or_else(|| encounter_not_found(encounter_ref))
        })?;
        let mut reference_revision = None;
        let existing = detail
            .participants
            .iter()
            .find(|participant| participant.participant_key == participant_key)
            .cloned()
            .ok_or_else(|| {
                AppServiceError::new(
                    AppErrorCode::EncounterParticipantNotFound,
                    format!(
                        "encounter participant `{}` was not found in encounter `{encounter_ref}`",
                        participant_key
                    ),
                )
            })?;
        if expected_revision != existing.revision {
            return Err(
                atlas_local_state::LocalStateError::StaleParticipantRevision {
                    participant_key: participant_key.into(),
                    expected_revision,
                    actual_revision: existing.revision,
                }
                .into(),
            );
        }
        let (metadata, hp) = match prepare()? {
            ParticipantEdit::Metadata(edit) => (edit, ParticipantHpEdit::default()),
            ParticipantEdit::Hp(edit) => (UpdateEncounterParticipantEdit::default(), edit),
        };
        if existing.participant_kind == ParticipantKind::InitiativeEntry
            && metadata
                .display_name
                .as_deref()
                .is_some_and(|name| name.trim().is_empty())
        {
            return Err(AppServiceError::invalid_request(
                "Enter a custom turn name.",
            ));
        }
        if existing.participant_kind == ParticipantKind::InitiativeEntry
            && (metadata.initiative == Some(None)
                || metadata.side.is_some()
                || metadata.participant_variant.is_some()
                || metadata.defeated.is_some()
                || metadata.hazard_disabled.is_some()
                || hp.current.is_some()
                || hp.maximum.is_some()
                || hp.temporary.is_some())
        {
            return Err(AppServiceError::invalid_request(
                "Custom turns require an initiative value and have no actor settings.",
            ));
        }
        let new_variant = metadata
            .participant_variant
            .map(participant_variant)
            .unwrap_or(existing.participant_variant);
        let variant_edited = metadata.participant_variant.is_some();
        let creature = existing.participant_kind == ParticipantKind::Creature;
        if variant_edited
            && !creature
            && new_variant != atlas_local_state::ParticipantVariant::Normal
        {
            return Err(AppServiceError::invalid_request(
                "Elite and Weak adjustments apply only to creatures.",
            ));
        }
        let current_edited = hp.current.is_some();
        let defeated = metadata.defeated.unwrap_or(existing.defeated);
        let hazard_disabled = metadata.hazard_disabled.unwrap_or(existing.hazard_disabled);
        if hazard_disabled && existing.participant_kind != ParticipantKind::Hazard {
            return Err(AppServiceError::invalid_request(
                "Only hazards can be disabled.",
            ));
        }
        if defeated && existing.participant_kind == ParticipantKind::Hazard {
            return Err(AppServiceError::invalid_request(
                "Hazards use Disabled instead of Defeated.",
            ));
        }
        let mut max_hp = existing.max_hp;
        let mut current_hp = hp.current.unwrap_or(existing.current_hp);
        let mut hp_origin = existing.hp_origin;
        if let Some(MaximumHpEdit::Set(value)) = hp.maximum {
            max_hp = value;
            hp_origin = atlas_local_state::ParticipantHpOrigin::Explicit;
        } else if matches!(hp.maximum, Some(MaximumHpEdit::Derive))
            || (variant_edited
                && creature
                && hp_origin != atlas_local_state::ParticipantHpOrigin::Explicit)
        {
            let saved = existing.clone();
            let encounter_key = detail.encounter.encounter_key.clone();
            let expected_encounter_revision = detail.encounter.revision;
            let (records, revision) = self.with_workspace(
                &crate::ReadExecutionContext::uncancellable(),
                move |session| {
                    let coherent = session
                        .local_state()?
                        .encounters()
                        .get(&encounter_key)?
                        .ok_or_else(|| encounter_not_found(&encounter_key))?;
                    if coherent.revision != expected_encounter_revision {
                        return Err(atlas_local_state::LocalStateError::StaleEncounterRevision {
                            encounter_key: coherent.encounter_key,
                            expected_revision: expected_encounter_revision,
                            actual_revision: coherent.revision,
                        }
                        .into());
                    }
                    let (_, records) = prepare_participant_records(
                        session.retrieval_mut(),
                        std::slice::from_ref(&saved),
                    )?;
                    Ok((records, session.reference_revision()?))
                },
            )?;
            reference_revision = Some(revision);
            let record = existing
                .record_key
                .as_ref()
                .and_then(|key| records.get(key));
            let derived = record.and_then(|r| effective_max(&r.detail.source, Some(new_variant)));
            let sources = super::hydration::participant_source_conditions(&existing, &records);
            let capacity = |participant: &atlas_local_state::EncounterParticipant| {
                let level = record
                    .and_then(|record| {
                        let baseline = record.arithmetic_baseline.as_ref()?;
                        super::rules::effective_participant_level(
                            participant,
                            baseline.level.as_ref(),
                            record.adjustment_applicable,
                        )
                    })
                    .as_ref()
                    .and_then(serde_json::Number::as_i64);
                super::rules::effective_hp_maximum(participant, &sources, level)
            };
            let old_capacity = capacity(&existing);
            let mut adjusted = existing.clone();
            adjusted.max_hp = derived;
            adjusted.participant_variant = new_variant;
            if variant_edited {
                adjusted.variant_origin = atlas_local_state::ParticipantVariantOrigin::Explicit;
            }
            let new_capacity = capacity(&adjusted);
            max_hp = derived;
            let untouched_full = hp_origin
                == atlas_local_state::ParticipantHpOrigin::DerivedPristine
                && !current_edited
                && old_capacity
                    .is_some_and(|capacity| capacity >= 0 && Some(capacity) == existing.current_hp);
            if !current_edited
                && let (Some(old), Some(current), Some(new)) =
                    (old_capacity, existing.current_hp, new_capacity)
                && current >= 0
                && current <= old
            {
                current_hp = Some(new.saturating_sub(old - current).max(0));
            }
            hp_origin = if derived.is_none() {
                atlas_local_state::ParticipantHpOrigin::Unknown
            } else if untouched_full && new_capacity.is_some() {
                atlas_local_state::ParticipantHpOrigin::DerivedPristine
            } else {
                atlas_local_state::ParticipantHpOrigin::DerivedEdited
            };
        }
        if current_edited && hp_origin == atlas_local_state::ParticipantHpOrigin::DerivedPristine {
            hp_origin = atlas_local_state::ParticipantHpOrigin::DerivedEdited;
        }
        self.with_write(move |session| {
            if let Some(revision) = reference_revision {
                session.require_reference_revision(revision)?;
            }
            let current = session
                .local_state()?
                .encounters()
                .get_with_participants(&detail.encounter.encounter_key)?
                .ok_or_else(|| encounter_not_found(&detail.encounter.encounter_key))?;
            if let Some(participant) = current
                .participants
                .iter()
                .find(|participant| participant.participant_key == participant_key)
                && participant.revision != expected_revision
            {
                return Err(
                    atlas_local_state::LocalStateError::StaleParticipantRevision {
                        participant_key: participant.participant_key.clone(),
                        expected_revision,
                        actual_revision: participant.revision,
                    }
                    .into(),
                );
            }
            let current = current.encounter;
            if current.revision != detail.encounter.revision {
                return Err(atlas_local_state::LocalStateError::StaleEncounterRevision {
                    encounter_key: current.encounter_key,
                    expected_revision: detail.encounter.revision,
                    actual_revision: current.revision,
                }
                .into());
            }
            session
                .local_state()?
                .encounters()
                .update_participant(UpdateEncounterParticipant {
                    expected_revision,
                    participant_key: participant_key.to_owned(),
                    display_name: metadata.display_name.unwrap_or(existing.display_name),
                    side: metadata.side.map(participant_side).unwrap_or(existing.side),
                    participant_variant: new_variant,
                    hp_origin,
                    variant_origin: if variant_edited {
                        atlas_local_state::ParticipantVariantOrigin::Explicit
                    } else {
                        existing.variant_origin
                    },
                    initiative: metadata.initiative.unwrap_or(existing.initiative),
                    max_hp,
                    current_hp,
                    temporary_hp: hp.temporary.unwrap_or(existing.temporary_hp),
                    defeated,
                    hazard_disabled,
                    hidden: metadata.hidden.unwrap_or(existing.hidden),
                    note: metadata.note.unwrap_or(existing.note),
                })?
                .ok_or_else(|| {
                    AppServiceError::new(
                        AppErrorCode::EncounterParticipantNotFound,
                        format!("encounter participant `{}` was not found", participant_key),
                    )
                })?;
            super::hp_events::retire_stale_hp_decisions(
                session,
                &detail.encounter.encounter_key,
                &[],
            )?;
            Ok(EncounterMutationView {
                encounter_key: detail.encounter.encounter_key,
            })
        })
    }

    pub fn reorder_encounter_participant(
        &self,
        encounter_ref: &str,
        request: ReorderEncounterParticipantRequest,
    ) -> AppServiceResult<EncounterMutationView> {
        self.with_write(move |session| {
            let receipt = encounter_receipt(&session.local_state()?.encounters(), encounter_ref)?;
            ensure_participant_in_encounter(
                &session.local_state()?.encounters(),
                &receipt.encounter_key,
                &request.participant_key,
            )?;
            ensure_participant_in_encounter(
                &session.local_state()?.encounters(),
                &receipt.encounter_key,
                &request.target_participant_key,
            )?;
            session
                .local_state()?
                .encounters()
                .reorder_participant(ReorderEncounterParticipant {
                    participant_key: request.participant_key,
                    target_participant_key: request.target_participant_key,
                    placement: request.placement,
                })?
                .ok_or_else(|| encounter_not_found(encounter_ref))?;
            Ok(receipt)
        })
    }

    pub fn remove_encounter_participant(
        &self,
        encounter_ref: &str,
        participant_key: &str,
    ) -> AppServiceResult<EncounterMutationView> {
        self.with_write(move |session| {
        let store = session.local_state()?;
        let encounter = store.encounters().remove_participant_and_select_turn(
            encounter_ref, participant_key, |snapshot| {
                if snapshot.encounter.current_turn_participant_key.as_deref() == Some(participant_key) {
                    next_turn_after_removed(&snapshot.participants, participant_key, snapshot.encounter.round_number)
                } else {
                    None
                }
            },
        )?.ok_or_else(|| AppServiceError::new(
            AppErrorCode::EncounterParticipantNotFound,
            format!("encounter participant `{participant_key}` was not found in encounter `{encounter_ref}`"),
        ))?;
        Ok(EncounterMutationView {
            encounter_key: encounter.encounter_key,
        })

        })
    }

    pub fn add_encounter_participant_condition(
        &self,
        encounter_ref: &str,
        participant_key: &str,
        request: AddEncounterParticipantConditionRequest,
    ) -> AppServiceResult<EncounterMutationView> {
        self.commit_condition_add(encounter_ref, participant_key, request)
    }
    pub fn update_encounter_participant_condition(
        &self,
        encounter_ref: &str,
        participant_key: &str,
        condition_id: i64,
        request: UpdateEncounterParticipantConditionRequest,
    ) -> AppServiceResult<EncounterMutationView> {
        self.commit_condition_update(encounter_ref, participant_key, condition_id, request)
    }
    pub fn remove_encounter_participant_condition(
        &self,
        encounter_ref: &str,
        participant_key: &str,
        condition_id: i64,
        request: atlas_app_model::RemoveEncounterParticipantConditionRequest,
    ) -> AppServiceResult<EncounterMutationView> {
        self.commit_condition_remove(encounter_ref, participant_key, condition_id, request)
    }

    pub fn set_encounter_turn(
        &self,
        encounter_ref: &str,
        request: SetEncounterTurnRequest,
    ) -> AppServiceResult<EncounterMutationView> {
        self.with_write(move |session| {
            let store = session.local_state()?;
            let encounter = store
                .encounters()
                .advance_turn(encounter_ref, |snapshot| {
                    atlas_local_state::EncounterTurnState {
                        participant_key: Some(request.participant_key),
                        round_number: snapshot.encounter.round_number,
                    }
                })?
                .ok_or_else(|| encounter_not_found(encounter_ref))?;
            Ok(EncounterMutationView {
                encounter_key: encounter.encounter_key,
            })
        })
    }
    pub fn encounter_turn_review(
        &self,
        encounter_ref: &str,
    ) -> AppServiceResult<EncounterTurnReviewView> {
        self.with_state(move |session| {
            let snapshot = session
                .local_state()?
                .encounters()
                .get_with_participants(encounter_ref)?
                .ok_or_else(|| encounter_not_found(encounter_ref))?;
            let mut view = turn_review(&snapshot);
            let boundaries = super::outgoing_turns::latest_reviews(
                &session.local_state()?.encounters(),
                &snapshot.encounter.encounter_key,
            )?;
            view.outgoing = boundaries.outgoing;
            view.incoming = boundaries.incoming;
            Ok(view)
        })
    }

    pub fn advance_encounter_turn(
        &self,
        encounter_ref: &str,
        request: AdvanceEncounterTurnRequest,
    ) -> AppServiceResult<AdvanceEncounterTurnView> {
        self.advance_encounter_turn_impl(
            encounter_ref,
            request,
            #[cfg(test)]
            || {},
        )
    }

    pub(super) fn advance_encounter_turn_impl(
        &self,
        encounter_ref: &str,
        request: AdvanceEncounterTurnRequest,
        #[cfg(test)] after_receipt_miss: impl FnOnce(),
    ) -> AppServiceResult<AdvanceEncounterTurnView> {
        if request.expected_revision < 0 {
            return Err(AppServiceError::invalid_request(
                "expected revision must be nonnegative",
            ));
        }
        let intent = serde_json::to_value(&request)
            .map_err(|error| AppServiceError::invalid_request(error.to_string()))?;
        let (encounter_key, receipt) = self.with_state(|session| {
            let store = session.local_state()?.encounters();
            let encounter = store
                .get(encounter_ref)?
                .ok_or_else(|| encounter_not_found(encounter_ref))?;
            let receipt = store.advance_turn_receipt(
                &encounter.encounter_key,
                &request.request_id,
                &intent,
            )?;
            Ok((encounter.encounter_key, receipt))
        })?;

        let receipt = if let Some(receipt) = receipt {
            receipt
        } else {
            #[cfg(test)]
            after_receipt_miss();
            match self.try_advance_turn(&encounter_key, &request, &intent) {
                Ok(receipt) => receipt,
                Err(error) => self
                    .with_state(|session| {
                        Ok(session.local_state()?.encounters().advance_turn_receipt(
                            &encounter_key,
                            &request.request_id,
                            &intent,
                        )?)
                    })?
                    .ok_or(error)?,
            }
        };
        Ok(AdvanceEncounterTurnView {
            encounter_key: receipt.encounter_key,
            boundary_key: receipt.boundary_key,
        })
    }
    fn try_advance_turn(
        &self,
        encounter_key: &str,
        request: &AdvanceEncounterTurnRequest,
        intent: &serde_json::Value,
    ) -> AppServiceResult<EncounterTurnReceipt> {
        let snapshot =
            super::event_execution::snapshot(self, encounter_key, request.expected_revision)?;
        if snapshot.encounter.encounter_key != encounter_key {
            return Err(encounter_not_found(encounter_key));
        }
        let next = super::turns::next_turn(&snapshot);
        let super::ability_state::PreparedTurnSources {
            conditions: source_conditions,
            ability_refresh,
            reference_revision,
        } = super::ability_state::prepare_turn_sources(
            self,
            &snapshot,
            next.participant_key.as_deref(),
        )?;
        self.with_write(|session| {
            // A concurrent matching request still recovers before the source guard.
            let store = session.local_state()?.encounters();
            if let Some(receipt) =
                store.advance_turn_receipt(encounter_key, &request.request_id, intent)?
            {
                return Ok(receipt);
            }
            if let Some(revision) = reference_revision {
                session.require_reference_revision(revision)?;
            }
            store
                .advance_turn_once(
                    encounter_key,
                    &request.request_id,
                    intent,
                    request.expected_revision,
                    |snapshot| {
                        let mut update = turn_update(snapshot);
                        if let Some(participant) = snapshot.participants.iter().find(|p| {
                            Some(&p.participant_key) == update.turn.participant_key.as_ref()
                        }) {
                            let (start, claims) = super::turn_resources::prepare_start(
                                participant,
                                update.turn.round_number,
                                &request.request_id,
                                false,
                                &source_conditions,
                            )
                            .map_err(|error| {
                                atlas_local_state::LocalStateError::InvalidConditionEvent(
                                    error.into_app_error().message,
                                )
                            })?;
                            update.start_event = start;
                            update.start_claims = claims;
                        }
                        if !ability_refresh.is_empty() {
                            update
                                .start_event
                                .get_or_insert_with(Default::default)
                                .ability_states
                                .extend(ability_refresh.clone());
                        }
                        if snapshot.encounter.current_turn_participant_key
                            != update.turn.participant_key
                            && let Some(mut closed) = snapshot
                                .participants
                                .iter()
                                .find(|p| {
                                    Some(&p.participant_key)
                                        == snapshot.encounter.current_turn_participant_key.as_ref()
                                })
                                .and_then(|p| p.turn_resources.clone())
                        {
                            closed.actions_open = false;
                            closed.regular_remaining = 0;
                            closed.extra_remaining = 0;
                            update
                                .start_event
                                .get_or_insert_with(Default::default)
                                .turn_resources
                                .push(closed);
                        }
                        Ok((update, !turn_review(snapshot).reminders.is_empty()))
                    },
                )?
                .ok_or_else(|| encounter_not_found(encounter_key))
        })
    }
}

pub(super) fn condition_in_snapshot(
    detail: &atlas_local_state::EncounterWithParticipants,
    participant_key: &str,
    condition_id: i64,
) -> AppServiceResult<EncounterParticipantCondition> {
    detail
        .participants
        .iter()
        .find(|participant| participant.participant_key == participant_key)
        .ok_or_else(|| {
            AppServiceError::new(
                AppErrorCode::EncounterParticipantNotFound,
                format!("encounter participant `{participant_key}` was not found"),
            )
        })?
        .conditions
        .iter()
        .find(|condition| condition.condition_id == condition_id)
        .cloned()
        .ok_or_else(|| {
            AppServiceError::new(
                AppErrorCode::EncounterParticipantNotFound,
                format!(
                    "encounter participant condition `{condition_id}` was not found for participant `{participant_key}`"
                ),
            )
        })
}

pub(super) struct ConditionInput {
    pub(super) key: Option<String>,
    pub(super) name: String,
}

pub(super) fn prepare_condition_input(
    service: &AtlasAppService,
    condition_ref: Option<String>,
    name: Option<String>,
) -> AppServiceResult<(ConditionInput, Option<u64>)> {
    if let Some(condition_ref) = condition_ref {
        if let Some(condition) = modeled_condition_by_ref(&condition_ref) {
            return Ok((
                ConditionInput {
                    key: Some(condition.condition_ref.to_string()),
                    name: condition.name.to_string(),
                },
                None,
            ));
        }
        let (record, revision) = service.with_workspace(
            &crate::ReadExecutionContext::uncancellable(),
            move |session| {
                let record = resolve_record_ref(session.retrieval_mut(), &condition_ref)?;
                Ok((record, session.reference_revision()?))
            },
        )?;
        if record.summary.source_type.as_value().map(String::as_str) != Some("condition") {
            return Err(AppServiceError::invalid_request(
                "encounter conditions must resolve to condition records",
            ));
        }
        return Ok((
            ConditionInput {
                key: Some(record.summary.key.to_string()),
                name: record
                    .summary
                    .name
                    .as_value()
                    .cloned()
                    .unwrap_or_else(|| record.summary.key.to_string()),
            },
            Some(revision),
        ));
    }

    let name = name.unwrap_or_default().trim().to_string();
    if name.is_empty() {
        return Err(AppServiceError::invalid_request(
            "condition name must not be empty",
        ));
    }
    Ok((ConditionInput { key: None, name }, None))
}

fn ensure_participant_in_encounter(
    encounters: &atlas_local_state::EncountersRead<'_>,
    encounter_ref: &str,
    participant_key: &str,
) -> AppServiceResult<()> {
    let detail = encounters
        .get_with_participants(encounter_ref)?
        .ok_or_else(|| encounter_not_found(encounter_ref))?;
    if detail
        .participants
        .iter()
        .any(|participant| participant.participant_key == participant_key)
    {
        Ok(())
    } else {
        Err(AppServiceError::new(
            AppErrorCode::EncounterParticipantNotFound,
            format!(
                "encounter participant `{participant_key}` was not found in encounter `{encounter_ref}`"
            ),
        ))
    }
}

pub(super) fn encounter_receipt(
    encounters: &atlas_local_state::EncountersRead<'_>,
    encounter_ref: &str,
) -> AppServiceResult<EncounterMutationView> {
    let encounter = encounters
        .get(encounter_ref)?
        .ok_or_else(|| encounter_not_found(encounter_ref))?;
    Ok(EncounterMutationView {
        encounter_key: encounter.encounter_key,
    })
}

pub(super) fn condition_scope_input(
    value: atlas_app_model::ConditionScopeView,
    snapshot: &atlas_local_state::EncounterWithParticipants,
) -> AppServiceResult<atlas_local_state::ConditionScope> {
    match value {
        atlas_app_model::ConditionScopeView::Everyone => {
            Ok(atlas_local_state::ConditionScope::Everyone)
        }
        atlas_app_model::ConditionScopeView::SelectedParticipants {
            mut participant_keys,
        } => {
            participant_keys.sort();
            participant_keys.dedup();
            if participant_keys.is_empty() {
                return Err(AppServiceError::invalid_request(
                    "select at least one participant",
                ));
            }
            for key in &participant_keys {
                if !snapshot.participants.iter().any(|p| {
                    &p.participant_key == key
                        && p.participant_kind != ParticipantKind::InitiativeEntry
                }) {
                    return Err(AppServiceError::invalid_request(
                        "selected participant must belong to this encounter",
                    ));
                }
            }
            Ok(atlas_local_state::ConditionScope::SelectedParticipants { participant_keys })
        }
    }
}

pub(super) fn condition_extra_action_input(
    value: atlas_app_model::ConditionExtraActionView,
) -> AppServiceResult<atlas_local_state::ConditionExtraAction> {
    use atlas_app_model::{ConditionActionView as A, ConditionExtraActionView as View};
    use atlas_local_state::{ConditionAction as L, ConditionExtraAction as Local};
    Ok(match value {
        View::Unspecified => Local::Unspecified,
        View::Unrestricted => Local::Unrestricted,
        View::Restricted { actions, guidance } => {
            let guidance = guidance
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty());
            if actions.is_empty() && guidance.is_none() {
                return Err(AppServiceError::invalid_request(
                    "restricted extra action requires an action or guidance",
                ));
            }
            Local::Restricted {
                actions: actions
                    .into_iter()
                    .map(|a| match a {
                        A::Stride => L::Stride,
                        A::Strike => L::Strike,
                        A::Step => L::Step,
                        A::Leap => L::Leap,
                        A::Stand => L::Stand,
                        A::Interact => L::Interact,
                        A::CastSpell => L::CastSpell,
                        A::Sustain => L::Sustain,
                        A::Escape => L::Escape,
                        A::Crawl => L::Crawl,
                        A::Fly => L::Fly,
                        A::Swim => L::Swim,
                        A::Climb => L::Climb,
                        A::Burrow => L::Burrow,
                    })
                    .collect(),
                guidance,
            }
        }
    })
}

pub(super) struct ConditionSubjectContext {
    pub(super) source_conditions: super::rules::source_conditions::SourceConditions,
    pub(super) participant: atlas_local_state::EncounterParticipant,
    pub(super) facts: super::rules::ConditionApplicabilityFacts,
    pub(super) reference_revision: Option<u64>,
    pub(super) level: Option<i64>,
    pub(super) fortitude: Option<i64>,
}

impl ConditionSubjectContext {
    /// Facts available from saved encounter state, without a reference read or guard.
    pub(super) fn from_saved(participant: &atlas_local_state::EncounterParticipant) -> Self {
        Self {
            source_conditions: Default::default(),
            participant: participant.clone(),
            facts: Default::default(),
            reference_revision: None,
            level: participant.level_override,
            fortitude: None,
        }
    }
}

pub(super) fn condition_subject_context(
    service: &AtlasAppService,
    participant: &atlas_local_state::EncounterParticipant,
) -> AppServiceResult<ConditionSubjectContext> {
    if participant.record_key.is_none() {
        return Ok(ConditionSubjectContext::from_saved(participant));
    }
    let participant = participant.clone();
    service.with_workspace(
        &crate::ReadExecutionContext::uncancellable(),
        move |session| {
            let retrieval = session.retrieval_mut();
            let key = participant
                .record_key
                .as_deref()
                .and_then(|key| atlas_domain::RecordKey::parse(key).ok());
            let detail = key
                .as_ref()
                .map(|key| {
                    retrieval.get_record(atlas_search::GetRecordRequest {
                        record_key: key,
                        selected_content: &[],
                    })
                })
                .transpose()?
                .flatten();
            let facts = detail
                .as_ref()
                .map(|detail| {
                    super::rules::source_applicability(
                        &detail.source,
                        participant.participant_kind == atlas_local_state::ParticipantKind::Hazard,
                    )
                })
                .unwrap_or_default();
            let baseline = detail
                .as_ref()
                .map(|detail| super::hydration::source_baseline(&detail.source, retrieval, None))
                .transpose()?
                .flatten();
            let block = detail
                .as_ref()
                .zip(baseline.as_ref())
                .map(|(detail, baseline)| {
                    let adjustment_applicable =
                        super::hydration::adjustment_applicable(&detail.source);
                    super::rules::project_participant(
                        &participant,
                        baseline,
                        adjustment_applicable,
                        &[],
                    )
                });
            let level = participant.level_override.or_else(|| {
                block
                    .as_ref()
                    .and_then(|block| block.adjusted_level.as_ref().or(block.level.as_ref()))
                    .and_then(|number| number.as_i64())
            });
            use super::stat_block::{StatisticSave, StatisticTarget};
            let fortitude = block
                .as_ref()
                .and_then(|block| {
                    block.effective_stat(&StatisticTarget::Save(StatisticSave::Fortitude))
                })
                .and_then(|number| number.as_i64());
            let reference_revision = Some(session.reference_revision()?);
            Ok(ConditionSubjectContext {
                source_conditions: baseline
                    .map(|baseline| baseline.source_conditions)
                    .unwrap_or_else(|| super::rules::source_conditions::SourceConditions {
                        entries: vec![],
                        unavailable_reason: Some(
                            "This creature's source conditions are unavailable.".into(),
                        ),
                        source_fingerprint: None,
                        ..Default::default()
                    }),
                participant,
                facts,
                level,
                fortitude,
                reference_revision,
            })
        },
    )
}

pub(super) fn validate_condition_subject(
    context: &ConditionSubjectContext,
    condition_key: Option<&str>,
    immunity_override: bool,
) -> AppServiceResult<()> {
    let Some(modeled) = condition_key.and_then(modeled_condition_by_ref) else {
        return Ok(());
    };
    match super::rules::condition_applicability(
        modeled,
        &context.participant,
        &context.facts,
        &context.source_conditions,
    ) {
        None => Err(AppServiceError::invalid_request(
            "condition does not apply to this participant kind",
        )),
        Some(atlas_app_model::EncounterConditionEligibilityView::Immune { reason })
            if !immunity_override =>
        {
            Err(AppServiceError::invalid_request(format!(
                "{reason} Choose Add anyway to override this immunity."
            )))
        }
        _ => Ok(()),
    }
}

pub(super) fn validate_condition_parameters(
    condition_key: Option<&str>,
    scope: &atlas_local_state::ConditionScope,
    extra_action: &atlas_local_state::ConditionExtraAction,
) -> AppServiceResult<()> {
    use super::conditions::ConditionRule;
    let rule = condition_key
        .and_then(modeled_condition_by_ref)
        .map(|condition| condition.rule);
    if !matches!(scope, atlas_local_state::ConditionScope::Everyone)
        && condition_key
            .and_then(modeled_condition_by_ref)
            .and_then(|condition| condition.scope_label())
            .is_none()
    {
        return Err(AppServiceError::invalid_request(
            "this condition does not support a participant scope",
        ));
    }
    if !matches!(
        extra_action,
        atlas_local_state::ConditionExtraAction::Unspecified
    ) && rule != Some(ConditionRule::Quickened)
    {
        return Err(AppServiceError::invalid_request(
            "extra-action restrictions are supported for Quickened",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod condition_scope_tests {
    use super::*;
    #[test]
    fn relative_conditions_accept_named_participants_but_global_conditions_do_not() {
        use atlas_local_state::{ConditionExtraAction, ConditionScope};
        let scope = ConditionScope::SelectedParticipants {
            participant_keys: vec!["observer".into()],
        };
        for condition in super::super::conditions::condition_catalog().conditions {
            let accepts = validate_condition_parameters(
                Some(&condition.condition_ref),
                &scope,
                &ConditionExtraAction::Unspecified,
            )
            .is_ok();
            assert_eq!(
                accepts,
                matches!(
                    condition.name.as_str(),
                    "Off-Guard" | "Concealed" | "Hidden" | "Undetected" | "Unnoticed"
                ),
                "{}",
                condition.name
            );
        }
    }
}

#[cfg(test)]
mod immunity_override_tests {
    use super::*;

    #[test]
    fn known_immunity_requires_explicit_override_but_no_note() {
        let worker = crate::test_support::encounter_fixture_worker().worker;
        let encounter = worker
            .create_encounter(CreateEncounterRequest {
                name: "Immunity override".into(),
                description: None,
                note: None,
            })
            .unwrap()
            .encounter;
        worker
            .add_encounter_manual_participant(
                &encounter.encounter_key,
                AddEncounterManualParticipantRequest {
                    display_name: "Immune participant".into(),
                    max_hp: Some(10),
                    current_hp: Some(10),
                    initiative: None,
                },
            )
            .unwrap();
        let snapshot = worker
            .with_state(|session| {
                Ok(session
                    .local_state()?
                    .encounters()
                    .get_with_participants(&encounter.encounter_key)?
                    .unwrap())
            })
            .unwrap();
        let context = ConditionSubjectContext {
            source_conditions: Default::default(),
            participant: snapshot.participants[0].clone(),
            reference_revision: None,
            level: None,
            fortitude: None,
            facts: super::super::rules::ConditionApplicabilityFacts {
                immunities: vec![super::super::rules::ConditionImmunity {
                    slug: "unconscious".into(),
                    coverage: super::super::rules::ImmunityCoverage::Unconditional,
                }]
                .into(),
                broken_threshold: None,
                broken_threshold_known_absent: false,
            },
        };
        let catalog = condition_catalog();
        let condition = catalog
            .conditions
            .iter()
            .find(|condition| condition.name == "Unconscious")
            .unwrap();
        assert!(
            validate_condition_subject(&context, Some(&condition.condition_ref), false).is_err()
        );
        assert!(validate_condition_subject(&context, Some(&condition.condition_ref), true).is_ok());
        assert_eq!(context.participant.note, None);
    }
}

pub(super) fn condition_sources_context(
    service: &AtlasAppService,
    participant: &atlas_local_state::EncounterParticipant,
) -> AppServiceResult<(
    super::rules::source_conditions::SourceConditions,
    Option<u64>,
)> {
    if participant.record_key.is_none() {
        return Ok((Default::default(), None));
    }
    match condition_subject_context(service, participant) {
        Ok(subject) => Ok((subject.source_conditions, subject.reference_revision)),
        Err(error) => {
            let error = error.into_app_error();
            if matches!(
                error.code,
                AppErrorCode::SetupRequired
                    | AppErrorCode::ArtifactIncompatible
                    | AppErrorCode::ArtifactGenerationChanged
                    | AppErrorCode::IndexUnavailable
                    | AppErrorCode::ArtifactNotReady
            ) {
                Ok((
                    super::rules::source_conditions::SourceConditions::unavailable(),
                    None,
                ))
            } else {
                Err(error.into())
            }
        }
    }
}

fn encounter_roster(
    state: &atlas_runtime::StateRead,
    encounter_ref: &str,
) -> AppServiceResult<(atlas_local_state::EncounterWithParticipants, bool)> {
    let detail = state
        .local_state()?
        .encounters()
        .get_with_participants(encounter_ref)?
        .ok_or_else(|| encounter_not_found(encounter_ref))?;
    let linked = detail.participants.iter().any(|participant| {
        participant
            .record_key
            .as_deref()
            .is_some_and(|key| atlas_domain::RecordKey::parse(key).is_ok())
    });
    Ok((detail, linked))
}

impl AtlasAppService {
    pub fn encounter_revision(
        &self,
        encounter_ref: &str,
    ) -> AppServiceResult<atlas_app_model::EncounterRevisionView> {
        self.with_state(|state| {
            let encounter = state
                .local_state()?
                .encounters()
                .get(encounter_ref)?
                .ok_or_else(|| encounter_not_found(encounter_ref))?;
            Ok(atlas_app_model::EncounterRevisionView {
                revision: encounter.revision,
            })
        })
    }

    pub fn encounter_addition_context(
        &self,
        encounter_ref: &str,
    ) -> AppServiceResult<atlas_app_model::EncounterAdditionContextView> {
        let encounter_ref = encounter_ref.to_owned();
        self.with_saved_detail(
            atlas_runtime::AtlasRuntime::record_detail_read,
            move |state| encounter_roster(state, &encounter_ref),
            |detail, reference| {
                let mut records = Default::default();
                let unavailable = reference
                    .as_ref()
                    .is_err_and(|error| error.reference_unavailable());
                let generation = match reference {
                    Ok(Some(session)) => super::hydration::load_participant_sources(
                        session.retrieval_mut(),
                        &detail.participants,
                        &mut records,
                    )?,
                    Ok(None) => None,
                    Err(_) if unavailable => None,
                    Err(error) => return Err(error.into()),
                };
                let mut difficulty = super::difficulty::project(
                    detail.encounter.difficulty_reference,
                    &detail.participants,
                    |key| records.get(key),
                );
                if unavailable {
                    clear_unavailable_budget(&mut difficulty);
                }
                Ok(atlas_app_model::EncounterAdditionContextView {
                    revision: detail.encounter.revision,
                    artifact_generation: generation,
                    difficulty,
                })
            },
        )
    }

    pub fn creature_addition_context(
        &self,
        record_key: &str,
    ) -> AppServiceResult<atlas_app_model::CreatureAdditionContextView> {
        let key = atlas_domain::RecordKey::parse(record_key).map_err(|error| {
            AppServiceError::new(AppErrorCode::InvalidRecordKey, error.to_string())
        })?;
        self.with_retrieval(&crate::ReadExecutionContext::uncancellable(), move |r| {
            let detail = r
                .get_record(atlas_search::GetRecordRequest {
                    record_key: &key,
                    selected_content: &[],
                })?
                .ok_or_else(|| {
                    AppServiceError::new(
                        AppErrorCode::RecordNotFound,
                        format!("record `{key}` was not found"),
                    )
                })?;
            if detail.summary.record_kind.as_value() != Some(&atlas_domain::RecordKind::Creature) {
                return Err(AppServiceError::invalid_request(
                    "Choose a creature for this addition.",
                ));
            }
            let adjustment = super::projection::participant_variant_view(
                super::mechanics::record_add_variant(&detail.source).0,
            );
            let has_scenario_uses = r
                .creature_display(&detail.summary, Some(&detail.source))
                .is_some_and(|display| !display.scenario_uses.is_empty());
            Ok(atlas_app_model::CreatureAdditionContextView {
                record_key: key.to_string(),
                artifact_generation: r.artifact_generation()?,
                adjustment,
                has_scenario_uses,
            })
        })
    }
}

fn clear_unavailable_budget(difficulty: &mut atlas_app_model::EncounterDifficultyView) {
    difficulty.total_xp = None;
    difficulty.xp_per_pc = None;
    difficulty.rating = None;
    difficulty.award_note = None;
}
