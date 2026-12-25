//! The title, the legend and the tooltip.
//!
//! Ported from ECharts `src/component/title/install.ts` (TitleModel
//! defaults, placement), `src/component/legend/LegendView.ts` and
//! `LegendModel.ts` (items, icons, wrapping, the selected map),
//! `src/component/tooltip/TooltipView.ts`, `TooltipHTMLContent.ts`,
//! `tooltipMarkup.ts` (the box: a header, rows of marker, name and bold
//! value) and `src/component/axisPointer/` (line and shadow pointers,
//! snapping to the nearest item along the base axis).

use crate::color::Color;
use crate::formatter::Formatters;
use crate::layout::{Fields, place, template};
use crate::model::{Ctx, GridInfo, Hit, Layout, LegendPages};
use crate::option::{at, flag, list, num, text};
use crate::scale::Scale;
use crate::scene::{Align, Baseline, Fill, Mark, Path, Point, Rect, Scene, Stroke, Text};
use serde_json::{Value, json};

/// A title's texts, their sizes and the box they take, with ECharts' text
/// sizes put through `scaled`.
struct TitleLook<'a> {
    main: &'a str,
    sub: &'a str,
    size: f32,
    sub_size: f32,
    rect: Rect,
}

const TITLE_PAD: f64 = 5.0;

fn title_look<'a>(
    ctx: &Ctx,
    t: &'a Value,
    area: Rect,
    scaled: impl Fn(f32) -> f32,
) -> Option<TitleLook<'a>> {
    if !flag(t, "show").unwrap_or(true) {
        return None;
    }
    let main = text(t, "text").unwrap_or("");
    let sub = text(t, "subtext").unwrap_or("");
    if main.is_empty() && sub.is_empty() {
        return None;
    }
    let size = ctx.font(at(t, "textStyle"), scaled(18.0));
    let sub_size = ctx.font(at(t, "subtextStyle"), scaled(12.0));
    let w = ctx
        .measure
        .width(main, size, true)
        .max(ctx.measure.width(sub, sub_size, false))
        + TITLE_PAD * 2.0;
    let h = f64::from(size)
        + if sub.is_empty() {
            0.0
        } else {
            title_gap(t) + f64::from(sub_size)
        }
        + TITLE_PAD * 2.0;
    let mut opt = json!({"left": 0, "top": 0});
    if let (Value::Object(d), Value::Object(o)) = (&mut opt, t) {
        for k in ["left", "top", "right", "bottom"] {
            if let Some(v) = o.get(k) {
                d.insert(k.to_owned(), v.clone());
            }
        }
        if o.contains_key("right") && !o.contains_key("left") {
            d.remove("left");
        }
        if o.contains_key("bottom") && !o.contains_key("top") {
            d.remove("top");
        }
    }
    Some(TitleLook {
        main,
        sub,
        size,
        sub_size,
        rect: place(&opt, area, (w, h)),
    })
}

fn title_gap(t: &Value) -> f64 {
    num(t, "itemGap").unwrap_or(10.0)
}

/// The margins a plot keeps by default, `top` and `bottom` with ECharts'
/// 12 pixel text, with the room its titles and legend take beyond that in
/// the theme's size. ECharts does not scale a chart's text, so its own
/// margins are fixed.
pub fn margins(ctx: &Ctx, top: f64, bottom: f64) -> (f64, f64) {
    if ctx.theme.font_size <= 12.0 {
        return (top, bottom);
    }
    let area = Rect::new(0.0, 0.0, ctx.size.0, ctx.size.1);
    let mut more = (0f64, 0f64);
    // One that has the margin to itself at 12 pixels; not, say, a title in
    // the middle of a ring.
    let mut grown = |plain: Rect, now: Rect| {
        if plain.bottom() <= top {
            more.0 = more.0.max(now.bottom() - plain.bottom());
        } else if plain.y >= area.bottom() - bottom {
            more.1 = more.1.max(plain.y - now.y);
        }
    };
    for t in list(ctx.option, "title") {
        if let (Some(plain), Some(now)) = (
            title_look(ctx, t, area, |s| s),
            title_look(ctx, t, area, |s| ctx.theme.sized(s)),
        ) {
            grown(plain.rect, now.rect);
        }
    }
    if let Some((lg, names)) = legend_shown(ctx) {
        grown(
            legend_look(ctx, lg, &names, area, 12.0).rect,
            legend_look(ctx, lg, &names, area, ctx.theme.font_size).rect,
        );
    }
    (top + more.0, bottom + more.1)
}

