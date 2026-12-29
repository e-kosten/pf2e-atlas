use crate::{AppServiceError, AppServiceResult, AtlasAppService};
use atlas_app_model::{
    InitiativeOptionsView, InitiativeParticipantOptionsView, InitiativeRollView,
    InitiativeStatisticView, ParticipantRollView, RollInitiativeRequest, RollMode,
};
use atlas_local_state::{EncounterWithParticipants, InitiativeRollReceipt, ResolvedInitiativeRoll};

impl AtlasAppService {
    pub fn encounter_initiative_options(
        &self,
        encounter_ref: &str,
    ) -> AppServiceResult<InitiativeOptionsView> {
        self.encounter_initiative_options_with_execution(
            encounter_ref,
            &crate::ReadExecutionContext::uncancellable(),
        )
    }

    pub fn encounter_initiative_options_with_execution(
        &self,
        encounter_ref: &str,
        execution: &crate::ReadExecutionContext,
    ) -> AppServiceResult<InitiativeOptionsView> {
        let encounter_ref = encounter_ref.to_owned();
        let projection = execution.clone();
        self.with_saved_detail(
            execution,
            atlas_runtime::AtlasRuntime::record_detail_read,
            move |state| super::workflow::encounter_roster(state, &encounter_ref),
            move |snapshot, reference| match reference? {
                Some(session) => options(session.retrieval_mut(), &snapshot, &projection),
                None => options_with_records(&snapshot, None, Default::default(), &projection),
            },
        )
    }

    pub fn roll_encounter_initiative(
        &self,
        encounter_ref: &str,
        request: RollInitiativeRequest,
    ) -> AppServiceResult<InitiativeRollView> {
        let encounter = self.with_state(|session| {
            session
                .local_state()?
                .encounters()
                .get(encounter_ref)?
                .ok_or_else(|| super::projection::encounter_not_found(encounter_ref))
        })?;
        let key = &encounter.encounter_key;
        if request.participants.is_empty() || request.participants.len() > 200 {
            return Err(AppServiceError::invalid_request(
                "Select between 1 and 200 participants",
            ));
        }
        let needs_source = request
            .participants
            .iter()
            .any(|p| p.modifier_override.is_none());
        let (choices, reference_revision) = if needs_source {
            let key = key.clone();
            let (current, revision) = self.with_workspace(
                &crate::ReadExecutionContext::uncancellable(),
                move |session| {
                    let snapshot = session
                        .local_state()?
                        .encounters()
                        .get_with_participants(&key)?
                        .ok_or_else(|| super::projection::encounter_not_found(&key))?;
                    let choices = options(
                        session.retrieval_mut(),
                        &snapshot,
                        &crate::ReadExecutionContext::uncancellable(),
                    )?;
                    Ok((choices, session.reference_revision()?))
                },
            )?;
            if current.artifact_generation != request.artifact_generation {
                return Err(AppServiceError::artifact_generation_changed(
                    request.artifact_generation.as_deref().unwrap_or(""),
                    current.artifact_generation.as_deref().unwrap_or(""),
                    atlas_app_model::AppRecoverableAction::ReloadRecord,
                ));
            }
            (Some(current), Some(revision))
        } else {
            (None, None)
        };
        let mut resolved = Vec::with_capacity(request.participants.len());
        for input in &request.participants {
            let statistic = choices
                .as_ref()
                .and_then(|c| {
                    c.participants
                        .iter()
                        .find(|p| p.participant_key == input.participant_key)
                })
                .and_then(|p| p.statistics.iter().find(|s| s.key == input.statistic));
            let modifier = input
                .modifier_override
                .or_else(|| statistic.map(|s| s.modifier))
                .ok_or_else(|| {
                    AppServiceError::invalid_request(
                        "This initiative modifier is unavailable; enter a modifier",
                    )
                })?;
            if !(-10000..=10000).contains(&modifier) || input.statistic.len() > 128 {
                return Err(AppServiceError::invalid_request(
                    "Initiative modifier or statistic exceeds supported bounds",
                ));
            }
            let dice = match input.mode {
                RollMode::Normal => "1d20",
                RollMode::Fortune => "2d20kh1",
                RollMode::Misfortune => "2d20kl1",
            };
            let basis = if input.modifier_override.is_some() {
                "Manual modifier".into()
            } else {
                statistic.map(|s| s.label.clone()).ok_or_else(|| {
                    AppServiceError::invalid_request("Initiative statistic is unavailable")
                })?
            };
            resolved.push(ResolvedInitiativeRoll {
                participant_key: input.participant_key.clone(),
                expected_revision: input.expected_revision,
                basis,
                formula: format!("{dice}{modifier:+}"),
            });
        }
        self.with_write(|session| {
            let encounters = session.local_state()?.encounters();
            if let Some(revision) = reference_revision {
                session.require_reference_revision(revision)?;
            }
            Ok(receipt_view(encounters.roll_initiative(
                key,
                &request.request_id,
                request.expected_revision,
                &resolved,
            )?))
        })
    }
}

fn options(
    retrieval: &mut atlas_search::AtlasRetrievalService,
    snapshot: &EncounterWithParticipants,
    execution: &crate::ReadExecutionContext,
) -> AppServiceResult<InitiativeOptionsView> {
    let (artifact_generation, records) = super::hydration::prepare_participant_records_for_read(
        retrieval,
        &snapshot.participants,
        execution,
    )?;
    options_with_records(snapshot, artifact_generation, records, execution)
}

