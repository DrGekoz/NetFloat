//! Palettes: flow's built-ins, plus custom themes from TOML in the profile.
//!
//! A custom theme uses flow's own schema — `name`, `text_*`, `border`, `accent`,
//! `download[5]`, `upload[5]` — so a palette written for flow drops straight in
//! and renders as truecolor here. Anything unreadable is skipped with a note on
//! stderr: one bad file must never cost you the other twenty-two.

mod generated;

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::history::data_dir;

pub use generated::BUILTINS;

/// The palette the app starts on: flow's own.
pub const DEFAULT_THEME: &str = "atelier";

/// A built-in palette. Borrowed from the generated table, so `Copy` and free.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    pub name: &'static str,
    pub description: &'static str,
    pub group: &'static str,
    pub dim: &'static str,
    pub muted: &'static str,
    pub text: &'static str,
    pub border: &'static str,
    pub accent: &'static str,
    pub good: &'static str,
    pub warn: &'static str,
    pub bad: &'static str,
    pub down: [&'static str; 5],
    pub up: [&'static str; 5],
}

/// What the UI receives. Owned, because custom themes are parsed at runtime.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PaletteDto {
    pub name: String,
    pub description: String,
    pub group: String,
    pub dim: String,
    pub muted: String,
    pub text: String,
    pub border: String,
    pub accent: String,
    pub good: String,
    pub warn: String,
    pub bad: String,
    pub down: Vec<String>,
    pub up: Vec<String>,
    /// The card backdrop, derived from the palette instead of stored per theme.
    pub background: String,
    pub custom: bool,
}

impl Palette {
    pub fn dto(&self) -> PaletteDto {
        PaletteDto {
            name: self.name.to_string(),
            description: self.description.to_string(),
            group: self.group.to_string(),
            dim: self.dim.to_string(),
            muted: self.muted.to_string(),
            text: self.text.to_string(),
            border: self.border.to_string(),
            accent: self.accent.to_string(),
            good: self.good.to_string(),
            warn: self.warn.to_string(),
            bad: self.bad.to_string(),
            down: self.down.iter().map(|c| c.to_string()).collect(),
            up: self.up.iter().map(|c| c.to_string()).collect(),
            background: glass(self.border),
            custom: false,
        }
    }
}

/// The card's translucent backdrop: the theme's border, mostly swallowed by the
/// near-black page behind it, so every palette sits on glass of its own tint.
pub fn glass(border: &str) -> String {
    let (r, g, b) = parse_hex(border).unwrap_or((64, 74, 90));
    let mix = |tint: u8, dark: u8| -> u8 {
        ((f64::from(tint) * 0.12) + (f64::from(dark) * 0.88)).round() as u8
    };
    // 0.58 rather than near-opaque: the desktop behind is blurred by DWM, and a
    // heavier wash would hide the very effect it is sitting on.
    format!("rgba({}, {}, {}, 0.58)", mix(r, 7), mix(g, 9), mix(b, 13))
}

/// `#rrggbb` to bytes. Anything else is `None`, which is how invalid custom
/// colours are rejected before they reach CSS.
pub fn parse_hex(value: &str) -> Option<(u8, u8, u8)> {
    let hex = value.trim().strip_prefix('#')?;
    if hex.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
    let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
    let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
    Some((r, g, b))
}

/// flow's custom-theme file format.
#[derive(Debug, Deserialize)]
struct CustomTheme {
    name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    group: String,
    text_dim: Option<String>,
    text_muted: Option<String>,
    text_base: Option<String>,
    border: Option<String>,
    accent: Option<String>,
    #[serde(default)]
    download: Vec<String>,
    #[serde(default)]
    upload: Vec<String>,
}

