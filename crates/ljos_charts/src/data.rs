//! Where a series' rows come from (docs/DESIGN.md section 2.2): its own
//! arrays, an item model read by role, or a [`ChartData`] that Rust fills;
//! and the rows themselves, in the shape the core reads for each series.
//!
//! The row shapes are Apache ECharts' (`src/data/helper/sourceHelper.ts`,
//! the series' `getInitialData`). Not affiliated with or endorsed by the
//! Apache Software Foundation.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use ljos::prelude::*;
use serde_json::{Map, Value as Json, json};

use ljos_charts_core::data::SeriesColumns;

use crate::elements::{self, Parts};
use crate::host;

/// Named columns of numbers.
pub type Columns = Vec<(String, Vec<f64>)>;

/// The columns copied for the core in one pass, by where they are and
/// their length, so that series reading the same one share the copy.
pub(crate) type Shared = HashMap<(usize, usize), Rc<[f64]>>;

/// Columns of numbers held in Rust: what a large or fast series reads, so
/// its values never cross into script. A series names it as `source`, and
/// picks its columns with `xRole`, `valueRole`, … as from a model.
///
/// ```qml
/// ChartData { id: points }
/// ScatterSeries { source: points; xRole: "x"; valueRole: "y" }
/// ```
///
/// Rust fills it with [`ChartData::set_columns`] and grows it with
/// [`ChartData::append`]; a growth goes to the chart as the new rows only.
#[derive(Debug, Default, LjosObject)]
#[ljos(module = "Ljos.Charts", name = "ChartData", extends = QtObject)]
pub struct ChartData {
    #[ljos(base)]
    pub object: QtObject,
    /// How many rows it holds: its longest column.
    #[ljos(notify)]
    pub count: i32,
    #[ljos(skip)]
    columns: Store,
}

#[derive(Clone, Default)]
pub(crate) struct Store(Rc<RefCell<Columns>>);

impl std::fmt::Debug for Store {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Store")
    }
}

thread_local! {
    /// The series that read each store, as their charts last found them.
    static USERS: RefCell<HashMap<ObjectId, Vec<ObjectId>>> = RefCell::new(HashMap::new());
}

pub(crate) fn uses(store: ObjectId, series: ObjectId) {
    USERS.with(|u| {
        let mut u = u.borrow_mut();
        let list = u.entry(store).or_default();
        if !list.contains(&series) {
            list.push(series);
        }
    });
}

fn users(store: ObjectId) -> Vec<ObjectId> {
    USERS.with(|u| u.borrow().get(&store).cloned().unwrap_or_default())
}

pub(crate) fn store_of(engine: &Engine, obj: ObjectId) -> Option<Store> {
    engine.with(obj, |d: &ChartData| d.columns.clone()).ok()
}

fn longest(cols: &Columns) -> usize {
    cols.iter().map(|(_, c)| c.len()).max().unwrap_or(0)
}

impl ChartData {
    /// Replaces every column. The series that read it are read again.
    pub fn set_columns(engine: &Engine, obj: ObjectId, columns: Columns) {
        let Some(store) = store_of(engine, obj) else {
            return;
        };
        let count = longest(&columns);
        *store.0.borrow_mut() = columns;
        let _ = engine.set(obj, Self::COUNT, count as i32);
        for s in users(obj) {
            elements::touch(engine, s);
        }
    }

    /// Changes the columns in place: what moves every value without
    /// handing the columns over again. The series that read it are read again.
    pub fn update(engine: &Engine, obj: ObjectId, change: impl FnOnce(&mut Columns)) {
        let Some(store) = store_of(engine, obj) else {
            return;
        };
        let count = {
            let mut cols = store.0.borrow_mut();
            change(&mut cols);
            longest(&cols)
        };
        let _ = engine.set(obj, Self::COUNT, count as i32);
        for s in users(obj) {
            elements::touch(engine, s);
        }
    }

    /// What `read` makes of the columns; `None` if `obj` is not a `ChartData`.
    pub fn with_columns<R>(
        engine: &Engine,
        obj: ObjectId,
        read: impl FnOnce(&Columns) -> R,
    ) -> Option<R> {
        store_of(engine, obj).map(|s| read(&s.0.borrow()))
    }

    /// Adds rows to the end: `columns` names the columns grown and their
    /// new values. The series that read it are handed the new rows only.
    pub fn append(engine: &Engine, obj: ObjectId, columns: &[(&str, &[f64])]) {
        let Some(store) = store_of(engine, obj) else {
            return;
        };
        let (first, count) = {
            let mut cols = store.0.borrow_mut();
            let first = longest(&cols);
            for (name, more) in columns {
                match cols.iter_mut().find(|(n, _)| n == name) {
                    Some((_, c)) => c.extend_from_slice(more),
                    None => cols.push(((*name).to_owned(), more.to_vec())),
                }
            }
            (first, longest(&cols) - first)
        };
        let _ = engine.set(obj, Self::COUNT, (first + count) as i32);
        if count > 0 {
            for s in users(obj) {
                elements::appended(engine, s, first, count);
            }
        }
    }
}

