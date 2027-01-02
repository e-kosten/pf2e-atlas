//! One directed award lookup. Page neighbors first and load only the
//! addressed effects of the visible occurrences in a second batch.
use crate::{
    IndexError, ProgressionAccessKind, SourceRelationshipDirection, SqliteIndexReader,
    prepared_progression::bodies, progression::indexed_key, reference_pack_applies,
};
use atlas_domain::{EffectAddress, ReceiptLane, RecordKey};
use atlas_record::progression::qualification::normal::{Established, Needs, Support};
use atlas_record::{progression::awards::Award, source_content::SourceContentLocator};
use rusqlite::{Row, params};
use std::collections::BTreeMap;

#[derive(Debug, PartialEq, Eq)]
pub struct ProgressionAward {
    pub owner: RecordKey,
    pub award: Award,
    pub(crate) edge: i64,
}

impl ProgressionAward {
    pub fn public_id(&self) -> String {
        let r = &self.award.receipt;
        if r.spell.is_some() {
            let at = r.occurrence.as_deref().unwrap_or_default();
            return format!("grant:{}:{}:{at}:{}", self.owner, r.field, r.target);
        }
        format!("grant:{}", r.field)
    }

    pub fn neighbor(&self, direction: SourceRelationshipDirection) -> &RecordKey {
        match direction {
            SourceRelationshipDirection::Incoming => &self.owner,
            SourceRelationshipDirection::Outgoing => &self.award.receipt.target,
        }
    }

    pub fn evidence(&self) -> SourceContentLocator {
        SourceContentLocator {
            record: self.owner.clone(),
            owners: vec![],
            field: self.award.receipt.field.clone(),
        }
    }

    pub fn access_kind(&self) -> Option<ProgressionAccessKind> {
        match self.award.receipt.lane {
            ReceiptLane::Fixed => Some(ProgressionAccessKind::FixedGrant),
            ReceiptLane::Scheduled => Some(ProgressionAccessKind::ScheduledGrant),
            _ => None,
        }
    }
}

struct AwardWitness {
    contributor: Option<RecordKey>,
    target: RecordKey,
    lane: String,
    role: Option<String>,
    field: String,
    occurrence: Option<String>,
    address: (RecordKey, EffectAddress),
    edge: i64,
}

fn witness(row: &Row<'_>) -> Result<AwardWitness, IndexError> {
    if row.get::<_, i64>(10)? != -1 {
        return Err(IndexError::Invalid(
            "unexpected member on record award".into(),
        ));
    }
    Ok(AwardWitness {
        address: (
            indexed_key(row.get(0)?)?,
            EffectAddress(row.get(1)?, row.get(2)?, row.get(3)?),
        ),
        edge: row.get(4)?,
        target: indexed_key(row.get(5)?)?,
        contributor: row
            .get::<_, Option<String>>(11)?
            .map(indexed_key)
            .transpose()?,
        lane: row.get(6)?,
        role: row.get(7)?,
        field: row.get(8)?,
        occurrence: row.get(9)?,
    })
}

impl SqliteIndexReader {
    pub(crate) fn progression_pack_applies(&self, key: &RecordKey) -> bool {
        reference_pack_applies(
            self.context().reference_preparation.as_ref(),
            "pf2e",
            key.pack().as_str(),
        )
    }

    pub(super) fn incident_awards(
        &self,
        key: &RecordKey,
        direction: SourceRelationshipDirection,
        lane: &str,
        offset: usize,
        limit: usize,
    ) -> Result<(Vec<ProgressionAward>, bool), IndexError> {
        let (near, far, source, target) = match direction {
            SourceRelationshipDirection::Incoming => {
                ("target_record_id", "source_record_id", "v.neighbor", "?1")
            }
            SourceRelationshipDirection::Outgoing => {
                ("source_record_id", "target_record_id", "?1", "v.neighbor")
            }
        };
        let requested = limit.saturating_add(1).min(i64::MAX as usize);
        let sql=format!(
            "WITH edges AS MATERIALIZED (
                SELECT other.key neighbor,e.grant_part,e.step_index,e.effect_index,e.edge_id,
                       other.level,other.name_lookup_key,e.ordinal,
                       e.lane,e.role,e.field_path,e.occurrence_path,e.member_index,e.contributor_record_id
                FROM progression_edges e JOIN records other ON other.record_id=e.{far}
                WHERE e.kind='award' AND e.{near}=(SELECT record_id FROM records WHERE key=?1) AND {lane}
            ), visible AS (
                SELECT DISTINCT neighbor,level,name_lookup_key FROM edges
                ORDER BY level IS NULL,level,name_lookup_key,neighbor LIMIT ?2 OFFSET ?3
            )
            SELECT {source},e.grant_part,e.step_index,e.effect_index,e.edge_id,
                   {target},e.lane,e.role,e.field_path,e.occurrence_path,e.member_index,(SELECT key FROM records WHERE record_id=e.contributor_record_id)
            FROM visible v JOIN edges e ON e.neighbor=v.neighbor
            ORDER BY v.level IS NULL,v.level,v.name_lookup_key,v.neighbor,e.ordinal");
        self.count_statement();
        let mut statement = self.native()?.prepare_cached(&sql)?;
        let mut rows = statement.query(params![key.to_string(), requested, offset])?;
        let mut selected = Vec::new();
        let mut groups = 0;
        while let Some(row) = rows.next()? {
            let current = witness(row)?;
            if selected.last().is_none_or(|previous: &AwardWitness| {
                previous.address.0 != current.address.0 || previous.target != current.target
            }) {
                groups += 1;
                if groups > limit {
                    break;
                }
            }
            selected.push(current);
        }
        Ok((self.awards(selected)?, groups > limit))
    }

