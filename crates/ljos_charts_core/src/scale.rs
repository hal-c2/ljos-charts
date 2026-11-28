//! Scales: what a value axis spans and where its ticks are, and the bands of
//! a category axis.
//!
//! Ported from ECharts `src/scale/Interval.ts` (`getTicks`,
//! `calcNiceTicks`, `calcNiceExtent`), `src/scale/helper.ts`
//! (`intervalScaleNiceTicks`, `intervalScaleEnsureValidExtent`),
//! `src/scale/Ordinal.ts` and `src/coord/axisHelper.ts` (`niceScaleExtent`).

use crate::number::{interval_precision, nice, round};

/// What an axis's option fixes of its extent.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Fixed {
    pub min: Option<f64>,
    pub max: Option<f64>,
}

/// A value scale with nice ticks.
#[derive(Clone, Debug, PartialEq)]
pub struct IntervalScale {
    pub extent: [f64; 2],
    pub interval: f64,
    pub precision: i32,
    nice_tick_extent: [f64; 2],
}

impl IntervalScale {
    /// The scale of data spanning `data`, as `niceScaleExtent` makes it.
    /// `include_zero` is a value axis's `scale: false`.
    pub fn nice(
        data: [f64; 2],
        fixed: Fixed,
        include_zero: bool,
        split_number: u32,
        min_interval: Option<f64>,
    ) -> Self {
        let mut extent = data;
        if !extent[0].is_finite() || !extent[1].is_finite() {
            extent = [0.0, 1.0];
        }
        if include_zero {
            if extent[0] > 0.0 && extent[1] > 0.0 && fixed.min.is_none() {
                extent[0] = 0.0;
            }
            if extent[0] < 0.0 && extent[1] < 0.0 && fixed.max.is_none() {
                extent[1] = 0.0;
            }
        }
        if let Some(min) = fixed.min {
            extent[0] = min;
        }
        if let Some(max) = fixed.max {
            extent[1] = max;
        }
        if extent[0] > extent[1] {
            extent.swap(0, 1);
        }
        // intervalScaleEnsureValidExtent
        if extent[0] == extent[1] {
            if extent[0] != 0.0 {
                let expand = extent[0].abs();
                if fixed.max.is_none() {
                    extent[1] += expand / 2.0;
                }
                if fixed.min.is_none() {
                    extent[0] -= expand / 2.0;
                }
            } else {
                extent[1] = 1.0;
            }
        }
        let split = f64::from(split_number.max(1));
        let ticks = |extent: [f64; 2]| {
            let span = extent[1] - extent[0];
            let mut interval = nice(span / split, true);
            if let Some(min) = min_interval {
                interval = interval.max(min);
            }
            let precision = interval_precision(interval);
            let nice_extent = [
                round((extent[0] / interval).ceil() * interval, precision),
                round((extent[1] / interval).floor() * interval, precision),
            ];
            (interval, precision, nice_extent)
        };
        let (interval, precision, nice_extent) = ticks(extent);
        // An end the option leaves free goes out to a tick. The interval and
        // the ticks stay those of the data's own extent
        // (`coord/axisNiceTicks.ts`, then `updateIntervalOrLogScaleForNiceOrAligned`),
        // so 0–310 is 0, 50 … 350, not 0, 100, 200, 300, 350.
        if fixed.min.is_none() {
            extent[0] = round((extent[0] / interval).floor() * interval, precision);
        }
        if fixed.max.is_none() {
            extent[1] = round((extent[1] / interval).ceil() * interval, precision);
        }
        Self {
            extent,
            interval,
            precision,
            nice_tick_extent: nice_extent,
        }
    }

    /// The tick values, from the start of the extent to its end.
    pub fn ticks(&self) -> Vec<f64> {
        let mut out = Vec::new();
        let [start, end] = self.extent;
        let [nice_start, nice_end] = self.nice_tick_extent;
        if start < nice_start {
            out.push(start);
        }
        let mut tick = nice_start;
        let mut guard = 0;
        while tick <= nice_end + self.interval * 1e-9 && guard < 10_000 {
            out.push(tick.min(nice_end));
            tick = round(tick + self.interval, self.precision);
            guard += 1;
        }
        if out.last().is_none_or(|&last| last < end) {
            out.push(end);
        }
        out
    }

