# Saved profile management — desktop increment

This renderer slice for [#17](https://github.com/Rigmix/ChromaForge/issues/17)
uses the already merged [v1 SQLite profile commands](local-profile-storage.md#native-composition-and-versioned-commands).
The local saved-profile panel is independent of #14/#9 physical application;
the existing lighting panel remains explicitly simulation-only. It introduces
no new native capabilities, command handlers, filesystem access, dynamic
dependencies, hardware activation, monitoring, network I/O or profile
auto-application.

- The user explicitly loads a bounded 25-record page, can advance by its final
  exact decimal ID, and opens an item by fetching its fresh full record.
  Loading is an explicit action; startup does not create/open a store for the
  profile panel. The page is not a snapshot across multiple requests. An
  operation failure or a successful write marks the old listing stale until
  an explicit refresh.
- Create and edit desired names and mapping sets, duplicate an unmodified loaded
  revision into an explicitly named independent profile, or confirm deletion
  of an exact loaded ID/revision. Unsaved fields are retained and require an
  explicit close/discard before switching editors. The renderer never guesses
  a stable application identifier from the simulator's unqualified device ID.
  For an offline intended mapping, the user supplies an already-known
  adapter-qualified identity; validated shape and existence in a saved profile
  do not prove installed hardware, discovery, capability or authority.
- All profile colours are labelled desired, not applied; observations are
  unknown. Empty profiles are valid. Mapping count (256), target uniqueness,
  names, IDs and byte channels are checked before submission and when reading
  replies. The native store remains authoritative. Positive i64 IDs/revisions
  stay canonical decimal strings; edit reply increments are checked without
  JavaScript Number conversion.
- Only a successful validated native response is displayed as saved/deleted.
  The UI serializes user-initiated profile operations; commands remain bounded
  natively. No background retries or command replay. A stale revision, missing
  record, busy or storage failure is distinct from a malformed/unconfirmed
  reply. When a write result is not confirmed, inspect/refresh the saved store
  and explicitly discard/reopen the editor before another write; the draft
  is not silently replaced or retried. An unconfirmed copy additionally
  retains its exact attempted name and source ID/revision in a read-only
  receipt outside the editor (window memory only), including when the editor
  is discarded or a different saved record is loaded. A fresh list and
  explicit user acknowledgement of reconciliation are required before new
  writes resume. The receipt is not evidence that a copy exists. Unsaved
  copy names prevent implicit editor replacement and are cleared only by a
  confirmed copy or explicit discard. Unknown native strings and paths are
  not displayed. Deletion is logical only, not a secure erasure promise.
- Native HTML labelled inputs and buttons, visible focus, status text and
  descriptive messages are provided rather than colour-only state. After
  list results and operation failures, focus returns to a stable result
  heading or status when the initiating control loses focus; any intervening
  user navigation takes precedence. Strings are centralized in English.
  Profile buttons and user-supplied names have bounded inline size and
  overflow wrapping; the narrow-window/zoom reflow still requires an
  interactive Windows WebView check. This is not a verified
  keyboard/screen-reader or reflow claim.
  Profile import/export user-mediated file selection, actual capability
  reconciliation, and native #14 profile application UI remain separate.

## Validation

Run the existing prepared offline frontend tooling:

```sh
cd desktop
node --test --test-concurrency=1 tests/preferences.test.mjs tests/profile-ipc.test.mjs
node node_modules/typescript/bin/tsc --noEmit
node node_modules/vite/bin/vite.js build
```

The new tests exercise validation, exact renderer-to-native v1 payloads,
precision, concurrency refusal and malformed or typed-error responses with an
injected invocation boundary. They also check the copy-attempt preservation,
editor-discard and focus restoration policies. They do not execute the renderer or claim an
actual SQLite/WebView session. The existing native IPC regression suite covers
real disposable SQLite command-handler behavior and authorization; keep it in
the Windows gate. No production store or hardware should be touched by tests.

For the remaining interactive gate, use a separately authorized disposable
application data root/test environment with no personal profile data. Verify
keyboard traversal, labels and focus, create/open/edit/duplicate/logical
delete, persisted reopen, stale revision refusal and typed unavailable-store
status. Verify long unbroken valid 80-character names in the list and
deletion confirmation at a 320 CSS-pixel viewport (or equivalent zoom):
text should wrap without horizontal scrolling or obscuring controls. Confirm that each remains separate from the simulated lighting command,
including on reopen. Native physical control is disabled until #9/#14 complete;
do not infer Ready for review or issue closure from the bounded frontend slice.
