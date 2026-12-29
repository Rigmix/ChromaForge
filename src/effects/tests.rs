use super::*;
use crate::{DeviceId, discovery::AdapterId};

const RED: Rgb = Rgb {
    red: 255,
    green: 0,
    blue: 0,
};
const GREEN: Rgb = Rgb {
    red: 0,
    green: 255,
    blue: 0,
};
const BLUE: Rgb = Rgb {
    red: 0,
    green: 0,
    blue: 255,
};
const WHITE: Rgb = Rgb {
    red: 255,
    green: 255,
    blue: 255,
};
const BLACK: Rgb = Rgb {
    red: 0,
    green: 0,
    blue: 0,
};

fn at(ms: u64) -> Duration {
    Duration::from_millis(ms)
}

fn fraction(value: u16) -> Fraction {
    Fraction::new(value).unwrap()
}

fn id(value: usize) -> QualifiedDeviceId {
    QualifiedDeviceId::new(
        AdapterId::parse("mock").unwrap(),
        DeviceId::parse(&format!("target-{value}")).unwrap(),
    )
}

fn style(effect: Effect) -> EffectStyle {
    EffectStyle::new(effect, Fraction::ONE)
}

fn target(effect: Effect, position: Fraction) -> TargetEffect {
    TargetEffect::new(style(effect), position, None)
}

fn sample(effect: &Effect, ms: u64, position: Fraction) -> Rgb {
    effect.evaluate(at(ms), position, MotionPreference::Full)
}

fn stop(position: u16, color: Rgb) -> GradientStop {
    GradientStop {
        position: fraction(position),
        color,
    }
}

#[test]
fn rejects_unbounded_effect_inputs() {
    assert_eq!(Fraction::new(1_001), Err(EffectError::OutOfRange));
    for invalid in [0, 3_999, 600_001, u32::MAX] {
        assert_eq!(
            Effect::breathing(RED, invalid),
            Err(EffectError::InvalidPeriod)
        );
        assert_eq!(Effect::wave(RED, invalid), Err(EffectError::InvalidPeriod));
    }
    assert_eq!(Effect::rainbow(23_999), Err(EffectError::InvalidPeriod));
    assert_eq!(
        Effect::cycle([RED, GREEN], 7_999),
        Err(EffectError::InvalidPeriod)
    );
    assert_eq!(Effect::cycle([], 8_000), Err(EffectError::InvalidPalette));
    assert_eq!(
        Effect::cycle([RED], 8_000),
        Err(EffectError::InvalidPalette)
    );
    assert_eq!(
        Effect::cycle(std::iter::repeat(RED), 600_000),
        Err(EffectError::InvalidPalette)
    );
    assert_eq!(
        Effect::gradient([stop(0, RED), stop(999, BLUE)]),
        Err(EffectError::InvalidGradient)
    );
    assert_eq!(
        Effect::gradient([stop(1, RED), stop(1_000, BLUE)]),
        Err(EffectError::InvalidGradient)
    );
    assert_eq!(
        Effect::gradient([stop(0, RED), stop(0, GREEN), stop(1_000, BLUE)]),
        Err(EffectError::InvalidGradient)
    );
    assert_eq!(
        Effect::gradient([
            stop(0, RED),
            stop(750, GREEN),
            stop(500, BLUE),
            stop(1_000, RED)
        ]),
        Err(EffectError::InvalidGradient)
    );
    for invalid in [0, 1_999, 600_001, u32::MAX] {
        assert_eq!(
            DesiredTransition::new(RED, invalid),
            Err(EffectError::InvalidTransition)
        );
    }
}

#[test]
fn static_and_brightness_are_bounded_and_time_independent() {
    let effect = Effect::static_color(WHITE);
    assert_eq!(sample(&effect, 0, Fraction::ZERO), WHITE);
    assert_eq!(sample(&effect, 100_000, Fraction::ONE), WHITE);
    for mode in [MotionPreference::Reduced, MotionPreference::Full] {
        assert_eq!(
            EffectStyle::new(effect.clone(), Fraction::ZERO).evaluate(
                Duration::MAX,
                Fraction::ONE,
                mode
            ),
            BLACK
        );
        assert_eq!(
            EffectStyle::new(effect.clone(), fraction(500)).evaluate(
                Duration::MAX,
                Fraction::ONE,
                mode
            ),
            Rgb {
                red: 128,
                green: 128,
                blue: 128
            }
        );
    }
}

