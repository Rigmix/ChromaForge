use chromaforge_core::discovery::{
    AdapterId, ConnectionState, DeviceCapabilities, DeviceCatalog, DeviceGroup, DeviceReport,
    DiscoveryFailure, DiscoveryPort, InvalidGroup, QualifiedDeviceId, StaticColor, ZoneAddressing,
    ZoneId,
};
use chromaforge_core::{Capability, Device, DeviceId, MockLighting};
use std::num::NonZeroU32;

struct Fixture {
    adapter: AdapterId,
    next: Result<Vec<DeviceReport>, DiscoveryFailure>,
}

impl DiscoveryPort for Fixture {
    fn adapter_id(&self) -> AdapterId {
        self.adapter.clone()
    }

    fn discover(&mut self) -> Result<Vec<DeviceReport>, DiscoveryFailure> {
        self.next.clone()
    }
}

fn adapter(value: &str) -> AdapterId {
    AdapterId::parse(value).expect("fixture namespace")
}

fn device(value: &str) -> DeviceId {
    DeviceId::parse(value).expect("fixture identity")
}

fn qualified(namespace: &str, local: &str) -> QualifiedDeviceId {
    QualifiedDeviceId::new(adapter(namespace), device(local))
}

fn report(local: &str, color: StaticColor) -> DeviceReport {
    DeviceReport {
        local_id: device(local),
        capabilities: DeviceCapabilities::without_zones(color),
    }
}

#[test]
fn existing_mock_implements_typed_discovery_without_inventing_zones() {
    let mut mock = MockLighting::new([
        Device {
            id: device("desk-strip"),
            capability: Capability::StaticColor,
        },
        Device {
            id: device("not-supported"),
            capability: Capability::Unsupported,
        },
    ])
    .expect("unique fixtures");
    let mut catalog = DeviceCatalog::default();
    catalog.refresh(&mut mock).expect("mock snapshot");

    let strip = catalog.get(&qualified("mock", "desk-strip")).unwrap();
    assert!(strip.reports_static_color_now());
    assert!(strip.last_capabilities().zones().is_empty());
    let unsupported = catalog.get(&qualified("mock", "not-supported")).unwrap();
    assert_eq!(
        unsupported.last_capabilities().static_color(),
        StaticColor::Unsupported
    );
    assert!(!unsupported.reports_static_color_now());
}

#[test]
fn namespace_and_zone_addressing_are_independent_of_report_order() {
    let zone = ZoneId::parse("base").unwrap();
    let leds = ZoneAddressing::IndividualLeds(NonZeroU32::new(8).unwrap());
    assert_eq!(
        DeviceCapabilities::new(
            StaticColor::Unknown,
            [
                (zone.clone(), leds),
                (zone.clone(), ZoneAddressing::Unknown)
            ],
        ),
        Err(DiscoveryFailure::InvalidReport)
    );
    let alpha = qualified("alpha", "desk-strip");
    let beta = qualified("beta", "desk-strip");
    let mut a = Fixture {
        adapter: adapter("alpha"),
        next: Ok(vec![DeviceReport {
            local_id: device("desk-strip"),
            capabilities: DeviceCapabilities::new(StaticColor::Unknown, [(zone.clone(), leds)])
                .unwrap(),
        }]),
    };
    let mut b = Fixture {
        adapter: adapter("beta"),
        next: Ok(vec![report("desk-strip", StaticColor::Supported)]),
    };
    let mut catalog = DeviceCatalog::default();
    catalog.refresh(&mut b).unwrap();
    catalog.refresh(&mut a).unwrap();
    assert_eq!(
        catalog.devices().map(|(id, _)| id).collect::<Vec<_>>(),
        [&alpha, &beta]
    );
    let found = catalog.get(&alpha).unwrap();
    assert_eq!(found.last_capabilities().zones().get(&zone), Some(&leds));
    assert!(!found.reports_static_color_now());
    assert!(catalog.get(&beta).unwrap().reports_static_color_now());
}

