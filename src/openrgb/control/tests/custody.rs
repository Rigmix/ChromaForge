use super::*;

#[test]
fn ack_or_drop_never_releases_custody_without_trusted_quiescence() {
    let provider = Provider::default();
    let (script, _) = Script::new([proof(Spec::default(), true), ack(ID, 1050, 0)].concat());
    let mut engine = install(&provider, script);
    provider.registry.lock().unwrap().deny_accounting = true;
    assert_eq!(
        apply(&mut engine, &provider, &AtomicBool::new(false)),
        acknowledged()
    );
    assert_eq!(
        engine.status(provider.clock.now()),
        ControlStatus::Quarantined
    );
    assert_eq!(
        engine.release_if_quiescent(),
        Err(Refusal::ReconciliationRequired)
    );
    drop(engine);
    assert!(
        provider
            .issue("fixture-alias", Script::new(vec![]).0)
            .is_none()
    );
}

#[test]
fn trusted_release_preserves_canonical_cooldown_across_owners() {
    let provider = Provider::default();
    let (script, _) = Script::new(proof(Spec::default(), true));
    let mut owner = install(&provider, script);
    assert_eq!(
        apply(&mut owner, &provider, &AtomicBool::new(false)),
        ControlOutcome::Submitted
    );
    assert_eq!(
        owner.release_if_quiescent(),
        Err(Refusal::ReconciliationRequired)
    );
    provider.trust_quiescent();
    assert_eq!(owner.release_if_quiescent(), Ok(()));
    let (script, transcript) = Script::new(proof(Spec::default(), true));
    owner
        .install(
            provider.issue("fixture-alias", script).unwrap(),
            provider.clock.now(),
        )
        .unwrap();
    assert_eq!(
        apply(&mut owner, &provider, &AtomicBool::new(false)),
        inactive(Refusal::RateLimited)
    );
    assert!(transcript.bytes().is_empty());
    assert_eq!(owner.release_if_quiescent(), Ok(()));
    // A second local owner has no local cooldown, but the canonical provider
    // still refuses reservation before any mutation byte across lease change.
    let (script, transcript) = Script::new(proof(Spec::default(), true));
    let mut second = install(&provider, script);
    assert_eq!(
        apply(&mut second, &provider, &AtomicBool::new(false)),
        inactive(Refusal::CustodyUnavailable)
    );
    assert_eq!(transcript.bytes(), prefix(true));
    assert_eq!(second.release_if_quiescent(), Ok(()));
    provider.clock.advance(INTERVAL);
    let (script, _) = Script::new([proof(Spec::default(), true), ack(ID, 1050, 0)].concat());
    let mut third = install(&provider, script);
    assert_eq!(
        apply(&mut third, &provider, &AtomicBool::new(false)),
        acknowledged()
    );
}

#[test]
fn compiled_tcp_facade_uses_only_test_owned_ephemeral_peer() {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let client =
        TcpStream::connect_timeout(&listener.local_addr().unwrap(), Duration::from_millis(300))
            .unwrap();
    let (mut peer, address) = listener.accept().unwrap();
    assert_eq!(address, client.local_addr().unwrap());
    assert_eq!(peer.local_addr().unwrap(), client.peer_addr().unwrap());
    peer.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
    peer.set_write_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    let provider = Provider::default();
    let mut control = OpenRgbControl::default();
    control
        .install(VerifiedControlAuthority(
            provider.issue("fixture-alias", client).unwrap(),
        ))
        .unwrap();
    let server = thread::spawn(move || {
        for (request, response) in [
            (frame(0, VERSION, &words(&[SDK_V6])), negotiation()),
            (frame(0, CONTROLLER_LIST, &[]), list(&[ID])),
            (
                frame(ID, CONTROLLER_DATA, &words(&[SDK_V6])),
                [
                    frame(ID, CONTROLLER_DATA, &descriptor(Spec::default())),
                    ack(ID, CONTROLLER_DATA, 0),
                ]
                .concat(),
            ),
            (frame(0, CONTROLLER_LIST, &[]), list(&[ID])),
            (
                mutation(COLOR),
                [led_notice(ID, LEDS), ack(ID, 1050, 0)].concat(),
            ),
        ] {
            let mut observed = vec![0; request.len()];
            peer.read_exact(&mut observed).unwrap();
            assert_eq!(observed, request);
            peer.write_all(&response).unwrap();
        }
        let mut extra = [0];
        assert_eq!(peer.read(&mut extra).unwrap(), 0);
    });
    let outcome = control.apply_static_color(&canonical(), COLOR, &AtomicBool::new(false));
    assert_eq!(outcome.outcome, acknowledged());
    assert_eq!(
        control.release_if_quiescent(),
        Err(Refusal::ReconciliationRequired)
    );
    provider.trust_quiescent();
    assert_eq!(control.release_if_quiescent(), Ok(()));
    server.join().unwrap();
    assert_eq!(control.status(), ControlStatus::Disabled);
}