#[test]
fn breathing_is_deterministic_continuous_and_wraps() {
    let effect = Effect::breathing(RED, 4_000).unwrap();
    assert_eq!(
        sample(&effect, 0, Fraction::ZERO),
        Rgb {
            red: 51,
            green: 0,
            blue: 0
        }
    );
    assert_eq!(
        sample(&effect, 1_000, Fraction::ZERO),
        Rgb {
            red: 153,
            green: 0,
            blue: 0
        }
    );
    assert_eq!(sample(&effect, 2_000, Fraction::ZERO), RED);
    assert_eq!(
        sample(&effect, 3_000, Fraction::ONE),
        Rgb {
            red: 153,
            green: 0,
            blue: 0
        }
    );
    assert_eq!(
        sample(&effect, 4_000, Fraction::ZERO),
        sample(&effect, 0, Fraction::ZERO)
    );
    assert_eq!(
        sample(&effect, 4_000_000, Fraction::ONE),
        sample(&effect, 0, Fraction::ZERO)
    );
}

#[test]
fn rainbow_rotates_through_spatial_and_temporal_phase() {
    let effect = Effect::rainbow(24_000).unwrap();
    assert_eq!(sample(&effect, 0, Fraction::ZERO), RED);
    // Opposite phase is cyan. Position one wraps to the initial hue.
    assert_eq!(
        sample(&effect, 12_000, Fraction::ZERO),
        Rgb {
            red: 0,
            green: 255,
            blue: 255
        }
    );
    assert_eq!(
        sample(&effect, 0, fraction(500)),
        Rgb {
            red: 0,
            green: 255,
            blue: 255
        }
    );
    assert_eq!(sample(&effect, 0, Fraction::ONE), RED);
    assert_eq!(sample(&effect, 24_000, Fraction::ZERO), RED);
    assert_eq!(
        sample(&effect, 6_000, Fraction::ZERO),
        Rgb {
            red: 128,
            green: 255,
            blue: 0
        }
    );
}

#[test]
fn gradient_interpolates_explicit_ordered_stops_and_exact_endpoints() {
    let effect = Effect::gradient([stop(0, RED), stop(250, GREEN), stop(1_000, BLUE)]).unwrap();
    assert_eq!(sample(&effect, 2_000, Fraction::ZERO), RED);
    assert_eq!(
        sample(&effect, 4_000, fraction(125)),
        Rgb {
            red: 128,
            green: 128,
            blue: 0
        }
    );
    assert_eq!(sample(&effect, 0, fraction(250)), GREEN);
    assert_eq!(
        sample(&effect, 0, fraction(625)),
        Rgb {
            red: 0,
            green: 128,
            blue: 128
        }
    );
    assert_eq!(sample(&effect, 800_000, Fraction::ONE), BLUE);
}

#[test]
fn cycle_interpolates_including_last_to_first_instead_of_flashing() {
    let effect = Effect::cycle([RED, BLUE], 8_000).unwrap();
    let purple = Rgb {
        red: 128,
        green: 0,
        blue: 128,
    };
    assert_eq!(sample(&effect, 0, Fraction::ZERO), RED);
    assert_eq!(sample(&effect, 2_000, Fraction::ZERO), purple);
    assert_eq!(sample(&effect, 4_000, Fraction::ZERO), BLUE);
    assert_eq!(sample(&effect, 6_000, Fraction::ONE), purple);
    assert_eq!(sample(&effect, 8_000, Fraction::ZERO), RED);
}

#[test]
fn wave_uses_shared_time_and_explicit_spatial_positions() {
    let effect = Effect::wave(WHITE, 4_000).unwrap();
    let low = Rgb {
        red: 51,
        green: 51,
        blue: 51,
    };
    assert_eq!(sample(&effect, 0, Fraction::ZERO), low);
    assert_eq!(sample(&effect, 0, fraction(500)), WHITE);
    assert_eq!(sample(&effect, 2_000, Fraction::ZERO), WHITE);
    assert_eq!(sample(&effect, 2_000, fraction(500)), low);
}

