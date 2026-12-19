//! Compact derived occurrences. Detailed guards belong to the source interpreter.
use crate::IndexError;
use atlas_domain::{OutcomeTiming, OutcomeTrigger};
use atlas_record::progression::timing;
fn trigger_name(trigger: OutcomeTrigger) -> &'static str {
    match trigger {
        OutcomeTrigger::Acquisition => "acquisition",
        OutcomeTrigger::DailyPreparations => "daily_preparations",
        OutcomeTrigger::Level => "level",
        OutcomeTrigger::Event => "event",
        OutcomeTrigger::Unknown => "unknown",
    }
}
fn read_timing(row: &rusqlite::Row<'_>, column: usize) -> rusqlite::Result<OutcomeTiming> {
    let trigger = match row.get_ref(column)?.as_str()? {
        "acquisition" => OutcomeTrigger::Acquisition,
        "daily_preparations" => OutcomeTrigger::DailyPreparations,
        "level" => OutcomeTrigger::Level,
        "event" => OutcomeTrigger::Event,
        "unknown" => OutcomeTrigger::Unknown,
        _ => return Err(rusqlite::Error::InvalidQuery),
    };
    Ok(OutcomeTiming {
        trigger,
        earliest_level: row.get(column + 1)?,
    })
}
use atlas_domain::ProficiencyGrant;
use atlas_domain::{ActorSave, ClassProficiency, ProficiencySubject};
use atlas_domain::{
    Advancement, ChangeOperation, DeferredGrant, ProgressionOutcome as Effect, RecordKey,
    SpellAdvancementEffect as Spell,
};
use atlas_record::progression::{
    OutcomeDuration, OutcomeSelection, ProficiencyOutcome, skill_rank_subject_key,
};
use atlas_record::{
    progression::{
        self, DeferredGrantPreparation, SpellAdvancementPreparation, access::ARCHETYPES_JOURNAL,
    },
    source_record::SourceBackedRecord,
};
use rusqlite::{Connection, params};
use std::collections::BTreeMap;

#[derive(PartialEq, Eq)]
pub(super) struct Row {
    ordinal: usize,
    field: String,
    producer: Option<usize>,
    option: Option<usize>,
    target: String,
    subject: String,
    rank: Option<u8>,
    operation: String,
    binding: Option<String>,
    selection: String,
    duration: String,
    level: Option<u8>,
    timing: OutcomeTiming,
}

fn searchable_subject(subject: &ProficiencySubject) -> Result<String, IndexError> {
    use ProficiencySubject::*;
    Ok(match subject {
        RestrictedLore { .. } => return Err(stale()),
        Skill { name } | Lore { name } => name.to_lowercase(),
        Perception => "perception".into(),
        SavingThrow { save } => match save {
            ActorSave::Fortitude => "fortitude",
            ActorSave::Reflex => "reflex",
            ActorSave::Will => "will",
        }
        .into(),
        ClassCategory { category } => match category {
            ClassProficiency::Simple => "simple",
            ClassProficiency::Martial => "martial",
            ClassProficiency::Advanced => "advanced",
            ClassProficiency::Unarmed => "unarmed",
            ClassProficiency::Unarmored => "unarmored",
            ClassProficiency::Light => "light",
            ClassProficiency::Medium => "medium",
            ClassProficiency::Heavy => "heavy",
        }
        .into(),
        Spellcasting => "spellcasting".into(),
        ClassDc { class } => format!("{class} class dc"),
        MartialFirearms => "martial firearms".into(),
        SkillGroup {
            group: atlas_domain::SkillGroup::AnyLore,
        } => "any lore".into(),
        SkillGroup {
            group: atlas_domain::SkillGroup::UndeadLore,
        } => "lore about a specific type of undead".into(),
        SkillGroup { .. } | TraditionSkill { .. } => {
            return Err(IndexError::Invalid("unbound proficiency outcome".into()));
        }
    })
}

