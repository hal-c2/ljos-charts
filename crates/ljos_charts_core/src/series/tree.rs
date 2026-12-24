//! Tree series, orthogonal and radial.
//!
//! Ported from ECharts `src/chart/tree/layoutHelper.ts` (the tidy tree of
//! Reingold and Tilford, with Walker's and Buchheim's linear-time shifts:
//! `firstWalk`, `secondWalk`, `apportion`, `executeShifts`; siblings one
//! unit apart, cousins two), `treeLayout.ts` (the fit to the box per
//! `orient`), `TreeSeries.ts` (the defaults: a 12 % box, left to right,
//! curved edges, empty circles of 7 px, nodes past `initialTreeDepth` 2
//! folded, `expandAndCollapse`) and `TreeView.ts` (the edges as cubic
//! curves, the labels, the radial labels turned along their ray, a click
//! folding or unfolding a node: `treeAction.ts`'s `treeExpandAndCollapse`).
//! Not ported: the roam, and folded nodes shrinking into their parent
//! (they go at once; unfolded ones grow out of it).

use super::{beside, boxed, number, value_of, widest};
use crate::cartesian::draw_symbol;
use crate::color::Color;
use crate::model::{Action, ActionArea, Ctx, Hit, HitShape, Layout, NodePath, SeriesRef, path_key};
use crate::option::{at, color, flag, list, num, text};
use crate::scene::{Align, Baseline, Path, Point, Rect, Scene, Stroke, Text};
use serde_json::{Value, json};

struct T<'a> {
    item: &'a Value,
    /// Its index among its parent's children at each level.
    path: NodePath,
    name: String,
    parent: Option<usize>,
    children: Vec<usize>,
    /// Folded: its children are not shown.
    folded: bool,
    i: usize,
    depth: usize,
    prelim: f64,
    modifier: f64,
    change: f64,
    shift: f64,
    thread: Option<usize>,
    ancestor: usize,
    /// d3's `A`: the default ancestor while this node's children are walked.
    default_ancestor: Option<usize>,
    x: f64,
}

struct Tidy<'a, 'v> {
    n: Vec<T<'a>>,
    /// Laid out round a circle: cousins are as far apart as their depth
    /// lets them be.
    radial: bool,
    /// The nodes a person folded or unfolded, away from how they start.
    toggled: Option<&'v std::collections::BTreeSet<NodePath>>,
}

