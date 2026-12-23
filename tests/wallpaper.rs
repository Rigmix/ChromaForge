use chromaforge_core::wallpaper::*;
use std::{cell::RefCell, num::NonZeroU32, rc::Rc};

const EXE: &str = r"C:\Program Files\Steam\wallpaper_engine\wallpaper64.exe";
const VIDEO: &str = r"D:\My Videos\Sunset & ocean.mp4";

#[test]
fn executable_approval_is_absolute_and_restricted_to_vendor_names() {
    assert!(ApprovedExecutable::from_local_user_selection(EXE).is_ok());
    assert!(
        ApprovedExecutable::from_local_user_selection(r"C:\Program Files\wallpaper32.EXE").is_ok()
    );
    for path in [
        "wallpaper64.exe",
        r"C:wallpaper32.exe",
        r"\\server\share\wallpaper32.exe",
        r"\\?\C:\wallpaper64.exe",
        r"C:\dir\..\wallpaper64.exe",
        r"C:\dir\.\wallpaper64.exe",
        r"C:\dir\\wallpaper64.exe",
        r"C:\dir.\wallpaper64.exe",
        r"C:\dir \wallpaper64.exe",
        r"C:\CON\wallpaper64.exe",
        r"C:\LPT¹.txt\wallpaper64.exe",
        r"C:\dir\wallpaper64.exe:stream",
        r"C:\dir\wallpaper64.exe ",
        r"C:\dir\wallpaper64.exe.bat",
        r"C:\dir\cmd.exe",
        "C:\\a\nb\\wallpaper64.exe",
        "C:\\a\"b\\wallpaper64.exe",
    ] {
        assert!(ApprovedExecutable::from_local_user_selection(path).is_err());
    }
}

#[test]
fn video_approval_rejects_projects_scripts_remote_paths_and_ambiguous_names() {
    assert!(LocalVideoSelection::from_local_user_selection(VIDEO).is_ok());
    assert!(LocalVideoSelection::from_local_user_selection(r"D:\Vídeos\Ocean.MP4").is_ok());
    for path in [
        "https://example.test/test.mp4",
        r"\\host\media\video.mp4",
        r"\\.\C:\video.mp4",
        r"C:\dir/foreign.mp4",
        r"C:\dir\..\video.mp4",
        r"C:\dir\project.json",
        r"C:\dir\index.html",
        r"C:\dir\scene.pkg",
        r"C:\dir\playlist.m3u",
        r"C:\dir\video.mp4.exe",
        r"C:\dir\video.mp4:stream",
        r"C:\dir\NUL.mp4",
        r"C:\dir\COM2.foo.mp4",
        r"C:\dir\.mp4",
        r"C:\dir\video.mp4 ",
        "C:\\dir\\bad\0.mp4",
    ] {
        assert!(LocalVideoSelection::from_local_user_selection(path).is_err());
    }
    assert!(
        LocalVideoSelection::from_local_user_selection(&format!("C:\\{}.mp4", "x".repeat(240)))
            .is_err()
    );
}

#[test]
fn only_documented_argument_arrays_are_constructed() {
    let video = LocalVideoSelection::from_local_user_selection(VIDEO).unwrap();
    assert_eq!(
        WallpaperCommand::OpenVideo {
            video: video.clone(),
            monitor: Some(MonitorIndex::new(0).unwrap())
        }
        .arguments(),
        ["-control", "openWallpaper", "-file", VIDEO, "-monitor", "0"]
    );
    assert_eq!(
        WallpaperCommand::OpenVideo {
            video,
            monitor: None
        }
        .arguments(),
        ["-control", "openWallpaper", "-file", VIDEO]
    );
    assert_eq!(
        WallpaperCommand::PauseAll.arguments(),
        ["-control", "pause"]
    );
    assert_eq!(WallpaperCommand::PlayAll.arguments(), ["-control", "play"]);
    assert!(MonitorIndex::new(15).is_ok());
    assert!(MonitorIndex::new(16).is_err());
    assert!(MonitorIndex::new(255).is_err());
}

struct MockState {
    binds: usize,
    availability: Availability,
    binding_failure: Option<Availability>,
    calls: Vec<Vec<String>>,
    outcome: Dispatch,
    media_identity: u64,
    media_available: bool,
}

#[derive(Clone)]
struct MockHost(Rc<RefCell<MockState>>);

struct MockSession {
    pid: NonZeroU32,
    approved: Option<(LocalVideoSelection, u64)>,
}

impl WallpaperEngineHost for MockHost {
    type Session = MockSession;

    fn bind(
        &mut self,
        executable: &ApprovedExecutable,
        pid: NonZeroU32,
    ) -> Result<Self::Session, Availability> {
        assert_eq!(executable.as_path(), EXE);
        let mut state = self.0.borrow_mut();
        state.binds += 1;
        state.binding_failure.map_or(
            Ok(MockSession {
                pid,
                approved: None,
            }),
            Err,
        )
    }

