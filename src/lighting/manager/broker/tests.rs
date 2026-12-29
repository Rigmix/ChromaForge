use super::*;
use crate::lighting::manager::{
    IntentSource, LightingManager, ManagerOutcome, ManagerRefusal, PhysicalKey,
};
use crate::{
    DeviceId,
    discovery::{AdapterId, DeviceCapabilities, StaticColor},
};
use std::sync::{Arc, Mutex};

const EPOCH: [u8; 16] = [1; 16];
const TAG: [u8; 16] = [2; 16];

#[derive(Default, PartialEq, Eq)]
enum ReserveFailure {
    #[default]
    None,
    BeforeReservation,
    AfterReservation,
    CancelAfterReservation,
}

#[derive(Default)]
struct Fixture {
    reserve_failure: ReserveFailure,
    reserve_calls: usize,
    launch_attempts: usize,
    pending_custody: bool,
    reconciliation_checks: usize,
    commands: Vec<u16>,
    input: Vec<u8>,
    output: Vec<u8>,
    read_offset: usize,
    current: bool,
    reconciled: bool,
    lose_reply: bool,
    wrong_header: bool,
    refuse_journal: bool,
    refuse_acquire_journal: bool,
    lose_acquire_reply: bool,
    interval_ms: Option<u32>,
    uncertain_acquire: bool,
    invalid_interval: bool,
    cancel_partial_apply: bool,
    wrong_alias: Option<QualifiedDeviceId>,
    wrong_physical: Option<PhysicalKey>,
}

