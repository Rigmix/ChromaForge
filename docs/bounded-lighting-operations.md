# Bounded static-colour operation policy

Partial implementation of [#9](https://github.com/Rigmix/ChromaForge/issues/9),
following the contracts accepted in [ADR 0002](adr-0002-windows-stack-and-port-boundaries.md).
The provider-neutral [`BoundedLighting`](../src/lighting.rs) service owns one
adapter implementing the existing discovery and static-colour ports. Its tested
composition uses the existing simulator and fake adapters only. This is not a
physical device compatibility or operation-authorization claim.

## Admission and evidence

- Composition must create exactly one owner per stable adapter namespace. The
  owner consumes its adapter and serializes all operations through exclusive
  mutable access. It cannot police a second process, another owner, or an
  independent writer; real adapter composition still needs that enforcement.
- A request identifies an adapter-qualified stable device, not a controller
  index. A successful discovery must precede dispatch. The target must belong
  to this adapter, be currently connected, and report static-colour support.
  Unknown capability, absent target, wrong adapter, disconnect, reconnect and
  unconfirmed capability evidence fail closed, before invoking the adapter.
- Static-colour admission has a minimum per-target interval of 100 ms after an
  attempt completes; a composition may configure a stricter interval. This is
  a conservative application policy for the simulated operation, **not** a
  supported device update rate. Even uncertain and rejected adapter attempts
  charge their cooldown. The bounded history permits at most 1,024 active
  cooldowns; it refuses a new target rather than evicting an active cooldown.
  Expired cooldowns are removed; reconnecting never resets an active cooldown.
- There is no operation queue, sleep, automatic retry or rollback. Cancellation
  observed before adapter dispatch refuses the operation. A cancellation racing
  with dispatch can be too late; the current synchronous port cannot cancel
  an in-flight call or guarantee its physical result. A future real adapter
  must define its own bounded I/O and cooperative cancellation contract.

`DispatchOutcome::NotDispatched` reports a specific application admission
failure without any invocation. `AdapterInvoked` means only that the adapter
was called; the adapter's own outcome distinguishes `Submitted` (submission
confirmed, no acknowledgement), `Acknowledged` (explicit acknowledgement plus
separate observation), `Uncertain` (submission/outcome not established), and
`Rejected` (explicit failure). An acknowledgement alone does not establish
observation. Only simulated observation exists in the current mutable adapter.
For any non-acknowledged adapter result, capability evidence is marked
unconfirmed until an explicit new discovery. Refresh does not replay a command,
prove an old command failed, prove a colour, or authorize a retry. The caller
must decide whether to issue another operation after reconciliation. No global
cross-device transaction or atomicity is claimed.

## Validation and remaining work

Offline Rust core formatting, strict Clippy and test commands are:

```sh
cargo fmt --all -- --check
cargo clippy --locked --offline --all-targets -- -D warnings
cargo test --locked --offline -- --test-threads=1
```

Deterministic tests cover the existing simulator, unknown and unsupported
capabilities, connection transitions, namespace mismatch, per-target limits
(including slow completion, uncertainty and history capacity), cancellation
before dispatch and distinct submission/acknowledgement/observation results.

The existing Tauri composition remains mock-only and unchanged. The new
service is not yet exposed through desktop IPC; the existing demonstration
continues using its original simulator-only path. The current [OpenRGB SDK
adapter](openrgb-sdk-discovery.md) is read-only and reports unknown static-colour
support with transient controller identifiers. Neither those reports nor a
protocol mode name authorize static-colour writes. Actual adapter operations,
verified stable device identity, per-device capabilities and device limits,
bounded SDK I/O/cancellation/acknowledgement semantics, reviewed native
composition and physical validation in a separately approved test session
remain unimplemented or unverified. No **production** SDK mutation route,
real device connection, driver or hardware write is introduced by this
increment. Keep #9 open until the required adapter ownership, identity,
capability and operation evidence is complete. Any physical validation also
requires the separately approved #21 test scope.

## Synthetic OpenRGB 1.1 wire contract

