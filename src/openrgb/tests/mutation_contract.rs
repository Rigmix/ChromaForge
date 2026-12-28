//! One-shot synthetic OpenRGB v6 mutation contract.
//!
//! This module exists only inside the test build. The peer is an in-memory wire
//! or our own ephemeral loopback listener. There is deliberately no production
//! constructor, capability promotion, or path to an installed OpenRGB process.

use super::*;
use crate::{Observation, Rgb};
use std::sync::atomic::{AtomicBool, Ordering};

const FIXTURE_ID: u32 = 7001;
const FIXTURE_LEDS: u16 = 2;
const UPDATE_LEDS: u32 = 1050;
// A conservative synthetic quiet-chunk budget, not a physical update rate.
const QUIET_CHUNK: Duration = Duration::from_millis(250);

#[derive(Debug, Eq, PartialEq)]
enum Outcome {
    PreflightFailed(DiscoveryError),
    CancelledBeforeWrite,
    // At least one mutation write was attempted, but completion is unknown.
    Unknown,
    // The local stream accepted the entire frame; no matching terminal ACK.
    Submitted,
    Acknowledged(Observation),
    // Server reports failure. This does not prove that state is unchanged.
    Rejected(u32),
}

struct Cancellable<'a, W> {
    inner: &'a mut W,
    cancelled: &'a AtomicBool,
}

impl<W: Wire> Wire for Cancellable<'_, W> {
    fn read_chunk(&mut self, data: &mut [u8], wait: Duration) -> io::Result<usize> {
        if self.cancelled.load(Ordering::Acquire) {
            return Err(io::ErrorKind::ConnectionAborted.into());
        }
        self.inner.read_chunk(data, wait.min(QUIET_CHUNK))
    }

    fn write_chunk(&mut self, data: &[u8], wait: Duration) -> io::Result<usize> {
        if self.cancelled.load(Ordering::Acquire) {
            return Err(io::ErrorKind::ConnectionAborted.into());
        }
        self.inner.write_chunk(data, wait.min(QUIET_CHUNK))
    }
}

// Exact synthetic controller description, with a selected per-LED mode and
// two LED/color entries. Production discovery still reports Unknown support.
fn writable_fixture() -> Vec<u8> {
    let mut buf = words(&[0, 3]);
    for value in [
        "Synthetic controller",
        "ChromaForge fixture",
        "",
        "",
        "",
        "",
    ] {
        string(&mut buf, value);
    }
    short(&mut buf, 1);
    buf.extend(words(&[0])); // active mode
    string(&mut buf, "Direct");
    // release_1.1 RGBControllerInterface.h: per-LED flag is bit 5,
    // and selected per-LED colour mode is 1 (last v6 mode field).
    buf.extend(words(&[1 << 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]));
    short(&mut buf, 0); // mode-specific colors
    short(&mut buf, 1); // zone
    string(&mut buf, "Fixture zone");
    buf.extend(words(&[1, 2, 2, 2]));
    short(&mut buf, 0); // matrix
    short(&mut buf, 0); // segments
    buf.extend(words(&[0, u32::MAX])); // flags, no independent active zone mode
    short(&mut buf, 0); // zone modes
    string(&mut buf, "");
    short(&mut buf, FIXTURE_LEDS);
    string(&mut buf, "A");
    string(&mut buf, "B");
    short(&mut buf, FIXTURE_LEDS);
    buf.extend(words(&[0, 0]));
    short(&mut buf, 0); // alternate LED names
    buf.extend(words(&[0])); // flags
    string(&mut buf, "");
    buf.extend(words(&[3]));
    buf.extend_from_slice(b"{}\0");
    let len = buf.len() as u32;
    buf[..4].copy_from_slice(&len.to_le_bytes());
    buf
}

