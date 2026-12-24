//! Light and dark themes, and an app's palette laid over them.
//!
//! Ported from ECharts `src/visual/tokens.ts` (the colour tokens and the
//! HSL rule that derives the dark ones) and `src/model/globalDefault.ts`
//! (the series colours).

use crate::color::Color;
use serde_json::Value;

/// The colours a chart draws with besides its data.
#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    pub dark: bool,
    /// Series colours, used in turn.
    pub palette: Vec<Color>,
    pub background: Color,
    pub text_primary: Color,
    pub text_secondary: Color,
    pub text_tertiary: Color,
    pub border: Color,
    pub axis_line: Color,
    pub axis_tick: Color,
    pub axis_label: Color,
    pub split_line: Color,
    pub minor_split_line: Color,
    pub shadow: Color,
    pub highlight: Color,
    /// A legend item whose series is hidden.
    pub disabled: Color,
    pub tooltip_background: Color,
    pub tooltip_border: Color,
    pub zoom_fill: Color,
    pub zoom_handle: Color,
    pub zoom_shadow_line: Color,
    pub zoom_shadow_area: Color,
    pub zoom_border: Color,
    /// What marks sit on: an empty symbol's fill, a sector's border.
    pub surface: Color,
    pub pointer_line: Color,
    pub pointer_shadow: Color,
    /// The size of plain text (`fontSize`); what ECharts draws larger (a
    /// title, the tooltip, a gauge's number) keeps its proportion to it.
    pub font_size: f32,
    /// The family every text is measured and drawn in, one name whatever it
    /// holds (`fontFamily`); empty, the toolkit's own.
    pub font_family: String,
    /// A shade over the background: the treemap's breadcrumb (`backgroundShade`).
    pub shade: Color,
    /// `shade` under the pointer (`background`).
    pub shade_emphasis: Color,
}

const THEME_COLORS: [&str; 9] = [
    "#5070dd", "#b6d634", "#505372", "#ff994d", "#0ca8df", "#ffd10a", "#fb628b", "#785db0",
    "#3fbe95",
];

fn hex(s: &str) -> Color {
    Color::parse(s).unwrap_or(Color::BLACK)
}

/// The neutral scale, `neutral00` (white) to `neutral99` (black), in steps of 5.
fn neutral(step: u32) -> Color {
    const N: [&str; 21] = [
        "#ffffff", "#f4f7fd", "#e8ebf0", "#dbdee4", "#cfd2d7", "#c3c5cb", "#b7b9be", "#aaacb2",
        "#9ea0a5", "#929399", "#86878c", "#797b7f", "#6d6e73", "#616266", "#54555a", "#48494d",
        "#3c3c41", "#303034", "#232328", "#17171b", "#000000",
    ];
    hex(N[(step / 5).min(20) as usize])
}

fn accent(step: u32) -> Color {
    const A: [&str; 19] = [
        "#eff1f9", "#e0e4f2", "#d0d6ec", "#c0c9e6", "#b1bbdf", "#a1aed9", "#91a0d3", "#8292cc",
        "#7285c6", "#6578ba", "#5c6da9", "#536298", "#4a5787", "#404c76", "#374165", "#2e3654",
        "#252b43", "#1b2032", "#121521",
    ];
    hex(A[((step / 5).saturating_sub(1)).min(18) as usize])
}

/// tokens.ts: a dark token is the light one with less saturation and the
/// lightness turned over.
fn darken_neutral(c: Color) -> Color {
    c.modify_hsl(|s| s * 0.9, |l| 1.0 - l.powf(1.5))
}

fn darken_accent(c: Color) -> Color {
    c.modify_hsl(|s| s * 0.5, |l| (1.3 - l).min(1.0))
}

impl Theme {
    pub fn light() -> Self {
        Self {
            dark: false,
            palette: THEME_COLORS.iter().map(|c| hex(c)).collect(),
            background: Color::TRANSPARENT,
            text_primary: neutral(80),
            text_secondary: neutral(70),
            text_tertiary: neutral(60),
            border: neutral(30),
            axis_line: neutral(70),
            axis_tick: neutral(70),
            axis_label: neutral(70),
            split_line: neutral(15),
            minor_split_line: neutral(5),
            shadow: Color::rgba(0.0, 0.0, 0.0, 0.2),
            highlight: Color::from_u8(255, 231, 130, 0.8),
            disabled: neutral(20),
            tooltip_background: neutral(0),
            tooltip_border: neutral(15),
            zoom_fill: Color::from_u8(135, 175, 255, 0.2),
            zoom_handle: accent(40),
            zoom_shadow_line: accent(30),
            // zoom_handle is the selected shadow's line, accent40.
            zoom_shadow_area: accent(20).with_alpha(0.2),
            zoom_border: accent(10),
            surface: neutral(0),
            pointer_line: neutral(40),
            pointer_shadow: Color::from_u8(129, 130, 136, 0.2),
            font_size: 12.0,
            font_family: String::new(),
            shade: neutral(10),
            shade_emphasis: neutral(5),
        }
    }

