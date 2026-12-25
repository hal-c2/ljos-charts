//! A chart: its option, what the person has done to it (legend toggles,
//! zoom windows, the pointer), and the scene it draws.
//!
//! The flow follows ECharts `src/core/echarts.ts` (`setOption` merges, then
//! everything is laid out again and drawn), with `src/component/legend/legendAction.ts`
//! (`legendToggleSelect`), `src/component/dataZoom/dataZoomAction.ts`
//! and the events they send (`legendselectchanged`, `datazoom`, `click`).

use crate::aria::Spoken;
use crate::component::LegendMode;
use crate::data::{SeriesColumns, Tables};
use crate::formatter::{Formatters, Question};
use crate::model::{
    Action, Anim, AxisKey, AxisLabel, BrushArea, Ctx, Focus, GridInfo, Hit, HitShape, Layout,
    RoamArea, SeriesView, Snapshot, Track, VisualArea, VisualPart, VisualShown, VisualView,
};
use crate::option::{flag, list, merge, text};
use crate::scale::Scale;
use crate::scene::{Estimate, Fill, Measure, Point, Rect, Scene};
use crate::theme::Theme;
use crate::zoom::{SliderPart, clamp_window, pan, zoom_about, zooms};
use serde_json::{Value, json};
use std::borrow::Cow;
use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeMap, BTreeSet};

/// What an input did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Response {
    pub repaint: bool,
    /// The values changed: the host plays the change (`morph` from 0 to 1).
    pub animate: bool,
    /// ECharts events, as `{ "type": …, … }`.
    pub events: Vec<Value>,
    /// The cursor the pointer should show: `"pointer"`, `"ew-resize"`, `"grab"`…
    pub cursor: Option<&'static str>,
}

#[derive(Clone, Debug, PartialEq)]
enum Drag {
    None,
    /// Pressed but not moved far: a click if released here.
    Press(Point),
    Slider {
        index: usize,
        part: SliderPart,
        from: Point,
        window: [f64; 2],
    },
    /// Panning inside a grid.
    Inside {
        index: usize,
        last: Point,
    },
    /// Pressed on a series that roams: a click if released where it was
    /// pressed, a pan once it moves.
    Roam {
        series: usize,
        from: Point,
        last: Point,
        moving: bool,
    },
    /// Pressed in a parallel axis' band: a click if released where it was
    /// pressed, which clears the axis' interval, else a new interval from
    /// where it was pressed to the pointer.
    Brush {
        series: usize,
        dim: usize,
        from: Point,
        moving: bool,
    },
    /// Pressed on a visualMap's handle or the range between them: each
    /// move takes the range along.
    Visual {
        index: usize,
        part: VisualPart,
        last: Point,
        moved: bool,
    },
}

/// Tells that a continuous visualMap's range is now `range`.
fn push_range(index: usize, range: [f64; 2], r: &mut Response) {
    r.events.push(json!({
        "type": "datarangeselected", "visualMapIndex": index,
        "selected": range, "path": range,
    }));
}

fn visual_cursor(part: &VisualPart) -> &'static str {
    match part {
        VisualPart::Handle(_, b) | VisualPart::Range(b) if b.horizontal => "ew-resize",
        VisualPart::Handle(..) | VisualPart::Range(_) => "ns-resize",
        VisualPart::Piece(_) => "pointer",
    }
}

/// What an option set says beyond its parts, read before it is taken in.
struct Said {
    zoom: bool,
    visual_map: bool,
    legend_scroll: bool,
    /// A legend's `selected`, in the order written.
    selected: Vec<(String, bool)>,
}

impl Said {
    fn of(next: &Value) -> Said {
        let legends = list(next, "legend");
        Said {
            zoom: next.get("dataZoom").is_some(),
            visual_map: next.get("visualMap").is_some(),
            legend_scroll: legends.iter().any(|lg| lg.get("scrollDataIndex").is_some()),
            selected: legends
                .iter()
                .filter_map(|lg| lg.get("selected").and_then(Value::as_object))
                .flat_map(|sel| {
                    sel.iter()
                        .map(|(k, v)| (k.clone(), v.as_bool() != Some(false)))
                })
                .collect(),
        }
    }
}

/// Where a key takes the tooltip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Left,
    Right,
    Up,
    Down,
    /// The first category or item, wherever it is drawn.
    First,
    Last,
}

/// What the keyboard put the tooltip on. Kept as that and not as a pixel,
/// so that the tooltip stays on it when the data or the size changes.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Stepped {
    /// An item: its series and its index.
    Item(usize, usize),
    /// A value of the axis a grid's items line up along.
    Axis { grid: usize, value: f64 },
}

pub struct Chart {
    option: Value,
    theme_value: Value,
    system_dark: bool,
    hidden: BTreeSet<String>,
    zoom: BTreeMap<AxisKey, [f64; 2]>,
    pointer: Option<Point>,
    /// What the keyboard put the tooltip on, where it did.
    stepped: Option<Stepped>,
    hover: Option<(usize, usize)>,
    drag: Drag,
    active_slider: Option<usize>,
    views: BTreeMap<usize, SeriesView>,
    /// The ranges and pieces the person chose on each visualMap.
    visual: BTreeMap<usize, VisualView>,
    /// The name a scroll legend's page starts from, as the person or the
    /// app last turned it.
    legend_scroll: Option<usize>,
    /// The series whose values were handed over as columns.
    columns: BTreeMap<usize, SeriesColumns>,
    /// The option's datasets as the series read them, from when a drawing
    /// first asks until the option changes.
    tables: OnceCell<Tables>,
    /// What was shown before the last change, which a morph moves from.
    prev: Option<Snapshot>,
    shown: Snapshot,
    layout: Layout,
    /// What the option's functions answered.
    formatters: Formatters,
    /// The drawing [`Self::prepare`] made to find what to ask, for the
    /// build at the same size and moment to take.
    prepared: Option<Prepared>,
}

struct Prepared {
    size: (f64, f64),
    anim: Anim,
    scene: Scene,
    layout: Layout,
    record: Snapshot,
}

impl Default for Chart {
    fn default() -> Self {
        Self::new()
    }
}

impl Chart {
    pub fn new() -> Self {
        Self {
            option: json!({}),
            theme_value: Value::Null,
            system_dark: false,
            hidden: BTreeSet::new(),
            zoom: BTreeMap::new(),
            pointer: None,
            stepped: None,
            hover: None,
            drag: Drag::None,
            active_slider: None,
            views: BTreeMap::new(),
            visual: BTreeMap::new(),
            legend_scroll: None,
            columns: BTreeMap::new(),
            tables: OnceCell::new(),
            prev: None,
            shown: Snapshot::default(),
            layout: Layout::default(),
            formatters: Formatters::default(),
            prepared: None,
        }
    }

    /// The option's functions: what the last build has yet to ask them, and
    /// what they answered.
    pub fn formatters(&mut self) -> &mut Formatters {
        &mut self.formatters
    }

    pub fn option(&self) -> &Value {
        &self.option
    }

    /// `setOption`: merged into what is there, or in its place with `not_merge`.
    pub fn set_option(&mut self, next: &Value, not_merge: bool) {
        if not_merge {
            return self.replace_option(next.clone());
        }
        self.reread();
        let said = Said::of(next);
        self.prev = Some(self.shown.clone());
        merge(&mut self.option, next);
        self.heed(said);
    }

    /// `setOption` with `notMerge`, taking `next` rather than a copy: an
    /// option of a million points is not held twice while it is set.
    pub fn replace_option(&mut self, next: Value) {
        self.reread();
        let said = Said::of(&next);
        self.prev = Some(self.shown.clone());
        // A new option is a new chart: its axes fit their data afresh.
        self.shown.held.clear();
        self.option = next;
        self.columns.clear();
        self.hidden.clear();
        self.zoom.clear();
        self.visual.clear();
        self.heed(said);
    }

    /// Lets go of what was made from the option as it was.
    fn reread(&mut self) {
        self.prepared = None;
        self.tables.take();
    }

    fn heed(&mut self, said: Said) {
        if said.zoom {
            // A window given by value again is found again by the next layout.
            for z in zooms(&self.option)
                .into_iter()
                .filter(|z| z.start_value.is_some() || z.end_value.is_some())
            {
                for a in &z.axes {
                    self.zoom.remove(a);
                }
            }
            self.zoom.extend(crate::zoom::windows(&self.option));
        }
        self.window_new_axes();
        if said.visual_map {
            // A range or pieces given again win over what the person chose.
            self.visual.clear();
        }
        if said.legend_scroll {
            self.legend_scroll = None;
        }
        for (k, shown) in said.selected {
            if shown {
                self.hidden.remove(&k);
            } else {
                self.hidden.insert(k);
            }
        }
        self.unhover();
    }

    /// Gives an axis that came to a zoom which names none the window the
    /// zoom's others show: as the person moved it, else as the option has it.
    fn window_new_axes(&mut self) {
        for z in zooms(&self.option) {
            let shown = z.axes.iter().find_map(|a| self.zoom.get(a)).copied();
            let Some(window) = shown.or_else(|| {
                let by_value = z.start_value.is_some() || z.end_value.is_some();
                (!by_value).then(|| [z.start.min(z.end), z.start.max(z.end)])
            }) else {
                continue;
            };
            for a in z.axes {
                self.zoom.entry(a).or_insert(window);
            }
        }
    }

    /// Replaces component `index` of the list `slot` (`series`, `xAxis`,
    /// `legend`, …) with `part` whole: what one declared element changing
    /// does, without the rest of the option read again. Fields `part` leaves
    /// out are unset, as the element's are.
    pub fn set_part(&mut self, slot: &str, index: usize, part: Value) {
        self.reread();
        self.prev = Some(self.shown.clone());
        if !self.option.is_object() {
            self.option = Value::Object(serde_json::Map::new());
        }
        let list = self
            .option
            .as_object_mut()
            .expect("an object")
            .entry(slot.to_owned())
            .or_insert_with(|| Value::Array(Vec::new()));
        if !list.is_array() {
            *list = Value::Array(vec![list.take()]);
        }
        let list = list.as_array_mut().expect("an array");
        while list.len() <= index {
            list.push(Value::Object(serde_json::Map::new()));
        }
        // A page the element sets again wins over the one turned to.
        if slot == "legend" && list[index].get("scrollDataIndex") != part.get("scrollDataIndex") {
            self.legend_scroll = None;
        }
        list[index] = part;
        if slot == "visualMap" {
            self.visual.remove(&index);
        }
        if slot == "dataZoom" {
            for z in zooms(&self.option)
                .into_iter()
                .filter(|z| z.start_value.is_some() || z.end_value.is_some())
            {
                for a in &z.axes {
                    self.zoom.remove(a);
                }
            }
            self.zoom.extend(crate::zoom::windows(&self.option));
        }
        if matches!(slot, "xAxis" | "yAxis") {
            self.window_new_axes();
        }
        self.unhover();
    }

    /// Adds `rows` to the end of series `index`'s data: a model or a column
    /// store that grew, without its older rows handed over again.
    pub fn append_data(&mut self, index: usize, rows: impl IntoIterator<Item = Value>) {
        self.reread();
        self.prev = Some(self.shown.clone());
        if let Some(series) = self
            .option
            .get_mut("series")
            .and_then(|s| match s {
                Value::Array(a) => a.get_mut(index),
                one if index == 0 => Some(one),
                _ => None,
            })
            .and_then(Value::as_object_mut)
        {
            let data = series
                .entry("data")
                .or_insert_with(|| Value::Array(Vec::new()));
            if let Value::Array(d) = data {
                d.extend(rows);
            }
        }
        self.unhover();
    }

    /// Hands series `index` of the grid its values as columns, in place of
    /// the `data` its option writes, or takes them back with `None`. Its
    /// option writes `data: []`, so that it counts as a series with data of
    /// its own rather than one reading a dataset. [`Self::replace_option`]
    /// takes every series' columns back.
    pub fn set_columns(&mut self, index: usize, columns: Option<SeriesColumns>) {
        self.prepared = None;
        self.prev = Some(self.shown.clone());
        match columns {
            Some(c) => self.columns.insert(index, c),
            None => self.columns.remove(&index),
        };
        self.unhover();
    }

    /// The legend names switched off: what a declared legend says, over
    /// what the person toggled.
    pub fn set_hidden(&mut self, names: impl IntoIterator<Item = String>) {
        self.prepared = None;
        self.hidden = names.into_iter().collect();
        self.unhover();
    }

    /// The theme: `"light"`, `"dark"`, an object of colours, or null for the system's.
    pub fn set_theme(&mut self, theme: Value, system_dark: bool) {
        self.prepared = None;
        self.theme_value = theme;
        self.system_dark = system_dark;
    }

    pub fn theme(&self) -> Theme {
        let mut t = Theme::from_value(&self.theme_value, self.system_dark);
        t.overlay(&self.option);
        t
    }

    pub fn layout(&self) -> &Layout {
        &self.layout
    }

    /// Legend names switched off.
    pub fn hidden(&self) -> &BTreeSet<String> {
        &self.hidden
    }

    /// The window each zoomed axis shows, in percent: as the person moved
    /// it, else as the option gives it.
    pub fn zoom_windows(&self) -> BTreeMap<AxisKey, [f64; 2]> {
        let mut out = self.layout.resolved_zoom.clone();
        out.extend(self.zoom.iter().map(|(k, w)| (k.clone(), *w)));
        out
    }

    /// The window `key` shows in percent. One given by value is found by
    /// each layout from the axis's data, as ECharts' `AxisProxy` does, so a
    /// window given before its series has data still windows once it has.
    fn window(&self, key: &str) -> Option<[f64; 2]> {
        self.zoom
            .get(key)
            .or_else(|| self.layout.resolved_zoom.get(key))
            .copied()
    }

    /// Lay the chart out at `size` and draw it.
    pub fn build(&mut self, size: (f64, f64), measure: &dyn Measure, anim: Anim) -> Scene {
        let ready = self
            .prepared
            .take()
            .filter(|p| p.size == size && p.anim == anim);
        let (scene, layout, record) = match ready {
            Some(p) => (p.scene, p.layout, p.record),
            None => {
                self.settle_legend();
                self.formatters.begin();
                self.compose(size, measure, anim)
            }
        };
        if anim.morph >= 1.0 {
            self.prev = None;
        }
        self.layout = layout;
        self.shown = record;
        scene
    }

    /// Draws the chart as [`Self::build`] would, for the questions its
    /// functions have yet to answer, and changes nothing of what is shown.
    /// `keep` keeps the drawing for a build of the same `size` and `anim`
    /// to take, which is right only where `measure` is the build's own.
    /// A chart with no function has nothing to prepare.
    pub fn prepare(
        &mut self,
        size: (f64, f64),
        measure: &dyn Measure,
        anim: Anim,
        keep: bool,
    ) -> Vec<Question> {
        self.settle_legend();
        self.formatters.begin();
        let (scene, layout, record) = self.compose(size, measure, anim);
        self.prepared = keep.then_some(Prepared {
            size,
            anim,
            scene,
            layout,
            record,
        });
        self.formatters.unanswered()
    }

    fn compose(
        &self,
        size: (f64, f64),
        measure: &dyn Measure,
        anim: Anim,
    ) -> (Scene, Layout, Snapshot) {
        let theme = self.theme();
        let morph = anim.morph.clamp(0.0, 1.0);
        let prev = self.prev.as_ref().filter(|_| morph < 1.0);
        let asks = &self.formatters;
        if anim.reduced && prev.is_some() {
            // Reduced motion: the old values fade out under the new ones fading in.
            let (mut old, _, _) =
                self.draw(size, measure, &theme, &self.hidden, anim, prev, 0.0, asks);
            let (mut new, layout, record) =
                self.draw(size, measure, &theme, &self.hidden, anim, prev, 1.0, asks);
            old.fade_from(0, 1.0 - morph as f32);
            new.fade_from(0, morph as f32);
            old.marks.extend(new.marks);
            return (old, layout, record);
        }
        // `morph` comes eased by the app's animation, which picks the curve.
        let tween = if prev.is_some() { morph } else { 1.0 };
        self.draw(size, measure, &theme, &self.hidden, anim, prev, tween, asks)
    }

