//! What a chart asks of the engine beyond its own properties: the elements
//! declared in it, the rows of an item model, the app's design colours, the
//! texts its formatter functions make, and text measured before a paint.
//! Natively from `ljos_engine`; on the web from ljos-web's facade, which
//! lists an object's children, calls their methods and reads its models as
//! natively but looks no singletons up (docs/DESIGN.md section 8), so there
//! a chart is drawn in default colours. It lends no text engine outside a
//! paint either, so there a canvas of the chart's own measures.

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

    use ljos::item;
    use ljos::ljos_engine::Instantiator;
    use ljos_charts_core::scene::{Estimate, Measure};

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

    /// Calls formatter `f`: the text it made, or why there is none.
    pub(crate) fn call(engine: &Engine, f: &Value, args: &[Json]) -> Result<String, String> {
        let args: Vec<Value> = args.iter().map(QmlValue::to_value).collect();
        let kind = match engine.try_call_js(f, &args) {
            Ok(Value::String(s)) => return Ok(s.to_string()),
            Ok(v @ (Value::Int(_) | Value::Real(_))) => return Ok(v.to_js_string().to_string()),
            Err(e) => return Err(format!("threw: {e}")),
            Ok(Value::Undefined) => "undefined",
            Ok(Value::Null) => "null",
            Ok(Value::Bool(_)) => "a boolean",
            Ok(_) => "an object",
        };
        Err(format!("returned {kind}, not text"))
    }

    pub(crate) fn same(a: &Value, b: &Value) -> bool {
        a == b
    }

    /// Whether the item has the flag `name` (`activeFocus`), tracked.
    pub(crate) fn flag(engine: &Engine, item: ObjectId, name: &str) -> bool {
        engine.read_by_name(item, name).to_boolean()
    }

    pub(crate) fn warn(engine: &Engine, message: &str) {
        engine.log(LogLevel::Warning, "ljos.charts", message);
    }

    /// Runs `f` with the text measured as the next paint will measure it,
    /// and says whether it was.
    pub(crate) fn measured<R>(
        family: &std::sync::Arc<str>,
        f: impl FnOnce(&dyn Measure, bool) -> R,
    ) -> R {
        let mut f = Some(f);
        let done = item::with_text_engine(|te| {
            let measure = crate::Measured(std::cell::RefCell::new(te), family);
            f.take().map(|f| f(&measure, true))
        });
        match (done.flatten(), f) {
            (Some(r), _) => r,
            (None, Some(f)) => f(&Estimate, false),
            (None, None) => unreachable!("`f` ran and gave its result"),
        }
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

    use ljos::ljos_web::__private::{JsValue, js_sys};
    use ljos::ljos_web::wasm_bindgen::JsCast as _;
    use ljos_charts_core::scene::{Estimate, Measure};

    pub(crate) fn is_function(v: &Value) -> bool {
        v.0.is_function()
    }

    /// Calls formatter `f`: the text it made, or why there is none.
    pub(crate) fn call(_: &Engine, f: &Value, args: &[Json]) -> Result<String, String> {
        let list = js_sys::Array::new();
        for a in args {
            list.push(&a.to_js());
        }
        let f: &js_sys::Function = f.0.unchecked_ref();
        let kind = match f.apply(&JsValue::UNDEFINED, &list) {
            Err(e) => return Err(format!("threw: {}", Value(e).to_js_string())),
            Ok(v) if v.as_string().is_some() || v.as_f64().is_some() => {
                return Ok(Value(v).to_js_string().to_string());
            }
            Ok(v) if v.is_undefined() => "undefined",
            Ok(v) if v.is_null() => "null",
            Ok(v) if v.as_bool().is_some() => "a boolean",
            Ok(_) => "an object",
        };
        Err(format!("returned {kind}, not text"))
    }

    pub(crate) fn same(a: &Value, b: &Value) -> bool {
        a.same(b)
    }

    /// Whether the item has the flag `name` (`activeFocus`), tracked.
    pub(crate) fn flag(_: &Engine, item: ObjectId, name: &str) -> bool {
        get(&item.to_js(), name).as_bool().unwrap_or(false)
    }

    pub(crate) fn warn(_: &Engine, message: &str) {
        let console = get(&js_sys::global(), "console");
        let _ = method(&console, "warn", &[JsValue::from_str(message)]);
    }

    /// `of[key]`, undefined where there is none.
    pub(crate) fn get(of: &JsValue, key: &str) -> JsValue {
        js_sys::Reflect::get(of, &JsValue::from_str(key)).unwrap_or(JsValue::UNDEFINED)
    }

    /// `of[name](...args)`, where it is a method that returns.
    pub(crate) fn method(of: &JsValue, name: &str, args: &[JsValue]) -> Option<JsValue> {
        let f = get(of, name);
        let f: &js_sys::Function = f.dyn_ref()?;
        f.apply(of, &args.iter().cloned().collect()).ok()
    }

    /// Text on a canvas of the chart's own, with the font and the
    /// arithmetic the facade's text engine lays out with.
    struct Page<'a> {
        context: JsValue,
        family: &'a str,
    }

    impl Page<'_> {
        fn metrics(&self, text: &str, size: f32, bold: bool) -> JsValue {
            let weight = if bold { 700.0 } else { 400.0 };
            let font = ljos::ljos_web::pure::css_font(self.family, size, weight, false);
            let _ = js_sys::Reflect::set(&self.context, &"font".into(), &font.into());
            method(&self.context, "measureText", &[JsValue::from_str(text)])
                .unwrap_or(JsValue::UNDEFINED)
        }
    }

    impl Measure for Page<'_> {
        fn width(&self, text: &str, size: f32, bold: bool) -> f64 {
            text.split('\n')
                .filter_map(|line| get(&self.metrics(line, size, bold), "width").as_f64())
                .fold(0.0, f64::max)
        }
        fn line_height(&self, size: f32, bold: bool) -> f64 {
            let m = self.metrics("Hg", size, bold);
            ["fontBoundingBoxAscent", "fontBoundingBoxDescent"]
                .into_iter()
                .filter_map(|k| get(&m, k).as_f64())
                .sum()
        }
        fn turns(&self, _text: &str, _size: f32, _bold: bool) -> bool {
            false
        }
    }

    thread_local! {
        static CANVAS: std::cell::OnceCell<JsValue> = const { std::cell::OnceCell::new() };
    }

    /// Runs `f` with the text measured as the next paint will measure it,
    /// and says whether it was.
    pub(crate) fn measured<R>(
        family: &std::sync::Arc<str>,
        f: impl FnOnce(&dyn Measure, bool) -> R,
    ) -> R {
        let context = CANVAS.with(|c| {
            c.get_or_init(|| {
                let document = get(&js_sys::global(), "document");
                method(&document, "createElement", &["canvas".into()])
                    .and_then(|canvas| method(&canvas, "getContext", &["2d".into()]))
                    .unwrap_or(JsValue::UNDEFINED)
            })
            .clone()
        });
        if context.is_object() {
            f(&Page { context, family }, true)
        } else {
            f(&Estimate, false)
        }
    }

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
