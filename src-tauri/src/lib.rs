//! NetFloat: a breathing network and system widget for the desktop.

mod autostart;
mod config;
mod shell;
mod frost;
mod history;
mod model;
mod sampler;
mod themes;
mod units;

use std::sync::Arc;
use std::time::Duration;

use tauri::{Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindowBuilder};

use model::Snapshot;
use sampler::Shared;
use themes::PaletteDto;

/// Resting size of the widget, in logical pixels.
pub const PILL: (f64, f64) = (208.0, 36.0);
/// Expanded size of the widget, in logical pixels.
pub const CARD: (f64, f64) = (380.0, 184.0);
/// Size while the theme picker is open: the card plus a scrolling palette list.
pub const PICKER: (f64, f64) = (380.0, 296.0);
/// Size of the settings surface.
pub const SETTINGS: (f64, f64) = (380.0, 300.0);
/// Gap between the widget and the work-area edge on first run.
const MARGIN: i32 = 12;
/// Sampling cadence. Made configurable in the settings ticket.
const CADENCE: Duration = Duration::from_millis(1000);

/// The window's real DPI scale.
///
/// `scale_factor()` reported 1.0 on a 119% display while the webview rendered at
/// 1.19, which sized every surface to 84% of its design and pushed the last row
/// out of the card. `GetDpiForWindow` is the authority the webview itself uses.
#[cfg(windows)]
fn dpi_scale(window: &tauri::WebviewWindow) -> f64 {
    use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;

    if let Ok(handle) = window.hwnd() {
        let dpi = unsafe { GetDpiForWindow(handle.0 as *mut core::ffi::c_void) };
        if dpi > 0 {
            return f64::from(dpi) / 96.0;
        }
    }
    1.0
}

#[cfg(not(windows))]
fn dpi_scale(window: &tauri::WebviewWindow) -> f64 {
    window.scale_factor().unwrap_or(1.0)
}

/// Grow or shrink the widget to a named surface, keeping its bottom-right corner
/// pinned so it expands up and to the left and never leaves the screen.
#[tauri::command]
fn set_surface(
    window: tauri::WebviewWindow,
    surface: String,
    state: tauri::State<'_, Arc<Shared>>,
) -> Result<(), String> {
    eprintln!("netfloat: surface -> {surface}");
    let (width, height) = match surface.as_str() {
        "rest" => PILL,
        "picker" => PICKER,
        "settings" => SETTINGS,
        _ => CARD,
    };
    // Prefer the ratio the webview is actually laying out with.
    let reported = *state.ui_scale.lock().unwrap();
    let scale = if reported > 0.5 { reported } else { dpi_scale(&window) };
    let current_size = window.outer_size().map_err(|e| e.to_string())?;
    let current_pos = window.outer_position().map_err(|e| e.to_string())?;

    let target_w = (width * scale).round() as i32;
    let target_h = (height * scale).round() as i32;
    let x = current_pos.x + current_size.width as i32 - target_w;
    let y = current_pos.y + current_size.height as i32 - target_h;

    window
        .set_size(PhysicalSize::new(target_w as u32, target_h as u32))
        .map_err(|e| e.to_string())?;
    window
        .set_position(PhysicalPosition::new(x, y))
        .map_err(|e| e.to_string())?;
    // Our own resize is about to produce Moved events; they are not drags and must
    // not overwrite the remembered position.
    *state.ignore_moves_until.lock().unwrap() =
        Some(std::time::Instant::now() + Duration::from_millis(600));
    Ok(())
}

/// The most recent sample, so a freshly opened UI has something to draw.
#[tauri::command]
fn current_snapshot(state: tauri::State<'_, Arc<Shared>>) -> Option<Snapshot> {
    state.last.lock().unwrap().clone()
}

/// Every built-in palette, plus any custom TOML themes in the profile.
#[tauri::command]
fn themes_list(state: tauri::State<'_, Arc<Shared>>) -> Vec<PaletteDto> {
    state.themes()
}

/// The palette in force right now, resolved and ready to apply as CSS.
#[tauri::command]
fn active_theme(state: tauri::State<'_, Arc<Shared>>) -> PaletteDto {
    state.theme.lock().unwrap().clone()
}

