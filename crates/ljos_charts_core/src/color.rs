//! CSS colours, and the HSL arithmetic ECharts' themes are made with.
//!
//! Ported from ZRender `src/tool/color.ts` (`parse`, `rgba2hsla`,
//! `hsla2rgba`, `modifyHSL`, `modifyAlpha`, `lerp`).

/// A colour with straight (not premultiplied) alpha, each channel 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Color {
    pub const TRANSPARENT: Color = Color::rgba(0.0, 0.0, 0.0, 0.0);
    pub const BLACK: Color = Color::rgba(0.0, 0.0, 0.0, 1.0);
    pub const WHITE: Color = Color::rgba(1.0, 1.0, 1.0, 1.0);

    pub const fn rgba(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    pub fn from_u8(r: u8, g: u8, b: u8, a: f32) -> Self {
        Self::rgba(
            f32::from(r) / 255.0,
            f32::from(g) / 255.0,
            f32::from(b) / 255.0,
            a.clamp(0.0, 1.0),
        )
    }

    /// The colour a CSS string names, or `None` for one it does not.
    pub fn parse(text: &str) -> Option<Self> {
        let s = text.trim().to_ascii_lowercase();
        if let Some(hex) = s.strip_prefix('#') {
            return parse_hex(hex);
        }
        if let Some(body) = s.strip_suffix(')') {
            let (name, args) = body.split_once('(')?;
            let parts: Vec<&str> = args
                .split([',', ' ', '/'])
                .filter(|p| !p.is_empty())
                .collect();
            return match name.trim() {
                "rgb" | "rgba" => {
                    let channel = |p: &str| -> Option<f32> {
                        if let Some(pc) = p.strip_suffix('%') {
                            Some(pc.parse::<f32>().ok()? / 100.0)
                        } else {
                            Some(p.parse::<f32>().ok()? / 255.0)
                        }
                    };
                    let a = parts.get(3).map_or(Some(1.0), |p| alpha(p))?;
                    Some(Self::rgba(
                        channel(parts.first()?)?.clamp(0.0, 1.0),
                        channel(parts.get(1)?)?.clamp(0.0, 1.0),
                        channel(parts.get(2)?)?.clamp(0.0, 1.0),
                        a,
                    ))
                }
                "hsl" | "hsla" => {
                    let h = parts.first()?.trim_end_matches("deg").parse::<f32>().ok()?;
                    let s = parts.get(1)?.trim_end_matches('%').parse::<f32>().ok()? / 100.0;
                    let l = parts.get(2)?.trim_end_matches('%').parse::<f32>().ok()? / 100.0;
                    let a = parts.get(3).map_or(Some(1.0), |p| alpha(p))?;
                    Some(
                        Hsla {
                            h: h / 360.0,
                            s,
                            l,
                            a,
                        }
                        .to_rgba(),
                    )
                }
                _ => None,
            };
        }
        named(&s)
    }

    pub fn with_alpha(self, a: f32) -> Self {
        Self {
            a: a.clamp(0.0, 1.0),
            ..self
        }
    }

    /// The colour faded by `opacity` (0 to 1), as a mark's `opacity` does.
    pub fn faded(self, opacity: f32) -> Self {
        Self {
            a: (self.a * opacity).clamp(0.0, 1.0),
            ..self
        }
    }

    pub fn lerp(self, to: Color, t: f32) -> Self {
        let m = |a: f32, b: f32| a + (b - a) * t;
        Self::rgba(
            m(self.r, to.r),
            m(self.g, to.g),
            m(self.b, to.b),
            m(self.a, to.a),
        )
    }

    pub fn to_hsla(self) -> Hsla {
        let (r, g, b) = (self.r, self.g, self.b);
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let delta = max - min;
        let l = (max + min) / 2.0;
        if delta == 0.0 {
            return Hsla {
                h: 0.0,
                s: 0.0,
                l,
                a: self.a,
            };
        }
        let s = if l < 0.5 {
            delta / (max + min)
        } else {
            delta / (2.0 - max - min)
        };
        let dr = ((max - r) / 6.0 + delta / 2.0) / delta;
        let dg = ((max - g) / 6.0 + delta / 2.0) / delta;
        let db = ((max - b) / 6.0 + delta / 2.0) / delta;
        let mut h = if r == max {
            db - dg
        } else if g == max {
            1.0 / 3.0 + dr - db
        } else {
            2.0 / 3.0 + dg - dr
        };
        if h < 0.0 {
            h += 1.0;
        }
        if h > 1.0 {
            h -= 1.0;
        }
        Hsla { h, s, l, a: self.a }
    }

    /// `modifyHSL`: each of `s` and `l` changed by a function of itself.
    pub fn modify_hsl(self, s: impl Fn(f32) -> f32, l: impl Fn(f32) -> f32) -> Self {
        let mut hsla = self.to_hsla();
        hsla.s = s(hsla.s).clamp(0.0, 1.0);
        hsla.l = l(hsla.l).clamp(0.0, 1.0);
        hsla.to_rgba()
    }

    /// Relative luminance (WCAG 2), for choosing a label colour that reads on a fill.
    pub fn luminance(self) -> f32 {
        let lin = |c: f32| {
            if c <= 0.039_28 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * lin(self.r) + 0.7152 * lin(self.g) + 0.0722 * lin(self.b)
    }

    /// `rgba(r,g,b,a)`, as CSS writes it.
    pub fn css(self) -> String {
        let c = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        format!(
            "rgba({},{},{},{})",
            c(self.r),
            c(self.g),
            c(self.b),
            round3(self.a)
        )
    }
}

fn round3(v: f32) -> f32 {
    (v * 1000.0).round() / 1000.0
}

fn alpha(p: &str) -> Option<f32> {
    if let Some(pc) = p.strip_suffix('%') {
        Some((pc.parse::<f32>().ok()? / 100.0).clamp(0.0, 1.0))
    } else {
        Some(p.parse::<f32>().ok()?.clamp(0.0, 1.0))
    }
}

fn parse_hex(hex: &str) -> Option<Color> {
    let digit = |c: u8| -> Option<u8> { (c as char).to_digit(16).map(|d| d as u8) };
    let b = hex.as_bytes();
    let pair = |i: usize| -> Option<u8> { Some(digit(b[i])? * 16 + digit(b[i + 1])?) };
    let single = |i: usize| -> Option<u8> { Some(digit(b[i])? * 17) };
    match b.len() {
        3 => Some(Color::from_u8(single(0)?, single(1)?, single(2)?, 1.0)),
        4 => Some(Color::from_u8(
            single(0)?,
            single(1)?,
            single(2)?,
            f32::from(single(3)?) / 255.0,
        )),
        6 => Some(Color::from_u8(pair(0)?, pair(2)?, pair(4)?, 1.0)),
        8 => Some(Color::from_u8(
            pair(0)?,
            pair(2)?,
            pair(4)?,
            f32::from(pair(6)?) / 255.0,
        )),
        _ => None,
    }
}

fn named(name: &str) -> Option<Color> {
    let hex = match name {
        "transparent" => return Some(Color::TRANSPARENT),
        "black" => "000000",
        "white" => "ffffff",
        "red" => "ff0000",
        "green" => "008000",
        "lime" => "00ff00",
        "blue" => "0000ff",
        "yellow" => "ffff00",
        "orange" => "ffa500",
        "purple" => "800080",
        "gray" | "grey" => "808080",
        "silver" => "c0c0c0",
        "navy" => "000080",
        "teal" => "008080",
        "maroon" => "800000",
        "olive" => "808000",
        "aqua" | "cyan" => "00ffff",
        "fuchsia" | "magenta" => "ff00ff",
        "pink" => "ffc0cb",
        "brown" => "a52a2a",
        "gold" => "ffd700",
        "steelblue" => "4682b4",
        "lightsteelblue" => "b0c4de",
        "tomato" => "ff6347",
        "orangered" => "ff4500",
        "crimson" => "dc143c",
        "darkgray" | "darkgrey" => "a9a9a9",
        "lightgray" | "lightgrey" => "d3d3d3",
        "skyblue" => "87ceeb",
        "indigo" => "4b0082",
        "violet" => "ee82ee",
        "coral" => "ff7f50",
        "salmon" => "fa8072",
        "khaki" => "f0e68c",
        "chocolate" => "d2691e",
        "seagreen" => "2e8b57",
        "slategray" | "slategrey" => "708090",
        _ => return None,
    };
    parse_hex(hex)
}

/// A colour as hue, saturation and lightness, each 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hsla {
    pub h: f32,
    pub s: f32,
    pub l: f32,
    pub a: f32,
}

