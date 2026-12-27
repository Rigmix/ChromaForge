//! Native composition of the private, app-owned profile store. No hardware writes.
use chromaforge_core::profiles::ProfileRepositoryError;
use chromaforge_sqlite_profiles::SqliteProfiles;
use std::{
    fs,
    path::{Component, Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

enum Store {
    Configured(PathBuf),
    Open(SqliteProfiles),
    Failed(ProfileRepositoryError),
}

struct Inner {
    store: Mutex<Store>,
    // Admission happens before dispatch to bound the blocking worker queue.
    busy: AtomicBool,
}

#[derive(Clone)]
pub(crate) struct ProfileStorage(Arc<Inner>);

struct WorkerPermit(Arc<Inner>);
impl Drop for WorkerPermit {
    fn drop(&mut self) {
        self.0.busy.store(false, Ordering::Release);
    }
}

impl ProfileStorage {
    /// Resolve the native path at startup; create/open the store only on the
    /// first profile operation. A storage error is isolated from mock lighting.
    pub(crate) fn at_app_local_data(root: &Path) -> Self {
        Self::new(Store::Configured(root.to_owned()))
    }

    pub(crate) fn unavailable() -> Self {
        Self::new(Store::Failed(ProfileRepositoryError::Storage))
    }

    #[cfg(all(test, feature = "mock-ipc-tests"))]
    pub(crate) fn close_fixture(&self) {
        // MockRuntime may retain a manager/state reference after its App handle
        // drops. Dispose the test database explicitly, without resetting or
        // deleting data, before the fixture attempts to remove its own directory.
        assert!(!self.0.busy.load(Ordering::Acquire));
        let mut state = self.0.store.try_lock().expect("idle disposable fixture");
        *state = Store::Failed(ProfileRepositoryError::Storage);
    }

    fn new(store: Store) -> Self {
        Self(Arc::new(Inner {
            store: Mutex::new(store),
            busy: AtomicBool::new(false),
        }))
    }

    pub(crate) async fn with_store<T, F>(&self, operation: F) -> Result<T, ProfileRepositoryError>
    where
        T: Send + 'static,
        F: FnOnce(&mut SqliteProfiles) -> Result<T, ProfileRepositoryError> + Send + 'static,
    {
        if self
            .0
            .busy
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            return Err(ProfileRepositoryError::Busy);
        }
        let permit = WorkerPermit(Arc::clone(&self.0));
        // The permit lives in the worker, not the awaiting caller. Cancellation
        // of a renderer request does not admit a second worker before the first
        // operation finishes. No filesystem or SQLite I/O runs on the event loop.
        tauri::async_runtime::spawn_blocking(move || {
            let worker = permit;
            let mut state = worker
                .0
                .store
                .lock()
                .map_err(|_| ProfileRepositoryError::Storage)?;
            if let Store::Configured(root) = &*state {
                let result = private_database(root).and_then(|path| SqliteProfiles::open(&path));
                match result {
                    Ok(store) => *state = Store::Open(store),
                    // Explicit subsequent requests can retry a transient busy
                    // open. Never replay a completed/uncertain write.
                    Err(ProfileRepositoryError::Busy) => return Err(ProfileRepositoryError::Busy),
                    Err(error) => *state = Store::Failed(error),
                }
            }
            match &mut *state {
                Store::Open(store) => operation(store),
                Store::Failed(error) => Err(*error),
                Store::Configured(_) => Err(ProfileRepositoryError::Storage),
            }
        })
        .await
        .map_err(|_| ProfileRepositoryError::Storage)?
    }
}

fn reparse_or_link(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // FILE_ATTRIBUTE_REPARSE_POINT also rejects junctions (not just symlinks).
        metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        metadata.file_type().is_symlink()
    }
}

