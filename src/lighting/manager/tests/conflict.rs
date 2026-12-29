use super::*;

#[test]
fn external_conflict_requires_trusted_resolution_after_quiescence() {
    let Setup {
        mut manager,
        first,
        second,
        a,
        b,
        physical,
        now,
    } = Setup::new();
    acquire_at(&mut manager, &a, IntentSource::Manual, now).unwrap();
    assert_eq!(
        apply_at(&mut manager, &a, IntentSource::Manual, now),
        invoked(ACK)
    );
    manager
        .record_external_conflict(&physical, ConflictKind::ExternalWriterDetected)
        .unwrap();
    manager
        .record_external_conflict(&physical, ConflictKind::OwnershipUnknown)
        .unwrap();
    assert_eq!(
        manager.status(&physical),
        ManagerStatus::ExternalConflict(ConflictKind::ExternalWriterDetected)
    );
    assert_eq!(
        apply_at(&mut manager, &a, IntentSource::Manual, now + SLOW),
        refused(ManagerRefusal::ExternalConflict(
            ConflictKind::ExternalWriterDetected
        ))
    );
    assert_eq!(
        acquire_at(&mut manager, &b, IntentSource::Manual, now + SLOW),
        Err(ManagerRefusal::ExternalConflict(
            ConflictKind::ExternalWriterDetected
        ))
    );
    assert_eq!(manager.conflict_epoch(&physical), None);
    // Construct internal synthetic pre-quiescence tokens to independently
    // test stale evidence rejection in addition to the public challenge gate.
    let before_release = VerifiedConflictResolution {
        physical: physical.clone(),
        conflict_epoch: manager.slots.get(&physical).unwrap().conflict_epoch,
        scope: manager.scope.clone(),
    };
    let pre_release = VerifiedConflictResolution {
        physical: physical.clone(),
        conflict_epoch: before_release.conflict_epoch,
        scope: before_release.scope.clone(),
    };
    assert_eq!(
        manager.resolve_external_conflict(before_release),
        Err(ManagerRefusal::ReconciliationRequired)
    );
    first.state().quiescent = false;
    assert_eq!(
        manager.release(&physical),
        Err(ManagerRefusal::ReconciliationRequired)
    );
    assert_eq!(manager.conflict_epoch(&physical), None);
    first.state().quiescent = true;
    manager.release(&physical).unwrap();
    assert_eq!(
        manager.resolve_external_conflict(pre_release),
        Err(ManagerRefusal::StaleConflictEvidence)
    );
    assert_eq!(
        acquire_at(&mut manager, &a, IntentSource::Manual, now + SLOW),
        Err(ManagerRefusal::ExternalConflict(
            ConflictKind::ExternalWriterDetected
        ))
    );
    manager
        .resolve_external_conflict(clear(&manager, &physical))
        .unwrap();
    assert_eq!(
        apply_at(&mut manager, &a, IntentSource::Manual, now + SLOW),
        refused(ManagerRefusal::AuthorityRequired)
    );
    assert_eq!(second.state().acquisitions, 0);
    assert_eq!(first.state().mutations.len(), 1);
}

#[test]
fn unknown_rejection_and_revoked_authority_latch_quarantine_no_failover() {
    for evidence in [
        BackendEvidence::Submitted,
        BackendEvidence::Uncertain,
        BackendEvidence::Rejected(BackendRejection::NotAllowed),
        BackendEvidence::NotDispatched(BackendRefusal::ReconciliationRequired),
    ] {
        let Setup {
            mut manager,
            first,
            second,
            a,
            b,
            physical,
            now,
        } = Setup::new();
        acquire_at(&mut manager, &a, IntentSource::Profile, now).unwrap();
        first.state().outcome = evidence;
        assert_eq!(
            apply_at(&mut manager, &a, IntentSource::Profile, now),
            invoked(evidence)
        );
        assert_eq!(manager.status(&physical), ManagerStatus::Quarantined);
        first.state().outcome = ACK;
        assert_eq!(
            apply_at(&mut manager, &a, IntentSource::Manual, now + SLOW),
            refused(ManagerRefusal::ReconciliationRequired)
        );
        assert_eq!(
            acquire_at(&mut manager, &b, IntentSource::Manual, now + SLOW),
            Err(ManagerRefusal::ReconciliationRequired)
        );
        assert_eq!(first.state().mutations.len(), 1);
        assert_eq!(second.state().acquisitions, 0);
    }
    let Setup {
        mut manager,
        first,
        a,
        physical,
        now,
        ..
    } = Setup::new();
    acquire_at(&mut manager, &a, IntentSource::Manual, now).unwrap();
    first.state().state = SessionState::Unavailable;
    assert_eq!(
        apply_at(&mut manager, &a, IntentSource::Manual, now),
        refused(ManagerRefusal::ReconciliationRequired)
    );
    first.state().state = SessionState::Owned;
    assert_eq!(manager.status(&physical), ManagerStatus::Quarantined);
    assert!(first.state().mutations.is_empty());
}

