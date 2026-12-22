# ADR 0001: Mock-only desktop shell

Status: Proposed. This increment leaves the standalone core unchanged. The mock-only Windows desktop candidate compiles with bundled assets; see [verification and limits](mock-desktop-verification.md).

## Context and decision

Evaluate Tauri 2 and a React/TypeScript view on Windows. The native process wraps the existing Rust core, so no adapter or lighting rules are duplicated in the browser. The existing npm and Cargo entry points are sufficient in principle; MSVC, the Windows SDK and WebView2 were available in the test environment. Electron would add a bundled runtime without putting the existing Rust core directly behind the same process boundary. A standalone web UI would be lighter but would not exercise the native IPC boundary.

One local window, two typed commands, no plugins, no remote page, no hardware or telemetry, no installer. The adapter only drives simulation. The application manifest protects exactly two custom commands. The sole capability is local-only, grants only those permissions to the main window, and does not specify remote URLs. A main-label check in each native command adds defence in depth. Do not broaden that boundary without review. Direct browse of the dev page cannot drive the mock native adapter. Use a strict loopback Vite port; if occupied, do not stop the owner. The release-like asset check used the embedded custom protocol, not the loopback server.

## Dependency alignment

Keep Tauri's native crate and JavaScript API on the same minor version, per upstream guidance. The Rust minimum is 2.13.1 (build crate 2.8.1); the JS API and CLI are pinned to 2.13.0 and 2.13.1. This minimum is above the native fix for GHSA-w28w-mhc8-qvjv. Recheck alignment and advisories when changing either lockfile.

The regenerated lock resolves the GTK/glib chain to gtk 0.19.0 and glib 0.22.11, outside the affected range of RUSTSEC-2024-0429. These entries are outside the Windows runtime target; Linux remains unvalidated and requires its own target-aware advisory scan and runtime validation. This is not a full dependency or license audit.

## Desired state and confirmation

The first increment persists one validated, versioned colour preference via the local WebView store. That is a UI preference, not the profile database. It cannot change a device on launch; the user must choose Apply to simulated device. Its acknowledgement and observation belong to the current process only and are not persisted. A failed preference save or uncertain command is reported separately. Use SQLite with reviewed migrations once named profiles with lifecycle and multi-record invariants are implemented; do not add a database just for one disposable preference.

## Open verification and release work

The project owner reported a successful simulator-only Windows Apply and restart smoke test. An independently observed interactive check, including keyboard navigation and rendering, remains open. Repeat release-target dependency and license review before distribution. No project license was selected for the initial experiment; see the [current licensing scope](../README.md#license). This candidate is not a release.