impl<'a> Tidy<'a, '_> {
    fn add(
        &mut self,
        item: &'a Value,
        parent: Option<usize>,
        path: NodePath,
        depth: usize,
        open_depth: f64,
    ) -> usize {
        let id = self.n.len();
        let i = path.last().copied().unwrap_or(0);
        let start = match item.get("collapsed").and_then(Value::as_bool) {
            Some(c) => c,
            None => depth as f64 > open_depth,
        };
        let folded = start != self.toggled.is_some_and(|t| t.contains(&path));
        self.n.push(T {
            item,
            path: path.clone(),
            name: text(item, "name").unwrap_or_default().to_owned(),
            parent,
            children: Vec::new(),
            folded,
            i,
            depth,
            prelim: 0.0,
            modifier: 0.0,
            change: 0.0,
            shift: 0.0,
            thread: None,
            ancestor: id,
            default_ancestor: None,
            x: 0.0,
        });
        if !folded {
            for (k, c) in list(item, "children").into_iter().enumerate() {
                let mut child = path.clone();
                child.push(k);
                let cid = self.add(c, Some(id), child, depth + 1, open_depth);
                self.n[id].children.push(cid);
            }
        }
        id
    }
    fn sep(&self, a: usize, b: usize) -> f64 {
        let s = if self.n[a].parent == self.n[b].parent {
            1.0
        } else {
            2.0
        };
        if self.radial {
            s / self.n[a].depth as f64
        } else {
            s
        }
    }
    fn next_left(&self, v: usize) -> Option<usize> {
        self.n[v].children.first().copied().or(self.n[v].thread)
    }
    fn next_right(&self, v: usize) -> Option<usize> {
        self.n[v].children.last().copied().or(self.n[v].thread)
    }
    fn siblings(&self, v: usize) -> &[usize] {
        self.n[v].parent.map_or(&[], |p| &self.n[p].children)
    }
    fn execute_shifts(&mut self, v: usize) {
        let (mut shift, mut change) = (0.0, 0.0);
        for &w in self.n[v].children.clone().iter().rev() {
            self.n[w].prelim += shift;
            self.n[w].modifier += shift;
            change += self.n[w].change;
            shift += self.n[w].shift + change;
        }
    }
    fn move_subtree(&mut self, wl: usize, wr: usize, shift: f64) {
        let change = shift / (self.n[wr].i as f64 - self.n[wl].i as f64);
        self.n[wr].change -= change;
        self.n[wr].shift += shift;
        self.n[wl].change += change;
        self.n[wr].prelim += shift;
        self.n[wr].modifier += shift;
    }
    fn next_ancestor(&self, vil: usize, v: usize, ancestor: usize) -> usize {
        let a = self.n[vil].ancestor;
        if self.n[a].parent == self.n[v].parent {
            a
        } else {
            ancestor
        }
    }
    fn apportion(&mut self, v: usize, w: Option<usize>, mut ancestor: usize) -> usize {
        let Some(w) = w else { return ancestor };
        let (mut vir, mut vor, mut vil) = (v, v, w);
        let mut vol = self.siblings(v)[0];
        let (mut sir, mut sor) = (self.n[vir].modifier, self.n[vor].modifier);
        let (mut sil, mut sol) = (self.n[vil].modifier, self.n[vol].modifier);
        while let (Some(l), Some(r)) = (self.next_right(vil), self.next_left(vir)) {
            vil = l;
            vir = r;
            vol = self.next_left(vol).unwrap_or(vol);
            vor = self.next_right(vor).unwrap_or(vor);
            self.n[vor].ancestor = v;
            let shift = self.n[vil].prelim + sil - self.n[vir].prelim - sir + self.sep(vil, vir);
            if shift > 0.0 {
                let a = self.next_ancestor(vil, v, ancestor);
                self.move_subtree(a, v, shift);
                sir += shift;
                sor += shift;
            }
            sil += self.n[vil].modifier;
            sir += self.n[vir].modifier;
            sol += self.n[vol].modifier;
            sor += self.n[vor].modifier;
        }
        if let Some(l) = self
            .next_right(vil)
            .filter(|_| self.next_right(vor).is_none())
        {
            self.n[vor].thread = Some(l);
            self.n[vor].modifier += sil - sor;
        }
        if let Some(r) = self
            .next_left(vir)
            .filter(|_| self.next_left(vol).is_none())
        {
            self.n[vol].thread = Some(r);
            self.n[vol].modifier += sir - sol;
            ancestor = v;
        }
        ancestor
    }
    fn first_walk(&mut self, v: usize) {
        for c in self.n[v].children.clone() {
            self.first_walk(c);
        }
        let i = self.n[v].i;
        let w = if i > 0 {
            Some(self.siblings(v)[i - 1])
        } else {
            None
        };
        let kids = self.n[v].children.clone();
        if let (Some(&f), Some(&l)) = (kids.first(), kids.last()) {
            self.execute_shifts(v);
            let mid = (self.n[f].prelim + self.n[l].prelim) / 2.0;
            if let Some(w) = w {
                self.n[v].prelim = self.n[w].prelim + self.sep(v, w);
                self.n[v].modifier = self.n[v].prelim - mid;
            } else {
                self.n[v].prelim = mid;
            }
        } else if let Some(w) = w {
            self.n[v].prelim = self.n[w].prelim + self.sep(v, w);
        }
        if let Some(p) = self.n[v].parent {
            let start = self.n[p].default_ancestor.unwrap_or(self.n[p].children[0]);
            let a = self.apportion(v, w, start);
            self.n[p].default_ancestor = Some(a);
        }
    }
    fn second_walk(&mut self, v: usize, parent_mod: f64) {
        self.n[v].x = self.n[v].prelim + parent_mod;
        let m = self.n[v].modifier + parent_mod;
        for c in self.n[v].children.clone() {
            self.second_walk(c, m);
        }
    }
}

