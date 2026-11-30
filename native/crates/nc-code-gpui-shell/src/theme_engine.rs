//! Runtime theme engine — a Rust port of `packages/ui/src/theme/themeEngine.ts`
//! and `types.ts`.
//!
//! A theme is a JSON definition (`{id, name, version, palette|tokens}`) with
//! light and dark modes. A compact palette is expanded into the full semantic
//! token table using the same formulas as `styles.css` (OKLab `color-mix`);
//! a full token table is used verbatim. The resolved tokens map onto the GPUI
//! `Theme` so custom/imported themes drive the whole shell at runtime.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

use crate::theme::{Theme, ThemeMode};

/// Maximum size of an expanded JSON value rendered inside the settings dock.
pub const MAX_THEME_JSON_CHARS: usize = 4_000;

// ---------------------------------------------------------------------------
// color math
// ---------------------------------------------------------------------------

/// Parse `#rgb`, `#rrggbb` or `#rrggbbaa` into linear sRGB (0..1) + alpha.
fn parse_hex_color(text: &str) -> Option<([f64; 3], f64)> {
    let hex = text.trim().strip_prefix('#')?;
    if !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let channel = |slice: &str| -> Option<f64> {
        u32::from_str_radix(slice, 16)
            .ok()
            .map(|value| f64::from(value) / 255.0)
    };
    match hex.len() {
        3 => Some((
            [
                channel(&hex[0..1])? * 16.0 + channel(&hex[0..1])?,
                channel(&hex[1..2])? * 16.0 + channel(&hex[1..2])?,
                channel(&hex[2..3])? * 16.0 + channel(&hex[2..3])?,
            ],
            1.0,
        )),
        6 => Some((
            [
                channel(&hex[0..2])?,
                channel(&hex[2..4])?,
                channel(&hex[4..6])?,
            ],
            1.0,
        )),
        8 => Some((
            [
                channel(&hex[0..2])?,
                channel(&hex[2..4])?,
                channel(&hex[4..6])?,
            ],
            channel(&hex[6..8])?,
        )),
        _ => None,
    }
}

fn to_hex(rgb: [f64; 3], alpha: f64) -> String {
    let channel = |value: f64| -> String {
        let clamped = value.clamp(0.0, 1.0);
        format!("{:02x}", (clamped * 255.0).round() as u32)
    };
    let alpha_hex = format!("{:02x}", (alpha.clamp(0.0, 1.0) * 255.0).round() as u32);
    format!(
        "#{}{}{}{}",
        channel(rgb[0]),
        channel(rgb[1]),
        channel(rgb[2]),
        alpha_hex
    )
}

fn srgb_to_oklab(rgb: [f64; 3]) -> [f64; 3] {
    let linear = |value: f64| -> f64 {
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    let r = linear(rgb[0]);
    let g = linear(rgb[1]);
    let b = linear(rgb[2]);
    let l = (0.412_221_4 * r + 0.536_332_5 * g + 0.051_445_99 * b).cbrt();
    let a = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let bb = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * a - 0.004_072_046 * bb,
        1.977_998_5 * l - 2.428_592_2 * a + 0.450_593_7 * bb,
        0.025_904_04 * l + 0.782_771_7 * a - 0.808_675_7 * bb,
    ]
}

fn oklab_to_srgb(lab: [f64; 3]) -> [f64; 3] {
    let l_ = lab[0] + 0.396_337_78 * lab[1] + 0.215_803_76 * lab[2];
    let m_ = lab[0] - 0.105_561_35 * lab[1] - 0.063_854_17 * lab[2];
    let s_ = lab[0] - 0.089_484_18 * lab[1] - 1.291_485_5 * lab[2];
    let l = l_ * l_ * l_;
    let m = m_ * m_ * m_;
    let s = s_ * s_ * s_;
    let delinear = |value: f64| -> f64 {
        if value <= 0.003_130_8 {
            value * 12.92
        } else {
            1.055 * value.powf(1.0 / 2.4) - 0.055
        }
    };
    [
        delinear(4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s),
        delinear(-1.268_438 * l + 2.609_757_4 * m - 0.341_319_38 * s),
        delinear(-0.004_196_086 * l - 0.703_418_6 * m + 1.707_614_7 * s),
    ]
}

