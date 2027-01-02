use crate::IndexError;
use atlas_domain::{Effect, EffectAddress, OutcomeTiming, OutcomeTrigger};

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
use crate::prepared_progression::Facts;
use atlas_domain::{
    ActorSave, Advancement, ChangeOperation, ClassProficiency, ProficiencySubject, RecordKey,
    SpellAdvancementEffect as Spell,
};
use atlas_record::progression::{
    self, OutcomeDuration, OutcomeSelection, ProficiencyOutcome, skill_rank_subject_key,
};
use rusqlite::{Connection, params};

mod read;
pub(crate) use read::Witness;
fn stale() -> IndexError {
    IndexError::Invalid("progression witness no longer resolves".into())
}
#[derive(Clone, Copy, PartialEq, Eq)]
struct Address {
    effect: EffectAddress,
    member: Option<usize>,
}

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
    spell_benefit: Option<String>,
    address: Address,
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

// One ordered query vocabulary and an exhaustive projection. The SQL
// constraint remains independent so drift fails on publication.
const DEFERRED_GRANT: &str = "deferred_grant";
macro_rules! effect_operations {
    (capabilities { $($change:pat => $cap:literal,)* }
     spells { $($spell:pat => $name:literal,)* }) => {
        pub(crate) const EFFECT_OPERATIONS: &[&str] = &[$($cap,)* $($name,)* DEFERRED_GRANT,"spell_receipt"];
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

use atlas_domain::{
    BookStudy, RankStudy, RepertoireStudy, SpellContribution, SpellOperation, SpellRank,
    StudySource,
};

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
        Spell::HeightenCantrips|Spell::PrepareKnown{..}|Spell::PrepareFromList|Spell::LearnInto{..}
        |Spell::SwapOnLearning{..}|Spell::RetrainRepertoire{..}|Spell::LearnHeightenedUnlessSignature
        |Spell::SignaturePerRank|Spell::ReassignSignatureAtSameRank|Spell::Adaptation{..}=>"spell_rule",
        Spell::SpellbookAdditions {store:StudySource::Spellbook|StudySource::Keepsake, study:BookStudy::Cantrips,..}
        | Spell::Contribution { rule: SpellContribution {operation:SpellOperation::Book{learned_rank: SpellRank::Cantrip,..},..} } => "spellbook_cantrips",
        Spell::PrepareCantrips { .. } => "prepare_cantrips",
        Spell::RepertoireAdditions { study:RepertoireStudy::Cantrips|RepertoireStudy::WithoutSlots,..} => "repertoire_cantrips",
        Spell::Contribution { rule: SpellContribution {operation:SpellOperation::ChooseRepertoire{learned_rank: SpellRank::Cantrip,..},..} } => "repertoire_cantrips",
        Spell::RankAdditions { study: RankStudy::Book { store:StudySource::Spellbook|StudySource::Keepsake,.. }, .. } => "spellbook_additions",
        Spell::RankAdditions { study: RankStudy::Repertoire { .. },.. } => "repertoire_additions",
        Spell::SpellSlot { .. } => "spell_slot",
        Spell::SlotCapacity { .. } => "slot_capacity",
        Spell::Contribution { rule: SpellContribution {operation:SpellOperation::ChooseAncestryTradition{..}|SpellOperation::ChooseInnate{learned_rank: SpellRank::Cantrip,..},..} } => "innate_cantrip",
        Spell::SignatureSpell { .. } => "signature_spell",
        Spell::SpellbookAdditions{..}|Spell::RepertoireAdditions{..}|Spell::Contribution { .. } | Spell::RankAdditions { .. } | Spell::FontSlots { .. } => "spell_rule",
    }
}

fn spell_role(a: &Advancement) -> Option<String> {
    use atlas_domain::SpellChange::*;
    let role = match a {
        Advancement::Capability(c)
            if matches!(c.target, atlas_domain::Capability::SpellList { .. }) =>
        {
            List
        }
        Advancement::Capability(_) => return None,
        Advancement::Spell(s) => match s.effect {
            Spell::HeightenCantrips | Spell::LearnHeightenedUnlessSignature => Heighten,
            Spell::PrepareKnown { .. } | Spell::PrepareFromList => Preparation,
            Spell::LearnInto { .. } => Learned,
            Spell::SwapOnLearning { .. } | Spell::RetrainRepertoire { .. } => Swap,
            Spell::SignaturePerRank | Spell::ReassignSignatureAtSameRank => Signature,
            Spell::Adaptation { effect } => effect.change(),
            Spell::Contribution { rule } => rule.operation.change(),
            Spell::SpellbookAdditions { store, .. }
            | Spell::RankAdditions {
                study: RankStudy::Book { store, .. },
                ..
            } => store.destination(),
            Spell::RepertoireAdditions { .. }
            | Spell::RankAdditions {
                study: RankStudy::Repertoire { .. },
                ..
            } => Repertoire,
            Spell::PrepareCantrips { .. } => Preparation,
            Spell::SpellSlot { .. } | Spell::SlotCapacity { .. } | Spell::FontSlots { .. } => {
                Capacity
            }
            Spell::SignatureSpell { .. } => Signature,
            Spell::UnresolvedSchedule => return None,
        },
    };
    role.name().map(str::to_owned)
}
fn receipt_role(r: &atlas_domain::Receipt) -> Option<String> {
    if r.role == atlas_domain::ReceiptRole::DisplayOnly {
        return None;
    }
    r.spell.as_ref()?.change().name().map(str::to_owned)
}
fn spell_duration(d: atlas_domain::SpellDuration) -> String {
    use atlas_domain::SpellDuration::*;
    duration(match d {
        Lasting => OutcomeDuration::Permanent,
        Unknown => OutcomeDuration::Unknown,
        _ => OutcomeDuration::Temporary,
    })
}
fn duration(term: OutcomeDuration) -> String {
    match term {
        OutcomeDuration::Permanent => "permanent",
        OutcomeDuration::Temporary => "temporary",
        OutcomeDuration::Unknown => "unknown",
    }
    .to_owned()
}