    fn availability(&mut self, session: &mut Self::Session) -> Availability {
        assert_eq!(session.pid.get(), 42);
        self.0.borrow().availability
    }

    fn approve_video(
        &mut self,
        session: &mut Self::Session,
        selection: &LocalVideoSelection,
    ) -> Result<(), DispatchRejection> {
        session.approved = None;
        let state = self.0.borrow();
        if !state.media_available {
            return Err(DispatchRejection::LocalFileUnverified);
        }
        session.approved = Some((selection.clone(), state.media_identity));
        Ok(())
    }

    fn revoke_video(&mut self, session: &mut Self::Session) {
        session.approved = None;
    }

    fn invoke(&mut self, session: &mut Self::Session, command: &WallpaperCommand) -> Dispatch {
        assert_eq!(session.pid.get(), 42);
        let mut state = self.0.borrow_mut();
        if let WallpaperCommand::OpenVideo { video, .. } = command {
            let matched = session.approved.take().is_some_and(|(selected, identity)| {
                &selected == video && identity == state.media_identity && state.media_available
            });
            if !matched {
                return Dispatch::NotDispatched(DispatchRejection::LocalFileUnverified);
            }
        }
        state.calls.push(command.arguments());
        state.outcome
    }
}

fn mock() -> (Rc<RefCell<MockState>>, WallpaperEngine<MockHost>) {
    let state = Rc::new(RefCell::new(MockState {
        binds: 0,
        availability: Availability::Available,
        binding_failure: None,
        calls: vec![],
        outcome: Dispatch::CommandExitedSuccessfully,
        media_identity: 1,
        media_available: true,
    }));
    (state.clone(), WallpaperEngine::disabled(MockHost(state)))
}

fn enable(engine: &mut WallpaperEngine<MockHost>) -> Availability {
    engine.enable(
        &ApprovedExecutable::from_local_user_selection(EXE).unwrap(),
        NonZeroU32::new(42).unwrap(),
    )
}

#[test]
fn disabled_and_absent_never_dispatch_or_bind_implicitly() {
    let (state, mut engine) = mock();
    assert_eq!(engine.availability(), Availability::Disabled);
    assert_eq!(
        engine.execute(&WallpaperCommand::PauseAll).dispatch,
        Dispatch::NotDispatched(DispatchRejection::Disabled)
    );
    assert_eq!(state.borrow().binds, 0);
    state.borrow_mut().binding_failure = Some(Availability::NotRunning);
    assert_eq!(enable(&mut engine), Availability::NotRunning);
    assert_eq!(
        engine.execute(&WallpaperCommand::PlayAll).dispatch,
        Dispatch::NotDispatched(DispatchRejection::NotRunning)
    );
    assert!(state.borrow().calls.is_empty());
    assert_eq!(state.borrow().binds, 1);
}

#[test]
fn failed_rebind_and_stale_identity_do_not_dispatch() {
    let (state, mut engine) = mock();
    assert_eq!(enable(&mut engine), Availability::Available);
    state.borrow_mut().availability = Availability::IdentityUnverified;
    assert_eq!(
        engine.execute(&WallpaperCommand::PauseAll).dispatch,
        Dispatch::NotDispatched(DispatchRejection::IdentityUnverified)
    );
    state.borrow_mut().binding_failure = Some(Availability::NotRunning);
    assert_eq!(enable(&mut engine), Availability::NotRunning);
    state.borrow_mut().availability = Availability::Available;
    assert_eq!(
        engine.execute(&WallpaperCommand::PlayAll).dispatch,
        Dispatch::NotDispatched(DispatchRejection::NotRunning)
    );
    assert!(state.borrow().calls.is_empty());
}

#[test]
fn successful_exit_is_not_wallpaper_observation_and_disable_revokes_dispatch() {
    let (state, mut engine) = mock();
    assert_eq!(enable(&mut engine), Availability::Available);
    let result = engine.execute(&WallpaperCommand::PauseAll);
    assert_eq!(
        result,
        WallpaperResult {
            dispatch: Dispatch::CommandExitedSuccessfully,
            observation: WallpaperObservation::Unknown,
        }
    );
    engine.disable();
    assert_eq!(
        engine.execute(&WallpaperCommand::PlayAll).dispatch,
        Dispatch::NotDispatched(DispatchRejection::Disabled)
    );
    assert_eq!(
        state.borrow().calls.as_slice(),
        [vec!["-control".to_owned(), "pause".to_owned()]]
    );
}

