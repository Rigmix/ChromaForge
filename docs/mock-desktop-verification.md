# Mock desktop verification

This increment does not add a real device adapter, external network requests or capabilities.

## Validation

- Node 24, from desktop: `node --test --test-concurrency=1 tests/preferences.test.mjs` passed 3/3 tests. The fake storage covers missing or corrupt values, valid colour round-trip, bad values, and separate read/write failures.
- Windows x64 MSVC, from repository root with the desktop frontend already built: `cargo test --offline --locked --target x86_64-pc-windows-msvc --jobs 1 --features mock-ipc-tests,tauri/custom-protocol --manifest-path desktop/src-tauri/Cargo.toml -- --test-threads=1` passed 3/3 tests. Tauri's mock runtime uses the application's command registration and generated application context and ACL. The tests cover local-main discovery and simulated Apply, invalid versus unknown targets, and denial for remote origins, secondary windows and undeclared commands. No real window was opened for these tests.
- `cargo build --offline --locked --target x86_64-pc-windows-msvc --jobs 1 --features tauri/custom-protocol --manifest-path desktop/src-tauri/Cargo.toml` succeeded without enabling the mock test feature. The Windows debug executable contains both expected hashed Vite asset keys. It is not an installer or release. The frontend source and its lockfile did not change from the TypeScript and Vite passes that generated those assets.

## Limits

These tests validate mock command handling and preference logic, not the actual Windows Apply interaction or WebView persistence across restart. An earlier bundled build opened and displayed successful simulated discovery; its Apply and restart were not verified, and the successor executable was not launched. No real hardware has been validated. A complete dependency advisory and license audit remains open; no project license has been selected.
