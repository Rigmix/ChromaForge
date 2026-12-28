# ADR 0003: Central RGB backend ownership and physical identity

Status: **Accepted architecture direction, activation gates pending.** On
28 December 2026 the project owner chose OpenRGB as the principal long-term
hardware-control backend, with an extensible architecture for optional future
alternatives (SignalRGB, Windows Dynamic Lighting, official vendor SDKs).
This decision authorizes the architecture/software work, not a real-device
write, installation, new driver, proprietary dependency, or automatic launch.
The owner requires [#9](https://github.com/Rigmix/ChromaForge/issues/9) to
remain open until the real integration is complete and physically validated.
It extends [ADR 0002](adr-0002-windows-stack-and-port-boundaries.md), preserving
the Windows-first local core, adapter qualification and simulation-first
desktop boundary.

## Context and options

One physical controller can appear under multiple adapter-specific identities.
Selecting the "best" backend by display name, model, PCI family, process
presence, or first successful connection would create competing writers and
unsafe failover. Stock OpenRGB 1.1 exposes a documented SDK but not an
authenticated exclusive hardware lease, and its acknowledgment can precede
physical completion. Its local-client flag or a ChromaForge-only mutex does
not exclude vendor software. The [bounded SDK control facade](bounded-lighting-operations.md)
is therefore intentionally inert without an independently verified authority.

| Backend direction | Decision and residual boundary |
| --- | --- |
| OpenRGB as primary | Selected. Preserve the existing standalone documented SDK discovery and custody-gated command path. A separately reviewed, pinned and actually exclusive device-specific OpenRGB authority/backend is required for hardware writes; stock shared access is insufficient. |
| SignalRGB | Future optional adapter only if documented interoperable access and the exact licensing/permission model are acceptable. No product implementation, launch, proprietary SDK linkage, accounts or dependency now. |
| Windows Dynamic Lighting | Future optional adapter to the documented LampArray interface. Windows foreground/background priority is not proof of exclusion from unrelated vendor hardware-level paths. No implementation now. |
| Official vendor controls | Future optional adapter per documented capabilities, ownership and licensing. No private API, reverse engineering, kernel driver, undocumented write or proprietary dependency is introduced. |

The upstream [OpenRGB FAQ](https://gitlab.com/OpenRGBDevelopers/OpenRGB-Wiki/-/blob/stable/User-Documentation/Frequently-Asked-Questions.md)
warns about concurrent SMBus access. On the exact Radeon board, the pinned
[detector](https://gitlab.com/CalcProgrammer1/OpenRGB/-/blob/8e16de27858cf2be6af54a33ce003df74cb9fd3e/Controllers/GigabyteRGBFusion2GPUController/GigabyteRGBFusion2GPUControllerDetect.cpp)
uses a write/read hardware transaction during detection and the
[Windows AMD I2C transport](https://gitlab.com/CalcProgrammer1/OpenRGB/-/blob/8e16de27858cf2be6af54a33ce003df74cb9fd3e/i2c_smbus/Windows/i2c_smbus_amdadl.cpp)
uses the vendor driver interface. None of this establishes an exclusive
per-controller Windows lease. Its existing [compatibility assessment](radeon-rgb-compatibility-assessment.md)
keeps the owner's RX 7800 XT excluded; launching stock discovery is not
approved by this decision.

An independently scoped HID controller may provide a feasible first proof.
The pinned source registers the Corsair K55 RGB PRO vendor collection
([V2 detector](https://gitlab.com/CalcProgrammer1/OpenRGB/-/blob/8e16de27858cf2be6af54a33ce003df74cb9fd3e/Controllers/CorsairPeripheralV2Controller/CorsairPeripheralV2ControllerDetect.cpp)).
Microsoft documents [CreateFileW sharing](https://learn.microsoft.com/windows/win32/api/fileapi/nf-fileapi-createfilew)
and [HID top-level collections](https://learn.microsoft.com/windows-hardware/drivers/hid/top-level-collections):
an exclusive read/write handle can deny conflicting opens on that exact
collection; the keyboard/input collection is independently system-owned.
This is source evidence, not proof that all physical RGB write paths are
covered. The actual board/interface and all relevant RGB-write paths
(including distinct vendor collections, the normal keyboard interface and
possible kernel/vendor alternatives) must be independently assessed before
any controlled test. The candidate must not take over normal input.
The stock controller initialization/detection, keepalive and shutdown may
write; no scan, initialization or fallback operation is harmless by default.
Any later private pinned OpenRGB variant must gate all such operations on
verified exclusive custody before mutation, use bounded transactions, and
integrate through a reviewed authenticated typed native boundary. It is
not implemented by this ADR and must not be copied/linked into the Apache-2.0
app without separate license review. No upstream implementation is included
by this manager increment. No redistribution clearance is inferred.

## Decision: one central native manager

[LightingManager](../src/lighting/manager.rs) is a compiled native policy
layer above the existing DiscoveryPort, DeviceCatalog, adapter-qualified
identity, capability model, BoundedLighting and backend operation boundaries.
It does not replace the simulator API or change the current Tauri
composition.

- A canonical physical key is an independently verified application identity,
  distinct from the adapter-qualified desired target. The sealed alias proof
  is not constructed from discovery names, profiles, caller booleans or
  heuristics. The registry keeps verified aliases and capability evidence.
  Unknown/unsupported capability cannot acquire or dispatch. Conflicting
  alias claims quarantine all affected canonical keys. Explicit reviewed
  remapping requires old/new ownership released and retains cooldown/conflict
  evidence; other aliases implicated in a canonical change require their
  own new evidence. Desired profiles remain adapter-qualified, with no
  schema change, guessed migration or automatic target substitution.
- Only compiled backend providers are registered. Default preference is
  OpenRGB; the currently registered provider denies acquisition because a
  real issuer is missing. The portable backend-session port exposes state,
  typed outcome and trusted quiescence. It can wrap the existing controlled
  OpenRGB implementation or a later independently reviewed hardware-level
  OpenRGB transport without exposing raw endpoints/device paths. Synthetic
  future-provider fixtures exist solely in the test build.
- Backend preference is advisory, lower numeric priority first; equal
  preference requires explicit selection. It never acquires authority.
  Native intent priority is Manual > Profile > Effect/Automation (equal
  different low-priority sources do not silently preempt). Higher-priority
  intent can assume the same existing lease but never override physical
  authority, conflict, rate, cancellation or capability policy. Switching
  alias/backend needs explicit handoff with independent quiescence, then a
  new explicit acquisition. No automatic fallback or replay exists.
- Acquisition is an explicit operation, with a three-second application
  budget and cooperative cancellation contract. The manager refuses to
  invoke a provider while a canonical key is owned, quarantined, ambiguous,
  conflict-blocked, rate-limited or unverified. If a provider attempts mode
  setup/initialization, it must establish durable outstanding custody
  before mutation, report initialized/uncertain acquisition evidence and
  preserve it after failure; simple refusal is allowed only if no mutation
  attempt or unresolved custody occurred. Late/cancelled or uncertain
  grants are retained quarantined, never silently armed or dropped.
- The manager owns at most one granted session per canonical physical key,
  serializing native calls. Its cooldown is charged conservatively on
  every backend invocation and initialization attempt, from completion,
  and persists across explicit release/change of alias/backend. The
  stricter interval wins; existing backend-specific restrictions remain
  authoritative. The manager does not prove exclusivity outside its own
  process. Mismatched provider identity/invalid rate retains the returned
  custody globally fail-closed, quarantines current leases and invalidates
  aliases; independent release and fresh proof are required, and no
  fictional rate is created if the provider did not establish a safe
  interval.
- External conflict notifications are negative evidence only, not a process
  name/absence test for ownership. A conflict or revoked/unknown authority
  quarantines the active lease. Resolution must use sealed, independently
  verified evidence for the current manager/negative-evidence epoch, after
  trusted quiescence; it never arms a lease. An actual external conflict
  detector and hardware authority issuer remain required before deployment.
- Acknowledged, simulated/observed, submitted, uncertain and failed results
  stay distinct. The real SDK acknowledgment is not physical observation.
  Unknown, server rejection, authority loss, or unresolved acquisition cannot
  be replayed or handed off. Safe release uses independent trusted quiescence
  and never compensates or changes color automatically. The provider must
  keep durable unresolved custody across client/process loss and verify
  current peer/target identity, allowed operations, external exclusion and
  rate. A local manager cannot persist that external fact by itself.

## Risks, validation and sequence

No native IPC command or startup/renderer change exposes the manager. It
creates no connection, process, driver or hardware operation on its own.
The registry and canonical slots are bounded (1,024 each, at most 16
colliding physical claims per alias); exhaustion is fail-closed rather than
dropping active or unresolved state. Local registry/cooldown and pending
ownership are transient application memory, not a replacement for durable
provider-side custody. No raw serial, path, process-list telemetry, capture
or diagnostic upload is introduced. Future real conflict detection must be
purpose-limited, avoid collecting unrelated process/file information, and
receive independent security/privacy review. No recurring cost or service
is authorized.

The manager slice is tested with deterministic fake backends, canonical
aliases, competing sources, explicit handoff and stricter cooldown,
initialization/cancel/late acquisition, alias collision and stale rebinding,
conflict generation, provider mismatch, capacity, independent physical
targets and quarantine. This exercises the actual portable manager code,
not an actual hardware authority or external conflict detector. Existing
core and compiled SDK tests remain separate evidence.

[#21](https://github.com/Rigmix/ChromaForge/issues/21) currently lists #9 as
a prerequisite. Because the owner now requires a physical result for #9
closure, sequence #21 as the authorized validation workstream when #9's
software and safety review gates are met, not by requiring #9 issue closure
first. Record the exact target and interface, actual exclusive peer/target
authority, custody journal and independent quiescence, bounded allowed
writes, noninterference, observation, recovery and stop/cleanup conditions.
Only the owner can authorize the controlled physical window. No mock-only
closure or activation is allowed. #14 profiles, #15 effects and #16 rules
can later use the central manager without duplicating arbitration, but must
not be represented as operationally complete until their dependencies and
acceptance criteria are met.

References:
[OpenRGB release 1.1 pinned source](https://gitlab.com/CalcProgrammer1/OpenRGB/-/tree/8e16de27858cf2be6af54a33ce003df74cb9fd3e),
[Windows Dynamic Lighting API](https://learn.microsoft.com/en-us/windows/apps/develop/devices-sensors/lighting-dynamic-lamparray),
[desktop threat model](desktop-threat-model.md),
[privacy audit](privacy-audit.md), and
[third-party notices policy](third-party-notices-policy.md).

### Private broker contract (source-only)

The separate private CFB1 v1 contract permits an independently reviewed,
pinned OpenRGB-derived GPL helper to eventually implement a targeted
exclusive interface. The portable Rust client is original code, not copied
or linked OpenRGB implementation. It uses a 20-byte little-endian header,
fixed 40-byte reply body (60-byte complete reply frame), bounded requests,
one pending command, monotonic sequence and exact epoch/tag correlation.
A header or semantic mismatch
poisons the session. The manager's registered OpenRGB provider has no
production issuer and cannot authenticate or start a process. Epoch/tag
values correlate a previously authenticated peer, not establish its trust.

An eventual private native issuer must authenticate its fixed reviewed
helper artifact/connection, independently verify physical alias and target
binding and retain a durable custody reservation before returning the
peer. The transport must provide cancellable deadline-bounded partial I/O,
persistent outstanding records before sends and independent quiescence
proof before release. Missing receipts or peer authentication, lost
processes, unresolved initialization or ambiguous mutation must retain
custody and block replay, reconnect and fallback. An acknowledged broker
reply is still not physical observation. The negotiated interval may not
weaken the independently approved minimum; initialization attempts consume
the manager cooldown. Automatic keepalive, handback and release commands
are not enabled by this slice.

Windows exclusive access would apply to the exact approved vendor HID
collection only, not the whole keyboard or every alternative path. Source
analysis of OpenRGB 1.1 indicates shared-access stock HID enumeration,
constructor-time writes, periodic keepalive and unconditional teardown
writes in the K55 RGB PRO driver. The future separate helper must avoid
broad scans, prove the exact interface and alternate write paths, and
gate all initialization, liveness and shutdown actions on actual custody.
The user approved separate source-only investigation, not native execution
or hardware writes. Third-party terms/provenance and independent review
remain required before adopting or distributing any helper.

The Rust codec/client tests use strictly in-memory fake peers; they
exercise fragmented reads/writes, fixed framing/sequence/state, malformed
responses, lower rate, cancellation during a partial frame, peer loss and
durable-record refusal. No real transport implementation, subprocess,
pipe, installer, native application activation or hardware test took
place. The trusted native issuer/transport, durable reservation/recovery,
exclusive access, external conflict detection and #21 physical evidence
are separate remaining gates. #9 is deliberately open.

An incomplete rebind must still preserve new negative identity or capability
evidence. Busy leases stay quarantined; failed capacity/epoch admission
latches a global write stop instead of reviving an obsolete identity.
Historical physical slots retain conflict reports even without current
aliases. While unmatched custody is unresolved, fresh verified claims may
be retained as stale/ambiguous evidence only; positive admission requires
trusted release and independent re-verification. Existing custody remains
available for reconciliation without clearing these safety gates.

Conflict-clearance challenges are unavailable while any relevant device
lease is retained or a global write stop applies. Trusted per-device
release invalidates its prior conflict epoch; retained identity evidence
and successful unmatched reconciliation invalidate older clearance scopes.
Fresh proof is required after review and release. The CFB1 acquisition client retains a validated stricter
negotiated interval even if terminal authority/accounting fails. A missing
valid acquisition reply cannot establish a finite safe interval, so it
leaves timing blocked across independently reconciled custody handoff.
These are conservative SDK admission limits, not physical completion
observations.

### Isolated helper feasibility evidence (not app integration)

A separately retained private GPL source-only helper candidate was built
against OpenRGB release 1.1 (official release tag peeled commit
`8e16de27858cf2be6af54a33ce003df74cb9fd3e`) and reviewed HIDAPI-hotplug
0.15.0 source. The corrected source/binary/validation inventory manifest
has SHA-256
`0419E6F2DAE61B74195F92B6B51DB6E0D0BB0F5C578C2BF8D6D66CB2AEFD498B`;
the inventory covers its separate validation receipts rather than being
a direct test transcript. Two independent source reviews found no
actionable issues in that bounded candidate; 14 selected upstream files'
SHA-256, Git blob and size and the inventoried artifacts/journal fixtures
were matched against the source/evidence manifests.

The helper's isolated CTest suites reported 2/2 pass: 12 pure synthetic
groups and eight Windows fake-only IPC/journal groups. The latter used the
fake parent/child pair, whose import audits showed no HID, SetupAPI,
HidD/HidP or native-claim entry points. The pure harness did have dormant
HID/SetupAPI linkage because the separate native report transport compiled,
but ran fake transport with activation unavailable; the test did not
exercise hardware. The Rust CFB1 codec and separate synthetic helper
exercises agree on the private frame contract; the actual Rust-to-helper
native pipe, authenticated issuer and validated persistent custody are not
integrated into this application.

The private native feasibility implementation targets share-mode-zero
access to one exact approved vendor HID collection, not a blanket claim
over a keyboard or other access paths. No hardware-using helper executable
was launched. The candidate does not establish an independent release
trust pin, power-loss durability or actual production custody. The exact
K55 REV0102 alternate MI02 and feature-write paths remain unresolved and
must be independently checked before any claim of hardware exclusivity.
A future separately authorized #21 physical test and independent recovery
evidence remain
mandatory for closing #9. No separate helper code, binary or native
activation is included in this repository; no distribution or license
clearance is claimed.
