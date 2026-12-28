//! One bounded, explicitly requested operation on the attested SDK session.

use super::*;
use crate::openrgb::{
    ACK, CONTROLLER_SIGNAL_UPDATE, HEADER_BYTES, NoticePolicy, Request, Session, TOTAL_TIME,
    as_u32, controller_ids,
};
use std::io;

const UPDATE_LEDS: u32 = 1050;
// Quiet I/O chunk bound for cooperative cancellation, not a physical rate.
const QUIET_CHUNK: Duration = Duration::from_millis(250);

pub(super) struct Attempt {
    pub outcome: ControlOutcome,
    pub reserved: bool,
    pub quarantine: bool,
}

impl Attempt {
    fn before(reason: Refusal, quarantine: bool) -> Self {
        Self {
            outcome: ControlOutcome::NotDispatched(reason),
            reserved: false,
            quarantine,
        }
    }

    fn after(outcome: ControlOutcome, quarantine: bool) -> Self {
        Self {
            outcome,
            reserved: true,
            quarantine,
        }
    }
}

struct Guarded<'a, W> {
    wire: &'a mut W,
    custody: &'a mut dyn ExclusiveCustody,
    cancelled: &'a AtomicBool,
}

impl<W: Wire> Wire for Guarded<'_, W> {
    fn read_chunk(&mut self, data: &mut [u8], wait: Duration) -> io::Result<usize> {
        if self.cancelled.load(Ordering::Acquire) || !self.custody.valid() {
            return Err(io::ErrorKind::ConnectionAborted.into());
        }
        self.wire.read_chunk(data, wait.min(QUIET_CHUNK))
    }

    fn write_chunk(&mut self, data: &[u8], wait: Duration) -> io::Result<usize> {
        if self.cancelled.load(Ordering::Acquire) || !self.custody.valid() {
            return Err(io::ErrorKind::ConnectionAborted.into());
        }
        self.wire.write_chunk(data, wait.min(QUIET_CHUNK))
    }
}

fn prove<W: Wire, C: FnMut() -> Instant>(
    session: &mut Session<'_, W, C>,
    binding: &Binding,
    negotiated: &mut bool,
    policy: NoticePolicy,
) -> Result<(), DiscoveryError> {
    if !*negotiated {
        session.request_with_policy(Request::Version, policy)?;
        *negotiated = true;
    }
    let ids = controller_ids(&session.request_with_policy(Request::List, policy)?)?;
    if ids != binding.inventory {
        return Err(DiscoveryError::InventoryChanged);
    }
    let bytes = session.request_with_policy(Request::Controller(binding.controller_id), policy)?;
    if description::control_descriptor(&bytes)? != binding.descriptor {
        return Err(DiscoveryError::InventoryChanged);
    }
    if controller_ids(&session.request_with_policy(Request::List, policy)?)? != ids {
        return Err(DiscoveryError::InventoryChanged);
    }
    Ok(())
}

fn update_frame(controller: u32, count: u16, desired: Rgb) -> Vec<u8> {
    // Count is an exact approved, validated descriptor fact capped at 1024.
    let payload_len = 6 + 4 * u32::from(count);
    let mut bytes = Vec::with_capacity(HEADER_BYTES + payload_len as usize);
    bytes.extend_from_slice(b"ORGB");
    bytes.extend_from_slice(&controller.to_le_bytes());
    bytes.extend_from_slice(&UPDATE_LEDS.to_le_bytes());
    bytes.extend_from_slice(&payload_len.to_le_bytes());
    bytes.extend_from_slice(&payload_len.to_le_bytes());
    bytes.extend_from_slice(&count.to_le_bytes());
    for _ in 0..count {
        bytes.extend_from_slice(&[desired.red, desired.green, desired.blue, 0]);
    }
    bytes
}