impl Hsla {
    pub fn to_rgba(self) -> Color {
        let Hsla { h, s, l, a } = self;
        let m2 = if l <= 0.5 {
            l * (s + 1.0)
        } else {
            l + s - l * s
        };
        let m1 = l * 2.0 - m2;
        let hue = |mut h: f32| {
            if h < 0.0 {
                h += 1.0;
            }
            if h > 1.0 {
                h -= 1.0;
            }
            if h * 6.0 < 1.0 {
                m1 + (m2 - m1) * h * 6.0
            } else if h * 2.0 < 1.0 {
                m2
            } else if h * 3.0 < 2.0 {
                m1 + (m2 - m1) * (2.0 / 3.0 - h) * 6.0
            } else {
                m1
            }
        };
        Color::rgba(
            hue(h + 1.0 / 3.0).clamp(0.0, 1.0),
            hue(h).clamp(0.0, 1.0),
            hue(h - 1.0 / 3.0).clamp(0.0, 1.0),
            a,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_what_css_writes() {
        assert_eq!(Color::parse("#fff"), Some(Color::WHITE));
        assert_eq!(
            Color::parse("#5070dd").map(|c| (c.r * 255.0).round()),
            Some(80.0)
        );
        assert_eq!(Color::parse("rgba(0, 0, 0, 0.2)").map(|c| c.a), Some(0.2));
        assert_eq!(Color::parse("red"), Some(Color::rgba(1.0, 0.0, 0.0, 1.0)));
        assert_eq!(Color::parse("nonsense"), None);
    }

    #[test]
    fn hsl_round_trips() {
        let c = Color::parse("#5070dd").unwrap();
        let back = c.to_hsla().to_rgba();
        assert!((c.r - back.r).abs() < 1e-4 && (c.b - back.b).abs() < 1e-4);
    }
}