An additional test-only protocol probe is now available in
[`src/openrgb/tests/mutation_contract.rs`](../src/openrgb/tests/mutation_contract.rs).
It is compiled only under the existing OpenRGB unit-test module; its child
tests use in-memory scripted wires and a listener created by the test on an
ephemeral numeric loopback port. The live discovery adapter, desktop IPC and
production binaries still contain no mutation route. The test owns and checks
both socket endpoints; it does not connect to an installed OpenRGB server or
control any hardware.

The explicit wire reference is the published release_1.1 tag, peeled commit
`8e16de27858cf2be6af54a33ce003df74cb9fd3e`:
[SDK packet specification](https://gitlab.com/CalcProgrammer1/OpenRGB/-/blob/8e16de27858cf2be6af54a33ce003df74cb9fd3e/Documentation/OpenRGBSDK.md),
[server dispatch](https://gitlab.com/CalcProgrammer1/OpenRGB/-/blob/8e16de27858cf2be6af54a33ce003df74cb9fd3e/NetworkServer.cpp),
and [RGBColor and mode definitions](https://gitlab.com/CalcProgrammer1/OpenRGB/-/blob/8e16de27858cf2be6af54a33ce003df74cb9fd3e/RGBController/RGBControllerInterface.h).
No upstream implementation is vendored.

The probe admits one volatile LED update after exact v6 negotiation,
singleton inventory, a matching complete synthetic descriptor with active
per-LED mode and two LEDs, and a final inventory check on the same connection.
A golden packet fixture verifies the header, inner byte count, colour count,
and two RGB values. It cannot change mode, save to a device, select a real
controller, reconnect or replay an attempt. It uses the existing total
deadline and response bounds, plus a 250 ms quiet-chunk timeout and cooperative
cancellation checks before each I/O chunk. These are synthetic test budgets,
not hardware-safe rates.

| Evidence | Probe outcome |
| --- | --- |
| Proof rejected, expired or cancelled before mutation | No mutation attempted |
| Partial write, disconnect or expiry before full submission | Unknown |
| Full local socket write with no matching valid terminal ACK | Submitted |
| ACK with matching controller and opcode, defined status 0 | Acknowledged, observation unknown |
| ACK with matching controller and opcode, defined status 1–5 | Server-reported rejection, physical state unknown |

A server LED notification is not independent feedback. During proof and
submission the test-only request policy admits only structurally valid
LED-only notifications for the exact fixture ID with its proved two-color
count (plus the bounded server-name notice during version negotiation).
Those matching events do not establish observation. Incompatible, unexpected
or malformed notifications and inventory changes terminate the probe without
replay: before mutation this rejects proof, after full submission it leaves
the operation unacknowledged. Live read-only discovery's existing notice
policy is unchanged. The release server's update handler applies a parsed
buffer and calls UpdateLEDs before
returning a status; a matching ACK is a server response, not proof that the
hardware accepted a colour, and a rejection does not prove that no state
changed. The server may continue processing a queued request after local
timeout/disconnect. The tests exercise local submission/ACK and cancellation,
not server process or physical-device behavior.

The v6 controller IDs track inventory within a server's lifetime; they are
not authenticated, durable application identities. A matching descriptor is
only safe authorization for our own synthetic fixture. Protocol support does
not attest the identity of the loopback process or establish exclusive control
against other SDK clients and vendor software, and the synthetic quiet timeout
does not define a safe device update rate. Real composition still needs a
verified target/adapter binding that cannot silently redirect on restart or
hotplug, an approved capability and rate policy, a single-writer lease that
covers competing writer scenarios, bounded cancellation/reconciliation
semantics, and controlled validation. Until then production discovery stays
read-only and this PR remains nonclosing.

Focused and complete core checks:

    cargo fmt --all -- --check
    cargo clippy --locked --offline --all-targets -- -D warnings
    cargo test --locked --offline -- --test-threads=1
    cargo build --locked --offline --lib

The Windows pre-change merged baseline passed 48 tests. The ten new probe
regressions cover exact packet/ACK handling, explicit statuses, missing or
wrong acknowledgements, unsupported proof/inventory, mismatching and matching
fixture notices before and after submission, cancellation before and during
submission, partial transport failure, deadline and response flooding,
and the actual test-owned loopback peer. No real device, external SDK process,
driver, RGB software, vendor API or physical write was exercised.
