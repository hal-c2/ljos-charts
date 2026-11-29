//! Tree series, orthogonal layout.
//!
//! Ported from ECharts `src/chart/tree/layoutHelper.ts` (the tidy tree of
//! Reingold and Tilford, with Walker's and Buchheim's linear-time shifts:
//! `firstWalk`, `secondWalk`, `apportion`, `executeShifts`; siblings one
//! unit apart, cousins two), `treeLayout.ts` (the fit to the box per
//! `orient`), `TreeSeries.ts` (the defaults: a 12 % box, left to right,
//! curved edges, empty circles of 7 px, nodes past `initialTreeDepth` 2
//! folded) and `TreeView.ts` (the edges as cubic curves, the labels).
//! The radial layout and folding by click are not ported yet.

use super::{boxed, number, value_of};
use crate::cartesian::draw_symbol;
use crate::color::Color;
use crate::model::{Ctx, Hit, HitShape, Layout, SeriesRef};
use crate::option::{at, color, flag, list, num, text};
use crate::scene::{Align, Baseline, Path, Point, Rect, Scene, Stroke, Text};
use serde_json::{Value, json};

struct T<'a> {
    item: &'a Value,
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

struct Tidy<'a> {
    n: Vec<T<'a>>,
}

impl<'a> Tidy<'a> {
    fn add(
        &mut self,
        item: &'a Value,
        parent: Option<usize>,
        i: usize,
        depth: usize,
        open_depth: f64,
    ) -> usize {
        let id = self.n.len();
        let folded = match item.get("collapsed").and_then(Value::as_bool) {
            Some(c) => c,
            None => depth as f64 > open_depth,
        };
        self.n.push(T {
            item,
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
                let cid = self.add(c, Some(id), k, depth + 1, open_depth);
                self.n[id].children.push(cid);
            }
        }
        id
    }
    fn sep(&self, a: usize, b: usize) -> f64 {
        if self.n[a].parent == self.n[b].parent {
            1.0
        } else {
            2.0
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
    let open_depth = num(opt, "initialTreeDepth").unwrap_or(2.0);
    let open_depth = if open_depth < 0.0 {
        f64::INFINITY
    } else {
        open_depth
    };
    let mut t = Tidy { n: Vec::new() };
    t.add(root_item, None, 0, 1, open_depth);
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
    let b = boxed(
        opt,
        json!({"left": "12%", "top": "12%", "right": "12%", "bottom": "12%"}),
        area,
    );
    let orient = text(opt, "orient").unwrap_or("LR");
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
    let place = |n: &T| -> Point {
        let (u, v) = (along(n), across(n));
        match orient {
            "RL" | "horizontal-reverse" => Point::new(b.x + b.w * (1.0 - u), b.y + b.h * v),
            "TB" | "vertical" => Point::new(b.x + b.w * v, b.y + b.h * u),
            "BT" => Point::new(b.x + b.w * v, b.y + b.h * (1.0 - u)),
            _ => Point::new(b.x + b.w * u, b.y + b.h * v),
        }
    };
    let horizontal = !matches!(orient, "TB" | "vertical" | "BT");
    let grow = ctx.grow();
    let root_at = place(&t.n[0]);
    let pos: Vec<Point> =
        t.n.iter()
            .map(|n| {
                let p = place(n);
                Point::new(
                    root_at.x + (p.x - root_at.x) * grow,
                    root_at.y + (p.y - root_at.y) * grow,
                )
            })
            .collect();
    let edge = Stroke {
        color: color(opt, "lineStyle.color").unwrap_or(ctx.theme.neutral(20)),
        width: num(opt, "lineStyle.width").unwrap_or(1.5),
    };
    let curve = num(opt, "lineStyle.curveness").unwrap_or(0.5);
    let polyline = text(opt, "edgeShape") == Some("polyline");
    for (k, n) in t.n.iter().enumerate() {
        let Some(p) = n.parent else { continue };
        let (a, z) = (pos[p], pos[k]);
        let mut path = Path::new();
        path.move_to(a);
        if polyline {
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
    let size = num(opt, "symbolSize").unwrap_or(7.0);
    let fill =
        color(opt, "itemStyle.color").unwrap_or(Color::parse("lightsteelblue").unwrap_or(s.color));
    let label_size = ctx.font(at(opt, "label"), ctx.theme.font_size);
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
            scene.text(Text {
                at: at_p,
                text: n.name.clone(),
                size: label_size,
                color: color(opt, "label.color").unwrap_or(ctx.theme.text_secondary),
                align,
                baseline,
                bold: false,
                rotate: 0.0,
            });
        }
        out.hits.push(Hit {
            series: s.index,
            index: k,
            shape: HitShape::Circle(p, (size / 2.0).max(6.0)),
            series_name: s.display_name().into(),
            name: n.name.clone(),
            value: value_of(n.item).map(number).unwrap_or_default().into(),
            percent: None,
            color: col,
            raw: n.item.get("value").cloned().unwrap_or(Value::Null).into(),
        });
    }
}
