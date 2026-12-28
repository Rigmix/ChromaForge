# Privacy audit

This is an inventory of ChromaForge's mock-only desktop at the [initial merge](https://github.com/Rigmix/ChromaForge/pull/1), with separate controls for planned features. This is not a legal determination or an erasure certification. See the [desktop threat model](desktop-threat-model.md).

## Current app-controlled data

| Data | Purpose | Storage | Retention | User control |
| --- | --- | --- | --- | --- |
| One desired RGB colour | Recall the colour the user selected. A colour is a preference, not an identifier or evidence of hardware activity. | The app's WebView-origin local storage, under `chromaforge.desired-static-color.v1`; not sent to native code until simulated Apply. | Overwritten by the next valid, successfully saved value. No automatic expiry; a successful save can survive a restart in the same profile. | Change it in the colour control. This slice has no app-provided export, reset or deletion. Clearing this embedded WebView's stored data through platform controls has not been verified; no claim is made about residual copies. |
| Fixed mock device ID and capability; latest simulator state and UI result | Display the mock target and distinguish desired colour from acknowledgement and simulated observation. | Simulator state in native process memory and UI state in the current window. No persisted device history or command-result record is written by the app. | Window/process lifetime as applicable; no app-level retention after exit. | Apply explicitly to the mock device. Restart discards the previous result; the saved preference does not trigger a write on launch. |
| Input-validation or availability status | Inform the user of a rejected command, an unavailable result, or a preference load/save problem. | Status messages in the current UI session. No app-controlled diagnostic log files or remote diagnostic endpoint are implemented. | Until replaced or until the session ends. | The messages can be read locally. There is no diagnostic upload/export to control. |

The app has no user account, identifier enrolment, telemetry, crash upload, capture storage, or cloud processor configured. Its local IPC serves the native app, not an external recipient. The current source shows app behavior only; it does not audit or control Windows, WebView2 or OS-generated caches, logs, backups or crash artifacts. The app creates no intentional backup of its preference. No remote transfer or centralized legal basis is inferred for the local app from this inventory.

## Controls before adding personal data or diagnostics

- For profiles and hardware mappings, store only fields required by the user-facing purpose. Keep data local by default, separate desired state from observations, define retention and explicitly test export, correction and deletion for active data, caches and any app-managed backups. Give the user a scoped reset/delete control before treating retention as managed. Do not erase or upload other apps' files.
- If hardware identifiers, user paths, application/process names, screen or audio inputs or diagnostic data are proposed, expand this table before release: record the category and purpose, storage, retention, user controls, and any controller, applicable legal basis, recipients/processors, transfers and deletion handling. No raw screen/audio capture, process history or private hardware metadata is persisted or shared by default. Optional secrets require platform credential storage, not profile files or diagnostic output.
- Keep diagnostics local and opt-in for collection that needs consent; use a fixed, minimal allowlist such as operation category, error code and bounded duration. Redact usernames, local paths, serials, secrets, raw payloads and capture content. Show a preview and obtain an explicit user action before any export or upload, record the retention of local diagnostic files, and provide deletion. Nothing in #5 authorizes telemetry or a crash reporting service.
- Any future data crossing a device or network boundary requires an explicit control and independent review of the documented purpose and as-built behavior. Do not infer release readiness or complete erasure from this inventory.

## Optional standalone Wallpaper Engine adapter

The adapter in [Wallpaper Engine integration](wallpaper-engine-adapter.md) is not connected to the desktop IPC or startup. Its prospective local temporary data (approved paths, one selected process and one retained one-shot media file handle/identity until consumption or cancellation, and two transient SID equality values) and controls are documented there. No process enumeration, retained history, raw wallpaper reads, logs, network transfer or persisted paths are implemented. An independently reviewed consent/permission surface remains required before enabling it in the desktop.
## Native SQLite profile storage

The [local profile-storage adapter](local-profile-storage.md) is connected to versioned native profile commands, but not existing WebView preferences or visible profile screens. It opens on the first profile command, not on application startup. Its app-controlled data and controls are:

