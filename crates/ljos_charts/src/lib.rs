//! `Ljos.Charts`: the `Chart` item, which draws an Apache ECharts option.
//!
//! A derived work of Apache ECharts (`src/core/echarts.ts`, the `ECharts`
//! instance: `setOption`, `dispatchAction`, the events it fires) and of
//! ZRender (`src/zrender.ts`, `src/Handler.ts`: the painter and the pointer
//! handling it hands to elements). Not affiliated with or endorsed by the
//! Apache Software Foundation.
//!
//! Everything a chart decides is in `ljos_charts_core`, which knows no
//! toolkit. This crate is the seam to Ljós: the option crosses as text, the
//! core's marks become display-list ops, and pointer and wheel input goes
//! back to the core. The same source builds for the desktop and, with the
//! `web` feature, for ljos-web, whose facade replays the ops on a canvas.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use ljos::item::{self, DisplayListBuilder, ItemPaint, Rgba, TextEngine, kurbo};
use ljos::prelude::*;
use ljos_charts_core::scene::{self as cs, Align, Baseline, Fill, Mark, Measure, Seg};
use ljos_charts_core::{Anim, Response};
use serde_json::Value;

/// An Apache ECharts chart: what `echarts.init(dom)` gives, as an item.
///
/// `option` is the option as JSON text, as `JSON.stringify(option)` writes
/// it; `setOption` is the call of the same name. `reveal` and `morph` are
/// the entrance and the change to the last option, each 0 to 1, for an
/// animation to drive: the item never runs a clock of its own, so a chart
/// that is still costs nothing.
#[derive(Debug, QmlObject)]
#[qml(module = "Ljos.Charts", name = "Chart", extends = Item)]
pub struct Chart {
    #[qml(base)]
    pub item: Item,
    /// The option, as JSON text.
    #[qml(notify)]
    pub option: String,
    /// `setOption(option, { notMerge })` for `option`: replace rather than merge.
    #[qml(notify)]
    pub not_merge: bool,
    /// `"light"`, `"dark"`, a theme object as JSON text (an app's palette),
    /// or empty for the one `dark` says.
    #[qml(notify)]
    pub theme: String,
    /// The app's palette is dark: what an empty `theme` follows.
    #[qml(notify)]
    pub dark: bool,
    /// The entrance, 0 (nothing drawn) to 1 (all drawn).
    #[qml(notify)]
    pub reveal: f64,
    /// The change to the last option, 0 (as it was) to 1 (as it is).
    #[qml(notify)]
    pub morph: f64,
    /// The person asked for less movement: changes fade, nothing slides.
    #[qml(notify)]
    pub reduced_motion: bool,
    /// The cursor the pointer should show over what it is on: `""`,
    /// `"pointer"`, `"grab"`, `"grabbing"`, `"ew-resize"`, `"crosshair"`.
    /// The item writes it as the pointer moves. It is not read-only, as it
    /// should be, because the web's facade cannot yet write a read-only
    /// property from native code (docs/DESIGN.md, missing primitive 8).
    #[qml(notify)]
    pub cursor: String,
    #[qml(skip)]
    core: Core,
}

impl Default for Chart {
    // `Item` is a unit struct on the web and holds state natively; one
    // spelling serves both.
    #[cfg_attr(
        target_arch = "wasm32",
        allow(clippy::default_constructed_unit_structs)
    )]
    fn default() -> Self {
        Self {
            item: Item::default(),
            option: String::new(),
            not_merge: false,
            theme: String::new(),
            dark: false,
            reveal: 1.0,
            morph: 1.0,
            reduced_motion: false,
            cursor: String::new(),
            core: Core::default(),
        }
    }
}

#[qml_impl]
impl Chart {
    /// An ECharts event (`click`, `legendselectchanged`, `datazoom`, …) as
    /// JSON text: `{ "type": …, "seriesIndex": …, "dataIndex": …, … }`.
    #[qml(signal)]
    fn chart_event(json: String);

    /// The values changed under the person's hand or a `setOption`: play
    /// `morph` from 0 to 1.
    #[qml(signal)]
    fn animate();

