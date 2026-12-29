use super::*;
use crate::profiles::{ProfileDraft, ProfileName};

fn id(n: u32) -> RuleId {
    RuleId::parse(n).unwrap()
}

fn app(n: u32) -> ApplicationId {
    ApplicationId::parse(n).unwrap()
}

fn profile(n: i64, revision: i64) -> ProfileVersion {
    ProfileVersion {
        id: ProfileId::parse(n).unwrap(),
        revision: ProfileRevision::parse(revision).unwrap(),
    }
}

fn minute(n: u16) -> LocalMinute {
    LocalMinute::parse(n).unwrap()
}

fn window(start: u16, end: u16) -> DailyWindow {
    DailyWindow::new(minute(start), minute(end)).unwrap()
}

fn time_rule(n: u32, start: u16, end: u16, priority: u8) -> Rule {
    Rule {
        id: id(n),
        trigger: Trigger::Time(window(start, end)),
        priority,
        profile: profile(i64::from(n), 1),
        restoration: None,
    }
}

fn app_rule(n: u32, application: u32, priority: u8) -> Rule {
    Rule {
        id: id(n),
        trigger: Trigger::Application(app(application)),
        priority,
        profile: profile(i64::from(n), 1),
        restoration: None,
    }
}

fn time_ms(ms: u64) -> Duration {
    Duration::from_millis(ms)
}

fn time_sample(engine: &mut Automation, ms: u64, local: u16) -> Decision {
    engine.observe(
        time_ms(ms),
        minute(local),
        ApplicationObservation::NotRequested,
    )
}

fn app_sample(engine: &mut Automation, ms: u64, local: u16, apps: &[u32]) -> Decision {
    engine.observe(
        time_ms(ms),
        minute(local),
        ApplicationObservation::Known(
            ApplicationPresence::new(apps.iter().map(|n| app(*n))).unwrap(),
        ),
    )
}

fn candidate(rule: Rule, ms: u64) -> Candidate {
    Candidate {
        rule: rule.id,
        profile: rule.profile,
        sampled_at: time_ms(ms),
    }
}

#[test]
fn validates_minute_windows_and_opaque_ids() {
    assert!(LocalMinute::parse(1440).is_none());
    assert!(LocalMinute::parse(u16::MAX).is_none());
    assert!(DailyWindow::new(minute(60), minute(60)).is_none());
    assert!(RuleId::parse(0).is_none());
    assert!(ApplicationId::parse(0).is_none());
    assert_eq!(id(u32::MAX).get(), u32::MAX);
    assert_eq!(app(u32::MAX).get(), u32::MAX);
    let morning = window(60, 120);
    assert!(!morning.contains(minute(59)));
    assert!(morning.contains(minute(60)));
    assert!(morning.contains(minute(119)));
    assert!(!morning.contains(minute(120)));
    let overnight = window(1380, 60);
    assert!(!overnight.contains(minute(1379)));
    assert!(overnight.contains(minute(1380)));
    assert!(overnight.contains(minute(1439)));
    assert!(overnight.contains(minute(0)));
    assert!(overnight.contains(minute(59)));
    assert!(!overnight.contains(minute(60)));
}

#[test]
fn bounds_configuration_and_presence_without_partial_adoption() {
    let rules = (1..=MAX_RULES as u32).map(|n| app_rule(n, n, 0));
    let mut engine = Automation::new(rules).unwrap();
    assert_eq!(engine.status(), Status::Disabled);
    engine.arm(ApplicationConsent::Granted).unwrap();
    assert_eq!(
        engine.application_query(Duration::ZERO).unwrap().len(),
        MAX_APPLICATIONS
    );
    assert!(matches!(
        Automation::new((1..=MAX_RULES as u32 + 1).map(|n| app_rule(n, n, 0))),
        Err(InvalidConfiguration::TooManyRules)
    ));
    assert!(matches!(
        Automation::new([app_rule(1, 1, 1), time_rule(1, 0, 60, 1)]),
        Err(InvalidConfiguration::DuplicateRule)
    ));
    assert!(ApplicationPresence::new((1..=MAX_APPLICATIONS as u32).map(app)).is_ok());
    assert_eq!(
        ApplicationPresence::new((1..=MAX_APPLICATIONS as u32 + 1).map(app)),
        Err(InvalidConfiguration::TooManyApplications)
    );
    assert_eq!(
        ApplicationPresence::new([app(1), app(1)]),
        Err(InvalidConfiguration::DuplicateApplication)
    );
}

