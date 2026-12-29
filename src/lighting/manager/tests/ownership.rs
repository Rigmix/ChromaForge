use super::*;

#[test]
fn default_manager_cannot_acquire_even_with_a_synthetic_verified_alias() {
    let mut manager = LightingManager::default();
    let a = alias("openrgb", "fixture");
    let physical = key("physical-fixture");
    let now = Instant::now();
    assert_eq!(
        acquire_at(&mut manager, &a, IntentSource::Manual, now),
        Err(ManagerRefusal::Identity(IdentityError::Unknown))
    );
    register(&mut manager, &a, &physical);
    assert_eq!(manager.preferred_alias(&physical), Ok(a.clone()));
    assert_eq!(
        acquire_at(&mut manager, &a, IntentSource::Manual, now),
        Err(ManagerRefusal::Backend(BackendRefusal::AuthorityRequired))
    );
    assert_eq!(
        apply_at(&mut manager, &a, IntentSource::Manual, now),
        refused(ManagerRefusal::AuthorityRequired)
    );
    assert_eq!(manager.status(&physical), ManagerStatus::Idle);
}

#[test]
fn aliases_share_one_owner_and_stricter_cooldown_survives_explicit_handoff() {
    let Setup {
        mut manager,
        first,
        second,
        a,
        b,
        physical,
        now,
    } = Setup::new();
    assert_eq!(manager.preferred_alias(&physical), Ok(a.clone()));
    assert_eq!(
        acquire_at(&mut manager, &a, IntentSource::Profile, now),
        Ok(())
    );
    assert_eq!(
        acquire_at(&mut manager, &b, IntentSource::Manual, now),
        Err(ManagerRefusal::HandoffRequired)
    );
    assert_eq!(
        apply_at(&mut manager, &b, IntentSource::Manual, now),
        refused(ManagerRefusal::HandoffRequired)
    );
    assert_eq!(second.state().acquisitions, 0);
    assert_eq!(
        apply_at(&mut manager, &a, IntentSource::Profile, now),
        invoked(ACK)
    );
    first.state().quiescent = false;
    assert_eq!(
        manager.release(&physical),
        Err(ManagerRefusal::ReconciliationRequired)
    );
    assert_eq!(
        acquire_at(&mut manager, &b, IntentSource::Manual, now + SLOW),
        Err(ManagerRefusal::ReconciliationRequired)
    );
    assert_eq!(second.state().acquisitions, 0);
    first.state().quiescent = true;
    manager.release(&physical).unwrap();
    // Preferred-backend transition never automatically acquires or applies.
    manager
        .set_backend_priority(&id("synthetic-second"), 0)
        .unwrap();
    manager.set_backend_priority(&id("openrgb"), 1).unwrap();
    assert_eq!(manager.preferred_alias(&physical), Ok(b.clone()));
    assert_eq!(
        acquire_at(&mut manager, &b, IntentSource::Manual, now + FAST),
        Err(ManagerRefusal::RateLimited)
    );
    assert_eq!(second.state().acquisitions, 0);
    assert_eq!(
        acquire_at(&mut manager, &b, IntentSource::Manual, now + SLOW),
        Ok(())
    );
    assert!(second.state().mutations.is_empty());
    assert_eq!(
        apply_at(&mut manager, &b, IntentSource::Manual, now + SLOW),
        invoked(ACK)
    );
    assert_eq!(first.state().mutations.len(), 1);
    assert_eq!(second.state().mutations.len(), 1);
}

#[test]
fn intent_priorities_do_not_bypass_lease_or_automatically_replay() {
    let Setup {
        mut manager,
        first,
        second,
        a,
        b,
        physical,
        now,
    } = Setup::new();
    acquire_at(&mut manager, &a, IntentSource::Effect, now).unwrap();
    assert_eq!(
        apply_at(&mut manager, &a, IntentSource::Automation, now),
        refused(ManagerRefusal::PriorityDenied)
    );
    assert_eq!(
        apply_at(&mut manager, &a, IntentSource::Profile, now),
        invoked(ACK)
    );
    assert_eq!(
        apply_at(&mut manager, &a, IntentSource::Effect, now + SLOW),
        refused(ManagerRefusal::PriorityDenied)
    );
    assert_eq!(
        apply_at(&mut manager, &a, IntentSource::Manual, now + SLOW),
        invoked(ACK)
    );
    assert_eq!(
        apply_at(&mut manager, &a, IntentSource::Profile, now + SLOW + SLOW),
        refused(ManagerRefusal::PriorityDenied)
    );
    assert_eq!(
        apply_at(&mut manager, &b, IntentSource::Manual, now + SLOW + SLOW),
        refused(ManagerRefusal::HandoffRequired)
    );
    assert_eq!(
        manager.status(&physical),
        ManagerStatus::Owned {
            alias: a.clone(),
            source: IntentSource::Manual
        }
    );
    assert_eq!(first.state().mutations.len(), 2);
    assert_eq!(second.state().acquisitions, 0);
}