/// Switch themes. Persisted immediately, and the UI is told through an event so
/// every surface repaints at once rather than on the next snapshot.
#[tauri::command]
fn set_theme(
    name: String,
    state: tauri::State<'_, Arc<Shared>>,
    app: tauri::AppHandle,
) -> Result<PaletteDto, String> {
    let palette = state.select_theme(&name)?;
    let _ = tauri::Emitter::emit(&app, "netfloat://theme", &palette);
    Ok(palette)
}

/// The settings as they stand, for the settings surface.
#[tauri::command]
fn config_get(state: tauri::State<'_, Arc<Shared>>) -> config::Config {
    state.config.lock().unwrap().clone()
}

/// Apply a partial settings patch: merge, clamp, persist, and make it live.
///
/// Every option except autostart takes effect immediately. Autostart is written to
/// the registry now and used the next time Windows starts, which is the whole
/// meaning of the setting.
#[tauri::command]
fn config_set(
    patch: serde_json::Value,
    state: tauri::State<'_, Arc<Shared>>,
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
) -> Result<config::Config, String> {
    let previous = state.config.lock().unwrap().clone();
    let mut config = previous.clone();

    if let Some(object) = patch.as_object() {
        for (key, value) in object {
            match key.as_str() {
                "theme" => {
                    if let Some(text) = value.as_str() {
                        config.theme = text.to_string();
                    }
                }
                "units" => {
                    if let Some(text) = value.as_str() {
                        config.units = text.to_string();
                    }
                }
                "cadence_ms" => {
                    if let Some(number) = value.as_u64() {
                        config.cadence_ms = number;
                    }
                }
                "opacity" => {
                    if let Some(number) = value.as_f64() {
                        config.opacity = number;
                    }
                }
                "monitor" => {
                    if let Some(number) = value.as_u64() {
                        config.monitor = number as usize;
                    }
                }
                "latency_host" => {
                    if let Some(text) = value.as_str() {
                        config.latency_host = text.to_string();
                    }
                }
                "latency_port" => {
                    if let Some(number) = value.as_u64() {
                        config.latency_port = number as u16;
                    }
                }
                "latency_enabled" => {
                    if let Some(flag) = value.as_bool() {
                        config.latency_enabled = flag;
                    }
                }
                "autostart" => {
                    if let Some(flag) = value.as_bool() {
                        config.autostart = flag;
                    }
                }
                "reduced_motion" => {
                    if let Some(flag) = value.as_bool() {
                        config.reduced_motion = flag;
                    }
                }
                "hotkey" => {
                    if let Some(text) = value.as_str() {
                        config.hotkey = text.to_string();
                    }
                }
                "show_pcm" => {
                    if let Some(flag) = value.as_bool() {
                        config.show_pcm = flag;
                    }
                }
                _ => {}
            }
        }
    }

    let notes = config.clamp();
    for note in &notes {
        eprintln!("netfloat: {note}");
    }

    // The one setting that reaches outside the app.
    if config.autostart != previous.autostart {
        autostart::set(config.autostart)?;
    }

    // A theme name that does not exist resolves to the default, and the name in the
    // file is corrected to match reality rather than left pointing at nothing.
    let resolved = state.registry.resolve(&config.theme);
    config.theme = resolved.name.clone();

    state.settings.save(&config).map_err(|error| error.to_string())?;
    *state.mode.lock().unwrap() = Some(units::UnitMode::from_name(&config.units));
    state
        .cadence_ms
        .store(config.cadence_ms, std::sync::atomic::Ordering::Relaxed);

    if config.monitor != previous.monitor {
        park_bottom_right(&window, config.monitor);
    }
    if config.theme != previous.theme {
        *state.theme.lock().unwrap() = resolved;
    }
    if config.hotkey != previous.hotkey {
        apply_hotkey(&app, &config.hotkey);
    }

    *state.config.lock().unwrap() = config.clone();
    let _ = tauri::Emitter::emit(&app, "netfloat://config", &config);
    Ok(config)
}