struct FakeIssuer(Arc<Mutex<Fixture>>);
impl Issuer for FakeIssuer {
    fn reserve(
        &mut self,
        binding: &VerifiedAlias,
        cancel: &AtomicBool,
        _: Instant,
    ) -> ReservationOutcome {
        let mut f = self.0.lock().unwrap();
        f.reserve_calls += 1;
        if !f.pending_custody && f.reserve_failure == ReserveFailure::BeforeReservation {
            return ReservationOutcome::NeverReserved(BackendRefusal::Unavailable);
        }
        // Model a retained reservation independently of either session or
        // manager lifetime. This is a mock boundary, not a durable OS journal.
        if f.pending_custody || f.reserve_failure != ReserveFailure::None {
            if !f.pending_custody {
                f.launch_attempts += 1;
                f.pending_custody = true;
                if f.reserve_failure == ReserveFailure::CancelAfterReservation {
                    cancel.store(true, Ordering::Release);
                }
            }
            return ReservationOutcome::Uncertain(UncertainReservation {
                alias: binding.alias.clone(),
                physical: binding.physical.clone(),
                custody: Box::new(FakeRetainedCustody(self.0.clone())),
            });
        }
        f.launch_attempts += 1;
        f.current = true;
        ReservationOutcome::Reserved(ReservedPeer {
            alias: f
                .wrong_alias
                .clone()
                .unwrap_or_else(|| binding.alias.clone()),
            physical: f
                .wrong_physical
                .clone()
                .unwrap_or_else(|| binding.physical.clone()),
            epoch: EPOCH,
            tag: TAG,
            min_interval: Duration::from_millis(150),
            peer: Box::new(FakePeer(self.0.clone())),
        })
    }
}
struct FakeRetainedCustody(Arc<Mutex<Fixture>>);
impl RetainedCustody for FakeRetainedCustody {
    fn relinquish_if_independently_reconciled(&mut self) -> bool {
        let mut f = self.0.lock().unwrap();
        f.reconciliation_checks += 1;
        if !f.reconciled {
            return false;
        }
        f.pending_custody = false;
        true
    }
}
struct FakePeer(Arc<Mutex<Fixture>>);
impl Peer for FakePeer {
    fn current(&self) -> bool {
        self.0.lock().unwrap().current
    }
    fn before_command(&mut self, _: Instant) -> bool {
        true
    }
    fn write(&mut self, bytes: &[u8], cancel: &AtomicBool, _: Instant) -> Result<usize, ()> {
        let n = bytes.len().min(3);
        let mut f = self.0.lock().unwrap();
        f.input.extend_from_slice(&bytes[..n]);
        if f.cancel_partial_apply
            && f.input.len() >= 8
            && u16::from_le_bytes(f.input[6..8].try_into().unwrap()) == 3
        {
            cancel.store(true, Ordering::Release);
        }
        if f.input.len() < HEADER_BYTES
            || f.input.len()
                < HEADER_BYTES + u32::from_le_bytes(f.input[8..12].try_into().unwrap()) as usize
        {
            return Ok(n);
        }
        let op = u16::from_le_bytes(f.input[6..8].try_into().unwrap());
        f.commands.push(op);
        let mut header = f.input[..HEADER_BYTES].to_vec();
        header[6..8].copy_from_slice(&(op | 0x8000).to_le_bytes());
        header[8..12].copy_from_slice(&40u32.to_le_bytes());
        let (state, evidence, reason) = match op {
            1 => (0, 0, 0),
            2 if f.uncertain_acquire => (4, 4, 9),
            2 => (2, 2, 0),
            3 => (2, 5, 0),
            4 => (2, 0, 0),
            _ => panic!("unexpected command"),
        };
        let interval: u32 = if state == 0 {
            0
        } else if f.invalid_interval {
            100
        } else {
            f.interval_ms.unwrap_or(150)
        };
        if op == 3 && f.wrong_header {
            header[0] = 0;
        }
        f.output = header;
        f.output.extend(EPOCH);
        f.output.extend([state, evidence]);
        f.output.extend(u16::to_le_bytes(reason));
        f.output.extend(interval.to_le_bytes());
        f.output.extend(if state == 0 { [0; 16] } else { TAG });
        f.input.clear();
        f.read_offset = 0;
        Ok(n)
    }
    fn read(&mut self, bytes: &mut [u8], _: &AtomicBool, _: Instant) -> Result<usize, ()> {
        let mut f = self.0.lock().unwrap();
        if (f.commands.last() == Some(&3) && f.lose_reply)
            || (f.commands.last() == Some(&2) && f.lose_acquire_reply)
        {
            return Err(());
        }
        let n = bytes.len().min(3).min(f.output.len() - f.read_offset);
        bytes[..n].copy_from_slice(&f.output[f.read_offset..f.read_offset + n]);
        f.read_offset += n;
        Ok(n)
    }
    fn record_reply(&mut self, _: Reply, _: Instant) -> bool {
        let f = self.0.lock().unwrap();
        !(f.commands.last() == Some(&3) && f.refuse_journal
            || f.commands.last() == Some(&2) && f.refuse_acquire_journal)
    }
    fn relinquish_if_independently_reconciled(&mut self) -> bool {
        self.0.lock().unwrap().reconciled
    }
}

fn configured() -> (
    LightingManager,
    QualifiedDeviceId,
    PhysicalKey,
    Arc<Mutex<Fixture>>,
) {
    let mut manager = LightingManager::default();
    let adapter = AdapterId::parse("openrgb").unwrap();
    let alias = QualifiedDeviceId::new(adapter.clone(), DeviceId::parse("fixture").unwrap());
    let physical = PhysicalKey::parse("fixture").unwrap();
    manager
        .register_verified_alias(VerifiedAlias {
            alias: alias.clone(),
            physical: physical.clone(),
            capabilities: DeviceCapabilities::without_zones(StaticColor::Supported),
        })
        .unwrap();
    let f = Arc::new(Mutex::new(Fixture::default()));
    manager.backends.get_mut(&adapter).unwrap().provider = Box::new(BrokerProvider {
        issuer: Some(Box::new(FakeIssuer(f.clone()))),
    });
    (manager, alias, physical, f)
}