    #[allow(clippy::too_many_arguments)]
    fn ctx<'a>(
        &'a self,
        size: (f64, f64),
        measure: &'a dyn Measure,
        theme: &'a Theme,
        hidden: &'a BTreeSet<String>,
        anim: Anim,
        prev: Option<&'a Snapshot>,
        tween: f64,
        formatters: &'a Formatters,
    ) -> Ctx<'a> {
        let tables = self.tables.get_or_init(|| Tables::of(&self.option));
        let option = tables.written.as_ref().unwrap_or(&self.option);
        Ctx {
            option,
            theme,
            measure,
            size,
            hidden,
            zoom: &self.zoom,
            reads: &tables.reads,
            columns: &self.columns,
            anim,
            prev,
            held: &self.shown.held,
            tween,
            record: RefCell::new(Snapshot::default()),
            hover: self.hover,
            focus: self.hover.and_then(|at| Focus::of(option, at)),
            animation: self.option.get("animation").and_then(Value::as_bool) != Some(false),
            views: &self.views,
            visual: &self.visual,
            legend_scroll: self.legend_scroll,
            formatters,
        }
    }

    /// The names of a legend of which one is shown at a time, by the option
    /// as it is now; none of any other.
    fn single_names(&self) -> Vec<String> {
        if crate::component::legend_mode(&self.option) != LegendMode::Single {
            return Vec::new();
        }
        let theme = self.theme();
        // Names do not go by the size, nor by how wide a text is.
        let ctx = self.ctx(
            (0.0, 0.0),
            &Estimate,
            &theme,
            &self.hidden,
            Anim::default(),
            None,
            1.0,
            &self.formatters,
        );
        let legend = list(&self.option, "legend");
        crate::component::legend_listed(&ctx, legend[0])
            .into_iter()
            .map(|(name, ..)| name)
            .collect()
    }

    /// The names switched off once a legend of which one is shown at a time
    /// shows one: the first that is selected, else its first
    /// (`LegendModel.optionUpdated`). `None` of any other legend.
    fn settled(&self) -> Option<BTreeSet<String>> {
        let names = self.single_names();
        let first = names.iter().find(|n| !self.hidden.contains(*n));
        let shown = first.or(names.first())?;
        Some(self.only(&names, shown))
    }

    /// The names switched off with `shown` alone left of `names`.
    fn only(&self, names: &[String], shown: &str) -> BTreeSet<String> {
        let mut hidden = self.hidden.clone();
        hidden.extend(names.iter().cloned());
        hidden.remove(shown);
        hidden
    }

    fn settle_legend(&mut self) {
        if let Some(hidden) = self.settled() {
            self.hidden = hidden;
        }
    }

    /// `LegendModel.toggleSelected`: a name shown or hidden, or the one that
    /// is shown where only one is.
    fn select_legend(&mut self, name: &str) {
        let single = self.single_names();
        if !single.is_empty() {
            self.hidden = self.only(&single, name);
        } else if !self.hidden.remove(name) {
            self.hidden.insert(name.to_owned());
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw(
        &self,
        size: (f64, f64),
        measure: &dyn Measure,
        theme: &Theme,
        hidden: &BTreeSet<String>,
        anim: Anim,
        prev: Option<&Snapshot>,
        tween: f64,
        formatters: &Formatters,
    ) -> (Scene, Layout, Snapshot) {
        let ctx = self.ctx(size, measure, theme, hidden, anim, prev, tween, formatters);
        let mut scene = Scene::default();
        let mut layout = Layout::default();
        let area = Rect::new(0.0, 0.0, size.0, size.1);
        if theme.background.a > 0.0 {
            scene.rect(area, Fill::Solid(theme.background));
        }
        crate::cartesian::layout(&ctx, &mut scene, &mut layout, area);
        crate::pie::layout(&ctx, &mut scene, &mut layout, area);
        crate::series::layout(&ctx, &mut scene, &mut layout, area);
        crate::component::title(&ctx, &mut scene, area);
        crate::component::legend(&ctx, &mut scene, &mut layout, area);
        crate::zoom::sliders(&ctx, &mut scene, &mut layout, self.active_slider);
        if let Some(p) = self.pointer
            && !matches!(
                self.drag,
                Drag::Slider { .. }
                    | Drag::Inside { .. }
                    | Drag::Roam { moving: true, .. }
                    | Drag::Brush { moving: true, .. }
                    | Drag::Visual { .. }
            )
        {
            let hit = match self.stepped {
                Some(Stepped::Item(series, index)) => layout.hit_of(series, index),
                Some(Stepped::Axis { .. }) => None,
                None => hit_at(&layout, p),
            };
            let hit = hit.as_deref();
            // What the keys went to is pointed at wherever it is by now.
            let p = match self.stepped {
                Some(Stepped::Item(..)) => hit.map_or(p, |h| h.shape.anchor()),
                Some(Stepped::Axis { grid, value }) => layout
                    .grids
                    .get(grid)
                    .and_then(|g| {
                        let stops = stops(g, self.stops_at_gaps());
                        g.at(stops.get(nearest(&stops, |s| s.1, value)?)?.0)
                    })
                    .unwrap_or(p),
                None => p,
            };
            layout.tooltip = crate::component::tooltip(&ctx, &mut scene, &layout, p, hit);
        }
        let record = ctx.record.into_inner();
        (scene, layout, record)
    }

    /// The item under `p`, as last drawn.
    pub fn hit(&self, p: Point) -> Option<Cow<'_, Hit>> {
        hit_at(&self.layout, p)
    }

    pub fn pointer_move(&mut self, p: Point) -> Response {
        let mut r = Response::default();
        self.stepped = None;
        match self.drag.clone() {
            Drag::Press(from) if (p.x - from.x).hypot(p.y - from.y) > 4.0 => self.drag = Drag::None,
            Drag::Slider {
                index,
                part,
                from,
                window,
            } => {
                let Some(s) = self
                    .layout
                    .sliders
                    .iter()
                    .find(|s| s.index == index)
                    .cloned()
                else {
                    return r;
                };
                let z = &zooms(&self.option)[index];
                let d = if s.horizontal {
                    p.x - from.x
                } else {
                    p.y - from.y
                } / s.px_per_percent().max(1e-9);
                let next = match part {
                    SliderPart::Handle(i) => {
                        let mut w = window;
                        w[i] = (w[i] + d).clamp(0.0, 100.0);
                        if w[0] > w[1] {
                            w.swap(0, 1);
                        }
                        let span = (w[1] - w[0]).clamp(z.min_span, z.max_span);
                        if i == 0 {
                            [w[1] - span, w[1]]
                        } else {
                            [w[0], w[0] + span]
                        }
                    }
                    SliderPart::Filler => pan(window, d),
                    SliderPart::Track => {
                        let a = s.percent_at(from);
                        let b = s.percent_at(p);
                        clamp_window([a.min(b), a.max(b)], z.min_span, z.max_span)
                    }
                };
                self.set_window(index, next, &mut r);
                r.cursor = Some(if part == SliderPart::Filler {
                    "grabbing"
                } else {
                    "ew-resize"
                });
                return r;
            }
            Drag::Inside { index, last } => {
                if let Some(g) = self.layout.grids.iter().find(|g| g.rect.contains(last)) {
                    let rect = g.rect;
                    let z = &zooms(&self.option)[index];
                    let axes = z.axes.clone();
                    let mut changed = false;
                    for key in axes {
                        let w = self.window(&key).unwrap_or([0.0, 100.0]);
                        let span = w[1] - w[0];
                        let delta = if key.starts_with('x') {
                            -(p.x - last.x) / rect.w.max(1.0) * span
                        } else {
                            (p.y - last.y) / rect.h.max(1.0) * span
                        };
                        let next = pan(w, delta);
                        if next != w {
                            self.zoom.insert(key, next);
                            changed = true;
                        }
                    }
                    if changed {
                        let w = self.window_of(index);
                        r.events.push(json!({"type": "datazoom", "dataZoomIndex": index, "start": w[0], "end": w[1]}));
                        r.repaint = true;
                    }
                }
                self.drag = Drag::Inside { index, last: p };
                r.cursor = Some("grabbing");
                return r;
            }
            Drag::Roam {
                series,
                from,
                last,
                moving,
            } if moving || (p.x - from.x).hypot(p.y - from.y) > 4.0 => {
                if let Some(a) = self.roam_area(series) {
                    self.roam(&a, p.x - last.x, p.y - last.y, 1.0, p, &mut r);
                }
                self.drag = Drag::Roam {
                    series,
                    from,
                    last: p,
                    moving: true,
                };
                self.pointer = Some(p);
                r.cursor = Some("grabbing");
                return r;
            }
            Drag::Brush {
                series,
                dim,
                from,
                moving,
            } if moving || (p.x - from.x).hypot(p.y - from.y) > 4.0 => {
                if let Some(a) = self.brush_area(series, dim) {
                    let [t0, t1] = [a.t(from), a.t(p)];
                    let mut v = [a.scale.value(t0), a.scale.value(t1)];
                    v.sort_by(f64::total_cmp);
                    self.brush(series, dim, Some(v), &mut r);
                }
                self.drag = Drag::Brush {
                    series,
                    dim,
                    from,
                    moving: true,
                };
                self.pointer = Some(p);
                r.cursor = Some("crosshair");
                return r;
            }
            Drag::Visual {
                index, part, last, ..
            } => {
                self.visual_drag(index, part, last, p, &mut r);
                self.drag = Drag::Visual {
                    index,
                    part,
                    last: p,
                    moved: true,
                };
                self.pointer = Some(p);
                r.cursor = Some(visual_cursor(&part));
                return r;
            }
            _ => {}
        }
        self.pointer = Some(p);
        let hover = self.hit(p).map(|h| (h.series, h.index));
        let slider = self
            .layout
            .sliders
            .iter()
            .find(|s| s.part_at(p).is_some())
            .map(|s| s.index);
        r.repaint = hover != self.hover
            || slider != self.active_slider
            || !list(&self.option, "tooltip").is_empty();
        if hover != self.hover {
            self.hover_events(hover, &mut r);
        }
        self.hover = hover;
        self.active_slider = slider;
        r.cursor = if let Some(s) = self.layout.sliders.iter().find_map(|s| s.part_at(p)) {
            Some(match s {
                SliderPart::Handle(_) => "ew-resize",
                SliderPart::Filler => "grab",
                SliderPart::Track => "crosshair",
            })
        } else if let Some(a) = self.visual_at(p) {
            Some(visual_cursor(&a.part))
        } else if hover.is_some()
            || self.legend_at(p).is_some()
            || self.page_at(p).is_some()
            || self.action_at(p).is_some()
        {
            Some("pointer")
        } else if self.brush_at(p).is_some() {
            Some("crosshair")
        } else {
            None
        };
        r
    }

    pub fn leave(&mut self) -> Response {
        let repaint =
            self.pointer.is_some() || self.hover.is_some() || self.active_slider.is_some();
        let mut r = Response {
            repaint,
            ..Default::default()
        };
        self.hover_events(None, &mut r);
        self.pointer = None;
        self.stepped = None;
        self.hover = None;
        if !matches!(self.drag, Drag::Slider { .. }) {
            self.active_slider = None;
        }
        self.layout.tooltip = None;
        r
    }

    /// Moves the axis pointer, or the item a tooltip is on, as a key does,
    /// and shows the tooltip there. `None` where the chart has no use for
    /// the key, which is then for whatever the chart is in.
    ///
    /// With an axis tooltip the keys along the axis go from category to
    /// category as they are drawn, or from value to value on a value or a
    /// time axis, and those across it to the next plot area that way, at the
    /// nearest value on its own base axis. With an item tooltip left and
    /// right go through the items in the order written.
    pub fn step(&mut self, step: Step) -> Option<Response> {
        let tip = list(&self.option, "tooltip").into_iter().next()?;
        if !flag(tip, "show").unwrap_or(true) {
            return None;
        }
        let (at, stepped) = match text(tip, "trigger").unwrap_or("item") {
            "axis" => self.step_axis(step)?,
            "none" => return None,
            _ => {
                let (series, index) = self.step_item(step)?;
                let hit = self.layout.hit_of(series, index)?;
                (hit.shape.anchor(), Stepped::Item(series, index))
            }
        };
        let mut r = Response {
            repaint: self.pointer != Some(at) || self.stepped != Some(stepped),
            ..Default::default()
        };
        let item = match stepped {
            Stepped::Item(series, index) => Some((series, index)),
            Stepped::Axis { .. } => None,
        };
        if item != self.hover {
            self.hover_events(item, &mut r);
        }
        self.pointer = Some(at);
        self.stepped = Some(stepped);
        self.hover = item;
        Some(r)
    }

    /// Lets go of the item the pointer is on, whose place may be another
    /// item's now. The one the keys went to is known by its index.
    fn unhover(&mut self) {
        self.hover = match self.stepped {
            Some(Stepped::Item(series, index)) => Some((series, index)),
            _ => None,
        };
    }

    /// Whether the axis pointer stops at what has no value too: the
    /// tooltip's function is told of it, and a template has nothing to say.
    fn stops_at_gaps(&self) -> bool {
        list(&self.option, "tooltip")
            .first()
            .is_some_and(|tip| Formatters::is_function(tip, "formatter"))
    }

    /// Where `step` takes the axis pointer. Along an area's base axis it goes
    /// from stop to stop, and past the last one to the next area of the
    /// option's list, so that two keys reach every stop of a chart however
    /// its areas lie. Across it, it goes to the area on that side.
    fn step_axis(&self, step: Step) -> Option<(Point, Stepped)> {
        let gaps = self.stops_at_gaps();
        // An area with nowhere to stop is not there for the keys, nor is one
        // that draws none of its series, whose categories are still there.
        let areas: Vec<Area> = self
            .layout
            .grids
            .iter()
            .enumerate()
            .filter(|(_, grid)| !grid.tracks.is_empty())
            .filter_map(|(index, grid)| {
                Some(Area {
                    index,
                    grid,
                    horizontal: grid.base.as_ref()?.horizontal,
                    stops: stops(grid, gaps),
                })
            })
            .filter(|a| !a.stops.is_empty())
            .collect();
        let stepped = match self.stepped {
            Some(Stepped::Axis { grid, value }) => areas
                .iter()
                .position(|a| a.index == grid)
                .and_then(|a| Some((a, nearest(&areas[a].stops, |s| s.1, value)?))),
            _ => None,
        };
        let shown = stepped.or_else(|| {
            let p = self.pointer?;
            let a = areas.iter().position(|a| a.grid.rect.contains(p))?;
            let px = if areas[a].horizontal { p.x } else { p.y };
            Some((a, nearest(&areas[a].stops, |s| s.0, px)?))
        });
        let (a, at) = (shown.map_or(0, |(a, _)| a), shown.map(|(_, i)| i));
        let area = areas.get(a)?;
        let last = area.stops.len() - 1;
        let after = matches!(step, Step::Right | Step::Down);
        let (a, i) = match step {
            Step::First | Step::Last => {
                let low_first = area.stops[0].1 <= area.stops[last].1;
                let first = (step == Step::First) == low_first;
                (a, if first { 0 } else { last })
            }
            _ if matches!(step, Step::Left | Step::Right) != area.horizontal => {
                beside(&areas, a, at?, after)?
            }
            _ => match (at, after) {
                (None, true) => (a, 0),
                (None, false) => (a, last),
                (Some(i), true) if i < last => (a, i + 1),
                (Some(i), false) if i > 0 => (a, i - 1),
                (Some(_), true) if a + 1 < areas.len() => (a + 1, 0),
                (Some(_), false) if a > 0 => (a - 1, areas[a - 1].stops.len() - 1),
                (Some(i), _) => (a, i),
            },
        };
        let area = &areas[a];
        let (px, value) = area.stops[i];
        let grid = area.index;
        Some((area.grid.at(px)?, Stepped::Axis { grid, value }))
    }

    /// The item `step` goes to from the one a tooltip is on.
    fn step_item(&self, step: Step) -> Option<(usize, usize)> {
        let items = self.layout.item_keys();
        let last = items.len().checked_sub(1)?;
        let on = match self.stepped {
            Some(Stepped::Item(series, index)) => Some((series, index)),
            _ => self.hover,
        };
        // `Err` is where one that is gone would be: between its neighbours.
        let now = on.map(|h| items.binary_search(&h));
        let i = match step {
            Step::First => 0,
            Step::Last => last,
            Step::Right => match now {
                Some(Ok(i)) => (i + 1).min(last),
                Some(Err(i)) => i.min(last),
                None => 0,
            },
            Step::Left => match now {
                Some(Ok(i) | Err(i)) => i.saturating_sub(1),
                None => last,
            },
            Step::Up | Step::Down => return None,
        };
        Some(items[i])
    }

    /// Hides the tooltip and its axis pointer, as Escape does. `None` where
    /// none shows.
    pub fn dismiss(&mut self) -> Option<Response> {
        let shows = self.stepped.is_some() || self.layout.tooltip.is_some();
        shows.then(|| self.leave())
    }

    /// Whether the keyboard put the tooltip where it is.
    pub fn is_stepped(&self) -> bool {
        self.stepped.is_some()
    }

    /// The chart in words, as last drawn (`crate::aria`).
    pub fn spoken(&self) -> Spoken {
        crate::aria::describe(&self.option, &self.hidden, &self.layout)
    }

    /// The chart in words before it is drawn: laid out at `size` for this
    /// alone, and nothing of it kept.
    pub fn spoken_at(&self, size: (f64, f64)) -> Spoken {
        let none = Formatters::default();
        let theme = self.theme();
        let settled = self.settled();
        let hidden = settled.as_ref().unwrap_or(&self.hidden);
        let (_, layout, _) = self.draw(
            size,
            &Estimate,
            &theme,
            hidden,
            Anim::default(),
            None,
            1.0,
            &none,
        );
        crate::aria::describe(&self.option, hidden, &layout)
    }

    /// ECharts' `mouseout` for the item the pointer leaves and `mouseover`
    /// for the one it enters.
    fn hover_events(&self, next: Option<(usize, usize)>, r: &mut Response) {
        let event = |kind: &str, (series, index): (usize, usize)| {
            let h = self.layout.hit_of(series, index)?;
            Some(json!({
                "type": kind, "componentType": "series", "seriesIndex": series,
                "seriesName": &*h.series_name, "dataIndex": index, "name": h.name, "value": h.raw.json(),
            }))
        };
        if let Some(e) = self
            .hover
            .filter(|&h| Some(h) != next)
            .and_then(|h| event("mouseout", h))
        {
            r.events.push(e);
        }
        if let Some(e) = next
            .filter(|&h| Some(h) != self.hover)
            .and_then(|h| event("mouseover", h))
        {
            r.events.push(e);
        }
    }

    /// Where a part of the chart was last drawn, in the item: a point a
    /// pointer put there is on it. What ECharts' `convertToPixel` answers
    /// for an item, extended to the parts a person reaches for. `part` is
    /// `item:<series>:<data>`, `legend:<name>`, `grid:<index>` (its
    /// middle), `slider:<index>:start|end|filler`, or
    /// `breadcrumb:<series>:<name>`.
    pub fn point_of(&self, part: &str) -> Option<Point> {
        let mut it = part.splitn(3, ':');
        let kind = it.next()?;
        let a = it.next()?;
        let b = it.next();
        let mid = |r: &Rect| Point::new(r.x + r.w / 2.0, r.y + r.h / 2.0);
        match kind {
            "item" => {
                let (series, index) = (a.parse::<usize>().ok()?, b?.parse::<usize>().ok()?);
                let h = self.layout.hit_of(series, index)?;
                Some(match &h.shape {
                    HitShape::Rect(r) => mid(r),
                    HitShape::Circle(c, _) => *c,
                    HitShape::Sector { c, r0, r1, a0, a1 } => {
                        let (r, a) = ((r0 + r1) / 2.0, (a0 + a1) / 2.0);
                        Point::new(c.x + r * a.cos(), c.y + r * a.sin())
                    }
                })
            }
            "legend" => self
                .layout
                .legend
                .iter()
                .find(|(_, n)| n == a)
                .map(|(r, _)| mid(r)),
            // A scroll legend's `prev` or `next` arrow.
            "legendPage" => {
                let pages = self.layout.legend_pages.as_ref()?;
                match a {
                    "prev" => Some(mid(&pages.prev)),
                    "next" => Some(mid(&pages.next)),
                    _ => None,
                }
            }
            "grid" => self
                .layout
                .grids
                .get(a.parse::<usize>().ok()?)
                .map(|g| mid(&g.rect)),
            // A visualMap's `low` or `high` handle, its `range` between
            // them, or `piece:<n>`.
            "visualMap" => {
                let index = a.parse::<usize>().ok()?;
                let part = b?;
                self.layout
                    .visual
                    .iter()
                    .rev()
                    .filter(|v| v.index == index)
                    .find(|v| match (v.part, part) {
                        (VisualPart::Handle(0, _), "low") | (VisualPart::Handle(1, _), "high") => {
                            true
                        }
                        (VisualPart::Range(_), "range") => true,
                        (VisualPart::Piece(k), p) => {
                            p.strip_prefix("piece:") == Some(&k.to_string())
                        }
                        _ => false,
                    })
                    .map(|v| mid(&v.rect))
            }
            "slider" => {
                let s = self
                    .layout
                    .sliders
                    .iter()
                    .find(|s| s.index == a.parse::<usize>().unwrap_or(usize::MAX))?;
                let [e0, e1] = s.edges();
                let along = match b? {
                    "start" => e0,
                    "end" => e1,
                    "filler" => (e0 + e1) / 2.0,
                    _ => return None,
                };
                Some(if s.horizontal {
                    Point::new(along, s.frame.y + s.frame.h / 2.0)
                } else {
                    Point::new(s.frame.x + s.frame.w / 2.0, along)
                })
            }
            "breadcrumb" => {
                let (series, label) = (a.parse::<usize>().ok()?, format!("breadcrumb:{}", b?));
                self.layout
                    .actions
                    .iter()
                    .find(|x| x.series == series && x.label.as_deref() == Some(label.as_str()))
                    .map(|x| match &x.shape {
                        HitShape::Rect(r) => mid(r),
                        shape => shape.anchor(),
                    })
            }
            _ => None,
        }
    }

    /// What the chart shows, as last drawn, for whoever observes it (a
    /// test, an inspector, an agent): its grids, axes and their ticks, the
    /// legend and what it has switched off, the sliders' windows, and each
    /// item with its value and colour.
    pub fn describe(&self) -> Value {
        let rect = |r: &Rect| json!({"x": r.x, "y": r.y, "width": r.w, "height": r.h});
        // Rounded to a tenth of a pixel or a degree, so that a scenario can name it.
        let tenth = |v: f64| (v * 10.0).round() / 10.0;
        let shape = |s: &HitShape| match s {
            HitShape::Rect(r) => {
                json!({"x": tenth(r.x), "y": tenth(r.y), "width": tenth(r.w), "height": tenth(r.h)})
            }
            HitShape::Circle(c, r) => json!({"cx": tenth(c.x), "cy": tenth(c.y), "r": tenth(*r)}),
            HitShape::Sector { c, r0, r1, a0, a1 } => json!({
                "cx": tenth(c.x), "cy": tenth(c.y), "r0": tenth(*r0), "r1": tenth(*r1),
                "startAngle": tenth(a0.to_degrees()), "endAngle": tenth(a1.to_degrees()),
            }),
        };
        let theme = self.theme();
        let extras: std::collections::HashMap<(usize, usize), &crate::model::ItemExtras> = self
            .layout
            .extras
            .iter()
            .map(|x| ((x.series, x.index), x))
            .collect();
        let axes: Vec<Value> = self
            .layout
            .grids
            .iter()
            .flat_map(|g| g.axes.iter())
            .map(|a| {
                let ticks: Vec<Value> = match &a.scale {
                    crate::scale::Scale::Value(s) => s.ticks().into_iter().map(|t| json!(t)).collect(),
                    // The categories the window shows.
                    crate::scale::Scale::Category { count, .. } => {
                        a.categories.iter().skip(a.offset.max(0.0) as usize).take(*count).map(|c| json!(c)).collect()
                    }
                };
                // Where each label is drawn, so a check can see it stays inside.
                // A turned one's box is the turned label's bounds, and its
                // turn is in ECharts' degrees, anticlockwise.
                let labels: Vec<Value> = a.labels.iter().map(|AxisLabel { text, bounds: r, turn, size }| {
                    let mut l = json!({
                        "text": text, "x": tenth(r.x), "y": tenth(r.y), "width": tenth(r.w), "height": tenth(r.h),
                        "size": size,
                    });
                    if *turn != 0.0 {
                        l["rotate"] = json!(tenth(-turn.to_degrees()));
                    }
                    l
                }).collect();
                let kind = match a.scale {
                    Scale::Category { .. } => "category",
                    _ if a.time => "time",
                    _ => "value",
                };
                json!({"axis": a.key, "type": kind, "ticks": ticks, "labels": labels})
            })
            .collect();
        json!({
            "dark": theme.dark,
            "background": theme.background.css(),
            "text": theme.text_primary.css(),
            "fontFamily": theme.font_family,
            "fontSize": theme.font_size,
            "palette": theme.palette.iter().map(|c| c.css()).collect::<Vec<_>>(),
            "grids": self.layout.grids.iter().map(|g| rect(&g.rect)).collect::<Vec<_>>(),
            "axes": axes,
            "legend": self.legend_entries().into_iter().map(|(n, shown)| json!({"name": n, "selected": !self.hidden.contains(&n), "shown": shown})).collect::<Vec<_>>(),
            "legendPages": self.layout.legend_pages.as_ref().map(|p| json!({"current": p.current + 1, "total": p.starts.len(), "text": p.text})),
            "sliders": self.layout.sliders.iter().map(|s| json!({"dataZoomIndex": s.index, "start": s.window[0], "end": s.window[1]})).collect::<Vec<_>>(),
            "items": self.layout.all_hits().map(|h| {
                let mut item = json!({
                    "seriesIndex": h.series, "seriesName": &*h.series_name, "dataIndex": h.index,
                    "name": h.name, "value": h.raw.json(), "color": h.color.css(),
                    "shape": shape(&h.shape),
                });
                if let Some([low, high]) = h.value.range() {
                    item["low"] = json!(low);
                    item["high"] = json!(high);
                }
                if let Some(x) = extras.get(&(h.series, h.index)) {
                    if let Some(w) = &x.whisker {
                        item["whisker"] = shape(&HitShape::Rect(*w));
                    }
                    if let Some(l) = &x.label {
                        item["label"] = json!({
                            "text": l.text, "x": tenth(l.at.x), "y": tenth(l.at.y),
                            "align": l.align, "baseline": l.baseline,
                        });
                    }
                }
                item
            }).collect::<Vec<_>>(),
            // Where each line series' line is drawn.
            "lines": self.layout.lines.iter().map(|(series, r)| json!({
                "seriesIndex": series,
                "x": tenth(r.x), "y": tenth(r.y), "width": tenth(r.w), "height": tenth(r.h),
            })).collect::<Vec<_>>(),
            // The breadcrumbs' items, in order, by series.
            "breadcrumbs": self.layout.actions.iter().filter_map(|x| {
                let name = x.label.as_deref()?.strip_prefix("breadcrumb:")?;
                Some(json!({"seriesIndex": x.series, "name": name}))
            }).collect::<Vec<_>>(),
            "visualMaps": self.layout.visual_maps.iter().map(|v| match v.range {
                Some(range) => json!({"visualMapIndex": v.index, "range": range}),
                None => json!({"visualMapIndex": v.index, "pieces": v.pieces.iter().map(|(k, t, on)| {
                    json!({"index": k, "text": t, "selected": on})
                }).collect::<Vec<_>>()}),
            }).collect::<Vec<_>>(),
            "views": self.views.iter().map(|(i, v)| json!({
                "seriesIndex": i, "root": v.root, "target": v.target,
                "toggled": v.toggled.iter().collect::<Vec<_>>(),
                "roam": v.roam,
                "brush": v.brush.iter().map(|(d, i)| json!({"dim": d, "interval": i})).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
        })
    }

    /// What the tooltip shows now, as lines of text; empty when none shows.
    pub fn tooltip_text(&self) -> &str {
        self.layout.tooltip.as_deref().unwrap_or("")
    }

    pub fn press(&mut self, p: Point) -> Response {
        let mut r = Response::default();
        if let Some(step) = self.page_at(p) {
            self.turn_legend(step, &mut r);
            return r;
        }
        if let Some(name) = self.legend_at(p).map(str::to_owned) {
            self.select_legend(&name);
            self.prev = Some(self.shown.clone());
            let selected: serde_json::Map<String, Value> = self
                .legend_entries()
                .into_iter()
                .map(|(n, _)| {
                    let on = !self.hidden.contains(&n);
                    (n, json!(on))
                })
                .collect();
            r.events
                .push(json!({"type": "legendselectchanged", "name": name, "selected": selected}));
            r.repaint = true;
            r.animate = true;
            return r;
        }
        if let Some(a) = self.visual_at(p) {
            let (index, part) = (a.index, a.part);
            match part {
                VisualPart::Piece(key) => self.click_piece(index, key, &mut r),
                _ => {
                    self.drag = Drag::Visual {
                        index,
                        part,
                        last: p,
                        moved: false,
                    }
                }
            }
            return r;
        }
        if let Some(s) = self.layout.sliders.iter().find(|s| s.part_at(p).is_some()) {
            let part = s.part_at(p).unwrap();
            self.drag = Drag::Slider {
                index: s.index,
                part,
                from: p,
                window: s.window,
            };
            self.active_slider = Some(s.index);
            r.repaint = true;
            return r;
        }
        if self.hit(p).is_none()
            && let Some(index) = self.inside_zoom_at(p)
        {
            self.drag = Drag::Inside { index, last: p };
            return r;
        }
        if let Some(a) = self.roam_at(p).filter(|a| a.pan) {
            self.drag = Drag::Roam {
                series: a.series,
                from: p,
                last: p,
                moving: false,
            };
            return r;
        }
        if let Some(a) = self.brush_at(p) {
            self.drag = Drag::Brush {
                series: a.series,
                dim: a.dim,
                from: p,
                moving: false,
            };
            return r;
        }
        self.drag = Drag::Press(p);
        r
    }

    pub fn release(&mut self, p: Point) -> Response {
        let mut r = Response::default();
        let drag = std::mem::replace(&mut self.drag, Drag::None);
        match drag {
            Drag::Press(from)
            | Drag::Roam {
                from,
                moving: false,
                ..
            }
            | Drag::Brush {
                from,
                moving: false,
                ..
            } if (p.x - from.x).hypot(p.y - from.y) <= 4.0 => {
                // A click in an axis' band takes its interval away
                // (`removeOnClick`).
                if let Drag::Brush { series, dim, .. } = drag {
                    self.brush(series, dim, None, &mut r);
                }
                if let Some(a) = self.action_at(p) {
                    self.act(a.0, a.1, &mut r);
                }
                if let Some(h) = self.hit(p) {
                    r.events.push(json!({
                        "type": "click",
                        "componentType": "series",
                        "seriesIndex": h.series,
                        "seriesName": &*h.series_name,
                        "dataIndex": h.index,
                        "name": h.name,
                        "value": h.raw.json(),
                    }));
                }
            }
            Drag::Visual {
                index,
                part: VisualPart::Handle(_, bar) | VisualPart::Range(bar),
                moved: true,
                ..
            } if !bar.realtime => {
                // Without `realtime` the range is told once, when let go.
                if let Some(range) = self.visual.get(&index).and_then(|v| v.range) {
                    push_range(index, range, &mut r);
                }
            }
            Drag::Slider { .. } => {
                self.active_slider = self
                    .layout
                    .sliders
                    .iter()
                    .find(|s| s.part_at(p).is_some())
                    .map(|s| s.index);
                r.repaint = true;
            }
            _ => {}
        }
        // The pointer is still where it was: it shows what it is over now,
        // not the cursor of the drag that ended.
        let over = self.pointer_move(p);
        r.cursor = over.cursor;
        r.repaint |= over.repaint;
        r.events.extend(over.events);
        r
    }

    /// The wheel, in notches (positive away from the person: zoom in).
    pub fn wheel(&mut self, p: Point, notches: f64) -> Response {
        let mut r = Response::default();
        let Some(index) = self.inside_zoom_at(p) else {
            // A wheel notch scales a roaming series by 1.2, the step
            // ECharts' RoamController takes for a mouse wheel's.
            if let Some(a) = self.roam_at(p).filter(|a| a.zoom) {
                self.roam(&a, 0.0, 0.0, 1.2f64.powf(notches), p, &mut r);
            }
            return r;
        };
        let z = zooms(&self.option)[index].clone();
        if z.lock || crate::option::flag(&z.opt, "zoomOnMouseWheel") == Some(false) {
            return r;
        }
        let Some(g) = self.layout.grids.iter().find(|g| g.rect.contains(p)) else {
            return r;
        };
        let rect = g.rect;
        let scale = 1.25f64.powf(-notches);
        for key in &z.axes {
            let w = self.window(key).unwrap_or([z.start, z.end]);
            let at = if key.starts_with('x') {
                (p.x - rect.x) / rect.w.max(1.0)
            } else {
                (rect.bottom() - p.y) / rect.h.max(1.0)
            };
            self.zoom.insert(
                key.clone(),
                zoom_about(w, at, scale, z.min_span, z.max_span),
            );
        }
        let w = self.window_of(index);
        r.events
            .push(json!({"type": "datazoom", "dataZoomIndex": index, "start": w[0], "end": w[1]}));
        r.repaint = true;
        r
    }

    /// `dispatchAction({type: 'dataZoom'})`: a window set from outside.
    pub fn zoom_to(&mut self, index: usize, start: f64, end: f64) -> Response {
        let mut r = Response::default();
        let Some(z) = zooms(&self.option).get(index).cloned() else {
            return r;
        };
        self.set_window(
            index,
            clamp_window([start, end], z.min_span, z.max_span),
            &mut r,
        );
        r
    }

    /// Every name of the legend, and whether its page shows it.
    fn legend_entries(&self) -> Vec<(String, bool)> {
        match &self.layout.legend_pages {
            Some(p) => {
                let shown = p.shown();
                p.names
                    .iter()
                    .enumerate()
                    .map(|(i, n)| (n.clone(), shown.contains(&i)))
                    .collect()
            }
            None => self
                .layout
                .legend
                .iter()
                .map(|(_, n)| (n.clone(), true))
                .collect(),
        }
    }

    /// The legend's name under `p`, if pressing it does something.
    fn legend_at(&self, p: Point) -> Option<&str> {
        if crate::component::legend_mode(&self.option) == LegendMode::None {
            return None;
        }
        let mut names = self.layout.legend.iter();
        names.find(|(r, _)| r.contains(p)).map(|(_, n)| n.as_str())
    }

    /// Which way the scroll legend's arrow under `p` turns, if it can.
    fn page_at(&self, p: Point) -> Option<isize> {
        let pages = self.layout.legend_pages.as_ref()?;
        if pages.prev.contains(p) && pages.current > 0 {
            Some(-1)
        } else if pages.next.contains(p) && pages.current + 1 < pages.starts.len() {
            Some(1)
        } else {
            None
        }
    }

    fn turn_legend(&mut self, step: isize, r: &mut Response) {
        let Some(pages) = &self.layout.legend_pages else {
            return;
        };
        let page = pages
            .current
            .saturating_add_signed(step)
            .min(pages.starts.len() - 1);
        let index = pages.starts[page];
        self.scroll_to(index, r);
    }

    fn scroll_to(&mut self, index: usize, r: &mut Response) {
        if self.legend_scroll == Some(index) {
            return;
        }
        self.legend_scroll = Some(index);
        r.events
            .push(json!({"type": "legendscroll", "scrollDataIndex": index}));
        r.repaint = true;
    }

    /// `dispatchAction({type: 'legendScroll', scrollDataIndex})`: the scroll
    /// legend turns to the page holding that name.
    pub fn scroll_legend(&mut self, index: usize) -> Response {
        let mut r = Response::default();
        self.scroll_to(index, &mut r);
        r
    }

    /// `dispatchAction({type: 'legendToggleSelect'})`.
    pub fn toggle_legend(&mut self, name: &str) -> Response {
        self.select_legend(name);
        self.prev = Some(self.shown.clone());
        Response {
            repaint: true,
            animate: true,
            ..Default::default()
        }
    }

    /// What each series' view is now: drilled, zoomed, folded, roamed, brushed.
    pub fn views(&self) -> &BTreeMap<usize, SeriesView> {
        &self.views
    }

    /// `dispatchAction` of a series' own action: `treemapRootToNode`,
    /// `sunburstRootToNode`, `treemapZoomToNode`, or a tree node folded or
    /// unfolded.
    pub fn act(&mut self, series: usize, action: Action, r: &mut Response) {
        let sunburst = list(&self.option, "series")
            .get(series)
            .is_some_and(|s| text(s, "type") == Some("sunburst"));
        let view = self.views.entry(series).or_default();
        let event = match &action {
            Action::RootToNode(path) => {
                if view.root == *path && view.target.is_none() {
                    return;
                }
                view.root = path.clone();
                view.target = None;
                let kind = match sunburst {
                    true => "sunburstRootToNode",
                    false => "treemapRootToNode",
                };
                json!({"type": kind, "seriesIndex": series, "path": path})
            }
            Action::ZoomToNode(path) => {
                if view.target.as_ref() == Some(path) {
                    return;
                }
                view.target = Some(path.clone());
                json!({"type": "treemapZoomToNode", "seriesIndex": series, "path": path})
            }
            Action::Toggle(path) => {
                if !view.toggled.remove(path) {
                    view.toggled.insert(path.clone());
                }
                json!({"type": "treeExpandAndCollapse", "seriesIndex": series, "path": path})
            }
        };
        self.prev = Some(self.shown.clone());
        r.events.push(event);
        r.repaint = true;
        r.animate = true;
    }

    /// The topmost series that roams at `p`, as last drawn.
    fn roam_at(&self, p: Point) -> Option<RoamArea> {
        self.layout
            .roams
            .iter()
            .rev()
            .find(|a| a.rect.contains(p))
            .cloned()
    }

    fn roam_area(&self, series: usize) -> Option<RoamArea> {
        self.layout
            .roams
            .iter()
            .find(|a| a.series == series)
            .cloned()
    }

    /// `dispatchAction({type: 'graphRoam'})`: moves a series' view by
    /// `dx`, `dy` and scales it by `zoom` about `origin`, within its
    /// `scaleLimit` (`roamHelper.ts`, `updateViewOnPan`, `updateViewOnZoom`).
    fn roam(&mut self, a: &RoamArea, dx: f64, dy: f64, zoom: f64, origin: Point, r: &mut Response) {
        let view = self.views.entry(a.series).or_default();
        let [x, y, s] = view.roam.unwrap_or([0.0, 0.0, 1.0]);
        let scaled = (s * zoom).max(a.limit.0).min(a.limit.1);
        let f = scaled / s;
        let next = [
            origin.x - (origin.x - x) * f + dx,
            origin.y - (origin.y - y) * f + dy,
            scaled,
        ];
        if next == [x, y, s] {
            return;
        }
        view.roam = Some(next);
        let mut event = if zoom == 1.0 {
            json!({"type": "graphRoam", "seriesIndex": a.series, "dx": dx, "dy": dy})
        } else {
            json!({"type": "graphRoam", "seriesIndex": a.series, "zoom": f, "originX": origin.x, "originY": origin.y})
        };
        event["roam"] = json!(next);
        r.events.push(event);
        r.repaint = true;
    }

    /// The parallel axis whose band is at `p`, as last drawn.
    fn brush_at(&self, p: Point) -> Option<BrushArea> {
        self.layout
            .brushes
            .iter()
            .rev()
            .find(|a| a.rect.contains(p))
            .cloned()
    }

    fn brush_area(&self, series: usize, dim: usize) -> Option<BrushArea> {
        self.layout
            .brushes
            .iter()
            .find(|a| a.series == series && a.dim == dim)
            .cloned()
    }

    /// `dispatchAction({type: 'axisAreaSelect'})`: sets or clears the
    /// interval of one parallel axis, in its values, and tells it as
    /// ECharts' `axisareaselected` does, for every drag step
    /// (`realtime: true`).
    pub fn brush(
        &mut self,
        series: usize,
        dim: usize,
        interval: Option<[f64; 2]>,
        r: &mut Response,
    ) {
        let view = self.views.entry(series).or_default();
        let changed = match interval {
            Some(v) => view.brush.insert(dim, v) != Some(v),
            None => view.brush.remove(&dim).is_some(),
        };
        if !changed {
            return;
        }
        let intervals: Vec<[f64; 2]> = interval.into_iter().collect();
        let mut path = vec![dim as f64];
        path.extend(interval.into_iter().flatten());
        r.events.push(json!({
            "type": "axisareaselected", "seriesIndex": series,
            "parallelAxisDim": dim, "intervals": intervals, "path": path,
        }));
        r.repaint = true;
    }

    fn visual_at(&self, p: Point) -> Option<&VisualArea> {
        // Handles are drawn over the range, and pushed after it.
        self.layout.visual.iter().rev().find(|a| a.rect.contains(p))
    }

    /// Takes a visualMap's range along with the pointer from `last` to `p`:
    /// a handle pushes the other rather than cross it, the range between
    /// them moves whole.
    fn visual_drag(
        &mut self,
        index: usize,
        part: VisualPart,
        last: Point,
        p: Point,
        r: &mut Response,
    ) {
        let (handle, bar) = match part {
            VisualPart::Handle(end, bar) => (Some(end), bar),
            VisualPart::Range(bar) => (None, bar),
            VisualPart::Piece(_) => return,
        };
        let Some(range) = self.shown_map(index).and_then(|v| v.range) else {
            return;
        };
        let mut ends = range;
        let extent = [bar.min.min(bar.max), bar.max.max(bar.min)];
        crate::visual_map::slider_move(
            bar.delta(p.x - last.x, p.y - last.y),
            &mut ends,
            extent,
            handle,
            Some(0.0),
            None,
        );
        if ends == range {
            return;
        }
        self.visual.entry(index).or_default().range = Some(ends);
        r.repaint = true;
        if bar.realtime {
            push_range(index, ends, r);
        }
    }

    /// A click on a piece of a piecewise visualMap: it switches, or in
    /// `single` mode becomes the only one on.
    fn click_piece(&mut self, index: usize, key: usize, r: &mut Response) {
        let Some(shown) = self.shown_map(index).filter(|v| v.range.is_none()) else {
            return;
        };
        let selected: BTreeSet<usize> = shown.pieces.iter().filter(|p| p.2).map(|p| p.0).collect();
        let vm = list(&self.option, "visualMap")
            .get(index)
            .copied()
            .cloned()
            .unwrap_or(Value::Null);
        let next =
            crate::visual_map::click_piece(crate::visual_map::selected_mode(&vm), &selected, key);
        if next == selected {
            return;
        }
        let keys: Vec<f64> = next.iter().map(|k| *k as f64).collect();
        self.visual.entry(index).or_default().selected = Some(next);
        r.events.push(json!({
            "type": "datarangeselected", "visualMapIndex": index,
            "selected": keys, "path": keys,
        }));
        r.repaint = true;
    }

    /// Visual map `index` as last drawn.
    fn shown_map(&self, index: usize) -> Option<&VisualShown> {
        self.layout.visual_maps.iter().find(|v| v.index == index)
    }

    fn action_at(&self, p: Point) -> Option<(usize, Action)> {
        self.layout
            .actions
            .iter()
            .rev()
            .find(|a| a.shape.contains(p))
            .map(|a| (a.series, a.action.clone()))
    }

    fn window_of(&self, index: usize) -> [f64; 2] {
        let z = &zooms(&self.option)[index];
        z.axes
            .iter()
            .find_map(|a| self.window(a))
            .unwrap_or([z.start, z.end])
    }

    fn set_window(&mut self, index: usize, w: [f64; 2], r: &mut Response) {
        let z = zooms(&self.option)[index].clone();
        if self.window_of(index) == w {
            return;
        }
        for a in &z.axes {
            self.zoom.insert(a.clone(), w);
        }
        r.events
            .push(json!({"type": "datazoom", "dataZoomIndex": index, "start": w[0], "end": w[1]}));
        r.repaint = true;
    }

    fn inside_zoom_at(&self, p: Point) -> Option<usize> {
        let g = self.layout.grids.iter().find(|g| g.rect.contains(p))?;
        zooms(&self.option)
            .into_iter()
            .find(|z| {
                z.inside
                    && crate::option::flag(&z.opt, "disabled") != Some(true)
                    && g.axes.iter().any(|a| z.axes.contains(&a.key))
            })
            .map(|z| z.index)
    }
}

/// A plot area the keys can stop in.
struct Area<'a> {
    /// Its place in the layout's grids.
    index: usize,
    grid: &'a GridInfo,
    /// Whether its base axis is.
    horizontal: bool,
    /// Never empty ([`stops`]).
    stops: Vec<(f64, f64)>,
}

/// The area on one side of area `from` across its base axis, after it (under
/// it, to its right) or before, and the stop there that goes with stop `at`:
/// the nearest that way of those over or beside it, else of any. `None` at
/// the last one, so that the key can go on to scroll the page.
fn beside(areas: &[Area], from: usize, at: usize, after: bool) -> Option<(usize, usize)> {
    let here = &areas[from];
    // An area's ends across the base axis, and along it.
    let across = |a: &Area| {
        let r = a.grid.rect;
        let (x, y) = ([r.x, r.right()], [r.y, r.bottom()]);
        if here.horizontal { (y, x) } else { (x, y) }
    };
    let (own, own_along) = across(here);
    let middle = |e: [f64; 2]| (e[0] + e[1]) / 2.0;
    let far = |a: &Area| {
        let there = middle(across(a).0);
        if after {
            there - own[1]
        } else {
            own[0] - there
        }
    };
    let apart = |a: &Area| {
        let along = across(a).1;
        along[0] >= own_along[1] || along[1] <= own_along[0]
    };
    let aside = |a: &Area| (middle(across(a).1) - middle(own_along)).abs();
    let (next, area) = areas
        .iter()
        .enumerate()
        .filter(|(_, a)| far(a) > 0.0)
        .min_by(|(_, a), (_, b)| {
            apart(a)
                .cmp(&apart(b))
                .then(far(a).total_cmp(&far(b)))
                .then(aside(a).total_cmp(&aside(b)))
        })?;
    let (px, value) = here.stops[at];
    let named = |a: &Area| {
        let base = a.grid.base.as_ref();
        base.is_some_and(|b| matches!(b.scale, Scale::Category { .. }))
    };
    let stop = if area.horizontal != here.horizontal {
        // The key goes along that one's base axis: the end it comes in at.
        if after { 0 } else { area.stops.len() - 1 }
    } else if named(area) == named(here) {
        nearest(&area.stops, |s| s.1, value)?
    } else {
        // A category and a number go together only by where they are drawn.
        nearest(&area.stops, |s| s.0, px)?
    };
    Some((next, stop))
}

/// Where the axis pointer stops in `grid`, as drawn: the pixel along its
/// base axis and the value there, left to right or top to bottom. Every
/// category, or on an axis of values every item, and with `gaps` those
/// written with no value.
fn stops(grid: &GridInfo, gaps: bool) -> Vec<(f64, f64)> {
    let Some(base) = &grid.base else {
        return Vec::new();
    };
    let r = grid.rect;
    let (from, to) = if base.horizontal {
        (r.x, r.right())
    } else {
        (r.y, r.bottom())
    };
    let mut stops: Vec<(f64, f64)> = match &base.scale {
        Scale::Category { count, .. } => (0..*count)
            .map(|i| i as f64 + base.offset)
            .map(|v| (base.to_px(v), v))
            .collect(),
        Scale::Value(_) => {
            let along = |p: Point| if base.horizontal { p.x } else { p.y };
            let items = |t: &Track| -> Vec<(f64, f64)> {
                let drawn = t.items.iter().map(|(b, _, p, _)| (along(*p), *b));
                let empty = t.gaps.iter().filter(|_| gaps);
                drawn
                    .chain(empty.map(|(b, _)| (base.px_of(*b), *b)))
                    .collect()
            };
            grid.tracks.iter().flat_map(items).collect()
        }
    };
    stops.retain(|(px, _)| (from - 0.5..=to + 0.5).contains(px));
    stops.sort_by(|a, b| a.0.total_cmp(&b.0));
    stops.dedup_by(|a, b| a.1 == b.1);
    stops
}

/// The index of the stop whose pixel or value, as `by` reads it, is
/// nearest to `v`.
fn nearest(stops: &[(f64, f64)], by: impl Fn(&(f64, f64)) -> f64, v: f64) -> Option<usize> {
    let far = |i: &usize| (by(&stops[*i]) - v).abs();
    (0..stops.len()).min_by(|a, b| far(a).total_cmp(&far(b)))
}

fn hit_at(layout: &Layout, p: Point) -> Option<Cow<'_, Hit>> {
    layout.hit_at(p)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formatter::marker;
    use crate::scene::{Align, Baseline, Estimate, Mark, Measure, Text};

    fn bars() -> Value {
        json!({
            "legend": {},
            "tooltip": {"trigger": "axis"},
            "xAxis": {"type": "category", "data": ["Mon", "Tue", "Wed"]},
            "yAxis": {},
            "series": [{"name": "Sales", "type": "bar", "data": [5, 20, 36]}, {"name": "Cost", "type": "line", "data": [3, 9, 12]}]
        })
    }

    /// Builds `c` as a host with functions does: `call` answers what a
    /// build asks until it asks no more. How many calls that took.
    fn formatted(c: &mut Chart, call: impl Fn(&[Value]) -> Option<String>) -> (Scene, usize) {
        let mut calls = 0;
        loop {
            let scene = c.build((400.0, 300.0), &Estimate, Anim::default());
            let open = c.formatters().unanswered();
            if open.is_empty() {
                return (scene, calls);
            }
            for q in open {
                calls += 1;
                c.formatters().answer(&q, call(&q.args));
            }
        }
    }

    fn with_formatters(axis: &str, tip: &str) -> Chart {
        let mut o = bars();
        if !axis.is_empty() {
            o[axis]["axisLabel"] = json!({"formatter": marker(1)});
        }
        if !tip.is_empty() {
            o["tooltip"] = json!({"trigger": tip, "formatter": marker(2)});
        }
        let mut c = Chart::new();
        c.replace_option(o);
        c
    }

    fn texts(scene: &Scene) -> Vec<String> {
        text_boxes(scene).into_iter().map(|(t, _)| t).collect()
    }

    #[test]
    fn an_axis_s_function_is_given_each_value_and_its_place() {
        let mut c = with_formatters("yAxis", "");
        let (scene, _) = formatted(&mut c, |a| Some(format!("${}#{}", a[0], a[1])));
        let texts = texts(&scene);
        assert!(
            texts.contains(&"$0.0#0".to_owned()) || texts.contains(&"$0#0".to_owned()),
            "{texts:?}"
        );
        assert!(
            texts
                .iter()
                .any(|t| t.starts_with("$10") && t.ends_with("#1")),
            "{texts:?}"
        );
        assert!(!texts.contains(&"10".to_owned()), "{texts:?}");
    }

    #[test]
    fn a_category_s_function_is_given_its_name() {
        let mut c = with_formatters("xAxis", "");
        let (scene, _) = formatted(&mut c, |a| Some(format!("<{}>", a[0].as_str()?)));
        assert!(texts(&scene).contains(&"<Tue>".to_owned()));
    }

    #[test]
    fn a_chart_drawn_again_asks_its_functions_nothing() {
        let mut c = with_formatters("yAxis", "axis");
        let (_, first) = formatted(&mut c, |_| Some("x".into()));
        assert!(first > 0);
        let (_, again) = formatted(&mut c, |_| Some("x".into()));
        assert_eq!(again, 0);
    }

    #[test]
    fn a_drawing_prepared_for_the_questions_is_the_one_built() {
        let mut c = with_formatters("yAxis", "");
        let (size, whole) = ((400.0, 300.0), Anim::default());
        let open = c.prepare(size, &Estimate, whole, true);
        assert!(!open.is_empty());
        for q in &open {
            c.formatters().answer(q, Some("x".into()));
        }
        // Built as prepared before the answers: the plain labels.
        assert!(!texts(&c.build(size, &Estimate, whole)).contains(&"x".to_owned()));
        c.prepare(size, &Estimate, whole, true);
        assert!(texts(&c.build(size, &Estimate, whole)).contains(&"x".to_owned()));
        // At another size, and after a change, it is drawn afresh.
        c.prepare(size, &Estimate, whole, true);
        c.build((200.0, 150.0), &Estimate, whole);
        assert!(c.layout().grids[0].rect.right() < 200.0);
        c.prepare(size, &Estimate, whole, true);
        c.set_part("yAxis", 0, json!({}));
        assert!(!texts(&c.build(size, &Estimate, whole)).contains(&"x".to_owned()));
    }

    #[test]
    fn preparing_leaves_a_morph_its_start() {
        let mut c = with_formatters("yAxis", "");
        formatted(&mut c, |_| Some("x".into()));
        let mut series = bars()["series"][0].take();
        series["data"] = json!([36, 20, 5]);
        c.set_part("series", 0, series);
        let first = |c: &mut Chart, morph: f64| {
            let anim = Anim {
                morph,
                ..Anim::default()
            };
            c.prepare((400.0, 300.0), &Estimate, anim, true);
            let scene = c.build((400.0, 300.0), &Estimate, anim);
            let heights = scene.marks.iter().filter_map(|m| match m {
                Mark::Rect { rect, .. } if rect.w < 100.0 && rect.h > 1.0 => Some(rect.h),
                _ => None,
            });
            heights.fold(0.0, f64::max)
        };
        // The tallest bar: 36 before and after, and on the way both are lower.
        assert!(first(&mut c, 0.5) < first(&mut c, 1.0));
    }

    #[test]
    fn a_function_that_gives_no_text_leaves_the_plain_label() {
        let mut c = with_formatters("yAxis", "axis");
        let (scene, _) = formatted(&mut c, |_| None);
        assert!(texts(&scene).contains(&"10".to_owned()));
        c.pointer_move(Point::new(200.0, 150.0));
        formatted(&mut c, |_| None);
        assert_eq!(c.tooltip_text(), "Tue\nSales 20\nCost 9");
    }

    #[test]
    fn an_axis_tooltip_s_function_is_told_every_series_there_and_which_has_no_value() {
        let mut c = with_formatters("", "axis");
        let mut o = c.option().clone();
        o["series"][1]["data"] = json!([3, null, 12]);
        c.replace_option(o);
        formatted(&mut c, |_| Some(String::new()));
        c.pointer_move(Point::new(200.0, 150.0));
        formatted(&mut c, |a| {
            let points = a[0].as_array()?;
            Some(
                points
                    .iter()
                    .map(|p| {
                        let f = |k: &str| p[k].to_string();
                        [
                            f("seriesName"),
                            f("name"),
                            f("dataIndex"),
                            f("value"),
                            f("axisValue"),
                        ]
                        .join(" ")
                    })
                    .collect::<Vec<_>>()
                    .join("|"),
            )
        });
        let told = c.tooltip_text().replace(".0", "");
        assert_eq!(
            told,
            r#""Sales" "Tue" 1 20 "Tue"|"Cost" "Tue" 1 null "Tue""#
        );
    }

    #[test]
    fn an_item_tooltip_s_function_is_told_the_item() {
        let mut c = with_formatters("", "item");
        formatted(&mut c, |_| Some("x".into()));
        let at = c.point_of("item:0:2").unwrap();
        c.pointer_move(Point::new(at.x, at.y + 5.0));
        formatted(&mut c, |a| {
            Some(format!("{} {}", a[0]["seriesType"], a[0]["value"]))
        });
        assert_eq!(c.tooltip_text().replace(".0", ""), "\"bar\" 36");
    }

    #[test]
    fn an_empty_text_from_the_tooltip_s_function_shows_no_box() {
        let mut c = with_formatters("", "axis");
        c.pointer_move(Point::new(200.0, 150.0));
        formatted(&mut c, |_| Some(String::new()));
        c.pointer_move(Point::new(200.0, 150.0));
        formatted(&mut c, |_| Some(String::new()));
        assert_eq!(c.tooltip_text(), "");
    }

    #[test]
    fn a_label_s_step_follows_the_text_it_shows() {
        // Names of one letter fit side by side; the labels made of them do not.
        let mut c = Chart::new();
        let names: Vec<String> = (0..20).map(|i| char::from(b'a' + i).to_string()).collect();
        let data: Vec<i32> = (0..20).collect();
        c.replace_option(json!({
            "xAxis": {"type": "category", "data": names, "axisLabel": {"formatter": "week {value} of it"}},
            "yAxis": {}, "series": [{"type": "bar", "data": data}],
        }));
        let scene = c.build((400.0, 300.0), &Estimate, Anim::default());
        let mut boxes: Vec<Rect> = text_boxes(&scene)
            .into_iter()
            .filter(|(t, _)| t.starts_with("week"))
            .map(|(_, r)| r)
            .collect();
        boxes.sort_by(|a, b| a.x.total_cmp(&b.x));
        assert!(boxes.len() > 1);
        for w in boxes.windows(2) {
            assert!(w[0].right() <= w[1].x, "{:?} over {:?}", w[0], w[1]);
        }
    }

    #[test]
    fn a_point_is_named_by_its_category_as_a_bar_is() {
        let name = |kind: &str, data: Value, x: Value| {
            let c = built(json!({
                "xAxis": x, "yAxis": {}, "series": [{"type": kind, "data": data}],
            }));
            let hit = c.layout().hit_of(0, 1).unwrap();
            hit.name.clone()
        };
        let days = json!({"type": "category", "data": ["Mon", "Tue", "Wed"]});
        for kind in ["bar", "line", "scatter"] {
            assert_eq!(name(kind, json!([3, 9, 12]), days.clone()), "Tue", "{kind}");
            // Written out of the axis' order, with a gap before it.
            let pairs = json!([["Wed", null], ["Mon", 4]]);
            assert_eq!(name(kind, pairs, days.clone()), "Mon", "{kind}");
            let own = json!([3, {"name": "mine", "value": 9}]);
            assert_eq!(name(kind, own, days.clone()), "mine", "{kind}");
        }
        for kind in ["line", "scatter"] {
            assert_eq!(
                name(kind, json!([[1, 2], [3, 4]]), json!({"type": "value"})),
                "",
                "{kind}"
            );
        }
    }

    fn read_at(c: &mut Chart, s: Step) -> String {
        assert!(c.step(s).is_some(), "{s:?} is not taken");
        c.build((400.0, 300.0), &Estimate, Anim::default());
        c.tooltip_text().lines().next().unwrap_or("").to_owned()
    }

    fn built(option: Value) -> Chart {
        let mut c = Chart::new();
        c.replace_option(option);
        c.build((400.0, 300.0), &Estimate, Anim::default());
        c
    }

    #[test]
    fn keys_go_along_the_categories_and_stop_at_the_ends() {
        let mut c = built(bars());
        let keys = [
            Step::Right,
            Step::Right,
            Step::Right,
            Step::Right,
            Step::Left,
            Step::First,
            Step::Last,
        ];
        let read: Vec<String> = keys.map(|k| read_at(&mut c, k)).to_vec();
        assert_eq!(read, ["Mon", "Tue", "Wed", "Wed", "Tue", "Mon", "Wed"]);
        // The keys across the axis are for what the chart is in.
        assert!(c.step(Step::Up).is_none());
        assert!(c.dismiss().is_some());
        c.build((400.0, 300.0), &Estimate, Anim::default());
        assert_eq!(c.tooltip_text(), "");
        assert!(c.dismiss().is_none());
    }

    #[test]
    fn keys_follow_the_axis_as_it_is_drawn() {
        // Turned on its side, the first category is at the bottom.
        let mut o = bars();
        o["yAxis"] = o["xAxis"].take();
        o["xAxis"] = json!({"type": "value"});
        let mut c = built(o);
        assert!(c.step(Step::Right).is_none());
        assert_eq!(read_at(&mut c, Step::First), "Mon");
        assert_eq!(read_at(&mut c, Step::Up), "Tue");
        // Turned over, the first category is at the right.
        let mut o = bars();
        o["xAxis"]["inverse"] = json!(true);
        let mut c = built(o);
        assert_eq!(read_at(&mut c, Step::First), "Mon");
        assert_eq!(read_at(&mut c, Step::Left), "Tue");
    }

    #[test]
    fn keys_go_from_value_to_value_on_a_value_axis() {
        let mut c = built(json!({
            "tooltip": {"trigger": "axis"}, "xAxis": {"type": "value"}, "yAxis": {},
            "series": [{"type": "line", "name": "a", "data": [[0, 1], [1, 5], [10, 2]]}],
        }));
        let read = [Step::Right, Step::Right, Step::Right, Step::Right].map(|k| {
            read_at(&mut c, k);
            c.tooltip_text().rsplit(' ').next().unwrap().to_owned()
        });
        assert_eq!(read, ["1", "5", "2", "2"]);
    }

    #[test]
    fn keys_go_from_item_to_item_with_an_item_tooltip() {
        let mut c = built(json!({
            "tooltip": {},
            "series": [{"type": "pie", "data": [{"name": "a", "value": 1}, {"name": "b", "value": 2}]}],
        }));
        let r = c.step(Step::Right).unwrap();
        assert_eq!(r.events[0]["type"], "mouseover");
        c.build((400.0, 300.0), &Estimate, Anim::default());
        assert!(c.tooltip_text().contains('a'), "{}", c.tooltip_text());
        c.step(Step::Right);
        c.build((400.0, 300.0), &Estimate, Anim::default());
        assert!(c.tooltip_text().contains('b'), "{}", c.tooltip_text());
    }

    #[test]
    fn keys_go_on_from_the_item_they_are_on_when_its_value_changes() {
        let mut o = bars();
        o["tooltip"] = json!({"trigger": "item", "formatter": "{b} {c}"});
        let mut c = built(o);
        assert_eq!(read_at(&mut c, Step::Right), "Mon 5");
        assert_eq!(read_at(&mut c, Step::Right), "Tue 20");
        c.set_option(&json!({"series": [{"data": [10, 25, 36]}]}), false);
        c.build((400.0, 300.0), &Estimate, Anim::default());
        assert_eq!(c.tooltip_text(), "Tue 25");
        let r = c.step(Step::Right).unwrap();
        let told: Vec<_> = r
            .events
            .iter()
            .map(|e| (e["type"].as_str(), e["dataIndex"].as_u64()))
            .collect();
        let want = [(Some("mouseout"), Some(1)), (Some("mouseover"), Some(2))];
        assert_eq!(told, want);
        // An item that is gone leaves its place between its neighbours.
        c.set_option(&json!({"series": [{"data": [10, 25]}]}), false);
        c.build((400.0, 300.0), &Estimate, Anim::default());
        assert_eq!(c.tooltip_text(), "");
        assert_eq!(read_at(&mut c, Step::Left), "Tue 25");
    }

    #[test]
    fn an_axis_tooltip_stays_on_its_category() {
        let mut c = built(bars());
        assert_eq!(read_at(&mut c, Step::Last), "Wed");
        for size in [(900.0, 300.0), (200.0, 300.0)] {
            c.build(size, &Estimate, Anim::default());
            assert!(c.tooltip_text().starts_with("Wed"), "{}", c.tooltip_text());
        }
        c.set_option(
            &json!({
                "xAxis": {"data": ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat"]},
                "series": [{"data": [10, 20, 36, 4, 5, 6]}],
            }),
            false,
        );
        c.build((400.0, 300.0), &Estimate, Anim::default());
        assert!(c.tooltip_text().starts_with("Wed"), "{}", c.tooltip_text());
        assert_eq!(read_at(&mut c, Step::Right), "Thu");
    }

    #[test]
    fn keys_and_pointer_stop_at_a_gap_the_function_is_told_of() {
        for (kind, x) in [("time", [1e3, 2e3, 3e3]), ("log", [1.0, 10.0, 100.0])] {
            let chart = |formatter: Value| {
                let mut c = Chart::new();
                c.replace_option(json!({
                    "tooltip": {"trigger": "axis", "formatter": formatter},
                    "xAxis": {"type": kind}, "yAxis": {},
                    "series": [{"type": "line", "data": [[x[0], 1], [x[1], null], [x[2], 3]]}],
                }));
                c
            };
            let value = |a: &[Value]| Some(a[0][0]["value"].to_string().replace(".0", ""));
            let mut c = chart(json!(marker(7)));
            formatted(&mut c, value);
            let mut read = |step| {
                c.step(step);
                formatted(&mut c, value);
                (c.tooltip_text().to_owned(), c.pointer.unwrap())
            };
            let (first, _) = read(Step::First);
            let (gap, at) = read(Step::Right);
            let (last, _) = read(Step::Right);
            assert_eq!([&*first, &*gap, &*last], ["1", "null", "3"], "{kind}");
            // The pointer at the same place reads the same.
            c.leave();
            c.pointer_move(at);
            formatted(&mut c, value);
            assert_eq!(c.tooltip_text(), "null", "{kind}");
            // A template has nothing to say there.
            let mut c = chart(json!("{c}"));
            c.build((400.0, 300.0), &Estimate, Anim::default());
            assert_eq!(read_at(&mut c, Step::First), "1", "{kind}");
            assert_eq!(read_at(&mut c, Step::Right), "3", "{kind}");
        }
    }

    #[test]
    fn a_bar_on_a_log_base_axis_stands_at_its_value() {
        let c = built(json!({
            "xAxis": {"type": "log"}, "yAxis": {},
            "series": [{"type": "bar", "data": [[1, 5], [10, 5], [100, 5], [1000, 5]]}],
        }));
        let base = c.layout().grids[0].base.as_ref().unwrap();
        // The plot's edges cut the outer two.
        for (i, v) in [(1, 10.0), (2, 100.0)] {
            let at = c.layout().hit_of(0, i).unwrap().shape.anchor();
            assert!((at.x - base.px_of(v)).abs() < 0.01, "{v}: {at:?}");
        }
        assert!((base.px_of(10.0) - (base.px_of(1.0) + base.px_of(100.0)) / 2.0).abs() < 0.01);
    }

    #[test]
    fn an_item_with_no_value_is_not_drawn_but_a_radar_s_corner_is_in_the_centre() {
        let drawn = |mut series: Value, more: Value| {
            let mut o = more;
            o["series"] = json!([series.take()]);
            built(o).layout().item_keys()
        };
        let axes = json!({"xAxis": {"type": "category", "data": ["A", "B"]}, "yAxis": {}});
        let candles = json!({"type": "candlestick", "data": [[1, 2, 0, 3], [null, 2, 0, 3]]});
        assert_eq!(drawn(candles, axes.clone()), [(0, 0)]);
        let boxes = json!({"type": "boxplot", "data": [[1, 2, 3, 4, 5], [1, 2, null, 4, 5]]});
        assert_eq!(drawn(boxes, axes), [(0, 0)]);
        let gauge = json!({"type": "gauge", "data": [{"value": null}, {"value": 40}]});
        assert_eq!(drawn(gauge, json!({})), [(0, 1)]);
        let radar = json!({"type": "radar", "data": [{"value": [5, null, 5]}]});
        let corners = json!({"radar": {"indicator": [{"max": 5}, {"max": 5}, {"max": 5}]}});
        assert_eq!(drawn(radar, corners), [(0, 0)]);
    }

    #[test]
    fn a_chart_without_a_tooltip_takes_no_keys() {
        let mut o = bars();
        o.as_object_mut().unwrap().remove("tooltip");
        assert!(built(o).step(Step::Right).is_none());
    }

    #[test]
    fn a_chart_is_told_before_it_is_drawn_as_it_is_after() {
        let mut c = Chart::new();
        c.replace_option(bars());
        let before = c.spoken_at((400.0, 300.0));
        c.build((400.0, 300.0), &Estimate, Anim::default());
        assert_eq!(before, c.spoken());
        assert!(
            before.text.contains("the data for Tue is 20"),
            "{}",
            before.text
        );
    }

    /// Each text's box as `Estimate` measures it.
    fn text_boxes(scene: &Scene) -> Vec<(String, Rect)> {
        scene
            .marks
            .iter()
            .filter_map(|m| {
                let Mark::Text(t) = m else { return None };
                let w = Estimate.width(&t.text, t.size, t.bold);
                let h = f64::from(t.size);
                let x = match t.align {
                    Align::Left => t.at.x,
                    Align::Center => t.at.x - w / 2.0,
                    Align::Right => t.at.x - w,
                };
                let y = match t.baseline {
                    Baseline::Top => t.at.y,
                    Baseline::Middle => t.at.y - h / 2.0,
                    _ => t.at.y - h,
                };
                Some((t.text.clone(), Rect::new(x, y, w, h)))
            })
            .collect()
    }

    fn gauge_texts(size: (f64, f64), font_size: f64) -> Vec<(String, Rect)> {
        let mut c = Chart::new();
        c.set_theme(json!({ "fontSize": font_size }), false);
        c.set_option(
            &json!({"series": [{"type": "gauge", "progress": {"show": true},
                "data": [{"value": 50, "name": "Score"}]}]}),
            true,
        );
        text_boxes(&c.build(size, &Estimate, Anim::default()))
    }

    fn none_on_another(texts: &[(String, Rect)]) {
        for (i, (a, ra)) in texts.iter().enumerate() {
            for (b, rb) in &texts[i + 1..] {
                // A text's size is an `f32`, so boxes that touch are not
                // always on the same number.
                let apart = ra.x + ra.w <= rb.x + 1e-3
                    || rb.x + rb.w <= ra.x + 1e-3
                    || ra.y + ra.h <= rb.y + 1e-3
                    || rb.y + rb.h <= ra.y + 1e-3;
                assert!(apart, "{a} at {ra:?} runs into {b} at {rb:?}");
            }
        }
    }

    #[test]
    fn a_small_gauge_draws_its_texts_smaller_and_none_on_another() {
        // A phone's tile: ECharts' sizes are drawn for a bigger dial, and on
        // this one the labels run into the score.
        none_on_another(&gauge_texts((318.0, 223.0), 12.0));
    }

    #[test]
    fn a_gauge_s_name_and_score_stay_apart_in_larger_text() {
        for size in [12.0, 16.0, 20.0, 24.0] {
            let texts = gauge_texts((600.0, 400.0), size);
            none_on_another(&texts);
            let name = texts.iter().find(|(t, _)| t == "Score").unwrap().1;
            let score = texts.iter().rfind(|(t, _)| t == "50").unwrap().1;
            let gap = score.y - name.bottom();
            assert!(gap >= 7.0 - 1e-3, "{gap} between them at {size}");
        }
        // One that is placed stays where it is placed.
        let mut c = Chart::new();
        c.set_theme(json!({"fontSize": 24}), false);
        c.set_option(
            &json!({"series": [{"type": "gauge", "detail": {"offsetCenter": [0, "40%"]},
                "data": [{"value": 50}]}]}),
            true,
        );
        let texts = text_boxes(&c.build((600.0, 400.0), &Estimate, Anim::default()));
        let score = texts.iter().rfind(|(t, _)| t == "50").unwrap().1;
        assert!((score.y + score.h / 2.0 - 260.0).abs() < 1e-3, "{score:?}");
    }

    #[test]
    fn a_gauge_of_the_size_its_defaults_are_for_keeps_them() {
        let texts = gauge_texts((600.0, 400.0), 12.0);
        // The largest of a name: the score's "50" is also a label's.
        let size = |name: &str| {
            texts
                .iter()
                .filter(|(t, _)| t == name)
                .map(|(_, r)| r.h)
                .reduce(f64::max)
        };
        assert_eq!(size("50"), Some(30.0));
        assert_eq!(size("Score"), Some(16.0));
        assert_eq!(size("100"), Some(12.0));
    }

    fn count(scene: &Scene, f: impl Fn(&Mark) -> bool) -> usize {
        scene.marks.iter().filter(|m| f(m)).count()
    }

    #[test]
    fn columns_draw_what_the_same_values_written_inline_do() {
        let opt = |line: Value, scatter: Value| {
            json!({
                "xAxis": {}, "yAxis": {},
                "series": [
                    {"type": "line", "data": line},
                    {"type": "scatter", "data": scatter},
                ]
            })
        };
        let mut inline = Chart::new();
        inline.set_option(
            &opt(json!([3, "-", 9]), json!([[1, 4], [2, 5], [6, 1]])),
            true,
        );
        let mut cols = Chart::new();
        cols.replace_option(opt(json!([]), json!([])));
        cols.set_columns(
            0,
            Some(SeriesColumns {
                x: None,
                y: vec![3.0, f64::NAN, 9.0].into(),
                streams: false,
            }),
        );
        cols.set_columns(
            1,
            Some(SeriesColumns {
                x: Some(vec![1.0, 2.0, 6.0].into()),
                y: vec![4.0, 5.0, 1.0].into(),
                streams: false,
            }),
        );
        let a = inline.build((600.0, 400.0), &Estimate, Anim::default());
        let b = cols.build((600.0, 400.0), &Estimate, Anim::default());
        assert_eq!(a, b);
        let hits = |c: &Chart| -> Vec<Hit> { c.layout().all_hits().map(Cow::into_owned).collect() };
        assert_eq!(hits(&inline), hits(&cols));
        assert_eq!(hits(&cols).len(), 5);
        // A new option takes them back.
        cols.replace_option(opt(json!([]), json!([])));
        cols.build((600.0, 400.0), &Estimate, Anim::default());
        assert!(hits(&cols).is_empty());
    }

    // The y axis's ticks as `describe()` gives them.
    fn y_ticks(c: &Chart) -> Value {
        c.describe()["axes"][1]["ticks"].clone()
    }

    fn jittered(c: &mut Chart, y: &[f64]) -> Value {
        columns(c, y, true)
    }

    // Series 0's values as columns, from a store (`streams`) or written inline.
    fn columns(c: &mut Chart, y: &[f64], streams: bool) -> Value {
        c.set_columns(
            0,
            Some(SeriesColumns {
                x: Some((0..y.len()).map(|i| i as f64).collect::<Vec<_>>().into()),
                y: y.to_vec().into(),
                streams,
            }),
        );
        c.build((600.0, 400.0), &Estimate, Anim::default());
        y_ticks(c)
    }

    fn streamed(axis: Value) -> Chart {
        let mut c = Chart::new();
        c.replace_option(json!({
            "xAxis": {"type": "value", "scale": true},
            "yAxis": axis,
            "series": [{"type": "scatter", "data": [], "animation": false}],
        }));
        c
    }

    #[test]
    fn an_axis_over_streamed_columns_keeps_its_ticks_while_the_data_moves_inside() {
        let mut c = streamed(json!({"type": "value", "scale": true}));
        let first = jittered(&mut c, &[-88.0, 10.0, 115.0]);
        assert_eq!(first, json!([-100.0, -50.0, 0.0, 50.0, 100.0, 150.0]));
        // Fitted afresh, -97..98 would be -120..120 by 30.
        assert_eq!(jittered(&mut c, &[-97.0, 5.0, 98.0]), first);
        assert_eq!(jittered(&mut c, &[-60.0, 40.0, 140.0]), first);
        // Data that leaves the axis widens it at once, and it stays wide.
        let grown = jittered(&mut c, &[-90.0, 0.0, 190.0]);
        assert_eq!(grown.as_array().and_then(|t| t.last()), Some(&json!(200.0)));
        assert_eq!(jittered(&mut c, &[-80.0, 0.0, 170.0]), grown);
    }

    #[test]
    fn an_axis_says_whether_it_is_held() {
        // `stable: false` fits every change, as ECharts does.
        let mut c = streamed(json!({"type": "value", "scale": true, "stable": false}));
        jittered(&mut c, &[-88.0, 10.0, 115.0]);
        assert_eq!(
            jittered(&mut c, &[-97.0, 5.0, 98.0]),
            json!([-120.0, -90.0, -60.0, -30.0, 0.0, 30.0, 60.0, 90.0, 120.0])
        );
        // An axis over values a series writes fits every change, unless it
        // says `stable: true`.
        let set = |c: &mut Chart, axis: &Value, y: Value| {
            c.set_option(&json!({"yAxis": axis, "series": [{"data": y}]}), false);
            c.build((600.0, 400.0), &Estimate, Anim::default());
            y_ticks(c)
        };
        for (axis, held) in [
            (json!({"type": "value", "scale": true}), false),
            (
                json!({"type": "value", "scale": true, "stable": true}),
                true,
            ),
        ] {
            let mut c = Chart::new();
            c.set_option(
                &json!({"xAxis": {"type": "category", "data": ["a", "b", "c"]}, "yAxis": axis, "series": [{"type": "line", "data": []}]}),
                true,
            );
            let first = set(&mut c, &axis, json!([-88, 10, 115]));
            let next = set(&mut c, &axis, json!([-97, 5, 98]));
            assert_eq!(next == first, held, "{axis}: {first} then {next}");
        }
        // Numbers a series writes inline, handed over as columns, are not a
        // stream: their axis fits every change too.
        let mut c = streamed(json!({"type": "value", "scale": true}));
        columns(&mut c, &[-88.0, 10.0, 115.0], false);
        assert_eq!(
            columns(&mut c, &[-97.0, 5.0, 98.0], false),
            json!([-120.0, -90.0, -60.0, -30.0, 0.0, 30.0, 60.0, 90.0, 120.0])
        );
    }

    #[test]
    fn a_held_axis_waits_for_a_morph_to_arrive_before_it_shrinks() {
        let at = |c: &mut Chart, y: &[f64], morph: f64| {
            c.set_columns(
                0,
                Some(SeriesColumns {
                    x: Some((0..y.len()).map(|i| i as f64).collect::<Vec<_>>().into()),
                    y: y.to_vec().into(),
                    streams: true,
                }),
            );
            let anim = Anim {
                morph,
                ..Anim::default()
            };
            c.build((600.0, 400.0), &Estimate, anim);
            y_ticks(c)
        };
        let wide = json!([-100.0, -50.0, 0.0, 50.0, 100.0]);
        // A series that morphs: halfway from -100..100 to 100..-100 its
        // values are all 0, and the axis stays as it is.
        let mut c = Chart::new();
        c.replace_option(json!({
            "xAxis": {"type": "value", "scale": true},
            "yAxis": {"type": "value", "scale": true},
            "series": [{"type": "scatter", "data": []}],
        }));
        assert_eq!(at(&mut c, &[-100.0, 100.0], 1.0), wide);
        let first = c.describe()["axes"][1].clone();
        c.set_columns(
            0,
            Some(SeriesColumns {
                x: Some(vec![0.0, 1.0].into()),
                y: vec![100.0, -100.0].into(),
                streams: true,
            }),
        );
        let half = Anim {
            morph: 0.5,
            ..Anim::default()
        };
        c.build((600.0, 400.0), &Estimate, half);
        assert_eq!(c.describe()["axes"][1], first);
        // A stream that does not animate is where it is each frame, so it
        // shrinks the axis then and there, whatever the chart's tween: the
        // axis's own extent is on its way to 10..40, no longer -100..100.
        let mut c = streamed(json!({"type": "value", "scale": true}));
        assert_eq!(at(&mut c, &[-100.0, 100.0], 1.0), wide);
        assert_ne!(at(&mut c, &[10.0, 40.0], 0.5), wide);
    }

    #[test]
    fn a_held_axis_is_made_again_when_its_options_change() {
        let mut c = streamed(json!({"type": "value", "scale": true}));
        assert_eq!(
            jittered(&mut c, &[-88.0, 10.0, 115.0]),
            json!([-100.0, -50.0, 0.0, 50.0, 100.0, 150.0])
        );
        // The data stays inside, but a wider `minInterval` no longer makes
        // ticks 50 apart.
        c.set_part(
            "yAxis",
            0,
            json!({"type": "value", "scale": true, "minInterval": 100}),
        );
        assert_eq!(
            jittered(&mut c, &[-88.0, 10.0, 115.0]),
            json!([-100.0, 0.0, 100.0, 200.0])
        );
    }

    #[test]
    fn a_new_option_fits_its_axes_afresh() {
        let mut c = streamed(json!({"type": "value", "scale": true}));
        jittered(&mut c, &[-88.0, 10.0, 115.0]);
        c.replace_option(json!({
            "xAxis": {"type": "value", "scale": true},
            "yAxis": {"type": "value", "scale": true},
            "series": [{"type": "scatter", "data": []}],
        }));
        assert_eq!(
            jittered(&mut c, &[-97.0, 5.0, 98.0]),
            json!([-120.0, -90.0, -60.0, -30.0, 0.0, 30.0, 60.0, 90.0, 120.0])
        );
    }

    #[test]
    fn a_bar_chart_draws_its_bars_and_axis_labels() {
        let mut c = Chart::new();
        c.set_option(&bars(), true);
        let s = c.build((600.0, 400.0), &Estimate, Anim::default());
        let bars = c.layout().hits.iter().filter(|h| h.series == 0).count();
        assert_eq!(bars, 3);
        let labels: Vec<&str> = s
            .marks
            .iter()
            .filter_map(|m| {
                if let Mark::Text(t) = m {
                    Some(t.text.as_str())
                } else {
                    None
                }
            })
            .collect();
        for l in [
            "Mon", "Tue", "Wed", "0", "10", "20", "30", "40", "Sales", "Cost",
        ] {
            assert!(labels.contains(&l), "{l} missing from {labels:?}");
        }
    }

    #[test]
    fn the_legend_hides_a_series() {
        let mut c = Chart::new();
        c.set_option(&bars(), true);
        c.build((600.0, 400.0), &Estimate, Anim::default());
        let (rect, name) = c.layout().legend[0].clone();
        assert_eq!(name, "Sales");
        let r = c.press(Point::new(rect.x + 2.0, rect.y + 2.0));
        assert_eq!(r.events[0]["type"], "legendselectchanged");
        assert_eq!(r.events[0]["selected"]["Sales"], false);
        c.build((600.0, 400.0), &Estimate, Anim::default());
        assert_eq!(c.layout().hits.iter().filter(|h| h.series == 0).count(), 0);
    }

    fn graph(extra: Value) -> Value {
        let mut series = json!({
            "type": "graph",
            "layout": "none",
            "animation": false,
            "data": [{"name": "a", "x": 0, "y": 0}, {"name": "b", "x": 100, "y": 0}],
            "links": [{"source": "a", "target": "b", "value": 1234}],
        });
        for (k, v) in extra.as_object().unwrap() {
            series[k] = v.clone();
        }
        json!({"series": [series]})
    }

    #[test]
    fn a_graph_that_roams_zooms_about_the_pointer_and_pans_by_drag() {
        let mut c = Chart::new();
        c.set_option(
            &graph(json!({"roam": true, "scaleLimit": {"max": 1.3}})),
            true,
        );
        c.build((600.0, 400.0), &Estimate, Anim::default());
        let r = c.wheel(Point::new(300.0, 200.0), 1.0);
        assert_eq!(r.events[0]["type"], "graphRoam");
        assert_eq!(
            c.views()[&0].roam,
            Some([300.0 - 300.0 * 1.2, 200.0 - 200.0 * 1.2, 1.2])
        );
        c.wheel(Point::new(300.0, 200.0), 1.0);
        assert_eq!(
            c.views()[&0].roam.unwrap()[2],
            1.3,
            "held at scaleLimit.max"
        );
        c.build((600.0, 400.0), &Estimate, Anim::default());
        let before = centre_of(&c.layout().hits[1].shape);
        c.press(Point::new(300.0, 50.0));
        c.pointer_move(Point::new(320.0, 60.0));
        c.release(Point::new(320.0, 60.0));
        c.build((600.0, 400.0), &Estimate, Anim::default());
        let after = centre_of(&c.layout().hits[1].shape);
        assert_eq!((after.x - before.x, after.y - before.y), (20.0, 10.0));
    }

    fn parallel() -> Value {
        json!({
            "animation": false,
            "parallelAxis": [
                {"dim": 0, "name": "Price"},
                {"dim": 1, "name": "Score", "type": "category", "data": ["Good", "OK", "Bad"]},
            ],
            "series": [{"type": "parallel", "lineStyle": {"width": 3},
                "data": [[12.99, "Good"], [9.99, "OK"], [20, "Bad"]]}],
        })
    }

    /// The opacity of each row's line, in order.
    fn line_alphas(c: &mut Chart) -> Vec<f32> {
        c.build((640.0, 400.0), &Estimate, Anim::default())
            .marks
            .iter()
            .filter_map(|m| match m {
                Mark::Path {
                    stroke: Some(s), ..
                } if s.width == 3.0 => Some((s.color.a * 100.0).round() / 100.0),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_drag_along_a_parallel_axis_brushes_it_and_fades_the_rows_outside() {
        let mut c = Chart::new();
        c.set_option(&parallel(), true);
        // The box is 80/60/80/60 of 640 × 400: the price axis stands at
        // x 80 from 0 at y 340 to 20 at y 60.
        assert_eq!(line_alphas(&mut c), [0.45, 0.45, 0.45]);
        c.press(Point::new(80.0, 200.0));
        let r = c.pointer_move(Point::new(84.0, 40.0));
        assert_eq!(r.events[0]["type"], "axisareaselected");
        assert_eq!(r.events[0]["path"], json!([0.0, 10.0, 20.0]));
        c.release(Point::new(84.0, 40.0));
        assert_eq!(c.views()[&0].brush[&0], [10.0, 20.0]);
        assert_eq!(line_alphas(&mut c), [1.0, 0.05, 1.0]);
        // A category axis reads its interval as the categories' indices.
        c.press(Point::new(560.0, 340.0));
        c.pointer_move(Point::new(560.0, 200.0));
        c.release(Point::new(560.0, 200.0));
        // Not over a row, which would be drawn wider.
        c.leave();
        assert_eq!(c.views()[&0].brush[&1], [-0.5, 1.0]);
        assert_eq!(line_alphas(&mut c), [1.0, 0.05, 0.05]);
        // A click in the band takes the interval away.
        c.press(Point::new(80.0, 300.0));
        let r = c.release(Point::new(80.0, 300.0));
        assert_eq!(r.events[0]["path"], json!([0.0]));
        assert!(!c.views()[&0].brush.contains_key(&0));
    }

    fn heatmap(vm: Value) -> Value {
        json!({
            "xAxis": {"type": "category", "data": ["a", "b", "c", "d"]},
            "yAxis": {"type": "category", "data": ["x"]},
            "visualMap": vm,
            "series": [{"type": "heatmap", "data": [[0, 0, 1], [1, 0, 4], [2, 0, 6], [3, 0, 9]]}],
        })
    }

    fn cells(c: &mut Chart) -> usize {
        c.build((640.0, 400.0), &Estimate, Anim::default());
        c.describe()["items"].as_array().map_or(0, Vec::len)
    }

    #[test]
    fn a_handle_narrows_the_range_and_the_cells_outside_go() {
        let mut c = Chart::new();
        c.set_option(
            &heatmap(json!({"min": 0, "max": 10, "calculable": true, "orient": "horizontal"})),
            true,
        );
        assert_eq!(cells(&mut c), 4);
        let low = c.point_of("visualMap:0:low").unwrap();
        c.press(low);
        // The bar is 140 long from 0 to 10: 42 pixels is 3.
        let r = c.pointer_move(Point::new(low.x + 42.0, low.y));
        assert_eq!(r.events[0]["type"], "datarangeselected");
        assert_eq!(r.events[0]["selected"], json!([3.0, 10.0]));
        c.release(Point::new(low.x + 42.0, low.y));
        assert_eq!(cells(&mut c), 3);
        // The low handle pushes the high one at the far end.
        let low = c.point_of("visualMap:0:low").unwrap();
        c.press(low);
        c.pointer_move(Point::new(low.x + 500.0, low.y));
        c.release(Point::new(low.x + 500.0, low.y));
        cells(&mut c);
        assert_eq!(c.describe()["visualMaps"][0]["range"], json!([10.0, 10.0]));
        // A new range from the option wins over the person's.
        c.set_option(&json!({"visualMap": {"range": [2, 8]}}), false);
        assert_eq!(cells(&mut c), 2);
    }

    #[test]
    fn a_range_dragged_without_realtime_is_told_once_let_go() {
        let mut c = Chart::new();
        c.set_option(&heatmap(json!({"min": 0, "max": 10, "range": [0, 5], "calculable": true, "realtime": false})), true);
        cells(&mut c);
        let mid = c.point_of("visualMap:0:range").unwrap();
        c.press(mid);
        // Vertical: up is higher.
        assert!(
            c.pointer_move(Point::new(mid.x, mid.y - 28.0))
                .events
                .is_empty()
        );
        let r = c.release(Point::new(mid.x, mid.y - 28.0));
        assert_eq!(r.events[0]["selected"], json!([2.0, 7.0]));
    }

    #[test]
    fn a_click_on_a_piece_switches_it() {
        let mut c = Chart::new();
        c.set_option(
            &heatmap(json!({"type": "piecewise", "min": 0, "max": 10, "splitNumber": 2})),
            true,
        );
        assert_eq!(cells(&mut c), 4);
        let p = c.point_of("visualMap:0:piece:0").unwrap();
        let r = c.press(p);
        assert_eq!(r.events[0]["selected"], json!([1.0]));
        c.release(p);
        assert_eq!(cells(&mut c), 2);
        c.set_option(&heatmap(json!({"type": "piecewise", "min": 0, "max": 10, "splitNumber": 2, "selectedMode": "single"})), true);
        cells(&mut c);
        let p = c.point_of("visualMap:0:piece:1").unwrap();
        c.press(p);
        c.release(p);
        assert_eq!(cells(&mut c), 2);
        assert_eq!(
            c.describe()["visualMaps"][0]["pieces"][0]["selected"],
            false
        );
    }

    #[test]
    fn a_graph_that_does_not_roam_ignores_the_wheel() {
        let mut c = Chart::new();
        c.set_option(&graph(json!({})), true);
        c.build((600.0, 400.0), &Estimate, Anim::default());
        assert!(c.wheel(Point::new(300.0, 200.0), 1.0).events.is_empty());
        assert!(c.views().is_empty());
    }

    #[test]
    fn an_edge_ends_in_its_symbol_at_the_node_rim_and_tells_its_value() {
        let mut c = Chart::new();
        c.set_option(
            &graph(json!({"edgeSymbol": ["none", "arrow"], "symbolSize": 20, "edgeLabel": {"show": true}})),
            true,
        );
        let s = c.build((600.0, 400.0), &Estimate, Anim::default());
        let b = centre_of(&c.layout().hits[1].shape);
        // The edge stops 10 px short of b's centre, where its arrow sits.
        let arrow = s
            .marks
            .iter()
            .find_map(|m| match m {
                Mark::Path {
                    path,
                    fill: Some(_),
                    stroke: None,
                } if path.segs.len() == 5 => Some(
                    path.segs
                        .iter()
                        .filter_map(|s| match s {
                            crate::scene::Seg::Move(p) | crate::scene::Seg::Line(p) => Some(*p),
                            _ => None,
                        })
                        .collect::<Vec<_>>(),
                ),
                _ => None,
            })
            .expect("an arrow");
        assert!((arrow[0].x - (b.x - 10.0 + 5.0)).abs() < 1e-6, "{arrow:?}");
        let label = s
            .marks
            .iter()
            .find_map(|m| match m {
                Mark::Text(t) if t.text == "1,234" => Some(t),
                _ => None,
            })
            .expect("the edge's value");
        assert_eq!(label.baseline, crate::scene::Baseline::Bottom);
    }

    #[test]
    fn an_axis_tooltip_lists_every_series() {
        let mut c = Chart::new();
        c.set_option(&bars(), true);
        c.build((600.0, 400.0), &Estimate, Anim::default());
        let g = c.layout().grids[0].rect;
        c.pointer_move(Point::new(g.x + g.w / 6.0, g.y + g.h / 2.0));
        let s = c.build((600.0, 400.0), &Estimate, Anim::default());
        assert!(count(&s, |m| matches!(m, Mark::Shadow { .. })) == 1);
        let texts: Vec<&str> = s
            .marks
            .iter()
            .filter_map(|m| {
                if let Mark::Text(t) = m {
                    Some(t.text.as_str())
                } else {
                    None
                }
            })
            .collect();
        assert!(
            texts.iter().filter(|t| **t == "Mon").count() >= 2,
            "{texts:?}"
        );
        assert!(texts.contains(&"5") && texts.contains(&"3"));
    }

    #[test]
    fn a_window_given_before_its_data_still_windows() {
        let mut c = Chart::new();
        let scatter = json!({"type": "scatter", "data": [[1, 1], [4, 2], [6, 3], [9, 4]]});
        c.set_option(&json!({"xAxis": [{}], "yAxis": [{}], "dataZoom": [{"type": "inside"}], "series": [{"type": "scatter", "data": []}]}), true);
        c.build((600.0, 400.0), &Estimate, Anim::default());
        c.set_part("dataZoom", 0, json!({"type": "inside", "xAxisIndex": 0, "startValue": 0, "endValue": 5, "filterMode": "filter"}));
        c.build((600.0, 400.0), &Estimate, Anim::default());
        // The data comes last, as the web's elements are told one by one.
        c.set_part("series", 0, scatter);
        c.build((600.0, 400.0), &Estimate, Anim::default());
        assert_eq!(c.layout().hits.len(), 2);
    }

    #[test]
    fn a_scroll_legend_turns_its_pages() {
        let mut c = Chart::new();
        let series: Vec<Value> = ["Alpha", "Bravo", "Charlie", "Delta", "Echo"]
            .iter()
            .map(|n| json!({"type": "bar", "name": n, "data": [1, 2]}))
            .collect();
        c.set_option(&json!({"legend": {"type": "scroll", "width": 160, "top": 0}, "xAxis": {"type": "category", "data": ["A", "B"]}, "yAxis": {}, "series": series}), true);
        c.build((600.0, 400.0), &Estimate, Anim::default());
        let pages = c.layout().legend_pages.clone().expect("pages");
        assert_eq!((pages.current, pages.starts.len()), (0, 5), "{pages:?}");
        assert_eq!(c.layout().legend.len(), 1);
        // The previous arrow on the first page does nothing.
        assert!(
            c.press(Point::new(pages.prev.x + 7.0, pages.prev.y + 7.0))
                .events
                .is_empty()
        );
        let r = c.press(Point::new(pages.next.x + 7.0, pages.next.y + 7.0));
        assert_eq!(r.events[0]["scrollDataIndex"], 1);
        c.build((600.0, 400.0), &Estimate, Anim::default());
        assert_eq!(c.layout().legend[0].1, "Bravo");
        c.scroll_legend(4);
        c.build((600.0, 400.0), &Estimate, Anim::default());
        let d = c.describe();
        assert_eq!(d["legendPages"]["text"], "5/5");
        assert_eq!(d["legend"][4]["shown"], true);
        assert_eq!(d["legend"][0]["shown"], false);
    }

    #[test]
    fn the_wheel_zooms_inside_and_the_slider_follows() {
        let mut c = Chart::new();
        let data: Vec<f64> = (0..100).map(f64::from).collect();
        c.set_option(&json!({"xAxis": {"type": "category"}, "yAxis": {}, "dataZoom": [{"type": "inside"}, {"type": "slider"}], "series": [{"type": "line", "data": data}]}), true);
        c.build((600.0, 400.0), &Estimate, Anim::default());
        let g = c.layout().grids[0].rect;
        let r = c.wheel(Point::new(g.x + g.w / 2.0, g.y + g.h / 2.0), 3.0);
        assert_eq!(r.events.len(), 1);
        let w = c.zoom_windows()["x0"];
        assert!(w[0] > 20.0 && w[1] < 80.0, "{w:?}");
        c.build((600.0, 400.0), &Estimate, Anim::default());
        assert_eq!(c.layout().sliders[0].window, w);
        let shown = c.layout().hits.len();
        assert!(shown < 60, "{shown}");
    }

    #[test]
    fn reduced_motion_fades_instead_of_moving() {
        let mut c = Chart::new();
        c.set_option(&bars(), true);
        c.build((600.0, 400.0), &Estimate, Anim::default());
        c.set_option(&json!({"series": [{"data": [30, 2, 6]}]}), false);
        let s = c.build(
            (600.0, 400.0),
            &Estimate,
            Anim {
                reveal: 1.0,
                morph: 0.5,
                reduced: true,
            },
        );
        // Both the old bars and the new ones are drawn, each half seen.
        let halves = count(
            &s,
            |m| matches!(m, Mark::Rect { fill: Some(Fill::Solid(c)), .. } if (c.a - 0.5).abs() < 0.01),
        );
        assert!(halves >= 6, "{halves}");
        let moving = c.build(
            (600.0, 400.0),
            &Estimate,
            Anim {
                reveal: 1.0,
                morph: 0.5,
                reduced: false,
            },
        );
        let _ = moving;
    }

    fn treemap(extra: Value) -> Value {
        let mut series = json!({
            "name": "All", "type": "treemap", "animation": false,
            "data": [
                {"name": "A", "children": [{"name": "a1", "value": 6}, {"name": "a2", "value": 4}]},
                {"name": "B", "children": [{"name": "b1", "value": 3}, {"name": "b2", "value": 2}]}
            ]
        });
        for (k, v) in extra.as_object().unwrap() {
            series[k] = v.clone();
        }
        json!({"series": [series]})
    }

    fn click(c: &mut Chart, p: Point) -> Response {
        c.press(p);
        c.release(p)
    }

    fn centre_of(shape: &HitShape) -> Point {
        match shape {
            HitShape::Circle(p, _) => *p,
            s => centre(s),
        }
    }

    fn centre(shape: &HitShape) -> Point {
        match shape {
            HitShape::Rect(r) => Point::new(r.x + r.w / 2.0, r.y + r.h / 2.0),
            _ => unreachable!(),
        }
    }

    #[test]
    fn a_treemap_cut_by_leaf_depth_drills_in_and_its_breadcrumb_goes_back() {
        let mut c = Chart::new();
        c.set_option(&treemap(json!({"leafDepth": 1})), true);
        c.build((600.0, 400.0), &Estimate, Anim::default());
        assert_eq!(c.layout().hits.len(), 2, "A and B are the leaves");
        let a = c
            .layout()
            .actions
            .iter()
            .find(|x| x.action == Action::RootToNode(vec![0]))
            .expect("A drills")
            .shape
            .clone();
        let r = click(&mut c, centre(&a));
        assert_eq!(r.events[0]["type"], "treemapRootToNode");
        assert_eq!(r.events[0]["path"], json!([0]));
        assert!(r.animate);
        c.build((600.0, 400.0), &Estimate, Anim::default());
        let names: Vec<&str> = c.layout().hits.iter().map(|h| h.name.as_str()).collect();
        assert_eq!(names, ["a1", "a2"]);
        // The breadcrumb reads All > A; All goes back up.
        let back = c
            .layout()
            .actions
            .iter()
            .find(|x| x.action == Action::RootToNode(vec![]))
            .expect("the breadcrumb's root")
            .shape
            .clone();
        let r = click(&mut c, centre(&back));
        assert_eq!(r.events[0]["path"], json!([]));
        c.build((600.0, 400.0), &Estimate, Anim::default());
        assert_eq!(c.layout().hits.len(), 2);
        assert_eq!(c.views()[&0].root, Vec::<usize>::new());
    }

    #[test]
    fn a_click_on_a_treemap_node_zooms_to_it() {
        let mut c = Chart::new();
        // b1 is a fifth of the whole: zoomed to, it takes 80 % of the box.
        c.set_option(&treemap(json!({"zoomToNodeRatio": 0.8})), true);
        c.build((600.0, 400.0), &Estimate, Anim::default());
        let b1 = c
            .layout()
            .hits
            .iter()
            .find(|h| h.name == "b1")
            .unwrap()
            .shape
            .clone();
        let before = match b1 {
            HitShape::Rect(r) => r.w * r.h,
            _ => unreachable!(),
        };
        let r = click(&mut c, centre(&b1));
        assert_eq!(r.events[0]["type"], "treemapZoomToNode");
        assert_eq!(r.events[0]["path"], json!([1, 0]));
        c.build((600.0, 400.0), &Estimate, Anim::default());
        let after = match &c
            .layout()
            .hits
            .iter()
            .find(|h| h.name == "b1")
            .unwrap()
            .shape
        {
            HitShape::Rect(r) => r.w * r.h,
            _ => unreachable!(),
        };
        assert!(after > before * 2.0, "b1 grew from {before} to {after}");
        // Zoomed in, the breadcrumb reaches b1.
        assert!(
            c.layout()
                .actions
                .iter()
                .any(|x| x.action == Action::ZoomToNode(vec![1, 0])
                    && !c.layout().hits.iter().any(|h| h.shape == x.shape))
        );
    }

    #[test]
    fn node_click_false_leaves_the_treemap_where_it_is() {
        let mut c = Chart::new();
        c.set_option(&treemap(json!({"nodeClick": false})), true);
        c.build((600.0, 400.0), &Estimate, Anim::default());
        let b1 = c
            .layout()
            .hits
            .iter()
            .find(|h| h.name == "b1")
            .unwrap()
            .shape
            .clone();
        let r = click(&mut c, centre(&b1));
        assert!(
            r.events
                .iter()
                .all(|e| !e["type"].as_str().unwrap().starts_with("treemap")),
            "{:?}",
            r.events
        );
    }

    fn tree(extra: Value) -> Value {
        let mut series = json!({
            "type": "tree", "animation": false, "initialTreeDepth": 1,
            "data": [{"name": "root", "children": [
                {"name": "A", "children": [{"name": "a1"}, {"name": "a2"}]},
                {"name": "B"}
            ]}]
        });
        for (k, v) in extra.as_object().unwrap() {
            series[k] = v.clone();
        }
        json!({"series": [series]})
    }

    #[test]
    fn a_click_folds_and_unfolds_a_tree_node() {
        let mut c = Chart::new();
        c.set_option(&tree(json!({})), true);
        c.build((600.0, 400.0), &Estimate, Anim::default());
        assert_eq!(c.layout().hits.len(), 3, "A starts folded");
        let a = c
            .layout()
            .hits
            .iter()
            .find(|h| h.name == "A")
            .unwrap()
            .shape
            .clone();
        let r = click(&mut c, centre_of(&a));
        assert_eq!(r.events[0]["type"], "treeExpandAndCollapse");
        assert_eq!(r.events[0]["path"], json!([0]));
        c.build((600.0, 400.0), &Estimate, Anim::default());
        assert_eq!(c.layout().hits.len(), 5);
        let a = c
            .layout()
            .hits
            .iter()
            .find(|h| h.name == "A")
            .unwrap()
            .shape
            .clone();
        click(&mut c, centre_of(&a));
        c.build((600.0, 400.0), &Estimate, Anim::default());
        assert_eq!(c.layout().hits.len(), 3);
    }

    #[test]
    fn a_tree_that_does_not_fold_shows_everything_and_ignores_clicks() {
        let mut c = Chart::new();
        c.set_option(&tree(json!({"expandAndCollapse": false})), true);
        c.build((600.0, 400.0), &Estimate, Anim::default());
        assert_eq!(c.layout().hits.len(), 5);
        assert!(c.layout().actions.is_empty());
    }

    #[test]
    fn a_radial_tree_puts_its_root_in_the_middle_and_its_leaves_round_it() {
        let mut c = Chart::new();
        c.set_option(
            &tree(json!({"layout": "radial", "initialTreeDepth": -1})),
            true,
        );
        c.build((600.0, 400.0), &Estimate, Anim::default());
        let at = |name: &str| match &c
            .layout()
            .hits
            .iter()
            .find(|h| h.name == name)
            .unwrap()
            .shape
        {
            HitShape::Circle(p, _) => *p,
            _ => unreachable!(),
        };
        let root = at("root");
        assert!(
            (root.x - 300.0).abs() < 1e-6 && (root.y - 200.0).abs() < 1e-6,
            "{root:?}"
        );
        // The leaves are all on the outer ring: 12 % in from each side,
        // half the smaller side.
        let ring = (400.0 * 0.76) / 2.0;
        for leaf in ["a1", "a2", "B"] {
            let p = at(leaf);
            let r = (p.x - root.x).hypot(p.y - root.y);
            let expect = if leaf == "B" { ring / 2.0 } else { ring };
            assert!((r - expect).abs() < 1e-6, "{leaf} at {r}, not {expect}");
        }
    }

    /// A bar chart whose bars carry a range, on a category axis `base`
    /// ("x" stands the bars up, "y" lays them along).
    fn ranged(base: &str, series: Value) -> Chart {
        let cats = json!({"type": "category", "data": ["A", "B", "C"]});
        let value = json!({"type": "value"});
        let (x, y) = if base == "x" {
            (cats, value)
        } else {
            (value, cats)
        };
        let mut c = Chart::new();
        c.set_option(
            &json!({"tooltip": {"trigger": "item"}, "xAxis": x, "yAxis": y, "series": series}),
            true,
        );
        c.build((600.0, 400.0), &Estimate, Anim::default());
        c
    }

    fn ranged_items() -> Value {
        json!([{"value": 40, "low": 30, "high": 55}, {"value": 60, "low": 50, "high": 90}, 20])
    }

    #[test]
    fn a_bars_range_is_its_whisker_from_low_to_high_through_its_middle() {
        for base in ["x", "y"] {
            let c = ranged(base, json!([{"type": "bar", "data": ranged_items()}]));
            let d = c.describe();
            let item = &d["items"][1];
            assert_eq!(
                (
                    item["value"].clone(),
                    item["low"].clone(),
                    item["high"].clone()
                ),
                (json!(60.0), json!(50.0), json!(90.0)),
                "{base}"
            );
            let (bar, w) = (&item["shape"], &item["whisker"]);
            let n = |v: &Value, k: &str| v[k].as_f64().unwrap();
            // The value axis's pixels, from the bar, which stands from 0 to 60.
            if base == "x" {
                let px = |v: f64| n(bar, "y") + n(bar, "height") * (1.0 - v / 60.0);
                assert!((n(w, "y") - px(90.0)).abs() < 0.11, "{w} {bar}");
                assert!(
                    (n(w, "y") + n(w, "height") - px(50.0)).abs() < 0.11,
                    "{w} {bar}"
                );
                assert!(
                    (n(w, "width") - n(bar, "width") / 2.0).abs() < 0.11,
                    "{w} {bar}"
                );
                assert!(
                    (n(w, "x") + n(w, "width") / 2.0 - (n(bar, "x") + n(bar, "width") / 2.0)).abs()
                        < 0.11
                );
            } else {
                let px = |v: f64| n(bar, "x") + n(bar, "width") * v / 60.0;
                assert!((n(w, "x") - px(50.0)).abs() < 0.11, "{w} {bar}");
                assert!(
                    (n(w, "x") + n(w, "width") - px(90.0)).abs() < 0.11,
                    "{w} {bar}"
                );
                assert!(
                    (n(w, "height") - n(bar, "height") / 2.0).abs() < 0.11,
                    "{w} {bar}"
                );
            }
            // A bar written without a range has none.
            assert!(d["items"][2].get("whisker").is_none() && d["items"][2].get("low").is_none());
        }
    }

    #[test]
    fn a_range_is_a_line_and_two_caps_in_its_own_style() {
        let mut c = ranged(
            "x",
            json!([{"type": "bar", "rangeStyle": {"color": "#ff0000", "width": 2}, "data": ranged_items()}]),
        );
        let s = c.build((600.0, 400.0), &Estimate, Anim::default());
        let red = crate::color::Color::parse("#ff0000").unwrap();
        let strokes = s
            .marks
            .iter()
            .filter(|m| matches!(m, Mark::Path { stroke: Some(st), .. } if st.color == red && st.width == 2.0))
            .count();
        // Two bars with a range, three lines each.
        assert_eq!(strokes, 6);
    }

    #[test]
    fn the_value_axis_reaches_every_bars_high() {
        let c = ranged(
            "x",
            json!([{"type": "bar", "data": [{"value": 40, "high": 130}, 60]}]),
        );
        let ticks = c.describe()["axes"][1]["ticks"].clone();
        let top = ticks.as_array().unwrap().last().unwrap().as_f64().unwrap();
        assert!(top >= 130.0, "{ticks}");
    }

    #[test]
    fn a_bars_label_stands_past_its_range() {
        for (base, pos) in [("x", "top"), ("y", "right")] {
            let c = ranged(
                base,
                json!([{"type": "bar", "label": {"show": true}, "data": ranged_items()}]),
            );
            let d = c.describe();
            let (w, l) = (&d["items"][1]["whisker"], &d["items"][1]["label"]);
            let n = |v: &Value, k: &str| v[k].as_f64().unwrap();
            assert_eq!(
                l["text"],
                json!("60"),
                "{base}: the label is the value alone"
            );
            if pos == "top" {
                assert!((n(l, "y") - (n(w, "y") - 5.0)).abs() < 0.11, "{l} {w}");
                assert_eq!(l["baseline"], json!("bottom"));
            } else {
                assert!(
                    (n(l, "x") - (n(w, "x") + n(w, "width") + 5.0)).abs() < 0.11,
                    "{l} {w}"
                );
                assert_eq!(l["align"], json!("left"));
            }
            // A bar without a range keeps its label at its own end.
            let (b, l) = (&d["items"][2]["shape"], &d["items"][2]["label"]);
            if pos == "top" {
                assert!((n(l, "y") - (n(b, "y") - 5.0)).abs() < 0.11, "{l} {b}");
            } else {
                assert!(
                    (n(l, "x") - (n(b, "x") + n(b, "width") + 5.0)).abs() < 0.11,
                    "{l} {b}"
                );
            }
        }
    }

    #[test]
    fn an_inside_label_stays_in_the_bar_whatever_its_range() {
        let c = ranged(
            "y",
            json!([{"type": "bar", "label": {"show": true, "position": "insideRight"}, "data": ranged_items()}]),
        );
        let d = c.describe();
        let (b, l) = (&d["items"][1]["shape"], &d["items"][1]["label"]);
        let n = |v: &Value, k: &str| v[k].as_f64().unwrap();
        assert!(
            (n(l, "x") - (n(b, "x") + n(b, "width") - 5.0)).abs() < 0.11,
            "{l} {b}"
        );
    }

    #[test]
    fn the_tooltip_tells_a_bars_range_and_c_is_its_value_alone() {
        let mut c = ranged(
            "x",
            json!([{"name": "Runs", "type": "bar", "data": ranged_items()}]),
        );
        let p = c.point_of("item:0:1").unwrap();
        c.pointer_move(p);
        c.build((600.0, 400.0), &Estimate, Anim::default());
        assert_eq!(c.tooltip_text(), "Runs\nB 60 (50–90)");
        let mut opt = c.option().clone();
        opt["tooltip"]["formatter"] = json!("{b}: {c}");
        c.set_option(&opt, true);
        c.build((600.0, 400.0), &Estimate, Anim::default());
        c.pointer_move(p);
        c.build((600.0, 400.0), &Estimate, Anim::default());
        assert_eq!(c.tooltip_text(), "B: 60");
    }

    #[test]
    fn a_stacked_bars_range_stands_on_the_stack() {
        let c = ranged(
            "x",
            json!([
                {"type": "bar", "stack": "s", "data": [10, 10, 10]},
                {"type": "bar", "stack": "s", "data": [{"value": 20, "low": 15, "high": 30}, 5, 5]},
            ]),
        );
        let d = c.describe();
        let item = d["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["seriesIndex"] == 1 && i["dataIndex"] == 0)
            .unwrap()
            .clone();
        // As written, not where the stack moved it to.
        assert_eq!(
            (item["low"].clone(), item["high"].clone()),
            (json!(15.0), json!(30.0))
        );
        let n = |v: &Value, k: &str| v[k].as_f64().unwrap();
        let (bar, w) = (&item["shape"], &item["whisker"]);
        // The bar stands from 10 to 30; its range from 25 to 40.
        let px = |v: f64| n(bar, "y") + n(bar, "height") * (30.0 - v) / 20.0;
        assert!((n(w, "y") - px(40.0)).abs() < 0.11, "{w} {bar}");
        assert!(
            (n(w, "y") + n(w, "height") - px(25.0)).abs() < 0.11,
            "{w} {bar}"
        );
    }

    #[test]
    fn containing_ten_thousand_labels_takes_near_linear_work_a_pass() {
        // Every one of 10,000 categories labelled (`interval: 0`), the
        // names of differing widths, turned so that they all fit beside
        // the axis. Each fit of the grid holds every label, and its steps
        // are counted, not timed: comparing every floor with every cap
        // would take on the order of n * n.
        let names: Vec<String> = (0..10_000)
            .map(|i| format!("{}{i}", "w".repeat(i * 7 % 23)))
            .collect();
        let values: Vec<f64> = (0..10_000).map(|i| (i % 17) as f64).collect();
        let mut c = Chart::new();
        c.set_option(
            &json!({
                "grid": {"left": 8, "top": 16, "right": 24, "bottom": 8, "containLabel": true},
                "xAxis": {"type": "category", "data": names, "axisLabel": {"interval": 0, "rotate": 90}},
                "yAxis": {"type": "value"},
                "series": [{"type": "bar", "data": values}],
            }),
            true,
        );
        crate::cartesian::take_most_work();
        c.build((1200.0, 800.0), &Estimate, Anim::default());
        let (steps, held) = crate::cartesian::take_most_work();
        assert!(held >= 10_000, "every label is held by one fit: {held}");
        let n = (2 * held + 4) as f64;
        let bound = (8.0 * n * n.log2()) as usize;
        assert!(
            steps > held && steps <= bound,
            "{steps} steps for {held} labels, past {bound}"
        );
    }

    #[test]
    fn contained_labels_stay_inside_the_grid_along_their_axis() {
        // A line's days start and end on the grid's edges, so the first and
        // the last label are half outside it unless the grid makes room.
        let days: Vec<String> = (1..=7).map(|d| format!("2026-12-0{d}")).collect();
        let mut c = Chart::new();
        c.set_option(
            &json!({
                "grid": {"left": 8, "top": 32, "right": 24, "bottom": 40, "containLabel": true},
                "xAxis": {"type": "category", "boundaryGap": false, "data": days},
                "yAxis": {"type": "value"},
                "series": [{"type": "line", "data": [3, 9, 4, 12, 7, 5, 10]}],
            }),
            true,
        );
        let (width, height) = (640.0, 400.0);
        let scene = c.build((width, height), &Estimate, Anim::default());
        let labels: Vec<(String, Rect)> = text_boxes(&scene)
            .into_iter()
            .filter(|(t, _)| t.starts_with("2026-"))
            .collect();
        assert!(labels.len() > 1, "the days are labelled: {labels:?}");
        let last = labels
            .iter()
            .map(|(_, r)| r.right())
            .fold(f64::MIN, f64::max);
        assert!(
            last <= width - 24.0 + 0.01,
            "the last day ends at {last}, past the grid's right margin"
        );
        let first = labels.iter().map(|(_, r)| r.x).fold(f64::MAX, f64::min);
        assert!(first >= 8.0 - 0.01, "the first day starts at {first}");
        // And the chart says where they are, for whoever checks it.
        let described = c.describe();
        let boxes = described["axes"][0]["labels"].as_array().unwrap();
        assert_eq!(boxes.len(), labels.len(), "{described}");
        for b in boxes {
            let right = b["x"].as_f64().unwrap() + b["width"].as_f64().unwrap();
            assert!(right <= width - 24.0 + 0.1, "{b}");
        }
    }

    #[test]
    fn turned_labels_are_described_turned_and_stay_inside_the_grid() {
        // Long names turned 45 degrees hang below the axis by their length,
        // not by one line, and the grid makes that room.
        let names: Vec<String> = (1..=6).map(|d| format!("Category number {d}")).collect();
        let mut c = Chart::new();
        c.set_option(
            &json!({
                "grid": {"left": 8, "top": 16, "right": 24, "bottom": 8, "containLabel": true},
                "xAxis": {"type": "category", "data": names, "axisLabel": {"rotate": 45, "interval": 0}},
                "yAxis": {"type": "value"},
                "series": [{"type": "bar", "data": [3, 9, 4, 12, 7, 5]}],
            }),
            true,
        );
        let (width, height) = (640.0, 400.0);
        let scene = c.build((width, height), &Estimate, Anim::default());
        let turned: Vec<&Text> = scene
            .marks
            .iter()
            .filter_map(|m| match m {
                Mark::Text(t) if t.text.starts_with("Category") => Some(t),
                _ => None,
            })
            .collect();
        assert_eq!(turned.len(), 6, "every name is labelled");
        assert!(
            turned
                .iter()
                .all(|t| (t.rotate + 45f64.to_radians()).abs() < 1e-9),
            "each label turns 45 degrees anticlockwise: {turned:?}"
        );
        let described = c.describe();
        let boxes = described["axes"][0]["labels"].as_array().unwrap();
        assert_eq!(boxes.len(), 6, "{described}");
        let line = f64::from(turned[0].size);
        for b in boxes {
            let (x, y) = (b["x"].as_f64().unwrap(), b["y"].as_f64().unwrap());
            let (w, h) = (b["width"].as_f64().unwrap(), b["height"].as_f64().unwrap());
            // A name 17 characters long turned 45 degrees is as tall as it is wide.
            assert!(h > 3.0 * line, "the box is turned with its label: {b}");
            assert!((w - h).abs() < 0.2, "{b}");
            assert!(
                y + h <= height - 8.0 + 0.1,
                "the label ends inside the chart: {b}"
            );
            assert!(x >= 8.0 - 0.1 && x + w <= width - 24.0 + 0.1, "{b}");
            assert_eq!(b["rotate"], json!(45.0), "{b}");
        }
    }

    /// The grid a contained chart is left with, its x axis as `x_axis`.
    fn contained_grid(x_axis: Value) -> Value {
        let mut c = Chart::new();
        c.set_option(
            &json!({
                "grid": {"left": 8, "top": 16, "right": 24, "bottom": 8, "containLabel": true},
                "xAxis": x_axis,
                "yAxis": {"type": "value"},
                "series": [{"type": "bar", "data": [3, 9, 4, 12]}],
            }),
            true,
        );
        c.build((640.0, 400.0), &Estimate, Anim::default());
        c.describe()["grids"][0].clone()
    }

    #[test]
    fn contained_room_is_only_for_the_labels_drawn() {
        let names = json!(["a", "A name long enough to need room when turned", "b", "c"]);
        let height = |x_axis: Value| contained_grid(x_axis)["height"].as_f64().unwrap();
        let every = height(json!({"type": "category", "data": names,
                                  "axisLabel": {"rotate": 90, "interval": 0}}));
        // Every other name: the long one is not drawn and takes no room.
        let thinned = height(json!({"type": "category", "data": names,
                                    "axisLabel": {"rotate": 90, "interval": 1}}));
        let hidden = height(json!({"type": "category", "data": names,
                                   "axisLabel": {"show": false}}));
        let no_axis = height(json!({"type": "category", "data": names, "show": false}));
        assert!(thinned > every + 100.0, "{thinned} against {every}");
        // Hidden, the names take no room: the grid gives up only the half
        // line that the value axis's top and bottom labels each reach past it.
        assert!(hidden > thinned, "{hidden} against {thinned}");
        assert_eq!(hidden, no_axis, "a hidden axis takes no room either");
        assert!(
            (hidden - (400.0 - 16.0 - 8.0 - 12.0)).abs() < 0.01,
            "{hidden}"
        );
    }

    #[test]
    fn contained_room_counts_every_line_of_a_label() {
        let height = |name: &str| {
            contained_grid(json!({"type": "category", "data": ["a", name, "c", "d"]}))["height"]
                .as_f64()
                .unwrap()
        };
        let (one, three) = (height("b"), height("b\nsecond\nthird"));
        // Two lines more, each as tall as the 12 pixel font.
        assert!((one - three - 24.0).abs() < 0.01, "{one} against {three}");
    }

    #[test]
    fn inside_labels_take_no_room_outside_the_grid() {
        let height = |name: String| {
            let mut c = Chart::new();
            c.set_option(
                &json!({
                    "grid": {"left": 8, "top": 16, "right": 24, "bottom": 8, "containLabel": true},
                    "xAxis": {"type": "category", "data": [name],
                              "axisLabel": {"inside": true, "rotate": 90, "interval": 0}},
                    "yAxis": {"type": "value", "show": false},
                    "series": [{"type": "bar", "data": [1]}],
                }),
                true,
            );
            c.build((640.0, 400.0), &Estimate, Anim::default());
            c.describe()["grids"][0]["height"].as_f64().unwrap()
        };
        let whole = 400.0 - 16.0 - 8.0;
        // Turned up into the grid, the label fits in it and the plot keeps
        // all its height.
        let fits = height("X".repeat(30));
        assert!((fits - whole).abs() < 0.01, "{fits}");
        // One taller than the grid hangs out over the top margin, but
        // shrinking the grid would not move it, so the plot stays whole.
        let long = height("X".repeat(80));
        assert!((long - whole).abs() < 0.01, "{long}");
    }

    #[test]
    fn contained_room_counts_lines_as_the_backend_sets_them_apart() {
        struct Tall;
        impl Measure for Tall {
            fn width(&self, text: &str, size: f32, bold: bool) -> f64 {
                Estimate.width(text, size, bold)
            }
            fn line_height(&self, size: f32, _bold: bool) -> f64 {
                f64::from(size) * 1.25
            }
        }
        let height = |name: &str| {
            let mut c = Chart::new();
            c.set_option(
                &json!({
                    "grid": {"left": 8, "top": 16, "right": 24, "bottom": 8, "containLabel": true},
                    "xAxis": {"type": "category", "data": ["a", name, "c", "d"]},
                    "yAxis": {"type": "value"},
                    "series": [{"type": "bar", "data": [3, 9, 4, 12]}],
                }),
                true,
            );
            c.build((640.0, 400.0), &Tall, Anim::default());
            c.describe()["grids"][0]["height"].as_f64().unwrap()
        };
        let (one, three) = (height("b"), height("b\nsecond\nthird"));
        // Two lines more, each 15 pixels apart.
        assert!((one - three - 30.0).abs() < 0.01, "{one} against {three}");
    }

    /// The grid a contained 160 by 400 chart with one category is left with.
    fn narrow_grid(x_axis: Value) -> Value {
        let mut c = Chart::new();
        c.set_option(
            &json!({
                "grid": {"left": 8, "top": 16, "right": 24, "bottom": 8, "containLabel": true},
                "xAxis": x_axis,
                "yAxis": {"type": "value", "show": false, "min": 0, "max": 10},
                "series": [{"type": "bar", "data": [1]}],
            }),
            true,
        );
        c.build((160.0, 400.0), &Estimate, Anim::default());
        c.describe()
    }

    #[test]
    fn a_label_that_cannot_fit_leaves_the_grid_whole() {
        // 80 characters are 537.6 pixels, and the margins leave 128: no grid
        // holds the label, so it is left as drawn and the grid keeps its
        // width instead of shrinking to nothing past the chart's edge.
        let d = narrow_grid(json!({"type": "category", "data": ["X".repeat(80)],
                                   "axisLabel": {"interval": 0}}));
        let grid = &d["grids"][0];
        assert_eq!(grid["x"].as_f64(), Some(8.0), "{grid}");
        assert_eq!(grid["width"].as_f64(), Some(128.0), "{grid}");
        assert!(grid["height"].as_f64().unwrap() > 300.0, "{grid}");
    }

    #[test]
    fn a_label_that_fits_is_held_inside_exactly() {
        // A 45 degree name on one centred category reaches far to the left
        // of its tick: the grid is solved for, not shrunk by halves, so the
        // label ends on the margin rather than short of it.
        let d = narrow_grid(
            json!({"type": "category", "data": ["ABCDEFGHIJKLMNOPQRSTUVWXY"],
                                   "axisLabel": {"rotate": 45, "interval": 0}}),
        );
        let b = &d["axes"][0]["labels"][0];
        let x = b["x"].as_f64().unwrap();
        assert!(
            (x - 8.0).abs() < 0.11,
            "the label starts on the margin: {b}"
        );
        assert!(d["grids"][0]["width"].as_f64().unwrap() > 1.0, "{d}");
    }

    #[test]
    fn an_inside_label_keeps_inside_the_margin_it_hangs_over() {
        // Turned, an inside label's corner reaches past the axis line it
        // hangs from: that edge is still held inside the margins.
        let mut c = Chart::new();
        c.set_option(
            &json!({
                "grid": {"left": 8, "top": 16, "right": 24, "bottom": 8, "containLabel": true},
                "xAxis": {"type": "category", "data": ["ABC"],
                          "axisLine": {"onZero": false, "lineStyle": {"width": 2}},
                          "axisLabel": {"inside": true, "margin": 0, "rotate": 45, "interval": 0}},
                "yAxis": {"type": "value", "show": false},
                "series": [{"type": "bar", "data": [1]}],
            }),
            true,
        );
        c.build((640.0, 400.0), &Estimate, Anim::default());
        let d = c.describe();
        let b = &d["axes"][0]["labels"][0];
        let bottom = b["y"].as_f64().unwrap() + b["height"].as_f64().unwrap();
        assert!(bottom <= 392.0 + 0.11, "{b}");
        assert!(d["grids"][0]["height"].as_f64().unwrap() > 360.0, "{d}");
    }

    /// A contained 640 by 400 chart of one bar series, described.
    fn contained(grid: Value, x_axis: Value, y_axis: Value, measure: &dyn Measure) -> Value {
        let mut c = Chart::new();
        let mut g = json!({"left": 8, "top": 16, "right": 24, "bottom": 8, "containLabel": true});
        for (k, v) in grid.as_object().into_iter().flatten() {
            g[k] = v.clone();
        }
        c.set_option(
            &json!({"grid": g, "xAxis": x_axis, "yAxis": y_axis,
                    "series": [{"type": "bar", "data": [3, 9, 4, 12]}]}),
            true,
        );
        c.build((640.0, 400.0), measure, Anim::default());
        c.describe()
    }

    fn boxes(d: &Value, axis: usize) -> Vec<(f64, f64, f64, f64)> {
        let f = |b: &Value, k: &str| b[k].as_f64().unwrap();
        d["axes"][axis]["labels"]
            .as_array()
            .map(|ls| {
                ls.iter()
                    .map(|b| (f(b, "x"), f(b, "y"), f(b, "width"), f(b, "height")))
                    .collect()
            })
            .unwrap_or_default()
    }

    #[test]
    fn labels_the_scene_does_not_draw_take_no_room() {
        let y = json!({"type": "value"});
        let none = contained(
            json!({}),
            json!({"type": "category", "data": ["a", "b", "c", "d"],
                                               "axisLabel": {"show": false}}),
            y.clone(),
            &Estimate,
        );
        let clear = contained(
            json!({}),
            json!({"type": "category", "data": ["a", "b", "c", "d"],
                                                "axisLabel": {"color": "transparent"}}),
            y.clone(),
            &Estimate,
        );
        // An empty category is shown as "-"; a formatter can still leave
        // a label empty.
        let empty = contained(
            json!({}),
            json!({"type": "category", "data": ["a", "b", "c", "d"],
                   "axisLabel": {"formatter": ""}}),
            y,
            &Estimate,
        );
        let height = |d: &Value| d["grids"][0]["height"].as_f64().unwrap();
        for d in [&clear, &empty] {
            assert!(boxes(d, 0).is_empty(), "{d}");
            assert!((height(d) - height(&none)).abs() < 1e-9, "{d}");
        }
    }

    #[test]
    fn a_label_on_the_other_axis_zero_is_held_where_it_is_drawn() {
        // Zero is a hundredth of the way down from the top: the x axis
        // crosses there, and its inside labels hang up from it, past the
        // top of a grid as tall as the chart.
        let grid = json!({"top": 0, "bottom": 0});
        let y = json!({"type": "value", "show": false, "min": -99, "max": 1});
        let x = |on_zero: bool, inside: bool| {
            json!({"type": "category", "data": ["A", "B", "C", "D"],
                   "axisLine": {"onZero": on_zero},
                   "axisLabel": {"inside": inside, "fontSize": 12, "margin": 8}})
        };
        for inside in [true, false] {
            let d = contained(grid.clone(), x(true, inside), y.clone(), &Estimate);
            for (_, top, _, h) in boxes(&d, 0) {
                assert!(top >= -0.01 && top + h <= 400.01, "inside {inside}: {d}");
            }
        }
        // On the bottom edge an inside label hangs into the grid, which
        // keeps all its height.
        let d = contained(grid.clone(), x(false, true), y.clone(), &Estimate);
        assert!(
            (d["grids"][0]["height"].as_f64().unwrap() - 400.0).abs() < 0.01,
            "{d}"
        );
        // Zero a hundredth of the way up: the labels below it hang past
        // the bottom, and are held in too.
        let y = json!({"type": "value", "show": false, "min": -1, "max": 99});
        let d = contained(grid, x(true, false), y, &Estimate);
        for (_, top, _, h) in boxes(&d, 0) {
            assert!(top >= -0.01 && top + h <= 400.01, "{d}");
        }
    }

    #[test]
    fn an_automatic_interval_is_the_one_the_grid_was_fit_for() {
        // The shorter the axis, the fewer labels fit: every label drawn
        // stays inside the margins, and none runs into the next.
        let mut names: Vec<String> = (1..=40).map(|i| format!("Day {i}")).collect();
        names.push("A rather long last category".into());
        for x in [
            json!({"type": "category", "data": names}),
            json!({"type": "category", "data": names, "axisLabel": {"rotate": 30}}),
        ] {
            let d = contained(json!({}), x, json!({"type": "value"}), &Estimate);
            let bs = boxes(&d, 0);
            assert!(bs.len() > 1, "{d}");
            for &(x, y, w, h) in &bs {
                assert!(x >= 8.0 - 0.01 && x + w <= 616.0 + 0.01, "{d}");
                assert!(y >= 16.0 - 0.01 && y + h <= 392.0 + 0.01, "{d}");
            }
            if d["axes"][0]["labels"][0]["rotate"].is_null() {
                for pair in bs.windows(2) {
                    assert!(pair[0].0 + pair[0].2 <= pair[1].0, "{d}");
                }
            }
        }
    }

    #[test]
    fn every_line_break_takes_a_line_as_it_is_painted() {
        let height = |name: &str| {
            let d = contained(
                json!({}),
                json!({"type": "category", "data": [name]}),
                json!({"type": "value"}),
                &Estimate,
            );
            d["grids"][0]["height"].as_f64().unwrap()
        };
        let two = height("First\nSecond");
        assert!((height("FirstSecond") - two - 12.0).abs() < 0.01);
        for name in [
            "First\rSecond",
            "First\r\nSecond",
            "First\u{2028}Second",
            "First\u{0B}Second",
        ] {
            assert!((height(name) - two).abs() < 1e-9, "{name:?}");
        }
        // Every backend is given the line feed.
        let mut c = Chart::new();
        c.set_option(
            &json!({"xAxis": {"type": "category", "data": ["First\rSecond"]},
                              "yAxis": {"type": "value"},
                              "series": [{"type": "bar", "data": [1]}]}),
            true,
        );
        let s = c.build((640.0, 400.0), &Estimate, Anim::default());
        assert!(
            s.marks
                .iter()
                .any(|m| matches!(m, Mark::Text(t) if t.text == "First\nSecond"))
        );
    }

    /// The estimate, on a backend that turns no text with a picture in it.
    struct NoTurnedPictures;
    impl Measure for NoTurnedPictures {
        fn width(&self, text: &str, size: f32, bold: bool) -> f64 {
            Estimate.width(text, size, bold)
        }
        fn turns(&self, text: &str, _size: f32, _bold: bool) -> bool {
            !text.contains('\u{1F4C8}')
        }
    }

    #[test]
    fn labels_the_backend_cannot_turn_are_laid_out_upright() {
        let x = |last: &str| {
            json!({"type": "category", "data": ["Category number 1", "Category number 2", last, "Category number 4"],
                   "axisLabel": {"rotate": 45, "interval": 0}})
        };
        let turned = contained(
            json!({}),
            x("Category number 3"),
            json!({"type": "value"}),
            &NoTurnedPictures,
        );
        assert_eq!(
            turned["axes"][0]["labels"][2]["rotate"],
            json!(45.0),
            "{turned}"
        );
        // One label the backend would draw upright: the axis lays them all
        // out upright, as unturned labels, and the grid holds them so.
        let upright = contained(
            json!({}),
            x("\u{1F4C8} Category 3"),
            json!({"type": "value"}),
            &NoTurnedPictures,
        );
        let bs = boxes(&upright, 0);
        assert_eq!(bs.len(), 4, "{upright}");
        for (i, &(x, y, w, h)) in bs.iter().enumerate() {
            assert!(
                upright["axes"][0]["labels"][i]["rotate"].is_null(),
                "{upright}"
            );
            assert!((h - 12.0).abs() < 0.01, "{upright}");
            assert!(x >= 8.0 - 0.01 && x + w <= 616.0 + 0.01, "{upright}");
            assert!(y >= 16.0 - 0.01 && y + h <= 392.0 + 0.01, "{upright}");
        }
    }

    #[test]
    fn long_names_stay_whole_beside_a_narrow_chart() {
        let names = [
            "dioxus-desktop",
            "Qt Quick (JIT)",
            "Iced on the web",
            "Ljós web (compile)",
        ];
        let mut c = Chart::new();
        c.set_option(
            &json!({
                "grid": {"left": 8, "right": 8, "containLabel": true},
                "xAxis": {"type": "value"},
                "yAxis": {"type": "category", "data": names},
                "series": [{"type": "bar", "label": {"show": true, "position": "right"},
                            "data": [{"value": 120, "low": 90, "high": 160}, 60, 45, 80]}],
            }),
            true,
        );
        let width = 390.0;
        let scene = c.build((width, 300.0), &Estimate, Anim::default());
        let shown: Vec<&crate::scene::Text> = scene
            .marks
            .iter()
            .filter_map(|m| match m {
                Mark::Text(t) if names.contains(&t.text.as_str()) => Some(t),
                _ => None,
            })
            .collect();
        assert_eq!(
            shown.len(),
            names.len(),
            "every name is drawn, none dropped"
        );
        for t in shown {
            let w = Estimate.width(&t.text, t.size, t.bold);
            let left = match t.align {
                Align::Right => t.at.x - w,
                Align::Center => t.at.x - w / 2.0,
                Align::Left => t.at.x,
            };
            assert!(
                left >= 0.0 && left + w <= width,
                "{} runs from {left} to {}",
                t.text,
                left + w
            );
        }
    }

    /// The sizes `texts` are drawn in, with a theme of `font_size`.
    fn sizes(option: Value, font_size: Value, texts: &[&str]) -> Vec<f32> {
        let mut c = Chart::new();
        c.set_theme(json!({ "fontSize": font_size }), false);
        c.set_option(&option, true);
        let scene = c.build((600.0, 400.0), &Estimate, Anim::default());
        texts
            .iter()
            .map(|t| {
                scene
                    .marks
                    .iter()
                    .find_map(|m| match m {
                        Mark::Text(x) if x.text == *t => Some(x.size),
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("{t} is not drawn"))
            })
            .collect()
    }

    #[test]
    fn every_text_follows_the_theme_s_font_size() {
        let mut option = bars();
        option["title"] = json!({"text": "Heading", "subtext": "Under it"});
        option["yAxis"] = json!({"name": "Amount"});
        option["series"][0]["label"] = json!({"show": true, "formatter": "bar {c}"});
        let texts = ["Heading", "Under it", "Mon", "Amount", "Sales", "bar 5"];
        assert_eq!(
            sizes(option.clone(), json!(12), &texts),
            [18.0, 12.0, 12.0, 12.0, 12.0, 12.0]
        );
        assert_eq!(
            sizes(option.clone(), json!(18), &texts),
            [27.0, 18.0, 18.0, 18.0, 18.0, 18.0]
        );
        // No size at all is the theme's own.
        assert_eq!(sizes(option.clone(), json!(0), &["Mon"]), [12.0]);
        // One that is set stays as set.
        option["title"]["textStyle"] = json!({"fontSize": 20});
        option["xAxis"]["axisLabel"] = json!({"fontSize": 9});
        assert_eq!(
            sizes(option, json!(18), &["Heading", "Mon", "Sales"]),
            [20.0, 9.0, 18.0]
        );
    }

    /// Where the first grid's top and bottom are in a chart 400 pixels high.
    fn plot(option: &Value, font_size: f64) -> [f64; 2] {
        let mut c = Chart::new();
        c.set_theme(json!({ "fontSize": font_size }), false);
        c.set_option(option, true);
        c.build((600.0, 400.0), &Estimate, Anim::default());
        let r = c.layout().grids[0].rect;
        [r.y, r.bottom()]
    }

    #[test]
    fn a_plot_leaves_larger_text_its_room() {
        let mut option = bars();
        option["legend"] = json!({"show": false});
        // ECharts' own margins, whatever the title.
        assert_eq!(plot(&option, 12.0), [65.0, 320.0]);
        option["title"] = json!({"text": "Heading", "subtext": "Under it"});
        assert_eq!(plot(&option, 12.0), [65.0, 320.0]);
        assert_eq!(plot(&option, 9.0), [65.0, 320.0]);
        // Title and subtitle are 30 pixels higher, the labels 12.
        assert_eq!(plot(&option, 24.0), [95.0, 308.0]);
        option["yAxis"] = json!({"name": "Amount"});
        assert_eq!(plot(&option, 24.0), [107.0, 308.0]);
        option["yAxis"]["nameLocation"] = json!("middle");
        assert_eq!(plot(&option, 24.0), [95.0, 308.0]);
        // A title of its own size takes what it takes at any font size.
        option["title"] = json!({"text": "Heading", "textStyle": {"fontSize": 18}});
        assert_eq!(plot(&option, 24.0), [65.0, 308.0]);
        // A legend under the plot is 10 pixels higher.
        option["legend"] = json!({"bottom": 0});
        assert_eq!(plot(&option, 24.0), [65.0, 298.0]);
        // Labels over the plot take their line there.
        option["legend"] = json!({"show": false});
        option["xAxis"]["position"] = json!("top");
        assert_eq!(plot(&option, 24.0), [77.0, 308.0]);
        option["xAxis"]["position"] = json!("bottom");
        // One that is set stays as set.
        option["title"] = json!({"text": "Heading", "subtext": "Under it"});
        option["grid"] = json!({"top": 40, "bottom": 60});
        assert_eq!(plot(&option, 24.0), [40.0, 340.0]);
        // But the labels under it are kept in the chart, 8 pixels off a line
        // that is drawn on half a pixel.
        option["grid"] = json!({"top": 40, "bottom": 30});
        assert_eq!(plot(&option, 24.0), [40.0, 367.5]);
    }

    /// The texts of `option` in a chart of this size, each with its box as it
    /// is drawn, turned ones too.
    fn drawn(option: &Value, size: (f64, f64), font_size: f64) -> Vec<(String, Rect)> {
        let mut c = Chart::new();
        c.set_theme(json!({ "fontSize": font_size }), false);
        c.set_option(option, true);
        let scene = c.build(size, &Estimate, Anim::default());
        scene
            .marks
            .iter()
            .filter_map(|m| {
                let Mark::Text(t) = m else { return None };
                let (w, h) = (Estimate.width(&t.text, t.size, t.bold), f64::from(t.size));
                let x = match t.align {
                    Align::Left => 0.0,
                    Align::Center => -w / 2.0,
                    Align::Right => -w,
                };
                let y = match t.baseline {
                    Baseline::Top => 0.0,
                    Baseline::Middle => -h / 2.0,
                    _ => -h,
                };
                let (sin, cos) = t.rotate.sin_cos();
                let corners = [(x, y), (x + w, y), (x, y + h), (x + w, y + h)]
                    .map(|(a, b)| (t.at.x + a * cos - b * sin, t.at.y + a * sin + b * cos));
                let low =
                    |f: fn((f64, f64)) -> f64| corners.map(f).into_iter().fold(f64::MAX, f64::min);
                let high =
                    |f: fn((f64, f64)) -> f64| corners.map(f).into_iter().fold(f64::MIN, f64::max);
                let (x, y) = (low(|p| p.0), low(|p| p.1));
                Some((
                    t.text.clone(),
                    Rect::new(x, y, high(|p| p.0) - x, high(|p| p.1) - y),
                ))
            })
            .collect()
    }

    /// Those of a chart of 600 by 400 pixels that leave it.
    fn cut_off(option: &Value, font_size: f64) -> Vec<(String, Rect)> {
        let mut texts = drawn(option, (600.0, 400.0), font_size);
        texts.retain(|(_, r)| {
            r.x < -1e-3 || r.y < -1e-3 || r.right() > 600.001 || r.bottom() > 400.001
        });
        texts
    }

    /// How far a box is out of the chart: left, top, right and bottom.
    fn past(r: &Rect, size: (f64, f64)) -> [f64; 4] {
        [-r.x, -r.y, r.right() - size.0, r.bottom() - size.1].map(|by| by.max(0.0))
    }

    /// Checks every text of `option` in larger text: in the chart, or no
    /// further out of it than ECharts lets the same one run at 12 pixels.
    fn stays_in(what: &str, option: &Value, size: (f64, f64)) {
        let plain = drawn(option, size, 12.0);
        for font_size in [14.0, 18.0, 24.0, 30.0] {
            let now = drawn(option, size, font_size);
            assert_eq!(now.len(), plain.len(), "{what} at {font_size}");
            for ((name, r), (_, was)) in now.iter().zip(&plain) {
                let (by, ok) = (past(r, size), past(was, size));
                assert!(
                    by.iter().zip(ok).all(|(by, ok)| *by < ok + 0.02),
                    "{what} at {font_size}: {name} at {r:?} is out by {by:?}, {ok:?} at 12"
                );
            }
        }
    }

    #[test]
    fn an_axis_s_larger_text_stays_in_the_chart() {
        let long = json!(["Copenhagen", "Reykjavik!"]);
        let categories = json!({"type": "category", "data": long});
        let bar = json!([{"type": "bar", "data": [1, 2]}]);
        let turned = json!({"type": "category", "data": long, "axisLabel": {"rotate": 90}});
        for (what, option) in [
            (
                "long categories",
                json!({"xAxis": {"type": "value"}, "yAxis": categories, "series": bar}),
            ),
            (
                "turned labels",
                json!({"xAxis": turned, "yAxis": {}, "series": bar}),
            ),
            (
                "a name after the axis",
                json!({"xAxis": {"type": "category", "data": ["a", "b"], "name": "Where"}, "yAxis": {}, "series": bar}),
            ),
            (
                "a name beside long categories",
                json!({"xAxis": {"type": "value"}, "series": bar,
                    "yAxis": {"type": "category", "data": long, "name": "City", "nameLocation": "middle"}}),
            ),
            (
                "an edge that is set",
                json!({"grid": {"left": 10}, "xAxis": {"type": "value"}, "yAxis": categories, "series": bar}),
            ),
        ] {
            assert_eq!(cut_off(&option, 24.0), [], "{what}");
        }
    }

    #[test]
    fn a_plot_gives_text_it_has_no_room_for_three_quarters_of_itself() {
        let mut c = Chart::new();
        c.set_theme(json!({"fontSize": 24}), false);
        c.set_option(
            &json!({"xAxis": {"type": "value"}, "series": [{"type": "bar", "data": [1]}],
                "yAxis": {"type": "category", "data": ["x".repeat(60)]}}),
            true,
        );
        c.build((600.0, 400.0), &Estimate, Anim::default());
        let r = c.layout().grids[0].rect;
        assert!((r.w - 450.0 / 4.0).abs() < 1e-6 && r.x > 90.0, "{r:?}");
    }

    /// A series of `kind` with `extra` set over what `series` has.
    fn series_of(kind: &str, series: Value, extra: &Value) -> Value {
        let mut s = series;
        s["type"] = json!(kind);
        for (k, v) in extra.as_object().unwrap() {
            s[k] = v.clone();
        }
        json!({"series": [s]})
    }

    /// The names of `n` things, the one at `k` being `long`.
    fn names(n: usize, k: usize, long: &str) -> Vec<String> {
        let name = |i: usize| {
            if i == k {
                long.to_owned()
            } else {
                format!("n{i}")
            }
        };
        (0..n).map(name).collect()
    }

    const LONG: &str = "A name this long";
    const CHART: (f64, f64) = (600.0, 400.0);

    #[test]
    fn a_tree_s_larger_names_stay_in_the_chart() {
        // Leaves at every depth: `n6` is the deepest, `n5` right under the root.
        let tree = |n: &[String], extra: &Value| {
            let data = json!([{"name": n[0], "children": [
                {"name": n[1], "children": [{"name": n[2]}, {"name": n[3], "children": [{"name": n[6]}]}]},
                {"name": n[5]},
                {"name": n[4], "children": [{"name": n[7]}]}]}]);
            series_of("tree", json!({"initialTreeDepth": -1, "data": data}), extra)
        };
        for k in 0..8 {
            for extra in [
                json!({}),
                json!({"orient": "RL"}),
                json!({"orient": "TB"}),
                json!({"orient": "BT"}),
            ] {
                stays_in(
                    &format!("tree {extra}, {k}"),
                    &tree(&names(8, k, LONG), &extra),
                    CHART,
                );
            }
            for extra in [
                json!({"layout": "radial"}),
                json!({"layout": "radial", "label": {"rotate": 0}}),
            ] {
                stays_in(
                    &format!("tree {extra}, {k}"),
                    &tree(&names(8, k, "Long one"), &extra),
                    CHART,
                );
            }
        }
        // A short name at the deepest leaf, a long one by itself on the way.
        let shallow = json!({"series": [{"type": "tree", "data": [{"name": "Everything", "children": [
            {"name": "A leaf with a long name"}, {"name": "b", "children": [{"name": "c"}]}]}]}]});
        stays_in("a shallow leaf", &shallow, (640.0, 400.0));
        for (name, r) in drawn(&shallow, (640.0, 400.0), 24.0) {
            let by = past(&r, (640.0, 400.0));
            assert!(by.iter().all(|by| *by < 0.02), "{name} at {r:?}");
        }
    }

    #[test]
    fn a_sankey_s_larger_names_stay_in_the_chart() {
        // `n3` ends early and `n4` starts late, as `nodeAlign` has them.
        let sankey = |n: &[String], extra: &Value| {
            let data: Vec<Value> = n.iter().map(|name| json!({"name": name})).collect();
            let link =
                |a: usize, b: usize, v: f64| json!({"source": n[a], "target": n[b], "value": v});
            let links = [
                link(0, 1, 5.0),
                link(1, 2, 3.0),
                link(0, 3, 2.0),
                link(4, 2, 1.0),
                link(2, 5, 4.0),
            ];
            series_of("sankey", json!({"data": data, "links": links}), extra)
        };
        for k in 0..6 {
            for orient in ["horizontal", "vertical"] {
                for position in ["left", "right", "top", "bottom", "inside"] {
                    for align in ["justify", "left", "right"] {
                        let extra = json!({"orient": orient, "label": {"position": position}, "nodeAlign": align});
                        stays_in(
                            &format!("sankey {extra}, {k}"),
                            &sankey(&names(6, k, LONG), &extra),
                            CHART,
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a_funnel_s_larger_names_stay_in_the_chart() {
        for k in 0..3 {
            for position in ["outer", "left", "right", "inside"] {
                for align in ["left", "center", "right"] {
                    for sort in ["descending", "ascending", "none"] {
                        let n = names(3, k, LONG);
                        let data = json!([{"name": n[0], "value": 100}, {"name": n[1], "value": 40}, {"name": n[2], "value": 70}]);
                        let extra = json!({"label": {"position": position}, "funnelAlign": align, "sort": sort});
                        let option = series_of("funnel", json!({ "data": data }), &extra);
                        stays_in(&format!("funnel {extra}, {k}"), &option, CHART);
                    }
                }
            }
        }
    }

    #[test]
    fn a_parallel_s_larger_names_stay_in_the_chart() {
        let parallel = |layout: &str, axes: Vec<Value>| {
            json!({"parallel": {"layout": layout}, "parallelAxis": axes,
                "series": [{"type": "parallel", "data": [["Low", "Low", "Low", "Low"], ["High", "High", "High", "High"]]}]})
        };
        for layout in ["horizontal", "vertical"] {
            for k in 0..4 {
                // The long text is the axis' name, then a label on it.
                for on_it in [false, true] {
                    let axis = |i: usize| {
                        let long = |here: bool, short: &str| {
                            if i == k && here { LONG } else { short }.to_owned()
                        };
                        json!({"dim": i, "type": "category", "name": long(!on_it, "axis"),
                            "data": ["Low", long(on_it, "Middle"), "High"], "inverse": i % 2 == 1})
                    };
                    let option = parallel(layout, (0..4).map(axis).collect());
                    stays_in(&format!("parallel {layout}, {k}, {on_it}"), &option, CHART);
                }
            }
        }
        // Long categories at the first axis take the plot to the right, and
        // with it a long name on an axis in between.
        let axis = |i: usize| {
            let name = if i == 2 {
                "x".repeat(32)
            } else {
                "axis".into()
            };
            let first = if i == 0 { "Categories" } else { "Low" };
            json!({"dim": i, "type": "category", "name": name, "data": [first, "High"]})
        };
        let option = parallel("horizontal", (0..4).map(axis).collect());
        stays_in("a name in between", &option, CHART);
        assert_eq!(cut_off(&option, 24.0), []);
    }

    #[test]
    fn a_treemap_s_larger_names_stay_in_the_chart() {
        for k in 0..6 {
            let n = names(6, k, LONG);
            let option = json!({"series": [{"type": "treemap", "name": "All", "upperLabel": {"show": true}, "data": [
                {"name": n[0], "children": [{"name": n[1], "value": 6}, {"name": n[2], "value": 4}]},
                {"name": n[3], "children": [{"name": n[4], "value": 3}, {"name": n[5], "value": 1}]}]}]});
            for font_size in [12.0, 14.0, 18.0, 24.0, 30.0] {
                assert_eq!(
                    cut_off(&option, font_size),
                    [],
                    "treemap, {k} at {font_size}"
                );
            }
        }
    }

    #[test]
    fn a_series_box_draws_in_from_the_sides_that_are_not_set() {
        // Where the root and the deepest leaf of a tree are.
        let ends = |extra: Value| {
            let mut c = Chart::new();
            c.set_theme(json!({"fontSize": 24}), false);
            // In the chart at 12 pixels, by ECharts' margins.
            let data = json!([{"name": "Node name", "children": [{"name": "Node name"}]}]);
            c.set_option(&series_of("tree", json!({ "data": data }), &extra), true);
            c.build(CHART, &Estimate, Anim::default());
            let xs = c.layout().hits.iter().map(|h| centre_of(&h.shape).x);
            xs.collect::<Vec<_>>()
        };
        // 9 letters of 24 pixels, and a symbol of 7 with 5 beside it.
        let name = 9.0 * 24.0 * 0.56 + 8.5;
        let near = |got: Vec<f64>, want: [f64; 2]| {
            let same = got.iter().zip(want).all(|(a, b)| (a - b).abs() < 0.02);
            assert!(same, "{got:?} is not {want:?}");
        };
        near(ends(json!({})), [name, 600.0 - name]);
        near(ends(json!({"left": 50})), [50.0, 600.0 - name]);
        near(ends(json!({"right": 50})), [name, 550.0]);
        near(ends(json!({"width": 100})), [name, name + 100.0]);
        near(ends(json!({"left": 50, "right": 50})), [50.0, 550.0]);
        near(ends(json!({"left": 50, "width": 450})), [50.0, 500.0]);
    }

    #[test]
    fn a_gauge_s_larger_texts_are_in_the_chart_and_none_on_another() {
        let gauge = |extra: &Value, data: Value| series_of("gauge", json!({ "data": data }), extra);
        let sizes = [12.0, 14.0, 16.0, 18.0, 20.0, 24.0, 30.0, 36.0, 48.0];
        for size in [
            (600.0, 400.0),
            (318.0, 223.0),
            (300.0, 300.0),
            (900.0, 700.0),
        ] {
            for value in [0.0, 50.0, 100.0] {
                let option = gauge(&json!({}), json!([{"value": value, "name": "Score"}]));
                for font_size in sizes {
                    let texts = drawn(&option, size, font_size);
                    none_on_another(&texts);
                    for (name, r) in &texts {
                        assert_eq!(past(r, size), [0.0; 4], "{name} at {font_size} in {size:?}");
                    }
                }
            }
        }
        // They grow while there is room for it.
        let tall = |font_size: f64| {
            let texts = drawn(&gauge(&json!({}), json!([{"value": 50}])), CHART, font_size);
            texts.last().unwrap().1.h
        };
        assert_eq!([tall(12.0), tall(24.0)], [30.0, 60.0]);
        assert!(
            tall(30.0) > 60.0 && tall(48.0) >= tall(30.0) * 0.95,
            "{} {}",
            tall(30.0),
            tall(48.0)
        );
        // A name that is placed is where it is placed, and the number under
        // it grows no further than to it.
        let placed = gauge(
            &json!({"title": {"offsetCenter": [0, "70%"]}}),
            json!([{"value": 50, "name": "Score"}]),
        );
        for font_size in sizes {
            let texts = drawn(&placed, CHART, font_size);
            none_on_another(&texts);
            let name = texts.iter().find(|(t, _)| t == "Score").unwrap().1;
            assert!((name.y + name.h / 2.0 - 305.0).abs() < 1e-3, "{name:?}");
        }
        // A size of its own is the author's.
        let own = gauge(
            &json!({"detail": {"fontSize": 20}}),
            json!([{"value": 50, "name": "Score"}]),
        );
        assert_eq!(drawn(&own, CHART, 24.0).last().unwrap().1.h, 20.0);
    }

    #[test]
    fn a_treemap_s_breadcrumb_takes_its_room_where_it_is() {
        // The top and bottom of the nodes under a breadcrumb.
        let nodes = |font_size: f64, breadcrumb: Value| {
            let mut c = Chart::new();
            c.set_theme(json!({ "fontSize": font_size }), false);
            c.set_option(&treemap(json!({ "breadcrumb": breadcrumb })), true);
            c.build((600.0, 400.0), &Estimate, Anim::default());
            let all = c.layout().hits.iter().map(|h| match &h.shape {
                HitShape::Rect(r) => *r,
                other => panic!("a node is {other:?}"),
            });
            all.fold([f64::MAX, f64::MIN], |[y, end], r| {
                [y.min(r.y), end.max(r.bottom())]
            })
        };
        let (top, bottom) = (json!({"top": 20}), json!({}));
        assert_eq!(nodes(12.0, top.clone()), nodes(12.0, bottom.clone()));
        let [y, end] = nodes(12.0, bottom.clone());
        assert_eq!(nodes(24.0, bottom), [y, end - 12.0]);
        assert_eq!(nodes(24.0, top), [y + 12.0, end]);
    }

    #[test]
    fn a_pie_s_items_meet_all_the_way_through_a_change() {
        let mut c = Chart::new();
        let data = |values: &[f64]| -> Value {
            let named = values.iter().zip(["a", "b", "c", "d", "e"]);
            named
                .map(|(v, name)| json!({"name": name, "value": v}))
                .collect()
        };
        // Too much of a least angle for four: they are as wide as each other.
        c.set_option(
            &json!({"legend": {}, "series": [{"type": "pie", "minAngle": 130, "data": data(&[1.0, 1.0, 1.0, 97.0])}]}),
            true,
        );
        // How wide each item is, in degrees, having checked that they meet.
        let widths = |c: &mut Chart, morph: f64| -> Vec<f64> {
            let anim = Anim {
                morph,
                ..Anim::default()
            };
            c.build((400.0, 400.0), &Estimate, anim);
            let mut last = -90f64.to_radians();
            let mut out = Vec::new();
            for h in &c.layout().hits {
                let HitShape::Sector { a0, a1, .. } = h.shape else {
                    panic!("an item is {:?}", h.shape)
                };
                assert!(
                    (a0 - last).abs() < 1e-9,
                    "{} starts at {a0}, not {last}",
                    h.name
                );
                last = a1;
                out.push((a1 - a0).to_degrees());
            }
            assert!(
                (last - 270f64.to_radians()).abs() < 1e-9,
                "{last} is not once round"
            );
            out
        };
        let near = |got: Vec<f64>, want: &[f64]| {
            let same =
                got.len() == want.len() && got.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-6);
            assert!(same, "{got:?} is not {want:?}");
        };
        near(widths(&mut c, 1.0), &[90.0; 4]);
        // One goes: the others take its place as it closes.
        c.toggle_legend("d");
        near(widths(&mut c, 0.0), &[90.0; 4]);
        near(widths(&mut c, 0.5), &[105.0, 105.0, 105.0, 45.0]);
        near(widths(&mut c, 0.999), &[119.97, 119.97, 119.97, 0.09]);
        near(widths(&mut c, 1.0), &[120.0; 3]);
        // And comes back as it went.
        c.toggle_legend("d");
        near(widths(&mut c, 0.5), &[105.0, 105.0, 105.0, 45.0]);
        near(widths(&mut c, 1.0), &[90.0; 4]);
        // One that is new opens where the others make room.
        c.set_option(
            &json!({"series": [{"minAngle": 0, "data": data(&[1.0, 1.0, 1.0, 1.0, 4.0])}]}),
            false,
        );
        near(widths(&mut c, 0.5), &[67.5, 67.5, 67.5, 67.5, 90.0]);
        near(widths(&mut c, 1.0), &[45.0, 45.0, 45.0, 45.0, 180.0]);
    }

    #[test]
    fn the_readout_follows_the_theme_s_font_size() {
        let readout = |font_size: f64| {
            let mut c = Chart::new();
            c.set_theme(json!({ "fontSize": font_size }), false);
            c.set_option(&bars(), true);
            c.build((600.0, 400.0), &Estimate, Anim::default());
            c.pointer_move(Point::new(300.0, 200.0));
            let scene = c.build((600.0, 400.0), &Estimate, Anim::default());
            scene
                .marks
                .iter()
                .filter_map(|m| match m {
                    Mark::Text(t) if t.text == "20" => Some(t.size),
                    _ => None,
                })
                .next_back()
                .expect("the readout tells Tuesday's sales")
        };
        assert_eq!(readout(12.0), 14.0);
        assert_eq!(readout(18.0), 21.0);
    }

    /// The first bar's box, of 1 beside 5000 with a `barMinHeight` of 4.
    fn least_bar(value: f64, inverse: bool, across: bool, reveal: f64) -> Rect {
        let value_axis = json!({"type": "value", "inverse": inverse});
        let categories = json!({"type": "category", "data": ["Mon", "Tue"]});
        let (x, y) = if across {
            (value_axis, categories)
        } else {
            (categories, value_axis)
        };
        let mut c = Chart::new();
        c.set_option(
            &json!({"xAxis": x, "yAxis": y, "series": [{"type": "bar", "barMinHeight": 4, "data": [value, 5000]}]}),
            true,
        );
        c.build(
            (600.0, 400.0),
            &Estimate,
            Anim {
                reveal,
                ..Anim::default()
            },
        );
        match &c.layout().hits.iter().find(|h| h.index == 0).unwrap().shape {
            HitShape::Rect(r) => *r,
            other => panic!("a bar is {other:?}"),
        }
    }

    #[test]
    fn a_small_bar_is_as_high_as_bar_min_height() {
        let near = |a: f64, b: f64| assert!((a - b).abs() < 1e-6, "{a} is not {b}");
        let up = least_bar(1.0, false, false, 1.0);
        near(up.h, 4.0);
        // A value of nothing stands up from the axis too.
        near(least_bar(0.0, false, false, 1.0).bottom(), up.bottom());
        // On an axis turned over it hangs from the top, where zero is.
        let down = least_bar(1.0, true, false, 1.0);
        near(down.h, 4.0);
        assert!(down.y < up.y - 100.0, "{down:?} hangs, {up:?} stands");
        near(least_bar(1.0, false, true, 1.0).w, 4.0);
        // It grows from the axis with the others.
        let half = least_bar(1.0, false, false, 0.5);
        near(half.h, 2.0);
        near(half.bottom(), up.bottom());
    }

    /// Where ECharts draws them: each from its own value's start, so the
    /// second covers the first.
    #[test]
    fn stacked_bars_at_the_least_height_start_at_their_values() {
        let mut c = Chart::new();
        let bar = |v: f64| json!({"type": "bar", "stack": "s", "barMinHeight": 4, "data": [v]});
        c.set_option(
            &json!({
                "grid": {"left": 0, "top": 0, "right": 0, "bottom": 0},
                "xAxis": {"type": "category", "data": ["a"], "show": false},
                "yAxis": {"min": 0, "max": 400, "show": false},
                "series": [bar(1.0), bar(2.0)]
            }),
            true,
        );
        c.build((600.0, 400.0), &Estimate, Anim::default());
        let ends: Vec<[f64; 2]> = c
            .layout()
            .hits
            .iter()
            .map(|h| match &h.shape {
                HitShape::Rect(r) => [r.y, r.bottom()],
                other => panic!("a bar is {other:?}"),
            })
            .collect();
        assert_eq!(ends, [[396.0, 400.0], [395.0, 399.0]]);
    }

    #[test]
    fn a_gauge_s_arc_goes_the_way_it_is_drawn() {
        // How far from the arc's start a pointer at `value` stands, in degrees.
        let along = |start: f64, end: f64, clockwise: bool, value: f64| {
            let mut c = Chart::new();
            c.set_option(
                &json!({"series": [{"type": "gauge", "startAngle": start, "endAngle": end,
                    "clockwise": clockwise, "data": [{"value": 0}, {"value": value}]}]}),
                true,
            );
            c.build((400.0, 400.0), &Estimate, Anim::default());
            let at = |k: usize| match &c.layout().hits[k].shape {
                HitShape::Sector { a0, a1, .. } => (a0 + a1) / 2.0,
                other => panic!("a pointer is {other:?}"),
            };
            (at(1) - at(0)).to_degrees().round()
        };
        assert_eq!(along(90.0, 180.0, true, 100.0), 270.0);
        assert_eq!(along(90.0, 180.0, false, 100.0), -90.0);
        assert_eq!(along(0.0, 450.0, true, 100.0), 270.0);
        assert_eq!(along(0.0, -720.0, true, 50.0), 180.0);
    }

    #[test]
    fn a_smooth_line_is_described_between_its_values() {
        let line = |smooth: Value| {
            let mut c = Chart::new();
            c.set_option(
                &json!({
                    "xAxis": {"type": "category", "data": ["a", "b", "c", "d", "e"]},
                    "yAxis": {"min": 0},
                    "series": [{"type": "line", "smooth": smooth, "data": [0, 0, 10, 0, 0]}]
                }),
                true,
            );
            c.build((600.0, 400.0), &Estimate, Anim::default());
            c.describe()["lines"][0].clone()
        };
        let straight = line(json!(false));
        assert_eq!(straight["seriesIndex"], 0);
        assert_eq!(line(json!(true)), straight);
        assert_eq!(line(json!(0.3)), straight);
    }

    #[test]
    fn a_smooth_area_stands_on_the_smooth_line_below_it() {
        let mut c = Chart::new();
        c.set_option(
            &json!({
                "xAxis": {"type": "category", "data": ["a", "b", "c", "d"]}, "yAxis": {},
                "series": [
                    {"type": "line", "stack": "s", "smooth": true, "areaStyle": {}, "data": [1, 6, 2, 5]},
                    {"type": "line", "stack": "s", "areaStyle": {}, "data": [2, 2, 2, 2]}
                ]
            }),
            true,
        );
        let scene = c.build((600.0, 400.0), &Estimate, Anim::default());
        let areas: Vec<Vec<Point>> = scene
            .marks
            .iter()
            .filter_map(|m| match m {
                Mark::Path {
                    path,
                    fill: Some(_),
                    stroke: None,
                } => Some(path.points()),
                _ => None,
            })
            .filter(|p| p.len() > 20)
            .collect();
        assert_eq!(areas.len(), 2, "both areas follow a curve");
        // Every point along the lower one's top is on the upper one's foot.
        let shared = areas[0]
            .iter()
            .filter(|p| {
                areas[1]
                    .iter()
                    .any(|q| (p.x - q.x).abs() < 1e-6 && (p.y - q.y).abs() < 1e-6)
            })
            .count();
        assert!(shared > 10, "{shared} points in common");
    }
}