    /// `chart.setOption(option, notMerge)`, with the option as JSON text.
    #[qml(invokable)]
    fn set_option(cx: &Cx, json: String, not_merge: bool) {
        let Ok(next) = serde_json::from_str::<Value>(&json) else {
            return;
        };
        let core = core_of(cx.engine, cx.this);
        core.0.borrow_mut().chart.set_option(&next, not_merge);
        respond(
            cx.engine,
            cx.this,
            Response {
                repaint: true,
                animate: true,
                ..Default::default()
            },
        );
    }

    /// The option as it now stands, merged, as JSON text.
    #[qml(invokable)]
    fn get_option(cx: &Cx) -> String {
        core_of(cx.engine, cx.this)
            .0
            .borrow()
            .chart
            .option()
            .to_string()
    }

    /// The pointer is at (`x`, `y`) in the item, not pressed: what a
    /// `HoverHandler` sees. Shows the tooltip and the hover emphasis.
    #[qml(invokable)]
    fn hover(cx: &Cx, x: f64, y: f64) {
        let r = core_of(cx.engine, cx.this)
            .0
            .borrow_mut()
            .chart
            .pointer_move(cs::Point::new(x, y));
        respond(cx.engine, cx.this, r);
    }

    /// The pointer left the item.
    #[qml(invokable)]
    fn leave(cx: &Cx) {
        let r = core_of(cx.engine, cx.this).0.borrow_mut().chart.leave();
        respond(cx.engine, cx.this, r);
    }

    /// `dispatchAction({ type: "dataZoom", dataZoomIndex, start, end })`.
    #[qml(invokable)]
    fn zoom_to(cx: &Cx, index: i32, start: f64, end: f64) {
        let r = core_of(cx.engine, cx.this).0.borrow_mut().chart.zoom_to(
            index.max(0) as usize,
            start,
            end,
        );
        respond(cx.engine, cx.this, r);
    }

    /// `dispatchAction({ type: "legendToggleSelect", name })`.
    #[qml(invokable)]
    fn toggle_legend(cx: &Cx, name: String) {
        let r = core_of(cx.engine, cx.this)
            .0
            .borrow_mut()
            .chart
            .toggle_legend(&name);
        respond(cx.engine, cx.this, r);
    }

    /// The window of dataZoom `index`, as `[start, end]` percent in JSON.
    #[qml(invokable)]
    fn zoom_window(cx: &Cx, index: i32) -> String {
        let core = core_of(cx.engine, cx.this);
        let state = core.0.borrow();
        let shown = ljos_charts_core::zoom::zooms(state.chart.option())
            .get(index.max(0) as usize)
            .and_then(|z| {
                z.axes
                    .first()
                    .and_then(|k| state.chart.zoom_windows().get(k))
                    .copied()
            })
            .unwrap_or([0.0, 100.0]);
        serde_json::json!(shown).to_string()
    }

    /// What the tooltip shows as last painted, as lines of text (its header,
    /// then `name value` per row); empty when none shows.
    #[qml(invokable)]
    fn tooltip_text(cx: &Cx) -> String {
        core_of(cx.engine, cx.this)
            .0
            .borrow()
            .chart
            .tooltip_text()
            .to_owned()
    }

    /// Where a part was last drawn, as `[x, y]` in the item, or `null`:
    /// `item:<series>:<data>`, `legend:<name>`, `grid:<index>`,
    /// `slider:<index>:start|end|filler`. For placing things by the chart
    /// (a popup by a bar) and for driving it as a person would.
    #[qml(invokable)]
    fn point_of(cx: &Cx, part: String) -> String {
        let p = core_of(cx.engine, cx.this).0.borrow().chart.point_of(&part);
        p.map_or_else(
            || "null".to_owned(),
            |p| serde_json::json!([p.x, p.y]).to_string(),
        )
    }

    /// What the chart shows as last drawn, as JSON: `grids`, `axes` (each
    /// with its `ticks`), `legend` (each `name` and whether `selected`),
    /// `sliders` (each window), `items` (each `name`, `value`, `color`),
    /// and the theme's `background` and `palette`.
    #[qml(invokable)]
    fn describe(cx: &Cx) -> String {
        core_of(cx.engine, cx.this)
            .0
            .borrow()
            .chart
            .describe()
            .to_string()
    }

