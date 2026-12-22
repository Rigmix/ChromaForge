# License options and preliminary provenance inventory

Status: evidence only for [issue #6](https://github.com/Rigmix/ChromaForge/issues/6). No ChromaForge license or notices policy has been adopted by this document. It does not grant permission to redistribute an asset, approve a dependency, or authorize a release.

## Project owner decision

The source baseline is `01dc522d0631abb909c1b703b1a31cefc8df284d9fe29019d473e7a4fcc42a4a`. It has no root `LICENSE` or `NOTICE`. A public GitHub repository does not by itself grant a general open-source redistribution license; see [GitHub's licensing guidance](https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/customizing-your-repository/licensing-a-repository).

| Option for original project material | Main trade-off |
| --- | --- |
| [Apache-2.0](https://www.apache.org/licenses/LICENSE-2.0) | Permissive reuse with an express contributor patent grant and termination conditions. Redistribution must meet the license's terms for retaining applicable notices, marking changes and conveying any applicable upstream `NOTICE` attribution. |
| [MIT](https://opensource.org/license/mit) | Short permissive terms. Retain the copyright and permission notice in copies or substantial portions. The text has no express patent grant. |
| [GPLv3](https://opensource.org/license/gpl-3.0) | Copyleft for redistribution of covered works, with applicable corresponding-source obligations. Choose only if reciprocity is a project goal and the intended distribution can meet those obligations. Decide separately whether to offer later versions. |

Recommendation, not selection: Apache-2.0 if the owner wants permissive reuse and an express patent grant for ChromaForge's original work; MIT if simpler notice terms are the priority. Confirm that the owner can license previously contributed material. The project license would not relicense third-party work or decide by itself whether a particular combination may be distributed.

## What the repository currently identifies

| Source | Verified in the pinned source | Not established by this check |
| --- | --- | --- |
| [Rust core lock](../Cargo.lock) | One local package, `chromaforge-core` `0.1.0`; no registry packages. | Rights over contributions to the core. |
| [Desktop Rust lock](../desktop/src-tauri/Cargo.lock) | 365 package records: two local packages and 363 crates.io records. No record has a `license` field. [The manifest](../desktop/src-tauri/Cargo.toml) identifies Tauri, Serde and the Tauri build dependency; the lock also covers other targets. | The actual Windows dependency set, a verified license inventory, notice text, or whether any component ships with the binary. |
| [Frontend npm lock](../desktop/package-lock.json) | 84 non-root package records: 68 `MIT`, 13 `Apache-2.0 OR MIT`, and one each `Apache-2.0`, `BSD-3-Clause` and `ISC`. Four records lack the `dev` flag: `@tauri-apps/api` `2.13.0`, React and React DOM `19.3.1`, and `scheduler` `0.28.0`. | The exact code retained by bundling, the authoritative license and notice files, and which options apply to the release. A non-`dev` record is not proof of inclusion. |
| [Windows icon](../desktop/src-tauri/icons/icon.ico) | The [Tauri config](../desktop/src-tauri/tauri.conf.json) names this sole tracked binary asset and sets bundling inactive. The icon was added in [commit `42610f09`](https://github.com/Rigmix/ChromaForge/commit/42610f09ffd263d206b7c4a2bd946d77b6f8a0d5207b7c4d26d8d29bed2d4d1c). It is 4,286 bytes; SHA-256 `004f15faecd894be25a26b46f3e4f0e20522012fd6bf7097db4fec13f6ac5d96`. The [checked Tauri starter icon](https://github.com/tauri-apps/create-tauri-app/blob/5f10a6ea4e50fd0a6838abcbcada682313cdd714/templates/_base_/src-tauri/icons/icon.ico) is 37,710 bytes, so it is not the same file. | No source or permission is recorded in the checked ChromaForge history or documentation. The upstream comparison rules out only that pinned file, not all historical templates. Confirm the icon's source and rights or separately approve a replacement with documented provenance before release. |

The counts are keyed by lockfile record, not by unique license text or distributed component. For example, the Rust totals can be reproduced by counting `[[package]]` entries with and without `source` in both locks. For npm, count the values in `packages` excluding the empty root key, then group by `license` and inspect `dev`. The icon history and content can be rechecked with `git log --follow -- desktop/src-tauri/icons/icon.ico` and `git show 01dc522d:desktop/src-tauri/icons/icon.ico | sha256sum`.

## Installed Windows npm license evidence

Read-only inspection of the existing Windows mock-verification worktree on
21 December 2026 used commit
`0b2307091c36682a4642cb31b7f1d85f5b974f134d2aec351612d19d25c14535`.
Its tracked npm lockfile is the same Git blob as the source baseline above:
`a9eb5a98e223f6dfae403cfc3eca8744635606521abbe5a527f2d79e9aeea604`.
For the four non-root, non-development packages listed above, the installed
`node_modules/.package-lock.json` matched the tracked lockfile on version,
resolved source and integrity value. The installed package manifests and
top-level license files provided the following evidence.

| Installed package | Manifest expression | License file in package | SHA-256 |
| --- | --- | --- | --- |
| `@tauri-apps/api` 2.13.0 | `Apache-2.0 OR MIT` | `LICENSE-APACHE-2.0` | `0d542e0c8804e39aa7f37eb00da5a762149dc682d7829451287e11b938e94594` |
| `@tauri-apps/api` 2.13.0 | `Apache-2.0 OR MIT` | `LICENSE-MIT` | `9dd42ea92cff2ede5cd477cbfcce051b2d0115c0ac7f368ee88cb545055dff1d` |
| `react` and `react-dom` 19.3.1; `scheduler` 0.28.0 | `MIT` | `LICENSE` (byte-identical for all three) | `da6d3703ed11cbe42bd212c725957c98da23cbff1998c05fa4b3d976d1a58e93` |

This records installed files, not a fresh tarball integrity check, complete
dependency audit or proof that these packages are included in an executable.
That npm check did not establish native Rust coverage, notice selection or
distribution clearance. Determine the actual packaged components and
applicable notices before release.

If the current icon's rights cannot be established, an alternative is an
independently authored geometric SVG with a reproducibly derived ICO. Any
replacement still needs owner approval, documented source and attribution,
and Windows bundled-build verification. No icon changes are included here.

## Cached direct native crate evidence

On 22 December 2026, a read-only check compared the three direct registry
dependencies declared by the desktop Rust manifest with the crate versions
and checksums in the pinned desktop Cargo lockfile. Each locally cached
`.crate` archive matched that lockfile SHA-256. The archived `Cargo.toml` and
the two license files below matched the already-extracted cache bytes. No
dependency was downloaded, updated or built.

| Crate | Manifest role and license expression | Cached archive SHA-256 | License files (SHA-256) |
| --- | --- | --- | --- |
| `tauri` `2.13.1` | Direct dependency; `Apache-2.0 OR MIT` | `f32140a0823ba467697848cbe41f0b5dd1f90daf82bcef4ac35f37c59ad220cf` | `LICENSE-APACHE-2.0`: `0d542e0c8804e39aa7f37eb00da5a762149dc682d7829451287e11b938e94594`; `LICENSE-MIT`: `9dd42ea92cff2ede5cd477cbfcce051b2d0115c0ac7f368ee88cb545055dff1d` |
| `tauri-build` `2.8.1` | Direct build dependency; `Apache-2.0 OR MIT` | `a797d51e2e7e59c3679aa4b32019ce5c6c21769eaf05846364d41024c76ab9c1` | Same two file names and byte hashes as `tauri` above |
| `serde` `1.0.230` | Direct dependency; `MIT OR Apache-2.0` | `8437a8b4601ee770ce0c773480d21c760ee62f8fd64acfa662c4ab70a984f7a9` | `LICENSE-APACHE`: `62c7a1e35f56406896d7aa7ca52d0cc0d272ac022b5d2796e7d6905db8a3636a`; `LICENSE-MIT`: `23f18e03dc49df91622fe2a76176497404e46ced8a715d9d2b67a7446571cca3` |

This is direct source-package evidence only. Manifest roles and lockfile
entries do not prove inclusion in a release artifact or exclude obligations
on generated code. No license option was selected for these packages. The
target-specific transitive graph, actual Windows artifact contents,
attribution policy as applied to that artifact, and icon provenance remain
unverified.

## External boundaries and release inventory

- **OpenRGB:** The [upstream project](https://openrgb.org/) documents an SDK. Using a protocol with a separately installed application is a different distribution decision from copying SDK implementation or fixtures, linking an upstream library, or bundling binaries. This is not a compatibility determination. Before adding any OpenRGB code or artifacts, review the exact upstream file, version, license and method of distribution.
- **Wallpaper Engine:** Its [official CLI documentation](https://help.wallpaperengine.io/en/functionality/cli.html) describes an interface to a separately installed application. That interface is not permission to redistribute Wallpaper Engine or wallpaper content. No such content is in this inventory.
- **WebView2:** The [official distribution guide](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/distribution) distinguishes Evergreen and Fixed Version modes. For a future installer, record the mode and verify the redistribution terms and notices for any actual runtime or bootstrapper included. This source audit made no installer or runtime redistribution decision.

Before a release, match the exact target and artifact (including embedded frontend and separately shipped files) to a versioned inventory. For each included component or asset, record origin, version or hash, authoritative terms, notice files or other applicable obligations, distribution method and review result. Preserve upstream copyright and license texts as required; document any source offers or other conditions where applicable. Keep build/test-only entries identified separately rather than silently dropping them from review. Keep unresolved rights visible and do not distribute affected artifacts until they are resolved.

The owner selected Apache-2.0 for original project material on 21 December 2026. The separate [draft adoption PR #28](https://github.com/Rigmix/ChromaForge/pull/28) records that selection and proposes the notices policy; neither is adopted on the pinned main baseline by this inventory. Authority for prior contributions, applicable third-party obligations, and the icon's rights remain separate checks. Windows release-target verification, validation automation and packaging are outside this source-only review; see [#4](https://github.com/Rigmix/ChromaForge/issues/4) and [#22](https://github.com/Rigmix/ChromaForge/issues/22).
