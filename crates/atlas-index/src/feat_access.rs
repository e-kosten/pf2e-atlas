//! Explicit access routes in the progression edge projection.
use crate::{IndexError, PublicationSpool, SqliteIndexReader, progression::indexed_key};
use atlas_domain::RecordKey;
use atlas_record::{progression::access::FeatAccess, source_content::SourceContentLocator};
use rusqlite::{Connection, params};
use std::collections::BTreeMap;

/// An authored access fact paired with its occurrence_id in this reference generation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexedFeatAccess {
    pub occurrence_id: String,
    pub fact: FeatAccess,
}

pub(crate) fn publish(
    c: &Connection,
    spool: &PublicationSpool,
    ids: &BTreeMap<RecordKey, i64>,
) -> Result<(), IndexError> {
    let mut ordinal = 0;
    let mut insert = c.prepare_cached(
        "INSERT INTO progression_edges(kind,owner_record_id,source_record_id,target_record_id,
             field_path,ordinal,mechanism_json) VALUES('feat_access',?1,?1,?2,?3,?4,?5)",
    )?;
    spool.feat_access.visit(&mut |fact| {
        let owner = crate::writer::product_id(ids, &fact.source.record)?;
        if fact.target == fact.source.record || !fact.source.owners.is_empty() {
            return Err(IndexError::Invalid(
                "access route has an invalid owner or destination".into(),
            ));
        }
        let target = crate::writer::product_id(ids, &fact.target)?;
        insert.execute(params![
            owner,
            target,
            fact.source.field,
            ordinal,
            serde_json::to_string(&fact.mechanism)?,
        ])?;
        ordinal += 1;
        Ok(())
    })
}

fn read(
    c: &Connection,
    predicate: &str,
    values: &[&dyn rusqlite::ToSql],
) -> Result<Vec<IndexedFeatAccess>, IndexError> {
    let sql = format!(
        "SELECT s.key,t.key,e.field_path,e.mechanism_json,e.edge_id
         FROM progression_edges e JOIN records s ON s.record_id=e.source_record_id
         JOIN records t ON t.record_id=e.target_record_id
         WHERE e.kind='feat_access' AND ({predicate}) ORDER BY e.ordinal"
    );
    let mut statement = c.prepare_cached(&sql)?;
    let rows = statement.query_map(values, |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get(2)?,
            row.get::<_, String>(3)?,
            row.get::<_, i64>(4)?,
        ))
    })?;
    rows.map(|row| {
        let (source, target, field, mechanism, edge_id) = row?;
        let mechanism = serde_json::from_str(&mechanism)?;
        let occurrence_id = if matches!(
            mechanism,
            atlas_record::progression::access::AccessMechanism::MulticlassPool { .. }
        ) {
            format!("selector:{edge_id}")
        } else {
            format!("offer:{edge_id}")
        };
        Ok(IndexedFeatAccess {
            occurrence_id,
            fact: FeatAccess {
                source: SourceContentLocator {
                    record: indexed_key(source)?,
                    owners: Vec::new(),
                    field,
                },
                target: indexed_key(target)?,
                mechanism,
            },
        })
    })
    .collect()
}

impl SqliteIndexReader {
    pub fn feat_access_from(&self, key: &RecordKey) -> Result<Vec<IndexedFeatAccess>, IndexError> {
        self.count_statement();
        read(self.native()?, "s.key=?", &[&key.to_string()])
    }

    pub fn feat_access_from_keys(
        &self,
        keys: &[RecordKey],
    ) -> Result<Vec<IndexedFeatAccess>, IndexError> {
        if keys.is_empty() {
            return Ok(Vec::new());
        }
        self.count_statement();
        read(
            self.native()?,
            "e.source_record_id IN (SELECT r.record_id FROM records r WHERE r.key IN (SELECT value FROM json_each(?)))",
            &[&serde_json::to_string(keys)?],
        )
    }

    pub fn feat_access_to(&self, keys: &[RecordKey]) -> Result<Vec<IndexedFeatAccess>, IndexError> {
        if keys.is_empty() {
            return Ok(Vec::new());
        }
        self.count_statement();
        read(
            self.native()?,
            "e.target_record_id IN (SELECT target.record_id FROM records target
             WHERE target.key IN (SELECT value FROM json_each(?)))",
            &[&serde_json::to_string(keys)?],
        )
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
    for IndexedFeatAccess { fact, .. } in &stored {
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
            "INSERT INTO progression_edges(kind,owner_record_id,source_record_id,target_record_id,field_path,ordinal,mechanism_json)
             SELECT 'feat_access',r.record_id,r.record_id,t.record_id,?3,0,?4
             FROM records r CROSS JOIN records t WHERE r.key=?1 AND t.key=?2",
            params![
                source.to_string(), target.to_string(), field,
                serde_json::to_string(&mechanism).unwrap(),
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
        db.execute("DELETE FROM progression_edges WHERE kind='feat_access'", [])
            .unwrap();
        assert!(
            validate_routes(&db, &expected)
                .unwrap_err()
                .to_string()
                .contains("missing access route")
        );
    }
}
