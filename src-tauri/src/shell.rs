//! The parts of the widget that live outside the widget: the tray icon, its menu,
//! and the global shortcut.
//!
//! The tray is what keeps NetFloat reachable once it is hidden — the widget has no
//! taskbar button and is not in Alt-Tab, so without this a hidden widget would be
//! gone until the next login. The tray is also the only place that can offer Quit
//! when the window is not on screen.

use std::sync::Mutex;

use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, Wry};

use crate::autostart;
use crate::config::Config;

/// Tray handles that need updating after they are built.
pub struct Shell {
    pub autostart_item: Mutex<Option<CheckMenuItem<Wry>>>,
}

impl Shell {
    pub fn new() -> Self {
        Self {
            autostart_item: Mutex::new(None),
        }
    }
}

/// Show the widget if hidden, hide it if visible. Never focuses it: the widget is a
/// readout, and stealing the keyboard mid-sentence is worse than a second click.
pub fn toggle_visibility(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    match window.is_visible() {
        Ok(true) => {
            let _ = window.hide();
        }
        _ => {
            let _ = window.show();
        }
    }
}

fn show_and(app: &AppHandle, event: &str) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.emit(event, ());
    }
}

/// Build the tray icon and its menu.
pub fn build_tray(app: &tauri::App, config: &Config) -> tauri::Result<()> {
    let toggle = MenuItem::with_id(app, "toggle", "Show / Hide", true, None::<&str>)?;
    let settings = MenuItem::with_id(app, "settings", "Settings", true, None::<&str>)?;
    let autostart_item = CheckMenuItem::with_id(
        app,
        "autostart",
        "Launch on login",
        true,
        config.autostart,
        None::<&str>,
    )?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;

    let menu = Menu::with_items(
        app,
        &[
            &toggle,
            &PredefinedMenuItem::separator(app)?,
            &settings,
            &PredefinedMenuItem::separator(app)?,
            &autostart_item,
            &PredefinedMenuItem::separator(app)?,
            &quit,
        ],
    )?;

    if let Some(icon) = app.default_window_icon().cloned() {
        TrayIconBuilder::with_id("netfloat-tray")
            .icon(icon)
            .tooltip("NetFloat")
            .menu(&menu)
            // Left click toggles the widget; the menu is the right click's job.
            .show_menu_on_left_click(false)
            .on_menu_event(|app, event| match event.id().as_ref() {
                "toggle" => toggle_visibility(app),
                "settings" => show_and(app, "netfloat://open-settings"),
                "ports" => show_and(app, "netfloat://open-ports"),
                "autostart" => toggle_autostart(app),
                "quit" => app.exit(0),
                _ => {}
            })
            .on_tray_icon_event(|tray, event| {
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = event
                {
                    toggle_visibility(tray.app_handle());
                }
            })
            .build(app)?;
    } else {
        eprintln!("netfloat: no window icon, so no tray icon");
    }

    // Keep the check item so the autostart toggle can reflect reality afterwards.
    if let Some(shell) = app.try_state::<Shell>() {
        *shell.autostart_item.lock().unwrap() = Some(autostart_item);
    }

    Ok(())
}

/// The right-click menu for the widget itself.
///
/// Rebuilt on every open because two of its entries describe the current state:
/// whether the card is pinned, and which unit system is in force. Entries for
/// Ports, Processes and Elevate join it with those features rather than sitting
/// there doing nothing.
pub fn context_menu(app: &AppHandle, pinned: bool, bit_units: bool) -> tauri::Result<Menu<Wry>> {
    let themes = MenuItem::with_id(app, "ctx-themes", "Themes", true, None::<&str>)?;
    let units = CheckMenuItem::with_id(app, "ctx-units", "Units in bits", true, bit_units, None::<&str>)?;
    let settings = MenuItem::with_id(app, "ctx-settings", "Settings", true, None::<&str>)?;
    let pin = MenuItem::with_id(
        app,
        "ctx-pin",
        if pinned { "Unpin" } else { "Pin" },
        true,
        None::<&str>,
    )?;
    let hide = MenuItem::with_id(app, "ctx-hide", "Hide", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "ctx-quit", "Quit", true, None::<&str>)?;

    Menu::with_items(
        app,
        &[
            &themes,
            &units,
            &settings,
            &PredefinedMenuItem::separator(app)?,
            &pin,
            &PredefinedMenuItem::separator(app)?,
            &hide,
            &quit,
        ],
    )
}

/// Flip autostart from the tray and keep the check mark and the settings file in
/// step with the registry, which is the thing that actually decides it.
pub fn toggle_autostart(app: &AppHandle) {
    let Some(shared) = app.try_state::<std::sync::Arc<crate::sampler::Shared>>() else {
        return;
    };
    let current = shared.config.lock().unwrap().autostart;
    let wanted = !current;
    match autostart::set(wanted) {
        Ok(()) => {
            let registered = autostart::is_enabled();
            {
                let mut config = shared.config.lock().unwrap();
                config.autostart = registered;
                let _ = shared.settings.save(&config);
            }
            if let Some(shell) = app.try_state::<Shell>() {
                if let Some(item) = shell.autostart_item.lock().unwrap().as_ref() {
                    let _ = item.set_checked(registered);
                }
            }
            eprintln!(
                "netfloat: autostart is now {}",
                if registered { "on" } else { "off" }
            );
        }
        Err(error) => {
            eprintln!("netfloat: could not change autostart: {error}");
        }
    }
}
