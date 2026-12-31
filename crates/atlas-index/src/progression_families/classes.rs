//! Reconstruct exactly one roster from the published start and the effects it addresses.
use crate::{IndexError, SqliteIndexReader, prepared_progression::bodies};
use atlas_domain::{Effect, EffectAddress, QueryFieldState, ReceiptLane, RecordKey};
use atlas_record::progression::class_sources::{Chapter, ClassField, ClassSchedule};

fn invalid() -> IndexError {
    IndexError::Invalid("inconsistent class schedule".into())
}

fn state(row: &rusqlite::Row<'_>, column: usize) -> Result<QueryFieldState, IndexError> {
    serde_json::from_value(serde_json::Value::String(row.get(column)?)).map_err(Into::into)
}

impl SqliteIndexReader {
    pub fn class_chapter(&self, key: &RecordKey) -> Result<Option<Chapter>, IndexError> {
        use rusqlite::OptionalExtension;
        self.count_statement();
        let chapter: Option<String> = self
            .native()?
            .query_row(
                "SELECT json_extract(h.advancement_json,'$.chapter')
             FROM records r JOIN record_progression h ON h.record_id=r.record_id AND h.part=0
             WHERE r.key=?",
                [key.to_string()],
                |row| row.get(0),
            )
            .optional()?
            .flatten();
        Ok(chapter
            .map(|value| serde_json::from_str(&value))
            .transpose()?)
    }

    pub fn progression_class_feat_levels(&self, key: &RecordKey) -> Result<Vec<u64>, IndexError> {
        self.count_statement();
        let mut statement=self.native()?.prepare_cached(
            "SELECT level.value FROM records r JOIN record_progression h ON h.record_id=r.record_id AND h.part=0
             CROSS JOIN json_each(h.advancement_json,'$.feat_levels.value') level
             WHERE r.key=? AND json_extract(h.advancement_json,'$.slug') IS NOT NULL ORDER BY level.key"
        )?;
        Ok(statement
            .query_map([key.to_string()], |row| row.get(0))?
            .collect::<Result<Vec<_>, _>>()?)
    }

    pub fn class_schedule(&self, key: &RecordKey) -> Result<Option<ClassSchedule>, IndexError> {
        #[cfg(any(test, feature = "read-metrics"))]
        self.record_progression_read(|m| m.class_schedule_reads += 1);
        self.count_statement();
        let mut statement=self.native()?.prepare_cached(
            "SELECT h.advancement_json,c.key_attributes_state,
              (SELECT json_group_array(a.value ORDER BY a.value) FROM class_key_attributes a WHERE a.class_id=c.id),
              c.simple_weapons_state,c.simple_weapons,c.martial_weapons_state,c.martial_weapons,
              c.advanced_weapons_state,c.advanced_weapons,c.unarmed_attacks_state,c.unarmed_attacks,
              c.unarmored_state,c.unarmored,c.light_armor_state,c.light_armor,
              c.medium_armor_state,c.medium_armor,c.heavy_armor_state,c.heavy_armor
             FROM records r JOIN record_progression h ON h.record_id=r.record_id AND h.part=0
             JOIN class_projection c ON c.root_record_id=r.record_id
             WHERE r.key=? AND h.advancement_json IS NOT NULL"
        )?;
        let mut rows = statement.query([key.to_string()])?;
        let Some(row) = rows.next()? else {
            return Ok(None);
        };
        let mut schedule: ClassSchedule = serde_json::from_str(&row.get::<_, String>(0)?)?;
        let attributes: Vec<String> = serde_json::from_str(&row.get::<_, String>(2)?)?;
        let state_key = state(row, 1)?;
        let ordered = schedule
            .key_order
            .iter()
            .map(|&index| attributes.get(index).cloned().ok_or_else(invalid))
            .collect::<Result<Vec<_>, _>>()?;
        schedule.key_attributes = Some(ClassField {
            state: state_key,
            value: (state_key == QueryFieldState::Value).then_some(ordered),
        });
        for &(_, name, _) in crate::projections::CLASS_PROFICIENCIES {
            let column = row.as_ref().column_index(name)?;
            let state = state(row, row.as_ref().column_index(&format!("{name}_state"))?)?;
            let value = row
                .get::<_, Option<String>>(column)?
                .map(|rank| {
                    atlas_record::source_record::PROFICIENCY_RANKS
                        .iter()
                        .position(|&value| value == rank)
                        .map(|rank| rank as u8)
                        .ok_or_else(invalid)
                })
                .transpose()?;
            schedule
                .ranks
                .insert(name.to_owned(), ClassField { state, value });
        }

        let parts = schedule
            .earned
            .values()
            .copied()
            .chain(
                schedule
                    .features
                    .value
                    .iter()
                    .flatten()
                    .filter_map(|feature| feature.receipt),
            )
            .map(|address| (key.clone(), address.0))
            .collect::<std::collections::BTreeSet<_>>();
        if !parts.is_empty() {
            self.count_statement();
            let grants = bodies(self.native()?, &parts)?;
            let resolve = |EffectAddress(part, step, effect)| {
                grants
                    .get(&(key.clone(), part))
                    .and_then(|grant| grant.grant.steps.get(step))
                    .and_then(|step| step.effects.get(effect).map(|value| (value, step.timing)))
                    .ok_or_else(invalid)
            };
            for (field, &address) in &schedule.earned {
                let (Effect::Proficiency(outcome), _) = resolve(address)? else {
                    return Err(invalid());
                };
                if outcome.field.strip_prefix("/system/") != Some(field.as_str()) {
                    return Err(invalid());
                }
                schedule.ranks.insert(
                    field.clone(),
                    ClassField {
                        state: QueryFieldState::Value,
                        value: Some(outcome.rank.value()),
                    },
                );
            }
            for feature in schedule.features.value.iter_mut().flatten() {
                let Some(address) = feature.receipt else {
                    continue;
                };
                let (Effect::Receive(receipt), timing) = resolve(address)? else {
                    return Err(invalid());
                };
                if receipt.lane != ReceiptLane::Scheduled
                    || receipt.field != feature.field
                    || Some(&receipt.target) != feature.target.as_ref()
                {
                    return Err(invalid());
                }
                if let Some(level) = timing.earliest_level {
                    feature.level.value = Some(level.into());
                }
            }
        }
        if schedule
            .ranks
            .values()
            .chain([&schedule.weapon_rank])
            .any(|field| {
                (field.state == QueryFieldState::Value) != field.value.is_some()
                    || field.value.is_some_and(|rank| rank > 4)
            })
            || schedule.class_dc.is_some_and(|rank| rank > 4)
            || schedule.weapons.iter().any(|(_, rank)| *rank > 4)
        {
            return Err(invalid());
        }
        if !schedule.casting_is_bound() {
            return Err(invalid());
        }
        Ok(Some(schedule))
    }
}