    /// Where `value` is in the extent, 0 at its start and 1 at its end.
    pub fn normalize(&self, value: f64) -> f64 {
        let span = self.extent[1] - self.extent[0];
        if span == 0.0 {
            0.5
        } else {
            (value - self.extent[0]) / span
        }
    }

    pub fn scale(&self, t: f64) -> f64 {
        self.extent[0] + t * (self.extent[1] - self.extent[0])
    }
}

/// The scale of an axis.
#[derive(Clone, Debug, PartialEq)]
pub enum Scale {
    Value(IntervalScale),
    /// Categories `0..count`, each a band when the axis has a boundary gap.
    Category {
        count: usize,
        boundary_gap: bool,
    },
}

impl Scale {
    /// Where `value` (a category's index on a category axis) lies, 0 to 1.
    pub fn normalize(&self, value: f64) -> f64 {
        match self {
            Scale::Value(s) => s.normalize(value),
            Scale::Category {
                count,
                boundary_gap,
            } => {
                let n = *count as f64;
                if *boundary_gap {
                    if n == 0.0 { 0.5 } else { (value + 0.5) / n }
                } else if n <= 1.0 {
                    0.5
                } else {
                    value / (n - 1.0)
                }
            }
        }
    }

    /// The value at `t` of the way along (the nearest index on a category axis).
    pub fn value_at(&self, t: f64) -> f64 {
        match self {
            Scale::Value(s) => s.scale(t),
            Scale::Category {
                count,
                boundary_gap,
            } => {
                let n = *count as f64;
                if n == 0.0 {
                    return 0.0;
                }
                let raw = if *boundary_gap {
                    t * n - 0.5
                } else {
                    t * (n - 1.0)
                };
                raw.round().clamp(0.0, n - 1.0)
            }
        }
    }

    /// The width of one band as a share of the axis.
    pub fn band(&self) -> f64 {
        match self {
            Scale::Value(_) => 0.0,
            Scale::Category {
                count,
                boundary_gap,
            } => {
                let n = *count as f64;
                if *boundary_gap {
                    1.0 / n.max(1.0)
                } else {
                    1.0 / (n - 1.0).max(1.0)
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn value_axis_of_echarts_first_example() {
        // [5, 20, 36, 10, 10, 20] gives 0..40 by 10 in ECharts.
        let s = IntervalScale::nice([5.0, 36.0], Fixed::default(), true, 5, None);
        assert_eq!(s.extent, [0.0, 40.0]);
        assert_eq!(s.interval, 10.0);
        assert_eq!(s.ticks(), vec![0.0, 10.0, 20.0, 30.0, 40.0]);
    }

    #[test]
    fn line_example_extent() {
        // [820, 932, 901, 934, 1290, 1330, 1320] gives 0..1500 by 300.
        let s = IntervalScale::nice([820.0, 1330.0], Fixed::default(), true, 5, None);
        assert_eq!(s.extent, [0.0, 1500.0]);
        assert_eq!(s.interval, 300.0);
    }

    #[test]
    fn widening_to_a_tick_keeps_the_interval() {
        // 0..310 in ECharts: 0..350 by 50, never a lone 350 after 300 by 100.
        let s = IntervalScale::nice([82.0, 310.0], Fixed::default(), true, 5, None);
        assert_eq!(s.extent, [0.0, 350.0]);
        assert_eq!(
            s.ticks(),
            vec![0.0, 50.0, 100.0, 150.0, 200.0, 250.0, 300.0, 350.0]
        );
    }

    #[test]
    fn a_fixed_end_keeps_its_value_and_gets_a_tick() {
        let s = IntervalScale::nice(
            [0.0, 93.0],
            Fixed {
                min: None,
                max: Some(95.0),
            },
            true,
            5,
            None,
        );
        assert_eq!(s.extent[1], 95.0);
        assert_eq!(s.ticks().last(), Some(&95.0));
    }

    #[test]
    fn one_value_still_spans() {
        let s = IntervalScale::nice([7.0, 7.0], Fixed::default(), false, 5, None);
        assert!(s.extent[0] < 7.0 && s.extent[1] > 7.0);
    }

    #[test]
    fn categories_are_bands() {
        let s = Scale::Category {
            count: 4,
            boundary_gap: true,
        };
        assert_eq!(s.normalize(0.0), 0.125);
        assert_eq!(s.value_at(0.9), 3.0);
        let s = Scale::Category {
            count: 5,
            boundary_gap: false,
        };
        assert_eq!(s.normalize(4.0), 1.0);
    }
}