/// The webview's device pixel ratio. Sent once at startup and whenever it
/// changes, because it is the only figure that matches what CSS is laid out in.
#[tauri::command]
fn set_ui_scale(scale: f64, state: tauri::State<'_, Arc<Shared>>) {
    if scale.is_finite() && scale >= 0.5 && scale <= 4.0 {
        *state.ui_scale.lock().unwrap() = scale;
    }
}

/// One line to stderr from the UI, for harness runs. Only used when
/// `NETFLOAT_DEBUG_LAYOUT` is set, so a normal launch stays quiet.
#[tauri::command]
fn debug_note(text: String) {
    eprintln!("netfloat: ui {text}");
}

/// Whether the UI should report its layout.
#[tauri::command]
fn debug_layout_enabled() -> bool {
    std::env::var_os("NETFLOAT_DEBUG_LAYOUT").is_some()
}

/// How many monitors the settings can offer.
#[tauri::command]
fn monitor_count(window: tauri::WebviewWindow) -> usize {
    window
        .available_monitors()
        .map(|monitors| monitors.len())
        .unwrap_or(1)
}

#[tauri::command]
fn quit_app(app: tauri::AppHandle) {
    app.exit(0);
}

/// Register the global shortcut and record, in words, whether it took.
///
/// `register` fails when another app already owns the combination, and a silent
/// failure here means a key that simply does nothing — so the outcome is stored
/// where the settings surface can show it.
fn apply_hotkey(app: &tauri::AppHandle, accelerator: &str) {
    use tauri_plugin_global_shortcut::GlobalShortcutExt;

    let manager = app.global_shortcut();
    let _ = manager.unregister_all();

    let status = match accelerator.parse::<tauri_plugin_global_shortcut::Shortcut>() {
        Ok(shortcut) => match manager.register(shortcut) {
            Ok(()) => format!("{accelerator} is active"),
            Err(error) => {
                eprintln!("netfloat: hotkey {accelerator} refused: {error}");
                format!("{accelerator} is unavailable ({error})")
            }
        },
        Err(error) => {
            eprintln!("netfloat: hotkey {accelerator} is not a valid shortcut: {error}");
            format!("{accelerator} is not a valid shortcut")
        }
    };

    if let Some(shared) = app.try_state::<Arc<Shared>>() {
        *shared.hotkey_status.lock().unwrap() = status;
    }
}

/// What happened to the hotkey, for the settings surface.
#[tauri::command]
fn hotkey_status(state: tauri::State<'_, Arc<Shared>>) -> String {
    state.hotkey_status.lock().unwrap().clone()
}