pub fn draw(ctx: &Ctx, scene: &mut Scene, out: &mut Layout, area: Rect, s: &SeriesRef) {
    let opt = s.opt;
    let Some(root_item) = list(opt, "data").into_iter().next() else {
        return;
    };
    let foldable = flag(opt, "expandAndCollapse").unwrap_or(true);
    let open_depth = num(opt, "initialTreeDepth").unwrap_or(2.0);
    let open_depth = if !foldable || open_depth < 0.0 {
        f64::INFINITY
    } else {
        open_depth
    };
    let radial = text(opt, "layout") == Some("radial");
    let mut t = Tidy {
        n: Vec::new(),
        radial,
        toggled: ctx.views.get(&s.index).map(|v| &v.toggled),
    };
    t.add(root_item, None, Vec::new(), 1, open_depth);
    t.first_walk(0);
    // The root's own modifier is undone, as treeLayout sets the virtual
    // root's modifier to minus the real root's prelim.
    let shift = -t.n[0].prelim;
    t.second_walk(0, shift);
    let (mut left, mut right) = (0, 0);
    let mut max_depth = 1;
    for (k, n) in t.n.iter().enumerate() {
        if n.x < t.n[left].x {
            left = k;
        }
        if n.x > t.n[right].x {
            right = k;
        }
        max_depth = max_depth.max(n.depth);
    }
    let orient = text(opt, "orient").unwrap_or("LR");
    let symbol_size = num(opt, "symbolSize").unwrap_or(7.0);
    let b = boxed(opt, margins(ctx, opt, &t, max_depth, area), area);
    let delta = if left == right {
        1.0
    } else {
        t.sep(left, right) / 2.0
    };
    let tx = delta - t.n[left].x;
    let breadth_span = t.n[right].x + delta + tx;
    let across = |n: &T| (n.x + tx) / breadth_span.max(1e-9);
    let along = |n: &T| {
        if max_depth > 1 {
            (n.depth - 1) as f64 / (max_depth - 1) as f64
        } else {
            0.0
        }
    };
    let grow = ctx.grow();
    // Radial: an angle round the box's centre and a radius, `rawX` and
    // `rawY` in `treeLayout.ts`.
    let centre = Point::new(b.x + b.w / 2.0, b.y + b.h / 2.0);
    let radius = b.w.min(b.h) / 2.0;
    let raw = |n: &T| (across(n) * std::f64::consts::TAU, along(n) * radius * grow);
    let polar = |(rad, r): (f64, f64)| {
        let a = rad - std::f64::consts::FRAC_PI_2;
        Point::new(centre.x + r * a.cos(), centre.y + r * a.sin())
    };
    let place = |n: &T| -> Point {
        if radial {
            return polar(raw(n));
        }
        let (u, v) = (along(n), across(n));
        match orient {
            "RL" | "horizontal-reverse" => Point::new(b.x + b.w * (1.0 - u), b.y + b.h * v),
            "TB" | "vertical" => Point::new(b.x + b.w * v, b.y + b.h * u),
            "BT" => Point::new(b.x + b.w * v, b.y + b.h * (1.0 - u)),
            _ => Point::new(b.x + b.w * u, b.y + b.h * v),
        }
    };
    let horizontal = !matches!(orient, "TB" | "vertical" | "BT");
    let root_at = place(&t.n[0]);
    let animates = ctx.series_animates(opt, t.n.len());
    // Where each node is drawn: from where it was, or, newly unfolded,
    // from where its parent was. The radial layout tweens its angle and
    // radius, so a node swings round rather than cutting across.
    let mut raws: Vec<(f64, f64)> = Vec::with_capacity(t.n.len());
    let mut pos: Vec<Point> = Vec::with_capacity(t.n.len());
    for n in &t.n {
        let key = path_key(&n.path);
        let parent_key = n.parent.map(|p| path_key(&t.n[p].path));
        let tween = |dim: usize, v: f64| {
            if !animates {
                return v;
            }
            let start = parent_key.and_then(|pk| ctx.shown_before(s.index, pk, dim));
            ctx.tween_value_from(s.index, key, dim, v, start)
        };
        if radial {
            let (rad, r) = raw(n);
            let r2 = (tween(0, rad), tween(1, r));
            raws.push(r2);
            pos.push(polar(r2));
        } else {
            let p = place(n);
            let p = Point::new(
                root_at.x + (p.x - root_at.x) * grow,
                root_at.y + (p.y - root_at.y) * grow,
            );
            pos.push(Point::new(tween(0, p.x), tween(1, p.y)));
        }
    }
    let edge = Stroke {
        color: color(opt, "lineStyle.color").unwrap_or(ctx.theme.neutral(20)),
        width: num(opt, "lineStyle.width").unwrap_or(1.5),
    };
    let curve = num(opt, "lineStyle.curveness").unwrap_or(0.5);
    let polyline = !radial && text(opt, "edgeShape") == Some("polyline");
    for (k, n) in t.n.iter().enumerate() {
        let Some(p) = n.parent else { continue };
        let (a, z) = (pos[p], pos[k]);
        let mut path = Path::new();
        path.move_to(a);
        if radial {
            // `getEdgeShape`: the control points out along each end's ray.
            let ((x1, y1), (x2, y2)) = (raws[p], raws[k]);
            path.cubic_to(
                polar((x1, y1 + (y2 - y1) * curve)),
                polar((x2, y2 + (y1 - y2) * curve)),
                z,
            );
        } else if polyline {
            if horizontal {
                let mx = (a.x + z.x) / 2.0;
                path.line_to(Point::new(mx, a.y));
                path.line_to(Point::new(mx, z.y));
            } else {
                let my = (a.y + z.y) / 2.0;
                path.line_to(Point::new(a.x, my));
                path.line_to(Point::new(z.x, my));
            }
            path.line_to(z);
        } else if horizontal {
            path.cubic_to(
                Point::new(a.x + (z.x - a.x) * curve, a.y),
                Point::new(z.x + (a.x - z.x) * curve, z.y),
                z,
            );
        } else {
            path.cubic_to(
                Point::new(a.x, a.y + (z.y - a.y) * curve),
                Point::new(z.x, z.y + (a.y - z.y) * curve),
                z,
            );
        }
        scene.stroke_path(path, edge);
    }
    let symbol = text(opt, "symbol").unwrap_or("emptyCircle");
    let size = symbol_size;
    let fill =
        color(opt, "itemStyle.color").unwrap_or(Color::parse("lightsteelblue").unwrap_or(s.color));
    let label_size = ctx.font(at(opt, "label"), ctx.theme.font_size);
    let label_rotate = num(opt, "label.rotate").map(f64::to_radians);
    let root_pos = pos[0];
    for (k, n) in t.n.iter().enumerate() {
        let p = pos[k];
        let has_hidden = n.folded && !list(n.item, "children").is_empty();
        let col = crate::option::color(n.item, "itemStyle.color").unwrap_or(fill);
        let hovered = ctx.hover.is_some_and(|(si, ii)| si == s.index && ii == k);
        let sz = if hovered { size * 1.4 } else { size };
        // A folded node with children is filled, an open one empty.
        let surface = if has_hidden { col } else { ctx.theme.surface };
        draw_symbol(scene, symbol, p, sz, col, surface);
        if flag(opt, "label.show").unwrap_or(true) && !n.name.is_empty() {
            let leaf = n.children.is_empty();
            let before = !leaf;
            let gap = sz / 2.0 + 5.0;
            let (at_p, align, baseline, rotate) = if radial {
                radial_label(&t, k, &pos, root_pos, gap, label_rotate)
            } else {
                let (at_p, align, baseline) = match (orient, before) {
                    ("RL" | "horizontal-reverse", true) => {
                        (Point::new(p.x + gap, p.y), Align::Left, Baseline::Middle)
                    }
                    ("RL" | "horizontal-reverse", false) => {
                        (Point::new(p.x - gap, p.y), Align::Right, Baseline::Middle)
                    }
                    ("TB" | "vertical", true) | ("BT", false) => {
                        (Point::new(p.x, p.y - gap), Align::Center, Baseline::Bottom)
                    }
                    ("TB" | "vertical", false) | ("BT", true) => {
                        (Point::new(p.x, p.y + gap), Align::Center, Baseline::Top)
                    }
                    (_, true) => (Point::new(p.x - gap, p.y), Align::Right, Baseline::Middle),
                    (_, false) => (Point::new(p.x + gap, p.y), Align::Left, Baseline::Middle),
                };
                (at_p, align, baseline, 0.0)
            };
            scene.text(Text {
                at: at_p,
                text: n.name.clone(),
                size: label_size,
                color: color(opt, "label.color").unwrap_or(ctx.theme.text_secondary),
                align,
                baseline,
                bold: false,
                rotate,
            });
        }
        let shape = HitShape::Circle(p, (size / 2.0).max(6.0));
        if foldable && !list(n.item, "children").is_empty() {
            out.actions.push(ActionArea {
                series: s.index,
                shape: shape.clone(),
                action: Action::Toggle(n.path.clone()),
                label: None,
            });
        }
        out.hits.push(Hit {
            series: s.index,
            index: k,
            shape,
            series_name: s.display_name().into(),
            name: n.name.clone(),
            value: value_of(n.item).map(number).unwrap_or_default().into(),
            percent: None,
            color: col,
            raw: n.item.get("value").cloned().unwrap_or(Value::Null).into(),
        });
    }
}

