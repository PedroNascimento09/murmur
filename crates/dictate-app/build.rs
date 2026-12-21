// SPDX-License-Identifier: AGPL-3.0-only
fn main() -> Result<(), Box<dyn std::error::Error>> {
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "retry_engine",
            "show_island",
            "show_companion",
            "hide_companion",
            "companion_size",
            "hide_island",
            "open_settings",
            "overlay_show",
            "overlay_clear",
            "overlay_ready",
            "island_focus",
            "open_folder",
            "play_tone",
            "companion_visible",
            "surface_hit",
        ]),
    ))?;
    Ok(())
}
