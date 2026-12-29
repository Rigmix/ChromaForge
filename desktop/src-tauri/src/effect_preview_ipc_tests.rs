//! Real Tauri mock-IPC checks. The domain evaluator is not mocked.
use super::mock_ipc_tests::{LOCAL, request};
use super::profile_ipc_tests::DisposableProfileRoot;
use chromaforge_core::{DeviceId, MockLighting, Observation, Rgb};
use serde_json::{Value, json};
use std::sync::Mutex;
use tauri::{Manager, WebviewWindow, WebviewWindowBuilder, test::MockRuntime};

const COMMAND: &str = "effect_preview_v1";

fn sample(pattern: Value) -> Value {
    json!({"pattern": pattern, "brightness": 1000, "elapsed_ms": 2000, "position": 500, "motion": "full"})
}

fn preview(window: &WebviewWindow<MockRuntime>, body: &Value) -> Value {
    request(window, COMMAND, LOCAL, &body.to_string())
        .expect("valid preview IPC")
        .deserialize()
        .expect("desired RGB response")
}

fn invalid(window: &WebviewWindow<MockRuntime>, body: Value) {
    assert_eq!(
        request(window, COMMAND, LOCAL, &body.to_string())
            .unwrap_err()
            .0
            .as_str(),
        Some("invalid_input")
    );
}

#[test]
fn one_shot_preview_matches_all_six_native_effects() {
    let root = DisposableProfileRoot::new();
    let app = root.app();
    let main = app.get_webview_window("main").unwrap();
    let red = json!({"red":100,"green":0,"blue":0});
    let blue = json!({"red":0,"green":0,"blue":100});
    for (pattern, expected) in [
        (json!({"static":{"color":red}}), red.clone()),
        (
            json!({"breathing":{"color":red,"period_ms":4000}}),
            red.clone(),
        ),
        (
            json!({"rainbow":{"period_ms":24000}}),
            json!({"red":0,"green":128,"blue":255}),
        ),
        (
            json!({"gradient":{"colors":[red,blue]}}),
            json!({"red":50,"green":0,"blue":50}),
        ),
        (
            json!({"cycle":{"colors":[red,blue],"period_ms":8000}}),
            json!({"red":50,"green":0,"blue":50}),
        ),
        (
            json!({"wave":{"color":red,"period_ms":4000}}),
            json!({"red":20,"green":0,"blue":0}),
        ),
    ] {
        assert_eq!(preview(&main, &sample(pattern)), expected);
    }
    assert!(!root.has_store(), "preview does not open storage");
    let mock = app.state::<Mutex<MockLighting>>();
    assert_eq!(
        mock.lock()
            .unwrap()
            .observe(&DeviceId::parse("desk-strip").unwrap()),
        Observation::Unknown
    );
}

#[test]
fn reduced_motion_defaults_and_brightness_and_position_are_native() {
    let root = DisposableProfileRoot::new();
    let app = root.app();
    let main = app.get_webview_window("main").unwrap();
    let mut body =
        sample(json!({"breathing":{"color":{"red":100,"green":50,"blue":10},"period_ms":4000}}));
    body["brightness"] = json!(500);
    body.as_object_mut().unwrap().remove("motion");
    let reduced = json!({"red":10,"green":5,"blue":1});
    assert_eq!(preview(&main, &body), reduced);
    body["motion"] = json!("reduced");
    assert_eq!(preview(&main, &body), reduced);
    body["motion"] = json!("full");
    assert_eq!(preview(&main, &body), json!({"red":50,"green":25,"blue":5}));
    body["elapsed_ms"] = json!(600000);
    assert_eq!(preview(&main, &body), reduced);
}

#[test]
fn invalid_unknown_and_oversize_payloads_fail_closed() {
    let root = DisposableProfileRoot::new();
    let app = root.app();
    let main = app.get_webview_window("main").unwrap();
    let color = json!({"red":1,"green":2,"blue":3});
    let valid = sample(json!({"static":{"color":color}}));
    for (field, invalid_value) in [
        ("brightness", json!(1001)),
        ("position", json!(-1)),
        ("position", json!(1001)),
        ("elapsed_ms", json!(600001)),
        ("elapsed_ms", json!(1.5)),
        ("motion", json!("flash")),
        ("target", json!("desk-strip")),
        ("unknown", json!(true)),
    ] {
        let mut body = valid.clone();
        body[field] = invalid_value;
        invalid(&main, body);
    }
    for pattern in [
        json!({"unknown":{}}),
        json!({"static":{"color":{"red":256,"green":0,"blue":0}}}),
        json!({"static":{"color":[1,2,3]}}),
        json!({"static":{"color":{"red":1,"green":2,"blue":3,"target":"desk-strip"}}}),
        json!({"static":{"color":color,"period_ms":4000}}),
        json!({"wave":{"color":color,"period_ms":3999}}),
        json!({"rainbow":{"period_ms":23999}}),
        json!({"rainbow":{"period_ms":600001}}),
        json!({"gradient":{"colors":[color]}}),
        json!({"gradient":{"colors":vec![color.clone();17]}}),
        json!({"cycle":{"colors":[color,color],"period_ms":7999}}),
    ] {
        invalid(&main, sample(pattern));
    }
    invalid(&main, json!([]));
    invalid(&main, json!({}));
    assert!(!root.has_store());
}

#[test]
fn local_main_only_and_existing_simulated_colour_is_unchanged() {
    let root = DisposableProfileRoot::new();
    let app = root.app();
    let main = app.get_webview_window("main").unwrap();
    let secondary = WebviewWindowBuilder::new(&*app, "secondary", Default::default())
        .build()
        .unwrap();
    let body = sample(json!({"static":{"color":{"red":200,"green":90,"blue":1}}}));
    assert!(
        request(
            &main,
            COMMAND,
            "https://example.invalid/",
            &body.to_string()
        )
        .is_err()
    );
    assert!(request(&secondary, COMMAND, LOCAL, &body.to_string()).is_err());
    assert!(request(&main, "effect_preview_v2", LOCAL, &body.to_string()).is_err());
    let applied = r#"{"target":"desk-strip","color":{"red":54,"green":137,"blue":255}}"#;
    request(&main, "apply_static_color", LOCAL, applied).expect("seed simulated colour only");
    assert_eq!(
        preview(&main, &body),
        json!({"red":200,"green":90,"blue":1})
    );
    let mock = app.state::<Mutex<MockLighting>>();
    assert_eq!(
        mock.lock()
            .unwrap()
            .observe(&DeviceId::parse("desk-strip").unwrap()),
        Observation::Simulated(Rgb {
            red: 54,
            green: 137,
            blue: 255
        })
    );
    assert!(!root.has_store(), "no profile access");
}
