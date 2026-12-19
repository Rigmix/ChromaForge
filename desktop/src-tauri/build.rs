fn main() {
    tauri_build::try_build(
        tauri_build::Attributes::new().app_manifest(
            tauri_build::AppManifest::new().commands(&["discover", "apply_static_color"]),
        ),
    )
    .expect("build ChromaForge with explicit command permissions");
}