#[test]
fn exact_profile_revision_is_a_reference_not_a_latest_lookup() {
    let desired = ProfileDraft::new(ProfileName::parse("Desk").unwrap(), []).unwrap();
    let exact = profile(4, 2);
    let record = NamedProfile::from_record(exact.id, exact.revision, desired.clone());
    assert!(exact.matches(&record));
    assert!(!profile(4, 1).matches(&record));
    assert!(!profile(4, 3).matches(&record));
    assert!(!profile(5, 2).matches(&record));
    assert!(profile(4, 3).matches(&NamedProfile::from_record(
        exact.id,
        exact.revision.next().unwrap(),
        desired
    )));
}

#[test]
fn default_disabled_consent_and_minimal_allowlisted_query() {
    let mut engine = Automation::new([
        app_rule(1, 12, 1),
        app_rule(2, 12, 2),
        app_rule(3, 22, 3),
        time_rule(4, 0, 60, 0),
    ])
    .unwrap();
    assert!(engine.application_query(Duration::ZERO).is_none());
    assert_eq!(
        time_sample(&mut engine, 0, 20),
        Decision::Inactive(Status::Disabled)
    );
    assert_eq!(
        engine.arm(ApplicationConsent::NotGranted),
        Err(ArmError::ApplicationConsentRequired)
    );
    assert!(engine.application_query(Duration::ZERO).is_none());
    engine.arm(ApplicationConsent::Granted).unwrap();
    assert_eq!(
        engine.application_query(Duration::ZERO).unwrap(),
        &BTreeSet::from([app(12), app(22)])
    );
    assert_eq!(app_sample(&mut engine, 0, 20, &[]), Decision::Debouncing);
    assert!(engine.application_query(time_ms(499)).is_none());
    assert!(engine.application_query(time_ms(500)).is_some());
    engine.disable();
    assert!(engine.application_query(time_ms(500)).is_none());
    assert_eq!(engine.status(), Status::Disabled);
}

#[test]
fn time_only_never_requests_application_data() {
    let mut engine = Automation::new([time_rule(1, 60, 120, 0)]).unwrap();
    engine.arm(ApplicationConsent::NotGranted).unwrap();
    assert!(engine.application_query(Duration::ZERO).is_none());
    assert_eq!(
        app_sample(&mut engine, 0, 90, &[]),
        Decision::Inactive(Status::Held(HoldReason::UnexpectedApplicationData))
    );
    engine.arm(ApplicationConsent::NotGranted).unwrap();
    assert_eq!(time_sample(&mut engine, 0, 90), Decision::Debouncing);
    assert_eq!(time_sample(&mut engine, 1000, 90), Decision::Debouncing);
    assert_eq!(
        time_sample(&mut engine, 2000, 90),
        Decision::ApplyCandidate(candidate(time_rule(1, 60, 120, 0), 2000))
    );
    assert!(engine.application_query(time_ms(2500)).is_none());
}

#[test]
fn cadence_and_debounce_never_duplicate_an_emitted_candidate() {
    let rule = time_rule(1, 60, 120, 0);
    let mut engine = Automation::new([rule]).unwrap();
    engine.arm(ApplicationConsent::NotGranted).unwrap();
    assert_eq!(time_sample(&mut engine, 0, 90), Decision::Debouncing);
    assert_eq!(time_sample(&mut engine, 499, 119), Decision::TooSoon);
    assert_eq!(time_sample(&mut engine, 500, 90), Decision::Debouncing);
    assert_eq!(time_sample(&mut engine, 1500, 90), Decision::Debouncing);
    assert_eq!(time_sample(&mut engine, 1999, 90), Decision::TooSoon);
    assert_eq!(
        time_sample(&mut engine, 2000, 90),
        Decision::ApplyCandidate(candidate(rule, 2000))
    );
    assert_eq!(time_sample(&mut engine, 2000, 90), Decision::TooSoon);
    assert_eq!(
        engine.arm(ApplicationConsent::NotGranted),
        Err(ArmError::AlreadyArmed)
    );
    for ms in [2500, 3500, 4500] {
        assert_eq!(time_sample(&mut engine, ms, 90), Decision::NoChange);
    }
}

