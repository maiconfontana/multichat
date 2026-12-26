fn main() {
    let manifest = tauri_build::AppManifest::new().commands(&[
        "control",
        "report",
        "assistant",
        "update",
        "atp_login",
    ]);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest)).unwrap();
}