pub fn run() {
    let shared = Arc::new(Shared::new());

    let app = tauri::Builder::default()
        .manage(shared.clone())
        .manage(shell::Shell::new())
        .on_menu_event(|app, event| match event.id().as_ref() {
            // The right-click menu. The tray entries are handled on the tray
            // itself, so these ids are prefixed.
            "ctx-themes" => {
                let _ = tauri::Emitter::emit(app, "netfloat://open-picker", ());
            }
            "ctx-settings" => {
                let _ = tauri::Emitter::emit(app, "netfloat://open-settings", ());
            }
            "ctx-pin" => {
                let _ = tauri::Emitter::emit(app, "netfloat://toggle-pin", ());
            }
            "ctx-hide" => {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.hide();
                }
            }
            "ctx-quit" => app.exit(0),
            "ctx-units" => {
                if let Some(shared) = app.try_state::<Arc<Shared>>() {
                    let config = {
                        let mut config = shared.config.lock().unwrap();
                        config.units = if config.units == "bits" { "bytes" } else { "bits" }.into();
                        let _ = shared.settings.save(&config);
                        config.clone()
                    };
                    *shared.mode.lock().unwrap() = Some(units::UnitMode::from_name(&config.units));
                    let _ = tauri::Emitter::emit(app, "netfloat://config", &config);
                }
            }
            _ => {}
        })
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _shortcut, event| {
                    if event.state() == tauri_plugin_global_shortcut::ShortcutState::Pressed {
                        shell::toggle_visibility(app);
                    }
                })
                .build(),
        )
        .invoke_handler(tauri::generate_handler![
            set_surface,
            current_snapshot,
            quit_app,
            themes_list,
            active_theme,
            set_theme,
            frost_backdrop,
            config_get,
            config_set,
            monitor_count,
            debug_note,
            debug_layout_enabled,
            begin_drag,
            context_menu,
            apply_saved_position,
            left_button_down,
            set_ui_scale,
            hotkey_status
        ])
        .setup(move |app| {
            let window = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                .title("NetFloat")
                .inner_size(PILL.0, PILL.1)
                .transparent(true)
                .decorations(false)
                .always_on_top(true)
                .skip_taskbar(true)
                .resizable(false)
                .shadow(false)
                .focused(false)
                .build()?;

            // A remembered position wins, as long as a monitor still covers it.
            if let Some((x, y)) = restore_position(&window, &shared) {
                let _ = window.set_position(PhysicalPosition::new(x, y));
            } else {
                let start_monitor = shared.config.lock().unwrap().monitor;
                park_bottom_right(&window, start_monitor);
            }
            hide_from_alt_tab(&window);

            // Remember where it was dragged, debounced.
            let move_shared = shared.clone();
            let move_window = window.clone();
            window.on_window_event(move |event| {
                if let tauri::WindowEvent::Moved(position) = event {
                    let (width, height) = move_window
                        .inner_size()
                        .map(|size| (size.width as i32, size.height as i32))
                        .unwrap_or((0, 0));
                    record_move(move_shared.clone(), position.x, position.y, width, height);
                }
            });

            // Backdrop: ask DWM in the order that works, and fall back to
            // capturing the desktop ourselves when it refuses to blur. The switch
            // exists so the probe can compare routes from one build.
            let requested = std::env::var("NETFLOAT_BACKDROP").unwrap_or_default();
            let applied = match requested.as_str() {
                "off" => "off",
                "capture" => "capture",
                "dwm" => {
                    if frost::dwm_acrylic(&window) {
                        "dwm"
                    } else {
                        "capture"
                    }
                }
                // Default: capture and blur ourselves. DWM was measured opaque on
                // this build even with the reference ordering (accent reset,
                // immersive dark, caption colour), so it is opt-in only.
                _ => "capture",
            };
            eprintln!("netfloat: backdrop = {applied}");
            *shared.backdrop.lock().unwrap() = applied.to_string();

            // Tray, then the shortcut: both need the window to exist, and the
            // tray menu reads the saved autostart state rather than guessing.
            {
                let config = shared.config.lock().unwrap().clone();
                if let Err(error) = shell::build_tray(app, &config) {
                    eprintln!("netfloat: no tray icon: {error}");
                }
                apply_hotkey(app.handle(), &config.hotkey);
            }

            sampler::spawn(app.handle().clone(), shared.clone(), CADENCE);
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building NetFloat");

    app.run(|handle, event| {
        // Last chance to write today's totals: quitting must never lose the day.
        if matches!(event, tauri::RunEvent::Exit) {
            use tauri::Manager;
            handle.state::<Arc<Shared>>().flush();
        }
    });
}

/// The blurred backdrop behind the card, as a PNG data URL.
///
/// Windows' own backdrop is not usable on this build (see `frost`), so the UI is
/// handed a capture of the desktop around the widget, already smoothed. The card
/// and the pill share one image: it is captured for the card-sized area pinned to
/// the window's bottom-right corner, which contains the pill.
#[tauri::command]
fn frost_backdrop(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, Arc<Shared>>,
) -> Result<Option<String>, String> {
    // When DWM is drawing the backdrop (or the effect is off) the UI must not
    // paint a capture over it.
    if state.backdrop.lock().unwrap().as_str() != "capture" {
        return Ok(None);
    }
    let scale = dpi_scale(&window);
    let position = window.outer_position().map_err(|error| error.to_string())?;
    let size = window.outer_size().map_err(|error| error.to_string())?;

    let card_w = (CARD.0 * scale).round() as i32;
    let card_h = (CARD.1 * scale).round() as i32;
    let right = position.x + size.width as i32;
    let bottom = position.y + size.height as i32;

    // The image always covers the card, whichever surface the window is now. The
    // window is masked by that same rectangle rather than by its live rect: the
    // window never leaves the card area, its reported position lags a frame behind
    // a resize (which leaked our own surface into the capture), and the masked
    // region is occluded anyway — it is refilled from the ring around it.
    let area = frost::Rect {
        x: right - card_w,
        y: bottom - card_h,
        width: card_w,
        height: card_h,
    };
    let hole = area;

    let frame = frost::capture(area, hole)?;
    let url = frame.to_data_url()?;
    eprintln!("netfloat: frost {}x{} -> {} bytes", frame.width, frame.height, url.len());
    Ok(Some(url))
}


/// Keep the widget out of Alt-Tab. Tauri's `skip_taskbar` removes the taskbar
/// button through the shell API, but a plain window still appears in the
/// Alt-Tab switcher; the tool-window style is what actually keeps it out.
fn hide_from_alt_tab(window: &tauri::WebviewWindow) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, SetWindowLongPtrW, GWL_EXSTYLE, WS_EX_TOOLWINDOW,
    };

    if let Ok(handle) = window.hwnd() {
        let hwnd = handle.0 as *mut core::ffi::c_void;
        unsafe {
            let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style | WS_EX_TOOLWINDOW as isize);
        }
    }
}

