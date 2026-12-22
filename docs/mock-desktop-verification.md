# Mock desktop verification

This increment adds no real-device adapter, access to physical hardware, or external network requests. Its local Tauri capability permits only the simulator commands.

## Validation

- Rust formatting and strict Clippy (`--all-targets -- -D warnings`) passed for the core and the Windows native crate; the native Clippy pass included the mock IPC test feature. The core's five tests passed.
- TypeScript checking and the Vite production build passed. Node 24, from desktop: `node --test --test-concurrency=1 tests/preferences.test.mjs` passed 4/4 tests. Fake storage covers missing or corrupt values, valid colour round-trip, bad values, separate read/write failures and accurate failure messages.
- Windows x64 MSVC, from repository root with the desktop frontend already built: `cargo test --offline --locked --target x86_64-pc-windows-msvc --jobs 1 --features mock-ipc-tests,tauri/custom-protocol --manifest-path desktop/src-tauri/Cargo.toml -- --test-threads=1` passed 3/3 tests. Tauri's mock runtime uses the application's command registration and generated application context and ACL. The tests cover local-main discovery and simulated Apply, invalid versus unknown targets, and denial for remote origins, secondary windows and undeclared commands. No real window was opened for these tests.
- `cargo build --offline --locked --target x86_64-pc-windows-msvc --jobs 1 --features tauri/custom-protocol --manifest-path desktop/src-tauri/Cargo.toml` passed without the mock test feature. The Windows debug executable contains both expected hashed Vite asset keys. It is not an installer or release.
- The corrected executable (SHA-256 `1867D3E2DA117A7192F427A88787191CBD90D3C02AEE9C654B048D078B5B62ED`) opened a ChromaForge-titled window, initialized a disposable WebView2 profile, and exited cleanly. The launch/exit check did not interact with the app.

## Limits

These automated checks validate mock command handling and preference logic, not interactive WebView behavior. An earlier bundled build was independently observed opening and displaying successful simulated discovery. Interactive Apply and restart were not independently observed on either build.

## Owner-reported Windows smoke test

On 20 December 2026, the project owner reported that the supplied manual smoke test worked as expected on the bundled Windows build for commit 42610f09ffd263d206b7c4a2bd946d77b6f8a0d5207b7c4d26d8d29bed2d4d1c (executable SHA-256 D5C2A55691A5F287F90C84E9135CC327EDE1FDE16E4E5F8A42BCA60B2EF14D4F). The supplied steps covered simulated discovery and Apply, retaining the desired colour across a restart in the same disposable WebView profile, and resetting the previous command status. These outcomes were reported by the owner, not independently witnessed or captured as per-step evidence.

No real hardware has been validated. A complete dependency advisory and license audit remains open. See the [current licensing scope](../README.md#license); the tested artifact is not cleared for distribution.
