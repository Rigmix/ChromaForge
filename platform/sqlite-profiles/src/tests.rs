use super::*;
use chromaforge_core::profiles::InvalidProfile;
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

static NEXT_FIXTURE: AtomicU64 = AtomicU64::new(0);
const RED: Rgb = Rgb {
    red: 255,
    green: 0,
    blue: 0,
};
const BLUE: Rgb = Rgb {
    red: 0,
    green: 0,
    blue: 255,
};

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let base = std::env::temp_dir();
        loop {
            let sequence = NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed);
            let directory = base.join(format!(
                "chromaforge-profile-test-{}-{sequence}",
                std::process::id()
            ));
            match fs::create_dir(&directory) {
                Ok(()) => return Self(directory),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("disposable fixture directory unavailable: {error}"),
            }
        }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        // Only the uniquely owned directory created by this fixture is removed.
        fs::remove_dir_all(&self.0).expect("clean disposable profile database directory");
    }
}

fn target(ns: &str, id: &str) -> QualifiedDeviceId {
    QualifiedDeviceId::new(AdapterId::parse(ns).unwrap(), DeviceId::parse(id).unwrap())
}

fn name(value: &str) -> ProfileName {
    ProfileName::parse(value).unwrap()
}

fn desired(
    value: &str,
    mappings: impl IntoIterator<Item = (QualifiedDeviceId, Rgb)>,
) -> ProfileDraft {
    ProfileDraft::new(name(value), mappings).unwrap()
}

