use super::*;
use crate::discovery::{DeviceCapabilities, DeviceReport};
use crate::{ApplyFailure, Capability, Device, DeviceId, MockLighting, Observation};

const RED: Rgb = Rgb {
    red: 255,
    green: 0,
    blue: 0,
};
const BLUE: Rgb = Rgb {
    red: 0,
    green: 0,
    blue: 255,
};

fn namespace(text: &str) -> AdapterId {
    AdapterId::parse(text).unwrap()
}

fn id(text: &str) -> DeviceId {
    DeviceId::parse(text).unwrap()
}

fn target(adapter: &str, local: &str) -> QualifiedDeviceId {
    QualifiedDeviceId::new(namespace(adapter), id(local))
}

fn report(local: &str, static_color: StaticColor) -> DeviceReport {
    DeviceReport {
        local_id: id(local),
        capabilities: DeviceCapabilities::without_zones(static_color),
    }
}

struct Fake {
    namespace: AdapterId,
    reports: Result<Vec<DeviceReport>, DiscoveryFailure>,
    reply: AdapterOutcome,
    calls: Vec<(DeviceId, Rgb)>,
}

impl Fake {
    fn new(reports: Vec<DeviceReport>) -> Self {
        Self {
            namespace: namespace("fake"),
            reports: Ok(reports),
            reply: AdapterOutcome::Acknowledged {
                observation: Observation::Unknown,
            },
            calls: vec![],
        }
    }
}

impl DiscoveryPort for Fake {
    fn adapter_id(&self) -> AdapterId {
        self.namespace.clone()
    }

    fn discover(&mut self) -> Result<Vec<DeviceReport>, DiscoveryFailure> {
        self.reports.clone()
    }
}

impl LightingAdapter for Fake {
    fn apply_static_color(&mut self, target: &DeviceId, desired: Rgb) -> AdapterOutcome {
        self.calls.push((target.clone(), desired));
        self.reply
    }
}

fn refused(reason: NotDispatched) -> DispatchOutcome {
    DispatchOutcome::NotDispatched(reason)
}

#[test]
fn actual_mock_path_requires_refresh_preserves_simulated_observation_and_rate_limits() {
    let mock = MockLighting::new([Device {
        id: id("strip"),
        capability: Capability::StaticColor,
    }])
    .unwrap();
    let mut lighting = BoundedLighting::new(mock, MIN_STATIC_INTERVAL).unwrap();
    let target = target("mock", "strip");
    let cancelled = AtomicBool::new(false);
    let now = Instant::now();
    assert_eq!(
        lighting.apply_at(&target, RED, &cancelled, now).outcome,
        refused(NotDispatched::UnknownTarget)
    );
    lighting.refresh().unwrap();
    let first = lighting.apply_at(&target, RED, &cancelled, now);
    assert_eq!(first.desired, RED);
    assert_eq!(
        first.outcome,
        DispatchOutcome::AdapterInvoked(AdapterOutcome::Acknowledged {
            observation: Observation::Simulated(RED),
        })
    );
    assert_eq!(
        lighting
            .apply_at(&target, BLUE, &cancelled, now + MIN_STATIC_INTERVAL / 2)
            .outcome,
        refused(NotDispatched::RateLimited)
    );
    assert_eq!(
        lighting.adapter.observe(target.local()),
        Observation::Simulated(RED)
    );
    let later = lighting.apply_at(&target, BLUE, &cancelled, now + MIN_STATIC_INTERVAL);
    assert_eq!(later.desired, BLUE);
    assert_eq!(
        later.outcome,
        DispatchOutcome::AdapterInvoked(AdapterOutcome::Acknowledged {
            observation: Observation::Simulated(BLUE),
        })
    );
}

#[test]
fn qualified_namespace_capability_connection_and_cancellation_gate_adapter_invocation() {
    let fixture = Fake::new(vec![
        report("known", StaticColor::Supported),
        report("unclear", StaticColor::Unknown),
        report("unsupported", StaticColor::Unsupported),
    ]);
    let mut lighting = BoundedLighting::new(fixture, MIN_STATIC_INTERVAL).unwrap();
    let cancelled = AtomicBool::new(false);
    let now = Instant::now();
    lighting.refresh().unwrap();
    for (device, reason) in [
        (target("other", "known"), NotDispatched::WrongAdapter),
        (target("fake", "unseen"), NotDispatched::UnknownTarget),
        (target("fake", "unclear"), NotDispatched::UnknownCapability),
        (
            target("fake", "unsupported"),
            NotDispatched::UnsupportedCapability,
        ),
    ] {
        assert_eq!(
            lighting.apply_at(&device, RED, &cancelled, now).outcome,
            refused(reason)
        );
    }
    let known = target("fake", "known");
    cancelled.store(true, Ordering::Release);
    assert_eq!(
        lighting.apply_at(&known, RED, &cancelled, now).outcome,
        refused(NotDispatched::Cancelled)
    );
    cancelled.store(false, Ordering::Release);
    lighting.mark_disconnected();
    assert_eq!(
        lighting.apply_at(&known, RED, &cancelled, now).outcome,
        refused(NotDispatched::NotConnected(ConnectionState::Disconnected))
    );
    lighting.mark_reconnecting();
    assert_eq!(
        lighting.apply_at(&known, RED, &cancelled, now).outcome,
        refused(NotDispatched::NotConnected(ConnectionState::Reconnecting))
    );
    lighting.adapter.reports = Err(DiscoveryFailure::Unavailable);
    assert_eq!(lighting.refresh(), Err(DiscoveryFailure::Unavailable));
    assert_eq!(
        lighting.apply_at(&known, RED, &cancelled, now).outcome,
        refused(NotDispatched::NotConnected(ConnectionState::Unconfirmed))
    );
    assert!(lighting.adapter.calls.is_empty());
}

