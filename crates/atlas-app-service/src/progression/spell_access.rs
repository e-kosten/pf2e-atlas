use super::{PAGE_SIZE, display_level, navigation, record_title};
use crate::AppServiceResult;
use atlas_app_model::{
    ProgressionGraphLinkView, ProgressionGraphNodeView, ProgressionGraphSubject,
    ProgressionPathAccessKind, ProgressionPathAccessView, ProgressionRecordView,
    ProgressionRequirementKind, ReferenceFilterActionView, SpellProgressionEntryView,
    SpellProgressionOptionView, SpellProgressionPageView, SpellScheduleCellView,
    SpellScheduleRowView, SpellScheduleView,
};
use atlas_domain::{
    QueryExpression, QueryLiteral, QueryPredicate, QuerySetMatch, SourceRecordSummary,
};
use atlas_record::{
    progression::spell_access::{
        SlotSchedule, SpellAccess, SpellAccessCondition, SpellAccessEffect, SpellAccessMechanism,
        SpellPool,
    },
    source_content::SourceContentLocator,
};
use atlas_search::{AtlasRetrievalService, GetRecordsRequest};
use std::collections::BTreeMap;

pub(super) fn reference(
    record: &SourceRecordSummary,
    retrieval: &AtlasRetrievalService,
) -> ProgressionRecordView {
    let mut target = navigation(&record.key, retrieval);
    if record
        .source_type
        .as_value()
        .is_some_and(|kind| kind == "spell")
    {
        target.spell_rank = display_level(record);
    }
    ProgressionRecordView {
        navigation: target,
        title: record_title(record),
        level: display_level(record),
    }
}

pub(super) fn label(effect: SpellAccessEffect, choice: bool) -> &'static str {
    match (effect, choice) {
        (SpellAccessEffect::Devotion, false) => "Grants devotion spell",
        (SpellAccessEffect::Devotion, true) => "Devotion spell option",
        (SpellAccessEffect::Innate, _) => "Grants innate spell",
        (SpellAccessEffect::Ritual, _) => "Teaches ritual",
        (SpellAccessEffect::ClericList, _) => "Adds to cleric spell list",
        (SpellAccessEffect::PsiCantrip, false) => "Grants psi cantrip",
        (SpellAccessEffect::PsiCantrip, true) => "Psi cantrip option",
        (SpellAccessEffect::PsychicRepertoire, _) => "Adds to Psychic repertoire",
    }
}

pub(super) fn notes(
    details: &[String],
    condition: Option<&SpellAccessCondition>,
    rank: Option<u8>,
) -> Vec<String> {
    let mut notes = details.to_vec();
    if let Some(rank) = rank {
        notes.push(format!("Spell rank {rank}"));
    }
    let condition = match condition {
        Some(SpellAccessCondition::DivineFont { spell }) => {
            Some(format!("Your deity must allow {spell}"))
        }
        Some(SpellAccessCondition::PsychicClass { name, role, .. }) => {
            Some(format!("Psychic class · {name} · {role}"))
        }
        Some(SpellAccessCondition::SelectedMind {
            name,
            unselected_standard,
            ..
        }) => {
            let requirement = if *unselected_standard {
                " · Other than the cantrip chosen at dedication"
            } else {
                ""
            };
            Some(format!("Dedication mind: {name}{requirement}"))
        }
        Some(SpellAccessCondition::OtherMind { name, .. }) => Some(format!(
            "From {name} · Your own conscious mind must be different"
        )),
        None => None,
    };
    notes.extend(condition);
    notes
}

pub(super) fn evidence_link(
    locator: &SourceContentLocator,
    retrieval: &AtlasRetrievalService,
) -> atlas_app_model::RecordNavigationView {
    let mut view = crate::definitions::record_navigation(
        locator.record.clone(),
        locator.owners.clone(),
        retrieval.source_fingerprint(),
    );
    if locator.field == "/system/description/value" || locator.field == "/text/content" {
        view.field = Some(locator.field.clone());
    }
    view
}

fn browse(pool: &SpellPool) -> ReferenceFilterActionView {
    let mut filters = vec![
        QueryPredicate::new(QueryExpression::SetMatch {
            field: "spell.traditions".into(),
            op: QuerySetMatch::IncludesAny,
            values: vec![pool.tradition.clone()],
        }),
        QueryPredicate::new(QueryExpression::In {
            field: "kind".into(),
            values: if pool.cantrip {
                vec![QueryLiteral::String("cantrip".into())]
            } else {
                ["cantrip", "spell"]
                    .into_iter()
                    .map(|kind| QueryLiteral::String(kind.into()))
                    .collect()
            },
        }),
        QueryPredicate::new(QueryExpression::Compare {
            field: "spell.focus".into(),
            op: atlas_domain::QueryCompare::Eq,
            value: QueryLiteral::Boolean(false),
        }),
    ];
    if pool.common {
        filters.push(QueryPredicate::new(QueryExpression::Compare {
            field: "rarity".into(),
            op: atlas_domain::QueryCompare::Eq,
            value: QueryLiteral::String("common".into()),
        }));
    }
    let kind = if pool.cantrip { "cantrips" } else { "spells" };
    ReferenceFilterActionView {
        label: format!("Browse {} {kind}", pool.tradition),
        predicate: QueryPredicate::new(QueryExpression::AllOf { children: filters }),
    }
}

