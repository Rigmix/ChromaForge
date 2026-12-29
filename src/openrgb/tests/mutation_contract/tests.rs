use super::*;
use std::cell::Cell;
use std::net::TcpListener;
use std::thread;

const COLOR: Rgb = Rgb {
    red: 0x12,
    green: 0x34,
    blue: 0x56,
};

fn proof(description: &[u8]) -> Vec<u8> {
    [
        negotiation(),
        listing(&[FIXTURE_ID]),
        frame(FIXTURE_ID, CONTROLLER_DATA, description),
        acknowledgement(FIXTURE_ID, CONTROLLER_DATA, 0),
        listing(&[FIXTURE_ID]),
    ]
    .concat()
}

fn led_notice(id: u32, count: u16) -> Vec<u8> {
    let mut payload = words(&[10 + 4 * u32::from(count), 0]);
    short(&mut payload, count);
    payload.extend(std::iter::repeat_n([0x12, 0x34, 0x56, 0], usize::from(count)).flatten());
    frame(id, CONTROLLER_SIGNAL_UPDATE, &payload)
}

// All notices are interleaved before complete proof ACKs, so this catches
// a parser that consumes/discards a bad event and still sends the mutation.
fn proof_with_notice(notice: &[u8]) -> Vec<u8> {
    [
        negotiation(),
        listing(&[FIXTURE_ID]),
        frame(FIXTURE_ID, CONTROLLER_DATA, &writable_fixture()),
        notice.to_vec(),
        acknowledgement(FIXTURE_ID, CONTROLLER_DATA, 0),
        list_reply(&[FIXTURE_ID]),
        notice.to_vec(),
        acknowledgement(0, CONTROLLER_LIST, 0),
    ]
    .concat()
}

fn prefix() -> Vec<u8> {
    [
        frame(0, VERSION, &words(&[SDK_V6])),
        frame(0, CONTROLLER_LIST, &[]),
        frame(FIXTURE_ID, CONTROLLER_DATA, &words(&[SDK_V6])),
        frame(0, CONTROLLER_LIST, &[]),
    ]
    .concat()
}

fn mutation_bytes() -> Vec<u8> {
    // Independent golden fixture: 16-byte header, 14-byte data block
    // (inner length, 2 colors, r/g/b/zero for each color).
    [
        b"ORGB".as_slice(),
        &[0x59, 0x1b, 0, 0], // 7001
        &[0x1a, 0x04, 0, 0], // 1050
        &[14, 0, 0, 0, 14, 0, 0, 0, 2, 0],
        &[0x12, 0x34, 0x56, 0, 0x12, 0x34, 0x56, 0],
    ]
    .concat()
}

fn run_probe(wire: &mut impl Wire, cancelled: &AtomicBool) -> Outcome {
    let now = Instant::now();
    probe(wire, now + TOTAL_TIME, || now, cancelled, COLOR)
}

#[test]
fn exact_frame_matching_ack_and_led_event_never_prove_observation() {
    assert_eq!(update_frame(COLOR), mutation_bytes());
    let signal = frame(
        FIXTURE_ID,
        CONTROLLER_SIGNAL_UPDATE,
        &[
            0x12, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0x12, 0x34, 0x56, 0, 0x12, 0x34, 0x56, 0,
        ],
    );
    let mut wire = Fixture::new(
        [
            proof(&writable_fixture()),
            signal,
            acknowledgement(FIXTURE_ID, UPDATE_LEDS, 0),
        ]
        .concat(),
    );
    assert_eq!(
        run_probe(&mut wire, &AtomicBool::new(false)),
        Outcome::Acknowledged(Observation::Unknown)
    );
    assert_eq!(wire.sent, [prefix(), mutation_bytes()].concat());
    assert!(wire.last_wait.unwrap() <= QUIET_CHUNK);
}

