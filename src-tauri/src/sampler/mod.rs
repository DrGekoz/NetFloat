//! The sampling thread: owns the cadence and every OS counter read.

mod gpu;
mod net;
mod ping;
mod system;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter};

use crate::config::{Config, ConfigStore};
use crate::history::{Store, Totals};
use crate::model::{Latency, Metrics, Rate, Size, Snapshot};
use crate::themes::{PaletteDto, Registry, BUILTINS};

/// How many palettes ship with the app, for the startup summary.
const BUILTIN_THEME_COUNT: usize = BUILTINS.len();
use crate::units::UnitMode;

/// Default latency probe target, re-exported for the config defaults.
pub const DEFAULT_LATENCY_HOST: &str = ping::DEFAULT_TARGET;
pub const DEFAULT_LATENCY_PORT: u16 = ping::DEFAULT_PORT;

use gpu::GpuSampler;
pub use net::NetSampler;
use system::SystemSampler;

/// Samples kept for the waveform, oldest first.
pub const HISTORY_CAPACITY: usize = 600;
/// How often today's totals are written while running. Quitting also writes them.
const SAVE_EVERY_TICKS: u64 = 15;

/// State shared with the command handlers and the exit hook.
pub struct Shared {
    pub last: Mutex<Option<Snapshot>>,
    pub mode: Mutex<Option<UnitMode>>,
    pub totals: Mutex<Totals>,
    pub store: Store,
    pub settings: ConfigStore,
    pub config: Mutex<Config>,
    pub registry: Registry,
    pub theme: Mutex<PaletteDto>,
    /// Which backdrop the window actually got: `dwm`, `capture` or `off`.
    pub backdrop: Mutex<String>,
    /// Sampling interval in milliseconds; the settings change it live.
    pub cadence_ms: std::sync::atomic::AtomicU64,
    /// The webview's device pixel ratio, reported by the UI. The window's own DPI
    /// says 1.0 on this machine while the layout runs at 1.19.
    pub ui_scale: Mutex<f64>,
    /// A window move waiting to be written to the config, and whether the writer
    /// thread is already awake. Dragging fires Moved many times a second; the
    /// writer waits for a quiet half-second and saves once.
    pub pending_position: Mutex<Option<(i32, i32)>>,
    pub saving_position: std::sync::atomic::AtomicBool,
    /// The open context menu, kept alive while it is on screen.
    pub context_menu: Mutex<Option<tauri::menu::Menu<tauri::Wry>>>,
    /// Moves until this instant are ours (a surface resize), not the user's, so
    /// they must not be written to the config as the remembered position.
    pub ignore_moves_until: Mutex<Option<std::time::Instant>>,
    /// What happened the last time the global shortcut was registered, in words.
    /// A shortcut another app already owns fails quietly at the OS level, so the
    /// only way the user learns about it is if we say so.
    pub hotkey_status: Mutex<String>,
}

impl Shared {
    pub fn new() -> Self {
        let store = Store::new();
        let totals = store.load();
        let settings = ConfigStore::new();
        let config = settings.load();
        let registry = Registry::load();
        let theme = registry.resolve(&config.theme);
        let config_cadence = config.cadence_ms;


        let mode = UnitMode::from_name(&config.units);

        // Say where the settings live and what was loaded, once per launch: this is
        // the first thing to check when the widget behaves unlike its config file.
        eprintln!("netfloat: settings {}", settings.path().display());
        eprintln!(
            "netfloat: {} themes ({} custom), units {}, cadence {}ms",
            BUILTIN_THEME_COUNT + registry.custom_count(),
            registry.custom_count(),
            mode.as_name(),
            config.cadence_ms
        );

        // The registry is the truth for autostart: if it was removed in Task
        // Manager, the toggle should say so rather than repeat the config file.
        let mut config = config;
        let registered = crate::autostart::is_enabled();
        if config.autostart != registered {
            eprintln!(
                "netfloat: autostart {} in the registry, settings said {}",
                if registered { "is" } else { "is not" },
                config.autostart
            );
            config.autostart = registered;
        }

        Self {
            last: Mutex::new(None),
            mode: Mutex::new(Some(mode)),
            totals: Mutex::new(totals),
            store,
            settings,
            config: Mutex::new(config),
            registry,
            theme: Mutex::new(theme),
            backdrop: Mutex::new("capture".to_string()),
            cadence_ms: std::sync::atomic::AtomicU64::new(config_cadence),
            ui_scale: Mutex::new(1.0),
            hotkey_status: Mutex::new("not registered yet".to_string()),
            pending_position: Mutex::new(None),
            saving_position: std::sync::atomic::AtomicBool::new(false),
            context_menu: Mutex::new(None),
            ignore_moves_until: Mutex::new(None),
        }
    }

