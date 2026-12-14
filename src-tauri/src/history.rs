//! Today's totals: the only thing NetFloat keeps between runs.
//!
//! One small JSON file, written atomically (unique temp file, fsync, rename) so a
//! crash mid-write leaves the previous file intact rather than a half-written one.
//! Totals roll at local midnight: a file from another day is ignored on load and
//! replaced on the first tick after the date changes.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

const FILE_NAME: &str = "stats.json";

/// Bytes transferred today, and the day they belong to.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Totals {
    /// Local calendar date, `YYYY-MM-DD`.
    pub date: String,
    pub down: u64,
    pub up: u64,
}

impl Default for Totals {
    fn default() -> Self {
        Self {
            date: today(),
            down: 0,
            up: 0,
        }
    }
}

impl Totals {
    /// Add one sample's worth of traffic.
    pub fn add(&mut self, down_bps: f64, up_bps: f64, seconds: f64) {
        self.down = self
            .down
            .saturating_add((down_bps.max(0.0) * seconds).round() as u64);
        self.up = self
            .up
            .saturating_add((up_bps.max(0.0) * seconds).round() as u64);
    }

    /// Reset if the calendar day moved on. Returns true when it rolled.
    pub fn roll_if_stale(&mut self) -> bool {
        let now = today();
        if now != self.date {
            *self = Self {
                date: now,
                down: 0,
                up: 0,
            };
            true
        } else {
            false
        }
    }
}

/// The stats file for this machine.
#[derive(Clone, Debug)]
pub struct Store {
    path: PathBuf,
}

impl Store {
    pub fn new() -> Self {
        Self {
            path: data_dir().join(FILE_NAME),
        }
    }

    #[cfg(test)]
    pub fn at(path: PathBuf) -> Self {
        Self { path }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Read today's totals. A missing, unreadable, corrupt or stale file all mean
    /// "start from zero": a widget must never refuse to open because of its own
    /// bookkeeping.
    pub fn load(&self) -> Totals {
        let today = today();
        let Ok(text) = fs::read_to_string(&self.path) else {
            return Totals {
                date: today,
                down: 0,
                up: 0,
            };
        };
        match serde_json::from_str::<Totals>(&text) {
            Ok(totals) if totals.date == today => totals,
            Ok(_stale) => Totals {
                date: today,
                down: 0,
                up: 0,
            },
            Err(error) => {
                eprintln!(
                    "netfloat: ignoring unreadable stats file {}: {error}",
                    self.path.display()
                );
                Totals {
                    date: today,
                    down: 0,
                    up: 0,
                }
            }
        }
    }

    pub fn save(&self, totals: &Totals) -> io::Result<()> {
        let json = serde_json::to_vec_pretty(totals)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        write_atomic(&self.path, &json)
    }
}

pub(crate) fn write_atomic(path: &Path, contents: &[u8]) -> io::Result<()> {
    let dir = path.parent().ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidInput, "stats path has no parent")
    })?;
    fs::create_dir_all(dir)?;

    let temp = dir.join(format!(".{FILE_NAME}.{}.tmp", std::process::id()));
    {
        let mut file = fs::File::create(&temp)?;
        file.write_all(contents)?;
        file.sync_all()?;
    }
    // rename replaces atomically on Windows and on Unix.
    match fs::rename(&temp, path) {
        Ok(()) => Ok(()),
        Err(error) => {
            let _ = fs::remove_file(&temp);
            Err(error)
        }
    }
}

/// `%APPDATA%\NetFloat`, or the working directory if the environment is unusual.
pub fn data_dir() -> PathBuf {
    match std::env::var("APPDATA") {
        Ok(appdata) if !appdata.is_empty() => PathBuf::from(appdata).join("NetFloat"),
        _ => PathBuf::from("."),
    }
}

/// Local calendar date, `YYYY-MM-DD`.
pub fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("netfloat-test-{name}-{stamp}"))
    }

    #[test]
    fn missing_file_means_zero() {
        let store = Store::at(scratch("missing").join(FILE_NAME));
        let totals = store.load();
        assert_eq!(totals.down, 0);
        assert_eq!(totals.up, 0);
        assert_eq!(totals.date, today());
    }

    #[test]
    fn totals_round_trip() {
        let path = scratch("roundtrip").join(FILE_NAME);
        let store = Store::at(path.clone());
        let totals = Totals {
            date: today(),
            down: 12_345,
            up: 678,
        };
        store.save(&totals).unwrap();
        assert_eq!(store.load(), totals);
        assert!(path.exists());
    }

    #[test]
    fn saving_twice_replaces_and_stays_readable() {
        let path = scratch("replace").join(FILE_NAME);
        let store = Store::at(path.clone());
        store
            .save(&Totals {
                date: today(),
                down: 1,
                up: 1,
            })
            .unwrap();
        store
            .save(&Totals {
                date: today(),
                down: 999,
                up: 42,
            })
            .unwrap();
        let loaded = store.load();
        assert_eq!((loaded.down, loaded.up), (999, 42));
        // No temp files left behind.
        let dir = path.parent().unwrap();
        let leftovers = fs::read_dir(dir)
            .unwrap()
            .filter_map(Result::ok)
            .filter(|entry| entry.file_name().to_string_lossy().ends_with(".tmp"))
            .count();
        assert_eq!(leftovers, 0);
    }

    #[test]
    fn yesterday_is_discarded_not_carried_over() {
        let path = scratch("stale").join(FILE_NAME);
        let store = Store::at(path);
        store
            .save(&Totals {
                date: "2000-01-01".into(),
                down: 5_000,
                up: 5_000,
            })
            .unwrap();
        let loaded = store.load();
        assert_eq!(loaded.date, today());
        assert_eq!(loaded.down, 0);
        assert_eq!(loaded.up, 0);
    }

    #[test]
    fn corrupt_file_is_ignored() {
        let path = scratch("corrupt").join(FILE_NAME);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, b"{ this is not json").unwrap();
        let store = Store::at(path);
        assert_eq!(store.load().down, 0);
        // and it can still be written over
        store
            .save(&Totals {
                date: today(),
                down: 7,
                up: 7,
            })
            .unwrap();
        assert_eq!(store.load().down, 7);
    }

    #[test]
    fn add_accumulates_bytes_from_rates() {
        let mut totals = Totals::default();
        totals.add(1_000.0, 250.0, 2.0);
        totals.add(1_000.0, 250.0, 1.0);
        assert_eq!(totals.down, 3_000);
        assert_eq!(totals.up, 750);
    }

    #[test]
    fn rollover_fires_only_when_the_day_changes() {
        let mut totals = Totals::default();
        totals.add(1_000.0, 1_000.0, 1.0);
        assert!(!totals.roll_if_stale());

        totals.date = "1999-12-31".into();
        assert!(totals.roll_if_stale());
        assert_eq!(totals.down, 0);
        assert_eq!(totals.date, today());
    }
}
