//! Base slots are daily totals read from the checked class chapter. They are
//! never awards. The chapter hash pins the table, its column order and notes.
use super::{CLASSES, ClassSchedule, ClassSource};
use crate::source_record::{SourceBackedRecord, SourceContentFormat};
use atlas_domain::{CastingMode, OwnedContentIdentity, OwnedContentLocator, RecordKey};
use scraper::Html;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClassCastingEvidence {
    Unavailable,
    Absent,
    Table(Box<ClassCasting>),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClassCasting {
    pub feature: RecordKey,
    pub mode: CastingMode,
    pub levels: [DailyCasting; 20],
    pub rules: Vec<(CastingRule, RecordKey)>,
    pub written_notes: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DailyCasting {
    pub level: u8,
    pub cantrips: DailyTotal,
    /// Index zero is rank 1. A missing rank column is distinct from zero slots.
    pub slots: Vec<DailyTotal>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DailyTotal {
    pub count: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub apparition: Option<u8>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub marks: String,
    /// Keep the journal reading when a reviewed rule overrides it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub printed: Option<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CastingRule {
    DivineFont,
    MindCantrips,
    RankTen,
    Apparition,
    SecondSlot,
}

use CastingRule::*;

/// Reviewed feature identity shared by the casting table and scheduled grants.
pub const DIVINE_FONT: (&str, &str) = (
    "classfeatures:gblTFUOgolqFS9v4",
    "159a077cc1ba0ebcc97472f437fed629c14b9aebd3a2b6af0ddb3621636d1c2d",
);

// These are exact sources of the marked exceptions. The Animist and Witch
// tables still name Supreme Apparition and Patron Conduit. Their class rosters
// and level 19 rules identify Supreme Incarnation and Patron's Gift instead.
#[rustfmt::skip]
const RULES: &[(&str, CastingRule, &str, &str)] = &[
    ("animist", Apparition, "classfeatures:1MHXjNczVZfVvDP6", "1b0694d7995c435c9fcabde786ff12914f299cd0cac2414475fcd4bc272eab7c"),
    ("bard", RankTen, "classfeatures:NjsOpWbbzUY2Hpk3", "54816220e22a8c6905273aed2301606d47b0b919808e9b27e5747cd78f8ab626"),
    ("cleric", DivineFont, DIVINE_FONT.0, DIVINE_FONT.1),
    ("cleric", RankTen, "classfeatures:3uf31A91h3ywmlqm", "6a2fc2729fcb2f0716bc6a0c77727fc6cce11277d24e47b76f3d93372b39e199"),
    ("druid", RankTen, "classfeatures:nzgb43mQmLgaqDoQ", "5e5177962e1a336e599a41e29180adc78b4642d56efb1526c9175b4d71554a75"),
    ("necromancer", RankTen, "classfeatures:izD7eTUOgb1Fc0os", "0c87eee31a9630f6faca59095f50f8d2b1677c11ceb3625ca452c150e336d2d6"),
    ("oracle", RankTen, "classfeatures:571c1aGnvNVwfF6b", "fc22e5bc4f9138b1c1b30118fbfe86ea1d371db198559689a65139b0f9c0f3b8"),
    ("psychic", MindCantrips, "classfeatures:0fv6NVMZZ0peGL9e", "e53e3d66c251a1bd9d7175d3d9a2c58bff3d06d561ce23e38da9fb7b33f805e0"),
    ("psychic", RankTen, "classfeatures:mZwD2brwXlyR9RAR", "feaf86f5af1260aaf470c95ea16247473138372ba89202fccd915cfc4b665d05"),
    ("psychic", SecondSlot, "feats-srd:Ux9cBtDRP92EM6rl", "0cee80ffb6b1bf946087b137e1a95e99277b11f2f717e2bbaac1eee434b39286"),
    ("sorcerer", RankTen, "classfeatures:feCnVrPPlKhl701x", "b2e3a531d1c419547d6b9e605ee5942f44613e308eb5d68c57fa9815c7328553"),
    ("witch", RankTen, "classfeatures:cDnFXfl3i5Z2l7JP", "c9c4aebf4b62f3ee49217c2d0b9b69bd80349235650e1d9bf02f2e46721ae4b6"),
    ("wizard", RankTen, "classfeatures:ZjwJHmjPrSs6VDez", "c355ee884f2fb8b595848e4068e1b49257a0bee4a6ee3352a5394e35fcc6e61f"),
];

#[derive(Default)]
pub(super) struct CastingPreparation {
    chapters: BTreeMap<&'static str, ClassCastingEvidence>,
    rules: BTreeSet<&'static str>,
}

impl CastingPreparation {
    pub(super) fn table(&self, slug: &str) -> Option<&ClassCasting> {
        match self.chapters.get(slug)? {
            ClassCastingEvidence::Table(table) => Some(table),
            _ => None,
        }
    }
    pub(super) fn observe_rule(&mut self, key: &str, hash: &str) {
        for &(_, _, id, pin) in RULES {
            if key == id && hash == pin {
                self.rules.insert(id);
            }
        }
    }

    pub(super) fn observe_journal(&mut self, record: &SourceBackedRecord) {
        for class in CLASSES {
            if let Some(chapter) = chapter(record, class) {
                self.chapters.insert(class.slug, chapter);
            }
        }
    }

    pub(super) fn evidence(
        &self,
        class: &ClassSource,
        schedule: &ClassSchedule,
    ) -> ClassCastingEvidence {
        if !schedule
            .chapter
            .as_ref()
            .is_some_and(|chapter| chapter.verified)
        {
            return ClassCastingEvidence::Unavailable;
        }
        let Some(evidence) = self.chapters.get(class.slug) else {
            return ClassCastingEvidence::Unavailable;
        };
        if let ClassCastingEvidence::Table(table) = evidence {
            let has_slot = |key: &RecordKey, level| {
                schedule
                    .slots
                    .iter()
                    .filter(|slot| &slot.target == key && slot.level == Some(level))
                    .count()
                    == 1
            };
            if schedule.spell_lists.is_none()
                || !has_slot(&table.feature, 1)
                || table.rules.iter().any(|(rule, key)| {
                    !self.rules.contains(key.to_string().as_str())
                        || match rule {
                            RankTen | Apparition => !has_slot(key, 19),
                            DivineFont | MindCantrips => !has_slot(key, 1),
                            SecondSlot => false,
                        }
                })
            {
                return ClassCastingEvidence::Unavailable;
            }
        }
        evidence.clone()
    }
}

fn chapter(record: &SourceBackedRecord, class: &ClassSource) -> Option<ClassCastingEvidence> {
    let owner = OwnedContentLocator {
        collection: "/pages".into(),
        identity: OwnedContentIdentity::Stable(class.page.into()),
    };
    let node = record.node_at(&[owner])?;
    let field = node
        .content_selections()
        .into_iter()
        .find(|s| s.field == "/text/content")?;
    if field.format.value() != Some(SourceContentFormat::Html) {
        return None;
    }
    read_table(class.slug, field.text.value()?)
}

pub(in crate::progression) fn casting_mode(slug: &str) -> Option<CastingMode> {
    Some(match slug {
        "bard" | "oracle" | "psychic" | "sorcerer" | "summoner" => CastingMode::Repertoire,
        "animist" | "cleric" | "druid" | "magus" | "necromancer" | "witch" | "wizard" => {
            CastingMode::Prepared
        }
        _ => return None,
    })
}

fn read_table(slug: &str, text: &str) -> Option<ClassCastingEvidence> {
    let html = Html::parse_fragment(text);
    let mut tables = html
        .root_element()
        .descendent_elements()
        .filter(|node| node.value().name() == "table")
        .filter_map(|table| {
            let mut rows = table
                .descendent_elements()
                .filter(|node| node.value().name() == "tr");
            let headers = rows
                .next()?
                .child_elements()
                .map(|cell| cell.text().collect::<String>())
                .collect::<Vec<_>>();
            (headers.get(1)?.as_str() == "Cantrips").then_some((headers, rows))
        });
    let table = tables.next();
    let Some(feature) = super::annotations::casting_feature(slug) else {
        return table.is_none().then_some(ClassCastingEvidence::Absent);
    };
    let (headers, mut rows) = table?;
    let ranks = if matches!(slug, "magus" | "summoner") {
        9
    } else {
        10
    };
    let columns = [
        "Your Level",
        "Cantrips",
        "1st",
        "2nd",
        "3rd",
        "4th",
        "5th",
        "6th",
        "7th",
        "8th",
        "9th",
        "10th",
    ];
    if tables.next().is_some() || headers != columns[..ranks + 2] {
        return None;
    }
    let levels = (1..=20u8)
        .map(|level| {
            let row = rows.next()?;
            let cells = row
                .child_elements()
                .map(|cell| cell.text().collect::<String>())
                .collect::<Vec<_>>();
            if cells.len() != headers.len() || cells[0] != level.to_string() {
                return None;
            }
            let cantrips = total(&cells[1], slug, level, 0)?;
            let slots = cells[2..]
                .iter()
                .enumerate()
                .map(|(i, value)| total(value, slug, level, (i + 1) as u8))
                .collect::<Option<Vec<_>>>()?;
            Some(DailyCasting {
                level,
                cantrips,
                slots,
            })
        })
        .collect::<Option<Vec<_>>>()?
        .try_into()
        .ok()?;
    let written_notes = if ranks == 10 {
        let note = rows.next()?;
        let cell = note.child_elements().next()?;
        if cell.attr("colspan") != Some("12") {
            return None;
        }
        let note = cell.text().collect::<Vec<_>>().join(" ");
        if note.trim().is_empty() {
            return None;
        }
        note
    } else {
        String::new()
    };
    if rows.next().is_some() {
        return None;
    }
    let mode = casting_mode(slug)?;
    let rules = RULES
        .iter()
        .filter(|(class, ..)| *class == slug)
        .map(|&(_, kind, id, _)| Some((kind, RecordKey::parse(id).ok()?)))
        .collect::<Option<Vec<_>>>()?;
    Some(ClassCastingEvidence::Table(Box::new(ClassCasting {
        feature: RecordKey::parse(feature).ok()?,
        mode,
        levels,
        rules,
        written_notes,
    })))
}

fn total(cell: &str, slug: &str, level: u8, rank: u8) -> Option<DailyTotal> {
    let written = cell.trim_end_matches(['*', '†']);
    let marks = &cell[written.len()..];
    let expected = match (slug, rank) {
        ("psychic", 0) => "*",
        ("cleric", 10) if level >= 19 => "*†",
        ("cleric", r) if r == level.div_ceil(2) => "*",
        ("psychic" | "necromancer", 10) if level >= 19 => "†",
        (_, 10) if level >= 19 => "*",
        _ => "",
    };
    if marks != expected {
        return None;
    }
    let (mut count, apparition) = match written {
        "-" | "—" => (0, (slug == "animist").then_some(0)),
        value if slug == "animist" => {
            let (a, b) = value.split_once('+')?;
            (a.parse().ok()?, Some(b.parse().ok()?))
        }
        value => (value.parse().ok()?, None),
    };
    // Infinite Mind overrides the conflicting level 20 journal cell. See
    // docs/development/progression-rulings.md#psychic-rank-10-slots.
    let mut printed = None;
    if slug == "psychic" && rank == 10 && level >= 19 {
        if count != level - 18 {
            return None;
        }
        printed = (level == 20).then_some(count);
        count = 1;
    }
    Some(DailyTotal {
        count,
        apparition,
        marks: marks.to_owned(),
        printed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_or_conflicting_cells_never_create_slots() {
        assert_eq!(total("—", "magus", 5, 4).unwrap().count, 0);
        assert_eq!(total("-", "animist", 5, 4).unwrap().apparition, Some(0));
        assert!(total("", "magus", 5, 4).is_none());
        assert!(total("unknown", "magus", 5, 4).is_none());
        assert!(total("1", "animist", 3, 2).is_none());
        assert!(total("2", "cleric", 3, 2).is_none());
        assert!(total("2*", "cleric", 3, 1).is_none());
        assert!(total("2†", "psychic", 19, 10).is_none());
        assert!(total("3†", "psychic", 20, 10).is_none());
        let disputed = total("2†", "psychic", 20, 10).unwrap();
        assert_eq!((disputed.count, disputed.printed), (1, Some(2)));
        let special = total("0+1*", "animist", 19, 10).unwrap();
        assert_eq!((special.count, special.apparition), (0, Some(1)));
    }

    #[test]
    fn require_a_single_complete_schedule_in_an_expected_chapter() {
        let rows = (1..=20)
            .map(|n| {
                format!(
                    "<tr><td>{n}</td><td>5</td><td>1</td>{}</tr>",
                    "<td>—</td>".repeat(8)
                )
            })
            .collect::<String>();
        let table = format!(
            "<table><thead><tr><th>Your Level</th><th>Cantrips</th><th>1st</th><th>2nd</th><th>3rd</th><th>4th</th><th>5th</th><th>6th</th><th>7th</th><th>8th</th><th>9th</th></tr></thead><tbody>{rows}</tbody></table>"
        );
        assert!(matches!(
            read_table("magus", &table),
            Some(ClassCastingEvidence::Table(_))
        ));
        assert!(read_table("magus", "").is_none());
        assert!(read_table("magus", &table.repeat(2)).is_none());
        assert!(read_table("magus", &table.replace("9th", "10th")).is_none());
        assert!(read_table("magus", &table.replace(">18<", ">17<")).is_none());
        assert!(read_table("magus", &table.replacen("<td>—</td>", "", 1)).is_none());
        assert!(read_table("fighter", &table).is_none());
        assert!(read_table("wizard", &table).is_none());
    }
}