#[test]
fn provider_mismatch_retains_unmatched_custody_and_quarantines_existing_owners() {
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
    manager
        .rebind_verified_alias(proof(&b, &other, StaticColor::Supported))
        .unwrap();
    register(&mut manager, &a, &physical);
    acquire_at(&mut manager, &a, IntentSource::Manual, now).unwrap();
    second.state().wrong_alias = Some(a.clone());
    second.state().quiescent = false;
    assert_eq!(
        acquire_at(&mut manager, &b, IntentSource::Profile, now),
        Err(ManagerRefusal::ProviderBindingMismatch)
    );
    assert_eq!(manager.status(&physical), ManagerStatus::Quarantined);
    assert!(second.state().leased);
    assert_eq!(
        apply_at(&mut manager, &a, IntentSource::Manual, now + FAST),
        refused(ManagerRefusal::ReconciliationRequired)
    );
    assert_eq!(
        manager.release_unmatched(),
        Err(ManagerRefusal::ReconciliationRequired)
    );
    second.state().quiescent = true;
    manager.release_unmatched().unwrap();
    assert!(!second.state().leased);
    assert_eq!(manager.status(&physical), ManagerStatus::Quarantined);
    assert_eq!(manager.release(&physical), Ok(()));
    assert_eq!(manager.status(&physical), ManagerStatus::Unverified);
    register(&mut manager, &a, &physical);
    assert_eq!(
        acquire_at(&mut manager, &a, IntentSource::Manual, now),
        Err(ManagerRefusal::RateLimited)
    );
    assert_eq!(
        acquire_at(&mut manager, &a, IntentSource::Manual, now + FAST),
        Ok(())
    );
    assert!(first.state().mutations.is_empty());
    assert!(second.state().mutations.is_empty());
}

#[test]
fn conflict_rebinding_cannot_erase_negative_evidence() {
    let Setup {
        mut manager,
        a,
        b,
        physical,
        now,
        ..
    } = Setup::new();
    let other = key("replacement-physical");
    manager
        .record_external_conflict(&physical, ConflictKind::AuthorityRevoked)
        .unwrap();
    manager
        .rebind_verified_alias(proof(&a, &other, StaticColor::Supported))
        .unwrap();
    assert_eq!(
        acquire_at(&mut manager, &a, IntentSource::Manual, now),
        Err(ManagerRefusal::ExternalConflict(
            ConflictKind::AuthorityRevoked
        ))
    );
    assert_eq!(
        acquire_at(&mut manager, &b, IntentSource::Manual, now),
        Err(ManagerRefusal::Identity(IdentityError::Unverified))
    );
    register(&mut manager, &b, &physical);
    assert_eq!(
        acquire_at(&mut manager, &b, IntentSource::Manual, now),
        Err(ManagerRefusal::ExternalConflict(
            ConflictKind::AuthorityRevoked
        ))
    );
}

#[test]
fn old_conflict_resolution_cannot_clear_a_new_negative_report() {
    let Setup {
        mut manager,
        a,
        physical,
        now,
        ..
    } = Setup::new();
    manager
        .record_external_conflict(&physical, ConflictKind::OwnershipUnknown)
        .unwrap();
    let stale = clear(&manager, &physical);
    manager
        .record_external_conflict(&physical, ConflictKind::AuthorityRevoked)
        .unwrap();
    assert_eq!(
        manager.resolve_external_conflict(stale),
        Err(ManagerRefusal::StaleConflictEvidence)
    );
    assert_eq!(
        acquire_at(&mut manager, &a, IntentSource::Manual, now),
        Err(ManagerRefusal::ExternalConflict(
            ConflictKind::AuthorityRevoked
        ))
    );
    manager
        .resolve_external_conflict(clear(&manager, &physical))
        .unwrap();
    assert_eq!(manager.status(&physical), ManagerStatus::Idle);
}

