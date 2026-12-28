//! Compiled backend boundary; no external executable or dynamic plugin here.

use super::{PhysicalKey, VerifiedAlias};
use crate::discovery::{AdapterId, QualifiedDeviceId};
use crate::openrgb::control::{
    ControlOutcome, ControlStatus, OpenRgbControl, Refusal, SdkRejection,
};
use crate::{Observation, Rgb};
use std::collections::BTreeMap;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BackendRefusal {
    AuthorityRequired,
    Unsupported,
    Cancelled,
    RateLimited,
    Limit,
    Unavailable,
    ReconciliationRequired,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BackendRejection {
    Generic,
    Unsupported,
    NotAllowed,
    InvalidTarget,
    InvalidData,
}

/// Portable adapter evidence, not a physical-success assumption.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BackendEvidence {
    NotDispatched(BackendRefusal),
    Submitted,
    Uncertain,
    Acknowledged { observation: Observation },
    Rejected(BackendRejection),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum SessionState {
    Owned,
    Unavailable,
    Quarantined,
}

// These interfaces are restricted to reviewed compiled providers. An error
// from acquisition promises no attempted initialization mutation or unresolved
// custody; otherwise the provider must return a retained (possibly quarantined)
// session for safe recovery, including a durable provider-side custody record.
// No caller-provided plugin or assertion can supply a production provider.
pub(super) trait BackendProvider {
    fn acquire(
        &mut self,
        binding: &VerifiedAlias,
        cancel: &AtomicBool,
        deadline: Instant,
    ) -> Result<GrantedSession, BackendRefusal>;
}

pub(super) trait BackendSession {
    fn state(&mut self) -> SessionState;
    fn apply(
        &mut self,
        alias: &QualifiedDeviceId,
        desired: Rgb,
        cancel: &AtomicBool,
    ) -> BackendEvidence;
    fn relinquish_if_quiescent(&mut self) -> bool;
}

/// Acquisition may itself issue approved initialization writes. Never hide
/// attempted/uncertain initialization in a simple acquisition refusal.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AcquisitionEvidence {
    NoMutation,
    Initialized,
    Uncertain,
}

pub(super) struct GrantedSession {
    pub(super) alias: QualifiedDeviceId,
    pub(super) physical: PhysicalKey,
    pub(super) min_interval: Duration,
    pub(super) acquisition: AcquisitionEvidence,
    pub(super) control: Box<dyn BackendSession>,
}

pub(super) struct Entry {
    pub(super) priority: u16,
    pub(super) provider: Box<dyn BackendProvider>,
}

pub(super) struct BackendRegistry {
    entries: BTreeMap<AdapterId, Entry>,
}

impl Default for BackendRegistry {
    fn default() -> Self {
        Self {
            entries: BTreeMap::from([(
                AdapterId::parse("openrgb").expect("constant namespace"),
                Entry {
                    priority: 0,
                    provider: Box::new(super::broker::BrokerProvider::default()),
                },
            )]),
        }
    }
}

impl BackendRegistry {
    pub(super) fn get_mut(&mut self, id: &AdapterId) -> Option<&mut Entry> {
        self.entries.get_mut(id)
    }

    pub(super) fn priority(&self, id: &AdapterId) -> Option<u16> {
        self.entries.get(id).map(|entry| entry.priority)
    }

    #[cfg(test)]
    pub(super) fn insert_fixture(&mut self, id: AdapterId, entry: Entry) {
        self.entries.insert(id, entry);
    }
}

// The reviewed OpenRGB controlled session is the concrete backend operation
// implementation. A future real provider can install its sealed authority
// and transfer the owned object through GrantedSession; not through discovery.
impl BackendSession for OpenRgbControl {
    fn state(&mut self) -> SessionState {
        match self.status() {
            ControlStatus::Disabled => SessionState::Unavailable,
            ControlStatus::Owned => SessionState::Owned,
            ControlStatus::Quarantined => SessionState::Quarantined,
        }
    }

    fn apply(
        &mut self,
        alias: &QualifiedDeviceId,
        desired: Rgb,
        cancel: &AtomicBool,
    ) -> BackendEvidence {
        match self.apply_static_color(alias, desired, cancel).outcome {
            ControlOutcome::NotDispatched(refusal) => {
                BackendEvidence::NotDispatched(match refusal {
                    Refusal::AuthorityRequired => BackendRefusal::AuthorityRequired,
                    Refusal::ColorLimit => BackendRefusal::Limit,
                    Refusal::Cancelled => BackendRefusal::Cancelled,
                    Refusal::RateLimited => BackendRefusal::RateLimited,
                    Refusal::ReconciliationRequired
                    | Refusal::CustodyUnavailable
                    | Refusal::Proof(_) => BackendRefusal::ReconciliationRequired,
                    _ => BackendRefusal::Unavailable,
                })
            }
            ControlOutcome::Uncertain => BackendEvidence::Uncertain,
            ControlOutcome::Submitted => BackendEvidence::Submitted,
            ControlOutcome::Acknowledged { observation } => {
                BackendEvidence::Acknowledged { observation }
            }
            ControlOutcome::Rejected(reason) => BackendEvidence::Rejected(match reason {
                SdkRejection::Generic => BackendRejection::Generic,
                SdkRejection::Unsupported => BackendRejection::Unsupported,
                SdkRejection::NotAllowed => BackendRejection::NotAllowed,
                SdkRejection::InvalidId => BackendRejection::InvalidTarget,
                SdkRejection::InvalidData => BackendRejection::InvalidData,
            }),
        }
    }

    fn relinquish_if_quiescent(&mut self) -> bool {
        self.release_if_quiescent().is_ok()
    }
}
