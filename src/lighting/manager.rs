//! Central native RGB policy across compiled backends. Identity verification,
//! hardware exclusivity and backend-specific limits remain authority facts.
//! This manager does not open devices, launch software, expose IPC or replay
//! desired profile data. The default OpenRGB provider cannot acquire custody.

mod backend;
mod broker;
mod identity;
mod operations;
mod profile;
mod state;

pub use backend::{AcquisitionEvidence, BackendEvidence, BackendRefusal, BackendRejection};
pub use identity::{IdentityError, PhysicalKey, VerifiedAlias};
pub use profile::{ProfileApplyReport, ProfileTargetResult};
pub use state::{ConflictKind, IntentSource, ManagerStatus, VerifiedConflictResolution};

use super::MIN_STATIC_INTERVAL;
use crate::Rgb;
use crate::discovery::{AdapterId, QualifiedDeviceId, StaticColor};
use backend::{BackendRegistry, GrantedSession, SessionState};
use identity::{IdentityRegistry, Registration};
use state::{Cooldown, Owner, Slot};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const MAX_PHYSICAL_SLOTS: usize = 1024;
const ACQUISITION_BUDGET: Duration = Duration::from_secs(3);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ManagerRefusal {
    Identity(IdentityError),
    Unsupported,
    UnknownCapability,
    BackendUnavailable,
    AmbiguousPreference,
    AlreadyOwned,
    AuthorityRequired,
    HandoffRequired,
    PriorityDenied,
    ExternalConflict(ConflictKind),
    ReconciliationRequired,
    RateLimited,
    Cancelled,
    CapacityExceeded,
    Backend(BackendRefusal),
    ProviderBindingMismatch,
    StaleConflictEvidence,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ManagerOutcome {
    NotDispatched(ManagerRefusal),
    BackendInvoked(BackendEvidence),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ManagerResult {
    pub desired: Rgb,
    pub outcome: ManagerOutcome,
}

/// A single native owner of the verified canonical identity and route
/// registry. Native composition must retain one central manager; independent
/// external writers are excluded only by a real verified provider's custody.
#[derive(Default)]
pub struct LightingManager {
    scope: Arc<()>,
    identities: IdentityRegistry,
    backends: BackendRegistry,
    slots: BTreeMap<PhysicalKey, Slot>,
    // A provider returning inconsistent identity may still own custody. Keep
    // it and stop every dispatch/acquisition until trusted reconciliation.
    unmatched: Option<GrantedSession>,
    unmatched_cooldown: Cooldown,
    registry_fault: bool,
}

impl LightingManager {
    fn global_check(&self) -> Result<(), ManagerRefusal> {
        if self.registry_fault || self.unmatched.is_some() {
            Err(ManagerRefusal::ReconciliationRequired)
        } else {
            Ok(())
        }
    }

    fn quarantine_keys(&mut self, keys: &BTreeSet<PhysicalKey>) {
        for key in keys {
            if let Some(slot) = self.slots.get_mut(key) {
                slot.quarantine();
            }
        }
    }

    // Evidence that cannot be represented within the bounded registry must
    // never turn into permission. Preserve every existing lease for cleanup.
    fn latch_registry_fault(&mut self) {
        self.registry_fault = true;
        self.scope = Arc::new(());
        for slot in self.slots.values_mut() {
            slot.quarantine();
        }
    }

    fn slot(&mut self, key: &PhysicalKey) -> Result<&mut Slot, ManagerRefusal> {
        if !self.slots.contains_key(key) && self.slots.len() >= MAX_PHYSICAL_SLOTS {
            // No eviction of unresolved custody or cooldown.
            return Err(ManagerRefusal::CapacityExceeded);
        }
        Ok(self.slots.entry(key.clone()).or_default())
    }

    // Recoverable unmatched custody is a write stop, not a reason to lose
    // freshly supplied verified contradictions. Ingest as evidence only,
    // keeping every unique claim stale until independently refreshed after
    // trusted release; any ambiguity stays sticky.
    fn retain_while_unmatched(&mut self, proof: VerifiedAlias) -> Result<(), ManagerRefusal> {
        if let Err(error) = self.identities.register(proof) {
            self.latch_registry_fault();
            return Err(ManagerRefusal::Identity(error));
        }
        self.identities.invalidate_all();
        self.scope = Arc::new(());
        Err(ManagerRefusal::ReconciliationRequired)
    }

    /// Install a native verified alias, not raw discovery or a profile mapping.
    /// Collision is sticky until explicit reviewed rebinding, and quarantines
    /// existing custody through every affected canonical identity.
    pub fn register_verified_alias(&mut self, proof: VerifiedAlias) -> Result<(), ManagerRefusal> {
        if self.unmatched.is_some() && !self.registry_fault {
            return self.retain_while_unmatched(proof);
        }
        self.global_check()?;
        match self.identities.register(proof) {
            Ok(Registration::Verified {
                key,
                capability_changed,
            }) => {
                if capability_changed {
                    self.quarantine_keys(&BTreeSet::from([key]));
                }
                Ok(())
            }
            Ok(Registration::Collision(keys)) => {
                self.quarantine_keys(&keys);
                Err(ManagerRefusal::Identity(IdentityError::Ambiguous))
            }
            Err(error) => {
                // Capacity exhaustion could hide an additional identity
                // collision; fail closed rather than continue untracked.
                self.latch_registry_fault();
                Err(ManagerRefusal::Identity(error))
            }
        }
    }

    /// Explicit independently verified remapping. No active custody may remain
    /// on any old/new affected physical identity. Carry forward the strictest
    /// cooldown and negative conflict state rather than treating an alias
    /// change as new permission to write.
    pub fn rebind_verified_alias(&mut self, proof: VerifiedAlias) -> Result<(), ManagerRefusal> {
        if self.unmatched.is_some() && !self.registry_fault {
            return self.retain_while_unmatched(proof);
        }
        self.global_check()?;
        let key = proof.physical.clone();
        let mut affected = self.identities.affected(&proof.alias);
        affected.insert(key.clone());
        let mut cooldown = Cooldown::Ready;
        let mut conflict = None;
        let mut conflict_epoch = 0;
        if affected.iter().any(|physical| {
            self.slots
                .get(physical)
                .is_some_and(|slot| slot.owner.is_some())
        }) {
            // A busy lease prevents completing the rebind, not ingesting its
            // contradictory/downgraded evidence. The registration path
            // records ambiguity or the changed capability without switching
            // custody, and every affected active lease stays quarantined.
            let recorded = self.register_verified_alias(proof);
            self.quarantine_keys(&affected);
            self.scope = Arc::new(());
            return match recorded {
                Err(ManagerRefusal::Identity(IdentityError::CapacityExceeded)) => recorded,
                _ => Err(ManagerRefusal::ReconciliationRequired),
            };
        }
        for physical in &affected {
            if let Some(slot) = self.slots.get(physical) {
                cooldown = cooldown.stricter(slot.cooldown);
                conflict = ConflictKind::merge(conflict, slot.conflict);
                conflict_epoch = conflict_epoch.max(slot.conflict_epoch);
            }
        }
        if conflict.is_some() {
            let Some(epoch) = conflict_epoch.checked_add(1) else {
                self.latch_registry_fault();
                return Err(ManagerRefusal::CapacityExceeded);
            };
            conflict_epoch = epoch;
        }
        if (cooldown != Cooldown::Ready || conflict.is_some())
            && let Err(error) = self.slot(&key)
        {
            // A verified remapping cannot be represented safely. Do not
            // leave the previous mapping armed after the old cooldown.
            self.latch_registry_fault();
            return Err(error);
        }
        if let Err(error) = self.identities.rebind(proof) {
            self.latch_registry_fault();
            return Err(ManagerRefusal::Identity(error));
        }
        // Every affected conflict challenge predates the explicit identity
        // change, not just the destination challenge. Bump all existing
        // conflicted keys before allowing fresh proof/reconciliation.
        if conflict.is_some() {
            for physical in &affected {
                if let Some(slot) = self.slots.get_mut(physical)
                    && slot.conflict.is_some()
                {
                    slot.conflict_epoch = conflict_epoch;
                }
            }
        }
        if let Some(slot) = self.slots.get_mut(&key) {
            slot.cooldown = slot.cooldown.stricter(cooldown);
            slot.conflict = ConflictKind::merge(slot.conflict, conflict);
            slot.conflict_epoch = slot.conflict_epoch.max(conflict_epoch);
        }
        Ok(())
    }

    /// Negative evidence only. A process observation cannot manufacture a
    /// positive lease; external conflict or lost/unknown ownership prevents
    /// further writes and retains any active session for reconciliation.
    pub fn record_external_conflict(
        &mut self,
        physical: &PhysicalKey,
        conflict: ConflictKind,
    ) -> Result<(), ManagerRefusal> {
        if !self.identities.known(physical) && !self.slots.contains_key(physical) {
            return Err(ManagerRefusal::Identity(IdentityError::Unknown));
        }
        let slot = match self.slot(physical) {
            Ok(slot) => slot,
            Err(error) => {
                // Capacity must not discard negative evidence. With no
                // trustworthy slot for it, stop all acquisition, rebinding
                // and dispatch, retaining existing custody for reconciliation.
                self.latch_registry_fault();
                return Err(error);
            }
        };
        slot.conflict = ConflictKind::merge(slot.conflict, Some(conflict));
        slot.quarantine();
        let Some(epoch) = slot.conflict_epoch.checked_add(1) else {
            self.latch_registry_fault();
            return Err(ManagerRefusal::CapacityExceeded);
        };
        slot.conflict_epoch = epoch;
        Ok(())
    }

    /// Clear negative evidence only through independently verified resolution,
    /// after releasing any old custody. It does not acquire a new lease.
    pub fn resolve_external_conflict(
        &mut self,
        proof: VerifiedConflictResolution,
    ) -> Result<(), ManagerRefusal> {
        self.global_check()?;
        if self.identities.ambiguous(&proof.physical) {
            return Err(ManagerRefusal::Identity(IdentityError::Ambiguous));
        }
        if !self.identities.known(&proof.physical) {
            return Err(ManagerRefusal::Identity(IdentityError::Unknown));
        }
        let Some(slot) = self.slots.get_mut(&proof.physical) else {
            return Err(ManagerRefusal::StaleConflictEvidence);
        };
        if slot.owner.is_some() {
            return Err(ManagerRefusal::ReconciliationRequired);
        }
        if !Arc::ptr_eq(&self.scope, &proof.scope)
            || slot.conflict.is_none()
            || slot.conflict_epoch != proof.conflict_epoch
        {
            return Err(ManagerRefusal::StaleConflictEvidence);
        }
        slot.conflict = None;
        Ok(())
    }

    /// Challenge generation for the trusted verifier, never clearance itself.
    /// Requires no retained custody. A later negative report, identity
    /// rebind or trusted release invalidates prior resolution.
    pub fn conflict_epoch(&self, physical: &PhysicalKey) -> Option<u64> {
        if self.global_check().is_err() {
            return None;
        }
        self.slots
            .get(physical)
            .filter(|slot| slot.owner.is_none())
            .and_then(|slot| slot.conflict.map(|_| slot.conflict_epoch))
    }
    /// Native preference configuration only; changing priority does not
    /// transfer ownership, rewrite an adapter-qualified profile, or dispatch.
    pub fn set_backend_priority(
        &mut self,
        adapter: &AdapterId,
        priority: u16,
    ) -> Result<(), ManagerRefusal> {
        let entry = self
            .backends
            .get_mut(adapter)
            .ok_or(ManagerRefusal::BackendUnavailable)?;
        entry.priority = priority;
        Ok(())
    }

    /// Advisory preference among verified, capability-compatible aliases of
    /// registered backends. Lower number is preferred; ties require explicit
    /// selection. This neither acquires custody nor changes a desired mapping.
    pub fn preferred_alias(
        &self,
        physical: &PhysicalKey,
    ) -> Result<QualifiedDeviceId, ManagerRefusal> {
        self.global_check()?;
        if self.identities.ambiguous(physical) {
            return Err(ManagerRefusal::Identity(IdentityError::Ambiguous));
        }
        if let Some(conflict) = self.slots.get(physical).and_then(|slot| slot.conflict) {
            return Err(ManagerRefusal::ExternalConflict(conflict));
        }
        let mut best: Option<(u16, &QualifiedDeviceId)> = None;
        let mut tied = false;
        for binding in self.identities.candidates(physical) {
            if binding.capabilities.static_color() != StaticColor::Supported {
                continue;
            }
            let Some(priority) = self.backends.priority(binding.alias.adapter()) else {
                continue;
            };
            match best {
                None => best = Some((priority, &binding.alias)),
                Some((old, _)) if priority < old => {
                    best = Some((priority, &binding.alias));
                    tied = false;
                }
                Some((old, _)) if priority == old => tied = true,
                _ => {}
            }
        }
        if tied {
            return Err(ManagerRefusal::AmbiguousPreference);
        }
        best.map(|(_, alias)| alias.clone())
            .ok_or(ManagerRefusal::AuthorityRequired)
    }

    pub fn status(&mut self, physical: &PhysicalKey) -> ManagerStatus {
        if self.global_check().is_err() {
            return ManagerStatus::Quarantined;
        }
        if self.identities.ambiguous(physical) {
            return ManagerStatus::Ambiguous;
        }
        let known = self.identities.known(physical);
        let verified = self.identities.candidates(physical).next().is_some();
        let Some(slot) = self.slots.get_mut(physical) else {
            return if verified {
                ManagerStatus::Idle
            } else if known {
                ManagerStatus::Unverified
            } else {
                ManagerStatus::Unknown
            };
        };
        if let Some(conflict) = slot.conflict {
            return ManagerStatus::ExternalConflict(conflict);
        }
        let Some(owner) = &mut slot.owner else {
            return if verified {
                ManagerStatus::Idle
            } else {
                ManagerStatus::Unverified
            };
        };
        owner.quarantined |= owner.grant.control.state() != SessionState::Owned;
        if owner.quarantined {
            ManagerStatus::Quarantined
        } else {
            ManagerStatus::Owned {
                alias: owner.grant.alias.clone(),
                source: owner.source,
            }
        }
    }
}

#[cfg(test)]
mod tests;