    fn awards(&self, witnesses: Vec<AwardWitness>) -> Result<Vec<ProgressionAward>, IndexError> {
        if witnesses.is_empty() {
            return Ok(Vec::new());
        }
        let keys = witnesses
            .iter()
            .map(|w| (w.address.0.clone(), w.address.1.0))
            .collect();
        self.count_statement();
        let grants = bodies(self.native()?, &keys)?;
        let mut seen = std::collections::BTreeSet::new();
        witnesses
            .into_iter()
            .map(|w| {
                let (owner, EffectAddress(part, step, effect)) = w.address;
                let invalid = || IndexError::Invalid("unresolved or repeated award witness".into());
                let (key, grant) = grants.get_key_value(&(owner, part)).ok_or_else(invalid)?;
                if !seen.insert((key, step, effect)) {
                    return Err(invalid());
                }
                let award = grant
                    .award(EffectAddress(part, step, effect))
                    .ok_or_else(invalid)?;
                let receipt = &award.receipt;
                if receipt.target != w.target
                    || receipt.contributor.as_ref().map(|b| &b.producer) != w.contributor.as_ref()
                    || receipt.lane.as_str() != w.lane
                    || receipt.role.as_str() != w.role.as_deref()
                    || receipt.field != w.field
                    || receipt.occurrence != w.occurrence
                {
                    return Err(IndexError::Invalid(
                        "addressed receipt disagrees with its award witness".into(),
                    ));
                }
                Ok(ProgressionAward {
                    owner: key.0.clone(),
                    award,
                    edge: w.edge,
                })
            })
            .collect()
    }