fn apply(
    manager: &mut LightingManager,
    alias: &QualifiedDeviceId,
    base: Instant,
) -> ManagerOutcome {
    manager
        .apply_with_clock(
            alias,
            IntentSource::Manual,
            Rgb {
                red: 1,
                green: 2,
                blue: 3,
            },
            &AtomicBool::new(false),
            || base + Duration::from_secs(1),
        )
        .outcome
}

#[test]
fn broker_client_manager_fragmented_wire_acknowledgement_is_not_observation() {
    let (mut manager, alias, physical, f) = configured();
    let base = Instant::now();
    manager
        .acquire_with_clock(
            &alias,
            IntentSource::Manual,
            &AtomicBool::new(false),
            || base,
        )
        .unwrap();
    assert_eq!(
        apply(&mut manager, &alias, base),
        ManagerOutcome::BackendInvoked(BackendEvidence::Acknowledged {
            observation: Observation::Unknown
        })
    );
    assert_eq!(f.lock().unwrap().commands, [1, 2, 4, 3]);
    assert_eq!(
        manager.release(&physical),
        Err(ManagerRefusal::ReconciliationRequired)
    );
    f.lock().unwrap().reconciled = true;
    manager.release(&physical).unwrap();
    assert_eq!(f.lock().unwrap().commands, [1, 2, 4, 3]); // No automatic handback.
}

#[test]
fn broker_client_unknown_bad_header_and_failed_journal_never_retry() {
    for case in 0..3 {
        let (mut manager, alias, physical, f) = configured();
        let base = Instant::now();
        manager
            .acquire_with_clock(
                &alias,
                IntentSource::Manual,
                &AtomicBool::new(false),
                || base,
            )
            .unwrap();
        {
            let mut state = f.lock().unwrap();
            match case {
                0 => state.lose_reply = true,
                1 => state.wrong_header = true,
                _ => state.refuse_journal = true,
            }
        }
        assert_eq!(
            apply(&mut manager, &alias, base),
            ManagerOutcome::BackendInvoked(BackendEvidence::Uncertain)
        );
        assert_eq!(
            apply(&mut manager, &alias, base),
            ManagerOutcome::NotDispatched(ManagerRefusal::ReconciliationRequired)
        );
        assert_eq!(
            manager.release(&physical),
            Err(ManagerRefusal::ReconciliationRequired)
        );
        assert_eq!(f.lock().unwrap().commands, [1, 2, 4, 3]);
    }
}

#[test]
fn broker_client_uncertain_acquisition_or_lower_rate_retains_custody() {
    for lower in [false, true] {
        let (mut manager, alias, physical, f) = configured();
        {
            let mut state = f.lock().unwrap();
            state.uncertain_acquire = !lower;
            state.invalid_interval = lower;
        }
        assert_eq!(
            manager.acquire(&alias, IntentSource::Manual, &AtomicBool::new(false)),
            Err(ManagerRefusal::ReconciliationRequired)
        );
        assert_eq!(
            manager.release(&physical),
            Err(ManagerRefusal::ReconciliationRequired)
        );
        assert_eq!(f.lock().unwrap().commands, [1, 2]);
    }
}

#[test]
fn broker_client_authority_loss_before_dispatch_is_not_replayed() {
    let (mut manager, alias, physical, f) = configured();
    let base = Instant::now();
    manager
        .acquire_with_clock(
            &alias,
            IntentSource::Manual,
            &AtomicBool::new(false),
            || base,
        )
        .unwrap();
    f.lock().unwrap().current = false;
    assert_eq!(
        apply(&mut manager, &alias, base),
        ManagerOutcome::NotDispatched(ManagerRefusal::ReconciliationRequired)
    );
    assert_eq!(
        manager.release(&physical),
        Err(ManagerRefusal::ReconciliationRequired)
    );
    assert_eq!(f.lock().unwrap().commands, [1, 2]);
}