impl CustomTheme {
    /// Reject early and completely: a half-valid palette renders as an unreadable
    /// widget, which is worse than not offering it.
    fn validate(self) -> Result<PaletteDto, String> {
        if self.name.trim().is_empty() {
            return Err("empty name".into());
        }
        if self.name.contains(['/', '\\']) {
            return Err(format!("name may not contain a path separator: {}", self.name));
        }
        for (label, stops) in [("download", &self.download), ("upload", &self.upload)] {
            if stops.len() != 5 {
                return Err(format!("{label} needs exactly 5 colours, found {}", stops.len()));
            }
            if let Some(bad) = stops.iter().find(|c| parse_hex(c).is_none()) {
                return Err(format!("{label} colour {bad:?} is not #rrggbb"));
            }
        }
        let border = self.border.ok_or("missing border")?;
        let accent = self.accent.ok_or("missing accent")?;
        for (label, colour) in [("border", &border), ("accent", &accent)] {
            if parse_hex(colour).is_none() {
                return Err(format!("{label} {colour:?} is not #rrggbb"));
            }
        }
        let text = self.text_base.unwrap_or_else(|| "#e6e9ef".into());
        if parse_hex(&text).is_none() {
            return Err(format!("text_base {text:?} is not #rrggbb"));
        }

        Ok(PaletteDto {
            name: self.name.trim().to_string(),
            description: if self.description.is_empty() {
                "custom theme".into()
            } else {
                self.description
            },
            group: if self.group.is_empty() {
                "Custom".into()
            } else {
                self.group
            },
            dim: self.text_dim.unwrap_or_else(|| "#5a6472".into()),
            muted: self.text_muted.unwrap_or_else(|| "#98a2b3".into()),
            text,
            border: border.clone(),
            accent: accent.clone(),
            good: "#6fdc9a".into(),
            warn: "#e8c46a".into(),
            bad: "#e5735f".into(),
            down: self.download,
            up: self.upload,
            background: glass(&border),
            custom: true,
        })
    }
}

/// `%APPDATA%\NetFloat\themes`.
pub fn themes_dir() -> PathBuf {
    data_dir().join("themes")
}

/// Built-ins plus whatever TOML is sitting in `themes/`.
pub struct Registry {
    custom: Vec<PaletteDto>,
}

impl Registry {
    pub fn load() -> Self {
        Self {
            custom: load_custom(&themes_dir()),
        }
    }

    /// Every palette, built-ins first.
    pub fn all(&self) -> Vec<PaletteDto> {
        let mut out: Vec<PaletteDto> = BUILTINS.iter().map(Palette::dto).collect();
        out.extend(self.custom.iter().cloned());
        out
    }

    /// A palette by name, falling back to the default rather than to nothing.
    pub fn resolve(&self, name: &str) -> PaletteDto {
        if let Some(custom) = self.custom.iter().find(|p| p.name == name) {
            return custom.clone();
        }
        if let Some(builtin) = BUILTINS.iter().find(|p| p.name == name) {
            return builtin.dto();
        }
        if name != DEFAULT_THEME {
            eprintln!("netfloat: no theme named {name:?}, falling back to {DEFAULT_THEME}");
        }
        BUILTINS
            .iter()
            .find(|p| p.name == DEFAULT_THEME)
            .map(Palette::dto)
            .unwrap_or_else(|| PaletteDto {
                name: DEFAULT_THEME.to_string(),
                description: String::new(),
                group: String::new(),
                dim: "#4a5a72".into(),
                muted: "#8fa0b8".into(),
                text: "#dbe6f0".into(),
                border: "#586e8c".into(),
                accent: "#8be9c0".into(),
                good: "#6fdc9a".into(),
                warn: "#e8c46a".into(),
                bad: "#e5735f".into(),
                down: vec!["#1f7a6b".into()],
                up: vec!["#0a6c86".into()],
                background: "rgba(10, 12, 15, 0.58)".into(),
                custom: false,
            })
    }

    pub fn custom_count(&self) -> usize {
        self.custom.len()
    }
}

/// Read every `*.toml` in `dir`. Missing directory is simply no custom themes.
pub fn load_custom(dir: &Path) -> Vec<PaletteDto> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => return Vec::new(),
    };

    let mut paths: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "toml"))
        .collect();
    paths.sort();

    let mut out = Vec::new();
    for path in paths {
        let parsed = std::fs::read_to_string(&path)
            .map_err(|error| error.to_string())
            .and_then(|text| {
                toml::from_str::<CustomTheme>(&text).map_err(|error| error.to_string())
            })
            .and_then(CustomTheme::validate);
        match parsed {
            Ok(palette) => out.push(palette),
            Err(error) => eprintln!(
                "netfloat: skipping theme file {}: {error}",
                path.display()
            ),
        }
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("netfloat-themes-{name}-{stamp}"))
    }

    const SAMPLE: &str = r##"
