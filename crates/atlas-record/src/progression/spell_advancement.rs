//! Only the reviewed inventoried providers can use these schedules. Proficiency
//! in spell attacks alone never implies access to a spell, slot or repertoire.
use super::{
    access::{ARCHETYPES_JOURNAL, description, feat_facts},
    capabilities::schedule,
};
use crate::source_content::{
    ContentAudience, ContentReferenceKind, ContentReferenceResolution, ContentReferenceTarget,
    ContentVisibilityRule, PreparedSourceContent, SourceContentLocator, prepare_source_content,
};
use crate::source_record::{SourceBackedRecord, SourceContentFormat, SourceReferenceIndex};
use atlas_domain::{
    Advancement, CastingMode, Grant, OwnedContentIdentity, OwnedContentLocator, RecordKey,
    SpellAdvancement, SpellAdvancementEffect as Effect, SpellScheduleEvidence, SpellTradition,
};
use scraper::{Html, Selector};

pub(super) mod sources;
pub(super) const DECLARATIONS: &str = include_str!("spell_advancement/sources.json");
mod benefits;
mod paths;
type Milestones = (&'static [(Option<u8>, u8)], u8);
fn milestones(level: u8) -> Milestones {
    match level {
        4 => (&[(None, 1), (Some(6), 2), (Some(8), 3)], 1),
        12 => (&[(None, 4), (Some(14), 5), (Some(16), 6)], 2),
        18 => (&[(None, 7), (Some(20), 8)], 3),
        _ => unreachable!("only reviewed phases have a schedule"),
    }
}
impl SpellAdvancementPreparation {
    /// Each class resolves the same localization keys to different acquisition terms.
    pub fn verify_repertoire<'a>(
        mut lookup: impl FnMut(&str) -> Option<&'a str>,
    ) -> Result<(), String> {
        use sha2::{Digest, Sha256};
        for (class, expected) in [
            (
                "bard",
                "98bc678ad00d325e2a2e1167516c6c0ff05af646f5fac419efaa4902279fe655",
            ),
            (
                "oracle",
                "ff69ef3a57af2373f45b23f9a8d8806eb544f68573ef88c2ac9c2d21b9efae51",
            ),
            (
                "psychic",
                "492043762e33c7a437f4ff10f1ba8531eee7b40c8e0e404eaa5aeacbf1024309",
            ),
            (
                "sorcerer",
                "816c761b20c6653c00956c1e215f2c5b25f4ad4751a601f48ecdcc8c056b9abc",
            ),
            (
                "summoner",
                "956ee46f6b8264f42e24bcb51e36c6f36362cde36ad1724b3616dcec6a7ba486",
            ),
        ] {
            let mut digest = Sha256::new();
            for part in ["PartOne", "PartTwo", "PartThree", "SpellSwapping"] {
                let key = format!("PF2E.SpecificRule.ClassFeatures.SpellRepertoire.{class}.{part}");
                digest.update(
                    lookup(&key).ok_or_else(|| format!("Missing repertoire evidence at {key}"))?,
                );
            }
            if format!("{:x}", digest.finalize()) != expected {
                return Err(format!(
                    "Changed {class} repertoire wording. Review the spell declarations."
                ));
            }
        }
        Ok(())
    }
    pub fn selection(
        key: &RecordKey,
        receipt: &atlas_domain::Receipt,
    ) -> Option<atlas_domain::SpellSelection> {
        let atlas_domain::SpellBenefit::Rule { rule } = receipt.spell? else {
            return None;
        };
        rule.picks()?;
        let row = sources::source(key)?;
        Some(atlas_domain::SpellSelection {
            owner: row.parent.clone().unwrap_or_else(|| key.clone()),
            extension: row.parent.as_ref().map(|_| key.clone()),
            field: receipt.field.clone(),
            pool: rule.pool,
            rank: rule.selection_rank(),
            amount: rule.amount,
        })
    }
    /// Class schedule governing a dependent list selection. The source
    /// record need not contain any spell names of its own.
    pub fn selection_class(key: &RecordKey) -> Option<RecordKey> {
        let name = sources::source(key)?.class_name.as_deref()?;
        let class = super::class_sources::CLASSES
            .iter()
            .find(|c| c.slug.eq_ignore_ascii_case(name))?;
        RecordKey::parse(&format!("classes:{}", class.id)).ok()
    }
    /// Return a common outcome only for finite, independently declared benefits.
    pub fn named_benefit(key: &RecordKey) -> Option<atlas_domain::SpellChange> {
        let row = sources::source(key)?;
        if row.kind != sources::Kind::Benefit {
            return None;
        }
        let change = row.member(row.spells.first()?)?.0.change;
        row.spells
            .iter()
            .all(|k| row.member(k).is_some_and(|(r, _)| r.change == change))
            .then_some(change)
    }

    pub fn spell_class(key: &RecordKey) -> Option<&'static str> {
        let rule = sources::source(key)?;
        if rule.spells.is_empty() && rule.curriculum.is_empty() {
            return None;
        }
        rule.class_name.as_deref()
    }
    pub fn named(
        &self,
        key: &RecordKey,
        hash: &str,
        links: &[super::ProficiencyLink],
        receiver: impl Fn(&RecordKey, atlas_domain::SpellBenefit) -> bool,
    ) -> Result<Vec<super::awards::Award>, String> {
        match sources::check(key, hash)? {
            None => Ok(vec![]),
            Some(row) => row.awards(key, links, receiver),
        }
    }
}
const PAGE: &str = "DOc3Pf8wmVxanTIv";
const JOURNAL_TEXT: &str = "/text/content";
const WIZARD: &str = "oQ6EZRFXbHWCx08C";
const BARD: &str = "dIH771mt4PcVTyAs";