| Data | Purpose | Storage | Retention | User control |
| --- | --- | --- | --- | --- |
| Named profile, repository-assigned ID and revision | Store and edit intended configuration; distinguish concurrent versions. User-entered names may identify a person if the user chooses one. | Local SQLite only, in a fixed native Tauri app-local profiles subdirectory; tests use disposable files. | Until edited or logically deleted, no automatic expiry. | Versioned local main-window commands support create, get/list, edit, duplicate and delete; Visible UI is not implemented; separate versioned interchange commands support preview/import and export of desired data only. |
| Stable application adapter/device mappings and desired RGB | Remember intended per-target settings, without recording a physical result. | SQLite profile mappings; no vendor serial, transient SDK ID or raw diagnostic, no observation or acknowledgement. | Until changed or the owning profile is logically deleted (mapping rows cascade). | Validated mappings can be replaced/removed through edit; deleting the profile removes its active mappings. No actual device operation takes place. |

No network recipient, external processor or app-managed backup is introduced.
The adapter itself does not emit diagnostic payloads or paths. OS account permissions must protect the native local data directory. UI file-selection controls (#17), OS backup policy, residual SQLite
pages/journals and any secure-erasure requirements need separate release review.
Logical SQL deletion is not evidence of physical erasure.

## Local profile interchange

The [native interchange contract](profile-interchange.md) adds bounded local
JSON preview, explicit import and revision-checked export. Native preview does
not open the database. Only an explicit import creates a desired profile; it
never overwrites a same-named record or applies lighting. Export text contains
desired names, adapter/device mappings and RGB only, without IDs, revisions,
paths or observed values. The native process opens no selected file and sends
no data outside local IPC. Later visible file selection/save controls (#17)
must remain user-mediated and preserve this boundary. Exported copies are
independent of application retention and may contain user-entered names; users
must choose where to save and how to manage those copies. No secure-erasure or
third-party artifact claim is made.

## Optional controlled OpenRGB adapter (disabled)

The [bounded control facade](bounded-lighting-operations.md) is not connected
to desktop IPC or startup, and cannot be armed without a sealed external
authority which is not yet implemented for production. The following
prospective transient data are held only during a trusted controlled session:

| Data | Purpose | Storage | Retention | User control |
| --- | --- | --- | --- | --- |
| Canonical qualified target, transient SDK ID and exact approved descriptor (including server-reported identity/location/config metadata; only global color values normalized) | Prevent silent target/mode/layout drift across operations on an attested socket. | Private native memory; no Debug/serialization, logs, profile persistence or upload. | Controlled session lifetime, retained during quarantine until safe release; process exit also destroys the local object, not proof of secure erasure or external lease release. | No production authority or UI permission surface exists. An explicit trusted authority and controlled release are required before activation. |
| Approved rate/channel/brightness/LED bounds, custody state and per-target cooldown | Enforce bounded admission and prevent premature ownership handoff/replay. | Private native memory; no application data persistence or history log. The future external provider must independently maintain fail-closed custody/cooldown and define its own retention. | Active lease and bounded cooldown window; quarantined leases retained until independent release confirmation. | Application may stop without retry; only the trusted provider may attest safe release. Explicit consent/revocation and provider retention/cleanup must be reviewed before enabling. |

Only synthetic test peers and data are used now. No display of raw identity
metadata, external diagnostics, production device operation or secure-erasure
guarantee is introduced.
## Central RGB manager (no new device or process access)

The [manager](adr-0003-rgb-backend-ownership.md) has only native transient
verified application identities/aliases, capability and intent/source
state, backend preference and bounded cooldown/conflict/lease state.
These support exclusive arbitration and safe recovery, not device tracking,
diagnostics or physical observation. The manager has no serial/path/process
collection, export, storage, IPC or remote recipient. Data remain in local
memory for the native manager lifetime; real external custody must be
persisted separately by a reviewed provider with its own retention and
cleanup controls. The default real provider has no issuer, and only
synthetic providers are exercised. Future external conflict detection
requires a scoped opt-in purpose and privacy/security review before accessing
application or process information; do not infer consent from priority
settings or a profile.

The private CFB1 codec/client does not collect identifiers from devices,
launch or enumerate processes, access a native pipe, or transmit
telemetry. Its fake peers and test identifier/tag values are synthetic;
future real trusted peer binding and durable custody records need
privacy review before activation.
