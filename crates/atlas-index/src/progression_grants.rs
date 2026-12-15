//! Verified schedule and fixed dedication facts shared within an admitted read.
use crate::{
    IndexError, ProgressionAccessKind, SourceRelationshipDirection, SqliteIndexReader,
    progression::indexed_key, reference_pack_applies,
};
use atlas_domain::RecordKey;
use atlas_record::{
    progression::{
        access::{checked_class_grant_level, feat_facts, grants_fixed_feat},
        class_sources::{CLASSES, verified_class},
    },
    source_content::SourceContentLocator,
    source_record::{ItemSourceView, SourceBackedRecord, SourceNodeView},
};
use rusqlite::params_from_iter;
use std::{
    cell::RefCell,
    collections::{BTreeMap, btree_map::Entry},
    sync::Arc,
};

const FIXED_FEAT_GRANT_CANDIDATE: &str = "r.pack_id='feats-srd'
    AND r.document_kind='Item' AND r.source_type='feat'
    AND o.field_path GLOB '/system/rules/*/uuid'
    AND (SELECT count(DISTINCT tm.value) FROM trait_members tm
         WHERE tm.record_key=r.key AND tm.owners_json='[]'
           AND tm.value IN ('archetype', 'dedication'))=2";

/// An admitted, checked grant, with one fact per authored occurrence.
#[derive(Debug, PartialEq, Eq)]
pub struct CheckedProgressionGrant {
    pub target: RecordKey,
    pub kind: ProgressionAccessKind,
    pub level: Option<u8>,
    pub evidence: SourceContentLocator,
    source_id: i64,
    target_id: i64,
    occurrence_id: i64,
}

impl CheckedProgressionGrant {
    pub fn occurrence_id(&self) -> i64 {
        self.occurrence_id
    }
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum GrantScope {
    All,
    Incoming(RecordKey),
    Outgoing(RecordKey),
    Classes(Vec<RecordKey>),
}

impl GrantScope {
    fn at(key: &RecordKey, direction: SourceRelationshipDirection) -> Self {
        match direction {
            SourceRelationshipDirection::Incoming => Self::Incoming(key.clone()),
            SourceRelationshipDirection::Outgoing => Self::Outgoing(key.clone()),
        }
    }
}

struct CheckedGrantBatch {
    facts: Arc<[CheckedProgressionGrant]>,
    sql_input: Option<String>,
}

pub(crate) type SelectionPools = Vec<(
    RecordKey,
    atlas_record::progression::access::selectable::Pool,
    u8,
)>;
#[derive(Default)]
pub(crate) struct ProgressionGrantCache {
    pub(super) substitutions:
        RefCell<BTreeMap<RecordKey, crate::progression_substitutions::SubstitutionReview>>,
    pub(crate) ambition_members: std::cell::OnceCell<String>,
    pub(crate) paragon_members: std::cell::OnceCell<String>,
    pub(crate) selections: std::cell::OnceCell<SelectionPools>,
    batches: RefCell<BTreeMap<GrantScope, CheckedGrantBatch>>,
    pub(super) provider_sources: RefCell<BTreeMap<RecordKey, Arc<SourceBackedRecord>>>,
}

struct GrantCandidate {
    source_id: i64,
    target_id: i64,
    occurrence_id: i64,
    target: RecordKey,
    field: String,
    authored_target: String,
}

impl GrantCandidate {
    fn check(self, source: &SourceBackedRecord) -> Option<CheckedProgressionGrant> {
        if atlas_record::progression::feat_substitutions()
            .any(|claim| claim.reserves_rule(source, &self.field, &self.target))
        {
            return None;
        }
        let (kind, level) = if source.key().pack().as_str() == "classes" {
            (
                ProgressionAccessKind::ScheduledGrant,
                checked_class_grant_level(source, &self.field, &self.authored_target)?,
            )
        } else if grants_fixed_feat(source, &self.field, &self.authored_target) {
            (
                ProgressionAccessKind::FixedGrant,
                feat_facts(source).map(|(level, _, _, _)| level),
            )
        } else {
            return None;
        };
        Some(CheckedProgressionGrant {
            target: self.target,
            kind,
            level,
            evidence: SourceContentLocator {
                record: source.key().clone(),
                owners: Vec::new(),
                field: self.field,
            },
            source_id: self.source_id,
            target_id: self.target_id,
            occurrence_id: self.occurrence_id,
        })
    }
}

impl SqliteIndexReader {
    /// Read checked grants incident on one exact record in the given direction.
    pub fn checked_progression_grants(
        &self,
        key: &RecordKey,
        direction: SourceRelationshipDirection,
    ) -> Result<Arc<[CheckedProgressionGrant]>, IndexError> {
        self.with_checked_grants(GrantScope::at(key, direction), |batch| {
            Ok(Arc::clone(&batch.facts))
        })
    }