#[test]
fn priority_and_debounce_do_not_restore_over_a_new_winner() {
    let low = Rule {
        restoration: Some(profile(80, 1)),
        ..time_rule(1, 0, 60, 1)
    };
    let high = Rule {
        restoration: Some(profile(81, 1)),
        ..app_rule(2, 10, 9)
    };
    let mut engine = Automation::new([low, high]).unwrap();
    engine.arm(ApplicationConsent::Granted).unwrap();
    assert_eq!(app_sample(&mut engine, 0, 20, &[]), Decision::Debouncing);
    assert_eq!(app_sample(&mut engine, 1000, 20, &[]), Decision::Debouncing);
    assert_eq!(
        app_sample(&mut engine, 2000, 20, &[]),
        Decision::ApplyCandidate(candidate(low, 2000))
    );
    assert_eq!(
        app_sample(&mut engine, 2500, 20, &[10]),
        Decision::Debouncing
    );
    assert_eq!(app_sample(&mut engine, 3000, 20, &[]), Decision::NoChange);
    assert_eq!(
        app_sample(&mut engine, 3500, 20, &[10]),
        Decision::Debouncing
    );
    assert_eq!(
        app_sample(&mut engine, 4500, 20, &[10]),
        Decision::Debouncing
    );
    assert_eq!(
        app_sample(&mut engine, 5500, 20, &[10]),
        Decision::ApplyCandidate(candidate(high, 5500))
    );
    assert_eq!(app_sample(&mut engine, 6000, 20, &[]), Decision::Debouncing);
    assert_eq!(app_sample(&mut engine, 7000, 20, &[]), Decision::Debouncing);
    assert_eq!(
        app_sample(&mut engine, 8000, 20, &[]),
        Decision::ApplyCandidate(candidate(low, 8000))
    );
}

#[test]
fn tied_top_priority_holds_without_using_lower_rule_or_guessing() {
    let higher = app_rule(3, 10, 9);
    let mut engine =
        Automation::new([time_rule(1, 0, 60, 1), time_rule(2, 0, 60, 1), higher]).unwrap();
    engine.arm(ApplicationConsent::Granted).unwrap();
    // A lower-priority tie cannot override an unambiguous higher-priority winner.
    assert_eq!(app_sample(&mut engine, 0, 20, &[10]), Decision::Debouncing);
    assert_eq!(
        app_sample(&mut engine, 1000, 20, &[10]),
        Decision::Debouncing
    );
    assert_eq!(
        app_sample(&mut engine, 2000, 20, &[10]),
        Decision::ApplyCandidate(candidate(higher, 2000))
    );
    assert_eq!(
        app_sample(&mut engine, 2500, 20, &[]),
        Decision::Inactive(Status::Held(HoldReason::PriorityConflict))
    );
    assert!(engine.application_query(time_ms(3000)).is_none());
    assert_eq!(
        app_sample(&mut engine, 3000, 20, &[10]),
        Decision::Inactive(Status::Held(HoldReason::PriorityConflict))
    );
    assert!(engine.selected.is_none());
}

#[test]
fn even_identical_profile_references_do_not_silently_break_a_tie() {
    let first = time_rule(1, 0, 60, 8);
    let second = Rule {
        profile: first.profile,
        ..time_rule(2, 0, 60, 8)
    };
    let mut engine = Automation::new([second, first]).unwrap();
    engine.arm(ApplicationConsent::NotGranted).unwrap();
    assert_eq!(
        time_sample(&mut engine, 0, 20),
        Decision::Inactive(Status::Held(HoldReason::PriorityConflict))
    );
}

