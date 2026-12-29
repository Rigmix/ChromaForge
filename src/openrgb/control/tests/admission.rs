use super::*;

#[test]
fn public_default_facade_is_inert_without_sealed_authority() {
    let mut control = OpenRgbControl::default();
    assert_eq!(control.status(), ControlStatus::Disabled);
    assert_eq!(
        control
            .apply_static_color(&canonical(), COLOR, &AtomicBool::new(false))
            .outcome,
        inactive(Refusal::AuthorityRequired)
    );
    assert_eq!(control.release_if_quiescent(), Ok(()));
}

#[test]
fn immutable_identity_and_mode_layout_do_not_silently_change() {
    for changed in [
        Spec {
            serial: "different fixture",
            ..Spec::default()
        },
        Spec {
            flags: (1 << 5) | (1 << 9),
            ..Spec::default()
        }, // automatic save
        Spec {
            flags: (1 << 5) | (1 << 15),
            ..Spec::default()
        }, // unknown flag
        Spec {
            flags: 1 << 6,
            color_mode: 2,
            ..Spec::default()
        },
        Spec {
            brightness: 4,
            ..Spec::default()
        },
        Spec {
            controller_flags: 3,
            ..Spec::default()
        }, // remote
        Spec {
            color_count: 1,
            ..Spec::default()
        },
    ] {
        let provider = Provider::default();
        let (script, transcript) = Script::new(proof(changed, true));
        let mut engine = install(&provider, script);
        assert!(matches!(
            apply(&mut engine, &provider, &AtomicBool::new(false)),
            ControlOutcome::NotDispatched(Refusal::Proof(_))
        ));
        assert!(prefix(true).starts_with(&transcript.bytes()));
        assert_eq!(
            engine.status(provider.clock.now()),
            ControlStatus::Quarantined
        );
        assert_eq!(provider.registry.lock().unwrap().reserves, 0);
    }
}

#[test]
fn invalid_authority_cannot_arm_a_session() {
    for invalid in [0, 1, 2, 3] {
        let provider = Provider::default();
        let (script, transcript) = Script::new(vec![]);
        let mut candidate = provider.issue("fixture", script).unwrap();
        match invalid {
            0 => candidate.binding.policy.min_interval = Duration::ZERO,
            1 => candidate.binding.policy.led_count = 1,
            2 => candidate.binding.inventory.clear(),
            _ => candidate.binding.descriptor.brightness = 9,
        }
        let mut engine = Engine::default();
        let mut rejected = engine.install(candidate, provider.clock.now()).unwrap_err();
        assert_eq!(rejected.reason, Refusal::InvalidBinding);
        assert!(rejected.session.quarantined);
        assert!(rejected.session.custody.confirm_quiescent_release());
        assert!(!provider.registry.lock().unwrap().owned);
        assert_eq!(engine.status(provider.clock.now()), ControlStatus::Disabled);
        assert!(transcript.bytes().is_empty());
    }
}

#[test]
fn inventory_and_fixture_notice_drift_fail_closed_before_attempt() {
    for incoming in [
        [negotiation(), list(&[ID + 1])].concat(),
        [
            negotiation(),
            list(&[ID]),
            frame(ID, CONTROLLER_DATA, &descriptor(Spec::default())),
            ack(ID, CONTROLLER_DATA, 0),
            list_reply(&[ID]),
            led_notice(ID + 1, LEDS),
            ack(0, CONTROLLER_LIST, 0),
        ]
        .concat(),
        [
            negotiation(),
            list(&[ID]),
            frame(ID, CONTROLLER_DATA, &descriptor(Spec::default())),
            led_notice(ID, 1),
            ack(ID, CONTROLLER_DATA, 0),
            list(&[ID]),
        ]
        .concat(),
    ] {
        let provider = Provider::default();
        let (script, transcript) = Script::new(incoming);
        let mut engine = install(&provider, script);
        assert_eq!(
            apply(&mut engine, &provider, &AtomicBool::new(false)),
            inactive(Refusal::Proof(DiscoveryError::InventoryChanged))
        );
        assert!(prefix(true).starts_with(&transcript.bytes()));
        assert_eq!(provider.registry.lock().unwrap().reserves, 0);
    }
}