    /// Bound the checked schedule read to the native providers of one selected page.
    pub fn checked_class_schedules(
        &self,
        keys: &[RecordKey],
    ) -> Result<Arc<[CheckedProgressionGrant]>, IndexError> {
        if keys.len() > CLASSES.len() || keys.iter().any(|key| key.pack().as_str() != "classes") {
            return Err(IndexError::Invalid(
                "invalid progression class selection".into(),
            ));
        }
        match keys {
            [] => Ok(Arc::from([])),
            [key] => self.checked_progression_grants(key, SourceRelationshipDirection::Outgoing),
            _ => self.with_checked_grants(GrantScope::Classes(keys.to_vec()), |batch| {
                Ok(Arc::clone(&batch.facts))
            }),
        }
    }

    pub(crate) fn progression_grant_input(
        &self,
        endpoint: Option<(&RecordKey, SourceRelationshipDirection)>,
    ) -> Result<String, IndexError> {
        let scope = endpoint.map_or(GrantScope::All, |(key, direction)| {
            GrantScope::at(key, direction)
        });
        self.with_checked_grants(scope, |batch| {
            if let Some(input) = &batch.sql_input {
                return Ok(input.clone());
            }
            let rows = batch
                .facts
                .iter()
                .map(|grant| {
                    (
                        grant.source_id,
                        grant.target_id,
                        grant.kind,
                        grant.occurrence_id,
                        grant.level,
                        &grant.evidence,
                    )
                })
                .collect::<Vec<_>>();
            let input = serde_json::to_string(&rows)?;
            batch.sql_input = Some(input.clone());
            Ok(input)
        })
    }

    fn with_checked_grants<T>(
        &self,
        scope: GrantScope,
        read: impl FnOnce(&mut CheckedGrantBatch) -> Result<T, IndexError>,
    ) -> Result<T, IndexError> {
        let mut batches = self.progression_grants.batches.borrow_mut();
        let batch = match batches.entry(scope) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => {
                let facts = self.load_checked_grants(entry.key())?.into();
                entry.insert(CheckedGrantBatch {
                    facts,
                    sql_input: None,
                })
            }
        };
        read(batch)
    }

    pub(crate) fn progression_pack_applies(&self, key: &RecordKey) -> bool {
        reference_pack_applies(
            self.context().reference_preparation.as_ref(),
            "pf2e",
            key.pack().as_str(),
        )
    }

