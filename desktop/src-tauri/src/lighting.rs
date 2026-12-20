use chromaforge_core::{
    Acknowledgement, ApplyFailure, Capability, DeviceId, MockLighting, Observation, Profile, Rgb,
    apply_profile,
};
use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use tauri::{Runtime, State, WebviewWindow};

pub const MOCK_TARGET: &str = "desk-strip";

type LightingState<'a> = State<'a, Mutex<MockLighting>>;

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Color {
    red: u8,
    green: u8,
    blue: u8,
}

#[derive(Serialize)]
pub struct MockDevice {
    id: &'static str,
    static_color: bool,
}

#[derive(Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum Outcome {
    Acknowledged { simulated: Option<Color> },
    Unknown,
    Rejected { reason: RejectReason },
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RejectReason {
    DeviceNotFound,
    UnsupportedCapability,
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CommandError {
    Forbidden,
    Unavailable,
}

fn ensure_main<R: Runtime>(window: &WebviewWindow<R>) -> Result<(), CommandError> {
    if window.label() == "main" {
        Ok(())
    } else {
        Err(CommandError::Forbidden)
    }
}

#[tauri::command]
pub fn discover<R: Runtime>(
    window: WebviewWindow<R>,
    state: LightingState<'_>,
) -> Result<Vec<MockDevice>, CommandError> {
    ensure_main(&window)?;
    let mock = state.lock().map_err(|_| CommandError::Unavailable)?;
    let expected_id = DeviceId::parse(MOCK_TARGET).expect("constant valid ID");
    Ok(mock
        .discover()
        .filter(|device| device.id == expected_id)
        .map(|device| MockDevice {
            id: MOCK_TARGET,
            static_color: device.capability == Capability::StaticColor,
        })
        .collect())
}

#[tauri::command]
pub fn apply_static_color<R: Runtime>(
    window: WebviewWindow<R>,
    state: LightingState<'_>,
    target: String,
    color: Color,
) -> Result<Outcome, CommandError> {
    ensure_main(&window)?;
    let Ok(target) = DeviceId::parse(&target) else {
        return Ok(Outcome::Rejected {
            reason: RejectReason::DeviceNotFound,
        });
    };
    let mut mock = state.lock().map_err(|_| CommandError::Unavailable)?;
    let Color { red, green, blue } = color;
    let applied = apply_profile(
        &mut *mock,
        &Profile {
            target,
            desired: Rgb { red, green, blue },
        },
    );
    Ok(match applied.acknowledgement {
        Acknowledgement::Acknowledged => Outcome::Acknowledged {
            simulated: match applied.observation {
                Observation::Unknown => None,
                Observation::Simulated(Rgb { red, green, blue }) => {
                    Some(Color { red, green, blue })
                }
            },
        },
        Acknowledgement::Unknown => Outcome::Unknown,
        Acknowledgement::Rejected(reason) => Outcome::Rejected {
            reason: match reason {
                ApplyFailure::DeviceNotFound => RejectReason::DeviceNotFound,
                ApplyFailure::UnsupportedCapability => RejectReason::UnsupportedCapability,
            },
        },
    })
}
