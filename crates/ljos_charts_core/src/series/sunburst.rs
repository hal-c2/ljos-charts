//! Sunburst series.
//!
//! Ported from ECharts `src/chart/sunburst/sunburstLayout.ts` (one ring per
//! depth between `radius[0]` and `radius[1]`, each node's angle its share
//! of the root's value, children from their parent's start angle),
//! `SunburstSeries.ts` (the defaults: centre 50 %, radius 0–75 %, from 90°
//! clockwise, descending, white borders, radial labels inside),
//! `sunburstVisual.ts` (the first ring from the palette, the rings below
//! lightened from it as they go deeper) and `SunburstView.ts`: a click on a
//! node makes it the view's root (`nodeClick`), a ring of its own around a
//! piece in the middle that goes back up.

use super::{Node, formatted, item_color, number, polar, root};
use crate::color::Color;
use crate::model::{Action, ActionArea, Ctx, Hit, HitShape, Layout, NodePath, SeriesRef, path_key};
use crate::option::{at, color, flag, num, text};
use crate::pie::sector;
use crate::scene::{Align, Baseline, Fill, Path, Point, Rect, Scene, Stroke, Text};
use serde_json::Value;
use std::f64::consts::{PI, TAU};

struct Ring<'s> {
    ctx: &'s Ctx<'s>,
    s: &'s SeriesRef<'s>,
    c: Point,
    r0: f64,
    per_level: f64,
    unit: f64,
    clockwise: bool,
    height: usize,
    serial: usize,
    /// The depth the innermost ring is for.
    top: usize,
    /// The view's root, and the way down to the node being drawn.
    view: &'s NodePath,
    path: NodePath,
    /// The colour the series has of its own.
    color: Option<Color>,
    clicks: bool,
    animates: bool,
}