/// `{ x: […], y: […] }` as columns, in the order written; what is not a
/// list of numbers is left out, and a `null` in one is no value.
#[cfg(target_arch = "wasm32")]
fn columns_of(_: &Engine, v: &Value) -> Columns {
    v.as_map()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(k, v)| Some((k.to_string(), elements::Numbers::from_js(&v.0).ok()?.0)))
        .collect()
}

#[cfg(not(target_arch = "wasm32"))]
fn columns_of(engine: &Engine, v: &Value) -> Columns {
    let Value::Map(fields) = engine.deep_copy(v) else {
        return Columns::new();
    };
    fields
        .iter()
        .filter_map(|(k, v)| Some((k.to_string(), elements::Numbers::from_value(v).ok()?.0)))
        .collect()
}

#[ljos_impl]
impl ChartData {
    /// Replaces every column with those of `columns`, `{ x: […], y: […] }`:
    /// a script's way to hand over whole columns at once.
    #[ljos(invokable, name = "setColumns")]
    fn set_columns_from(cx: &Cx, columns: Value) {
        let cols = columns_of(cx.engine, &columns);
        Self::set_columns(cx.engine, cx.this, cols);
    }

    /// Adds `columns`' values to the end of those columns: the series that
    /// read this are handed the new rows only.
    #[ljos(invokable, name = "appendColumns")]
    fn append_columns_from(cx: &Cx, columns: Value) {
        let cols = columns_of(cx.engine, &columns);
        let refs: Vec<(&str, &[f64])> = cols
            .iter()
            .map(|(n, c)| (n.as_str(), c.as_slice()))
            .collect();
        Self::append(cx.engine, cx.this, &refs);
    }
}

/// The columns a series' rows are made of, by the name of the property
/// that holds them on the series, and the role each is read by from a
/// model or a `ChartData` with what it tries when none is named.
const COLUMNS: &[(&str, &str, &[&str])] = &[
    ("values", "value_role", &["value", "y"]),
    ("x_values", "x_role", &["x"]),
    ("y_values", "y_role", &[]),
    ("names", "name_role", &["name"]),
    ("open", "open_role", &["open"]),
    ("close", "close_role", &["close"]),
    ("low", "low_role", &["low"]),
    ("high", "high_role", &["high"]),
    ("min", "min_role", &["min"]),
    ("q1", "q1_role", &["q1"]),
    ("median", "median_role", &["median"]),
    ("q3", "q3_role", &["q3"]),
    ("max", "max_role", &["max"]),
];

/// The role each column is read by from something with `available` roles.
fn roles(p: &Parts, available: &[String]) -> HashMap<&'static str, String> {
    let mut out = HashMap::new();
    for (col, role, tries) in COLUMNS {
        if let Some(r) = p.word(role) {
            out.insert(*col, r.to_owned());
        } else if let Some(r) = tries.iter().find(|t| available.iter().any(|a| a == *t)) {
            out.insert(*col, (*r).to_owned());
        }
    }
    // `value` taken by values, a heatmap's `y` is its own column.
    if out.get("values").map(String::as_str) == Some("value")
        && !out.contains_key("y_values")
        && available.iter().any(|a| a == "y")
    {
        out.insert("y_values", "y".to_owned());
    }
    out
}

/// A series' rows, wherever they are.
pub(crate) enum Rows<'a> {
    Arrays(&'a Parts),
    Model {
        engine: &'a Engine,
        model: &'a host::Model,
        roles: HashMap<&'static str, String>,
    },
    Store {
        cols: std::cell::Ref<'a, Columns>,
        /// Each column's place in `cols`, found once rather than per cell.
        at: HashMap<&'static str, usize>,
    },
}

impl<'a> Rows<'a> {
    pub fn model(engine: &'a Engine, model: &'a host::Model, p: &Parts) -> Self {
        let roles = roles(p, &host::roles(model));
        Rows::Model {
            engine,
            model,
            roles,
        }
    }

    pub fn store(store: &'a Store, p: &Parts) -> Self {
        let cols = store.0.borrow();
        let names: Vec<String> = cols.iter().map(|(n, _)| n.clone()).collect();
        let at = roles(p, &names)
            .into_iter()
            .filter_map(|(col, role)| Some((col, names.iter().position(|n| *n == role)?)))
            .collect();
        Rows::Store { at, cols }
    }

