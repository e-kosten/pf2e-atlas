use super::storage;
use crate::{LocalStateError, LocalStateResult, Party, PartyMemberInput};
use rusqlite::{OptionalExtension, params};
use std::collections::HashSet;

#[derive(Clone, Copy)]
pub struct PartiesRead<'a> {
    pub(super) connection: &'a rusqlite::Connection,
    pub(super) owner_id: i64,
}
pub struct PartiesWrite<'a> {
    pub(super) read: PartiesRead<'a>,
}
impl<'a> std::ops::Deref for PartiesWrite<'a> {
    type Target = PartiesRead<'a>;
    fn deref(&self) -> &Self::Target {
        &self.read
    }
}
impl<'a> PartiesRead<'a> {
    pub(crate) fn from_connection(connection: &'a rusqlite::Connection, owner_id: i64) -> Self {
        Self {
            connection,
            owner_id,
        }
    }
    pub fn list(&self) -> LocalStateResult<Vec<Party>> {
        storage::list(self.connection, self.owner_id)
    }
    pub fn directory(&self) -> LocalStateResult<Vec<crate::PartySummary>> {
        storage::directory(self.connection, self.owner_id)
    }
    pub fn candidates(&self, reference: &str) -> LocalStateResult<Vec<crate::CharacterParty>> {
        storage::candidates(self.connection, self.owner_id, reference)
    }
    pub fn get(&self, key: &str) -> LocalStateResult<Party> {
        storage::get(self.connection, self.owner_id, key)?
            .ok_or_else(|| LocalStateError::PartyNotFound(key.into()))
    }
    pub fn get_at_revision(&self, key: &str, revision: i64) -> LocalStateResult<Party> {
        let party = self.get(key)?;
        if party.revision != revision {
            return Err(LocalStateError::PartyConflict);
        }
        Ok(party)
    }
    pub fn require_revision(&self, key: &str, revision: i64) -> LocalStateResult<()> {
        let actual: i64 = self
            .connection
            .query_row(
                "SELECT revision FROM parties WHERE owner_id=?1 AND party_key=?2",
                params![self.owner_id, key],
                |row| row.get(0),
            )
            .optional()?
            .ok_or_else(|| LocalStateError::PartyNotFound(key.into()))?;
        if actual != revision {
            return Err(LocalStateError::PartyConflict);
        }
        Ok(())
    }
}
impl<'a> PartiesWrite<'a> {
    pub(crate) fn from_connection(connection: &'a rusqlite::Connection, owner_id: i64) -> Self {
        Self {
            read: PartiesRead::from_connection(connection, owner_id),
        }
    }
    pub fn create(&self, name: &str, members: &[PartyMemberInput]) -> LocalStateResult<Party> {
        crate::atomic_action::run(self.connection, || {
            validate(name, members)?;
            let key = storage::new_key("party");
            self.connection.execute(
                "INSERT INTO parties(party_key,name,owner_id) VALUES(?1,?2,?3)",
                params![key, name.trim(), self.owner_id],
            )?;
            storage::replace_members(self.connection, &key, members)?;
            self.get(&key)
        })
    }
    pub fn rename(&self, key: &str, revision: i64, name: &str) -> LocalStateResult<Party> {
        crate::atomic_action::run(self.connection, || {
            self.require_revision(key, revision)?;
            validate_name(name)?;
            self.connection.execute(
                "UPDATE parties SET name=?1,revision=?4 WHERE owner_id=?2 AND party_key=?3",
                params![
                    name.trim(),
                    self.owner_id,
                    key,
                    crate::revision::next(revision)?
                ],
            )?;
            self.get(key)
        })
    }

    pub fn append_member(
        &self,
        key: &str,
        revision: i64,
        character_key: &str,
    ) -> LocalStateResult<()> {
        self.append_members(
            key,
            revision,
            &[PartyMemberInput {
                character_key: character_key.into(),
            }],
        )
    }

    pub fn append_members(
        &self,
        key: &str,
        revision: i64,
        additions: &[PartyMemberInput],
    ) -> LocalStateResult<()> {
        crate::atomic_action::run(self.connection, || {
            self.require_revision(key, revision)?;
            let mut slots = self.slots(key)?;
            if additions.is_empty() {
                return Err(LocalStateError::InvalidParty(
                    "Choose at least one character to add.",
                ));
            }
            validate_member_count(slots.len() + additions.len())?;
            let mut seen: HashSet<_> = slots.iter().map(|(k, _)| k).collect();
            for m in additions {
                if !seen.insert(&m.character_key) {
                    return Err(LocalStateError::InvalidParty(
                        "This character is already in the party.",
                    ));
                }
            }
            let mut last = slots.last().map_or(-1, |(_, p)| *p);
            if last.checked_add(additions.len() as i64).is_none() {
                // Ascending, nonnegative distinct positions can only move left.
                for (i, (k, p)) in slots.drain(..).enumerate() {
                    if p != i as i64 {
                        self.set_position(key, &k, i as i64)?;
                    }
                    last = i as i64;
                }
            }
            for m in additions {
                last += 1;
                storage::insert_member(
                    self.connection,
                    self.owner_id,
                    key,
                    &m.character_key,
                    last,
                )?;
            }
            self.bump(key, revision)
        })
    }

