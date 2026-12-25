//! dataZoom: the slider under a grid, and zooming inside it with the wheel
//! and a drag.
//!
//! Ported from ECharts `src/component/dataZoom/SliderZoomView.ts` (the
//! frame, the data shadow, the filler, handles, move handle, labels and the
//! brush), `SliderZoomModel.ts` (defaults), `InsideZoomView.ts` and
//! `roams.ts` (the wheel zooms about the pointer, a drag pans),
//! `src/component/helper/sliderMove.ts` (moving a window inside its bounds
//! with `minSpan` and `maxSpan`) and `DataZoomModel.ts` (which axes a
//! dataZoom controls; `start`/`end` percentages).

use crate::model::{AxisKey, Ctx, GridInfo, Layout};
use crate::option::{list, num, text};
use crate::scene::{Align, Baseline, Fill, Path, Point, Rect, Scene, Stroke, Text};
use serde_json::Value;
use std::collections::BTreeMap;

/// The slider ECharts draws: 30 high, 15 from the bottom, 7 more for the move handle.
pub const FILLER_SIZE: f64 = 30.0;
pub const MOVE_HANDLE: f64 = 7.0;
pub const EDGE_GAP: f64 = 15.0;

/// A slider as laid out.
#[derive(Clone, Debug, PartialEq)]
pub struct SliderInfo {
    /// Which `dataZoom` it is.
    pub index: usize,
    pub axes: Vec<AxisKey>,
    pub frame: Rect,
    pub horizontal: bool,
    /// The window, in percent.
    pub window: [f64; 2],
    /// How thick the handle beside the frame that moves the window is; 0
    /// for none.
    pub move_handle: f64,
}

