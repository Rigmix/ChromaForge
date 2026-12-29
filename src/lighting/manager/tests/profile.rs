use super::*;
use crate::profiles::{
    MAX_PROFILE_MAPPINGS, NamedProfile, ProfileDraft, ProfileId, ProfileName, ProfileRevision,
};

fn profile(mappings: impl IntoIterator<Item = (QualifiedDeviceId, Rgb)>) -> NamedProfile {
    NamedProfile::from_record(
        ProfileId::parse(41).unwrap(),
        ProfileRevision::parse(7).unwrap(),
        ProfileDraft::new(ProfileName::parse("desk").unwrap(), mappings).unwrap(),
    )
}

fn apply_profile_at(
    manager: &mut LightingManager,
    profile: &NamedProfile,
    now: Instant,
    cancel: &AtomicBool,
) -> ProfileApplyReport {
    manager.apply_profile_with_clock(profile, cancel, || now)
}

fn row(report: &ProfileApplyReport, target: &QualifiedDeviceId) -> ManagerOutcome {
    report
        .targets
        .iter()
        .find(|row| row.target == *target)
        .unwrap()
        .result
        .outcome
}

#[test]
fn partial_result_covers_each_exact_target_and_revision_without_implicit_acquisition() {
    let Setup {
        mut manager,
        first,
        second,
        a,
        b,
        now,
        ..
    } = Setup::new();
    let different = key("physical-other");
    let unsupported = alias("openrgb", "unsupported");
    let absent = alias("openrgb", "absent");
    let unleased = alias("openrgb", "unleased");
    let unknown = alias("openrgb", "unknown-capability");
    let c = alias("synthetic-second", "other");
    register(&mut manager, &c, &different);
    register(&mut manager, &unleased, &key("unleased"));
    manager
        .register_verified_alias(proof(
            &unsupported,
            &key("unsupported"),
            StaticColor::Unsupported,
        ))
        .unwrap();
    manager
        .register_verified_alias(proof(
            &unknown,
            &key("unknown-capability"),
            StaticColor::Unknown,
        ))
        .unwrap();
    acquire_at(&mut manager, &a, IntentSource::Profile, now).unwrap();
    acquire_at(&mut manager, &c, IntentSource::Effect, now).unwrap();
    first.state().outcome = BackendEvidence::Uncertain;
    first.state().quiescent = false;
    let distinct = Rgb {
        red: 255,
        green: 0,
        blue: 1,
    };
    let desired = profile([
        (c.clone(), distinct),
        (b.clone(), COLOR),
        (unknown.clone(), COLOR),
        (unleased.clone(), COLOR),
        (unsupported.clone(), COLOR),
        (absent.clone(), COLOR),
        (a.clone(), COLOR),
    ]);
    let cancel = AtomicBool::new(false);
    let report = apply_profile_at(&mut manager, &desired, now, &cancel);
    assert_eq!(report.profile_id, desired.id());
    assert_eq!(report.revision, desired.revision());
    assert_eq!(
        report
            .targets
            .iter()
            .map(|row| (&row.target, &row.result.desired))
            .collect::<Vec<_>>(),
        desired.desired().mappings().iter().collect::<Vec<_>>()
    );
    assert_eq!(row(&report, &a), invoked(BackendEvidence::Uncertain));
    assert_eq!(
        row(&report, &b),
        refused(ManagerRefusal::ReconciliationRequired)
    );
    assert_eq!(row(&report, &c), invoked(ACK));
    assert_eq!(
        row(&report, &unsupported),
        refused(ManagerRefusal::Unsupported)
    );
    assert_eq!(
        row(&report, &unknown),
        refused(ManagerRefusal::UnknownCapability)
    );
    assert_eq!(
        row(&report, &absent),
        refused(ManagerRefusal::Identity(IdentityError::Unknown))
    );
    assert_eq!(
        row(&report, &unleased),
        refused(ManagerRefusal::AuthorityRequired)
    );
    assert_eq!(first.state().mutations, vec![(a, COLOR)]);
    assert_eq!(second.state().mutations, vec![(c, distinct)]);
    assert_eq!(first.state().acquisitions, 1);
    assert_eq!(second.state().acquisitions, 1);
    assert_eq!(first.state().releases, 0);
    assert_eq!(second.state().releases, 0);
}

