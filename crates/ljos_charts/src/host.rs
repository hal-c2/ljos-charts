//! What a chart asks of the engine beyond its own properties: the elements
//! declared in it, the rows of an item model, and the app's design colours.
//! Natively from `ljos_engine`; on the web from ljos-web's facade, which
//! lists an object's children, calls their methods and reads its models as
//! natively but looks no singletons up (docs/DESIGN.md section 8), so there
//! a chart is drawn in default colours.

use ljos::prelude::*;
use serde_json::Value as Json;

/// The URI of the design tokens a chart takes its colours from.
const DESIGN: &str = "Ljos.Design";

/// An engine value as option JSON: numbers, text, colours as `rgba()`.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn json_of(v: &Value) -> Json {
    match v {
        Value::Undefined | Value::Null => Json::Null,
        Value::Bool(b) => Json::Bool(*b),
        Value::Int(i) => Json::from(*i),
        Value::Real(r) => serde_json::Number::from_f64(*r).map_or(Json::Null, Json::Number),
        Value::String(s) => Json::String(s.to_string()),
        Value::Color(c) => Json::String(css(*c)),
        Value::List(l) => Json::Array(l.iter().map(json_of).collect()),
        Value::Map(m) => Json::Object(m.iter().map(|(k, v)| (k.to_string(), json_of(v))).collect()),
        other => Json::String(other.to_js_string().to_string()),
    }
}

/// On the web a value is already JavaScript data; colours are CSS text.
#[cfg(target_arch = "wasm32")]
pub(crate) fn json_of(v: &Value) -> Json {
    <Json as QmlValue>::from_js(&v.0).unwrap_or(Json::Null)
}

#[cfg(not(target_arch = "wasm32"))]
fn css(c: ljos::ljos_engine::Color) -> String {
    let [r, g, b, a] = c.to_rgba8();
    format!("rgba({r},{g},{b},{})", f64::from(a) / 255.0)
}

use std::rc::Rc;

#[cfg(not(target_arch = "wasm32"))]
use ljos::ljos_engine::{ItemModel, ModelChange};

#[cfg(not(target_arch = "wasm32"))]
mod imp {
    use super::*;

    use ljos::ljos_engine::Instantiator;

    /// The chart's elements in order: the objects written in it that are
    /// not items (where an item's default property puts them), with an
    /// `Instantiator` standing for the objects it made, in row order.
    pub(crate) fn children(engine: &Engine, chart: ObjectId) -> Vec<ObjectId> {
        let written = engine
            .with(chart, |c: &crate::Chart| c.item.resources.objects())
            .unwrap_or_default();
        let mut out = Vec::with_capacity(written.len());
        for o in written {
            if engine.with(o, |_: &Instantiator| ()).is_err() {
                out.push(o);
                continue;
            }
            // `objectAt` is tracked: the paint that reads this runs again
            // when the Instantiator's objects change.
            for row in 0.. {
                match engine.invoke_by_name(o, "objectAt", &[Value::Int(row)]) {
                    Ok(Value::Object(made)) => out.push(made),
                    _ => break,
                }
            }
        }
        out
    }

    /// Something that tells one model from another without comparing rows.
    pub(crate) fn model_key(v: &Value) -> Option<usize> {
        match v {
            Value::Object(o) => {
                use std::hash::{Hash, Hasher};
                let mut h = std::collections::hash_map::DefaultHasher::new();
                o.hash(&mut h);
                Some(h.finish() as usize)
            }
            Value::List(l) => Some(std::sync::Arc::as_ptr(l) as *const () as usize),
            _ => None,
        }
    }

