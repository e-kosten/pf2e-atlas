//! Publication assembles a provider once. The same complete grants supply
//! searchable rows, creation projections and both connection directions.
use crate::{
    IndexError, SqliteIndexReader,
    progression::indexed_key,
    progression_paths::{SelectorPreparation, membership_terms},
};
use atlas_domain::{
    Advancement, CompanionCapability, DeferredGrant, ProficiencyAlternative, RecordKey,
    SpellAdvancementEffect,
};
use atlas_record::{
    progression::{
        self, CreationInput, CreationProjection, CreationSupplement,
        access::ARCHETYPES_JOURNAL,
        awards::{self, ReceiptReceiver},
        class_sources::ClassPreparation,
        companions::{CompanionEvidence, CompanionOwners, CompanionProvider, catalogs},
        grants::{Choice, Effect, Grant},
        timing,
    },
    source_record::{SourceBackedRecord, SourceRelationshipKind, SourceRelationshipOccurrence},
};
use rusqlite::Connection;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(crate) struct Preparation {
    owners: CompanionOwners,
    support: progression::ProficiencySupport,
    spells: progression::SpellAdvancementPreparation,
    deferred: progression::DeferredGrantPreparation,
    selectors: SelectorPreparation,
    classes: ClassPreparation,
    receivers: BTreeMap<RecordKey, ReceiptReceiver>,
    companions: BTreeMap<RecordKey, CompanionEvidence>,
}

pub(crate) struct Prepared<'a> {
    inputs: &'a Preparation,
    deferred: BTreeMap<RecordKey, Vec<DeferredGrant>>,
    companions: BTreeMap<RecordKey, Vec<(CompanionCapability, CompanionProvider)>>,
}

fn invalid() -> IndexError {
    IndexError::Invalid("invalid prepared progression address".into())
}

impl Preparation {
    pub fn observe<'r>(
        &mut self,
        record: &'r SourceBackedRecord,
        hash: &str,
    ) -> progression::RuleInputs<'r> {
        self.owners.observe(record);
        let rules = progression::RuleInputs::read(record);
        self.classes.observe(&rules, hash);
        if record.key().to_string() == ARCHETYPES_JOURNAL {
            self.spells = progression::SpellAdvancementPreparation::from_journal(record);
        }
        self.support.observe(&rules);
        self.deferred.observe(&rules);
        self.selectors.observe(&rules);
        if let Some(receiver) = ReceiptReceiver::from_source(&rules) {
            self.receivers.insert(record.key().clone(), receiver);
        }
        rules
    }

    pub fn needs_links(record: &SourceBackedRecord) -> Result<bool, IndexError> {
        Ok(record.key().pack().as_str() == "classes"
            || catalogs()
                .map_err(|e| IndexError::Invalid(e.into()))?
                .values()
                .any(|catalog| catalog.keys().any(|key| key == record.key())))
    }

    pub fn observe_links(
        &mut self,
        rules: &progression::RuleInputs<'_>,
        hash: &str,
        links: &[SourceRelationshipOccurrence],
    ) {
        let record = rules.record();
        if record.key().pack().as_str() == "classes" {
            self.classes.observe_slots(
                record,
                hash,
                &progression::ProficiencyLink::prepared(&[], links),
            );
        }
        if let Some(evidence) = CompanionEvidence::from_record(
            rules,
            links
                .iter()
                .filter(|l| {
                    l.locator.owners.is_empty() && l.kind == SourceRelationshipKind::DeclaredGrant
                })
                .map(|l| (l.locator.field.as_str(), &l.resolution)),
        ) {
            self.companions.insert(record.key().clone(), evidence);
        }
    }

    pub fn finish(&self) -> Result<Prepared<'_>, IndexError> {
        let mut companions = BTreeMap::<_, Vec<_>>::new();
        for (&capability, catalog) in catalogs().map_err(|e| IndexError::Invalid(e.into()))? {
            for provider in catalog.providers(&self.companions) {
                companions
                    .entry(provider.key.clone())
                    .or_default()
                    .push((capability, provider));
            }
        }
        Ok(Prepared {
            inputs: self,
            deferred: self.deferred.finish(&self.classes.opportunities()),
            companions,
        })
    }
}