#[derive(PartialEq, Eq)]
pub(super) struct Award {
    contributor: Option<RecordKey>,
    target: String,
    field: String,
    occurrence: Option<String>,
    role: Option<String>,
    lane: String,
    address: Address,
}

pub(super) struct Projection {
    rows: Vec<Row>,
    awards: Vec<Award>,
}
impl Projection {
    pub fn awards(&self) -> usize {
        self.awards.len()
    }
    pub fn len(&self) -> usize {
        self.rows.len() + self.awards.len()
    }
    pub fn from_facts(facts: &Facts) -> Result<Self, IndexError> {
        let mut rows = vec![];
        let mut awards = vec![];
        for (part, body) in facts.grants.iter().enumerate() {
            let grant = &body.grant;
            if !body.valid() {
                return Err(stale());
            }
            for (s, step) in grant.steps.iter().enumerate() {
                let timing = step.timing;
                for (e, effect) in step.effects.iter().enumerate() {
                    let address = Address {
                        effect: EffectAddress(part + 1, s, e),
                        member: None,
                    };
                    match effect {
                        Effect::Proficiency(g) => {
                            let members = grant.rank(step, g).ok_or_else(stale)?.members;
                            for (index, (subject, option)) in g.subjects(members).enumerate() {
                                let member = (!members.is_empty()).then_some(index);
                                rows.push(Row {
                                    ordinal: rows.len(),
                                    field: g.field.clone(),
                                    producer: g.producer,
                                    option,
                                    subject: searchable_subject(&subject)?,
                                    target: skill_rank_subject_key(subject, g.rank)?,
                                    operation: proficiency_operation(g).into(),
                                    spell_benefit: None,
                                    rank: Some(g.rank.value()),
                                    selection: selection_name(g.selection).into(),
                                    duration: duration(g.lifetime.duration()),
                                    level: g.level,
                                    timing,
                                    address: Address { member, ..address },
                                });
                            }
                        }
                        Effect::Advancement(value) => {
                            let a = value.as_ref();
                            let target = a.target();
                            rows.push(Row {
                                ordinal: rows.len(),
                                field: a.field().into(),
                                producer: None,
                                option: None,
                                rank: None,
                                operation: operation(a).ok_or_else(stale)?.into(),
                                spell_benefit: spell_role(a),
                                level: a.level(),
                                timing,
                                selection: selection_name(a.selection(step.condition.as_ref()))
                                    .into(),
                                duration: match a {
                                    Advancement::Capability(c) => duration(c.lifetime.duration()),
                                    Advancement::Spell(s) => spell_duration(s.effect.duration()),
                                },
                                subject: target.search_term(),
                                target: progression::capability_key(target)?,
                                address,
                            });
                        }
                        Effect::Receive(award) => {
                            awards.push(Award {
                                contributor: award
                                    .contributor
                                    .as_ref()
                                    .map(|input| input.producer.clone()),
                                target: award.target.to_string(),
                                field: award.field.clone(),
                                occurrence: award.occurrence.clone(),
                                role: award.role.as_str().map(str::to_owned),
                                lane: award.lane.as_str().into(),
                                address,
                            });
                            let benefit = receipt_role(award);
                            let input = award.contributor.as_ref();
                            if input.is_some() || benefit.is_some() {
                                rows.push(Row {
                                    ordinal: rows.len(),
                                    field: award.field.clone(),
                                    producer: input.and_then(|b| b.selector),
                                    option: None,
                                    rank: None,
                                    operation: if input.is_some() {
                                        DEFERRED_GRANT
                                    } else {
                                        "spell_receipt"
                                    }
                                    .into(),
                                    spell_benefit: benefit,
                                    level: None,
                                    timing,
                                    selection: selection_name(
                                        award
                                            .role
                                            .contributed_selection()
                                            .unwrap_or(OutcomeSelection::Fixed),
                                    )
                                    .into(),
                                    duration: award.spell.as_ref().map_or_else(
                                        || duration(OutcomeDuration::Permanent),
                                        |benefit| spell_duration(benefit.duration()),
                                    ),
                                    subject: award.target.to_string(),
                                    target: award.target.to_string(),
                                    address,
                                });
                            }
                        }
                    }
                }
            }
        }
        Ok(Self { rows, awards })
    }

