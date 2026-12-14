//! NetFloat: a breathing network and system widget for the desktop.

mod config;
mod frost;
mod history;
mod model;
mod sampler;
mod themes;
mod units;

use std::sync::Arc;
use std::time::Duration;

use tauri::{PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindowBuilder};

use model::Snapshot;
use sampler::Shared;
use themes::PaletteDto;

/// Resting size of the widget, in logical pixels.
pub const PILL: (f64, f64) = (208.0, 36.0);
/// Expanded size of the widget, in logical pixels.
pub const CARD: (f64, f64) = (380.0, 184.0);
/// Size while the theme picker is open: the card plus a scrolling palette list.
pub const PICKER: (f64, f64) = (380.0, 296.0);
/// Gap between the widget and the work-area edge on first run.
const MARGIN: i32 = 12;
/// Sampling cadence. Made configurable in the settings ticket.
const CADENCE: Duration = Duration::from_millis(1000);

/// Grow or shrink the widget to a named surface, keeping its bottom-right corner
/// pinned so it expands up and to the left and never leaves the screen.
#[tauri::command]
fn set_surface(window: tauri::WebviewWindow, surface: String) -> Result<(), String> {
    let (width, height) = match surface.as_str() {
        "rest" => PILL,
        "picker" => PICKER,
        _ => CARD,
    };
    let scale = window.scale_factor().map_err(|e| e.to_string())?;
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

#[tauri::command]
fn quit_app(app: tauri::AppHandle) {
    app.exit(0);
}

pub fn run() {
    let shared = Arc::new(Shared::new());

    let app = tauri::Builder::default()
        .manage(shared.clone())
        .invoke_handler(tauri::generate_handler![
            set_surface,
            current_snapshot,
            quit_app,
            themes_list,
            active_theme,
            set_theme,
            frost_backdrop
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

            park_bottom_right(&window);
            hide_from_alt_tab(&window);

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
    let scale = window.scale_factor().map_err(|error| error.to_string())?;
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

/// Put the widget bottom-right of the primary monitor's work area.
fn park_bottom_right(window: &tauri::WebviewWindow) {
    let scale = window.scale_factor().unwrap_or(1.0);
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
