fn main() {
    // Declare the app's own commands so capabilities can grant them
    // (`allow-open-main`, …). Pages loaded from the LPM service are remote
    // to Tauri: without an explicit grant every call is refused by the ACL.
    let commands = &["open_main", "open_url", "pick_folder", "restart_daemon"];
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(tauri_build::AppManifest::new().commands(commands)))
        .expect("tauri build");
}