#[test]
fn explicit_reapplication_obeys_rate_manual_priority_and_alias_handoff() {
    let Setup {
        mut manager,
        first,
        second,
        a,
        b,
        now,
        ..
    } = Setup::new();
    acquire_at(&mut manager, &a, IntentSource::Profile, now).unwrap();
    let desired = profile([(b.clone(), COLOR), (a.clone(), COLOR)]);
    let cancel = AtomicBool::new(false);
    let first_report = apply_profile_at(&mut manager, &desired, now, &cancel);
    assert_eq!(row(&first_report, &a), invoked(ACK));
    assert_eq!(
        row(&first_report, &b),
        refused(ManagerRefusal::HandoffRequired)
    );
    let early = apply_profile_at(&mut manager, &desired, now + FAST, &cancel);
    assert_eq!(row(&early, &a), refused(ManagerRefusal::RateLimited));
    let later = apply_profile_at(&mut manager, &desired, now + SLOW, &cancel);
    assert_eq!(row(&later, &a), invoked(ACK));
    assert_eq!(
        apply_at(&mut manager, &a, IntentSource::Manual, now + SLOW + SLOW),
        invoked(ACK)
    );
    let manual = apply_profile_at(&mut manager, &desired, now + SLOW * 3, &cancel);
    assert_eq!(row(&manual, &a), refused(ManagerRefusal::PriorityDenied));
    assert_eq!(row(&manual, &b), refused(ManagerRefusal::PriorityDenied));
    assert_eq!(first.state().mutations.len(), 3);
    assert_eq!(first.state().acquisitions, 1);
    assert_eq!(first.state().releases, 0);
    assert_eq!(second.state().acquisitions, 0);
    assert_eq!(second.state().mutations.len(), 0);
}

#[test]
fn uncertain_result_requires_explicit_reconciliation_and_a_new_request() {
    let Setup {
        mut manager,
        first,
        a,
        physical,
        now,
        ..
    } = Setup::new();
    acquire_at(&mut manager, &a, IntentSource::Profile, now).unwrap();
    first.state().outcome = BackendEvidence::Submitted;
    first.state().quiescent = false;
    let desired = profile([(a.clone(), COLOR)]);
    let cancel = AtomicBool::new(false);
    let attempt = apply_profile_at(&mut manager, &desired, now, &cancel);
    assert_eq!(row(&attempt, &a), invoked(BackendEvidence::Submitted));
    let blocked = apply_profile_at(&mut manager, &desired, now + SLOW, &cancel);
    assert_eq!(
        row(&blocked, &a),
        refused(ManagerRefusal::ReconciliationRequired)
    );
    assert_eq!(first.state().mutations.len(), 1);
    assert_eq!(first.state().releases, 0);
    assert_eq!(
        manager.release(&physical),
        Err(ManagerRefusal::ReconciliationRequired)
    );
    first.state().quiescent = true;
    first.state().outcome = ACK;
    manager.release(&physical).unwrap();
    assert_eq!(
        row(
            &apply_profile_at(&mut manager, &desired, now + SLOW, &cancel),
            &a
        ),
        refused(ManagerRefusal::AuthorityRequired)
    );
    acquire_at(&mut manager, &a, IntentSource::Profile, now + SLOW).unwrap();
    assert_eq!(first.state().mutations.len(), 1);
    let new_request = apply_profile_at(&mut manager, &desired, now + SLOW, &cancel);
    assert_eq!(row(&new_request, &a), invoked(ACK));
    assert_eq!(row(&attempt, &a), invoked(BackendEvidence::Submitted));
    assert_eq!(first.state().mutations.len(), 2);
}

