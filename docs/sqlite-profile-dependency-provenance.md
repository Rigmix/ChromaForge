# SQLite profile adapter source-package provenance

Scope: the standalone [SQLite profile adapter](local-profile-storage.md), not a Windows artifact or a redistribution clearance. See [third-party notices policy](third-party-notices-policy.md). The standalone adapter evidence below retains its own lock; the root core lock remains unchanged. Native composition additionally resolves the same SQLite runtime crate versions in the desktop lock, preserving the existing desktop `cc 1.15.0` instead of standalone `cc 1.16.0`. During the isolated Linux validation on 27 December 2026, Cargo retrieved the default official crates.io sparse registry and archive sources. Each of the 11 registry archives below was SHA-256 verified against the exact [`Cargo.lock`](../platform/sqlite-profiles/Cargo.lock). Their archived package manifests and top-level license-file bytes match the extracted cache. Check the original upstream files/terms at release time; no license option is selected here, no full advisory scan or packaged inclusion/notice review is claimed.

| Package (exact lock) | Role | Manifest license expression | Top-level license files, SHA-256 |
| --- | --- | --- | --- |
| `bitflags-2.13.2` | Transitive runtime | `MIT OR Apache-2.0` | `LICENSE-APACHE` `a60eea817514531668d7e00765731449fe14d059d3249e0bc93b36de45f759f2`; `LICENSE-MIT` `6485b8ed310d3f0340bf1ad1f47645069ce4069dcc6bb46c7d5c6faf41de1fdb` |
| `cc-1.16.0` | Build dependency | `MIT OR Apache-2.0` | `LICENSE-APACHE` `a60eea817514531668d7e00765731449fe14d059d3249e0bc93b36de45f759f2`; `LICENSE-MIT` `378f5840b258e2779c39418f3f2d7b2ba96f1c7917dd6be0713f88305dbda397` |
| `fallible-iterator-0.3.0` | Transitive runtime | `MIT/Apache-2.0` | `LICENSE-APACHE` `c6596eb7be8581c18be736c846fb9173b69eccf6ef94c5135893ec56bd92ba08`; `LICENSE-MIT` `0816e154b159ba255c563f7c8c7df5bbb8cc5fc96f5ab8cf9f4743b4f41fe7eb` |
| `fallible-streaming-iterator-0.1.9` | Transitive runtime | `MIT/Apache-2.0` | `LICENSE-APACHE` `c6596eb7be8581c18be736c846fb9173b69eccf6ef94c5135893ec56bd92ba08`; `LICENSE-MIT` `8dcec5569a9be5b0e086c80faed6f1aefa670af0ec29cecc2f714303096887e0` |
| `find-msvc-tools-0.1.18` | Build dependency | `MIT OR Apache-2.0` | `LICENSE-APACHE` `a60eea817514531668d7e00765731449fe14d059d3249e0bc93b36de45f759f2`; `LICENSE-MIT` `378f5840b258e2779c39418f3f2d7b2ba96f1c7917dd6be0713f88305dbda397` |
| `libsqlite3-sys-0.41.0` | Runtime / bundled C wrapper | `MIT` | `LICENSE` `c10c1f27337546471e5f7e4e97fdd398b35b9d4e126115dcd22de8d8e65abf6f` |
| `pkg-config-0.3.34` | Build dependency | `MIT OR Apache-2.0` | `LICENSE-APACHE` `a60eea817514531668d7e00765731449fe14d059d3249e0bc93b36de45f759f2`; `LICENSE-MIT` `378f5840b258e2779c39418f3f2d7b2ba96f1c7917dd6be0713f88305dbda397` |
| `rusqlite-0.44.0` | Direct runtime wrapper | `MIT` | `LICENSE` `c10c1f27337546471e5f7e4e97fdd398b35b9d4e126115dcd22de8d8e65abf6f` |
| `shlex-2.0.1` | Build dependency | `MIT OR Apache-2.0` | `LICENSE-APACHE` `553fffcd9b1cb158bc3e9edc35da85ca5c3b3d7d2e61c883ebcfa8a65814b583`; `LICENSE-MIT` `4455bf75a91154108304cb283e0fea9948c14f13e20d60887cf2552449dea3b1` |
| `smallvec-1.16.7` | Transitive runtime | `MIT OR Apache-2.0` | `LICENSE-APACHE` `a60eea817514531668d7e00765731449fe14d059d3249e0bc93b36de45f759f2`; `LICENSE-MIT` `0b28172679e0009b655da42797c03fd163a3379d5cfa67ba1f1655e974a2a1a9` |
| `vcpkg-0.2.15` | Build dependency | `MIT/Apache-2.0` | `LICENSE-APACHE` `60c93a31f490375aadf64098b75f10715010379541021e00261045d7800611d3`; `LICENSE-MIT` `016d20f335060a70e79d9fcf8dfaa6201114d65d592211f4bdfb8ae9ca2bc1dc` |

The selected `libsqlite3-sys` crate includes the SQLite 3.55.0 C amalgamation `sqlite3/sqlite3.c` (SHA-256 `d16663a4682aed21b2e595c68d94758b94c1efba655636093cf18f12b4c1df5a`, upstream Fossil check-in `c63252be05c68d554991a6c822b67595ea35` in its header). The upstream [SQLite copyright page](https://sqlite.org/copyright.html) identifies the core SQLite source as public domain; keep the distinction between that material and the MIT-licensed Rust wrapper, and inspect any actual packaged C/compiled artifacts and their notices before distribution. The test executable reports SQLite 3.55.0. No system SQLite development package was required or installed. No third-party source files or compiled binaries are committed by this change; pinned crate archives are fetched separately by Cargo.

Upstream: [rusqlite repository](https://github.com/rusqlite/rusqlite) and the [official sparse index record](https://index.crates.io/ru/sq/rusqlite) for `rusqlite 0.44.0` (not yanked at resolution; checksum `18c59678a9392184cbb205d0b162dd5a96950101ed44679c7afbe676dd6e2cb9`). `default-features=false`, `bundled` only; no optional load-extension, SQLCipher, cache or network feature selected. The lockfile inventory is not evidence of binary inclusion; reproduce feature/target resolution with `cargo tree --locked --offline --manifest-path platform/sqlite-profiles/Cargo.toml` and complete the applicable notices and security assessment before a release.

## Native desktop lock extension

The desktop lock adds the local adapter and five existing, standalone-reviewed
registry package versions (`fallible-iterator 0.3.0`,
`fallible-streaming-iterator 0.1.9`, `libsqlite3-sys 0.41.0`,
`rusqlite 0.44.0`, `vcpkg 0.2.15`). No existing desktop package was upgraded. The narrow Windows metadata API reuses already locked windows-sys 0.61.2, and the disposable contention test uses the same already locked Rusqlite 0.44.0 as a dev-dependency; neither introduces another registry package.
The desktop native dependency graph uses the existing locked `cc 1.15.0`
build dependency. Its cached archive matched the desktop lock SHA-256
`6bcc41d6ea6a5a81790848dd0b869637a838ca83a3947105d9d9e415cb25f915`;
archived LICENSE-APACHE and LICENSE-MIT hashes match the respective standalone
`cc 1.16.0` text hashes above. Windows-target metadata archive readback
verified 223 desktop registry packages and all 11 standalone registry packages
against their respective lock checksums. This is source integrity and license
text evidence, not a full legal or artifact notice inventory. Check actual target
components before distribution. The standalone lock and Linux receipt remain independent
of native Windows evidence.