#[test]
fn restoration_is_explicit_conditional_and_correlated_to_original_candidate() {
    let restore = profile(8, 3);
    let rule = Rule {
        restoration: Some(restore),
        ..app_rule(1, 10, 4)
    };
    let mut engine = Automation::new([rule]).unwrap();
    engine.arm(ApplicationConsent::Granted).unwrap();
    assert_eq!(app_sample(&mut engine, 0, 20, &[10]), Decision::Debouncing);
    assert_eq!(
        app_sample(&mut engine, 1000, 20, &[10]),
        Decision::Debouncing
    );
    assert_eq!(
        app_sample(&mut engine, 2000, 20, &[10]),
        Decision::ApplyCandidate(candidate(rule, 2000))
    );
    assert_eq!(app_sample(&mut engine, 2500, 20, &[]), Decision::Debouncing);
    assert_eq!(app_sample(&mut engine, 3000, 20, &[10]), Decision::NoChange);
    assert_eq!(app_sample(&mut engine, 3500, 20, &[]), Decision::Debouncing);
    assert_eq!(app_sample(&mut engine, 4500, 20, &[]), Decision::Debouncing);
    assert_eq!(
        app_sample(&mut engine, 5500, 20, &[]),
        Decision::RestorationCandidate {
            departing: candidate(rule, 2000),
            restore,
            sampled_at: time_ms(5500),
        }
    );
    for ms in [6000, 7000] {
        assert_eq!(app_sample(&mut engine, ms, 20, &[]), Decision::NoChange);
    }
}

#[test]
fn without_configured_restoration_leave_state_unchanged() {
    let rule = app_rule(1, 10, 4);
    let mut engine = Automation::new([rule]).unwrap();
    engine.arm(ApplicationConsent::Granted).unwrap();
    assert_eq!(app_sample(&mut engine, 0, 20, &[10]), Decision::Debouncing);
    assert_eq!(
        app_sample(&mut engine, 1000, 20, &[10]),
        Decision::Debouncing
    );
    assert_eq!(
        app_sample(&mut engine, 2000, 20, &[10]),
        Decision::ApplyCandidate(candidate(rule, 2000))
    );
    assert_eq!(app_sample(&mut engine, 2500, 20, &[]), Decision::Debouncing);
    assert_eq!(app_sample(&mut engine, 3500, 20, &[]), Decision::Debouncing);
    assert_eq!(app_sample(&mut engine, 4500, 20, &[]), Decision::NoChange);
    assert_eq!(app_sample(&mut engine, 5000, 20, &[]), Decision::NoChange);
}

#[test]
fn manual_override_disable_and_restart_do_not_apply_or_restore() {
    let rule = Rule {
        restoration: Some(profile(10, 1)),
        ..app_rule(1, 10, 4)
    };
    let mut engine = Automation::new([rule]).unwrap();
    engine.arm(ApplicationConsent::Granted).unwrap();
    assert_eq!(app_sample(&mut engine, 0, 20, &[10]), Decision::Debouncing);
    engine.manual_override();
    assert!(engine.application_query(time_ms(1000)).is_none());
    assert_eq!(
        app_sample(&mut engine, 2000, 20, &[10]),
        Decision::Inactive(Status::ManualOverride)
    );
    engine.arm(ApplicationConsent::Granted).unwrap();
    assert_eq!(
        app_sample(&mut engine, 2500, 20, &[10]),
        Decision::Debouncing
    );
    assert_eq!(
        app_sample(&mut engine, 3500, 20, &[10]),
        Decision::Debouncing
    );
    assert_eq!(
        app_sample(&mut engine, 4500, 20, &[10]),
        Decision::ApplyCandidate(candidate(rule, 4500))
    );
    engine.disable();
    assert_eq!(
        app_sample(&mut engine, 7000, 20, &[]),
        Decision::Inactive(Status::Disabled)
    );
    let mut restarted = Automation::new([rule]).unwrap();
    assert_eq!(
        app_sample(&mut restarted, 8000, 20, &[10]),
        Decision::Inactive(Status::Disabled)
    );
    restarted.arm(ApplicationConsent::Granted).unwrap();
    assert_eq!(
        app_sample(&mut restarted, 8000, 20, &[]),
        Decision::NoChange
    );
}

