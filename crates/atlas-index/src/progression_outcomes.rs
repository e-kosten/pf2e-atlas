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
use atlas_domain::{ActorSave, ClassProficiency, ProficiencyRank, ProficiencySubject};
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
use std::sync::Arc;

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
    if p.increase_from.is_some() {
        "proficiency_increase"
    } else {
        "proficiency_floor"
    }
}

fn proficiency_rows(
    provider: Option<u8>,
    grants: &[ProficiencyOutcome],
) -> Result<Vec<Row>, IndexError> {
    grants
        .iter()
        .enumerate()
        .map(|(ordinal, g)| {
            Ok(Row {
                ordinal,
                field: g.field.clone(),
                producer: g.producer,
                option: g.option,
                target: skill_rank_subject_key(g.subject.clone(), g.rank)?,
                subject: searchable_subject(&g.subject)?,
                binding: None,
                operation: proficiency_operation(g).into(),
                rank: Some(match g.rank {
                    ProficiencyRank::Trained => 1,
                    ProficiencyRank::Expert => 2,
                    ProficiencyRank::Master => 3,
                    ProficiencyRank::Legendary => 4,
                }),
                selection: selection_name(g.selection).into(),
                duration: match g.duration {
                    OutcomeDuration::Permanent => "permanent",
                    OutcomeDuration::Temporary => "temporary",
                    OutcomeDuration::Unknown => "unknown",
                }
                .into(),
                level: g.level,
                timing: timing::proficiency(provider, g),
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
    pub(crate) fn project(&self, record: &SourceBackedRecord) -> Result<Vec<Row>, IndexError> {
        let provider = timing::provider_level(record);
        let mut rows = proficiency_rows(provider, &self.support.interpret(record).outcomes)?;
        for effect in local_effects(record, self.spells) {
            let target = effect.target();
            let selection = selection_name(effect.selection());
            let duration = match &effect {
                Advancement::Capability(c) => c.duration,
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
    timing: OutcomeTiming,
    pub owner: RecordKey,
    pub ordinal: usize,
    pub target: String,
    pub operation: String,
    pub binding: Option<String>,
}
impl Witness {
    fn into_path(self, outcome: Effect, provider_effects: Arc<[Effect]>) -> crate::OutcomePath {
        crate::OutcomePath {
            record: self.owner,
            timing: self.timing,
            subject: self.target,
            ordinal: self.ordinal,
            outcome,
            provider_effects,
        }
    }
    pub(crate) fn read(row: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
        let key: String = row.get(0)?;
        let owner = RecordKey::parse(&key).map_err(|_| rusqlite::Error::InvalidQuery)?;
        Ok(Self {
            owner,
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

    pub(crate) fn resolve_outcomes(
        &self,
        witnesses: Vec<Witness>,
        owner: Option<&RecordKey>,
        page: &mut crate::OutcomePage,
    ) -> Result<Vec<crate::OutcomePath>, IndexError> {
        let mut keys = std::collections::BTreeSet::new();
        // A source with no positive witnesses may still have diagnostics.
        if let Some(owner) = owner
            && self.progression_pack_applies(owner)
        {
            keys.insert(owner.clone());
        }
        let mut needs_spells = false;
        for w in &witnesses {
            if w.binding.is_none() {
                keys.insert(w.owner.clone());
                needs_spells |= w.operation != "proficiency_floor"
                    && matches!(
                        progression::capability(&w.target),
                        Some(atlas_domain::Capability::Spellcasting { .. })
                    );
            }
        }
        let spells = if needs_spells {
            self.admitted_spells()?
        } else {
            SpellAdvancementPreparation::default()
        };
        let mut support = progression::ProficiencySupport::default();
        let dependencies = keys
            .iter()
            .flat_map(|key| {
                progression::ProficiencySupport::dependencies(key)
                    .iter()
                    .copied()
            })
            .collect::<std::collections::BTreeSet<_>>();
        if !dependencies.is_empty() {
            let requested = dependencies
                .into_iter()
                .map(|key| crate::progression::indexed_key(key.into()))
                .collect::<Result<Vec<_>, _>>()?;
            for source in self.read_source_records(&requested)? {
                if self.progression_pack_applies(source.key()) {
                    support.observe(&source);
                }
            }
        }
        let mut local = BTreeMap::new();
        for chunk in keys.into_iter().collect::<Vec<_>>().chunks(256) {
            for record in self.read_source_records(chunk)? {
                let proficiency = support.interpret(&record);
                if Some(record.key()) == owner {
                    page.diagnostics = proficiency.diagnostics;
                    let mut schedules = spells.for_record(&record);
                    if !needs_spells
                        && schedules
                            .iter()
                            .any(|s| matches!(s.effect, Spell::UnresolvedSchedule))
                    {
                        // A page of other outcomes might precede the spell schedule.
                        schedules = self.admitted_spells()?.for_record(&record);
                    }
                    page.unresolved = schedules
                        .into_iter()
                        .filter(|s| matches!(s.effect, Spell::UnresolvedSchedule))
                        .collect();
                }
                let mut effects = proficiency
                    .outcomes
                    .into_iter()
                    .map(Box::new)
                    .map(Effect::Proficiency)
                    .collect::<Vec<_>>();
                effects.extend(
                    local_effects(&record, &spells)
                        .into_iter()
                        .map(Effect::Advancement),
                );
                local.insert(
                    record.key().clone(),
                    (
                        Arc::<[Effect]>::from(effects),
                        timing::provider_level(&record),
                    ),
                );
            }
        }
        witnesses
            .into_iter()
            .map(|w| {
                let stale = || IndexError::Invalid("progression witness no longer resolves".into());
                if let Some(binding) = &w.binding {
                    let grant: DeferredGrant = serde_json::from_str(binding)?;
                    if w.timing != timing::deferred(grant.level)
                        || grant.provider != w.owner
                        || grant.target.to_string() != w.target
                        || w.operation != DEFERRED_GRANT
                    {
                        return Err(stale());
                    }
                    return Ok(w.into_path(Effect::Deferred(grant), Arc::default()));
                }
                let (effects, provider) = local.get(&w.owner).ok_or_else(stale)?;
                let effect = effects.get(w.ordinal).ok_or_else(stale)?;
                let valid = match effect {
                    Effect::Proficiency(p) => {
                        w.timing == timing::proficiency(*provider, p)
                            && w.operation == proficiency_operation(p)
                            && skill_rank_subject_key(p.subject.clone(), p.rank)? == w.target
                    }
                    Effect::Advancement(a) => {
                        w.timing == timing::advancement(*provider, a)
                            && Some(w.operation.as_str()) == operation(a)
                            && progression::capability_key(a.target())? == w.target
                    }
                    Effect::Deferred(_) => false,
                };
                valid
                    .then(|| w.into_path(effect.clone(), Arc::clone(effects)))
                    .ok_or_else(stale)
            })
            .collect()
    }
}
