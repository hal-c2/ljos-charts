//! Placing boxes with `left`/`top`/`right`/`bottom`/`width`/`height`, and
//! the text templates of labels and tooltips.
//!
//! Ported from ECharts `src/util/layout.ts` (`getLayoutRect`, `positionElement`)
//! and `src/util/format.ts` (`formatTpl`), `src/scale/Time.ts` (the default
//! time labels, simplified to days, hours and minutes).

use crate::number::{add_commas, parse_percent, round};
use crate::scene::Rect;
use serde_json::Value;

/// `getLayoutRect`: where a box goes in `container`. `size` is the box's own
/// size, used when the option gives neither its size nor both its edges.
pub fn place(opt: &Value, container: Rect, size: (f64, f64)) -> Rect {
    let get = |k: &str| opt.get(k).filter(|v| !v.is_null());
    let (cw, ch) = (container.w, container.h);
    let mut width = get("width").and_then(|v| parse_percent(v, cw));
    let mut height = get("height").and_then(|v| parse_percent(v, ch));
    let left_v = get("left");
    let top_v = get("top");
    let right = get("right").and_then(|v| parse_percent(v, cw));
    let bottom = get("bottom").and_then(|v| parse_percent(v, ch));
    let word = |v: Option<&Value>| v.and_then(Value::as_str).map(str::to_owned);
    let left_word = word(left_v);
    let top_word = word(top_v);
    let mut left = match left_word.as_deref() {
        Some("left") => Some(0.0),
        Some("center") | Some("middle") | Some("right") => None,
        _ => left_v.and_then(|v| parse_percent(v, cw)),
    };
    let mut top = match top_word.as_deref() {
        Some("top") => Some(0.0),
        Some("middle") | Some("center") | Some("bottom") => None,
        _ => top_v.and_then(|v| parse_percent(v, ch)),
    };
    if width.is_none() {
        width = match (left, right) {
            (Some(l), Some(r)) => Some(cw - l - r),
            _ => Some(size.0),
        };
    }
    if height.is_none() {
        height = match (top, bottom) {
            (Some(t), Some(b)) => Some(ch - t - b),
            _ => Some(size.1),
        };
    }
    let (w, h) = (
        width.unwrap_or(0.0).max(0.0),
        height.unwrap_or(0.0).max(0.0),
    );
    match left_word.as_deref() {
        Some("center") | Some("middle") => left = Some((cw - w) / 2.0),
        Some("right") => left = Some(cw - w),
        _ => {}
    }
    match top_word.as_deref() {
        Some("middle") | Some("center") => top = Some((ch - h) / 2.0),
        Some("bottom") => top = Some(ch - h),
        _ => {}
    }
    let x = left.or(right.map(|r| cw - w - r)).unwrap_or(0.0);
    let y = top.or(bottom.map(|b| ch - h - b)).unwrap_or(0.0);
    Rect::new(container.x + x, container.y + y, w, h)
}

/// The value a template's `{value}`, `{c}` and the rest stand for.
#[derive(Clone, Debug, Default)]
pub struct Fields<'a> {
    /// `{a}`: the series name.
    pub series: &'a str,
    /// `{b}`: the item or category name.
    pub name: &'a str,
    /// `{c}` and `{value}`: the value as text.
    pub value: &'a str,
    /// `{d}`: the percentage, on a pie.
    pub percent: &'a str,
}

/// `formatTpl`, for the fields a JSON option can name.
pub fn template(tpl: &str, f: &Fields) -> String {
    tpl.replace("{value}", f.value)
        .replace("{a}", f.series)
        .replace("{b}", f.name)
        .replace("{c}", f.value)
        .replace("{d}", f.percent)
        .replace("{a0}", f.series)
        .replace("{b0}", f.name)
        .replace("{c0}", f.value)
}

/// A value axis's label: rounded to the ticks' precision, with thousands commas.
pub fn value_label(v: f64, precision: i32) -> String {
    let v = round(v, precision.max(0));
    add_commas(if v == 0.0 { 0.0 } else { v })
}

