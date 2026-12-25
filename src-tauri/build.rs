fn main() {
    // Each window gets only the commands its capability names.
    let commands = tauri_build::AppManifest::new().commands(&["call", "subscribe", "start_drag", "overlay"]);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(commands)).expect("build the app's resources");
}