/// ECharts' margins of 12 %, with room for the labels past the root and past
/// the deepest leaves, on whichever sides `orient` puts them; a radial
/// tree's leaves are on every side.
fn margins(ctx: &Ctx, opt: &Value, t: &Tidy, max_depth: usize, area: Rect) -> Value {
    let (w, h) = (area.w * 0.12, area.h * 0.12);
    let mut m = [w, h, w, h];
    if flag(opt, "label.show").unwrap_or(true) {
        let label = at(opt, "label");
        let gap = num(opt, "symbolSize").unwrap_or(7.0) / 2.0 + 5.0;
        let line = (
            f64::from(ctx.font(label, ctx.theme.font_size.min(12.0))),
            f64::from(ctx.font(label, ctx.theme.font_size)),
        );
        let leaves =
            t.n.iter()
                .filter(|n| n.depth == max_depth && n.children.is_empty());
        let leaves = widest(ctx, label, leaves.map(|n| n.name.as_str()));
        let root = t.n.iter().take(1).filter(|n| !n.children.is_empty());
        let root = widest(ctx, label, root.map(|n| n.name.as_str()));
        let more = |margin: f64, (plain, now): (f64, f64), len: f64| {
            beside(margin, plain + gap, now + gap, len)
        };
        m = if text(opt, "layout") == Some("radial") {
            let (x, y) = (more(w, leaves, area.w), more(h, leaves, area.h));
            [x, y, x, y]
        } else {
            match text(opt, "orient").unwrap_or("LR") {
                "RL" | "horizontal-reverse" => {
                    [more(w, leaves, area.w), h, more(w, root, area.w), h]
                }
                "TB" | "vertical" | "BT" => {
                    let y = more(h, line, area.h);
                    [w, y, w, y]
                }
                _ => [more(w, root, area.w), h, more(w, leaves, area.w), h],
            }
        };
    }
    json!({"left": m[0], "top": m[1], "right": m[2], "bottom": m[3]})
}

