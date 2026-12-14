//! The one value the UI ever receives: a complete picture of one sample.

use serde::Serialize;

use crate::units::{split_rate, split_size, UnitMode};

/// A rate split for display, carrying both the raw value and its formatting.
#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Rate {
    pub bps: f64,
    pub number: String,
    pub unit: String,
}

impl Rate {
    pub fn new(bps: f64, mode: UnitMode) -> Self {
        let (number, unit) = split_rate(bps, mode);
        Self { bps, number, unit }
    }
}

/// A size split for display.
#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Size {
    pub bytes: u64,
    pub number: String,
    pub unit: String,
}

impl Size {
    pub fn new(bytes: u64, mode: UnitMode) -> Self {
        let (number, unit) = split_size(bytes, mode);
        Self { bytes, number, unit }
    }
}

/// The machine's own vitals, beside the network numbers.
#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Metrics {
    pub cpu_pct: f64,
    pub ram_pct: f64,
    pub ram_used: Size,
    pub disk_read: Rate,
    pub disk_write: Rate,
    pub gpu_pct: f64,
    /// False when the platform has no GPU counters at all, so the UI can say so
    /// instead of drawing a permanent zero.
    pub gpu_available: bool,
}

/// Latency to the probe target, when the probe is switched on.
#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Latency {
    pub target: String,
    /// Averaged round trip. `None` means the last probe timed out.
    pub ms: Option<u32>,
    /// `good`, `slow`, `bad` or `timeout`.
    pub health: String,
}

/// One sample of the machine, pushed to the UI on every cadence tick.
#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub seq: u64,
    pub down: Rate,
    pub up: Rate,
    pub peak_down: Rate,
    pub peak_up: Rate,
    pub today_down: Size,
    pub today_up: Size,
    pub metrics: Metrics,
    pub latency: Option<Latency>,
    /// Recent samples, oldest first, as `[down_bps, up_bps]`.
    pub history: Vec<[f64; 2]>,
}
