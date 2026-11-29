//! Number arithmetic of axes and labels.
//!
//! Ported from ECharts `src/util/number.ts` (`nice`, `round`,
//! `getPrecision`, `quantityExponent`, `parsePercent`), `src/scale/helper.ts`
//! (`getIntervalPrecision`, `increaseInterval`) and `src/util/format.ts`
//! (`addCommas`).

/// `round(x, precision)`: `x` to `precision` decimals, through text as
/// `toFixed` does, so `0.1 + 0.2` reads back as `0.3`.
pub fn round(x: f64, precision: i32) -> f64 {
    let precision = precision.clamp(0, 20) as usize;
    format!("{x:.precision$}").parse().unwrap_or(x)
}

/// JavaScript's `x.toFixed(digits)`: a tie rounds away from zero, where
/// Rust's formatting rounds it to even.
pub fn to_fixed(x: f64, digits: usize) -> String {
    if !x.is_finite() {
        return js_number(x);
    }
    let digits = digits.min(100);
    // The value written far enough out to see whether it sits on a tie:
    // a 5 then nothing but zeros, or more than that, rounds up.
    let long = format!("{:.*}", digits + 40, x.abs());
    let cut = long.len() - 40;
    let rest = &long[cut..];
    let up = rest.starts_with('5') && rest[1..].bytes().all(|b| b == b'0');
    let s = if up {
        let step = 10f64.powi(-(digits as i32));
        let kept: f64 = long[..cut].trim_end_matches('.').parse().unwrap_or(0.0);
        format!("{:.*}", digits, kept + step)
    } else {
        format!("{:.*}", digits, x.abs())
    };
    // `(-0.2).toFixed(0)` is "-0" in JavaScript too.
    if x < 0.0 { format!("-{s}") } else { s }
}

/// The exponent of `val` written as `f × 10^e` with `1 <= f < 10`.
pub fn quantity_exponent(val: f64) -> i32 {
    if val == 0.0 {
        return 0;
    }
    let mut exp = (val.ln() / std::f64::consts::LN_10).floor() as i32;
    if val / 10f64.powi(exp) >= 10.0 {
        exp += 1;
    }
    exp
}

/// How many decimals `val` has.
pub fn precision(val: f64) -> i32 {
    if val.is_nan() {
        return 0;
    }
    if val > 1e-14 {
        let mut e = 1.0;
        for i in 0..15 {
            if (val * e).round() / e == val {
                return i;
            }
            e *= 10.0;
        }
    }
    let text = format!("{val}");
    match text.split_once('.') {
        Some((_, d)) => d.len() as i32,
        None => 0,
    }
}

/// `nice(val, round)`: a number near `val` that is 1, 2, 3 or 5 times a
/// power of ten.
pub fn nice(val: f64, rounding: bool) -> f64 {
    let exponent = quantity_exponent(val);
    let exp10 = 10f64.powi(exponent);
    let f = val / exp10;
    let nf = if rounding {
        if f < 1.5 {
            1.0
        } else if f < 2.5 {
            2.0
        } else if f < 4.0 {
            3.0
        } else if f < 7.0 {
            5.0
        } else {
            10.0
        }
    } else if f < 1.0 {
        1.0
    } else if f < 2.0 {
        2.0
    } else if f < 3.0 {
        3.0
    } else if f < 5.0 {
        5.0
    } else {
        10.0
    };
    round(nf * exp10, -exponent)
}

/// Two more decimals than the interval has, for the ticks made with it.
pub fn interval_precision(interval: f64) -> i32 {
    precision(interval) + 2
}

/// The next nice interval up: 1 → 2, 2 → 3, 3 → 5, 5 → 10.
pub fn increase_interval(interval: f64) -> f64 {
    let exponent = quantity_exponent(interval);
    let exp10 = 10f64.powi(exponent);
    let mut f = (interval / exp10).round();
    if f == 0.0 {
        f = 1.0;
    } else if f == 2.0 {
        f = 3.0;
    } else if f == 3.0 {
        f = 5.0;
    } else {
        f *= 2.0;
    }
    round(f * exp10, -exponent)
}

/// A length written as a number or as a percentage of `all`.
pub fn parse_percent(value: &serde_json::Value, all: f64) -> Option<f64> {
    match value {
        serde_json::Value::Number(n) => n.as_f64(),
        serde_json::Value::String(s) => {
            let s = s.trim();
            match s {
                "center" | "middle" => Some(all / 2.0),
                _ => {
                    if let Some(pc) = s.strip_suffix('%') {
                        pc.trim().parse::<f64>().ok().map(|p| p / 100.0 * all)
                    } else {
                        s.parse::<f64>().ok()
                    }
                }
            }
        }
        _ => None,
    }
}

/// `addCommas`: thousands separated by commas, the decimals left alone.
pub fn add_commas(x: f64) -> String {
    if !x.is_finite() {
        return "-".into();
    }
    let text = js_number(x);
    let (int, frac) = match text.split_once('.') {
        Some((i, f)) => (i.to_owned(), Some(f.to_owned())),
        None => (text.clone(), None),
    };
    let (sign, digits) = match int.strip_prefix('-') {
        Some(d) => ("-", d.to_owned()),
        None => ("", int),
    };
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    match frac {
        Some(f) => format!("{sign}{out}.{f}"),
        None => format!("{sign}{out}"),
    }
}

/// A number as JavaScript's `String(x)` writes it in the ranges a chart meets.
pub fn js_number(x: f64) -> String {
    if x.is_nan() {
        return "NaN".into();
    }
    if x == x.trunc() && x.abs() < 1e21 {
        return format!("{}", x as i64);
    }
    let text = format!("{x}");
    // Rust prints the shortest text that reads back, as JavaScript does.
    text
}

#[cfg(test)]
mod tests {
    #[test]
    fn to_fixed_rounds_a_tie_away_from_zero_as_javascript_does() {
        assert_eq!(super::to_fixed(2.5, 0), "3");
        assert_eq!(super::to_fixed(-2.5, 0), "-3");
        assert_eq!(super::to_fixed(1.005, 2), "1.00");
        assert_eq!(super::to_fixed(0.125, 2), "0.13");
        assert_eq!(super::to_fixed(40.0, 0), "40");
        assert_eq!(super::to_fixed(-0.2, 0), "-0");
        assert_eq!(super::to_fixed(12.34, 1), "12.3");
    }

    use super::*;

    #[test]
    fn nice_numbers() {
        assert_eq!(nice(0.005_432_1, true), 0.005);
        assert_eq!(nice(987.123_45, true), 1000.0);
        assert_eq!(nice(0.0, true), 1.0);
        assert_eq!(nice(23.0, true), 20.0);
        assert_eq!(nice(23.0, false), 30.0);
    }

    #[test]
    fn precision_of_numbers() {
        assert_eq!(precision(0.25), 2);
        assert_eq!(precision(100.0), 0);
        assert_eq!(interval_precision(0.5), 3);
    }

    #[test]
    fn commas() {
        assert_eq!(add_commas(1_234_567.5), "1,234,567.5");
        assert_eq!(add_commas(-1000.0), "-1,000");
        assert_eq!(add_commas(12.0), "12");
    }

    #[test]
    fn percent() {
        assert_eq!(parse_percent(&serde_json::json!("50%"), 300.0), Some(150.0));
        assert_eq!(parse_percent(&serde_json::json!(20), 300.0), Some(20.0));
    }
}