#[test]
fn broker_client_mid_frame_cancellation_retains_custody() {
    let (mut manager, alias, physical, f) = configured();
    let base = Instant::now();
    manager
        .acquire_with_clock(
            &alias,
            IntentSource::Manual,
            &AtomicBool::new(false),
            || base,
        )
        .unwrap();
    f.lock().unwrap().cancel_partial_apply = true;
    assert_eq!(
        apply(&mut manager, &alias, base),
        ManagerOutcome::BackendInvoked(BackendEvidence::Uncertain)
    );
    assert_eq!(
        apply(&mut manager, &alias, base),
        ManagerOutcome::NotDispatched(ManagerRefusal::ReconciliationRequired)
    );
    assert_eq!(
        manager.release(&physical),
        Err(ManagerRefusal::ReconciliationRequired)
    );
    assert_eq!(f.lock().unwrap().commands, [1, 2, 4]);
    assert_eq!(f.lock().unwrap().input.len(), 9);
}

#[test]
fn broker_mismatched_custody_stops_other_active_and_unowned_targets() {
    use crate::lighting::manager::ManagerStatus;
    for wrong_alias in [false, true] {
        let (mut manager, alias, physical, original) = configured();
        let base = Instant::now();
        manager
            .acquire_with_clock(
                &alias,
                IntentSource::Manual,
                &AtomicBool::new(false),
                || base,
            )
            .unwrap();
        let adapter = alias.adapter().clone();
        let requested =
            QualifiedDeviceId::new(adapter.clone(), DeviceId::parse("requested").unwrap());
        let requested_key = PhysicalKey::parse("requested-key").unwrap();
        let third = QualifiedDeviceId::new(adapter.clone(), DeviceId::parse("third").unwrap());
        let third_key = PhysicalKey::parse("third-key").unwrap();
        for (alias, key) in [(&requested, &requested_key), (&third, &third_key)] {
            manager
                .register_verified_alias(VerifiedAlias {
                    alias: alias.clone(),
                    physical: key.clone(),
                    capabilities: DeviceCapabilities::without_zones(StaticColor::Supported),
                })
                .unwrap();
        }
        let mismatched = Arc::new(Mutex::new(Fixture {
            wrong_alias: wrong_alias.then(|| alias.clone()),
            wrong_physical: (!wrong_alias).then(|| physical.clone()),
            ..Fixture::default()
        }));
        manager.backends.get_mut(&adapter).unwrap().provider = Box::new(BrokerProvider {
            issuer: Some(Box::new(FakeIssuer(mismatched.clone()))),
        });
        assert_eq!(
            manager.acquire(&requested, IntentSource::Profile, &AtomicBool::new(false)),
            Err(ManagerRefusal::ProviderBindingMismatch)
        );
        assert_eq!(manager.status(&physical), ManagerStatus::Quarantined);
        assert_eq!(
            apply(&mut manager, &alias, base),
            ManagerOutcome::NotDispatched(ManagerRefusal::ReconciliationRequired)
        );
        assert_eq!(
            manager.acquire(&third, IntentSource::Manual, &AtomicBool::new(false)),
            Err(ManagerRefusal::ReconciliationRequired)
        );
        assert_eq!(
            manager.release_unmatched(),
            Err(ManagerRefusal::ReconciliationRequired)
        );
        assert_eq!(original.lock().unwrap().commands, [1, 2]);
        assert!(mismatched.lock().unwrap().commands.is_empty()); // no frame sent to mismatched peer
        mismatched.lock().unwrap().reconciled = true;
        manager.release_unmatched().unwrap();
        assert_eq!(manager.status(&physical), ManagerStatus::Quarantined);
    }
}