fn idle_pair() -> (TcpStream, TcpStream) {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let client =
        TcpStream::connect_timeout(&listener.local_addr().unwrap(), Duration::from_millis(300))
            .unwrap();
    let (peer, address) = listener.accept().unwrap();
    assert_eq!(address, client.local_addr().unwrap());
    assert_eq!(peer.local_addr().unwrap(), client.peer_addr().unwrap());
    peer.set_nonblocking(true).unwrap();
    (client, peer)
}

fn assert_no_io(peer: &mut TcpStream) {
    assert_eq!(
        peer.read(&mut [0]).unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
}

#[test]
fn refused_second_authority_is_recoverable_without_disturbing_current_owner() {
    let first = Provider::default();
    let second = Provider::for_target(target("second-fixture"));
    let (client_a, mut peer_a) = idle_pair();
    let (client_b, mut peer_b) = idle_pair();
    let mut control = OpenRgbControl::default();
    control
        .install(VerifiedControlAuthority(
            first.issue("fixture", client_a).unwrap(),
        ))
        .unwrap();
    let rejected = control
        .install(VerifiedControlAuthority(
            second.issue("second-fixture-alias", client_b).unwrap(),
        ))
        .unwrap_err();
    assert_eq!(rejected.reason(), Refusal::AlreadyOwned);
    assert_eq!(control.status(), ControlStatus::Owned);
    assert!(first.registry.lock().unwrap().owned);
    assert!(second.registry.lock().unwrap().owned);
    assert_no_io(&mut peer_a);
    assert_no_io(&mut peer_b);
    assert!(!format!("{rejected:?}").contains("second-fixture"));
    // A refused cleanup retains authority and quarantine. No implicit
    // relinquish; trusted quiescence is still required by the issuer.
    second.registry.lock().unwrap().quiescent = false;
    let rejected_release = rejected
        .into_authority()
        .release_if_quiescent()
        .unwrap_err();
    assert_eq!(rejected_release.reason(), Refusal::ReconciliationRequired);
    assert!(second.registry.lock().unwrap().owned);
    assert_no_io(&mut peer_b);
    second.trust_quiescent();
    rejected_release
        .into_authority()
        .release_if_quiescent()
        .unwrap();
    assert!(!second.registry.lock().unwrap().owned);
    assert!(first.registry.lock().unwrap().owned);
    assert_eq!(control.status(), ControlStatus::Owned);
    assert_no_io(&mut peer_a);
    peer_b.set_nonblocking(false).unwrap();
    peer_b
        .set_read_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    assert_eq!(peer_b.read(&mut [0]).unwrap(), 0);
    control.release_if_quiescent().unwrap();
    assert!(!first.registry.lock().unwrap().owned);
}

#[test]
fn expired_authority_is_returned_quarantined_for_explicit_release() {
    let provider = Provider::default();
    let (client, mut peer) = idle_pair();
    let mut session = provider.issue("fixture", client).unwrap();
    session.expires_at = Instant::now();
    let mut control = OpenRgbControl::default();
    let rejected = control
        .install(VerifiedControlAuthority(session))
        .unwrap_err();
    assert_eq!(rejected.reason(), Refusal::CustodyUnavailable);
    assert_eq!(control.status(), ControlStatus::Disabled);
    assert!(provider.registry.lock().unwrap().owned);
    assert_no_io(&mut peer);
    let sealed = rejected.into_authority();
    assert!(sealed.0.quarantined);
    sealed.release_if_quiescent().unwrap();
    assert!(!provider.registry.lock().unwrap().owned);
}
