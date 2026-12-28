//! Compare the persisted and projected schedules to a separate reading of the
//! pinned export. No production HTML parser, class-to-page map or slot formulas
//! supply the expected cells.
use super::casting;
use atlas_domain::RecordKey;
use atlas_record::progression::class_sources::{ClassCastingEvidence, DailyTotal};
use atlas_search::test_support::{hash, input, open_input_fixture, record};
use serde_json::Value;
use std::{fs, path::PathBuf};

fn source() -> PathBuf {
    PathBuf::from(std::env::var_os("ATLAS_PF2E_SOURCE").unwrap()).join("packs/pf2e")
}

fn cell(text: &str) -> String {
    text.split('<')
        .map(|part| part.split_once('>').map_or(part, |(_, content)| content))
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn written(total: &DailyTotal) -> String {
    let mut text = total.printed.unwrap_or(total.count).to_string();
    if let Some(apparition) = total.apparition {
        text.push_str(&format!("+{apparition}"));
    }
    text + &total.marks
}

#[test]
#[ignore = "requires ATLAS_PF2E_SOURCE pointing at the pinned PF2e export"]
fn class_casting_matches_all_pinned_levels_and_verified_absences() {
    let mut records = vec![];
    let mut add = |pack: &str, path: &str| {
        let bytes = fs::read(source().join(path)).unwrap_or_else(|_| panic!("missing {path}"));
        let mut value = record(
            pack,
            if pack == "journals" {
                "JournalEntry"
            } else {
                "Item"
            },
            serde_json::from_slice(&bytes).unwrap(),
        );
        value.content_hash = hash(&bytes);
        records.push(value);
    };
    add("journals", "journals/classes.json");
    add(
        "feats-srd",
        "feats/class/psychic/level-20/mind-over-matter.json",
    );
    let mut classes = vec![];
    for file in fs::read_dir(source().join("classes")).unwrap() {
        let file = file.unwrap().path();
        if file.extension().is_none_or(|x| x != "json") {
            continue;
        }
        let value: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        let name = value["name"].as_str().unwrap().to_owned();
        let key = RecordKey::parse(&format!("classes:{}", value["_id"].as_str().unwrap())).unwrap();
        if matches!(name.as_str(), "Magus" | "Summoner") {
            assert_eq!(
                value["system"]["publication"]["title"],
                "Pathfinder Impossible Magic"
            );
        }
        classes.push((name, key));
        add("classes", file.to_str().unwrap());
    }
    classes.sort();
    for feature in [
        "animist-apparition-spellcasting",
        "bard-spellcasting",
        "cleric-spellcasting",
        "druid-spellcasting",
        "magus/magus-spellcasting",
        "necromancer/necromancer-spellcasting",
        "oracle-spellcasting",
        "psychic-spellcasting",
        "sorcerer-spellcasting",
        "summoner/summoner-spellcasting",
        "witch-spellcasting",
        "wizard-spellcasting",
        "supreme-incarnation",
        "magnum-opus",
        "divine-font",
        "miraculous-spell",
        "primal-hierophant",
        "necromancer/epitaph",
        "oracular-clarity",
        "conscious-mind",
        "infinite-mind",
        "bloodline-paragon",
        "patrons-gift",
        "archwizards-spellcraft",
    ] {
        add("classfeatures", &format!("class-features/{feature}.json"));
    }
    let mut data = input(records, false);
    data.context.reference_preparation = Some(crate::progression::graph_preparation());
    let context = data.context.preparation_sha256().unwrap();
    for entry in &mut data.records {
        entry.preparation_context_hash.clone_from(&context);
    }
    let (retrieval, _tmp) = open_input_fixture(data).unwrap();
    let source: Value =
        serde_json::from_slice(&fs::read(source().join("journals/classes.json")).unwrap()).unwrap();
    let mut missing = 0;
    let mut checked = 0;
    for (name, key) in classes {
        let schedule = retrieval.class_schedule(&key).unwrap().unwrap();
        let page = source["pages"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["name"] == name)
            .unwrap();
        let body = page["text"]["content"].as_str().unwrap();
        let tables = body
            .split("<table")
            .skip(1)
            .map(|part| part.split_once("</table>").unwrap().0)
            .filter(|table| table.split_once("</tr>").unwrap().0.contains("Cantrips"))
            .collect::<Vec<_>>();
        let Some(table) = tables.first() else {
            assert_eq!(schedule.casting, ClassCastingEvidence::Absent, "{name}");
            if name == "Champion" {
                // A trained spell attack and DC alone supply no casting access.
                assert_eq!(schedule.ranks["spellcasting"].value, Some(1));
                assert!(schedule.spell_lists.is_none());
            }
            assert!(
                casting::for_record(&retrieval, &key, true)
                    .unwrap()
                    .is_none()
            );
            missing += 1;
            continue;
        };
        assert_eq!(tables.len(), 1);
        let ClassCastingEvidence::Table(casting) = &schedule.casting else {
            panic!("missing {name}")
        };
        assert!(retrieval.record_has_progression(&casting.feature).unwrap());
        assert!(
            casting::for_record(&retrieval, &key, false)
                .unwrap()
                .is_none()
        );
        let projected = casting::for_record(&retrieval, &key, true)
            .unwrap()
            .unwrap();
        assert_eq!(
            projected,
            casting::for_record(&retrieval, &casting.feature, false)
                .unwrap()
                .unwrap()
        );
        assert_eq!(
            projected,
            super::advancement(&key, &schedule, &retrieval, None)
                .unwrap()
                .casting
                .unwrap()
        );
        assert!(projected.source.passage.is_some());
        assert_eq!(
            projected.tables.len(),
            if name == "Animist" { 2 } else { 1 }
        );
        let expected_ranks = if matches!(name.as_str(), "Magus" | "Summoner") {
            9
        } else {
            10
        };
        let mut rows = table.split_once("<tbody>").unwrap().1.split("<tr>").skip(1);
        for (i, row) in casting.levels.iter().enumerate() {
            let source_row = rows.next().unwrap().split_once("</tr>").unwrap().0;
            let cells = source_row
                .split("<td>")
                .skip(1)
                .map(|x| cell(x.split_once("</td>").unwrap().0))
                .collect::<Vec<_>>();
            assert_eq!(cells.len(), expected_ranks + 2);
            assert_eq!(cells[0], row.level.to_string());
            assert_eq!(usize::from(row.level), i + 1);
            assert_eq!(row.slots.len(), expected_ranks);
            for (column, total) in std::iter::once(&row.cantrips).chain(&row.slots).enumerate() {
                let original = &cells[column + 1];
                if matches!(original.as_str(), "-" | "—") {
                    assert_eq!(total.count, 0);
                    assert_eq!(total.apparition, (name == "Animist").then_some(0));
                    assert!(total.marks.is_empty());
                } else {
                    assert_eq!(
                        written(total),
                        *original,
                        "{name} level {}, rank {column}",
                        i + 1
                    );
                }
                if name == "Psychic" && i == 19 && column == 10 {
                    assert_eq!((total.printed, total.count), (Some(2), 1));
                } else {
                    assert_eq!(total.printed, None);
                }
                for (track, table) in projected.tables.iter().enumerate() {
                    let cell = &table.rows[i].cells[column + 1];
                    let count = if track == 1 {
                        total.apparition.unwrap()
                    } else {
                        total.count
                    };
                    if count == 0 {
                        assert_eq!(cell.text, "—")
                    } else {
                        let marks = if track == 0 && name == "Animist" {
                            ""
                        } else {
                            &total.marks
                        };
                        assert_eq!(cell.text, format!("{count}{marks}"));
                    }
                    let description = cell.accessible_label.as_ref().unwrap();
                    assert!(description.contains(&table.label));
                    assert!(description.contains(&table.columns[column + 1]));
                    assert!(description.contains(&format!("Level {},", i + 1)));
                    assert!(cell.route_id.is_none());
                }
            }
            checked += 1;
        }
        if expected_ranks == 10 {
            let footnote = cell(rows.next().unwrap().split_once("</tr>").unwrap().0);
            let normalized = |s: &str| s.split_whitespace().collect::<String>();
            assert_eq!(normalized(&casting.written_notes), normalized(&footnote));
            assert!(!projected.notes.is_empty());
        } else {
            assert!(casting.written_notes.is_empty());
        }
        assert!(rows.next().is_none());
        let titles = projected
            .notes
            .iter()
            .map(|n| n.rule.title.as_str())
            .collect::<Vec<_>>();
        match name.as_str() {
            "Animist" => assert_eq!(titles, ["Supreme Incarnation"]),
            "Witch" => assert_eq!(titles, ["Patron's Gift"]),
            "Psychic" => assert_eq!(
                titles,
                ["Conscious Mind", "Infinite Mind", "Mind Over Matter"]
            ),
            "Cleric" => assert_eq!(titles, ["Divine Font", "Miraculous Spell"]),
            "Magus" => assert_eq!(
                casting.levels[4]
                    .slots
                    .iter()
                    .map(|x| x.count)
                    .collect::<Vec<_>>(),
                [2, 2, 1, 0, 0, 0, 0, 0, 0]
            ),
            "Bard" => assert_eq!(
                super::spell_search::traditions(schedule.spell_lists).traditions[0].label,
                "Occult spells"
            ),
            "Sorcerer" => assert_eq!(
                super::spell_search::traditions(schedule.spell_lists)
                    .tradition_choice
                    .as_deref(),
                Some("Spells by bloodline tradition")
            ),
            _ => {}
        }
        for (_, rule) in &casting.rules {
            assert!(
                casting::for_record(&retrieval, rule, false)
                    .unwrap()
                    .is_none()
            );
        }
    }
    assert_eq!((checked, missing), (240, 17));
}
