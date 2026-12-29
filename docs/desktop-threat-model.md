# Desktop threat model

Scope: the historical mock-only desktop shipped by [PR #1](https://github.com/Rigmix/ChromaForge/pull/1), with the native profile extension documented separately below and security requirements for planned extensions. The mock baseline controls describe the source at that PR merge, not a penetration test or a compatibility claim. See [the desktop ADR](adr-0001-desktop-simulation.md), [recorded verification](mock-desktop-verification.md), and the [privacy audit](privacy-audit.md).

## Assets and trust boundaries

- The assets are user control over commands, the integrity of the native process and app updates, and local lighting preferences. Real device state, profile files and private diagnostics become assets only when those features exist.
- The operating-system account is the current local boundary. A different app, a page, an imported file, an external process or a device response is not a trusted ChromaForge principal. The design does not protect against a compromised operating system, administrator, or arbitrary code already running as the same user.
- The renderer is not an authority for device operations. Treat IPC input as untrusted even from the local main window. Configuration limits which renderer can call native code; it does not prove that a person performed a UI gesture. Verify input and capability semantics natively before any future adapter can change real hardware.
- The distributor-to-machine boundary includes the package and dependencies. Keep review, locked builds and release signing separate from the desktop runtime.

## Historical mock-only baseline boundaries

| Boundary | Current control and residual risk |
| --- | --- |
| Bundled page to native IPC | [The app manifest](../desktop/src-tauri/build.rs) declares only `discover` and `apply_static_color`. [The sole capability](../desktop/src-tauri/capabilities/mock-lighting.json) allows those commands for the local `main` window, with no remote origins. The [native handlers](../desktop/src-tauri/src/lighting.rs) also check the window label. A compromised local renderer could still invoke an allowed mock command; that is not hardware authorization. |
| IPC data to the simulator | The native handlers validate the target with the [core device ID type](../src/lib.rs) and deserialize RGB values as unsigned bytes, rejecting unknown colour fields. The [composition root](../desktop/src-tauri/src/main.rs) provides one in-memory mock device and no hardware adapter. A valid but unknown target is rejected. An acknowledgement and a simulated observation are distinct and never prove a physical write. |
| Content loading and development | [Tauri configuration](../desktop/src-tauri/tauri.conf.json) uses the bundled frontend and restricts production content to self and IPC, denies frames and objects, and disallows a base URI. Development adds local Vite WebSocket and inline-style allowances in a separate CSP. [The dev command](../desktop/package.json) binds loopback with a strict port; do not broaden it or use the development server for a release smoke test. No remote page should receive privileged IPC. |
| Local persistence | [The preference code](../desktop/src/preferences.ts) validates the colour on load and before save, and reports read and write failures separately. The [UI](../desktop/src/main.tsx) starts with discovery, not Apply. A saved value expresses what the user wants, not what was applied. No secret store, shell or general filesystem capability is present in the mock baseline. The native profile extension is described below. |

## Requirements before enabling more privileges

These are design and review gates, not implemented controls or authorization to test real devices.

| Planned boundary | Required controls |
| --- | --- |
| Profile import and export | Keep the user-selected file boundary. Parse supported, versioned data under explicit byte, nesting and item limits. Reject invalid or unsupported content before persistence; do not execute commands, scripts or libraries. Do not retain arbitrary paths, follow embedded external references, or overwrite existing profiles without an explicit user decision. Use a disposable store to validate import failure, rollback and export redaction. |
| Native adapters and external applications | Initial adapters must be compiled and separately scoped. Keep integrations default-off, unprivileged and local; no listening control endpoint or automatic outbound discovery. Treat device identity, capabilities and replies as inputs. Use documented allowlisted operations with bounded input, timeouts, cancellation and one authoritative writer per device; make disconnect, conflict, unsupported and uncertain outcomes explicit. An opt-in integration cannot broaden all renderer permissions. Any external executable must be the approved one and receive explicit argument arrays, not shell text from profiles. Real-device operation needs separately approved model-specific evidence. |
| Effects, process features and capture | Preserve manual override and disable/pause controls. Do not collect application/process information, screen content or audio unless the feature needs it, explains its use and can be turned off. Do not retain or transmit raw capture data by default. Keep capability checks and rate and brightness limits in the native operation path, not only in the UI. |
| Dependencies and updates | There is no updater or signing pipeline in this slice. Keep dependency sources and lockfiles reviewable, check advisories, licenses and secrets, and publish provenance for a release. Establish a signed, verified update channel before enabling updates; reject invalid or unauthorised artifacts and protect signing keys outside the app. Test recovery from failed updates on disposable state and do not install or activate an unknown update. |
| Plugins and helpers | There are no dynamic plugins or privileged helpers. Do not enable either by default. A future proposal needs an approved threat model, separate contract, narrow permissions and explicit user consent, enforceable isolation/resource limits, and negative tests; do not load untrusted code in the native process. |

## Validation and residual work

- [Mock IPC tests](../desktop/src-tauri/src/mock_ipc_tests.rs) cover allowed discovery and Apply, invalid RGB, an unknown target and denial for remote origins, secondary windows and undeclared commands. [Preference tests](../desktop/tests/preferences.test.mjs) cover invalid or missing values and read/write failure reporting. Prior results, exact commands and their Windows limits are in the [verification record](mock-desktop-verification.md); this document does not record a new run.
- Before a feature crosses a boundary, add a regression check that invalid or unauthorized input leaves storage and external targets unchanged. For new privileged capabilities or a signed updater, obtain independent review of the exact change and test the allowed and refused cases. Interactive renderer and OS controls still require the intended platform.
- No current telemetry, crash-upload, real hardware, externally supplied profile, updater or plugin validation is claimed. Review or update this model when any of those capabilities changes.

## Native profile storage boundary

The [v1 commands and native composition](local-profile-storage.md#native-composition-and-versioned-commands)
add a separate local main-window profile capability. Accepted inputs are typed and
bounded; no path, executable, SQL text or device-operation input is accepted.
Profiles remain desired state, not observations. The database is opened lazily
in an app-owned per-user fixed local Windows drive; links/reparse points, multiple-link existing files and unsupported schema fail closed. A bounded worker runs filesystem/SQLite off the event thread, and initial open busy can be retried on a later explicit request. Repository/domain errors are typed, distinct from framework ACL or decoding errors. No general filesystem permission is granted, and the renderer
is not an authority for physical commands. The native profile tests use a fresh
disposable root, test denied calls from a remote origin and a secondary window,
and verify that no profile write applies a simulated colour. Delivery of interactive
controls, real hardware, OS account ACL/backups, and artifact/release validation
remain separate. Existing local OS-account assumptions still apply; command decoding
does not bound the IPC framework's initial JSON allocation.

## Native interchange boundary

The [local v1 interchange codec and commands](profile-interchange.md) implement
an inert desired-profile document, bounded UTF-8 byte size, exact object shape,
schema version and domain validation. They reject unknown fields, duplicate
fields/mappings, malformed or executable input, unsupported versions and stale
export revision without following paths or executing commands. The native
interchange capability is local-main-only; preview does not open storage, and
explicit import uses the existing transactional create operation which rejects
name conflicts. Missing targets stay unresolved desired mappings; real device
presence/permission is not inferred. No hardware, external integration,
network recipient or filesystem permission is introduced. Visible, user-selected
local input/save controls are planned in #17; the native JSON IPC does not itself
prove a user file-picker gesture.

## Controlled OpenRGB SDK boundary (disabled)

The [compiled controlled SDK path](bounded-lighting-operations.md) does not
extend renderer permissions, connect on startup, start software or enable
physical control. Discovery metadata and the stock SDK loopback process
remain untrusted. A separately reviewed authority is required to mint the
non-cloneable verified binding and hold exclusive custody over an actual
canonical target, server generation and attested socket. There is deliberately
no production issuer or renderer-callable arming route. Tests use synthetic
authority and a test-owned ephemeral peer only.

The operation revalidates the exact approved inventory and immutable
descriptor on the same connection, rejects unsupported mode/layout/policy,
bounds command and response size, checks authority/cancellation during I/O,
serializes locally and charges approved SDK-submit cooldowns. A provider must
reserve unresolved custody before mutation and persist it independently of
client death. ACK does not prove physical observation or completion, and
uncertain/rejected/expired/revoked sessions cannot be automatically replayed or
handed off. The local object does not prevent independent vendor/SDK writers.
A real authority capable of authenticating the peer and proving exclusive
ownership, quiescence and proper device limits must be implemented and
reviewed before native activation; #21 remains the separate controlled
physical validation and authorization boundary. No external RGB service or
hardware was exercised.
## Central RGB manager boundary (default-deny)

The [central native manager](adr-0003-rgb-backend-ownership.md) serializes
verified canonical physical identities across backend-qualified aliases.
It accepts only sealed native alias and conflict-resolution authority
tokens; renderer data, discovery labels and profile mappings cannot mint
them. Backend preference and native intent priority do not authorize a
physical write. Acquisition-side mutation uncertainty, inconsistent grants,
authority loss or conflict retain quarantine; no automatic replay or
cross-backend fallback is permitted. Tests exercise compiled manager logic
with synthetic providers. The default real OpenRGB acquisition is denied
until an independently reviewed actual exclusive authority exists. The
manager does not launch software, expose a new renderer capability, enumerate
processes, access hardware or prove independent external-writer exclusion.
Before real integration, a provider must preserve durable unresolved custody
across process loss and establish authenticated peer/target ownership;
external conflict evidence can refuse control, not manufacture permission.

The private CFB1 client accepts only a compiled issuer's authenticated,
independently verified target reservation. Correlation is not authentication.
No native pipe/process issuer exists, and no renderer endpoint permits
activation. It retains unresolved custody after partial/unknown command
delivery, invalid framing, authority loss or journal refusal, and never
automatically reconnects, changes backend or performs handback. The
provider-side durable journal and native authority remain unimplemented.