#[test]
fn real_database_migrates_reopens_and_round_trips_crud_and_qualified_mappings() {
    let fixture = Fixture::new();
    let path = fixture.path("profiles.sqlite3");
    let original = desired(
        "Desk",
        [
            (target("mock", "strip"), RED),
            (target("another", "strip"), BLUE),
        ],
    );
    let mut repo = SqliteProfiles::open(&path).unwrap();
    let created = repo.create(&original).unwrap();
    assert_eq!(created.revision(), ProfileRevision::INITIAL);
    assert_eq!(repo.get(created.id()).unwrap(), created);
    assert_eq!(created.desired(), &original);
    drop(repo);

    let mut repo = SqliteProfiles::open(&path).unwrap();
    assert_eq!(repo.get(created.id()).unwrap(), created);
    let copied = repo
        .duplicate(created.id(), created.revision(), name("Copy"))
        .unwrap();
    assert_ne!(copied.id(), created.id());
    assert_eq!(copied.revision(), ProfileRevision::INITIAL);
    assert_eq!(copied.desired().mappings(), original.mappings());
    let replacement = desired("Edited", [(target("mock", "strip"), BLUE)]);
    let edited = repo
        .edit(created.id(), created.revision(), &replacement)
        .unwrap();
    assert_eq!(edited.revision().get(), 2);
    assert_eq!(edited.desired(), &replacement);
    assert_eq!(
        repo.get(copied.id()).unwrap(),
        copied,
        "duplicate must be independent"
    );
    assert_eq!(repo.list(None, 1).unwrap(), std::slice::from_ref(&edited));
    assert_eq!(
        repo.list(Some(edited.id()), 1).unwrap(),
        std::slice::from_ref(&copied)
    );
    assert!(repo.list(Some(copied.id()), 1).unwrap().is_empty());
    assert_eq!(repo.list(None, 0), Err(Error::InvalidPageSize));
    assert_eq!(
        repo.list(None, MAX_PROFILE_PAGE_SIZE + 1),
        Err(Error::InvalidPageSize)
    );
    repo.delete(edited.id(), edited.revision()).unwrap();
    assert_eq!(repo.get(edited.id()), Err(Error::NotFound));
    let count: i64 = repo
        .connection
        .query_row(
            "SELECT count(*) FROM profile_mappings WHERE profile_id=?1",
            [edited.id().get()],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(count, 0, "foreign key cascade removes mapping rows");
    let newer = repo.create(&desired("New", [])).unwrap();
    assert!(newer.id() > copied.id(), "deleted IDs are not reused");
    drop(repo);
    let mut repo = SqliteProfiles::open(&path).unwrap();
    assert_eq!(repo.list(None, 100).unwrap(), [copied, newer]);
}

#[test]
fn competing_connections_refuse_stale_revisions_and_name_collisions() {
    let fixture = Fixture::new();
    let path = fixture.path("profiles.db");
    let mut first = SqliteProfiles::open(&path).unwrap();
    let mut second = SqliteProfiles::open(&path).unwrap();
    let created = first
        .create(&desired("Desk", [(target("mock", "a"), RED)]))
        .unwrap();
    let other = second.create(&desired("desk", [])).unwrap(); // explicit exact case-sensitive names
    assert_eq!(second.create(&desired("Desk", [])), Err(Error::NameInUse));
    assert_eq!(
        second.duplicate(created.id(), created.revision(), name("desk")),
        Err(Error::NameInUse)
    );
    assert_eq!(
        first.edit(created.id(), created.revision(), &desired("desk", [])),
        Err(Error::NameInUse)
    );
    assert_eq!(
        first.get(created.id()).unwrap(),
        created,
        "failed rename preserves revision and mappings"
    );
    let updated = second
        .edit(
            created.id(),
            created.revision(),
            &desired("Updated", [(target("mock", "a"), BLUE)]),
        )
        .unwrap();
    assert_eq!(
        first.edit(created.id(), created.revision(), &desired("Stale", [])),
        Err(Error::Conflict)
    );
    assert_eq!(
        first.duplicate(created.id(), created.revision(), name("StaleCopy")),
        Err(Error::Conflict)
    );
    assert_eq!(
        first.delete(created.id(), created.revision()),
        Err(Error::Conflict)
    );
    assert_eq!(first.get(created.id()).unwrap(), updated);
    assert_eq!(first.get(other.id()).unwrap(), other);
    assert_eq!(first.list(None, 10).unwrap().len(), 2);
}

#[test]
fn injected_mapping_failure_rolls_back_create_edit_and_duplicate_without_partial_rows() {
    let fixture = Fixture::new();
    let path = fixture.path("profiles.db");
    let mut repo = SqliteProfiles::open(&path).unwrap();
    let original = repo
        .create(&desired(
            "Original",
            [(target("mock", "a"), RED), (target("mock", "z"), BLUE)],
        ))
        .unwrap();
    // Disposable fault injection: sorted mapping a is written before z fails.
    repo.connection.execute_batch("CREATE TEMP TRIGGER fixture_fail BEFORE INSERT ON profile_mappings WHEN NEW.device_id='z' BEGIN SELECT RAISE(ABORT, 'fixture failure'); END").unwrap();
    let failing = desired(
        "Changed",
        [(target("mock", "a"), BLUE), (target("mock", "z"), RED)],
    );
    assert_eq!(repo.create(&failing), Err(Error::Storage));
    assert_eq!(
        repo.edit(original.id(), original.revision(), &failing),
        Err(Error::Storage)
    );
    assert_eq!(
        repo.duplicate(original.id(), original.revision(), name("Copy")),
        Err(Error::Storage)
    );
    assert_eq!(
        repo.list(None, 100).unwrap(),
        std::slice::from_ref(&original)
    );
    let count: i64 = repo
        .connection
        .query_row("SELECT count(*) FROM profile_mappings", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(count, 2);
    drop(repo);
    let mut repo = SqliteProfiles::open(&path).unwrap();
    assert_eq!(repo.get(original.id()).unwrap(), original);
    let committed = repo
        .edit(original.id(), original.revision(), &failing)
        .unwrap();
    assert_eq!(
        committed.desired(),
        &failing,
        "retry is a new, explicit operation after fault is removed"
    );
}

#[test]
fn sqlite_constraints_enforce_foreign_keys_unique_targets_rgb_identifiers_and_capacity() {
    let fixture = Fixture::new();
    let path = fixture.path("profiles.db");
    let mut repo = SqliteProfiles::open(&path).unwrap();
    let created = repo
        .create(&desired("Desk", [(target("mock", "a"), RED)]))
        .unwrap();
    let id = created.id().get();
    let conn = &repo.connection;
    for (profile, adapter, device, red) in [
        (id + 1, "mock", "x", 0),
        (id, "mock", "a", 0),
        (id, "mock", "invalid/id", 0),
        (id, "bad namespace", "x", 0),
        (id, "mock", "x\0y", 0),
        (id, "mock", "x", -1),
        (id, "mock", "x", 256),
    ] {
        assert!(
            conn.execute(
                "INSERT INTO profile_mappings VALUES (?1, ?2, ?3, ?4, 0, 0)",
                params![profile, adapter, device, red]
            )
            .is_err()
        );
    }
    assert!(
        conn.execute("UPDATE profiles SET revision=0 WHERE id=?1", [id])
            .is_err()
    );
    assert!(
        conn.execute("UPDATE profiles SET name='' WHERE id=?1", [id])
            .is_err()
    );
    assert_eq!(repo.get(created.id()).unwrap(), created);
    let second = repo
        .create(&desired(
            "Full",
            (0..MAX_PROFILE_MAPPINGS).map(|i| (target("mock", &format!("device-{i}")), RED)),
        ))
        .unwrap();
    let conn = &repo.connection;
    assert!(
        conn.execute(
            "INSERT INTO profile_mappings VALUES (?1, 'mock', 'extra', 0, 0, 0)",
            [second.id().get()]
        )
        .is_err()
    );
    assert!(
        conn.execute(
            "UPDATE profile_mappings SET profile_id=?1 WHERE profile_id=?2",
            params![second.id().get(), id]
        )
        .is_err()
    );
    assert_eq!(
        repo.get(second.id()).unwrap().desired().mappings().len(),
        MAX_PROFILE_MAPPINGS
    );
    assert_eq!(repo.get(created.id()).unwrap(), created);
}

#[test]
fn migration_marker_version_and_foreign_key_configuration_survive_reopen() {
    assert_eq!(rusqlite::version(), "3.55.0");
    let fixture = Fixture::new();
    let path = fixture.path("profiles.db");
    for _ in 0..2 {
        let repo = SqliteProfiles::open(&path).unwrap();
        let connection = &repo.connection;
        let version: i64 = connection
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        let marker: i64 = connection
            .pragma_query_value(None, "application_id", |row| row.get(0))
            .unwrap();
        let foreign_keys: bool = connection
            .pragma_query_value(None, "foreign_keys", |row| row.get(0))
            .unwrap();
        let synchronous: i64 = connection
            .pragma_query_value(None, "synchronous", |row| row.get(0))
            .unwrap();
        let trust: bool = connection
            .pragma_query_value(None, "trusted_schema", |row| row.get(0))
            .unwrap();
        assert_eq!(
            (version, marker),
            (migration::SCHEMA_VERSION, migration::APPLICATION_ID)
        );
        assert!(foreign_keys);
        assert_eq!(synchronous, 2);
        assert!(!trust);
    }
}

#[test]
fn unsuccessful_initial_migration_keeps_original_version_and_no_partial_schema() {
    let fixture = Fixture::new();
    let path = fixture.path("profiles.db");
    let mut raw = Connection::open(&path).unwrap();
    let failing = format!(
        "{}\nCREATE TABLE profiles(id INTEGER);",
        migration::VERSION_ONE
    );
    assert_eq!(
        migration::initialise(&mut raw, &failing),
        Err(Error::Storage)
    );
    let version: i64 = raw
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .unwrap();
    let marker: i64 = raw
        .pragma_query_value(None, "application_id", |row| row.get(0))
        .unwrap();
    let count: i64 = raw
        .query_row("SELECT count(*) FROM sqlite_schema", [], |row| row.get(0))
        .unwrap();
    assert_eq!((version, marker, count), (0, 0, 0));
    drop(raw);
    assert!(SqliteProfiles::open(&path).is_ok());
}

#[test]
fn foreign_unversioned_future_and_corrupt_databases_are_refused_without_reset() {
    let fixture = Fixture::new();
    let foreign = fixture.path("foreign.db");
    {
        let raw = Connection::open(&foreign).unwrap();
        raw.execute_batch(
            "CREATE TABLE unrelated(value TEXT); INSERT INTO unrelated VALUES('keep');",
        )
        .unwrap();
    }
    let before = fs::read(&foreign).unwrap();
    assert!(matches!(
        SqliteProfiles::open(&foreign),
        Err(Error::UnsupportedSchema)
    ));
    assert_eq!(fs::read(&foreign).unwrap(), before);
    let future = fixture.path("future.db");
    {
        let mut repo = SqliteProfiles::open(&future).unwrap();
        repo.create(&desired("Keep", [])).unwrap();
        repo.connection
            .pragma_update(None, "user_version", migration::SCHEMA_VERSION + 1)
            .unwrap();
    }
    let before = fs::read(&future).unwrap();
    assert!(matches!(
        SqliteProfiles::open(&future),
        Err(Error::UnsupportedSchema)
    ));
    assert_eq!(fs::read(&future).unwrap(), before);
    let corrupt = fixture.path("not-a-database");
    fs::write(&corrupt, b"a non-database fixture").unwrap();
    assert!(matches!(
        SqliteProfiles::open(&corrupt),
        Err(Error::InvalidData)
    ));
    assert_eq!(fs::read(&corrupt).unwrap(), b"a non-database fixture");
}

#[test]
fn sqlite_name_constraints_match_domain_controls_and_whitespace() {
    let fixture = Fixture::new();
    let path = fixture.path("profiles.db");
    let mut repo = SqliteProfiles::open(&path).unwrap();
    let original = repo.create(&desired("Original", [])).unwrap();
    // An ordinary SQLite connection (no application functions registered) must
    // enforce the same rule for INSERT and UPDATE. Exercise every scalar that
    // Rust currently calls whitespace/control, in edge and interior positions.
    let raw = Connection::open(&path).unwrap();
    raw.pragma_update(None, "trusted_schema", false).unwrap();
    let mut examples = vec![
        String::new(),
        "🍃".repeat(80),
        "🍃".repeat(81),
        "Café 東京".to_owned(),
        "A\u{fffd}B".to_owned(),
        "A\u{10ffff}B".to_owned(),
        "A\u{200b}B".to_owned(),
    ];
    for scalar in (0..=0x10ffff).filter_map(char::from_u32) {
        if scalar.is_control() || scalar.is_whitespace() {
            examples.extend([
                format!("{scalar}A"),
                format!("A{scalar}"),
                format!("A{scalar}B"),
            ]);
        }
    }
    for given in examples {
        let valid = ProfileName::parse(&given).is_ok();
        assert_eq!(
            raw.execute(
                "INSERT INTO profiles(name,revision) VALUES (?1,1)",
                [&given]
            )
            .is_ok(),
            valid,
            "INSERT parity for {given:?}"
        );
        if valid {
            raw.execute("DELETE FROM profiles WHERE name=?1", [&given])
                .unwrap();
        }
        assert_eq!(
            raw.execute(
                "UPDATE profiles SET name=?1 WHERE id=?2",
                params![&given, original.id().get()]
            )
            .is_ok(),
            valid,
            "UPDATE parity for {given:?}"
        );
        if valid {
            assert_eq!(
                repo.get(original.id()).unwrap().desired().name().as_str(),
                given
            );
            raw.execute(
                "UPDATE profiles SET name='Original' WHERE id=?1",
                [original.id().get()],
            )
            .unwrap();
        } else {
            assert_eq!(repo.get(original.id()).unwrap(), original);
        }
    }
    drop(raw);
    drop(repo);
    assert_eq!(
        SqliteProfiles::open(&path)
            .unwrap()
            .get(original.id())
            .unwrap(),
        original
    );
}

#[test]
fn sqlite_refuses_malformed_text_even_through_raw_blob_to_text_cast() {
    let fixture = Fixture::new();
    let path = fixture.path("profiles.db");
    let mut repo = SqliteProfiles::open(&path).unwrap();
    let original = repo.create(&desired("Original", [])).unwrap();
    let raw = Connection::open(&path).unwrap();
    raw.pragma_update(None, "trusted_schema", false).unwrap();
    for bytes in [
        &b"\xff"[..],
        &b"A\x80B"[..],
        &b"\xc0\x80"[..],
        &b"\xed\xa0\x80"[..],
        &b"\xf4\x90\x80\x80"[..],
        &b"\xe2\x82"[..],
        &b"A\x00B"[..],
    ] {
        assert!(
            raw.execute(
                "INSERT INTO profiles(name,revision) VALUES (CAST(?1 AS TEXT),1)",
                [bytes]
            )
            .is_err()
        );
        assert!(
            raw.execute(
                "UPDATE profiles SET name=CAST(?1 AS TEXT) WHERE id=?2",
                params![bytes, original.id().get()]
            )
            .is_err()
        );
        assert_eq!(repo.get(original.id()).unwrap(), original);
    }
    assert_eq!(repo.list(None, 100).unwrap(), [original]);
}

#[test]
fn refuses_non_utf8_database_without_adoption_or_reset() {
    let fixture = Fixture::new();
    let path = fixture.path("utf16.db");
    let raw = Connection::open(&path).unwrap();
    raw.pragma_update(None, "encoding", "UTF-16le").unwrap();
    // Write then remove a temporary schema object so the UTF-16 header exists
    // without persistent user objects. It must not be changed to UTF-8 on open.
    raw.execute_batch("CREATE TABLE fixture(x); DROP TABLE fixture;")
        .unwrap();
    drop(raw);
    let before = fs::read(&path).unwrap();
    assert!(matches!(
        SqliteProfiles::open(&path),
        Err(Error::UnsupportedSchema)
    ));
    assert_eq!(fs::read(&path).unwrap(), before);
}

#[test]
fn read_revalidates_domain_names_instead_of_trusting_sqlite_rows() {
    let fixture = Fixture::new();
    let path = fixture.path("profiles.db");
    let mut repo = SqliteProfiles::open(&path).unwrap();
    let created = repo.create(&desired("Valid", [])).unwrap();
    // Deliberately corrupt a disposable fixture by disabling checks. Normal SQL
    // writes reject this valid-UTF-8 but domain-invalid name (tested separately).
    repo.connection
        .pragma_update(None, "ignore_check_constraints", true)
        .unwrap();
    repo.connection
        .execute(
            "UPDATE profiles SET name=?1 WHERE id=?2",
            params!["x\ny", created.id().get()],
        )
        .unwrap();
    repo.connection
        .pragma_update(None, "ignore_check_constraints", false)
        .unwrap();
    assert_eq!(ProfileName::parse("x\ny"), Err(InvalidProfile::InvalidName));
    assert_eq!(repo.get(created.id()), Err(Error::InvalidData));
    assert_eq!(repo.list(None, 100), Err(Error::InvalidData));
}

#[test]
fn busy_writer_refuses_concurrent_write_then_recovers_without_partial_changes() {
    let fixture = Fixture::new();
    let path = fixture.path("profiles.db");
    let mut first = SqliteProfiles::open(&path).unwrap();
    let mut second = SqliteProfiles::open(&path).unwrap();
    let original = first.create(&desired("Original", [])).unwrap();
    let tx = first.write_transaction().unwrap();
    tx.execute(
        "UPDATE profiles SET name='Uncommitted' WHERE id=?1",
        [original.id().get()],
    )
    .unwrap();
    assert_eq!(
        second.get(original.id()).unwrap(),
        original,
        "reader observes a committed snapshot while another connection has an uncommitted update"
    );
    assert_eq!(second.create(&desired("Contending", [])), Err(Error::Busy));
    tx.rollback().unwrap();
    assert_eq!(second.get(original.id()).unwrap(), original);
    assert_eq!(second.list(None, 10).unwrap().len(), 1);
    assert!(second.create(&desired("Contending", [])).is_ok());
}

#[test]
fn closed_database_snapshot_recovers_independently_without_replaying_hardware() {
    let fixture = Fixture::new();
    let path = fixture.path("profiles.db");
    let backup = fixture.path("backup.db");
    let original = {
        let mut repo = SqliteProfiles::open(&path).unwrap();
        let profile = repo
            .create(&desired("Saved", [(target("mock", "strip"), RED)]))
            .unwrap();
        let journal: String = repo
            .connection
            .pragma_query_value(None, "journal_mode", |row| row.get(0))
            .unwrap();
        assert_eq!(journal, "delete");
        profile
    };
    // Only copy a closed, disposable DB. Never copy a live SQLite main file.
    fs::copy(&path, &backup).unwrap();
    {
        let mut repo = SqliteProfiles::open(&path).unwrap();
        repo.delete(original.id(), original.revision()).unwrap();
        assert!(repo.list(None, 100).unwrap().is_empty());
    }
    let mut recovered = SqliteProfiles::open(&backup).unwrap();
    assert_eq!(recovered.get(original.id()).unwrap(), original);
    assert_eq!(recovered.list(None, 10).unwrap(), [original]);
}

#[test]
fn matching_header_with_changed_schema_is_not_accepted_or_repaired() {
    let fixture = Fixture::new();
    let path = fixture.path("profiles.db");
    {
        let mut repo = SqliteProfiles::open(&path).unwrap();
        repo.create(&desired("Keep", [])).unwrap();
        // Same named trigger object but removed integrity semantics.
        repo.connection.execute_batch("DROP TRIGGER mapping_insert_limit; CREATE TRIGGER mapping_insert_limit BEFORE INSERT ON profile_mappings BEGIN SELECT 1; END;").unwrap();
    }
    let before = fs::read(&path).unwrap();
    assert!(matches!(
        SqliteProfiles::open(&path),
        Err(Error::UnsupportedSchema)
    ));
    assert_eq!(fs::read(&path).unwrap(), before);
}

#[cfg(unix)]
#[test]
fn rejects_relative_path_and_final_symlink_without_modifying_destination() {
    assert!(matches!(
        SqliteProfiles::open(Path::new("relative.db")),
        Err(Error::Storage)
    ));
    let fixture = Fixture::new();
    let real = fixture.path("profiles.db");
    let link = fixture.path("link.db");
    {
        let mut repo = SqliteProfiles::open(&real).unwrap();
        repo.create(&desired("Keep", [])).unwrap();
    }
    let before = fs::read(&real).unwrap();
    std::os::unix::fs::symlink(&real, &link).unwrap();
    assert!(SqliteProfiles::open(&link).is_err());
    assert_eq!(fs::read(&real).unwrap(), before);
}

#[test]
fn orphan_mapping_detected_on_open_and_revision_overflow_does_not_change_profile() {
    let fixture = Fixture::new();
    let path = fixture.path("profiles.db");
    let stored = {
        let mut repo = SqliteProfiles::open(&path).unwrap();
        let created = repo
            .create(&desired("Keep", [(target("mock", "strip"), RED)]))
            .unwrap();
        repo.connection
            .execute(
                "UPDATE profiles SET revision=?1 WHERE id=?2",
                params![i64::MAX, created.id().get()],
            )
            .unwrap();
        let stored = repo.get(created.id()).unwrap();
        assert_eq!(
            repo.edit(stored.id(), stored.revision(), &desired("Invalid", [])),
            Err(Error::RevisionExhausted)
        );
        assert_eq!(repo.get(stored.id()).unwrap(), stored);
        stored
    };
    {
        // Construct a corrupt isolated fixture using a raw connection that bypasses
        // the adapter's required FK setting; the adapter must refuse it on reopen.
        let raw = Connection::open(&path).unwrap();
        raw.pragma_update(None, "foreign_keys", false).unwrap();
        raw.execute(
            "INSERT INTO profile_mappings VALUES (?1, 'mock', 'orphan', 0, 0, 0)",
            [stored.id().get() + 1],
        )
        .unwrap();
    }
    let before = fs::read(&path).unwrap();
    assert!(matches!(
        SqliteProfiles::open(&path),
        Err(Error::InvalidData)
    ));
    assert_eq!(fs::read(&path).unwrap(), before);
}
