//! Sankey series.
//!
//! Ported from ECharts `src/chart/sankey/sankeyLayout.ts` (node values, the
//! columns by topological wave with `justify` moving sinks right, the
//! scale shared by all columns, collisions resolved down then up, 32
//! relaxations right-to-left and left-to-right, the edges' offsets on each
//! node), `SankeySeries.ts` (the defaults: a box 5 %/5 %/20 %/5 %, nodes
//! 20 wide 8 apart, links grey at 0.2 with curveness 0.5),
//! `SankeyView.ts` (the ribbons) and `sankeyVisual.ts` (node colours along
//! the palette by value).

use super::{boxed, formatted, item_color, number};
use crate::color::Color;
use crate::model::{Ctx, Hit, HitShape, Layout, SeriesRef};
use crate::option::{at, color, flag, list, num, text};
use crate::scene::{Align, Baseline, Fill, Path, Point, Rect, Scene, Stop, Text};
use serde_json::{Value, json};
use std::collections::HashMap;

struct N<'a> {
    item: &'a Value,
    name: String,
    value: f64,
    depth: usize,
    x: f64,
    y: f64,
    dy: f64,
    outs: Vec<usize>,
    ins: Vec<usize>,
}

struct E<'a> {
    item: &'a Value,
    from: usize,
    to: usize,
    value: f64,
    dy: f64,
    sy: f64,
    ty: f64,
}

/// What `sankeyLayout.ts` places the nodes by, whatever the box.
struct Flow {
    node_w: f64,
    gap: f64,
    sort: bool,
    /// `layoutIterations`.
    rounds: usize,
    max_depth: usize,
    /// The nodes of each column that has any.
    columns: Vec<Vec<usize>>,
}

