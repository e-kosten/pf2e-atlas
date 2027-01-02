//! Project the same prepared totals for the class, its casting feature and the CLI.
use super::{invalid, journal};
use crate::{AppServiceResult, projection::localized_summary_view};
use atlas_app_model::{
    CastingAdditionView, CastingLevelView, CastingTrack, CastingTrackView, ClassCastingNoteView,
    ClassCastingView, ClassJournalView, ProgressionGrantCellView as Cell,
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
            let from_level = match kind {
                CastingRule::MindCantrips | CastingRule::DivineFont => 1,
                CastingRule::RankTen | CastingRule::Apparition => 19,
                CastingRule::SecondSlot => 20,
            };
            Ok(ClassCastingNoteView {
                from_level,
                addition: (*kind == CastingRule::RankTen
                    && casting.mode == CastingMode::Repertoire)
                    .then_some(CastingAdditionView {
                        level: from_level,
                        count: 2,
                        rank: 10,
                        track: CastingTrack::Primary,
                    }),
                rule: link(key)?,
                text: note(*kind, casting)?,
            })
        })
        .collect::<AppServiceResult<Vec<_>>>()?;
    let (tables, tracks) = tables(casting)?;
    Ok(Some(Box::new(ClassCastingView {
        feature: link(&casting.feature)?,
        tables,
        tracks,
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

fn tables(casting: &ClassCasting) -> AppServiceResult<(Vec<Table>, Vec<CastingTrackView>)> {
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
    let mut tracks = vec![];
    for (track, apparition) in [
        Some((label, false)),
        split.then_some(("Spontaneous apparition spells", true)),
    ]
    .into_iter()
    .flatten()
    {
        let mut levels = Vec::new();
        let mut previous = vec![0; ranks + 1];
        let count = |total: &DailyTotal| {
            if split != total.apparition.is_some() {
                return Err(invalid());
            }
            if apparition {
                total.apparition.ok_or_else(invalid)
            } else {
                Ok(total.count)
            }
        };
        let rows = casting
            .levels
            .iter()
            .map(|row| {
                let level = row.level;
                let cell = |total: &DailyTotal, column: &str| -> AppServiceResult<Cell> {
                    let number = count(total)?;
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
                if row.slots.len() != ranks || usize::from(level) != levels.len() + 1 {
                    return Err(invalid());
                }
                let mut change = |index: usize, total: &DailyTotal| -> AppServiceResult<i16> {
                    let next = i16::from(count(total)?);
                    Ok(next - std::mem::replace(&mut previous[index], next))
                };
                let cantrip_change = change(0, &row.cantrips)?;
                let mut slot_changes = Vec::with_capacity(ranks);
                for (index, (value, column)) in row.slots.iter().zip(&columns[2..]).enumerate() {
                    slot_changes.push(change(index + 1, value)?);
                    cells.push(cell(value, column)?);
                }
                levels.push(CastingLevelView {
                    level,
                    cantrip_change,
                    slot_changes,
                });
                Ok(Row { cells })
            })
            .collect::<AppServiceResult<Vec<_>>>()?;
        tracks.push(CastingTrackView {
            track: if apparition {
                CastingTrack::Apparition
            } else {
                CastingTrack::Primary
            },
            ranks: (1..=u8::try_from(ranks).map_err(|_| invalid())?).collect(),
            levels,
        });
        result.push(Table {
            label: track.into(),
            columns: columns.clone(),
            rows,
        });
    }
    Ok((result, tracks))
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_record::progression::class_sources::DailyCasting;

    #[test]
    fn tracks_follow_their_own_columns_without_parsing_marks() {
        let total = |count, apparition| DailyTotal {
            count,
            apparition: Some(apparition),
            marks: String::new(),
            printed: None,
        };
        let mut casting = ClassCasting {
            feature: RecordKey::parse("classfeatures:h825m7hd9qDO3369").unwrap(),
            mode: CastingMode::Prepared,
            levels: std::array::from_fn(|i| DailyCasting {
                level: i as u8 + 1,
                cantrips: total(5, 2),
                slots: vec![total(2, 1), total(0, 0)],
            }),
            rules: vec![],
            written_notes: String::new(),
        };
        casting.levels[1].slots[0] = total(1, 2);
        casting.levels[1].slots[1] = total(1, 0);
        casting.levels[1].cantrips.marks = "*".into();
        let (views, tracks) = tables(&casting).unwrap();
        assert_eq!(tracks.len(), 2);
        assert_eq!(tracks[1].track, CastingTrack::Apparition);
        assert_eq!(views[1].rows[1].cells[1].text, "2*");
        assert_eq!(tracks[1].levels[1].cantrip_change, 0);
        assert_eq!(tracks[1].levels[1].slot_changes, [1, 0]);
        assert_eq!(tracks[0].levels[1].slot_changes, [-1, 1]);
        assert_eq!(tracks[0].levels[0].slot_changes, [2, 0]);
        let wire = serde_json::to_value(&tracks).unwrap();
        assert_eq!(
            serde_json::from_value::<Vec<CastingTrackView>>(wire).unwrap(),
            tracks
        );
        casting.levels[1].level = 1;
        assert!(tables(&casting).is_err());
        casting.levels[1].level = 2;
        casting.levels[1].slots[1].apparition = None;
        assert!(tables(&casting).is_err());
        casting.levels[1].slots.pop();
        assert!(tables(&casting).is_err());
    }
}
