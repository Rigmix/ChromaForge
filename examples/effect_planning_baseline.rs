//! Bounded CPU-only measurements of the actual desired-effect planning API.
//! This executable creates synthetic identifiers; it never discovers a device.

use chromaforge_core::{
    DeviceId,
    discovery::{AdapterId, QualifiedDeviceId},
    effects::{
        Effect, EffectGroup, EffectPlan, EffectStyle, Fraction, FrameSampler, MAX_EFFECT_TARGETS,
        MIN_FRAME_INTERVAL, MotionPreference,
    },
};
use std::hint::black_box;
use std::time::{Duration, Instant};

const WARMUP: usize = 128;
const SAMPLES: usize = 2_048;
const RUN_BUDGET: Duration = Duration::from_secs(30);

fn scene(targets: usize) -> EffectPlan {
    assert!(matches!(targets, 1 | MAX_EFFECT_TARGETS));
    let adapter = AdapterId::parse("benchmark").expect("fixed fixture namespace");
    let style = EffectStyle::new(
        Effect::rainbow(24_000).expect("fixed valid period"),
        Fraction::ONE,
    );
    let members = (0..targets).map(|index| {
        let local = DeviceId::parse(&format!("synthetic-{index:03}")).expect("fixed fixture ID");
        let position = (index * 1_000 / (targets - 1).max(1)) as u16;
        (
            QualifiedDeviceId::new(adapter.clone(), local),
            Fraction::new(position).expect("bounded fixture position"),
        )
    });
    let group = EffectGroup::new(style, members).expect("fixed valid fixture group");
    EffectPlan::new([group], [], MotionPreference::Full).expect("bounded fixture scene")
}

fn checkpoint(start: Instant) -> Result<(), &'static str> {
    let elapsed = Instant::now()
        .checked_duration_since(start)
        .ok_or("measurement clock regressed")?;
    if elapsed >= RUN_BUDGET {
        return Err("measurement budget exhausted; no complete baseline");
    }
    Ok(())
}

fn measure<T>(operation: impl FnOnce() -> T) -> Result<(T, u128), &'static str> {
    let start = Instant::now();
    let result = black_box(operation());
    let elapsed = Instant::now()
        .checked_duration_since(start)
        .ok_or("measurement clock regressed")?;
    Ok((result, elapsed.as_nanos()))
}

#[derive(Debug, Eq, PartialEq)]
struct Distribution {
    p50: u128,
    p95: u128,
    p99: u128,
    max: u128,
}

fn distribution(samples: &mut [u128]) -> Option<Distribution> {
    samples.sort_unstable();
    let max = *samples.last()?;
    // Nearest rank over a nonempty sample; sample size is bounded by SAMPLES.
    let rank = |percent: usize| samples[(samples.len() * percent).div_ceil(100) - 1];
    Some(Distribution {
        p50: rank(50),
        p95: rank(95),
        p99: rank(99),
        max,
    })
}

struct Case {
    targets: usize,
    operation: &'static str,
    latency: Distribution,
}