#[test]
fn acquisition_accounting_failure_preserves_stricter_or_unknown_rate_across_handoff() {
    for lose_reply in [false, true] {
        let (mut manager, alias, physical, first) = configured();
        let base = Instant::now();
        {
            let mut f = first.lock().unwrap();
            f.interval_ms = Some(1000);
            f.refuse_acquire_journal = !lose_reply;
            f.lose_acquire_reply = lose_reply;
        }
        let alternate_adapter = AdapterId::parse("alternate-fixture").unwrap();
        let alternate = QualifiedDeviceId::new(
            alternate_adapter.clone(),
            DeviceId::parse("same-physical").unwrap(),
        );
        manager
            .register_verified_alias(VerifiedAlias {
                alias: alternate.clone(),
                physical: physical.clone(),
                capabilities: DeviceCapabilities::without_zones(StaticColor::Supported),
            })
            .unwrap();
        let second = Arc::new(Mutex::new(Fixture::default()));
        manager.backends.insert_fixture(
            alternate_adapter,
            Entry {
                priority: 10,
                provider: Box::new(BrokerProvider {
                    issuer: Some(Box::new(FakeIssuer(second.clone()))),
                }),
            },
        );
        assert_eq!(
            manager.acquire_with_clock(
                &alias,
                IntentSource::Manual,
                &AtomicBool::new(false),
                || base
            ),
            Err(ManagerRefusal::ReconciliationRequired)
        );
        assert_eq!(first.lock().unwrap().commands, [1, 2]);
        assert_eq!(
            manager.release(&physical),
            Err(ManagerRefusal::ReconciliationRequired)
        );
        first.lock().unwrap().reconciled = true;
        manager.release(&physical).unwrap();
        for millis in [150, 999] {
            assert_eq!(
                manager.acquire_with_clock(
                    &alternate,
                    IntentSource::Manual,
                    &AtomicBool::new(false),
                    || base + Duration::from_millis(millis)
                ),
                Err(ManagerRefusal::RateLimited)
            );
        }
        assert!(second.lock().unwrap().commands.is_empty());
        let next = manager.acquire_with_clock(
            &alternate,
            IntentSource::Manual,
            &AtomicBool::new(false),
            || base + Duration::from_millis(1000),
        );
        if lose_reply {
            assert_eq!(next, Err(ManagerRefusal::RateLimited));
            assert!(second.lock().unwrap().commands.is_empty());
        } else {
            assert_eq!(next, Ok(()));
            assert_eq!(second.lock().unwrap().commands, [1, 2]);
        }
    }
}

#[test]
fn broker_post_reservation_failure_quarantines_even_when_cancelled() {
    use crate::lighting::manager::ManagerStatus;

    for failure in [
        ReserveFailure::AfterReservation,
        ReserveFailure::CancelAfterReservation,
    ] {
        let (mut manager, alias, physical, f) = configured();
        f.lock().unwrap().reserve_failure = failure;
        let base = Instant::now();
        let cancel = AtomicBool::new(false);
        assert_eq!(
            manager.acquire_with_clock(&alias, IntentSource::Manual, &cancel, || base),
            Err(ManagerRefusal::ReconciliationRequired)
        );
        assert_eq!(manager.status(&physical), ManagerStatus::Quarantined);
        assert_eq!(
            apply(&mut manager, &alias, base),
            ManagerOutcome::NotDispatched(ManagerRefusal::ReconciliationRequired)
        );
        assert_eq!(
            manager.acquire(&alias, IntentSource::Manual, &AtomicBool::new(false)),
            Err(ManagerRefusal::ReconciliationRequired)
        );
        {
            let state = f.lock().unwrap();
            assert!(state.pending_custody);
            assert_eq!(state.reserve_calls, 1);
            assert_eq!(state.launch_attempts, 1);
            assert_eq!(state.reconciliation_checks, 0);
            assert!(state.commands.is_empty());
            assert!(state.input.is_empty());
        }
        assert_eq!(
            manager.release(&physical),
            Err(ManagerRefusal::ReconciliationRequired)
        );
        {
            let mut state = f.lock().unwrap();
            assert!(state.pending_custody);
            assert_eq!(state.reconciliation_checks, 1);
            state.reconciled = true;
        }
        // Even when independent evidence becomes available, acquisition and
        // dispatch do not use it to release or repair an unresolved lease.
        assert_eq!(
            manager.acquire(&alias, IntentSource::Manual, &AtomicBool::new(false)),
            Err(ManagerRefusal::ReconciliationRequired)
        );
        assert_eq!(
            apply(&mut manager, &alias, base),
            ManagerOutcome::NotDispatched(ManagerRefusal::ReconciliationRequired)
        );
        assert_eq!(f.lock().unwrap().reconciliation_checks, 1);
        manager.release(&physical).unwrap();
        assert_eq!(
            manager.acquire_with_clock(
                &alias,
                IntentSource::Manual,
                &AtomicBool::new(false),
                || base + Duration::from_secs(60),
            ),
            Err(ManagerRefusal::RateLimited)
        );
        let state = f.lock().unwrap();
        assert!(!state.pending_custody);
        assert_eq!(state.reserve_calls, 1);
        assert_eq!(state.launch_attempts, 1);
        assert_eq!(state.reconciliation_checks, 2);
        assert!(state.commands.is_empty());
        assert!(state.input.is_empty());
    }
}