    /// The series names the legend has switched off, as a JSON array.
    #[qml(invokable)]
    fn hidden_series(cx: &Cx) -> String {
        serde_json::json!(core_of(cx.engine, cx.this).0.borrow().chart.hidden()).to_string()
    }
}

/// The core's chart, and what of the item's properties it was last given.
#[derive(Default)]
struct State {
    chart: ljos_charts_core::Chart,
    option: String,
    theme: Option<(String, bool)>,
}

#[derive(Clone, Default)]
struct Core(Rc<RefCell<State>>);

impl std::fmt::Debug for Core {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Core")
    }
}

fn core_of(engine: &Engine, chart: ObjectId) -> Core {
    engine
        .with(chart, |c: &Chart| c.core.clone())
        .unwrap_or_default()
}

/// What an input did, done: a repaint, the events told, the morph asked for.
fn respond(engine: &Engine, chart: ObjectId, r: Response) {
    let cursor = r.cursor.unwrap_or("").to_owned();
    if item::prop(engine, chart, Chart::CURSOR) != cursor {
        let _ = engine.set(chart, Chart::CURSOR, cursor);
    }
    if r.repaint || r.animate {
        item::repaint(engine, chart);
    }
    let cx = Cx::new(engine, chart);
    for e in r.events {
        let _ = Chart::emit_chart_event(&cx, e.to_string());
    }
    if r.animate {
        let _ = Chart::emit_animate(&cx);
    }
}

/// What the chart draws this frame.
#[derive(Debug)]
struct Face {
    core: Core,
    anim: Anim,
}

fn read(engine: &Engine, chart: ObjectId) -> Rc<dyn ItemPaint> {
    // Read here, so a change to any of them repaints the item.
    let option = item::prop(engine, chart, Chart::OPTION);
    let not_merge = item::prop(engine, chart, Chart::NOT_MERGE);
    let theme = item::prop(engine, chart, Chart::THEME);
    let dark = item::prop(engine, chart, Chart::DARK);
    let anim = Anim {
        reveal: item::prop(engine, chart, Chart::REVEAL),
        morph: item::prop(engine, chart, Chart::MORPH),
        reduced: item::prop(engine, chart, Chart::REDUCED_MOTION),
    };
    let core = core_of(engine, chart);
    {
        let mut state = core.0.borrow_mut();
        if state.option != option {
            if let Ok(next) = serde_json::from_str::<Value>(&option) {
                state.chart.set_option(&next, not_merge);
            }
            state.option = option;
        }
        let wanted = (theme, dark);
        if state.theme.as_ref() != Some(&wanted) {
            let value = if wanted.0.trim_start().starts_with('{') {
                serde_json::from_str(&wanted.0).unwrap_or(Value::Null)
            } else if wanted.0.is_empty() {
                Value::Null
            } else {
                Value::String(wanted.0.clone())
            };
            state.chart.set_theme(value, wanted.1);
            state.theme = Some(wanted);
        }
    }
    Rc::new(Face { core, anim })
}

/// Text widths as the toolkit lays the text out.
struct Measured<'a>(RefCell<&'a mut TextEngine>);

fn style(size: f32, bold: bool) -> item::TextStyle {
    let mut s = item::TextStyle::sized(size);
    if bold {
        s.weight = 700.0;
    }
    s
}

impl Measure for Measured<'_> {
    fn width(&self, text: &str, size: f32, bold: bool) -> f64 {
        let layout =
            self.0
                .borrow_mut()
                .layout(text, &style(size, bold), &item::LayoutParams::default());
        layout.lines.iter().map(|l| l.width).fold(0.0, f64::max)
    }
}

impl ItemPaint for Face {
    fn paint(&self, size: kurbo::Size, text: &mut TextEngine, out: &mut DisplayListBuilder) {
        let scene = {
            let measure = Measured(RefCell::new(&mut *text));
            self.core
                .0
                .borrow_mut()
                .chart
                .build((size.width, size.height), &measure, self.anim)
        };
        out.reserve(scene.marks.len());
        for mark in &scene.marks {
            paint_mark(mark, text, out);
        }
    }
}

