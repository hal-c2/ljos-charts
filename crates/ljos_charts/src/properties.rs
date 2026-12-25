//! No property is one that nothing reads. Every element's property is put
//! into a chart that could use it, and something the chart draws, says or
//! answers to a pointer must change.
//!
//! The charts and the values tried are in `properties.json` beside this
//! file, so that a new property needs a line there at most.

use std::collections::BTreeMap;

use ljos_charts_core::chart::Chart;
use ljos_charts_core::model::HitShape;
use ljos_charts_core::scene::{Estimate, Point};
use ljos_charts_core::{Anim, Step};
use serde_json::{Map, Value as Json, json};

use crate::elements::{Description, Kind, descriptions, put_path};

const SIZE: (f64, f64) = (640.0, 400.0);

/// How many steps a play has.
const STEPS: usize = 20;

/// A chart that is played: what it draws and answers while it enters, at
/// rest, as a person goes over it, and as its values change.
struct Played {
    chart: Chart,
}

impl Played {
    fn new(option: &Json) -> Self {
        let mut chart = Chart::new();
        chart.replace_option(option.clone());
        Self { chart }
    }

    fn drawn(&mut self, reveal: f64) -> String {
        self.draw(Anim {
            reveal,
            ..Anim::default()
        })
    }

    fn draw(&mut self, anim: Anim) -> String {
        let scene = self.chart.build(SIZE, &Estimate, anim);
        format!("{scene:?} {}", self.chart.tooltip_text())
    }

    /// Step `n` of the play, or none where the chart has nothing for it.
    fn step(&mut self, n: usize) -> Option<String> {
        let mid = Point::new(SIZE.0 / 2.0, SIZE.1 / 2.0);
        let c = &mut self.chart;
        let said = match n {
            0 => return Some(self.drawn(0.4)),
            1 => {
                let drawn = self.drawn(1.0);
                return Some(format!("{drawn} {}", self.chart.describe()));
            }
            // Over the first items, pressing each.
            2..=5 => {
                let (at, _) = self.item(n - 2)?;
                let c = &mut self.chart;
                format!("{:?}", c.pointer_move(at))
            }
            6 => {
                let (at, _) = self.item(0)?;
                let c = &mut self.chart;
                format!("{:?} {:?}", c.press(at), c.release(at))
            }
            7 => format!("{:?} {:?}", c.pointer_move(mid), c.wheel(mid, 1.0)),
            8 => format!("{:?}", c.wheel(mid, -3.0)),
            9 => {
                let to = Point::new(mid.x + 60.0, mid.y + 30.0);
                format!(
                    "{:?} {:?} {:?}",
                    c.press(mid),
                    c.pointer_move(to),
                    c.release(to)
                )
            }
            // The parts a person drags or presses.
            10..=15 => {
                let part = [
                    "slider:0:start",
                    "slider:0:filler",
                    "visualMap:0:low",
                    "visualMap:0:piece:0",
                    "legendPage:next",
                    "legend:A",
                ][n - 10];
                let Some(at) = c.point_of(part) else {
                    return Some(String::new());
                };
                let to = Point::new(at.x + 40.0, at.y - 40.0);
                let (pressed, moved) = (c.press(at), c.pointer_move(to));
                // Some parts show only while they are held.
                let held = self.drawn(1.0);
                let released = self.chart.release(if n >= 13 { at } else { to });
                format!("{pressed:?} {moved:?} {held} {released:?}")
            }
            16 => format!("{:?}", c.step(Step::Right)),
            // A brush along the first axis of a parallel series, over two
            // rows: one of them is under the pointer, which shows it whole.
            // Step 9 leaves a brush on an axis in the chart's middle, and a row
            // has to be in both, so this needs a chart with none there.
            17 => {
                let from = Point::new(c.point_of("item:0:0").map_or(64.0, |_| 80.0), 150.0);
                let to = Point::new(from.x, 330.0);
                format!(
                    "{:?} {:?} {:?}",
                    c.press(from),
                    c.pointer_move(to),
                    c.release(to)
                )
            }
            // The first series' values change, part way and all the way there.
            18 | 19 => {
                let by = if n == 18 { 0.7 } else { 1.4 };
                let mut data = c.option()["series"][0]["data"].clone();
                for item in data.as_array_mut().into_iter().flatten() {
                    scale(item, by);
                }
                if data.is_array() {
                    c.set_option(&json!({ "series": [{ "data": data }] }), false);
                }
                self.draw(Anim {
                    morph: 0.5,
                    ..Anim::default()
                })
            }
            _ => return None,
        };
        Some(format!("{said} {}", self.drawn(1.0)))
    }

