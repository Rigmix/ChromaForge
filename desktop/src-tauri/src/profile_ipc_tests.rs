//! Disposable native profile IPC, worker and Windows path boundary tests.
use super::mock_ipc_tests::{LOCAL, app_with_storage, request};
use serde::Deserialize;
use tauri::{Manager, WebviewWindow, WebviewWindowBuilder, test::MockRuntime};

#[derive(Debug, Deserialize, PartialEq, Eq)]
struct ProfileMapping {
    adapter: String,
    device: String,
    red: u8,
    green: u8,
    blue: u8,
}

#[derive(Debug, Deserialize, PartialEq, Eq)]
struct SavedProfile {
    id: String,
    revision: String,
    name: String,
    mappings: Vec<ProfileMapping>,
}

// Own a fresh test directory without touching the actual Tauri app data path.
pub(super) struct DisposableProfileRoot(std::path::PathBuf);
impl DisposableProfileRoot {
    pub(super) fn new() -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        loop {
            let path = std::env::temp_dir().join(format!(
                "chromaforge-profile-ipc-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match std::fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("disposable profile test directory: {error}"),
            }
        }
    }
    pub(super) fn has_store(&self) -> bool {
        self.0.join("profiles").exists()
    }
    pub(super) fn app(&self) -> ProfileFixtureApp {
        let storage = super::profile_storage::ProfileStorage::at_app_local_data(&self.0);
        ProfileFixtureApp {
            app: app_with_storage(storage.clone()),
            storage,
        }
    }
}
// A Tauri mock manager can outlive the local App value. Ensure the fixture
// closes its database connection explicitly before its root guard removes files.
pub(super) struct ProfileFixtureApp {
    app: tauri::App<MockRuntime>,
    storage: super::profile_storage::ProfileStorage,
}
impl std::ops::Deref for ProfileFixtureApp {
    type Target = tauri::App<MockRuntime>;
    fn deref(&self) -> &Self::Target {
        &self.app
    }
}
impl Drop for ProfileFixtureApp {
    fn drop(&mut self) {
        self.storage.close_fixture();
    }
}
impl Drop for DisposableProfileRoot {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).expect("close database and remove owned fixture");
    }
}

const CREATE_PROFILE: &str = r#"{"desired":{"name":"Desk","mappings":[{"adapter":"mock","device":"desk-strip","red":7,"green":8,"blue":9}]}}"#;

fn saved(window: &WebviewWindow<MockRuntime>, command: &str, body: &str) -> SavedProfile {
    request(window, command, LOCAL, body)
        .expect("valid profile invocation")
        .deserialize()
        .expect("profile response")
}

