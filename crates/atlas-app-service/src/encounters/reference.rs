//! Complete selected references composed from one checked parent and current local state.
use crate::{AppServiceError, AppServiceResult, AtlasAppService};
use atlas_app_model::{
    AppErrorCode, AppRecoverableAction, EncounterReferenceRequest, RecordBodyView, RecordDetailView,
};

impl AtlasAppService {
    pub fn encounter_reference(
        &self,
        encounter_ref: &str,
        participant_key: &str,
        request: EncounterReferenceRequest,
        include_section_rendering: bool,
    ) -> AppServiceResult<RecordDetailView> {
        let encounter_ref = encounter_ref.to_owned();
        let participant_key = participant_key.to_owned();
        self.with_workspace(
            &crate::ReadExecutionContext::uncancellable(),
            move |workspace| {
                read_encounter_reference(
                    workspace,
                    &encounter_ref,
                    &participant_key,
                    request,
                    include_section_rendering,
                )
            },
        )
    }
}

pub(crate) fn read_encounter_reference(
    workspace: &mut atlas_runtime::WorkspaceRead,
    encounter_ref: &str,
    participant_key: &str,
    request: EncounterReferenceRequest,
    include_section_rendering: bool,
) -> AppServiceResult<RecordDetailView> {
    let (encounter, index, mut runtime) =
        checked_reference(workspace, encounter_ref, participant_key, &request)?;
    let participant = &encounter.participants[index];
    let r = workspace.retrieval_mut();
    let loaded = crate::records::LoadedRecordDetail::load(r, &request.selection)?;
    if request.condition_id.is_none() {
        check_participant_selection(loaded.source(), &request.selection.address.owners)?;
        runtime = actor_content_runtime(loaded.source(), participant, runtime.binding, None)?;
    }
    let (source, mut selected, rank) = loaded.project_encounter(
        request.selection,
        include_section_rendering,
        runtime.rank_context(),
    )?;
    if request.condition_id.is_some() {
        crate::prepared_content::resolve_runtime_content(
            r,
            &source.source,
            &mut selected,
            runtime,
            rank,
        )?;
        return Ok(selected);
    }
    let root_node = source
        .source
        .node_at(&[])
        .ok_or_else(|| AppServiceError::invalid_request("participant source is unavailable"))?;
    let root = crate::presentation::record_presentation(
        &source.source,
        root_node,
        &selected.record,
        &[],
        None,
        r,
    )?;
    let baseline = super::hydration::source_baseline(
        &source.source,
        r,
        selected
            .selected
            .spell_rank
            .map(|rank| (selected.selected.owners.as_slice(), rank)),
    )?
    .ok_or_else(|| {
        AppServiceError::invalid_request("this participant has no actor runtime context")
    })?;
    let adjustment_applicable = super::hydration::adjustment_applicable(&source.source);
    let source_key = source.source.key().to_string();
    let mut records = std::collections::BTreeMap::from([(source_key.clone(), source)]);
    super::hydration::load_participant_sources(r, &encounter.participants, &mut records)?;
    let relationship_sources = super::hydration::roster_source_conditions_from_sources(
        r,
        &encounter.participants,
        &records,
        std::collections::BTreeMap::from([(
            source_key.clone(),
            baseline.source_conditions.clone(),
        )]),
    )?;
    let relationship_causes = super::rules::relationships::observer_defense_causes(
        participant_key,
        &encounter.participants,
        &relationship_sources,
    );
    let block = super::rules::project_participant(
        participant,
        &baseline,
        adjustment_applicable,
        &relationship_causes,
    );
    let adjustment_unknown = adjustment_applicable
        && participant.variant_origin
            == atlas_local_state::ParticipantVariantOrigin::InheritedUnknown;
    let mut current = crate::presentation::compose_participant(root, &block, adjustment_unknown);
    crate::presentation::reference_help::annotate(&mut current, r)?;
    compose_selected(&mut selected, current, &block)?;
    let source = records
        .get(&source_key)
        .ok_or_else(|| AppServiceError::invalid_request("participant source is unavailable"))?;
    runtime.inline_dc = (selected.selected.owners.is_empty()
        || matches!(selected.selected.owners.as_slice(), [owner] if owner.collection == "/items"))
    .then(|| {
        super::rules::inline_dc::inline_dc_modifiers(
            participant,
            &baseline.source_conditions,
            adjustment_applicable,
        )
    });
    crate::prepared_content::resolve_runtime_content(
        r,
        &source.source,
        &mut selected,
        runtime,
        rank,
    )?;
    Ok(selected)
}