/// Days since 1970-01-01 to (year, month, day), Howard Hinnant's `civil_from_days`.
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let m = i64::from(m);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// `YYYY-MM-DD`, `YYYY/MM/DD` and `YYYY-MM-DD hh:mm[:ss]` as milliseconds
/// since 1970 (UTC), as a time axis reads them.
pub fn parse_date(s: &str) -> Option<f64> {
    let s = s.trim();
    let (date, time) = match s.split_once([' ', 'T']) {
        Some((d, t)) => (d, Some(t.trim_end_matches('Z'))),
        None => (s, None),
    };
    let mut it = date.split(['-', '/']);
    let y: i64 = it.next()?.parse().ok()?;
    let m: u32 = it.next().map_or(Some(1), |v| v.parse().ok())?;
    let d: u32 = it.next().map_or(Some(1), |v| v.parse().ok())?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) || date.len() < 4 {
        return None;
    }
    let mut ms = days_from_civil(y, m, d) as f64 * 86_400_000.0;
    if let Some(t) = time {
        let mut parts = t.split(':');
        let h: f64 = parts.next()?.parse().ok()?;
        let mi: f64 = parts.next().map_or(Some(0.0), |v| v.parse().ok())?;
        let se: f64 = parts.next().map_or(Some(0.0), |v| v.parse().ok())?;
        ms += ((h * 60.0 + mi) * 60.0 + se) * 1000.0;
    }
    Some(ms)
}

/// A time axis's label for `ms`, as coarse as `interval` allows.
pub fn time_label(ms: f64, interval: f64) -> String {
    let days = (ms / 86_400_000.0).floor() as i64;
    let (y, m, d) = civil(days);
    let in_day = ms - days as f64 * 86_400_000.0;
    let h = (in_day / 3_600_000.0).floor() as u32;
    let mi = ((in_day % 3_600_000.0) / 60_000.0).floor() as u32;
    if interval >= 86_400_000.0 * 300.0 {
        format!("{y}")
    } else if interval >= 86_400_000.0 * 28.0 {
        format!("{y}-{m:02}")
    } else if interval >= 86_400_000.0 {
        format!("{m:02}-{d:02}")
    } else {
        format!("{h:02}:{mi:02}")
    }
}

/// A full date for a tooltip.
pub fn time_text(ms: f64) -> String {
    let days = (ms / 86_400_000.0).floor() as i64;
    let (y, m, d) = civil(days);
    let in_day = ms - days as f64 * 86_400_000.0;
    if in_day == 0.0 {
        format!("{y}-{m:02}-{d:02}")
    } else {
        let h = (in_day / 3_600_000.0).floor() as u32;
        let mi = ((in_day % 3_600_000.0) / 60_000.0).floor() as u32;
        format!("{y}-{m:02}-{d:02} {h:02}:{mi:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_default_grid() {
        let r = place(
            &json!({"left": "15%", "top": 65, "right": "10%", "bottom": 80}),
            Rect::new(0.0, 0.0, 600.0, 400.0),
            (0.0, 0.0),
        );
        assert_eq!(r, Rect::new(90.0, 65.0, 450.0, 255.0));
    }

    #[test]
    fn centred_boxes() {
        let r = place(
            &json!({"left": "center", "bottom": 15}),
            Rect::new(0.0, 0.0, 600.0, 400.0),
            (100.0, 20.0),
        );
        assert_eq!(r, Rect::new(250.0, 365.0, 100.0, 20.0));
    }

    #[test]
    fn templates() {
        let f = Fields {
            series: "S",
            name: "Mon",
            value: "12",
            percent: "40",
        };
        assert_eq!(template("{a}: {b} {c} ({d}%)", &f), "S: Mon 12 (40%)");
        assert_eq!(template("{value} °C", &f), "12 °C");
    }

    #[test]
    fn dates_round_trip() {
        let ms = parse_date("2024-03-05").unwrap();
        assert_eq!(time_text(ms), "2024-03-05");
        assert_eq!(time_label(ms + 3_600_000.0 * 13.5, 3_600_000.0), "13:30");
    }
}
