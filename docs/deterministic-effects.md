# Deterministic effect planning (software-only increment)

This increment addresses the deterministic domain and frame-planning portion of
[#15](https://github.com/Rigmix/ChromaForge/issues/15) using the existing
adapter-qualified application identity, not controller indices or LED geometry.
The portable [effects module](../src/effects.rs) has no dependencies, I/O,
threads, wall-clock reads, hardware capability claims or renderer commands.
It does not replace the authority and arbitration boundary defined by
[ADR 0002](adr-0002-windows-stack-and-port-boundaries.md).

## Defined desired behavior

| Effect | Deterministic desired color |
| --- | --- |
| Static | The explicitly chosen RGB color, independent of time and position. |
| Breathing | A continuous piecewise-linear triangular brightness envelope, 20%–100% of the chosen color, with no timed off/on mode. |
| Rainbow | A continuous six-sector RGB hue interpolation, moving in time with an explicit spatial phase offset. |
| Gradient | A stationary piecewise-linear spatial interpolation across validated, ordered color stops including both endpoints. |
| Cycle | Continuous temporal interpolation through a closed color palette, including last-to-first. |
| Wave | The breathing envelope with an explicit spatial phase offset and shared temporal origin. |

RGB interpolation uses rounded integer arithmetic between caller-supplied
desired colors; it is not perceptually calibrated color or hardware feedback.
Brightness is an integer fraction from 0 to 1,000 (thousandths), applied to
each channel. Time uses elapsed monotonic milliseconds provided by the caller,
position is an integer fraction from 0 to 1,000, and non-static time phase
wraps modulo the validated period. Maximum periods are ten minutes. Breathing
and wave require at least four seconds per full cycle; rainbow and palette
cycle require four seconds per hue or palette segment. Palette/gradient input
is bounded to 2–16 colors. These are conservative software policies, not
device-specific rate/brightness limits or medical safety certification.
There is no flash or strobe mode.

The default motion preference is reduced: temporal phase is fixed at zero,
spatial phase remains meaningful, and transition animation is disabled.
Animation requires explicit full-motion selection. Optional transitions of
two seconds to ten minutes interpolate from an explicitly provided prior
desired (not observed) color, bounded by the current brightness cap, toward
the evaluated target. That source must be chosen by the future application
owner, never fabricated from an acknowledgement. The reduced-motion setting
takes precedence over every animation/transition. Changing desired scenes or
motion preferences is not an implicit reapplication.

An effect group assigns one style and common elapsed time origin with explicit
positions for each adapter-qualified device. Overlaps across groups, duplicate
group membership and duplicate direct target assignments are rejected. A
specific direct device assignment deliberately overrides a group assignment.
Group membership is never discovered or substituted automatically. Scene
construction is bounded at 32 groups and 256 unique targets, each having one
desired RGB value. Assigning multiple qualified IDs is not evidence that they
identify distinct physical devices or that they support any effect.

## Planning cadence and limitations

The frame sampler consumes caller-supplied monotonic elapsed time. It
evaluates at most one latest frame per 100 ms (or a stricter caller-supplied
interval), suppresses identical frames, and never catches up with a queue of
missed historical frames. A regressed clock permanently stops that sampler.
The future application owner must stop it on cancellation, manual override,
uncertain dispatch or loss of authority; stopping is terminal and does
not release, reconcile, reacquire or replay anything. A new sampler requires
explicit construction. The returned map is only desired state, not a hardware
operation or an acknowledgement/observation.

This is not a background runtime or a guarantee of safe physical dispatch.
Sparse samples may skip intermediate desired colors. The future owner must
apply device-specific capability, ownership, reduced-motion and stricter
rate/brightness policy, including actual dispatch-completion cooldown and a
bounded dispatch budget; a desired sample interval cannot substitute for
those limits. A change of profile/target, device reconnect, or unknown result
must not cause an automatic write. Multiple targets do not imply simultaneous
or atomic device updates. Manual control retains priority over effects.
No runtime integration, device activation, external adapter, wallpaper
change, persistence-schema change or IPC surface is introduced here.

## Validation scope

Deterministic tests cover exact samples, wraparound, composition and direct
precedence, duplicate/invalid/unbounded inputs, reduced motion, brightness,
explicit transitions, cadence, coalescing, repeated frames and terminal stop
on cancellation/clock regression. Run the existing offline core gates
(formatting, strict Clippy and tests) on the final candidate tree; execution
results belong to the exact candidate validation report, not this design note.

Remaining acceptance work includes the actual #9 manager/authority
integration, device-support and rate facts, effect lifecycle/manual override
integration and verified targeting. Dependencies #7, #9 and #11 must be
satisfied before issue closure. This slice is not evidence of physical
exclusive control, actual RGB observation or complete #15 acceptance.
