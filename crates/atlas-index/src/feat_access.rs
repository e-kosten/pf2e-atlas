//! Explicit access routes in the progression edge projection.
use crate::{IndexError, PublicationSpool, SqliteIndexReader, progression::indexed_key};
use atlas_domain::RecordKey;
use atlas_record::{
    progression::access::{AccessMechanism, FeatAccess},
    source_content::SourceContentLocator,
};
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
    publish_routes(c, &spool.feat_access, ids)
}

fn matches(
    c: &Connection,
    routes: &crate::BuildFrameStream<FeatAccess>,
    ids: &BTreeMap<RecordKey, i64>,
) -> Result<bool, IndexError> {
    let mut statement=c.prepare_cached(
        "SELECT ordinal,source_record_id,target_record_id,field_path,mechanism_json FROM progression_edges
         WHERE kind='feat_access' ORDER BY ordinal")?;
    let mut rows = statement.query([])?;
    let mut frames = routes.cursor()?;
    let mut ordinal = 0usize;
    while let Some(fact) = frames.next_frame()? {
        if fact.target == fact.source.record || !fact.source.owners.is_empty() {
            return Err(IndexError::Invalid(
                "access route has an invalid owner or destination".into(),
            ));
        }
        let Some(row) = rows.next()? else {
            return Ok(false);
        };
        if row.get::<_, usize>(0)? != ordinal
            || row.get::<_, i64>(1)? != crate::writer::product_id(ids, &fact.source.record)?
            || row.get::<_, i64>(2)? != crate::writer::product_id(ids, &fact.target)?
            || row.get::<_, String>(3)? != fact.source.field
            || serde_json::from_str::<AccessMechanism>(&row.get::<_, String>(4)?)? != fact.mechanism
        {
            return Ok(false);
        }
        ordinal += 1;
    }
    Ok(rows.next()?.is_none())
}

fn publish_routes(
    c: &Connection,
    routes: &crate::BuildFrameStream<FeatAccess>,
    ids: &BTreeMap<RecordKey, i64>,
) -> Result<(), IndexError> {
    if matches(c, routes, ids)? {
        return Ok(());
    }
    c.execute("DELETE FROM progression_edges WHERE kind='feat_access'", [])?;
    let mut ordinal = 0;
    let mut insert = c.prepare_cached(
        "INSERT INTO progression_edges(kind,owner_record_id,source_record_id,target_record_id,
             field_path,ordinal,mechanism_json) VALUES('feat_access',?1,?1,?2,?3,?4,?5)",
    )?;
    routes.visit(&mut |fact| {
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
    })?;
    if !matches(c, routes, ids)? {
        return Err(IndexError::Invalid(
            "published access routes differ from preparation".into(),
        ));
    }
    Ok(())
}

/// One public identity per written occurrence. The same source and authored
/// destination can have several journal passages or repeated identical offers.
/// Only those indistinguishable siblings need a local repetition number.
#[derive(Default)]
pub(crate) struct AccessIds(BTreeMap<String, usize>);

impl AccessIds {
    pub(crate) fn next(
        &mut self,
        locator: &str,
        mechanism: &AccessMechanism,
    ) -> Result<String, IndexError> {
        let prefix = if matches!(mechanism, AccessMechanism::MulticlassPool { .. }) {
            "selector"
        } else {
            "offer"
        };
        let fingerprint = crate::codec::sha256(&serde_json::to_vec(&(locator, mechanism))?);
        let index = self.0.entry(format!("{prefix}:{fingerprint}")).or_default();
        *index += 1;
        Ok(format!("{prefix}:{fingerprint}:{index}"))
    }
}