#[test]
fn distinct_status_codes_are_reported_without_replay() {
    for status in 1..=5 {
        let mut wire = Fixture::new(
            [
                proof(&writable_fixture()),
                acknowledgement(FIXTURE_ID, UPDATE_LEDS, status),
            ]
            .concat(),
        );
        assert_eq!(
            run_probe(&mut wire, &AtomicBool::new(false)),
            Outcome::Rejected(status)
        );
        assert_eq!(wire.sent, [prefix(), mutation_bytes()].concat());
    }
}

#[test]
fn absent_malformed_mismatched_unknown_and_inventory_acks_are_submission_only() {
    let mut oversized = frame(FIXTURE_ID, ACK, &[]);
    oversized[12..16].copy_from_slice(&((MAX_FRAME + 1) as u32).to_le_bytes());
    for tail in [
        vec![],
        vec![0x4f, 0x52, 0x47],
        acknowledgement(FIXTURE_ID + 1, UPDATE_LEDS, 0),
        acknowledgement(FIXTURE_ID, CONTROLLER_DATA, 0),
        acknowledgement(FIXTURE_ID, UPDATE_LEDS, 6),
        frame(0, DEVICE_LIST_UPDATED, &[]),
        frame(FIXTURE_ID, CONTROLLER_SIGNAL_UPDATE, &[0; 8]),
        frame(FIXTURE_ID + 1, CONTROLLER_SIGNAL_UPDATE, &[0; 8]),
        oversized,
    ] {
        let mut wire = Fixture::new([proof(&writable_fixture()), tail].concat());
        assert_eq!(
            run_probe(&mut wire, &AtomicBool::new(false)),
            Outcome::Submitted
        );
        assert_eq!(wire.sent, [prefix(), mutation_bytes()].concat());
    }
    let mut timed_out = Fixture::new(proof(&writable_fixture()));
    timed_out.terminal = Some(io::ErrorKind::TimedOut);
    assert_eq!(
        run_probe(&mut timed_out, &AtomicBool::new(false)),
        Outcome::Submitted
    );
}

#[test]
fn incompatible_led_notices_fail_closed_during_proof_and_after_submission() {
    // All these notices are structurally valid, but fail the fixture-specific
    // identity or count constraint. A later otherwise-correct ACK is present.
    for notice in [
        led_notice(FIXTURE_ID + 1, FIXTURE_LEDS),
        led_notice(FIXTURE_ID, 0),
        led_notice(FIXTURE_ID, 1),
        led_notice(FIXTURE_ID, 3),
    ] {
        let mut preflight = Fixture::new(
            [
                proof_with_notice(&notice),
                acknowledgement(FIXTURE_ID, UPDATE_LEDS, 0),
            ]
            .concat(),
        );
        assert_eq!(
            run_probe(&mut preflight, &AtomicBool::new(false)),
            Outcome::PreflightFailed(DiscoveryError::InventoryChanged)
        );
        assert!(prefix().starts_with(&preflight.sent));
        assert!(preflight.sent.len() < prefix().len());
        // Also place the notice only before the final list ACK, after correct
        // earlier descriptor proof.
        let mut final_list = proof(&writable_fixture());
        let final_ack = acknowledgement(0, CONTROLLER_LIST, 0);
        final_list.truncate(final_list.len() - final_ack.len());
        final_list.extend_from_slice(&notice);
        final_list.extend(final_ack);
        final_list.extend(acknowledgement(FIXTURE_ID, UPDATE_LEDS, 0));
        let mut preflight = Fixture::new(final_list);
        assert_eq!(
            run_probe(&mut preflight, &AtomicBool::new(false)),
            Outcome::PreflightFailed(DiscoveryError::InventoryChanged)
        );
        assert_eq!(preflight.sent, prefix());

        let mut submitted = Fixture::new(
            [
                proof(&writable_fixture()),
                notice,
                acknowledgement(FIXTURE_ID, UPDATE_LEDS, 0),
            ]
            .concat(),
        );
        assert_eq!(
            run_probe(&mut submitted, &AtomicBool::new(false)),
            Outcome::Submitted
        );
        assert_eq!(submitted.sent, [prefix(), mutation_bytes()].concat());
    }
}