#[derive(Default, PartialEq, Eq)]
pub(crate) struct Sections {
    pub choices: Option<String>,
    pub diagnostics: Option<String>,
    pub restrictions: Option<String>,
    pub unresolved: Option<String>,
    pub companions: Option<String>,
    pub selectors: Option<String>,
    pub membership: Option<String>,
    pub advancement: Option<String>,
    pub creation: Option<String>,
}
#[derive(Default)]
pub(crate) struct Facts {
    pub sections: Sections,
    pub choices: Vec<Choice>,
    pub grants: Vec<Grant>,
}
impl Facts {
    pub fn is_empty(&self) -> bool {
        self.grants.is_empty() && self.sections == Sections::default()
    }
}
fn encode<T: Serialize>(value: Option<&T>) -> Result<Option<String>, IndexError> {
    Ok(value.map(serde_json::to_string).transpose()?)
}
fn array<T: Serialize>(values: &[T]) -> Result<Option<String>, IndexError> {
    Ok((!values.is_empty())
        .then(|| serde_json::to_string(values))
        .transpose()?)
}
impl Prepared<'_> {
    pub fn project<'s>(
        &self,
        source: &'s crate::SourceArtifactRecordInput,
        rules: &progression::RuleInputs<'s>,
        admitted: bool,
        labels: &BTreeMap<String, String>,
    ) -> Result<(Facts, CreationProjection<'s>), IndexError> {
        let record = rules.record();
        let creation = CreationInput::read(record);
        let mut facts = Facts::default();
        let links = progression::ProficiencyLink::prepared(&source.content, &source.relationships);
        let inputs = self.inputs;
        let prepared = admitted.then(|| {
            inputs
                .support
                .interpret_with_links(rules, &links, &creation)
        });
        let mut schedule = inputs.classes.schedule(
            rules,
            &source.content_hash,
            &creation,
            &links,
            &source.content,
            prepared
                .as_ref()
                .map(|(evidence, _)| evidence.grants.as_slice()),
        );
        let Some((evidence, substitutions)) = prepared else {
            let supplement = creation.authored(rules, None);
            facts.sections.creation = encode(supplement.as_ref())?;
            facts.sections.advancement = encode(schedule.as_ref())?;
            return Ok((facts, creation.project(supplement.as_ref(), &[])));
        };
        let provider = timing::provider_level(record);
        let supplement = creation.authored(rules, Some(&evidence.grants));
        facts.sections.creation = encode(supplement.as_ref())?;
        let start = creation.project(
            supplement.as_ref(),
            evidence.grants.iter().flat_map(|g| &g.alternatives),
        );
        let receipts = awards::prepare_receipts(
            rules,
            &links,
            &substitutions,
            provider,
            &evidence,
            schedule.as_ref(),
            |key| inputs.receivers.get(key),
        );
        let header = &mut facts.sections;
        header.diagnostics = array(&evidence.diagnostics)?;
        header.restrictions = array(&progression::restricted_lore(record, &evidence))?;
        if let Some(providers) = self.companions.get(record.key()) {
            let mut providers = providers.clone();
            for (_, provider) in &mut providers {
                provider.contexts = inputs.owners.contexts(record, &source.source_path, labels);
            }
            header.companions = encode(Some(&providers))?;
        }
        header.membership = encode(membership_terms(record, &source.content).as_ref())?;
        header.selectors = encode(inputs.selectors.selectors(record.key()).as_ref())?;

        for group in evidence.grants {
            facts
                .grants
                .push(Grant::training(group, &mut facts.choices));
        }
        let mut changes = progression::capabilities::from_record(rules);
        let mut unresolved = vec![];
        for spell in inputs.spells.for_record(record) {
            if matches!(spell.effect, SpellAdvancementEffect::UnresolvedSchedule) {
                unresolved.push(spell);
            } else {
                changes.push(Advancement::Spell(spell));
            }
        }
        header.unresolved = array(&unresolved)?;
        facts.grants.extend(Grant::advancements(provider, changes));
        let earlier = self
            .deferred
            .get(record.key())
            .map_or(&[][..], Vec::as_slice);
        progression::grants::attach_receipts(
            rules,
            &mut facts.grants,
            &mut facts.choices,
            receipts,
            earlier,
            &evidence.paired_awards,
        )
        .map_err(|why| IndexError::Invalid(format!("{}: {why}", record.key())))?;
        header.choices = array(&facts.choices)?;
        if let Some(schedule) = schedule.as_mut() {
            schedule.bind(&facts.grants);
            header.advancement = encode(Some(schedule))?;
        }
        Ok((facts, start))
    }
}

pub type ProgressionCreation = (Option<CreationSupplement>, Vec<ProficiencyAlternative>);
pub(crate) type Key = (RecordKey, usize);
pub(crate) type Address = (RecordKey, usize, usize, usize);
pub(crate) type Received = (awards::PreparedReceipt, Option<DeferredGrant>);