pub(super) fn path_route(
    id: String,
    fact: &SpellAccess,
    retrieval: &AtlasRetrievalService,
) -> ProgressionPathAccessView {
    let (kind, label, level, notes, browse) = match &fact.mechanism {
        SpellAccessMechanism::Spell {
            effect,
            level,
            rank,
            choice,
            condition,
            notes: details,
            ..
        } => (
            if *effect == SpellAccessEffect::ClericList {
                ProgressionPathAccessKind::Offer
            } else {
                ProgressionPathAccessKind::Grant
            },
            label(*effect, choice.is_some()),
            *level,
            notes(details, condition.as_ref(), *rank),
            vec![],
        ),
        SpellAccessMechanism::Choice {
            level, notes, pool, ..
        } => (
            ProgressionPathAccessKind::Offer,
            "Spell choice",
            *level,
            notes.clone(),
            pool.as_ref().map(browse).into_iter().collect(),
        ),
        SpellAccessMechanism::Casting {
            traditions,
            tradition_choice,
            mode,
            ..
        } => (
            ProgressionPathAccessKind::Grant,
            "Spellcasting",
            None,
            casting_notes(*mode, tradition_choice.as_deref()),
            tradition_filters(traditions),
        ),
    };
    ProgressionPathAccessView {
        id,
        kind,
        label: label.into(),
        level,
        feat_level: None,
        selector_level: None,
        evidence: Some(evidence_link(&fact.evidence, retrieval)),
        evidence_location: Some(crate::projection::content_location(fact.evidence.clone())),
        notes,
        browse,
    }
}

fn casting_notes(
    mode: atlas_record::progression::spell_access::CastingMode,
    tradition_choice: Option<&str>,
) -> Vec<String> {
    use atlas_record::progression::spell_access::CastingMode::*;
    let label = match mode {
        Prepared => "Prepared spellcasting",
        Spontaneous => "Spontaneous spellcasting",
        PreparedAndApparition => "Prepared animist and spontaneous apparition spellcasting",
    };
    std::iter::once(label.to_owned())
        .chain(tradition_choice.map(str::to_owned))
        .collect()
}

fn tradition_filters(traditions: &[String]) -> Vec<ReferenceFilterActionView> {
    traditions
        .iter()
        .map(|tradition| {
            browse(&SpellPool {
                tradition: tradition.clone(),
                common: false,
                cantrip: false,
            })
        })
        .collect()
}

fn schedule_view(schedule: &SlotSchedule, retrieval: &AtlasRetrievalService) -> SpellScheduleView {
    SpellScheduleView {
        witnesses: schedule
            .witnesses
            .iter()
            .map(|witness| atlas_app_model::SpellScheduleWitnessView {
                title: witness.label.clone(),
                navigation: evidence_link(&witness.evidence, retrieval),
            })
            .collect(),
        notes: schedule.notes.clone(),
        rows: schedule
            .rows
            .iter()
            .map(|row| SpellScheduleRowView {
                level: row.level,
                cells: row
                    .cells
                    .iter()
                    .map(|cell| SpellScheduleCellView {
                        rank: cell.rank,
                        slots: cell.slots,
                        apparition: cell.apparition,
                        qualification: cell.qualification.clone(),
                    })
                    .collect(),
            })
            .collect(),
    }
}