pub(crate) fn read_participant(
    workspace: &mut atlas_runtime::WorkspaceRead,
    encounter_ref: &str,
    participant_key: &str,
    expected_revision: Option<i64>,
) -> AppServiceResult<(atlas_local_state::EncounterWithParticipants, usize)> {
    let encounter = workspace
        .local_state()?
        .encounters()
        .get_with_participants(encounter_ref)?
        .ok_or_else(|| super::projection::encounter_not_found(encounter_ref))?;
    if expected_revision.is_some_and(|expected| expected != encounter.encounter.revision) {
        return Err(AppServiceError::new(
            AppErrorCode::EncounterTurnConflict,
            "Encounter changed while loading rules text.",
        ));
    }
    let index = encounter
        .participants
        .iter()
        .position(|p| p.participant_key == participant_key)
        .ok_or_else(|| {
            AppServiceError::new(
                AppErrorCode::EncounterParticipantNotFound,
                "participant is no longer in this encounter",
            )
        })?;
    Ok((encounter, index))
}

pub(crate) fn participant_content_runtime(
    r: &mut atlas_search::AtlasRetrievalService,
    source: &atlas_record::source_record::SourceBackedRecord,
    participant: &atlas_local_state::EncounterParticipant,
    encounter_key: &str,
    generation: &str,
) -> AppServiceResult<crate::prepared_content::RuntimeContentContext> {
    let conditions = super::hydration::source_conditions(source, r)?;
    let inline_dc = super::rules::inline_dc::inline_dc_modifiers(
        participant,
        &conditions,
        super::hydration::adjustment_applicable(source),
    );
    actor_content_runtime(
        source,
        participant,
        content_binding(encounter_key, participant, generation, None),
        Some(inline_dc),
    )
}

fn content_binding(
    encounter_key: &str,
    participant: &atlas_local_state::EncounterParticipant,
    generation: &str,
    condition_id: Option<i64>,
) -> atlas_app_model::ContentRollEncounterContext {
    atlas_app_model::ContentRollEncounterContext {
        encounter_ref: encounter_key.into(),
        participant_key: participant.participant_key.clone(),
        participant_revision: participant.revision,
        artifact_generation: generation.into(),
        condition_id,
    }
}

pub(super) fn effective_content_level(
    source: &atlas_record::source_record::SourceBackedRecord,
    participant: &atlas_local_state::EncounterParticipant,
) -> Option<i64> {
    use atlas_record::source_record::ActorQueryView;
    let root = source.node_at(&[])?;
    super::rules::effective_participant_level(
        participant,
        (ActorQueryView { source: root }).level().value(),
        super::hydration::adjustment_applicable(source),
    )
    .and_then(|value| value.as_i64())
}

fn actor_content_runtime(
    source: &atlas_record::source_record::SourceBackedRecord,
    participant: &atlas_local_state::EncounterParticipant,
    binding: atlas_app_model::ContentRollEncounterContext,
    inline_dc: Option<super::InlineDcModifiers>,
) -> AppServiceResult<crate::prepared_content::RuntimeContentContext> {
    use atlas_local_state::ParticipantVariantOrigin;
    use atlas_record::source_record::SourceNodeView;

    if !matches!(source.node_at(&[]), Some(SourceNodeView::Actor(_))) {
        return Err(AppServiceError::invalid_request(
            "this participant has no actor runtime context",
        ));
    }
    let adjustment_applicable = super::hydration::adjustment_applicable(source);
    let npc_damage_delta = if !adjustment_applicable {
        Some(0)
    } else if participant.variant_origin == ParticipantVariantOrigin::InheritedUnknown {
        None
    } else {
        Some(super::mechanics::npc_adjustment_delta(
            participant.participant_variant,
        ))
    };
    Ok(crate::prepared_content::RuntimeContentContext {
        actor_level: effective_content_level(source, participant),
        badge_value: None,
        binding,
        inline_dc,
        npc_damage_delta,
    })
}

