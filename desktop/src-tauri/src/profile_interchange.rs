//! Inert version-one interchange; no paths, persistence or device integrations.
use chromaforge_core::{
    DeviceId, Rgb,
    discovery::{AdapterId, QualifiedDeviceId},
    profiles::{MAX_PROFILE_MAPPINGS, ProfileDraft, ProfileName},
};
use serde::{Deserialize, Serialize};

pub(crate) const MAX_DOCUMENT_BYTES: usize = 64 * 1024;
const CURRENT_VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum InterchangeError {
    TooLarge,
    InvalidDocument,
    UnsupportedVersion,
    InvalidProfile,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct FileMapping {
    adapter: String,
    device: String,
    red: u8,
    green: u8,
    blue: u8,
}

#[derive(Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ProfileDocument {
    schema_version: u32,
    name: String,
    mappings: Vec<FileMapping>,
}

/// A small allowlisted, supported document contains only desired data. Limit
/// bytes before serde parsing; serde_json retains its bounded recursion depth.
/// No older interchange schema has shipped, so no implicit migration exists.
pub(crate) fn decode(bytes: &[u8]) -> Result<ProfileDraft, InterchangeError> {
    if bytes.len() > MAX_DOCUMENT_BYTES {
        return Err(InterchangeError::TooLarge);
    }
    // Serde structs also accept positional sequences. Explicitly require the
    // documented object shape; decode original bytes again so duplicate JSON
    // fields cannot collapse into a last-wins Value before typed validation.
    let shape: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|_| InterchangeError::InvalidDocument)?;
    let mappings = shape
        .as_object()
        .and_then(|object| object.get("mappings"))
        .and_then(serde_json::Value::as_array)
        .ok_or(InterchangeError::InvalidDocument)?;
    if mappings.len() > MAX_PROFILE_MAPPINGS {
        return Err(InterchangeError::InvalidProfile);
    }
    if mappings.iter().any(|mapping| !mapping.is_object()) {
        return Err(InterchangeError::InvalidDocument);
    }
    let raw: ProfileDocument =
        serde_json::from_slice(bytes).map_err(|_| InterchangeError::InvalidDocument)?;
    if raw.schema_version != CURRENT_VERSION {
        return Err(InterchangeError::UnsupportedVersion);
    }
    if raw.mappings.len() > MAX_PROFILE_MAPPINGS {
        return Err(InterchangeError::InvalidProfile);
    }
    let name = ProfileName::parse(&raw.name).map_err(|_| InterchangeError::InvalidProfile)?;
    let mappings = raw
        .mappings
        .into_iter()
        .map(|mapping| {
            let adapter =
                AdapterId::parse(&mapping.adapter).map_err(|_| InterchangeError::InvalidProfile)?;
            let local =
                DeviceId::parse(&mapping.device).map_err(|_| InterchangeError::InvalidProfile)?;
            Ok((
                QualifiedDeviceId::new(adapter, local),
                Rgb {
                    red: mapping.red,
                    green: mapping.green,
                    blue: mapping.blue,
                },
            ))
        })
        .collect::<Result<Vec<_>, InterchangeError>>()?;
    ProfileDraft::new(name, mappings).map_err(|_| InterchangeError::InvalidProfile)
}

impl From<&ProfileDraft> for ProfileDocument {
    fn from(draft: &ProfileDraft) -> Self {
        Self {
            schema_version: CURRENT_VERSION,
            name: draft.name().as_str().to_owned(),
            // ProfileDraft owns a BTreeMap, so ordering is canonical, not input order.
            mappings: draft
                .mappings()
                .iter()
                .map(|(target, color)| FileMapping {
                    adapter: target.adapter().as_str().to_owned(),
                    device: target.local().as_str().to_owned(),
                    red: color.red,
                    green: color.green,
                    blue: color.blue,
                })
                .collect(),
        }
    }
}