    /// Where item `n` of those drawn is.
    fn item(&self, n: usize) -> Option<(Point, usize)> {
        let h = self.chart.layout().all_hits().nth(n)?;
        let at = match &h.shape {
            HitShape::Rect(r) => Point::new(r.x + r.w / 2.0, r.y + r.h / 2.0),
            shape => shape.anchor(),
        };
        Some((at, h.index))
    }
}

/// An item's value, the last where it has several, `by` times what it was.
fn scale(item: &mut Json, by: f64) {
    match item {
        Json::Number(v) => *item = json!(v.as_f64().unwrap_or(0.0) * by),
        Json::Array(a) => {
            if let Some(last) = a.last_mut() {
                scale(last, by);
            }
        }
        Json::Object(o) => {
            if let Some(v) = o.get_mut("value") {
                scale(v, by);
            }
        }
        _ => {}
    }
}

/// Whether a chart of `option` draws or answers anything else than `before`.
fn differs(before: &[Option<String>], option: &Json) -> bool {
    let mut after = Played::new(option);
    before.iter().enumerate().any(|(n, b)| after.step(n) != *b)
}

/// The option `base` is, with `path` of its component `slot` set to `v`.
/// The component is the one `base` marks with `"under": true`, else the first.
fn with(base: &Json, slot: &str, path: &str, v: &Json) -> Json {
    let mut o = base.clone();
    let part = match &mut o[slot] {
        Json::Array(a) => {
            let i = a
                .iter()
                .position(|p| p["under"] == json!(true))
                .unwrap_or(0);
            &mut a[i]
        }
        one => one,
    };
    if let Some(m) = part.as_object_mut() {
        put_path(m, path, v.clone());
    }
    o
}

/// The option key of an element's slot, on this base.
fn slot_of(d: &Description, base: &Json) -> String {
    match d.slot {
        "axis" => if base["yAxis"]["under"] == json!(true) {
            "yAxis"
        } else {
            "xAxis"
        }
        .into(),
        slot => slot.into(),
    }
}

/// The values to try for a property, those of its own first.
fn tried<'a>(told: &'a Json, d: &Description, field: &(&str, &str, Kind)) -> Vec<&'a Json> {
    let (name, path, kind) = *field;
    let own = &told["values"][format!("{}.{name}", d.qml)];
    let shared = &told["values"][path];
    let last = path.rsplit('.').next().unwrap_or(path).to_lowercase();
    let of = if kind == Kind::Text && last.contains("color") {
        "color".to_string()
    } else {
        format!("{kind:?}")
    };
    let general = &told["kinds"][of];
    [own, shared, general]
        .into_iter()
        .filter_map(Json::as_array)
        .flatten()
        .collect()
}

#[test]
fn every_property_changes_something() {
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/src/properties.json");
    let told: Json = serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
    let not_asked: &Map<String, Json> = told["not_asked"].as_object().unwrap();
    // A property that every element of a slot has, as all series and all
    // axes do, must be read by one of them at least; any other by its own.
    let mut unread: BTreeMap<String, bool> = BTreeMap::new();
    let all = descriptions();
    for d in &all {
        let charts = told["charts"][d.qml]
            .as_array()
            .unwrap_or_else(|| panic!("properties.json has no chart for {}", d.qml));
        let plays: Vec<Vec<_>> = charts
            .iter()
            .map(|base| {
                let mut p = Played::new(base);
                (0..STEPS).map(|n| p.step(n)).collect()
            })
            .collect();
        let beside: Vec<_> = all.iter().filter(|o| o.slot == d.slot).collect();
        for field in d.fields {
            let (name, path, kind) = *field;
            if path == "@" || matches!(kind, Kind::Element | Kind::Model) {
                continue;
            }
            let everywhere =
                beside.len() > 1 && beside.iter().all(|o| o.fields.iter().any(|f| f.0 == name));
            let key = match everywhere {
                true => format!("{}.{name}", d.slot),
                false => format!("{}.{name}", d.qml),
            };
            if not_asked.contains_key(&key) || unread.get(&key) == Some(&false) {
                continue;
            }
            let read = charts.iter().zip(&plays).any(|(base, before)| {
                let slot = slot_of(d, base);
                tried(&told, d, field)
                    .into_iter()
                    .any(|v| differs(before, &with(base, &slot, path, v)))
            });
            unread.insert(key, !read);
        }
    }
    let unread: Vec<_> = unread
        .into_iter()
        .filter(|(_, u)| *u)
        .map(|(k, _)| k)
        .collect();
    assert!(
        unread.is_empty(),
        "{} properties change nothing on the charts of properties.json:\n{}",
        unread.len(),
        unread.join("\n")
    );
}