#[test]
fn matching_led_notices_during_proof_and_after_submission_remain_nonobservational() {
    let notice = led_notice(FIXTURE_ID, FIXTURE_LEDS);
    let mut wire = Fixture::new(
        [
            proof_with_notice(&notice),
            notice,
            acknowledgement(FIXTURE_ID, UPDATE_LEDS, 0),
        ]
        .concat(),
    );
    assert_eq!(
        run_probe(&mut wire, &AtomicBool::new(false)),
        Outcome::Acknowledged(Observation::Unknown)
    );
    assert_eq!(wire.sent, [prefix(), mutation_bytes()].concat());
}

#[test]
fn fixture_only_proof_and_fresh_inventory_fail_closed_before_mutation() {
    for input in [
        [negotiation(), listing(&[FIXTURE_ID, FIXTURE_ID + 1])].concat(),
        proof(&complete_description()),
        [
            negotiation(),
            listing(&[FIXTURE_ID]),
            frame(FIXTURE_ID, CONTROLLER_DATA, &writable_fixture()),
            acknowledgement(FIXTURE_ID, CONTROLLER_DATA, 0),
            listing(&[]),
        ]
        .concat(),
        [
            frame(0, VERSION, &words(&[5])),
            acknowledgement(0, VERSION, 0),
        ]
        .concat(),
    ] {
        let mut wire = Fixture::new(input);
        assert!(matches!(
            run_probe(&mut wire, &AtomicBool::new(false)),
            Outcome::PreflightFailed(_)
        ));
        assert!(prefix().starts_with(&wire.sent));
    }
}

struct Fault<'a> {
    fixture: Fixture,
    cancel: &'a AtomicBool,
    stop_after: usize,
    fault: FaultKind<'a>,
}

enum FaultKind<'a> {
    Cancel,
    Disconnect,
    Expire(&'a Cell<Instant>, Instant),
}

impl Wire for Fault<'_> {
    fn read_chunk(&mut self, data: &mut [u8], wait: Duration) -> io::Result<usize> {
        self.fixture.read_chunk(data, wait)
    }
    fn write_chunk(&mut self, data: &[u8], wait: Duration) -> io::Result<usize> {
        if self.fixture.sent.len() >= self.stop_after && matches!(self.fault, FaultKind::Disconnect)
        {
            return Err(io::ErrorKind::ConnectionReset.into());
        }
        let count = self.fixture.write_chunk(data, wait)?;
        if self.fixture.sent.len() >= self.stop_after {
            match self.fault {
                FaultKind::Cancel => self.cancel.store(true, Ordering::Release),
                FaultKind::Expire(clock, expiry) => clock.set(expiry),
                FaultKind::Disconnect => {}
            }
        }
        Ok(count)
    }
}

#[test]
fn cancellation_before_mutation_and_during_partial_write_never_replay() {
    let cancel = AtomicBool::new(true);
    let mut no_bytes = Fixture::new(proof(&writable_fixture()));
    assert_eq!(
        run_probe(&mut no_bytes, &cancel),
        Outcome::CancelledBeforeWrite
    );
    assert!(no_bytes.sent.is_empty());

    for (after, expected) in [
        (0, Outcome::CancelledBeforeWrite),
        (3, Outcome::Unknown),
        (mutation_bytes().len(), Outcome::Submitted),
    ] {
        cancel.store(false, Ordering::Release);
        let mut wire = Fault {
            fixture: Fixture::new(proof(&writable_fixture())),
            cancel: &cancel,
            stop_after: prefix().len() + after,
            fault: FaultKind::Cancel,
        };
        assert_eq!(run_probe(&mut wire, &cancel), expected);
        assert_eq!(
            wire.fixture.sent,
            [prefix(), mutation_bytes()[..after].to_vec()].concat()
        );
    }
}

