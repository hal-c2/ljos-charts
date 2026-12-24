//! Sunburst series.
//!
//! Ported from ECharts `src/chart/sunburst/sunburstLayout.ts` (one ring per
//! depth between `radius[0]` and `radius[1]`, each node's angle its share
//! of the root's value, children from their parent's start angle),
//! `SunburstSeries.ts` (the defaults: centre 50 %, radius 0–75 %, from 90°
//! clockwise, descending, white borders, radial labels inside) and
//! `sunburstVisual.ts` (the first ring from the palette, the rings below
//! lightened from it as they go deeper).

use super::{Node, item_color, number, polar, root};
use crate::color::Color;
use crate::model::{Ctx, Hit, HitShape, Layout, SeriesRef};
use crate::option::{at, color, flag, num, text};
use crate::pie::sector;
use crate::scene::{Align, Baseline, Fill, Point, Rect, Scene, Stroke, Text};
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
}

impl Ring<'_> {
    #[allow(clippy::too_many_arguments)]
    fn walk(
        &mut self,
        scene: &mut Scene,
        out: &mut Layout,
        node: &Node,
        start: f64,
        depth: usize,
        base: Option<Color>,
        k: usize,
        under: bool,
    ) {
        let ctx = self.ctx;
        let opt = self.s.opt;
        let mut a = start;
        for (i, child) in node.children.iter().enumerate() {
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
            let ri = self.r0 + self.per_level * (depth - 1) as f64;
            let ro = ri + self.per_level;
            let first =
                base.unwrap_or_else(|| ctx.theme.series_color(if depth == 1 { i } else { k }));
            let lift = if self.height > 1 {
                (depth - 1) as f32 / (self.height - 1) as f32 * 0.5
            } else {
                0.0
            };
            let col = item_color(child.item, first.lerp(Color::WHITE, lift));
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
            if sweep > 0.0 {
                let path = sector(self.c, ri, if hovered { ro + 4.0 } else { ro }, a0, a1, 0.0);
                scene.fill_path(path.clone(), Fill::Solid(col));
                let bw = num(opt, "itemStyle.borderWidth").unwrap_or(1.0);
                if bw > 0.0 {
                    let bc = color(opt, "itemStyle.borderColor").unwrap_or(ctx.theme.surface);
                    scene.stroke_path(
                        path,
                        Stroke {
                            color: bc,
                            width: bw,
                        },
                    );
                }
                // The series' own `blur`: 0.2 for a ring's piece, 0.1 for
                // its label.
                if blurred {
                    scene.fade_from(mark, 0.2);
                }
                let mark = scene.len();
                self.label(scene, child, ri, ro, a0, a1, col);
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
                child,
                a0.min(a1) + if self.clockwise { 0.0 } else { sweep },
                depth + 1,
                Some(base.unwrap_or(first)),
                i,
                under || hovered,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn label(
        &self,
        scene: &mut Scene,
        node: &Node,
        ri: f64,
        ro: f64,
        a0: f64,
        a1: f64,
        col: Color,
    ) {
        let ctx = self.ctx;
        let opt = self.s.opt;
        if !flag(opt, "label.show").unwrap_or(true) || node.name.is_empty() {
            return;
        }
        let size = ctx.font(at(opt, "label"), ctx.theme.font_size);
        let mid = (a0 + a1) / 2.0;
        let rm = (ri + ro) / 2.0;
        let text_w = ctx.measure.width(&node.name, size, false);
        let rotate = text(opt, "label.rotate").unwrap_or("radial");
        // A radial label must fit along the ring, a tangential one across it.
        let fits = match rotate {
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
            text: node.name.clone(),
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
    let grow = ctx.grow();
    let per_level = (r1 - r0) / height as f64;
    let clockwise = flag(opt, "clockwise").unwrap_or(true);
    // Option degrees go anticlockwise from 3 o'clock; the screen's y is down.
    let start = -num(opt, "startAngle").unwrap_or(90.0).to_radians();
    let mut ring = Ring {
        ctx,
        s,
        c,
        r0,
        per_level,
        unit: TAU * grow / tree.value,
        clockwise,
        height,
        serial: 0,
    };
    ring.walk(scene, out, &tree, start, 1, None, 0, false);
}