/// Compact JSON with stable field and mapping order and one terminal newline.
/// Never serialize repository IDs/revisions, controller observations or paths.
pub(crate) fn encode(draft: &ProfileDraft) -> Result<String, InterchangeError> {
    let mut output = serde_json::to_string(&ProfileDocument::from(draft))
        .map_err(|_| InterchangeError::InvalidDocument)?;
    output.push('\n');
    if output.len() > MAX_DOCUMENT_BYTES {
        return Err(InterchangeError::TooLarge);
    }
    Ok(output)
}

#[derive(Debug, Eq, PartialEq, Serialize)]
pub(crate) struct Target {
    adapter: String,
    device: String,
}

/// Preserve every desired mapping. A target not in this explicit local
/// catalogue is unresolved, not proof of device absence or incompatibility.
pub(crate) fn unresolved_targets(draft: &ProfileDraft, known: &[QualifiedDeviceId]) -> Vec<Target> {
    draft
        .mappings()
        .keys()
        .filter(|target| !known.contains(target))
        .map(|target| Target {
            adapter: target.adapter().as_str().to_owned(),
            device: target.local().as_str().to_owned(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn target(adapter: &str, device: &str) -> QualifiedDeviceId {
        QualifiedDeviceId::new(
            AdapterId::parse(adapter).unwrap(),
            DeviceId::parse(device).unwrap(),
        )
    }
    fn color() -> Rgb {
        Rgb {
            red: 1,
            green: 2,
            blue: 3,
        }
    }
    fn profile(mappings: impl IntoIterator<Item = (QualifiedDeviceId, Rgb)>) -> ProfileDraft {
        ProfileDraft::new(ProfileName::parse("Desk").unwrap(), mappings).unwrap()
    }
    #[test]
    fn deterministic_round_trip_preserves_desired_only_and_sorts_mappings() {
        let first = (target("mock", "b"), color());
        let second = (target("other", "a"), color());
        let draft = profile([first.clone(), second.clone()]);
        let reversed = profile([second, first]);
        let encoded = encode(&draft).unwrap();
        assert_eq!(encoded, encode(&reversed).unwrap());
        assert_eq!(decode(encoded.as_bytes()).unwrap(), draft);
        assert_eq!(
            encode(&decode(encoded.as_bytes()).unwrap()).unwrap(),
            encoded
        );
        assert_eq!(
            encoded,
            concat!(
                r#"{"schema_version":1,"name":"Desk","mappings":[{"adapter":"mock","device":"b","red":1,"green":2,"blue":3},{"adapter":"other","device":"a","red":1,"green":2,"blue":3}]}"#,
                "\n"
            )
        );
    }

    #[test]
    fn refuses_unsupported_migrations_and_malformed_or_executable_documents() {
        for version in [0, 2, u32::MAX] {
            let raw = format!(r#"{{"schema_version":{version},"name":"Desk","mappings":[]}}"#);
            assert_eq!(
                decode(raw.as_bytes()),
                Err(InterchangeError::UnsupportedVersion)
            );
        }
        for raw in [
            &b"#!/bin/sh\necho danger"[..],
            &b"not json"[..],
            &br#"[1,"Desk",[]]"#[..],
            &br#"{"schema_version":1,"name":"Desk","mappings":[["mock","a",1,2,3]]}"#[..],
            &b"{\"schema_version\":1,\"name\":\"x\xff\",\"mappings\":[]}"[..],
            &br#"{"schema_version":1,"schema_version":1,"name":"Desk","mappings":[]}"#[..],
            &br#"{"schema_version":"1","name":"Desk","mappings":[]}"#[..],
            &br#"{"schema_version":1,"name":"Desk","mappings":[],"command":"anything"}"#[..],
            &br#"{"schema_version":1,"name":"Desk","mappings":[],"wallpaper_path":"C:/external"}"#[..],
            &br#"{"schema_version":1,"name":"Desk","mappings":[{"adapter":"mock","device":"a","red":1,"green":0,"blue":0,"command":"anything"}]}"#[..],
            &br#"{"schema_version":1,"name":"Desk","mappings":[{"adapter":"mock","device":"a","red":256,"green":0,"blue":0}]}"#[..],
            &br#"{"schema_version":1,"name":"Desk","mappings":[{"adapter":"mock","device":"a","red":1,"red":2,"green":0,"blue":0}]}"#[..],
            &br#"{"schema_version":1,"name":"Desk","mappings":[{"adapter":"mock","device":"a","device":"a","red":1,"green":0,"blue":0}]}"#[..],
            &br#"{"schema_version":1,"name":"Desk","mappings":[]} trailing"#[..],
        ] { assert_eq!(decode(raw), Err(InterchangeError::InvalidDocument)); }
        for raw in [
            &br#"{"schema_version":1,"name":" Desk","mappings":[]}"#[..],
            &br#"{"schema_version":1,"name":"Desk","mappings":[{"adapter":"mock","device":"../bad","red":1,"green":0,"blue":0}]}"#[..],
            &br#"{"schema_version":1,"name":"Desk","mappings":[{"adapter":"mock","device":"a","red":1,"green":0,"blue":0},{"adapter":"mock","device":"a","red":2,"green":0,"blue":0}]}"#[..],
        ] { assert_eq!(decode(raw), Err(InterchangeError::InvalidProfile)); }
    }

    #[test]
    fn path_or_command_like_profile_names_remain_inert_text() {
        for name in [
            "C:/text.exe",
            "cmd /c echo text",
            "https://example.invalid/text",
        ] {
            let desired = ProfileDraft::new(ProfileName::parse(name).unwrap(), []).unwrap();
            let document = encode(&desired).unwrap();
            assert_eq!(decode(document.as_bytes()).unwrap(), desired);
        }
    }

    #[test]
    fn worst_case_valid_profile_fits_cap_and_excess_input_fails() {
        let maximum = ProfileDraft::new(
            ProfileName::parse(&"\u{1f7e6}".repeat(80)).unwrap(),
            (0..256).map(|id| {
                (
                    target(&"a".repeat(64), &format!("{}{:03}", "b".repeat(61), id)),
                    Rgb {
                        red: 255,
                        green: 255,
                        blue: 255,
                    },
                )
            }),
        )
        .unwrap();
        let encoded = encode(&maximum).unwrap();
        assert!(encoded.len() <= MAX_DOCUMENT_BYTES);
        assert_eq!(decode(encoded.as_bytes()).unwrap(), maximum);
        let mut exact_cap = encoded.into_bytes();
        exact_cap.resize(MAX_DOCUMENT_BYTES, b' ');
        assert_eq!(decode(&exact_cap).unwrap(), maximum);
        exact_cap.push(b' ');
        assert_eq!(decode(&exact_cap), Err(InterchangeError::TooLarge));
        assert_eq!(
            decode(&vec![b' '; MAX_DOCUMENT_BYTES + 1]),
            Err(InterchangeError::TooLarge)
        );
        let mappings = (0..257)
            .map(|id| {
                format!(r#"{{"adapter":"mock","device":"d{id}","red":0,"green":0,"blue":0}}"#)
            })
            .collect::<Vec<_>>()
            .join(",");
        let oversized = format!(r#"{{"schema_version":1,"name":"Desk","mappings":[{mappings}]}}"#);
        assert_eq!(
            decode(oversized.as_bytes()),
            Err(InterchangeError::InvalidProfile)
        );
        let nested = format!("{}{}", "[".repeat(200), "]".repeat(200));
        assert_eq!(
            decode(nested.as_bytes()),
            Err(InterchangeError::InvalidDocument)
        );
    }

    #[test]
    fn unknown_targets_are_preserved_and_reported_without_hardware_claim() {
        let known = target("mock", "desk-strip");
        let draft = profile([
            (known.clone(), color()),
            (target("other", "unseen"), color()),
        ]);
        let decoded = decode(encode(&draft).unwrap().as_bytes()).unwrap();
        assert_eq!(decoded, draft);
        assert_eq!(
            unresolved_targets(&decoded, &[known]),
            [Target {
                adapter: "other".into(),
                device: "unseen".into()
            }]
        );
        assert_eq!(unresolved_targets(&decoded, &[]).len(), 2);
    }
}