#[cfg(not(windows))]
fn hide_from_alt_tab(_window: &tauri::WebviewWindow) {}

/// A position saved by dragging, if a monitor still covers it.
///
/// Checking the overlap matters: a monitor can be unplugged between sessions, and
/// a remembered position on it would put the widget somewhere invisible. Forty
/// pixels of overlap is enough to grab.
fn restore_position(window: &tauri::WebviewWindow, shared: &Arc<Shared>) -> Option<(i32, i32)> {
    let (x, y) = {
        let config = shared.config.lock().unwrap();
        (config.x?, config.y?)
    };

    if let Ok(monitors) = window.available_monitors() {
        for monitor in monitors.iter() {
            let origin = monitor.position();
            let size = monitor.size();
            let overlaps_x = x + 40 > origin.x && x < origin.x + size.width as i32 - 40;
            let overlaps_y = y + 20 > origin.y && y < origin.y + size.height as i32 - 20;
            if overlaps_x && overlaps_y {
                return Some((x, y));
            }
        }
    }

    eprintln!("netfloat: saved position {x},{y} is not on any connected monitor, parking instead");
    None
}

/// Remember a moved window. Every drag fires this many times a second, so the
/// write happens once the widget has been still for half a second.
fn record_move(shared: Arc<Shared>, x: i32, y: i32, width: i32, height: i32) {
    // A surface resize moves the window too, and that is not a position to keep.
    if let Some(until) = *shared.ignore_moves_until.lock().unwrap() {
        if std::time::Instant::now() < until {
            return;
        }
    }
    // Save where the *pill* will sit, not where this surface happens to sit: the
    // window keeps its bottom-right corner fixed when it grows, so the corner is
    // the corner whatever surface the drag happened in.
    let scale = {
        let reported = *shared.ui_scale.lock().unwrap();
        if reported > 0.5 {
            reported
        } else {
            1.0
        }
    };
    let pill_w = (PILL.0 * scale).round() as i32;
    let pill_h = (PILL.1 * scale).round() as i32;
    let pill_x = x + width - pill_w;
    let pill_y = y + height - pill_h;
    *shared.pending_position.lock().unwrap() = Some((pill_x, pill_y));
    if shared
        .saving_position
        .swap(true, std::sync::atomic::Ordering::SeqCst)
    {
        return;
    }

    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_millis(500));
        let pending = shared.pending_position.lock().unwrap().take();
        if let Some((x, y)) = pending {
            {
                let mut config = shared.config.lock().unwrap();
                config.x = Some(x);
                config.y = Some(y);
                let _ = shared.settings.save(&config);
            }
            continue;
        }
        shared
            .saving_position
            .store(false, std::sync::atomic::Ordering::SeqCst);
        return;
    });
}

/// Begin a window drag. The UI calls this once the pointer has actually moved, so
/// a click that stays still is still a click.
#[tauri::command]
fn begin_drag(window: tauri::WebviewWindow) -> Result<(), String> {
    let result = window.start_dragging().map_err(|error| error.to_string());
    eprintln!("netfloat: begin_drag -> {result:?}");
    result
}

