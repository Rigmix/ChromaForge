mod account;

use chromaforge_core::wallpaper::{
    ApprovedExecutable, Availability, COMMAND_TIMEOUT, Dispatch, DispatchRejection,
    LocalVideoSelection, WallpaperCommand, WallpaperEngineHost,
};
use std::{
    fs::{self, File, OpenOptions},
    io,
    mem::MaybeUninit,
    num::NonZeroU32,
    os::windows::{
        fs::{MetadataExt, OpenOptionsExt},
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{ERROR_INVALID_PARAMETER, WAIT_OBJECT_0, WAIT_TIMEOUT},
    Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS,
        FILE_FLAG_OPEN_REPARSE_POINT, FILE_ID_INFO, FILE_SHARE_READ, FileIdInfo, GetDriveTypeW,
        GetFileInformationByHandle, GetFileInformationByHandleEx,
    },
    System::{
        RemoteDesktop::ProcessIdToSessionId,
        Threading::{
            CREATE_NO_WINDOW, GetCurrentProcessId, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
            PROCESS_SYNCHRONIZE, QueryFullProcessImageNameW, WaitForSingleObject,
        },
        WindowsProgramming::DRIVE_FIXED,
    },
};

const POLL_INTERVAL: Duration = Duration::from_millis(20);
const VIDEO_APPROVAL_WINDOW: Duration = Duration::from_secs(30);
const PATH_BUFFER: usize = 260;

/// Identity from a guarded, ordinary local file handle. Not publisher verification.
#[derive(Clone, Copy, Eq, PartialEq)]
struct FileIdentity {
    volume: u64,
    index: [u8; 16],
    size: u64,
    last_write: u64,
}

fn combine(high: u32, low: u32) -> u64 {
    (u64::from(high) << 32) | u64::from(low)
}

fn file_identity(file: &File) -> Option<FileIdentity> {
    let mut information = MaybeUninit::<BY_HANDLE_FILE_INFORMATION>::uninit();
    // SAFETY: the File owns a valid handle and the out-pointer has exact space.
    // The structure is read only after the documented nonzero success result.
    let ok = unsafe { GetFileInformationByHandle(file.as_raw_handle(), information.as_mut_ptr()) };
    if ok == 0 {
        return None;
    }
    // SAFETY: successful GetFileInformationByHandle initializes the structure.
    let info = unsafe { information.assume_init() };
    if info.nNumberOfLinks != 1 || info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return None;
    }
    let mut extended = MaybeUninit::<FILE_ID_INFO>::uninit();
    // SAFETY: the File owns a valid handle and the out-buffer is exactly FILE_ID_INFO.
    let ok = unsafe {
        GetFileInformationByHandleEx(
            file.as_raw_handle(),
            FileIdInfo,
            extended.as_mut_ptr().cast(),
            std::mem::size_of::<FILE_ID_INFO>() as u32,
        )
    };
    if ok == 0 {
        return None;
    }
    // SAFETY: successful FileIdInfo query initialized the structure.
    let extended = unsafe { extended.assume_init() };
    if extended.FileId.Identifier == [0; 16] {
        return None;
    }
    Some(FileIdentity {
        volume: extended.VolumeSerialNumber,
        index: extended.FileId.Identifier,
        size: combine(info.nFileSizeHigh, info.nFileSizeLow),
        last_write: combine(
            info.ftLastWriteTime.dwHighDateTime,
            info.ftLastWriteTime.dwLowDateTime,
        ),
    })
}

/// Guard each directory component against replacement and the final file
/// against write or delete sharing during the controlled invocation.
/// Only supplied, lexically approved paths may reach this function.
struct GuardedPath {
    _directories: Vec<File>,
    _file: File,
    identity: FileIdentity,
}

