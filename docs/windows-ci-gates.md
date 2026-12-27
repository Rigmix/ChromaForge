# Windows CI and source security gates

[Issue #4](https://github.com/Rigmix/ChromaForge/issues/4) establishes a shared
local and CI gate, not hardware or release verification. The workflow uses the
standard `windows-2025-vs2026` hosted runner only while the project is public;
GitHub documents [free standard public-repository runner use](https://docs.github.com/en/actions/concepts/billing-and-usage).
It uses no larger runner, cache action, artifact upload, external secret or paid
service. Pull requests use the ordinary `pull_request` trigger (never
`pull_request_target`) and read-only contents permissions. No branch protection
or Actions settings are changed. A disabled or missing runner is a blocker,
not a reason to bypass policy. The runner image and visual C++/SDK patch versions
are recorded per run, not claimed bit-identical between image revisions.

## Reproduction

Use the isolated Windows configuration already defined in the [local gate](windows-local-validation.md).
Pin Node 24.21.0 (official bundled npm 11.19.0), Rust/Cargo 1.97.1 with rustfmt
and Clippy, Python 3.14.6 and a provisioned x64 MSVC/Windows SDK developer shell.
The workflow resolves official Actions releases to immutable commit IDs. It
populates only the dedicated local Cargo cache using `cargo fetch --locked
--target x86_64-pc-windows-msvc --manifest-path ...` for all four manifests,
then installs the exact npm lock via `npm ci --ignore-scripts --no-audit --no-fund`
with isolated empty npm configs and official registry/cache. The ensuing build
is offline and locked, one Cargo job, tests in one thread, all platform/core
and desktop mock IPC cases, strict Clippy/fmt, TypeScript, Node tests, Vite and
non-mock embedded JS/CSS key checks. It does not launch a native application,
probe hardware or build an installer.

With `$validation` an exclusive absolute reserved directory, set
`$env:CARGO_HOME` to its `cargo-home` child and `$env:CARGO_TARGET_DIR` to its
unused `target` child. Provision npm in `desktop/node_modules` with
`--cache=$validation\npm-cache`. From repo root:

```powershell
$scanners = Join-Path $validation 'scanners'
python scripts/get-security-scanners.py $scanners
./scripts/invoke-security-gates.ps1 -ExpectedCommit '<64-hex expected commit>' `
    -ValidationRoot $validation -ScannerRoot $scanners
./scripts/invoke-windows-validation.ps1 -ExpectedCommit '<64-hex expected commit>' `
    -ValidationRoot $validation -Bundle
```

Keep the exclusive scratch directory available until the receipts are checked;
never point the scripts at personal caches or an unrelated working copy. A
new scanner directory is required. The source security gate:

1. Verifies the pinned portable Gitleaks 8.30.1 and Cargo Deny 0.22.3 archives
   against both publisher checksums and immutable expected SHA-256, extracts
   only fixed executable paths and verifies executable SHA-256. No system
   installation. [Gitleaks release](https://github.com/gitleaks/gitleaks/releases/tag/v8.30.1),
   [Cargo Deny release](https://github.com/EmbarkStudios/cargo-deny/releases/tag/0.22.3).
2. Scans Git patches reachable from the exact expected full public commit,
   including separate-parent merge diffs to catch merge-resolution-only changes.
   A disposable synthetic noncredential regression requires a distinct finding
   exit code (23, not generic scanner error 1); no raw values or report are logged. Uses default rules, suppression comments disabled
   and 100% log redaction; no user untracked or external files are read. Reachable
   commit count from Git is distinct from the scanner's parsed-diff count.
3. Refreshes the official public RustSec advisory DB, verifies its checked-out
   commit equals remote HEAD and logs revision/time, then runs locked offline
   advisories, licenses and allowed sources on core, both desktop graphs,
   SQLite and wallpaper. No ignored advisories; yanked, vulnerability,
   unmaintained and unsound checks fail as configured. License warnings for
   allowed declarations not encountered in smaller target graphs are retained.
4. Uses official npm audit for exact public lock records, including build/dev,
   failing on low or higher findings; registry/availability errors are failures.
5. Reproduces [source archive inventory](windows-source-license-inventory.md)
   against the exact lock/cache/asset bytes and rejects unreviewed changes and
   unknown npm license declarations. Cargo Deny recognizes documented license
   forms; this check does not choose upstream options, issue legal clearance,
   establish artifact inclusion or replace #22 distribution review.

## Local baseline evidence (27 December 2026)

At merged #35 source `99633ab573ff1ff0d87ff9d4c4e7f943a2576ac33cf7f3c8addd6abf80aca5bc`
(the next #36 merge changed documentation and added the source inventory only):

- Actual Windows core 39/39, standalone SQLite 15/15, mock native IPC 16/16,
  Node 4/4, strict Clippy/rustfmt, TypeScript/Vite, non-mock embedded asset
  build and both JS/CSS keys passed for the preceding exact #35 candidate
  (see [#35](https://github.com/Rigmix/ChromaForge/pull/35)); not a claim of a CI run.
- Gitleaks 8.30.1, initial scan reported 31 parsed commits, exit 0, no findings.
  This earlier command did not explicitly scan separate-parent merge patches;
  the current gate adds the merge-only regression and separate diff mode.
- Cargo Deny 0.22.3: 5/5 graphs exited 0 for advisory, license and source checks
  with no error; 23 `license-not-encountered` warnings for smaller graphs.
  RustSec public HEAD `a2b2d223778c83426a56eee2f20ae3eb3127c50e`,
  2026-12-27T12:38:24Z. Offline local registry cache freshness is distinct from
  the newly refreshed advisory DB. No advisories were ignored.
- npm 11.19.0 audit of 84 exact lock records (all severities) returned zero
  vulnerabilities, exit 0. This is a point-in-time registry result.
- #36 inventory: 224/224 selected Rust archives and 24/24 selected npm archives
  verified; unselected lock records retained with explicit limitations.

A successful hosted check is separate from this baseline evidence. Record the
actual PR run, source head/tree, GitHub-tested merge commit/tree (or push head),
timestamp, toolchain/image, lock hashes and each job's result. The ordinary PR
workflow tests the GitHub-generated merge commit, not necessarily the source head.
If a scanner cannot run, a CI workflow is disabled, or new advisories/license
changes appear, do not claim a green gate or suppress the finding to force a
merge. Hardware/OpenRGB, live external integrations, installer, binary
redistribution, signing and delivery remain separate acceptance gates.