#[test]
fn complete_empty_snapshot_and_reconnect_preserve_group_identity_but_not_stale_support() {
    let connected = qualified("alpha", "same-strip");
    let unknown = qualified("alpha", "unknown-strip");
    let missing = qualified("alpha", "not-seen");
    let group = DeviceGroup::new([
        connected.clone(),
        unknown.clone(),
        missing.clone(),
        connected.clone(),
    ])
    .unwrap();
    assert_eq!(group.members().count(), 3);
    assert_eq!(DeviceGroup::new([]), Err(InvalidGroup::Empty));
    let mut a = Fixture {
        adapter: adapter("alpha"),
        next: Ok(vec![
            report("same-strip", StaticColor::Supported),
            report("unknown-strip", StaticColor::Unknown),
        ]),
    };
    let mut catalog = DeviceCatalog::default();
    catalog.refresh(&mut a).unwrap();
    assert_eq!(
        group.static_color_members(&catalog).collect::<Vec<_>>(),
        [&connected]
    );

    a.next = Ok(vec![]);
    catalog.refresh(&mut a).unwrap();
    assert_eq!(
        catalog.get(&connected).unwrap().state(),
        ConnectionState::Disconnected
    );
    assert_eq!(group.static_color_members(&catalog).count(), 0);

    catalog.mark_reconnecting(&a.adapter);
    assert_eq!(
        catalog.get(&connected).unwrap().state(),
        ConnectionState::Reconnecting
    );
    assert_eq!(group.static_color_members(&catalog).count(), 0);
    a.next = Ok(vec![report("same-strip", StaticColor::Unknown)]);
    catalog.refresh(&mut a).unwrap();
    assert_eq!(
        catalog.get(&connected).unwrap().state(),
        ConnectionState::Connected
    );
    assert_eq!(group.static_color_members(&catalog).count(), 0);
    assert!(catalog.forget_disconnected(&unknown));
    assert!(!catalog.forget_disconnected(&connected));
    assert_eq!(group.members().count(), 3);
}

#[test]
fn failed_snapshot_does_not_apply_partial_changes_or_disturb_another_adapter() {
    let mut a = Fixture {
        adapter: adapter("alpha"),
        next: Ok(vec![report("keep", StaticColor::Supported)]),
    };
    let mut b = Fixture {
        adapter: adapter("beta"),
        next: Ok(vec![report("keep", StaticColor::Supported)]),
    };
    let mut catalog = DeviceCatalog::default();
    catalog.refresh(&mut a).unwrap();
    catalog.refresh(&mut b).unwrap();

    a.next = Ok(vec![
        report("new", StaticColor::Unsupported),
        report("new", StaticColor::Supported),
    ]);
    assert_eq!(
        catalog.refresh(&mut a),
        Err(DiscoveryFailure::InvalidReport)
    );
    assert!(catalog.get(&qualified("alpha", "new")).is_none());
    let retained = catalog.get(&qualified("alpha", "keep")).unwrap();
    assert_eq!(retained.state(), ConnectionState::Unconfirmed);
    assert_eq!(
        retained.last_capabilities().static_color(),
        StaticColor::Supported
    );
    assert!(!retained.reports_static_color_now());
    assert!(
        catalog
            .get(&qualified("beta", "keep"))
            .unwrap()
            .reports_static_color_now()
    );

    a.next = Err(DiscoveryFailure::Unavailable);
    assert_eq!(catalog.refresh(&mut a), Err(DiscoveryFailure::Unavailable));
    catalog.mark_disconnected(&a.adapter);
    assert_eq!(
        catalog.get(&qualified("alpha", "keep")).unwrap().state(),
        ConnectionState::Disconnected
    );
}

#[test]
fn bounds_snapshot_sizes_and_keeps_stale_support_unconfirmed() {
    let mut a = Fixture {
        adapter: adapter("alpha"),
        next: Ok(vec![report("keep", StaticColor::Supported)]),
    };
    let mut catalog = DeviceCatalog::default();
    catalog.refresh(&mut a).unwrap();
    a.next = Ok((0..257)
        .map(|index| report(&format!("device-{index}"), StaticColor::Supported))
        .collect());
    assert_eq!(
        catalog.refresh(&mut a),
        Err(DiscoveryFailure::LimitExceeded)
    );
    assert_eq!(catalog.devices().count(), 1);
    assert_eq!(
        catalog.get(&qualified("alpha", "keep")).unwrap().state(),
        ConnectionState::Unconfirmed
    );
}

// Four complete snapshots fill the catalog while each adapter remains at its report limit.
fn full_catalog() -> DeviceCatalog {
    let mut catalog = DeviceCatalog::default();
    for namespace in ["alpha", "beta", "gamma", "delta"] {
        let mut fixture = Fixture {
            adapter: adapter(namespace),
            next: Ok(numbered_reports("old")),
        };
        catalog.refresh(&mut fixture).unwrap();
    }
    assert_eq!(catalog.devices().count(), 1024);
    catalog
}

fn numbered_reports(prefix: &str) -> Vec<DeviceReport> {
    (0..256)
        .map(|index| report(&format!("{prefix}-{index:03}"), StaticColor::Supported))
        .collect()
}

