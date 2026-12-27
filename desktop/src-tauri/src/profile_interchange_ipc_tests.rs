//! Windows mock-runtime IPC verification of local inert interchange.
use super::mock_ipc_tests::{LOCAL, request};
use super::profile_ipc_tests::DisposableProfileRoot;
use serde_json::{Value, json};
use tauri::{Manager, WebviewWindow, WebviewWindowBuilder, test::MockRuntime};

const DOCUMENT: &str = r#"{"schema_version":1,"name":"Desk","mappings":[{"adapter":"other","device":"unseen","red":7,"green":8,"blue":9},{"adapter":"mock","device":"desk-strip","red":1,"green":2,"blue":3}]}"#;

fn body(document: &str) -> String {
    json!({"document": document}).to_string()
}
fn result(window: &WebviewWindow<MockRuntime>, command: &str, body: &str) -> Value {
    request(window, command, LOCAL, body)
        .expect("valid interchange IPC")
        .deserialize()
        .expect("JSON response")
}
fn error(window: &WebviewWindow<MockRuntime>, command: &str, body: &str, expected: &str) {
    assert_eq!(
        request(window, command, LOCAL, body)
            .unwrap_err()
            .0
            .as_str(),
        Some(expected)
    );
}

#[test]
fn preview_import_export_and_reimport_preserve_desired_and_missing_targets_only() {
    let root = DisposableProfileRoot::new();
    let app = root.app();
    let main = app.get_webview_window("main").unwrap();
    let preview = result(&main, "profile_preview_import_v1", &body(DOCUMENT));
    assert!(!root.has_store(), "preview does not open or write database");
    assert_eq!(preview["profile"]["name"], "Desk");
    assert_eq!(preview["profile"]["mappings"][0]["adapter"], "mock");
    assert_eq!(preview["profile"]["mappings"][1]["adapter"], "other");
    assert_eq!(
        preview["unresolved_targets"],
        json!([{"adapter":"other","device":"unseen"}])
    );
    let imported = result(&main, "profile_import_v1", &body(DOCUMENT));
    let record = &imported["profile"];
    assert_eq!(record["revision"], "1");
    assert_eq!(record["mappings"], preview["profile"]["mappings"]);
    assert_eq!(
        imported["unresolved_targets"],
        preview["unresolved_targets"]
    );
    let id = record["id"].as_str().unwrap();
    let revision = record["revision"].as_str().unwrap();
    let selector = json!({"id":id,"revision":revision}).to_string();
    let exported = result(&main, "profile_export_v1", &selector);
    let text = exported.as_str().unwrap();
    assert!(text.ends_with('\n'));
    let file: Value = serde_json::from_str(text).unwrap();
    assert_eq!(file, preview["profile"]);
    assert!(file.get("id").is_none());
    assert!(file.get("revision").is_none());
    assert!(file.get("observation").is_none());
    assert_eq!(result(&main, "profile_export_v1", &selector), exported);
    error(&main, "profile_import_v1", &body(text), "name_in_use");
    let list = result(&main, "profile_list_v1", r#"{"limit":10}"#);
    assert_eq!(list.as_array().unwrap().len(), 1);
    assert_eq!(list[0], *record);
    let other_root = DisposableProfileRoot::new();
    let other_app = other_root.app();
    let other_main = other_app.get_webview_window("main").unwrap();
    let reimported = result(&other_main, "profile_import_v1", &body(text));
    assert_eq!(reimported["profile"]["mappings"], record["mappings"]);
    assert_eq!(reimported["profile"]["name"], record["name"]);
    assert_eq!(
        reimported["unresolved_targets"],
        imported["unresolved_targets"]
    );
    // No imported mapping is applied to an actual or simulated device.
    let mock = app.state::<std::sync::Mutex<chromaforge_core::MockLighting>>();
    assert_eq!(
        mock.lock()
            .unwrap()
            .observe(&chromaforge_core::DeviceId::parse("desk-strip").unwrap()),
        chromaforge_core::Observation::Unknown
    );
}

#[test]
fn invalid_authorisation_and_format_leave_database_unopened_and_stored_profile_unchanged() {
    let root = DisposableProfileRoot::new();
    let app = root.app();
    let main = app.get_webview_window("main").unwrap();
    let secondary = WebviewWindowBuilder::new(&*app, "secondary", Default::default())
        .build()
        .unwrap();
    for (command, args) in [
        ("profile_preview_import_v1", body(DOCUMENT)),
        ("profile_import_v1", body(DOCUMENT)),
        ("profile_export_v1", r#"{"id":"1","revision":"1"}"#.into()),
    ] {
        assert!(request(&main, command, "https://example.invalid/", &args).is_err());
        assert!(request(&secondary, command, LOCAL, &args).is_err());
    }
    for command in ["profile_preview_import_v1", "profile_import_v1"] {
        assert!(request(&main, command, LOCAL, r#"{"path":"C:/anything"}"#).is_err());
        for (invalid, expected) in [
            (
                r#"{"schema_version":1,"name":"Desk","mappings":[],"command":"anything"}"#,
                "invalid_document",
            ),
            (
                r#"{"schema_version":0,"name":"Desk","mappings":[]}"#,
                "unsupported_document_version",
            ),
            (
                r#"{"schema_version":2,"name":"Desk","mappings":[]}"#,
                "unsupported_document_version",
            ),
            (
                r#"{"schema_version":1,"name":" Desk","mappings":[]}"#,
                "invalid_input",
            ),
            ("not json", "invalid_document"),
        ] {
            error(&main, command, &body(invalid), expected);
        }
        error(
            &main,
            command,
            &body(&" ".repeat(64 * 1024 + 1)),
            "document_too_large",
        );
    }
    assert!(
        !root.has_store(),
        "denied/invalid interchange never opens storage"
    );
    let imported = result(&main, "profile_import_v1", &body(DOCUMENT));
    let id = imported["profile"]["id"].as_str().unwrap();
    let invalid = r#"{"schema_version":1,"name":"Desk","mappings":[],"script":"ignored?"}"#;
    error(
        &main,
        "profile_import_v1",
        &body(invalid),
        "invalid_document",
    );
    let before = result(&main, "profile_get_v1", &json!({"id":id}).to_string());
    assert_eq!(before, imported["profile"]);
    let edit =
        json!({"id":id,"revision":"1","desired":{"name":"Edited","mappings":[]}}).to_string();
    assert_eq!(result(&main, "profile_edit_v1", &edit)["revision"], "2");
    error(
        &main,
        "profile_export_v1",
        &json!({"id":id,"revision":"1"}).to_string(),
        "conflict",
    );
    let new = result(
        &main,
        "profile_export_v1",
        &json!({"id":id,"revision":"2"}).to_string(),
    );
    let file: Value = serde_json::from_str(new.as_str().unwrap()).unwrap();
    assert_eq!(file["name"], "Edited");
    assert_eq!(file["mappings"], json!([]));
}