    pub fn matches(&self, c: &Connection, id: i64) -> Result<bool, IndexError> {
        let mut stmt = c.prepare_cached(
            "SELECT ordinal,field_path,producer,option_index,target_subject,subject,rank,selection,duration,level,operation,
                    grant_part,step_index,effect_index,member_index,timing,earliest_level,spell_benefit
             FROM progression_outcomes WHERE owner_record_id=? ORDER BY ordinal")?;
        let mut rows = stmt.query([id])?;
        for expected in &self.rows {
            let Some(r) = rows.next()? else {
                return Ok(false);
            };
            let actual = Row {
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
                spell_benefit: r.get(17)?,
                address: Address::read(r, 11)?,
                timing: read_timing(r, 15)?,
            };
            if *expected != actual {
                return Ok(false);
            }
        }
        if rows.next()?.is_some() {
            return Ok(false);
        }
        let mut stmt = c.prepare_cached("SELECT t.key,e.field_path,e.occurrence_path,e.role,e.lane,e.ordinal,e.grant_part,e.step_index,e.effect_index,e.member_index,c.key
            FROM progression_edges e JOIN record_identity t ON t.id=e.target_record_id LEFT JOIN record_identity c ON c.id=e.contributor_record_id WHERE e.kind='award' AND e.owner_record_id=? ORDER BY e.ordinal")?;
        let mut rows = stmt.query([id])?;
        for (ordinal, expected) in self.awards.iter().enumerate() {
            let Some(r) = rows.next()? else {
                return Ok(false);
            };
            let actual = Award {
                contributor: r
                    .get::<_, Option<String>>(10)?
                    .map(crate::progression::indexed_key)
                    .transpose()?,
                target: r.get(0)?,
                field: r.get(1)?,
                occurrence: r.get(2)?,
                role: r.get(3)?,
                lane: r.get(4)?,
                address: Address::read(r, 6)?,
            };
            if *expected != actual || r.get::<_, usize>(5)? != ordinal {
                return Ok(false);
            }
        }
        Ok(rows.next()?.is_none())
    }

    pub fn replace(
        &self,
        c: &Connection,
        id: i64,
        ids: &std::collections::BTreeMap<RecordKey, i64>,
    ) -> Result<(), IndexError> {
        c.execute(
            "DELETE FROM progression_outcomes WHERE owner_record_id=?",
            [id],
        )?;
        c.execute(
            "DELETE FROM progression_edges WHERE owner_record_id=? AND kind='award'",
            [id],
        )?;
        let mut stmt = c.prepare_cached(
            "INSERT INTO progression_outcomes(
                owner_record_id,ordinal,field_path,producer,option_index,target_subject,
                operation,subject,rank,selection,duration,level,
                grant_part,step_index,effect_index,member_index,timing,earliest_level,spell_benefit)
            VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)",
        )?;
        for r in &self.rows {
            let a = r.address;
            stmt.execute(params![
                id,
                r.ordinal,
                r.field,
                r.producer,
                r.option,
                r.target,
                r.operation,
                r.subject,
                r.rank,
                r.selection,
                r.duration,
                r.level,
                a.effect.0,
                a.effect.1,
                a.effect.2,
                a.member.map_or(-1, |m| m as i64),
                trigger_name(r.timing.trigger),
                r.timing.earliest_level,
                r.spell_benefit
            ])?;
        }
        let mut stmt = c.prepare_cached(
            "INSERT INTO progression_edges(
                kind,owner_record_id,source_record_id,target_record_id,field_path,occurrence_path,
                role,lane,ordinal,grant_part,step_index,effect_index,
                member_index,contributor_record_id)
            VALUES('award',?1,?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
        )?;
        for (i, r) in self.awards.iter().enumerate() {
            let target = crate::writer::product_id(
                ids,
                &crate::progression::indexed_key(r.target.clone())?,
            )?;
            let a = r.address;
            stmt.execute(params![
                id,
                target,
                r.field,
                r.occurrence,
                r.role,
                r.lane,
                i,
                a.effect.0,
                a.effect.1,
                a.effect.2,
                a.member.map_or(-1, |m| m as i64),
                r.contributor
                    .as_ref()
                    .map(|input| crate::writer::product_id(ids, input))
                    .transpose()?
            ])?;
        }
        Ok(())
    }
}
impl Address {
    fn read(r: &rusqlite::Row<'_>, i: usize) -> rusqlite::Result<Self> {
        Ok(Self {
            effect: EffectAddress(r.get(i)?, r.get(i + 1)?, r.get(i + 2)?),
            member: match r.get::<_, i64>(i + 3)? {
                -1 => None,
                _ => Some(r.get(i + 3)?),
            },
        })
    }
}

#[cfg(test)]
mod tests;
