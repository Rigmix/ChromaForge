#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use chromaforge_core::{Capability, Device, DeviceId, MockLighting};
use std::sync::Mutex;
use tauri::{Builder, Manager, Runtime};

mod effect_preview;
#[cfg(all(test, feature = "mock-ipc-tests"))]
mod effect_preview_ipc_tests;
mod lighting;
#[cfg(all(test, feature = "mock-ipc-tests"))]
mod mock_ipc_tests;
mod profile_commands;
mod profile_interchange;
mod profile_interchange_commands;
#[cfg(all(test, feature = "mock-ipc-tests"))]
mod profile_interchange_ipc_tests;
#[cfg(all(test, feature = "mock-ipc-tests"))]
mod profile_ipc_tests;
mod profile_storage;

fn configure<R: Runtime>(builder: Builder<R>) -> Builder<R> {
    let mock = MockLighting::new([Device {
        id: DeviceId::parse(lighting::MOCK_TARGET).expect("constant valid ID"),
        capability: Capability::StaticColor,
    }])
    .expect("one fixture is unique");
    builder
        .manage(Mutex::new(mock))
        .invoke_handler(tauri::generate_handler![
            effect_preview::effect_preview_v1,
            lighting::discover,
            lighting::apply_static_color,
            profile_commands::profile_create_v1,
            profile_commands::profile_get_v1,
            profile_commands::profile_list_v1,
            profile_commands::profile_edit_v1,
            profile_commands::profile_duplicate_v1,
            profile_commands::profile_delete_v1,
            profile_interchange_commands::profile_preview_import_v1,
            profile_interchange_commands::profile_import_v1,
            profile_interchange_commands::profile_export_v1
        ])
}

fn main() -> tauri::Result<()> {
    configure(Builder::default())
        .setup(|app| {
            let storage = app
                .path()
                .app_local_data_dir()
                .map(|root| profile_storage::ProfileStorage::at_app_local_data(&root))
                .unwrap_or_else(|_| profile_storage::ProfileStorage::unavailable());
            app.manage(storage);
            Ok(())
        })
        .run(tauri::generate_context!())
}
