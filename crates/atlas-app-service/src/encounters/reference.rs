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
    let (encounter, index, runtime) =
        checked_reference(workspace, encounter_ref, participant_key, &request)?;
    let participant = &encounter.participants[index];
    let r = workspace.retrieval_mut();
    if request.condition_id.is_some() {
        let (source, mut selected) =
            crate::records::read_record_detail(r, request.selection, include_section_rendering)?;
        crate::prepared_content::resolve_runtime_content(
            r,
            &source.source,
            &mut selected,
            runtime,
        )?;
        return Ok(selected);
    }
    let (source, mut selected) =
        crate::records::read_record_detail(r, request.selection, include_section_rendering)?;
    check_participant_selection(&source.source, &selected.selected.owners)?;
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
    let inline_dc = (selected.selected.owners.is_empty()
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
        crate::prepared_content::RuntimeContentContext {
            actor_level: block.adjusted_level.as_ref().and_then(|n| n.as_i64()),
            inline_dc,
            ..runtime
        },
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

pub(crate) fn participant_inline_dc_modifiers(
    r: &mut atlas_search::AtlasRetrievalService,
    source: &atlas_record::source_record::SourceBackedRecord,
    participant: &atlas_local_state::EncounterParticipant,
) -> AppServiceResult<super::InlineDcModifiers> {
    let conditions = super::hydration::source_conditions(source, r)?;
    Ok(super::rules::inline_dc::inline_dc_modifiers(
        participant,
        &conditions,
        super::hydration::adjustment_applicable(source),
    ))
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
    let binding = atlas_app_model::ContentRollEncounterContext {
        encounter_ref: encounter.encounter.encounter_key.clone(),
        participant_key: participant.participant_key.clone(),
        participant_revision: participant.revision,
        artifact_generation: request.artifact_generation.clone(),
        condition_id: request.condition_id,
    };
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
        let root = source
            .node_at(&[])
            .ok_or_else(|| AppServiceError::invalid_request("participant source is unavailable"))?;
        if !matches!(root, atlas_record::source_record::SourceNodeView::Actor(_)) {
            return Err(AppServiceError::invalid_request(
                "this participant has no actor runtime context",
            ));
        }
        let actor = atlas_record::source_record::ActorQueryView { source: root };
        runtime.actor_level = super::rules::effective_participant_level(
            &encounter.participants[index],
            actor.level().value(),
            super::hydration::adjustment_applicable(source),
        )
        .and_then(|level| level.as_i64());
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