impl SliderInfo {
    /// The window's edges in pixels along the slider.
    pub fn edges(&self) -> [f64; 2] {
        let (a, len) = if self.horizontal {
            (self.frame.x, self.frame.w)
        } else {
            (self.frame.y, self.frame.h)
        };
        [
            a + self.window[0] / 100.0 * len,
            a + self.window[1] / 100.0 * len,
        ]
    }
    /// Percent along the slider at pixel `p`.
    pub fn percent_at(&self, p: Point) -> f64 {
        let (a, len, v) = if self.horizontal {
            (self.frame.x, self.frame.w, p.x)
        } else {
            (self.frame.y, self.frame.h, p.y)
        };
        if len <= 0.0 {
            0.0
        } else {
            ((v - a) / len * 100.0).clamp(0.0, 100.0)
        }
    }
    /// Pixels per percent.
    pub fn px_per_percent(&self) -> f64 {
        (if self.horizontal {
            self.frame.w
        } else {
            self.frame.h
        }) / 100.0
    }
    /// Which part of the slider is at `p`.
    pub fn part_at(&self, p: Point) -> Option<SliderPart> {
        let grab = self.frame.inset(-6.0);
        let move_band = if self.horizontal {
            Rect::new(
                self.frame.x,
                self.frame.bottom(),
                self.frame.w,
                self.move_handle + 2.0,
            )
        } else {
            Rect::new(
                self.frame.right(),
                self.frame.y,
                self.move_handle + 2.0,
                self.frame.h,
            )
        };
        if !grab.contains(p) && !(self.move_handle > 0.0 && move_band.contains(p)) {
            return None;
        }
        let [a, b] = self.edges();
        let v = if self.horizontal { p.x } else { p.y };
        if (v - a).abs() <= 6.0 {
            return Some(SliderPart::Handle(0));
        }
        if (v - b).abs() <= 6.0 {
            return Some(SliderPart::Handle(1));
        }
        if v > a && v < b {
            return Some(SliderPart::Filler);
        }
        Some(SliderPart::Track)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SliderPart {
    /// The start (0) or end (1) handle.
    Handle(usize),
    /// The selected window, which a drag pans.
    Filler,
    /// The rest, where a drag brushes a new window.
    Track,
}

/// What a dataZoom option asks for.
#[derive(Clone, Debug, PartialEq)]
pub struct Zoom {
    pub index: usize,
    pub inside: bool,
    pub axes: Vec<AxisKey>,
    pub start: f64,
    pub end: f64,
    pub min_span: f64,
    pub max_span: f64,
    pub lock: bool,
    /// `startValue` and `endValue`: the window in the axis's own values (a
    /// category may be named), which a layout turns into percent.
    pub start_value: Option<Value>,
    pub end_value: Option<Value>,
    pub opt: Value,
}

/// What a dataZoom does with an item outside its window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilterMode {
    /// Takes out an item with any value outside.
    Filter,
    /// Takes out an item whose values are all outside, on one side.
    Weak,
    /// Leaves it with no value.
    Empty,
    /// Draws it still.
    None,
}

/// The `filterMode` of the first dataZoom on `axis`.
pub fn filter_mode(option: &Value, axis: &str) -> FilterMode {
    let zoom = zooms(option)
        .into_iter()
        .find(|z| z.axes.iter().any(|a| a == axis));
    match zoom.as_ref().and_then(|z| text(&z.opt, "filterMode")) {
        Some("weakFilter") => FilterMode::Weak,
        Some("empty") => FilterMode::Empty,
        Some("none") => FilterMode::None,
        _ => FilterMode::Filter,
    }
}

fn indices(v: Option<&Value>) -> Option<Vec<usize>> {
    match v? {
        Value::Number(n) => Some(vec![n.as_u64()? as usize]),
        Value::Array(a) => Some(
            a.iter()
                .filter_map(Value::as_u64)
                .map(|n| n as usize)
                .collect(),
        ),
        _ => None,
    }
}

/// Every dataZoom of an option.
pub fn zooms(option: &Value) -> Vec<Zoom> {
    list(option, "dataZoom")
        .into_iter()
        .enumerate()
        .map(|(index, z)| {
            let inside = text(z, "type") == Some("inside");
            let xs = indices(z.get("xAxisIndex"));
            let ys = indices(z.get("yAxisIndex"));
            let mut axes: Vec<AxisKey> = Vec::new();
            match (&xs, &ys) {
                (None, None) => {
                    // `_fillAutoTargetAxisByOrient`: the first axis along it,
                    // and the others that way in the same grid.
                    let (key, d) = if text(z, "orient") == Some("vertical") {
                        ("yAxis", 'y')
                    } else {
                        ("xAxis", 'x')
                    };
                    let all = list(option, key);
                    let grid = |a: &Value| num(a, "gridIndex").unwrap_or(0.0);
                    let first = all.first().map_or(0.0, |a| grid(a));
                    axes.push(format!("{d}0"));
                    axes.extend(
                        (1..all.len())
                            .filter(|i| grid(all[*i]) == first)
                            .map(|i| format!("{d}{i}")),
                    );
                }
                _ => {
                    axes.extend(xs.unwrap_or_default().into_iter().map(|i| format!("x{i}")));
                    axes.extend(ys.unwrap_or_default().into_iter().map(|i| format!("y{i}")));
                }
            }
            let min_span = num(z, "minSpan").unwrap_or(0.0).clamp(0.0, 100.0);
            Zoom {
                index,
                inside,
                axes,
                start: num(z, "start").unwrap_or(0.0),
                end: num(z, "end").unwrap_or(100.0),
                min_span,
                // Never under the least.
                max_span: num(z, "maxSpan").unwrap_or(100.0).clamp(min_span, 100.0),
                lock: crate::option::flag(z, "zoomLock").unwrap_or(false),
                start_value: z.get("startValue").filter(|v| !v.is_null()).cloned(),
                end_value: z.get("endValue").filter(|v| !v.is_null()).cloned(),
                opt: z.clone(),
            }
        })
        .collect()
}

/// The windows an option sets in percent, per axis. A window set by value is
/// left to the layout, which knows the axis's extent.
pub fn windows(option: &Value) -> BTreeMap<AxisKey, [f64; 2]> {
    let mut out = BTreeMap::new();
    for z in zooms(option) {
        if z.start_value.is_some() || z.end_value.is_some() {
            continue;
        }
        for a in &z.axes {
            out.insert(a.clone(), [z.start.min(z.end), z.start.max(z.end)]);
        }
    }
    out
}

/// `sliderMove`: a window kept inside 0–100 and its span inside `[min, max]`.
pub fn clamp_window(w: [f64; 2], min_span: f64, max_span: f64) -> [f64; 2] {
    let (mut a, mut b) = (w[0].min(w[1]), w[0].max(w[1]));
    let span = (b - a).clamp(min_span.max(0.0), max_span.min(100.0));
    if b - a != span {
        let mid = (a + b) / 2.0;
        a = mid - span / 2.0;
        b = mid + span / 2.0;
    }
    if a < 0.0 {
        b -= a;
        a = 0.0;
    }
    if b > 100.0 {
        a -= b - 100.0;
        b = 100.0;
    }
    [a.max(0.0), b.min(100.0)]
}

/// The wheel: the window scaled by `scale` about `at` (0–1 across it).
pub fn zoom_about(w: [f64; 2], at: f64, scale: f64, min_span: f64, max_span: f64) -> [f64; 2] {
    let span = w[1] - w[0];
    let pivot = w[0] + span * at.clamp(0.0, 1.0);
    let next = span * scale;
    let next = next.clamp(min_span.max(0.0), max_span.min(100.0));
    let k = if span == 0.0 { 1.0 } else { next / span };
    clamp_window(
        [pivot - (pivot - w[0]) * k, pivot + (w[1] - pivot) * k],
        min_span,
        max_span,
    )
}

/// A window moved by `delta` percent without changing its span.
pub fn pan(w: [f64; 2], delta: f64) -> [f64; 2] {
    let span = w[1] - w[0];
    let a = (w[0] + delta).clamp(0.0, 100.0 - span);
    [a, a + span]
}

/// Draw every slider under its grid.
pub fn sliders(ctx: &Ctx, scene: &mut Scene, out: &mut Layout, active: Option<usize>) {
    let (cw, ch) = ctx.size;
    for z in zooms(ctx.option).into_iter().filter(|z| !z.inside) {
        if !crate::option::flag(&z.opt, "show").unwrap_or(true) {
            continue;
        }
        let Some(grid) = out
            .grids
            .iter()
            .find(|g| g.axes.iter().any(|a| z.axes.contains(&a.key)))
        else {
            continue;
        };
        let Some(axis) = grid.axes.iter().find(|a| z.axes.contains(&a.key)) else {
            continue;
        };
        let horizontal = text(&z.opt, "orient").map_or(axis.horizontal, |o| o != "vertical");
        let window = z
            .axes
            .iter()
            .find_map(|a| ctx.zoom.get(a).or_else(|| out.resolved_zoom.get(a)))
            .copied()
            .unwrap_or([z.start, z.end]);
        let g = grid.rect;
        let move_handle = num(&z.opt, "moveHandleSize")
            .unwrap_or(MOVE_HANDLE)
            .max(0.0);
        let defaults = if horizontal {
            serde_json::json!({"right": cw - g.right(), "width": g.w, "top": ch - FILLER_SIZE - EDGE_GAP - move_handle, "height": FILLER_SIZE})
        } else {
            serde_json::json!({"right": EDGE_GAP + move_handle, "width": FILLER_SIZE, "top": g.y, "height": g.h})
        };
        let o = crate::layout::merged(&defaults, &z.opt);
        let frame =
            crate::layout::place(&o, Rect::new(0.0, 0.0, cw, ch), (FILLER_SIZE, FILLER_SIZE));
        let info = SliderInfo {
            move_handle,
            index: z.index,
            axes: z.axes.clone(),
            frame,
            horizontal,
            window,
        };
        draw_slider(ctx, scene, &info, grid, axis, active == Some(z.index));
        out.sliders.push(info);
    }
}

fn draw_slider(
    ctx: &Ctx,
    scene: &mut Scene,
    s: &SliderInfo,
    _grid: &GridInfo,
    axis: &crate::model::AxisInfo,
    active: bool,
) {
    let t = ctx.theme;
    let f = s.frame;
    let opt = &zooms(ctx.option)[s.index].opt;
    let border = crate::option::color(opt, "borderColor").unwrap_or(t.zoom_border);
    scene.rounded(
        f,
        3.0,
        crate::option::color(opt, "backgroundColor").map(Fill::Solid),
        Some(Stroke {
            color: border,
            width: 1.0,
        }),
    );
    let [a, b] = s.edges();
    // The data shadow: the first series over all its data, then the selected part on top.
    if !axis.shadow.is_empty() && crate::option::flag(opt, "showDataShadow").unwrap_or(true) {
        let inner = f.inset(1.0);
        let pts: Vec<Point> = axis
            .shadow
            .iter()
            .map(|(u, v)| {
                if s.horizontal {
                    Point::new(inner.x + u * inner.w, inner.bottom() - v * inner.h)
                } else {
                    Point::new(inner.x + v * inner.w, inner.y + u * inner.h)
                }
            })
            .collect();
        let mut poly = pts.clone();
        if s.horizontal {
            poly.push(Point::new(pts.last().unwrap().x, inner.bottom()));
            poly.push(Point::new(pts[0].x, inner.bottom()));
        } else {
            poly.push(Point::new(inner.x, pts.last().unwrap().y));
            poly.push(Point::new(inner.x, pts[0].y));
        }
        let selected = if s.horizontal {
            Rect::new(a, f.y, b - a, f.h)
        } else {
            Rect::new(f.x, a, f.w, b - a)
        };
        for (clip, line, area) in [
            (f, t.zoom_shadow_line, t.zoom_shadow_area),
            (
                selected,
                t.zoom_handle,
                t.zoom_shadow_area
                    .with_alpha(0.3 * t.zoom_shadow_area.a / 0.2),
            ),
        ] {
            let p = crate::scene::clip_polygon(&poly, &clip);
            if p.len() > 2 {
                let mut path = Path::polyline(&p);
                path.close();
                scene.fill_path(path, Fill::Solid(area));
            }
            for piece in crate::scene::clip_polyline(&pts, &clip) {
                scene.stroke_path(
                    Path::polyline(&piece),
                    Stroke {
                        color: line,
                        width: 0.5,
                    },
                );
            }
        }
    }
    let fill = crate::option::color(opt, "fillerColor").unwrap_or(t.zoom_fill);
    let filler = if s.horizontal {
        Rect::new(a, f.y, b - a, f.h)
    } else {
        Rect::new(f.x, a, f.w, b - a)
    };
    scene.rect(filler, Fill::Solid(fill));
    // The move handle, under (or beside) the frame.
    if s.move_handle > 0.0 {
        let mh = if s.horizontal {
            Rect::new(a, f.bottom(), b - a, s.move_handle)
        } else {
            Rect::new(f.right(), a, s.move_handle, b - a)
        };
        scene.rect(
            mh,
            Fill::Solid(t.zoom_handle.with_alpha(if active { 0.8 } else { 0.5 })),
        );
    }
    // The handles: a thin bar the frame's length, and a pill to grab.
    let handle_color = crate::option::color(opt, "handleStyle.color").unwrap_or(t.surface);
    let handle_border =
        crate::option::color(opt, "handleStyle.borderColor").unwrap_or(t.zoom_handle);
    for e in [a, b] {
        let (bar, pill) = if s.horizontal {
            (
                Rect::new(e - 0.5, f.y, 1.0, f.h + s.move_handle),
                Rect::new(e - 4.0, f.y + f.h * 0.2, 8.0, f.h * 0.6),
            )
        } else {
            (
                Rect::new(f.x, e - 0.5, f.w + s.move_handle, 1.0),
                Rect::new(f.x + f.w * 0.2, e - 4.0, f.w * 0.6, 8.0),
            )
        };
        scene.rect(bar, Fill::Solid(handle_border));
        scene.rounded(
            pill,
            2.0,
            Some(Fill::Solid(handle_color)),
            Some(Stroke {
                color: handle_border,
                width: 1.0,
            }),
        );
    }
    // Labels at the handles, while the slider is in use.
    if active && crate::option::flag(opt, "showDetail").unwrap_or(true) {
        let span = axis.full[1] - axis.full[0];
        let v = |pc: f64| axis.full[0] + span * pc / 100.0;
        let size = ctx.font(crate::option::at(opt, "textStyle"), t.font_size);
        let color = crate::option::color(opt, "textStyle.color").unwrap_or(t.text_tertiary);
        let label = |pc: f64| {
            let x = v(pc);
            let x = if axis.categories.is_empty() {
                x
            } else {
                x.round()
            };
            axis.label(x)
        };
        for (i, e) in [a, b].into_iter().enumerate() {
            let txt = label(s.window[i]);
            let (at_pt, align, baseline) = if s.horizontal {
                (
                    Point::new(e + if i == 0 { -8.0 } else { 8.0 }, f.y + f.h / 2.0),
                    if i == 0 { Align::Right } else { Align::Left },
                    Baseline::Middle,
                )
            } else {
                (
                    Point::new(f.x + f.w / 2.0, e + if i == 0 { -8.0 } else { 8.0 }),
                    Align::Center,
                    if i == 0 {
                        Baseline::Bottom
                    } else {
                        Baseline::Top
                    },
                )
            };
            scene.text(Text {
                at: at_pt,
                text: txt,
                size,
                color,
                align,
                baseline,
                bold: false,
                rotate: 0.0,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn windows_stay_inside_and_keep_their_span() {
        assert_eq!(clamp_window([-10.0, 20.0], 0.0, 100.0), [0.0, 30.0]);
        assert_eq!(clamp_window([90.0, 120.0], 0.0, 100.0), [70.0, 100.0]);
        assert_eq!(clamp_window([40.0, 42.0], 10.0, 100.0), [36.0, 46.0]);
        assert_eq!(pan([10.0, 30.0], 80.0), [80.0, 100.0]);
    }

    #[test]
    fn the_wheel_zooms_about_the_pointer() {
        let w = zoom_about([0.0, 100.0], 0.25, 0.5, 0.0, 100.0);
        assert_eq!(w, [12.5, 62.5]);
    }

    #[test]
    fn a_zoom_controls_the_first_x_axis_by_default() {
        let z = zooms(
            &json!({"dataZoom": [{"type": "inside", "start": 20, "end": 60}, {"type": "slider", "yAxisIndex": [0, 1]}]}),
        );
        assert_eq!(z[0].axes, vec!["x0"]);
        assert_eq!(z[1].axes, vec!["y0", "y1"]);
        assert_eq!(
            windows(&json!({"dataZoom": {"start": 20, "end": 60}}))["x0"],
            [20.0, 60.0]
        );
    }
}
