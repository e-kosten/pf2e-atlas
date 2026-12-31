use super::*;

const FIRST: Migration = Migration {
    backfill: None,
    version: 1,
    name: "user-state",
    sql: "CREATE TABLE saved(id INTEGER PRIMARY KEY,title TEXT NOT NULL) STRICT; INSERT INTO saved VALUES(1,'retained');",
};
pub(super) fn fixture() -> (tempfile::TempDir, Workspace) {
    let dir = tempfile::tempdir().unwrap();
    let workspace = Workspace::at(dir.path().join("atlas.sqlite")).unwrap();
    workspace.migrate(&[FIRST], |_| Ok(())).unwrap();
    (dir, workspace)
}

#[test]
fn a_copy_preserves_saved_data_with_its_own_workspace_identity() {
    let (dir, primary) = fixture();
    let copy = Workspace::at(dir.path().join("copy.sqlite")).unwrap();
    let history = MigrationHistory::new(&[FIRST]);
    let key = primary.read(1).unwrap().workspace_key().unwrap();
    assert!(
        primary
            .seed_copy(&copy, history, "different-workspace", 1, || Ok(()))
            .unwrap_err()
            .to_string()
            .contains("source workspace changed")
    );
    assert!(!copy.path().exists());
    primary
        .seed_copy(&copy, history, &key, 1, || Ok(()))
        .unwrap();

    let primary_read = primary.read(1).unwrap();
    let copy_read = copy.read(1).unwrap();
    assert_ne!(
        primary_read.workspace_key().unwrap(),
        copy_read.workspace_key().unwrap()
    );
    assert_eq!(
        copy_read
            .connection()
            .query_row("SELECT title FROM saved", [], |row| row.get::<_, String>(0))
            .unwrap(),
        "retained"
    );
    drop(copy_read);
    assert!(
        primary
            .seed_copy(&copy, history, &key, 1, || Ok(()))
            .unwrap_err()
            .to_string()
            .contains("destination workspace already exists")
    );
    assert!(
        primary
            .seed_copy(&primary, history, &key, 1, || Ok(()))
            .unwrap_err()
            .to_string()
            .contains("copy resolves to its source")
    );
}

#[test]
fn update_preflight_requires_the_target_ledger_without_migrating_the_workspace() {
    let (_dir, workspace) = fixture();
    let second = Migration {
        version: 2,
        name: "later",
        sql: "UPDATE saved SET title='upgraded';",
        backfill: None,
    };
    let history = [FIRST, second];
    let ledger = MigrationHistory::new(&history).ledger();
    let read = workspace.read(1).unwrap();
    assert_eq!(
        workspace.check_update_history(&ledger).unwrap(),
        (read.workspace_key().unwrap(), 1)
    );
    drop(read);

    let mut divergent = ledger;
    divergent.entries[0].checksum = "0".repeat(64);
    assert!(matches!(
        workspace.check_update_history(&divergent),
        Err(StorageError::Migration(_))
    ));
    assert!(!workspace.upgrade_backup_path().exists());
    assert_eq!(
        workspace
            .read(1)
            .unwrap()
            .connection()
            .query_row("SELECT title FROM saved", [], |row| row.get::<_, String>(0))
            .unwrap(),
        "retained"
    );
}

#[test]
fn read_session_allows_local_validation_tables_but_cannot_change_saved_data() {
    let (_dir, workspace) = fixture();
    let read = workspace.read(1).unwrap();
    read.connection()
        .execute_batch("CREATE TEMP TABLE validation_probe(value INTEGER);")
        .unwrap();
    assert_eq!(
        read.connection()
            .execute("UPDATE saved SET title='changed'", [])
            .unwrap_err()
            .sqlite_error_code(),
        Some(rusqlite::ErrorCode::ReadOnly)
    );
    assert_eq!(
        read.connection()
            .query_row("SELECT title FROM saved", [], |row| row.get::<_, String>(0))
            .unwrap(),
        "retained"
    );
}

#[test]
fn saved_write_pause_drains_writers_without_closing_reads() {
    let (_dir, workspace) = fixture();
    let write_guard = workspace.saved_write_guard().unwrap();
    assert!(matches!(
        workspace.pause_saved_writes(),
        Err(StorageError::Busy)
    ));
    drop(write_guard);

    let pause = workspace.pause_saved_writes().unwrap();
    assert!(workspace.saved_writes_paused().unwrap());
    assert!(matches!(
        workspace.saved_write_guard(),
        Err(StorageError::SavedWritesPaused)
    ));
    assert_eq!(workspace.read(1).unwrap().reference_revision().unwrap(), 0);

    drop(pause);
    assert!(!workspace.saved_writes_paused().unwrap());
    workspace.saved_write_guard().unwrap();
}

#[test]
fn scoped_publication_rolls_back_on_other_structural_sql() {
    let (_dir, workspace) = fixture();
    let owner = workspace.update_owner().unwrap();
    let result: StorageResult<()> = owner.publish_with_new_vector_tables(
        1,
        &[],
        |_| Ok(()),
        |connection| {
            connection.execute("UPDATE saved SET title='changed'", [])?;
            connection.execute("DROP TABLE saved", [])?;
            Ok(())
        },
    );
    assert!(matches!(result, Err(StorageError::StructuralPublication)));
    let read = workspace.read(1).unwrap();
    assert_eq!(read.reference_revision().unwrap(), 0);
    assert_eq!(
        read.connection()
            .query_row("SELECT title FROM saved", [], |row| row.get::<_, String>(0))
            .unwrap(),
        "retained"
    );
}