fn selection_name(selection: OutcomeSelection) -> &'static str {
    match selection {
        OutcomeSelection::Fixed => "fixed",
        OutcomeSelection::Named => "named",
        OutcomeSelection::Automatic => "automatic",
        OutcomeSelection::Open => "open",
    }
}
fn proficiency_operation(p: &ProficiencyOutcome) -> &'static str {
    if p.increase_from().is_some() {
        "proficiency_increase"
    } else {
        "proficiency_floor"
    }
}

fn proficiency_rows(grants: &[ProficiencyGrant]) -> Result<Vec<Row>, IndexError> {
    grants
        .iter()
        .flat_map(|g| g.branches())
        .flat_map(|(_, b)| b.outcomes().map(move |p| (p, b.timing)))
        .enumerate()
        .map(|(ordinal, (g, timing))| {
            Ok(Row {
                ordinal,
                field: g.field.clone(),
                producer: g.producer,
                option: g.option,
                target: skill_rank_subject_key(g.subject.clone(), g.rank)?,
                subject: searchable_subject(&g.subject)?,
                binding: None,
                operation: proficiency_operation(&g).into(),
                rank: Some(g.rank.value()),
                selection: selection_name(g.selection).into(),
                duration: match g.lifetime.duration() {
                    OutcomeDuration::Permanent => "permanent",
                    OutcomeDuration::Temporary => "temporary",
                    OutcomeDuration::Unknown => "unknown",
                }
                .into(),
                level: g.level,
                timing,
            })
        })
        .collect()
}

pub(super) fn matches(c: &Connection, id: i64, expected: &[Row]) -> Result<bool, IndexError> {
    let mut stmt=c.prepare_cached(
        "SELECT ordinal,field_path,producer,option_index,target_subject,subject,rank,selection,duration,level,operation,binding_json,timing,earliest_level
         FROM progression_outcomes WHERE owner_record_id=? ORDER BY ordinal")?;
    let actual = stmt
        .query_map([id], |r| {
            Ok(Row {
                ordinal: r.get(0)?,
                field: r.get(1)?,
                producer: r.get(2)?,
                option: r.get(3)?,
                target: r.get(4)?,
                subject: r.get(5)?,
                rank: r.get(6)?,
                selection: r.get(7)?,
                duration: r.get(8)?,
                level: r.get(9)?,
                operation: r.get(10)?,
                binding: r.get(11)?,
                timing: read_timing(r, 12)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(actual == expected)
}

pub(super) fn replace(c: &Connection, id: i64, rows: &[Row]) -> Result<(), IndexError> {
    c.execute(
        "DELETE FROM progression_outcomes WHERE owner_record_id=?",
        [id],
    )?;
    let mut insert = c.prepare_cached(
        "INSERT INTO progression_outcomes(owner_record_id,ordinal,field_path,producer,option_index,
         target_subject,operation,subject,rank,selection,duration,level,binding_json,timing,earliest_level)
         VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)",
    )?;
    for row in rows {
        insert.execute(params![
            id,
            row.ordinal,
            row.field,
            row.producer,
            row.option,
            row.target,
            row.operation,
            row.subject,
            row.rank,
            row.selection,
            row.duration,
            row.level,
            row.binding,
            trigger_name(row.timing.trigger),
            row.timing.earliest_level
        ])?;
    }
    Ok(())
}

#[derive(Default)]
pub(crate) struct Preparation {
    support: progression::ProficiencySupport,
    spells: SpellAdvancementPreparation,
    deferred: DeferredGrantPreparation,
}
pub(crate) struct Prepared<'a> {
    support: &'a progression::ProficiencySupport,
    spells: &'a SpellAdvancementPreparation,
    deferred: BTreeMap<RecordKey, Vec<DeferredGrant>>,
}

impl Preparation {
    pub(crate) fn observe(&mut self, record: &SourceBackedRecord) {
        if record.key().to_string() == ARCHETYPES_JOURNAL {
            self.spells = SpellAdvancementPreparation::from_journal(record);
        }
        self.support.observe(record);
        self.deferred.observe(record);
    }
    pub(crate) fn finish(&self) -> Prepared<'_> {
        Prepared {
            support: &self.support,
            spells: &self.spells,
            deferred: self.deferred.finish(),
        }
    }
}

fn local_effects(
    record: &SourceBackedRecord,
    spells: &SpellAdvancementPreparation,
) -> Vec<Advancement> {
    let mut facts = progression::capabilities::from_record(record);
    facts.extend(
        spells
            .for_record(record)
            .into_iter()
            .filter(|s| !matches!(s.effect, Spell::UnresolvedSchedule))
            .map(Advancement::Spell),
    );
    facts
}

// One ordered query vocabulary and an exhaustive projection. The SQL
// constraint remains independent so drift fails on publication.
const DEFERRED_GRANT: &str = "deferred_grant";
macro_rules! effect_operations {
    (capabilities { $($change:pat => $cap:literal,)* }
     spells { $($spell:pat => $name:literal,)* }) => {
        pub(crate) const EFFECT_OPERATIONS: &[&str] = &[$($cap,)* $($name,)* DEFERRED_GRANT];
        fn operation(effect: &Advancement) -> Option<&'static str> {
            Some(match effect {
                Advancement::Capability(c) => match c.operation { $($change => $cap,)* },
                Advancement::Spell(s) => match s.effect {
                    $($spell => $name,)*
                    Spell::UnresolvedSchedule => return None,
                },
            })
        }
    };
}