    /// The pool picker needs membership alone. Do not decode the bodies of
    /// all class features just to advertise the pool.
    pub fn progression_grant_kinds(
        &self,
        key: &RecordKey,
    ) -> Result<Vec<ProgressionAccessKind>, IndexError> {
        self.count_statement();
        let mut stmt = self.native()?.prepare_cached(
            "SELECT DISTINCT lane FROM progression_edges WHERE kind='award' AND lane IN ('fixed','scheduled')
             AND source_record_id=(SELECT record_id FROM records WHERE key=?1)")?;
        let values =
            stmt.query_map([key.to_string()], |row| match row.get_ref(0)?.as_str()? {
                "fixed" => Ok(ProgressionAccessKind::FixedGrant),
                "scheduled" => Ok(ProgressionAccessKind::ScheduledGrant),
                _ => Err(rusqlite::Error::InvalidQuery),
            })?;
        Ok(values.collect::<Result<_, _>>()?)
    }

    /// Collect only class slots and grant parts addressed by this selected
    /// page. The class roster, receipt and effect must agree on the same slot.
    /// A choice supplied by a fixed feature (e.g. Divine Font) does not make
    /// the feature optional. Support::scheduled checks the class slot itself.
    pub fn normal_entry(
        &self,
        needs: &BTreeMap<RecordKey, Needs>,
    ) -> Result<BTreeMap<RecordKey, Vec<Support>>, IndexError> {
        use atlas_record::progression::class_sources::ClassFeature;
        let requests = needs
            .iter()
            .filter(|(_, n)| n.training || !n.features.is_empty() || !n.companions.is_empty())
            .map(|(k, n)| (k, &n.features, n.training, &n.companions))
            .collect::<Vec<_>>();
        if requests.is_empty() {
            return Ok(BTreeMap::new());
        }
        self.count_statement();
        let mut statement = self.native()?.prepare_cached(
            "WITH selected AS MATERIALIZED (
               SELECT r.key,r.name,r.level,r.record_id,h.companions_json,
                      json_extract(h.advancement_json,'$.features.value') features,
                      json_extract(k.value,'$[1]') wanted,
                      json_extract(k.value,'$[2]') training,
                      json_extract(k.value,'$[3]') companions
               FROM json_each(?1) k
               JOIN records r ON r.key=json_extract(k.value,'$[0]')
               JOIN record_progression h ON h.record_id=r.record_id AND h.part=0
               WHERE (r.source_type='class' AND json_extract(h.advancement_json,'$.slug') IS NOT NULL)
                 OR (r.source_type='feat' AND h.companions_json IS NOT NULL)
             ), slots AS (
               SELECT p.key, f.value feature, t.name, t.level, h.companions_json, p.wanted, p.companions,
                      count(*) OVER (PARTITION BY p.key,t.key) copies
               FROM selected p CROSS JOIN json_each(p.features) f
               CROSS JOIN records t ON t.key=json_extract(f.value,'$.target')
               CROSS JOIN ability_projection a ON a.root_record_id=t.record_id AND a.category='classfeature'
               LEFT JOIN record_progression h ON h.record_id=t.record_id AND h.part=0
               WHERE t.pack_id='classfeatures' AND t.source_type='feat' AND t.name IS NOT NULL
                 AND typeof(t.level)='integer' AND t.level BETWEEN 1 AND 255
                 AND h.requirements_json IS NULL
                 AND NOT EXISTS (SELECT 1 FROM progression_edges e WHERE e.source_record_id=t.record_id AND e.kind='feat_access')
             )
             SELECT key, feature, name, level, companions_json, NULL, NULL, NULL
             FROM slots s WHERE copies=1 AND (json_extract(feature,'$.target') IN (SELECT value FROM json_each(s.wanted))
               OR (companions_json IS NOT NULL AND json_array_length(companions)>0))
             UNION ALL
             SELECT p.key, NULL, NULL, NULL, NULL, o.grant_part,o.step_index,o.effect_index
             FROM selected p CROSS JOIN progression_outcomes o ON o.owner_record_id=p.record_id
             WHERE p.training AND p.features IS NOT NULL AND o.field_path GLOB '/system/trainedSkills/value/*'
             UNION ALL
             SELECT key,NULL,name,level,companions_json,NULL,NULL,NULL
             FROM selected WHERE companions_json IS NOT NULL AND json_array_length(companions)>0
               AND name IS NOT NULL AND typeof(level)='integer' AND level BETWEEN 1 AND 255"
        )?;
        let mut rows = statement.query([serde_json::to_string(&requests)?])?;
        let mut selected = Vec::new();
        let mut parts = std::collections::BTreeSet::new();
        let mut facts = BTreeMap::<RecordKey, Vec<Support>>::new();
        while let Some(row) = rows.next()? {
            let owner = indexed_key(row.get(0)?)?;
            let feature = row
                .get::<_, Option<String>>(1)?
                .map(|f| serde_json::from_str::<ClassFeature>(&f))
                .transpose()?;
            let address = match &feature {
                Some(f) => f.receipt,
                None => row
                    .get::<_, Option<usize>>(5)?
                    .map(|part| -> rusqlite::Result<_> {
                        Ok(EffectAddress(part, row.get(6)?, row.get(7)?))
                    })
                    .transpose()?,
            };
            let companions: Vec<(
                atlas_domain::CompanionCapability,
                atlas_record::progression::companions::CompanionProvider,
            )> = row
                .get::<_, Option<String>>(4)?
                .map(|s| serde_json::from_str(&s))
                .transpose()?
                .unwrap_or_default();
            let capability = companions.into_iter().find_map(|(cap, p)| {
                (!p.special
                    && &p.key
                        == feature
                            .as_ref()
                            .and_then(|f| f.target.as_ref())
                            .unwrap_or(&owner)
                    && needs[&owner].companions.contains(&cap))
                .then_some(cap)
            });
            if let Some(address) = address {
                parts.insert((owner.clone(), address.0));
                selected.push((
                    owner,
                    address,
                    feature,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, Option<u8>>(3)?,
                    capability,
                ));
            } else if feature.is_none()
                && owner.pack().as_str() == "feats-srd"
                && let Some(capability) = capability
            {
                let fact = Support::companion(
                    &owner,
                    atlas_record::progression::access::description().into(),
                    row.get(3)?,
                    owner.clone(),
                    row.get(2)?,
                    capability,
                );
                facts.entry(owner).or_default().push(fact);
            }
        }
        if !parts.is_empty() {
            self.count_statement();
        }
        let grants = bodies(self.native()?, &parts)?;
        for (owner, EffectAddress(part, step, effect), feature, name, level, capability) in selected
        {
            let grant = &grants[&(owner.clone(), part)].grant;
            let item = match (feature, name, level) {
                (Some(f), Some(name), Some(level)) => {
                    Support::scheduled(&owner, &f, grant, name, level)
                }
                (None, None, None) => Support::training(&owner, grant, step, effect),
                _ => {
                    return Err(IndexError::Invalid(
                        "inconsistent class entry evidence".into(),
                    ));
                }
            };
            if let Some(support) = item {
                let entries = facts.entry(owner.clone()).or_default();
                if let Some(capability) = capability
                    && let Established::Feature { key, name } = &support.fact
                {
                    entries.push(Support::companion(
                        &owner,
                        support.source.field.clone(),
                        support.level,
                        key.clone(),
                        name.clone(),
                        capability,
                    ));
                }
                entries.push(support);
            }
        }
        Ok(facts)
    }

