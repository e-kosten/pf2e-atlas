//! Trackers and adjustments both keep an independent positive sequence per participant.
use crate::{LocalStateError, LocalStateResult};
use rusqlite::{Connection, params};

pub(super) enum Countdown {
    Tracker,
    Adjustment,
}

impl Countdown {
    pub(super) fn save(
        self,
        db: &Connection,
        participant: &str,
        key: &str,
        payload: &str,
    ) -> LocalStateResult<()> {
        let (table, id) = match self {
            Self::Tracker => ("encounter_manual_trackers", "tracker_key"),
            Self::Adjustment => ("encounter_adjustments", "adjustment_key"),
        };
        if db.execute(
            &format!("UPDATE {table} SET payload_json=?3 WHERE participant_key=?1 AND {id}=?2"),
            params![participant, key, payload],
        )? == 1
        {
            return Ok(());
        }
        let last: i64 = db.query_row(
            &format!("SELECT COALESCE(MAX(position),0) FROM {table} WHERE participant_key=?1"),
            [participant],
            |row| row.get(0),
        )?;
        let position =
            if let Some(next) = last.checked_add(1) {
                next
            } else {
                let rows = db.prepare(&format!(
                "SELECT {id},position FROM {table} WHERE participant_key=?1 ORDER BY position"
            ))?.query_map([participant],|row|Ok((row.get::<_, String>(0)?,row.get::<_,i64>(1)?)))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
                let mut move_row = db.prepare(&format!(
                    "UPDATE {table} SET position=?3 WHERE participant_key=?1 AND {id}=?2"
                ))?;
                for (position, (id, old)) in (1_i64..).zip(&rows) {
                    if position != *old {
                        move_row.execute(params![participant, id, position])?;
                    }
                }
                i64::try_from(rows.len())
                    .ok()
                    .and_then(|n| n.checked_add(1))
                    .ok_or(LocalStateError::SavedRange("countdown order"))?
            };
        db.execute(&format!(
            "INSERT INTO {table}(participant_key,{id},payload_json,position) VALUES(?1,?2,?3,?4)"
        ), params![participant,key,payload,position])?;
        Ok(())
    }
}