#[derive(Default)]
pub struct SpellAdvancementPreparation {
    resolver: SourceReferenceIndex,
    journal: Option<PreparedSourceContent>,
}

fn prepared(
    record: &SourceBackedRecord,
    owners: Vec<OwnedContentLocator>,
    field: &str,
    resolver: &SourceReferenceIndex,
) -> Option<PreparedSourceContent> {
    let node = record.node_at(&owners)?;
    let selection = node
        .content_selections()
        .into_iter()
        .find(|s| s.field == field)?;
    if selection.format.value() != Some(SourceContentFormat::Html) {
        return None;
    }
    prepare_source_content(
        SourceContentLocator {
            record: record.key().clone(),
            owners,
            field: field.into(),
        },
        selection.text.value()?,
        ContentAudience {
            include_gm: false,
            include_owner: false,
            implicit_check_dc: ContentVisibilityRule::None,
        },
        selection.visibility.value()?,
        None,
        Some(resolver),
        &Default::default(),
    )
    .ok()
}

#[derive(Clone, Copy)]
enum Source {
    Prepared,
    Repertoire,
    Innate,
}

impl Source {
    fn row(self, effect: Effect, written: &str) -> SpellAdvancement {
        let (id, tradition, mode) = match self {
            Self::Prepared => (
                Some(WIZARD),
                SpellTradition::Arcane,
                Some(CastingMode::Prepared),
            ),
            Self::Repertoire => (
                Some(BARD),
                SpellTradition::Occult,
                Some(CastingMode::Repertoire),
            ),
            Self::Innate => (None, SpellTradition::Arcane, None),
        };
        SpellAdvancement {
            field: description().into(),
            archetype: id.and_then(|id| RecordKey::parse(&format!("feats-srd:{id}")).ok()),
            level: None,
            tradition: Some(tradition),
            mode,
            effect,
            journal: None,
            written: written.into(),
        }
    }
}

impl SpellAdvancementPreparation {
    /// Read just the owned text page used by the reviewed links. A duplicate
    /// page has no stable locator, so cannot silently win by source order.
    pub fn from_journal(record: &SourceBackedRecord) -> Self {
        let mut state = Self::default();
        if record.key().to_string() == ARCHETYPES_JOURNAL {
            let owner = OwnedContentLocator {
                collection: "/pages".into(),
                identity: OwnedContentIdentity::Stable(PAGE.into()),
            };
            state.resolver.insert_source(record.key(), record.source());
            state.journal = prepared(record, vec![owner], JOURNAL_TEXT, &state.resolver);
        }
        state
    }

