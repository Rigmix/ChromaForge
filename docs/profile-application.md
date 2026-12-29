# Explicit application of saved static-colour profiles

Bounded native software scope for [#14](https://github.com/Rigmix/ChromaForge/issues/14).
This extends [local profile storage](local-profile-storage.md) and the
[central manager](adr-0003-rgb-backend-ownership.md); it does not change the
stored or transferred profile schema, register a backend, or add an IPC command.

## Request and outcomes

The native caller explicitly submits one validated `NamedProfile` snapshot
(`ProfileId`, `ProfileRevision`, up to 256 adapter-qualified desired static
colours). `LightingManager::apply_profile` returns the same identity and revision
with exactly one result per mapping, in canonical map order. Every result
retains its requested colour and the manager's typed outcome; there is no
aggregate success flag. Acknowledgment is not physical observation. Submitted,
uncertain, rejected and not-dispatched outcomes retain distinct meanings;
unsupported and unknown capability/identity are not silently omitted. An empty
profile is a valid no-op. The report describes the requested snapshot, not the
currently persisted revision or a durable completion receipt.

The native request uses `IntentSource::Profile` only. It delegates every target
to the same exclusively borrowed central manager, with concurrency one and at
most 256 manager calls. There are no independent workers, dispatch queues,
backend-selection or alias substitution steps; distinct desired aliases can
refer to the same physical controller and the central manager remains the
custody authority. The caller must not run this synchronous use case on an
interactive event thread; interactive composition must provide cancellation
before submitting a subsequent manual request. No wall-clock bound beyond
individual manager/provider operations is claimed.

Only an existing, verified, applicable lease can dispatch: manual priority,
canonical identity, external conflict, capability and all normal cooldown
restrictions remain authoritative. No automatic acquisition, handoff, release,
rollback, compensation, wait, retry, or replay occurs. A failed or uncertain
mapping does not erase earlier acknowledgments nor prevent an unrelated valid
mapping from being attempted, unless manager-wide protection or cancellation
blocks it. Per-device results do not imply cross-device atomicity. A cancellation
flag is cooperative and must remain set once requested; unattempted targets
still receive cancelled rows and already-returned evidence remains intact.
In-flight cancellation cannot be retroactively treated as a no-write result.

## Reapplication and reconciliation

A new call is a new explicit application request of the supplied snapshot. It
again evaluates every mapping under current authority, priorities and rate
bounds; it is not an implicit retry of a prior acknowledgment or unknown result.
Previously uncertain custody remains quarantined in the manager. The caller
must separately establish trusted quiescence/reconciliation, obtain verified
authority through the existing native acquisition operation, and explicitly
request application if needed. The use case neither clears a manual override
nor invents a recovery token. Loading a profile or restarting the manager does
not acquire authority or replay state. Real durable custody remains the future
independent backend's responsibility, not this profile report.

## Validation and remaining work

Native regression tests reuse the existing manager fixtures, injected monotonic
clock and test-owned provider state across manager lifetimes. They cover full
per-mapping results (including unsupported, missing and unleased targets),
partial acknowledgment/unknown evidence, independent-target continuation,
canonical aliases and rate limits, manual priority, cancellation before and
mid-request, explicit reconciliation/reapplication and restart without replay,
and empty/maximum-size snapshots. They are software contract tests only; no
real authority, physical device, wallpaper, UI or persisted application receipt
is exercised by this slice.

[#9](https://github.com/Rigmix/ChromaForge/issues/9) remains the physical
integration gate. Only after that dependency is satisfied can the actual profile
application entry point be validated against a reviewed hardware-authorized
composition. No renderer-controlled source or physical capability is introduced
here. [#11](https://github.com/Rigmix/ChromaForge/issues/11) and
[#13](https://github.com/Rigmix/ChromaForge/issues/13) provide the existing
profile prerequisites; effects and UI integration remain separate. Keep #14
open and its candidate Draft until its dependency and the applicable acceptance
and validation gates are complete. No physical success or issue closure follows
from these deterministic tests.