fn guarded_file(path: &str) -> Option<GuardedPath> {
    // Approved paths are ASCII drive + colon + backslash, followed by components.
    let drive = path.get(..3)?;
    let root: Vec<u16> = drive.encode_utf16().chain([0]).collect();
    // SAFETY: root is a NUL-terminated drive root, kept alive for the call.
    if unsafe { GetDriveTypeW(root.as_ptr()) } != DRIVE_FIXED {
        return None;
    }

    let mut current = PathBuf::from(drive);
    let mut parts = path.get(3..)?.split('\\').peekable();
    let mut directories = Vec::new();
    while let Some(part) = parts.next() {
        current.push(part);
        if parts.peek().is_none() {
            break;
        }
        let directory = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(&current)
            .ok()?;
        let metadata = directory.metadata().ok()?;
        if !metadata.is_dir() || metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return None;
        }
        directories.push(directory);
    }
    let file = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(&current)
        .ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let identity = file_identity(&file)?;

    // Insist on the exact normal drive path, rather than silently accepting
    // short names, case aliases, redirections, or device/UNC canonical paths.
    // This may reject a legitimate alias: the user can reselect its exact path.
    let canonical = fs::canonicalize(&current).ok()?;
    let canonical = canonical.to_str()?.strip_prefix(r"\\?\")?;
    if canonical != path {
        return None;
    }
    Some(GuardedPath {
        _directories: directories,
        _file: file,
        identity,
    })
}

fn liveness(handle: &OwnedHandle) -> Availability {
    // SAFETY: valid owned process handle has SYNCHRONIZE rights; zero wait
    // is a nonblocking liveness observation, not process termination.
    match unsafe { WaitForSingleObject(handle.as_raw_handle(), 0) } {
        WAIT_TIMEOUT => Availability::Available,
        WAIT_OBJECT_0 => Availability::NotRunning,
        _ => Availability::IdentityUnverified,
    }
}

fn image_matches(handle: &OwnedHandle, approved: &str) -> bool {
    let mut path = [0_u16; PATH_BUFFER];
    let mut length = path.len() as u32;
    // SAFETY: the valid handle is queried with PROCESS_QUERY_LIMITED_INFORMATION;
    // both out-pointers are valid and the length is the actual buffer capacity.
    let ok = unsafe {
        QueryFullProcessImageNameW(handle.as_raw_handle(), 0, path.as_mut_ptr(), &mut length)
    };
    ok != 0
        && (length as usize) < path.len()
        && String::from_utf16(&path[..length as usize]).is_ok_and(|actual| actual == approved)
}

fn same_session(pid: NonZeroU32) -> bool {
    let mut current = 0;
    let mut selected = 0;
    // SAFETY: GetCurrentProcessId takes no pointers; ProcessIdToSessionId
    // receives two separate valid u32 out-pointers; compare only on success.
    unsafe {
        ProcessIdToSessionId(GetCurrentProcessId(), &mut current) != 0
            && ProcessIdToSessionId(pid.get(), &mut selected) != 0
            && current != 0
            && current == selected
    }
}

fn open_selected(pid: NonZeroU32) -> Result<OwnedHandle, Availability> {
    // SAFETY: request only query and wait rights on exactly the user-selected
    // PID, not process memory or termination rights, and no inheritable handle.
    let handle = unsafe {
        OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
            0,
            pid.get(),
        )
    };
    if handle.is_null() {
        let missing =
            io::Error::last_os_error().raw_os_error() == Some(ERROR_INVALID_PARAMETER as i32);
        return Err(if missing {
            Availability::NotRunning
        } else {
            Availability::IdentityUnverified
        });
    }
    // SAFETY: OpenProcess returned a non-null owned HANDLE; transfer only once.
    Ok(unsafe { OwnedHandle::from_raw_handle(handle) })
}

/// Keep the original process object, so a later PID reuse cannot authorize a command.
pub struct WindowsSession {
    process: OwnedHandle,
    executable: ApprovedExecutable,
    identity: FileIdentity,
    approved_video: Option<VideoApproval>,
}

/// A single in-memory one-shot approval. Retaining the selected file handle
/// prevents write/delete sharing while the approval is live. Ancestor locks
/// are reacquired for the final exact-path identity check, not held while idle.
struct VideoApproval {
    proof: MediaProof,
    _file: File,
}

struct MediaProof {
    selection: LocalVideoSelection,
    identity: FileIdentity,
    expires: Instant,
}

impl MediaProof {
    fn selection_matches(&self, selection: &LocalVideoSelection, now: Instant) -> bool {
        &self.selection == selection && now < self.expires
    }

    fn identity_matches(&self, current: FileIdentity, now: Instant) -> bool {
        current == self.identity && current.size > 0 && now < self.expires
    }
}

impl WindowsSession {
    fn discard_expired_approval(&mut self) {
        if self
            .approved_video
            .as_ref()
            .is_some_and(|prior| Instant::now() >= prior.proof.expires)
        {
            self.approved_video = None;
        }
    }