#[test]
fn broker_pending_reservation_survives_manager_drop_at_mock_boundary() {
    let (mut manager, alias, _, f) = configured();
    f.lock().unwrap().reserve_failure = ReserveFailure::AfterReservation;
    assert_eq!(
        manager.acquire(&alias, IntentSource::Manual, &AtomicBool::new(false)),
        Err(ManagerRefusal::ReconciliationRequired)
    );
    drop(manager);

    let (mut manager, alias, physical, _) = configured();
    manager.backends.get_mut(alias.adapter()).unwrap().provider = Box::new(BrokerProvider {
        issuer: Some(Box::new(FakeIssuer(f.clone()))),
    });
    f.lock().unwrap().reserve_failure = ReserveFailure::None;
    assert_eq!(
        manager.acquire(&alias, IntentSource::Manual, &AtomicBool::new(false)),
        Err(ManagerRefusal::ReconciliationRequired)
    );
    assert_eq!(
        manager.release(&physical),
        Err(ManagerRefusal::ReconciliationRequired)
    );
    let state = f.lock().unwrap();
    assert!(state.pending_custody);
    assert_eq!(state.reserve_calls, 2);
    assert_eq!(state.launch_attempts, 1);
    assert_eq!(state.reconciliation_checks, 1);
    assert!(state.commands.is_empty());
    assert!(state.input.is_empty());
}

#[test]
fn broker_refusal_before_reservation_does_not_quarantine_or_charge_cooldown() {
    let (mut manager, alias, _, f) = configured();
    f.lock().unwrap().reserve_failure = ReserveFailure::BeforeReservation;
    let base = Instant::now();
    assert_eq!(
        manager.acquire_with_clock(&alias, IntentSource::Manual, &AtomicBool::new(true), || {
            base
        }),
        Err(ManagerRefusal::Cancelled)
    );
    assert_eq!(
        manager.acquire_with_clock(
            &alias,
            IntentSource::Manual,
            &AtomicBool::new(false),
            || base
        ),
        Err(ManagerRefusal::Backend(BackendRefusal::Unavailable))
    );
    {
        let mut state = f.lock().unwrap();
        assert!(!state.pending_custody);
        assert_eq!(state.reserve_calls, 1);
        assert_eq!(state.launch_attempts, 0);
        assert_eq!(state.reconciliation_checks, 0);
        assert!(state.commands.is_empty());
        assert!(state.input.is_empty());
        state.reserve_failure = ReserveFailure::None;
    }
    assert_eq!(
        manager.acquire_with_clock(
            &alias,
            IntentSource::Manual,
            &AtomicBool::new(false),
            || base
        ),
        Ok(())
    );
    let state = f.lock().unwrap();
    assert_eq!(state.launch_attempts, 1);
    assert_eq!(state.commands, [1, 2]);
}
