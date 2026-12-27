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
remain unimplemented or unverified. No SDK mutation opcode, real device
connection, driver or hardware write is introduced by this increment. Keep #9
open until these gates are addressed.
