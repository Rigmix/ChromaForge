# Third-party notices and distribution policy

The project owner selected Apache-2.0 on 21 December 2026 for ChromaForge's
original source and documentation. The repository's [LICENSE](../LICENSE)
reproduces the [Apache Software Foundation's official text](https://www.apache.org/licenses/LICENSE-2.0.txt).
The license does not relicense dependencies, third-party material, proprietary
integrations, trademarks or assets. Preserve existing authorship and notices.

Before distributing any artifact:

1. Inventory the actual target and artifacts, including embedded JavaScript,
   compiled Rust dependencies, assets, runtime or installer components and
   any items shipped separately. Record names, pinned versions or hashes,
   authoritative terms and inclusion or exclusion evidence. Lockfile presence
   alone does not establish that a component ships.
2. Keep the project's license text and the applicable copyright, license and
   attribution notices of included components. Include upstream `NOTICE`
   attribution where required, and record any license choice for
   dual-licensed material, source offer or other distribution obligations.
   Do not copy all lockfile license strings into an unverified notice file.
3. Do not distribute an artifact with unresolved provenance or unfulfilled
   obligations. The existing [placeholder Windows icon](../desktop/src-tauri/icons/icon.ico)
   is not cleared for redistribution; confirm its rights or replace it
   separately and verify a rebuilt artifact before distribution.
4. Distinguish interoperability with a separately installed application using
   a documented protocol from copying code, linking a library, or distributing
   a runtime, vendor binary or proprietary asset. Check the actual upstream
   terms for any such inclusion.

The preliminary [dependency and asset inventory](https://github.com/Rigmix/ChromaForge/pull/26)
is tracked separately. The owner decision and this policy do not establish
a complete license inventory, legal compatibility or clearance to release.
