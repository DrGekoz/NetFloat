//! The one settings file: `%APPDATA%\NetFloat\config.toml`.
//!
//! Hand-editable and read on launch. Written atomically. A config that will not
//! parse is replaced with defaults rather than keeping the widget from opening, an
//! unknown value falls back at the point of use, and a value that *is* readable but
//! out of range is clamped with a message — a settings file should never be able to
//! make the app refuse to start.

use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::history::{data_dir, write_atomic};
use crate::themes::DEFAULT_THEME;

/// Bounds every value is held to, so the UI can rely on them.
pub const CADENCE_RANGE: (u64, u64) = (250, 5000);
pub const OPACITY_RANGE: (f64, f64) = (0.25, 1.0);
pub const DEFAULT_HOTKEY: &str = "Ctrl+Alt+F";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Theme name, built-in or custom. Unknown names resolve to the default.
    pub theme: String,
    /// `bytes` or `bits` for every rate and size on the card.
    pub units: String,
    /// Sampling interval in milliseconds, 250..=5000.
    pub cadence_ms: u64,
    /// Glass opacity, 0.25..=1.0, applied on top of whatever the theme says.
    pub opacity: f64,
    /// Which monitor to park on: 0 is the primary.
    pub monitor: usize,
    /// Probe target host for the latency chip.
    pub latency_host: String,
    pub latency_port: u16,
    /// Whether the latency probe runs at all.
    pub latency_enabled: bool,
    /// Register the exe to start with Windows.
    pub autostart: bool,
    /// Skip the animated interpolation and the frost refresh churn.
    pub reduced_motion: bool,
    /// Global shortcut that shows/hides the widget, e.g. `Ctrl+Alt+N`.
    pub hotkey: String,
    /// Show the PCM outline behind the event log rather than nothing at all.
    pub show_pcm: bool,
    /// Where the widget was last dragged to, in physical pixels. Absent means it
    /// has never been moved, so it should park bottom-right as usual.
    pub x: Option<i32>,
    pub y: Option<i32>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            theme: DEFAULT_THEME.to_string(),
            units: "bytes".to_string(),
            cadence_ms: 1000,
            opacity: 0.58,
            monitor: 0,
            latency_host: crate::sampler::DEFAULT_LATENCY_HOST.to_string(),
            latency_port: crate::sampler::DEFAULT_LATENCY_PORT,
            latency_enabled: true,
            autostart: false,
            reduced_motion: false,
            hotkey: DEFAULT_HOTKEY.to_string(),
            show_pcm: true,
            x: None,
            y: None,
        }
    }
}

impl Config {
    /// Hold every value inside its range, describing what had to move. Called on
    /// load and on every write, so an edited file cannot smuggle in a cadence of
    /// zero (a spin loop) or an opacity that hides the widget.
    pub fn clamp(&mut self) -> Vec<String> {
        let mut notes = Vec::new();

        let (low, high) = CADENCE_RANGE;
        if self.cadence_ms < low || self.cadence_ms > high {
            notes.push(format!(
                "cadence_ms {} clamped to {}",
                self.cadence_ms,
                self.cadence_ms.clamp(low, high)
            ));
            self.cadence_ms = self.cadence_ms.clamp(low, high);
        }

        let (low, high) = OPACITY_RANGE;
        if !self.opacity.is_finite() || self.opacity < low || self.opacity > high {
            notes.push(format!(
                "opacity {} clamped to {}",
                self.opacity,
                if self.opacity.is_finite() {
                    self.opacity.clamp(low, high)
                } else {
                    Config::default().opacity
                }
            ));
            self.opacity = if self.opacity.is_finite() {
                self.opacity.clamp(low, high)
            } else {
                Config::default().opacity
            };
        }

        let units = self.units.trim().to_lowercase();
        if units != "bytes" && units != "bits" {
            notes.push(format!("units {:?} is not bytes or bits, using bytes", self.units));
        }
        self.units = if units == "bits" { "bits".into() } else { "bytes".into() };

        let host = self.latency_host.trim().to_string();
        if host.is_empty() {
            notes.push("empty latency_host, using the default".into());
            self.latency_host = Config::default().latency_host;
        } else {
            self.latency_host = host;
        }
        if self.latency_port == 0 {
            notes.push("latency_port 0 is not usable, using 443".into());
            self.latency_port = 443;
        }

        if self.hotkey.trim().is_empty() {
            notes.push("empty hotkey, using the default".into());
            self.hotkey = DEFAULT_HOTKEY.to_string();
        } else {
            self.hotkey = self.hotkey.trim().to_string();
        }

        if self.theme.trim().is_empty() {
            self.theme = DEFAULT_THEME.to_string();
        }

        notes
    }
}

/// `%APPDATA%\NetFloat\config.toml`.
#[derive(Clone, Debug)]
pub struct ConfigStore {
    path: PathBuf,
}

impl ConfigStore {
    pub fn new() -> Self {
        Self {
            path: data_dir().join("config.toml"),
        }
    }

