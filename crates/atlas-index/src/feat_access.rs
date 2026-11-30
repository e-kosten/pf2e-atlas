//! Explicit access routes use the same occurrence store with their own read scope.
use crate::{
    IndexError, PublicationSpool, SourceRelationshipDetails, SourceRelationshipDirection,
    SourceStoredRelationship, SqliteIndexReader,
};
use atlas_domain::RecordKey;
use atlas_record::progression::access::FeatAccess;
use atlas_record::source_content::{ContentReferenceResolution, ContentReferenceTarget};
use rusqlite::{Connection, params};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) fn publish(
    c: &Connection,
    spool: &PublicationSpool,
    ids: &BTreeMap<RecordKey, i64>,
) -> Result<(), IndexError> {
    let mut ordinal = 0;
    spool.feat_access.visit(&mut |fact| {
        let id = crate::writer::product_id(ids, &fact.source.record)?;
        if !ids.contains_key(&fact.target) || fact.target == fact.source.record {
            return Err(invalid("access route destination is not admitted"));
        }
        crate::writer::write_relationship(
            c,
            id,
            &SourceStoredRelationship {
                locator: fact.source,
                ordinal,
                origin: "structured".into(),
                kind: "FeatAccess".into(),
                authored_target: None,
                occurrence_path: None,
                resolution: ContentReferenceResolution::Resolved(ContentReferenceTarget::Record {
                    key: fact.target,
                }),
                details: SourceRelationshipDetails {
                    feat_access: Some(fact.mechanism),
                    ..SourceRelationshipDetails::default()
                },
            },
            ids,
        )?;
        ordinal += 1;
        Ok(())
    })
}

fn invalid(message: &str) -> IndexError {
    IndexError::Invalid(message.to_owned())
}

fn read(
    c: &Connection,
    predicate: &str,
    values: &[&dyn rusqlite::ToSql],
) -> Result<Vec<FeatAccess>, IndexError> {
    let sql = format!(
        "{} WHERE o.kind='FeatAccess' AND ({predicate}) ORDER BY o.ordinal",
        crate::read_content::RELATIONSHIP_SELECT
    );
    let mut statement = c.prepare_cached(&sql)?;
    let rows = statement.query_map(values, crate::read_content::relationship_row)?;
    rows.map(|row| {
        let mut row = row?;
        if row.origin != "structured"
            || row.authored_target.is_some()
            || row.occurrence_path.is_some()
        {
            return Err(invalid(
                "access route attribution differs from checked evidence",
            ));
        }
        let ContentReferenceResolution::Resolved(ContentReferenceTarget::Record { key }) =
            row.resolution
        else {
            return Err(invalid("access route has no exact record target"));
        };
        let mechanism = row
            .details
            .feat_access
            .take()
            .ok_or_else(|| invalid("access route has no mechanism"))?;
        if row.details != SourceRelationshipDetails::default() {
            return Err(invalid("access route has unexpected relationship details"));
        }
        Ok(FeatAccess {
            source: row.locator,
            target: key,
            mechanism,
        })
    })
    .collect()
}

impl SqliteIndexReader {
    pub fn feat_access_from(&self, key: &RecordKey) -> Result<Vec<FeatAccess>, IndexError> {
        self.count_statement();
        read(self.native()?, "r.key=?", &[&key.to_string()])
    }