fn options_with_records(
    snapshot: &EncounterWithParticipants,
    artifact_generation: Option<String>,
    records: std::collections::BTreeMap<String, super::hydration::PreparedParticipantRecord>,
    execution: &crate::ReadExecutionContext,
) -> AppServiceResult<InitiativeOptionsView> {
    let participants = snapshot
        .participants
        .iter()
        .filter(|p| p.participant_kind != atlas_local_state::ParticipantKind::InitiativeEntry)
        .map(|p| {
            execution.check()?;
            let record = p.record_key.as_ref().and_then(|key| records.get(key));
            let statistics = record
                .and_then(|r| {
                    r.arithmetic_baseline.as_ref().map(|b| {
                        let mut baseline = b.clone();
                        let mut participant = std::borrow::Cow::Borrowed(p);
                        let source = &r.detail.source;
                        if atlas_record::source_record::SourceQueryView::new(
                            source.source(),
                            source.key().pack().as_str(),
                            "",
                        )
                        .source
                        .source_type()
                        .value()
                            == Some("npc")
                        {
                            // Fallback skills exist only for initiative. A stored adjustment
                            // remains inactive if its participant-visible skill disappears.
                            let visible_skill = |entry: &atlas_local_state::EncounterAdjustment| {
                                match &entry.target {
                                    atlas_domain::AdjustmentTarget::Skill { key } => baseline.values.iter().any(|stat| {
                                        matches!(&stat.target, super::stat_block::StatisticTarget::Skill(name) if name == key)
                                    }),
                                    _ => true,
                                }
                            };
                            if p.adjustments.iter().any(|entry| !visible_skill(entry)) {
                                participant.to_mut().adjustments.retain(visible_skill);
                            }
                            add_unlisted_npc_skills(&mut baseline);
                        }
                        super::rules::project_participant(
                            &participant,
                            &baseline,
                            r.adjustment_applicable,
                            &[],
                        )
                    })
                })
                .map(|block| {
                    let block = super::rules::project_initiative(block, p);
                    block
                        .values
                        .into_iter()
                        .filter(|v| {
                            v.target == super::stat_block::StatisticTarget::Perception
                                || v.target.skill()
                                || v.target == super::stat_block::StatisticTarget::HazardStealth
                        })
                        .filter(|v| !block.unresolved_stats.contains(&v.target))
                        .filter_map(|v| {
                            Some(InitiativeStatisticView {
                                key: v.target.key().into_owned(),
                                label: v.label,
                                modifier: i32::try_from(super::mechanics::integer(
                                    &v.adjusted_value,
                                )?)
                                .ok()?,
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            Ok(InitiativeParticipantOptionsView {
                participant_key: p.participant_key.clone(),
                expected_revision: p.revision,
                statistics,
            })
        })
        .collect::<AppServiceResult<_>>()?;
    Ok(InitiativeOptionsView {
        artifact_generation,
        encounter_key: snapshot.encounter.encounter_key.clone(),
        expected_revision: snapshot.encounter.revision,
        participants,
    })
}

// PF2e NPC.prepareDerivedData: an unlisted skill uses its ability modifier.
// Add it before variant/condition overlays so its effective value follows the
// same skill policy as listed skills. This baseline is not applied to PCs/hazards.
fn add_unlisted_npc_skills(block: &mut super::stat_block::StatBlockView) {
    for (key, label, ability) in [
        (
            "acrobatics",
            "Acrobatics",
            super::stat_block::Ability::Dexterity,
        ),
        ("arcana", "Arcana", super::stat_block::Ability::Intelligence),
        (
            "athletics",
            "Athletics",
            super::stat_block::Ability::Strength,
        ),
        (
            "crafting",
            "Crafting",
            super::stat_block::Ability::Intelligence,
        ),
        (
            "deception",
            "Deception",
            super::stat_block::Ability::Charisma,
        ),
        (
            "diplomacy",
            "Diplomacy",
            super::stat_block::Ability::Charisma,
        ),
        (
            "intimidation",
            "Intimidation",
            super::stat_block::Ability::Charisma,
        ),
        ("medicine", "Medicine", super::stat_block::Ability::Wisdom),
        ("nature", "Nature", super::stat_block::Ability::Wisdom),
        (
            "occultism",
            "Occultism",
            super::stat_block::Ability::Intelligence,
        ),
        (
            "performance",
            "Performance",
            super::stat_block::Ability::Charisma,
        ),
        ("religion", "Religion", super::stat_block::Ability::Wisdom),
        (
            "society",
            "Society",
            super::stat_block::Ability::Intelligence,
        ),
        ("stealth", "Stealth", super::stat_block::Ability::Dexterity),
        ("survival", "Survival", super::stat_block::Ability::Wisdom),
        (
            "thievery",
            "Thievery",
            super::stat_block::Ability::Dexterity,
        ),
    ] {
        let target = super::stat_block::StatisticTarget::Skill(key.into());
        if block.values.iter().any(|v| v.target == target) {
            continue;
        }
        let Some(value) = block
            .values
            .iter()
            .find(|v| v.target == super::stat_block::StatisticTarget::Ability(ability))
            .map(|v| v.base_value.clone())
        else {
            continue;
        };
        block.values.push(super::stat_block::StatValueView {
            notes: vec![],
            target,
            label: label.into(),
            ability: Some(ability),
            base_value: value.clone(),
            adjusted_value: value,
            modifiers: vec![],
            suppressed_modifiers: vec![],
        });
    }
}

fn receipt_view(receipt: InitiativeRollReceipt) -> InitiativeRollView {
    InitiativeRollView {
        request_id: receipt.request_id,
        encounter_key: receipt.encounter_key,
        rolls: receipt
            .rolls
            .into_iter()
            .map(|r| ParticipantRollView {
                participant_key: r.participant_key,
                display_name: r.display_name,
                basis: r.basis,
                outcome: r.outcome,
            })
            .collect(),
    }
}
