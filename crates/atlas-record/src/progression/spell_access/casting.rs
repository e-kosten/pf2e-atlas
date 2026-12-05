use super::{
    CastingMode, Catalog, Rule, RuleKind, SlotSchedule, SlotScheduleCell, SlotScheduleRow,
    SlotScheduleWitness, SpellAccess, SpellAccessMechanism, route,
};
use crate::{
    progression::class_sources::CLASSES,
    source_content::SourceContentLocator,
    source_record::{ItemSourceView, SourceBackedRecord, SourceNodeView, SourceReferenceIndex},
};
use atlas_domain::{OwnedContentIdentity, OwnedContentLocator, RecordKey};
use scraper::{Html, Selector};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

const JOURNAL_KEY: &str = "journals:kzxu2dI7tFxv6Ix6";

#[derive(Clone, Copy)]
pub enum SpellcastingList {
    Fixed(&'static str),
    Choice(&'static str),
}

pub struct SpellcastingSource {
    pub class: &'static str,
    pub feature: &'static str,
    pub sha256: &'static str,
    pub lists: SpellcastingList,
    pub mode: CastingMode,
}

// The reviewed feature and class identities are shared with the class reader.
#[rustfmt::skip]
pub const SPELLCASTING: &[SpellcastingSource] = &[
    SpellcastingSource { class: "animist", mode: CastingMode::PreparedAndApparition, feature: "classfeatures:h825m7hd9qDO3369", sha256: "e6db43b84fdfccd0dd992463300b6ab80342b9d52ac692ca3c4943168c55866d", lists: SpellcastingList::Fixed("divine") },
    SpellcastingSource { class: "bard", mode: CastingMode::Spontaneous, feature: "classfeatures:fEOj0eOBe34qYdAa", sha256: "ccac9bcdabe605d53cd617936a12d7e7d3c0e16ee48066f507a3bf6c279dba5e", lists: SpellcastingList::Fixed("occult") },
    SpellcastingSource { class: "cleric", mode: CastingMode::Prepared, feature: "classfeatures:AvNbdGSOTWNRgcxs", sha256: "556d6f2698e388b53bf33386c488b775ed44fd140b316c52e3a11e761ec9ee00", lists: SpellcastingList::Fixed("divine") },
    SpellcastingSource { class: "druid", mode: CastingMode::Prepared, feature: "classfeatures:b8pnRxGuNzG0buuh", sha256: "2ab662c487632dd6889a5754a458c021fd3800edf7044087f47214a5db25d947", lists: SpellcastingList::Fixed("primal") },
    SpellcastingSource { class: "magus", mode: CastingMode::Prepared, feature: "classfeatures:wXaz41gwqNtTn6tf", sha256: "25c4f68e9db7d5e17b639158741b417881e1a395b790684094ca8b95add1f4dc", lists: SpellcastingList::Fixed("arcane") },
    SpellcastingSource { class: "necromancer", mode: CastingMode::Prepared, feature: "classfeatures:1qt9KS6pCqXK8NQd", sha256: "3eb2d2a094adbd780ddf618d2ef4b9ce4014ad8e5620478f7433006ebc067c46", lists: SpellcastingList::Fixed("occult") },
    SpellcastingSource { class: "oracle", mode: CastingMode::Spontaneous, feature: "classfeatures:7AVspOB6ITNzGFZi", sha256: "3312f6a43c7a4465ef8a2ab225f9690faf2759ba7cc435c1446d5d2bea2c0701", lists: SpellcastingList::Fixed("divine") },
    SpellcastingSource { class: "psychic", mode: CastingMode::Spontaneous, feature: "classfeatures:iXwqJyBsjJNrKJae", sha256: "55b96a494fe8d05412853ebffe009c61b9dcc3431e97a6ccbfb26dbfff7f0d40", lists: SpellcastingList::Fixed("occult") },
    SpellcastingSource { class: "sorcerer", mode: CastingMode::Spontaneous, feature: "classfeatures:gmnx7e1g08bppbqt", sha256: "2b2eda05e54bf52922104fd27fda3b5405657d67d9a1aa16387e55b4d958504c", lists: SpellcastingList::Choice("Spells by bloodline tradition") },
    SpellcastingSource { class: "summoner", mode: CastingMode::Spontaneous, feature: "classfeatures:gWcN75VNpSZ4FqNb", sha256: "9a9cef02dd9ad2d69a892b568bbf198fba5b4ba60335e53ffd99aaa4310326a1", lists: SpellcastingList::Choice("Spells by eidolon tradition") },
    SpellcastingSource { class: "witch", mode: CastingMode::Prepared, feature: "classfeatures:zT6QiTMxxj8JYoN9", sha256: "706b2c271a14b28009a026e42cce10be6fe40d3e47b1d7b27690e46f1bdbffd6", lists: SpellcastingList::Choice("Spells by patron tradition") },
    SpellcastingSource { class: "wizard", mode: CastingMode::Prepared, feature: "classfeatures:S6WW4Yyg4XonXGHD", sha256: "0ff83eab74738cf4c52cbd4e77dbbc29cf1f03bcd9dd407c67e8ccc1b443270f", lists: SpellcastingList::Fixed("arcane") },
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SlotRule {
    class: String,
    marker: String,
    rank: Option<u8>,
    slots: Option<u8>,
    apparition: Option<u8>,
    reviewed_level_twenty_count: Option<u8>,
    feature: RecordKey,
    label: String,
    body: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ArchetypeTiers {
    journal: RecordKey,
    page: String,
    body: String,
    basic: [(u8, u8); 3],
    expert: [(u8, u8); 3],
    master: [(u8, u8); 2],
}

fn journal_field(record: &RecordKey, page: &str) -> SourceContentLocator {
    SourceContentLocator {
        record: record.clone(),
        owners: vec![OwnedContentLocator {
            collection: "/pages".into(),
            identity: OwnedContentIdentity::Stable(page.into()),
        }],
        field: "/text/content".into(),
    }
}

#[derive(Default)]
pub(super) struct ClassCastingPreparation {
    classes: BTreeMap<&'static str, BTreeSet<RecordKey>>,
    features: BTreeSet<&'static str>,
    qualifications: BTreeSet<RecordKey>,
    schedules: BTreeMap<&'static str, (SourceContentLocator, SlotSchedule)>,
    pub(super) archetype_evidence: Option<SourceContentLocator>,
}

impl ClassCastingPreparation {
    pub(super) fn observe(
        &mut self,
        record: &SourceBackedRecord,
        hash: &str,
        resolver: &SourceReferenceIndex,
        catalog: &Catalog,
    ) {
        let key = record.key().to_string();
        if record.key().pack().as_str() == "classes"
            && let Some(class) = CLASSES
                .iter()
                .find(|class| class.id == record.key().id().as_str() && class.sha256 == hash)
            && let SourceNodeView::Item(ItemSourceView::ClassSource(source)) =
                SourceNodeView::from(record.source())
            && let Some(items) = source
                .system
                .as_value()
                .and_then(|system| system.items.as_value())
        {
            let grants = items
                .entries
                .iter()
                .filter_map(|(_, item)| {
                    let target = resolver.resolve_global_reference(item.uuid.as_value()?)?;
                    match target.target {
                        crate::source_content::ContentReferenceTarget::Record { key } => Some(key),
                        _ => None,
                    }
                })
                .collect();
            self.classes.insert(class.slug, grants);
        }
        if let Some(source) = SPELLCASTING
            .iter()
            .find(|source| source.feature == key && source.sha256 == hash)
        {
            self.features.insert(source.class);
        }
        if let Some(rule) = catalog
            .slot_rule
            .iter()
            .find(|rule| &rule.feature == record.key())
            && let Some(body) = record
                .authored_content_at(&super::description(record.key()))
                .value()
            && format!("{:x}", Sha256::digest(body.as_bytes())) == rule.body
        {
            self.qualifications.insert(rule.feature.clone());
        }
        let tiers = &catalog.archetype_tiers;
        if &tiers.journal == record.key() {
            let locator = journal_field(record.key(), &tiers.page);
            if let Some(body) = record.authored_content_at(&locator).value()
                && format!("{:x}", Sha256::digest(body.as_bytes())) == tiers.body
            {
                self.archetype_evidence = Some(locator);
            }
        }
        if key != JOURNAL_KEY {
            return;
        }
        for class in CLASSES {
            let locator = journal_field(record.key(), class.page);
            let Some(body) = record.authored_content_at(&locator).value() else {
                continue;
            };
            if let Some(schedule) = parse_schedule(body, class.slug) {
                self.schedules.insert(class.slug, (locator, schedule));
            }
        }
    }

    pub(super) fn routes(
        mut self,
        strict: bool,
        mind_over_matter: Option<&Rule>,
        catalog: &Catalog,
    ) -> Result<Vec<SpellAccess>, String> {
        let expected = SPELLCASTING
            .iter()
            .map(|source| source.class)
            .collect::<BTreeSet<_>>();
        let actual = self.schedules.keys().copied().collect::<BTreeSet<_>>();
        if strict && (self.classes.len() != CLASSES.len() || actual != expected) {
            return Err(format!(
                "pinned class spellcasting coverage differs, expected {expected:?}, found {actual:?}"
            ));
        }
        let mut routes = Vec::new();
        for source in SPELLCASTING {
            let provider = RecordKey::parse(source.feature).map_err(|e| e.to_string())?;
            if !self
                .classes
                .get(source.class)
                .is_some_and(|grants| grants.contains(&provider))
                || !self.features.contains(source.class)
            {
                if strict {
                    return Err(format!(
                        "missing checked spellcasting source for {}",
                        source.class
                    ));
                }
                continue;
            }
            let class = CLASSES
                .iter()
                .find(|class| class.slug == source.class)
                .ok_or_else(|| format!("unknown spellcasting class {}", source.class))?;
            let class =
                RecordKey::parse(&format!("classes:{}", class.id)).map_err(|e| e.to_string())?;
            let (subject, label, traditions, tradition_choice) = match source.lists {
                SpellcastingList::Fixed(tradition) => (
                    format!("spell-tradition:{tradition}"),
                    format!("{} spellcasting", title(tradition)),
                    vec![tradition.into()],
                    None,
                ),
                SpellcastingList::Choice(choice) => (
                    format!("spell-tradition-choice:{provider}"),
                    choice.into(),
                    ["arcane", "divine", "occult", "primal"]
                        .map(String::from)
                        .to_vec(),
                    Some(choice.into()),
                ),
            };
            let (evidence, schedule) =
                if let Some((evidence, mut schedule)) = self.schedules.remove(source.class) {
                    self.qualify_schedule(
                        &mut schedule,
                        source.class,
                        catalog,
                        mind_over_matter,
                        strict,
                    )?;
                    (evidence, Some(schedule))
                } else {
                    (super::description(&provider), None)
                };
            routes.push(SpellAccess {
                provider,
                evidence,
                mechanism: SpellAccessMechanism::Casting {
                    subject,
                    class: Some(class),
                    label,
                    mode: source.mode,
                    traditions,
                    tradition_choice,
                    schedule,
                },
            });
        }
        Ok(routes)
    }
    fn qualify_schedule(
        &self,
        schedule: &mut SlotSchedule,
        class: &str,
        catalog: &Catalog,
        mind_over_matter: Option<&Rule>,
        strict: bool,
    ) -> Result<(), String> {
        let granted = self.classes.get(class);
        let class_rules = catalog
            .slot_rule
            .iter()
            .filter(|rule| rule.class == class)
            .collect::<Vec<_>>();
        let rules = class_rules
            .iter()
            .copied()
            .filter(|rule| {
                granted.is_some_and(|features| features.contains(&rule.feature))
                    && self.qualifications.contains(&rule.feature)
            })
            .collect::<Vec<_>>();
        let mut witnessed = BTreeSet::new();
        for row in &mut schedule.rows {
            for cell in &mut row.cells {
                let marked = cell.qualification.as_deref().unwrap_or_default();
                let applicable = |rule: &&SlotRule| rule.rank.is_none_or(|rank| cell.rank == rank);
                let mut checked = true;
                for marker in marked.chars() {
                    if let Some(rule) = rules
                        .iter()
                        .copied()
                        .filter(applicable)
                        .find(|rule| rule.marker.starts_with(marker))
                    {
                        if witnessed.insert(&rule.feature) {
                            schedule.witnesses.push(SlotScheduleWitness {
                                label: rule.label.clone(),
                                evidence: super::description(&rule.feature),
                            });
                        }
                    } else {
                        checked = false;
                    }
                }
                for rule in class_rules.iter().copied().filter(applicable) {
                    let Some(base) = rule.slots else { continue };
                    if cell.rank == 10 && row.level < 19 {
                        checked &=
                            cell.slots == Some(0) && cell.apparition.is_none_or(|slots| slots == 0);
                        continue;
                    }
                    let corrected = row.level == 20
                        && rule.reviewed_level_twenty_count.is_some()
                        && cell.slots == rule.reviewed_level_twenty_count;
                    if corrected {
                        cell.slots = Some(base);
                    }
                    checked &= self.qualifications.contains(&rule.feature)
                        && granted.is_some_and(|features| features.contains(&rule.feature))
                        && cell.slots == Some(base)
                        && cell.apparition == rule.apparition
                        && marked.contains(rule.marker.as_str());
                }
                if !checked {
                    cell.slots = None;
                    cell.apparition = None;
                }
                if cell.slots.is_none() && strict {
                    return Err(format!(
                        "unverified {class} spell slots at character level {}, rank {}",
                        row.level, cell.rank
                    ));
                }
            }
        }
        if class == "psychic"
            && let Some(feat) = mind_over_matter
            && schedule.rows.last().is_some_and(|row| {
                row.cells
                    .iter()
                    .any(|cell| cell.rank == 10 && cell.slots == Some(1))
            })
        {
            schedule
                .notes
                .push("Mind Over Matter adds a second rank-10 slot at level 20.".into());
            schedule.witnesses.push(SlotScheduleWitness {
                label: "Mind Over Matter".into(),
                evidence: super::description(&feat.key),
            });
        }
        Ok(())
    }
}

fn title(value: &str) -> String {
    let mut name = value.to_owned();
    name.make_ascii_lowercase();
    if let Some(first) = name.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    name
}

fn parse_schedule(body: &str, class: &str) -> Option<SlotSchedule> {
    let html = Html::parse_fragment(body);
    let tables = Selector::parse("table").ok()?;
    let row_selector = Selector::parse("tr").ok()?;
    let mut schedules = html.select(&tables).filter_map(|table| {
        let mut rows = table.select(&row_selector).map(|row| {
            row.child_elements()
                .filter(|cell| matches!(cell.value().name(), "th" | "td"))
                .map(|cell| {
                    cell.text()
                        .collect::<String>()
                        .split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" ")
                })
                .collect::<Vec<_>>()
        });
        let header = rows.next()?;
        if header.len() < 3
            || header[0] != "Your Level"
            || header[1] != "Cantrips"
            || !header[2..].iter().map(String::as_str).eq([
                "1st", "2nd", "3rd", "4th", "5th", "6th", "7th", "8th", "9th", "10th",
            ]
            .into_iter()
            .take(header.len() - 2))
        {
            return None;
        }
        let mut schedule = SlotSchedule {
            witnesses: Vec::new(),
            notes: Vec::new(),
            rows: Vec::new(),
        };
        for row in rows {
            if let [note] = row.as_slice() {
                schedule.notes.push(note.clone());
                continue;
            }
            if row.len() != header.len() {
                return None;
            }
            let level = row[0].parse::<u8>().ok()?;
            if usize::from(level) != schedule.rows.len() + 1 || level > 20 {
                return None;
            }
            let cells = row[1..]
                .iter()
                .enumerate()
                .map(|(rank, cell)| slot_cell(rank as u8, cell, class))
                .collect::<Vec<_>>();
            schedule.rows.push(SlotScheduleRow { level, cells });
        }
        (schedule.rows.len() == 20).then_some(schedule)
    });
    let schedule = schedules.next()?;
    schedules.next().is_none().then_some(schedule)
}

fn slot_cell(rank: u8, text: &str, class: &str) -> SlotScheduleCell {
    let count = text.trim_end_matches(['*', '†']);
    let qualification = (count.len() != text.len()).then(|| text[count.len()..].to_owned());
    let (slots, apparition) = match count.split_once('+') {
        Some((prepared, apparition)) if class == "animist" => {
            (prepared.parse().ok(), apparition.parse().ok())
        }
        Some(_) => (None, None),
        None if matches!(count, "-" | "—" | "–") => (Some(0), None),
        None => (count.parse().ok(), None),
    };
    SlotScheduleCell {
        rank,
        slots,
        apparition,
        qualification,
    }
}

pub(super) fn wizard_dedication(rule: &Rule) -> SpellAccess {
    wizard_schedule(
        rule,
        "Arcane cantrip preparation",
        &[(2, 0)],
        vec![
            "Prepare two cantrips from a spellbook containing four common arcane cantrips.".into(),
        ],
        vec![],
    )
}

pub(super) fn wizard_tier(
    rule: &Rule,
    catalog: &ArchetypeTiers,
    evidence: &SourceContentLocator,
) -> SpellAccess {
    let (label, bonuses, notes): (&str, &[(u8, u8)], &[&str]) = match rule.kind {
        RuleKind::WizardBasic => (
            "Basic wizard spellcasting",
            &catalog.basic,
            &[
                "Add two common spells to your spellbook whenever this archetype grants slots of a new rank.",
            ],
        ),
        RuleKind::WizardExpert => ("Expert wizard spellcasting", &catalog.expert, &[]),
        _ => ("Master wizard spellcasting", &catalog.master, &[]),
    };
    wizard_schedule(
        rule,
        label,
        bonuses,
        notes.iter().map(|note| (*note).into()).collect(),
        vec![SlotScheduleWitness {
            label: "Spellcasting archetype benefits".into(),
            evidence: evidence.clone(),
        }],
    )
}

fn wizard_schedule(
    rule: &Rule,
    label: &str,
    bonuses: &[(u8, u8)],
    notes: Vec<String>,
    witnesses: Vec<SlotScheduleWitness>,
) -> SpellAccess {
    let rows = bonuses
        .iter()
        .map(|(level, rank)| SlotScheduleRow {
            level: *level,
            cells: vec![SlotScheduleCell {
                rank: *rank,
                slots: Some(if *rank == 0 { 2 } else { 1 }),
                apparition: None,
                qualification: None,
            }],
        })
        .collect();
    route(
        &rule.key,
        SpellAccessMechanism::Casting {
            subject: "spell-tradition:arcane".into(),
            class: None,
            label: label.into(),
            mode: CastingMode::Prepared,
            traditions: vec!["arcane".into()],
            tradition_choice: None,
            schedule: Some(SlotSchedule {
                rows,
                notes,
                witnesses,
            }),
        },
    )
}
