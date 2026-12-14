//! The one settings file: `%APPDATA%\NetFloat\config.toml`.
//!
//! Written atomically and read leniently. A config that will not parse is
//! replaced with defaults rather than stopping the widget from opening; a value
//! that is merely unknown falls back at the point of use (an unknown theme name
//! resolves to the default, an unknown unit to bytes).

use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::history::{data_dir, write_atomic};
use crate::themes::DEFAULT_THEME;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Theme name, built-in or custom. Unknown names resolve to the default.
    pub theme: String,
    /// Probe target host for the latency chip.
    pub latency_host: String,
    pub latency_port: u16,
    /// Whether the latency probe runs at all.
    pub latency_enabled: bool,
    /// `bytes` or `bits` for every rate and size on the card.
    pub units: String,
    /// Show the PCM outline behind the event log rather than nothing at all.
    pub show_pcm: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            theme: DEFAULT_THEME.to_string(),
            latency_host: crate::sampler::DEFAULT_LATENCY_HOST.to_string(),
            latency_port: crate::sampler::DEFAULT_LATENCY_PORT,
            latency_enabled: true,
            units: "bytes".to_string(),
            show_pcm: true,
        }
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
            return Config::default();
        };
        match toml::from_str::<Config>(&text) {
            Ok(config) => config,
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
        let text = toml::to_string_pretty(config)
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
            latency_host: "9.9.9.9".into(),
            latency_port: 53,
            latency_enabled: false,
            units: "bits".into(),
            show_pcm: false,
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
        std::fs::write(&path, "theme = \"nord\"\n").unwrap();
        let config = store.load();
        assert_eq!(config.theme, "nord");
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
