use super::*;

#[test]
fn identity_collision_quarantines_all_claimed_keys_and_rebind_carries_cooldown() {
    let Setup {
        mut manager,
        first,
        second,
        a,
        b,
        physical,
        now,
    } = Setup::new();
    let other = key("other-physical");
    let c = alias("synthetic-second", "other-alias");
    register(&mut manager, &c, &other);
    acquire_at(&mut manager, &a, IntentSource::Manual, now).unwrap();
    assert_eq!(
        apply_at(&mut manager, &a, IntentSource::Manual, now),
        invoked(ACK)
    );
    assert_eq!(
        manager.register_verified_alias(proof(&a, &other, StaticColor::Supported)),
        Err(ManagerRefusal::Identity(IdentityError::Ambiguous))
    );
    assert_eq!(manager.status(&physical), ManagerStatus::Ambiguous);
    assert_eq!(manager.status(&other), ManagerStatus::Ambiguous);
    assert_eq!(
        acquire_at(&mut manager, &b, IntentSource::Manual, now + SLOW),
        Err(ManagerRefusal::Identity(IdentityError::Ambiguous))
    );
    assert_eq!(
        acquire_at(&mut manager, &c, IntentSource::Manual, now + SLOW),
        Err(ManagerRefusal::Identity(IdentityError::Ambiguous))
    );
    assert_eq!(
        manager.rebind_verified_alias(proof(&a, &other, StaticColor::Supported)),
        Err(ManagerRefusal::ReconciliationRequired)
    );
    first.state().quiescent = false;
    assert_eq!(
        manager.release(&physical),
        Err(ManagerRefusal::ReconciliationRequired)
    );
    first.state().quiescent = true;
    manager.release(&physical).unwrap();
    manager
        .rebind_verified_alias(proof(&a, &other, StaticColor::Supported))
        .unwrap();
    assert_eq!(
        acquire_at(&mut manager, &c, IntentSource::Manual, now + SLOW),
        Err(ManagerRefusal::Identity(IdentityError::Unverified))
    );
    register(&mut manager, &c, &other);
    assert_eq!(
        acquire_at(&mut manager, &c, IntentSource::Manual, now + FAST),
        Err(ManagerRefusal::RateLimited)
    );
    assert_eq!(
        acquire_at(&mut manager, &c, IntentSource::Manual, now + SLOW),
        Ok(())
    );
    assert_eq!(second.state().acquisitions, 1);
    assert!(second.state().mutations.is_empty());
}

#[test]
fn unknown_unsupported_and_changed_capabilities_are_never_promoted_by_manager() {
    let Setup {
        mut manager,
        first,
        a,
        b,
        physical,
        now,
        ..
    } = Setup::new();
    manager
        .register_verified_alias(proof(&a, &physical, StaticColor::Unknown))
        .unwrap();
    assert_eq!(
        acquire_at(&mut manager, &a, IntentSource::Manual, now),
        Err(ManagerRefusal::UnknownCapability)
    );
    manager
        .register_verified_alias(proof(&a, &physical, StaticColor::Unsupported))
        .unwrap();
    assert_eq!(
        acquire_at(&mut manager, &a, IntentSource::Profile, now),
        Err(ManagerRefusal::Unsupported)
    );
    assert_eq!(first.state().acquisitions, 0);
    manager
        .register_verified_alias(proof(&a, &physical, StaticColor::Supported))
        .unwrap();
    acquire_at(&mut manager, &a, IntentSource::Manual, now).unwrap();
    manager
        .register_verified_alias(proof(&a, &physical, StaticColor::Unknown))
        .unwrap();
    assert_eq!(manager.status(&physical), ManagerStatus::Quarantined);
    assert_eq!(
        apply_at(&mut manager, &a, IntentSource::Manual, now),
        refused(ManagerRefusal::UnknownCapability)
    );
    assert_eq!(
        acquire_at(&mut manager, &b, IntentSource::Manual, now),
        Err(ManagerRefusal::ReconciliationRequired)
    );
    assert!(first.state().mutations.is_empty());
}

