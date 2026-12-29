//! Version-one preview IPC boundary. A request computes exactly one desired
//! color through the portable effect domain. There is no state or clock access.
use chromaforge_core::{
    Rgb,
    effects::{Effect, EffectError, EffectStyle, Fraction, GradientStop, MotionPreference},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::Duration;
use tauri::{
    Runtime, WebviewWindow,
    ipc::{InvokeBody, Request},
};

const MAX_PREVIEW_ELAPSED_MS: u32 = 600_000;

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Color {
    red: u8,
    green: u8,
    blue: u8,
}

impl From<Color> for Rgb {
    fn from(color: Color) -> Self {
        Self {
            red: color.red,
            green: color.green,
            blue: color.blue,
        }
    }
}

impl From<Rgb> for Color {
    fn from(color: Rgb) -> Self {
        Self {
            red: color.red,
            green: color.green,
            blue: color.blue,
        }
    }
}

/// The v1 editor deliberately supports exactly two colors for palette and
/// gradient previews. Native domain validation still owns effect periods.
#[derive(Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
enum Pattern {
    Static { color: Color },
    Breathing { color: Color, period_ms: u32 },
    Rainbow { period_ms: u32 },
    Gradient { colors: [Color; 2] },
    Cycle { colors: [Color; 2], period_ms: u32 },
    Wave { color: Color, period_ms: u32 },
}

impl Pattern {
    fn into_effect(self) -> Result<Effect, EffectError> {
        match self {
            Self::Static { color } => Ok(Effect::static_color(color.into())),
            Self::Breathing { color, period_ms } => Effect::breathing(color.into(), period_ms),
            Self::Rainbow { period_ms } => Effect::rainbow(period_ms),
            Self::Gradient {
                colors: [start, end],
            } => Effect::gradient([
                GradientStop {
                    position: Fraction::ZERO,
                    color: start.into(),
                },
                GradientStop {
                    position: Fraction::ONE,
                    color: end.into(),
                },
            ]),
            Self::Cycle { colors, period_ms } => Effect::cycle(colors.map(Rgb::from), period_ms),
            Self::Wave { color, period_ms } => Effect::wave(color.into(), period_ms),
        }
    }
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Motion {
    #[default]
    Reduced,
    Full,
}

impl From<Motion> for MotionPreference {
    fn from(motion: Motion) -> Self {
        match motion {
            Motion::Reduced => Self::Reduced,
            Motion::Full => Self::Full,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PreviewRequest {
    pattern: Pattern,
    brightness: u16,
    elapsed_ms: u32,
    position: u16,
    #[serde(default)]
    motion: Motion,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum PreviewError {
    Forbidden,
    InvalidInput,
}

impl From<EffectError> for PreviewError {
    fn from(_: EffectError) -> Self {
        Self::InvalidInput
    }
}

impl PreviewRequest {
    fn evaluate(self) -> Result<Color, PreviewError> {
        if self.elapsed_ms > MAX_PREVIEW_ELAPSED_MS {
            return Err(PreviewError::InvalidInput);
        }
        let style = EffectStyle::new(self.pattern.into_effect()?, Fraction::new(self.brightness)?);
        Ok(style
            .evaluate(
                Duration::from_millis(u64::from(self.elapsed_ms)),
                Fraction::new(self.position)?,
                self.motion.into(),
            )
            .into())
    }
}

// Tauri exposes a parsed Value: never clone an arbitrary IPC payload or let
// Serde allocate errors from arbitrary-length text. Bound the exact allowed
// object/array shapes and leaf sizes before typed deserialization. Object-only
// struct fields also reject Serde's positional-array representation.
fn shaped_object<'a>(
    value: &'a Value,
    keys: &[&str],
) -> Option<&'a serde_json::Map<String, Value>> {
    let object = value.as_object()?;
    (object.len() <= keys.len() && object.keys().all(|key| keys.contains(&key.as_str())))
        .then_some(object)
}

fn color_shape(value: &Value) -> bool {
    shaped_object(value, &["red", "green", "blue"]).is_some_and(|object| {
        object.len() == 3 && object.values().all(|channel| channel.as_u64().is_some())
    })
}

fn valid_shape(body: &Value) -> bool {
    let Some(root) = shaped_object(
        body,
        &["pattern", "brightness", "elapsed_ms", "position", "motion"],
    ) else {
        return false;
    };
    if !["brightness", "elapsed_ms", "position"]
        .iter()
        .all(|key| root.get(*key).and_then(Value::as_u64).is_some())
        || root
            .get("motion")
            .is_some_and(|value| !matches!(value.as_str(), Some("reduced" | "full")))
    {
        return false;
    }
    let Some(pattern) = root.get("pattern").and_then(Value::as_object) else {
        return false;
    };
    if pattern.len() != 1 {
        return false;
    }
    let Some((kind, value)) = pattern.iter().next() else {
        return false;
    };
    let keys: &[&str] = match kind.as_str() {
        "static" => &["color"],
        "breathing" | "wave" => &["color", "period_ms"],
        "rainbow" => &["period_ms"],
        "gradient" => &["colors"],
        "cycle" => &["colors", "period_ms"],
        _ => return false,
    };
    let Some(fields) = shaped_object(value, keys) else {
        return false;
    };
    fields.len() == keys.len()
        && fields.iter().all(|(key, value)| match key.as_str() {
            "color" => color_shape(value),
            "colors" => value
                .as_array()
                .is_some_and(|colors| colors.len() == 2 && colors.iter().all(color_shape)),
            "period_ms" => value.as_u64().is_some(),
            _ => false,
        })
}

#[tauri::command]
pub(crate) fn effect_preview_v1<R: Runtime>(
    window: WebviewWindow<R>,
    request: Request<'_>,
) -> Result<Color, PreviewError> {
    if window.label() != "main" {
        return Err(PreviewError::Forbidden);
    }
    // Decode the entire already-parsed JSON object (no ignored envelope keys),
    // not a renderer-provided command or serialized string. Fixed DTO sizes
    // bound evaluation; Tauri has already allocated the incoming IPC payload.
    let InvokeBody::Json(body) = request.body() else {
        return Err(PreviewError::InvalidInput);
    };
    if !valid_shape(body) {
        return Err(PreviewError::InvalidInput);
    }
    PreviewRequest::deserialize(body)
        .map_err(|_| PreviewError::InvalidInput)?
        .evaluate()
}