    #[cfg(test)]
    pub fn at(path: PathBuf) -> Self {
        Self { path }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn load(&self) -> Config {
        let Ok(text) = std::fs::read_to_string(&self.path) else {
            let mut config = Config::default();
            config.clamp();
            return config;
        };
        match toml::from_str::<Config>(&text) {
            Ok(mut config) => {
                for note in config.clamp() {
                    eprintln!("netfloat: {}: {note}", self.path.display());
                }
                config
            }
            Err(error) => {
                eprintln!(
                    "netfloat: {} is not valid config, using defaults: {error}",
                    self.path.display()
                );
                Config::default()
            }
        }
    }

    pub fn save(&self, config: &Config) -> io::Result<()> {
        let mut config = config.clone();
        config.clamp();
        let text = toml::to_string_pretty(&config)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        write_atomic(&self.path, format!("# NetFloat settings\n{text}").as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("netfloat-config-{name}-{stamp}")).join("config.toml")
    }

    #[test]
    fn defaults_are_a_working_setup() {
        let config = Config::default();
        assert_eq!(config.theme, DEFAULT_THEME);
        assert!(config.latency_enabled);
        assert_eq!(config.units, "bytes");
        assert!(config.latency_port > 0);
        assert_eq!(config.cadence_ms, 1000);
        assert!(config.opacity > 0.2 && config.opacity <= 1.0);
        assert_eq!(config.hotkey, DEFAULT_HOTKEY);
    }

    #[test]
    fn defaults_are_already_within_range() {
        let mut config = Config::default();
        assert!(config.clamp().is_empty(), "defaults should need no correction");
    }

    #[test]
    fn a_missing_file_is_defaults() {
        let store = ConfigStore::at(scratch("missing"));
        assert_eq!(store.load(), Config::default());
    }

    #[test]
    fn config_round_trips() {
        let path = scratch("roundtrip");
        let store = ConfigStore::at(path.clone());
        let config = Config {
            theme: "dracula".into(),
            units: "bits".into(),
            cadence_ms: 2000,
            opacity: 0.8,
            monitor: 1,
            latency_host: "9.9.9.9".into(),
            latency_port: 53,
            latency_enabled: false,
            autostart: true,
            reduced_motion: true,
            hotkey: "Ctrl+Shift+W".into(),
            show_pcm: false,
            x: Some(1200),
            y: Some(640),
        };
        store.save(&config).unwrap();
        assert_eq!(store.load(), config);
        assert!(path.exists());
    }

    #[test]
    fn a_partial_file_keeps_the_missing_defaults() {
        let path = scratch("partial");
        let store = ConfigStore::at(path.clone());
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "theme = \"nord\"\ncadence_ms = 500\n").unwrap();
        let config = store.load();
        assert_eq!(config.theme, "nord");
        assert_eq!(config.cadence_ms, 500);
        assert_eq!(config.units, "bytes");
        assert!(config.latency_enabled);
    }

    #[test]
    fn a_broken_file_is_defaults_not_a_crash() {
        let path = scratch("broken");
        let store = ConfigStore::at(path.clone());
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "theme = [1,2,3]\nunits = \n").unwrap();
        assert_eq!(store.load(), Config::default());
    }

    #[test]
    fn out_of_range_values_are_clamped_with_a_message() {
        let mut config = Config {
            cadence_ms: 5,
            opacity: 3.0,
            units: "bananas".into(),
            latency_port: 0,
            latency_host: "   ".into(),
            hotkey: "".into(),
            ..Config::default()
        };
        let notes = config.clamp();
        assert_eq!(config.cadence_ms, CADENCE_RANGE.0);
        assert_eq!(config.opacity, OPACITY_RANGE.1);
        assert_eq!(config.units, "bytes");
        assert_eq!(config.latency_port, 443);
        assert_eq!(config.latency_host, Config::default().latency_host);
        assert_eq!(config.hotkey, DEFAULT_HOTKEY);
        assert_eq!(notes.len(), 6, "{notes:?}");
    }

    #[test]
    fn a_zero_cadence_cannot_survive_a_load() {
        // 0 ms would be a spin loop on the sampling thread.
        let path = scratch("cadence");
        let store = ConfigStore::at(path.clone());
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "cadence_ms = 0\n").unwrap();
        assert_eq!(store.load().cadence_ms, CADENCE_RANGE.0);
    }

    #[test]
    fn an_opacity_that_would_hide_the_widget_is_clamped() {
        let mut config = Config { opacity: 0.01, ..Config::default() };
        config.clamp();
        assert!(config.opacity >= OPACITY_RANGE.0);
    }

    #[test]
    fn saves_replace_in_place_without_leftover_temp_files() {
        let path = scratch("replace");
        let store = ConfigStore::at(path.clone());
        store.save(&Config::default()).unwrap();
        store
            .save(&Config {
                theme: "gruvbox".into(),
                ..Config::default()
            })
            .unwrap();
        assert_eq!(store.load().theme, "gruvbox");
        let leftovers = std::fs::read_dir(path.parent().unwrap())
            .unwrap()
            .filter_map(Result::ok)
            .filter(|entry| entry.file_name().to_string_lossy().ends_with(".tmp"))
            .count();
        assert_eq!(leftovers, 0);
    }
}
