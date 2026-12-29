//! Private compiled CFB1 client. No native issuer, transport or process launch.
//! A future reviewed issuer must authenticate its exact peer independently of
//! CFB1 tags, and durably retain custody across process/transport failures.
mod codec;

use super::backend::*;
use super::{PhysicalKey, VerifiedAlias};
use crate::discovery::QualifiedDeviceId;
use crate::{Observation, Rgb};
use codec::{ClientCodec, Command, Evidence, HEADER_BYTES, REPLY_BYTES, Reason, Reply, State};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const BUDGET: Duration = Duration::from_secs(3);

// Only compiled private implementations qualify. The issuer must establish
// durable reservation before returning a peer; only NeverReserved guarantees
// no custody or attempted device work. Epoch and tag correlate an already
// authenticated connection, never constitute authentication themselves.
trait Issuer {
    fn reserve(
        &mut self,
        alias: &VerifiedAlias,
        cancel: &AtomicBool,
        deadline: Instant,
    ) -> ReservationOutcome;
}

// There is deliberately no production issuer yet. A post-reservation launch,
// cancellation or transport-setup failure is not a pre-reservation refusal.
// Return custody even when no authenticated transport can be established.
#[allow(dead_code, reason = "production issuer is deliberately absent")]
enum ReservationOutcome {
    NeverReserved(BackendRefusal),
    Reserved(ReservedPeer),
    Uncertain(UncertainReservation),
}

// No device or wire capabilities are exposed by this retained reservation.
// A future issuer must persist custody independently of this object's lifetime.
// Only separately verified reconciliation may relinquish custody.
trait RetainedCustody {
    fn relinquish_if_independently_reconciled(&mut self) -> bool;
}

struct UncertainReservation {
    alias: QualifiedDeviceId,
    physical: PhysicalKey,
    custody: Box<dyn RetainedCustody>,
}

impl BackendSession for UncertainReservation {
    fn state(&mut self) -> SessionState {
        SessionState::Quarantined
    }

    fn apply(&mut self, _: &QualifiedDeviceId, _: Rgb, _: &AtomicBool) -> BackendEvidence {
        BackendEvidence::NotDispatched(BackendRefusal::ReconciliationRequired)
    }

    fn relinquish_if_quiescent(&mut self) -> bool {
        self.custody.relinquish_if_independently_reconciled()
    }
}

// All calls must be bounded by the supplied deadline (nonblocking for
// current/reconciliation). Retain custody on drop, timeout, malformed reply,
// and process loss; only a separate trusted reconciliation may release it.
trait Peer {
    fn current(&self) -> bool;
    // Persist outstanding custody before any frame (including acquisition).
    fn before_command(&mut self, deadline: Instant) -> bool;
    fn write(&mut self, bytes: &[u8], cancel: &AtomicBool, deadline: Instant) -> Result<usize, ()>;
    fn read(
        &mut self,
        bytes: &mut [u8],
        cancel: &AtomicBool,
        deadline: Instant,
    ) -> Result<usize, ()>;
    // Persist typed evidence; unresolved/uncertain custody must remain held.
    fn record_reply(&mut self, reply: Reply, deadline: Instant) -> bool;
    fn relinquish_if_independently_reconciled(&mut self) -> bool;
}

struct ReservedPeer {
    alias: QualifiedDeviceId,
    physical: PhysicalKey,
    epoch: [u8; 16],
    tag: [u8; 16],
    // Approved minimum applies before any valid acquisition response.
    min_interval: Duration,
    peer: Box<dyn Peer>,
}

#[derive(Default)]
pub(super) struct BrokerProvider {
    issuer: Option<Box<dyn Issuer>>,
}