pub(super) fn pool(
    retrieval: &AtlasRetrievalService,
    record: &SourceRecordSummary,
    offset: usize,
) -> AppServiceResult<SpellProgressionPageView> {
    let page = retrieval.spell_access_from(&record.key, false, offset, PAGE_SIZE)?;
    let next_offset = page.has_more.then(|| offset + PAGE_SIZE);
    let mut options = BTreeMap::<_, Vec<_>>::new();
    let mut keys = Vec::new();
    for fact in &page.entries {
        match &fact.mechanism {
            SpellAccessMechanism::Spell { spell, .. } => keys.push(spell.clone()),
            SpellAccessMechanism::Choice { subject, .. } => {
                // Each reviewed choice can reference only the finite named options in its catalog.
                let page = retrieval.spell_access_subject(subject, true, 0, 100)?;
                if page.has_more {
                    return Err(atlas_search::SearchError::artifact_contract_violation(
                        "The reviewed spell choice has too many named options.",
                    )
                    .into());
                }
                keys.extend(
                    page.entries
                        .iter()
                        .filter_map(|fact| fact.mechanism.target().0)
                        .cloned(),
                );
                options.insert(subject.clone(), page.entries);
            }
            SpellAccessMechanism::Casting { .. } => {}
        }
    }
    let summaries = retrieval
        .get_records(GetRecordsRequest { record_keys: &keys })?
        .records
        .into_iter()
        .map(|summary| (summary.key.clone(), summary))
        .collect::<BTreeMap<_, _>>();
    let entries = page
        .entries
        .into_iter()
        .map(|fact| {
            let id = route_id(&fact);
            let path = path_route(id.clone(), &fact, retrieval);
            let evidence = evidence_link(&fact.evidence, retrieval);
            let make_option = |fact: &SpellAccess| {
                let SpellAccessMechanism::Spell {
                    spell,
                    level,
                    rank,
                    supporting_rule,
                    ..
                } = &fact.mechanism
                else {
                    return None;
                };
                let summary = summaries.get(spell)?;
                let id = route_id(fact);
                let path = path_route(id.clone(), fact, retrieval);
                Some(SpellProgressionOptionView {
                    id,
                    record: reference(summary, retrieval),
                    label: path.label,
                    level: *level,
                    rank: *rank,
                    notes: path.notes,
                    supporting_rule: supporting_rule
                        .as_ref()
                        .map(|rule| evidence_link(rule, retrieval)),
                })
            };
            let (label, schedule, notes, options) = match &fact.mechanism {
                SpellAccessMechanism::Choice { subject, label, .. } => (
                    label.clone(),
                    None,
                    path.notes,
                    options
                        .remove(subject)
                        .unwrap_or_default()
                        .iter()
                        .filter_map(make_option)
                        .collect(),
                ),
                SpellAccessMechanism::Casting {
                    label, schedule, ..
                } => (
                    label.clone(),
                    schedule
                        .as_ref()
                        .map(|schedule| schedule_view(schedule, retrieval)),
                    path.notes,
                    vec![],
                ),
                SpellAccessMechanism::Spell { .. } => (
                    path.label,
                    None,
                    vec![],
                    make_option(&fact).into_iter().collect(),
                ),
            };
            SpellProgressionEntryView {
                id,
                label,
                level: path.level,
                evidence,
                notes,
                browse: path.browse,
                schedule,
                options,
            }
        })
        .collect();
    Ok(SpellProgressionPageView {
        entries,
        next_offset,
    })
}

pub(super) fn route_id(fact: &SpellAccess) -> String {
    match &fact.mechanism {
        SpellAccessMechanism::Spell {
            spell,
            effect,
            choice,
            condition,
            ..
        } => format!(
            "spell:{}:{spell}:{effect:?}:{choice:?}:{condition:?}",
            fact.provider
        ),
        _ => format!(
            "spell:{}:{}",
            fact.provider,
            fact.mechanism.target().1.unwrap_or_default()
        ),
    }
}

pub(super) fn graph_link(
    fact: &SpellAccess,
    record: Option<&SourceRecordSummary>,
    retrieval: &AtlasRetrievalService,
) -> Option<ProgressionGraphLinkView> {
    let route = path_route(route_id(fact), fact, retrieval);
    let neighbor = if let Some(record) = record {
        let view = reference(record, retrieval);
        ProgressionGraphNodeView {
            subject: ProgressionGraphSubject::Record {
                record_key: record.key.to_string(),
            },
            kind: ProgressionRequirementKind::Record,
            label: view.title,
            level: view.level,
            navigation: Some(view.navigation),
        }
    } else {
        let label = match &fact.mechanism {
            SpellAccessMechanism::Choice { label, .. }
            | SpellAccessMechanism::Casting { label, .. } => label,
            _ => return None,
        };
        let key = fact.mechanism.target().1?;
        let label = key
            .strip_prefix("spell-tradition:")
            .map(|tradition| {
                let mut tradition = tradition.to_owned();
                if let Some(first) = tradition.get_mut(..1) {
                    first.make_ascii_uppercase();
                }
                format!("{tradition} spellcasting")
            })
            .unwrap_or_else(|| label.clone());
        ProgressionGraphNodeView {
            subject: ProgressionGraphSubject::Requirement { key: key.into() },
            kind: ProgressionRequirementKind::Casting,
            label,
            level: route.level,
            navigation: None,
        }
    };
    Some(ProgressionGraphLinkView { neighbor, route })
}