impl Flow {
    /// Places the nodes and the links on them in a box as long as the
    /// columns are spread over and as wide as they are tall.
    fn arrange(&self, nodes: &mut [N], edges: &mut [E], size: (f64, f64)) {
        let (width, height) = size;
        let (gap, columns) = (self.gap, self.columns.as_slice());
        let kx = if self.max_depth > 0 {
            (width - self.node_w) / self.max_depth as f64
        } else {
            0.0
        };
        for n in nodes.iter_mut() {
            n.x = n.depth as f64 * kx;
        }
        let ky = columns
            .iter()
            .map(|c| {
                let sum: f64 = c.iter().map(|&k| nodes[k].value).sum();
                if sum > 0.0 {
                    (height - (c.len() as f64 - 1.0) * gap) / sum
                } else {
                    f64::INFINITY
                }
            })
            .fold(f64::INFINITY, f64::min);
        let ky = if ky.is_finite() { ky.max(0.0) } else { 0.0 };
        for c in columns {
            for (i, &k) in c.iter().enumerate() {
                nodes[k].y = i as f64;
                nodes[k].dy = nodes[k].value * ky;
            }
        }
        for e in edges.iter_mut() {
            e.dy = e.value * ky;
        }
        let resolve = |nodes: &mut [N], columns: &[Vec<usize>]| {
            for c in columns {
                let mut c = c.clone();
                if self.sort {
                    c.sort_by(|a, b| nodes[*a].y.total_cmp(&nodes[*b].y));
                }
                let mut y0 = 0.0;
                for &k in &c {
                    if y0 - nodes[k].y > 0.0 {
                        nodes[k].y = y0;
                    }
                    y0 = nodes[k].y + nodes[k].dy + gap;
                }
                let over = y0 - gap - height;
                if over > 0.0 {
                    let last = *c.last().unwrap_or(&0);
                    nodes[last].y -= over;
                    let mut y0 = nodes[last].y;
                    for &k in c.iter().rev().skip(1) {
                        let d = nodes[k].y + nodes[k].dy + gap - y0;
                        if d > 0.0 {
                            nodes[k].y -= d;
                        }
                        y0 = nodes[k].y;
                    }
                }
            }
        };
        resolve(nodes, columns);
        // A node of no value is left where it is first put.
        let rounds = if nodes.iter().any(|n| n.value == 0.0) {
            0
        } else {
            self.rounds
        };
        let center = |n: &N| n.y + n.dy / 2.0;
        let mut alpha = 1.0;
        for _ in 0..rounds {
            alpha *= 0.99;
            for c in columns.iter().rev() {
                for &k in c {
                    if nodes[k].outs.is_empty() {
                        continue;
                    }
                    let (mut sum, mut w) = (0.0, 0.0);
                    for &e in &nodes[k].outs {
                        sum += center(&nodes[edges[e].to]) * edges[e].value;
                        w += edges[e].value;
                    }
                    let y = if w > 0.0 {
                        sum / w
                    } else {
                        nodes[k]
                            .outs
                            .iter()
                            .map(|&e| center(&nodes[edges[e].to]))
                            .sum::<f64>()
                            / nodes[k].outs.len() as f64
                    };
                    let d = (y - center(&nodes[k])) * alpha;
                    nodes[k].y += d;
                }
            }
            resolve(nodes, columns);
            for c in columns {
                for &k in c {
                    if nodes[k].ins.is_empty() {
                        continue;
                    }
                    let (mut sum, mut w) = (0.0, 0.0);
                    for &e in &nodes[k].ins {
                        sum += center(&nodes[edges[e].from]) * edges[e].value;
                        w += edges[e].value;
                    }
                    let y = if w > 0.0 {
                        sum / w
                    } else {
                        nodes[k]
                            .ins
                            .iter()
                            .map(|&e| center(&nodes[edges[e].from]))
                            .sum::<f64>()
                            / nodes[k].ins.len() as f64
                    };
                    let d = (y - center(&nodes[k])) * alpha;
                    nodes[k].y += d;
                }
            }
            resolve(nodes, columns);
        }
        for k in 0..nodes.len() {
            let mut outs = nodes[k].outs.clone();
            outs.sort_by(|a, b| nodes[edges[*a].to].y.total_cmp(&nodes[edges[*b].to].y));
            let mut sy = 0.0;
            for e in outs {
                edges[e].sy = sy;
                sy += edges[e].dy;
            }
            let mut ins = nodes[k].ins.clone();
            ins.sort_by(|a, b| nodes[edges[*a].from].y.total_cmp(&nodes[edges[*b].from].y));
            let mut ty = 0.0;
            for e in ins {
                edges[e].ty = ty;
                ty += edges[e].dy;
            }
        }
    }
}