#[test]
fn reduced_motion_defaults_to_stationary_frames_for_every_pattern() {
    assert_eq!(MotionPreference::default(), MotionPreference::Reduced);
    for effect in [
        Effect::static_color(RED),
        Effect::breathing(RED, 4_000).unwrap(),
        Effect::rainbow(24_000).unwrap(),
        Effect::gradient([stop(0, RED), stop(1_000, BLUE)]).unwrap(),
        Effect::cycle([RED, BLUE], 8_000).unwrap(),
        Effect::wave(RED, 4_000).unwrap(),
    ] {
        for position in [Fraction::ZERO, fraction(333), Fraction::ONE] {
            let initial = effect.evaluate(Duration::ZERO, position, MotionPreference::Reduced);
            assert_eq!(
                effect.evaluate(Duration::MAX, position, MotionPreference::Reduced),
                initial
            );
            let huge = effect.evaluate(Duration::MAX, position, MotionPreference::Full);
            assert_eq!(
                effect.evaluate(Duration::MAX, position, MotionPreference::Full),
                huge
            );
        }
    }
}

#[test]
fn transition_uses_explicit_desired_start_and_respects_brightness_and_reduced_motion() {
    let transition = DesiredTransition::new(RED, 2_000).unwrap();
    let assignment = TargetEffect::new(
        style(Effect::static_color(BLUE)),
        Fraction::ZERO,
        Some(transition),
    );
    assert_eq!(assignment.evaluate(at(0), MotionPreference::Full), RED);
    assert_eq!(
        assignment.evaluate(at(1_000), MotionPreference::Full),
        Rgb {
            red: 128,
            green: 0,
            blue: 128
        }
    );
    assert_eq!(assignment.evaluate(at(2_000), MotionPreference::Full), BLUE);
    assert_eq!(
        assignment.evaluate(Duration::MAX, MotionPreference::Full),
        BLUE
    );
    assert_eq!(assignment.evaluate(at(0), MotionPreference::Reduced), BLUE);

    let limited = TargetEffect::new(
        EffectStyle::new(Effect::static_color(WHITE), fraction(250)),
        Fraction::ZERO,
        Some(DesiredTransition::new(WHITE, 2_000).unwrap()),
    );
    for ms in [0, 1_000, 2_000, 60_000] {
        assert_eq!(
            limited.evaluate(at(ms), MotionPreference::Full),
            Rgb {
                red: 64,
                green: 64,
                blue: 64
            }
        );
    }
}

#[test]
fn group_positions_are_synchronized_and_direct_assignment_overrides_group() {
    let group = EffectGroup::new(
        style(Effect::wave(WHITE, 4_000).unwrap()),
        [
            (id(1), Fraction::ZERO),
            (id(2), fraction(500)),
            (id(3), Fraction::ZERO),
        ],
    )
    .unwrap();
    let plan = EffectPlan::new(
        [group],
        [(id(3), target(Effect::static_color(RED), Fraction::ZERO))],
        MotionPreference::Full,
    )
    .unwrap();
    let first = plan.evaluate(at(0));
    assert_eq!(first.len(), 3);
    assert_eq!(
        first[&id(1)],
        Rgb {
            red: 51,
            green: 51,
            blue: 51
        }
    );
    assert_eq!(first[&id(2)], WHITE);
    assert_eq!(first[&id(3)], RED);
    let next = plan.evaluate(at(2_000));
    assert_eq!(next[&id(1)], WHITE);
    assert_eq!(next[&id(2)], first[&id(1)]);
    assert_eq!(next[&id(3)], RED);
}

#[test]
fn overlapping_groups_and_duplicate_direct_targets_are_rejected() {
    let first =
        EffectGroup::new(style(Effect::static_color(RED)), [(id(1), Fraction::ZERO)]).unwrap();
    let second =
        EffectGroup::new(style(Effect::static_color(BLUE)), [(id(1), Fraction::ONE)]).unwrap();
    assert_eq!(
        EffectPlan::new([first.clone(), second], [], MotionPreference::Reduced),
        Err(EffectError::DuplicateGroupTarget)
    );
    assert_eq!(
        EffectPlan::new(
            [first],
            [
                (id(1), target(Effect::static_color(RED), Fraction::ZERO)),
                (id(1), target(Effect::static_color(BLUE), Fraction::ONE)),
            ],
            MotionPreference::Reduced
        ),
        Err(EffectError::DuplicateDirectTarget)
    );
    assert_eq!(
        EffectGroup::new(style(Effect::static_color(RED)), []),
        Err(EffectError::EmptyGroup)
    );
    assert_eq!(
        EffectGroup::new(
            style(Effect::static_color(RED)),
            [(id(1), Fraction::ZERO), (id(1), Fraction::ONE)]
        ),
        Err(EffectError::DuplicateGroupTarget)
    );
}