    pub fn grants(&self, record: &SourceBackedRecord) -> (Vec<Grant>, Vec<SpellAdvancement>) {
        if record.key().pack().as_str() != "feats-srd" {
            return Default::default();
        }
        let Some(reviewed) = sources::source(record.key()) else {
            return Default::default();
        };
        if let Some(review) = super::awards::spells::reviewed(record)
            && review.kind == super::outcomes::admission::SpellRule::PsychicExpansion
        {
            // The psychic branch retains its reviewed conditional pool.
            let crate::source_record::SourceNodeView::Item(item) =
                crate::source_record::SourceNodeView::from(record.source())
            else {
                return Default::default();
            };
            if !item
                .traits()
                .value()
                .is_some_and(|tags| tags.iter().any(|t| t == "psychic"))
            {
                return Default::default();
            }
            let spell = SpellAdvancement {
                field: description().into(),
                archetype: None,
                level: None,
                tradition: Some(SpellTradition::Occult),
                mode: Some(CastingMode::Repertoire),
                effect: Effect::RepertoireCantrips { count: 2 },
                journal: None,
                written: "Add two additional cantrips from your spell list to your repertoire."
                    .into(),
            };
            let mut grant = schedule(Some(review.level), vec![(Advancement::Spell(spell), None)]);
            grant.steps[0].condition = Some(super::awards::spells::psychic_class());
            return (vec![grant], vec![]);
        }
        let Some(level) = reviewed.threshold else {
            return Default::default();
        };
        if let (Some(path), Some(mode)) = (&reviewed.path, reviewed.mode)
            && feat_facts(record).is_some_and(|(n, _, _, _)| n == level)
        {
            return path.grants(self, record, level, mode);
        }
        let origin = match reviewed.kind {
            sources::Kind::PreparedArchetype => Source::Prepared,
            sources::Kind::SpontaneousArchetype => Source::Repertoire,
            sources::Kind::Otherworldly => Source::Innate,
            _ => return Default::default(),
        };
        if !feat_facts(record).is_some_and(|(n, _, _, _)| n == level) {
            return Default::default();
        }
        let Some(content) = prepared(record, vec![], description(), &self.resolver) else {
            return Default::default();
        };
        let mut grants = Vec::new();
        let mut unresolved = Vec::new();
        let mut add = |effect, written: &str| {
            if content.text.contains(written) {
                grants.push(schedule(
                    Some(level),
                    vec![(Advancement::Spell(origin.row(effect, written)), None)],
                ));
            }
        };
        match (origin, level) {
            (Source::Prepared, 2) => {
                add(
                    Effect::SpellbookCantrips { count: 4 },
                    "gaining a spellbook with four common arcane cantrips of your choice",
                );
                add(
                    Effect::PrepareCantrips { count: 2 },
                    "You can prepare two cantrips each day from your spellbook.",
                );
            }
            (Source::Repertoire, 2) => add(
                Effect::RepertoireCantrips { count: 2 },
                "You gain a spell repertoire with two common cantrips from the occult spell list or any other occult cantrips you've learned or discovered.",
            ),
            (Source::Prepared, 8) => add(
                Effect::SlotCapacity {
                    increase: 1,
                    except_highest_ranks: 2,
                },
                "Increase the spell slots you gain from wizard archetype feats by 1 for each spell rank other than your two highest wizard spell slots.",
            ),
            (Source::Innate, _) => add(
                Effect::InnateCantrip {
                    count: 1,
                    at_will: true,
                },
                "Choose one cantrip from the arcane spell list. You can cast this cantrip as an arcane innate spell at will. A cantrip is heightened to a spell rank equal to half your level rounded up.",
            ),
            _ => {
                if level == 4 {
                    match origin {
                        Source::Prepared => add(
                            Effect::SpellbookAdditions { count: 2 },
                            "Each time you gain a spell slot of a new rank from the wizard archetype, add two common spells of that rank to your spellbook.",
                        ),
                        Source::Repertoire => add(
                            Effect::RepertoireAdditions { count: 1 },
                            "Each time you gain a spell slot of a new rank from the bard archetype, add a common occult spell of the appropriate rank, or another appropriate occult spell you learned or discovered, to your repertoire.",
                        ),
                        Source::Innate => return Default::default(),
                    }
                }
                self.schedule(origin, level, &content, &mut grants, &mut unresolved);
            }
        }
        (grants, unresolved)
    }

