//! Bounded synchronous static-colour dispatch for a single owned adapter.
//!
//! This policy is exercised against simulated and fake adapters only. Discovery
//! reports are capability evidence, not permission to control a physical device.

pub mod manager;

use crate::discovery::{
    AdapterId, ConnectionState, DeviceCatalog, DiscoveryFailure, DiscoveryPort, QualifiedDeviceId,
    StaticColor,
};
use crate::{AdapterOutcome, LightingAdapter, Rgb};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Application baseline for this mock-verified policy, not a hardware safety rating.
/// A future device adapter must use its own independently approved, stricter limits.
pub const MIN_STATIC_INTERVAL: Duration = Duration::from_millis(100);
const MAX_RECENT_TARGETS: usize = 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct InvalidInterval;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NotDispatched {
    Cancelled,
    WrongAdapter,
    UnknownTarget,
    NotConnected(ConnectionState),
    UnknownCapability,
    UnsupportedCapability,
    RateLimited,
    CapacityExceeded,
}

/// An adapter invocation is not evidence that bytes reached a device.
/// Only its explicit result may establish submission or acknowledgement, and
/// observation remains distinct (currently simulated or unknown).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DispatchOutcome {
    NotDispatched(NotDispatched),
    AdapterInvoked(AdapterOutcome),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct OperationResult {
    pub desired: Rgb,
    pub outcome: DispatchOutcome,
}

/// Sole application owner of one adapter namespace: exclusive `&mut self`
/// serializes all its operations, a stronger local rule than one writer per
/// device. Composition must create exactly one owner for each namespace;
/// separate owners/processes or competing external writers are not coordinated.
/// No pending queue, sleeping, automatic retry, or rollback is provided.
pub struct BoundedLighting<A> {
    adapter: A,
    namespace: AdapterId,
    catalog: DeviceCatalog,
    min_interval: Duration,
    last_attempts: BTreeMap<QualifiedDeviceId, Instant>,
}

impl<A: DiscoveryPort + LightingAdapter> BoundedLighting<A> {
    pub fn new(adapter: A, min_interval: Duration) -> Result<Self, InvalidInterval> {
        if min_interval < MIN_STATIC_INTERVAL {
            return Err(InvalidInterval);
        }
        Ok(Self {
            namespace: adapter.adapter_id(),
            adapter,
            catalog: DeviceCatalog::default(),
            min_interval,
            last_attempts: BTreeMap::new(),
        })
    }

    pub fn catalog(&self) -> &DeviceCatalog {
        &self.catalog
    }

    /// First discovery and each explicit refresh use the owned adapter.
    /// Failed refreshes invalidate its current capability evidence.
    pub fn refresh(&mut self) -> Result<(), DiscoveryFailure> {
        if self.adapter.adapter_id() != self.namespace {
            self.catalog.mark_unconfirmed(&self.namespace);
            return Err(DiscoveryFailure::InvalidReport);
        }
        self.catalog.refresh(&mut self.adapter)
    }

    /// An owner-reported disconnect invalidates evidence without replaying commands.
    pub fn mark_disconnected(&mut self) {
        self.catalog.mark_disconnected(&self.namespace);
    }

    pub fn mark_reconnecting(&mut self) {
        self.catalog.mark_reconnecting(&self.namespace);
    }

    /// Check cancellation before dispatch. The existing synchronous adapter
    /// port has no in-flight cancellation guarantee: a cancellation racing
    /// with dispatch may be too late. Report the adapter's actual outcome.
    pub fn apply_static_color(
        &mut self,
        target: &QualifiedDeviceId,
        desired: Rgb,
        cancelled: &AtomicBool,
    ) -> OperationResult {
        // Sample monotonic time only within the application, not from IPC/input.
        self.apply_with_clock(target, desired, cancelled, Instant::now)
    }

    #[cfg(test)]
    fn apply_at(
        &mut self,
        target: &QualifiedDeviceId,
        desired: Rgb,
        cancelled: &AtomicBool,
        now: Instant,
    ) -> OperationResult {
        self.apply_with_clock(target, desired, cancelled, || now)
    }

    fn apply_with_clock(
        &mut self,
        target: &QualifiedDeviceId,
        desired: Rgb,
        cancelled: &AtomicBool,
        mut clock: impl FnMut() -> Instant,
    ) -> OperationResult {
        let refused = |reason| OperationResult {
            desired,
            outcome: DispatchOutcome::NotDispatched(reason),
        };
        if cancelled.load(Ordering::Acquire) {
            return refused(NotDispatched::Cancelled);
        }
        if target.adapter() != &self.namespace {
            return refused(NotDispatched::WrongAdapter);
        }
        if self.adapter.adapter_id() != self.namespace {
            self.catalog.mark_unconfirmed(&self.namespace);
            return refused(NotDispatched::WrongAdapter);
        }
        let Some(device) = self.catalog.get(target) else {
            return refused(NotDispatched::UnknownTarget);
        };
        if device.state() != ConnectionState::Connected {
            return refused(NotDispatched::NotConnected(device.state()));
        }
        match device.last_capabilities().static_color() {
            StaticColor::Unknown => return refused(NotDispatched::UnknownCapability),
            StaticColor::Unsupported => return refused(NotDispatched::UnsupportedCapability),
            StaticColor::Supported => {}
        }

        // Never evict an active cooldown to make space. A disconnected/reappearing
        // identity retains its rate limit while the interval is active.
        let now = clock();
        self.last_attempts.retain(|_, attempted| {
            now.checked_duration_since(*attempted)
                .is_none_or(|elapsed| elapsed < self.min_interval)
        });
        if self.last_attempts.contains_key(target) {
            return refused(NotDispatched::RateLimited);
        }
        if self.last_attempts.len() >= MAX_RECENT_TARGETS {
            return refused(NotDispatched::CapacityExceeded);
        }
        if cancelled.load(Ordering::Acquire) {
            return refused(NotDispatched::Cancelled);
        }

        // Charge every attempted operation, even an uncertain or rejected one.
        // Start the full cooldown at completion, so a slow adapter cannot consume
        // the interval while it is still processing the dispatched command.
        self.last_attempts.insert(target.clone(), now);
        let outcome = self.adapter.apply_static_color(target.local(), desired);
        self.last_attempts.insert(target.clone(), clock().max(now));
        if !matches!(outcome, AdapterOutcome::Acknowledged { .. }) {
            // Require a fresh capability snapshot before another explicit command.
            // A refresh is not proof of colour or permission to replay the old request.
            self.catalog.mark_unconfirmed(&self.namespace);
        }
        OperationResult {
            desired,
            outcome: DispatchOutcome::AdapterInvoked(outcome),
        }
    }
}

#[cfg(test)]
mod tests;