fn measure_scene(targets: usize, start: Instant) -> Result<[Case; 3], &'static str> {
    let plan = scene(targets);
    let mut sampler = FrameSampler::new(plan.clone(), MIN_FRAME_INTERVAL);
    let mut evaluate = Vec::with_capacity(SAMPLES);
    let mut admitted = Vec::with_capacity(SAMPLES);
    let mut early = Vec::with_capacity(SAMPLES);

    for step in 0..WARMUP + SAMPLES {
        checkpoint(start)?;
        // Synthetic elapsed time advances by the planning interval; no sleeps.
        let elapsed = MIN_FRAME_INTERVAL * step as u32;
        let (frame, elapsed_ns) = measure(|| plan.evaluate(black_box(elapsed)))?;
        if frame.len() != targets {
            return Err("unexpected synthetic frame cardinality");
        }
        drop(frame);

        checkpoint(start)?;
        let (sample, admitted_ns) = measure(|| sampler.sample_at(black_box(elapsed)))?;
        let sample = sample.map_err(|_| "unexpected sampler error")?;
        if sample.as_ref().map(|frame| frame.len()) != Some(targets) {
            return Err("expected a changed frame at each admitted synthetic instant");
        }
        drop(sample);

        checkpoint(start)?;
        let (sample, early_ns) =
            measure(|| sampler.sample_at(black_box(elapsed + Duration::from_millis(1))))?;
        if sample
            .map_err(|_| "unexpected early sampler error")?
            .is_some()
        {
            return Err("expected suppression for the early synthetic call");
        }

        if step >= WARMUP {
            evaluate.push(elapsed_ns);
            admitted.push(admitted_ns);
            early.push(early_ns);
        }
    }

    checkpoint(start)?;
    let case = |operation, samples: &mut [u128]| -> Result<Case, &'static str> {
        if samples.len() != SAMPLES {
            return Err("incomplete sample series");
        }
        Ok(Case {
            targets,
            operation,
            latency: distribution(samples).ok_or("empty sample series")?,
        })
    };
    Ok([
        case("evaluate", &mut evaluate)?,
        case("sample_admitted", &mut admitted)?,
        case("sample_early_suppressed", &mut early)?,
    ])
}

fn run() -> Result<(), &'static str> {
    if cfg!(debug_assertions) {
        return Err("use a release build for the documented baseline");
    }
    let start = Instant::now();
    let one = measure_scene(1, start)?;
    let maximum = measure_scene(MAX_EFFECT_TARGETS, start)?;
    checkpoint(start)?;

    // No partial result is printed on an unsuccessful run.
    println!(
        "effect_planning_baseline_v2 warmup={WARMUP} samples_per_case={SAMPLES} interval_ns={} operation_unit=call latency_unit=ns",
        MIN_FRAME_INTERVAL.as_nanos()
    );
    for case in one.into_iter().chain(maximum) {
        println!(
            "targets={} operation={} p50={} p95={} p99={} max={}",
            case.targets,
            case.operation,
            case.latency.p50,
            case.latency.p95,
            case.latency.p99,
            case.latency.max
        );
    }
    Ok(())
}

fn main() -> std::process::ExitCode {
    if let Err(message) = run() {
        eprintln!("{message}");
        std::process::ExitCode::FAILURE
    } else {
        std::process::ExitCode::SUCCESS
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromaforge_core::Rgb;

    #[test]
    fn nearest_rank_on_unsorted_and_singleton_samples() {
        let mut values: Vec<u128> = (1..=20).rev().collect();
        assert_eq!(
            distribution(&mut values),
            Some(Distribution {
                p50: 10,
                p95: 19,
                p99: 20,
                max: 20,
            })
        );
        assert_eq!(
            distribution(&mut [0]),
            Some(Distribution {
                p50: 0,
                p95: 0,
                p99: 0,
                max: 0,
            })
        );
        let mut hundred: Vec<u128> = (1..=100).rev().collect();
        assert_eq!(
            distribution(&mut hundred),
            Some(Distribution {
                p50: 50,
                p95: 95,
                p99: 99,
                max: 100,
            })
        );
        assert_eq!(distribution(&mut []), None);
    }

    #[test]
    fn fixtures_use_actual_plan_and_bounded_sampler_semantics() {
        for targets in [1, MAX_EFFECT_TARGETS] {
            let plan = scene(targets);
            let first = plan.evaluate(Duration::ZERO);
            assert_eq!(first.len(), targets);
            assert_eq!(
                first.values().next(),
                Some(&Rgb {
                    red: 255,
                    green: 0,
                    blue: 0,
                })
            );
            let mut sampler = FrameSampler::new(plan.clone(), MIN_FRAME_INTERVAL);
            // A whole rainbow period including wrap-around is covered.
            for step in 0..=240 {
                let elapsed = MIN_FRAME_INTERVAL * step;
                assert_eq!(sampler.sample_at(elapsed), Ok(Some(plan.evaluate(elapsed))));
                assert_eq!(
                    sampler.sample_at(elapsed + Duration::from_millis(1)),
                    Ok(None)
                );
            }
        }
    }
}