pub fn title(ctx: &Ctx, scene: &mut Scene, area: Rect) {
    for t in list(ctx.option, "title") {
        let Some(TitleLook {
            main,
            sub,
            size,
            sub_size,
            rect: r,
        }) = title_look(ctx, t, area, |s| ctx.theme.sized(s))
        else {
            continue;
        };
        let (pad, gap) = (TITLE_PAD, title_gap(t));
        let align = match text(t, "textAlign").or(text(t, "left")) {
            Some("center") => Align::Center,
            Some("right") => Align::Right,
            _ => Align::Left,
        };
        let x = match align {
            Align::Left => r.x + pad,
            Align::Center => r.x + r.w / 2.0,
            Align::Right => r.right() - pad,
        };
        let color = crate::option::color(t, "textStyle.color").unwrap_or(ctx.theme.text_primary);
        scene.text(Text {
            at: Point::new(x, r.y + pad),
            text: main.to_owned(),
            size,
            color,
            align,
            baseline: Baseline::Top,
            bold: true,
            rotate: 0.0,
        });
        let sub_color =
            crate::option::color(t, "subtextStyle.color").unwrap_or(ctx.theme.neutral(50));
        scene.text(Text {
            at: Point::new(x, r.y + pad + f64::from(size) + gap),
            text: sub.to_owned(),
            size: sub_size,
            color: sub_color,
            align,
            baseline: Baseline::Top,
            bold: false,
            rotate: 0.0,
        });
    }
}

/// A legend's entries: every named series, and every item of a pie.
pub fn legend_names(ctx: &Ctx) -> Vec<(String, Color, &'static str)> {
    let mut out: Vec<(String, Color, &'static str)> = Vec::new();
    let mut nth_pie = 0;
    for s in ctx.series() {
        if matches!(s.kind, "pie" | "funnel" | "radar") {
            let on_dataset = s.opt.get("data").is_none();
            for sl in crate::pie::slices(ctx, s.opt, nth_pie) {
                if !sl.name.is_empty() && !out.iter().any(|o| o.0 == sl.name) {
                    out.push((sl.name, sl.color, "roundRect"));
                }
            }
            if on_dataset {
                nth_pie += 1;
            }
            continue;
        }
        let name = if s.name.contains('\u{0}') {
            crate::data::dataset_series_name(
                s.opt,
                &ctx.datasets,
                crate::data::Shape::Cartesian { base_is_y: false },
                nth_dataset(ctx, s.index),
            )
            .unwrap_or_default()
        } else {
            s.name.clone()
        };
        if !name.is_empty() && !out.iter().any(|o| o.0 == name) {
            out.push((
                name,
                s.color,
                if s.kind == "line" {
                    "line"
                } else {
                    "roundRect"
                },
            ));
        }
    }
    out
}

/// Which of the series reading a dataset a series is, so it takes its own column.
fn nth_dataset(ctx: &Ctx, index: usize) -> usize {
    list(ctx.option, "series")
        .iter()
        .take(index)
        .filter(|s| {
            s.get("data").is_none()
                && crate::cartesian::is_cartesian(text(s, "type").unwrap_or("line"))
        })
        .count()
}

/// The legend and the names it shows, unless there are none.
#[allow(clippy::type_complexity)]
fn legend_shown<'a>(ctx: &Ctx<'a>) -> Option<(&'a Value, Vec<(String, Color, &'static str)>)> {
    let lg = list(ctx.option, "legend").into_iter().next()?;
    if !flag(lg, "show").unwrap_or(true) {
        return None;
    }
    let names = legend_listed(ctx, lg);
    (!names.is_empty()).then_some((lg, names))
}

/// How many of a legend's names are shown at once, and who says which
/// (`selectedMode`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LegendMode {
    /// A click changes nothing.
    None,
    Single,
    Multiple,
}

pub fn legend_mode(option: &Value) -> LegendMode {
    let lg = list(option, "legend").into_iter().next();
    match lg.and_then(|lg| lg.get("selectedMode")) {
        Some(Value::Bool(false)) => LegendMode::None,
        // A declared element writes `false` as a word.
        Some(Value::String(s)) if s == "false" => LegendMode::None,
        Some(Value::String(s)) if s == "single" => LegendMode::Single,
        _ => LegendMode::Multiple,
    }
}

