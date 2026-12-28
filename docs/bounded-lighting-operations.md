# Bounded static-colour operation policy

Software implementation and explicit activation limits for [#9](https://github.com/Rigmix/ChromaForge/issues/9),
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
  must define its own bounded I/O and cooperative cancellation contract; the separate controlled operation facade below does so.

`DispatchOutcome::NotDispatched` reports a specific application admission
failure without any invocation. `AdapterInvoked` means only that the adapter
was called; the adapter's own outcome distinguishes `Submitted` (submission
confirmed, no acknowledgement), `Acknowledged` (explicit acknowledgement plus
separate observation), `Uncertain` (submission/outcome not established), and
`Rejected` (explicit failure). An acknowledgement alone does not establish
observation. Only the simulator can report simulated observation; the controlled SDK path below never claims physical observation.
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

The existing Tauri composition remains mock-only and unchanged. The generic
service is not exposed through desktop IPC. The [OpenRGB discovery
adapter](openrgb-sdk-discovery.md) remains read-only and reports unknown
static-colour support with transient controller identifiers. Neither these
reports nor a mode name authorize writes. The separate controlled operation
facade below compiles in the normal Rust library; its sealed authority has no
production issuer and the desktop exposes no route to arm it.

## Controlled OpenRGB SDK operation (compiled, default-deny)

The [control facade](../src/openrgb/control.rs) and [wire
implementation](../src/openrgb/control/wire.rs) implement a synchronous,
one-session static-color operation outside the event/UI thread. This is the
actual Rust operation code exercised by deterministic tests and a test-owned
ephemeral loopback peer, not the earlier test-only packet probe. No new
dependencies, driver, privileged helper, executable launcher, listening
service, SDK server, endpoint discovery or desktop IPC capability is added.

**Authority and binding.** The default state is Disabled. The sole install
operation consumes a non-cloneable `VerifiedControlAuthority`, which has
private fields, no public constructor, no deserialization, and no stock SDK
issuer. A future independently reviewed native ownership provider must attest
the actual approved device against a canonical adapter-qualified stable ID,
bind it to the same authenticated/exclusively controlled connected SDK
transport and server-generation-scoped ID, record the approved inventory and
descriptor, approve exact selected static capability/limits, and own a
revocable custody reservation. A numeric loopback socket check is only
defense in depth. Neither a discovered ID/name, a profile mapping, the
renderer, a mutable boolean, a process name, nor the SDK's local-client flag
can mint authority. A rejected install returns the original sealed authority
with a redacted refusal code instead of dropping a newly acquired lease. The
caller can retry an eligible install or explicitly seek trusted quiescence and
relinquish. Refused relinquishment returns quarantined authority; neither
errors nor dropping local objects safely release external custody without
independent evidence. Existing installed ownership is unchanged. The plain `OpenRgbAdapter` discovery connection is never
promoted to control. Production authority provisioning and native composition
remain unavailable; the current rig must remain excluded.

**Static policy.** Before each operation the same connection must negotiate
exact SDK v6 (once per controlled session), prove the approved inventory,
controller ID and complete descriptor, and confirm the inventory again.
Additional structural checks require an active per-LED color mode, only known
non-automatic-save static flags, an explicitly local controller, one fixed
single/linear zone with exactly one LED for single type, no matrix map,
no zone flags (including geometry-may-change, effects-only/manual flags),
no segments or separate active zone modes, and a nonzero matching LED/global-
color count capped at 1,024. The selected mode's
brightness must fit both its applicable range and the approved bound. The
approved per-channel limit must permit the requested color; this is not a
claim that any value is safe on real hardware. The private in-memory descriptor
comparison excludes only the mutable global color values so a subsequent
explicit operation under the same lease can revalidate after a prior update.
All other bytes, including immutable identity and mode/layout/configuration
evidence, must match. These checks are conservative and do not infer physical
capability from flags; the independent provider must attest the actual mode,
target and limits. No mode change, save, resize or device configuration opcode
is offered.

