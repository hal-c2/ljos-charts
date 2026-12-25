//! Each element has the properties its part of the option reads: no more and
//! no fewer.
//!
//! - [`every_property_changes_something`]: a property, put into a chart that
//!   could use it, changes something the chart draws, says or answers to a
//!   pointer. It is asked of every type by itself, so that one all series
//!   have is not taken as read because one of them reads it.
//! - `every_written_property_changes_something`: the same of those that are
//!   no option of their own (rows, roles, other elements), written in QML.
//! - [`every_option_has_a_property`]: an option that changes something and
//!   has no property has a row in the table of docs/DESIGN.md section 2.8,
//!   which says why.
//!
//! The charts and the values tried are in `properties.json` beside this
//! file, so that a new property needs a line there at most.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Mutex;

use ljos_charts_core::chart::Chart;
use ljos_charts_core::model::HitShape;
use ljos_charts_core::scene::{Estimate, Point};
use ljos_charts_core::{Anim, Step};
use serde_json::{Map, Value as Json, json};

use crate::elements::{Description, Kind, descriptions, put_path};

const SIZE: (f64, f64) = (640.0, 400.0);

/// How many steps a play has.
const STEPS: usize = 21;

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

    /// The whole play.
    fn all(mut self) -> Vec<Option<String>> {
        (0..STEPS).map(|n| self.step(n)).collect()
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
            // What does not grow comes in by fading, which this shows of all.
            20 => {
                let mut fresh = Self::new(c.option());
                return Some(fresh.draw(Anim {
                    reveal: 0.4,
                    reduced: true,
                    ..Anim::default()
                }));
            }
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
fn with(base: &Json, slot: &str, path: &str, v: &Json) -> Json {
    let mut o = base.clone();
    if let Some(m) = part_of(&mut o, slot) {
        put_path(m, path, v.clone());
    }
    o
}

/// The component of `o` in `slot` that a test is about: the one marked
/// `"under": true`, else the first; the option itself where `slot` is empty.
fn part_of<'a>(o: &'a mut Json, slot: &str) -> Option<&'a mut Map<String, Json>> {
    if slot.is_empty() {
        return o.as_object_mut();
    }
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
    part.as_object_mut()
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

fn told() -> Json {
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/src/properties.json");
    serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap()
}

/// The charts to try the properties of `d` on.
fn charts<'a>(told: &'a Json, d: &Description) -> &'a Vec<Json> {
    told["charts"][d.qml]
        .as_array()
        .unwrap_or_else(|| panic!("properties.json has no chart for {}", d.qml))
}