fn rgba(c: ljos_charts_core::color::Color) -> Rgba {
    Rgba::from_straight(c.r, c.g, c.b, c.a)
}

fn kpt(p: cs::Point) -> kurbo::Point {
    kurbo::Point::new(p.x, p.y)
}

fn krect(r: cs::Rect) -> kurbo::Rect {
    kurbo::Rect::new(r.x, r.y, r.right(), r.bottom())
}

fn bez(path: &cs::Path) -> kurbo::BezPath {
    let mut b = kurbo::BezPath::new();
    for seg in &path.segs {
        match *seg {
            Seg::Move(p) => b.move_to(kpt(p)),
            Seg::Line(p) => b.line_to(kpt(p)),
            Seg::Quad(c, p) => b.quad_to(kpt(c), kpt(p)),
            Seg::Cubic(c1, c2, p) => b.curve_to(kpt(c1), kpt(c2), kpt(p)),
            Seg::Close => b.close_path(),
        }
    }
    b
}

fn stops(stops: &[cs::Stop]) -> Vec<item::GradientStop> {
    stops
        .iter()
        .map(|s| item::GradientStop {
            offset: s.offset,
            color: rgba(s.color),
        })
        .collect()
}

fn brush(fill: &Fill) -> item::Brush {
    match fill {
        Fill::Solid(c) => item::Brush::Solid(rgba(*c)),
        Fill::Linear {
            start,
            end,
            stops: s,
        } => item::Brush::Gradient(Arc::new(item::BrushGradient::new(
            item::GradientGeometry::Linear {
                start: kpt(*start),
                end: kpt(*end),
            },
            stops(s),
            item::Spread::Pad,
        ))),
        Fill::Radial {
            center,
            radius,
            stops: s,
        } => item::Brush::Gradient(Arc::new(item::BrushGradient::new(
            item::GradientGeometry::Radial {
                focal: kpt(*center),
                focal_radius: 0.0,
                center: kpt(*center),
                radius: *radius,
            },
            stops(s),
            item::Spread::Pad,
        ))),
    }
}

/// A rectangle's fill as a `Paint`, where one says it: a radial gradient has none.
fn paint_of(fill: &Fill) -> Option<item::Paint> {
    match fill {
        Fill::Solid(c) => Some(item::Paint::Solid(rgba(*c))),
        Fill::Linear {
            start,
            end,
            stops: s,
        } => Some(item::Paint::LinearGradient(Arc::new(
            item::LinearGradient::new(kpt(*start), kpt(*end), stops(s)),
        ))),
        Fill::Radial { .. } => None,
    }
}

fn rounded_path(rect: kurbo::Rect, radius: f64) -> kurbo::BezPath {
    use kurbo::Shape as _;
    kurbo::RoundedRect::from_rect(rect, radius).to_path(0.1)
}

fn paint_mark(mark: &Mark, text: &mut TextEngine, out: &mut DisplayListBuilder) {
    match mark {
        Mark::Rect {
            rect,
            radius,
            fill,
            stroke,
        } => {
            let r = krect(*rect);
            let radii = [*radius as f32; 4];
            let border = stroke.map(|s| item::Border {
                width: s.width as f32,
                paint: item::Paint::Solid(rgba(s.color)),
            });
            match fill.as_ref().map(|f| (f, paint_of(f))) {
                Some((_, Some(paint))) => {
                    out.rounded_rect(r, radii, paint, border);
                }
                Some((f, None)) => {
                    out.shape(
                        Arc::new(rounded_path(r, *radius)),
                        item::ShapeStyle::Fill(item::FillRule::NonZero),
                        brush(f),
                    );
                    if border.is_some() {
                        out.rounded_rect(r, radii, item::Paint::Solid(Rgba::TRANSPARENT), border);
                    }
                }
                None => {
                    if border.is_some() {
                        out.rounded_rect(r, radii, item::Paint::Solid(Rgba::TRANSPARENT), border);
                    }
                }
            }
        }
        Mark::Path { path, fill, stroke } => {
            if let Some(f) = fill {
                match f {
                    Fill::Solid(c) => {
                        out.path(
                            bez(path),
                            item::PathStyle::Fill,
                            item::Paint::Solid(rgba(*c)),
                        );
                    }
                    _ => {
                        out.shape(
                            Arc::new(bez(path)),
                            item::ShapeStyle::Fill(item::FillRule::NonZero),
                            brush(f),
                        );
                    }
                }
            }
            if let Some(s) = stroke {
                out.path(
                    bez(path),
                    item::PathStyle::Stroke {
                        width: s.width as f32,
                    },
                    item::Paint::Solid(rgba(s.color)),
                );
            }
        }
        Mark::Shadow {
            rect,
            radius,
            blur,
            color,
        } => {
            out.shadow(
                krect(*rect),
                [*radius as f32; 4],
                *blur as f32,
                0.0,
                rgba(*color),
            );
        }
        Mark::Text(t) => paint_text(t, text, out),
    }
}