fn checked_reference(
    workspace: &mut atlas_runtime::WorkspaceRead,
    encounter_ref: &str,
    participant_key: &str,
    request: &EncounterReferenceRequest,
) -> AppServiceResult<(
    atlas_local_state::EncounterWithParticipants,
    usize,
    crate::prepared_content::RuntimeContentContext,
)> {
    let (encounter, index) = read_participant(
        workspace,
        encounter_ref,
        participant_key,
        request.expected_encounter_revision,
    )?;
    let participant = &encounter.participants[index];
    let binding = content_binding(
        &encounter.encounter.encounter_key,
        participant,
        &request.artifact_generation,
        request.condition_id,
    );
    let condition = if let Some(condition_id) = request.condition_id {
        let condition = participant
            .conditions
            .iter()
            .find(|c| c.condition_id == condition_id)
            .ok_or_else(|| {
                AppServiceError::invalid_request("condition is no longer on this participant")
            })?;
        if condition.condition_key.as_deref() != Some(request.selection.address.record_key.as_str())
            || !request.selection.address.owners.is_empty()
        {
            return Err(AppServiceError::invalid_request(
                "selected reference does not belong to this condition",
            ));
        }
        Some(condition)
    } else {
        if participant.record_key.as_deref() != Some(request.selection.address.record_key.as_str())
        {
            return Err(AppServiceError::invalid_request(
                "selected reference does not belong to this participant",
            ));
        }
        None
    };
    let r = workspace.retrieval_mut();
    let generation = r.artifact_generation()?;
    if generation != request.artifact_generation {
        return Err(AppServiceError::artifact_generation_changed(
            &request.artifact_generation,
            &generation,
            AppRecoverableAction::ReloadRecord,
        ));
    }
    let badge_value = if let Some(condition) = condition {
        let mut records = std::collections::BTreeMap::new();
        super::hydration::load_participant_sources(
            r,
            std::slice::from_ref(participant),
            &mut records,
        )?;
        let sources = super::hydration::roster_source_conditions_from_sources(
            r,
            std::slice::from_ref(participant),
            &records,
            Default::default(),
        )?
        .remove(participant_key)
        .unwrap_or_else(super::rules::source_conditions::SourceConditions::unavailable);
        super::conditions::condition_rule_for_key(condition.condition_key.as_deref()).and_then(
            |rule| {
                super::rules::causes::condition_causes(participant, None, &sources)
                    .known_value(rule)
                    .ok()
                    .filter(|value| *value > 0)
            },
        )
    } else {
        None
    };
    Ok((
        encounter,
        index,
        crate::prepared_content::RuntimeContentContext {
            actor_level: None,
            badge_value,
            binding,
            inline_dc: None,
            npc_damage_delta: None,
        },
    ))
}

pub(crate) fn roll_control(
    workspace: &mut atlas_runtime::WorkspaceRead,
    binding: &atlas_app_model::ContentRollEncounterContext,
    selection: atlas_app_model::RecordSelection,
    ordinal: usize,
) -> AppServiceResult<atlas_app_model::ContentControlView> {
    let request = EncounterReferenceRequest {
        expected_encounter_revision: None,
        artifact_generation: binding.artifact_generation.clone(),
        condition_id: binding.condition_id,
        selection,
    };
    let (encounter, index, mut runtime) = checked_reference(
        workspace,
        &binding.encounter_ref,
        &binding.participant_key,
        &request,
    )?;
    let loaded =
        crate::records::LoadedRecordDetail::load(workspace.retrieval_mut(), &request.selection)?;
    if request.condition_id.is_none() {
        let source = loaded.source();
        check_participant_selection(source, &request.selection.address.owners)?;
        runtime = actor_content_runtime(
            source,
            &encounter.participants[index],
            runtime.binding,
            None,
        )?;
    }
    loaded.roll_control(&request.selection, ordinal, Some(runtime))
}

