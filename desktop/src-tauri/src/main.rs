#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use chromaforge_core::{Capability, Device, DeviceId, MockLighting};
use std::sync::Mutex;
use tauri::{Builder, Runtime};

mod lighting;
#[cfg(all(test, feature = "mock-ipc-tests"))]
mod mock_ipc_tests;

fn configure<R: Runtime>(builder: Builder<R>) -> Builder<R> {
    let mock = MockLighting::new([Device {
        id: DeviceId::parse(lighting::MOCK_TARGET).expect("constant valid ID"),
        capability: Capability::StaticColor,
    }])
    .expect("one fixture is unique");
    builder
        .manage(Mutex::new(mock))
        .invoke_handler(tauri::generate_handler![
            lighting::discover,
            lighting::apply_static_color
        ])
}

fn main() -> tauri::Result<()> {
    configure(Builder::default()).run(tauri::generate_context!())
}