#[test]
fn uncertain_and_refused_launches_remain_unknown_without_automatic_retry() {
    let (state, mut engine) = mock();
    assert_eq!(enable(&mut engine), Availability::Available);
    for outcome in [
        Dispatch::Uncertain,
        Dispatch::NotDispatched(DispatchRejection::LocalFileUnverified),
        Dispatch::NotDispatched(DispatchRejection::PreviousCommandPending),
        Dispatch::NotDispatched(DispatchRejection::SpawnFailed),
    ] {
        state.borrow_mut().outcome = outcome;
        let before = state.borrow().calls.len();
        assert_eq!(
            engine.execute(&WallpaperCommand::PlayAll),
            WallpaperResult {
                dispatch: outcome,
                observation: WallpaperObservation::Unknown,
            }
        );
        assert_eq!(state.borrow().calls.len(), before + 1);
    }
}

fn video_selection() -> LocalVideoSelection {
    LocalVideoSelection::from_local_user_selection(VIDEO).unwrap()
}

fn open_video(video: LocalVideoSelection) -> WallpaperCommand {
    WallpaperCommand::OpenVideo {
        video,
        monitor: Some(MonitorIndex::new(0).unwrap()),
    }
}

#[test]
fn lexical_selection_is_not_approval_and_success_consumes_it_once() {
    let (state, mut engine) = mock();
    assert_eq!(
        engine.approve_video(&video_selection()),
        Err(DispatchRejection::Disabled)
    );
    assert_eq!(enable(&mut engine), Availability::Available);
    assert_eq!(
        engine.execute(&open_video(video_selection())).dispatch,
        Dispatch::NotDispatched(DispatchRejection::LocalFileUnverified)
    );
    assert!(state.borrow().calls.is_empty());
    engine.approve_video(&video_selection()).unwrap();
    assert_eq!(
        engine.execute(&open_video(video_selection())).dispatch,
        Dispatch::CommandExitedSuccessfully
    );
    assert_eq!(
        engine.execute(&open_video(video_selection())).dispatch,
        Dispatch::NotDispatched(DispatchRejection::LocalFileUnverified)
    );
    assert_eq!(state.borrow().calls.len(), 1);
}

#[test]
fn changed_file_identity_or_different_path_does_not_dispatch_and_revokes_approval() {
    let (state, mut engine) = mock();
    assert_eq!(enable(&mut engine), Availability::Available);
    engine.approve_video(&video_selection()).unwrap();
    state.borrow_mut().media_identity = 2;
    assert_eq!(
        engine.execute(&open_video(video_selection())).dispatch,
        Dispatch::NotDispatched(DispatchRejection::LocalFileUnverified)
    );
    state.borrow_mut().media_identity = 1;
    assert_eq!(
        engine.execute(&open_video(video_selection())).dispatch,
        Dispatch::NotDispatched(DispatchRejection::LocalFileUnverified)
    );
    engine.approve_video(&video_selection()).unwrap();
    let other = LocalVideoSelection::from_local_user_selection(r"D:\other.mp4").unwrap();
    assert_eq!(
        engine.execute(&open_video(other)).dispatch,
        Dispatch::NotDispatched(DispatchRejection::LocalFileUnverified)
    );
    assert_eq!(
        engine.execute(&open_video(video_selection())).dispatch,
        Dispatch::NotDispatched(DispatchRejection::LocalFileUnverified)
    );
    assert!(state.borrow().calls.is_empty());
}

#[test]
fn failed_reselection_revocation_unavailability_and_rebind_drop_old_approval() {
    let (state, mut engine) = mock();
    assert_eq!(enable(&mut engine), Availability::Available);
    engine.approve_video(&video_selection()).unwrap();
    state.borrow_mut().media_available = false;
    assert_eq!(
        engine.approve_video(&video_selection()),
        Err(DispatchRejection::LocalFileUnverified)
    );
    state.borrow_mut().media_available = true;
    assert_eq!(
        engine.execute(&open_video(video_selection())).dispatch,
        Dispatch::NotDispatched(DispatchRejection::LocalFileUnverified)
    );
    engine.approve_video(&video_selection()).unwrap();
    engine.revoke_video();
    assert_eq!(
        engine.execute(&open_video(video_selection())).dispatch,
        Dispatch::NotDispatched(DispatchRejection::LocalFileUnverified)
    );
    engine.approve_video(&video_selection()).unwrap();
    state.borrow_mut().availability = Availability::NotRunning;
    assert_eq!(
        engine.execute(&open_video(video_selection())).dispatch,
        Dispatch::NotDispatched(DispatchRejection::NotRunning)
    );
    state.borrow_mut().availability = Availability::Available;
    assert_eq!(
        engine.execute(&open_video(video_selection())).dispatch,
        Dispatch::NotDispatched(DispatchRejection::LocalFileUnverified)
    );
    engine.approve_video(&video_selection()).unwrap();
    assert_eq!(enable(&mut engine), Availability::Available);
    assert_eq!(
        engine.execute(&open_video(video_selection())).dispatch,
        Dispatch::NotDispatched(DispatchRejection::LocalFileUnverified)
    );
    assert!(state.borrow().calls.is_empty());
}
