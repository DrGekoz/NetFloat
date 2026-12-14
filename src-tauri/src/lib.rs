//! NetFloat: a breathing network and system widget for the desktop.

mod history;
mod model;
mod sampler;
mod units;

use std::sync::Arc;
use std::time::Duration;

use tauri::{PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindowBuilder};

use model::Snapshot;
use sampler::Shared;

/// Resting size of the widget, in logical pixels.
pub const PILL: (f64, f64) = (208.0, 36.0);
/// Expanded size of the widget, in logical pixels.
pub const CARD: (f64, f64) = (380.0, 156.0);
/// Gap between the widget and the work-area edge on first run.
const MARGIN: i32 = 12;
/// Sampling cadence. Made configurable in the settings ticket.
const CADENCE: Duration = Duration::from_millis(1000);

/// Grow or shrink the widget, keeping its bottom-right corner pinned so the
/// card expands up and to the left and never leaves the screen.
#[tauri::command]
fn set_expanded(window: tauri::WebviewWindow, expanded: bool) -> Result<(), String> {
    let (width, height) = if expanded { CARD } else { PILL };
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

#[tauri::command]
fn quit_app(app: tauri::AppHandle) {
    app.exit(0);
}

pub fn run() {
    let shared = Arc::new(Shared::new());

    let app = tauri::Builder::default()
        .manage(shared.clone())
        .invoke_handler(tauri::generate_handler![
            set_expanded,
            current_snapshot,
            quit_app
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

/// Keep the widget out of Alt-Tab. Tauri's `skip_taskbar` removes the taskbar
/// button through the shell API, but a plain window still appears in the
/// Alt-Tab switcher; the tool-window style is what actually keeps it out.
#[cfg(windows)]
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