    pub fn len(&self) -> usize {
        match self {
            Rows::Arrays(p) => COLUMNS
                .iter()
                .map(|(c, _, _)| {
                    p.col(c)
                        .map(<[f64]>::len)
                        .or_else(|| p.text(c).map(<[String]>::len))
                        .unwrap_or(0)
                })
                .max()
                .unwrap_or(0),
            Rows::Model { model, .. } => host::rows(model),
            Rows::Store { cols, .. } => longest(cols),
        }
    }

    fn has(&self, col: &str) -> bool {
        match self {
            Rows::Arrays(p) => p.col(col).is_some() || p.text(col).is_some(),
            Rows::Model { roles, .. } => roles.contains_key(col),
            Rows::Store { at, .. } => at.contains_key(col),
        }
    }

    fn cell(&self, col: &str, row: usize) -> Json {
        match self {
            Rows::Arrays(p) => p
                .col(col)
                .and_then(|c| c.get(row))
                .map(|v| num(*v))
                .or_else(|| {
                    p.text(col)
                        .and_then(|t| t.get(row))
                        .map(|s| Json::String(s.clone()))
                })
                .unwrap_or(Json::Null),
            Rows::Model {
                engine,
                model,
                roles,
            } => roles
                .get(col)
                .map_or(Json::Null, |r| host::cell(engine, model, row, r)),
            Rows::Store { cols, at } => at
                .get(col)
                .and_then(|i| cols[*i].1.get(row))
                .map_or(Json::Null, |v| num(*v)),
        }
    }

    /// Row `i` as series `kind` reads it.
    pub fn row(&self, kind: &str, i: usize) -> Json {
        let c = |col| self.cell(col, i);
        let on_axes = !matches!(kind, "pie" | "funnel" | "gauge");
        // Several values in a row, with where they stand in front if told.
        let row = |cols: &[&'static str]| {
            let x = self.has("x_values").then_some("x_values");
            Json::Array(x.iter().chain(cols).map(|col| c(col)).collect())
        };
        let value = match kind {
            "candlestick" => row(&["open", "close", "low", "high"]),
            "boxplot" => row(&["min", "q1", "median", "q3", "max"]),
            "heatmap" => json!([c("x_values"), c("y_values"), c("values")]),
            _ if on_axes && self.has("x_values") => row(&["values"]),
            _ => c("values"),
        };
        let mut item = Map::new();
        if self.has("names") {
            item.insert("name".into(), c("names"));
        }
        if kind == "bar" && (self.has("low") || self.has("high")) {
            item.insert("low".into(), c("low"));
            item.insert("high".into(), c("high"));
        }
        if item.is_empty() {
            return value;
        }
        item.insert("value".into(), value);
        Json::Object(item)
    }

    /// Whether series `kind` is handed these rows as columns of numbers
    /// rather than written in its option: a line, bar or scatter of numbers
    /// from Rust's columns or the series' own arrays, its items unnamed and
    /// without a range.
    pub fn by_columns(&self, kind: &str) -> bool {
        matches!(kind, "line" | "bar" | "scatter" | "effectScatter")
            && !self.has("names")
            && !(kind == "bar" && (self.has("low") || self.has("high")))
            && self.numbers("values").is_some()
            && (!self.has("x_values") || self.numbers("x_values").is_some())
    }

    fn numbers(&self, col: &str) -> Option<&[f64]> {
        match self {
            Rows::Arrays(p) => p.col(col),
            Rows::Store { cols, at } => at.get(col).map(|i| cols[*i].1.as_slice()),
            Rows::Model { .. } => None,
        }
    }

    /// The columns [`Self::by_columns`] hands over: `[x, value]` rows with
    /// `x_values`, else `value` rows, as [`Self::row`] writes them. A column
    /// several series read (one `x` under many lines) is copied once,
    /// through `shared`.
    pub fn columns(&self, shared: &mut Shared) -> Option<SeriesColumns> {
        let mut share = |c: &[f64]| -> Rc<[f64]> {
            Rc::clone(
                shared
                    .entry((c.as_ptr() as usize, c.len()))
                    .or_insert_with(|| c.into()),
            )
        };
        let y = share(self.numbers("values")?);
        let x = if self.has("x_values") {
            Some(share(self.numbers("x_values")?))
        } else {
            None
        };
        // Only a ChartData streams: a series' own arrays are handed over as
        // columns too, but they are values it writes, whose axes fit each change.
        let streams = matches!(self, Rows::Store { .. });
        Some(SeriesColumns { x, y, streams })
    }

    pub fn rows(&self, kind: &str, from: usize, count: usize) -> Vec<Json> {
        (from..from + count).map(|i| self.row(kind, i)).collect()
    }
}

fn num(v: f64) -> Json {
    serde_json::Number::from_f64(v).map_or(Json::Null, Json::Number)
}