impl BackendProvider for BrokerProvider {
    fn acquire(
        &mut self,
        binding: &VerifiedAlias,
        cancel: &AtomicBool,
        deadline: Instant,
    ) -> Result<GrantedSession, BackendRefusal> {
        if cancel.load(Ordering::Acquire) || Instant::now() >= deadline {
            return Err(BackendRefusal::Cancelled);
        }
        let issuer = self
            .issuer
            .as_mut()
            .ok_or(BackendRefusal::AuthorityRequired)?;
        let reserved = match issuer.reserve(binding, cancel, deadline) {
            ReservationOutcome::NeverReserved(reason) => return Err(reason),
            ReservationOutcome::Reserved(peer) => peer,
            ReservationOutcome::Uncertain(reservation) => {
                // A failed launch or missing authenticated peer supplies no
                // verified rate bound. Keep custody and block finite handoff
                // even after an independent reconciliation.
                return Ok(GrantedSession {
                    alias: reservation.alias.clone(),
                    physical: reservation.physical.clone(),
                    min_interval: Duration::MAX,
                    acquisition: AcquisitionEvidence::Uncertain,
                    control: Box::new(reservation),
                });
            }
        };
        let mut session = BrokerSession {
            codec: ClientCodec::new(reserved.epoch).ok(),
            peer: reserved.peer,
            alias: reserved.alias.clone(),
            state: SessionState::Quarantined,
            decoded_reply: None,
        };
        let mut interval = reserved.min_interval;
        let mut acquisition = AcquisitionEvidence::Uncertain;
        // A reservation already exists. Every subsequent failure retains
        // the session, even if HELLO or ACQUIRE is refused.
        if reserved.alias == binding.alias
            && reserved.physical == binding.physical
            && interval >= crate::lighting::MIN_STATIC_INTERVAL
            && session.exchange(Command::Hello, cancel, deadline).is_ok()
        {
            let result = session.exchange(Command::Acquire(reserved.tag), cancel, deadline);
            if let Some(reply) = session.decoded_reply {
                if reply.state != State::Disabled {
                    let actual = Duration::from_millis(u64::from(reply.min_interval_ms));
                    // Even loss of the final journal or terminal authority
                    // check cannot erase a stricter, validated rate bound.
                    if result.is_ok()
                        && actual >= interval
                        && reply.state == State::Ready
                        && reply.evidence == Evidence::Initialized
                    {
                        session.state = SessionState::Owned;
                        acquisition = AcquisitionEvidence::Initialized;
                    }
                    interval = interval.max(actual);
                }
            } else {
                // Acquisition may have initialized under a stricter rate
                // than we received. Do not invent a finite safe handoff
                // interval; the central manager retains a blocked cooldown.
                interval = Duration::MAX;
            }
        }
        Ok(GrantedSession {
            alias: reserved.alias.clone(),
            physical: reserved.physical.clone(),
            min_interval: interval,
            acquisition,
            control: Box::new(session),
        })
    }
}

struct BrokerSession {
    codec: Option<ClientCodec>,
    peer: Box<dyn Peer>,
    alias: QualifiedDeviceId,
    state: SessionState,
    decoded_reply: Option<Reply>,
}

fn active(peer: &dyn Peer, cancel: &AtomicBool, deadline: Instant) -> bool {
    peer.current() && !cancel.load(Ordering::Acquire) && Instant::now() < deadline
}

impl BrokerSession {
    fn exchange(
        &mut self,
        command: Command,
        cancel: &AtomicBool,
        deadline: Instant,
    ) -> Result<Reply, ()> {
        self.decoded_reply = None;
        let result = self.exchange_inner(command, cancel, deadline);
        if result.is_err() {
            if let Some(codec) = &mut self.codec {
                codec.invalidate();
            }
            self.state = SessionState::Quarantined;
        }
        result
    }

