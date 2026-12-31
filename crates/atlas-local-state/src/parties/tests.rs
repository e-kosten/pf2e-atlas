use super::*;
use crate::test_support::{assert_trigger, trace_statements};
use crate::{CharactersWrite, LocalStateError, test_support::initialize_schema};
use rusqlite::Connection;

fn connection() -> Connection {
    let connection = Connection::open_in_memory().unwrap();
    connection.execute_batch("PRAGMA foreign_keys=ON").unwrap();
    initialize_schema(&connection).unwrap();
    connection
}

fn member(connection: &Connection, owner: i64, name: &str, level: Option<i64>) -> PartyMemberInput {
    PartyMemberInput {
        character_key: CharactersWrite::from_connection(connection, owner)
            .create(name, level, None)
            .unwrap()
            .character_key,
    }
}

#[test]
fn party_members_cannot_be_read_or_replaced_through_another_owner() {
    let mut connection = connection();
    let tx = connection.transaction().unwrap();
    tx.execute(
        "INSERT INTO principals (id, principal_key, name) VALUES (2, 'second', 'Second')",
        [],
    )
    .unwrap();
    let first = PartiesWrite::from_connection(&tx, 1);
    let second = PartiesWrite::from_connection(&tx, 2);
    let foreign_member = member(&tx, 1, "First", None);
    let own_member = member(&tx, 2, "Second", None);
    let other = first
        .create("Party", std::slice::from_ref(&foreign_member))
        .unwrap();
    let own = second.create("Party", &[own_member]).unwrap();

    assert_eq!(second.list().unwrap(), vec![own.clone()]);
    assert!(second.candidates(&other.party_key).unwrap().is_empty());
    let matches = second.candidates(" Party ").unwrap();
    assert_eq!(matches.len(), 1);
    assert_eq!(matches[0].party_key, own.party_key);
    assert!(matches!(
        second.get(&other.party_key),
        Err(LocalStateError::PartyNotFound(_))
    ));
    assert!(matches!(
        second.rename(&other.party_key, other.revision, "Changed"),
        Err(LocalStateError::PartyNotFound(_))
    ));
    assert!(matches!(
        second.delete(&other.party_key, other.revision),
        Err(LocalStateError::PartyNotFound(_))
    ));
    assert!(matches!(
        second.append_members(&own.party_key, own.revision, &[foreign_member]),
        Err(LocalStateError::CharacterNotFound(_))
    ));
    assert!(matches!(
        second.append_member(
            &other.party_key,
            other.revision,
            &own.members[0].character_key
        ),
        Err(LocalStateError::PartyNotFound(_))
    ));
    assert!(matches!(
        second.append_member(
            &own.party_key,
            own.revision,
            &other.members[0].character_key
        ),
        Err(LocalStateError::CharacterNotFound(_))
    ));
    assert_eq!(second.get(&own.party_key).unwrap(), own);
    assert_eq!(first.get(&other.party_key).unwrap(), other);
}

#[test]
fn failed_roster_save_rolls_back_its_action_even_if_the_caller_commits() {
    let mut connection = connection();
    let tx = connection.transaction().unwrap();
    let parties = PartiesWrite::from_connection(&tx, 1);
    let original = parties
        .create(
            "Original",
            &[
                member(&tx, 1, "First", None),
                member(&tx, 1, "Second", None),
            ],
        )
        .unwrap();
    let replacement = [
        member(&tx, 1, "Added", None),
        member(&tx, 1, "Reject", None),
    ];
    tx.execute_batch("CREATE TRIGGER reject_member BEFORE INSERT ON party_character_memberships WHEN (SELECT name FROM characters WHERE character_key=NEW.character_key)='Reject' BEGIN SELECT RAISE(ABORT,'test member failure'); END;").unwrap();
    assert_trigger(
        parties
            .append_members(&original.party_key, original.revision, &replacement)
            .unwrap_err(),
        "test member failure",
    );
    assert_trigger(
        parties
            .create("Failed new party", &replacement)
            .unwrap_err(),
        "test member failure",
    );
    tx.commit().unwrap();
    assert_eq!(
        PartiesRead::from_connection(&connection, 1).list().unwrap(),
        vec![original]
    );
}

#[test]
fn stale_edits_and_deletions_preserve_newer_party_names_and_members() {
    let mut connection = connection();
    let tx = connection.transaction().unwrap();
    let parties = PartiesWrite::from_connection(&tx, 1);
    let original_member = member(&tx, 1, "First", None);
    let party = parties
        .create("Original", std::slice::from_ref(&original_member))
        .unwrap();
    let latest = parties
        .rename(&party.party_key, party.revision, "Latest")
        .unwrap();
    assert_eq!(latest.name, "Latest");
    assert_eq!(latest.members, party.members);
    assert!(matches!(
        parties.rename(&party.party_key, party.revision, "Stale"),
        Err(LocalStateError::PartyConflict)
    ));
    assert!(matches!(
        parties.delete(&party.party_key, party.revision),
        Err(LocalStateError::PartyConflict)
    ));
    assert_eq!(parties.get(&party.party_key).unwrap(), latest);
}

