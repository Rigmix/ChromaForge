use super::*;

#[test]
fn same_session_scoped_proof_and_actual_sdk_packet_repeat_after_approved_interval() {
    let provider = Provider::default();
    let (script, transcript) = Script::new(
        [
            proof(Spec::default(), true),
            led_notice(ID, LEDS),
            ack(ID, 1050, 0),
            proof(
                Spec {
                    colors: 0x00563412,
                    ..Spec::default()
                },
                false,
            ),
            ack(ID, 1050, 0),
        ]
        .concat(),
    );
    let mut engine = install(&provider, script);
    let cancel = AtomicBool::new(false);
    assert_eq!(
        engine
            .apply(&target("fixture-alias"), COLOR, &cancel, || provider
                .clock
                .now())
            .outcome,
        inactive(Refusal::WrongTarget)
    );
    assert_eq!(
        engine
            .apply(&canonical(), Rgb { red: 129, ..COLOR }, &cancel, || {
                provider.clock.now()
            })
            .outcome,
        inactive(Refusal::ColorLimit)
    );
    assert!(transcript.bytes().is_empty());
    assert_eq!(apply(&mut engine, &provider, &cancel), acknowledged());
    assert_eq!(transcript.bytes(), [prefix(true), mutation(COLOR)].concat());
    assert_eq!(
        apply(&mut engine, &provider, &cancel),
        inactive(Refusal::RateLimited)
    );
    assert!(
        provider
            .issue("fixture-alias", Script::new(vec![]).0)
            .is_none()
    );
    provider.clock.advance(INTERVAL);
    assert_eq!(apply(&mut engine, &provider, &cancel), acknowledged());
    assert_eq!(
        transcript.bytes(),
        [
            prefix(true),
            mutation(COLOR),
            prefix(false),
            mutation(COLOR)
        ]
        .concat()
    );
    let state = provider.registry.lock().unwrap();
    assert_eq!((state.reserves, state.returns), (2, 2));
    assert!(!state.quiescent);
}

#[test]
fn explicit_errors_and_unknown_terminal_responses_preserve_quarantine() {
    for (tail, expected) in [
        (vec![], ControlOutcome::Submitted),
        (ack(ID + 1, 1050, 0), ControlOutcome::Submitted),
        (ack(ID, CONTROLLER_DATA, 0), ControlOutcome::Submitted),
        (ack(ID, 1050, 6), ControlOutcome::Submitted),
        (
            [led_notice(ID, 1), ack(ID, 1050, 0)].concat(),
            ControlOutcome::Submitted,
        ),
        (
            ack(ID, 1050, 1),
            ControlOutcome::Rejected(SdkRejection::Generic),
        ),
        (
            ack(ID, 1050, 2),
            ControlOutcome::Rejected(SdkRejection::Unsupported),
        ),
        (
            ack(ID, 1050, 3),
            ControlOutcome::Rejected(SdkRejection::NotAllowed),
        ),
        (
            ack(ID, 1050, 4),
            ControlOutcome::Rejected(SdkRejection::InvalidId),
        ),
        (
            ack(ID, 1050, 5),
            ControlOutcome::Rejected(SdkRejection::InvalidData),
        ),
    ] {
        let provider = Provider::default();
        let (script, transcript) = Script::new([proof(Spec::default(), true), tail].concat());
        let mut engine = install(&provider, script);
        let cancel = AtomicBool::new(false);
        assert_eq!(apply(&mut engine, &provider, &cancel), expected);
        provider.clock.advance(INTERVAL);
        assert_eq!(
            apply(&mut engine, &provider, &cancel),
            inactive(Refusal::ReconciliationRequired)
        );
        assert_eq!(transcript.bytes(), [prefix(true), mutation(COLOR)].concat());
        assert_eq!(
            engine.release_if_quiescent(),
            Err(Refusal::ReconciliationRequired)
        );
        assert!(
            provider
                .issue("fixture-alias", Script::new(vec![]).0)
                .is_none()
        );
        assert_eq!(provider.registry.lock().unwrap().reserves, 1);
    }
}

#[test]
fn partial_transport_failure_and_cancellation_stop_with_distinct_outcomes() {
    for case in 0..5 {
        let provider = Provider::default();
        let cancellation = Arc::new(AtomicBool::new(false));
        let (mut script, transcript) = Script::new(proof(Spec::default(), true));
        let after = prefix(true).len() + 3;
        let expected = match case {
            0 => {
                script.fault = Some(Fault::Disconnect(after));
                ControlOutcome::Uncertain
            }
            1 => {
                script.fault = Some(Fault::Cancel(after, cancellation.clone()));
                ControlOutcome::Uncertain
            }
            2 => {
                script.fault = Some(Fault::Revoke(after, provider.clone()));
                ControlOutcome::Uncertain
            }
            3 => {
                script.fault = Some(Fault::Advance(
                    after,
                    provider.clock.clone(),
                    Duration::from_secs(4),
                ));
                ControlOutcome::Uncertain
            }
            _ => {
                script.fault = Some(Fault::Cancel(
                    prefix(true).len() + mutation(COLOR).len(),
                    cancellation.clone(),
                ));
                ControlOutcome::Submitted
            }
        };
        let mut engine = install(&provider, script);
        assert_eq!(apply(&mut engine, &provider, &cancellation), expected);
        let transmitted = if case == 4 {
            mutation(COLOR)
        } else {
            mutation(COLOR)[..3].to_vec()
        };
        assert_eq!(transcript.bytes(), [prefix(true), transmitted].concat());
        assert_eq!(
            engine.status(provider.clock.now()),
            ControlStatus::Quarantined
        );
        assert_eq!(provider.registry.lock().unwrap().reserves, 1);
    }
}

#[test]
fn cancellation_and_custody_denial_before_write_are_not_submission() {
    let provider = Provider::default();
    let cancel = Arc::new(AtomicBool::new(true));
    let (mut script, transcript) = Script::new(proof(Spec::default(), true));
    script.fault = Some(Fault::Cancel(prefix(true).len(), cancel.clone()));
    let mut engine = install(&provider, script);
    assert_eq!(
        apply(&mut engine, &provider, &cancel),
        inactive(Refusal::Cancelled)
    );
    assert!(transcript.bytes().is_empty());
    cancel.store(false, Ordering::Release);
    assert_eq!(
        apply(&mut engine, &provider, &cancel),
        inactive(Refusal::Cancelled)
    );
    assert_eq!(transcript.bytes(), prefix(true));
    assert_eq!(provider.registry.lock().unwrap().reserves, 0);
    assert_eq!(
        engine.status(provider.clock.now()),
        ControlStatus::Quarantined
    );
    let provider = Provider::default();
    let (script, transcript) = Script::new(proof(Spec::default(), true));
    let mut engine = install(&provider, script);
    provider.registry.lock().unwrap().deny_reservation = true;
    assert_eq!(
        apply(&mut engine, &provider, &AtomicBool::new(false)),
        inactive(Refusal::CustodyUnavailable)
    );
    assert_eq!(transcript.bytes(), prefix(true));
    assert_eq!(
        engine.status(provider.clock.now()),
        ControlStatus::Quarantined
    );
}
