use super::*;
use crate::DeviceId;
use crate::discovery::{AdapterId, QualifiedDeviceId};
use crate::openrgb::{
    ACK, CONTROLLER_DATA, CONTROLLER_LIST, CONTROLLER_SIGNAL_UPDATE, SDK_V6, VERSION,
};
use std::io::{self, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread;

const ID: u32 = 7001;
const LEDS: u16 = 2;
const INTERVAL: Duration = Duration::from_millis(100);
const COLOR: Rgb = Rgb {
    red: 0x12,
    green: 0x34,
    blue: 0x56,
};

fn target(label: &str) -> QualifiedDeviceId {
    QualifiedDeviceId::new(
        AdapterId::parse("openrgb").unwrap(),
        DeviceId::parse(label).unwrap(),
    )
}
fn canonical() -> QualifiedDeviceId {
    target("fixture")
}

fn words(values: &[u32]) -> Vec<u8> {
    values
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect()
}
fn short(buf: &mut Vec<u8>, value: u16) {
    buf.extend_from_slice(&value.to_le_bytes());
}
fn string(buf: &mut Vec<u8>, value: &str) {
    short(buf, value.len() as u16 + 1);
    buf.extend_from_slice(value.as_bytes());
    buf.push(0);
}
fn frame(id: u32, op: u32, payload: &[u8]) -> Vec<u8> {
    [
        b"ORGB".as_slice(),
        &id.to_le_bytes(),
        &op.to_le_bytes(),
        &(payload.len() as u32).to_le_bytes(),
        payload,
    ]
    .concat()
}
fn ack(id: u32, op: u32, status: u32) -> Vec<u8> {
    frame(id, ACK, &words(&[op, status]))
}
fn list_reply(ids: &[u32]) -> Vec<u8> {
    let v = [vec![ids.len() as u32], ids.to_vec()].concat();
    frame(0, CONTROLLER_LIST, &words(&v))
}
fn list(ids: &[u32]) -> Vec<u8> {
    [list_reply(ids), ack(0, CONTROLLER_LIST, 0)].concat()
}
fn led_notice(id: u32, count: u16) -> Vec<u8> {
    let mut payload = words(&[10 + 4 * u32::from(count), 0]);
    short(&mut payload, count);
    payload.extend(std::iter::repeat_n([1, 2, 3, 0], usize::from(count)).flatten());
    frame(id, CONTROLLER_SIGNAL_UPDATE, &payload)
}

struct Spec {
    serial: &'static str,
    flags: u32,
    color_mode: u32,
    brightness: u32,
    controller_flags: u32,
    color_count: u16,
    colors: u32,
    zone_type: u32,
    zone_flags: u32,
    led_count: u16,
    matrix: bool,
}

impl Default for Spec {
    fn default() -> Self {
        Self {
            serial: "synthetic-serial",
            flags: 1 << 5,
            color_mode: 1,
            brightness: 0,
            controller_flags: 1,
            color_count: LEDS,
            colors: 0,
            zone_type: 1,
            zone_flags: 0,
            led_count: LEDS,
            matrix: false,
        }
    }
}

fn descriptor(spec: Spec) -> Vec<u8> {
    let mut out = words(&[0, 3]);
    for value in [
        "Synthetic controller",
        "Fixture vendor",
        "description",
        "v1",
        spec.serial,
        "local fixture",
    ] {
        string(&mut out, value);
    }
    short(&mut out, 1);
    out.extend(words(&[0])); // active mode
    string(&mut out, "Direct");
    out.extend(words(&[
        spec.flags,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        spec.brightness,
        0,
        spec.color_mode,
    ]));
    short(&mut out, 0);
    short(&mut out, 1);
    string(&mut out, "Fixture zone");
    let leds = u32::from(spec.led_count);
    out.extend(words(&[spec.zone_type, leds, leds, leds])); // type, fixed LED count
    if spec.matrix {
        short(&mut out, 16);
        out.extend(words(&[1, 2, 0, 1])); // valid 1x2 map, not an approved shape
    } else {
        short(&mut out, 0);
    }
    short(&mut out, 0); // segments
    out.extend(words(&[spec.zone_flags, u32::MAX])); // no independent zone mode
    short(&mut out, 0);
    string(&mut out, "");
    short(&mut out, spec.led_count);
    for index in 0..spec.led_count {
        string(&mut out, if index == 0 { "A" } else { "B" });
    }
    short(&mut out, spec.color_count);
    for _ in 0..spec.color_count {
        out.extend_from_slice(&spec.colors.to_le_bytes());
    }
    short(&mut out, 0);
    out.extend(words(&[spec.controller_flags]));
    string(&mut out, "");
    out.extend(words(&[3]));
    out.extend_from_slice(b"{}\0");
    let len = out.len() as u32;
    out[..4].copy_from_slice(&len.to_le_bytes());
    out
}

fn negotiation() -> Vec<u8> {
    [frame(0, VERSION, &words(&[SDK_V6])), ack(0, VERSION, 0)].concat()
}

fn proof(spec: Spec, first: bool) -> Vec<u8> {
    let version = if first { negotiation() } else { Vec::new() };
    [
        version,
        list(&[ID]),
        frame(ID, CONTROLLER_DATA, &descriptor(spec)),
        ack(ID, CONTROLLER_DATA, 0),
        list(&[ID]),
    ]
    .concat()
}

fn prefix(first: bool) -> Vec<u8> {
    let version = if first {
        frame(0, VERSION, &words(&[SDK_V6]))
    } else {
        Vec::new()
    };
    [
        version,
        frame(0, CONTROLLER_LIST, &[]),
        frame(ID, CONTROLLER_DATA, &words(&[SDK_V6])),
        frame(0, CONTROLLER_LIST, &[]),
    ]
    .concat()
}

fn mutation(color: Rgb) -> Vec<u8> {
    // Independent packet golden: ID 7001 / opcode 1050 / inner and outer 14
    // byte length, count 2 and two RGBColor values in little endian.
    [
        b"ORGB".as_slice(),
        &[0x59, 0x1b, 0, 0, 0x1a, 4, 0, 0],
        &[14, 0, 0, 0, 14, 0, 0, 0, 2, 0],
        &[
            color.red,
            color.green,
            color.blue,
            0,
            color.red,
            color.green,
            color.blue,
            0,
        ],
    ]
    .concat()
}

#[derive(Clone)]
struct TestClock(Arc<Mutex<Instant>>);
impl TestClock {
    fn new() -> Self {
        Self(Arc::new(Mutex::new(Instant::now())))
    }
    fn now(&self) -> Instant {
        *self.0.lock().unwrap()
    }
    fn advance(&self, duration: Duration) {
        *self.0.lock().unwrap() += duration;
    }
}

#[derive(Default)]
struct Registry {
    owned: bool,
    quiescent: bool,
    revoked: bool,
    deny_reservation: bool,
    deny_accounting: bool,
    reserves: usize,
    returns: usize,
    cooldown: Option<Instant>,
}

// Synthetic provider models cross-owner canonical custody, independent
// quiescence and durable-in-this-fixture cooldown; it is not a real OS or
// external SDK ownership provider. Both aliases resolve to one canonical ID.
#[derive(Clone)]
struct Provider {
    target: QualifiedDeviceId,
    registry: Arc<Mutex<Registry>>,
    clock: TestClock,
}
impl Default for Provider {
    fn default() -> Self {
        Self::for_target(canonical())
    }
}
impl Provider {
    fn for_target(target: QualifiedDeviceId) -> Self {
        Self {
            target,
            registry: Arc::new(Mutex::new(Registry::default())),
            clock: TestClock::new(),
        }
    }

    fn issue<W>(&self, alias: &str, wire: W) -> Option<ApprovedSession<W>> {
        if alias != self.target.local().as_str()
            && alias != format!("{}-alias", self.target.local().as_str())
        {
            return None;
        }
        let mut state = self.registry.lock().unwrap();
        if state.owned {
            return None;
        }
        state.owned = true;
        state.quiescent = true;
        state.revoked = false;
        drop(state);
        Some(ApprovedSession {
            binding: Binding {
                target: self.target.clone(),
                controller_id: ID,
                inventory: BTreeSet::from([ID]),
                descriptor: description::control_descriptor(&descriptor(Spec::default())).unwrap(),
                policy: ApprovedPolicy {
                    min_interval: INTERVAL,
                    max_channel: 128,
                    max_brightness: 8,
                    led_count: LEDS,
                },
            },
            wire,
            custody: Box::new(Lease {
                provider: self.clone(),
            }),
            expires_at: self.clock.now() + Duration::from_secs(30),
            negotiated: false,
            quarantined: false,
        })
    }

    fn trust_quiescent(&self) {
        self.registry.lock().unwrap().quiescent = true;
    }
    fn revoke(&self) {
        self.registry.lock().unwrap().revoked = true;
    }
}
struct Lease {
    provider: Provider,
}
impl ExclusiveCustody for Lease {
    fn valid(&self) -> bool {
        let state = self.provider.registry.lock().unwrap();
        state.owned && !state.revoked
    }
    fn reserve_attempt(&mut self, _: Duration) -> bool {
        let mut state = self.provider.registry.lock().unwrap();
        if !state.owned
            || state.revoked
            || state.deny_reservation
            || state
                .cooldown
                .is_some_and(|until| self.provider.clock.now() < until)
        {
            return false;
        }
        // External ownership persists independently of the connection or ACK.
        state.quiescent = false;
        state.reserves += 1;
        true
    }
    fn note_returned(&mut self, interval: Duration) -> bool {
        let mut state = self.provider.registry.lock().unwrap();
        if state.deny_accounting {
            return false;
        }
        state.returns += 1;
        state.cooldown = self.provider.clock.now().checked_add(interval);
        true
    }
    fn confirm_quiescent_release(&mut self) -> bool {
        let mut state = self.provider.registry.lock().unwrap();
        if !state.owned || !state.quiescent {
            return false;
        }
        state.owned = false;
        true
    }
}
// No Drop release: even after local process/owner is dropped, the simulated
// authority's independent registry retains ownership until trusted evidence.

#[derive(Clone)]
struct Transcript(Arc<Mutex<Vec<u8>>>);
impl Transcript {
    fn bytes(&self) -> Vec<u8> {
        self.0.lock().unwrap().clone()
    }
}
enum Fault {
    Disconnect(usize),
    Cancel(usize, Arc<AtomicBool>),
    Revoke(usize, Provider),
    Advance(usize, TestClock, Duration),
}
struct Script {
    incoming: Vec<u8>,
    read_offset: usize,
    transcript: Transcript,
    fault: Option<Fault>,
}
impl Script {
    fn new(incoming: Vec<u8>) -> (Self, Transcript) {
        let transcript = Transcript(Arc::new(Mutex::new(Vec::new())));
        (
            Self {
                incoming,
                read_offset: 0,
                transcript: transcript.clone(),
                fault: None,
            },
            transcript,
        )
    }
}
impl Wire for Script {
    fn read_chunk(&mut self, data: &mut [u8], wait: Duration) -> io::Result<usize> {
        assert!(wait <= Duration::from_millis(250));
        let n = data
            .len()
            .min(self.incoming.len() - self.read_offset)
            .min(3);
        data[..n].copy_from_slice(&self.incoming[self.read_offset..self.read_offset + n]);
        self.read_offset += n;
        Ok(n)
    }
    fn write_chunk(&mut self, data: &[u8], wait: Duration) -> io::Result<usize> {
        assert!(wait <= Duration::from_millis(250));
        let mut sent = self.transcript.0.lock().unwrap();
        if let Some(Fault::Disconnect(after)) = self.fault
            && sent.len() >= after
        {
            return Err(io::ErrorKind::ConnectionReset.into());
        }
        let n = data.len().min(3);
        sent.extend_from_slice(&data[..n]);
        let total = sent.len();
        if let Some(fault) = &self.fault {
            match fault {
                Fault::Cancel(after, flag) if total >= *after => {
                    flag.store(true, Ordering::Release)
                }
                Fault::Revoke(after, provider) if total >= *after => provider.revoke(),
                Fault::Advance(after, clock, delta) if total >= *after => clock.advance(*delta),
                _ => {}
            }
        }
        Ok(n)
    }
}

fn install(provider: &Provider, script: Script) -> Engine<Script> {
    let mut engine = Engine::default();
    engine
        .install(
            provider.issue("fixture", script).unwrap(),
            provider.clock.now(),
        )
        .unwrap();
    engine
}
fn apply(engine: &mut Engine<Script>, provider: &Provider, cancel: &AtomicBool) -> ControlOutcome {
    engine
        .apply(&canonical(), COLOR, cancel, || provider.clock.now())
        .outcome
}
fn inactive(reason: Refusal) -> ControlOutcome {
    ControlOutcome::NotDispatched(reason)
}
fn acknowledged() -> ControlOutcome {
    ControlOutcome::Acknowledged {
        observation: Observation::Unknown,
    }
}

mod admission;
mod custody;
mod outcomes;