**Ownership and rate.** One local owner holds at most one non-cloneable
session. It serializes through exclusive mutable access and keys cooldowns by
the canonical stable target, refusing new admission rather than evicting an
active limit (at most 1,024 recent targets). Each successful external
reservation is charged from return/completion, including unknown/rejected
attempts, and an existing interval survives controlled release/reinstall in
the same owner. The approved interval cannot be below the 100 ms application
floor; a real provider must supply a verified device-specific SDK submit
interval, not assume a measured physical completion time. The closed
`ExclusiveCustody` contract requires a live exclusive lease before each
I/O chunk, a fail-closed outstanding-command reservation **before** the first
mutation byte, and accounting on return. An actual issuer must independently
enforce the canonical target lease and cooldown across aliases, owners,
processes and competing external writers, retain outstanding ownership after
client/process failure, and confirm independent quiescence before relinquish.
Custody callbacks must be nonblocking or independently time-bounded; failure to obtain current evidence/accounting in budget must deny operations. The test provider models those guarantees in its own separate synthetic
registry; neither that registry nor one app-local object coordinates other
processes in production. No such real issuer is currently implemented.

**Bounded wire and outcomes.** A single explicit operation uses the shared
three-second absolute budget capped by authority expiry, 250 ms quiet I/O
chunk budget, and frame/byte limits from discovery; no response can extend
these caps or trigger retries. A fixture/target-specific notice filter rejects
unexpected or malformed events, inventory changes, and LED notices with the
wrong ID or count. The only mutating operation sends the complete approved
RGBColor vector via the released UpdateLEDs packet. No automatic-save mode is
admitted; this alone does not establish actual device persistence semantics.
The caller's cancellation and custody validity are checked before I/O, and
the partial/full local write boundary is tracked. Cancellation racing with a
write may be too late; there is no server-side abort guarantee. The SDK ACK
has no per-request sequence number, so matching ID/opcode/status is interpreted
only on the attested server's single outstanding request stream; no retries
or reconnect/rebind are permitted to manufacture an acknowledgement.

- NotDispatched means proof, ownership, capability, rate or cancellation
  prevented a mutation attempt; a pre-byte reserved attempt may still charge
  cooldown/conservatively retain custody.
- Uncertain means an attempted write did not establish complete local
  submission. Submitted means the local transport accepted the complete frame
  without a matching valid terminal ACK. Neither is acknowledgement.
- Matching defined success is Acknowledged with Observation::Unknown only.
  Matching defined status 1-5 is a typed reported server failure, not proof
  of unchanged hardware. Receiving LED notifications is not independent
  physical observation.
- Unknown, rejection, malformed proof, expiry, revoked lease or failed return
  accounting quarantine the session. No release, automatic retry, reconnect,
  fallback command or rollback is made. The release API refuses without the
  trusted provider's independent quiescence confirmation. Even a success ACK
  may precede the asynchronous hardware update and cannot authorize handoff.
  Drop/socket closure is not evidence that a queued command stopped. A
  future issuer must preserve custody across process loss rather than depend
  on this Rust object's destructor. Desired RGB remains separate, and no
  cross-device atomicity is claimed.