#[test]
fn unknown_or_missing_app_observation_is_not_evidence_of_exit() {
    let rule = Rule {
        restoration: Some(profile(10, 1)),
        ..app_rule(1, 10, 4)
    };
    for unavailable in [
        ApplicationObservation::Unavailable,
        ApplicationObservation::NotRequested,
    ] {
        let mut engine = Automation::new([rule, time_rule(2, 0, 60, 0)]).unwrap();
        engine.arm(ApplicationConsent::Granted).unwrap();
        assert_eq!(app_sample(&mut engine, 0, 20, &[10]), Decision::Debouncing);
        assert_eq!(
            app_sample(&mut engine, 1000, 20, &[10]),
            Decision::Debouncing
        );
        assert_eq!(
            app_sample(&mut engine, 2000, 20, &[10]),
            Decision::ApplyCandidate(candidate(rule, 2000))
        );
        assert_eq!(
            engine.observe(time_ms(2500), minute(20), unavailable),
            Decision::Inactive(Status::Held(HoldReason::ObservationLost))
        );
        assert_eq!(
            app_sample(&mut engine, 3000, 20, &[]),
            Decision::Inactive(Status::Held(HoldReason::ObservationLost))
        );
    }
}

#[test]
fn unexpected_application_token_holds_instead_of_falling_back() {
    let mut engine = Automation::new([app_rule(1, 10, 2), time_rule(2, 0, 60, 1)]).unwrap();
    engine.arm(ApplicationConsent::Granted).unwrap();
    assert_eq!(
        app_sample(&mut engine, 0, 20, &[11]),
        Decision::Inactive(Status::Held(HoldReason::UnexpectedApplicationData))
    );
    assert!(engine.application_query(time_ms(500)).is_none());
}

#[test]
fn clock_regression_or_long_gap_discards_selection_without_replay() {
    let rule = Rule {
        restoration: Some(profile(2, 1)),
        ..time_rule(1, 0, 60, 1)
    };
    for (after, expected) in [
        (1999, HoldReason::ClockRegressed),
        (3501, HoldReason::SampleGap),
    ] {
        let mut engine = Automation::new([rule]).unwrap();
        engine.arm(ApplicationConsent::NotGranted).unwrap();
        assert_eq!(time_sample(&mut engine, 0, 20), Decision::Debouncing);
        assert_eq!(time_sample(&mut engine, 1000, 20), Decision::Debouncing);
        assert_eq!(
            time_sample(&mut engine, 2000, 20),
            Decision::ApplyCandidate(candidate(rule, 2000))
        );
        assert_eq!(
            time_sample(&mut engine, after, 90),
            Decision::Inactive(Status::Held(expected))
        );
        assert_eq!(
            time_sample(&mut engine, 4000, 90),
            Decision::Inactive(Status::Held(expected))
        );
        engine.arm(ApplicationConsent::NotGranted).unwrap();
        assert_eq!(time_sample(&mut engine, 4000, 90), Decision::NoChange);
    }
}

#[test]
fn skips_unobserved_wall_clock_windows_and_does_not_repeat_a_fold() {
    let rule = time_rule(1, 60, 120, 0);
    let mut engine = Automation::new([rule]).unwrap();
    engine.arm(ApplicationConsent::NotGranted).unwrap();
    assert_eq!(time_sample(&mut engine, 0, 59), Decision::NoChange);
    // Caller resolves a jump over the whole local window, no inferred event.
    assert_eq!(time_sample(&mut engine, 1000, 120), Decision::NoChange);
    assert_eq!(time_sample(&mut engine, 2000, 80), Decision::Debouncing);
    assert_eq!(time_sample(&mut engine, 3000, 85), Decision::Debouncing);
    assert_eq!(
        time_sample(&mut engine, 4000, 90),
        Decision::ApplyCandidate(candidate(rule, 4000))
    );
    // A backwards local-time adjustment still inside the selected window.
    assert_eq!(time_sample(&mut engine, 5000, 60), Decision::NoChange);
    assert_eq!(time_sample(&mut engine, 6000, 60), Decision::NoChange);
}

#[test]
fn maximum_monotonic_time_has_no_addition_overflow() {
    let rule = time_rule(1, 60, 120, 0);
    let mut engine = Automation::new([rule]).unwrap();
    engine.arm(ApplicationConsent::NotGranted).unwrap();
    let start = Duration::MAX - Duration::from_secs(2);
    assert_eq!(
        engine.observe(start, minute(90), ApplicationObservation::NotRequested),
        Decision::Debouncing
    );
    assert_eq!(
        engine.observe(
            start + Duration::from_secs(1),
            minute(90),
            ApplicationObservation::NotRequested
        ),
        Decision::Debouncing
    );
    assert_eq!(
        engine.observe(
            Duration::MAX,
            minute(90),
            ApplicationObservation::NotRequested
        ),
        Decision::ApplyCandidate(Candidate {
            rule: rule.id,
            profile: rule.profile,
            sampled_at: Duration::MAX
        })
    );
}