    fn schedule(
        &self,
        origin: Source,
        level: u8,
        content: &PreparedSourceContent,
        grants: &mut Vec<Grant>,
        unresolved: &mut Vec<SpellAdvancement>,
    ) {
        let tier = match level {
            4 => "Basic",
            12 => "Expert",
            18 => "Master",
            _ => return,
        };
        let (slots, signature) = milestones(level);
        let heading = format!("{tier} Spellcasting Feat");
        let grant = format!("You gain the {heading} benefits.");
        if !content.text.starts_with(&grant) {
            return;
        }
        let Some((evidence, paragraph)) = self.section(content, &heading) else {
            unresolved.push(origin.row(Effect::UnresolvedSchedule, &grant));
            return;
        };
        if !checked_schedule(level, &paragraph) {
            let mut row = origin.row(Effect::UnresolvedSchedule, &grant);
            row.journal = Some(evidence);
            unresolved.push(row);
            return;
        }
        let mut stages = vec![];
        let mut append = |effect, level| {
            let mut row = origin.row(effect, &paragraph);
            row.level = level;
            row.journal = Some(evidence.clone());
            stages.push((Advancement::Spell(row), None));
        };
        for &(level, rank) in slots {
            append(Effect::SpellSlot { rank, count: 1 }, level);
        }
        if matches!(origin, Source::Repertoire) {
            append(
                Effect::SignatureSpell { ordinal: signature },
                if level == 4 { Some(6) } else { None },
            );
        }
        grants.push(schedule(Some(level), stages));
    }

    fn section(
        &self,
        content: &PreparedSourceContent,
        heading: &str,
    ) -> Option<(SpellScheduleEvidence, String)> {
        let journal = self.journal.as_ref()?;
        let fragment = crate::source_record::foundry_slug(heading);
        let mut links = content.references.iter().filter(|l| {
            l.authored_target
                .split_once('#')
                .is_some_and(|(_, tail)| tail == fragment)
        });
        let (Some(link), None) = (links.next(), links.next()) else {
            return None;
        };
        let ContentReferenceResolution::Resolved(ContentReferenceTarget::OwnedNode { key, owners }) =
            &link.resolution
        else {
            return None;
        };
        if !link.visible
            || link.kind != ContentReferenceKind::Uuid
            || key != &journal.locator.record
            || owners != &journal.locator.owners
            || link.authored_target.split_once('#')?.1 != fragment
        {
            return None;
        }
        let html = Html::parse_fragment(&journal.html);
        let selector = Selector::parse("h2").ok()?;
        let mut matches = html
            .select(&selector)
            .filter(|h| h.text().collect::<String>() == heading);
        let header = matches.next()?;
        if matches.next().is_some() {
            return None;
        }
        let paragraph = header.next_siblings().find_map(scraper::ElementRef::wrap)?;
        if paragraph.value().name() != "p" {
            return None;
        }
        let evidence = SpellScheduleEvidence {
            record: key.clone(),
            page: owners.first()?.clone(),
            field: journal.locator.field.clone(),
            heading: heading.into(),
            authored_target: link.authored_target.clone(),
        };
        Some((evidence, paragraph.text().collect()))
    }
}

