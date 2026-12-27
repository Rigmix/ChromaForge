# Local profile interchange v1

Implementation of [#12](https://github.com/Rigmix/ChromaForge/issues/12), following
the accepted [SQLite storage and JSON interchange roadmap](adr-0002-windows-stack-and-port-boundaries.md).
The SQLite store remains authoritative. The native desktop accepts and returns
inert document text only; it does not read or write arbitrary filesystem paths,
invoke an executable, use a network service, or apply a lighting command.
Integrated user-facing file selection and saving controls belong to the desktop
profile screens (#17); these commands provide the versioned native contract.

## Format and migration

The complete allowed v1 document is a UTF-8 JSON object:

~~~json
{"schema_version":1,"name":"Desk","mappings":[{"adapter":"mock","device":"desk-strip","red":1,"green":2,"blue":3}]}
~~~

- Exact fields: integer schema version, validated profile name (one to 80 Unicode
  scalar values, no controls or surrounding whitespace), at most 256 mappings.
  Each mapping is an object containing adapter namespace, local device ID (one
  to 64 bounded ASCII identifier characters each), and three byte RGB values.
  Duplicate targets and duplicate JSON fields are refused.
- The [codec](../desktop/src-tauri/src/profile_interchange.rs) caps input and
  output at 65,536 UTF-8 bytes. The JSON parser retains its default recursion
  limit; the accepted shape is exactly root object -> mappings array -> scalar
  mapping object. Unknown fields, positional arrays, executable or path reference fields, malformed UTF-8, trailing data and invalid domain values are refused before any storage access. A valid user-entered profile name may resemble a command, URL or path; it is ordinary inert text, never interpreted, executed, or followed. Native command decoding does not
  control the framework's initial IPC JSON allocation.
- Version 1 is the first implemented profile interchange schema. No earlier
  version has a released or approved format. Well-formed unsupported version
  values (including zero and future versions) are rejected, never silently
  adopted or inferred from the old colour preference. A future version must
  introduce a separately reviewed, explicit inert migration with tests before
  older documents can be accepted or changed. No SQLite migration occurs as a
  result of selecting or decoding a document.
- Export is compact canonical JSON with fixed field order, mappings sorted by
  the domain's qualified IDs, exactly one terminal newline, and no repository
  IDs, revision counters, hardware serials, observations, command history,
  executable input, filesystem path, or diagnostic/private metadata. Valid
  documents can be canonicalized and re-imported without changing desired
  settings. Use a user-chosen destination; exported copies are independent of
  later SQL deletion and may contain user-entered names.

## Local main-window commands

The [interchange capability](../desktop/src-tauri/capabilities/profile-interchange.json)
and [native handlers](../desktop/src-tauri/src/profile_interchange_commands.rs)
extend only the local main window, not any secondary or remote page.

| Command | Arguments | Behavior |
| --- | --- | --- |
| profile_preview_import_v1 | document: selected JSON text | Validate and canonicalize desired data, return profile and unresolved targets; do not open database or persist. |
| profile_import_v1 | document: explicitly confirmed JSON text | Revalidate bytes, then create a new profile in one repository transaction; refuse name collision and preserve existing profile. |
| profile_export_v1 | id, revision: canonical decimal strings | Read exact selected revision and return deterministic JSON; stale revision returns conflict. No write or path access. |

The UI must let the user choose a local file, preview its exact decoded contents
and unresolved mappings, and explicitly choose to commit the selected text.
Native import validates original bytes again, not a mutable preview object. A
preview is not a storage operation or an authorization to apply settings.
Export returns text; a future renderer-mediated user-selected save operation
must preserve explicit local selection. No broad filesystem capability is
granted, and the native handlers do not follow embedded external references.

The current [simulator composition](../desktop/src-tauri/src/main.rs) reads its
own in-memory discovery inventory only, without contacting physical hardware.
Targets without a current match are returned as unresolved, not declared absent
or unsupported. All valid desired mappings are preserved and can be inspected
or edited later; neither import nor export invokes an adapter write.

Codec/domain/repository errors return typed results without raw document,
database path or SQL message; framework ACL/argument deserialization failures
are distinct.

## Validation scope

Pure codec tests cover deterministic canonicalization and round-trip, byte/item
limits and maximum valid profile, malformed/unknown/executable input, unsupported
schema versions, duplicate fields and mappings, missing-device preservation.
Disposable Windows native mock IPC tests use actual SQLite and the generated
application ACL; verify preview performs no storage access, import and repeated
export/re-import, conflict and malformed/denied requests, and no simulated
lighting action. Interactive file selection, actual WebView UI, a released
installer, real user files and physical devices are separate unverified scope.
