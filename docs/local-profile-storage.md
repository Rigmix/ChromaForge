# Local SQLite profiles

Implementation of the isolated persistence slice of [#11](https://github.com/Rigmix/ChromaForge/issues/11), following the accepted [storage roadmap in ADR 0002](adr-0002-windows-stack-and-port-boundaries.md). The Rust core owns the [profile types and repository port](../src/profiles.rs). The standalone [SQLite adapter](../platform/sqlite-profiles/src/lib.rs) depends inward on that port. The root core remains dependency-free. The desktop composes the adapter through its native application-owned storage and version-one profile IPC; no existing colour preference is migrated or applied. The [versioned interchange contract](profile-interchange.md) adds local preview, explicit import and export under #12. The [saved-profile management panel](desktop-profile-management.md) in #17 adds visible CRUD and qualified desired-mapping controls without changing storage or authority. User-mediated file selection, device capability reconciliation, interactive runtime validation and physical profile application (#14) remain separate.

## Data and invariants

- A profile has a positive SQLite-assigned ID (AUTOINCREMENT; deleted IDs are not reused), a positive revision starting at 1, and an exact case-sensitive unique name. Names contain 1–80 Unicode scalar values with no leading/trailing whitespace or control characters. No locale folding or normalization is performed; a duplicate operation requires an explicitly supplied new name. The domain validates the full rules; SQL enforces the same name invariants using Unicode White_Space trimming, control-code ranges, NUL rejection and bounded native UTF-8 scalar round-trip triggers, as well as a 320-byte cap, uniqueness and positive revision. No application-defined SQL functions or new dependency is required; domain reads still validate stored data defensively.
- A profile can be empty during configuration and has at most 256 mappings. Each is one adapter-qualified stable application device ID, using the existing bounded identity parsers, and one desired RGB value with byte channels. Duplicate target IDs within the same profile are invalid even if the colours match. The same local ID in different adapter namespaces is distinct. An identifier is not a hardware serial, controller index, presence claim, authorization or evidence of capability. No discovered capabilities, observations, command acknowledgements, paths or secrets are persisted by this adapter.
- A strict SQL table with a composite primary key, RGB/identifier checks, foreign key cascade and insert/move capacity triggers enforces the stored relation. Reads validate the domain types again. List uses increasing-ID cursor pagination, at most 100 complete profiles per page; each mapping read is bounded and returns no partial record on invalid data. Ordering and uniqueness are binary, not locale-dependent.
- Create, edit (replace the entire desired mapping set), duplicate and delete run in SQLite `BEGIN IMMEDIATE` transactions. Editing increments the revision; edit/duplicate/delete reject a stale revision, a missing ID, or a duplicate name rather than overwriting silently. Duplication copies the desired mappings into a new independent ID/revision. Reads use a transaction snapshot for a complete profile or page. SQL parameters bind values, not SQL fragments or commands. An adapter error never retries writes or triggers a device action. A commit error does not promise that automatic replay is safe: reload the store and reconcile with the user before any new action.

## Migration, failure and restoration

The caller must supply an explicit absolute, application-owned **local private** file path, not an imported/user-controlled URI or path. The adapter opens SQLite with URI parsing disabled and no-follow at the final path, does not create parent directories, and does not search for or reset any database. The native composition chooses the Tauri application-local data directory and a fixed `profiles/profiles-v1.sqlite3` path. It rejects non-absolute paths, UNC prefixes, non-fixed Windows drives (including mapped network drives), link/reparse-point ancestors, reparse points or multiple links on existing database and journal entries; it does not repair ACLs or accept a path over IPC. Windows uses a read-only GetDriveTypeW call and metadata-only GetFileInformationByHandle on existing file handles; both are narrow, reviewed OS checks with the already locked windows-sys version. Normal per-user LocalAppData permissions are a prerequisite; same-account concurrent replacement, OS backups, ACL hardening and physical erasure are not guaranteed.

[`0001_profiles.sql`](../platform/sqlite-profiles/migrations/0001_profiles.sql) is the initial forward-only migration. A genuinely empty UTF-8 unversioned database can receive it; schema and header marker `application_id=0x43465052` (`CFPR`) and `user_version=1` commit together. Non-empty unversioned files, non-UTF-8 encoding, foreign markers, unsupported versions, or changed schema definitions fail closed; no automatic adoption, repair, reset, downgrade or copy occurs. Version 1 schema definitions are compared to an in-memory reference using the same SQLite runtime, including constraints and triggers. Additional or altered schema objects (including manually introduced database maintenance objects) are not supported by this initial exact version. On open, `quick_check(1)` and `foreign_key_check` verify the database; these are not an exhaustive forensic integrity guarantee. The integrity checks scan database content on open and have not yet been profiled on large real datasets. The name constraints are strengthened in this still-unmerged draft before deployment to any shared database; earlier disposable draft schemas are not adopted or reset. Future migrations must preserve this numbered file and add a forward migration with corresponding compatibility and recovery tests on disposable copies before deploying to shared data.

Every connection enables and verifies foreign keys, sets `trusted_schema=OFF`, sets a 250 ms SQLite busy wait and `synchronous=FULL`. SQLite may return `Busy` rather than waiting indefinitely. The new database uses SQLite's default rollback journal (verified `delete` on the test platform); the adapter does not change a previously persisted journal mode. WAL is not selected speculatively: typical single-user profile writes are small, and no concurrency or performance benchmark justifying WAL is available yet. `FULL` relies on the filesystem and OS honoring SQLite's sync requests; it does not prove power-loss resilience on every device. A copy of a closed test database was independently reopened and restored its stored desired values. Do not copy a live SQLite main file (a live journal/WAL may contain required state); no backup, repair or restore UI, automatic cleanup of residual files, or general backup utility is implemented. No real data was used.

Deletion removes profile and mapping rows transactionally; it is **logical deletion** only, not verified secure erasure of pages, rollback journals, backups or copies. Data has no automatic expiry. The schema contains no observations, so opening/recovering/reading a database never reapplies a colour. Storage errors are typed and do not expose SQL payloads or private paths. See the [privacy inventory](privacy-audit.md).

## Native composition and versioned commands

The [storage state](../desktop/src-tauri/src/profile_storage.rs) fixes the path
outside the renderer. It opens lazily on the first profile operation, so the
existing simulator startup does not create a profile database or apply any
stored values. An open failure other than transient busy remains a typed unavailable/invalid-state result until the application restarts; it never resets or replaces data. A later explicit request may retry an initial busy open, not a failed or uncertain write. An atomic, nonwaiting admission gate limits native blocking workers to one, and remains held if a renderer waiter cancels until that worker finishes. Filesystem, migration and SQL I/O run off the event thread; SQLite owns cross-process transactions and 250 ms bounded busy handling. The normal application path is
separate from disposable test directories. No general filesystem permission,
external URL, import, hardware adapter or arbitrary command is introduced.

The local `main` window alone may invoke the
[explicit profile capability](../desktop/src-tauri/capabilities/profile-storage.json)
and [v1 handlers](../desktop/src-tauri/src/profile_commands.rs):

| Command | Arguments | Result |
| --- | --- | --- |
| `profile_create_v1` | `desired` | Named profile with repository ID and revision. |
| `profile_get_v1` | `id` | Complete named profile. |
| `profile_list_v1` | Optional `after`, `limit` | Ordered bounded page of complete profiles. |
| `profile_edit_v1` | `id`, `revision`, `desired` | Complete edited profile with incremented revision. |
| `profile_duplicate_v1` | `id`, `revision`, `name` | Independent new profile. |
| `profile_delete_v1` | `id`, `revision` | No payload on success; logical deletion only. |

IDs and revisions are positive canonical decimal strings to preserve the full
SQLite integer range in JavaScript. `desired` contains `name` and at most 256
mappings, each with `adapter`, `device` and `red`, `green`, `blue` byte values.
Unknown DTO fields, duplicate targets, invalid IDs/names/channels, stale revisions,
invalid page sizes and unsupported schema are refused. Returned records contain
only IDs, revision, name and desired mappings. Repository/domain errors use typed codes without raw database paths or SQL messages; framework ACL or DTO decoding rejects remain framework errors. The IPC transport still parses its JSON
body before command decoding, and same-account compromise is outside the OS
boundary. Mock IPC tests explicitly close the disposable storage state between mock app instances because the framework mock manager may retain state after dropping its App handle. These tests cover authorised CRUD/reopen, stale revision, invalid
inputs, transient first-open busy/retry, cancellation admission, denied remote/secondary-window calls and refusal of corrupt, linked or obstructed stores. Windows link tests require existing ordinary-user junction and symlink privileges (no settings changed); failure to provision the fixture blocks validation rather than skipping. No test creates the real application storage directory or calls a hardware device.

## Dependency decision and validation

Select `rusqlite = 0.44.0` with `default-features = false`, only `bundled`, in the isolated adapter crate. It supplies safe Rust parameter binding, transactions and explicit SQLite configuration without introducing application `unsafe`, system SQLite/driver installation, a process shell, networking or a second persistent format. Bundling pins the SQLite C library in the lock rather than trusting an unknown system installation; it adds a native C build and upstream licensing/updates surface. No optional cache, load-extension or application integration features are requested. The standalone crate preserves its own lock; the desktop lock now adds the adapter and five missing registry records while retaining all existing locked versions (including desktop `cc 1.15.0`, rather than the standalone lock's `cc 1.16.0`). The native Windows metadata checks reuse locked `windows-sys 0.61.2`, and the disposable contention test directly uses the already locked Rusqlite version as a development dependency. The root lock remains unchanged. See the [source-package provenance inventory](sqlite-profile-dependency-provenance.md). This is a candidate dependency selection supported by the existing SQLite architecture; independent review is required. No dependency advisory clearance or distribution approval is claimed.

With Rust/Cargo 1.97.1 and a prepared isolated cache, run:

```sh
cargo fmt --all -- --check
cargo clippy --locked --offline --all-targets -- -D warnings
cargo test --locked --offline -- --test-threads=1
cargo fmt --manifest-path platform/sqlite-profiles/Cargo.toml --all -- --check
cargo clippy --manifest-path platform/sqlite-profiles/Cargo.toml --locked --offline --all-targets -- -D warnings
cargo test --manifest-path platform/sqlite-profiles/Cargo.toml --locked --offline -- --test-threads=1
```

Tests exercise actual bundled SQLite 3.55.0, with disposable databases (never an existing application data path): create/edit/duplicate/delete and reopen, separate revisions across connections, duplicate-name rejection, atomic failure after an earlier mapping insert, SQL constraints (including raw INSERT/UPDATE name parity with Rust across all its whitespace/control scalars, valid Unicode and malformed UTF-8), defensive reads with checks deliberately disabled in a disposable corruption fixture, full bounded mappings, cursor pages, migration rollback, marker/schema/version/encoding/foreign/corrupt database refusal, bounded busy handling and recovery of a closed test snapshot. A Unix-only negative check exercises final-path symlink refusal; no Windows native or packaged runtime, IPC, actual user data, hardware, live-backup behavior or power-loss evidence is claimed. Native lifecycle and permission regressions are separately exercised through the Tauri mock IPC suite in a disposable app-local root. Interactive profile controls and physical application are not part of this storage issue. Keep the issue open until reviewed and all applicable validation passes.