// The schedule belongs to the resolved section. Its heading alone establishes
// neither a level nor a slot. Require the reviewed wording before expansion.
fn checked_schedule(level: u8, paragraph: &str) -> bool {
    let expected = match level {
        4 => concat!(
            "Usually available at 4th level, these feats grant a 1st-rank spell slot. ",
            "At 6th level, they grant you a 2nd-rank spell slot, and if you have a spell repertoire, you can select one spell from your repertoire as a signature spell. ",
            "At 8th level, they grant you a 3rd-rank spell slot."
        ),
        12 => concat!(
            "Typically taken at 12th level, these feats make you an expert in spell attack modifier and spell DC and grant you a 4th-rank spell slot. ",
            "If you have a spell repertoire, you can select a second spell from your repertoire as a signature spell. ",
            "At 14th level, they grant you a 5th-rank spell slot, and at 16th level, they grant you a 6th-rank spell slot."
        ),
        18 => concat!(
            "Usually found at 18th level, these feats make you a master in spell attack modifier and spell DC and grant you a 7th-rank spell slot. ",
            "If you have a spell repertoire, you can select a third spell from your repertoire as a signature spell. ",
            "At 20th level, they grant you an 8th-rank spell slot."
        ),
        _ => return false,
    };
    paragraph.starts_with(expected)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::progression::tests::record;
    use atlas_foundry_model::{SourceContext, admit_document_source};
    use serde_json::{Value, json};

    fn journal(pages: Value) -> SpellAdvancementPreparation {
        let data = json!({"_id":"vx5FGEG34AxI2dow","name":"Archetypes","pages":pages});
        let model = admit_document_source(
            "JournalEntry",
            SourceContext::new("journals", "spellcasting fixture", "$"),
            &serde_json::to_vec(&data).unwrap(),
        )
        .unwrap()
        .model
        .unwrap();
        SpellAdvancementPreparation::from_journal(
            &SourceBackedRecord::new("journals", model).unwrap(),
        )
    }
    fn master(anchor: &str) -> SourceBackedRecord {
        record(
            "feats-srd",
            json!({
                "_id":"PMckhnGYMyiwUNiL","name":"Master Wizard Spellcasting","type":"feat","system":{
                    "level":{"value":18},"traits":{"value":["archetype"]},
                    "description":{"value":format!("<p>You gain the @UUID[Compendium.pf2e.journals.JournalEntry.vx5FGEG34AxI2dow.JournalEntryPage.{PAGE}#{anchor}]{{Master Spellcasting Feat}} benefits.</p>")}
                }
            }),
        )
    }

    #[test]
    fn schedule_needs_a_unique_resolved_page_the_right_heading_and_unchanged_benefits() {
        let page = json!({"_id":PAGE,"type":"text","name":"Spellcasting Archetypes","text":{"format":1,
             "content":"<h2>Master Spellcasting Feat</h2><p>Usually found at 18th level, these feats make you a master in spell attack modifier and spell DC and grant you a 7th-rank spell slot. If you have a spell repertoire, you can select a third spell from your repertoire as a signature spell. At 20th level, they grant you an 8th-rank spell slot.</p>"
        }});
        let provider = master("master-spellcasting-feat");
        let prepared = journal(json!([page]));
        let (grants, notes) = prepared.grants(&provider);
        assert!(notes.is_empty());
        let [grant] = &grants[..] else {
            panic!("one decision per verified journal section")
        };
        let [initial, upgrade] = &grant.steps[..] else {
            panic!("two stages")
        };
        let row = |step: &atlas_domain::Step| {
            let [atlas_domain::Effect::Advancement(effect)] = &step.effects[..] else {
                panic!("one spell effect")
            };
            let Advancement::Spell(spell) = effect.as_ref() else {
                panic!("spell slot")
            };
            spell.clone()
        };
        assert_eq!(row(initial).effect, Effect::SpellSlot { rank: 7, count: 1 });
        assert_eq!(row(upgrade).effect, Effect::SpellSlot { rank: 8, count: 1 });
        assert_eq!(row(upgrade).level, Some(20));
        assert_eq!(
            row(upgrade).journal.unwrap().heading,
            "Master Spellcasting Feat"
        );
        let unresolved = |(grants, rows): (Vec<Grant>, Vec<SpellAdvancement>)| {
            assert!(grants.is_empty());
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].effect, Effect::UnresolvedSchedule);
            assert!(rows[0].written.contains("Master Spellcasting Feat"));
        };
        unresolved(prepared.grants(&master("expert-spellcasting-feat")));
        unresolved(SpellAdvancementPreparation::default().grants(&provider));
        unresolved(journal(json!([page, page])).grants(&provider));
        let mut changed = page;
        changed["text"]["content"] = json!(
            changed["text"]["content"]
                .as_str()
                .unwrap()
                .replace("8th-rank", "9th-rank")
        );
        unresolved(journal(json!([changed])).grants(&provider));
    }

    #[test]
    #[ignore = "requires the pinned PF2e source via ATLAS_PF2E_SOURCE"]
    fn pinned_archetype_slots_are_separate_from_additions_capacity_and_innate_casting() {
        let root = std::path::PathBuf::from(std::env::var_os("ATLAS_PF2E_SOURCE").unwrap())
            .join("packs/pf2e");
        let read = |path: &str| {
            serde_json::from_slice::<Value>(
                &std::fs::read(root.join(format!("{path}.json"))).unwrap(),
            )
            .unwrap()
        };
        let pages = read("journals/archetypes");
        let prepared = journal(pages["pages"].clone());
        let rows = |path: &str| {
            let (grants, notes) = prepared.grants(&record("feats-srd", read(path)));
            assert!(notes.is_empty());
            grants
                .into_iter()
                .flat_map(|g| g.steps)
                .flat_map(|s| s.effects)
                .map(|e| {
                    let atlas_domain::Effect::Advancement(effect) = e else {
                        panic!()
                    };
                    let Advancement::Spell(spell) = *effect else {
                        panic!()
                    };
                    spell
                })
                .collect::<Vec<_>>()
        };
        for (name, mode, tradition, key) in [
            (
                "wizard",
                CastingMode::Prepared,
                SpellTradition::Arcane,
                "feats-srd:oQ6EZRFXbHWCx08C",
            ),
            (
                "bard",
                CastingMode::Repertoire,
                SpellTradition::Occult,
                "feats-srd:dIH771mt4PcVTyAs",
            ),
        ] {
            let archetype = |level: u8, feat: &str| {
                rows(&format!("feats/archetype/{name}/level-{level}/{feat}"))
            };
            let dedication = archetype(2, &format!("{name}-dedication"));
            let expected_key = Some(RecordKey::parse(key).unwrap());
            for row in &dedication {
                assert_eq!(row.archetype, expected_key);
                assert_eq!(row.mode, Some(mode));
                assert_eq!(row.tradition, Some(tradition));
            }
            if mode == CastingMode::Prepared {
                assert_eq!(dedication[0].effect, Effect::SpellbookCantrips { count: 4 });
                assert_eq!(dedication[1].effect, Effect::PrepareCantrips { count: 2 });
            } else {
                assert_eq!(
                    dedication[0].effect,
                    Effect::RepertoireCantrips { count: 2 }
                );
            }
            let mut slots = Vec::new();
            let mut signatures = Vec::new();
            let mut additions = Vec::new();
            for (level, tier) in [(4, "basic"), (12, "expert"), (18, "master")] {
                let stages = archetype(level, &format!("{tier}-{name}-spellcasting"));
                for row in stages {
                    assert_eq!(row.mode, Some(mode));
                    assert_eq!(row.tradition, Some(tradition));
                    assert_eq!(row.archetype, expected_key);
                    match row.effect {
                        Effect::SpellSlot { rank, count: 1 } => {
                            assert_eq!(
                                row.journal.unwrap().page.identity,
                                OwnedContentIdentity::Stable(PAGE.into())
                            );
                            slots.push((row.level.unwrap_or(level), rank));
                        }
                        Effect::SignatureSpell { ordinal } => {
                            signatures.push((row.level.unwrap_or(level), ordinal))
                        }
                        Effect::SpellbookAdditions { .. } | Effect::RepertoireAdditions { .. } => {
                            additions.push(row.effect)
                        }
                        _ => panic!("unresolved stage {row:?}"),
                    }
                }
            }
            assert_eq!(
                slots,
                [
                    (4, 1),
                    (6, 2),
                    (8, 3),
                    (12, 4),
                    (14, 5),
                    (16, 6),
                    (18, 7),
                    (20, 8)
                ]
            );
            if mode == CastingMode::Prepared {
                assert!(signatures.is_empty());
                assert_eq!(additions, [Effect::SpellbookAdditions { count: 2 }]);
                assert_eq!(
                    archetype(8, "arcane-breadth")[0].effect,
                    Effect::SlotCapacity {
                        increase: 1,
                        except_highest_ranks: 2
                    }
                );
            } else {
                assert_eq!(signatures, [(6, 1), (12, 2), (18, 3)]);
                assert_eq!(additions, [Effect::RepertoireAdditions { count: 1 }]);
            }
        }
        let innate = rows("feats/ancestry/elf/level-1/otherworldly-magic");
        assert_eq!(
            innate[0].effect,
            Effect::InnateCantrip {
                count: 1,
                at_will: true
            }
        );
        assert_eq!(innate[0].mode, None);
        assert_eq!(innate[0].archetype, None);
    }
}
