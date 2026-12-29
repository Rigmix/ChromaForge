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

The [local profile-storage adapter](local-profile-storage.md) is connected to versioned native profile commands and the [saved-profile management panel](desktop-profile-management.md), separate from existing WebView preferences. It opens on the first explicit profile command, not on application startup. The visible CRUD panel does not enable physical profile application or user-mediated import/export file selection. Its app-controlled data and controls are:

| Data | Purpose | Storage | Retention | User control |
| --- | --- | --- | --- | --- |
| Named profile, repository-assigned ID and revision | Store and edit intended configuration; distinguish concurrent versions. User-entered names may identify a person if the user chooses one. | Local SQLite only, in a fixed native Tauri app-local profiles subdirectory; tests use disposable files. | Until edited or logically deleted, no automatic expiry. | Visible local create, get/list, edit, duplicate and logical-delete controls use versioned main-window commands; separate versioned interchange commands support preview/import and export of desired data only, pending user-mediated file selection. |
| Stable application adapter/device mappings and desired RGB | Remember intended per-target settings, without recording a physical result. | SQLite profile mappings; no vendor serial, transient SDK ID or raw diagnostic, no observation or acknowledgement. | Until changed or the owning profile is logically deleted (mapping rows cascade). | Validated mappings can be replaced/removed through edit; deleting the profile removes its active mappings. No actual device operation takes place. |

The visible panel keeps unsaved desired fields, a copy draft and, following an unconfirmed copy, its attempted name and source revision in window memory only for explicit reconciliation. No extra persistent receipt or diagnostic log is introduced. No network recipient, external processor or app-managed backup is introduced.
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

## Runtime status and local diagnostic preview

The [runtime diagnostics slice](runtime-diagnostics.md) exposes coarse current-session
status codes based only on the already-existing simulation discovery, preference
read/write and explicit saved-profile operation. It adds no monitor or unsolicited
database query. The user must explicitly generate/regenerate JSON; the renderer
constructs a fixed schema rather than serializing errors, native responses,
profile records, device identifiers or colours.

| Data | Purpose | Storage | Retention | User control |
| --- | --- | --- | --- | --- |
| Current allowlisted operation status codes; fixed schema/app/configuration version and explicitly generated JSON | Explain current preview availability and permit a minimal redacted user-selected copy. | Window memory only; no diagnostic file, persisted log, background collection, upload or additional native command. | Status replaced by existing operations; snapshot replaced only by Regenerate, cleared or discarded at close. | Generate/preview, select/read-only manual copy, clear. External copies/clipboard/OS artifacts are not erased by Clear. Actual platform selection and clipboard behavior remain unverified. |

The previous table describes the historical mock-only baseline without diagnostic
export. This later slice offers selectable local JSON, not native file export,
automatic clipboard access or upload. No network recipient, external processor
or app-managed backup is introduced. No raw error, user name, device/host/process
identifier, path, colour, timestamp or history is included. This is source-level
minimisation, not protection against a compromised renderer/OS account or a
complete erasure certification.
