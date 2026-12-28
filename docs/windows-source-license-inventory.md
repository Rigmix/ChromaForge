# Windows source license and asset obligation inventory

Evidence for [#6](https://github.com/Rigmix/ChromaForge/issues/6), recorded
27 December 2026 against merged source `99633ab573ff1ff0d87ff9d4c4e7f943a2576ac33cf7f3c8addd6abf80aca5bc`.
The [historical comparison and provenance inventory](license-and-provenance-inventory.md)
compares Apache-2.0, MIT and GPLv3 and distinguishes documented protocol
interoperability from copying, linking and bundling others' material. The
[owner-approved policy](third-party-notices-policy.md) selects Apache-2.0 for
original project source/docs (21 December) and the original SVG/ICO (22 December),
not upstream dependencies. This source inventory records obligations and open
questions, not legal advice, selected upstream license options or release clearance.

## Exact source evidence

The [machine-readable inventory](evidence/windows-source-license-inventory-20261227.json)
contains lock-file hashes, package identities, exact archive checks, license
expressions, candidate license/notice paths and SHA-256, native binary candidate
paths, sizes and hashes, and the original project's license and asset hashes.

| Scope | Locked records | Checked source archives |
| --- | ---: | ---: |
| Rust (union by name/version/source across four locks) | 369 | 224 |
| npm (by lock package path) | 84 | 24 |

Windows x86_64-pc-windows-msvc filtered Cargo graphs select 223 registry
records for native desktop custom-protocol, 223 for mock IPC plus custom-protocol,
11 for standalone SQLite, and 2 for the Wallpaper Engine adapter. Their union
is 224. Core has no registry packages. All selected archives matched SHA-256
checksums in the locks and exact archived manifest name/version/license fields;
220 contain filename-matched notice candidates. The 145 other Rust locked
records are retained without source evidence, not silently licensed or excluded
from a future alternate-target release. The 24 installed npm records (including
four without the dev flag), matched exact lock version/source/integrity and
cached SHA-512 tarballs; archived license declarations match the lock and 22
packages have filename-matched notice candidates. The remaining 60 npm records
are not inspected archives. A filtered graph or installed record does not prove
that all code is linked or bundled, or that unselected records can never ship.
Candidate files are metadata, not a complete scan of all source-file headers,
notice contents or embedded third-party material.

The tracked current binary/illustration assets are the original SVG and its ICO
whose hashes match the separate owner approval in the historical inventory.
The historical placeholder is not covered by that approval. No third-party
wallpaper or SDK asset is tracked by this inventory; the project does not
redistribute OpenRGB or Wallpaper Engine. The approved icon's artifact-resource
validation remains a release check. Other contributions' licensing authority
remains a separate owner responsibility.

## Archive license text exceptions and additional vendor material

For the six selected packages lacking filename-matched archived notice files,
these exact version-linked sources supplement (not replace) the archive record:

| Package | Source and verification |
| --- | --- |
| `selectors` 0.41.0 | Archived `lib.rs` SHA-256 `d54c6e13e9e952dac17d209171df8657e3cae93beaddace4906150cdec8d02e9` explicitly identifies [MPL 2.0](https://www.mozilla.org/en-US/MPL/2.0/). The `.cargo_vcs_info.json` points to [servo/stylo `34d25f74`](https://github.com/servo/stylo/tree/34d25f741765a0bdb894f8271852e633299352d8/selectors). No standalone license file found there or in the archive; retain the authoritative MPL text and source notices if applicable. |
| `webview2-com` 0.39.1 and `webview2-com-sys` 0.39.1 | Archived VCS revision [edc2caf8](https://github.com/wravery/webview2-rs/blob/edc2caf886175ccaebe86078c9cfe1ae2a187328/LICENSE), root MIT license Git blob `de9a7e660e173136b351982a34f715af424ff812`, SHA-256 `0dcf41516e608bbcb6cdc5229feb7b86fe4a643b85e7df251133c93408fdac73`. The wrapper license is not the Microsoft SDK license. |
| `webview2-com-macros` 0.8.1 | Archived VCS revision [dffa41a8](https://github.com/wravery/webview2-rs/blob/dffa41a8a46d3f5565eefbff2de57d38d399f158/LICENSE), identical MIT license Git blob and SHA-256 above. |
| `@esbuild/win32-x64` 0.25.12 | [Version tag v0.25.12 resolved to 208f5399](https://github.com/evanw/esbuild/blob/208f539945b145e7c9d6d844290f81c3fe5af320/LICENSE.md), MIT license Git blob `2027e8dcf3787f5aac9fcd835e2b80cb75a39211`, SHA-256 `b40ec5baec7bb34fa5b1c09521fa3cd52d5fad7adafed74932a2010d3612a681`. Same-version parent package includes notice. Binary archive has no license file; version-linked text, not independently reproduced binary. |
| `@tauri-apps/cli-win32-x64-msvc` 2.13.1 | Version tag `tauri-cli-v2.13.1` resolved to `e8a798648533627cda58889c09ec970a47e56dc8`. Upstream [Apache](https://github.com/tauri-apps/tauri/blob/e8a798648533627cda58889c09ec970a47e56dc8/LICENSE-APACHE-2.0) SHA-256 `0d542e0c8804e39aa7f37eb00da5a762149dc682d7829451287e11b938e94594`, [MIT](https://github.com/tauri-apps/tauri/blob/e8a798648533627cda58889c09ec970a47e56dc8/LICENSE-MIT) SHA-256 `9dd42ea92cff2ede5cd477cbfcce051b2d0115c0ac7f368ee88cb545055dff1d`. Same-version parent package includes both texts. Native package has no license file; version-linked text, not independently reproduced binary. |

All retrieved GitHub license blobs were checked against Git object SHA-1 and
hashed as bytes. The SDK's `webview2-com-sys` archive additionally has nine
nonempty Microsoft loader/loader library files (arm64, x64, x86). Their Git
blob SHA-1s match the exact upstream `edc2caf8` tree and their SHA-256s are in
the inventory. The same pinned upstream [binding generator](https://github.com/wravery/webview2-rs/blob/edc2caf886175ccaebe86078c9cfe1ae2a187328/crates/update-bindings/src/main.rs)
identifies Microsoft.Web.WebView2 SDK `1.0.3800.47`. The
[official exact NuGet package license](https://www.nuget.org/packages/Microsoft.Web.WebView2/1.0.3800.47/License)
is a BSD-style Microsoft license requiring retention of copyright, conditions
and disclaimer in source or accompanying binary distribution materials as
applicable, and no unauthorized endorsement. The official nuspec specifies
`LICENSE.txt`. The decoded gallery-displayed text (not an extracted package
license file) SHA-256 is `0af8f1b807512aae39c2ac1aa4d0cae65cabecb6fd554b8439a5162a0d6eca55`.
This links vendor source terms to the wrapper's versioned SDK reference;
it does not prove the Microsoft-origin binary by independent NuGet byte
comparison or prove which libraries link into ChromaForge. Before release,
verify the exact included loader and its terms independently and assess
separately any Evergreen/Fixed runtime or installer components under the
[official WebView2 distribution guide](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/distribution).

The native candidate list also identifies four npm platform binaries (esbuild,
two Rollup variants, Tauri CLI) and 341 zero-byte `vcpkg` test-data placeholder
files, not functional vendor DLLs. Preserve build/test-only classification and
verify what actually enters the distributed product; don't infer binary rights
from the wrapper manifest alone.

## Conditional obligations to carry into release review

| Declaration group | Required review if included |
| --- | --- |
| MIT, ISC, BSD, 0BSD, MIT-0, Zlib, CC0, Unlicense and alternatives | Preserve applicable copyright, license and disclaimer/attribution notices; examine exact text for modifications, origin/endorsement and other conditions, including cases with no notice requirement. |
| Apache-2.0 | Preserve applicable license/copyright notices, required upstream NOTICE attribution and prominent changed-file notices; assess patent and termination conditions under the [official license](https://www.apache.org/licenses/LICENSE-2.0). |
| MPL-2.0 (five Rust records) | Identify covered files actually distributed; ensure corresponding covered source is available and recipients informed as applicable; preserve notices under MPL sections 3.1–3.4. |
| Unicode-3.0 (18 standalone declarations and one conjunctive declaration) | Preserve the applicable copyright/permission text according to the [Unicode license](https://www.unicode.org/license.txt). |
| Compound expressions | Retain original AND/OR and legacy slash spellings verbatim. Determine the actual applicable option(s) from upstream evidence; an AND declaration is not merely an alternative. No selection is made here. |
| Vendor-native / external applications | Inspect exact binaries, vendor terms, notices and packaging method. A documented integration protocol is not a license to copy third-party implementation, artwork or distribute a runtime. |

The approved policy requires artifact-specific inclusion/exclusion evidence,
applicable notices/license texts, source obligations, and resolution of
unknown provenance before distribution. It deliberately does not create a
blanket `NOTICE` from lock metadata. Unselected platforms, embedded code or
vendor materials, exact release/installer SBOM, source obligations, selected
license options, advisory/secret scan results and release authorization remain
open gates in [#4](https://github.com/Rigmix/ChromaForge/issues/4) and
[#22](https://github.com/Rigmix/ChromaForge/issues/22), not claims of this inventory.

## Reproduction

Use a dedicated Windows cache containing exact lock-pinned archives and
`desktop/node_modules` obtained using the versioned lock, e.g. `npm ci
--ignore-scripts --no-audit --no-fund`. No build or package execution is needed
for the inventory. Set `CARGO_HOME` to that cache's `cargo-home` directory.
Use `npm-cache` as the npm cache. At repository root, save the four
`cargo metadata --format-version 1 --locked --offline --filter-platform
x86_64-pc-windows-msvc` outputs as `metadata-license-{native,mock,sqlite,wallpaper}.json`
in the chosen metadata directory. Set `--manifest-path` respectively to
`desktop/src-tauri/Cargo.toml` (twice), `platform/sqlite-profiles/Cargo.toml`,
`platform/wallpaper-engine/Cargo.toml`; add `--features tauri/custom-protocol`
for native and `--features mock-ipc-tests,tauri/custom-protocol` for mock.
Run the Python 3.11+ standard-library-only inventory:

```powershell
python scripts/windows-source-license-inventory.py --cache $cache --metadata $metadata |
  Set-Content -Encoding utf8 $receipt
```

Compare the regenerated JSON structure with the committed inventory (formatting
or newline differences are immaterial). The script uses canonical tracked Git bytes for locks and project assets after
verifying their worktree content against HEAD, so ordinary CRLF checkout
conversion does not change source evidence. It checks selected archive hashes,
archive manifest identity and npm lock consistency before reporting source evidence. It scans archive metadata without extracting, executing or
fetching upstream content. The separate upstream evidence here is manually
pinned, not fetched by the script. Missing caches or mismatches fail rather
than inventing results. Treat graph inputs and selected lock/cache as evidence
from the stated controlled Windows commands, not as a general artifact scanner.