#[test]
fn explicit_preference_ties_deny_automatic_selection_and_distinct_devices_are_independent() {
    let Setup {
        mut manager,
        first,
        second,
        a,
        b,
        physical,
        now,
    } = Setup::new();
    manager
        .set_backend_priority(&id("synthetic-second"), 0)
        .unwrap();
    assert_eq!(
        manager.preferred_alias(&physical),
        Err(ManagerRefusal::AmbiguousPreference)
    );
    assert_eq!(first.state().acquisitions, 0);
    assert_eq!(second.state().acquisitions, 0);
    let other = key("other-physical");
    manager
        .rebind_verified_alias(proof(&b, &other, StaticColor::Supported))
        .unwrap();
    register(&mut manager, &a, &physical);
    acquire_at(&mut manager, &a, IntentSource::Profile, now).unwrap();
    acquire_at(&mut manager, &b, IntentSource::Effect, now).unwrap();
    assert_eq!(
        apply_at(&mut manager, &a, IntentSource::Profile, now),
        invoked(ACK)
    );
    assert_eq!(
        apply_at(&mut manager, &b, IntentSource::Effect, now),
        invoked(ACK)
    );
    assert_eq!(first.state().mutations.len(), 1);
    assert_eq!(second.state().mutations.len(), 1);
}

#[test]
fn binding_capacity_overflow_latches_global_stop_without_discarding_custody() {
    let Setup {
        mut manager,
        first,
        a,
        physical,
        now,
        ..
    } = Setup::new();
    acquire_at(&mut manager, &a, IntentSource::Manual, now).unwrap();
    // Two aliases already present. Registry permits at most 1024 aliases.
    for index in 0..1022 {
        assert_eq!(
            manager.register_verified_alias(proof(
                &alias("openrgb", &format!("new-{index}")),
                &key(&format!("other-{index}")),
                StaticColor::Unknown
            )),
            Ok(())
        );
    }
    assert_eq!(
        manager.register_verified_alias(proof(
            &alias("openrgb", "overflow"),
            &key("overflow"),
            StaticColor::Supported
        )),
        Err(ManagerRefusal::Identity(IdentityError::CapacityExceeded))
    );
    assert_eq!(manager.status(&physical), ManagerStatus::Quarantined);
    assert_eq!(
        apply_at(&mut manager, &a, IntentSource::Manual, now),
        refused(ManagerRefusal::ReconciliationRequired)
    );
    assert!(first.state().leased);
    assert!(first.state().mutations.is_empty());
    assert_eq!(manager.release(&physical), Ok(()));
    assert!(!first.state().leased);
}

#[test]
fn direct_busy_rebind_ingests_contradiction_and_quarantines_all_affected_owners() {
    let Setup {
        mut manager,
        first,
        second,
        a,
        b,
        physical,
        now,
    } = Setup::new();
    let other = key("other-physical");
    let extra = alias("openrgb", "original-alternate");
    manager
        .rebind_verified_alias(proof(&b, &other, StaticColor::Supported))
        .unwrap();
    register(&mut manager, &a, &physical);
    register(&mut manager, &extra, &physical);
    acquire_at(&mut manager, &a, IntentSource::Manual, now).unwrap();
    acquire_at(&mut manager, &b, IntentSource::Manual, now).unwrap();
    assert_eq!(
        manager.rebind_verified_alias(proof(&a, &other, StaticColor::Supported)),
        Err(ManagerRefusal::ReconciliationRequired)
    );
    assert_eq!(manager.status(&physical), ManagerStatus::Ambiguous);
    assert_eq!(manager.status(&other), ManagerStatus::Ambiguous);
    for target in [&a, &b, &extra] {
        assert_eq!(
            apply_at(&mut manager, target, IntentSource::Manual, now),
            refused(ManagerRefusal::Identity(IdentityError::Ambiguous))
        );
    }
    assert!(first.state().leased && second.state().leased);
    manager.release(&physical).unwrap();
    manager.release(&other).unwrap();
    manager
        .rebind_verified_alias(proof(&a, &other, StaticColor::Supported))
        .unwrap();
    assert!(first.state().mutations.is_empty() && second.state().mutations.is_empty());
}

#[test]
fn direct_same_key_busy_rebind_retains_capability_downgrade() {
    let Setup {
        mut manager,
        first,
        a,
        b,
        physical,
        now,
        ..
    } = Setup::new();
    acquire_at(&mut manager, &a, IntentSource::Manual, now).unwrap();
    assert_eq!(
        manager.rebind_verified_alias(proof(&a, &physical, StaticColor::Unsupported)),
        Err(ManagerRefusal::ReconciliationRequired)
    );
    assert_eq!(manager.status(&physical), ManagerStatus::Quarantined);
    assert_eq!(
        apply_at(&mut manager, &a, IntentSource::Manual, now),
        refused(ManagerRefusal::Unsupported)
    );
    assert_eq!(
        apply_at(&mut manager, &b, IntentSource::Manual, now),
        refused(ManagerRefusal::ReconciliationRequired)
    );
    manager.release(&physical).unwrap();
    assert_eq!(
        acquire_at(&mut manager, &a, IntentSource::Manual, now + SLOW),
        Err(ManagerRefusal::Unsupported)
    );
    assert!(first.state().mutations.is_empty());
}
