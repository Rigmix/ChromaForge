use super::{GrantedSession, PhysicalKey};
use crate::discovery::QualifiedDeviceId;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Native-assigned intent source. Manual intent can supersede an existing
/// profile/effect/automation claim on the same lease, not override ownership.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum IntentSource {
    Manual,
    Profile,
    Effect,
    Automation,
}

impl IntentSource {
    fn rank(self) -> u8 {
        match self {
            Self::Manual => 2,
            Self::Profile => 1,
            Self::Effect | Self::Automation => 0,
        }
    }

    pub(super) fn can_preempt(self, other: Self) -> bool {
        self == other || self.rank() > other.rank()
    }
}

/// Negative or uncertainty evidence, not a way to declare a lease "clear".
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConflictKind {
    OwnershipUnknown,
    ExternalWriterDetected,
    AuthorityRevoked,
}

impl ConflictKind {
    fn rank(self) -> u8 {
        match self {
            Self::OwnershipUnknown => 0,
            Self::ExternalWriterDetected => 1,
            Self::AuthorityRevoked => 2,
        }
    }

    pub(super) fn merge(a: Option<Self>, b: Option<Self>) -> Option<Self> {
        match (a, b) {
            (Some(a), Some(b)) => Some(if a.rank() >= b.rank() { a } else { b }),
            (value, None) | (None, value) => value,
        }
    }
}

/// Sealed trusted resolution; absence of a process or a caller's boolean is
/// not authority. There is deliberately no production issuer yet.
///
/// ```compile_fail
/// use chromaforge_core::lighting::manager::VerifiedConflictResolution;
/// let _: VerifiedConflictResolution = Default::default();
/// ```
#[must_use]
pub struct VerifiedConflictResolution {
    pub(super) physical: PhysicalKey,
    pub(super) conflict_epoch: u64,
    pub(super) scope: Arc<()>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ManagerStatus {
    Unknown,
    Unverified,
    Idle,
    Owned {
        alias: QualifiedDeviceId,
        source: IntentSource,
    },
    Ambiguous,
    ExternalConflict(ConflictKind),
    Quarantined,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) enum Cooldown {
    #[default]
    Ready,
    Until(Instant),
    // Overflow or an otherwise unbounded interval is a permanent fail-closed
    // local rate gate, never evicted by rebinding or reacquisition.
    Blocked,
}

impl Cooldown {
    pub(super) fn ready(self, now: Instant) -> bool {
        match self {
            Self::Ready => true,
            Self::Until(until) => now >= until,
            Self::Blocked => false,
        }
    }

    pub(super) fn stricter(self, other: Self) -> Self {
        match (self, other) {
            (Self::Blocked, _) | (_, Self::Blocked) => Self::Blocked,
            (Self::Ready, value) | (value, Self::Ready) => value,
            (Self::Until(a), Self::Until(b)) => Self::Until(a.max(b)),
        }
    }

    pub(super) fn from_attempt(completed: Instant, interval: Duration) -> Self {
        completed
            .checked_add(interval)
            .map_or(Self::Blocked, Self::Until)
    }
}

pub(super) struct Owner {
    pub(super) grant: GrantedSession,
    pub(super) source: IntentSource,
    pub(super) quarantined: bool,
}

#[derive(Default)]
pub(super) struct Slot {
    pub(super) owner: Option<Owner>,
    pub(super) cooldown: Cooldown,
    pub(super) conflict: Option<ConflictKind>,
    pub(super) conflict_epoch: u64,
}

impl Slot {
    pub(super) fn quarantine(&mut self) {
        if let Some(owner) = &mut self.owner {
            owner.quarantined = true;
        }
    }
}