fn paint_text(t: &cs::Text, text: &mut TextEngine, out: &mut DisplayListBuilder) {
    let layout = text.layout(
        &t.text,
        &style(t.size, t.bold),
        &item::LayoutParams::default(),
    );
    let width = layout.lines.iter().map(|l| l.width).fold(0.0, f64::max);
    let height = layout.content_height.max(
        layout
            .lines
            .iter()
            .map(|l| l.top + l.height)
            .fold(0.0, f64::max),
    );
    // A rotated label (an axis name, a rotated tick label) is laid out
    // about its anchor as ECharts does, but drawn upright: the display list
    // has no transform to turn glyphs with (docs/DESIGN.md, "Missing").
    let (w, h) = (width, height);
    let x = match t.align {
        Align::Left => t.at.x,
        Align::Center => t.at.x - w / 2.0,
        Align::Right => t.at.x - w,
    };
    let y = match t.baseline {
        Baseline::Top => t.at.y,
        Baseline::Middle => t.at.y - h / 2.0,
        Baseline::Bottom => t.at.y - h,
    };
    let color = rgba(t.color);
    for line in &layout.lines {
        for run in &line.runs {
            out.glyphs(
                Arc::clone(&run.glyphs),
                kurbo::Vec2::new(x, y),
                color,
                run.decorations,
            );
        }
    }
}

fn point(at: kurbo::Point) -> cs::Point {
    cs::Point::new(at.x, at.y)
}

fn with_core(
    engine: &Engine,
    chart: ObjectId,
    f: impl FnOnce(&mut ljos_charts_core::Chart) -> Response,
) {
    let core = core_of(engine, chart);
    let r = f(&mut core.0.borrow_mut().chart);
    respond(engine, chart, r);
}

/// Registers `Ljos.Charts` and the hooks its `Chart` paints and is handled with.
pub fn register(engine: &Engine) {
    engine.register_module(ljos::module!("Ljos.Charts" 1.0 => [Chart]));
    item::register_paint_item::<Chart>(engine, read);
    item::register_pointer_item::<Chart>(
        engine,
        item::PointerItem {
            press: |engine, chart, _, at| {
                with_core(engine, chart, |c| c.press(point(at)));
                true
            },
            moved: |engine, chart, _, at| with_core(engine, chart, |c| c.pointer_move(point(at))),
            release: |engine, chart, _, at| with_core(engine, chart, |c| c.release(point(at))),
            cancel: |engine, chart| with_core(engine, chart, |c| c.leave()),
            hover: |engine, chart, inside| {
                if !inside {
                    with_core(engine, chart, |c| c.leave());
                }
            },
        },
    );
    item::register_wheel_item::<Chart>(
        engine,
        item::WheelItem {
            wheel: |engine, chart, event, at| {
                let notches = event.angle_delta.y / item::WheelEvent::NOTCH;
                let core = core_of(engine, chart);
                let r = core.0.borrow_mut().chart.wheel(point(at), notches);
                let used = r.repaint;
                respond(engine, chart, r);
                used
            },
        },
    );
}