    pub fn dark() -> Self {
        let l = Self::light();
        let n = darken_neutral;
        let a = darken_accent;
        Self {
            dark: true,
            palette: l.palette.clone(),
            background: Color::TRANSPARENT,
            text_primary: n(l.text_primary),
            text_secondary: n(l.text_secondary),
            text_tertiary: n(l.text_tertiary),
            border: n(l.border),
            axis_line: n(l.axis_line),
            axis_tick: n(l.axis_tick),
            axis_label: n(l.axis_label),
            split_line: n(l.split_line),
            minor_split_line: n(l.minor_split_line),
            shadow: l.shadow,
            highlight: Color::from_u8(255, 231, 130, 0.4),
            disabled: n(l.disabled),
            tooltip_background: n(neutral(5)),
            tooltip_border: n(l.tooltip_border),
            zoom_fill: Color::from_u8(135, 175, 255, 0.2),
            zoom_handle: a(accent(40)),
            zoom_shadow_line: a(accent(30)),
            zoom_shadow_area: a(accent(20)).with_alpha(0.2),
            zoom_border: a(accent(10)),
            surface: n(neutral(0)),
            pointer_line: n(neutral(40)),
            pointer_shadow: n(l.pointer_shadow),
            font_size: 12.0,
            font_family: String::new(),
            shade: n(neutral(10)),
            shade_emphasis: n(neutral(5)),
        }
    }

    /// `"light"`, `"dark"`, or a theme object: `{ "dark": bool, "color": [...],
    /// "backgroundColor", "textColor", "axisColor", "splitLineColor",
    /// "fontFamily" }`, each laid over the light or dark base. An app passes its palette here.
    pub fn from_value(value: &Value, system_dark: bool) -> Self {
        match value {
            Value::String(s) if s == "dark" => Self::dark(),
            Value::String(s) if s == "light" => Self::light(),
            Value::Object(o) => {
                let dark = o
                    .get("dark")
                    .and_then(Value::as_bool)
                    .unwrap_or(system_dark);
                let mut t = if dark { Self::dark() } else { Self::light() };
                t.overlay(value);
                t
            }
            _ => {
                if system_dark {
                    Self::dark()
                } else {
                    Self::light()
                }
            }
        }
    }

    /// Colours an option or theme object sets, over these.
    pub fn overlay(&mut self, value: &Value) {
        let color = |key: &str| {
            value
                .get(key)
                .and_then(Value::as_str)
                .and_then(Color::parse)
        };
        if let Some(list) = value.get("color").and_then(Value::as_array) {
            let p: Vec<Color> = list
                .iter()
                .filter_map(Value::as_str)
                .filter_map(Color::parse)
                .collect();
            if !p.is_empty() {
                self.palette = p;
            }
        }
        if let Some(c) = color("backgroundColor") {
            self.background = c;
        }
        if let Some(f) = value.get("fontFamily").and_then(Value::as_str) {
            self.font_family = f.to_owned();
        }
        if let Some(c) = color("textColor") {
            self.text_primary = c;
            self.text_secondary = c;
            self.text_tertiary = c;
            self.axis_label = c;
        }
        if let Some(c) = color("axisColor") {
            self.axis_line = c;
            self.axis_tick = c;
        }
        if let Some(c) = color("splitLineColor") {
            self.split_line = c;
        }
        if let Some(c) = color("surfaceColor") {
            self.surface = c;
        }
        if let Some(c) = color("tooltipBackgroundColor") {
            self.tooltip_background = c;
        }
        if let Some(c) = color("accentColor") {
            self.zoom_handle = c;
            self.zoom_shadow_line = c.with_alpha(0.6);
            self.zoom_fill = c.with_alpha(0.15);
            self.zoom_shadow_area = c.with_alpha(0.2);
        }
        if let Some(size) = value
            .get("fontSize")
            .and_then(Value::as_f64)
            .filter(|s| *s > 0.0)
        {
            self.font_size = size as f32;
        }
    }

    /// ECharts' `neutralNN` colour token in this theme: the light ramp, or
    /// that ramp darkened as the dark theme darkens it.
    pub fn neutral(&self, step: u32) -> Color {
        if self.dark {
            darken_neutral(neutral(step))
        } else {
            neutral(step)
        }
    }

    /// The size of text ECharts draws at `size` beside its plain text of 12.
    pub fn sized(&self, size: f32) -> f32 {
        size * self.font_size / 12.0
    }

    pub fn series_color(&self, index: usize) -> Color {
        if self.palette.is_empty() {
            Color::BLACK
        } else {
            self.palette[index % self.palette.len()]
        }
    }

    /// Text that reads on `fill`: the theme's own text, or white on a dark fill.
    pub fn text_on(&self, fill: Color) -> Color {
        if fill.luminance() < 0.4 {
            Color::WHITE
        } else {
            neutral(80)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_turns_neutrals_over() {
        let light = Theme::light();
        let dark = Theme::dark();
        assert!(dark.text_primary.luminance() > light.text_primary.luminance());
        assert!(dark.split_line.luminance() < light.split_line.luminance());
        assert_eq!(dark.palette, light.palette);
    }

    #[test]
    fn an_app_palette_lays_over() {
        let t = Theme::from_value(
            &serde_json::json!({"dark": true, "color": ["#ff0000"], "textColor": "#00ff00"}),
            false,
        );
        assert!(t.dark);
        assert_eq!(t.series_color(3), Color::parse("red").unwrap());
        assert_eq!(t.axis_label, Color::parse("lime").unwrap());
    }
}