#[test]
fn ack_is_not_observation_submitted_is_not_ack_and_unknown_is_not_rejection() {
    let mut lighting = BoundedLighting::new(
        Fake::new(vec![report("strip", StaticColor::Supported)]),
        MIN_STATIC_INTERVAL,
    )
    .unwrap();
    let target = target("fake", "strip");
    let cancelled = AtomicBool::new(false);
    let start = Instant::now();
    for (index, outcome) in [
        AdapterOutcome::Acknowledged {
            observation: Observation::Unknown,
        },
        AdapterOutcome::Submitted,
        AdapterOutcome::Uncertain,
        AdapterOutcome::Rejected(ApplyFailure::DeviceNotFound),
    ]
    .into_iter()
    .enumerate()
    {
        lighting.refresh().unwrap();
        lighting.adapter.reply = outcome;
        let result = lighting.apply_at(
            &target,
            RED,
            &cancelled,
            start + MIN_STATIC_INTERVAL * index as u32,
        );
        assert_eq!(result.outcome, DispatchOutcome::AdapterInvoked(outcome));
        assert_eq!(lighting.adapter.calls.len(), index + 1);
        if !matches!(outcome, AdapterOutcome::Acknowledged { .. }) {
            assert_eq!(
                lighting.catalog().get(&target).unwrap().state(),
                ConnectionState::Unconfirmed
            );
            // No replay or different command until a fresh snapshot is obtained.
            assert_eq!(
                lighting
                    .apply_at(
                        &target,
                        BLUE,
                        &cancelled,
                        start + MIN_STATIC_INTERVAL * (index as u32 + 1)
                    )
                    .outcome,
                refused(NotDispatched::NotConnected(ConnectionState::Unconfirmed))
            );
            assert_eq!(lighting.adapter.calls.len(), index + 1);
        }
    }
}

#[test]
fn independent_target_cooldowns_survive_disconnect_and_failed_adapter_attempt() {
    let mut lighting = BoundedLighting::new(
        Fake::new(vec![
            report("a", StaticColor::Supported),
            report("b", StaticColor::Supported),
        ]),
        MIN_STATIC_INTERVAL,
    )
    .unwrap();
    let a = target("fake", "a");
    let b = target("fake", "b");
    let cancelled = AtomicBool::new(false);
    let now = Instant::now();
    lighting.refresh().unwrap();
    lighting.adapter.reply = AdapterOutcome::Uncertain;
    assert_eq!(
        lighting.apply_at(&a, RED, &cancelled, now).outcome,
        DispatchOutcome::AdapterInvoked(AdapterOutcome::Uncertain)
    );
    lighting.mark_disconnected();
    lighting.refresh().unwrap();
    lighting.adapter.reply = AdapterOutcome::Acknowledged {
        observation: Observation::Unknown,
    };
    assert_eq!(
        lighting.apply_at(&a, BLUE, &cancelled, now).outcome,
        refused(NotDispatched::RateLimited)
    );
    assert_eq!(
        lighting.apply_at(&b, BLUE, &cancelled, now).outcome,
        DispatchOutcome::AdapterInvoked(lighting.adapter.reply)
    );
    assert_eq!(lighting.adapter.calls, [(id("a"), RED), (id("b"), BLUE)]);
}

