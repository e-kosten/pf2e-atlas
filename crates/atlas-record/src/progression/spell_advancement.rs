//! Only the reviewed inventoried providers can use these schedules. Proficiency
//! in spell attacks alone never implies access to a spell, slot or repertoire.
use super::{
    access::{ARCHETYPES_JOURNAL, description},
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
pub(super) const DECLARATIONS: &str = include_str!(concat!(env!("OUT_DIR"), "/spell_terms.json"));

mod dependencies;
mod domains;
pub use dependencies::{SpellDependency, SpellSelector};
pub use paths::SpellLearning;
mod benefits;
mod paths;
#[cfg(test)]
mod regression;
type Milestones = (&'static [(Option<u8>, u8)], u8);
fn milestones(level: u8) -> Option<(&'static str, Milestones)> {
    match level {
        4 => Some(("Basic", (&[(None, 1), (Some(6), 2), (Some(8), 3)], 1))),
        12 => Some(("Expert", (&[(None, 4), (Some(14), 5), (Some(16), 6)], 2))),
        18 => Some(("Master", (&[(None, 7), (Some(20), 8)], 3))),
        _ => None,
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
    fn shared_terms(&self, key: &RecordKey) -> Option<&str> {
        self.source(key)?.shared_terms.as_deref()
    }

    fn selection(
        &self,
        key: &RecordKey,
        receipt: &atlas_domain::Receipt,
    ) -> Option<atlas_domain::SpellSelection> {
        let (pool, rank, _) = receipt.spell.as_ref()?.choice_terms()?;
        let row = self.source(key)?;
        let occurrences = if row.occurrences.is_empty() {
            Vec::new()
        } else {
            let (_, first) = row.member(&receipt.target)?;
            row.occurrences
                .iter()
                .copied()
                .filter(|pick| Some(pick.minimum_level) >= first)
                .collect()
        };
        Some(atlas_domain::SpellSelection {
            occurrences,
            admission: None,
            suppliers: row
                .resolved
                .indirect
                .get(&receipt.target)
                .cloned()
                .unwrap_or_default(),
            domain: row.resolved.domains_by_spell.get(&receipt.target).cloned(),
            owner: row.parent.clone().unwrap_or_else(|| key.clone()),
            extension: row.parent.as_ref().map(|_| key.clone()),
            field: receipt.field.clone(),
            pool,
            rank,
        })
    }
    /// Class schedule governing a dependent list selection. The source
    /// record need not contain any spell names of its own.
    fn selection_class(&self, key: &RecordKey) -> Option<RecordKey> {
        let name = self.source(key)?.class_name.as_deref()?;
        let class = super::class_sources::CLASSES
            .iter()
            .find(|c| c.slug.eq_ignore_ascii_case(name))?;
        RecordKey::parse(&format!("classes:{}", class.id)).ok()
    }
    fn spell_class(&self, key: &RecordKey) -> Option<&str> {
        let rule = self.source(key)?;
        if rule.resolved.spells.is_empty() && rule.resolved.curriculum.is_empty() {
            return None;
        }
        rule.class_name.as_deref()
    }
    pub fn named(
        &self,
        record: &SourceBackedRecord,
        hash: &str,
        links: &[super::ProficiencyLink],
        receiver: impl Fn(&RecordKey, atlas_domain::SpellBenefit, Option<&str>) -> bool,
    ) -> Result<Vec<super::awards::Award>, String> {
        let key = record.key();
        match sources::check(self, key, hash)? {
            None => Ok(vec![]),
            Some(row) if row.kind == sources::Kind::Domain && self.evidence.domains.is_empty() => {
                Err(format!("Missing or changed Domains journal for {key}"))
            }
            Some(row) => {
                if let Some(sources::Inherit::Order(explorer)) = &row.inherit
                    && (self.order_explorer.as_ref() != Some(explorer)
                        || !row
                            .resolved
                            .indirect
                            .values()
                            .flatten()
                            .all(|k| self.orders.contains(k)))
                {
                    return Err(format!("Missing or changed order source for {key}"));
                }
                if let Some(branch) = &row.journal_branch {
                    // The journal owns the roster. The feature owns the prompt.
                    if self.archetype_hash.as_ref() != Some(&branch.digest)
                        || branch.page.is_empty()
                        || row.branch.is_none()
                        || row.branches.len() != row.resolved.spells.len()
                        || row.resolved.written_names.len() != row.resolved.spells.len()
                        || self.source(&branch.producer).is_none_or(|other| {
                            other.branch != row.branch || other.branches != row.branches
                        })
                    {
                        return Err(format!("Missing or changed journal roster for {key}"));
                    }
                } else if !row.resolved.written_names.is_empty() {
                    let html = super::access::description_text(record)
                        .ok_or_else(|| format!("Missing spell evidence on {key}"))?;
                    let text = Html::parse_fragment(html)
                        .root_element()
                        .text()
                        .collect::<String>()
                        .to_lowercase();
                    if row
                        .resolved
                        .written_names
                        .values()
                        .any(|name| !text.contains(&name.to_lowercase()))
                    {
                        return Err(format!("Missing written spell name on {key}"));
                    }
                }
                let mut awards = row.awards(key, links, |target, benefit| {
                    receiver(
                        target,
                        benefit,
                        row.resolved.written_names.get(target).map(String::as_str),
                    )
                })?;
                // Determine the relationship from the full source before any
                // request narrows or pages the awards.
                let choices = awards
                    .iter()
                    .filter_map(|a| {
                        let benefit = a.receipt.spell.as_ref()?;
                        (benefit.choice_terms()?.0 == atlas_domain::SpellPool::Named)
                            .then(|| benefit.change())
                    })
                    .collect::<Vec<_>>();
                for award in &mut awards {
                    award.proof.alongside_choice = award.receipt.role
                        == atlas_domain::ReceiptRole::Automatic
                        && award.condition.is_none()
                        && award
                            .receipt
                            .spell
                            .as_ref()
                            .is_some_and(|b| choices.contains(&b.change()));
                    award.proof.spell_selection = self.selection(key, &award.receipt);
                    award.proof.member_tradition = row.member_tradition(&award.receipt.target);
                    award.proof.spell_class = self.spell_class(key).map(str::to_owned);
                    award.proof.shared_terms = self.shared_terms(key).map(str::to_owned);
                }
                Ok(awards)
            }
        }
    }
}
const PAGE: &str = "DOc3Pf8wmVxanTIv";
const JOURNAL_TEXT: &str = "/text/content";
#[derive(Default, Clone)]
pub struct SpellAdvancementPreparation {
    order_explorer: Option<RecordKey>,
    orders: std::collections::BTreeSet<RecordKey>,
    paths: std::collections::BTreeMap<RecordKey, paths::PreparedPath>,
    path_links: std::collections::BTreeMap<
        RecordKey,
        Vec<crate::source_content::ContentReferenceOccurrence>,
    >,
    journal: Option<PreparedSourceContent>,
    evidence: sources::Evidence,
    archetype_hash: Option<String>,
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

impl SpellAdvancementPreparation {
    /// Read just the owned text page used by the reviewed links. A duplicate
    /// page has no stable locator, so cannot silently win by source order.
    fn from_journal(record: &SourceBackedRecord, resolver: &mut SourceReferenceIndex) -> Self {
        let mut state = Self::default();
        if record.key().to_string() == ARCHETYPES_JOURNAL {
            let owner = OwnedContentLocator {
                collection: "/pages".into(),
                identity: OwnedContentIdentity::Stable(PAGE.into()),
            };
            resolver.insert_source(record.key(), record.source());
            state.journal = prepared(record, vec![owner], JOURNAL_TEXT, resolver);
        }
        state
    }

    pub fn observe(
        &mut self,
        rules: &super::RuleInputs<'_>,
        hash: &str,
        decisions: &super::decisions::Decisions,
    ) {
        use atlas_domain::BuildChoice;
        let record = rules.record();
        let key = record.key();
        self.evidence.observe(rules, hash, decisions);
        match key.pack().as_str() {
            "classfeatures" => {
                if self.source(key).is_some_and(|r| {
                    r.role == Some(sources::Member::Focus(atlas_domain::FocusSpell::Order))
                        && r.source_hash == hash
                }) && super::decisions::member(rules)
                    .is_some_and(|m| m.families.contains(&BuildChoice::Order))
                {
                    self.orders.insert(key.clone());
                }
                return;
            }
            "feats-srd" => {
                if let Some((position, _)) = rules.prompt("order")
                    && decisions.routes(key).iter().any(|route| {
                        route.choice == Some(BuildChoice::Order)
                            && route.mode == super::decisions::Terms::AdditionalOrder
                            && route.positions == [position]
                            && route.picks == 1
                    })
                {
                    self.order_explorer = Some(key.clone());
                }
                return;
            }
            "journals" => {}
            _ => return,
        }
        if record.key().to_string() == ARCHETYPES_JOURNAL {
            let state = Self::from_journal(record, &mut SourceReferenceIndex::default());
            self.archetype_hash = Some(hash.to_owned());
            self.journal = state.journal;
        }
    }

    pub fn grants(&self, record: &SourceBackedRecord) -> (Vec<Grant>, Vec<SpellAdvancement>) {
        self.paths
            .get(record.key())
            .map(|p| (p.grants.clone(), p.unresolved.clone()))
            .unwrap_or_default()
    }

    fn section(
        &self,
        links: &[crate::source_content::ContentReferenceOccurrence],
        heading: &str,
    ) -> Option<(SpellScheduleEvidence, String)> {
        let journal = self.journal.as_ref()?;
        let fragment = crate::source_record::foundry_slug(heading);
        let mut links = links.iter().filter(|l| {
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

// Real resolved references are the input to roster assertions. No test copy
// of a production roster, and deliberately observe providers before targets.
#[cfg(test)]
pub(in crate::progression) fn pinned() -> &'static SpellAdvancementPreparation {
    static PREP: std::sync::LazyLock<SpellAdvancementPreparation> =
        std::sync::LazyLock::new(|| {
            use crate::progression::{
                RuleInputs,
                decisions::Decisions,
                tests::{record, visit},
            };
            use atlas_foundry_model::{SourceContext, admit_document_source};
            use sha2::{Digest, Sha256};
            let root = std::path::PathBuf::from(std::env::var_os("ATLAS_PF2E_SOURCE").unwrap())
                .join("packs/pf2e");
            let mut state = SpellAdvancementPreparation::default();
            let mut decisions = Decisions::default();
            let mut resolver = SourceReferenceIndex::default();
            let mut records = vec![];
            let mut add = |r: SourceBackedRecord, bytes: Vec<u8>| {
                let hash = format!("{:x}", Sha256::digest(bytes));
                let rules = RuleInputs::read(&r);
                decisions.observe(&rules, &hash);
                state.observe(&rules, &hash, &decisions);
                resolver.insert_source(r.key(), r.source());
                if state.needs_links(r.key()) {
                    records.push(r)
                }
            };
            for name in ["archetypes", "domains"] {
                let bytes = std::fs::read(root.join(format!("journals/{name}.json"))).unwrap();
                let doc = admit_document_source(
                    "JournalEntry",
                    SourceContext::new("journals", "spell journal", "$"),
                    &bytes,
                )
                .unwrap()
                .model
                .unwrap();
                add(SourceBackedRecord::new("journals", doc).unwrap(), bytes);
            }
            for (dir, pack) in [
                ("feats", "feats-srd"),
                ("equipment", "equipment-srd"),
                ("class-features", "classfeatures"),
                ("classes", "classes"),
                ("boons-and-curses", "boons-and-curses"),
                ("backgrounds", "backgrounds"),
                ("actions", "actionspf2e"),
                ("familiar-abilities", "familiar-abilities"),
                ("adventure-specific-actions", "adventure-specific-actions"),
                ("campaign-effects", "campaign-effects"),
                ("heritages", "heritages"),
                ("pathfinder-society-boons", "pathfinder-society-boons"),
                ("spells", "spells-srd"),
            ] {
                visit(&root.join(dir), &mut |path, value| {
                    let k = format!("{pack}:{}", value["_id"].as_str().unwrap());
                    if matches!(pack, "spells-srd" | "classfeatures" | "feats-srd")
                        || sources::review(&RecordKey::parse(&k).unwrap()).is_some()
                    {
                        add(record(pack, value), std::fs::read(path).unwrap());
                    }
                });
            }
            for record in records {
                let mut pages = vec![vec![]];
                let _ = record
                    .visit_immediate_journal_pages(|owner, _| pages.push(vec![owner.clone()]));
                for owners in pages {
                    let field = if owners.is_empty() {
                        description()
                    } else {
                        JOURNAL_TEXT
                    };
                    if let Some(body) = prepared(&record, owners, field, &resolver) {
                        state.observe_references(&record, &body.locator, &body.references)
                    }
                }
            }
            state.finish().unwrap();
            state
        });
    &PREP
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::progression::tests::record;
    use atlas_foundry_model::{SourceContext, admit_document_source};
    use serde_json::{Value, json};

    fn journal(pages: Value, provider: &SourceBackedRecord) -> SpellAdvancementPreparation {
        let data = json!({"_id":"vx5FGEG34AxI2dow","name":"Archetypes","pages":pages});
        let model = admit_document_source(
            "JournalEntry",
            SourceContext::new("journals", "spellcasting fixture", "$"),
            &serde_json::to_vec(&data).unwrap(),
        )
        .unwrap()
        .model
        .unwrap();
        let mut resolver = SourceReferenceIndex::default();
        let mut prep = SpellAdvancementPreparation::from_journal(
            &SourceBackedRecord::new("journals", model).unwrap(),
            &mut resolver,
        );
        let mut row = sources::review(provider.key()).unwrap().clone();
        row.threshold = Some(18);
        prep.evidence.rows.insert(provider.key().clone(), row);
        let body = prepared(provider, vec![], description(), &resolver).unwrap();
        prep.observe_references(provider, &body.locator, &body.references);
        prep.prepare_paths().unwrap();
        prep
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
        let prepared = journal(json!([page]), &provider);
        let (grants, notes) = prepared.grants(&provider);
        assert_eq!(notes.len(), 1);
        assert!(notes[0].written.contains("learning"));
        assert!(prepared.learning(provider.key()).is_none());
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
        unresolved(journal(json!([page]), &master("expert-spellcasting-feat")).grants(&provider));
        unresolved(journal(json!([]), &provider).grants(&provider));
        unresolved(journal(json!([page, page]), &provider).grants(&provider));
        let mut changed = page;
        changed["text"]["content"] = json!(
            changed["text"]["content"]
                .as_str()
                .unwrap()
                .replace("8th-rank", "9th-rank")
        );
        unresolved(journal(json!([changed]), &provider).grants(&provider));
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

        let prepared = pinned();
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
            let rule = dedication[0].effect.pick().unwrap();
            use atlas_domain::{SpellChange as Change, SpellPool as Pool, SpellRank as Rank};
            assert_eq!(rule.learned_rank, Rank::Cantrip);
            if mode == CastingMode::Prepared {
                assert_eq!(
                    (rule.change, rule.pool, rule.count),
                    (Change::Book, Pool::Common, 4)
                );
                assert_eq!(
                    dedication[1].effect,
                    Effect::PrepareCantrips {
                        count: 2,
                        pool: Pool::Spellbook
                    }
                );
            } else {
                assert_eq!(
                    (rule.change, rule.pool, rule.count),
                    (Change::Repertoire, Pool::CommonOrLearned, 2)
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
                        Effect::RankAdditions { study, count, .. } => {
                            let change = match study {
                                atlas_domain::RankStudy::Repertoire { .. } => Change::Repertoire,
                                atlas_domain::RankStudy::Book { store, .. } => store.destination(),
                            };
                            additions.push((change, Some(count)))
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
                assert_eq!(additions, [(Change::Book, Some(2))]);
                assert_eq!(
                    archetype(8, "arcane-breadth")[0].effect,
                    Effect::SlotCapacity {
                        increase: 1,
                        except_highest_ranks: 2
                    }
                );
            } else {
                assert_eq!(signatures, [(6, 1), (12, 2), (18, 3)]);
                assert_eq!(additions, [(Change::Repertoire, Some(1))]);
            }
        }
        use atlas_domain::{
            SpellChange as Change, SpellOperation as Op, SpellPool as Pool, SpellRank as Rank,
        };
        for (path, pool, change) in [
            (
                "cleric/basic-cleric-spellcasting",
                Pool::DeitySpells,
                Change::Preparation,
            ),
            (
                "animist/level-4/basic-animist-spellcasting",
                Pool::BondedApparition,
                Change::Preparation,
            ),
            (
                "animist/level-8/apparition-magic",
                Pool::BondedApparition,
                Change::Capacity,
            ),
            (
                "red-mantis-assassin/basic-red-mantis-magic",
                Pool::RedMantisSchool,
                Change::Preparation,
            ),
            (
                "red-mantis-assassin/vernai-training",
                Pool::RedMantisSchool,
                Change::Capacity,
            ),
        ] {
            let stages = rows(&format!("feats/archetype/{path}"));
            let mut scoped = stages.iter().filter_map(|stage| match stage.effect {
                Effect::Contribution { rule } if rule.operation.change() == change => Some(rule),
                _ => None,
            });
            let terms = scoped.next().unwrap_or_else(|| panic!("{path}"));
            assert!(scoped.next().is_none());
            if change == Change::Capacity {
                assert_eq!(
                    terms.operation,
                    Op::AdditionalSlots {
                        count: 1,
                        pool,
                        slot_rank: Rank::EachAvailable,
                        limit: atlas_domain::CapacityTerms::ExcludeHighest { count: 2 }
                    }
                );
                assert_eq!(stages.len(), 1);
            } else {
                assert!(
                    matches!(terms.operation,Op::Preparation{pool:value,slot_rank:Rank::EachAvailable,amount:atlas_domain::SpellAmount::Permission,..} if value==pool)
                );
                assert_eq!(
                    stages
                        .iter()
                        .filter(|s| matches!(s.effect, Effect::SpellSlot { .. }))
                        .count(),
                    3
                );
            }
        }
        for (path, change, rank) in [
            (
                "witch/basic-witch-spellcasting",
                Change::Familiar,
                Rank::Exact { rank: 2 },
            ),
            (
                "necromancer/level-4/basic-necromancer-spellcasting",
                Change::Dirge,
                Rank::Through { maximum: 2 },
            ),
        ] {
            let path = format!("feats/archetype/{path}");
            let provider = record("feats-srd", read(&path));
            let stages = rows(&path);
            assert!(
                stages
                    .iter()
                    .any(|s| matches!(s.effect, Effect::RankAdditions { .. }))
            );
            for source in stages
                .iter()
                .filter(|s| matches!(s.effect, Effect::RankAdditions { .. }))
            {
                let slot = stages
                    .iter()
                    .find(|s| {
                        s.tradition == source.tradition
                            && matches!(s.effect, Effect::SpellSlot { rank: 2, .. })
                    })
                    .unwrap();
                let offer = prepared
                    .learning(provider.key())
                    .unwrap()
                    .triggered_learning(slot, source)
                    .unwrap();
                let pick = offer.effect.pick().unwrap();
                assert_eq!(
                    (pick.change, pick.learned_rank, pick.trigger),
                    (change, rank, atlas_domain::SpellTrigger::NewRank)
                );
            }
        }
        for (path, pool, count, wording) in [
            (
                "animist/level-2/animist-dedication",
                Pool::CommonOrAccess,
                2,
                "have access to",
            ),
            (
                "red-mantis-assassin/basic-red-mantis-magic",
                Pool::CommonOrAccess,
                2,
                "have access to",
            ),
            (
                "cleric/cleric-dedication",
                Pool::CommonOrAccess,
                2,
                "have access to",
            ),
            (
                "druid/level-2/druid-dedication",
                Pool::CommonOrLearned,
                2,
                "learned or discovered",
            ),
            (
                "magus/magus-dedication",
                Pool::Spellbook,
                2,
                "from your spellbook",
            ),
            (
                "necromancer/level-2/necromancer-dedication",
                Pool::Dirge,
                2,
                "from your dirge",
            ),
            (
                "witch/witch-dedication",
                Pool::Familiar,
                1,
                "from your familiar",
            ),
            (
                "hedge-mage/level-2/hedge-mage-dedication",
                Pool::Keepsake,
                2,
                "from your keepsake",
            ),
            (
                "infernal-pactbreaker/level-2/infernal-pactbreaker-dedication",
                Pool::ContractFolio,
                2,
                "from your contract folio",
            ),
        ] {
            let stages = rows(&format!("feats/archetype/{path}"));
            let daily = stages
                .iter()
                .filter(|s| matches!(s.effect, Effect::PrepareCantrips { .. }))
                .collect::<Vec<_>>();
            assert!(!daily.is_empty(), "{path}");
            for stage in daily {
                assert_eq!(
                    stage.effect,
                    Effect::PrepareCantrips { count, pool },
                    "{path}"
                );
                assert!(stage.written.contains(wording), "{path}: {}", stage.written);
            }
            for stage in &stages {
                assert!(
                    !stage.written.contains("new rank")
                        && !stage.written.contains("rank limit")
                        && !stage.written.contains("bounded spellcasting"),
                    "{path}: {}",
                    stage.written
                );
            }
        }
        let oracle = rows("feats/archetype/oracle/oracle-dedication");
        let [stage] = oracle.as_slice() else {
            panic!("one cantrip offer")
        };
        let rule = stage.effect.pick().unwrap();
        assert_eq!(
            (rule.learned_rank, rule.pool, rule.filter, rule.count),
            (
                Rank::Cantrip,
                Pool::CommonOrLearned,
                atlas_domain::SpellListFilter::Ordinary,
                2
            )
        );
        assert!(!stage.written.contains("mystery"));
        let basic = rows("feats/archetype/oracle/basic-oracle-spellcasting");
        assert!(basic.iter().any(|s| matches!(
            s.effect,
            Effect::RankAdditions {
                study: atlas_domain::RankStudy::Repertoire {
                    filter: atlas_domain::SpellListFilter::MysteryGiftPool
                },
                ..
            }
        )));
        let mut grants = vec![];
        let mut notes = vec![];
        prepared.benefits(
            &record(
                "feats-srd",
                read("feats/ancestry/elf/level-1/otherworldly-magic"),
            ),
            None,
            &mut grants,
            &mut notes,
        );
        assert!(notes.is_empty());
        let atlas_domain::Effect::Advancement(advancement) = &grants[0].steps[0].effects[0] else {
            panic!()
        };
        let Advancement::Spell(innate) = advancement.as_ref() else {
            panic!()
        };
        let Effect::Contribution { rule } = innate.effect else {
            panic!()
        };
        assert_eq!(rule.operation.change(), atlas_domain::SpellChange::Innate);
        assert_eq!(rule.operation.picks(), Some(1));
        assert!(matches!(
            rule.operation,
            atlas_domain::SpellOperation::ChooseInnate {
                uses: atlas_domain::InnateUses::AtWill,
                cast_rank: atlas_domain::SpellRank::HalfLevelUp,
                ..
            }
        ));
        assert_eq!(innate.tradition, Some(SpellTradition::Arcane));
        assert_eq!(innate.mode, None);
        assert_eq!(innate.archetype, None);
    }
}