/// Where a radial tree's label goes, as `TreeView.ts` turns it: along the
/// node's ray from the root, outward for a leaf or a folded node and inward
/// for an open one, upright on the left half. The root's, when open, is
/// turned towards the middle of its children.
fn radial_label(
    t: &Tidy,
    k: usize,
    pos: &[Point],
    root: Point,
    gap: f64,
    rotate: Option<f64>,
) -> (Point, Align, Baseline, f64) {
    use std::f64::consts::{PI, TAU};
    let n = &t.n[k];
    let p = pos[k];
    let norm = |r: f64| if r < 0.0 { r + TAU } else { r };
    let (rad, left) = match (n.children.first(), n.children.last()) {
        (Some(&f), Some(&l)) if k == 0 => {
            let c = Point::new((pos[f].x + pos[l].x) / 2.0, (pos[f].y + pos[l].y) / 2.0);
            let rad = norm((c.y - root.y).atan2(c.x - root.x));
            let left = c.x < root.x;
            (if left { rad - PI } else { rad }, left)
        }
        _ => {
            let rad = norm((p.y - root.y).atan2(p.x - root.x));
            if n.children.is_empty() {
                let left = p.x < root.x;
                (if left { rad - PI } else { rad }, left)
            } else {
                let left = p.x > root.x;
                (if left { rad } else { rad - PI }, left)
            }
        }
    };
    let rad = rotate.map_or(rad, |r| -r);
    let (dx, dy) = (rad.cos() * gap, rad.sin() * gap);
    if left {
        (
            Point::new(p.x - dx, p.y - dy),
            Align::Right,
            Baseline::Middle,
            rad,
        )
    } else {
        (
            Point::new(p.x + dx, p.y + dy),
            Align::Left,
            Baseline::Middle,
            rad,
        )
    }
}