    fn load_checked_grants(
        &self,
        scope: &GrantScope,
    ) -> Result<Vec<CheckedProgressionGrant>, IndexError> {
        let (position, key) = match scope {
            GrantScope::All => ("", None),
            GrantScope::Incoming(key) => ("t.key=?1 AND", Some(key)),
            GrantScope::Outgoing(key) => ("r.key=?1 AND", Some(key)),
            GrantScope::Classes(_) => ("r.key IN (SELECT value FROM json_each(?1)) AND", None),
        };
        if key.is_some_and(|key| !self.progression_pack_applies(key)) {
            return Ok(Vec::new());
        }
        let key = match scope {
            GrantScope::Classes(keys) => Some(serde_json::to_string(
                &keys.iter().map(ToString::to_string).collect::<Vec<_>>(),
            )?),
            _ => key.map(ToString::to_string),
        };
        let sql = format!(
            "SELECT o.record_id,o.target_record_id,o.occurrence_id,r.key,r.content_hash,t.key,
                    o.field_path,o.authored_target
             FROM relationship_occurrences o JOIN records r ON r.record_id=o.record_id
             JOIN records t ON t.record_id=o.target_record_id
             WHERE {position} o.kind='DeclaredGrant' AND o.origin='structured'
               AND o.resolution='resolved_record' AND o.authored_target IS NOT NULL
               AND o.owners_json='[]' AND r.record_id<>t.record_id AND t.document_kind<>'Macro'
               AND ((r.pack_id='classes' AND r.document_kind='Item' AND r.source_type='class'
                    AND o.field_path GLOB '/system/items/*/uuid')
                 OR ({FIXED_FEAT_GRANT_CANDIDATE}))"
        );
        self.count_statement();
        let mut statement = self.native()?.prepare_cached(&sql)?;
        let mut rows = statement.query(params_from_iter(key.iter()))?;
        let mut candidates = BTreeMap::<_, Vec<_>>::new();
        while let Some(row) = rows.next()? {
            let source = indexed_key(row.get(3)?)?;
            let target = indexed_key(row.get(5)?)?;
            if !self.progression_pack_applies(&source) || !self.progression_pack_applies(&target) {
                continue;
            }
            if source.pack().as_str() == "classes" {
                let hash: String = row.get(4)?;
                if !CLASSES
                    .iter()
                    .any(|class| class.id == source.id().as_str() && class.sha256 == hash)
                {
                    continue;
                }
            }
            candidates.entry(source).or_default().push(GrantCandidate {
                source_id: row.get(0)?,
                target_id: row.get(1)?,
                occurrence_id: row.get(2)?,
                target,
                field: row.get(6)?,
                authored_target: row.get(7)?,
            });
        }

        let mut providers = self.progression_grants.provider_sources.borrow_mut();
        let mut grants = Vec::new();
        candidates.retain(|key, entries| {
            if let Some(source) = providers.get(key) {
                grants.extend(entries.drain(..).filter_map(|entry| entry.check(source)));
                false
            } else {
                true
            }
        });
        let keys = candidates.keys().cloned().collect::<Vec<_>>();
        for batch in keys.chunks(256) {
            let sources = self.read_source_records(batch)?;
            if sources.len() != batch.len() {
                return Err(IndexError::Invalid(
                    "progression grant provider has no source snapshot".into(),
                ));
            }
            for source in sources {
                let entries = candidates.remove(source.key()).ok_or_else(|| {
                    IndexError::Invalid(
                        "progression grant provider differs from its candidate".into(),
                    )
                })?;
                let before = grants.len();
                grants.extend(entries.into_iter().filter_map(|entry| entry.check(&source)));
                // Reuse only admitted incident providers. A broad search over
                // all grant candidates must not retain the corpus of feat bodies.
                if source.key().pack().as_str() == "classes"
                    || (key.is_some() && before < grants.len() && providers.len() < 256)
                {
                    providers.insert(source.key().clone(), Arc::new(source));
                }
            }
        }
        grants.sort_by_key(|grant| grant.occurrence_id);
        Ok(grants)
    }

    /// Share bodies already decoded by the checked-grant reader in this
    /// snapshot. Fetch only remaining providers selected for qualification.
    pub fn progression_grant_sources(
        &self,
        keys: &[RecordKey],
    ) -> Result<BTreeMap<RecordKey, Arc<SourceBackedRecord>>, IndexError> {
        if keys.len() > 256 {
            return Err(IndexError::Limit(
                "grant provider batch exceeds 256 records".into(),
            ));
        }
        let providers = self.progression_grants.provider_sources.borrow();
        let mut selected = BTreeMap::new();
        let mut missing = Vec::new();
        for key in keys {
            if let Some(source) = providers.get(key) {
                selected.insert(key.clone(), Arc::clone(source));
            } else {
                missing.push(key.clone());
            }
        }
        for source in self.read_source_records(&missing)? {
            selected.insert(source.key().clone(), Arc::new(source));
        }
        Ok(selected)
    }