pub fn draw(ctx: &Ctx, scene: &mut Scene, out: &mut Layout, area: Rect, s: &SeriesRef) {
    let opt = s.opt;
    let vertical = text(opt, "orient") == Some("vertical");
    let node_w = num(opt, "nodeWidth").unwrap_or(20.0);
    let gap = num(opt, "nodeGap").unwrap_or(8.0);
    let items = if opt.get("data").is_some() {
        list(opt, "data")
    } else {
        list(opt, "nodes")
    };
    let mut nodes: Vec<N> = Vec::new();
    let mut by_name: HashMap<String, usize> = HashMap::new();
    for item in items {
        let name = item
            .get("name")
            .map(|n| crate::data::Cell::from_json(n).label())
            .unwrap_or_default();
        by_name.insert(name.clone(), nodes.len());
        nodes.push(N {
            item,
            name,
            value: num(item, "value").unwrap_or(0.0),
            depth: 0,
            x: 0.0,
            y: 0.0,
            dy: 0.0,
            outs: Vec::new(),
            ins: Vec::new(),
        });
    }
    let link_items = if opt.get("links").is_some() {
        list(opt, "links")
    } else {
        list(opt, "edges")
    };
    let mut edges: Vec<E> = Vec::new();
    let find = |v: Option<&Value>, by_name: &HashMap<String, usize>, n: usize| -> Option<usize> {
        match v? {
            Value::Number(k) => k.as_u64().map(|k| k as usize).filter(|k| *k < n),
            other => by_name
                .get(&crate::data::Cell::from_json(other).label())
                .copied(),
        }
    };
    let moved = ctx.moves(s.index, opt, nodes.len());
    for item in link_items {
        let (Some(from), Some(to)) = (
            find(item.get("source"), &by_name, nodes.len()),
            find(item.get("target"), &by_name, nodes.len()),
        ) else {
            continue;
        };
        let value = num(item, "value").unwrap_or(0.0);
        let value = moved(10_000 + edges.len(), 0, value, None);
        nodes[from].outs.push(edges.len());
        nodes[to].ins.push(edges.len());
        edges.push(E {
            item,
            from,
            to,
            value,
            dy: 0.0,
            sy: 0.0,
            ty: 0.0,
        });
    }
    if nodes.is_empty() {
        return;
    }
    for n in &mut nodes {
        let o: f64 = n.outs.iter().map(|&e| edges[e].value).sum();
        let i: f64 = n.ins.iter().map(|&e| edges[e].value).sum();
        n.value = o.max(i).max(n.value);
    }

    // Columns: Kahn's waves.
    let mut indeg: Vec<usize> = nodes.iter().map(|n| n.ins.len()).collect();
    let mut wave: Vec<usize> = (0..nodes.len()).filter(|&k| indeg[k] == 0).collect();
    let mut x = 0;
    let mut seen = 0;
    while !wave.is_empty() {
        let mut next = Vec::new();
        for &k in &wave {
            nodes[k].depth = num(nodes[k].item, "depth")
                .filter(|d| *d >= 0.0)
                .map_or(x, |d| d as usize);
            seen += 1;
            for &e in &nodes[k].outs {
                let t = edges[e].to;
                indeg[t] -= 1;
                if indeg[t] == 0 {
                    next.push(t);
                }
            }
        }
        wave = next;
        x += 1;
    }
    if seen < nodes.len() {
        // A cycle: ECharts refuses it.
        return;
    }
    let max_depth = nodes
        .iter()
        .map(|n| n.depth)
        .max()
        .unwrap_or(0)
        .max(x.saturating_sub(1));
    match text(opt, "nodeAlign").unwrap_or("justify") {
        "left" => {}
        "right" => {
            // Each node's distance from a sink.
            let mut height = vec![0usize; nodes.len()];
            let mut level: Vec<usize> = (0..nodes.len())
                .filter(|&k| nodes[k].outs.is_empty())
                .collect();
            let mut h = 0;
            let mut guard = 0;
            while !level.is_empty() && guard <= nodes.len() {
                let mut next = Vec::new();
                for &k in &level {
                    height[k] = h;
                    for &e in &nodes[k].ins {
                        next.push(edges[e].from);
                    }
                }
                next.sort_unstable();
                next.dedup();
                level = next;
                h += 1;
                guard += 1;
            }
            for (k, n) in nodes.iter_mut().enumerate() {
                if num(n.item, "depth").is_none() {
                    n.depth = max_depth.saturating_sub(height[k]);
                }
            }
        }
        _ => {
            for n in &mut nodes {
                if n.outs.is_empty() && num(n.item, "depth").is_none() {
                    n.depth = max_depth;
                }
            }
        }
    }
    let mut columns: Vec<Vec<usize>> = vec![Vec::new(); max_depth + 1];
    for (k, n) in nodes.iter().enumerate() {
        columns[n.depth.min(max_depth)].push(k);
    }
    columns.retain(|c| !c.is_empty());

    let flow = Flow {
        node_w,
        gap,
        // ECharts' `null`; `none` is how a property says it.
        sort: opt
            .get("sort")
            .is_none_or(|s| !s.is_null() && s.as_str() != Some("none")),
        rounds: num(opt, "layoutIterations").unwrap_or(32.0) as usize,
        max_depth,
        columns,
    };
    let label = at(opt, "label");
    let label_pos =
        text(opt, "label.position").unwrap_or(if vertical { "bottom" } else { "right" });
    let label_show = flag(opt, "label.show").unwrap_or(true);
    let rect_in = |b: Rect, n: &N| {
        if vertical {
            Rect::new(b.x + n.y, b.y + n.x, n.dy, node_w)
        } else {
            Rect::new(b.x + n.x, b.y + n.y, node_w, n.dy)
        }
    };
    // The name of a node drawn at `r`.
    let name_at = |r: Rect, n: &N, size: f32| {
        let (at_p, align, baseline) = match label_pos {
            "left" => (
                Point::new(r.x - 5.0, r.y + r.h / 2.0),
                Align::Right,
                Baseline::Middle,
            ),
            "inside" => (
                Point::new(r.x + r.w / 2.0, r.y + r.h / 2.0),
                Align::Center,
                Baseline::Middle,
            ),
            "top" => (
                Point::new(r.x + r.w / 2.0, r.y - 5.0),
                Align::Center,
                Baseline::Bottom,
            ),
            "bottom" => (
                Point::new(r.x + r.w / 2.0, r.y + r.h + 5.0),
                Align::Center,
                Baseline::Top,
            ),
            _ => (
                Point::new(r.x + r.w + 5.0, r.y + r.h / 2.0),
                Align::Left,
                Baseline::Middle,
            ),
        };
        Text {
            at: at_p,
            text: formatted(s, &n.name, &number(n.value), "").unwrap_or_else(|| n.name.clone()),
            size,
            color: color(opt, "label.color").unwrap_or(ctx.theme.text_primary),
            align,
            baseline,
            bold: false,
            rotate: 0.0,
        }
    };
    let mut arrange = |b: Rect, nodes: &mut [N]| {
        let size = if vertical { (b.h, b.w) } else { (b.w, b.h) };
        flow.arrange(nodes, &mut edges, size);
    };
    let own = boxed(
        opt,
        json!({"left": "5%", "top": "5%", "right": "20%", "bottom": "5%"}),
        area,
    );
    let b = if label_show {
        super::room(ctx, opt, label, area, own, |b, size| {
            arrange(b, &mut nodes);
            nodes
                .iter()
                .map(|n| {
                    let r = rect_in(b, n);
                    // The columns are spread over the box less a node's
                    // width, so each is held that part of the way across
                    // its nodes; along a column a node is by its middle.
                    let t = n.depth as f64 / max_depth.max(1) as f64;
                    let (u, v) = if vertical { (0.5, t) } else { (t, 0.5) };
                    let held = Point::new(r.x + r.w * u, r.y + r.h * v);
                    (held, name_at(r, n, size))
                })
                .collect()
        })
    } else {
        own
    };
    arrange(b, &mut nodes);

    // Node colours: along the palette by value.
    let (vmin, vmax) = nodes
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), n| {
            (a.min(n.value), b.max(n.value))
        });
    let palette: Vec<Color> = (0..ctx.theme.palette.len().max(1))
        .map(|i| ctx.theme.series_color(i))
        .collect();
    let colors: Vec<Color> = nodes
        .iter()
        .map(|n| {
            let t = if vmax > vmin {
                (n.value - vmin) / (vmax - vmin)
            } else {
                0.0
            };
            let v = t * (palette.len() - 1) as f64;
            let (i, j) = (v.floor() as usize, v.ceil() as usize);
            let fallback = palette[i].lerp(palette[j], (v - i as f64) as f32);
            item_color(n.item, color(opt, "itemStyle.color").unwrap_or(fallback))
        })
        .collect();

    let grow = ctx.grow(opt, super::marks(opt));
    let to_screen = |px: f64, py: f64| {
        if vertical {
            Point::new(b.x + py, b.y + px)
        } else {
            Point::new(b.x + px, b.y + py)
        }
    };
    let curve = num(opt, "lineStyle.curveness").unwrap_or(0.5);
    let base_opacity = num(opt, "lineStyle.opacity").unwrap_or(0.2) as f32;
    let hover = ctx.hover.filter(|(si, _)| *si == s.index);
    // What the focus holds of the nodes and links, when something is
    // hovered: found once, for every node and link to ask.
    let focus = hover.and_then(|(_, h)| {
        let far = match text(opt, "emphasis.focus")? {
            "adjacency" => false,
            "trajectory" => true,
            _ => return None,
        };
        let ends: Vec<(usize, usize)> = edges.iter().map(|e| (e.from, e.to)).collect();
        Some(joined(&ends, nodes.len(), h, far))
    });
    let held = |i: usize| {
        ctx.blur_item(s, |_, h| match &focus {
            Some(focus) => focus.contains(&i),
            None => h == i,
        })
    };
    for (k, e) in edges.iter().enumerate() {
        let (n1, n2) = (&nodes[e.from], &nodes[e.to]);
        let extent = e.dy.max(1.0);
        let (x1, y1, x2, y2) = (n1.x + node_w, n1.y + e.sy, n2.x, n2.y + e.ty);
        let x2 = x1 + (x2 - x1) * grow;
        let (cx1, cx2) = (
            x1 * (1.0 - curve) + x2 * curve,
            x1 * curve + x2 * (1.0 - curve),
        );
        let mut path = Path::new();
        path.move_to(to_screen(x1, y1));
        path.cubic_to(to_screen(cx1, y1), to_screen(cx2, y2), to_screen(x2, y2));
        path.line_to(to_screen(x2, y2 + extent));
        path.cubic_to(
            to_screen(cx2, y2 + extent),
            to_screen(cx1, y1 + extent),
            to_screen(x1, y1 + extent),
        );
        path.close();
        let style = |p: &str| at(e.item, p).or_else(|| at(opt, p));
        let lit = hover.is_some_and(|(_, i)| i == nodes.len() + k || i == e.from || i == e.to);
        let opacity = if lit {
            0.5
        } else {
            style("lineStyle.opacity")
                .and_then(Value::as_f64)
                .map_or(base_opacity, |o| o as f32)
        };
        let fill = match style("lineStyle.color").and_then(Value::as_str) {
            Some("source") => Fill::Solid(colors[e.from].faded(opacity)),
            Some("target") => Fill::Solid(colors[e.to].faded(opacity)),
            Some("gradient") => Fill::Linear {
                start: to_screen(x1, y1),
                end: to_screen(x2, y1),
                stops: vec![
                    Stop {
                        offset: 0.0,
                        color: colors[e.from].faded(opacity),
                    },
                    Stop {
                        offset: 1.0,
                        color: colors[e.to].faded(opacity),
                    },
                ],
            },
            Some(c) => Fill::Solid(
                Color::parse(c)
                    .unwrap_or(ctx.theme.neutral(50))
                    .faded(opacity),
            ),
            None => Fill::Solid(ctx.theme.neutral(50).faded(opacity)),
        };
        let first = scene.len();
        scene.fill_path(path, fill);
        scene.fade_from(first, held(nodes.len() + k));
        let mid = to_screen((x1 + x2) / 2.0, (y1 + y2) / 2.0 + extent / 2.0);
        let r = (extent / 2.0).max(3.0);
        out.hits.push(Hit {
            series: s.index,
            index: nodes.len() + k,
            shape: HitShape::Rect(Rect::new(mid.x - r, mid.y - r, 2.0 * r, 2.0 * r)),
            series_name: s.display_name().into(),
            name: format!("{} > {}", n1.name, n2.name),
            value: number(e.value).into(),
            percent: None,
            color: colors[e.from],
            raw: e.item.get("value").cloned().unwrap_or(Value::Null).into(),
        });
    }
    let size = ctx.font(label, ctx.theme.font_size);
    for (k, n) in nodes.iter().enumerate() {
        let r = rect_in(b, n);
        let first = scene.len();
        scene.rect(r, Fill::Solid(colors[k].faded(grow.max(0.0) as f32)));
        if label_show {
            scene.text(name_at(r, n, size));
        }
        scene.fade_from(first, held(k));
        out.hits.push(Hit {
            series: s.index,
            index: k,
            shape: HitShape::Rect(r),
            series_name: s.display_name().into(),
            name: n.name.clone(),
            value: number(n.value).into(),
            percent: None,
            color: colors[k],
            raw: n.item.get("value").cloned().unwrap_or(Value::Null).into(),
        });
    }
}