    fn process_availability(&self) -> Availability {
        let state = liveness(&self.process);
        if state != Availability::Available {
            return state;
        }
        if !image_matches(&self.process, self.executable.as_path())
            || !account::same_non_elevated_account(&self.process)
        {
            return Availability::IdentityUnverified;
        }
        liveness(&self.process)
    }

    fn executable_guard(&self) -> Option<GuardedPath> {
        guarded_file(self.executable.as_path()).filter(|guard| guard.identity == self.identity)
    }
}

struct Pending {
    child: Child,
}

/// One controller owns one host-local invocation slot, even across opt-out/rebind.
/// Do not instantiate competing writers. No process enumeration, auto-start,
/// process termination, or arbitrary shell access.
#[derive(Default)]
pub struct WindowsWallpaperHost {
    pending: Option<Pending>,
}

impl WindowsWallpaperHost {
    fn pending_exists(&mut self) -> bool {
        if self
            .pending
            .as_mut()
            .is_some_and(|pending| matches!(pending.child.try_wait(), Ok(Some(_))))
        {
            self.pending = None;
        }
        self.pending.is_some()
    }

    fn await_child(&mut self, mut child: Child, deadline: Instant) -> Dispatch {
        loop {
            if Instant::now() >= deadline {
                self.pending = Some(Pending { child });
                return Dispatch::Uncertain;
            }
            match child.try_wait() {
                Ok(Some(status)) => {
                    return if status.success() {
                        Dispatch::CommandExitedSuccessfully
                    } else {
                        Dispatch::Uncertain
                    };
                }
                Ok(None) if Instant::now() < deadline => {
                    thread::sleep(
                        POLL_INTERVAL.min(deadline.saturating_duration_since(Instant::now())),
                    );
                }
                Ok(None) | Err(_) => {
                    // A control process may already have handed off the command,
                    // or may become resident if the old instance exited. Don't
                    // kill it, replay the command, or spawn another while pending.
                    self.pending = Some(Pending { child });
                    return Dispatch::Uncertain;
                }
            }
        }
    }
}

impl WallpaperEngineHost for WindowsWallpaperHost {
    type Session = WindowsSession;

    fn bind(
        &mut self,
        executable: &ApprovedExecutable,
        pid: NonZeroU32,
    ) -> Result<Self::Session, Availability> {
        let process = open_selected(pid)?;
        let state = liveness(&process);
        if state != Availability::Available {
            return Err(state);
        }
        if !same_session(pid)
            || !account::same_non_elevated_account(&process)
            || !image_matches(&process, executable.as_path())
        {
            return Err(Availability::IdentityUnverified);
        }
        let guard = guarded_file(executable.as_path()).ok_or(Availability::IdentityUnverified)?;
        let state = liveness(&process);
        if state != Availability::Available {
            return Err(state);
        }
        Ok(WindowsSession {
            process,
            executable: executable.clone(),
            identity: guard.identity,
            approved_video: None,
        })
    }

    fn availability(&mut self, session: &mut Self::Session) -> Availability {
        session.discard_expired_approval();
        let state = session.process_availability();
        if state != Availability::Available {
            session.approved_video = None;
            return state;
        }
        if session.executable_guard().is_none() {
            session.approved_video = None;
            return Availability::IdentityUnverified;
        }
        let state = liveness(&session.process);
        if state != Availability::Available {
            session.approved_video = None;
        }
        state
    }

    fn approve_video(
        &mut self,
        session: &mut Self::Session,
        selection: &LocalVideoSelection,
    ) -> Result<(), DispatchRejection> {
        self.revoke_video(session);
        let state = self.availability(session);
        if state != Availability::Available {
            return Err(unavailable_reason(state));
        }
        let guard = guarded_file(selection.as_path())
            .filter(|guard| guard.identity.size > 0)
            .ok_or(DispatchRejection::LocalFileUnverified)?;
        let state = session.process_availability();
        if state != Availability::Available {
            return Err(unavailable_reason(state));
        }
        // Move only the verified selected file handle into the approval; release
        // the transient parent handles now. A later path replacement fails the
        // identity comparison when the hierarchy is guarded again at dispatch.
        session.approved_video = Some(VideoApproval {
            proof: MediaProof {
                selection: selection.clone(),
                identity: guard.identity,
                expires: Instant::now() + VIDEO_APPROVAL_WINDOW,
            },
            _file: guard._file,
        });
        Ok(())
    }