#[test]
fn full_recent_history_refuses_new_target_without_evicting_unexpired_rate_limit() {
    let mut lighting = BoundedLighting::new(Fake::new(vec![]), MIN_STATIC_INTERVAL).unwrap();
    let now = Instant::now();
    let cancelled = AtomicBool::new(false);
    // Four successive complete inventories, each within the discovery report
    // limit, exercise the actual dispatch path under identity churn.
    for batch in 0..4 {
        let identities = (0..256)
            .map(|index| format!("old-{batch}-{index}"))
            .collect::<Vec<_>>();
        lighting.adapter.reports = Ok(identities
            .iter()
            .map(|name| report(name, StaticColor::Supported))
            .collect());
        lighting.refresh().unwrap();
        for identity in identities {
            let device = target("fake", &identity);
            let result = lighting.apply_at(&device, RED, &cancelled, now);
            assert_eq!(
                result.outcome,
                DispatchOutcome::AdapterInvoked(lighting.adapter.reply)
            );
        }
    }
    let device = target("fake", "strip");
    lighting.adapter.reports = Ok(vec![
        report("strip", StaticColor::Supported),
        report("old-0-0", StaticColor::Supported),
    ]);
    lighting.refresh().unwrap();
    assert_eq!(
        lighting.apply_at(&device, RED, &cancelled, now).outcome,
        refused(NotDispatched::CapacityExceeded)
    );
    assert_eq!(lighting.adapter.calls.len(), MAX_RECENT_TARGETS);
    assert_eq!(lighting.last_attempts.len(), MAX_RECENT_TARGETS);
    assert_eq!(
        lighting
            .apply_at(&target("fake", "old-0-0"), BLUE, &cancelled, now)
            .outcome,
        refused(NotDispatched::RateLimited)
    );
    // A backwards test clock also cannot accidentally erase active cooldowns.
    assert_eq!(
        lighting
            .apply_at(&device, RED, &cancelled, now - Duration::from_millis(1))
            .outcome,
        refused(NotDispatched::CapacityExceeded)
    );
    assert_eq!(
        lighting
            .apply_at(&device, RED, &cancelled, now + MIN_STATIC_INTERVAL)
            .outcome,
        DispatchOutcome::AdapterInvoked(lighting.adapter.reply)
    );
    assert_eq!(lighting.last_attempts.len(), 1);
    assert_eq!(lighting.adapter.calls.len(), MAX_RECENT_TARGETS + 1);
}

#[test]
fn unsafe_fast_interval_or_changed_namespace_fail_closed() {
    for interval in [
        Duration::ZERO,
        MIN_STATIC_INTERVAL - Duration::from_millis(1),
    ] {
        assert!(matches!(
            BoundedLighting::new(Fake::new(vec![]), interval),
            Err(InvalidInterval)
        ));
    }
    let interval = MIN_STATIC_INTERVAL * 2;
    let mut lighting = BoundedLighting::new(
        Fake::new(vec![report("strip", StaticColor::Supported)]),
        interval,
    )
    .unwrap();
    let target = target("fake", "strip");
    let cancelled = AtomicBool::new(false);
    let now = Instant::now();
    lighting.refresh().unwrap();
    lighting.apply_at(&target, RED, &cancelled, now);
    assert_eq!(
        lighting
            .apply_at(&target, RED, &cancelled, now + MIN_STATIC_INTERVAL)
            .outcome,
        refused(NotDispatched::RateLimited)
    );
    lighting.adapter.namespace = namespace("changed");
    assert_eq!(lighting.refresh(), Err(DiscoveryFailure::InvalidReport));
    assert_eq!(
        lighting
            .apply_at(&target, RED, &cancelled, now + interval)
            .outcome,
        refused(NotDispatched::WrongAdapter)
    );
    assert_eq!(
        lighting.catalog().get(&target).unwrap().state(),
        ConnectionState::Unconfirmed
    );
    assert_eq!(lighting.adapter.calls.len(), 1);
}

#[test]
fn full_cooldown_starts_after_slow_adapter_completes() {
    let mut lighting = BoundedLighting::new(
        Fake::new(vec![report("strip", StaticColor::Supported)]),
        MIN_STATIC_INTERVAL,
    )
    .unwrap();
    let target = target("fake", "strip");
    let start = Instant::now();
    let end = start + Duration::from_secs(2);
    let cancelled = AtomicBool::new(false);
    lighting.refresh().unwrap();
    let mut ticks = [start, end].into_iter();
    let result = lighting.apply_with_clock(&target, RED, &cancelled, || ticks.next().unwrap());
    assert_eq!(
        result.outcome,
        DispatchOutcome::AdapterInvoked(lighting.adapter.reply)
    );
    assert_eq!(
        lighting.apply_at(&target, BLUE, &cancelled, end).outcome,
        refused(NotDispatched::RateLimited)
    );
    assert_eq!(
        lighting
            .apply_at(&target, BLUE, &cancelled, end + MIN_STATIC_INTERVAL)
            .outcome,
        DispatchOutcome::AdapterInvoked(lighting.adapter.reply)
    );
    assert_eq!(lighting.adapter.calls.len(), 2);
}

#[test]
fn public_entrypoint_is_fail_closed_when_cancelled() {
    let mut lighting = BoundedLighting::new(
        Fake::new(vec![report("strip", StaticColor::Supported)]),
        MIN_STATIC_INTERVAL,
    )
    .unwrap();
    let target = target("fake", "strip");
    lighting.refresh().unwrap();
    let cancelled = AtomicBool::new(true);
    let result = lighting.apply_static_color(&target, RED, &cancelled);
    assert_eq!(result.outcome, refused(NotDispatched::Cancelled));
    assert!(lighting.adapter.calls.is_empty());
}
