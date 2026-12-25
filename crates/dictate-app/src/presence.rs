// SPDX-License-Identifier: AGPL-3.0-only
use std::sync::Mutex;

use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager, Wry};

const ICON: &[u8] = include_bytes!("../../../assets/icons/dictate-32.png");

pub struct AutostartItem(Mutex<Option<CheckMenuItem<Wry>>>);

pub fn install(app: &AppHandle) -> tauri::Result<()> {
    let home = MenuItem::with_id(app, "home", "Open Murmur window", true, None::<&str>)?;
    let island = MenuItem::with_id(app, "island", "Open island", true, None::<&str>)?;
    let companion = MenuItem::with_id(app, "companion", "Start Murmur", true, None::<&str>)?;
    let stop = MenuItem::with_id(app, "stop", "Stop Murmur", true, None::<&str>)?;
    let copy = MenuItem::with_id(app, "copy", "Copy last dictation", true, None::<&str>)?;
    let undo = MenuItem::with_id(app, "undo", "Undo last dictation", true, None::<&str>)?;
    let settings = MenuItem::with_id(app, "settings", "Settings", true, None::<&str>)?;
    let autostart = CheckMenuItem::with_id(
        app,
        "autostart",
        "Start at login",
        true,
        dictate_core::autostart::entry().is_some(),
        None::<&str>,
    )?;
    let quit = MenuItem::with_id(app, "quit", "Quit Murmur", true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &home,
            &island,
            &companion,
            &stop,
            &PredefinedMenuItem::separator(app)?,
            &copy,
            &undo,
            &PredefinedMenuItem::separator(app)?,
            &settings,
            &autostart,
            &PredefinedMenuItem::separator(app)?,
            &quit,
        ],
    )?;

    app.manage(AutostartItem(Mutex::new(Some(autostart))));

    let icon = tauri::image::Image::from_bytes(ICON)?;
    TrayIconBuilder::with_id("presence")
        .icon(icon)
        .tooltip("Murmur")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "home" => focus_hub(app, Some("home")),
            "island" => crate::island::show(app),
            "companion" => crate::companion::listen(app, "center"),
            "stop" => crate::companion::stop(app),
            "copy" => crate::island::copy_recovery(app),
            "undo" => crate::undo_last(app),
            "settings" => focus_hub(app, Some("settings")),
            "autostart" => toggle_autostart(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .build(app)?;
    Ok(())
}

fn toggle_autostart(app: &AppHandle) {
    let outcome = if dictate_core::autostart::entry().is_some() {
        dictate_core::autostart::disable()
    } else {
        std::env::current_exe()
            .map_err(|error| error.to_string())
            .map(|exe| format!("{} --hidden", dictate_core::autostart::quote(&exe)))
            .and_then(|command| dictate_core::autostart::enable(&command))
    };
    if let Err(error) = outcome {
        crate::note(&format!("start at login: {error}"));
    }
    let now_on = dictate_core::autostart::entry().is_some();
    if let Some(state) = app.try_state::<AutostartItem>() {
        if let Ok(slot) = state.0.lock() {
            if let Some(item) = slot.as_ref() {
                let _ = item.set_checked(now_on);
            }
        }
    }
}

pub fn focus_hub(app: &AppHandle, section: Option<&str>) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let _ = window.show();
    let _ = window.unminimize();
    let _ = window.set_focus();
    if let Some(section) = section {
        if let Ok(mut url) = window.url() {
            url.set_fragment(Some(section));
            let _ = window.navigate(url);
        }
    }
}
