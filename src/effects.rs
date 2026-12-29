//! Pure desired-color evaluation. This module owns no device, transport or clock.
//! Its frame budget is an application planning limit, not a hardware update rate.

use crate::{Rgb, discovery::QualifiedDeviceId};
use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

const SCALE: u32 = 1_000;
pub const MAX_EFFECT_TARGETS: usize = 256;
pub const MAX_EFFECT_GROUPS: usize = 32;
pub const MAX_EFFECT_COLORS: usize = 16;
pub const MIN_FRAME_INTERVAL: Duration = Duration::from_millis(100);
const MIN_PERIOD_MS: u32 = 4_000;
const MIN_TRANSITION_MS: u32 = 2_000;
const MAX_DURATION_MS: u32 = 600_000;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EffectError {
    OutOfRange,
    InvalidPeriod,
    InvalidTransition,
    InvalidPalette,
    InvalidGradient,
    TooManyTargets,
    TooManyGroups,
    EmptyGroup,
    DuplicateGroupTarget,
    DuplicateDirectTarget,
    ClockRegressed,
    Stopped,
}

/// Integer fraction in thousandths, inclusive of both endpoints.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Fraction(u16);

impl Fraction {
    pub const ZERO: Self = Self(0);
    pub const ONE: Self = Self(SCALE as u16);

    pub fn new(thousandths: u16) -> Result<Self, EffectError> {
        if u32::from(thousandths) <= SCALE {
            Ok(Self(thousandths))
        } else {
            Err(EffectError::OutOfRange)
        }
    }

    fn units(self) -> u32 {
        u32::from(self.0)
    }
}