#[test]
fn memberships_use_live_character_levels_and_preserve_distinct_same_names() {
    let mut connection = connection();
    let tx = connection.transaction().unwrap();
    let parties = PartiesWrite::from_connection(&tx, 1);
    let characters = CharactersWrite::from_connection(&tx, 1);
    let first = member(&tx, 1, "Same", Some(4));
    let second = member(&tx, 1, "Same", None);
    let party = parties
        .create("Mixed", &[first.clone(), second.clone()])
        .unwrap();
    assert_ne!(first.character_key, second.character_key);
    assert_eq!(
        party.members.iter().map(|m| m.level).collect::<Vec<_>>(),
        vec![Some(4), None]
    );
    for level in [-1, 0, 21, i64::MAX] {
        assert!(matches!(
            characters.update(&first.character_key, 0, "Changed", Some(level), None),
            Err(crate::LocalStateError::InvalidParty(_))
        ));
        assert_eq!(parties.get(&party.party_key).unwrap(), party);
    }
    characters
        .update(&first.character_key, 0, "Same", None, None)
        .unwrap();
    characters
        .update(&second.character_key, 0, "Same", Some(20), None)
        .unwrap();
    let changed = parties
        .reorder_members(
            &party.party_key,
            party.revision,
            &[second.clone(), first.clone()],
        )
        .unwrap();
    assert_eq!(changed.members[1].character_key, first.character_key);
    assert_eq!(
        changed.members.iter().map(|m| m.level).collect::<Vec<_>>(),
        vec![Some(20), None]
    );
    assert!(matches!(
        parties.reorder_members(
            &party.party_key,
            changed.revision,
            &[second.clone(), second]
        ),
        Err(crate::LocalStateError::InvalidParty(_))
    ));
    assert_eq!(parties.get(&party.party_key).unwrap(), changed);
    tx.commit().unwrap();
    assert_eq!(
        PartiesRead::from_connection(&connection, 1)
            .get(&party.party_key)
            .unwrap(),
        changed
    );
}

#[test]
fn party_identity_queries_do_not_fetch_unrelated_rosters() {
    let mut connection = connection();
    let tx = connection.transaction().unwrap();
    let party = PartiesWrite::from_connection(&tx, 1)
        .create("Heroes", &[member(&tx, 1, "Hero", None)])
        .unwrap();
    PartiesWrite::from_connection(&tx, 1)
        .create("Empty", &[])
        .unwrap();
    tx.commit().unwrap();
    for extra in [0, 32] {
        let tx = connection.transaction().unwrap();
        for n in 0..extra {
            PartiesWrite::from_connection(&tx, 1)
                .create(&format!("Unrelated {n}"), &[member(&tx, 1, "Other", None)])
                .unwrap();
        }
        tx.commit().unwrap();
        let (selected, statements) = trace_statements(&mut connection, |connection| {
            let reader = PartiesRead::from_connection(connection, 1);
            let matches = reader.candidates(&party.party_key)?;
            assert_eq!(matches.len(), 1);
            reader.get(&matches[0].party_key)
        })
        .unwrap();
        assert_eq!(selected, party);
        assert_eq!(
            statements.len(),
            3,
            "one identity read, one party read and one roster read"
        );
        let (summaries, statements) = trace_statements(&mut connection, |connection| {
            PartiesRead::from_connection(connection, 1).directory()
        })
        .unwrap();
        assert_eq!(
            statements.len(),
            1,
            "one directory read for every party count"
        );
        let (rosters, statements) = trace_statements(&mut connection, |connection| {
            PartiesRead::from_connection(connection, 1).list()
        })
        .unwrap();
        assert_eq!(statements.len(), 1, "one bulk roster read");
        assert_eq!(summaries.len(), 2 + extra);
        assert_eq!(summaries[0].name, "Empty");
        assert_eq!(summaries[0].member_count, 0);
        assert!(summaries[1..].iter().all(|party| party.member_count == 1));
        assert_eq!(summaries.len(), rosters.len());
        for (summary, roster) in summaries.iter().zip(rosters) {
            assert_eq!(summary.party_key, roster.party_key);
            assert_eq!(summary.member_count as usize, roster.members.len());
        }
    }
}

