#![forbid(unsafe_code)]

//! Initial mock-only lighting use case. No hardware or operating-system I/O.

pub mod discovery;
pub mod lighting;
pub mod openrgb;
pub mod profiles;
pub mod wallpaper;

use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Rgb {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct DeviceId(String);

impl DeviceId {
    /// IDs are stable application identifiers, not hardware protocol indexes.
    pub fn parse(id: &str) -> Result<Self, InvalidDeviceId> {
        if id.is_empty()
            || id.len() > 64
            || !id
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        {
            return Err(InvalidDeviceId);
        }
        Ok(Self(id.to_owned()))
    }

    /// Stable application identity, not a physical serial or controller index.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct InvalidDeviceId;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Capability {
    StaticColor,
    Unsupported,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Device {
    pub id: DeviceId,
    pub capability: Capability,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Profile {
    pub target: DeviceId,
    pub desired: Rgb,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Acknowledgement {
    Acknowledged,
    Unknown,
    Rejected(ApplyFailure),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ApplyFailure {
    DeviceNotFound,
    UnsupportedCapability,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Observation {
    Unknown,
    Simulated(Rgb),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ApplyResult {
    pub desired: Rgb,
    pub acknowledgement: Acknowledgement,
    pub observation: Observation,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AdapterOutcome {
    Acknowledged {
        observation: Observation,
    },
    /// The adapter confirms submission, but has no acknowledgement or observation.
    Submitted,
    /// Whether the command was submitted is not known.
    Uncertain,
    Rejected(ApplyFailure),
}

/// A successful acknowledgement alone does not establish observed state.
pub trait LightingAdapter {
    fn apply_static_color(&mut self, target: &DeviceId, desired: Rgb) -> AdapterOutcome;
}

/// Legacy synchronous simulator path. New operation paths should use `lighting::BoundedLighting`
/// with a single adapter owner.
pub fn apply_profile(adapter: &mut impl LightingAdapter, profile: &Profile) -> ApplyResult {
    let (acknowledgement, observation) =
        match adapter.apply_static_color(&profile.target, profile.desired) {
            AdapterOutcome::Acknowledged { observation } => {
                (Acknowledgement::Acknowledged, observation)
            }
            AdapterOutcome::Submitted | AdapterOutcome::Uncertain => {
                (Acknowledgement::Unknown, Observation::Unknown)
            }
            AdapterOutcome::Rejected(reason) => {
                (Acknowledgement::Rejected(reason), Observation::Unknown)
            }
        };
    ApplyResult {
        desired: profile.desired,
        acknowledgement,
        observation,
    }
}

#[derive(Default)]
pub struct MockLighting {
    devices: BTreeMap<DeviceId, (Capability, Option<Rgb>)>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DuplicateDevice;

impl MockLighting {
    pub fn new(devices: impl IntoIterator<Item = Device>) -> Result<Self, DuplicateDevice> {
        let mut registry = BTreeMap::new();
        for Device { id, capability } in devices {
            if registry.insert(id, (capability, None)).is_some() {
                return Err(DuplicateDevice);
            }
        }
        Ok(Self { devices: registry })
    }

    pub fn discover(&self) -> impl Iterator<Item = Device> + '_ {
        self.devices.iter().map(|(id, (capability, _))| Device {
            id: id.clone(),
            capability: *capability,
        })
    }

    pub fn observe(&self, target: &DeviceId) -> Observation {
        self.devices
            .get(target)
            .and_then(|(_, applied)| *applied)
            .map_or(Observation::Unknown, Observation::Simulated)
    }
}

impl LightingAdapter for MockLighting {
    fn apply_static_color(&mut self, target: &DeviceId, desired: Rgb) -> AdapterOutcome {
        let Some((capability, applied)) = self.devices.get_mut(target) else {
            return AdapterOutcome::Rejected(ApplyFailure::DeviceNotFound);
        };
        if *capability != Capability::StaticColor {
            return AdapterOutcome::Rejected(ApplyFailure::UnsupportedCapability);
        }
        *applied = Some(desired);
        AdapterOutcome::Acknowledged {
            observation: self.observe(target),
        }
    }
}

impl discovery::DiscoveryPort for MockLighting {
    fn adapter_id(&self) -> discovery::AdapterId {
        discovery::AdapterId::parse("mock").expect("constant valid adapter namespace")
    }

    fn discover(&mut self) -> Result<Vec<discovery::DeviceReport>, discovery::DiscoveryFailure> {
        Ok(MockLighting::discover(self)
            .map(|device| discovery::DeviceReport {
                local_id: device.id,
                capabilities: discovery::DeviceCapabilities::without_zones(
                    match device.capability {
                        Capability::StaticColor => discovery::StaticColor::Supported,
                        Capability::Unsupported => discovery::StaticColor::Unsupported,
                    },
                ),
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Rgb = Rgb {
        red: 255,
        green: 0,
        blue: 0,
    };

    fn id(text: &str) -> DeviceId {
        DeviceId::parse(text).expect("valid fixture ID")
    }

    #[test]
    fn rejects_invalid_ids_and_duplicate_fixtures() {
        for invalid in ["", "../first", "a b", "á", &"x".repeat(65)] {
            assert_eq!(DeviceId::parse(invalid), Err(InvalidDeviceId));
        }
        let first = Device {
            id: id("one"),
            capability: Capability::StaticColor,
        };
        assert!(matches!(
            MockLighting::new([first.clone(), first]),
            Err(DuplicateDevice)
        ));
    }

    #[test]
    fn discovers_capabilities_and_records_only_simulated_observation() {
        let target = id("desk-strip");
        let fixture = Device {
            id: target.clone(),
            capability: Capability::StaticColor,
        };
        let mut adapter = MockLighting::new([fixture.clone()]).expect("unique ID");
        assert_eq!(adapter.discover().collect::<Vec<_>>(), [fixture]);
        assert_eq!(adapter.observe(&target), Observation::Unknown);
        let result = apply_profile(
            &mut adapter,
            &Profile {
                target: target.clone(),
                desired: RED,
            },
        );
        assert_eq!(
            result,
            ApplyResult {
                desired: RED,
                acknowledgement: Acknowledgement::Acknowledged,
                observation: Observation::Simulated(RED),
            }
        );
        assert_eq!(adapter.observe(&target), Observation::Simulated(RED));
    }

    #[test]
    fn unknown_and_unsupported_devices_are_rejected_without_observation() {
        let unsupported = id("unsupported");
        let mut adapter = MockLighting::new([Device {
            id: unsupported.clone(),
            capability: Capability::Unsupported,
        }])
        .expect("unique ID");
        for (target, failure) in [
            (unsupported, ApplyFailure::UnsupportedCapability),
            (id("not-discovered"), ApplyFailure::DeviceNotFound),
        ] {
            let result = apply_profile(
                &mut adapter,
                &Profile {
                    target: target.clone(),
                    desired: RED,
                },
            );
            assert_eq!(result.acknowledgement, Acknowledgement::Rejected(failure));
            assert_eq!(result.observation, Observation::Unknown);
            assert_eq!(adapter.observe(&target), Observation::Unknown);
        }
    }

    #[test]
    fn acknowledgement_does_not_invent_observation() {
        struct AckOnly;
        impl LightingAdapter for AckOnly {
            fn apply_static_color(&mut self, _: &DeviceId, _: Rgb) -> AdapterOutcome {
                AdapterOutcome::Acknowledged {
                    observation: Observation::Unknown,
                }
            }
        }
        let result = apply_profile(
            &mut AckOnly,
            &Profile {
                target: id("known"),
                desired: RED,
            },
        );
        assert_eq!(result.acknowledgement, Acknowledgement::Acknowledged);
        assert_eq!(result.observation, Observation::Unknown);
    }

    #[test]
    fn legacy_simulator_result_does_not_turn_submission_into_acknowledgement() {
        struct SubmissionOnly;
        impl LightingAdapter for SubmissionOnly {
            fn apply_static_color(&mut self, _: &DeviceId, _: Rgb) -> AdapterOutcome {
                AdapterOutcome::Submitted
            }
        }
        let result = apply_profile(
            &mut SubmissionOnly,
            &Profile {
                target: id("known"),
                desired: RED,
            },
        );
        assert_eq!(result.acknowledgement, Acknowledgement::Unknown);
        assert_eq!(result.observation, Observation::Unknown);
    }

    #[test]
    fn uncertain_response_does_not_imply_acceptance_or_failure() {
        struct Silent;
        impl LightingAdapter for Silent {
            fn apply_static_color(&mut self, _: &DeviceId, _: Rgb) -> AdapterOutcome {
                AdapterOutcome::Uncertain
            }
        }
        let result = apply_profile(
            &mut Silent,
            &Profile {
                target: id("known"),
                desired: RED,
            },
        );
        assert_eq!(result.acknowledgement, Acknowledgement::Unknown);
        assert_eq!(result.observation, Observation::Unknown);
    }
}