name = "midnight-oil"
description = "deep teal test palette"
border = "#1d3b3a"
accent = "#59d6b4"
text_base = "#e8f5f2"
text_dim = "#40595a"
text_muted = "#8fb3ad"
download = ["#123a3a", "#1d5c55", "#2b8073", "#45a892", "#7fd9bf"]
upload   = ["#10263a", "#164463", "#1d6491", "#2f8fc4", "#6fc2e8"]
"##;

    #[test]
    fn every_builtin_palette_is_complete_and_valid() {
        assert_eq!(BUILTINS.len(), 22);
        for palette in BUILTINS {
            for colour in [
                palette.dim,
                palette.muted,
                palette.text,
                palette.border,
                palette.accent,
                palette.good,
                palette.warn,
                palette.bad,
            ] {
                assert!(parse_hex(colour).is_some(), "{}: bad colour {colour}", palette.name);
            }
            for colour in palette.down.iter().chain(palette.up.iter()) {
                assert!(parse_hex(colour).is_some(), "{}: bad stop {colour}", palette.name);
            }
        }
        let mut names: Vec<&str> = BUILTINS.iter().map(|p| p.name).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), BUILTINS.len(), "theme names must be unique");
    }

    #[test]
    fn atelier_is_the_first_and_the_default() {
        assert_eq!(BUILTINS[0].name, DEFAULT_THEME);
        let registry = Registry { custom: Vec::new() };
        assert_eq!(registry.resolve(DEFAULT_THEME).name, DEFAULT_THEME);
    }

    #[test]
    fn unknown_theme_falls_back_to_the_default() {
        let registry = Registry { custom: Vec::new() };
        assert_eq!(registry.resolve("no-such-theme").name, DEFAULT_THEME);
        assert_eq!(registry.resolve("").name, DEFAULT_THEME);
    }

    #[test]
    fn glass_is_a_dark_rgba_derived_from_the_border() {
        let background = glass("#405a56");
        assert!(background.starts_with("rgba("), "{background}");
        assert!(background.ends_with(", 0.58)"), "{background}");
        // 0x40,0x5a,0x56 at 12% over 0x07,0x09,0x0d: 14, 19, 22.
        assert_eq!(background, "rgba(14, 19, 22, 0.58)");
        // Garbage still produces a usable backdrop rather than nothing.
        assert!(glass("not-a-colour").starts_with("rgba("));
    }

    #[test]
    fn custom_toml_loads_into_a_palette() {
        let dir = scratch("good");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("midnight-oil.toml"), SAMPLE).unwrap();

        let loaded = load_custom(&dir);
        assert_eq!(loaded.len(), 1);
        let palette = &loaded[0];
        assert_eq!(palette.name, "midnight-oil");
        assert!(palette.custom);
        assert_eq!(palette.group, "Custom");
        assert_eq!(palette.down.len(), 5);
        assert_eq!(palette.up[4], "#6fc2e8");
        assert!(palette.background.starts_with("rgba("));
    }

    #[test]
    fn invalid_custom_files_are_skipped_not_fatal() {
        let dir = scratch("mixed");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("good.toml"), SAMPLE).unwrap();
        std::fs::write(dir.join("short.toml"), "name = \"short\"\nborder = \"#000000\"\naccent = \"#ffffff\"\ndownload = [\"#000000\"]\nupload = [\"#000000\"]\n").unwrap();
        std::fs::write(dir.join("broken.toml"), "this is not toml = = =").unwrap();

        let loaded = load_custom(&dir);
        assert_eq!(loaded.len(), 1, "only the valid palette should load");
        assert_eq!(loaded[0].name, "midnight-oil");
    }

    #[test]
    fn a_custom_theme_can_be_selected_by_name() {
        let dir = scratch("select");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("midnight-oil.toml"), SAMPLE).unwrap();
        let registry = Registry {
            custom: load_custom(&dir),
        };
        assert_eq!(registry.resolve("midnight-oil").name, "midnight-oil");
        assert_eq!(registry.all().len(), BUILTINS.len() + 1);
    }

    #[test]
    fn hex_parsing_rejects_everything_that_is_not_six_digits() {
        assert_eq!(parse_hex("#00ff7f"), Some((0, 255, 127)));
        for bad in ["00ff7f", "#00ff7", "#00ff7fff", "#gggggg", "", "#"] {
            assert_eq!(parse_hex(bad), None, "{bad:?} should be rejected");
        }
    }
}
