use super::{CastingBaseInput, CastingFacts, ImportedField, PathbuilderSheet, normalize, value};
use crate::pathbuilder_sheet::ImportedCaster;
use std::collections::BTreeMap;

const LEGENDARY: i64 = 8;
const TRADITIONS: [(&str, &str); 4] = [
    ("arcane", "castingArcane"),
    ("divine", "castingDivine"),
    ("occult", "castingOccult"),
    ("primal", "castingPrimal"),
];

#[derive(Clone)]
enum ReportedRank {
    Missing,
    Invalid,
    Known(i64),
}

impl ReportedRank {
    fn known(&self) -> Option<i64> {
        match self {
            Self::Known(rank) => Some(*rank),
            _ => None,
        }
    }
}

#[derive(Clone)]
pub(super) struct RankedEvidence {
    rank: ReportedRank,
    attribute: Option<String>,
    item_or_ritual: bool,
}

impl RankedEvidence {
    pub(super) fn from_source(caster: &ImportedCaster) -> Self {
        let rank = match checked_rank(&caster.proficiency) {
            Some(rank) => ReportedRank::Known(rank),
            None if matches!(caster.proficiency, ImportedField::Missing) => ReportedRank::Missing,
            None => ReportedRank::Invalid,
        };
        let attribute = match &caster.ability {
            ImportedField::Missing => Some("cha"),
            _ => normalize::text(&caster.ability),
        };
        Self {
            rank,
            attribute: attribute.map(str::to_owned),
            item_or_ritual: matches!(
                normalize::text(&caster.spellcasting_type),
                Some("items" | "ritual")
            ),
        }
    }
}

#[derive(Default)]
pub(super) struct RankEvidence {
    ordinary: i64,
    // Upper bound for source evidence that cannot establish the shared rank.
    possible_higher: i64,
}

impl RankEvidence {
    pub(super) fn from_import<'a>(
        sheet: &PathbuilderSheet,
        entries: impl Iterator<Item = (&'a RankedEvidence, &'a CastingFacts)>,
    ) -> Self {
        let mut evidence = Self::default();
        let mut ordinary_by_tradition = BTreeMap::new();
        for (caster, typed) in entries {
            match typed.preparation.as_deref() {
                Some("prepared" | "spontaneous") => {
                    if let Some(rank @ (2 | 4 | 6 | 8)) = typed.proficiency {
                        evidence.ordinary = evidence.ordinary.max(rank);
                        if let Some(tradition) = typed.tradition.as_deref() {
                            let highest = ordinary_by_tradition.entry(tradition).or_insert(0);
                            *highest = (*highest).max(rank);
                        }
                    } else {
                        evidence.note_possible(caster.rank.known().unwrap_or(LEGENDARY));
                    }
                }
                Some("innate" | "items" | "ritual") => {}
                Some("focus") => evidence.note_possible(caster.rank.known().unwrap_or(LEGENDARY)),
                _ if caster.item_or_ritual => {}
                _ => evidence.note_possible(caster.rank.known().unwrap_or(LEGENDARY)),
            }
        }
        if value(&sheet.spell_casters)
            .is_some_and(|entries| entries.iter().any(|entry| value(entry).is_none()))
        {
            evidence.note_possible(LEGENDARY);
        }
        if evidence.ordinary == LEGENDARY {
            return evidence;
        }

        match &sheet.proficiencies {
            ImportedField::Missing => {}
            ImportedField::Value(proficiencies) => {
                for (tradition, alias) in TRADITIONS {
                    let ranks = [proficiencies.get(tradition), proficiencies.get(alias)];
                    let mut present = ranks.into_iter().flatten();
                    let Some(first) = present.next() else {
                        continue;
                    };
                    let reported = checked_rank(first);
                    if reported.is_none() || present.any(|alias| checked_rank(alias) != reported) {
                        evidence.note_possible(LEGENDARY);
                    } else if let Some(reported) = reported {
                        match ordinary_by_tradition.get(tradition) {
                            Some(&ordinary) if ordinary != reported => {
                                evidence.note_possible(LEGENDARY)
                            }
                            None => evidence.note_possible(reported),
                            _ => {}
                        }
                    }
                }
            }
            _ => evidence.note_possible(LEGENDARY),
        }
        evidence.note_focus(sheet);
        evidence
    }

    fn note_possible(&mut self, rank: i64) {
        self.possible_higher = self.possible_higher.max(rank);
    }

    fn note_focus(&mut self, sheet: &PathbuilderSheet) {
        let casting = match &sheet.focus {
            ImportedField::Missing => return,
            ImportedField::Value(casting) => casting,
            _ => return self.note_possible(LEGENDARY),
        };
        for source in casting.values() {
            let Some(source) = value(source) else {
                self.note_possible(LEGENDARY);
                continue;
            };
            for bucket in source.values() {
                let Some(bucket) = value(bucket) else {
                    self.note_possible(LEGENDARY);
                    continue;
                };
                let has_spells = [&bucket.focus_spells, &bucket.focus_cantrips]
                    .into_iter()
                    .any(|list| match list {
                        ImportedField::Missing => false,
                        ImportedField::Value(spells) => !spells.is_empty(),
                        _ => true,
                    });
                if has_spells || !matches!(bucket.proficiency, ImportedField::Missing) {
                    self.note_possible(rank_or_unknown(&bucket.proficiency));
                }
            }
        }
    }

    pub(super) fn prepare(&self, level: i64, caster: &RankedEvidence) -> Option<CastingBaseInput> {
        let minimum = if level >= 12 { 4 } else { 2 };
        let rank = self
            .ordinary
            .max(minimum)
            .max(caster.rank.known().unwrap_or(0));
        if rank < self.possible_higher
            || (matches!(caster.rank, ReportedRank::Invalid) && rank < LEGENDARY)
        {
            return None;
        }
        CastingBaseInput::new(caster.attribute.as_deref()?, rank, None)
    }
}