/// `color-mix(in oklab, a percent%, b)` — the formula family the React theme
/// engine emits for derived tokens.
pub fn oklab_mix(a: &str, percent: f64, b: &str) -> Option<String> {
    let (a_rgb, a_alpha) = parse_hex_color(a)?;
    let (b_rgb, b_alpha) = parse_hex_color(b)?;
    let t = (percent / 100.0).clamp(0.0, 1.0);
    let a_lab = srgb_to_oklab(a_rgb);
    let b_lab = srgb_to_oklab(b_rgb);
    let mixed = [
        a_lab[0] * t + b_lab[0] * (1.0 - t),
        a_lab[1] * t + b_lab[1] * (1.0 - t),
        a_lab[2] * t + b_lab[2] * (1.0 - t),
    ];
    Some(to_hex(
        oklab_to_srgb(mixed),
        a_alpha * t + b_alpha * (1.0 - t),
    ))
}

/// `color-mix(in oklab, color percent%, transparent)` — same RGB, scaled alpha.
pub fn alpha_of(color: &str, percent: f64) -> Option<String> {
    let (rgb, _alpha) = parse_hex_color(color)?;
    Some(to_hex(rgb, percent / 100.0))
}

fn luminance_of(color: &str) -> Option<f64> {
    let (rgb, _alpha) = parse_hex_color(color)?;
    Some(0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2])
}

fn readable_foreground(background: &str, dark: bool) -> String {
    match luminance_of(background) {
        Some(luminance) if luminance > 0.55 => "#0d0d0d".to_string(),
        _ => {
            if dark {
                "#0d0d0d".to_string()
            } else {
                "#ffffff".to_string()
            }
        }
    }
}

