//! Explicit application of saved desired static colors through the central manager.

use super::{
    BackendEvidence, BackendRefusal, IntentSource, LightingManager, ManagerOutcome, ManagerRefusal,
    ManagerResult,
};
use crate::discovery::QualifiedDeviceId;
use crate::profiles::{NamedProfile, ProfileId, ProfileRevision};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

/// One row for every mapping, including unsupported, unknown and cancelled
/// targets. Backend evidence remains distinct from observed physical state.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProfileTargetResult {
    pub target: QualifiedDeviceId,
    pub result: ManagerResult,
}

/// A report about one requested profile revision, not an atomic transaction,
/// a persistent application receipt, or authority to retry a target.
#[derive(Clone, Debug, Eq, PartialEq)]
#[must_use]
pub struct ProfileApplyReport {
    pub profile_id: ProfileId,
    pub revision: ProfileRevision,
    pub targets: Vec<ProfileTargetResult>,
}

impl LightingManager {
    /// Explicitly apply the validated snapshot's static colors, one target at a
    /// time, using only existing verified leases. Never acquire, hand off,
    /// release, reconcile, retry, or roll back a lease as part of this request.
    /// Manual priority and all normal manager policy remain authoritative.
    ///
    /// This synchronous operation has concurrency one and at most
    /// `MAX_PROFILE_MAPPINGS` calls. Keep the cancellation flag set once the
    /// caller requests cancellation; completed evidence is never overwritten.
    /// Calling again is an explicit new request, not an automatic replay.
    pub fn apply_profile(
        &mut self,
        profile: &NamedProfile,
        cancel: &AtomicBool,
    ) -> ProfileApplyReport {
        self.apply_profile_with_clock(profile, cancel, Instant::now)
    }

    pub(super) fn apply_profile_with_clock(
        &mut self,
        profile: &NamedProfile,
        cancel: &AtomicBool,
        mut clock: impl FnMut() -> Instant,
    ) -> ProfileApplyReport {
        let mappings = profile.desired().mappings();
        let mut targets = Vec::with_capacity(mappings.len());
        let mut cancelled = false;
        // BTreeMap iteration imposes a stable qualified-target order; aliases
        // are never merged/substituted here. The manager owns canonical identity.
        for (target, &desired) in mappings {
            cancelled |= cancel.load(Ordering::Acquire);
            let result = if cancelled {
                ManagerResult {
                    desired,
                    outcome: ManagerOutcome::NotDispatched(ManagerRefusal::Cancelled),
                }
            } else {
                self.apply_with_clock(target, IntentSource::Profile, desired, cancel, &mut clock)
            };
            // Stop even if a cancellation observed by the manager/backend was
            // subsequently reset. Preserve the actual outcome for this row.
            cancelled |= matches!(
                result.outcome,
                ManagerOutcome::NotDispatched(ManagerRefusal::Cancelled)
                    | ManagerOutcome::BackendInvoked(BackendEvidence::NotDispatched(
                        BackendRefusal::Cancelled
                    ))
            );
            targets.push(ProfileTargetResult {
                target: target.clone(),
                result,
            });
        }
        ProfileApplyReport {
            profile_id: profile.id(),
            revision: profile.revision(),
            targets,
        }
    }
}