fn read(
    c: &Connection,
    predicate: &str,
    values: &[&dyn rusqlite::ToSql],
) -> Result<Vec<IndexedFeatAccess>, IndexError> {
    let sql = format!(
        "SELECT s.key,t.key,e.field_path,e.mechanism_json,json_array(s.key,t.key,e.field_path)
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
            row.get::<_, String>(4)?,
        ))
    })?;
    let mut ids = AccessIds::default();
    rows.map(|row| {
        let (source, target, field, mechanism, locator) = row?;
        let mechanism = serde_json::from_str(&mechanism)?;
        let occurrence_id = ids.next(&locator, &mechanism)?;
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
    let stored = read(c, "1", &[])?;
    let mut statement = c.prepare_cached(
        "SELECT ordinal FROM progression_edges WHERE kind='feat_access' ORDER BY ordinal",
    )?;
    let ordinals = statement
        .query_map([], |row| row.get::<_, usize>(0))?
        .collect::<Result<Vec<_>, _>>()?;
    for (ordinal, fact) in expected.iter().enumerate() {
        let Some(route) = stored.get(ordinal) else {
            return Err(IndexError::Invalid(format!(
                "missing access route {} to {}",
                fact.source.record, fact.target
            )));
        };
        if &route.fact != fact || ordinals.get(ordinal) != Some(&ordinal) {
            return Err(IndexError::Invalid(format!(
                "access route {} to {} differs from checked evidence at ordinal {ordinal}",
                fact.source.record, fact.target
            )));
        }
    }
    if stored.len() != expected.len() {
        return Err(IndexError::Invalid("unexpected access route".into()));
    }
    Ok(stored.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_record::progression::access::AccessMechanism;

    #[test]
    fn access_replay_is_stable_in_both_directions_and_checks_every_frame() {
        let (dir, path) = crate::foundation_tests::build(&crate::foundation_tests::fixture(false));
        let db = Connection::open(&path).unwrap();
        let source: RecordKey = "items:bbbbbbbbbbbbbbbb".parse().unwrap();
        let target: RecordKey = "items:cccccccccccccccc".parse().unwrap();
        let ids = [source.clone(), target.clone()]
            .into_iter()
            .map(|key| {
                let id = db
                    .query_row(
                        "SELECT record_id FROM records WHERE key=?",
                        [key.to_string()],
                        |r| r.get(0),
                    )
                    .unwrap();
                (key, id)
            })
            .collect();
        let route = |level| FeatAccess {
            source: SourceContentLocator {
                record: source.clone(),
                owners: vec![],
                field: "/system/rules/0/choices/filter".to_owned(),
            },
            target: target.clone(),
            mechanism: AccessMechanism::ClassOption { level },
        };
        let mut frames = crate::BuildFrameStream::new_in(dir.path()).unwrap();
        let expected = [route(1), route(1), route(3)];
        for fact in &expected {
            frames.push(fact).unwrap();
        }
        publish_routes(&db, &frames, &ids).unwrap();
        let changes = db.total_changes();
        publish_routes(&db, &frames, &ids).unwrap();
        assert_eq!(
            db.total_changes(),
            changes,
            "unchanged routes must not be rewritten"
        );
        let forward = read(&db, "s.key=?", &[&source.to_string()]).unwrap();
        assert_ne!(forward[0].occurrence_id, forward[1].occurrence_id);
        assert_ne!(forward[0].occurrence_id, forward[2].occurrence_id);
        db.execute(
            "UPDATE progression_edges SET edge_id=edge_id+100 WHERE kind='feat_access'",
            [],
        )
        .unwrap();
        assert_eq!(
            read(&db, "t.key=?", &[&target.to_string()]).unwrap(),
            forward
        );
        assert_eq!(validate_routes(&db, &expected).unwrap(), 3);
        assert!(validate_routes(&db, &expected[..2]).is_err());
        assert!(validate_routes(&db, &[route(1), route(3), route(1)]).is_err());
        db.execute(
            "DELETE FROM progression_edges WHERE kind='feat_access' AND ordinal=1",
            [],
        )
        .unwrap();
        assert!(!matches(&db, &frames, &ids).unwrap());
        publish_routes(&db, &frames, &ids).unwrap();
        assert_eq!(read(&db, "1", &[]).unwrap(), forward);
        db.execute_batch("CREATE TRIGGER drop_route AFTER INSERT ON progression_edges WHEN NEW.kind='feat_access' BEGIN DELETE FROM progression_edges WHERE edge_id=NEW.edge_id; END;").unwrap();
        db.execute(
            "DELETE FROM progression_edges WHERE kind='feat_access' AND ordinal=2",
            [],
        )
        .unwrap();
        assert!(
            publish_routes(&db, &frames, &ids)
                .unwrap_err()
                .to_string()
                .contains("published access routes")
        );
    }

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
        db.execute(
            "UPDATE progression_edges SET ordinal=3 WHERE kind='feat_access'",
            [],
        )
        .unwrap();
        assert!(
            validate_routes(&db, &expected)
                .unwrap_err()
                .to_string()
                .contains("ordinal")
        );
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