**Scope and evidence.** The software adapter behavior (bounded admission,
local serialization, synthetic canonical custody/lease and rate tests,
cancellation, outcome semantics and fail-closed fallback) is implemented. An
actual production ownership/identity provider capable of excluding external
writers and proving quiescence is still missing, and must not be simulated
in production. The OpenRGB v6 server's local-client flag and queue handling
are not authentication or exclusive writer mechanisms. See the pinned
upstream [server dispatch](https://gitlab.com/CalcProgrammer1/OpenRGB/-/blob/8e16de27858cf2be6af54a33ce003df74cb9fd3e/NetworkServer.cpp)
and [controller update implementation](https://gitlab.com/CalcProgrammer1/OpenRGB/-/blob/8e16de27858cf2be6af54a33ce003df74cb9fd3e/RGBController/RGBController.cpp).
The existing software path is therefore default-deny even with stock OpenRGB
present. [#21](https://github.com/Rigmix/ChromaForge/issues/21) separately
requires the actual independently verified authority issuer and custody
configuration before any activation, then controlled physical authorization,
noninterference, observation and cleanup evidence. Its evidence should identify
the verified target/peer binding, exclusive-writer and quiescence basis, rate
and capability limits, and fail-closed stop/release conditions before writes.
Neither mock validation nor closing a software issue automatically authorizes
hardware operation. The non-fake issuer is a software prerequisite, not itself
physical proof. A normal local SDK connection or a ChromaForge-only lock does
not provide it; the remaining shared-writer gate requires a reviewed backend
or external authority which can actually enforce the exclusive target, verify
peer identity and preserve outstanding-custody records. No such backend has
been established in this repository; a separate follow-up implementation and
review are necessary before attempting the #21 test.

## Synthetic OpenRGB 1.1 wire contract

The earlier independent test-only protocol probe remains available in
[`src/openrgb/tests/mutation_contract.rs`](../src/openrgb/tests/mutation_contract.rs).
It is compiled only under the existing OpenRGB unit-test module; its child
tests use in-memory scripted wires and a listener created by the test on an
ephemeral numeric loopback port. The probe itself is not part of production;
the separately gated compiled control facade above does not change discovery
or desktop IPC. The test owns and checks
both socket endpoints; it does not connect to an installed OpenRGB server or
control any hardware.

The explicit wire reference is the published release_1.1 tag, peeled commit
`8e16de27858cf2be6af54a33ce003df74cb9fd3e`:
[SDK packet specification](https://gitlab.com/CalcProgrammer1/OpenRGB/-/blob/8e16de27858cf2be6af54a33ce003df74cb9fd3e/Documentation/OpenRGBSDK.md),
[server dispatch](https://gitlab.com/CalcProgrammer1/OpenRGB/-/blob/8e16de27858cf2be6af54a33ce003df74cb9fd3e/NetworkServer.cpp),
and [RGBColor and mode definitions](https://gitlab.com/CalcProgrammer1/OpenRGB/-/blob/8e16de27858cf2be6af54a33ce003df74cb9fd3e/RGBController/RGBControllerInterface.h).
No upstream implementation is vendored.

The probe admits one LED update without a save opcode after exact v6 negotiation,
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
covers competing writer scenarios, and controlled validation. Until a
reviewed issuer can make those facts true, the compiled control facade denies
activation and production discovery stays read-only.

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

The compiled control path adds sixteen production-code regressions (including
the normal public facade against a test-owned TCP socket) and one compile-fail
authority construction check to the 58-test previous baseline. These exercise
disabled state, immutable binding and mode/brightness/layout and dynamic
geometry rejection, exact same-connection repeated command,
rate limits across lease transfer, canonical alias denial, trusted
reservation/accounting and quiescence, rejected/expired authority recovery,
expiry/revocation, partial and unacknowledged
submission, explicit server rejection, cancellation and retention of
quarantine on failure/drop. No external authority provider, real SDK
process, existing RGB software or device was contacted.

## Central manager and backend arbitration

The owner selected OpenRGB as the principal hardware backend with optional
future independently licensed adapters. See
[ADR 0003](adr-0003-rgb-backend-ownership.md) for the architecture decision
and hardware authority gate. The compiled
[LightingManager](../src/lighting/manager.rs) now owns canonical verified
alias mapping, explicit backend preference and native intent priority,
one retained session per physical key, bounded acquisition/cancellation,
per-key rate and conflict/quarantine state, and trusted handoff/rebinding.
It preserves desired adapter-qualified mappings and never switches backend
or replays settings implicitly. Negative conflict evidence latches until
trusted current-epoch resolution, and an ambiguous/mismatched binding
invalidates affected aliases instead of reusing them silently. The default
OpenRGB provider cannot acquire a real lease; no other product providers,
IPC, startup, process access or physical control are introduced. This
manager is an independent software slice, not proof of actual exclusive
hardware access. The owner requires #9 to remain open pending the real
authority integration and approved #21 physical evidence.

The private compiled [CFB1 provider/client](../src/lighting/manager/broker.rs)
exercises that manager route with a deterministic in-memory broker peer.
The default provider has no issuer. The codec uses fixed-length response
buffers, exact state, epoch and sequence correlation, bounded partial
I/O and no retry on invalid or uncertain exchange. Durable custody and
authenticated peer/target binding must be supplied by a reviewed native
issuer, not caller configuration. There is deliberately no actual
transport/process or automatic keepalive/handback route, and no physical
observation claim. See ADR 0003 for the remaining gates.