/// What `of` finds wrong with each element type, some types at a time.
fn each_type(
    types: Vec<&'static Description>,
    of: impl Fn(&'static Description) -> Vec<String> + Sync,
) -> String {
    let left = Mutex::new(types);
    let found = Mutex::new(Vec::new());
    let next = || left.lock().unwrap().pop();
    std::thread::scope(|s| {
        for _ in 0..std::thread::available_parallelism().map_or(1, |n| n.get().min(8)) {
            s.spawn(|| {
                while let Some(d) = next() {
                    let wrong = of(d);
                    found.lock().unwrap().extend(wrong);
                }
            });
        }
    });
    let mut found = found.into_inner().unwrap();
    found.sort();
    found.join("\n")
}

#[test]
fn every_property_changes_something() {
    let told = told();
    let unread = each_type(descriptions(), |d| {
        let charts = charts(&told, d);
        let plays: Vec<Vec<_>> = charts.iter().map(|b| Played::new(b).all()).collect();
        d.fields
            .iter()
            .filter(|(_, path, kind)| *path != "@" && !matches!(kind, Kind::Element | Kind::Model))
            .filter(|field| {
                !charts.iter().zip(&plays).any(|(base, before)| {
                    let slot = slot_of(d, base);
                    tried(&told, d, field)
                        .into_iter()
                        .any(|v| differs(before, &with(base, &slot, field.1, v)))
                })
            })
            .map(|(name, _, _)| format!("{}.{name}", d.qml))
            .collect()
    });
    assert!(
        unread.is_empty(),
        "these properties change nothing on the charts of properties.json:\n{unread}"
    );
}

/// The options a row of docs/DESIGN.md's table gives a reason for, and the
/// elements it is about: all of them where it names none.
fn reasons() -> Vec<(Vec<String>, Vec<String>)> {
    let design = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/DESIGN.md");
    let text = std::fs::read_to_string(design).unwrap();
    let (_, table) = text
        .split_once("<!-- options-without-a-property -->")
        .expect("the table's mark");
    let ticked = |cell: &str| -> Vec<String> {
        cell.split('`')
            .skip(1)
            .step_by(2)
            .map(str::to_owned)
            .collect()
    };
    table
        .trim_start()
        .lines()
        .take_while(|l| l.starts_with('|'))
        .skip(2)
        .map(|l| {
            let mut cells = l.split('|').skip(1);
            let mut next = || ticked(cells.next().unwrap_or_default());
            (next(), next())
        })
        .collect()
}

/// Whether option `path` is `of`, or one inside it.
fn is_in(path: &str, of: &str) -> bool {
    path.strip_prefix(of)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
}

/// The option itself, whose components are the elements.
const THE_CHART: Description = Description {
    qml: "Chart",
    slot: "",
    kind: None,
    fields: &[],
};

/// What the core reads options by: every string in its source that could be
/// the path of one.
fn paths_in_core() -> BTreeSet<String> {
    fn files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                files(&p, out);
            } else if p.extension().is_some_and(|e| e == "rs") {
                out.push(p);
            }
        }
    }
    let mut sources = Vec::new();
    let core = concat!(env!("CARGO_MANIFEST_DIR"), "/../ljos_charts_core/src");
    files(Path::new(core), &mut sources);
    let mut out = BTreeSet::new();
    for file in sources {
        let text = std::fs::read_to_string(&file).unwrap();
        // Up to its tests, and not to a helper of theirs before them.
        let code = text.split("#[cfg(test)]\nmod tests").next().unwrap();
        for word in code.lines().flat_map(|l| l.split('"').skip(1).step_by(2)) {
            let is_key = |k: &str| {
                k.starts_with(|c: char| c.is_ascii_lowercase())
                    && k.chars().all(|c| c.is_ascii_alphanumeric())
            };
            if word.split('.').all(is_key) {
                out.insert(word.to_owned());
            }
        }
    }
    out
}

/// The option of `base` with each of `paths` set to its `round`th value.
fn with_all(told: &Json, base: &Json, slot: &str, paths: &[&String], round: usize) -> Json {
    let general = told["any"].as_array().unwrap();
    let mut o = base.clone();
    let Some(part) = part_of(&mut o, slot) else {
        return o;
    };
    for path in paths {
        let own = told["values"][path.as_str()].as_array();
        if let Some(v) = own.into_iter().flatten().chain(general).nth(round) {
            put_path(part, path, v.clone());
        }
    }
    o
}