#[test]
fn conflict_resolution_is_scoped_to_its_manager_not_an_epoch_from_another_instance() {
    let mut first = Setup::new();
    let mut second = Setup::new();
    first
        .manager
        .record_external_conflict(&first.physical, ConflictKind::OwnershipUnknown)
        .unwrap();
    second
        .manager
        .record_external_conflict(&second.physical, ConflictKind::AuthorityRevoked)
        .unwrap();
    let foreign = clear(&first.manager, &first.physical);
    assert_eq!(
        second.manager.resolve_external_conflict(foreign),
        Err(ManagerRefusal::StaleConflictEvidence)
    );
    assert_eq!(
        second.manager.status(&second.physical),
        ManagerStatus::ExternalConflict(ConflictKind::AuthorityRevoked)
    );
}

#[test]
fn invalid_backend_rate_never_creates_a_fictional_cooldown_after_quiescence() {
    let Setup {
        mut manager,
        first,
        a,
        physical,
        now,
        ..
    } = Setup::new();
    first.state().interval = Duration::ZERO;
    assert_eq!(
        acquire_at(&mut manager, &a, IntentSource::Manual, now),
        Err(ManagerRefusal::ProviderBindingMismatch)
    );
    manager.release_unmatched().unwrap();
    register(&mut manager, &a, &physical);
    assert_eq!(
        acquire_at(
            &mut manager,
            &a,
            IntentSource::Manual,
            now + Duration::from_secs(60)
        ),
        Err(ManagerRefusal::RateLimited)
    );
    assert_eq!(first.state().acquisitions, 1);
    assert!(first.state().mutations.is_empty());
}

#[test]
fn rebind_invalidates_source_and_destination_conflict_resolutions() {
    let Setup {
        mut manager,
        a,
        b,
        physical,
        ..
    } = Setup::new();
    let dest = key("other-physical");
    let other = alias("openrgb", "other-target");
    register(&mut manager, &other, &dest);
    manager
        .record_external_conflict(&physical, ConflictKind::ExternalWriterDetected)
        .unwrap();
    manager
        .record_external_conflict(&dest, ConflictKind::AuthorityRevoked)
        .unwrap();
    let old_source = clear(&manager, &physical);
    let old_dest = clear(&manager, &dest);
    manager
        .rebind_verified_alias(proof(&a, &dest, StaticColor::Supported))
        .unwrap();
    register(&mut manager, &b, &physical); // other source alias needed its own fresh proof.
    register(&mut manager, &other, &dest);
    assert_eq!(
        manager.resolve_external_conflict(old_source),
        Err(ManagerRefusal::StaleConflictEvidence)
    );
    assert_eq!(
        manager.resolve_external_conflict(old_dest),
        Err(ManagerRefusal::StaleConflictEvidence)
    );
    assert_eq!(
        manager.status(&physical),
        ManagerStatus::ExternalConflict(ConflictKind::ExternalWriterDetected)
    );
    assert_eq!(
        manager.status(&dest),
        ManagerStatus::ExternalConflict(ConflictKind::AuthorityRevoked)
    );
    manager
        .resolve_external_conflict(clear(&manager, &physical))
        .unwrap();
    manager
        .resolve_external_conflict(clear(&manager, &dest))
        .unwrap();
    assert_eq!(manager.status(&physical), ManagerStatus::Idle);
    assert_eq!(manager.status(&dest), ManagerStatus::Idle);
}

#[test]
fn unmatched_custody_invalidates_preexisting_conflict_resolution_scope() {
    let Setup {
        mut manager,
        second,
        a,
        b,
        physical,
        now,
        ..
    } = Setup::new();
    let other = key("unmatched-target");
    manager
        .rebind_verified_alias(proof(&b, &other, StaticColor::Supported))
        .unwrap();
    register(&mut manager, &a, &physical);
    manager
        .record_external_conflict(&physical, ConflictKind::ExternalWriterDetected)
        .unwrap();
    let old = clear(&manager, &physical);
    second.state().wrong_key = Some(physical.clone());
    assert_eq!(
        acquire_at(&mut manager, &b, IntentSource::Profile, now),
        Err(ManagerRefusal::ProviderBindingMismatch)
    );
    manager.release_unmatched().unwrap();
    register(&mut manager, &a, &physical);
    assert_eq!(
        manager.resolve_external_conflict(old),
        Err(ManagerRefusal::StaleConflictEvidence)
    );
    assert_eq!(
        manager.status(&physical),
        ManagerStatus::ExternalConflict(ConflictKind::ExternalWriterDetected)
    );
    manager
        .resolve_external_conflict(clear(&manager, &physical))
        .unwrap();
}