/// Motion must be explicitly opted into; the safe default evaluates a stationary frame.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum MotionPreference {
    #[default]
    Reduced,
    Full,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GradientStop {
    pub position: Fraction,
    pub color: Rgb,
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum Pattern {
    Static(Rgb),
    Breathing { color: Rgb, period_ms: u32 },
    Rainbow { period_ms: u32 },
    Gradient(Vec<GradientStop>),
    Cycle { colors: Vec<Rgb>, period_ms: u32 },
    Wave { color: Rgb, period_ms: u32 },
}

/// Validated effect, with no arbitrary commands, flash mode or hardware capability.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Effect(Pattern);

impl Effect {
    pub fn static_color(color: Rgb) -> Self {
        Self(Pattern::Static(color))
    }

    pub fn breathing(color: Rgb, period_ms: u32) -> Result<Self, EffectError> {
        validate_period(period_ms, 1)?;
        Ok(Self(Pattern::Breathing { color, period_ms }))
    }

    pub fn rainbow(period_ms: u32) -> Result<Self, EffectError> {
        // Six continuous hue sectors; each sector has a conservative duration.
        validate_period(period_ms, 6)?;
        Ok(Self(Pattern::Rainbow { period_ms }))
    }

    pub fn gradient(stops: impl IntoIterator<Item = GradientStop>) -> Result<Self, EffectError> {
        let stops = collect_colors(stops)?;
        if stops.first().map(|stop| stop.position) != Some(Fraction::ZERO)
            || stops.last().map(|stop| stop.position) != Some(Fraction::ONE)
            || stops
                .windows(2)
                .any(|pair| pair[0].position >= pair[1].position)
        {
            return Err(EffectError::InvalidGradient);
        }
        Ok(Self(Pattern::Gradient(stops)))
    }

    pub fn cycle(
        colors: impl IntoIterator<Item = Rgb>,
        period_ms: u32,
    ) -> Result<Self, EffectError> {
        let colors = collect_colors(colors)?;
        validate_period(period_ms, colors.len() as u32)?;
        Ok(Self(Pattern::Cycle { colors, period_ms }))
    }

    pub fn wave(color: Rgb, period_ms: u32) -> Result<Self, EffectError> {
        validate_period(period_ms, 1)?;
        Ok(Self(Pattern::Wave { color, period_ms }))
    }

    fn evaluate(&self, elapsed: Duration, position: Fraction, motion: MotionPreference) -> Rgb {
        // Reduced motion fixes temporal phase; spatial composition remains intact.
        let elapsed = if motion == MotionPreference::Reduced {
            Duration::ZERO
        } else {
            elapsed
        };
        match &self.0 {
            Pattern::Static(color) => *color,
            Pattern::Breathing { color, period_ms } => {
                scale_color(*color, triangle_level(phase(elapsed, *period_ms)))
            }
            Pattern::Rainbow { period_ms } => {
                const HUES: [Rgb; 6] = [
                    Rgb {
                        red: 255,
                        green: 0,
                        blue: 0,
                    },
                    Rgb {
                        red: 255,
                        green: 255,
                        blue: 0,
                    },
                    Rgb {
                        red: 0,
                        green: 255,
                        blue: 0,
                    },
                    Rgb {
                        red: 0,
                        green: 255,
                        blue: 255,
                    },
                    Rgb {
                        red: 0,
                        green: 0,
                        blue: 255,
                    },
                    Rgb {
                        red: 255,
                        green: 0,
                        blue: 255,
                    },
                ];
                cyclic_color(&HUES, shifted_phase(elapsed, *period_ms, position))
            }
            Pattern::Gradient(stops) => gradient_color(stops, position),
            Pattern::Cycle { colors, period_ms } => {
                cyclic_color(colors, phase(elapsed, *period_ms))
            }
            Pattern::Wave { color, period_ms } => scale_color(
                *color,
                triangle_level(shifted_phase(elapsed, *period_ms, position)),
            ),
        }
    }
}

fn collect_colors<T>(values: impl IntoIterator<Item = T>) -> Result<Vec<T>, EffectError> {
    let mut result = Vec::new();
    for value in values {
        if result.len() >= MAX_EFFECT_COLORS {
            return Err(EffectError::InvalidPalette);
        }
        result.push(value);
    }
    if result.len() < 2 {
        return Err(EffectError::InvalidPalette);
    }
    Ok(result)
}

fn validate_period(period_ms: u32, segments: u32) -> Result<(), EffectError> {
    if (MIN_PERIOD_MS * segments..=MAX_DURATION_MS).contains(&period_ms) {
        Ok(())
    } else {
        Err(EffectError::InvalidPeriod)
    }
}

fn phase(elapsed: Duration, period_ms: u32) -> u32 {
    // Modulo first: even Duration::MAX cannot overflow.
    let within = (elapsed.as_millis() % u128::from(period_ms)) as u32;
    within * SCALE / period_ms
}

fn shifted_phase(elapsed: Duration, period_ms: u32, position: Fraction) -> u32 {
    (phase(elapsed, period_ms) + position.units()) % SCALE
}

fn triangle_level(phase: u32) -> u32 {
    // Continuous triangle between 20% and 100%, never a timed on/off flash.
    let triangle = if phase <= SCALE / 2 {
        phase * 2
    } else {
        (SCALE - phase) * 2
    };
    200 + triangle * 800 / SCALE
}

fn scale_channel(value: u8, level: u32) -> u8 {
    ((u32::from(value) * level + SCALE / 2) / SCALE) as u8
}

fn scale_color(color: Rgb, level: u32) -> Rgb {
    Rgb {
        red: scale_channel(color.red, level),
        green: scale_channel(color.green, level),
        blue: scale_channel(color.blue, level),
    }
}

fn mix_channel(from: u8, to: u8, numerator: u32, denominator: u32) -> u8 {
    ((u32::from(from) * (denominator - numerator) + u32::from(to) * numerator + denominator / 2)
        / denominator) as u8
}

fn mix_color(from: Rgb, to: Rgb, numerator: u32, denominator: u32) -> Rgb {
    Rgb {
        red: mix_channel(from.red, to.red, numerator, denominator),
        green: mix_channel(from.green, to.green, numerator, denominator),
        blue: mix_channel(from.blue, to.blue, numerator, denominator),
    }
}

fn gradient_color(stops: &[GradientStop], position: Fraction) -> Rgb {
    let position = position.units();
    for pair in stops.windows(2) {
        let left = pair[0];
        let right = pair[1];
        if position <= right.position.units() {
            return mix_color(
                left.color,
                right.color,
                position - left.position.units(),
                right.position.units() - left.position.units(),
            );
        }
    }
    // Construction requires an endpoint at 100%; this branch is unreachable.
    stops[stops.len() - 1].color
}

fn cyclic_color(colors: &[Rgb], phase: u32) -> Rgb {
    let index = phase * colors.len() as u32;
    let left = (index / SCALE) as usize;
    mix_color(
        colors[left],
        colors[(left + 1) % colors.len()],
        index % SCALE,
        SCALE,
    )
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EffectStyle {
    effect: Effect,
    brightness: Fraction,
}

impl EffectStyle {
    pub fn new(effect: Effect, brightness: Fraction) -> Self {
        Self { effect, brightness }
    }

    pub fn evaluate(&self, elapsed: Duration, position: Fraction, motion: MotionPreference) -> Rgb {
        scale_color(
            self.effect.evaluate(elapsed, position, motion),
            self.brightness.units(),
        )
    }
}

/// Optional interpolation from explicitly supplied prior *desired* color.
/// This is not a hardware readback and does not create an observation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DesiredTransition {
    from: Rgb,
    duration_ms: u32,
}

impl DesiredTransition {
    pub fn new(from: Rgb, duration_ms: u32) -> Result<Self, EffectError> {
        if !(MIN_TRANSITION_MS..=MAX_DURATION_MS).contains(&duration_ms) {
            return Err(EffectError::InvalidTransition);
        }
        Ok(Self { from, duration_ms })
    }

    fn apply(self, target: Rgb, elapsed: Duration, motion: MotionPreference) -> Rgb {
        if motion == MotionPreference::Reduced
            || elapsed.as_millis() >= u128::from(self.duration_ms)
        {
            return target;
        }
        mix_color(
            self.from,
            target,
            elapsed.as_millis() as u32,
            self.duration_ms,
        )
    }
}

/// One explicit target assignment; position is desired composition, not LED geometry.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TargetEffect {
    style: EffectStyle,
    position: Fraction,
    transition: Option<DesiredTransition>,
}