#[test]
fn restart_does_not_restore_authority_or_replay_saved_mapping() {
    let Setup {
        mut manager,
        first,
        a,
        physical,
        now,
        ..
    } = Setup::new();
    acquire_at(&mut manager, &a, IntentSource::Profile, now).unwrap();
    first.state().outcome = BackendEvidence::Uncertain;
    let desired = profile([(a.clone(), COLOR)]);
    let cancel = AtomicBool::new(false);
    assert_eq!(
        row(&apply_profile_at(&mut manager, &desired, now, &cancel), &a),
        invoked(BackendEvidence::Uncertain)
    );
    drop(manager);
    let mut restarted = LightingManager::default();
    // The test-owned provider remembers custody across manager lifetimes.
    // This is not a real durable provider implementation.
    restarted
        .backends
        .insert_fixture(id("openrgb"), first.entry(0));
    assert_eq!(
        row(
            &apply_profile_at(&mut restarted, &desired, now + SLOW, &cancel),
            &a
        ),
        refused(ManagerRefusal::Identity(IdentityError::Unknown))
    );
    register(&mut restarted, &a, &physical);
    assert_eq!(
        row(
            &apply_profile_at(&mut restarted, &desired, now + SLOW, &cancel),
            &a
        ),
        refused(ManagerRefusal::AuthorityRequired)
    );
    assert_eq!(first.state().acquisitions, 1);
    assert_eq!(
        acquire_at(&mut restarted, &a, IntentSource::Profile, now + SLOW),
        Err(ManagerRefusal::Backend(BackendRefusal::AuthorityRequired))
    );
    assert!(first.state().leased);
    assert_eq!(first.state().mutations.len(), 1);
    assert_eq!(first.state().releases, 0);
}

#[test]
fn cancellation_after_earlier_row_preserves_evidence_and_skips_later_targets() {
    let Setup {
        mut manager,
        first,
        second,
        a,
        b,
        now,
        ..
    } = Setup::new();
    let c = alias("synthetic-second", "zzz");
    register(&mut manager, &c, &key("third"));
    acquire_at(&mut manager, &a, IntentSource::Profile, now).unwrap();
    acquire_at(&mut manager, &c, IntentSource::Profile, now).unwrap();
    let cancel = Arc::new(AtomicBool::new(false));
    // The first row can finish; the next distinct owner sees cancellation at
    // its pre-dispatch status check. A later unknown target must still get a row.
    second.state().cancel_on_state = Some(cancel.clone());
    let tail = alias("zzz-last", "tail");
    let desired = profile([
        (tail.clone(), COLOR),
        (c.clone(), COLOR),
        (b.clone(), COLOR),
        (a.clone(), COLOR),
    ]);
    let report = apply_profile_at(&mut manager, &desired, now, &cancel);
    assert_eq!(row(&report, &a), invoked(ACK));
    assert_eq!(row(&report, &b), refused(ManagerRefusal::HandoffRequired));
    assert_eq!(row(&report, &c), refused(ManagerRefusal::Cancelled));
    assert_eq!(row(&report, &tail), refused(ManagerRefusal::Cancelled));
    assert_eq!(first.state().mutations.len(), 1);
    assert!(second.state().mutations.is_empty());
    let before_start = apply_profile_at(&mut manager, &desired, now + SLOW, &cancel);
    assert!(
        before_start
            .targets
            .iter()
            .all(|row| row.result.outcome == refused(ManagerRefusal::Cancelled))
    );
    assert_eq!(first.state().mutations.len(), 1);
}

#[test]
fn empty_and_maximum_validated_profiles_return_complete_bounded_reports() {
    let mut manager = LightingManager::default();
    let cancel = AtomicBool::new(false);
    let empty = profile([]);
    assert!(manager.apply_profile(&empty, &cancel).targets.is_empty());
    let max = profile(
        (0..MAX_PROFILE_MAPPINGS)
            .rev()
            .map(|n| (alias("offline", &format!("target-{n:03}")), COLOR)),
    );
    let report = manager.apply_profile(&max, &cancel);
    assert_eq!(report.targets.len(), MAX_PROFILE_MAPPINGS);
    assert_eq!(
        report
            .targets
            .iter()
            .map(|row| &row.target)
            .collect::<Vec<_>>(),
        max.desired().mappings().keys().collect::<Vec<_>>()
    );
    assert!(
        report
            .targets
            .iter()
            .all(|row| row.result.outcome
                == refused(ManagerRefusal::Identity(IdentityError::Unknown)))
    );
}