#[test]
fn composition_bounds_input_even_with_overrides_and_infinite_iterators() {
    let max_group = EffectGroup::new(
        style(Effect::static_color(RED)),
        (0..MAX_EFFECT_TARGETS).map(|i| (id(i), Fraction::ZERO)),
    )
    .unwrap();
    let plan = EffectPlan::new(
        [max_group.clone()],
        [(id(0), target(Effect::static_color(BLUE), Fraction::ZERO))],
        MotionPreference::Reduced,
    )
    .unwrap();
    assert_eq!(plan.evaluate(Duration::ZERO).len(), MAX_EFFECT_TARGETS);
    assert_eq!(plan.evaluate(Duration::ZERO)[&id(0)], BLUE);
    assert_eq!(
        EffectPlan::new(
            [max_group],
            [(
                id(MAX_EFFECT_TARGETS),
                target(Effect::static_color(BLUE), Fraction::ZERO)
            )],
            MotionPreference::Reduced
        ),
        Err(EffectError::TooManyTargets)
    );
    assert_eq!(
        EffectGroup::new(
            style(Effect::static_color(RED)),
            (0..).map(|i| (id(i), Fraction::ZERO))
        ),
        Err(EffectError::TooManyTargets)
    );
    let groups = (0..).map(|i| {
        EffectGroup::new(style(Effect::static_color(RED)), [(id(i), Fraction::ZERO)]).unwrap()
    });
    assert_eq!(
        EffectPlan::new(groups, [], MotionPreference::Reduced),
        Err(EffectError::TooManyGroups)
    );
}

fn breathing_plan(motion: MotionPreference) -> EffectPlan {
    EffectPlan::new(
        [],
        [(
            id(1),
            target(Effect::breathing(RED, 4_000).unwrap(), Fraction::ZERO),
        )],
        motion,
    )
    .unwrap()
}

#[test]
fn sampler_coalesces_to_latest_time_and_never_queues_missed_frames() {
    let plan = breathing_plan(MotionPreference::Full);
    let mut sampler = FrameSampler::new(plan.clone(), Duration::ZERO);
    assert_eq!(
        sampler.sample_at(at(0)).unwrap(),
        Some(plan.evaluate(at(0)))
    );
    assert_eq!(sampler.sample_at(at(99)).unwrap(), None);
    assert_eq!(
        sampler.sample_at(at(100)).unwrap(),
        Some(plan.evaluate(at(100)))
    );
    assert_eq!(
        sampler.sample_at(at(2_125)).unwrap(),
        Some(plan.evaluate(at(2_125)))
    );
    assert_eq!(sampler.sample_at(at(2_126)).unwrap(), None);
    assert_eq!(sampler.sample_at(at(2_125 + 4_000)).unwrap(), None); // identical phase/color
}

#[test]
fn sampler_respects_stricter_cadence_and_suppresses_identical_reduced_frame() {
    let plan = breathing_plan(MotionPreference::Full);
    let mut sampler = FrameSampler::new(plan.clone(), at(500));
    assert!(sampler.sample_at(at(0)).unwrap().is_some());
    assert!(sampler.sample_at(at(499)).unwrap().is_none());
    assert_eq!(
        sampler.sample_at(at(500)).unwrap(),
        Some(plan.evaluate(at(500)))
    );

    let mut reduced = FrameSampler::new(breathing_plan(MotionPreference::Reduced), Duration::ZERO);
    assert!(reduced.sample_at(at(0)).unwrap().is_some());
    assert!(reduced.sample_at(at(500)).unwrap().is_none());
    assert!(reduced.sample_at(Duration::MAX).unwrap().is_none());
}

#[test]
fn sampler_stops_on_manual_owner_signal_or_regressed_clock_without_replay() {
    let mut sampler = FrameSampler::new(breathing_plan(MotionPreference::Full), Duration::ZERO);
    assert!(sampler.sample_at(at(100)).unwrap().is_some());
    assert!(sampler.sample_at(at(150)).unwrap().is_none());
    // Regression within a throttled window is detected too.
    assert_eq!(sampler.sample_at(at(149)), Err(EffectError::ClockRegressed));
    assert_eq!(sampler.sample_at(at(2_000)), Err(EffectError::Stopped));

    let mut cancelled = FrameSampler::new(breathing_plan(MotionPreference::Full), Duration::ZERO);
    cancelled.stop();
    assert_eq!(
        cancelled.sample_at(Duration::ZERO),
        Err(EffectError::Stopped)
    );
}