impl TargetEffect {
    pub fn new(
        style: EffectStyle,
        position: Fraction,
        transition: Option<DesiredTransition>,
    ) -> Self {
        Self {
            style,
            position,
            transition,
        }
    }

    fn evaluate(&self, elapsed: Duration, motion: MotionPreference) -> Rgb {
        let target = self.style.evaluate(elapsed, self.position, motion);
        match self.transition {
            // Bound the starting color by the current brightness cap too.
            Some(transition) => {
                let cap = scale_channel(255, self.style.brightness.units());
                let bounded = DesiredTransition {
                    from: Rgb {
                        red: transition.from.red.min(cap),
                        green: transition.from.green.min(cap),
                        blue: transition.from.blue.min(cap),
                    },
                    ..transition
                };
                bounded.apply(target, elapsed, motion)
            }
            None => target,
        }
    }
}

/// A group shares one effect and one time origin, with explicit per-device positions.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EffectGroup {
    style: EffectStyle,
    members: BTreeMap<QualifiedDeviceId, Fraction>,
}

impl EffectGroup {
    pub fn new(
        style: EffectStyle,
        members: impl IntoIterator<Item = (QualifiedDeviceId, Fraction)>,
    ) -> Result<Self, EffectError> {
        let mut unique = BTreeMap::new();
        for (target, position) in members {
            if unique.len() == MAX_EFFECT_TARGETS {
                return Err(EffectError::TooManyTargets);
            }
            if unique.insert(target, position).is_some() {
                return Err(EffectError::DuplicateGroupTarget);
            }
        }
        if unique.is_empty() {
            return Err(EffectError::EmptyGroup);
        }
        Ok(Self {
            style,
            members: unique,
        })
    }
}