effect_operations! {
    capabilities {
        ChangeOperation::Grant => "grant",
        ChangeOperation::Choose { .. } => "choose",
        ChangeOperation::SpeedFloor { .. } => "speed_floor",
        ChangeOperation::InheritCategory { .. } => "inherit_category",
        ChangeOperation::BaseCapacity { .. } => "base_capacity",
        ChangeOperation::AdditionalCapacity { .. } => "additional_capacity",
        ChangeOperation::Suppress => "suppress",
        ChangeOperation::Replace { .. } => "replace",
    }
    spells {
        Spell::SpellbookCantrips { .. } => "spellbook_cantrips",
        Spell::PrepareCantrips { .. } => "prepare_cantrips",
        Spell::RepertoireCantrips { .. } => "repertoire_cantrips",
        Spell::SpellbookAdditions { .. } => "spellbook_additions",
        Spell::RepertoireAdditions { .. } => "repertoire_additions",
        Spell::SpellSlot { .. } => "spell_slot",
        Spell::SlotCapacity { .. } => "slot_capacity",
        Spell::InnateCantrip { .. } => "innate_cantrip",
        Spell::SignatureSpell { .. } => "signature_spell",
    }
}

impl Prepared<'_> {
    pub(crate) fn project(
        &self,
        record: &SourceBackedRecord,
        content: &[atlas_record::source_record::SourceContentOutcome],
        relationships: &[atlas_record::source_record::SourceRelationshipOccurrence],
    ) -> Result<Vec<Row>, IndexError> {
        let provider = timing::provider_level(record);
        let links = if progression::ProficiencySupport::needs_links(record) {
            progression::ProficiencyLink::prepared(content, relationships)
        } else {
            vec![]
        };
        let mut rows =
            proficiency_rows(&self.support.interpret_with_links(record, &links).0.grants)?;
        for effect in local_effects(record, self.spells) {
            let target = effect.target();
            let selection = selection_name(effect.selection());
            let duration = match &effect {
                Advancement::Capability(c) => c.lifetime.duration(),
                Advancement::Spell(_) => OutcomeDuration::Permanent,
            };
            rows.push(Row {
                field: effect.field().into(),
                ordinal: rows.len(),
                producer: None,
                option: None,
                rank: None,
                operation: operation(&effect)
                    .ok_or_else(|| {
                        IndexError::Invalid("cannot index an unresolved spell schedule".into())
                    })?
                    .into(),
                binding: None,
                level: effect.level(),
                timing: timing::advancement(provider, &effect),
                selection: selection.into(),
                duration: match duration {
                    OutcomeDuration::Temporary => "temporary",
                    OutcomeDuration::Permanent => "permanent",
                    OutcomeDuration::Unknown => "unknown",
                }
                .into(),
                subject: target.search_term(),
                target: progression::capability_key(target)?,
            });
        }
        for grant in self.deferred.get(record.key()).into_iter().flatten() {
            rows.push(Row {
                field: grant.field.clone(),
                ordinal: rows.len(),
                producer: grant.selector,
                option: None,
                rank: None,
                operation: DEFERRED_GRANT.into(),
                binding: Some(serde_json::to_string(grant)?),
                level: grant.level,
                timing: timing::deferred(grant.level),
                selection: selection_name(grant.selection()).into(),
                duration: "permanent".into(),
                subject: grant.target.to_string(),
                target: grant.target.to_string(),
            });
        }
        Ok(rows)
    }
}