#[cfg(windows)]
fn fixed_windows_drive(root: &Path) -> bool {
    use std::path::Prefix;
    use windows_sys::Win32::{
        Storage::FileSystem::GetDriveTypeW, System::WindowsProgramming::DRIVE_FIXED,
    };
    let Some(Component::Prefix(prefix)) = root.components().next() else {
        return false;
    };
    let drive = match prefix.kind() {
        Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => letter,
        _ => return false,
    };
    // This is an exact drive root, not an arbitrary renderer-supplied string.
    // SAFETY: the four UTF-16 units are valid, NUL-terminated, and remain alive
    // for the synchronous read-only GetDriveTypeW call.
    let drive_root = [u16::from(drive), u16::from(b':'), u16::from(b'\\'), 0];
    let drive_type = unsafe { GetDriveTypeW(drive_root.as_ptr()) };
    drive_type == DRIVE_FIXED
}

#[cfg(windows)]
fn single_link_file(path: &Path, _: &fs::Metadata) -> Result<bool, ProfileRepositoryError> {
    use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_REPARSE_POINT,
        FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, GetFileInformationByHandle,
    };
    // Metadata-only handle with no read/write access. Re-check the actual
    // opened object rather than following a symlink introduced since lstat.
    let file = fs::OpenOptions::new()
        .access_mode(0)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .map_err(|_| ProfileRepositoryError::Storage)?;
    let mut information = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: file owns a valid handle for this synchronous query, and
    // information is a live writable value of the exact Win32 output type.
    let success = unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut information) };
    if success == 0 {
        return Err(ProfileRepositoryError::Storage);
    }
    Ok(information.nNumberOfLinks == 1
        && information.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT == 0)
}

#[cfg(unix)]
fn single_link_file(_: &Path, metadata: &fs::Metadata) -> Result<bool, ProfileRepositoryError> {
    use std::os::unix::fs::MetadataExt;
    Ok(metadata.nlink() == 1)
}

fn private_database(root: &Path) -> Result<std::path::PathBuf, ProfileRepositoryError> {
    use ProfileRepositoryError::Storage;
    if !root.is_absolute()
        || root
            .components()
            .any(|c| matches!(c, Component::ParentDir | Component::CurDir))
    {
        return Err(Storage);
    }
    #[cfg(windows)]
    if !fixed_windows_drive(root) {
        return Err(Storage);
    }
    // Inspect ancestors before creating anything. The root is chosen by native
    // Tauri, not the renderer. Refuse redirected paths/links rather than
    // adopting another store. Same-user concurrent manipulation is outside
    // the local OS-account boundary, not a filesystem sandbox guarantee.
    let mut ancestors: Vec<_> = root.ancestors().collect();
    ancestors.reverse();
    for directory in ancestors {
        if directory.as_os_str().is_empty() || !directory.is_absolute() {
            continue;
        }
        ensure_directory(directory)?;
    }
    let private = root.join("profiles");
    ensure_directory(&private)?;
    let database = private.join("profiles-v1.sqlite3");
    // SQLite owns any journal sidecars; refuse existing reparse points or hard links.
    for name in [
        "profiles-v1.sqlite3",
        "profiles-v1.sqlite3-journal",
        "profiles-v1.sqlite3-wal",
        "profiles-v1.sqlite3-shm",
    ] {
        let path = private.join(name);
        match fs::symlink_metadata(&path) {
            Ok(metadata) if metadata.is_file() && !reparse_or_link(&metadata) => {
                if !single_link_file(&path, &metadata)? {
                    return Err(Storage);
                }
            }
            Ok(_) => return Err(Storage),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err(Storage),
        }
    }
    Ok(database)
}

fn ensure_directory(path: &Path) -> Result<(), ProfileRepositoryError> {
    use ProfileRepositoryError::Storage;
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_dir() && !reparse_or_link(&metadata) => return Ok(()),
        Ok(_) => return Err(Storage),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return Err(Storage),
    }
    #[cfg(unix)]
    let builder = {
        use std::os::unix::fs::DirBuilderExt;
        let mut builder = fs::DirBuilder::new();
        builder.mode(0o700);
        builder
    };
    #[cfg(not(unix))]
    let builder = fs::DirBuilder::new();
    // Windows inherits the OS per-user LocalAppData permissions. Do not repair
    // or change ACLs on any existing directory.
    match builder.create(path) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(_) => return Err(Storage),
    }
    let metadata = fs::symlink_metadata(path).map_err(|_| Storage)?;
    if metadata.is_dir() && !reparse_or_link(&metadata) {
        Ok(())
    } else {
        Err(Storage)
    }
}
