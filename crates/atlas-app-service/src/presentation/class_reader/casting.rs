//! Project the same prepared totals for the class, its casting feature and the CLI.
use super::{invalid, journal};
use crate::{AppServiceResult, projection::localized_summary_view};
use atlas_app_model::{
    ClassCastingNoteView, ClassCastingView, ClassJournalView, ProgressionGrantCellView as Cell,
    ProgressionGrantRowView as Row, ProgressionGrantTableView as Table, RecordTitleLinkView,
};
use atlas_domain::{CastingMode, RecordKey};
use atlas_record::progression::class_sources::{
    CastingRule, ClassCasting, ClassCastingEvidence, ClassSchedule, DailyTotal, casting_class,
};
use atlas_search::{AtlasRetrievalService, GetRecordsRequest};

pub(crate) fn for_record(
    retrieval: &AtlasRetrievalService,
    key: &RecordKey,
    include_class: bool,
) -> AppServiceResult<Option<Box<ClassCastingView>>> {
    let owner = match key.pack().as_str() {
        "classes" if include_class => key.clone(),
        "classfeatures" => match casting_class(key) {
            Some(class) => class,
            None => return Ok(None),
        },
        _ => return Ok(None),
    };
    let Some(schedule) = retrieval.class_schedule(&owner)? else {
        return Ok(None);
    };
    if !matches!(&schedule.casting, ClassCastingEvidence::Table(table) if key==&owner || key==&table.feature)
    {
        return Ok(None);
    }
    project(&schedule, retrieval, None)
}

pub(super) fn project(
    schedule: &ClassSchedule,
    retrieval: &AtlasRetrievalService,
    known: Option<&ClassJournalView>,
) -> AppServiceResult<Option<Box<ClassCastingView>>> {
    let ClassCastingEvidence::Table(casting) = &schedule.casting else {
        return Ok(None);
    };
    let chapter = schedule.chapter.as_ref().ok_or_else(invalid)?;
    let source = match known {
        Some(journal) => journal.spell_slots.clone(),
        None => journal(retrieval, chapter)?.and_then(|journal| journal.spell_slots),
    }
    .ok_or_else(invalid)?;
    let keys = std::iter::once(casting.feature.clone())
        .chain(casting.rules.iter().map(|(_, key)| key.clone()))
        .collect::<Vec<_>>();
    let records = retrieval
        .get_records(GetRecordsRequest { record_keys: &keys })?
        .records;
    let link = |key: &RecordKey| {
        let record = records.iter().find(|r| &r.key == key).ok_or_else(invalid)?;
        Ok::<_, crate::AppServiceError>(RecordTitleLinkView {
            record_key: key.to_string(),
            title: localized_summary_view(record, retrieval).title,
        })
    };
    let notes = casting
        .rules
        .iter()
        .map(|(kind, key)| {
            Ok(ClassCastingNoteView {
                rule: link(key)?,
                text: note(*kind, casting)?,
            })
        })
        .collect::<AppServiceResult<Vec<_>>>()?;
    Ok(Some(Box::new(ClassCastingView {
        feature: link(&casting.feature)?,
        tables: tables(casting)?,
        notes,
        source,
    })))
}

fn note(rule: CastingRule, casting: &ClassCasting) -> AppServiceResult<String> {
    let text = match rule {
        CastingRule::DivineFont => {
            "* At the marked rank, prepare 4 extra heal or harm spells according to your font. This increases to 5 at level 5 and 6 at level 15."
        }
        CastingRule::MindCantrips => {
            "* Your conscious mind adds three cantrips with amps, including one unique to that mind."
        }
        CastingRule::Apparition => {
            "* The rank 10 apparition slot can cast a heightened apparition spell or avatar."
        }
        CastingRule::RankTen => {
            let rank = casting.levels[18].slots.get(9).ok_or_else(invalid)?;
            let mark = rank.marks.chars().last().ok_or_else(invalid)?;
            let use_slot = match casting.mode {
                CastingMode::Prepared => "Prepare one rank 10 spell.",
                CastingMode::Repertoire => {
                    "Add two common rank 10 spells of your tradition to your repertoire. Use the slot for one of those spells."
                }
            };
            return Ok(format!(
                "{mark} {use_slot} Abilities that grant slots or cast without spending a slot cannot use it."
            ));
        }
        CastingRule::SecondSlot => {
            "At level 20, you gain a second rank 10 slot only if you take this feat."
        }
    };
    Ok(text.into())
}

fn tables(casting: &ClassCasting) -> AppServiceResult<Vec<Table>> {
    let split = casting.levels[0].cantrips.apparition.is_some();
    let label = match casting.mode {
        CastingMode::Prepared if split => "Prepared animist spells",
        CastingMode::Prepared => "Prepared spells",
        CastingMode::Repertoire => "Spontaneous spells from your repertoire",
    };
    let ranks = casting.levels[0].slots.len();
    let columns = ["Level".to_owned(), "Cantrips".to_owned()]
        .into_iter()
        .chain((1..=ranks).map(|n| format!("Rank {n}")))
        .collect::<Vec<_>>();
    let mut result = vec![];
    for (track, apparition) in [
        Some((label, false)),
        split.then_some(("Spontaneous apparition spells", true)),
    ]
    .into_iter()
    .flatten()
    {
        let rows = casting
            .levels
            .iter()
            .map(|row| {
                let level = row.level;
                let cell = |total: &DailyTotal, column: &str| -> AppServiceResult<Cell> {
                    let number = if apparition {
                        total.apparition.ok_or_else(invalid)?
                    } else {
                        total.count
                    };
                    let marks = if split && !apparition {
                        ""
                    } else {
                        &total.marks
                    };
                    let text = if number == 0 {
                        "—".into()
                    } else {
                        format!("{number}{marks}")
                    };
                    let accessible_label =
                        Some(format!("Level {level}, {track}, {column}, {number}{marks}"));
                    Ok(Cell {
                        text,
                        feature: None,
                        route_id: None,
                        accessible_label,
                    })
                };
                let mut cells = vec![
                    Cell {
                        text: level.to_string(),
                        feature: None,
                        route_id: None,
                        accessible_label: None,
                    },
                    cell(&row.cantrips, "Cantrips")?,
                ];
                if row.slots.len() != ranks {
                    return Err(invalid());
                }
                for (value, column) in row.slots.iter().zip(&columns[2..]) {
                    cells.push(cell(value, column)?);
                }
                Ok(Row { cells })
            })
            .collect::<AppServiceResult<Vec<_>>>()?;
        result.push(Table {
            label: track.into(),
            columns: columns.clone(),
            rows,
        });
    }
    Ok(result)
}