// The compact projection points into a deterministic sequence. Rehydrate
// the selected page only. A deferred binding spans two records and retains
// both source addresses, established during publication and replay.
pub(crate) struct Witness {
    broad_only: bool,
    timing: OutcomeTiming,
    pub owner: RecordKey,
    pub ordinal: usize,
    pub target: String,
    pub operation: String,
    pub binding: Option<String>,
}
impl Witness {
    fn into_path(self, outcome: Effect) -> crate::OutcomePath {
        crate::OutcomePath {
            record: self.owner,
            timing: self.timing,
            subject: self.target,
            ordinal: self.ordinal,
            outcome,
            broad_only: self.broad_only,
        }
    }
    pub(crate) fn read(row: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
        let key: String = row.get(0)?;
        let owner = RecordKey::parse(&key).map_err(|_| rusqlite::Error::InvalidQuery)?;
        Ok(Self {
            owner,
            broad_only: row.get(5)?,
            ordinal: row.get(1)?,
            target: row.get(2)?,
            operation: row.get(3)?,
            binding: row.get(4)?,
            timing: read_timing(row, 6)?,
        })
    }
}

impl crate::SqliteIndexReader {
    fn admitted_spells(&self) -> Result<SpellAdvancementPreparation, IndexError> {
        let journal = crate::progression::indexed_key(ARCHETYPES_JOURNAL.to_owned())?;
        if self.progression_pack_applies(&journal)
            && let Some(source) = self.read_source_record(&journal)?
        {
            return Ok(SpellAdvancementPreparation::from_journal(&source));
        }
        Ok(SpellAdvancementPreparation::default())
    }