/// Which of `paths` change something, `changes` told which are set: one by
/// itself where it does alone, else the fewest that do together.
fn that_change<'a>(
    paths: &[&'a String],
    changes: &dyn Fn(&[&'a String]) -> bool,
) -> Vec<Vec<&'a String>> {
    if paths.is_empty() || !changes(paths) {
        return Vec::new();
    }
    if paths.len() == 1 {
        return vec![paths.to_vec()];
    }
    let (a, b) = paths.split_at(paths.len() / 2);
    let mut found = that_change(a, changes);
    found.extend(that_change(b, changes));
    if found.is_empty() {
        found.push(fewest(&[], paths, false, changes));
    }
    found
}

/// The fewest of `paths` that change something with `set` set as well.
/// `more` says that `set` grew since it was last asked about.
fn fewest<'a>(
    set: &[&'a String],
    paths: &[&'a String],
    more: bool,
    changes: &dyn Fn(&[&'a String]) -> bool,
) -> Vec<&'a String> {
    if more && changes(set) {
        return Vec::new();
    }
    if paths.len() == 1 {
        return paths.to_vec();
    }
    let (a, b) = paths.split_at(paths.len() / 2);
    let of_b = fewest(&[set, a].concat(), b, true, changes);
    let mut of_a = fewest(&[set, &of_b].concat(), a, !of_b.is_empty(), changes);
    of_a.extend(of_b);
    of_a
}

#[test]
fn every_option_has_a_property() {
    let told = told();
    let reasons = reasons();
    let mut words = paths_in_core();
    for d in descriptions() {
        let paths = d.fields.iter().map(|(_, p, _)| (*p).to_owned());
        words.extend(paths.filter(|p| p != "@"));
    }
    // An option is read whole (`lineStyle.width`) or from the object it is
    // in (`width` of a `lineStyle`), so each last word is tried in each object.
    let objects: BTreeSet<&str> = words
        .iter()
        .filter_map(|w| w.rsplit_once('.'))
        .map(|(o, _)| o)
        .collect();
    let leaves: BTreeSet<&str> = words
        .iter()
        .map(|w| w.rsplit('.').next().unwrap_or(w))
        .collect();
    let components: BTreeSet<&str> = descriptions()
        .iter()
        .map(|d| d.slot)
        .chain(["xAxis", "yAxis"])
        .collect();
    let mut of = descriptions();
    of.push(&THE_CHART);
    let unset = each_type(of, |d| {
        let has = |path: &str| d.fields.iter().any(|(_, p, _)| is_in(path, p));
        let said = |path: &str| {
            reasons.iter().any(|(options, elements)| {
                options.iter().any(|o| is_in(path, o))
                    && (elements.is_empty() || elements.iter().any(|e| e == d.qml))
            })
        };
        let mut found = BTreeSet::new();
        let mut lines = Vec::new();
        for base in charts(&told, d) {
            let slot = slot_of(d, base);
            let mut base = base.clone();
            // The objects its own options are in are there, if empty: that
            // one is can turn on what it is for (an areaStyle), and then
            // whatever is set in it would look read.
            if let Some(part) = part_of(&mut base, &slot) {
                for (object, _) in d.fields.iter().filter_map(|(_, p, _)| p.rsplit_once('.')) {
                    let there = object
                        .split('.')
                        .try_fold(&Json::Object(part.clone()), |at, key| at.get(key))
                        .is_some();
                    if !there {
                        put_path(part, object, json!({}));
                    }
                }
            }
            let base = &base;
            let before = Played::new(base).all();
            let mut own = base.clone();
            let part = part_of(&mut own, &slot).cloned().map(Json::Object);
            let in_it = |o: &&&str| {
                part.as_ref()
                    .is_some_and(|p| p.pointer(&format!("/{}", o.replace('.', "/"))).is_some())
            };
            let mut paths: Vec<String> = leaves
                .iter()
                .filter(|l| !objects.contains(**l))
                .map(|l| (*l).to_owned())
                .collect();
            for o in objects.iter().filter(in_it) {
                paths.extend(
                    leaves
                        .iter()
                        .map(|l| format!("{o}.{l}"))
                        .filter(|p| !objects.contains(p.as_str())),
                );
            }
            paths.retain(|p| {
                let of_an_element = slot.is_empty() && components.iter().any(|c| is_in(p, c));
                !has(p) && !said(p) && !of_an_element
            });
            for round in 0..told["any"].as_array().unwrap().len() + 3 {
                // Until those left change nothing together: one that is
                // read can hide what another does.
                loop {
                    let left: Vec<&String> = paths.iter().filter(|p| !found.contains(*p)).collect();
                    let new = that_change(&left, &|some| {
                        differs(&before, &with_all(&told, base, &slot, some, round))
                    });
                    if new.is_empty() {
                        break;
                    }
                    for together in new {
                        let names: Vec<&str> = together.iter().map(|p| p.as_str()).collect();
                        lines.push(format!("{}: {}", d.qml, names.join(" with ")));
                        found.extend(together.into_iter().cloned());
                    }
                }
            }
        }
        lines
    });
    assert!(
        unset.is_empty(),
        "these options are read, and have no property and no reason in docs/DESIGN.md:\n{unset}"
    );
}

/// The properties that are no option of their own, in charts written in QML.
#[cfg(all(feature = "drive", not(target_arch = "wasm32")))]
#[test]
fn every_written_property_changes_something() {
    use ljos::prelude::*;

    let told = told();
    let camel = |name: &str| {
        let mut words = name.split('_');
        let mut out = words.next().unwrap_or_default().to_owned();
        for w in words {
            out.push_str(&w[..1].to_uppercase());
            out.push_str(&w[1..]);
        }
        out
    };
    // A file for each scene as it is and one for each property set in it.
    let dir = std::env::temp_dir().join(format!("ljos-charts-written-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut count = 0;
    let mut scene = |d: &Description, s: &Json, set: &str| {
        let text = |k: &str| s[k].as_str().unwrap_or_default();
        let (root, own, around) = (text("root"), text("own"), text("around"));
        let qml = format!(
            "import QtQuick\nimport Ljos.Charts\nItem {{\n    property alias chart: chart\n    \
             {root}\n    Chart {{\n        id: chart\n        width: 640\n        height: 400\n        \
             {} {{\n            id: under\n            {own}\n            {set}\n        }}\n        \
             {around}\n    }}\n}}\n",
            d.qml,
        );
        count += 1;
        let name = format!("Case{count}");
        std::fs::write(dir.join(format!("{name}.qml")), qml).unwrap();
        name
    };
    let mut asked = Vec::new();
    for d in descriptions() {
        let fields: Vec<_> = d
            .fields
            .iter()
            .filter(|(_, path, kind)| *path == "@" || matches!(kind, Kind::Element | Kind::Model))
            .collect();
        if fields.is_empty() {
            continue;
        }
        let scenes = told["scenes"][d.qml]
            .as_array()
            .unwrap_or_else(|| panic!("properties.json has no scene for {}", d.qml));
        let bases: Vec<String> = scenes.iter().map(|s| scene(d, s, "")).collect();
        for (name, _, _) in fields {
            let key = camel(name);
            let of = |k: &str| told["written"][k].as_str();
            let written = of(&format!("{}.{key}", d.qml))
                .or_else(|| of(&key))
                .unwrap_or_else(|| panic!("properties.json has no value for {}.{key}", d.qml));
            let set = format!("{key}: {written}");
            // A scene that sets the property itself says nothing of it.
            let sets = |s: &Json| {
                let own = s["own"].as_str().unwrap_or_default();
                own.split("; ").any(|p| p.starts_with(&format!("{key}:")))
            };
            let pairs: Vec<(String, String)> = scenes
                .iter()
                .zip(&bases)
                .filter(|(s, _)| !sets(s))
                .map(|(s, base)| (base.clone(), scene(d, s, &set)))
                .collect();
            asked.push((format!("{}.{key}", d.qml), pairs));
        }
    }
    let engine = ljos::App::new("written")
        .register(crate::register)
        .qml_dir(&dir, "Case1.qml")
        .expect("the scenes compile")
        .build_engine();
    let mut played = BTreeMap::new();
    let mut play = |file: &String| -> Vec<Option<String>> {
        played
            .entry(file.clone())
            .or_insert_with(|| {
                let root = engine
                    .create_from_url(file, None, Vec::new())
                    .unwrap_or_else(|e| panic!("{file}: {e}"));
                let Value::Object(chart) = engine.read_by_name(root, "chart") else {
                    panic!("{file} has no chart");
                };
                let core = crate::core_of(&engine, chart);
                let mut state = core.0.borrow_mut();
                crate::sync(&engine, chart, &mut state);
                let chart = std::mem::take(&mut state.chart);
                Played { chart }.all()
            })
            .clone()
    };
    let unread: Vec<String> = asked
        .into_iter()
        .filter(|(_, pairs)| !pairs.iter().any(|(base, set)| play(base) != play(set)))
        .map(|(key, _)| key)
        .collect();
    assert!(
        unread.is_empty(),
        "these properties change nothing in the scenes of properties.json ({}):\n{}",
        dir.display(),
        unread.join("\n")
    );
    std::fs::remove_dir_all(&dir).unwrap();
}