/// Whether the left mouse button is down right now.
///
/// A started window drag is handed to the OS, which takes the mouse: the page
/// sees no pointerup when the drag ends. Polling the button is how the UI learns
/// that the drag is over and the hover state machine can take the widget back.
#[tauri::command]
fn left_button_down() -> bool {
    #[cfg(windows)]
    unsafe {
        (windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(0x01) as u16 & 0x8000) != 0
    }
    #[cfg(not(windows))]
    false
}

/// Put the window back where the user left it.
///
/// Called by the UI once the first surface resize has settled: correcting the
/// window size anchors the bottom-right corner, which shifts the top-left by the
/// size difference and would undo the restored position.
#[tauri::command]
fn apply_saved_position(window: tauri::WebviewWindow, state: tauri::State<'_, Arc<Shared>>) -> bool {
    match restore_position(&window, &state) {
        Some((x, y)) => {
            let _ = window.set_position(PhysicalPosition::new(x, y));
            true
        }
        None => false,
    }
}

/// Pop the widget's right-click menu.
#[tauri::command]
fn context_menu(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, Arc<Shared>>,
    pinned: bool,
) -> Result<(), String> {
    let bits = state.config.lock().unwrap().units == "bits";
    let menu = shell::context_menu(window.app_handle(), pinned, bits).map_err(|e| e.to_string())?;
    window.popup_menu(&menu).map_err(|error| error.to_string())?;
    // Keep the native menu alive until the next one replaces it; dropping it while
    // it is still on screen tears the popup down.
    *state.context_menu.lock().unwrap() = Some(menu);
    Ok(())
}

/// Put the widget bottom-right of the chosen monitor's work area.
fn park_bottom_right(window: &tauri::WebviewWindow, monitor: usize) {
    // A monitor index the user picked in a config file or a settings panel may no
    // longer exist; fall back rather than parking somewhere random.
    if monitor > 0 {
        if let Ok(monitors) = window.available_monitors() {
            if let Some(target) = monitors.get(monitor) {
                let scale = dpi_scale(window);
                let size = target.size();
                let position = target.position();
                let target_w = (PILL.0 * scale).round() as i32;
                let target_h = (PILL.1 * scale).round() as i32;
                let x = position.x + size.width as i32 - target_w - MARGIN;
                let y = position.y + size.height as i32 - target_h - MARGIN;
                let _ = window.set_position(PhysicalPosition::new(x, y));
                return;
            }
            eprintln!("netfloat: no monitor {monitor}, parking on the primary");
        }
    }
    park_bottom_right_primary(window);
}

/// Put the widget bottom-right of the primary monitor's work area.
fn park_bottom_right_primary(window: &tauri::WebviewWindow) {
    let scale = dpi_scale(window);
    let target_w = (PILL.0 * scale).round() as i32;
    let target_h = (PILL.1 * scale).round() as i32;

    if let Some((x, y, w, h)) = work_area() {
        let x = x + w - target_w - MARGIN;
        let y = y + h - target_h - MARGIN;
        let _ = window.set_position(PhysicalPosition::new(x, y));
        return;
    }

    if let Ok(Some(monitor)) = window.primary_monitor() {
        let size = monitor.size();
        let position = monitor.position();
        let x = position.x + size.width as i32 - target_w - MARGIN;
        let y = position.y + size.height as i32 - target_h - MARGIN;
        let _ = window.set_position(PhysicalPosition::new(x, y));
    }
}

/// The primary monitor's work area (everything but the taskbar), in physical pixels.
#[cfg(windows)]
fn work_area() -> Option<(i32, i32, i32, i32)> {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETWORKAREA};

    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    let ok = unsafe {
        SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut rect as *mut RECT as *mut _, 0)
    };
    if ok == 0 {
        None
    } else {
        Some((
            rect.left,
            rect.top,
            rect.right - rect.left,
            rect.bottom - rect.top,
        ))
    }
}

#[cfg(not(windows))]
fn work_area() -> Option<(i32, i32, i32, i32)> {
    None
}