#[test]
fn append_preserves_sparse_order_and_compacts_only_at_the_position_limit() {
    let mut connection = connection();
    let tx = connection.transaction().unwrap();
    let parties = PartiesWrite::from_connection(&tx, 1);
    let first = member(&tx, 1, "First", None);
    let second = member(&tx, 1, "Second", None);
    let third = member(&tx, 1, "Third", None);
    let party = parties
        .create("Party", std::slice::from_ref(&first))
        .unwrap();
    let positions = || {
        tx.prepare(
            "SELECT position FROM party_character_memberships WHERE party_key=?1 ORDER BY position",
        )
        .unwrap()
        .query_map([&party.party_key], |row| row.get::<_, i64>(0))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap()
    };
    tx.execute(
        "UPDATE party_character_memberships SET position=10 WHERE party_key=?1",
        [&party.party_key],
    )
    .unwrap();
    parties
        .append_member(&party.party_key, party.revision, &second.character_key)
        .unwrap();
    assert_eq!(positions(), [10, 11]);
    let inserted = parties.get(&party.party_key).unwrap();
    assert_eq!(inserted.revision, party.revision + 1);
    tx.execute(
        "UPDATE party_character_memberships SET position=?1 WHERE character_key=?2",
        rusqlite::params![i64::MAX, second.character_key],
    )
    .unwrap();

    assert!(matches!(
        parties.append_member(&party.party_key, party.revision, &third.character_key),
        Err(LocalStateError::PartyConflict)
    ));
    assert!(matches!(
        parties.append_member(&party.party_key, inserted.revision, &first.character_key),
        Err(LocalStateError::InvalidParty(_))
    ));
    assert!(matches!(
        parties.append_member(&party.party_key, inserted.revision, "absent"),
        Err(LocalStateError::CharacterNotFound(_))
    ));
    assert_eq!(positions(), [10, i64::MAX]);
    assert_eq!(parties.get(&party.party_key).unwrap(), inserted);
    parties
        .append_member(&party.party_key, inserted.revision, &third.character_key)
        .unwrap();
    assert_eq!(positions(), [0, 1, 2]);
    let latest = parties.get(&party.party_key).unwrap();
    assert_eq!(latest.revision, inserted.revision + 1);
    assert_eq!(
        latest
            .members
            .iter()
            .map(|member| &member.character_key)
            .collect::<Vec<_>>(),
        [
            &first.character_key,
            &second.character_key,
            &third.character_key
        ]
    );
}

#[test]
fn append_rejects_a_fifty_member_roster_without_advancing_its_revision() {
    let mut connection = connection();
    let tx = connection.transaction().unwrap();
    let parties = PartiesWrite::from_connection(&tx, 1);
    let members = (0..49)
        .map(|index| member(&tx, 1, &format!("Member {index}"), None))
        .collect::<Vec<_>>();
    let party = parties.create("Nearly full", &members).unwrap();
    let fiftieth = member(&tx, 1, "Last member", None);
    let extra = member(&tx, 1, "Too many", None);
    parties
        .append_member(&party.party_key, party.revision, &fiftieth.character_key)
        .unwrap();
    let full = parties.get(&party.party_key).unwrap();
    assert_eq!(full.members.len(), 50);
    assert_eq!(
        full.members.last().unwrap().character_key,
        fiftieth.character_key
    );
    assert!(matches!(
        parties.append_member(&party.party_key, full.revision, &extra.character_key),
        Err(LocalStateError::InvalidParty(
            "A party can contain at most 50 PCs."
        ))
    ));
    assert_eq!(parties.get(&party.party_key).unwrap(), full);
}

#[test]
fn edits_only_touch_affected_party_members() {
    let mut conn = connection();
    let db = conn.transaction().unwrap();
    let parties = PartiesWrite::from_connection(&db, 1);
    let a = member(&db, 1, "A", None);
    let b = member(&db, 1, "B", None);
    let c = member(&db, 1, "C", None);
    let party = parties.create("Team", std::slice::from_ref(&a)).unwrap();
    let key = &party.party_key;
    db.execute_batch("CREATE TRIGGER keep_first BEFORE DELETE ON party_character_memberships WHEN OLD.position=0 BEGIN SELECT RAISE(ABORT,'unexpected rewrite'); END;
 CREATE TRIGGER keep_first_position BEFORE UPDATE ON party_character_memberships WHEN OLD.position=0 BEGIN SELECT RAISE(ABORT,'unexpected update'); END;").unwrap();
    parties
        .append_members(key, party.revision, &[b.clone(), c.clone()])
        .unwrap();
    let next = parties
        .reorder_members(key, party.revision + 1, &[a, c.clone(), b.clone()])
        .unwrap();
    assert_eq!(next.revision, party.revision + 2);
    assert_eq!(next.members[1].character_key, c.character_key);
    let after = parties
        .remove_members(key, next.revision, &[b.character_key])
        .unwrap();
    assert_eq!(
        after
            .members
            .iter()
            .map(|m| m.name.as_str())
            .collect::<Vec<_>>(),
        ["A", "C"]
    );
    assert!(matches!(
        parties.remove_members(key, after.revision, &["missing".into()]),
        Err(crate::LocalStateError::InvalidParty(_))
    ));
    assert_eq!(parties.get(key).unwrap(), after);
}