#[test]
fn at_capacity_complete_snapshot_can_replace_its_own_absent_devices() {
    let mut catalog = full_catalog();
    let mut a = Fixture {
        adapter: adapter("alpha"),
        next: Ok(numbered_reports("replacement")),
    };
    let old = qualified("alpha", "old-000");
    let new = qualified("alpha", "replacement-000");
    let untouched = qualified("beta", "old-000");
    let group = DeviceGroup::new([old.clone(), untouched.clone()]).unwrap();

    catalog.refresh(&mut a).unwrap();
    assert_eq!(catalog.devices().count(), 1024);
    assert!(catalog.get(&old).is_none());
    assert!(catalog.get(&new).unwrap().reports_static_color_now());
    assert!(catalog.get(&untouched).unwrap().reports_static_color_now());
    assert_eq!(
        group.static_color_members(&catalog).collect::<Vec<_>>(),
        [&untouched]
    );
}

#[test]
fn capacity_reuses_only_confirmed_other_adapter_tombstones() {
    let mut catalog = full_catalog();
    let mut newcomer = Fixture {
        adapter: adapter("extras"),
        next: Ok(vec![report("entry", StaticColor::Unknown)]),
    };
    let beta_id = qualified("beta", "old-000");
    let keep = qualified("gamma", "old-000");

    assert_eq!(
        catalog.refresh(&mut newcomer),
        Err(DiscoveryFailure::LimitExceeded)
    );
    assert!(catalog.get(&beta_id).unwrap().reports_static_color_now());

    // A transport disconnect says nothing about which device identities are absent.
    catalog.mark_disconnected(&adapter("beta"));
    assert_eq!(
        catalog.refresh(&mut newcomer),
        Err(DiscoveryFailure::LimitExceeded)
    );
    assert!(catalog.get(&beta_id).is_some());
    assert!(catalog.get(&keep).unwrap().reports_static_color_now());

    // A new authoritative empty beta inventory confirms which identities were absent.
    let mut beta = Fixture {
        adapter: adapter("beta"),
        next: Ok(vec![]),
    };
    catalog.refresh(&mut beta).unwrap();
    catalog.refresh(&mut newcomer).unwrap();
    assert_eq!(catalog.devices().count(), 1024);
    assert!(catalog.get(&beta_id).is_none());
    assert_eq!(
        catalog.get(&qualified("beta", "old-001")).unwrap().state(),
        ConnectionState::Disconnected
    );
    assert!(catalog.get(&keep).unwrap().reports_static_color_now());
    assert!(
        !catalog
            .get(&qualified("extras", "entry"))
            .unwrap()
            .reports_static_color_now()
    );
}

#[test]
fn known_absence_is_reclaimable_through_reconnect_and_failed_poll() {
    let mut catalog = full_catalog();
    let mut beta = Fixture {
        adapter: adapter("beta"),
        next: Ok(vec![]),
    };
    catalog.refresh(&mut beta).unwrap();
    catalog.mark_reconnecting(&beta.adapter);
    assert_eq!(
        catalog.get(&qualified("beta", "old-000")).unwrap().state(),
        ConnectionState::Reconnecting
    );

    let mut newcomer = Fixture {
        adapter: adapter("extras"),
        next: Ok(vec![report("entry-a", StaticColor::Unknown)]),
    };
    catalog.refresh(&mut newcomer).unwrap();
    assert!(catalog.get(&qualified("beta", "old-000")).is_none());
    assert_eq!(catalog.devices().count(), 1024);

    beta.next = Err(DiscoveryFailure::Unavailable);
    assert_eq!(
        catalog.refresh(&mut beta),
        Err(DiscoveryFailure::Unavailable)
    );
    assert_eq!(
        catalog.get(&qualified("beta", "old-001")).unwrap().state(),
        ConnectionState::Unconfirmed
    );
    newcomer.next = Ok(vec![
        report("entry-a", StaticColor::Unknown),
        report("entry-b", StaticColor::Unknown),
    ]);
    catalog.refresh(&mut newcomer).unwrap();

    assert!(catalog.get(&qualified("beta", "old-001")).is_none());
    assert_eq!(
        catalog.get(&qualified("beta", "old-002")).unwrap().state(),
        ConnectionState::Unconfirmed
    );
    assert!(
        !catalog
            .get(&qualified("extras", "entry-b"))
            .unwrap()
            .reports_static_color_now()
    );
    assert!(
        catalog
            .get(&qualified("gamma", "old-000"))
            .unwrap()
            .reports_static_color_now()
    );
    assert_eq!(catalog.devices().count(), 1024);
}
