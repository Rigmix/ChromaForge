# Runtime status and local diagnostic preview (bounded #19)

This increment surfaces status from existing in-session renderer operations. It
does not add monitoring, real hardware discovery/control, process enumeration,
tray integration, automatic startup, new settings storage or a new native IPC
command. The physical integration and application prerequisites remain open.
This is a Draft/nonclosing slice of #19, not completed acceptance.

## Existing signals

| Displayed signal | Evidence source | Limits |
| --- | --- | --- |
| Simulated device discovery | The existing startup `discover` reply: checking, available (one well-formed reply for the exact fixed native mock target), empty, unavailable (typed native rejection), or unknown (malformed, substituted target or unreported response). | This is not a physical-device connection or capability verification. No target identifier is included in diagnostics. |
| Initial desired preference read | The existing initial WebView preference read: available (read completed, valid value or default initially shown) or unavailable (read failed, default initially shown). | Historical startup signal only: a later choice/write can change the displayed colour. This does not claim that a saved colour existed or that a device applied it. |
| Latest desired preference write | Existing valid colour change: not attempted, saved (local save reported success), or failed. | No save is initiated by the diagnostic panel. The latest write status does not erase the independent initial read result. |
| Latest explicit saved-profile operation | The existing panel's request lifecycle: not checked, checking, available (validated result), degraded (typed operation failure such as busy, conflict or invalid input), unavailable (storage/access typed failure), or unknown (unconfirmed or invalid response). | This is not a storage-integrity test, a guarantee that uncertain mutations were reconciled, or a hardware application result. Existing profile review/discard rules remain authoritative. |

The panel shows physical control as unavailable in this simulation-only desktop
and tray/startup as not implemented. It does not expose controls for operations
that are not present. The displayed preference state is tied to actual existing
read/save behavior; this increment adds no disconnected setting or fake toggle.

## User-mediated diagnostic data and retention

Only the explicit Generate button creates a JSON string with the fixed
`schema_version: 1`, fixed app version (aligned with the bundled manifests),
`configuration: "simulation_only"` and four allowlisted status-code fields.
Regenerate is another explicit action; existing signals never update the
generated string automatically. Unknown field values become `"unknown"`.
The encoder constructs a new fixed object from primitive codes; it does not
serialize input objects, payloads, errors, profile records or preferences.

No names, IDs, colours, paths, raw errors, timestamps, account/host/process/device
metadata or history are in the diagnostic payload. No unsolicited database
operation, storage write, IPC, network transmission, telemetry, log or diagnostic
file is initiated. Data remains in window memory until regeneration, explicit
clear or close. This is not forensic deletion of OS or WebView artifacts.

The read-only JSON field can be manually selected/copied by the user; the Select
button attempts to select its text and reports when selection could not be
confirmed. It never writes to or reads the clipboard itself; no clipboard
permission/plugin, filesystem command or browser download is added. There is no
native file export or upload. User-managed external copies, clipboard
persistence/sync, OS behavior and sharing destinations remain outside the
application's control. Clear only discards the window preview, not any copies
already made.

## Validation and release limitations

The Node contract tests cover the exact schema and manifest version, allowlisted
enum conversion, raw data exclusion, fixed-size snapshot, explicit regeneration,
typed error/discovery shape and the source-level explicit generation/selection/
clear boundary. The existing Windows validation script includes these tests.
Execution evidence must be recorded against the exact candidate tree; this
document makes no test-result claim.

Actual Windows WebView operation, keyboard navigation, selection and manual
copy, contrast, screen-reader status and narrow viewport rendering remain
untested here. Native file export and any collection, persistence, broader
diagnostic input, process/hardware status, tray, automatic startup and complete
settings capabilities need separate implementation/evidence/approval as
applicable. #9/#14 and the relevant integration/acceptance dependencies remain
open; do not close #19 or claim hardware readiness from this local preview.