// ---------------------------------------------------------------------------
// theme definitions (validation mirrors types.ts::validateThemeDefinition)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ThemePalette {
    pub background: String,
    pub foreground: String,
    pub brand: String,
    pub accent: Option<String>,
    pub surface: Option<String>,
    pub card: Option<String>,
    pub popover: Option<String>,
    pub input: Option<String>,
    pub header: Option<String>,
    pub sidebar: Option<String>,
    pub panel: Option<String>,
    pub border: Option<String>,
    pub success: Option<String>,
    pub warning: Option<String>,
    pub destructive: Option<String>,
    pub primary: Option<String>,
    pub primary_foreground: Option<String>,
    pub secondary: Option<String>,
    pub tag: Option<String>,
    pub chart: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ThemeDefinition {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub version: u32,
    pub source: String,
    pub tokens: Option<BTreeMap<String, BTreeMap<String, String>>>,
    pub palette: Option<ThemePaletteModes>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ThemePaletteModes {
    pub light: ThemePalette,
    pub dark: ThemePalette,
}

fn valid_id(id: &str) -> bool {
    let mut chars = id.chars();
    match chars.next() {
        Some(first) if first.is_ascii_alphanumeric() => {}
        _ => return false,
    }
    id.len() <= 64 && chars.all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn valid_color(value: &Value) -> bool {
    value
        .as_str()
        .is_some_and(|text| !text.trim().is_empty() && text.len() <= 200)
}

/// Validate + normalize a theme JSON (mirrors `validateThemeDefinition`).
pub fn parse_theme_definition(value: &Value) -> Result<ThemeDefinition, String> {
    let object = value
        .as_object()
        .ok_or_else(|| "Theme must be a JSON object".to_string())?;
    let id = object
        .get("id")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    if !valid_id(id) {
        return Err("Theme.id must be 1-64 chars of letters, digits, '-' or '_'".to_string());
    }
    let name = object
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    if name.is_empty() {
        return Err("Theme.name must be a non-empty string".to_string());
    }
    if object.get("version").and_then(Value::as_u64) != Some(1) {
        return Err("Theme.version must be 1".to_string());
    }
    let tokens = object.get("tokens");
    let palette = object.get("palette");
    if tokens.is_none() && palette.is_none() {
        return Err(
            "Theme requires either `tokens` or `palette` with light and dark modes".to_string(),
        );
    }
    let mut definition = ThemeDefinition {
        id: id.to_string(),
        name: name.to_string(),
        description: object
            .get("description")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(str::to_string),
        version: 1,
        source: if object.get("source").and_then(Value::as_str) == Some("builtin") {
            "builtin".to_string()
        } else {
            "custom".to_string()
        },
        tokens: None,
        palette: None,
    };
    if let Some(tokens) = tokens {
        let light = tokens
            .get("light")
            .and_then(Value::as_object)
            .ok_or_else(|| "Theme.tokens requires light and dark token maps".to_string())?;
        let dark = tokens
            .get("dark")
            .and_then(Value::as_object)
            .ok_or_else(|| "Theme.tokens requires light and dark token maps".to_string())?;
        let mut light_map = BTreeMap::new();
        for (key, value) in light {
            if valid_color(value) {
                light_map.insert(key.clone(), value.as_str().unwrap_or("").to_string());
            }
        }
        let mut dark_map = BTreeMap::new();
        for (key, value) in dark {
            if valid_color(value) {
                dark_map.insert(key.clone(), value.as_str().unwrap_or("").to_string());
            }
        }
        definition.tokens = Some(
            [("light", light_map), ("dark", dark_map)]
                .into_iter()
                .map(|(mode, map)| (mode.to_string(), map))
                .collect(),
        );
    }
    if let Some(palette) = palette {
        let light: ThemePalette =
            serde_json::from_value(palette.get("light").cloned().unwrap_or(Value::Null))
                .map_err(|error| format!("Theme.palette.light: {error}"))?;
        let dark: ThemePalette =
            serde_json::from_value(palette.get("dark").cloned().unwrap_or(Value::Null))
                .map_err(|error| format!("Theme.palette.dark: {error}"))?;
        for (label, mode_palette) in [("light", &light), ("dark", &dark)] {
            for key in ["background", "foreground", "brand"] {
                if mode_palette
                    .clone()
                    .field(key)
                    .filter(|color| !color.trim().is_empty() && color.len() <= 200)
                    .is_none()
                {
                    return Err(format!(
                        "Theme.palette.{label}: palette.{key} must be a color string"
                    ));
                }
            }
        }
        definition.palette = Some(ThemePaletteModes { light, dark });
    }
    Ok(definition)
}

impl ThemePalette {
    fn field(&self, key: &str) -> Option<String> {
        match key {
            "background" => Some(self.background.clone()),
            "foreground" => Some(self.foreground.clone()),
            "brand" => Some(self.brand.clone()),
            "accent" => self.accent.clone(),
            "surface" => self.surface.clone(),
            "card" => self.card.clone(),
            "popover" => self.popover.clone(),
            "input" => self.input.clone(),
            "header" => self.header.clone(),
            "sidebar" => self.sidebar.clone(),
            "panel" => self.panel.clone(),
            "border" => self.border.clone(),
            "success" => self.success.clone(),
            "warning" => self.warning.clone(),
            "destructive" => self.destructive.clone(),
            "primary" => self.primary.clone(),
            "primaryForeground" => self.primary_foreground.clone(),
            "secondary" => self.secondary.clone(),
            "tag" => self.tag.clone(),
            _ => None,
        }
    }
}

// ---------------------------------------------------------------------------
// palette expansion (formula table mirrors themeEngine.ts::expandPalette)
// ---------------------------------------------------------------------------

const DEFAULT_CHART_COLORS: [&str; 6] = [
    "#0ea5e9", "#10b981", "#f59e0b", "#06b6d4", "#8b5cf6", "#ec4899",
];

pub fn expand_palette(palette: &ThemePalette, dark: bool) -> BTreeMap<String, String> {
    let bg = palette.background.clone();
    let fg = palette.foreground.clone();
    let brand = palette.brand.clone();
    let surface = palette
        .surface
        .clone()
        .unwrap_or_else(|| alpha_of(&fg, if dark { 5.0 } else { 3.0 }).unwrap_or_default());
    let card = palette
        .card
        .clone()
        .unwrap_or_else(|| oklab_mix(&fg, if dark { 6.0 } else { 4.0 }, &bg).unwrap_or_default());
    let popover = palette.popover.clone().unwrap_or_else(|| card.clone());
    let border = palette
        .border
        .clone()
        .unwrap_or_else(|| alpha_of(&fg, if dark { 12.0 } else { 10.0 }).unwrap_or_default());
    let success = palette
        .success
        .clone()
        .unwrap_or_else(|| (if dark { "#22c55e" } else { "#16a34a" }).to_string());
    let warning = palette
        .warning
        .clone()
        .unwrap_or_else(|| (if dark { "#eab308" } else { "#d97706" }).to_string());
    let destructive = palette
        .destructive
        .clone()
        .unwrap_or_else(|| (if dark { "#ef4444" } else { "#dc2626" }).to_string());
    let primary = palette.primary.clone().unwrap_or_else(|| brand.clone());
    let charts: Vec<String> = match &palette.chart {
        Some(chart) if chart.len() == 6 => chart.clone(),
        _ => DEFAULT_CHART_COLORS.iter().map(|c| c.to_string()).collect(),
    };
    let accent = palette.accent.clone().unwrap_or_else(|| {
        oklab_mix(&brand, if dark { 16.0 } else { 10.0 }, &bg).unwrap_or_default()
    });
    let inverse = if dark { "#0d0d0d" } else { "#ffffff" }.to_string();
    let mix = |a: &str, percent: f64, b: &str| oklab_mix(a, percent, b).unwrap_or_default();
    let alpha = |a: &str, percent: f64| alpha_of(a, percent).unwrap_or_default();

    let mut tokens = BTreeMap::new();
    tokens.insert("--color-background".to_string(), bg.clone());
    tokens.insert("--color-brand".to_string(), brand.clone());
    tokens.insert("--color-accent".to_string(), accent.clone());
    tokens.insert("--color-foreground".to_string(), fg.clone());
    tokens.insert("--color-foreground-subtle".to_string(), alpha(&fg, 60.0));
    tokens.insert(
        "--color-foreground-subtlest".to_string(),
        alpha(&fg, if dark { 35.0 } else { 40.0 }),
    );
    tokens.insert(
        "--color-foreground-inverse".to_string(),
        palette
            .primary_foreground
            .clone()
            .unwrap_or_else(|| inverse.clone()),
    );
    tokens.insert("--color-border".to_string(), border.clone());
    tokens.insert(
        "--color-border-hover".to_string(),
        alpha(&fg, if dark { 28.0 } else { 20.0 }),
    );
    tokens.insert(
        "--color-hover".to_string(),
        alpha(&fg, if dark { 6.0 } else { 5.0 }),
    );
    tokens.insert("--color-selected".to_string(), alpha(&fg, 10.0));
    tokens.insert(
        "--color-header".to_string(),
        palette
            .header
            .clone()
            .unwrap_or_else(|| mix(&fg, if dark { 5.0 } else { 3.0 }, &bg)),
    );
    tokens.insert(
        "--color-panel".to_string(),
        palette
            .panel
            .clone()
            .unwrap_or_else(|| mix(&fg, if dark { 6.0 } else { 4.0 }, &bg)),
    );
    tokens.insert(
        "--color-sidebar".to_string(),
        palette
            .sidebar
            .clone()
            .unwrap_or_else(|| mix(&fg, if dark { 3.0 } else { 2.0 }, &bg)),
    );
    tokens.insert("--color-surface".to_string(), surface.clone());
    tokens.insert("--color-card".to_string(), card.clone());
    tokens.insert(
        "--color-card-selected".to_string(),
        mix(&brand, 14.0, &card),
    );
    tokens.insert("--color-popover".to_string(), popover.clone());
    tokens.insert(
        "--color-input".to_string(),
        palette.input.clone().unwrap_or_else(|| card.clone()),
    );
    tokens.insert("--color-primary".to_string(), primary.clone());
    tokens.insert(
        "--color-primary-foreground".to_string(),
        palette
            .primary_foreground
            .clone()
            .unwrap_or_else(|| readable_foreground(&primary, dark)),
    );
    tokens.insert("--color-success".to_string(), success.clone());
    tokens.insert(
        "--color-success-foreground".to_string(),
        readable_foreground(&success, dark),
    );
    tokens.insert("--color-warning".to_string(), warning.clone());
    tokens.insert(
        "--color-warning-foreground".to_string(),
        readable_foreground(&warning, dark),
    );
    tokens.insert("--color-destructive".to_string(), destructive.clone());
    tokens.insert(
        "--color-destructive-foreground".to_string(),
        readable_foreground(&destructive, dark),
    );
    tokens.insert("--color-diff-added".to_string(), success.clone());
    tokens.insert(
        "--color-diff-added-foreground".to_string(),
        readable_foreground(&success, dark),
    );
    tokens.insert("--color-diff-removed".to_string(), destructive.clone());
    tokens.insert(
        "--color-diff-removed-foreground".to_string(),
        readable_foreground(&destructive, dark),
    );
    tokens.insert("--color-idle-task".to_string(), charts[2].clone());
    tokens
}

// ---------------------------------------------------------------------------
// resolution into the GPUI Theme
// ---------------------------------------------------------------------------

fn color_of(tokens: &BTreeMap<String, String>, key: &str, fallback: gpui::Rgba) -> gpui::Rgba {
    let Some(text) = tokens.get(key) else {
        return fallback;
    };
    let Some((rgb, alpha)) = parse_hex_color(text) else {
        return fallback;
    };
    let bytes = [
        (rgb[0].clamp(0.0, 1.0) * 255.0).round() as u32,
        (rgb[1].clamp(0.0, 1.0) * 255.0).round() as u32,
        (rgb[2].clamp(0.0, 1.0) * 255.0).round() as u32,
        (alpha.clamp(0.0, 1.0) * 255.0).round() as u32,
    ];
    gpui::rgba((bytes[0] << 24) | (bytes[1] << 16) | (bytes[2] << 8) | bytes[3])
}

/// Resolve a full token table into the GPUI `Theme`, falling back to the
/// built-in theme for any token the table does not carry.
pub fn theme_from_tokens(tokens: &BTreeMap<String, String>, mode: ThemeMode) -> Theme {
    let fallback = Theme::for_mode(mode);
    Theme {
        background: color_of(tokens, "--color-background", fallback.background),
        sidebar: color_of(tokens, "--color-sidebar", fallback.sidebar),
        panel: color_of(tokens, "--color-panel", fallback.panel),
        card: color_of(tokens, "--color-card", fallback.card),
        border: color_of(tokens, "--color-border", fallback.border),
        border_hover: color_of(tokens, "--color-border-hover", fallback.border_hover),
        hover: color_of(tokens, "--color-hover", fallback.hover),
        selected: color_of(tokens, "--color-selected", fallback.selected),
        input: color_of(tokens, "--color-input", fallback.input),
        foreground: color_of(tokens, "--color-foreground", fallback.foreground),
        foreground_subtle: color_of(
            tokens,
            "--color-foreground-subtle",
            fallback.foreground_subtle,
        ),
        foreground_subtlest: color_of(
            tokens,
            "--color-foreground-subtlest",
            fallback.foreground_subtlest,
        ),
        foreground_inverse: color_of(
            tokens,
            "--color-foreground-inverse",
            fallback.foreground_inverse,
        ),
        brand: color_of(tokens, "--color-brand", fallback.brand),
        accent: color_of(tokens, "--color-accent", fallback.accent),
        success: color_of(tokens, "--color-success", fallback.success),
        warning: color_of(tokens, "--color-warning", fallback.warning),
        destructive: color_of(tokens, "--color-destructive", fallback.destructive),
        destructive_foreground: color_of(
            tokens,
            "--color-destructive-foreground",
            fallback.destructive_foreground,
        ),
        idle_task: color_of(tokens, "--color-idle-task", fallback.idle_task),
        ..fallback
    }
}

/// Resolve a definition (tokens-first, else expanded palette) into GPUI themes.
pub fn resolve_definition(definition: &ThemeDefinition, mode: ThemeMode) -> Option<Theme> {
    let dark = mode == ThemeMode::Dark;
    if let Some(tokens) = &definition.tokens {
        let selected = tokens.get(if dark { "dark" } else { "light" })?;
        return Some(theme_from_tokens(selected, mode));
    }
    let palette = definition.palette.as_ref()?;
    let expanded = expand_palette(if dark { &palette.dark } else { &palette.light }, dark);
    Some(theme_from_tokens(&expanded, mode))
}

// ---------------------------------------------------------------------------
// built-in definitions (compact palettes; the hand-ported `Theme::for_mode`
// tokens remain the pixel-exact default — these exercise the runtime engine)
// ---------------------------------------------------------------------------

pub fn zai_light_definition() -> Value {
    serde_json::json!({
        "id": "zai-light", "name": "Zai Light", "version": 1, "source": "builtin",
        "palette": {"light": {
            "background": "#f8f8f8", "foreground": "#262626", "brand": "#000000",
            "accent": "#ebf4ff", "card": "#ffffff", "popover": "#ffffff",
            "input": "#ffffff", "header": "#ffffff", "sidebar": "#f0f0f0",
            "panel": "#ffffff", "border": "#0d0d0d1a",
            "success": "#1e8a3e", "warning": "#e07b00", "destructive": "#e03131",
        }, "dark": {
            "background": "#161616", "foreground": "#d4d4d4", "brand": "#ffffff",
            "accent": "#001d3d", "card": "#2b2b2b", "popover": "#2b2b2b",
            "input": "#2b2b2b", "header": "#202020", "sidebar": "#161616",
            "panel": "#202020", "border": "#ffffff1a",
            "success": "#46bf72", "warning": "#ff8a30", "destructive": "#ff5c5c",
        }}
    })
}

pub fn zai_dark_definition() -> Value {
    serde_json::json!({
        "id": "zai-dark", "name": "Zai Dark", "version": 1, "source": "builtin",
        "palette": {"light": {
            "background": "#f5f5f5", "foreground": "#2b2b2b", "brand": "#111111",
            "accent": "#e8f0fe", "card": "#ffffff", "popover": "#ffffff",
            "input": "#ffffff", "header": "#ffffff", "sidebar": "#efefef",
            "panel": "#ffffff", "border": "#0d0d0d1a",
            "success": "#1e8a3e", "warning": "#e07b00", "destructive": "#e03131",
        }, "dark": {
            "background": "#0d0d0d", "foreground": "#e5e5e5", "brand": "#f5f5f5",
            "accent": "#0a2540", "card": "#262626", "popover": "#262626",
            "input": "#262626", "header": "#1a1a1a", "sidebar": "#0d0d0d",
            "panel": "#1a1a1a", "border": "#ffffff1a",
            "success": "#46bf72", "warning": "#ff8a30", "destructive": "#ff5c5c",
        }}
    })
}

/// Built-in catalogue in `ThemeDefinition` form (statically valid JSON).
pub fn builtin_definitions() -> Vec<ThemeDefinition> {
    [zai_light_definition(), zai_dark_definition()]
        .into_iter()
        .filter_map(|value| parse_theme_definition(&value).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn oklab_mix_blends_black_and_white_to_mid_gray() {
        let mixed = oklab_mix("#000000", 50.0, "#ffffff").expect("mix");
        let (rgb, alpha) = parse_hex_color(&mixed).expect("parse");
        // 50% OKLab black/white == oklch(0.5 0 0) == linear 0.125 == #636363.
        for channel in rgb {
            assert!((channel - 0.388).abs() < 0.01, "{mixed}");
        }
        assert!((alpha - 1.0).abs() < 0.001);
        // Round-trip: pure colors survive conversion unchanged.
        assert_eq!(
            oklab_mix("#ff0000", 100.0, "#00ff00").as_deref(),
            Some("#ff0000ff")
        );
    }

    #[test]
    fn alpha_scales_only_the_alpha_channel() {
        assert_eq!(alpha_of("#ff0000", 50.0).as_deref(), Some("#ff000080"));
        assert_eq!(alpha_of("#ff0000", 10.0).as_deref(), Some("#ff00001a"));
    }

    #[test]
    fn definition_validation_mirrors_the_ts_rules() {
        let valid = json!({
            "id": "ocean", "name": "Ocean", "version": 1,
            "palette": {
                "light": {"background": "#ffffff", "foreground": "#111111", "brand": "#0066dd"},
                "dark": {"background": "#00131f", "foreground": "#d4e7f7", "brand": "#4099ff"},
            }
        });
        assert!(parse_theme_definition(&valid).is_ok());
        let bad_id = json!({
            "id": "bad id!", "name": "x", "version": 1,
            "palette": {"light": {"background": "#fff", "foreground": "#000", "brand": "#000"},
                        "dark": {"background": "#000", "foreground": "#fff", "brand": "#fff"}}
        });
        assert!(parse_theme_definition(&bad_id).is_err());
        let missing_mode = json!({"id": "x", "name": "x", "version": 1});
        assert!(parse_theme_definition(&missing_mode).is_err());
        let bad_version = json!({"id": "x", "name": "x", "version": 2,
            "palette": {"light": {"background": "#fff", "foreground": "#000", "brand": "#000"},
                        "dark": {"background": "#000", "foreground": "#fff", "brand": "#fff"}}});
        assert!(parse_theme_definition(&bad_version).is_err());
    }

    #[test]
    fn palette_expansion_fills_the_core_tokens() {
        let palette = ThemePalette {
            background: "#ffffff".into(),
            foreground: "#111111".into(),
            brand: "#0066dd".into(),
            ..Default::default()
        };
        let tokens = expand_palette(&palette, false);
        assert_eq!(tokens["--color-background"], "#ffffff");
        assert_eq!(tokens["--color-foreground"], "#111111");
        assert_eq!(tokens["--color-brand"], "#0066dd");
        assert!(tokens.contains_key("--color-foreground-subtle"));
        assert!(tokens.contains_key("--color-border"));
        let theme = theme_from_tokens(&tokens, ThemeMode::Light);
        assert_eq!(theme.background, gpui::rgba(0xffffffff));
        assert_eq!(theme.brand, gpui::rgba(0x0066ddff));
    }

    #[test]
    fn zai_palette_expansion_stays_close_to_the_hand_port() {
        let definition = parse_theme_definition(&zai_light_definition()).expect("zai light");
        let theme = resolve_definition(&definition, ThemeMode::Light).expect("resolve");
        let fallback = Theme::for_mode(ThemeMode::Light);
        // Core surfaces match the hand-ported tokens exactly.
        assert_eq!(theme.background, fallback.background);
        assert_eq!(theme.sidebar, fallback.sidebar);
        assert_eq!(theme.brand, fallback.brand);
    }
}