#[test]
fn negative_conflict_at_slot_capacity_latches_global_stop_and_retains_custody() {
    let Setup {
        mut manager,
        first,
        second,
        a,
        b,
        physical,
        now,
    } = Setup::new();
    let idle = key("idle-historical");
    let conflict_key = key("new-conflicted");
    let conflicted_alias = alias("openrgb", "new-conflicted");
    manager
        .rebind_verified_alias(proof(&b, &idle, StaticColor::Supported))
        .unwrap();
    register(&mut manager, &a, &physical);
    register(&mut manager, &conflicted_alias, &conflict_key);
    acquire_at(&mut manager, &a, IntentSource::Manual, now).unwrap();
    manager.slot(&idle).unwrap();
    for index in 0..MAX_PHYSICAL_SLOTS - 2 {
        manager.slot(&key(&format!("historical-{index}"))).unwrap();
    }
    assert_eq!(manager.slots.len(), MAX_PHYSICAL_SLOTS);
    assert_eq!(
        manager.record_external_conflict(&conflict_key, ConflictKind::ExternalWriterDetected),
        Err(ManagerRefusal::CapacityExceeded)
    );
    assert_eq!(manager.status(&physical), ManagerStatus::Quarantined);
    assert_eq!(
        manager.rebind_verified_alias(proof(&conflicted_alias, &idle, StaticColor::Supported)),
        Err(ManagerRefusal::ReconciliationRequired)
    );
    assert_eq!(
        acquire_at(&mut manager, &b, IntentSource::Manual, now),
        Err(ManagerRefusal::ReconciliationRequired)
    );
    assert_eq!(
        apply_at(&mut manager, &a, IntentSource::Manual, now),
        refused(ManagerRefusal::ReconciliationRequired)
    );
    assert!(first.state().leased);
    assert_eq!(second.state().acquisitions, 0);
    assert!(first.state().mutations.is_empty());
    manager.release(&physical).unwrap();
    assert!(!first.state().leased);
    assert_eq!(
        acquire_at(&mut manager, &b, IntentSource::Manual, now),
        Err(ManagerRefusal::ReconciliationRequired)
    );
}

#[test]
fn rebind_at_slot_capacity_cannot_revive_old_mapping_after_cooldown() {
    let Setup {
        mut manager,
        first,
        second,
        a,
        b,
        physical,
        now,
    } = Setup::new();
    let unrelated = key("unrelated-active");
    let replacement = key("new-replacement");
    manager
        .rebind_verified_alias(proof(&b, &unrelated, StaticColor::Supported))
        .unwrap();
    register(&mut manager, &a, &physical);
    acquire_at(&mut manager, &a, IntentSource::Manual, now).unwrap();
    assert_eq!(
        apply_at(&mut manager, &a, IntentSource::Manual, now),
        invoked(ACK)
    );
    manager.release(&physical).unwrap();
    acquire_at(&mut manager, &b, IntentSource::Manual, now).unwrap();
    for index in 0..MAX_PHYSICAL_SLOTS - 2 {
        manager.slot(&key(&format!("historical-{index}"))).unwrap();
    }
    assert_eq!(
        manager.rebind_verified_alias(proof(&a, &replacement, StaticColor::Supported)),
        Err(ManagerRefusal::CapacityExceeded)
    );
    assert_eq!(manager.status(&unrelated), ManagerStatus::Quarantined);
    assert_eq!(
        acquire_at(&mut manager, &a, IntentSource::Manual, now + SLOW),
        Err(ManagerRefusal::ReconciliationRequired)
    );
    assert_eq!(
        apply_at(&mut manager, &b, IntentSource::Manual, now + SLOW),
        refused(ManagerRefusal::ReconciliationRequired)
    );
    assert!(second.state().leased);
    assert_eq!(first.state().mutations.len(), 1);
    assert!(second.state().mutations.is_empty());
    manager.release(&unrelated).unwrap();
}

#[test]
fn retained_historical_slot_records_negative_evidence_without_current_alias() {
    let Setup {
        mut manager,
        a,
        b,
        physical,
        now,
        ..
    } = Setup::new();
    let replacement = key("replacement");
    manager
        .record_external_conflict(&physical, ConflictKind::OwnershipUnknown)
        .unwrap();
    manager
        .rebind_verified_alias(proof(&a, &replacement, StaticColor::Supported))
        .unwrap();
    manager
        .rebind_verified_alias(proof(&b, &replacement, StaticColor::Supported))
        .unwrap();
    assert!(!manager.identities.known(&physical));
    let stale = clear(&manager, &physical);
    manager
        .record_external_conflict(&physical, ConflictKind::AuthorityRevoked)
        .unwrap();
    let fresh = alias("openrgb", "fresh-historical");
    register(&mut manager, &fresh, &physical);
    assert_eq!(
        manager.resolve_external_conflict(stale),
        Err(ManagerRefusal::StaleConflictEvidence)
    );
    assert_eq!(
        acquire_at(&mut manager, &fresh, IntentSource::Manual, now),
        Err(ManagerRefusal::ExternalConflict(
            ConflictKind::AuthorityRevoked
        ))
    );
    manager
        .resolve_external_conflict(clear(&manager, &physical))
        .unwrap();
}