pub(super) fn execute<W: Wire, C: FnMut() -> Instant>(
    active: &mut ApprovedSession<W>,
    desired: Rgb,
    cancelled: &AtomicBool,
    start: Instant,
    now: C,
) -> Attempt {
    let policy = NoticePolicy::Controlled {
        controller_id: active.binding.controller_id,
        led_count: active.binding.policy.led_count,
    };
    let deadline = start
        .checked_add(TOTAL_TIME)
        .map_or(active.expires_at, |total| total.min(active.expires_at));
    let mut guarded = Guarded {
        wire: &mut active.wire,
        custody: active.custody.as_mut(),
        cancelled,
    };
    let mut session = Session {
        wire: &mut guarded,
        now,
        deadline,
        response_bytes: 0,
        frames: 0,
    };
    if let Err(error) = prove(
        &mut session,
        &active.binding,
        &mut active.negotiated,
        policy,
    ) {
        // Framing may no longer be aligned even if only proof was in flight.
        let reason = if cancelled.load(Ordering::Acquire) {
            Refusal::Cancelled
        } else if !session.wire.custody.valid() {
            Refusal::CustodyUnavailable
        } else {
            Refusal::Proof(error)
        };
        return Attempt::before(reason, true);
    }
    if cancelled.load(Ordering::Acquire) {
        return Attempt::before(Refusal::Cancelled, false);
    }
    if !session.wire.custody.valid() || session.remaining().is_err() {
        return Attempt::before(Refusal::CustodyUnavailable, true);
    }
    let bytes = update_frame(
        active.binding.controller_id,
        active.binding.policy.led_count,
        desired,
    );
    // The custody provider records an outstanding operation before any write.
    // It must independently enforce its cross-owner interval/lease, and retain
    // exclusion even if this process cannot report the result after reservation.
    if !session
        .wire
        .custody
        .reserve_attempt(active.binding.policy.min_interval)
    {
        return Attempt::before(Refusal::CustodyUnavailable, true);
    }
    let mut sent = 0;
    while sent < bytes.len() {
        let Ok(wait) = session.remaining() else {
            return if sent == 0 {
                Attempt::after(
                    ControlOutcome::NotDispatched(Refusal::CustodyUnavailable),
                    true,
                )
            } else {
                Attempt::after(ControlOutcome::Uncertain, true)
            };
        };
        if cancelled.load(Ordering::Acquire) || !session.wire.custody.valid() {
            let refusal = if cancelled.load(Ordering::Acquire) {
                Refusal::Cancelled
            } else {
                Refusal::CustodyUnavailable
            };
            return if sent == 0 {
                Attempt::after(ControlOutcome::NotDispatched(refusal), true)
            } else {
                Attempt::after(ControlOutcome::Uncertain, true)
            };
        }
        // Never replay a mutation on error, including interruption.
        match session.wire.write_chunk(&bytes[sent..], wait) {
            Ok(count) if count > 0 && count <= bytes.len() - sent => sent += count,
            _ => return Attempt::after(ControlOutcome::Uncertain, true),
        }
    }
    loop {
        if cancelled.load(Ordering::Acquire) || !session.wire.custody.valid() {
            return Attempt::after(ControlOutcome::Submitted, true);
        }
        let Ok(reply) = session.frame() else {
            return Attempt::after(ControlOutcome::Submitted, true);
        };
        if reply.opcode == CONTROLLER_SIGNAL_UPDATE {
            if policy.signal(&reply).is_ok() {
                continue;
            }
            return Attempt::after(ControlOutcome::Submitted, true);
        }
        if reply.id != active.binding.controller_id
            || reply.opcode != ACK
            || reply.payload.len() != 8
            || as_u32(&reply.payload[..4]) != Ok(UPDATE_LEDS)
        {
            return Attempt::after(ControlOutcome::Submitted, true);
        }
        // ACKs are evidence of server response, never separate physical readback.
        // Even status 0 may precede the asynchronous hardware update.
        let rejected = match as_u32(&reply.payload[4..]) {
            Ok(0) => {
                return Attempt::after(
                    ControlOutcome::Acknowledged {
                        observation: Observation::Unknown,
                    },
                    false,
                );
            }
            Ok(1) => SdkRejection::Generic,
            Ok(2) => SdkRejection::Unsupported,
            Ok(3) => SdkRejection::NotAllowed,
            Ok(4) => SdkRejection::InvalidId,
            Ok(5) => SdkRejection::InvalidData,
            _ => return Attempt::after(ControlOutcome::Submitted, true),
        };
        return Attempt::after(ControlOutcome::Rejected(rejected), true);
    }
}
