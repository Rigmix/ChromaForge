use serde::Deserialize;
use tauri::{
    Manager, WebviewWindow, WebviewWindowBuilder,
    ipc::{CallbackFn, InvokeBody, InvokeError, InvokeResponseBody},
    test::{INVOKE_KEY, MockRuntime, get_ipc_response, mock_builder},
    webview::InvokeRequest,
};

pub(super) const LOCAL: &str = "http://tauri.localhost/";
const COLOR: &str = r#"{"target":"desk-strip","color":{"red":54,"green":137,"blue":255}}"#;

#[derive(Debug, Deserialize, PartialEq, Eq)]
struct Rgb {
    red: u8,
    green: u8,
    blue: u8,
}

#[derive(Debug, Deserialize, PartialEq, Eq)]
#[serde(tag = "status", rename_all = "snake_case")]
enum ResultState {
    Acknowledged { simulated: Option<Rgb> },
    Unknown,
    Rejected { reason: String },
}

#[derive(Debug, Deserialize, PartialEq, Eq)]
struct Device {
    id: String,
    static_color: bool,
}

pub(super) fn request(
    window: &WebviewWindow<MockRuntime>,
    cmd: &str,
    url: &str,
    body: &str,
) -> Result<InvokeResponseBody, InvokeError> {
    get_ipc_response(
        window,
        InvokeRequest {
            cmd: cmd.into(),
            callback: CallbackFn(0),
            error: CallbackFn(1),
            url: url.parse().expect("valid fixture origin"),
            body: InvokeBody::Json(body.parse().expect("valid fixture JSON")),
            headers: Default::default(),
            invoke_key: INVOKE_KEY.into(),
        },
    )
    .map_err(InvokeError)
}

fn app() -> tauri::App<MockRuntime> {
    app_with_storage(super::profile_storage::ProfileStorage::unavailable())
}

pub(super) fn app_with_storage(
    storage: super::profile_storage::ProfileStorage,
) -> tauri::App<MockRuntime> {
    let app = super::configure(mock_builder())
        .manage(storage)
        .build(tauri::generate_context!())
        .expect("mock runtime with application context and ACL");
    let main = app
        .config()
        .app
        .windows
        .iter()
        .find(|window| window.label == "main")
        .expect("configured main window");
    WebviewWindowBuilder::from_config(&app, main)
        .expect("main mock window configuration")
        .build()
        .expect("main window in mock runtime");
    app
}

#[test]
fn local_main_discovers_and_applies_mock_colour() {
    let app = app();
    let main = app.get_webview_window("main").expect("configured main");
    let devices = request(&main, "discover", LOCAL, "{}")
        .expect("main-local discover permitted")
        .deserialize::<Vec<Device>>()
        .expect("device response shape");
    assert_eq!(
        devices,
        [Device {
            id: "desk-strip".into(),
            static_color: true,
        }]
    );
    let applied = request(&main, "apply_static_color", LOCAL, COLOR)
        .expect("main-local apply permitted")
        .deserialize::<ResultState>()
        .expect("apply response shape");
    assert_eq!(
        applied,
        ResultState::Acknowledged {
            simulated: Some(Rgb {
                red: 54,
                green: 137,
                blue: 255,
            }),
        }
    );
}

#[test]
fn invalid_apply_payload_and_unknown_target_are_distinct() {
    let app = app();
    let main = app.get_webview_window("main").expect("configured main");
    let oversized = r#"{"target":"desk-strip","color":{"red":256,"green":0,"blue":0}}"#;
    assert!(request(&main, "apply_static_color", LOCAL, oversized).is_err());
    let unknown = r#"{"target":"nonexistent","color":{"red":0,"green":0,"blue":0}}"#;
    let result = request(&main, "apply_static_color", LOCAL, unknown)
        .expect("valid payload reaches the simulator")
        .deserialize::<ResultState>()
        .expect("rejection response shape");
    assert_eq!(
        result,
        ResultState::Rejected {
            reason: "device_not_found".into(),
        }
    );
}

#[test]
fn command_permissions_exclude_remote_origins_and_secondary_windows() {
    let app = app();
    let main = app.get_webview_window("main").expect("configured main");
    let secondary = WebviewWindowBuilder::new(&app, "secondary", Default::default())
        .build()
        .expect("secondary mock window");
    for (command, body) in [("discover", "{}"), ("apply_static_color", COLOR)] {
        assert!(request(&main, command, "https://example.invalid/", body).is_err());
        assert!(request(&secondary, command, LOCAL, body).is_err());
    }
    assert!(request(&main, "unexpected_command", LOCAL, "{}").is_err());
}
