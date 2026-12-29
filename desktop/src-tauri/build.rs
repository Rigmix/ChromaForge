fn main() {
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "effect_preview_v1",
            "discover",
            "apply_static_color",
            "profile_create_v1",
            "profile_get_v1",
            "profile_list_v1",
            "profile_edit_v1",
            "profile_duplicate_v1",
            "profile_delete_v1",
            "profile_preview_import_v1",
            "profile_import_v1",
            "profile_export_v1",
        ]),
    ))
    .expect("build ChromaForge with explicit command permissions");
}