#[test]
fn unmatched_custody_retains_incoming_binding_conflict_until_independent_rebind() {
    for use_rebind in [false, true] {
        let Setup {
            mut manager,
            second,
            a,
            b,
            physical,
            now,
            ..
        } = Setup::new();
        let other = key("other-physical");
        let replacement = key("verified-contradiction");
        manager
            .rebind_verified_alias(proof(&b, &other, StaticColor::Supported))
            .unwrap();
        register(&mut manager, &a, &physical);
        second.state().wrong_key = Some(physical.clone());
        assert_eq!(
            acquire_at(&mut manager, &b, IntentSource::Manual, now),
            Err(ManagerRefusal::ProviderBindingMismatch)
        );
        let contradictory = proof(&a, &replacement, StaticColor::Supported);
        let result = if use_rebind {
            manager.rebind_verified_alias(contradictory)
        } else {
            manager.register_verified_alias(contradictory)
        };
        assert_eq!(result, Err(ManagerRefusal::ReconciliationRequired));
        manager
            .record_external_conflict(&replacement, ConflictKind::AuthorityRevoked)
            .unwrap();
        manager.release_unmatched().unwrap();
        assert_eq!(manager.status(&physical), ManagerStatus::Ambiguous);
        assert_eq!(manager.status(&replacement), ManagerStatus::Ambiguous);
        assert_eq!(
            acquire_at(&mut manager, &b, IntentSource::Manual, now + SLOW),
            Err(ManagerRefusal::Identity(IdentityError::Unverified))
        );
        manager
            .rebind_verified_alias(proof(&a, &replacement, StaticColor::Supported))
            .unwrap();
        assert_eq!(
            acquire_at(&mut manager, &a, IntentSource::Manual, now + SLOW),
            Err(ManagerRefusal::ExternalConflict(
                ConflictKind::AuthorityRevoked
            ))
        );
        assert_eq!(second.state().acquisitions, 1);
    }
}

#[test]
fn unmatched_recovery_requires_fresh_clearance_after_incoming_evidence_and_release() {
    let Setup {
        mut manager,
        second,
        a,
        b,
        physical,
        now,
        ..
    } = Setup::new();
    let other = key("other-physical");
    manager
        .rebind_verified_alias(proof(&b, &other, StaticColor::Supported))
        .unwrap();
    register(&mut manager, &a, &physical);
    manager
        .record_external_conflict(&physical, ConflictKind::AuthorityRevoked)
        .unwrap();
    second.state().wrong_key = Some(physical.clone());
    assert_eq!(
        acquire_at(&mut manager, &b, IntentSource::Manual, now),
        Err(ManagerRefusal::ProviderBindingMismatch)
    );
    assert_eq!(manager.conflict_epoch(&physical), None);
    let epoch = manager.slots.get(&physical).unwrap().conflict_epoch;
    // Internal synthetic tokens deliberately bypass the now unavailable
    // challenge to verify both scope transitions in addition to the API gate.
    let before_evidence = VerifiedConflictResolution {
        physical: physical.clone(),
        conflict_epoch: epoch,
        scope: manager.scope.clone(),
    };
    assert_eq!(
        manager.rebind_verified_alias(proof(&a, &physical, StaticColor::Unsupported)),
        Err(ManagerRefusal::ReconciliationRequired)
    );
    assert!(!Arc::ptr_eq(&before_evidence.scope, &manager.scope));
    let before_release = VerifiedConflictResolution {
        physical: physical.clone(),
        conflict_epoch: epoch,
        scope: manager.scope.clone(),
    };
    assert_eq!(manager.conflict_epoch(&physical), None);
    manager.release_unmatched().unwrap();
    assert!(!Arc::ptr_eq(&before_release.scope, &manager.scope));
    register(&mut manager, &a, &physical);
    for stale in [before_evidence, before_release] {
        assert_eq!(
            manager.resolve_external_conflict(stale),
            Err(ManagerRefusal::StaleConflictEvidence)
        );
    }
    assert_eq!(
        acquire_at(&mut manager, &a, IntentSource::Manual, now + SLOW),
        Err(ManagerRefusal::ExternalConflict(
            ConflictKind::AuthorityRevoked
        ))
    );
    manager
        .resolve_external_conflict(clear(&manager, &physical))
        .unwrap();
}