/// The names a legend lists, drawn or not: its `data`, else all there are.
pub fn legend_listed(ctx: &Ctx, lg: &Value) -> Vec<(String, Color, &'static str)> {
    let mut names = legend_names(ctx);
    if let Some(Value::Array(only)) = lg.get("data") {
        let want: Vec<String> = only
            .iter()
            .map(|v| match v {
                Value::Object(o) => o
                    .get("name")
                    .map(|n| crate::data::Cell::from_json(n).label())
                    .unwrap_or_default(),
                v => crate::data::Cell::from_json(v).label(),
            })
            .collect();
        names = want
            .into_iter()
            .filter_map(|w| names.iter().find(|n| n.0 == w).cloned())
            .collect();
    }
    names
}

/// How a legend's names lie: the size of their text, each one's width, the
/// rows they are in and the box around them.
struct LegendLook {
    size: f32,
    row_h: f64,
    widths: Vec<f64>,
    rows: Vec<Vec<usize>>,
    rect: Rect,
}

const LEGEND_TEXT_GAP: f64 = 5.0;

fn legend_scrolls(lg: &Value) -> bool {
    text(lg, "type") == Some("scroll") && text(lg, "orient") != Some("vertical")
}

fn legend_look(
    ctx: &Ctx,
    lg: &Value,
    names: &[(String, Color, &'static str)],
    area: Rect,
    font_size: f32,
) -> LegendLook {
    let size = ctx.font(at(lg, "textStyle"), font_size);
    let iw = num(lg, "itemWidth").unwrap_or(25.0);
    let row_h = num(lg, "itemHeight").unwrap_or(14.0).max(f64::from(size));
    let gap = num(lg, "itemGap").unwrap_or(8.0);
    let pad = num(lg, "padding").unwrap_or(5.0);
    let vertical = text(lg, "orient") == Some("vertical");
    let widths: Vec<f64> = names
        .iter()
        .map(|n| iw + LEGEND_TEXT_GAP + ctx.measure.width(&n.0, size, false))
        .collect();
    // Lay items in rows (or columns), wrapping at the area's edge; one that
    // scrolls has them all on one.
    let max_w = if legend_scrolls(lg) {
        f64::INFINITY
    } else {
        area.w - pad * 2.0
    };
    let mut rows: Vec<Vec<usize>> = vec![Vec::new()];
    let mut x = 0.0;
    for (i, w) in widths.iter().enumerate() {
        if vertical {
            rows.push(vec![i]);
            continue;
        }
        if x > 0.0 && x + w > max_w {
            rows.push(Vec::new());
            x = 0.0;
        }
        rows.last_mut().unwrap().push(i);
        x += w + gap;
    }
    rows.retain(|r| !r.is_empty());
    let row_w = |r: &Vec<usize>| {
        r.iter().map(|i| widths[*i]).sum::<f64>() + gap * (r.len().saturating_sub(1)) as f64
    };
    let total_w = rows.iter().map(row_w).fold(0.0, f64::max) + pad * 2.0;
    let total_h =
        rows.len() as f64 * row_h + (rows.len().saturating_sub(1)) as f64 * gap + pad * 2.0;
    LegendLook {
        size,
        row_h,
        widths,
        rows,
        rect: place(&where_of(lg), area, (total_w, total_h)),
    }
}

pub fn legend(ctx: &Ctx, scene: &mut Scene, out: &mut Layout, area: Rect) {
    let Some((lg, names)) = legend_shown(ctx) else {
        return;
    };
    let LegendLook {
        size,
        row_h,
        widths,
        rows,
        rect: r,
    } = legend_look(ctx, lg, &names, area, ctx.theme.font_size);
    let gap = num(lg, "itemGap").unwrap_or(8.0);
    let pad = num(lg, "padding").unwrap_or(5.0);
    let vertical = text(lg, "orient") == Some("vertical");
    let look = Look {
        ctx,
        lg,
        iw: num(lg, "itemWidth").unwrap_or(25.0),
        ih: num(lg, "itemHeight").unwrap_or(14.0),
        row_h,
        text_gap: LEGEND_TEXT_GAP,
        size,
        text_color: crate::option::color(lg, "textStyle.color").unwrap_or(ctx.theme.text_secondary),
    };
    if legend_scrolls(lg) {
        let place = Placing { area, pad, gap };
        scroll(&look, scene, out, &place, &names, &widths);
        return;
    }
    let row_w = |r: &Vec<usize>| {
        r.iter().map(|i| widths[*i]).sum::<f64>() + gap * (r.len().saturating_sub(1)) as f64
    };
    for (ri, row) in rows.iter().enumerate() {
        let y = r.y + pad + ri as f64 * (row_h + gap);
        let mut x = r.x
            + pad
            + if vertical {
                0.0
            } else {
                (r.w - pad * 2.0 - row_w(row)) / 2.0
            };
        for &i in row {
            item(&look, scene, Point::new(x, y), &names[i]);
            out.legend
                .push((Rect::new(x, y, widths[i], row_h), names[i].0.clone()));
            x += widths[i] + gap;
        }
    }
}

/// Where the legend's option puts it: bottom centre unless it says.
fn where_of(lg: &Value) -> Value {
    let mut opt = json!({"left": "center", "bottom": 15});
    if let (Value::Object(d), Value::Object(o)) = (&mut opt, lg) {
        for k in ["left", "top", "right", "bottom"] {
            if let Some(v) = o.get(k) {
                d.insert(k.to_owned(), v.clone());
            }
        }
        if o.contains_key("right") && !o.contains_key("left") {
            d.remove("left");
        }
        if o.contains_key("top") && !o.contains_key("bottom") {
            d.remove("bottom");
        }
    }
    opt
}

struct Placing {
    area: Rect,
    pad: f64,
    gap: f64,
}

/// ECharts' `pageIconSize` and `pageButtonItemGap`.
const PAGE_ICON: f64 = 15.0;
const PAGE_GAP: f64 = 5.0;

/// A legend of `type: 'scroll'`: its names on one line, a page of them at
/// a time, with arrows and `current/total` at its end. Pages are what
/// fits the legend's `width` (else the chart's) beside the arrows, filled
/// greedily from the first name; the page shown is the one holding
/// `scrollDataIndex`.
fn scroll(
    look: &Look,
    scene: &mut Scene,
    out: &mut Layout,
    place: &Placing,
    names: &[(String, Color, &'static str)],
    widths: &[f64],
) {
    let Look {
        ctx,
        lg,
        row_h,
        size,
        ..
    } = *look;
    let Placing { area, pad, gap } = *place;
    let format = |current: usize, total: usize| {
        text(lg, "pageFormatter")
            .unwrap_or("{current}/{total}")
            .replace("{current}", &current.to_string())
            .replace("{total}", &total.to_string())
    };
    // Room for the widest page text there can be, so pages do not depend on it.
    let n = names.len();
    let text_w = ctx.measure.width(&format(n, n), size, false);
    let controls = PAGE_ICON * 2.0 + PAGE_GAP * 2.0 + text_w;
    let content: f64 = widths.iter().sum::<f64>() + gap * n.saturating_sub(1) as f64;
    let box_w = num(lg, "width")
        .unwrap_or(content + gap + controls + pad * 2.0)
        .min(area.w);
    let room = (box_w - pad * 2.0 - controls - gap).max(0.0);
    let mut starts = vec![0];
    let mut x = 0.0;
    for (i, w) in widths.iter().enumerate() {
        if x > 0.0 && x + w > room {
            starts.push(i);
            x = 0.0;
        }
        x += w + gap;
    }
    let want = ctx
        .legend_scroll
        .or_else(|| num(lg, "scrollDataIndex").map(|v| v.max(0.0) as usize))
        .unwrap_or(0)
        .min(n - 1);
    let current = starts.iter().rposition(|s| *s <= want).unwrap_or(0);
    let mut pages = LegendPages {
        names: names.iter().map(|n| n.0.clone()).collect(),
        text: format(current + 1, starts.len()),
        starts,
        current,
        ..LegendPages::default()
    };
    let r = crate::layout::place(&where_of(lg), area, (box_w, row_h + pad * 2.0));
    let y = r.y + pad;
    let mut x = r.x + pad;
    for i in pages.shown() {
        item(look, scene, Point::new(x, y), &names[i]);
        out.legend
            .push((Rect::new(x, y, widths[i], row_h), names[i].0.clone()));
        x += widths[i] + gap;
    }
    // The arrows and the page text, at the legend's end.
    let cy = y + row_h / 2.0;
    let x0 = r.right() - pad - controls;
    pages.prev = Rect::new(x0, cy - PAGE_ICON / 2.0, PAGE_ICON, PAGE_ICON);
    pages.next = Rect::new(
        r.right() - pad - PAGE_ICON,
        cy - PAGE_ICON / 2.0,
        PAGE_ICON,
        PAGE_ICON,
    );
    let last = pages.starts.len() - 1;
    for (rect, left, on) in [
        (pages.prev, true, current > 0),
        (pages.next, false, current < last),
    ] {
        let c = if on {
            look.text_color
        } else {
            ctx.theme.disabled
        };
        let (l, rt, mid) = (rect.x + 3.0, rect.right() - 3.0, rect.y + rect.h / 2.0);
        let (top, bottom) = (rect.y + 2.0, rect.bottom() - 2.0);
        let mut path = Path::new();
        if left {
            path.move_to(Point::new(rt, top));
            path.line_to(Point::new(l, mid));
            path.line_to(Point::new(rt, bottom));
        } else {
            path.move_to(Point::new(l, top));
            path.line_to(Point::new(rt, mid));
            path.line_to(Point::new(l, bottom));
        }
        path.close();
        scene.fill_path(path, Fill::Solid(c));
    }
    scene.text(Text {
        at: Point::new(x0 + PAGE_ICON + PAGE_GAP + text_w / 2.0, cy),
        text: pages.text.clone(),
        size,
        color: look.text_color,
        align: Align::Center,
        baseline: Baseline::Middle,
        bold: false,
        rotate: 0.0,
    });
    out.legend_pages = Some(pages);
}

/// What drawing a legend's names needs to know.
struct Look<'a> {
    ctx: &'a Ctx<'a>,
    lg: &'a Value,
    iw: f64,
    ih: f64,
    row_h: f64,
    text_gap: f64,
    size: f32,
    text_color: Color,
}

/// One name of a legend: its icon, then its text, from `at` its top left.
fn item(look: &Look, scene: &mut Scene, at: Point, (name, color, icon): &(String, Color, &str)) {
    let Look {
        ctx,
        lg,
        iw,
        ih,
        row_h,
        text_gap,
        size,
        text_color,
    } = *look;
    let x = at.x;
    let on = !ctx.hidden.contains(name);
    let c = if on { *color } else { ctx.theme.disabled };
    let cy = at.y + row_h / 2.0;
    let icon = text(lg, "icon").unwrap_or(icon);
    if icon == "line" {
        let stroke = Stroke {
            color: c,
            width: 2.0,
        };
        scene.line(Point::new(x, cy), Point::new(x + iw, cy), stroke);
        let r = ih / 2.0 * 0.6;
        scene.marks.push(Mark::Path {
            path: Path::circle(Point::new(x + iw / 2.0, cy), r),
            fill: Some(Fill::Solid(ctx.theme.surface)),
            stroke: Some(Stroke {
                color: c,
                width: 2.0,
            }),
        });
    } else if icon == "circle" {
        scene.fill_path(
            Path::circle(Point::new(x + iw / 2.0, cy), ih / 2.0),
            Fill::Solid(c),
        );
    } else {
        scene.rounded(
            Rect::new(x, cy - ih / 2.0, iw, ih),
            if icon == "rect" { 0.0 } else { 3.0 },
            Some(Fill::Solid(c)),
            None,
        );
    }
    scene.text(Text {
        at: Point::new(x + iw + text_gap, cy),
        text: name.clone(),
        size,
        color: if on { text_color } else { ctx.theme.disabled },
        align: Align::Left,
        baseline: Baseline::Middle,
        bold: false,
        rotate: 0.0,
    });
}

/// What a tooltip shows: a header and rows of (colour, name, value).
#[derive(Clone, Debug, PartialEq)]
pub struct TipContent {
    pub header: String,
    pub rows: Vec<(Color, String, String)>,
    /// A border in the item's colour, for an item tooltip.
    pub border: Option<Color>,
    /// Text from a formatter, which replaces header and rows.
    pub text: Option<String>,
}

/// An axis tooltip's snap: the grid, the base value and where its pointer goes.
pub struct AxisSnap<'a> {
    pub grid: &'a GridInfo,
    pub value: f64,
    pub px: f64,
}

/// Where the axis pointer goes for a pointer at `p`. `gaps`: it stops at
/// what has no value too, for a tooltip that says so.
pub fn snap_axis(layout: &Layout, p: Point, gaps: bool) -> Option<AxisSnap<'_>> {
    let grid = layout.grids.iter().find(|g| g.rect.contains(p))?;
    let base = grid.base.as_ref()?;
    let pos = if base.horizontal { p.x } else { p.y };
    let value = match &base.scale {
        Scale::Category { .. } => base.from_px(pos).round(),
        Scale::Value(_) => {
            // The nearest item of any series.
            let mut best: Option<(f64, f64)> = None;
            for t in &grid.tracks {
                for (b, _, at_pt, _) in &t.items {
                    let d = if base.horizontal {
                        (at_pt.x - p.x).abs()
                    } else {
                        (at_pt.y - p.y).abs()
                    };
                    if best.is_none_or(|(bd, _)| d < bd) {
                        best = Some((d, *b));
                    }
                }
                for (b, _) in t.gaps.iter().filter(|_| gaps) {
                    let d = (base.px_of(*b) - pos).abs();
                    if best.is_none_or(|(bd, _)| d < bd) {
                        best = Some((d, *b));
                    }
                }
            }
            best?.1
        }
    };
    Some(AxisSnap {
        grid,
        value,
        px: base.px_of(value),
    })
}

/// `getDataParams`: what a tooltip's function is told of an item. `raw` is
/// `null` where the item has no value, and `series` the index and the name
/// the series has in the legend, which a dataset's header may give it.
fn point(
    ctx: &Ctx,
    (series, series_name): (usize, &str),
    index: usize,
    name: &str,
    raw: Value,
    color: Color,
) -> Value {
    let all = ctx.series();
    let kind = all
        .iter()
        .find(|s| s.index == series)
        .map_or("", |s| s.kind);
    json!({
        "componentType": "series", "componentSubType": kind, "componentIndex": series,
        "seriesType": kind, "seriesIndex": series,
        "seriesName": series_name,
        "name": name, "dataIndex": index, "value": raw, "color": color.css(),
    })
}

/// The axis tooltip's items at `snap`, as its function is told of them:
/// one for each series, those with no value there among them.
fn axis_points(ctx: &Ctx, layout: &Layout, snap: &AxisSnap) -> Vec<Value> {
    let base = snap.grid.base.as_ref().unwrap();
    let here = |b: f64| (b - snap.value).abs() < 1e-9;
    let label = base.label(snap.value);
    let category = matches!(base.scale, Scale::Category { .. });
    let mut out = Vec::new();
    for t in &snap.grid.tracks {
        let drawn = t.items.iter().find(|(b, ..)| here(*b)).map(|i| i.3);
        let gap = || t.gaps.iter().find(|(b, _)| here(*b)).map(|(_, i)| *i);
        let Some(index) = drawn.or_else(gap) else {
            continue;
        };
        let hit = drawn.and_then(|i| layout.hit_of(t.series, i));
        let raw = hit.as_ref().map_or(Value::Null, |h| h.raw.json());
        let name = match &hit {
            Some(h) if !h.name.is_empty() => h.name.as_str(),
            _ if category => label.as_str(),
            _ => "",
        };
        let mut p = point(ctx, (t.series, &t.name), index, name, raw, t.color);
        p["axisValue"] = if category {
            json!(label)
        } else {
            json!(snap.value)
        };
        p["axisValueLabel"] = json!(label);
        out.push(p);
    }
    out
}

/// The tooltip for a pointer at `p`, and the axis pointer under it.
pub fn tooltip(
    ctx: &Ctx,
    scene: &mut Scene,
    layout: &Layout,
    p: Point,
    hit: Option<&Hit>,
) -> Option<String> {
    let tip = list(ctx.option, "tooltip").into_iter().next()?;
    if !flag(tip, "show").unwrap_or(true) {
        return None;
    }
    let trigger = text(tip, "trigger").unwrap_or("item");
    let function = Formatters::is_function(tip, "formatter");
    let content = match trigger {
        "axis" => {
            let snap = snap_axis(layout, p, function)?;
            axis_pointer(ctx, scene, tip, &snap);
            let base = snap.grid.base.as_ref().unwrap();
            let mut rows = Vec::new();
            let mut first_value = String::new();
            for t in &snap.grid.tracks {
                if let Some((_, v, _, _)) =
                    t.items.iter().find(|(b, ..)| (b - snap.value).abs() < 1e-9)
                {
                    if first_value.is_empty() {
                        first_value = v.value_text().into_owned();
                    }
                    let v = v.text().into_owned();
                    rows.push((t.color, t.name.clone(), v));
                }
            }
            let header = base.label(snap.value);
            let text = if function {
                let points = axis_points(ctx, layout, &snap);
                if points.is_empty() {
                    return None;
                }
                let points = vec![Value::Array(points)];
                ctx.formatters.ask(tip, "formatter", points)
            } else {
                text(tip, "formatter").map(|f| {
                    template(
                        f,
                        &Fields {
                            series: rows.first().map_or("", |r| &r.1),
                            name: &header,
                            value: &first_value,
                            percent: "",
                        },
                    )
                })
            };
            // A function has words for a place with no value; the plain
            // readout and a template have none.
            if rows.is_empty() && (text.is_none() || !function) {
                return None;
            }
            TipContent {
                header,
                rows,
                border: None,
                text,
            }
        }
        "none" => return None,
        _ => {
            let h = hit?;
            let value = h.value.text();
            let text = if function {
                let mut told = point(
                    ctx,
                    (h.series, &h.series_name),
                    h.index,
                    &h.name,
                    h.raw.json(),
                    h.color,
                );
                if let Some(p) = h.percent.as_deref().and_then(|p| p.parse::<f64>().ok()) {
                    told["percent"] = json!(p);
                }
                ctx.formatters.ask(tip, "formatter", vec![told])
            } else {
                text(tip, "formatter").map(|f| {
                    template(
                        f,
                        &Fields {
                            series: &h.series_name,
                            name: &h.name,
                            value: &h.value.value_text(),
                            percent: h.percent.as_deref().unwrap_or(""),
                        },
                    )
                })
            };
            let (header, row_name) = if h.series_name.is_empty() {
                (String::new(), h.name.clone())
            } else {
                (h.series_name.to_string(), h.name.clone())
            };
            TipContent {
                header,
                rows: vec![(h.color, row_name, value.into_owned())],
                border: Some(h.color),
                text,
            }
        }
    };
    // A function that answers with no text wants no box there.
    if function && content.text.as_deref() == Some("") {
        return None;
    }
    draw_tip(ctx, scene, tip, &content, p);
    Some(content.plain())
}

impl TipContent {
    /// The tooltip as lines of text, as a screen reader or a test reads it.
    pub fn plain(&self) -> String {
        if let Some(t) = &self.text {
            return t.clone();
        }
        let mut lines: Vec<String> = Vec::new();
        if !self.header.is_empty() {
            lines.push(self.header.clone());
        }
        for (_, name, value) in &self.rows {
            lines.push(if name.is_empty() {
                value.clone()
            } else if value.is_empty() {
                name.clone()
            } else {
                format!("{name} {value}")
            });
        }
        lines.join("\n")
    }
}

fn axis_pointer(ctx: &Ctx, scene: &mut Scene, tip: &Value, snap: &AxisSnap) {
    let base = snap.grid.base.as_ref().unwrap();
    let r = snap.grid.rect;
    let kind = text(tip, "axisPointer.type").unwrap_or("line");
    match kind {
        "shadow" => {
            let band = match base.scale {
                Scale::Category { .. } => (base.end - base.start).abs() * base.scale.band(),
                _ => 10.0,
            };
            let color = crate::option::color(tip, "axisPointer.shadowStyle.color")
                .unwrap_or(ctx.theme.pointer_shadow);
            let rect = if base.horizontal {
                Rect::new(snap.px - band / 2.0, r.y, band, r.h)
            } else {
                Rect::new(r.x, snap.px - band / 2.0, r.w, band)
            };
            scene.rect(rect, Fill::Solid(color));
        }
        "none" => {}
        _ => {
            let color = crate::option::color(tip, "axisPointer.lineStyle.color")
                .unwrap_or(ctx.theme.pointer_line);
            let stroke = Stroke {
                color,
                width: num(tip, "axisPointer.lineStyle.width").unwrap_or(1.0),
            };
            let x = snap.px.floor() + 0.5;
            let (a, b) = if base.horizontal {
                (Point::new(x, r.y), Point::new(x, r.bottom()))
            } else {
                (Point::new(r.x, x), Point::new(r.right(), x))
            };
            let solid = text(tip, "axisPointer.lineStyle.type") == Some("solid");
            if solid {
                scene.line(a, b, stroke)
            } else {
                scene.dashed(&[a, b], stroke, [4.0, 4.0])
            }
        }
    }
}

fn draw_tip(ctx: &Ctx, scene: &mut Scene, tip: &Value, c: &TipContent, p: Point) {
    let size = ctx.font(at(tip, "textStyle"), ctx.theme.sized(14.0));
    let pad = num(tip, "padding").unwrap_or(10.0);
    let line = f64::from(size) * 1.5;
    let marker = 10.0;
    let m = ctx.measure;
    let lines: Vec<String> = c
        .text
        .as_ref()
        .map(|t| {
            t.split("<br/>")
                .flat_map(crate::scene::lines)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let (w, h) = if c.text.is_some() {
        let w = lines
            .iter()
            .map(|l| m.width(l, size, false))
            .fold(0.0, f64::max);
        (w, lines.len() as f64 * line)
    } else {
        let head_w = m.width(&c.header, size, false);
        let row_w = c
            .rows
            .iter()
            .map(|(_, n, v)| {
                marker
                    + 5.0
                    + m.width(n, size, false)
                    + if n.is_empty() { 0.0 } else { 20.0 }
                    + m.width(v, size, true)
            })
            .fold(0.0, f64::max);
        let rows_h = c.rows.len() as f64 * line;
        (
            head_w.max(row_w),
            rows_h + if c.header.is_empty() { 0.0 } else { line },
        )
    };
    let (bw, bh) = (w + pad * 2.0, h + pad * 2.0);
    let (cw, ch) = ctx.size;
    let mut x = p.x + 20.0;
    let mut y = p.y + 20.0;
    if x + bw > cw {
        x = (p.x - 20.0 - bw).max(0.0);
    }
    if y + bh > ch {
        y = (p.y - 20.0 - bh).max(0.0);
    }
    let rect = Rect::new(x, y, bw, bh);
    let bg = crate::option::color(tip, "backgroundColor").unwrap_or(ctx.theme.tooltip_background);
    let border = crate::option::color(tip, "borderColor")
        .or(c.border)
        .unwrap_or(ctx.theme.tooltip_border);
    let text_color =
        crate::option::color(tip, "textStyle.color").unwrap_or(ctx.theme.text_tertiary);
    scene.marks.push(Mark::Shadow {
        rect: Rect::new(x + 1.0, y + 2.0, bw, bh),
        radius: 4.0,
        blur: 10.0,
        color: ctx.theme.shadow,
    });
    scene.rounded(
        rect,
        4.0,
        Some(Fill::Solid(bg)),
        Some(Stroke {
            color: border,
            width: num(tip, "borderWidth").unwrap_or(1.0),
        }),
    );
    let mut cy = y + pad + line / 2.0;
    let t = |s: &str, at: Point, align: Align, bold: bool, color: Color| Text {
        at,
        text: s.to_owned(),
        size,
        color,
        align,
        baseline: Baseline::Middle,
        bold,
        rotate: 0.0,
    };
    if c.text.is_some() {
        for l in &lines {
            scene.text(t(
                l,
                Point::new(x + pad, cy),
                Align::Left,
                false,
                text_color,
            ));
            cy += line;
        }
        return;
    }
    if !c.header.is_empty() {
        scene.text(t(
            &c.header,
            Point::new(x + pad, cy),
            Align::Left,
            false,
            text_color,
        ));
        cy += line;
    }
    for (color, name, value) in &c.rows {
        scene.fill_path(
            Path::circle(Point::new(x + pad + marker / 2.0, cy), marker / 2.0),
            Fill::Solid(*color),
        );
        scene.text(t(
            name,
            Point::new(x + pad + marker + 5.0, cy),
            Align::Left,
            false,
            text_color,
        ));
        scene.text(t(
            value,
            Point::new(x + bw - pad, cy),
            Align::Right,
            true,
            text_color,
        ));
        cy += line;
    }
}
