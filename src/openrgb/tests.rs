use super::*;

struct Fixture {
    incoming: Vec<u8>,
    read_offset: usize,
    sent: Vec<u8>,
    terminal: Option<io::ErrorKind>,
    chunk: usize,
    last_wait: Option<Duration>,
}

impl Fixture {
    fn new(incoming: Vec<u8>) -> Self {
        Self {
            incoming,
            read_offset: 0,
            sent: Vec::new(),
            terminal: None,
            chunk: 3,
            last_wait: None,
        }
    }
}

impl Wire for Fixture {
    fn read_chunk(&mut self, data: &mut [u8], wait: Duration) -> io::Result<usize> {
        self.last_wait = Some(wait);
        let remain = &self.incoming[self.read_offset..];
        if remain.is_empty()
            && let Some(kind) = self.terminal
        {
            return Err(kind.into());
        }
        let count = data.len().min(remain.len()).min(self.chunk);
        data[..count].copy_from_slice(&remain[..count]);
        self.read_offset += count;
        Ok(count)
    }

    fn write_chunk(&mut self, data: &[u8], wait: Duration) -> io::Result<usize> {
        self.last_wait = Some(wait);
        let count = data.len().min(self.chunk);
        self.sent.extend_from_slice(&data[..count]);
        Ok(count)
    }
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

fn words(values: &[u32]) -> Vec<u8> {
    values
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect()
}

fn acknowledgement(id: u32, of: u32, status: u32) -> Vec<u8> {
    frame(id, 10, &words(&[of, status]))
}

fn list_reply(ids: &[u32]) -> Vec<u8> {
    let list = [vec![ids.len() as u32], ids.to_vec()].concat();
    frame(0, 0, &words(&list))
}

fn listing(ids: &[u32]) -> Vec<u8> {
    [list_reply(ids), acknowledgement(0, 0, 0)].concat()
}

fn short(buf: &mut Vec<u8>, value: u16) {
    buf.extend_from_slice(&value.to_le_bytes());
}

fn string(buf: &mut Vec<u8>, value: &str) {
    short(buf, value.len() as u16 + 1);
    buf.extend_from_slice(value.as_bytes());
    buf.push(0);
}

fn fixture_mode(buf: &mut Vec<u8>) {
    string(buf, "Direct");
    buf.extend(words(&[0; 11]));
    short(buf, 1);
    buf.extend(words(&[1]));
}

fn fixture_matrix(buf: &mut Vec<u8>) {
    short(buf, 16);
    buf.extend(words(&[1, 2, 0, 1]));
}

fn complete_description() -> Vec<u8> {
    let mut buf = words(&[0, 3]); // total size placeholder and reported controller type
    for value in [
        "Fixture controller",
        "Fixture vendor",
        "not projected",
        "v1",
        "private serial sentinel",
        "private location sentinel",
    ] {
        string(&mut buf, value);
    }
    short(&mut buf, 1); // modes
    buf.extend(words(&[0])); // active mode
    fixture_mode(&mut buf);

    short(&mut buf, 1); // zones
    string(&mut buf, "Zone");
    buf.extend(words(&[2, 1, 4, 2]));
    fixture_matrix(&mut buf);
    short(&mut buf, 1); // segments
    string(&mut buf, "Segment");
    buf.extend(words(&[2, 0, 2]));
    fixture_matrix(&mut buf);
    buf.extend(words(&[0])); // segment flags
    buf.extend(words(&[0, 0])); // zone flags and active mode
    short(&mut buf, 1); // zone modes
    fixture_mode(&mut buf);
    string(&mut buf, "Internal zone display");

    short(&mut buf, 2); // LEDs
    string(&mut buf, "A");
    string(&mut buf, "B");
    short(&mut buf, 2); // colors
    buf.extend(words(&[0, 0]));
    short(&mut buf, 1); // alternate LED names
    string(&mut buf, "Internal LED display");
    buf.extend(words(&[0])); // controller flags
    string(&mut buf, "Internal controller display");
    buf.extend(words(&[3]));
    buf.extend_from_slice(b"{}\0");
    let len = buf.len() as u32;
    buf[..4].copy_from_slice(&len.to_le_bytes());
    buf
}

fn negotiation() -> Vec<u8> {
    [
        frame(0, 40, &words(&[6])),
        frame(0, 51, b"private server name sentinel\0"),
        acknowledgement(0, 40, 0),
    ]
    .concat()
}

fn success(server_id: u32) -> Vec<u8> {
    [
        negotiation(),
        listing(&[server_id]),
        frame(server_id, 1, &complete_description()),
        acknowledgement(server_id, 1, 0),
        listing(&[server_id]),
    ]
    .concat()
}

fn run(wire: &mut Fixture) -> Result<OpenRgbSnapshot, DiscoveryError> {
    let now = Instant::now();
    snapshot(wire, now + TOTAL_TIME, || now)
}

#[test]
fn explicit_opt_in_accepts_only_numeric_loopback_and_never_opens_by_default() {
    assert_eq!(
        OpenRgbAdapter::default().discover().unwrap_err(),
        DiscoveryError::Disabled
    );
    for address in [
        "0.0.0.0:6742",
        "192.0.2.1:6742",
        "127.0.0.1:0",
        "[::]:6742",
        "[::1%1]:6742",
    ] {
        assert!(matches!(
            OpenRgbAdapter::opt_in(address.parse().unwrap()),
            Err(DiscoveryError::InvalidEndpoint)
        ));
    }
    for address in ["127.0.0.1:6742", "[::1]:6742"] {
        let mut adapter = OpenRgbAdapter::opt_in(address.parse().unwrap()).unwrap();
        assert!(adapter.endpoint.is_some());
        adapter.disable();
        assert_eq!(adapter.discover().unwrap_err(), DiscoveryError::Disabled);
    }
}

#[test]
fn v6_discovery_interleaves_notification_and_ack_and_writes_only_three_read_commands() {
    let mut wire = Fixture::new(success(7001));
    let observed = run(&mut wire).unwrap();
    let controller = &observed.controllers()[0];
    assert_eq!(controller.name(), "Fixture controller");
    assert_eq!(controller.vendor(), "Fixture vendor");
    assert_eq!(controller.reported_zone_count(), 1);
    assert_eq!(controller.static_color(), StaticColor::Unknown);
    assert!(!format!("{observed:?}").contains("private"));
    assert_eq!(
        wire.sent,
        [
            frame(0, 40, &words(&[6])),
            frame(0, 0, &[]),
            frame(7001, 1, &words(&[6])),
            frame(0, 0, &[]),
        ]
        .concat()
    );
    let mut fresh_socket = Fixture::new(success(7001));
    let fresh = run(&mut fresh_socket).unwrap();
    assert_ne!(controller.id(), fresh.controllers()[0].id());
    assert_eq!(controller.id(), &controller.id().clone());
}

#[test]
fn permits_bounded_header_payload_fragmentation_even_if_name_follows_version_ack() {
    let bytes = [
        frame(0, 40, &words(&[6])),
        acknowledgement(0, 40, 0),
        frame(0, 51, b"Optional server name\0"),
        listing(&[]),
        listing(&[]),
    ]
    .concat();
    let mut fixture = Fixture::new(bytes);
    fixture.chunk = 1;
    assert!(run(&mut fixture).unwrap().controllers().is_empty());
}

#[test]
fn rejects_both_legacy_and_unverified_future_versions_without_follow_on_requests() {
    for version in [0, 5, 7] {
        let mut wire = Fixture::new(frame(0, 40, &words(&[version])));
        assert_eq!(
            run(&mut wire).unwrap_err(),
            DiscoveryError::UnsupportedVersion(version)
        );
        assert_eq!(wire.sent, frame(0, 40, &words(&[6])));
    }
}

#[test]
fn rejects_bad_magic_unmatched_ids_and_mismatched_ack() {
    let mut bad = frame(0, 40, &words(&[6]));
    bad[0] = b'X';
    for incoming in [
        bad,
        frame(7, 40, &words(&[6])),
        [frame(0, 40, &words(&[6])), acknowledgement(0, 1, 0)].concat(),
        [
            negotiation(),
            listing(&[7]),
            frame(8, 1, &complete_description()),
        ]
        .concat(),
    ] {
        assert_eq!(
            run(&mut Fixture::new(incoming)).unwrap_err(),
            DiscoveryError::MalformedResponse
        );
    }
    let rejected = [negotiation(), listing(&[7]), acknowledgement(7, 1, 4)].concat();
    assert_eq!(
        run(&mut Fixture::new(rejected)).unwrap_err(),
        DiscoveryError::Rejected
    );
}

#[test]
fn bounds_headers_controller_count_and_total_before_reading_declared_bodies() {
    let mut too_big = frame(0, 40, &[]);
    too_big[12..16].copy_from_slice(&((MAX_FRAME + 1) as u32).to_le_bytes());
    let mut wire = Fixture::new(too_big);
    assert_eq!(run(&mut wire).unwrap_err(), DiscoveryError::LimitExceeded);
    assert_eq!(wire.read_offset, HEADER_BYTES);

    let over_limit: Vec<_> = (0..65).collect();
    let too_many = [negotiation(), listing(&over_limit)].concat();
    assert_eq!(
        run(&mut Fixture::new(too_many)).unwrap_err(),
        DiscoveryError::LimitExceeded
    );

    let start = Instant::now();
    let mut header_only = Fixture::new(frame(0, 40, &words(&[6])));
    let mut session = Session {
        wire: &mut header_only,
        now: || start,
        deadline: start + TOTAL_TIME,
        response_bytes: MAX_RESPONSE - HEADER_BYTES - 3,
        frames: 0,
    };
    assert!(matches!(
        session.frame(),
        Err(DiscoveryError::LimitExceeded)
    ));
    assert_eq!(header_only.read_offset, HEADER_BYTES);
}

#[test]
fn rejects_duplicate_ids_truncated_or_overlong_descriptions_without_partial_snapshot() {
    let duplicate = [negotiation(), listing(&[4, 4])].concat();
    assert_eq!(
        run(&mut Fixture::new(duplicate)).unwrap_err(),
        DiscoveryError::MalformedResponse
    );

    let mut missing_terminator = complete_description();
    let last = missing_terminator.len() - 1;
    missing_terminator[last] = b'x';
    let mut cut_fields = complete_description();
    cut_fields.truncate(20);
    let len = cut_fields.len() as u32;
    cut_fields[..4].copy_from_slice(&len.to_le_bytes());
    let mut trailing = complete_description();
    trailing.push(0);
    let len = trailing.len() as u32;
    trailing[..4].copy_from_slice(&len.to_le_bytes());
    for bytes in [missing_terminator, cut_fields, trailing] {
        let stream = [
            negotiation(),
            listing(&[9]),
            frame(9, 1, &bytes),
            acknowledgement(9, 1, 0),
        ]
        .concat();
        assert_eq!(
            run(&mut Fixture::new(stream)).unwrap_err(),
            DiscoveryError::MalformedResponse
        );
    }
}

#[test]
fn hotplug_or_changed_final_list_rejects_inventory_instead_of_returning_partial_data() {
    let hotplug = [negotiation(), listing(&[9]), frame(0, 100, &[])].concat();
    assert_eq!(
        run(&mut Fixture::new(hotplug)).unwrap_err(),
        DiscoveryError::InventoryChanged
    );
    let changed = [
        negotiation(),
        listing(&[9]),
        frame(9, 1, &complete_description()),
        acknowledgement(9, 1, 0),
        listing(&[7, 9]),
    ]
    .concat();
    assert_eq!(
        run(&mut Fixture::new(changed)).unwrap_err(),
        DiscoveryError::InventoryChanged
    );
}

#[test]
fn timeout_disconnect_and_absent_service_are_distinct_and_slow_drip_cannot_extend_deadline() {
    assert_eq!(
        connect_error(io::ErrorKind::ConnectionRefused.into()),
        DiscoveryError::Unavailable
    );
    assert_eq!(
        connect_error(io::ErrorKind::TimedOut.into()),
        DiscoveryError::Timeout
    );
    let mut socket_timeout = Fixture::new(b"OR".to_vec());
    socket_timeout.terminal = Some(io::ErrorKind::TimedOut);
    assert_eq!(
        run(&mut socket_timeout).unwrap_err(),
        DiscoveryError::Timeout
    );
    assert_eq!(
        run(&mut Fixture::new(b"OR".to_vec())).unwrap_err(),
        DiscoveryError::Disconnected
    );

    let start = Instant::now();
    let mut wire = Fixture::new(success(51));
    let mut tick = 0;
    let result = snapshot(&mut wire, start + Duration::from_millis(95), || {
        let current = start + Duration::from_millis(tick);
        tick += 4;
        current
    });
    assert_eq!(result.unwrap_err(), DiscoveryError::Timeout);
    assert!(wire.read_offset > 0);
    assert!(wire.last_wait.unwrap() < Duration::from_millis(95));
}

fn controller_signal(id: u32, reason: u32, detail: &[u8]) -> Vec<u8> {
    let mut payload = words(&[(8 + detail.len()) as u32, reason]);
    payload.extend_from_slice(detail);
    frame(id, 1150, &payload)
}

fn profile_list_notice() -> Vec<u8> {
    let mut payload = words(&[0]);
    short(&mut payload, 1);
    string(&mut payload, "private profile name");
    let len = payload.len() as u32;
    payload[..4].copy_from_slice(&len.to_le_bytes());
    frame(0, 160, &payload)
}

#[test]
fn list_body_requires_its_own_ack_before_any_follow_on_request() {
    let unacknowledged = [negotiation(), list_reply(&[])].concat();
    let mut wire = Fixture::new(unacknowledged);
    assert_eq!(run(&mut wire).unwrap_err(), DiscoveryError::Disconnected);
    assert_eq!(
        wire.sent,
        [frame(0, 40, &words(&[6])), frame(0, 0, &[])].concat()
    );
}

#[test]
fn ignores_well_formed_color_and_profile_notices_without_writes_or_private_output() {
    let mut colors = vec![2, 0];
    colors.extend(words(&[0x01_0203, 0x04_0506]));
    let feed = [
        negotiation(),
        list_reply(&[17]),
        controller_signal(17, 0, &colors),
        acknowledgement(0, 0, 0),
        profile_list_notice(),
        frame(17, 1, &complete_description()),
        controller_signal(17, 0, &[0, 0]),
        acknowledgement(17, 1, 0),
        acknowledgement(0, 0, 0),
        profile_list_notice(),
        list_reply(&[17]),
    ]
    .concat();
    let mut wire = Fixture::new(feed);
    wire.chunk = 2;
    let observed = run(&mut wire).unwrap();
    assert_eq!(observed.controllers().len(), 1);
    assert!(!format!("{observed:?}").contains("private"));
    assert_eq!(
        wire.sent,
        [
            frame(0, 40, &words(&[6])),
            frame(0, 0, &[]),
            frame(17, 1, &words(&[6])),
            frame(0, 0, &[]),
        ]
        .concat()
    );
}

#[test]
fn metadata_signal_invalidates_inventory_and_malformed_or_unknown_signal_fails_closed() {
    let controller = complete_description();
    for reason in [1, 7, 10] {
        let wire = [
            negotiation(),
            listing(&[17]),
            controller_signal(17, reason, &controller[4..]),
        ]
        .concat();
        assert_eq!(
            run(&mut Fixture::new(wire)).unwrap_err(),
            DiscoveryError::InventoryChanged
        );
    }

    let mut truncated_color_vector = vec![2, 0];
    truncated_color_vector.extend(words(&[1]));
    for notice in [
        controller_signal(17, 0, &truncated_color_vector),
        controller_signal(17, 3, &[0, 0, 0, 0]),
        controller_signal(17, 11, &[]),
        frame(0, 160, &words(&[4])),
    ] {
        let wire = [negotiation(), listing(&[17]), notice].concat();
        assert_eq!(
            run(&mut Fixture::new(wire)).unwrap_err(),
            DiscoveryError::MalformedResponse
        );
    }
}

#[test]
fn accepts_bounded_server_renames_during_discovery_without_exposing_names() {
    let feed = [
        negotiation(),
        frame(0, 51, b"private new server name\0"),
        listing(&[17]),
        frame(0, 51, b"private updated server name\0"),
        frame(17, 1, &complete_description()),
        acknowledgement(17, 1, 0),
        list_reply(&[17]),
        frame(0, 51, b"private third name\0"),
        acknowledgement(0, 0, 0),
    ]
    .concat();
    let mut wire = Fixture::new(feed);
    wire.chunk = 2;
    let observed = run(&mut wire).unwrap();
    assert_eq!(observed.controllers().len(), 1);
    assert!(!format!("{observed:?}").contains("private"));
    assert_eq!(
        wire.sent,
        [
            frame(0, 40, &words(&[6])),
            frame(0, 0, &[]),
            frame(17, 1, &words(&[6])),
            frame(0, 0, &[]),
        ]
        .concat()
    );
    let invalid = [negotiation(), frame(0, 51, b"no terminator")].concat();
    assert_eq!(
        run(&mut Fixture::new(invalid)).unwrap_err(),
        DiscoveryError::MalformedResponse
    );
}

fn progress_description() -> Vec<u8> {
    let mut payload = words(&[0, 41]);
    string(&mut payload, "private detection status");
    let len = payload.len() as u32;
    payload[..4].copy_from_slice(&len.to_le_bytes());
    payload
}

#[test]
fn validates_detection_progress_shape_before_invalidating_inventory() {
    let valid = progress_description();
    let active = [negotiation(), listing(&[17]), frame(0, 102, &valid)].concat();
    assert_eq!(
        run(&mut Fixture::new(active)).unwrap_err(),
        DiscoveryError::InventoryChanged
    );

    let mut wrong_total = valid.clone();
    wrong_total[..4].copy_from_slice(&0u32.to_le_bytes());
    let mut wrong_string_length = valid.clone();
    wrong_string_length[8..10].copy_from_slice(&u16::MAX.to_le_bytes());
    let mut missing_nul = valid.clone();
    *missing_nul.last_mut().unwrap() = b'x';
    let mut trailing = valid;
    trailing.push(0);
    let len = trailing.len() as u32;
    trailing[..4].copy_from_slice(&len.to_le_bytes());

    for payload in [wrong_total, wrong_string_length, missing_nul, trailing] {
        let wire = [negotiation(), listing(&[17]), frame(0, 102, &payload)].concat();
        assert_eq!(
            run(&mut Fixture::new(wire)).unwrap_err(),
            DiscoveryError::MalformedResponse
        );
    }
}

// This child module is available only through the test build.
mod mutation_contract;
