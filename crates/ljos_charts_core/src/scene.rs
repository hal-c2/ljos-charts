//! What a chart draws: rectangles, paths and text, in the chart's own pixels.
//!
//! This takes the place of ZRender's element tree (`src/graphic/*.ts`):
//! one flat list of marks in paint order, which a backend replays into
//! whatever it draws with. Clipping and dashes are already done here, as
//! geometry, so a backend needs neither.

use crate::color::Color;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
    pub fn lerp(self, to: Point, t: f64) -> Point {
        Point::new(self.x + (to.x - self.x) * t, self.y + (to.y - self.y) * t)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub const fn new(x: f64, y: f64, w: f64, h: f64) -> Self {
        Self { x, y, w, h }
    }
    pub fn right(&self) -> f64 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f64 {
        self.y + self.h
    }
    pub fn contains(&self, p: Point) -> bool {
        p.x >= self.x && p.x <= self.right() && p.y >= self.y && p.y <= self.bottom()
    }
    /// The same rectangle with a positive width and height.
    pub fn normalized(self) -> Rect {
        let (x, w) = if self.w < 0.0 {
            (self.x + self.w, -self.w)
        } else {
            (self.x, self.w)
        };
        let (y, h) = if self.h < 0.0 {
            (self.y + self.h, -self.h)
        } else {
            (self.y, self.h)
        };
        Rect { x, y, w, h }
    }
    pub fn intersect(&self, o: &Rect) -> Option<Rect> {
        let x0 = self.x.max(o.x);
        let y0 = self.y.max(o.y);
        let x1 = self.right().min(o.right());
        let y1 = self.bottom().min(o.bottom());
        (x1 > x0 && y1 > y0).then(|| Rect::new(x0, y0, x1 - x0, y1 - y0))
    }
    /// The smallest rectangle holding both.
    pub fn union(&self, o: &Rect) -> Rect {
        let (x0, y0) = (self.x.min(o.x), self.y.min(o.y));
        let (x1, y1) = (self.right().max(o.right()), self.bottom().max(o.bottom()));
        Rect::new(x0, y0, x1 - x0, y1 - y0)
    }

    /// The part of this inside `o`, edges included: a rectangle of no width
    /// or height on `o` is kept, where [`Rect::intersect`] drops it.
    pub fn within(&self, o: &Rect) -> Option<Rect> {
        let (x0, y0) = (self.x.max(o.x), self.y.max(o.y));
        let (x1, y1) = (self.right().min(o.right()), self.bottom().min(o.bottom()));
        (x0 <= x1 && y0 <= y1).then(|| Rect::new(x0, y0, x1 - x0, y1 - y0))
    }

    pub fn inset(&self, d: f64) -> Rect {
        Rect::new(
            self.x + d,
            self.y + d,
            (self.w - 2.0 * d).max(0.0),
            (self.h - 2.0 * d).max(0.0),
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seg {
    Move(Point),
    Line(Point),
    Quad(Point, Point),
    Cubic(Point, Point, Point),
    Close,
}

/// A path, as SVG and canvas write one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Path {
    pub segs: Vec<Seg>,
}

impl Path {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn move_to(&mut self, p: Point) {
        self.segs.push(Seg::Move(p));
    }
    pub fn line_to(&mut self, p: Point) {
        self.segs.push(Seg::Line(p));
    }
    pub fn cubic_to(&mut self, a: Point, b: Point, p: Point) {
        self.segs.push(Seg::Cubic(a, b, p));
    }
    pub fn close(&mut self) {
        self.segs.push(Seg::Close);
    }
    /// Where its pieces start and end.
    #[cfg(test)]
    pub(crate) fn points(&self) -> Vec<Point> {
        self.segs
            .iter()
            .filter_map(|s| match s {
                Seg::Move(p) | Seg::Line(p) | Seg::Quad(_, p) | Seg::Cubic(_, _, p) => Some(*p),
                Seg::Close => None,
            })
            .collect()
    }
    pub fn polyline(points: &[Point]) -> Self {
        let mut p = Path::new();
        for (i, pt) in points.iter().enumerate() {
            if i == 0 {
                p.move_to(*pt)
            } else {
                p.line_to(*pt)
            }
        }
        p
    }
    /// A box with a radius for each corner, from the top left round (zrender
    /// `src/graphic/helper/roundRect.ts`): two that do not fit on a side
    /// share it as they are to each other.
    pub fn round_rect(r: Rect, radii: [f64; 4]) -> Self {
        use std::f64::consts::{FRAC_PI_2, PI, TAU};
        let [mut tl, mut tr, mut br, mut bl] = radii.map(|v| v.max(0.0));
        let fit = |a: &mut f64, b: &mut f64, side: f64| {
            let sum = *a + *b;
            if sum > side {
                *a *= side / sum;
                *b *= side / sum;
            }
        };
        fit(&mut tl, &mut tr, r.w);
        fit(&mut br, &mut bl, r.w);
        fit(&mut tr, &mut br, r.h);
        fit(&mut tl, &mut bl, r.h);
        let mut p = Path::new();
        let at = |x: f64, y: f64| Point::new(x, y);
        p.arc(at(r.x + tl, r.y + tl), tl, PI, PI + FRAC_PI_2, true);
        p.arc(at(r.right() - tr, r.y + tr), tr, -FRAC_PI_2, 0.0, false);
        p.arc(
            at(r.right() - br, r.bottom() - br),
            br,
            0.0,
            FRAC_PI_2,
            false,
        );
        p.arc(
            at(r.x + bl, r.bottom() - bl),
            bl,
            FRAC_PI_2,
            TAU / 2.0,
            false,
        );
        p.close();
        p
    }
    pub fn rect(r: Rect) -> Self {
        let mut p = Path::new();
        p.move_to(Point::new(r.x, r.y));
        p.line_to(Point::new(r.right(), r.y));
        p.line_to(Point::new(r.right(), r.bottom()));
        p.line_to(Point::new(r.x, r.bottom()));
        p.close();
        p
    }
    /// A circular arc from `a0` to `a1` (radians, clockwise on screen when
    /// `a1 > a0`), as cubic pieces of at most a quarter turn. The path must
    /// already be at the arc's start, or `start` says to move there.
    pub fn arc(&mut self, c: Point, r: f64, a0: f64, a1: f64, start: bool) {
        let at = |a: f64| Point::new(c.x + r * a.cos(), c.y + r * a.sin());
        if start {
            self.move_to(at(a0));
        } else {
            self.line_to(at(a0));
        }
        let sweep = a1 - a0;
        if sweep == 0.0 || r <= 0.0 {
            return;
        }
        let n = (sweep.abs() / std::f64::consts::FRAC_PI_2).ceil().max(1.0) as usize;
        let step = sweep / n as f64;
        let k = 4.0 / 3.0 * (step / 4.0).tan();
        for i in 0..n {
            let s = a0 + step * i as f64;
            let e = s + step;
            let (p0, p3) = (at(s), at(e));
            let c1 = Point::new(p0.x - k * r * s.sin(), p0.y + k * r * s.cos());
            let c2 = Point::new(p3.x + k * r * e.sin(), p3.y - k * r * e.cos());
            self.cubic_to(c1, c2, p3);
        }
    }
    pub fn circle(c: Point, r: f64) -> Self {
        let mut p = Path::new();
        p.arc(c, r, 0.0, std::f64::consts::TAU, true);
        p.close();
        p
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stop {
    pub offset: f32,
    pub color: Color,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Fill {
    Solid(Color),
    /// From `start` to `end`, in the chart's pixels.
    Linear {
        start: Point,
        end: Point,
        stops: Vec<Stop>,
    },
    Radial {
        center: Point,
        radius: f64,
        stops: Vec<Stop>,
    },
}

impl Fill {
    pub fn faded(&self, opacity: f32) -> Fill {
        match self {
            Fill::Solid(c) => Fill::Solid(c.faded(opacity)),
            Fill::Linear { start, end, stops } => Fill::Linear {
                start: *start,
                end: *end,
                stops: stops
                    .iter()
                    .map(|s| Stop {
                        offset: s.offset,
                        color: s.color.faded(opacity),
                    })
                    .collect(),
            },
            Fill::Radial {
                center,
                radius,
                stops,
            } => Fill::Radial {
                center: *center,
                radius: *radius,
                stops: stops
                    .iter()
                    .map(|s| Stop {
                        offset: s.offset,
                        color: s.color.faded(opacity),
                    })
                    .collect(),
            },
        }
    }
    /// The colour a legend swatch or tooltip marker shows for this fill.
    pub fn representative(&self) -> Color {
        match self {
            Fill::Solid(c) => *c,
            Fill::Linear { stops, .. } | Fill::Radial { stops, .. } => {
                stops.first().map_or(Color::BLACK, |s| s.color)
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stroke {
    pub color: Color,
    pub width: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Baseline {
    Top,
    Middle,
    Bottom,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Text {
    pub at: Point,
    pub text: String,
    pub size: f32,
    pub color: Color,
    pub align: Align,
    pub baseline: Baseline,
    pub bold: bool,
    /// Radians about `at`, clockwise.
    pub rotate: f64,
}

impl Text {
    /// Whether the scene draws it: text that is empty or wholly transparent
    /// paints nothing, so it takes no room either.
    pub fn drawn(&self) -> bool {
        !self.text.is_empty() && self.color.a > 0.0
    }
}

/// A mandatory line break (UAX #14's BK, CR, LF and NL): each ends a line,
/// and a carriage return with a line feed after it ends one.
fn is_break(c: char) -> bool {
    matches!(
        c,
        '\n' | '\r' | '\u{0B}' | '\u{0C}' | '\u{85}' | '\u{2028}' | '\u{2029}'
    )
}

/// The lines of a text, split where a backend breaks them.
pub fn lines(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut chars = text.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if !is_break(c) {
            continue;
        }
        out.push(&text[start..i]);
        start = i + c.len_utf8();
        if c == '\r' && chars.peek().is_some_and(|&(_, n)| n == '\n') {
            chars.next();
            start += 1;
        }
    }
    out.push(&text[start..]);
    out
}

/// The text with every line break a line feed, so every backend, and
/// every measure in the core, ends its lines in the same places.
pub fn line_feeds(text: &str) -> std::borrow::Cow<'_, str> {
    if text.contains(|c| c != '\n' && is_break(c)) {
        std::borrow::Cow::Owned(lines(text).join("\n"))
    } else {
        std::borrow::Cow::Borrowed(text)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Mark {
    Rect {
        rect: Rect,
        radius: f64,
        fill: Option<Fill>,
        stroke: Option<Stroke>,
    },
    Path {
        path: Path,
        fill: Option<Fill>,
        stroke: Option<Stroke>,
    },
    Text(Text),
    /// A soft shadow under a box, as a tooltip casts.
    Shadow {
        rect: Rect,
        radius: f64,
        blur: f64,
        color: Color,
    },
}

impl Mark {
    fn fade(&mut self, opacity: f32) {
        match self {
            Mark::Rect { fill, stroke, .. } | Mark::Path { fill, stroke, .. } => {
                if let Some(f) = fill {
                    *f = f.faded(opacity);
                }
                if let Some(s) = stroke {
                    s.color = s.color.faded(opacity);
                }
            }
            Mark::Text(t) => t.color = t.color.faded(opacity),
            Mark::Shadow { color, .. } => *color = color.faded(opacity),
        }
    }
}

/// Everything one chart draws, back to front.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene {
    pub marks: Vec<Mark>,
}

impl Scene {
    /// Everything from mark `from` on faded by `opacity`.
    pub fn fade_from(&mut self, from: usize, opacity: f32) {
        if opacity >= 1.0 {
            return;
        }
        for m in &mut self.marks[from..] {
            m.fade(opacity);
        }
    }
    pub fn len(&self) -> usize {
        self.marks.len()
    }
    pub fn is_empty(&self) -> bool {
        self.marks.is_empty()
    }
    pub fn rounded(&mut self, rect: Rect, radius: f64, fill: Option<Fill>, stroke: Option<Stroke>) {
        self.marks.push(Mark::Rect {
            rect: rect.normalized(),
            radius,
            fill,
            stroke,
        });
    }
    pub fn rect(&mut self, rect: Rect, fill: Fill) {
        self.marks.push(Mark::Rect {
            rect: rect.normalized(),
            radius: 0.0,
            fill: Some(fill),
            stroke: None,
        });
    }
    pub fn stroke_path(&mut self, path: Path, stroke: Stroke) {
        if !path.segs.is_empty() && stroke.width > 0.0 && stroke.color.a > 0.0 {
            self.marks.push(Mark::Path {
                path,
                fill: None,
                stroke: Some(stroke),
            });
        }
    }
    pub fn fill_path(&mut self, path: Path, fill: Fill) {
        if !path.segs.is_empty() {
            self.marks.push(Mark::Path {
                path,
                fill: Some(fill),
                stroke: None,
            });
        }
    }
    pub fn line(&mut self, a: Point, b: Point, stroke: Stroke) {
        self.stroke_path(Path::polyline(&[a, b]), stroke);
    }
    /// A dashed line through `points`, made of its dashes: `dash[0]` drawn,
    /// `dash[1]` left out, on around the corners.
    pub fn dashed(&mut self, points: &[Point], stroke: Stroke, dash: [f64; 2]) {
        let mut path = Path::new();
        if dash[0] + dash[1] <= 0.0 {
            return;
        }
        let (mut drawing, mut left) = (true, dash[0]);
        let mut down = false;
        for w in points.windows(2) {
            let len = (w[1].x - w[0].x).hypot(w[1].y - w[0].y);
            let mut d = 0.0;
            while d < len {
                let e = (d + left).min(len);
                if drawing {
                    if !down {
                        path.move_to(w[0].lerp(w[1], d / len));
                        down = true;
                    }
                    path.line_to(w[0].lerp(w[1], e / len));
                }
                if d + left <= len {
                    drawing = !drawing;
                    left = dash[usize::from(!drawing)];
                    down = false;
                } else {
                    left -= len - d;
                }
                d = e;
            }
        }
        if !path.segs.is_empty() {
            self.stroke_path(path, stroke);
        }
    }
    pub fn text(&mut self, mut text: Text) {
        if text.drawn() {
            if let std::borrow::Cow::Owned(feeds) = line_feeds(&text.text) {
                text.text = feeds;
            }
            self.marks.push(Mark::Text(text));
        }
    }
}

/// The size of text, as the backend lays it out.
pub trait Measure {
    fn width(&self, text: &str, size: f32, bold: bool) -> f64;

    /// How far apart the lines of a label are, and so how tall each line of
    /// one counts. The font size unless the backend knows its fonts' own.
    fn line_height(&self, size: f32, bold: bool) -> f64 {
        let _ = bold;
        f64::from(size)
    }

    /// Whether the backend draws this text turned. One that cannot (a page's
    /// own text on the web, or a glyph with no outline to turn) draws it
    /// upright, so the core lays such a label out upright from the start.
    fn turns(&self, text: &str, size: f32, bold: bool) -> bool {
        let _ = (text, size, bold);
        true
    }
}

/// An estimate for tests and for laying out before a font is known.
pub struct Estimate;

impl Measure for Estimate {
    fn width(&self, text: &str, size: f32, bold: bool) -> f64 {
        let k = if bold { 0.62 } else { 0.56 };
        text.chars().count() as f64 * f64::from(size) * k
    }
}

/// `points` kept inside `clip` horizontally from its left edge to `x_end`,
/// with the crossing point added: the line a reveal has drawn so far.
pub fn clip_polyline_x(points: &[Point], x_end: f64) -> Vec<Point> {
    let mut out = Vec::with_capacity(points.len());
    for (i, p) in points.iter().enumerate() {
        if p.x <= x_end {
            out.push(*p);
        } else {
            if i > 0 {
                let prev = points[i - 1];
                if prev.x < x_end && p.x != prev.x {
                    let t = (x_end - prev.x) / (p.x - prev.x);
                    out.push(prev.lerp(*p, t));
                }
            }
            break;
        }
    }
    out
}

/// Liang–Barsky: the part of segment `a`–`b` inside `r`.
pub fn clip_segment(a: Point, b: Point, r: &Rect) -> Option<(Point, Point)> {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let mut t0: f64 = 0.0;
    let mut t1: f64 = 1.0;
    for (p, q) in [
        (-dx, a.x - r.x),
        (dx, r.right() - a.x),
        (-dy, a.y - r.y),
        (dy, r.bottom() - a.y),
    ] {
        if p == 0.0 {
            if q < 0.0 {
                return None;
            }
        } else {
            let t = q / p;
            if p < 0.0 {
                t0 = t0.max(t);
            } else {
                t1 = t1.min(t);
            }
        }
    }
    (t0 <= t1).then(|| (a.lerp(b, t0), a.lerp(b, t1)))
}

/// A polyline cut to `r`: the runs of it that are inside, each its own list.
pub fn clip_polyline(points: &[Point], r: &Rect) -> Vec<Vec<Point>> {
    let mut runs: Vec<Vec<Point>> = Vec::new();
    let mut cur: Vec<Point> = Vec::new();
    for w in points.windows(2) {
        match clip_segment(w[0], w[1], r) {
            Some((a, b)) => {
                if cur.last() != Some(&a) {
                    if cur.len() > 1 {
                        runs.push(std::mem::take(&mut cur));
                    }
                    cur.clear();
                    cur.push(a);
                }
                cur.push(b);
                if b != w[1] {
                    runs.push(std::mem::take(&mut cur));
                }
            }
            None => {
                if cur.len() > 1 {
                    runs.push(std::mem::take(&mut cur));
                }
                cur.clear();
            }
        }
    }
    if cur.len() > 1 {
        runs.push(cur);
    }
    if points.len() == 1 && r.contains(points[0]) {
        runs.push(points.to_vec());
    }
    runs
}

/// Sutherland–Hodgman: a polygon cut to `r`.
pub fn clip_polygon(points: &[Point], r: &Rect) -> Vec<Point> {
    let mut out = points.to_vec();
    type Inside = fn(Point, &Rect) -> bool;
    type Cross = fn(Point, Point, &Rect) -> Point;
    let edges: [(Inside, Cross); 4] = [
        (
            |p, r| p.x >= r.x,
            |a, b, r| a.lerp(b, (r.x - a.x) / (b.x - a.x)),
        ),
        (
            |p, r| p.x <= r.right(),
            |a, b, r| a.lerp(b, (r.right() - a.x) / (b.x - a.x)),
        ),
        (
            |p, r| p.y >= r.y,
            |a, b, r| a.lerp(b, (r.y - a.y) / (b.y - a.y)),
        ),
        (
            |p, r| p.y <= r.bottom(),
            |a, b, r| a.lerp(b, (r.bottom() - a.y) / (b.y - a.y)),
        ),
    ];
    for (inside, cross) in edges {
        let input = std::mem::take(&mut out);
        if input.is_empty() {
            break;
        }
        for i in 0..input.len() {
            let cur = input[i];
            let prev = input[(i + input.len() - 1) % input.len()];
            match (inside(cur, r), inside(prev, r)) {
                (true, true) => out.push(cur),
                (true, false) => {
                    out.push(cross(prev, cur, r));
                    out.push(cur);
                }
                (false, true) => out.push(cross(prev, cur, r)),
                (false, false) => {}
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_leaving_the_grid_is_cut_at_its_edge() {
        let r = Rect::new(0.0, 0.0, 10.0, 10.0);
        let runs = clip_polyline(
            &[
                Point::new(5.0, 5.0),
                Point::new(15.0, 5.0),
                Point::new(15.0, 8.0),
                Point::new(5.0, 8.0),
            ],
            &r,
        );
        assert_eq!(runs.len(), 2);
        assert_eq!(runs[0], vec![Point::new(5.0, 5.0), Point::new(10.0, 5.0)]);
        assert_eq!(runs[1], vec![Point::new(10.0, 8.0), Point::new(5.0, 8.0)]);
    }

    #[test]
    fn a_polygon_is_cut_to_the_grid() {
        let r = Rect::new(0.0, 0.0, 10.0, 10.0);
        let p = clip_polygon(
            &[
                Point::new(-5.0, 2.0),
                Point::new(5.0, 2.0),
                Point::new(5.0, 8.0),
                Point::new(-5.0, 8.0),
            ],
            &r,
        );
        assert!(p.iter().all(|q| q.x >= 0.0));
        assert_eq!(p.len(), 4);
    }

    #[test]
    fn a_reveal_cuts_the_line_where_it_has_got_to() {
        let p = clip_polyline_x(&[Point::new(0.0, 0.0), Point::new(10.0, 10.0)], 5.0);
        assert_eq!(p, vec![Point::new(0.0, 0.0), Point::new(5.0, 5.0)]);
    }

    #[test]
    fn a_line_ends_at_every_mandatory_break() {
        assert_eq!(
            lines("a\r\nb\rc\nd\u{2028}e\u{85}f"),
            ["a", "b", "c", "d", "e", "f"]
        );
        assert_eq!(lines("a\r\n"), ["a", ""]);
        assert_eq!(lines("\r\r\n"), ["", "", ""]);
        assert_eq!(lines("one"), ["one"]);
    }

    #[test]
    fn line_feeds_end_the_same_lines() {
        assert_eq!(line_feeds("a\r\nb\rc"), "a\nb\nc");
        assert!(matches!(
            line_feeds("a\nb"),
            std::borrow::Cow::Borrowed("a\nb")
        ));
    }

    #[test]
    fn dashes_go_on_round_a_corner() {
        let stroke = Stroke {
            color: Color::BLACK,
            width: 1.0,
        };
        let corner = [
            Point::new(0.0, 0.0),
            Point::new(6.0, 0.0),
            Point::new(6.0, 10.0),
        ];
        let mut scene = Scene::default();
        scene.dashed(&corner, stroke, [4.0, 1.0]);
        let Mark::Path { path, .. } = &scene.marks[0] else {
            panic!("{:?}", scene.marks[0]);
        };
        // 4 drawn, 1 left out, and the next one bends at the corner.
        assert_eq!(
            path.points(),
            [
                Point::new(0.0, 0.0),
                Point::new(4.0, 0.0),
                Point::new(5.0, 0.0),
                Point::new(6.0, 0.0),
                Point::new(6.0, 3.0),
                Point::new(6.0, 4.0),
                Point::new(6.0, 8.0),
                Point::new(6.0, 9.0),
                Point::new(6.0, 10.0),
            ]
        );
        scene.dashed(&corner, stroke, [0.0, 0.0]);
        scene.dashed(&corner[..1], stroke, [4.0, 1.0]);
        assert_eq!(scene.marks.len(), 1, "nothing to draw is not drawn");
    }
}
