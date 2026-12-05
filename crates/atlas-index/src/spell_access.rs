//! Checked spell access edges and endpoint-scoped paging.
use crate::{
    IndexError, ProgressionPage, PublicationSpool, SqliteIndexReader,
    progression::{page, query_limit},
};
use atlas_domain::RecordKey;
use atlas_record::progression::{
    class_sources::CLASSES,
    spell_access::{SPELLCASTING, SpellAccess, SpellAccessPreparation},
};
use rusqlite::{Connection, params};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) fn publish(
    connection: &Connection,
    spool: &PublicationSpool,
    ids: &BTreeMap<RecordKey, i64>,
) -> Result<(), IndexError> {
    let mut ordinal = 0;
    let mut insert = connection.prepare_cached(
        "INSERT INTO progression_edges(kind,owner_record_id,source_record_id,target_record_id,
           target_subject,field_path,ordinal,mechanism_json)
         VALUES('spell_access',?1,?1,?2,?3,?4,?5,?6)",
    )?;
    spool.spell_access.visit(&mut |fact| {
        let owner = crate::writer::product_id(ids, &fact.provider)?;
        let (target, subject) = fact.mechanism.target();
        if target == Some(&fact.provider) {
            return Err(IndexError::Invalid(
                "spell access route refers to itself".into(),
            ));
        }
        let target = target
            .map(|key| crate::writer::product_id(ids, key))
            .transpose()?;
        insert.execute(params![
            owner,
            target,
            subject,
            fact.evidence.field,
            ordinal,
            serde_json::to_string(&fact)?
        ])?;
        ordinal += 1;
        Ok(())
    })
}

fn read(
    connection: &Connection,
    predicate: &str,
    values: &[&dyn rusqlite::ToSql],
) -> Result<Vec<SpellAccess>, IndexError> {
    let statement = format!(
        "SELECT e.mechanism_json,s.key,t.key,e.target_subject,e.field_path
         FROM progression_edges e JOIN records s ON s.record_id=e.source_record_id
         LEFT JOIN records t ON t.record_id=e.target_record_id
         WHERE e.kind='spell_access' AND ({predicate}) ORDER BY e.ordinal"
    );
    let mut statement = connection.prepare_cached(&statement)?;
    let rows = statement.query_map(values, |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, Option<String>>(2)?,
            row.get::<_, Option<String>>(3)?,
            row.get::<_, String>(4)?,
        ))
    })?;
    rows.map(|row| {
        let (serialized, source, target, subject, field) = row?;
        let fact: SpellAccess = serde_json::from_str(&serialized)?;
        let (wanted_target, wanted_subject) = fact.mechanism.target();
        if fact.provider.to_string() != source
            || wanted_target.map(ToString::to_string) != target
            || wanted_subject != subject.as_deref()
            || fact.evidence.field != field
        {
            return Err(IndexError::Invalid(format!(
                "spell access endpoints or evidence differ for {source}"
            )));
        }
        Ok(fact)
    })
    .collect()
}

impl SqliteIndexReader {
    pub fn spell_access_from(
        &self,
        key: &RecordKey,
        subjects_only: bool,
        offset: usize,
        limit: usize,
    ) -> Result<ProgressionPage<SpellAccess>, IndexError> {
        let class_feature = (key.pack().as_str() == "classes")
            .then(|| CLASSES.iter().find(|class| class.id == key.id().as_str()))
            .flatten()
            .and_then(|class| {
                SPELLCASTING
                    .iter()
                    .find(|source| source.class == class.slug)
            })
            .map(|source| source.feature);
        let filter = if subjects_only {
            "AND e.target_subject IS NOT NULL"
        } else {
            "AND json_extract(e.mechanism_json,'$.mechanism.choice') IS NULL"
        };
        self.count_statement();
        let db = self.native()?;
        let sql = format!(
            "SELECT e.mechanism_json FROM progression_edges e
             WHERE e.kind='spell_access' AND e.source_record_id IN (
                 SELECT record_id FROM records WHERE key IN (?1,?4)
             ) {filter}
             ORDER BY e.ordinal LIMIT ?2 OFFSET ?3"
        );
        let mut statement = db.prepare_cached(&sql)?;
        let offset = i64::try_from(offset)
            .map_err(|_| IndexError::Invalid("invalid spell access offset".into()))?;
        let rows = statement.query_map(
            params![key.to_string(), query_limit(limit)?, offset, class_feature],
            |row| row.get::<_, String>(0),
        )?;
        let rows = rows
            .map(|row| Ok(serde_json::from_str(&row?)?))
            .collect::<Result<Vec<_>, IndexError>>()?;
        Ok(page(rows, limit))
    }

    pub fn spell_access_to(&self, key: &RecordKey) -> Result<Vec<SpellAccess>, IndexError> {
        self.count_statement();
        read(
            self.native()?,
            "e.target_record_id=(SELECT record_id FROM records WHERE key=?)",
            &[&key.to_string()],
        )
    }

    pub fn spell_access_exists(&self, key: &RecordKey) -> Result<bool, IndexError> {
        self.count_statement();
        Ok(self.native()?.prepare_cached(
            "SELECT 1 FROM records r WHERE r.key=?1 AND (
               EXISTS(SELECT 1 FROM progression_edges WHERE source_record_id=r.record_id AND kind='spell_access')
               OR EXISTS(SELECT 1 FROM progression_edges WHERE target_record_id=r.record_id AND kind='spell_access'))"
        )?.exists([key.to_string()])?)
    }

    pub fn spell_access_subject(
        &self,
        subject: &str,
        outgoing: bool,
        offset: usize,
        limit: usize,
    ) -> Result<ProgressionPage<SpellAccess>, IndexError> {
        self.count_statement();
        let predicate = if outgoing {
            "e.source_record_id IN (SELECT source_record_id FROM progression_edges WHERE target_subject=?1 AND kind='spell_access')
              AND json_extract(e.mechanism_json,'$.mechanism.choice')=?1"
        } else {
            "e.target_subject=?1"
        };
        let db = self.native()?;
        let sql = format!(
            "SELECT e.mechanism_json FROM progression_edges e WHERE e.kind='spell_access'
             AND ({predicate}) ORDER BY e.ordinal LIMIT ?2 OFFSET ?3"
        );
        let mut stmt = db.prepare_cached(&sql)?;
        let offset = i64::try_from(offset)
            .map_err(|_| IndexError::Invalid("invalid spell access offset".into()))?;
        let rows = stmt.query_map(params![subject, query_limit(limit)?, offset], |row| {
            row.get::<_, String>(0)
        })?;
        let rows = rows
            .map(|row| Ok(serde_json::from_str(&row?)?))
            .collect::<Result<Vec<_>, IndexError>>()?;
        Ok(page(rows, limit))
    }
}

pub(crate) fn validate(
    connection: &Connection,
    observed: SpellAccessPreparation,
) -> Result<usize, IndexError> {
    let expected = observed
        .routes(false)
        .map_err(IndexError::Invalid)?
        .iter()
        .map(serde_json::to_string)
        .collect::<Result<BTreeSet<_>, _>>()?;
    let stored = read(connection, "1", &[])?;
    let mut remaining = expected;
    for fact in &stored {
        if !remaining.remove(&serde_json::to_string(fact)?) {
            return Err(IndexError::Invalid(format!(
                "unexpected spell access route on {}",
                fact.provider
            )));
        }
    }
    if !remaining.is_empty() {
        return Err(IndexError::Invalid(
            "missing checked spell access routes".into(),
        ));
    }
    Ok(stored.len())
}