#[test]
fn partial_disconnect_and_monotonic_expiry_stop_without_second_write() {
    let cancel = AtomicBool::new(false);
    let start = Instant::now();
    let deadline = start + TOTAL_TIME;
    let clock = Cell::new(start);
    for fault in [FaultKind::Disconnect, FaultKind::Expire(&clock, deadline)] {
        clock.set(start);
        let mut wire = Fault {
            fixture: Fixture::new(proof(&writable_fixture())),
            cancel: &cancel,
            stop_after: prefix().len() + 3,
            fault,
        };
        assert_eq!(
            probe(&mut wire, deadline, || clock.get(), &cancel, COLOR),
            Outcome::Unknown
        );
        assert_eq!(
            wire.fixture.sent,
            [prefix(), mutation_bytes()[..3].to_vec()].concat()
        );
    }
}

#[test]
fn own_ephemeral_loopback_peer_receives_only_one_volatile_command() {
    // The listener is constructed here, never a caller-supplied endpoint or
    // OpenRGB's configured port. Verify both ends before sending any bytes.
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let mut client =
        TcpStream::connect_timeout(&listener.local_addr().unwrap(), CONNECT_TIME).unwrap();
    let (mut peer, address) = listener.accept().unwrap();
    assert_eq!(address, client.local_addr().unwrap());
    assert_eq!(peer.local_addr().unwrap(), client.peer_addr().unwrap());
    peer.set_read_timeout(Some(TOTAL_TIME)).unwrap();
    peer.set_write_timeout(Some(TOTAL_TIME)).unwrap();

    let server = thread::spawn(move || {
        let checks = [
            (frame(0, VERSION, &words(&[SDK_V6])), negotiation()),
            (frame(0, CONTROLLER_LIST, &[]), listing(&[FIXTURE_ID])),
            (
                frame(FIXTURE_ID, CONTROLLER_DATA, &words(&[SDK_V6])),
                [
                    frame(FIXTURE_ID, CONTROLLER_DATA, &writable_fixture()),
                    acknowledgement(FIXTURE_ID, CONTROLLER_DATA, 0),
                ]
                .concat(),
            ),
            (frame(0, CONTROLLER_LIST, &[]), listing(&[FIXTURE_ID])),
            (
                mutation_bytes(),
                acknowledgement(FIXTURE_ID, UPDATE_LEDS, 0),
            ),
        ];
        for (request, response) in checks {
            let mut received = vec![0; request.len()];
            peer.read_exact(&mut received).unwrap();
            assert_eq!(received, request);
            peer.write_all(&response).unwrap();
        }
        let mut extra = [0];
        assert_eq!(peer.read(&mut extra).unwrap(), 0);
    });
    let outcome = probe(
        &mut client,
        Instant::now() + TOTAL_TIME,
        Instant::now,
        &AtomicBool::new(false),
        COLOR,
    );
    drop(client);
    server.join().unwrap();
    assert_eq!(outcome, Outcome::Acknowledged(Observation::Unknown));
}

#[test]
fn full_submission_after_deadline_and_notification_flood_remain_unacknowledged() {
    let cancel = AtomicBool::new(false);
    let start = Instant::now();
    let deadline = start + TOTAL_TIME;
    let clock = Cell::new(start);
    let mut wire = Fault {
        fixture: Fixture::new(proof(&writable_fixture())),
        cancel: &cancel,
        stop_after: prefix().len() + mutation_bytes().len(),
        fault: FaultKind::Expire(&clock, deadline),
    };
    assert_eq!(
        probe(&mut wire, deadline, || clock.get(), &cancel, COLOR),
        Outcome::Submitted
    );
    assert_eq!(wire.fixture.sent, [prefix(), mutation_bytes()].concat());

    let notice = led_notice(FIXTURE_ID, FIXTURE_LEDS);
    let mut incoming = proof(&writable_fixture());
    for _ in 0..MAX_FRAMES {
        incoming.extend_from_slice(&notice);
    }
    incoming.extend(acknowledgement(FIXTURE_ID, UPDATE_LEDS, 0));
    let mut wire = Fixture::new(incoming);
    assert_eq!(run_probe(&mut wire, &cancel), Outcome::Submitted);
    assert_eq!(wire.sent, [prefix(), mutation_bytes()].concat());
}