#[test]
fn sqlite_profile_ipc_crud_survives_reopen_without_applying_lighting() {
    let root = DisposableProfileRoot::new();
    let original;
    {
        let app = root.app();
        assert!(
            !root.0.join("profiles").exists(),
            "no profile write at startup"
        );
        let main = app.get_webview_window("main").unwrap();
        original = saved(&main, "profile_create_v1", CREATE_PROFILE);
        assert_eq!(original.revision, "1");
        assert_eq!(original.name, "Desk");
        assert_eq!(
            original.mappings,
            [ProfileMapping {
                adapter: "mock".into(),
                device: "desk-strip".into(),
                red: 7,
                green: 8,
                blue: 9
            }]
        );
        let duplicate = saved(
            &main,
            "profile_duplicate_v1",
            &format!(r#"{{"id":"{}","revision":"1","name":"Copy"}}"#, original.id),
        );
        assert_ne!(duplicate.id, original.id);
        assert_eq!(duplicate.mappings, original.mappings);
        let edited = saved(
            &main,
            "profile_edit_v1",
            &format!(
                r#"{{"id":"{}","revision":"1","desired":{{"name":"Edited","mappings":[]}}}}"#,
                original.id
            ),
        );
        assert_eq!(edited.revision, "2");
        assert!(edited.mappings.is_empty());
        assert_eq!(
            request(
                &main,
                "profile_delete_v1",
                LOCAL,
                &format!(r#"{{"id":"{}","revision":"1"}}"#, original.id)
            )
            .unwrap_err()
            .0
            .as_str(),
            Some("conflict")
        );
        request(
            &main,
            "profile_delete_v1",
            LOCAL,
            &format!(r#"{{"id":"{}","revision":"1"}}"#, duplicate.id),
        )
        .expect("remove duplicate");
        // Profile persistence must not apply either desired mapping to a device.
        let mock = app.state::<std::sync::Mutex<chromaforge_core::MockLighting>>();
        assert_eq!(
            mock.lock()
                .unwrap()
                .observe(&chromaforge_core::DeviceId::parse("desk-strip").unwrap()),
            chromaforge_core::Observation::Unknown
        );
    }
    {
        let app = root.app();
        let main = app.get_webview_window("main").unwrap();
        let listed = request(&main, "profile_list_v1", LOCAL, r#"{"limit":10}"#)
            .unwrap()
            .deserialize::<Vec<SavedProfile>>()
            .unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].id, original.id);
        assert_eq!(listed[0].revision, "2");
        assert_eq!(listed[0].name, "Edited");
        assert_eq!(
            saved(
                &main,
                "profile_get_v1",
                &format!(r#"{{"id":"{}"}}"#, original.id)
            ),
            listed[0]
        );
    }
}

#[test]
fn profile_ipc_refuses_unknown_fields_malformed_ids_and_unauthorised_origins() {
    let root = DisposableProfileRoot::new();
    let app = root.app();
    let main = app.get_webview_window("main").unwrap();
    let secondary = WebviewWindowBuilder::new(&*app, "secondary", Default::default())
        .build()
        .unwrap();
    for (command, body) in [
        ("profile_create_v1", CREATE_PROFILE),
        ("profile_get_v1", r#"{"id":"1"}"#),
        ("profile_list_v1", r#"{"limit":10}"#),
        (
            "profile_edit_v1",
            r#"{"id":"1","revision":"1","desired":{"name":"Edited","mappings":[]}}"#,
        ),
        (
            "profile_duplicate_v1",
            r#"{"id":"1","revision":"1","name":"Copy"}"#,
        ),
        ("profile_delete_v1", r#"{"id":"1","revision":"1"}"#),
    ] {
        assert!(request(&main, command, "https://example.invalid/", body).is_err());
        assert!(request(&secondary, command, LOCAL, body).is_err());
    }
    // Framework DTO rejects are distinct from typed domain errors.
    for body in [
        r#"{"desired":{"name":"Bad","mappings":[],"path":"C:/unexpected"}}"#,
        r#"{"desired":{"name":"Bad","mappings":[{"adapter":"mock","device":"strip","red":256,"green":0,"blue":0}]}}"#,
    ] {
        assert!(request(&main, "profile_create_v1", LOCAL, body).is_err());
    }
    for body in [
        r#"{"desired":{"name":" Bad","mappings":[]}}"#,
        r#"{"desired":{"name":"Bad","mappings":[{"adapter":"mock","device":"strip","red":1,"green":0,"blue":0},{"adapter":"mock","device":"strip","red":2,"green":0,"blue":0}]}}"#,
    ] {
        assert_eq!(
            request(&main, "profile_create_v1", LOCAL, body)
                .unwrap_err()
                .0
                .as_str(),
            Some("invalid_input")
        );
    }
    assert!(request(&main, "profile_get_v1", LOCAL, r#"{"id":1}"#).is_err());
    for body in [
        r#"{"id":"01"}"#,
        r#"{"id":"9223372036854775808"}"#,
        r#"{"id":"-1"}"#,
    ] {
        assert_eq!(
            request(&main, "profile_get_v1", LOCAL, body)
                .unwrap_err()
                .0
                .as_str(),
            Some("invalid_input")
        );
    }
    assert_eq!(
        request(&main, "profile_list_v1", LOCAL, r#"{"limit":0}"#)
            .unwrap_err()
            .0
            .as_str(),
        Some("invalid_input")
    );
    let too_many = (0..=256)
        .map(|id| {
            format!(r#"{{"adapter":"mock","device":"strip-{id}","red":0,"green":0,"blue":0}}"#)
        })
        .collect::<Vec<_>>()
        .join(",");
    let oversized = format!(r#"{{"desired":{{"name":"Large","mappings":[{too_many}]}}}}"#);
    assert!(request(&main, "profile_create_v1", LOCAL, &oversized).is_err());
    assert!(
        !root.0.join("profiles").exists(),
        "invalid/denied requests did not open storage"
    );
    let empty = request(&main, "profile_list_v1", LOCAL, r#"{"limit":10}"#)
        .unwrap()
        .deserialize::<Vec<SavedProfile>>()
        .unwrap();
    assert!(empty.is_empty());
}

#[test]
fn profile_storage_refuses_obstructed_or_corrupt_store_without_replacing_files() {
    let root = DisposableProfileRoot::new();
    let private = root.0.join("profiles");
    std::fs::write(&private, b"existing obstruction").unwrap();
    {
        let app = root.app();
        let main = app.get_webview_window("main").unwrap();
        assert_eq!(
            request(&main, "profile_list_v1", LOCAL, r#"{"limit":10}"#)
                .unwrap_err()
                .0
                .as_str(),
            Some("storage_unavailable")
        );
        assert_eq!(std::fs::read(&private).unwrap(), b"existing obstruction");
        // Even when the obstruction is removed, an existing failed app session
        // does not silently reopen a permanently failed store.
        std::fs::remove_file(&private).unwrap();
        assert_eq!(
            request(&main, "profile_list_v1", LOCAL, r#"{"limit":10}"#)
                .unwrap_err()
                .0
                .as_str(),
            Some("storage_unavailable")
        );
        assert!(!private.exists());
    }
    std::fs::create_dir(&private).unwrap();
    let database = private.join("profiles-v1.sqlite3");
    std::fs::write(&database, b"not a database").unwrap();
    {
        let app = root.app();
        let main = app.get_webview_window("main").unwrap();
        assert_eq!(
            request(&main, "profile_list_v1", LOCAL, r#"{"limit":10}"#)
                .unwrap_err()
                .0
                .as_str(),
            Some("invalid_data")
        );
        assert_eq!(
            request(&main, "profile_create_v1", LOCAL, CREATE_PROFILE)
                .unwrap_err()
                .0
                .as_str(),
            Some("invalid_data")
        );
    }
    assert_eq!(std::fs::read(database).unwrap(), b"not a database");
}

#[test]
fn first_open_busy_is_retriable_on_subsequent_explicit_ipc_request() {
    let root = DisposableProfileRoot::new();
    let private = root.0.join("profiles");
    std::fs::create_dir(&private).unwrap();
    let database = private.join("profiles-v1.sqlite3");
    drop(chromaforge_sqlite_profiles::SqliteProfiles::open(&database).unwrap());
    // Test-only driver connection to a disposable database, never app data.
    let blocker = rusqlite::Connection::open(&database).unwrap();
    blocker.execute_batch("BEGIN EXCLUSIVE").unwrap();
    let app = root.app();
    let main = app.get_webview_window("main").unwrap();
    assert_eq!(
        request(&main, "profile_create_v1", LOCAL, CREATE_PROFILE)
            .unwrap_err()
            .0
            .as_str(),
        Some("busy")
    );
    blocker.execute_batch("ROLLBACK").unwrap();
    let records = request(&main, "profile_list_v1", LOCAL, r#"{"limit":10}"#)
        .unwrap()
        .deserialize::<Vec<SavedProfile>>()
        .unwrap();
    assert!(records.is_empty(), "failed create was not replayed");
    assert_eq!(
        saved(&main, "profile_create_v1", CREATE_PROFILE).name,
        "Desk"
    );
}

#[test]
fn profile_worker_admission_stays_busy_after_waiter_cancellation() {
    use chromaforge_core::profiles::ProfileRepositoryError;
    use std::{
        sync::mpsc,
        time::{Duration, Instant},
    };
    use tauri::async_runtime::{block_on, spawn};
    let root = DisposableProfileRoot::new();
    let state = super::profile_storage::ProfileStorage::at_app_local_data(&root.0);
    let primary = state.clone();
    let (entered_tx, entered_rx) = mpsc::sync_channel(1);
    let (release_tx, release_rx) = mpsc::sync_channel(1);
    let task = spawn(async move {
        primary
            .with_store(move |_| {
                entered_tx.send(()).unwrap();
                release_rx.recv_timeout(Duration::from_secs(10)).unwrap();
                Ok(())
            })
            .await
    });
    entered_rx.recv_timeout(Duration::from_secs(10)).unwrap();
    assert_eq!(
        block_on(state.with_store(|_| Ok(()))),
        Err(ProfileRepositoryError::Busy)
    );
    task.abort();
    assert!(block_on(task).is_err());
    assert_eq!(
        block_on(state.with_store(|_| Ok(()))),
        Err(ProfileRepositoryError::Busy)
    );
    release_tx.send(()).unwrap();
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        match block_on(state.with_store(|_| Ok(()))) {
            Ok(()) => break,
            Err(ProfileRepositoryError::Busy) if Instant::now() < until => {
                std::thread::sleep(Duration::from_millis(10))
            }
            other => panic!("worker admission did not recover: {other:?}"),
        }
    }
}

#[cfg(windows)]
#[test]
fn profile_storage_refuses_windows_junction_ancestors_and_linked_database_sidecars() {
    use std::os::windows::fs::symlink_file;
    let root = DisposableProfileRoot::new();
    let outside = root.0.join("different-directory");
    std::fs::create_dir(&outside).unwrap();
    let marker = outside.join("target.txt");
    std::fs::write(&marker, b"preserve").unwrap();
    let link = root.0.join("junction");
    // Junction construction is test-only; the application does not invoke a shell.
    // Env arguments are generated, disposable paths; the command is fixed.
    let result = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", "$ErrorActionPreference='Stop'; New-Item -ItemType Junction -Path $env:CF_TEST_JUNCTION -Target $env:CF_TEST_TARGET | Out-Null"])
        .env("CF_TEST_JUNCTION", &link)
        .env("CF_TEST_TARGET", &outside)
        .output().unwrap();
    assert!(
        result.status.success(),
        "requires ordinary user junction creation"
    );
    struct Junction(std::path::PathBuf);
    impl Drop for Junction {
        fn drop(&mut self) {
            std::fs::remove_dir(&self.0).expect("unlink owned junction without recursive delete");
        }
    }
    let junction = Junction(link);
    {
        let app = app_with_storage(super::profile_storage::ProfileStorage::at_app_local_data(
            &junction.0.join("app"),
        ));
        let main = app.get_webview_window("main").unwrap();
        assert_eq!(
            request(&main, "profile_list_v1", LOCAL, r#"{"limit":10}"#)
                .unwrap_err()
                .0
                .as_str(),
            Some("storage_unavailable")
        );
        assert!(!outside.join("app").exists());
    }
    drop(junction);
    let private = root.0.join("profiles");
    std::fs::create_dir(&private).unwrap();
    for file in [
        "profiles-v1.sqlite3",
        "profiles-v1.sqlite3-journal",
        "profiles-v1.sqlite3-wal",
        "profiles-v1.sqlite3-shm",
    ] {
        let linked = private.join(file);
        symlink_file(&marker, &linked)
            .expect("requires existing Windows symlink permission (no settings changed)");
        struct FileLink(std::path::PathBuf);
        impl Drop for FileLink {
            fn drop(&mut self) {
                std::fs::remove_file(&self.0).expect("unlink owned symlink");
            }
        }
        let guard = FileLink(linked);
        {
            let app = root.app();
            let main = app.get_webview_window("main").unwrap();
            assert_eq!(
                request(&main, "profile_list_v1", LOCAL, r#"{"limit":10}"#)
                    .unwrap_err()
                    .0
                    .as_str(),
                Some("storage_unavailable")
            );
            assert_eq!(std::fs::read(&marker).unwrap(), b"preserve");
        }
        drop(guard);
        let linked = private.join(file);
        std::fs::hard_link(&marker, &linked).unwrap();
        let guard = FileLink(linked);
        {
            let app = root.app();
            let main = app.get_webview_window("main").unwrap();
            assert_eq!(
                request(&main, "profile_list_v1", LOCAL, r#"{"limit":10}"#)
                    .unwrap_err()
                    .0
                    .as_str(),
                Some("storage_unavailable")
            );
            assert_eq!(std::fs::read(&marker).unwrap(), b"preserve");
        }
        drop(guard);
    }
    assert_eq!(std::fs::read_dir(&outside).unwrap().count(), 1);
    assert_eq!(std::fs::read_dir(&private).unwrap().count(), 0);
}