/// What touches the node `h`, or the link `h - nodes`, given each link's
/// ends: its links and their nodes; `far` goes on up its sources and down
/// its targets (`getAdjacentDataIndices` and `getTrajectoryDataIndices` in
/// ECharts' `src/data/Graph.ts`).
fn joined(
    ends: &[(usize, usize)],
    nodes: usize,
    h: usize,
    far: bool,
) -> std::collections::BTreeSet<usize> {
    #[cfg(test)]
    tests::JOINED.with(|n| n.set(n.get() + 1));
    let mut out = std::collections::BTreeSet::from([h]);
    let own: Vec<usize> = match h.checked_sub(nodes) {
        Some(link) => vec![link],
        None => (0..ends.len())
            .filter(|&i| ends[i].0 == h || ends[i].1 == h)
            .collect(),
    };
    for &i in &own {
        let Some(&(from, to)) = ends.get(i) else {
            continue;
        };
        out.extend([nodes + i, from, to]);
    }
    if !far {
        return out;
    }
    // Upwards from where the links start, downwards from where they end; a
    // node goes its own ways only.
    let (mut up, mut down): (Vec<usize>, Vec<usize>) = if h < nodes {
        (vec![h], vec![h])
    } else {
        own.iter()
            .filter_map(|&i| ends.get(i))
            .map(|&(from, to)| (from, to))
            .unzip()
    };
    let mut seen = std::collections::BTreeSet::new();
    while let Some(n) = up.pop() {
        for (i, &(from, to)) in ends.iter().enumerate() {
            if to == n && seen.insert(i) {
                out.extend([nodes + i, from]);
                up.push(from);
            }
        }
    }
    seen.clear();
    while let Some(n) = down.pop() {
        for (i, &(from, to)) in ends.iter().enumerate() {
            if from == n && seen.insert(i) {
                out.extend([nodes + i, to]);
                down.push(to);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use crate::chart::Chart;
    use crate::model::Anim;
    use crate::scene::Estimate;
    use serde_json::json;
    use std::cell::Cell;

    thread_local! {
        /// How many times a focus was looked up.
        pub(super) static JOINED: Cell<usize> = const { Cell::new(0) };
    }

    #[test]
    fn what_a_focus_holds_is_found_once_for_a_drawing() {
        for focus in ["adjacency", "trajectory"] {
            let links: Vec<_> = (0..20)
                .map(|i| json!({"source": "a", "target": format!("b{i}"), "value": 1}))
                .collect();
            let mut nodes = vec![json!({"name": "a"})];
            nodes.extend((0..20).map(|i| json!({"name": format!("b{i}")})));
            let mut c = Chart::new();
            c.replace_option(json!({"series": [{
                "type": "sankey", "data": nodes, "links": links, "emphasis": {"focus": focus},
            }]}));
            c.build((640.0, 400.0), &Estimate, Anim::default());
            c.pointer_move(c.point_of("item:0:0").unwrap());
            JOINED.set(0);
            c.build((640.0, 400.0), &Estimate, Anim::default());
            assert_eq!(JOINED.get(), 1, "{focus}");
        }
    }
}