    fn exchange_inner(
        &mut self,
        command: Command,
        cancel: &AtomicBool,
        deadline: Instant,
    ) -> Result<Reply, ()> {
        let codec = self.codec.as_mut().ok_or(())?;
        if !active(self.peer.as_ref(), cancel, deadline) || !self.peer.before_command(deadline) {
            return Err(());
        }
        let frame = codec.request(command).map_err(|_| ())?;
        let mut sent = 0;
        while sent < frame.len() {
            if !active(self.peer.as_ref(), cancel, deadline) {
                return Err(());
            }
            let n = self.peer.write(&frame[sent..], cancel, deadline)?;
            if n == 0 || n > frame.len() - sent {
                return Err(());
            }
            sent += n;
        }
        let mut response = [0; REPLY_BYTES];
        for (start, end) in [(0, HEADER_BYTES), (HEADER_BYTES, REPLY_BYTES)] {
            let mut cursor = start;
            while cursor < end {
                if !active(self.peer.as_ref(), cancel, deadline) {
                    return Err(());
                }
                let n = self
                    .peer
                    .read(&mut response[cursor..end], cancel, deadline)?;
                if n == 0 || n > end - cursor {
                    return Err(());
                }
                cursor += n;
            }
            if start == 0 {
                codec
                    .check_reply_header(response[..HEADER_BYTES].try_into().unwrap())
                    .map_err(|_| ())?;
            }
        }
        let reply = codec.accept_reply(&response).map_err(|_| ())?;
        self.decoded_reply = Some(reply);
        if !active(self.peer.as_ref(), cancel, deadline)
            || !self.peer.record_reply(reply, deadline)
            || !active(self.peer.as_ref(), cancel, deadline)
        {
            return Err(());
        }
        Ok(reply)
    }
}

impl BackendSession for BrokerSession {
    fn state(&mut self) -> SessionState {
        if !self.peer.current() {
            self.state = SessionState::Quarantined;
        }
        self.state
    }

    fn apply(
        &mut self,
        alias: &QualifiedDeviceId,
        desired: Rgb,
        cancel: &AtomicBool,
    ) -> BackendEvidence {
        if self.state() != SessionState::Owned || alias != &self.alias {
            return BackendEvidence::NotDispatched(BackendRefusal::ReconciliationRequired);
        }
        if cancel.load(Ordering::Acquire) {
            return BackendEvidence::NotDispatched(BackendRefusal::Cancelled);
        }
        let Some(deadline) = Instant::now().checked_add(BUDGET) else {
            return BackendEvidence::NotDispatched(BackendRefusal::Unavailable);
        };
        let Ok(reply) = self.exchange(Command::Status, cancel, deadline) else {
            return BackendEvidence::NotDispatched(BackendRefusal::ReconciliationRequired);
        };
        if reply.state != State::Ready || reply.reason != Reason::Ok {
            self.state = SessionState::Quarantined;
            return BackendEvidence::NotDispatched(BackendRefusal::ReconciliationRequired);
        }
        let command = Command::Apply([desired.red, desired.green, desired.blue]);
        let Ok(reply) = self.exchange(command, cancel, deadline) else {
            // Include partial writes, lost replies and lost custody journal
            // confirmations. Never retry even if local send may have failed.
            return BackendEvidence::Uncertain;
        };
        if reply.state != State::Ready {
            self.state = SessionState::Quarantined;
        }
        match reply.evidence {
            Evidence::Acknowledged => BackendEvidence::Acknowledged {
                observation: Observation::Unknown,
            },
            Evidence::Submitted => BackendEvidence::Submitted,
            Evidence::Rejected => BackendEvidence::Rejected(BackendRejection::Generic),
            Evidence::NoMutation => BackendEvidence::NotDispatched(match reply.reason {
                Reason::RateLimited => BackendRefusal::RateLimited,
                Reason::ColorLimit => BackendRefusal::Limit,
                Reason::Cancelled => BackendRefusal::Cancelled,
                Reason::Unsupported => BackendRefusal::Unsupported,
                _ => BackendRefusal::ReconciliationRequired,
            }),
            _ => BackendEvidence::Uncertain,
        }
    }

    fn relinquish_if_quiescent(&mut self) -> bool {
        // Explicit handback may itself mutate. This slice deliberately has
        // no native lifecycle action, automatic handback, keepalive or
        // release command. A trusted independent proof is required.
        self.state = SessionState::Quarantined;
        self.peer.relinquish_if_independently_reconciled()
    }
}

#[cfg(test)]
mod tests;