    /// Read feat slot levels from the same verified class body used to check its grants.
    pub fn progression_class_feat_levels(&self, key: &RecordKey) -> Result<Vec<u64>, IndexError> {
        let mut classes = self.progression_grants.provider_sources.borrow_mut();
        let source = match classes.entry(key.clone()) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => {
                if key.pack().as_str() != "classes" || !self.progression_pack_applies(key) {
                    return Ok(Vec::new());
                }
                let Some(summary) = self.read_summary(key)? else {
                    return Ok(Vec::new());
                };
                if verified_class(&summary).is_none() {
                    return Ok(Vec::new());
                }
                let source = self.read_source_record(key)?.ok_or_else(|| {
                    IndexError::Invalid("verified progression class has no source snapshot".into())
                })?;
                entry.insert(Arc::new(source))
            }
        };
        let SourceNodeView::Item(ItemSourceView::ClassSource(class)) =
            SourceNodeView::from(source.source())
        else {
            return Ok(Vec::new());
        };
        Ok(class
            .system
            .as_value()
            .and_then(|system| system.class_feat_levels.as_value())
            .and_then(|levels| levels.value.as_value())
            .into_iter()
            .flatten()
            .filter_map(|level| level.as_u64())
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{foundation_tests::record, test_support::open_reader};
    use serde_json::json;

    #[test]
    fn scheduled_grant_verifies_the_exact_declaration_without_requiring_a_level() {
        let authored_target = "Compendium.pf2e.classfeatures.Item.grantedfeat00001";
        let class = record(
            "classes",
            "Item",
            json!({
                "_id": "classfixture0001", "name": "Class Fixture", "type": "class",
                "system": {"items": {"fixture": {"uuid": authored_target}}}
            }),
        );
        let candidate = |field: &str, authored_target: &str| GrantCandidate {
            source_id: 1,
            target_id: 2,
            occurrence_id: 3,
            target: "classfeatures:grantedfeat00001".parse().unwrap(),
            field: field.into(),
            authored_target: authored_target.into(),
        };
        let field = "/system/items/fixture/uuid";
        let checked = candidate(field, authored_target)
            .check(&class.record)
            .unwrap();
        assert_eq!(checked.kind, ProgressionAccessKind::ScheduledGrant);
        assert_eq!(checked.level, None);
        assert_eq!(checked.evidence.field, field);
        assert_eq!(checked.evidence.record, *class.record.key());
        assert!(
            candidate(field, "Compendium.pf2e.classfeatures.Item.otherfeat0000001")
                .check(&class.record)
                .is_none()
        );
        assert!(
            candidate("/system/items/missing/uuid", authored_target)
                .check(&class.record)
                .is_none()
        );
    }

    #[test]
    #[ignore = "requires the pinned full corpus path in ATLAS_PROGRESSION_CORPUS"]
    fn checked_schedule_batch_matches_single_provider_reads_and_reuses_bodies() {
        let path = std::env::var_os("ATLAS_PROGRESSION_CORPUS").unwrap();
        let reader = open_reader(&path).unwrap();
        let classes = [
            "classes:8zn3cD6GSmoo1LW4",
            "classes:bYDXk9HUMKOuym9h",
            "classes:RwjIZzIxzPpUglnK",
        ]
        .map(|key| RecordKey::parse(key).unwrap());
        let batch = reader.checked_class_schedules(&classes).unwrap();
        let metrics = reader.read_metrics();
        assert_eq!(metrics.source_body_decodes, 3);
        assert!(Arc::ptr_eq(
            &batch,
            &reader.checked_class_schedules(&classes).unwrap()
        ));
        assert_eq!(reader.read_metrics(), metrics);
        assert_eq!(
            reader.progression_grant_sources(&classes).unwrap().len(),
            classes.len()
        );
        for key in classes {
            let one = reader
                .checked_class_schedules(std::slice::from_ref(&key))
                .unwrap();
            assert!(!one.is_empty());
            assert!(
                batch
                    .iter()
                    .filter(|grant| grant.evidence.record == key)
                    .eq(one.iter())
            );
        }
        assert_eq!(
            reader.read_metrics().source_body_decodes,
            metrics.source_body_decodes
        );
        assert!(
            reader
                .checked_class_schedules(&[RecordKey::parse("feats-srd:N7dTFxpjXGn4ddq8").unwrap()])
                .is_err()
        );
    }

    #[test]
    #[ignore = "requires the pinned full corpus path in ATLAS_PROGRESSION_CORPUS"]
    fn pinned_fighter_grants_and_slots_share_one_verified_class_decode() {
        let path = std::env::var_os("ATLAS_PROGRESSION_CORPUS").unwrap();
        let fighter = "classes:8zn3cD6GSmoo1LW4".parse().unwrap();
        let reactive_strike = "classfeatures:hmShTfPOcTaKgbf4".parse().unwrap();
        for slots_first in [false, true] {
            let reader = open_reader(&path).unwrap();
            let slots = || reader.progression_class_feat_levels(&fighter).unwrap();
            let grants = || {
                reader
                    .checked_progression_grants(&fighter, SourceRelationshipDirection::Outgoing)
                    .unwrap()
            };
            if slots_first {
                assert!(slots().contains(&1));
            }
            let checked = grants();
            assert!(checked.iter().any(|grant| {
                grant.kind == ProgressionAccessKind::ScheduledGrant
                    && grant.target == reactive_strike
                    && grant.level == Some(1)
                    && grant.evidence.field == "/system/items/EYY9w/uuid"
            }));
            assert!(slots().contains(&1));
            let metrics = reader.read_metrics();
            assert_eq!(metrics.source_body_decodes, 1);
            assert!(Arc::ptr_eq(&checked, &grants()));
            assert!(slots().contains(&1));
            assert_eq!(reader.read_metrics(), metrics);
        }
    }
}
