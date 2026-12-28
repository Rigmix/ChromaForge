//! Disabled-by-default controlled OpenRGB operation boundary.
//!
//! The ordinary read-only adapter cannot mint control authority. A future
//! reviewed ownership provider must attest the canonical target and the same
//! connected SDK transport, and hold exclusive custody across unresolved
//! requests. There is intentionally no stock-OpenRGB or discovery-to-control
//! constructor, no public endpoint/SDK-id input, and no desktop IPC route.

mod wire;

use super::{DiscoveryError, TcpStream, Wire, description};
use crate::discovery::QualifiedDeviceId;
use crate::lighting::MIN_STATIC_INTERVAL;
use crate::{Observation, Rgb};
use std::collections::{BTreeMap, BTreeSet};
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const MAX_RECENT_TARGETS: usize = 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ControlStatus {
    Disabled,
    Owned,
    Quarantined,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Refusal {
    AuthorityRequired,
    AlreadyOwned,
    InvalidBinding,
    WrongTarget,
    ColorLimit,
    Cancelled,
    RateLimited,
    CapacityExceeded,
    ReconciliationRequired,
    CustodyUnavailable,
    Proof(DiscoveryError),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SdkRejection {
    Generic,
    Unsupported,
    NotAllowed,
    InvalidId,
    InvalidData,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ControlOutcome {
    NotDispatched(Refusal),
    /// An attempted write did not establish complete local submission.
    Uncertain,
    /// The local stream accepted the full command, not necessarily the server
    /// or device; no valid terminal acknowledgement was established.
    Submitted,
    Acknowledged {
        observation: Observation,
    },
    /// A reported server error, not proof that physical state is unchanged.
    Rejected(SdkRejection),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ControlResult {
    pub desired: Rgb,
    pub outcome: ControlOutcome,
}

// Not an interface offered to untrusted callers. Implementations must belong
// to a separately reviewed authority provider. In particular reserve_attempt
// must establish fail-closed outstanding-command custody before bytes are sent,
// including across process failure; return accounting cannot release that custody.
// No local SDK flag, process name, socket address or app mutex proves this.
// All callbacks must be nonblocking or independently time-bounded; a future
// provider must fail closed if evidence/accounting cannot be obtained within
// its reviewed budget. In particular valid() is a cheap live lease snapshot,
// not an unbounded external discovery or verification operation.
trait ExclusiveCustody: Send {
    fn valid(&self) -> bool;
    fn reserve_attempt(&mut self, approved_interval: Duration) -> bool;
    fn note_returned(&mut self, approved_interval: Duration) -> bool;
    fn confirm_quiescent_release(&mut self) -> bool;
}

struct ApprovedPolicy {
    min_interval: Duration,
    max_channel: u8,
    max_brightness: u32,
    led_count: u16,
}

struct Binding {
    target: QualifiedDeviceId,
    controller_id: u32,
    inventory: BTreeSet<u32>,
    descriptor: description::ControlDescriptor,
    policy: ApprovedPolicy,
}

impl Binding {
    fn valid(&self) -> bool {
        self.target.adapter().as_str() == "openrgb"
            && self.inventory.contains(&self.controller_id)
            && self.inventory.len() <= super::MAX_CONTROLLERS
            && self.policy.min_interval >= MIN_STATIC_INTERVAL
            && self.policy.led_count > 0
            && self.policy.led_count == self.descriptor.led_count
            && self.descriptor.brightness <= self.policy.max_brightness
    }

    fn permits_color(&self, desired: Rgb) -> bool {
        [desired.red, desired.green, desired.blue]
            .into_iter()
            .all(|channel| channel <= self.policy.max_channel)
    }
}

struct ApprovedSession<W> {
    binding: Binding,
    wire: W,
    custody: Box<dyn ExclusiveCustody>,
    expires_at: Instant,
    negotiated: bool,
    quarantined: bool,
}

/// A non-cloneable capability with no public constructor. Its fields can only
/// be populated by a reviewed provider inside this module; the stock SDK does
/// not provide the necessary authenticated binding and exclusive ownership.
/// A test-owned provider exercises the same compiled control logic.
///
/// Untrusted callers cannot obtain authority through a default constructor:
/// ```compile_fail
/// use chromaforge_core::openrgb::control::VerifiedControlAuthority;
/// let _: VerifiedControlAuthority = Default::default();
/// ```
#[must_use]
pub struct VerifiedControlAuthority(ApprovedSession<TcpStream>);
/// A refused install or relinquish retains the original sealed authority.
/// The debugging representation deliberately contains only the refusal code.
#[must_use]
pub struct AuthorityFailure {
    reason: Refusal,
    authority: Box<VerifiedControlAuthority>,
}

impl AuthorityFailure {
    fn new(reason: Refusal, authority: VerifiedControlAuthority) -> Self {
        Self {
            reason,
            authority: Box::new(authority),
        }
    }

    pub fn reason(&self) -> Refusal {
        self.reason
    }

    /// The caller can retry an eligible install or explicitly seek independent
    /// quiescence. It cannot change the approved target or custody binding.
    pub fn into_authority(self) -> VerifiedControlAuthority {
        *self.authority
    }
}

impl std::fmt::Debug for AuthorityFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("AuthorityFailure")
            .field("reason", &self.reason)
            .finish_non_exhaustive()
    }
}

impl VerifiedControlAuthority {
    /// Relinquish a not-installed or rejected authority only after independent
    /// quiescence confirmation. If refused, return it in a quarantined state
    /// so the caller can seek reconciliation again rather than orphan it.
    pub fn release_if_quiescent(mut self) -> Result<(), AuthorityFailure> {
        self.0.quarantined = true;
        if !self.0.custody.confirm_quiescent_release() {
            return Err(AuthorityFailure::new(Refusal::ReconciliationRequired, self));
        }
        Ok(())
    }
}

/// The production SDK operation facade. It opens no connection by itself and
/// does not accept a generic address or unverified discovery report to arm it.
/// Without a provisioned authority this is disabled and remains inert.
#[derive(Default)]
pub struct OpenRgbControl {
    inner: Engine<TcpStream>,
}

impl OpenRgbControl {
    /// Local custody state, never an assertion of physical support or observation.
    pub fn status(&mut self) -> ControlStatus {
        self.inner.status(Instant::now())
    }

    /// Requires an already-connected, attested, exclusive control session.
    /// No concrete production issuer currently exists. A loopback check is
    /// defense-in-depth and does not attest the peer or external writers.
    /// A refusal returns the sealed authority for explicit custody recovery,
    /// and never replaces an existing installed session.
    pub fn install(
        &mut self,
        mut authority: VerifiedControlAuthority,
    ) -> Result<(), AuthorityFailure> {
        if self.inner.active.is_some() {
            return Err(AuthorityFailure::new(Refusal::AlreadyOwned, authority));
        }
        if !authority.0.wire.peer_addr().is_ok_and(strict_loopback)
            || !authority.0.wire.local_addr().is_ok_and(strict_loopback)
        {
            authority.0.quarantined = true;
            return Err(AuthorityFailure::new(Refusal::InvalidBinding, authority));
        }
        self.inner
            .install(authority.0, Instant::now())
            .map_err(|error| {
                AuthorityFailure::new(error.reason, VerifiedControlAuthority(*error.session))
            })
    }

    pub fn apply_static_color(
        &mut self,
        target: &QualifiedDeviceId,
        desired: Rgb,
        cancelled: &AtomicBool,
    ) -> ControlResult {
        self.inner.apply(target, desired, cancelled, Instant::now)
    }

    /// Never retries or compensates a command. An unresolved lease is kept
    /// quarantined unless the trusted provider independently confirms that it
    /// can safely be relinquished. A new command requires a fresh authority
    /// after a successful release. Neither ACK nor socket closure is proof.
    pub fn release_if_quiescent(&mut self) -> Result<(), Refusal> {
        self.inner.release_if_quiescent()
    }
}

fn strict_loopback(address: SocketAddr) -> bool {
    match address {
        SocketAddr::V4(address) => address.ip() == &Ipv4Addr::LOCALHOST && address.port() != 0,
        SocketAddr::V6(address) => {
            address.ip() == &Ipv6Addr::LOCALHOST
                && address.scope_id() == 0
                && address.flowinfo() == 0
                && address.port() != 0
        }
    }
}

// One session per owner is stronger than one in-process writer per selected
// target. Cross-owner/process and external-writer exclusion belongs to the
// canonical exclusive custody provider, not to this local object. Retain the
// cooldown across safe release/reacquisition inside this owner.
struct Engine<W> {
    active: Option<ApprovedSession<W>>,
    cooldowns: BTreeMap<QualifiedDeviceId, Option<Instant>>,
}

impl<W> Default for Engine<W> {
    fn default() -> Self {
        Self {
            active: None,
            cooldowns: BTreeMap::new(),
        }
    }
}

struct RejectedSession<W> {
    reason: Refusal,
    session: Box<ApprovedSession<W>>,
}

impl<W> RejectedSession<W> {
    fn new(reason: Refusal, session: ApprovedSession<W>) -> Self {
        Self {
            reason,
            session: Box::new(session),
        }
    }
}

impl<W> std::fmt::Debug for RejectedSession<W> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("RejectedSession")
            .field("reason", &self.reason)
            .finish_non_exhaustive()
    }
}
impl<W: Wire> Engine<W> {
    fn status(&mut self, now: Instant) -> ControlStatus {
        let Some(active) = &mut self.active else {
            return ControlStatus::Disabled;
        };
        // Latch revocation/expiry: even a later positive validity report cannot
        // implicitly restore a compromised session.
        active.quarantined |= now >= active.expires_at || !active.custody.valid();
        if active.quarantined {
            ControlStatus::Quarantined
        } else {
            ControlStatus::Owned
        }
    }