    pub(super) fn proficiency_support<'a>(
        &self,
        sources: impl IntoIterator<Item = &'a SourceBackedRecord>,
    ) -> Result<progression::ProficiencySupport, IndexError> {
        let mut support = progression::ProficiencySupport::default();
        let dependencies = sources
            .into_iter()
            .flat_map(progression::ProficiencySupport::dependencies)
            .collect::<std::collections::BTreeSet<_>>();
        if !dependencies.is_empty() {
            let requested = dependencies.into_iter().cloned().collect::<Vec<_>>();
            for source in self.read_source_records(&requested)? {
                if self.progression_pack_applies(source.key()) {
                    support.observe(&source);
                }
            }
        }
        Ok(support)
    }

    /// One replay path for single providers and reverse pages. An admitted
    /// substitution already includes its proficiency evidence.
    fn outcome_providers(
        &self,
        keys: &[RecordKey],
    ) -> Result<
        Vec<(
            std::sync::Arc<SourceBackedRecord>,
            progression::ProficiencyEvidence,
        )>,
        IndexError,
    > {
        let mut checked = self.substitution_evidence(keys)?;
        let records = self.progression_grant_sources(keys)?;
        let pending = records
            .values()
            .map(|r| r.as_ref())
            .filter(|r| !checked.contains_key(r.key()));
        let support = self.proficiency_support(pending.clone())?;
        let owners = pending
            .filter(|r| progression::ProficiencySupport::needs_links(r))
            .map(|r| r.key().clone())
            .collect::<Vec<_>>();
        let links = self.proficiency_links(&owners)?;
        Ok(records
            .into_values()
            .map(|source| {
                let evidence = checked.remove(source.key()).unwrap_or_else(|| {
                    let refs = links
                        .get(source.key())
                        .map_or(&[][..], |p| p.links.as_slice());
                    support.interpret_with_links(&source, refs).0
                });
                (source, evidence)
            })
            .collect())
    }

    pub(crate) fn provider_outcomes(
        &self,
        key: &RecordKey,
        offset: usize,
        limit: usize,
    ) -> Result<crate::OutcomePage, IndexError> {
        let mut page = crate::OutcomePage::default();
        if !self.progression_pack_applies(key) {
            return Ok(page);
        }
        let keys = std::slice::from_ref(key);
        let Some((source, evidence)) = self.outcome_providers(keys)?.pop() else {
            return Ok(page);
        };
        let provider = timing::provider_level(&source);
        let grants = evidence.grants;
        let diagnostics = evidence.diagnostics;
        if offset == 0 {
            page.diagnostics = diagnostics;
        }
        let grant_count = grants.len();
        self.count_statement();
        let mut statement=self.native()?.prepare_cached(
            "SELECT ordinal,operation,target_subject,timing,earliest_level FROM progression_outcomes
             WHERE owner_record_id=(SELECT record_id FROM records WHERE key=?1)
             AND operation IN ('proficiency_floor','proficiency_increase') ORDER BY ordinal")?;
        let mut rows = statement.query([key.to_string()])?;
        let mut ordinal = 0;
        for (position, grant) in grants.into_iter().enumerate() {
            let visible = position >= offset && position - offset < limit;
            for (alternative, branch) in grant.branches() {
                let expected = branch.timing;
                for effect in branch.outcomes() {
                    let row = rows.next()?.ok_or_else(stale)?;

                    let subject = skill_rank_subject_key(effect.subject.clone(), effect.rank)?;
                    if ordinal != row.get::<_, usize>(0)?
                        || proficiency_operation(&effect)
                            != row.get_ref(1)?.as_str().map_err(|_| stale())?
                        || subject != row.get_ref(2)?.as_str().map_err(|_| stale())?
                        || expected != read_timing(row, 3)?
                    {
                        return Err(stale());
                    }

                    if visible && branch.effect.members.is_empty() {
                        let effect = grant.occurrence(alternative, effect);
                        page.entries.push(crate::OutcomePath {
                            broad_only: false,
                            record: key.clone(),
                            ordinal,
                            subject,
                            timing: expected,
                            outcome: Effect::Proficiency(Box::new(effect)),
                        });
                    }
                    ordinal += 1;
                }
            }
            if visible {
                page.grants.push(grant);
            }
        }
        if rows.next()?.is_some() {
            return Err(stale());
        }
        drop(rows);
        let remaining = limit - page.grants.len();
        if grant_count > offset.saturating_add(limit) {
            page.has_more = true;
            return Ok(page);
        }
        let (witnesses, more) = self.outcome_witnesses(
            &key.to_string(),
            true,
            offset.saturating_sub(grant_count),
            remaining,
        )?;
        page.has_more = more;
        if remaining == 0 {
            return Ok(page);
        }
        let mut spells = SpellAdvancementPreparation::default();
        if needs_spells(&witnesses)
            || spells
                .for_record(&source)
                .iter()
                .any(|s| matches!(s.effect, Spell::UnresolvedSchedule))
        {
            spells = self.admitted_spells()?;
        }
        if offset <= grant_count {
            page.unresolved = spells
                .for_record(&source)
                .into_iter()
                .filter(|s| matches!(s.effect, Spell::UnresolvedSchedule))
                .collect();
        }
        if !witnesses.is_empty() {
            let effects = local_effects(&source, &spells);
            for w in witnesses {
                if w.binding.is_some() {
                    page.entries.push(w.deferred()?);
                } else {
                    let a = effects
                        .get(w.ordinal.checked_sub(ordinal).ok_or_else(stale)?)
                        .ok_or_else(stale)?;
                    page.entries.push(w.checked(
                        Effect::Advancement(a.clone()),
                        timing::advancement(provider, a),
                    )?);
                }
            }
        }
        Ok(page)
    }

    pub(crate) fn resolve_outcomes(
        &self,
        witnesses: Vec<Witness>,
    ) -> Result<Vec<crate::OutcomePath>, IndexError> {
        let spells = if needs_spells(&witnesses) {
            self.admitted_spells()?
        } else {
            SpellAdvancementPreparation::default()
        };
        let mut requested = BTreeMap::<_, std::collections::BTreeSet<usize>>::new();
        for w in &witnesses {
            if w.binding.is_none() {
                requested
                    .entry(w.owner.clone())
                    .or_default()
                    .insert(w.ordinal);
            }
        }
        let mut resolved = BTreeMap::new();
        for chunk in requested.keys().cloned().collect::<Vec<_>>().chunks(256) {
            for (record, evidence) in self.outcome_providers(chunk)? {
                let key = record.key();
                let provider = timing::provider_level(&record);
                let ordinals = &requested[key];
                let grants = evidence.grants;
                let mut ordinal = 0;
                for grant in grants {
                    for (alternative, branch) in grant.branches() {
                        let end = ordinal + branch.width();
                        let time = branch.timing;
                        for i in ordinals.range(ordinal..end) {
                            let effect = branch.outcomes().nth(*i - ordinal).ok_or_else(stale)?;
                            let effect = grant.occurrence(alternative, effect);
                            resolved.insert(
                                (key.clone(), *i),
                                (Effect::Proficiency(Box::new(effect)), time),
                            );
                        }
                        ordinal = end;
                    }
                }
                if ordinals.range(ordinal..).next().is_some() {
                    for (n, a) in local_effects(&record, &spells).into_iter().enumerate() {
                        if ordinals.contains(&(ordinal + n)) {
                            resolved.insert(
                                (key.clone(), ordinal + n),
                                (
                                    Effect::Advancement(a.clone()),
                                    timing::advancement(provider, &a),
                                ),
                            );
                        }
                    }
                }
            }
        }
        witnesses
            .into_iter()
            .map(|w| {
                if w.binding.is_some() {
                    return w.deferred();
                }
                let (effect, time) = resolved
                    .remove(&(w.owner.clone(), w.ordinal))
                    .ok_or_else(stale)?;
                w.checked(effect, time)
            })
            .collect()
    }
}