    fn revoke_video(&mut self, session: &mut Self::Session) {
        session.approved_video = None;
    }

    fn invoke(&mut self, session: &mut Self::Session, command: &WallpaperCommand) -> Dispatch {
        use DispatchRejection as Reject;
        session.discard_expired_approval();
        // Consume an approval on the first attempt, even if a later check fails.
        // The retained original file remains open through the guarded request.
        let approval = match command {
            WallpaperCommand::OpenVideo { video, .. } => match session.approved_video.take() {
                Some(prior) if prior.proof.selection_matches(video, Instant::now()) => Some(prior),
                _ => return Dispatch::NotDispatched(Reject::LocalFileUnverified),
            },
            _ => None,
        };
        if self.pending_exists() {
            return Dispatch::NotDispatched(Reject::PreviousCommandPending);
        }
        let state = session.process_availability();
        if state != Availability::Available {
            return unavailable(state);
        }
        let Some(_executable) = session.executable_guard() else {
            return Dispatch::NotDispatched(Reject::IdentityUnverified);
        };
        let _video = match &approval {
            Some(prior) => match guarded_file(prior.proof.selection.as_path()) {
                Some(guard) if prior.proof.identity_matches(guard.identity, Instant::now()) => {
                    Some(guard)
                }
                _ => return Dispatch::NotDispatched(Reject::LocalFileUnverified),
            },
            _ => None,
        };
        let Some(directory) = Path::new(session.executable.as_path()).parent() else {
            return Dispatch::NotDispatched(Reject::IdentityUnverified);
        };
        let mut launcher = Command::new(session.executable.as_path());
        launcher
            .args(command.arguments())
            .current_dir(directory)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW);
        // Final nonblocking guard directly before the invocation. The documented
        // vendor CLI is not a PID-addressable transactional protocol; the existing
        // process may still exit between this check and CreateProcess.
        let state = session.process_availability();
        if state != Availability::Available {
            return unavailable(state);
        }
        if approval
            .as_ref()
            .is_some_and(|prior| Instant::now() >= prior.proof.expires)
        {
            return Dispatch::NotDispatched(Reject::LocalFileUnverified);
        }
        let deadline = Instant::now() + COMMAND_TIMEOUT;
        match launcher.spawn() {
            Ok(child) => self.await_child(child, deadline),
            Err(_) => Dispatch::NotDispatched(Reject::SpawnFailed),
        }
        // Directory, executable and media handles are dropped on return. A
        // wallpaper may be consumed asynchronously by the vendor afterwards.
    }
}

fn unavailable(state: Availability) -> Dispatch {
    Dispatch::NotDispatched(unavailable_reason(state))
}

fn unavailable_reason(state: Availability) -> DispatchRejection {
    match state {
        Availability::Disabled => DispatchRejection::Disabled,
        Availability::NotRunning => DispatchRejection::NotRunning,
        _ => DispatchRejection::IdentityUnverified,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_proof_requires_identical_path_file_instance_metadata_and_freshness() {
        let selection =
            LocalVideoSelection::from_local_user_selection(r"C:\synthetic.mp4").unwrap();
        let identity = FileIdentity {
            volume: 1,
            index: [2; 16],
            size: 12,
            last_write: 3,
        };
        let now = Instant::now();
        let proof = MediaProof {
            selection: selection.clone(),
            identity,
            expires: now + VIDEO_APPROVAL_WINDOW,
        };
        assert!(proof.selection_matches(&selection, now));
        assert!(proof.identity_matches(identity, now));
        let different = LocalVideoSelection::from_local_user_selection(r"C:\other.mp4").unwrap();
        assert!(!proof.selection_matches(&different, now));
        for changed in [
            FileIdentity {
                volume: 9,
                ..identity
            },
            FileIdentity {
                index: [9; 16],
                ..identity
            },
            FileIdentity {
                size: 13,
                ..identity
            },
            FileIdentity {
                size: 0,
                ..identity
            },
            FileIdentity {
                last_write: 4,
                ..identity
            },
        ] {
            assert!(!proof.identity_matches(changed, now));
        }
        assert!(!proof.selection_matches(&selection, proof.expires));
        assert!(!proof.identity_matches(identity, proof.expires));
    }
}