#[test]
fn abandoned_maintenance_requires_validated_recovery_without_new_revision() {
    let (_dir, workspace) = fixture();
    let owner = workspace.update_owner().unwrap();
    drop(owner.maintenance(1, "interrupted publication").unwrap());
    workspace
        .migrate(&[FIRST], |_| panic!("recovery requires domain coordinator"))
        .unwrap();
    assert!(matches!(
        workspace.read(1),
        Err(StorageError::Maintenance(_))
    ));
    drop(owner);
    // Opening the known schema authenticates its ledger but cannot reopen it.
    workspace.migrate(&[FIRST], |_| Ok(())).unwrap();
    assert!(matches!(
        workspace.read(1),
        Err(StorageError::Maintenance(_))
    ));
    let owner = workspace.update_owner().unwrap();
    let rejected: StorageResult<bool> = owner.recover_maintenance(1, |_| {
        Err(StorageError::Migration("invalid committed state".into()))
    });
    assert!(
        matches!(rejected, Err(StorageError::Migration(message)) if message == "invalid committed state")
    );
    assert!(matches!(
        workspace.read(1),
        Err(StorageError::Maintenance(_))
    ));
    let recovered: StorageResult<bool> = owner.recover_maintenance(1, |connection| {
        assert_eq!(
            connection.query_row("SELECT title FROM saved", [], |row| row.get::<_, String>(0))?,
            "retained"
        );
        Ok(())
    });
    assert!(recovered.unwrap());
    assert_eq!(workspace.read(1).unwrap().reference_revision().unwrap(), 0);
}

#[test]
fn pending_schema_upgrade_retains_interrupted_maintenance_until_recovery() {
    let (_dir, workspace) = fixture();
    let owner = workspace.update_owner().unwrap();
    drop(owner.maintenance(1, "interrupted publication").unwrap());
    drop(owner);
    let second = Migration {
        backfill: None,
        version: 2,
        name: "additional field",
        sql: "ALTER TABLE saved ADD COLUMN note TEXT;",
    };
    workspace.migrate(&[FIRST, second], |_| Ok(())).unwrap();
    assert!(matches!(
        workspace.read(2),
        Err(StorageError::Maintenance(_))
    ));
    let owner = workspace.update_owner().unwrap();
    let result: StorageResult<bool> = owner.recover_maintenance(2, |connection| {
        assert_eq!(
            connection.query_row("SELECT title FROM saved", [], |row| row.get::<_, String>(0))?,
            "retained"
        );
        Ok(())
    });
    assert!(result.unwrap());
    assert_eq!(workspace.read(2).unwrap().reference_revision().unwrap(), 0);
}

