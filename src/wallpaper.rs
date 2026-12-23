//! Optional Wallpaper Engine command contract. No OS, shell, or wallpaper I/O here.

use std::{num::NonZeroU32, time::Duration};

/// Deliberately conservative limits for the first adapter, not vendor limits.
const MAX_PATH_UTF16: usize = 240;
const MAX_COMPONENT_UTF16: usize = 120;
const MAX_MONITOR: u8 = 15;
pub const COMMAND_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct InvalidSelection;

fn safe_component(component: &str) -> bool {
    if component.is_empty()
        || component.encode_utf16().count() > MAX_COMPONENT_UTF16
        || component.ends_with(['.', ' '])
        || component.chars().any(|character| {
            character.is_control()
                || matches!(character, '<' | '>' | ':' | '"' | '|' | '?' | '*' | '/')
        })
    {
        return false;
    }

    // Reject DOS device aliases even with an extension, including the superscript digits.
    let stem = component
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end_matches(' ');
    let upper = stem.to_ascii_uppercase();
    !matches!(
        upper.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) && !["COM", "LPT"].iter().any(|prefix| {
        upper.strip_prefix(*prefix).is_some_and(|suffix| {
            matches!(
                suffix,
                "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
    })
}

/// Accept only ordinary absolute drive-letter Windows paths. UNC/device namespaces,
/// traversal, alternate streams, control characters, aliases and quotes are excluded.
/// The platform must additionally verify the filesystem/drive at use time.
fn safe_path(path: &str) -> bool {
    let bytes = path.as_bytes();
    path.encode_utf16().count() <= MAX_PATH_UTF16
        && bytes.len() > 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && bytes[2] == b'\\'
        && path[3..].split('\\').all(safe_component)
}

#[derive(Clone, Eq, PartialEq)]
pub struct ApprovedExecutable(String);

impl ApprovedExecutable {
    /// Call only from an explicit local user opt-in for a trusted installed binary,
    /// never for a value imported from a profile or supplied by the renderer.
    pub fn from_local_user_selection(path: &str) -> Result<Self, InvalidSelection> {
        if !safe_path(path)
            || !path.rsplit('\\').next().is_some_and(|name| {
                ["wallpaper32.exe", "wallpaper64.exe"]
                    .iter()
                    .any(|allowed| name.eq_ignore_ascii_case(allowed))
            })
        {
            return Err(InvalidSelection);
        }
        Ok(Self(path.to_owned()))
    }

    pub fn as_path(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Eq, PartialEq)]
pub struct LocalVideoSelection(String);

impl LocalVideoSelection {
    /// Validate the shape of an explicitly selected local file path. This is
    /// not yet file approval: the host must bind the actual file separately.
    /// No URLs, workshop projects, HTML, playlists or scripts are accepted.
    pub fn from_local_user_selection(path: &str) -> Result<Self, InvalidSelection> {
        if !safe_path(path)
            || !path.rsplit('\\').next().is_some_and(|name| {
                name.rsplit_once('.').is_some_and(|(stem, extension)| {
                    !stem.is_empty() && extension.eq_ignore_ascii_case("mp4")
                })
            })
        {
            return Err(InvalidSelection);
        }
        Ok(Self(path.to_owned()))
    }

    pub fn as_path(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MonitorIndex(u8);

impl MonitorIndex {
    pub fn new(index: u8) -> Result<Self, InvalidSelection> {
        (index <= MAX_MONITOR)
            .then_some(Self(index))
            .ok_or(InvalidSelection)
    }
}

pub enum WallpaperCommand {
    /// The vendor defaults to the first display if no index was supplied.
    OpenVideo {
        video: LocalVideoSelection,
        monitor: Option<MonitorIndex>,
    },
    /// Vendor pause/play affect all wallpapers, not an individual monitor.
    PauseAll,
    PlayAll,
}

impl WallpaperCommand {
    /// The only allowed wire arguments, as an array, never a shell command string.
    pub fn arguments(&self) -> Vec<String> {
        let mut args = vec!["-control".to_owned()];
        match self {
            Self::OpenVideo { video, monitor } => {
                args.extend([
                    "openWallpaper".to_owned(),
                    "-file".to_owned(),
                    video.as_path().to_owned(),
                ]);
                if let Some(index) = monitor {
                    args.extend(["-monitor".to_owned(), index.0.to_string()]);
                }
            }
            Self::PauseAll => args.push("pause".to_owned()),
            Self::PlayAll => args.push("play".to_owned()),
        }
        args
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Availability {
    Disabled,
    NotRunning,
    IdentityUnverified,
    Available,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Dispatch {
    /// A vendor invocation returned zero; this does NOT attest applied wallpaper or pause state.
    CommandExitedSuccessfully,
    /// No process was launched.
    NotDispatched(DispatchRejection),
    /// Invocation may have been delivered, regardless of timeout, failure or nonzero exit.
    Uncertain,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DispatchRejection {
    Disabled,
    NotRunning,
    IdentityUnverified,
    LocalFileUnverified,
    PreviousCommandPending,
    SpawnFailed,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WallpaperObservation {
    Unknown,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WallpaperResult {
    pub dispatch: Dispatch,
    pub observation: WallpaperObservation,
}

/// Infrastructure owns process identity, filesystem checks and bounded launch.
///
/// A session represents the specifically opted-in existing process instance, not
/// the executable basename or a future process that happens to reuse its PID.
/// Implementations must not launch during bind/availability. Before each invoke
/// they must recheck the same process, the trusted executable and the selected
/// local media, dispatch only the command's argument array and bound child wait.
/// `approve_video` must bind an actual file identity during explicit local user
/// selection. A subsequent OpenVideo must consume that one-shot approval and
/// recheck the same file at dispatch. A path alone is never approval.
/// Do not retry an uncertain invocation or terminate unrelated processes.
pub trait WallpaperEngineHost {
    type Session;

    fn bind(
        &mut self,
        executable: &ApprovedExecutable,
        pid: NonZeroU32,
    ) -> Result<Self::Session, Availability>;

    fn availability(&mut self, session: &mut Self::Session) -> Availability;

    fn approve_video(
        &mut self,
        session: &mut Self::Session,
        selection: &LocalVideoSelection,
    ) -> Result<(), DispatchRejection>;

    fn revoke_video(&mut self, session: &mut Self::Session);

    fn invoke(&mut self, session: &mut Self::Session, command: &WallpaperCommand) -> Dispatch;
}

pub struct WallpaperEngine<H: WallpaperEngineHost> {
    host: H,
    session: Option<H::Session>,
    last_unavailable: Availability,
}

impl<H: WallpaperEngineHost> WallpaperEngine<H> {
    pub fn disabled(host: H) -> Self {
        Self {
            host,
            session: None,
            last_unavailable: Availability::Disabled,
        }
    }

    /// Explicit local consent binds one already-known PID. A failed bind clears
    /// any previous binding; the caller must explicitly opt in again.
    pub fn enable(&mut self, executable: &ApprovedExecutable, pid: NonZeroU32) -> Availability {
        self.disable();
        match self.host.bind(executable, pid) {
            Ok(session) => {
                self.session = Some(session);
                self.availability()
            }
            Err(reason) => {
                self.last_unavailable = match reason {
                    Availability::NotRunning => Availability::NotRunning,
                    _ => Availability::IdentityUnverified,
                };
                self.last_unavailable
            }
        }
    }

    pub fn disable(&mut self) {
        self.revoke_video();
        self.session = None;
        self.last_unavailable = Availability::Disabled;
    }

    pub fn availability(&mut self) -> Availability {
        match &mut self.session {
            Some(session) => self.host.availability(session),
            None => self.last_unavailable,
        }
    }

    /// Bind one user-approved local file to the active process session. Replacing
    /// or unsuccessfully selecting a different file revokes the old approval.
    pub fn approve_video(
        &mut self,
        selection: &LocalVideoSelection,
    ) -> Result<(), DispatchRejection> {
        self.revoke_video();
        match self.availability() {
            Availability::Available => match &mut self.session {
                Some(session) => self.host.approve_video(session, selection),
                None => Err(DispatchRejection::IdentityUnverified),
            },
            Availability::Disabled => Err(DispatchRejection::Disabled),
            Availability::NotRunning => Err(DispatchRejection::NotRunning),
            Availability::IdentityUnverified => Err(DispatchRejection::IdentityUnverified),
        }
    }

    /// Revoke an abandoned selection without launching or reading a wallpaper.
    pub fn revoke_video(&mut self) {
        if let Some(session) = &mut self.session {
            self.host.revoke_video(session);
        }
    }

    pub fn execute(&mut self, command: &WallpaperCommand) -> WallpaperResult {
        let availability = self.availability();
        if availability != Availability::Available
            && matches!(command, WallpaperCommand::OpenVideo { .. })
        {
            self.revoke_video();
        }
        let dispatch = match availability {
            Availability::Available => match &mut self.session {
                Some(session) => self.host.invoke(session, command),
                None => Dispatch::NotDispatched(DispatchRejection::IdentityUnverified),
            },
            Availability::Disabled => Dispatch::NotDispatched(DispatchRejection::Disabled),
            Availability::NotRunning => Dispatch::NotDispatched(DispatchRejection::NotRunning),
            Availability::IdentityUnverified => {
                Dispatch::NotDispatched(DispatchRejection::IdentityUnverified)
            }
        };
        WallpaperResult {
            dispatch,
            observation: WallpaperObservation::Unknown,
        }
    }
}
