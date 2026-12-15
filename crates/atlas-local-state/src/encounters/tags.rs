use super::EncountersRead;
use crate::{LocalStateError, LocalStateResult};
use rusqlite::{Connection, params};
use std::collections::BTreeMap;

impl EncountersRead<'_> {
    pub fn tags(&self, encounter_key: &str) -> LocalStateResult<Vec<String>> {
        let mut statement = self.connection.prepare(
            "SELECT t.tag FROM encounters e LEFT JOIN encounter_tags t ON e.id=t.encounter_id
             WHERE e.owner_id=?1 AND e.encounter_key=?2 ORDER BY t.tag COLLATE NOCASE,t.tag",
        )?;
        let mut rows = statement.query(params![self.owner_id, encounter_key])?;
        // A parent without labels yields one NULL row. No row means no owned parent.
        let mut tags = None;
        while let Some(row) = rows.next()? {
            let labels = tags.get_or_insert_with(Vec::new);
            if let Some(tag) = row.get::<_, Option<String>>(0)? {
                labels.push(tag);
            }
        }
        tags.ok_or_else(|| LocalStateError::EncounterNotFound(encounter_key.to_string()))
    }
}

pub(super) fn for_directory(
    db: &Connection,
    owner: i64,
) -> LocalStateResult<BTreeMap<String, Vec<String>>> {
    let mut tags = BTreeMap::<String, Vec<String>>::new();
    let mut statement = db.prepare(
        "SELECT e.encounter_key,t.tag FROM encounter_tags t
         JOIN encounters e ON e.id=t.encounter_id WHERE e.owner_id=?1
         ORDER BY e.id,t.tag COLLATE NOCASE,t.tag",
    )?;
    let mut rows = statement.query([owner])?;
    while let Some(row) = rows.next()? {
        tags.entry(row.get(0)?).or_default().push(row.get(1)?);
    }
    Ok(tags)
}

/// The caller obtained id from an owned parent insert or update in this action.
pub(super) fn insert(db: &Connection, id: i64, tags: &[String]) -> LocalStateResult<()> {
    if tags.is_empty() {
        return Ok(());
    }
    let mut statement = db.prepare("INSERT INTO encounter_tags(encounter_id,tag) VALUES(?1,?2)")?;
    for tag in tags {
        statement.execute(params![id, tag])?;
    }
    Ok(())
}