fn checked_rank(rank: &ImportedField<i64>) -> Option<i64> {
    value(rank)
        .copied()
        .filter(|rank| matches!(rank, 0 | 2 | 4 | 6 | 8))
}

fn rank_or_unknown(rank: &ImportedField<i64>) -> i64 {
    checked_rank(rank).unwrap_or(LEGENDARY)
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use serde_json::{Value, json};

    fn innate() -> Value {
        json!({"name":"Heritage", "spellcastingType":"innate", "spells":[{"spellLevel":1,"list":["Charm"]}]})
    }

    fn wizard(proficiency: i64) -> Value {
        json!({"name":"Wizard", "spellcastingType":"prepared", "magicTradition":"arcane",
               "ability":"int", "proficiency":proficiency,
               "spells":[{"spellLevel":1,"list":["Fear"]}]})
    }

    fn build(level: i64, entries: Vec<Value>) -> Value {
        json!({"build":{"name":"Atlas","level":level,"abilities":{"int":18,"cha":16},"spellCasters":entries}})
    }

    fn projected_stats(raw: &Value) -> Vec<(String, Option<(i64, i64)>)> {
        let sheet = read_sheet(&raw.to_string()).unwrap();
        let model = normalize::pathbuilder(&sheet, None, None).unwrap();
        let mechanics = pregen::prepare_mechanics(&model.actor, false);
        let mut groups = Vec::new();
        assemble(&mut groups, imported(&sheet, &model), Some(&mechanics));
        groups
            .into_iter()
            .filter(|group| group.casting_mode == Some(SheetCastingMode::Innate))
            .map(|group| {
                let rank = group
                    .rows
                    .into_iter()
                    .find(|row| row.label == "Proficiency")
                    .and_then(|row| row.summary_value)
                    .unwrap_or_default();
                let totals = group
                    .casting_statistics
                    .and_then(|stats| Some((stats.attack?.total.value, stats.dc?.total.value)));
                (rank, totals)
            })
            .collect()
    }

    #[test]
    fn normalized_casters_keep_their_own_rank_and_attribute_evidence() {
        let mut raw = build(7, vec![wizard(8), Value::Null, innate()]);
        raw["build"]["focus"] = json!({"arcane":{"int":{
            "abilityBonus":4, "proficiency":4, "focusSpells":["Life Boost"]
        }}});
        let sheet = read_sheet(&raw.to_string()).unwrap();
        let mut model = normalize::pathbuilder(&sheet, None, None).unwrap();
        assert_eq!(
            model
                .casting
                .iter()
                .map(|caster| model.occurrences[caster.entry].id.as_str())
                .collect::<Vec<_>>(),
            ["caster-0", "caster-2", "focus-caster-0-0"]
        );
        model.casting.reverse();
        let mechanics = pregen::prepare_mechanics(&model.actor, false);
        let mut groups = Vec::new();
        assemble(&mut groups, imported(&sheet, &model), Some(&mechanics));
        let totals = groups
            .into_iter()
            .map(|group| {
                (
                    group.casting_mode.unwrap(),
                    group
                        .casting_statistics
                        .unwrap()
                        .attack
                        .unwrap()
                        .total
                        .value,
                )
            })
            .collect::<Vec<_>>();
        assert_eq!(
            totals,
            [
                (SheetCastingMode::Focus, 15),
                (SheetCastingMode::Innate, 18),
                (SheetCastingMode::Prepared, 19),
            ]
        );
    }

    #[test]
    fn innate_floor_uses_charisma_by_default_and_rises_at_level_twelve() {
        for (level, rank, attack) in [(11, "Trained", 16), (12, "Expert", 19)] {
            let raw = build(level, vec![innate()]);
            assert_eq!(
                projected_stats(&raw),
                [(rank.into(), Some((attack, attack + 10)))]
            );
        }
    }

    #[test]
    fn inherits_rank_across_traditions_with_the_innate_entries_own_attribute() {
        let mut first = innate();
        first["magicTradition"] = json!("occult");
        first["ability"] = json!("int");
        first["proficiency"] = json!(2);
        let mut second = innate();
        second["name"] = json!("Other heritage");
        second["ability"] = json!(null);
        let raw = build(12, vec![wizard(6), first, second]);
        assert_eq!(
            projected_stats(&raw),
            [("Master".into(), Some((22, 32))), (String::new(), None)]
        );
    }

    #[test]
    fn lower_unrelated_ranks_and_empty_focus_scaffolding_leave_the_innate_floor() {
        let mut item = wizard(8);
        item["spellcastingType"] = json!("items");
        let mut ritual = item.clone();
        ritual["spellcastingType"] = json!("ritual");
        let mut stronger_innate = innate();
        stronger_innate["name"] = json!("Separate innate source");
        stronger_innate["proficiency"] = json!(6);
        let mut raw = build(12, vec![item, ritual, innate(), stronger_innate]);
        raw["build"]["proficiencies"] = json!({"classDC":8,"primal":2});
        raw["build"]["focus"] = json!({"arcane":{"int":{"focusSpells":[]}}});
        assert_eq!(
            projected_stats(&raw),
            [
                ("Expert".into(), Some((19, 29))),
                ("Master".into(), Some((21, 31)))
            ]
        );
    }

    #[test]
    fn ambiguous_inputs_below_legendary_do_not_supply_a_total() {
        for (key, input) in [
            (
                "focus",
                json!({"arcane":{"int":{"proficiency":6,"focusSpells":["Life Boost"]}}}),
            ),
            (
                "focus",
                json!({"arcane":{"int":{"focusSpells":["Life Boost"]}}}),
            ),
            ("proficiencies", json!({"arcane":null})),
            ("proficiencies", json!({"arcane":4,"castingArcane":6})),
        ] {
            let mut raw = build(12, vec![wizard(4), innate()]);
            raw["build"][key] = input;
            assert_eq!(projected_stats(&raw), [(String::new(), None)], "{raw}");
            raw["build"]["spellCasters"][0]["proficiency"] = json!(8);
            assert_eq!(
                projected_stats(&raw),
                [("Legendary".into(), Some((23, 33)))],
                "{raw}"
            );
        }
    }

    #[test]
    fn ordinary_rank_without_a_tradition_still_applies_to_an_innate_source() {
        let mut older_caster = wizard(6);
        older_caster
            .as_object_mut()
            .unwrap()
            .remove("magicTradition");
        let raw = build(12, vec![older_caster, innate()]);
        assert_eq!(projected_stats(&raw), [("Master".into(), Some((21, 31)))]);
    }

    #[test]
    fn map_corroborates_the_highest_ordinary_rank_of_its_tradition() {
        for (first, second) in [(2, 4), (4, 2)] {
            let mut raw = build(12, vec![wizard(first), wizard(second), innate()]);
            raw["build"]["proficiencies"] = json!({"castingArcane":4});
            assert_eq!(
                projected_stats(&raw),
                [("Expert".into(), Some((19, 29)))],
                "{raw}"
            );
            raw["build"]["proficiencies"] = json!({"castingArcane":2});
            assert_eq!(projected_stats(&raw), [(String::new(), None)], "{raw}");
        }
    }
}