fn stale() -> IndexError {
    IndexError::Invalid("progression witness no longer resolves".into())
}

fn needs_spells(witnesses: &[Witness]) -> bool {
    witnesses.iter().any(|w| {
        w.binding.is_none()
            && !w.operation.starts_with("proficiency_")
            && matches!(
                progression::capability(&w.target),
                Some(atlas_domain::Capability::Spellcasting { .. })
            )
    })
}

impl Witness {
    fn deferred(self) -> Result<crate::OutcomePath, IndexError> {
        let grant: DeferredGrant =
            serde_json::from_str(self.binding.as_deref().ok_or_else(stale)?)?;
        if self.timing != timing::deferred(grant.level)
            || grant.provider != self.owner
            || grant.target.to_string() != self.target
            || self.operation != DEFERRED_GRANT
        {
            return Err(stale());
        }
        Ok(self.into_path(Effect::Deferred(grant)))
    }
    fn checked(
        self,
        effect: Effect,
        expected: OutcomeTiming,
    ) -> Result<crate::OutcomePath, IndexError> {
        let valid = match &effect {
            Effect::Proficiency(p) => {
                self.timing == expected
                    && self.operation == proficiency_operation(p)
                    && skill_rank_subject_key(p.subject.clone(), p.rank)? == self.target
            }
            Effect::Advancement(a) => {
                self.timing == expected
                    && Some(self.operation.as_str()) == operation(a)
                    && progression::capability_key(a.target())? == self.target
            }
            Effect::Deferred(_) => false,
        };
        valid.then(|| self.into_path(effect)).ok_or_else(stale)
    }
}
