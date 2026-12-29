use super::*;
use crate::discovery::DeviceCapabilities;
use crate::{DeviceId, Observation};
use backend::{BackendProvider, BackendSession, Entry};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const COLOR: Rgb = Rgb {
    red: 12,
    green: 34,
    blue: 56,
};
const FAST: Duration = Duration::from_millis(100);
const SLOW: Duration = Duration::from_millis(250);
const ACK: BackendEvidence = BackendEvidence::Acknowledged {
    observation: Observation::Unknown,
};

fn key(name: &str) -> PhysicalKey {
    PhysicalKey::parse(name).unwrap()
}
fn id(adapter: &str) -> AdapterId {
    AdapterId::parse(adapter).unwrap()
}
fn alias(adapter: &str, local: &str) -> QualifiedDeviceId {
    QualifiedDeviceId::new(id(adapter), DeviceId::parse(local).unwrap())
}
fn proof(alias: &QualifiedDeviceId, physical: &PhysicalKey, color: StaticColor) -> VerifiedAlias {
    VerifiedAlias {
        alias: alias.clone(),
        physical: physical.clone(),
        capabilities: DeviceCapabilities::without_zones(color),
    }
}
fn register(manager: &mut LightingManager, alias: &QualifiedDeviceId, physical: &PhysicalKey) {
    manager
        .register_verified_alias(proof(alias, physical, StaticColor::Supported))
        .unwrap();
}
fn clear(manager: &LightingManager, physical: &PhysicalKey) -> VerifiedConflictResolution {
    VerifiedConflictResolution {
        physical: physical.clone(),
        conflict_epoch: manager.conflict_epoch(physical).unwrap(),
        scope: manager.scope.clone(),
    }
}
fn refused(reason: ManagerRefusal) -> ManagerOutcome {
    ManagerOutcome::NotDispatched(reason)
}
fn invoked(evidence: BackendEvidence) -> ManagerOutcome {
    ManagerOutcome::BackendInvoked(evidence)
}

struct FixtureState {
    leased: bool,
    state: SessionState,
    outcome: BackendEvidence,
    acquisition: AcquisitionEvidence,
    denial: Option<BackendRefusal>,
    cancel_during_acquire: bool,
    cancel_on_state: Option<Arc<AtomicBool>>,
    wrong_alias: Option<QualifiedDeviceId>,
    wrong_key: Option<PhysicalKey>,
    interval: Duration,
    quiescent: bool,
    acquisitions: usize,
    releases: usize,
    mutations: Vec<(QualifiedDeviceId, Rgb)>,
}

impl FixtureState {
    fn new(interval: Duration) -> Self {
        Self {
            leased: false,
            state: SessionState::Owned,
            outcome: ACK,
            acquisition: AcquisitionEvidence::NoMutation,
            denial: None,
            cancel_during_acquire: false,
            cancel_on_state: None,
            wrong_alias: None,
            wrong_key: None,
            interval,
            quiescent: true,
            acquisitions: 0,
            releases: 0,
            mutations: Vec::new(),
        }
    }
}

#[derive(Clone)]
struct Fixture(Arc<Mutex<FixtureState>>);
impl Fixture {
    fn new(interval: Duration) -> Self {
        Self(Arc::new(Mutex::new(FixtureState::new(interval))))
    }
    fn state(&self) -> std::sync::MutexGuard<'_, FixtureState> {
        self.0.lock().unwrap()
    }
    fn entry(&self, priority: u16) -> Entry {
        Entry {
            priority,
            provider: Box::new(self.clone()),
        }
    }
}
impl BackendProvider for Fixture {
    fn acquire(
        &mut self,
        binding: &VerifiedAlias,
        cancel: &AtomicBool,
        _: Instant,
    ) -> Result<GrantedSession, BackendRefusal> {
        let mut state = self.0.lock().unwrap();
        state.acquisitions += 1;
        if let Some(reason) = state.denial {
            return Err(reason);
        }
        if state.leased {
            return Err(BackendRefusal::AuthorityRequired);
        }
        state.leased = true;
        if state.cancel_during_acquire {
            cancel.store(true, Ordering::Release);
        }
        Ok(GrantedSession {
            alias: state
                .wrong_alias
                .clone()
                .unwrap_or_else(|| binding.alias.clone()),
            physical: state
                .wrong_key
                .clone()
                .unwrap_or_else(|| binding.physical.clone()),
            min_interval: state.interval,
            acquisition: state.acquisition,
            control: Box::new(FixtureLease(self.clone())),
        })
    }
}
struct FixtureLease(Fixture);
impl BackendSession for FixtureLease {
    fn state(&mut self) -> SessionState {
        let mut state = self.0.state();
        if let Some(cancel) = state.cancel_on_state.take() {
            cancel.store(true, Ordering::Release);
        }
        state.state
    }
    fn apply(
        &mut self,
        target: &QualifiedDeviceId,
        color: Rgb,
        cancel: &AtomicBool,
    ) -> BackendEvidence {
        if cancel.load(Ordering::Acquire) {
            return BackendEvidence::NotDispatched(BackendRefusal::Cancelled);
        }
        let mut state = self.0.state();
        assert!(state.leased);
        state.mutations.push((target.clone(), color));
        state.outcome
    }
    fn relinquish_if_quiescent(&mut self) -> bool {
        let mut state = self.0.state();
        state.releases += 1;
        if !state.quiescent {
            return false;
        }
        state.leased = false;
        true
    }
}
// No automatic release on fixture lease Drop; actual backend contract requires
// external durable outstanding-custody records, not this in-memory model.

struct Setup {
    manager: LightingManager,
    first: Fixture,
    second: Fixture,
    a: QualifiedDeviceId,
    b: QualifiedDeviceId,
    physical: PhysicalKey,
    now: Instant,
}
impl Setup {
    fn new() -> Self {
        let first = Fixture::new(SLOW);
        let second = Fixture::new(FAST);
        let mut manager = LightingManager::default();
        manager
            .backends
            .insert_fixture(id("openrgb"), first.entry(0));
        // Synthetic distinct future backend. No SignalRGB/vendor/Dynamic
        // Lighting implementation is supplied by the production build.
        manager
            .backends
            .insert_fixture(id("synthetic-second"), second.entry(10));
        let a = alias("openrgb", "fixture-a");
        let b = alias("synthetic-second", "fixture-b");
        let physical = key("physical-fixture");
        register(&mut manager, &a, &physical);
        register(&mut manager, &b, &physical);
        Self {
            manager,
            first,
            second,
            a,
            b,
            physical,
            now: Instant::now(),
        }
    }
}

fn acquire_at(
    manager: &mut LightingManager,
    alias: &QualifiedDeviceId,
    source: IntentSource,
    now: Instant,
) -> Result<(), ManagerRefusal> {
    manager.acquire_with_clock(alias, source, &AtomicBool::new(false), || now)
}
fn apply_at(
    manager: &mut LightingManager,
    alias: &QualifiedDeviceId,
    source: IntentSource,
    now: Instant,
) -> ManagerOutcome {
    manager
        .apply_with_clock(alias, source, COLOR, &AtomicBool::new(false), || now)
        .outcome
}

mod conflict;
mod identity;
mod ownership;
mod profile;