impl Ring<'_> {
    #[allow(clippy::too_many_arguments)]
    fn walk(
        &mut self,
        scene: &mut Scene,
        out: &mut Layout,
        nodes: &[Node],
        start: f64,
        depth: usize,
        base: Option<Color>,
        under: bool,
    ) {
        let ctx = self.ctx;
        let mut a = start;
        for (i, child) in nodes.iter().enumerate() {
            self.path.push(child.at);
            let sweep = child.value.max(0.0) * self.unit;
            let (a0, a1) = if self.clockwise {
                (a, a + sweep)
            } else {
                (a - sweep, a)
            };
            if self.clockwise {
                a += sweep;
            } else {
                a -= sweep;
            }
            let index = self.serial;
            self.serial += 1;
            let ri = self.r0 + self.per_level * (depth - self.top) as f64;
            let ro = ri + self.per_level;
            let first = base.unwrap_or_else(|| ctx.theme.series_color(i));
            // Of the whole tree's height, whichever part of it is shown.
            let lift = (depth - 1) as f32 / self.height as f32 * 0.5;
            // The series' own colour is every ring's, without the lift.
            let fallback = self.color.unwrap_or_else(|| first.lerp(Color::WHITE, lift));
            let col = item_color(child.item, fallback);
            let hovered = ctx
                .hover
                .is_some_and(|(si, ii)| si == self.s.index && ii == index);
            // Items are numbered from each node on through all below it.
            let over = |h: usize| index <= h && h < index + child.count();
            let blurred = ctx.blur_item(self.s, |focus, h| {
                h == index
                    || (matches!(focus, "descendant" | "relative") && under)
                    || (matches!(focus, "ancestor" | "relative") && over(h))
            }) < 1.0;
            let mark = scene.len();
            let below = a0.min(a1) + if self.clockwise { 0.0 } else { sweep };
            let (a0, a1, ri, ro) = if self.animates {
                let key = path_key(&self.path);
                let moved = |dim, v| ctx.tween_value(self.s.index, key, dim, v);
                (moved(0, a0), moved(1, a1), moved(2, ri), moved(3, ro))
            } else {
                (a0, a1, ri, ro)
            };
            if sweep > 0.0 {
                // The view's own root has nowhere to go.
                if self.clicks && self.path != *self.view {
                    out.actions.push(ActionArea {
                        series: self.s.index,
                        shape: HitShape::Sector {
                            c: self.c,
                            r0: ri,
                            r1: ro,
                            a0,
                            a1,
                        },
                        action: Action::RootToNode(self.path.clone()),
                        label: None,
                    });
                }
                let path = sector(
                    self.c,
                    ri,
                    if hovered { ro + 4.0 } else { ro },
                    a0,
                    a1,
                    [0.0; 4],
                );
                scene.fill_path(path.clone(), Fill::Solid(col));
                self.border(scene, path);
                // The series' own `blur`: 0.2 for a ring's piece, 0.1 for
                // its label.
                if blurred {
                    scene.fade_from(mark, 0.2);
                }
                let mark = scene.len();
                let words = formatted(self.s, &child.name, &number(child.value), "");
                let words = words.as_ref().unwrap_or(&child.name);
                self.label(scene, words, ri, ro, a0, a1, col);
                if blurred {
                    scene.fade_from(mark, crate::model::BLURRED);
                }
                out.hits.push(Hit {
                    series: self.s.index,
                    index,
                    shape: HitShape::Sector {
                        c: self.c,
                        r0: ri,
                        r1: ro,
                        a0,
                        a1,
                    },
                    series_name: self.s.display_name().into(),
                    name: child.name.clone(),
                    value: number(child.value).into(),
                    percent: None,
                    color: col,
                    raw: child
                        .item
                        .get("value")
                        .cloned()
                        .unwrap_or(Value::Null)
                        .into(),
                });
            }
            self.walk(
                scene,
                out,
                &child.children,
                below,
                depth + 1,
                Some(first),
                under || hovered,
            );
            self.path.pop();
        }
    }

    /// The piece in the middle of a view of a part: a click goes up a node.
    fn middle(&self, scene: &mut Scene, out: &mut Layout, start: f64) {
        let (r1, end) = (self.r0 + self.per_level, start + TAU);
        let col = self.ctx.theme.neutral(50);
        let path = sector(self.c, self.r0, r1, start, end, [0.0; 4]);
        scene.fill_path(path.clone(), Fill::Solid(col));
        self.border(scene, path);
        let name = self.s.display_name();
        self.label(scene, name, self.r0, r1, start, end, col);
        let up = self.view[..self.view.len() - 1].to_vec();
        out.actions.push(ActionArea {
            series: self.s.index,
            shape: HitShape::Sector {
                c: self.c,
                r0: self.r0,
                r1,
                a0: start,
                a1: end,
            },
            action: Action::RootToNode(up),
            label: Some(format!("breadcrumb:{name}")),
        });
    }

    fn border(&self, scene: &mut Scene, path: Path) {
        let width = num(self.s.opt, "itemStyle.borderWidth").unwrap_or(1.0);
        if width > 0.0 {
            let own = color(self.s.opt, "itemStyle.borderColor");
            let color = own.unwrap_or(self.ctx.theme.surface);
            scene.stroke_path(path, Stroke { color, width });
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn label(&self, scene: &mut Scene, name: &str, ri: f64, ro: f64, a0: f64, a1: f64, col: Color) {
        let ctx = self.ctx;
        let opt = self.s.opt;
        if !flag(opt, "label.show").unwrap_or(true) || name.is_empty() {
            return;
        }
        let size = ctx.font(at(opt, "label"), ctx.theme.font_size);
        let mid = (a0 + a1) / 2.0;
        // A whole circle has its label in the middle.
        let circle = ri <= 0.0 && a1 - a0 >= TAU - 1e-6;
        let rm = if circle { 0.0 } else { (ri + ro) / 2.0 };
        let text_w = ctx.measure.width(name, size, false);
        let rotate = text(opt, "label.rotate").unwrap_or("radial");
        // A radial label must fit along the ring, a tangential one across it.
        let fits = match rotate {
            _ if circle => 2.0 * ro >= text_w + 4.0,
            "tangential" => (a1 - a0) * rm >= text_w,
            _ => ro - ri >= text_w + 4.0 && (a1 - a0) * rm >= size as f64,
        };
        if !fits {
            return;
        }
        // Screen angle `mid` (y down), turned so the text reads outwards
        // and never upside down.
        let m = mid.rem_euclid(TAU);
        let flip = m > PI / 2.0 && m < 3.0 * PI / 2.0;
        let rot = match rotate {
            "tangential" => {
                let r = m + PI / 2.0;
                if m > 0.0 && m < PI { r - PI } else { r }
            }
            _ => {
                if flip {
                    m - PI
                } else {
                    m
                }
            }
        };
        scene.text(Text {
            at: Point::new(self.c.x + rm * mid.cos(), self.c.y + rm * mid.sin()),
            text: name.to_owned(),
            size,
            color: color(opt, "label.color").unwrap_or_else(|| ctx.theme.text_on(col)),
            align: Align::Center,
            baseline: Baseline::Middle,
            bold: false,
            rotate: rot,
        });
    }
}

pub fn draw(ctx: &Ctx, scene: &mut Scene, out: &mut Layout, area: Rect, s: &SeriesRef) {
    let opt = s.opt;
    let mut tree = root(opt);
    tree.sort(text(opt, "sort"));
    if tree.value <= 0.0 {
        return;
    }
    let (c, r0, r1) = polar(opt, area, (0.0, "75%"));
    let height = tree.height() - 1;
    if height == 0 {
        return;
    }
    let view: NodePath = ctx
        .views
        .get(&s.index)
        .map(|v| v.root.clone())
        .filter(|p| tree.find(p).is_some_and(|n| n.value > 0.0))
        .unwrap_or_default();
    // Down to the view's root: the items before it, which keep their
    // numbers, and the colour its ring takes from the first one.
    let (mut nodes, mut serial, mut base) = (&tree.children[..], 0, None);
    for (depth, at) in view.iter().enumerate() {
        let Some(i) = nodes.iter().position(|n| n.at == *at) else {
            break;
        };
        serial += nodes[..i].iter().map(Node::count).sum::<usize>();
        base = base.or(Some(ctx.theme.series_color(i)));
        if depth + 1 == view.len() {
            nodes = &nodes[i..=i];
        } else {
            nodes = &nodes[i].children;
            serial += 1;
        }
    }
    // A view of a part has the piece in the middle and its root's own ring.
    let drilled = !view.is_empty();
    let (levels, total) = match nodes {
        [root] if drilled => (root.height() + 1, root.value),
        _ => (height, tree.value),
    };
    let grow = ctx.grow(opt, super::marks(opt));
    let clockwise = flag(opt, "clockwise").unwrap_or(true);
    // Option degrees go anticlockwise from 3 o'clock; the screen's y is down.
    let start = -num(opt, "startAngle").unwrap_or(90.0).to_radians();
    let depth = view.len().max(1);
    let mut ring = Ring {
        ctx,
        s,
        c,
        r0,
        per_level: (r1 - r0) / levels as f64,
        unit: TAU * grow / total,
        clockwise,
        height,
        serial,
        top: if drilled { depth - 1 } else { 1 },
        view: &view,
        path: view[..depth - 1].to_vec(),
        clicks: match opt.get("nodeClick") {
            Some(Value::Bool(false)) => false,
            Some(Value::String(how)) => how == "rootToNode",
            _ => true,
        },
        color: color(opt, "itemStyle.color"),
        animates: ctx.series_animates(opt, tree.count()),
    };
    if drilled {
        ring.middle(scene, out, start);
    }
    ring.walk(scene, out, nodes, start, depth, base, false);
}