    pub fn remove_members(
        &self,
        key: &str,
        revision: i64,
        keys: &[String],
    ) -> LocalStateResult<Party> {
        crate::atomic_action::run(self.connection, || {
            self.require_revision(key, revision)?;
            if keys.is_empty() {
                return Err(LocalStateError::InvalidParty(
                    "Choose characters to remove.",
                ));
            }
            for k in keys {
                if self.connection.execute("DELETE FROM party_character_memberships WHERE party_key=?1 AND character_key=?2",params![key,k])? != 1 {
                    return Err(LocalStateError::InvalidParty("Choose distinct characters from this party to remove."));
                }
            }
            self.bump(key, revision)?;
            self.get(key)
        })
    }

    pub fn reorder_members(
        &self,
        key: &str,
        revision: i64,
        members: &[PartyMemberInput],
    ) -> LocalStateResult<Party> {
        crate::atomic_action::run(self.connection, || {
            self.require_revision(key, revision)?;
            let slots = self.slots(key)?;
            let mut keys: HashSet<_> = slots.iter().map(|(k, _)| k).collect();
            if slots.len() != members.len()
                || !members.iter().all(|m| keys.remove(&m.character_key))
            {
                return Err(LocalStateError::InvalidParty(
                    "Supply every party character once, in the desired order.",
                ));
            }
            let moved: Vec<_> = slots
                .iter()
                .zip(members)
                .filter(|((k, _), m)| k != &m.character_key)
                .collect();
            let occupied: HashSet<_> = slots.iter().map(|(_, p)| *p).collect();
            // Use free positions outside the permutation, even for sparse restored orders.
            for (((k, _), _), free) in moved
                .iter()
                .zip((0_i64..).filter(|p| !occupied.contains(p)))
            {
                self.set_position(key, k, free)?;
            }
            for ((_, p), member) in moved {
                self.set_position(key, &member.character_key, *p)?;
            }
            self.bump(key, revision)?;
            self.get(key)
        })
    }

    fn slots(&self, key: &str) -> LocalStateResult<Vec<(String, i64)>> {
        let mut query=self.connection.prepare("SELECT character_key,position FROM party_character_memberships WHERE party_key=?1 ORDER BY position")?;
        Ok(query
            .query_map([key], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?)
    }

    fn set_position(&self, key: &str, character: &str, position: i64) -> LocalStateResult<()> {
        self.connection.execute("UPDATE party_character_memberships SET position=?3 WHERE party_key=?1 AND character_key=?2",params![key,character,position])?;
        Ok(())
    }

    pub fn bump(&self, key: &str, revision: i64) -> LocalStateResult<()> {
        if self.connection.execute(
            "UPDATE parties SET revision=?4 WHERE owner_id=?1 AND party_key=?2 AND revision=?3",
            params![
                self.owner_id,
                key,
                revision,
                crate::revision::next(revision)?
            ],
        )? != 1
        {
            return Err(LocalStateError::PartyConflict);
        }
        Ok(())
    }
    pub fn delete(&self, key: &str, revision: i64) -> LocalStateResult<()> {
        crate::atomic_action::run(self.connection, || {
            self.get_at_revision(key, revision)?;
            self.connection.execute(
                "DELETE FROM parties WHERE party_key=?1 AND owner_id=?2",
                params![key, self.owner_id],
            )?;
            Ok(())
        })
    }
}
fn validate_name(name: &str) -> LocalStateResult<()> {
    if name.trim().is_empty() || name.trim().chars().count() > 255 {
        return Err(LocalStateError::InvalidParty(
            "Enter a party name of 1 to 255 characters.",
        ));
    }
    Ok(())
}
fn validate(name: &str, members: &[PartyMemberInput]) -> LocalStateResult<()> {
    validate_name(name)?;
    validate_member_count(members.len())?;
    let mut keys = HashSet::new();
    for member in members {
        if !keys.insert(&member.character_key) {
            return Err(LocalStateError::InvalidParty(
                "Character was supplied twice.",
            ));
        }
    }
    Ok(())
}

pub(super) fn validate_member_count(count: usize) -> LocalStateResult<()> {
    if count > 50 {
        return Err(LocalStateError::InvalidParty(
            "A party can contain at most 50 PCs.",
        ));
    }
    Ok(())
}