/// Actor runtime overlays apply to the root or exact immediate actor activities.
fn check_participant_selection(
    source: &atlas_record::source_record::SourceBackedRecord,
    owners: &[atlas_domain::OwnedContentLocator],
) -> AppServiceResult<()> {
    use atlas_record::source_record::SourceNodeView;
    if owners.is_empty() {
        return Ok(());
    }
    let root = source.node_at(&[]);
    if !root.is_some_and(|root| {
        matches!(root, SourceNodeView::Actor(_))
            && root
                .source_type()
                .value()
                .is_some_and(|kind| matches!(kind, "npc" | "character" | "familiar" | "hazard"))
    }) {
        return Err(AppServiceError::invalid_request(
            "participant actor is unavailable",
        ));
    }
    if let Some(SourceNodeView::Item(item)) = source.node_at(owners) {
        let kind = match crate::presentation::selected_item_body(item) {
            crate::presentation::SelectedItemBody::Spell(_) => "spell",
            crate::presentation::SelectedItemBody::Activity { .. } => "activity",
            _ => return Ok(()),
        };
        if !matches!(owners, [owner] if owner.collection == "/items") {
            return Err(AppServiceError::invalid_request(format!(
                "selected {kind} is no longer available on this participant"
            )));
        }
    }
    Ok(())
}

fn compose_selected(
    selected: &mut RecordDetailView,
    current: atlas_app_model::RecordPresentationView,
    block: &super::stat_block::StatBlockView,
) -> AppServiceResult<()> {
    if selected.selected.owners.is_empty() {
        // Retain selected root content; hydration deliberately has none.
        let content = std::mem::take(&mut selected.presentation.content);
        selected.presentation = current;
        selected.presentation.content = content;
        return Ok(());
    }
    let actor = match &current.body {
        RecordBodyView::Creature(actor) => actor.as_ref(),
        RecordBodyView::Hazard(hazard) => &hazard.actor,
        _ => {
            return Err(AppServiceError::invalid_request(
                "participant actor is unavailable",
            ));
        }
    };
    let activities = actor.activities.value.as_deref().unwrap_or_default();
    let matching = activities
        .iter()
        .find(|activity| activity.navigation.owners == selected.selected.owners);
    match &mut selected.presentation.body {
        RecordBodyView::Activity(activity) => {
            let matching = matching.ok_or_else(|| {
                AppServiceError::invalid_request(
                    "selected activity is no longer available on this participant",
                )
            })?;
            let mut context = activity.casting_context.take();
            if let Some(context) = &mut context {
                context.spells = atlas_app_model::FactView {
                    state: actor.activities.state,
                    value: actor.activities.value.as_ref().map(|all| {
                        all.iter()
                            .filter(|spell| {
                                spell.casting_entry.as_ref() == Some(&matching.navigation)
                            })
                            .cloned()
                            .collect()
                    }),
                };
            }
            **activity = matching.clone();
            activity.casting_context = context;
        }
        RecordBodyView::Spell(spell) => {
            let matching = matching.ok_or_else(|| {
                AppServiceError::invalid_request(
                    "selected spell is no longer available on this participant",
                )
            })?;
            if let Some(evaluated) = block
                .activities
                .iter()
                .find(|activity| activity.navigation.owners == selected.selected.owners)
            {
                for component in spell.damage.value.iter_mut().flatten() {
                    if let Some(damage) = evaluated
                        .damage
                        .iter()
                        .find(|damage| damage.damage_id == component.id)
                    {
                        if damage.unavailable_reason.is_some() {
                            component.formula.value = None;
                            component.formula.state = atlas_domain::QueryFieldState::Missing;
                        } else {
                            component.formula.value = Some(
                                damage
                                    .adjusted_formula
                                    .as_ref()
                                    .unwrap_or(&damage.formula)
                                    .clone(),
                            );
                        }
                    }
                }
            }
            spell.runtime_notes = Some(matching.notes.clone());
            spell.runtime_attack = Some(matching.attack.clone());
            spell.runtime_difficulty_class = Some(matching.difficulty_class.clone());
        }
        // Equipment and other owned references preserve their complete authored view.
        _ => {}
    }
    Ok(())
}