    fn install(
        &mut self,
        mut session: ApprovedSession<W>,
        now: Instant,
    ) -> Result<(), RejectedSession<W>> {
        if self.active.is_some() {
            return Err(RejectedSession::new(Refusal::AlreadyOwned, session));
        }
        if !session.binding.valid() || session.quarantined || session.negotiated {
            session.quarantined = true;
            return Err(RejectedSession::new(Refusal::InvalidBinding, session));
        }
        if now >= session.expires_at || !session.custody.valid() {
            session.quarantined = true;
            return Err(RejectedSession::new(Refusal::CustodyUnavailable, session));
        }
        self.active = Some(session);
        Ok(())
    }

    fn release_if_quiescent(&mut self) -> Result<(), Refusal> {
        let Some(active) = &mut self.active else {
            return Ok(());
        };
        // Block additional writes even if the request to relinquish fails.
        active.quarantined = true;
        if !active.custody.confirm_quiescent_release() {
            return Err(Refusal::ReconciliationRequired);
        }
        self.active = None;
        Ok(())
    }

    fn apply(
        &mut self,
        target: &QualifiedDeviceId,
        desired: Rgb,
        cancelled: &AtomicBool,
        mut clock: impl FnMut() -> Instant,
    ) -> ControlResult {
        let refuse = |reason| ControlResult {
            desired,
            outcome: ControlOutcome::NotDispatched(reason),
        };
        if cancelled.load(Ordering::Acquire) {
            return refuse(Refusal::Cancelled);
        }
        let Some(active) = &mut self.active else {
            return refuse(Refusal::AuthorityRequired);
        };
        if active.quarantined {
            return refuse(Refusal::ReconciliationRequired);
        }
        if &active.binding.target != target {
            return refuse(Refusal::WrongTarget);
        }
        let start = clock();
        if start >= active.expires_at || !active.custody.valid() {
            active.quarantined = true;
            return refuse(Refusal::CustodyUnavailable);
        }
        if !active.binding.permits_color(desired) {
            return refuse(Refusal::ColorLimit);
        }
        self.cooldowns
            .retain(|_, until| until.is_none_or(|until| start < until));
        if self.cooldowns.contains_key(target) {
            return refuse(Refusal::RateLimited);
        }
        if self.cooldowns.len() >= MAX_RECENT_TARGETS {
            return refuse(Refusal::CapacityExceeded);
        }

        let interval = active.binding.policy.min_interval;
        let result = wire::execute(active, desired, cancelled, start, &mut clock);
        if result.reserved {
            // Charge every reserved attempt, including uncertainty/rejection.
            // None preserves a fail-closed cooldown on an Instant overflow.
            let completed = clock().max(start);
            self.cooldowns
                .insert(target.clone(), completed.checked_add(interval));
            if !active.custody.note_returned(interval) {
                active.quarantined = true;
            }
        }
        active.quarantined |=
            result.quarantine || !active.custody.valid() || clock() >= active.expires_at;
        ControlResult {
            desired,
            outcome: result.outcome,
        }
    }
}

#[cfg(test)]
mod tests;