fn verify_fixture<W: Wire, C: FnMut() -> Instant>(
    session: &mut Session<'_, W, C>,
) -> Result<(), DiscoveryError> {
    session.request(Request::Version)?;
    let ids = controller_ids(&session.request(Request::List)?)?;
    if ids != BTreeSet::from([FIXTURE_ID]) {
        return Err(DiscoveryError::InventoryChanged);
    }
    let payload = session.request(Request::Controller(FIXTURE_ID))?;
    description::parse(&payload)?;
    if payload != writable_fixture() {
        return Err(DiscoveryError::Rejected);
    }
    if controller_ids(&session.request(Request::List)?)? != ids {
        return Err(DiscoveryError::InventoryChanged);
    }
    Ok(())
}

fn update_frame(color: Rgb) -> Vec<u8> {
    let mut payload = words(&[6 + 4 * u32::from(FIXTURE_LEDS)]);
    short(&mut payload, FIXTURE_LEDS);
    for _ in 0..FIXTURE_LEDS {
        // RGBColor uses r in bits 0..7, g in 8..15, b in 16..23.
        payload.extend_from_slice(&[color.red, color.green, color.blue, 0]);
    }
    frame(FIXTURE_ID, UPDATE_LEDS, &payload)
}

/// Execute a single operation using the same scoped connection as all proof.
/// No reconnect, automatic retry, mode change, save or replay is present.
fn probe<W: Wire, C: FnMut() -> Instant>(
    wire: &mut W,
    deadline: Instant,
    now: C,
    cancelled: &AtomicBool,
    color: Rgb,
) -> Outcome {
    let mut guarded = Cancellable {
        inner: wire,
        cancelled,
    };
    let mut session = Session {
        wire: &mut guarded,
        now,
        deadline,
        response_bytes: 0,
        frames: 0,
    };
    if cancelled.load(Ordering::Acquire) {
        return Outcome::CancelledBeforeWrite;
    }
    if let Err(error) = verify_fixture(&mut session) {
        return if cancelled.load(Ordering::Acquire) {
            Outcome::CancelledBeforeWrite
        } else {
            Outcome::PreflightFailed(error)
        };
    }
    if cancelled.load(Ordering::Acquire) {
        return Outcome::CancelledBeforeWrite;
    }
    let bytes = update_frame(color);
    let mut sent = 0;
    while sent < bytes.len() {
        let wait = match session.remaining() {
            Ok(wait) => wait,
            Err(error) if sent == 0 => return Outcome::PreflightFailed(error),
            Err(_) => return Outcome::Unknown,
        };
        if cancelled.load(Ordering::Acquire) {
            return if sent == 0 {
                Outcome::CancelledBeforeWrite
            } else {
                Outcome::Unknown
            };
        }
        // Never replay a mutation on error, including interruption.
        match session.wire.write_chunk(&bytes[sent..], wait) {
            Ok(count) if count > 0 && count <= bytes.len() - sent => sent += count,
            _ => return Outcome::Unknown,
        }
    }
    // A full local write is submission only, even when the deadline has
    // expired or cancellation has arrived since the final chunk.
    loop {
        if cancelled.load(Ordering::Acquire) {
            return Outcome::Submitted;
        }
        let Ok(reply) = session.frame() else {
            return Outcome::Submitted;
        };
        if reply.id == FIXTURE_ID && reply.opcode == CONTROLLER_SIGNAL_UPDATE {
            // A well-formed LED-only notification is a server-side event, not
            // independent physical feedback. Metadata changes stop this probe.
            if description::signal_update(&reply.payload).is_ok() {
                continue;
            }
            return Outcome::Submitted;
        }
        if reply.id != FIXTURE_ID || reply.opcode != ACK || reply.payload.len() != 8 {
            return Outcome::Submitted;
        }
        if as_u32(&reply.payload[..4]) != Ok(UPDATE_LEDS) {
            return Outcome::Submitted;
        }
        return match as_u32(&reply.payload[4..]) {
            Ok(0) => Outcome::Acknowledged(Observation::Unknown),
            Ok(status @ 1..=5) => Outcome::Rejected(status),
            _ => Outcome::Submitted,
        };
    }
}

mod tests;