#[test]
fn too_soon_observation_advances_watermark_not_accepted_sample_time() {
    let rule = app_rule(1, 10, 4);
    let mut engine = Automation::new([rule]).unwrap();
    engine.arm(ApplicationConsent::Granted).unwrap();
    assert_eq!(app_sample(&mut engine, 0, 20, &[10]), Decision::Debouncing);
    assert_eq!(
        app_sample(&mut engine, 1000, 20, &[10]),
        Decision::Debouncing
    );
    // No application query was due, so this is expressly non-observational.
    assert_eq!(time_sample(&mut engine, 1499, 20), Decision::TooSoon);
    assert_eq!(engine.last_seen, Some(time_ms(1499)));
    assert_eq!(engine.last_sample, Some(time_ms(1000)));
    assert!(engine.application_query(time_ms(1400)).is_none());
    assert!(engine.application_query(time_ms(1500)).is_some());
    // Regression is against the most recent call, not the last admitted
    // sample. This would otherwise permit a candidate after time regressed.
    assert_eq!(
        time_sample(&mut engine, 1400, 20),
        Decision::Inactive(Status::Held(HoldReason::ClockRegressed))
    );
    assert!(engine.application_query(time_ms(2000)).is_none());
    assert_eq!(
        app_sample(&mut engine, 2000, 20, &[10]),
        Decision::Inactive(Status::Held(HoldReason::ClockRegressed))
    );
    engine.arm(ApplicationConsent::Granted).unwrap();
    assert_eq!(engine.last_seen, None);
    assert_eq!(engine.last_sample, None);
}

#[test]
fn time_only_early_unsolicited_presence_or_failure_holds() {
    for unsolicited in [
        ApplicationObservation::Known(ApplicationPresence::new([]).unwrap()),
        ApplicationObservation::Known(ApplicationPresence::new([app(3)]).unwrap()),
        ApplicationObservation::Unavailable,
    ] {
        let mut engine = Automation::new([time_rule(1, 0, 60, 2)]).unwrap();
        engine.arm(ApplicationConsent::NotGranted).unwrap();
        assert_eq!(time_sample(&mut engine, 0, 20), Decision::Debouncing);
        assert!(engine.application_query(time_ms(499)).is_none());
        assert_eq!(
            engine.observe(time_ms(499), minute(20), unsolicited),
            Decision::Inactive(Status::Held(HoldReason::UnexpectedApplicationData))
        );
        assert_eq!(
            time_sample(&mut engine, 500, 20),
            Decision::Inactive(Status::Held(HoldReason::UnexpectedApplicationData))
        );
    }
}

#[test]
fn early_application_snapshots_and_failures_are_not_cadence_ignored() {
    let rule = app_rule(1, 10, 4);
    for (unsolicited, reason) in [
        (
            ApplicationObservation::Known(ApplicationPresence::new([app(11)]).unwrap()),
            HoldReason::UnexpectedApplicationData,
        ),
        (
            ApplicationObservation::Known(ApplicationPresence::new([app(10)]).unwrap()),
            HoldReason::UnexpectedApplicationData,
        ),
        (
            ApplicationObservation::Known(ApplicationPresence::new([]).unwrap()),
            HoldReason::UnexpectedApplicationData,
        ),
        (
            ApplicationObservation::Unavailable,
            HoldReason::ObservationLost,
        ),
    ] {
        let mut engine = Automation::new([rule]).unwrap();
        engine.arm(ApplicationConsent::Granted).unwrap();
        assert_eq!(app_sample(&mut engine, 0, 20, &[10]), Decision::Debouncing);
        assert!(engine.application_query(time_ms(499)).is_none());
        assert_eq!(
            engine.observe(time_ms(499), minute(20), unsolicited),
            Decision::Inactive(Status::Held(reason))
        );
        assert!(engine.application_query(time_ms(500)).is_none());
        assert_eq!(
            app_sample(&mut engine, 500, 20, &[10]),
            Decision::Inactive(Status::Held(reason))
        );
    }
}