#[test]
fn acquisition_initialization_is_accounted_and_uncertain_custody_is_retained() {
    let Setup {
        mut manager,
        first,
        a,
        physical,
        now,
        ..
    } = Setup::new();
    first.state().acquisition = AcquisitionEvidence::Initialized;
    acquire_at(&mut manager, &a, IntentSource::Manual, now).unwrap();
    assert_eq!(
        apply_at(&mut manager, &a, IntentSource::Manual, now + FAST),
        refused(ManagerRefusal::RateLimited)
    );
    assert!(first.state().mutations.is_empty());
    assert_eq!(
        apply_at(&mut manager, &a, IntentSource::Manual, now + SLOW),
        invoked(ACK)
    );
    manager.release(&physical).unwrap();
    assert_eq!(
        acquire_at(&mut manager, &a, IntentSource::Manual, now + SLOW),
        Err(ManagerRefusal::RateLimited)
    );
    let Setup {
        mut manager,
        first,
        second,
        a,
        b,
        physical,
        now,
    } = Setup::new();
    first.state().acquisition = AcquisitionEvidence::Uncertain;
    first.state().quiescent = false;
    assert_eq!(
        acquire_at(&mut manager, &a, IntentSource::Manual, now),
        Err(ManagerRefusal::ReconciliationRequired)
    );
    assert!(first.state().leased);
    assert_eq!(manager.status(&physical), ManagerStatus::Quarantined);
    assert_eq!(
        manager.release(&physical),
        Err(ManagerRefusal::ReconciliationRequired)
    );
    assert_eq!(
        acquire_at(&mut manager, &b, IntentSource::Manual, now + SLOW),
        Err(ManagerRefusal::ReconciliationRequired)
    );
    assert_eq!(second.state().acquisitions, 0);
    let Setup {
        mut manager,
        first,
        a,
        physical,
        now,
        ..
    } = Setup::new();
    first.state().denial = Some(BackendRefusal::AuthorityRequired);
    assert_eq!(
        acquire_at(&mut manager, &a, IntentSource::Manual, now),
        Err(ManagerRefusal::Backend(BackendRefusal::AuthorityRequired))
    );
    assert_eq!(manager.status(&physical), ManagerStatus::Idle);
    assert!(!first.state().leased);
}

#[test]
fn cancellation_before_invocation_is_inert_and_backend_delay_extends_cooldown() {
    let Setup {
        mut manager,
        first,
        a,
        now,
        ..
    } = Setup::new();
    acquire_at(&mut manager, &a, IntentSource::Manual, now).unwrap();
    assert_eq!(
        manager
            .apply_with_clock(
                &a,
                IntentSource::Manual,
                COLOR,
                &AtomicBool::new(true),
                || now
            )
            .outcome,
        refused(ManagerRefusal::Cancelled)
    );
    assert!(first.state().mutations.is_empty());
    let mut time = [now, now + SLOW].into_iter();
    assert_eq!(
        manager
            .apply_with_clock(
                &a,
                IntentSource::Manual,
                COLOR,
                &AtomicBool::new(false),
                || time.next().unwrap()
            )
            .outcome,
        invoked(ACK)
    );
    assert_eq!(
        apply_at(&mut manager, &a, IntentSource::Manual, now + SLOW),
        refused(ManagerRefusal::RateLimited)
    );
    assert_eq!(
        apply_at(&mut manager, &a, IntentSource::Manual, now + SLOW + SLOW),
        invoked(ACK)
    );
}

#[test]
fn cancelled_or_late_acquisition_retains_custody_and_never_arms() {
    for case in 0..3 {
        let Setup {
            mut manager,
            first,
            second,
            a,
            b,
            physical,
            now,
        } = Setup::new();
        let cancel = AtomicBool::new(case == 0);
        first.state().cancel_during_acquire = case == 1;
        first.state().acquisition = AcquisitionEvidence::Initialized;
        first.state().quiescent = false;
        let mut times = [
            now,
            if case == 2 {
                now + ACQUISITION_BUDGET
            } else {
                now
            },
        ]
        .into_iter();
        let result =
            manager.acquire_with_clock(&a, IntentSource::Manual, &cancel, || times.next().unwrap());
        if case == 0 {
            assert_eq!(result, Err(ManagerRefusal::Cancelled));
            assert_eq!(first.state().acquisitions, 0);
        } else {
            assert_eq!(result, Err(ManagerRefusal::ReconciliationRequired));
            assert!(first.state().leased);
            assert_eq!(manager.status(&physical), ManagerStatus::Quarantined);
            assert_eq!(
                manager.release(&physical),
                Err(ManagerRefusal::ReconciliationRequired)
            );
            assert_eq!(
                acquire_at(
                    &mut manager,
                    &b,
                    IntentSource::Manual,
                    now + ACQUISITION_BUDGET + SLOW
                ),
                Err(ManagerRefusal::ReconciliationRequired)
            );
        }
        assert!(first.state().mutations.is_empty());
        assert_eq!(second.state().acquisitions, 0);
    }
}

#[test]
fn acquisition_status_callback_cannot_arm_after_deadline_or_cancellation() {
    for late in [false, true] {
        let Setup {
            mut manager,
            first,
            a,
            b,
            physical,
            now,
            ..
        } = Setup::new();
        let cancel = Arc::new(AtomicBool::new(false));
        first.state().acquisition = AcquisitionEvidence::Initialized;
        first.state().quiescent = false;
        if !late {
            first.state().cancel_on_state = Some(cancel.clone());
        }
        let terminal = if late {
            now + ACQUISITION_BUDGET
        } else {
            now + FAST
        };
        let mut times = [now, now, terminal].into_iter();
        assert_eq!(
            manager.acquire_with_clock(&a, IntentSource::Manual, &cancel, || times.next().unwrap()),
            Err(ManagerRefusal::ReconciliationRequired)
        );
        assert!(first.state().leased);
        assert_eq!(manager.status(&physical), ManagerStatus::Quarantined);
        assert_eq!(
            manager.release(&physical),
            Err(ManagerRefusal::ReconciliationRequired)
        );
        first.state().quiescent = true;
        manager.release(&physical).unwrap();
        assert_eq!(
            acquire_at(&mut manager, &b, IntentSource::Manual, terminal),
            Err(ManagerRefusal::RateLimited)
        );
        assert!(first.state().mutations.is_empty());
    }
}