    pub fn feat_access_to(&self, keys: &[RecordKey]) -> Result<Vec<FeatAccess>, IndexError> {
        if keys.is_empty() {
            return Ok(Vec::new());
        }
        self.count_statement();
        read(
            self.native()?,
            "o.target_record_id IN (SELECT target.record_id FROM records target
             WHERE target.key IN (SELECT value FROM json_each(?)))",
            &[&serde_json::to_string(keys)?],
        )
    }

    /// Return exact root grants from class schedules for the requested features.
    pub fn read_scheduled_class_grant_owners(
        &self,
        features: &[RecordKey],
    ) -> Result<Vec<SourceStoredRelationship>, IndexError> {
        if features.is_empty() {
            return Ok(Vec::new());
        }
        self.count_statement();
        let sql = format!(
            "{} WHERE o.target_record_id IN (
                 SELECT target.record_id FROM records target
                 WHERE target.key IN (SELECT value FROM json_each(?1))
             )
             AND o.origin='structured' AND o.kind='DeclaredGrant'
             AND o.resolution='resolved_record' AND o.owners_json='[]'
             AND o.field_path GLOB '/system/items/*/uuid'
             AND r.pack_id='classes' AND r.document_kind='Item' AND r.source_type='class'
             ORDER BY r.key,o.ordinal",
            crate::read_content::RELATIONSHIP_SELECT
        );
        let mut statement = self.native()?.prepare_cached(&sql)?;
        let rows = statement.query_map(
            [serde_json::to_string(features)?],
            crate::read_content::relationship_row,
        )?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Return resolved grant declarations from root feat rules. Interpretation
    /// of each rule's conditions remains with the checked source caller.
    pub fn read_feat_rule_grants(
        &self,
        key: &RecordKey,
        direction: SourceRelationshipDirection,
    ) -> Result<Vec<SourceStoredRelationship>, IndexError> {
        self.count_statement();
        let selection = match direction {
            SourceRelationshipDirection::Incoming => "t.key",
            SourceRelationshipDirection::Outgoing => "r.key",
        };
        let sql = format!(
            "{} WHERE {selection}=?1 AND o.origin='structured' AND o.kind='DeclaredGrant'
             AND o.resolution='resolved_record' AND o.owners_json='[]'
             AND o.field_path GLOB '/system/rules/*/uuid'
             AND r.pack_id='feats-srd' AND r.document_kind='Item' AND r.source_type='feat'
             ORDER BY r.key,o.ordinal",
            crate::read_content::RELATIONSHIP_SELECT
        );
        let mut statement = self.native()?.prepare_cached(&sql)?;
        let rows = statement.query_map([key.to_string()], crate::read_content::relationship_row)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn offered_prerequisite_keys(
        &self,
        owner: &RecordKey,
        members: &[RecordKey],
    ) -> Result<BTreeSet<RecordKey>, IndexError> {
        if members.is_empty() {
            return Ok(BTreeSet::new());
        }
        self.count_statement();
        let mut statement = self.native()?.prepare_cached(
            "SELECT DISTINCT r.key FROM relationship_occurrences o
             JOIN records r ON r.record_id=o.record_id
             JOIN records target ON target.record_id=o.target_record_id
             WHERE o.kind='Prerequisite' AND target.key=?1
             AND r.key IN (SELECT value FROM json_each(?2))",
        )?;
        let rows = statement.query_map(
            params![owner.to_string(), serde_json::to_string(members)?],
            |row| row.get::<_, String>(0),
        )?;
        rows.map(|row| {
            row?.parse()
                .map_err(|_| invalid("invalid access prerequisite key"))
        })
        .collect()
    }

    pub fn feat_access_exists(&self, key: &RecordKey) -> Result<bool, IndexError> {
        self.count_statement();
        Ok(self.native()?.prepare_cached(
            "SELECT 1 FROM records r WHERE key=?1 AND (
                EXISTS(SELECT 1 FROM relationship_occurrences o WHERE record_id=r.record_id AND kind='FeatAccess')
                OR EXISTS(SELECT 1 FROM relationship_occurrences o WHERE target_record_id=r.record_id AND kind='FeatAccess')
             )"
        )?.exists(params![key.to_string()])?)
    }
}

pub(crate) fn validate(
    c: &Connection,
    observed: atlas_record::progression::access::AccessPreparation,
) -> Result<usize, IndexError> {
    let (expected, _, _) = observed.routes()?;
    validate_routes(c, &expected)
}

fn validate_routes(c: &Connection, expected: &[FeatAccess]) -> Result<usize, IndexError> {
    let mut expected = expected
        .iter()
        .map(|fact| Ok((serde_json::to_string(fact)?, fact)))
        .collect::<Result<BTreeMap<_, _>, serde_json::Error>>()?;
    let stored = read(c, "1", &[])?;
    for fact in &stored {
        if expected.remove(&serde_json::to_string(fact)?).is_none() {
            return Err(IndexError::Invalid(format!(
                "access route {} to {} differs from checked evidence",
                fact.source.record, fact.target
            )));
        }
    }
    if let Some(fact) = expected.values().next() {
        return Err(IndexError::Invalid(format!(
            "missing access route {} to {}",
            fact.source.record, fact.target
        )));
    }
    Ok(stored.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_record::progression::access::AccessMechanism;
    use atlas_record::source_content::SourceContentLocator;

    #[test]
    fn replay_rejects_a_missing_access_occurrence() {
        let (_directory, path) =
            crate::foundation_tests::build(&crate::foundation_tests::fixture(false));
        let db = Connection::open(path).unwrap();
        let source: RecordKey = "items:bbbbbbbbbbbbbbbb".parse().unwrap();
        let target: RecordKey = "items:cccccccccccccccc".parse().unwrap();
        let field = "/system/rules/0/choices/filter";
        let mechanism = AccessMechanism::ClassOption { level: 1 };
        db.execute(
            "INSERT INTO relationship_occurrences
             (record_id,owners_json,field_path,ordinal,origin,kind,resolution,target_record_id,details_json)
             SELECT r.record_id,'[]',?3,0,'structured','FeatAccess','resolved_record',t.record_id,?4
             FROM records r CROSS JOIN records t WHERE r.key=?1 AND t.key=?2",
            params![
                source.to_string(),
                target.to_string(),
                field,
                serde_json::to_string(&SourceRelationshipDetails {
                    feat_access: Some(mechanism.clone()),
                    ..Default::default()
                })
                .unwrap()
            ],
        )
        .unwrap();
        let expected = [FeatAccess {
            source: SourceContentLocator {
                record: source,
                owners: Vec::new(),
                field: field.into(),
            },
            target,
            mechanism,
        }];
        assert_eq!(validate_routes(&db, &expected).unwrap(), 1);
        db.execute(
            "DELETE FROM relationship_occurrences WHERE kind='FeatAccess'",
            [],
        )
        .unwrap();
        assert!(
            validate_routes(&db, &expected)
                .unwrap_err()
                .to_string()
                .contains("missing access route")
        );
    }
}
