//! Number formatting: the only place that turns raw byte counters into strings.
//!
//! 1024-based scaling, prefixes capped at T. The formatted number is trimmed of
//! trailing zeros so a whole value reads `4`, never `4.00`.

const PREFIXES: [&str; 5] = ["", "K", "M", "G", "T"];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum UnitMode {
    Bytes,
    Bits,
}

impl UnitMode {
    /// The config spelling: `bytes` or `bits`. Unknown values mean bytes, which
    /// is flow's own default and the safer read for a network figure.
    pub fn from_name(name: &str) -> Self {
        match name.trim().to_lowercase().as_str() {
            "bits" | "bit" | "b" => UnitMode::Bits,
            _ => UnitMode::Bytes,
        }
    }

    pub fn as_name(self) -> &'static str {
        match self {
            UnitMode::Bytes => "bytes",
            UnitMode::Bits => "bits",
        }
    }

    fn base(self) -> &'static str {
        match self {
            UnitMode::Bytes => "B",
            UnitMode::Bits => "b",
        }
    }

    fn scale(self, bytes: f64) -> f64 {
        match self {
            UnitMode::Bytes => bytes,
            UnitMode::Bits => bytes * 8.0,
        }
    }
}

/// A rate as a display number and unit: `("12.4", "MB/s")`.
pub fn split_rate(bytes_per_sec: f64, mode: UnitMode) -> (String, String) {
    let (number, prefix) = scale(mode.scale(bytes_per_sec));
    (number, format!("{}{}/s", prefix, mode.base()))
}

/// A size as a display number and unit: `("12.4", "GB")`.
pub fn split_size(bytes: u64, mode: UnitMode) -> (String, String) {
    let (number, prefix) = scale(mode.scale(bytes as f64));
    (number, format!("{}{}", prefix, mode.base()))
}

fn scale(mut value: f64) -> (String, &'static str) {
    if !value.is_finite() || value < 0.0 {
        value = 0.0;
    }
    let mut index = 0;
    while value >= 1024.0 && index < PREFIXES.len() - 1 {
        value /= 1024.0;
        index += 1;
    }
    // Round to the displayed form, then re-check so 1023.97 never renders as "1024".
    loop {
        let text = trim(format_value(value));
        let rounds_to_1024 = text.parse::<f64>().map(|v| v >= 1024.0).unwrap_or(false);
        if rounds_to_1024 && index < PREFIXES.len() - 1 {
            value /= 1024.0;
            index += 1;
            continue;
        }
        return (text, PREFIXES[index]);
    }
}

fn format_value(value: f64) -> String {
    if value < 10.0 {
        format!("{value:.2}")
    } else if value < 100.0 {
        format!("{value:.1}")
    } else {
        format!("{value:.0}")
    }
}

fn trim(text: String) -> String {
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rate(bytes: f64, mode: UnitMode) -> String {
        let (n, u) = split_rate(bytes, mode);
        format!("{n} {u}")
    }

    #[test]
    fn zero_is_flat() {
        assert_eq!(rate(0.0, UnitMode::Bytes), "0 B/s");
        assert_eq!(rate(0.0, UnitMode::Bits), "0 b/s");
    }

    #[test]
    fn scales_through_prefixes() {
        assert_eq!(rate(999.0, UnitMode::Bytes), "999 B/s");
        assert_eq!(rate(1536.0, UnitMode::Bytes), "1.5 KB/s");
        assert_eq!(rate(12.4 * 1024.0 * 1024.0, UnitMode::Bytes), "12.4 MB/s");
        assert_eq!(rate(3.0 * 1024.0 * 1024.0 * 1024.0, UnitMode::Bytes), "3 GB/s");
    }

    #[test]
    fn bits_mode_multiplies_by_eight() {
        // Both modes scale by 1024 so the two readouts never disagree about
        // what a "M" is. 8,000,000 bits / 1024 / 1024 = 7.63 Mb/s.
        assert_eq!(rate(1_000_000.0, UnitMode::Bits), "7.63 Mb/s");
        assert_eq!(rate(1_000_000.0, UnitMode::Bytes), "977 KB/s");
    }

    #[test]
    fn never_renders_1024_of_a_prefix() {
        // 1023.97 KB/s would round to "1024" and read wrong.
        assert_eq!(rate(1023.97 * 1024.0, UnitMode::Bytes), "1 MB/s");
    }

    #[test]
    fn sizes_drop_the_rate_suffix() {
        assert_eq!(split_size(12_400_000_000, UnitMode::Bytes), ("11.5".into(), "GB".into()));
        assert_eq!(split_size(0, UnitMode::Bytes), ("0".into(), "B".into()));
    }

    #[test]
    fn negative_and_nan_are_zero() {
        assert_eq!(rate(-5.0, UnitMode::Bytes), "0 B/s");
        assert_eq!(rate(f64::NAN, UnitMode::Bytes), "0 B/s");
    }
}