#[test]
fn failed_upgrade_rolls_back_schema_data_and_ledger_and_keeps_backup() {
    let (_dir, workspace) = fixture();
    let second = Migration {
        backfill: None,
        version: 2,
        name: "backfill",
        sql: "ALTER TABLE saved ADD COLUMN extra INTEGER; UPDATE saved SET extra=7,title='bad';",
    };
    let failure = workspace.migrate(&[FIRST, second], |db| {
        let value: i64 = db.query_row("SELECT extra FROM saved WHERE title='bad'", [], |row| {
            row.get(0)
        })?;
        assert_eq!(value, 7);
        Err(StorageError::Migration("failed invariant".into()))
    });
    assert!(
        matches!(failure, Err(StorageError::Migration(message)) if message == "failed invariant")
    );
    let reader = workspace.read(1).unwrap();
    assert_eq!(
        reader
            .connection()
            .query_row("SELECT title FROM saved", [], |r| r.get::<_, String>(0))
            .unwrap(),
        "retained"
    );
    assert_eq!(
        reader
            .connection()
            .query_row(
                "SELECT count(*) FROM pragma_table_info('saved') WHERE name='extra'",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
        0
    );
    assert_eq!(
        reader
            .connection()
            .query_row("SELECT count(*) FROM schema_migrations", [], |r| r
                .get::<_, i64>(0))
            .unwrap(),
        1
    );
    let backup = rusqlite::Connection::open(workspace.upgrade_backup_path()).unwrap();
    assert_eq!(
        backup
            .query_row("PRAGMA journal_mode", [], |row| row.get::<_, String>(0))
            .unwrap(),
        "delete"
    );
    assert_eq!(
        backup
            .query_row("PRAGMA user_version", [], |r| r.get::<_, u32>(0))
            .unwrap(),
        1
    );
    assert_eq!(
        backup
            .query_row("SELECT title FROM saved", [], |r| r.get::<_, String>(0))
            .unwrap(),
        "retained"
    );
}

#[test]
fn successful_upgrade_rejects_old_process_and_changed_migration_history() {
    let (_dir, workspace) = fixture();
    let second = Migration {
        backfill: None,
        version: 2,
        name: "backfill",
        sql: "ALTER TABLE saved ADD COLUMN extra INTEGER; UPDATE saved SET extra=7;",
    };
    workspace.migrate(&[FIRST, second], |_| Ok(())).unwrap();
    assert!(matches!(
        workspace.read(1),
        Err(StorageError::Schema { actual: 2, .. })
    ));
    assert_eq!(
        workspace
            .read(2)
            .unwrap()
            .connection()
            .query_row("SELECT extra FROM saved", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        7
    );
    let changed = Migration {
        backfill: None,
        version: 1,
        name: "user-state",
        sql: "SELECT 1",
    };
    assert!(matches!(
        workspace.migrate(&[changed], |_| Ok(())),
        Err(StorageError::Schema { .. })
    ));
    assert!(matches!(
        workspace.migrate(&[changed, second], |_| Ok(())),
        Err(StorageError::Migration(_))
    ));
}

#[test]
fn maintenance_waits_for_readers_and_failed_publication_requires_recovery() {
    let (_dir, workspace) = fixture();
    let owner = workspace.update_owner().unwrap();
    let read = workspace.read(1).unwrap();
    assert!(matches!(
        owner.maintenance(1, "source update"),
        Err(StorageError::Busy)
    ));
    drop(read);
    let maintenance = owner.maintenance(1, "source update").unwrap();
    assert!(matches!(workspace.read(1), Err(StorageError::Busy)));
    let failed: Result<(), rusqlite::Error> = maintenance.publish(|c| {
        c.execute("UPDATE saved SET title='bad'", [])?;
        c.cache_flush()?;
        c.execute("INSERT INTO saved VALUES(1,'duplicate')", [])?;
        Ok(())
    });
    assert_eq!(
        failed.unwrap_err().sqlite_error().unwrap().extended_code,
        rusqlite::ffi::SQLITE_CONSTRAINT_PRIMARYKEY
    );
    drop(maintenance);
    drop(owner);
    assert!(matches!(
        workspace.read(1),
        Err(StorageError::Maintenance(_))
    ));
    let owner = workspace.update_owner().unwrap();
    let maintenance = owner.maintenance(1, "resume").unwrap();
    let recovered: Result<(), rusqlite::Error> = maintenance.publish(|c| {
        assert_eq!(
            c.query_row("SELECT title FROM saved", [], |r| r.get::<_, String>(0))?,
            "retained"
        );
        c.execute("UPDATE saved SET title='published'", [])?;
        Ok(())
    });
    recovered.unwrap();
    drop(maintenance);
    drop(owner);
    let read = workspace.read(1).unwrap();
    assert_eq!(read.reference_revision().unwrap(), 1);
    assert_eq!(
        read.connection()
            .query_row("SELECT title FROM saved", [], |r| r.get::<_, String>(0))
            .unwrap(),
        "published"
    );
}

#[test]
fn bounded_snapshot_is_coherent_and_new_operation_observes_committed_state() {
    let (_dir, workspace) = fixture();
    let reader = workspace.read(1).unwrap();
    let writer = workspace.write(1).unwrap();
    writer
        .connection()
        .execute("UPDATE saved SET title='new'", [])
        .unwrap();
    writer.commit().unwrap();
    assert_eq!(
        reader
            .connection()
            .query_row("SELECT title FROM saved", [], |r| r.get::<_, String>(0))
            .unwrap(),
        "retained"
    );
    drop(reader);
    assert_eq!(
        workspace
            .read(1)
            .unwrap()
            .connection()
            .query_row("SELECT title FROM saved", [], |r| r.get::<_, String>(0))
            .unwrap(),
        "new"
    );
    let writer = workspace.write(1).unwrap();
    writer
        .connection()
        .execute("UPDATE saved SET title='dropped'", [])
        .unwrap();
    drop(writer);
    assert_eq!(
        workspace
            .read(1)
            .unwrap()
            .connection()
            .query_row("SELECT title FROM saved", [], |r| r.get::<_, String>(0))
            .unwrap(),
        "new"
    );
}

#[test]
fn unknown_databases_are_not_initialized_or_erased() {
    let dir = tempfile::tempdir().unwrap();
    let workspace = Workspace::at(dir.path().join("unknown.sqlite")).unwrap();
    let connection = rusqlite::Connection::open(workspace.path()).unwrap();
    connection
        .execute_batch("CREATE TABLE important(value TEXT); INSERT INTO important VALUES('keep');")
        .unwrap();
    assert!(matches!(
        workspace.migrate(&[FIRST], |_| Ok(())),
        Err(StorageError::Unsupported(_))
    ));
    assert_eq!(
        connection
            .query_row("SELECT value FROM important", [], |r| r.get::<_, String>(0))
            .unwrap(),
        "keep"
    );
}

#[test]
fn flushed_vec_and_fts_participate_in_the_same_rollback_as_user_state() {
    atlas_sqlite_vec::register_sqlite_vec_auto_extension().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let workspace = Workspace::at(dir.path().join("atlas.sqlite")).unwrap();
    let vector = Migration {
        backfill: None,
        version: 2,
        name: "search",
        sql: "CREATE VIRTUAL TABLE vectors USING vec0(id INTEGER PRIMARY KEY,embedding float[4]); CREATE VIRTUAL TABLE text_search USING fts5(name);",
    };
    workspace.migrate(&[FIRST, vector], |_| Ok(())).unwrap();
    let write = workspace.write(2).unwrap();
    write.connection().execute_batch("INSERT INTO vectors VALUES(1,zeroblob(16)); INSERT INTO text_search VALUES('sample'); UPDATE saved SET title='bad';").unwrap();
    write.connection().execute_batch("CREATE VIRTUAL TABLE new_vectors USING vec0(id INTEGER PRIMARY KEY,embedding float[4]); INSERT INTO new_vectors VALUES(1,zeroblob(16));").unwrap();
    write.connection().cache_flush().unwrap();
    drop(write);
    let read = workspace.read(2).unwrap();
    assert!(
        !read
            .connection()
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name='new_vectors')",
                [],
                |r| r.get::<_, bool>(0)
            )
            .unwrap()
    );
    assert_eq!(
        read.connection()
            .query_row("SELECT count(*) FROM vectors", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        0
    );
    assert_eq!(
        read.connection()
            .query_row(
                "SELECT count(*) FROM text_search WHERE text_search MATCH 'sample'",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
        0
    );
    assert_eq!(
        read.connection()
            .query_row("SELECT title FROM saved", [], |r| r.get::<_, String>(0))
            .unwrap(),
        "retained"
    );
}

#[test]
fn composed_action_rolls_back_on_error_and_unwind() {
    let (_dir, workspace) = fixture();
    let failed: StorageResult<()> = workspace.write_action(1, |session| {
        session
            .connection()
            .execute("UPDATE saved SET title='partial'", [])?;
        Err(StorageError::Migration("action failed".into()))
    });
    assert!(matches!(failed, Err(StorageError::Migration(message)) if message == "action failed"));
    let panic = std::panic::catch_unwind(|| {
        let _: StorageResult<()> = workspace.write_action(1, |session| {
            session
                .connection()
                .execute("UPDATE saved SET title='unwound'", [])?;
            panic!("action panicked");
        });
    });
    assert_eq!(
        panic.unwrap_err().downcast_ref::<&str>(),
        Some(&"action panicked")
    );
    assert_eq!(
        workspace
            .read(1)
            .unwrap()
            .connection()
            .query_row("SELECT title FROM saved", [], |row| row.get::<_, String>(0))
            .unwrap(),
        "retained"
    );
    let succeeded: StorageResult<()> = workspace.write_action(1, |session| {
        session
            .connection()
            .execute("UPDATE saved SET title='complete'", [])?;
        Ok(())
    });
    succeeded.unwrap();
    assert_eq!(
        workspace
            .read(1)
            .unwrap()
            .connection()
            .query_row("SELECT title FROM saved", [], |row| row.get::<_, String>(0))
            .unwrap(),
        "complete"
    );
}

#[test]
fn successive_upgrades_replace_backup_with_latest_pre_upgrade_state() {
    let (_dir, workspace) = fixture();
    let second = Migration {
        backfill: None,
        version: 2,
        name: "second",
        sql: "UPDATE saved SET title='second';",
    };
    workspace.migrate(&[FIRST, second], |_| Ok(())).unwrap();
    let third = Migration {
        backfill: None,
        version: 3,
        name: "third",
        sql: "UPDATE saved SET title='third';",
    };
    workspace
        .migrate(&[FIRST, second, third], |_| Ok(()))
        .unwrap();
    let backup = rusqlite::Connection::open(workspace.upgrade_backup_path()).unwrap();
    assert_eq!(
        backup
            .query_row("PRAGMA user_version", [], |r| r.get::<_, u32>(0))
            .unwrap(),
        2
    );
    assert_eq!(
        backup
            .query_row("SELECT title FROM saved", [], |r| r.get::<_, String>(0))
            .unwrap(),
        "second"
    );
}

#[test]
fn current_schema_startup_does_not_contend_with_publisher_preparation() {
    let (_dir, workspace) = fixture();
    let _publisher = workspace.update_owner().unwrap();
    let mut validated = false;
    workspace
        .migrate(&[FIRST], |connection| {
            validated = true;
            assert_eq!(
                connection.query_row("SELECT title FROM saved", [], |r| r.get::<_, String>(0))?,
                "retained"
            );
            assert_eq!(
                connection
                    .execute("UPDATE saved SET title='changed'", [])
                    .unwrap_err()
                    .sqlite_error_code(),
                Some(rusqlite::ErrorCode::ReadOnly)
            );
            Ok(())
        })
        .unwrap();
    assert!(validated);
    assert_eq!(workspace.read(1).unwrap().reference_revision().unwrap(), 0);
    assert!(!workspace.upgrade_backup_path().exists());
    assert!(matches!(
        workspace.migrate(&[FIRST], |_| Err(StorageError::Migration(
            "validator failed".into()
        ))),
        Err(StorageError::Migration(_))
    ));
}

#[test]
fn startup_fast_path_authenticates_history_and_rejects_newer_schema() {
    let (_dir, workspace) = fixture();
    let _publisher = workspace.update_owner().unwrap();
    let changed = Migration {
        backfill: None,
        sql: "SELECT 1",
        ..FIRST
    };
    assert!(matches!(
        workspace.migrate(&[changed], |_| Ok(())),
        Err(StorageError::Migration(_))
    ));
    let connection = rusqlite::Connection::open(workspace.path()).unwrap();
    connection
        .execute("UPDATE schema_migrations SET checksum='tampered'", [])
        .unwrap();
    assert!(matches!(
        workspace.migrate(&[FIRST], |_| Ok(())),
        Err(StorageError::Migration(_))
    ));
    connection.pragma_update(None, "user_version", 2).unwrap();
    assert!(matches!(
        workspace.migrate(&[FIRST], |_| Ok(())),
        Err(StorageError::Schema { actual: 2, .. })
    ));
}

#[test]
fn migrations_use_one_canonical_checksum_across_source_line_endings() {
    use sha2::{Digest, Sha256};

    const LF: &str = "CREATE TABLE saved(id INTEGER PRIMARY KEY,title TEXT NOT NULL) STRICT;\nINSERT INTO saved VALUES(1,'retained');";
    const CRLF: &str = "CREATE TABLE saved(id INTEGER PRIMARY KEY,title TEXT NOT NULL) STRICT;\r\nINSERT INTO saved VALUES(1,'retained');";
    let lf = Migration { sql: LF, ..FIRST };
    let crlf = Migration { sql: CRLF, ..FIRST };
    let dir = tempfile::tempdir().unwrap();
    let workspace = Workspace::at(dir.path().join("atlas.sqlite")).unwrap();
    workspace.migrate(&[crlf], |_| Ok(())).unwrap();
    let connection = rusqlite::Connection::open(workspace.path()).unwrap();
    let checksum = |connection: &rusqlite::Connection| -> String {
        connection
            .query_row(
                "SELECT checksum FROM schema_migrations WHERE version=1",
                [],
                |row| row.get(0),
            )
            .unwrap()
    };
    assert_eq!(checksum(&connection), format!("{:x}", Sha256::digest(LF)));
    drop(connection);
    let second = Migration {
        backfill: None,
        version: 2,
        name: "extra",
        sql: "ALTER TABLE saved ADD COLUMN extra INTEGER;",
    };
    workspace.migrate(&[lf, second], |_| Ok(())).unwrap();
    let read = workspace.read(2).unwrap();
    assert_eq!(
        checksum(read.connection()),
        format!("{:x}", Sha256::digest(LF))
    );
    assert_eq!(
        read.connection()
            .query_row("SELECT title FROM saved", [], |row| row.get::<_, String>(0))
            .unwrap(),
        "retained"
    );
}

#[test]
fn pending_migration_still_requires_publisher_ownership() {
    let (_dir, workspace) = fixture();
    let publisher = workspace.update_owner().unwrap();
    let second = Migration {
        backfill: None,
        version: 2,
        name: "extra",
        sql: "ALTER TABLE saved ADD COLUMN extra INTEGER;",
    };
    assert!(matches!(
        workspace.migrate(&[FIRST, second], |_| Ok(())),
        Err(StorageError::Busy)
    ));
    assert_eq!(workspace.read(1).unwrap().reference_revision().unwrap(), 0);
    drop(publisher);
    workspace.migrate(&[FIRST, second], |_| Ok(())).unwrap();
    assert!(workspace.read(2).is_ok());
}

#[test]
fn snapshots_include_live_wal_and_seeds_are_independent() {
    let (dir, workspace) = fixture();
    let writer = rusqlite::Connection::open(workspace.path()).unwrap();
    writer
        .execute_batch("PRAGMA journal_mode=WAL; PRAGMA wal_autocheckpoint=0; INSERT INTO saved VALUES(2,'wal row');")
        .unwrap();
    assert!(
        std::fs::metadata(locking::sidecar(workspace.path(), "-wal"))
            .unwrap()
            .len()
            > 32
    );
    let snapshot = dir.path().join("seed.sqlite");
    workspace.snapshot_to(&snapshot).unwrap();
    let seed = Workspace::at(&snapshot).unwrap();
    assert_eq!(
        seed.read(1)
            .unwrap()
            .connection()
            .query_row("SELECT count(*) FROM saved", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        2
    );
    let target = Workspace::at(dir.path().join("copy.sqlite")).unwrap();
    let admission = target.begin_initialization().unwrap().unwrap();
    admission.install(&snapshot, |_| Ok(())).unwrap();
    drop(admission);
    target
        .write_action(1, |s| -> StorageResult<()> {
            assert_eq!(s.connection().execute("DELETE FROM saved", [])?, 2);
            Ok(())
        })
        .unwrap();
    assert_eq!(
        seed.read(1)
            .unwrap()
            .connection()
            .query_row("SELECT count(*) FROM saved", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        2
    );
    assert!(target.begin_initialization().unwrap().is_none());
}

#[test]
fn snapshot_and_seed_admission_preserve_existing_state() {
    let (dir, workspace) = fixture();
    let snapshot = dir.path().join("seed.sqlite");
    let owner = workspace.update_owner().unwrap();
    assert!(matches!(
        workspace.snapshot_to(&snapshot),
        Err(StorageError::Busy)
    ));
    drop(owner);
    workspace.snapshot_to(&snapshot).unwrap();
    let before = std::fs::read(&snapshot).unwrap();
    workspace
        .write_action(1, |session| -> StorageResult<()> {
            session
                .connection()
                .execute("UPDATE saved SET title='new state'", [])?;
            Ok(())
        })
        .unwrap();
    assert!(
        matches!(workspace.snapshot_to(&snapshot), Err(StorageError::Io(error)) if error.kind()==std::io::ErrorKind::AlreadyExists)
    );
    assert_eq!(std::fs::read(&snapshot).unwrap(), before);
    let target = Workspace::at(dir.path().join("copy.sqlite")).unwrap();
    let admission = target.begin_initialization().unwrap().unwrap();
    let rejected = admission.install(&snapshot, |_| {
        Err(StorageError::Unsupported("rejected hash".into()))
    });
    assert!(
        matches!(rejected, Err(StorageError::Unsupported(message)) if message == "rejected hash")
    );
    assert!(!target.path().exists());
    drop(admission);
    for suffix in ["-wal", "-shm", "-journal"] {
        let sidecar = locking::sidecar(target.path(), suffix);
        std::fs::write(&sidecar, b"orphan").unwrap();
        assert!(
            matches!(target.begin_initialization(), Err(StorageError::Unsupported(message)) if message.contains("sidecars")),
            "{suffix}"
        );
        assert_eq!(std::fs::read(&sidecar).unwrap(), b"orphan");
        std::fs::remove_file(sidecar).unwrap();
    }
}

#[test]
fn typed_backfill_runs_atomically_and_its_identity_is_authenticated() {
    let (_dir, workspace) = fixture();
    let second = Migration {
        version: 2,
        name: "typed-backfill",
        sql: "ALTER TABLE saved ADD COLUMN digest BLOB;",
        backfill: Some(DataBackfill {
            reconstruct_tables: false,
            id: "saved-digest/v1",
            apply: |c| {
                c.execute("UPDATE saved SET digest=?", [&[1u8, 2, 3][..]])?;
                Err(StorageError::Migration("injected backfill failure".into()))
            },
        }),
    };
    assert!(
        matches!(workspace.migrate(&[FIRST, second], |_| Ok(())), Err(StorageError::Migration(message)) if message == "injected backfill failure")
    );
    let read = workspace.read(1).unwrap();
    assert!(
        !read
            .connection()
            .prepare("SELECT 1 FROM pragma_table_info('saved') WHERE name='digest'")
            .unwrap()
            .exists([])
            .unwrap()
    );
    drop(read);
    let second = Migration {
        backfill: Some(DataBackfill {
            reconstruct_tables: false,
            id: "saved-digest/v1",
            apply: |c| {
                c.execute("UPDATE saved SET digest=?", [&[1u8, 2, 3][..]])?;
                Ok(())
            },
        }),
        ..second
    };
    workspace.migrate(&[FIRST, second], |_| Ok(())).unwrap();
    let changed = Migration {
        backfill: Some(DataBackfill {
            id: "saved-digest/v2",
            ..second.backfill.unwrap()
        }),
        ..second
    };
    assert!(matches!(
        workspace.migrate(&[FIRST, changed], |_| Ok(())),
        Err(StorageError::Migration(_))
    ));
    let read = workspace.read(2).unwrap();
    assert_eq!(
        read.connection()
            .query_row("SELECT digest FROM saved", [], |r| r.get::<_, Vec<u8>>(0))
            .unwrap(),
        [1, 2, 3]
    );
    drop(read);
    workspace
        .write_action(2, |session| -> StorageResult<()> {
            session
                .connection()
                .execute("UPDATE saved SET digest=?", [&[9u8][..]])?;
            Ok(())
        })
        .unwrap();
    workspace.migrate(&[FIRST, second], |_| Ok(())).unwrap();
    assert_eq!(
        workspace
            .read(2)
            .unwrap()
            .connection()
            .query_row("SELECT digest FROM saved", [], |r| r.get::<_, Vec<u8>>(0))
            .unwrap(),
        [9]
    );
}

#[test]
fn physical_reclamation_preserves_saved_data_and_logical_revision() {
    let (_dir, workspace) = fixture();
    let owner = workspace.update_owner().unwrap();
    assert!(!owner.reclaim_space(1).unwrap());
    let write = workspace.write(1).unwrap();
    write.connection().execute_batch("CREATE TABLE obsolete(value BLOB); INSERT INTO obsolete VALUES(zeroblob(40*1024*1024));").unwrap();
    write.commit().unwrap();
    let write = workspace.write(1).unwrap();
    write
        .connection()
        .execute_batch("DROP TABLE obsolete")
        .unwrap();
    write.commit().unwrap();
    // Materialize the committed free pages in the main file before measuring.
    let connection = rusqlite::Connection::open(workspace.path()).unwrap();
    connection
        .execute_batch("PRAGMA wal_checkpoint(TRUNCATE)")
        .unwrap();
    drop(connection);
    let before = std::fs::metadata(workspace.path()).unwrap().len();
    assert!(before >= 40 * 1024 * 1024);
    assert!(owner.reclaim_space(1).unwrap());
    let after = std::fs::metadata(workspace.path()).unwrap().len();
    assert!(
        before - after >= 32 * 1024 * 1024,
        "before={before}, after={after}"
    );
    assert!(!owner.reclaim_space(1).unwrap());
    drop(owner);
    let read = workspace.read(1).unwrap();
    assert_eq!(read.reference_revision().unwrap(), 0);
    assert_eq!(
        read.connection()
            .query_row("SELECT title FROM saved", [], |r| r.get::<_, String>(0))
            .unwrap(),
        "retained"
    );
}

#[test]
fn mapping_is_connection_local_and_writes_remain_unmapped() {
    use rusqlite::OptionalExtension;
    let (_dir, workspace) = fixture();
    let read = workspace.read(1).unwrap();
    let effective: Option<u64> = read
        .connection()
        .query_row("PRAGMA main.mmap_size", [], |r| r.get(0))
        .optional()
        .unwrap();
    if let Some(effective) = effective {
        assert!(effective <= std::fs::metadata(workspace.path()).unwrap().len());
        if read._mapping.is_none() {
            assert_eq!(effective, 0);
        }
    }
    let write = workspace.write(1).unwrap();
    assert_eq!(
        write
            .connection()
            .query_row("PRAGMA main.mmap_size", [], |r| r.get::<_, u64>(0))
            .optional()
            .unwrap()
            .unwrap_or(0),
        0
    );
    drop((read, write));
    let raw = rusqlite::Connection::open(workspace.path()).unwrap();
    assert_eq!(
        raw.query_row("PRAGMA main.mmap_size", [], |r| r.get::<_, u64>(0))
            .optional()
            .unwrap()
            .unwrap_or(0),
        0
    );
}

#[test]
fn reconstruction_checks_foreign_keys_and_rolls_back_tables_history_and_rows() {
    const REBUILD: &str = "
        CREATE TABLE saved_rebuilt(id INTEGER PRIMARY KEY,title TEXT NOT NULL CHECK(length(title)>0)) STRICT;
        INSERT INTO saved_rebuilt SELECT * FROM saved;
        DROP TABLE saved;
        ALTER TABLE saved_rebuilt RENAME TO saved;
    ";
    let (_directory, workspace) = fixture();
    let graph = Migration {
        version: 2,
        name: "saved-graph",
        sql: "CREATE TABLE child(id INTEGER PRIMARY KEY,saved_id INTEGER NOT NULL REFERENCES saved(id) ON DELETE CASCADE); INSERT INTO child VALUES(4,1);",
        backfill: None,
    };
    workspace.migrate(&[FIRST, graph], |_| Ok(())).unwrap();
    let reconstruction = Migration {
        version: 3,
        name: "reconstruct-saved",
        sql: "",
        backfill: Some(DataBackfill {
            id: "reconstruct-saved/v1",
            reconstruct_tables: true,
            apply: |connection| {
                assert!(!connection.is_autocommit());
                assert!(
                    !connection
                        .query_row("PRAGMA foreign_keys", [], |row| row.get::<_, bool>(0))?
                );
                connection.execute_batch(REBUILD)?;
                connection.execute("UPDATE child SET saved_id=999", [])?;
                Ok(())
            },
        }),
    };
    assert!(matches!(
        workspace.migrate(&[FIRST, graph, reconstruction], |_| Ok(())),
        Err(StorageError::Migration(message)) if message == "foreign-key check failed"
    ));
    let read = workspace.read(2).unwrap();
    assert_eq!(
        read.connection()
            .query_row("SELECT title FROM saved WHERE id=1", [], |row| row
                .get::<_, String>(0))
            .unwrap(),
        "retained"
    );
    assert_eq!(
        read.connection()
            .query_row("SELECT saved_id FROM child WHERE id=4", [], |row| row
                .get::<_, i64>(0))
            .unwrap(),
        1
    );
    assert_eq!(
        read.connection()
            .query_row("SELECT count(*) FROM schema_migrations", [], |row| row
                .get::<_, i64>(0))
            .unwrap(),
        2
    );
    assert!(
        !read
            .connection()
            .prepare("SELECT 1 FROM sqlite_schema WHERE name='saved_rebuilt'")
            .unwrap()
            .exists([])
            .unwrap()
    );
    assert!(
        read.connection()
            .query_row("PRAGMA foreign_keys", [], |row| row.get::<_, bool>(0))
            .unwrap()
    );
    drop(read);
    let reconstruction = Migration {
        backfill: Some(DataBackfill {
            apply: |connection| {
                connection.execute_batch(REBUILD)?;
                Ok(())
            },
            ..reconstruction.backfill.unwrap()
        }),
        ..reconstruction
    };
    workspace
        .migrate(&[FIRST, graph, reconstruction], |_| Ok(()))
        .unwrap();
    let read = workspace.read(3).unwrap();
    assert_eq!(
        read.connection()
            .query_row("SELECT saved_id FROM child WHERE id=4", [], |row| row
                .get::<_, i64>(0))
            .unwrap(),
        1
    );
    drop(read);
    let changed = Migration {
        backfill: Some(DataBackfill {
            reconstruct_tables: false,
            ..reconstruction.backfill.unwrap()
        }),
        ..reconstruction
    };
    assert!(matches!(
        workspace.migrate(&[FIRST, graph, changed], |_| Ok(())),
        Err(StorageError::Migration(_))
    ));
}

#[test]
fn reconstruction_suspends_enforcement_for_the_whole_pending_batch_and_restores_actions() {
    let (_directory, workspace) = fixture();
    let before = Migration {
        version: 2,
        name: "ordinary-before-reconstruction",
        sql: "CREATE TABLE child(id INTEGER PRIMARY KEY,saved_id INTEGER NOT NULL REFERENCES saved(id) ON DELETE CASCADE); INSERT INTO saved VALUES(2,'temporary'); INSERT INTO child VALUES(2,2);",
        backfill: Some(DataBackfill {
            id: "ordinary-before-reconstruction/v1",
            reconstruct_tables: false,
            apply: |connection| {
                assert!(!connection.is_autocommit());
                assert!(
                    !connection
                        .query_row("PRAGMA foreign_keys", [], |row| row.get::<_, bool>(0))?
                );
                connection.execute("DELETE FROM saved WHERE id=2", [])?;
                assert_eq!(
                    connection
                        .query_row("SELECT count(*) FROM child", [], |row| row.get::<_, i64>(0))?,
                    1
                );
                Ok(())
            },
        }),
    };
    let reconstruction = Migration {
        version: 3,
        name: "batch-reconstruction",
        sql: "",
        backfill: Some(DataBackfill {
            id: "batch-reconstruction/v1",
            reconstruct_tables: true,
            apply: |connection| {
                assert!(
                    !connection
                        .query_row("PRAGMA foreign_keys", [], |row| row.get::<_, bool>(0))?
                );
                connection.execute_batch("CREATE TABLE saved_rebuilt(id INTEGER PRIMARY KEY,title TEXT NOT NULL) STRICT; INSERT INTO saved_rebuilt SELECT * FROM saved; DROP TABLE saved; ALTER TABLE saved_rebuilt RENAME TO saved;")?;
                Ok(())
            },
        }),
    };
    let after = Migration {
        version: 4,
        name: "ordinary-after-reconstruction",
        sql: "",
        backfill: Some(DataBackfill {
            id: "ordinary-after-reconstruction/v1",
            reconstruct_tables: false,
            apply: |connection| {
                assert!(
                    !connection
                        .query_row("PRAGMA foreign_keys", [], |row| row.get::<_, bool>(0))?
                );
                assert_eq!(
                    connection
                        .query_row("SELECT count(*) FROM child", [], |row| row.get::<_, i64>(0))?,
                    1
                );
                connection.execute("DELETE FROM child WHERE saved_id=2", [])?;
                Ok(())
            },
        }),
    };
    workspace
        .migrate(&[FIRST, before, reconstruction, after], |_| Ok(()))
        .unwrap();
    let write = workspace.write(4).unwrap();
    assert!(
        write
            .connection()
            .query_row("PRAGMA foreign_keys", [], |row| row.get::<_, bool>(0))
            .unwrap()
    );
    write
        .connection()
        .execute("INSERT INTO child VALUES(1,1)", [])
        .unwrap();
    write
        .connection()
        .execute("DELETE FROM saved WHERE id=1", [])
        .unwrap();
    assert_eq!(
        write
            .connection()
            .query_row("SELECT count(*) FROM child", [], |row| row.get::<_, i64>(0))
            .unwrap(),
        0
    );
    write.commit().unwrap();
}

#[test]
fn atomic_publication_drains_sessions_and_rejects_existing_maintenance() {
    let (_directory, workspace) = fixture();
    let owner = workspace.update_owner().unwrap();
    let read = workspace.read(1).unwrap();
    let blocked: StorageResult<()> = owner.publish(1, |_| panic!("reader admission is still held"));
    assert!(matches!(blocked, Err(StorageError::Busy)));
    drop(read);
    let write = workspace.write(1).unwrap();
    let blocked: StorageResult<()> = owner.publish(1, |_| panic!("writer admission is still held"));
    assert!(matches!(blocked, Err(StorageError::Busy)));
    drop(write);
    let failed: StorageResult<()> = owner.publish(1, |c| {
        c.execute("UPDATE saved SET title='uncommitted'", [])?;
        Err(StorageError::Migration("injected failure".into()))
    });
    assert!(
        matches!(failed, Err(StorageError::Migration(message)) if message == "injected failure")
    );
    let read = workspace.read(1).unwrap();
    assert_eq!(read.reference_revision().unwrap(), 0);
    assert_eq!(
        read.connection()
            .query_row("SELECT title FROM saved", [], |row| row.get::<_, String>(0))
            .unwrap(),
        "retained"
    );
    drop(read);
    drop(owner.maintenance(1, "existing upgrade").unwrap());
    let blocked: StorageResult<()> =
        owner.publish(1, |_| panic!("old maintenance must not be bypassed"));
    assert!(matches!(blocked, Err(StorageError::Maintenance(_))));
    assert!(matches!(
        workspace.read(1),
        Err(StorageError::Maintenance(_))
    ));
}

#[test]
fn incremental_publication_keeps_old_and_new_snapshots_coherent() {
    let (_directory, workspace) = fixture();
    let old = workspace.read(1).unwrap();
    let read_title = |read: &ReadSession| {
        read.connection()
            .query_row("SELECT title FROM saved", [], |row| row.get::<_, String>(0))
            .unwrap()
    };
    let owner = workspace.update_owner().unwrap();
    owner
        .publish_incremental(1, |connection| -> StorageResult<()> {
            connection.execute("UPDATE saved SET title='new'", [])?;
            let during = workspace.read(1)?;
            assert_eq!(during.reference_revision()?, 0);
            assert_eq!(read_title(&during), "retained");
            Ok(())
        })
        .unwrap();
    assert_eq!(old.reference_revision().unwrap(), 0);
    assert_eq!(read_title(&old), "retained");
    let new = workspace.read(1).unwrap();
    assert_eq!(new.reference_revision().unwrap(), 1);
    assert_eq!(read_title(&new), "new");
}

#[test]
fn incremental_schema_change_rolls_back_before_exclusive_replay() {
    let (_directory, workspace) = fixture();
    let owner = workspace.update_owner().unwrap();
    let read = workspace.read(1).unwrap();
    let attempts = std::cell::Cell::new(0);
    let apply = |connection: &rusqlite::Connection| -> StorageResult<()> {
        attempts.set(attempts.get() + 1);
        connection.execute("UPDATE saved SET title=title||' updated'", [])?;
        connection.execute_batch("CREATE TABLE rebuilt(value TEXT)")?;
        Ok(())
    };
    assert!(matches!(
        owner.publish_incremental(1, apply),
        Err(StorageError::Busy)
    ));
    drop(read);
    assert_eq!(attempts.get(), 1);
    let after_denial = workspace.read(1).unwrap();
    assert_eq!(after_denial.reference_revision().unwrap(), 0);
    assert_eq!(
        after_denial
            .connection()
            .query_row("SELECT title FROM saved", [], |row| row.get::<_, String>(0))
            .unwrap(),
        "retained"
    );
    drop(after_denial);
    owner.publish_incremental(1, apply).unwrap();
    assert_eq!(attempts.get(), 3);
    let committed = workspace.read(1).unwrap();
    committed
        .connection()
        .prepare("SELECT value FROM rebuilt")
        .unwrap();
    assert_eq!(committed.reference_revision().unwrap(), 1);
    assert_eq!(
        committed
            .connection()
            .query_row("SELECT title FROM saved", [], |row| row.get::<_, String>(0))
            .unwrap(),
        "retained updated"
    );
}