    pub fn checked_progression_grants(
        &self,
        key: &RecordKey,
        direction: SourceRelationshipDirection,
    ) -> Result<Vec<ProgressionAward>, IndexError> {
        let (mut awards, _) = self.incident_awards(
            key,
            direction,
            "e.lane IN ('fixed','scheduled')",
            0,
            usize::MAX,
        )?;
        awards.sort_by_key(|a| a.edge);
        Ok(awards)
    }

    pub(crate) fn progression_grants_by_id(
        &self,
        ids: &[i64],
    ) -> Result<Vec<ProgressionAward>, IndexError> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        self.count_statement();
        let mut statement = self.native()?.prepare_cached(
            "SELECT s.key,e.grant_part,e.step_index,e.effect_index,e.edge_id,
                    t.key,e.lane,e.role,e.field_path,e.occurrence_path,e.member_index,(SELECT key FROM records WHERE record_id=e.contributor_record_id)
             FROM json_each(?1) ids CROSS JOIN progression_edges e ON e.edge_id=ids.value
             JOIN records s ON s.record_id=e.source_record_id
             JOIN records t ON t.record_id=e.target_record_id
             WHERE e.kind='award' AND e.lane IN ('fixed','scheduled') ORDER BY ids.key",
        )?;
        let mut rows = statement.query([serde_json::to_string(ids)?])?;
        let mut selected = Vec::new();
        while let Some(row) = rows.next()? {
            selected.push(witness(row)?);
        }
        if selected.len() != ids.len() {
            return Err(IndexError::Invalid("missing progression award".into()));
        }
        self.awards(selected)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        SourceRelationshipDirection::{Incoming, Outgoing},
        test_support::open_reader,
    };

    #[test]
    #[ignore = "requires ATLAS_PROGRESSION_CORPUS"]
    fn normal_entry_uses_prepared_training_distinct_scheduled_receipts_and_prior_companions() {
        use atlas_domain::{CompanionCapability, ProficiencySubject};
        let path = std::env::var_os("ATLAS_PROGRESSION_CORPUS").unwrap();
        let reader = open_reader(&path).unwrap();
        let cleric: RecordKey = "classes:EizrWvUPMS67Pahd".parse().unwrap();
        let font: RecordKey = atlas_record::progression::class_sources::DIVINE_FONT
            .0
            .parse()
            .unwrap();
        let deity: RecordKey = "classfeatures:DutW12WMFPHBoLTH".parse().unwrap();
        let doctrine: RecordKey = "classfeatures:Qejo7FUWQtPTpgWH".parse().unwrap();
        let fighter: RecordKey = "classes:8zn3cD6GSmoo1LW4".parse().unwrap();
        let wizard: RecordKey = "classes:RwjIZzIxzPpUglnK".parse().unwrap();
        let witch: RecordKey = "classes:bYDXk9HUMKOuym9h".parse().unwrap();
        let beastmaster: RecordKey = "feats-srd:wdmUH6hdat7jpEWt".parse().unwrap();
        let bravery: RecordKey = "classfeatures:GJKJafDGuX4BeAeN".parse().unwrap();
        let thesis: RecordKey = "classfeatures:M89l9FOnjHe63wD7".parse().unwrap();
        let needs = BTreeMap::from([
            (
                cleric.clone(),
                Needs {
                    features: [font.clone(), deity, doctrine].into(),
                    ..Needs::default()
                },
            ),
            (
                fighter.clone(),
                Needs {
                    features: [bravery.clone()].into(),
                    ..Needs::default()
                },
            ),
            (
                wizard.clone(),
                Needs {
                    training: true,
                    features: [thesis].into(),
                    companions: [CompanionCapability::Familiar].into(),
                },
            ),
            (
                witch.clone(),
                Needs {
                    companions: [CompanionCapability::Familiar].into(),
                    ..Needs::default()
                },
            ),
            (
                beastmaster.clone(),
                Needs {
                    companions: [CompanionCapability::AnimalCompanion].into(),
                    ..Needs::default()
                },
            ),
        ]);
        reader.reset_read_metrics();
        let result = reader.normal_entry(&needs).unwrap();
        assert_eq!(reader.read_metrics().source_body_decodes, 0);
        // Martyr requires the feature itself, irrespective of the Heal or Harm choice.
        assert_eq!(result[&cleric].len(), 1);
        assert!(
            result[&cleric].iter().any(|s| s.level == 1
                && matches!(&s.fact, Established::Feature { key, .. } if key == &font))
        );
        assert!(
            result[&fighter].iter().any(|s| s.level == 3
                && matches!(&s.fact, Established::Feature{key,..} if key==&bravery))
        );
        assert!(result[&wizard].iter().any(|s|matches!(&s.fact,Established::Training(ProficiencySubject::Skill{name}) if name=="Arcana")));
        assert!(
            result[&wizard]
                .iter()
                .all(|s| matches!(s.fact, Established::Training(_)))
        );
        assert!(result[&witch].iter().any(|s| s.level == 1
            && matches!(
                &s.fact,
                Established::Companion {
                    capability: CompanionCapability::Familiar,
                    ..
                }
            )));
        assert!(result[&beastmaster].iter().any(|s| s.level == 2
            && matches!(
                &s.fact,
                Established::Companion {
                    capability: CompanionCapability::AnimalCompanion,
                    ..
                }
            )));
    }

    #[test]
    #[ignore = "requires ATLAS_PROGRESSION_CORPUS"]
    fn fighter_schedule_and_substituted_heritage_use_only_prepared_awards() {
        let path = std::env::var_os("ATLAS_PROGRESSION_CORPUS").unwrap();
        let reader = open_reader(&path).unwrap();
        let fighter = "classes:8zn3cD6GSmoo1LW4".parse().unwrap();
        let strike: RecordKey = "classfeatures:hmShTfPOcTaKgbf4".parse().unwrap();
        reader.reset_read_metrics();
        assert!(
            reader
                .progression_class_feat_levels(&fighter)
                .unwrap()
                .contains(&1)
        );
        let checked = reader
            .checked_progression_grants(&fighter, Outgoing)
            .unwrap();
        assert!(checked.iter().any(|grant| grant.access_kind()
            == Some(ProgressionAccessKind::ScheduledGrant)
            && grant.award.receipt.target == strike
            && grant.award.timing.earliest_level == Some(1)
            && grant.award.receipt.field == "/system/items/EYY9w/uuid"));
        let owner = RecordKey::parse("heritages:PQuJEYI0UFl8W7fH").unwrap();
        let first = reader
            .read_declared_grant_paths(&owner, Outgoing, 0, 1)
            .unwrap();
        let second = reader
            .read_declared_grant_paths(&owner, Outgoing, 1, 1)
            .unwrap();
        assert!(first.has_more && !second.has_more);
        assert_eq!(first.entries.len(), 1);
        assert_eq!(second.entries.len(), 1);
        let mut targets = [
            first.entries[0].award.receipt.target.to_string(),
            second.entries[0].award.receipt.target.to_string(),
        ];
        targets.sort();
        assert_eq!(
            targets,
            ["feats-srd:BStw1cANwx5baL6d", "feats-srd:Lc4dJZivRwU3QEmT"]
        );
        for entry in first.entries.iter().chain(&second.entries) {
            let pair = entry.award.receipt.substitution.as_ref().unwrap();
            assert_eq!(
                entry.award.receipt.occurrence.is_some(),
                entry.award.receipt.target == pair.replacement
            );
            let reverse = reader
                .read_declared_grant_paths(&entry.award.receipt.target, Incoming, 0, 50)
                .unwrap();
            let matches = reverse
                .entries
                .iter()
                .filter(|p| p.owner == owner)
                .collect::<Vec<_>>();
            assert_eq!(matches.len(), 1);
            assert_eq!(matches[0].award.receipt, entry.award.receipt);
        }
        assert_eq!(reader.read_metrics().source_body_decodes, 0);
    }
}