    /// The design colours as a core theme object, read tracked so a change
    /// of scheme or seed paints the chart again; `None` without Ljos.Design.
    pub(crate) fn design_theme(engine: &Engine) -> Option<Json> {
        if !engine.uses_module(DESIGN) {
            return None;
        }
        let colors = engine.untrack(|| engine.singleton_by_name(DESIGN, "Colors"))?;
        let read = |name: &str| {
            engine
                .find_property(colors, name)
                .map(|p| engine.read(colors, p))
        };
        let color = |name: &str| match read(name) {
            Some(Value::Color(c)) => Some(Json::String(css(c))),
            Some(Value::String(s)) if !s.is_empty() => Some(Json::String(s.to_string())),
            _ => None,
        };
        let mut t = serde_json::Map::new();
        if let Some(d) = read("dark") {
            t.insert("dark".into(), Json::Bool(d.to_boolean()));
        }
        for (key, role) in [
            ("backgroundColor", "canvas"),
            ("textColor", "text"),
            ("axisColor", "border"),
            ("splitLineColor", "border"),
            ("tooltipBackgroundColor", "surface"),
            ("surfaceColor", "surface"),
            ("accentColor", "accent"),
        ] {
            if let Some(c) = color(role) {
                t.insert(key.into(), c);
            }
        }
        // The roles first, then ECharts' own nine for charts of many series.
        let mut palette: Vec<Json> = ["accent", "info", "success", "warning", "danger", "link"]
            .into_iter()
            .filter_map(color)
            .collect();
        palette.extend(
            [
                "#5470c6", "#91cc75", "#fac858", "#ee6666", "#73c0de", "#3ba272", "#fc8452",
                "#9a60b4", "#ea7ccc",
            ]
            .map(|c| Json::String(c.to_owned())),
        );
        t.insert("color".into(), Json::Array(palette));
        Some(Json::Object(t))
    }
}

#[cfg(target_arch = "wasm32")]
mod imp {
    use super::*;

    /// The chart's elements in order: what is written in it, with an
    /// object that answers `objectAt` (an `Instantiator`) standing for the
    /// objects it made, in row order. Items among them are no element and
    /// are skipped.
    pub(crate) fn children(engine: &Engine, chart: ObjectId) -> Vec<ObjectId> {
        let written = engine.children(chart);
        let mut out = Vec::with_capacity(written.len());
        for o in written {
            // `objectAt` is tracked, as natively: the paint that reads this
            // runs again when the Instantiator's objects change.
            let at = |row: i32| engine.invoke_by_name(o, "objectAt", &[Value::from(row.to_js())]);
            let Ok(first) = at(0) else {
                out.push(o);
                continue;
            };
            let mut made = first.as_object();
            let mut row = 0;
            while let Some(m) = made {
                out.push(m);
                row += 1;
                made = at(row).ok().and_then(|v| v.as_object());
            }
        }
        out
    }

    /// An object model is told apart by its id; an array is read afresh.
    pub(crate) fn model_key(v: &Value) -> Option<usize> {
        v.as_object().map(|o| {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            o.hash(&mut h);
            h.finish() as usize
        })
    }

    pub(crate) fn design_theme(_: &Engine) -> Option<Json> {
        let _ = DESIGN;
        None
    }
}

pub(crate) use imp::*;

pub(crate) type Model = Rc<dyn ItemModel>;

/// The model a `model` property's value is: a ListModel, an array, a count.
pub(crate) fn model(engine: &Engine, v: &Value, view: ObjectId) -> Model {
    engine.model_from_value(v, Some(view))
}

pub(crate) fn rows(m: &Model) -> usize {
    m.row_count()
}

pub(crate) fn roles(m: &Model) -> Vec<String> {
    m.role_names().iter().map(|r| r.to_string()).collect()
}

pub(crate) fn cell(engine: &Engine, m: &Model, row: usize, role: &str) -> Json {
    json_of(&m.data(engine, row, role))
}

/// Rows added at the end, or anything else: what a listener is told.
pub(crate) enum Change {
    Appended { first: usize, count: usize },
    Other,
}

pub(crate) fn subscribe(m: &Model, f: impl Fn(&Engine, Change) + 'static) -> u64 {
    let rows = Rc::clone(m);
    m.subscribe(Rc::new(move |engine, change| match change {
        ModelChange::RowsInserted { first, count } if *first + *count == rows.row_count() => {
            f(
                engine,
                Change::Appended {
                    first: *first,
                    count: *count,
                },
            );
        }
        ModelChange::RowsAboutToBeInserted { .. } | ModelChange::RowsAboutToBeRemoved { .. } => {}
        _ => f(engine, Change::Other),
    }))
}

pub(crate) fn unsubscribe(m: &Model, id: u64) {
    m.unsubscribe(id);
}