    /// Resolve, store and persist a theme by name. The UI is told separately.
    pub fn select_theme(&self, name: &str) -> Result<PaletteDto, String> {
        let palette = self.registry.resolve(name);
        if name.trim() != palette.name {
            return Err(format!("no theme named {name:?}"));
        }
        {
            let mut config = self.config.lock().unwrap();
            config.theme = palette.name.clone();
            if let Err(error) = self.settings.save(&config) {
                eprintln!("netfloat: could not save the theme choice: {error}");
            }
        }
        *self.theme.lock().unwrap() = palette.clone();
        Ok(palette)
    }

    pub fn themes(&self) -> Vec<PaletteDto> {
        self.registry.all()
    }

    pub fn unit_mode(&self) -> UnitMode {
        self.mode.lock().unwrap().unwrap_or(UnitMode::Bytes)
    }

    /// Write today's totals now. Called while running and again on exit.
    pub fn flush(&self) {
        let totals = self.totals.lock().unwrap().clone();
        if let Err(error) = self.store.save(&totals) {
            eprintln!(
                "netfloat: could not write today's totals to {}: {error}",
                self.store.path().display()
            );
        }
    }
}

/// Start the sampling thread. It never exits; the process ending is how it stops.
pub fn spawn(app: AppHandle, shared: Arc<Shared>, cadence: Duration) {
    std::thread::Builder::new()
        .name("netfloat-sampler".into())
        .spawn(move || run(app, shared, cadence))
        .expect("failed to spawn the sampler thread");
}

fn run(app: AppHandle, shared: Arc<Shared>, _cadence: Duration) {
    let mut net = NetSampler::new();
    let mut vitals = SystemSampler::new();
    let mut gpu = GpuSampler::new();

    let latency = shared.config.lock().unwrap().clone();
    let latency_state = ping::State::new((latency.latency_host.clone(), latency.latency_port));
    latency_state
        .enabled
        .store(latency.latency_enabled, std::sync::atomic::Ordering::Relaxed);
    ping::spawn(latency_state.clone());
    let mut history: Vec<[f64; 2]> = Vec::with_capacity(HISTORY_CAPACITY);
    let mut peak_down = 0.0_f64;
    let mut peak_up = 0.0_f64;
    let mut seq = 0_u64;
    let mut ticks_since_save = 0_u64;
    let mut previous = Instant::now();

    loop {
        // Re-read every tick: a settings change to the cadence applies on the next
        // sample instead of after a restart.
        let interval = shared
            .cadence_ms
            .load(std::sync::atomic::Ordering::Relaxed)
            .clamp(crate::config::CADENCE_RANGE.0, crate::config::CADENCE_RANGE.1);
        std::thread::sleep(Duration::from_millis(interval));

        // The probe target follows the config too, without restarting its thread.
        if let Ok(config) = shared.config.lock() {
            if let Ok(mut target) = latency_state.target.lock() {
                if target.0 != config.latency_host || target.1 != config.latency_port {
                    *target = (config.latency_host.clone(), config.latency_port);
                }
            }
            latency_state
                .enabled
                .store(config.latency_enabled, std::sync::atomic::Ordering::Relaxed);
        }

        let now = Instant::now();
        let elapsed = now.duration_since(previous).as_secs_f64().max(0.001);
        previous = now;

        let (down, up) = net.poll(elapsed);
        let vitals = vitals.poll(elapsed);
        let gpu_pct = gpu.as_mut().and_then(|sampler| sampler.poll());

        peak_down = peak_down.max(down);
        peak_up = peak_up.max(up);
        let (today_down, today_up) = {
            let mut totals = shared.totals.lock().unwrap();
            if totals.roll_if_stale() {
                // A new day starts at zero, and the fresh file is written at once
                // rather than leaving yesterday's numbers on disk.
                ticks_since_save = SAVE_EVERY_TICKS;
            }
            totals.add(down, up, elapsed);
            (totals.down, totals.up)
        };

        history.push([down, up]);
        if history.len() > HISTORY_CAPACITY {
            history.remove(0);
        }

        let mode = shared.unit_mode();
        seq += 1;
        let snapshot = Snapshot {
            seq,
            down: Rate::new(down, mode),
            up: Rate::new(up, mode),
            peak_down: Rate::new(peak_down, mode),
            peak_up: Rate::new(peak_up, mode),
            today_down: Size::new(today_down, mode),
            today_up: Size::new(today_up, mode),
            metrics: Metrics {
                cpu_pct: vitals.cpu_pct,
                ram_pct: vitals.ram_pct,
                ram_used: Size::new(vitals.ram_used, mode),
                disk_read: Rate::new(vitals.disk_read_bps, mode),
                disk_write: Rate::new(vitals.disk_write_bps, mode),
                gpu_pct: gpu_pct.unwrap_or(0.0),
                gpu_available: gpu.is_some(),
            },
            latency: latency_state.snapshot().map(|(target, ms, health)| Latency {
                target,
                ms,
                health: health.as_str().to_string(),
            }),
            history: history.clone(),
        };

        *shared.last.lock().unwrap() = Some(snapshot.clone());
        let _ = app.emit("netfloat://sample", &snapshot);

        ticks_since_save += 1;
        if ticks_since_save >= SAVE_EVERY_TICKS {
            ticks_since_save = 0;
            shared.flush();
        }
    }
}