#[test]
fn revoked_or_expired_authority_is_latched_and_never_implicitly_rearmed() {
    for expire in [false, true] {
        let provider = Provider::default();
        let (script, transcript) = Script::new(vec![]);
        let mut engine = install(&provider, script);
        if expire {
            provider.clock.advance(Duration::from_secs(31));
        } else {
            provider.revoke();
        }
        assert_eq!(
            engine.status(provider.clock.now()),
            ControlStatus::Quarantined
        );
        // Even a later validity report cannot reopen this session.
        provider.registry.lock().unwrap().revoked = false;
        assert_eq!(
            apply(&mut engine, &provider, &AtomicBool::new(false)),
            inactive(Refusal::ReconciliationRequired)
        );
        assert!(transcript.bytes().is_empty());
    }
}

#[test]
fn narrow_control_descriptor_rejects_unapproved_structural_indicators() {
    for spec in [
        Spec {
            flags: (1 << 5) | (1 << 9),
            ..Spec::default()
        },
        Spec {
            flags: (1 << 5) | (1 << 4),
            brightness: 1,
            ..Spec::default()
        },
        Spec {
            controller_flags: (1 << 17) | 1,
            ..Spec::default()
        },
        Spec {
            controller_flags: 0,
            ..Spec::default()
        },
        Spec {
            color_count: 0,
            ..Spec::default()
        },
        Spec {
            color_count: 3,
            ..Spec::default()
        },
    ] {
        assert!(matches!(
            description::control_descriptor(&descriptor(spec)),
            Err(DiscoveryError::Rejected)
        ));
    }
}

#[test]
fn dynamic_or_inconsistent_zone_geometry_is_rejected_before_reservation() {
    // All these descriptors are structurally valid for read-only discovery.
    // They must not be accepted as fixed-profile writable geometry even by
    // a synthetic authority provider whose current report changes to them.
    for spec in [
        Spec {
            zone_flags: 1 << 24,
            ..Spec::default()
        }, // may change geometry
        Spec {
            zone_flags: 1 << 0,
            ..Spec::default()
        }, // effects-only size
        Spec {
            zone_flags: 1 << 1,
            ..Spec::default()
        }, // configurable size
        Spec {
            zone_flags: 1 << 15,
            ..Spec::default()
        }, // configured matrix
        Spec {
            zone_flags: 1 << 31,
            ..Spec::default()
        }, // unknown
        Spec {
            zone_type: 0,
            ..Spec::default()
        }, // single with two LEDs
        Spec {
            zone_type: 2,
            ..Spec::default()
        }, // matrix type
        Spec {
            matrix: true,
            ..Spec::default()
        }, // linear plus matrix
    ] {
        let bytes = descriptor(spec);
        assert!(description::parse(&bytes).is_ok());
        assert!(matches!(
            description::control_descriptor(&bytes),
            Err(DiscoveryError::Rejected)
        ));
        let provider = Provider::default();
        let incoming = [
            negotiation(),
            list(&[ID]),
            frame(ID, CONTROLLER_DATA, &bytes),
            ack(ID, CONTROLLER_DATA, 0),
            list(&[ID]),
        ]
        .concat();
        let (script, transcript) = Script::new(incoming);
        let mut engine = install(&provider, script);
        assert_eq!(
            apply(&mut engine, &provider, &AtomicBool::new(false)),
            inactive(Refusal::Proof(DiscoveryError::Rejected))
        );
        assert_eq!(
            engine.status(provider.clock.now()),
            ControlStatus::Quarantined
        );
        assert_eq!(provider.registry.lock().unwrap().reserves, 0);
        // No final inventory request or mutation bytes once proof is rejected.
        let expected = [
            frame(0, VERSION, &words(&[SDK_V6])),
            frame(0, CONTROLLER_LIST, &[]),
            frame(ID, CONTROLLER_DATA, &words(&[SDK_V6])),
        ]
        .concat();
        assert_eq!(transcript.bytes(), expected);
    }
    assert!(
        description::control_descriptor(&descriptor(Spec {
            zone_type: 0,
            led_count: 1,
            color_count: 1,
            ..Spec::default()
        }))
        .is_ok()
    );
    assert!(description::control_descriptor(&descriptor(Spec::default())).is_ok());
}