/// A complete bounded desired scene. Ambiguous group overlaps fail validation;
/// an explicit direct assignment overrides a group assignment for the same ID.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EffectPlan {
    targets: BTreeMap<QualifiedDeviceId, TargetEffect>,
    motion: MotionPreference,
}

pub type DesiredFrame = BTreeMap<QualifiedDeviceId, Rgb>;

impl EffectPlan {
    pub fn new(
        groups: impl IntoIterator<Item = EffectGroup>,
        direct: impl IntoIterator<Item = (QualifiedDeviceId, TargetEffect)>,
        motion: MotionPreference,
    ) -> Result<Self, EffectError> {
        let mut targets = BTreeMap::new();
        for (index, group) in groups.into_iter().enumerate() {
            if index >= MAX_EFFECT_GROUPS {
                return Err(EffectError::TooManyGroups);
            }
            for (target, position) in group.members {
                if targets.len() >= MAX_EFFECT_TARGETS {
                    return Err(EffectError::TooManyTargets);
                }
                if targets
                    .insert(
                        target,
                        TargetEffect::new(group.style.clone(), position, None),
                    )
                    .is_some()
                {
                    return Err(EffectError::DuplicateGroupTarget);
                }
            }
        }
        let mut direct_ids = BTreeSet::new();
        for (target, assignment) in direct {
            if direct_ids.len() >= MAX_EFFECT_TARGETS
                || (targets.len() >= MAX_EFFECT_TARGETS && !targets.contains_key(&target))
            {
                return Err(EffectError::TooManyTargets);
            }
            if !direct_ids.insert(target.clone()) {
                return Err(EffectError::DuplicateDirectTarget);
            }
            targets.insert(target, assignment);
        }
        Ok(Self { targets, motion })
    }

    /// The caller supplies elapsed time from a common monotonic activation origin.
    /// No device calls, capability checks, queues or implicit reapplication occur.
    pub fn evaluate(&self, elapsed: Duration) -> DesiredFrame {
        self.targets
            .iter()
            .map(|(target, assignment)| (target.clone(), assignment.evaluate(elapsed, self.motion)))
            .collect()
    }
}

/// Bounds desired-frame production, not physical dispatch. Never accumulates
/// missed frames, retries a frame or owns a background thread. A stopped
/// sampler is terminal; a caller must explicitly construct a new plan/sampler.
pub struct FrameSampler {
    plan: EffectPlan,
    interval: Duration,
    last_sample: Option<Duration>,
    last_frame: Option<DesiredFrame>,
    last_clock: Option<Duration>,
    stopped: bool,
}

impl FrameSampler {
    /// A caller may request a stricter cadence; the planning floor cannot be lowered.
    pub fn new(plan: EffectPlan, interval: Duration) -> Self {
        Self {
            plan,
            interval: interval.max(MIN_FRAME_INTERVAL),
            last_sample: None,
            last_frame: None,
            last_clock: None,
            stopped: false,
        }
    }

    /// Explicit cancellation/loss-of-authority signal from a future application owner.
    /// It does not release, reconcile or reacquire a device.
    pub fn stop(&mut self) {
        self.stopped = true;
        self.last_frame = None;
    }

    pub fn sample_at(&mut self, elapsed: Duration) -> Result<Option<DesiredFrame>, EffectError> {
        if self.stopped {
            return Err(EffectError::Stopped);
        }
        if self.last_clock.is_some_and(|last| elapsed < last) {
            self.stop();
            return Err(EffectError::ClockRegressed);
        }
        self.last_clock = Some(elapsed);
        if self
            .last_sample
            .is_some_and(|last| elapsed - last < self.interval)
        {
            return Ok(None);
        }
        self.last_sample = Some(elapsed);
        let frame = self.plan.evaluate(elapsed);
        if self.last_frame.as_ref() == Some(&frame) {
            return Ok(None);
        }
        self.last_frame = Some(frame.clone());
        Ok(Some(frame))
    }
}

#[cfg(test)]
mod tests;