/// Bounded by requested keys. Joining a grant by provider alone can both
/// multiply a page and associate the wrong source with a repeated receipt.
pub(crate) fn bodies(
    c: &Connection,
    keys: &BTreeSet<Key>,
) -> Result<BTreeMap<Key, Grant>, IndexError> {
    if keys.is_empty() {
        return Ok(BTreeMap::new());
    }
    let mut query = c.prepare_cached("SELECT r.key,p.part,p.grant_json FROM json_each(?1) k
       JOIN records r ON r.key=json_extract(k.value,'$[0]')
       JOIN record_progression p ON p.record_id=r.record_id AND p.part=json_extract(k.value,'$[1]') AND p.part>0")?;
    let mut result = BTreeMap::new();
    let mut rows = query.query([serde_json::to_string(keys)?])?;
    while let Some(row) = rows.next()? {
        let body = serde_json::from_str(row.get_ref(2)?.as_str().map_err(|_| invalid())?)?;
        result.insert((indexed_key(row.get(0)?)?, row.get(1)?), body);
    }
    if result.len() != keys.len() {
        return Err(invalid());
    }
    Ok(result)
}

pub(crate) fn creation_projection<'s>(
    c: &Connection,
    source: &'s crate::SourceArtifactRecordInput,
) -> Result<CreationProjection<'s>, IndexError> {
    let input = CreationInput::read(&source.record);
    if !matches!(
        atlas_record::source_record::SourceNodeView::from(source.record.source())
            .source_type()
            .value(),
        Some("class" | "background")
    ) {
        return Ok(input.project(None, &[]));
    }
    let mut starts = creation_groups(c, std::slice::from_ref(source.record.key()))?;
    let (supplement, grants) = starts.remove(source.record.key()).unwrap_or_default();
    Ok(input.project(supplement.as_ref(), &grants))
}

fn creation_groups(
    c: &Connection,
    keys: &[RecordKey],
) -> Result<BTreeMap<RecordKey, ProgressionCreation>, IndexError> {
    let mut stmt = c.prepare_cached(
        "SELECT r.key,p.creation_json,p.choices_json,g.grant_json
      FROM json_each(?1) ids JOIN records r ON r.key=ids.value
      JOIN record_progression p ON p.record_id=r.record_id AND p.part=0
      LEFT JOIN record_progression g ON g.record_id=p.record_id AND g.part>0 AND g.has_proficiency=1
      ORDER BY r.key,g.part",
    )?;
    let mut result = BTreeMap::new();
    let mut rows = stmt.query([serde_json::to_string(keys)?])?;
    let mut choices = vec![];
    while let Some(row) = rows.next()? {
        let key = indexed_key(row.get(0)?)?;
        let group = match result.entry(key) {
            std::collections::btree_map::Entry::Vacant(e) => {
                choices = decode_list(row.get(2)?)?;
                let supplement = row
                    .get::<_, Option<String>>(1)?
                    .as_deref()
                    .map(serde_json::from_str)
                    .transpose()?;
                e.insert((supplement, vec![]))
            }
            std::collections::btree_map::Entry::Occupied(e) => e.into_mut(),
        };
        if let Some(body) = row.get::<_, Option<String>>(3)? {
            group.1.extend(
                serde_json::from_str::<Grant>(&body)?
                    .rank_alternatives(&choices)
                    .ok_or_else(invalid)?,
            );
        }
    }
    Ok(result)
}

pub(crate) fn decode_list<T: serde::de::DeserializeOwned>(
    json: Option<String>,
) -> Result<Vec<T>, IndexError> {
    Ok(json
        .as_deref()
        .map(serde_json::from_str)
        .transpose()?
        .unwrap_or_default())
}
impl SqliteIndexReader {
    pub fn progression_creation(
        &self,
        keys: &[RecordKey],
    ) -> Result<BTreeMap<RecordKey, ProgressionCreation>, IndexError> {
        self.count_statement();
        creation_groups(self.native()?, keys)
    }
    pub(crate) fn read_receipts(
        &self,
        requests: &[Address],
    ) -> Result<BTreeMap<Address, Received>, IndexError> {
        let keys = requests
            .iter()
            .map(|(owner, part, ..)| (owner.clone(), *part))
            .collect();
        let grants = bodies(self.native()?, &keys)?;
        let mut result = BTreeMap::new();
        for (key, part, step, effect) in requests {
            let body = grants[&(key.clone(), *part)]
                .steps
                .get(*step)
                .ok_or_else(invalid)?;
            let Some(Effect::Receive(receipt)) = body.effects.get(*effect) else {
                return Err(invalid());
            };
            result.insert(
                (key.clone(), *part, *step, *effect),
                (receipt.at(body), receipt.binding(key, body.timing)),
            );
        }
        Ok(result)
    }
}
