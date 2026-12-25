//! A series' data: written inline or taken from a dataset through `encode`,
//! and sampled down when it has more points than pixels.
//!
//! Ported from ECharts `src/data/Source.ts` and `src/data/helper/sourceHelper.ts`
//! (`detectSourceFormat`, `determineSourceDimensions`,
//! `makeSeriesEncodeForAxisCoordSys`, `makeSeriesEncodeForNameBased`),
//! `src/data/helper/createDimensions.ts` (what `encode` leaves out),
//! `src/data/SeriesData.ts` (`lttbDownSample`,
//! `minmaxDownSample`, `downSample`) and `src/processor/dataSample.ts`.

use crate::option::{list, num, text};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;

/// One cell of data: a number, a name, or nothing (`'-'`, `null`, missing).
#[derive(Clone, Debug, PartialEq)]
pub enum Cell {
    Empty,
    Num(f64),
    Str(String),
}

impl Cell {
    pub fn from_json(v: &Value) -> Cell {
        match v {
            Value::Number(n) => n.as_f64().map_or(Cell::Empty, Cell::Num),
            Value::String(s) if s == "-" || s.is_empty() => Cell::Empty,
            Value::String(s) => match s.trim().parse::<f64>() {
                Ok(n) if s.trim().len() == s.len() => Cell::Num(n),
                _ => Cell::Str(s.clone()),
            },
            Value::Bool(b) => Cell::Num(f64::from(u8::from(*b))),
            _ => Cell::Empty,
        }
    }
    pub fn num(&self) -> Option<f64> {
        match self {
            Cell::Num(n) if n.is_finite() => Some(*n),
            _ => None,
        }
    }
    pub fn label(&self) -> String {
        match self {
            Cell::Empty => "-".into(),
            Cell::Num(n) => crate::number::js_number(*n),
            Cell::Str(s) => s.clone(),
        }
    }
}

/// One item of a series.
#[derive(Clone, Debug, PartialEq)]
pub struct Datum {
    /// In the series' own order: `[x, y, …]` on a grid, `[value]` on a pie.
    pub dims: Dims,
    pub name: Option<String>,
    /// The item's own `itemStyle`, `label` and the rest, when written as an object.
    pub item: Option<Value>,
}

impl Datum {
    pub fn get(&self, dim: usize) -> &Cell {
        self.dims.get(dim).unwrap_or(&Cell::Empty)
    }
}

/// A datum's cells. Most items on a grid have two, kept in place: a series
/// of a million points made a million small vectors to read them before.
#[derive(Clone, Debug)]
pub enum Dims {
    Pair([Cell; 2]),
    Row(Vec<Cell>),
}

impl std::ops::Deref for Dims {
    type Target = [Cell];
    fn deref(&self) -> &[Cell] {
        match self {
            Dims::Pair(p) => p,
            Dims::Row(r) => r,
        }
    }
}

impl PartialEq for Dims {
    fn eq(&self, o: &Dims) -> bool {
        **self == **o
    }
}

impl PartialEq<Vec<Cell>> for Dims {
    fn eq(&self, o: &Vec<Cell>) -> bool {
        **self == **o
    }
}

impl FromIterator<Cell> for Dims {
    fn from_iter<I: IntoIterator<Item = Cell>>(it: I) -> Dims {
        let mut it = it.into_iter();
        let Some(a) = it.next() else {
            return Dims::Row(Vec::new());
        };
        let Some(b) = it.next() else {
            return Dims::Row(vec![a]);
        };
        match it.next() {
            None => Dims::Pair([a, b]),
            Some(c) => Dims::Row([a, b, c].into_iter().chain(it).collect()),
        }
    }
}

/// Whether a column reads as names: `sourceHelper.ts`'s `BE_ORDINAL`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Names {
    /// Words.
    Must,
    /// Numbers written as strings, as `"2015"` is.
    Might,
    Not,
}

/// A dataset's table, with its columns named.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Dataset {
    pub dimensions: Vec<String>,
    /// Rows of cells, one per item, each as wide as it was written.
    pub rows: Vec<Vec<Cell>>,
    /// What the first columns hold, which says a pie's names from its values.
    names: Vec<Names>,
}

impl Dataset {
    /// `dataset.source` as a table: an array of rows (the first a header row
    /// when it is all names), an array of objects, or an object of columns.
    /// `by_row` (`seriesLayoutBy: 'row'`) reads the rows of an array of
    /// arrays as its columns.
    pub fn parse(dataset: &Value, by_row: bool) -> Dataset {
        static NULL: Value = Value::Null;
        let given: Option<Vec<String>> = match dataset.get("dimensions") {
            Some(Value::Array(d)) => Some(
                d.iter()
                    .map(|d| d.as_str().or_else(|| d.get("name")?.as_str()))
                    .map(|name| name.unwrap_or_default().to_owned())
                    .collect(),
            ),
            _ => None,
        };
        match dataset.get("source") {
            Some(Value::Array(source)) if source.iter().any(Value::is_object) => {
                let dimensions = given.unwrap_or_else(|| {
                    // objectRowsCollectDimensions: every key any row has.
                    let mut seen = HashSet::new();
                    let rows = source.iter().filter_map(Value::as_object);
                    let keys = rows.flat_map(|o| o.keys());
                    keys.filter(|k| seen.insert(*k)).cloned().collect()
                });
                let cell = |r: usize, c: usize| source[r].get(&dimensions[c]).unwrap_or(&NULL);
                let places: HashMap<&str, usize> =
                    (dimensions.iter().enumerate().map(|(c, d)| (&**d, c + 1))).collect();
                let rows: Vec<usize> = (source.iter())
                    .map(|r| {
                        let keys = r.as_object().into_iter().flat_map(|o| o.keys());
                        keys.filter_map(|k| places.get(&**k)).copied().max()
                    })
                    .map(Option::unwrap_or_default)
                    .collect();
                Dataset::of(dimensions.len(), &rows, cell, dimensions.clone())
            }
            Some(Value::Object(columns)) => {
                let dimensions = given.unwrap_or_else(|| columns.keys().cloned().collect());
                let column = |c: usize| columns.get(&dimensions[c]).and_then(Value::as_array);
                let rows = across((0..dimensions.len()).map(|c| column(c).map_or(0, Vec::len)));
                let cell = |r: usize, c: usize| column(c).and_then(|c| c.get(r)).unwrap_or(&NULL);
                Dataset::of(dimensions.len(), &rows, cell, dimensions.clone())
            }
            Some(Value::Array(source)) => {
                let lines: Vec<&[Value]> = source
                    .iter()
                    .filter_map(|r| r.as_array().map(Vec::as_slice))
                    .collect();
                let lengths = lines.iter().map(|l| l.len());
                let (widths, wide) = if by_row {
                    (across(lengths), lines.len())
                } else {
                    let widest = lengths.clone().max().unwrap_or(0);
                    (lengths.collect(), widest)
                };
                let cell = |r: usize, c: usize| {
                    let (line, at) = if by_row { (c, r) } else { (r, c) };
                    lines.get(line).and_then(|l| l.get(at)).unwrap_or(&NULL)
                };
                // determineSourceDimensions: a first line of names alone is
                // a header; a number is how many lines to leave out.
                let start = match dataset.get("sourceHeader") {
                    Some(Value::Bool(b)) => usize::from(*b),
                    Some(Value::Number(n)) => n.as_f64().map_or(0, |n| n.max(0.0) as usize),
                    _ => {
                        let mut first = (0..wide.min(10))
                            .map(|c| cell(0, c))
                            .filter(|v| !v.is_null() && v.as_str() != Some("-"))
                            .peekable();
                        usize::from(first.peek().is_some() && first.all(Value::is_string))
                    }
                };
                let dimensions = given.unwrap_or_else(|| {
                    if start != 1 {
                        return Vec::new();
                    }
                    (0..wide)
                        .map(|c| match cell(0, c) {
                            Value::Null => String::new(),
                            Value::String(s) => s.clone(),
                            v => Cell::from_json(v).label(),
                        })
                        .collect()
                });
                let row = |r: usize, c: usize| cell(r + start, c);
                let rows = widths.get(start..).unwrap_or_default();
                Dataset::of(wide, rows, row, dimensions)
            }
            _ => Dataset::default(),
        }
    }

    /// A table of `wide` columns, with a row of each of `widths`: one long
    /// row is not to make all the others as wide as itself.
    fn of<'a>(
        wide: usize,
        widths: &[usize],
        cell: impl Fn(usize, usize) -> &'a Value,
        mut dimensions: Vec<String>,
    ) -> Dataset {
        // doGuessOrdinal, over the first five rows of the first five columns.
        let names = (0..wide.min(5))
            .map(|c| {
                (0..widths.len().min(5))
                    .find_map(|r| match cell(r, c) {
                        Value::Number(_) | Value::Bool(_) => Some(Names::Not),
                        Value::String(s) if s.is_empty() || s == "-" => None,
                        Value::String(s) if s.trim().parse::<f64>().is_ok() => Some(Names::Might),
                        Value::String(_) => Some(Names::Must),
                        _ => None,
                    })
                    .unwrap_or(Names::Not)
            })
            .collect();
        if dimensions.len() < wide {
            dimensions.resize(wide, String::new());
        }
        Dataset {
            dimensions,
            rows: (widths.iter().enumerate())
                .map(|(r, wide)| (0..*wide).map(|c| Cell::from_json(cell(r, c))).collect())
                .collect(),
            names,
        }
    }

    /// The column `key` names: a dimension's name or its index.
    fn column(&self, key: &Value) -> Option<usize> {
        match key {
            Value::Number(n) => n
                .as_u64()
                .map(|n| n as usize)
                .filter(|n| *n < self.dimensions.len()),
            Value::String(s) => self.dimensions.iter().position(|d| d == s),
            _ => None,
        }
    }

    /// The columns of a pie's value and name with no `encode`: the first
    /// that holds numbers, and the first beside it that holds words
    /// (`makeSeriesEncodeForNameBased`).
    fn named(&self) -> (Option<usize>, Option<usize>) {
        let called = self.dimensions.iter().position(|d| d == "name");
        let (mut v0, mut n0) = (None, None);
        let (mut v1, mut n1) = (None, None);
        for (i, &guess) in self.names.iter().enumerate() {
            let number = guess == Names::Not;
            if number && v0.is_none() && called != Some(i) {
                v0 = Some(i);
            }
            if n0.is_none_or(|n: usize| n0 == v0 || (!number && self.names[n] == Names::Not)) {
                n0 = Some(i);
            }
            if v0.is_some() && n0.is_some_and(|n| self.names[n] != Names::Not) {
                break;
            }
            if !number {
                if guess == Names::Might && v1.is_none() && called != Some(i) {
                    v1 = Some(i);
                }
                if n1.is_none() || n1 == v1 {
                    n1 = Some(i);
                }
            }
        }
        let (v, n) = if v0.is_some() { (v0, n0) } else { (v1, n1) };
        (v, called.or(n.filter(|_| v.is_some())).or(Some(0)))
    }
}

/// How far each row goes in columns of `lengths`: to the last that has it.
fn across(lengths: impl Iterator<Item = usize>) -> Vec<usize> {
    let mut widths = Vec::new();
    for (c, length) in lengths.enumerate() {
        if widths.len() < length {
            widths.resize(length, 0);
        }
        widths[..length].fill(c + 1);
    }
    widths
}

/// The cell of `row` in column `c`: none where the row was written shorter.
fn cell_of(row: &[Cell], c: usize) -> &Cell {
    row.get(c).unwrap_or(&Cell::Empty)
}

/// Whether `series` takes its items from a dataset: it writes no `data`.
fn reads_dataset(series: &Value) -> bool {
    series.get("data").is_none_or(Value::is_null)
}

/// What a series on a grid reads of its dataset.
#[derive(Clone, Debug, PartialEq)]
pub struct Read {
    table: Rc<Dataset>,
    /// The column of each of an item's values, in the order `Datum::dims`
    /// has them; `None` where the series was told of none.
    cols: Vec<Option<usize>>,
    /// The column of its items' names, where one was given.
    names: Option<usize>,
    /// The column a heatmap was told its values are in.
    value: Option<usize>,
    /// What the series is called when it has no name of its own.
    pub series_name: Option<String>,
}

impl Read {
    pub fn data(&self) -> Vec<Datum> {
        let cell =
            |row: &[Cell], c: Option<usize>| c.map_or(Cell::Empty, |c| cell_of(row, c).clone());
        self.table
            .rows
            .iter()
            .map(|row| Datum {
                dims: self.cols.iter().map(|c| cell(row, *c)).collect(),
                name: self.names.map(|c| cell_of(row, c).label()),
                item: None,
            })
            .collect()
    }

    /// Which of an item's values holds dimension `dimension` of the
    /// dataset; with `None` the one the series was told its values are in,
    /// or the last.
    pub fn place(&self, dimension: Option<usize>) -> Option<usize> {
        let last = self.table.dimensions.len().checked_sub(1);
        let dimension = dimension.or(self.value).or(last)?;
        self.cols.iter().position(|c| *c == Some(dimension))
    }
}

/// An option's datasets, read once for what it says now.
#[derive(Clone, Debug, Default)]
pub struct Tables {
    /// What each series on a grid reads of its dataset, by series index.
    pub reads: BTreeMap<usize, Read>,
    /// The option with `data` written out for the series that are not on a
    /// grid and read a dataset, where there are any: a pie's items are then
    /// read in one way, wherever they come from.
    pub written: Option<Value>,
}

impl Tables {
    pub fn of(option: &Value) -> Tables {
        let mut out = Tables::default();
        let sets = list(option, "dataset");
        if sets.is_empty() {
            return out;
        }
        let mut parsed: BTreeMap<(usize, bool), Rc<Dataset>> = BTreeMap::new();
        // Which column the next series of a dataset takes: with an axis of
        // categories, and without (`DatasetRecord`).
        let mut next: BTreeMap<(usize, bool), [usize; 2]> = BTreeMap::new();
        let mut written: BTreeMap<usize, Value> = BTreeMap::new();
        for (index, series) in list(option, "series").into_iter().enumerate() {
            if !reads_dataset(series) {
                continue;
            }
            let key = (
                num(series, "datasetIndex").unwrap_or(0.0) as usize,
                text(series, "seriesLayoutBy") == Some("row"),
            );
            let Some(set) = sets.get(key.0) else {
                continue;
            };
            let table = parsed
                .entry(key)
                .or_insert_with(|| Rc::new(Dataset::parse(set, key.1)));
            let encode = series.get("encode").filter(|e| e.is_object());
            let kind = text(series, "type").unwrap_or("line");
            if crate::cartesian::is_cartesian(kind) {
                let next = next.entry(key).or_insert([1, 0]);
                out.reads
                    .insert(index, on_a_grid(option, series, kind, table, encode, next));
            } else if let Some(data) = items_of(kind, table, encode) {
                written.insert(index, data);
            }
        }
        if !written.is_empty() {
            out.written = Some(write_data(option, written));
        }
        out
    }
}

/// `option` without its datasets, and with `data` for the series that has
/// some in `written`.
fn write_data(option: &Value, mut written: BTreeMap<usize, Value>) -> Value {
    let mut index = 0;
    let mut series = |s: &Value| {
        let mut s = s.clone();
        if let Some(o) = s.as_object_mut() {
            if let Some(data) = written.remove(&index) {
                o.insert("data".to_owned(), data);
            }
            index += 1;
        }
        s
    };
    let mut out = Map::new();
    for (k, v) in option.as_object().into_iter().flatten() {
        let v = match (k.as_str(), v) {
            ("dataset", _) => continue,
            ("series", Value::Array(all)) => Value::Array(all.iter().map(&mut series).collect()),
            ("series", one) => series(one),
            _ => v.clone(),
        };
        out.insert(k.clone(), v);
    }
    Value::Object(out)
}

/// The columns `encode` gives each of `ways` (what it is called, and how
/// many it takes). One it says nothing of takes the first columns no other
/// has, and one given `-1` takes none (`createDimensions`).
fn encoded(table: &Dataset, encode: &Value, ways: &[(&str, usize)]) -> Vec<Vec<Option<usize>>> {
    let told: Vec<Option<Vec<Option<usize>>>> = ways
        .iter()
        .map(|&(key, count)| {
            let keys = match encode.get(key)? {
                Value::Array(a) => a.iter().collect(),
                one => vec![one],
            };
            if let [Value::Number(n)] = keys[..]
                && n.as_f64().is_some_and(|n| n < 0.0)
            {
                return Some(vec![None; count]);
            }
            let mut cols: Vec<_> = keys.into_iter().map(|k| table.column(k)).collect();
            cols.resize(count, None);
            cols.iter().any(Option::is_some).then_some(cols)
        })
        .collect();
    let mut taken: Vec<usize> = told.iter().flatten().flatten().flatten().copied().collect();
    told.into_iter()
        .zip(ways)
        .map(|(cols, &(_, count))| {
            cols.unwrap_or_else(|| {
                (0..count)
                    .map(|_| {
                        let free = (0..table.dimensions.len()).find(|c| !taken.contains(c))?;
                        taken.push(free);
                        Some(free)
                    })
                    .collect()
            })
        })
        .collect()
}

/// The first column `encode` gives `key`.
fn encoded_one(table: &Dataset, encode: Option<&Value>, key: &str) -> Option<usize> {
    match encode?.get(key)? {
        Value::Array(a) => a.first().and_then(|k| table.column(k)),
        one => table.column(one),
    }
}

/// What a series on a grid reads. `makeSeriesEncodeForAxisCoordSys`: where
/// an axis is one of categories the first column is on it, and each series
/// takes the next ones for the other axis; without such an axis each takes
/// the next columns for both.
fn on_a_grid(
    option: &Value,
    series: &Value,
    kind: &str,
    table: &Rc<Dataset>,
    encode: Option<&Value>,
    next: &mut [usize; 2],
) -> Read {
    let along_x = crate::cartesian::names_along(option, series, true);
    let base_is_y = !along_x && crate::cartesian::names_along(option, series, false);
    let by_name = along_x || base_is_y;
    let several = match kind {
        "candlestick" | "k" => 4,
        "boxplot" => 5,
        _ => 1,
    };
    let wide = table.dimensions.len();
    let column = |c: usize| (c < wide).then_some(c);
    let (cols, mut value) = if kind == "heatmap" {
        // A heatmap has no such defaults: x, y and its value are the first
        // three columns, and a visualMap may read any of the others.
        let none = Value::Null;
        let ways = [("x", 1), ("y", 1), ("value", 1)];
        let mut own = encoded(table, encode.unwrap_or(&none), &ways).concat();
        let value = own[2..].to_vec();
        own.extend(
            (0..wide)
                .filter(|c| !own.contains(&Some(*c)))
                .map(Some)
                .collect::<Vec<_>>(),
        );
        (own, value)
    } else {
        // An item's own order: x and y, or its base and then its values.
        let base_second = several == 1 && base_is_y;
        let (base, values) = if let Some(encode) = encode {
            let (b, v) = if base_is_y { ("y", "x") } else { ("x", "y") };
            let mut got = if base_second {
                let got = encoded(table, encode, &[(v, several), (b, 1)]);
                [got[1].clone(), got[0].clone()]
            } else {
                let got = encoded(table, encode, &[(b, 1), (v, several)]);
                [got[0].clone(), got[1].clone()]
            };
            (got[0][0], std::mem::take(&mut got[1]))
        } else if by_name {
            let from = next[0];
            next[0] += several;
            (column(0), (from..from + several).map(column).collect())
        } else {
            let from = next[1];
            next[1] += 1 + several;
            (
                column(from),
                (from + 1..from + 1 + several).map(column).collect(),
            )
        };
        let mut value = values.clone();
        if encode.is_none() && !by_name {
            value.insert(0, base);
        }
        let cols: Vec<_> = if base_second {
            values.into_iter().chain([base]).collect()
        } else {
            [base].into_iter().chain(values).collect()
        };
        (cols, value)
    };
    if let Some(told) = encoded_one(table, encode, "seriesName") {
        value = vec![Some(told)];
    }
    let called: Vec<&str> = value
        .iter()
        .filter_map(|c| table.dimensions.get((*c)?))
        .map(String::as_str)
        .filter(|d| !d.is_empty())
        .collect();
    Read {
        cols,
        names: encoded_one(table, encode, "itemName"),
        value: encoded_one(table, encode, "value").filter(|_| kind == "heatmap"),
        series_name: (!called.is_empty()).then(|| called.join(" ")),
        table: table.clone(),
    }
}

/// The items of a series that is not on a grid, as its `data` writes them,
/// or none where a series of the kind reads no dataset.
fn items_of(kind: &str, table: &Dataset, encode: Option<&Value>) -> Option<Value> {
    let told = |key: &str| encoded_one(table, encode, key);
    let cell = |row: &[Cell], c: usize| cell_json(cell_of(row, c));
    let names = told("itemName");
    let named = |row: &[Cell], name: Option<usize>, value: Value| match name {
        Some(c) => {
            json!({"name": cell_of(row, c).label(), "value": value})
        }
        None => json!({ "value": value }),
    };
    let one = |value: Option<usize>, name: Option<usize>| {
        let rows = table.rows.iter();
        rows.map(|r| named(r, name, value.map_or(Value::Null, |c| cell(r, c))))
            .collect()
    };
    let wide = table.dimensions.len();
    Some(match kind {
        "pie" | "funnel" => {
            let (value, name) = table.named();
            one(told("value").or(value), names.or(name))
        }
        "gauge" => one(told("value").or(Some(0)), names),
        "radar" | "parallel" => {
            let way = if kind == "radar" { "indicator_" } else { "dim" };
            // The names of a radar's items are none of its indicators.
            let left_out = names.filter(|_| kind == "radar");
            let ways: Vec<Option<usize>> = (0..wide).map(|i| told(&format!("{way}{i}"))).collect();
            let mut free = (0..wide).filter(|c| !ways.contains(&Some(*c)) && left_out != Some(*c));
            let mut cols: Vec<Option<usize>> =
                ways.iter().map(|w| w.or_else(|| free.next())).collect();
            while cols.last() == Some(&None) {
                cols.pop();
            }
            // How many of them a row of each width has: a short one ends early.
            let mut reach = vec![0; wide + 1];
            for (at, c) in cols.iter().enumerate() {
                if let Some(c) = c {
                    reach[c + 1] = at + 1;
                }
            }
            for c in 1..=wide {
                reach[c] = reach[c].max(reach[c - 1]);
            }
            table
                .rows
                .iter()
                .map(|r| {
                    let has = &cols[..reach[r.len().min(wide)]];
                    let value = has.iter().map(|c| c.map_or(Value::Null, |c| cell(r, c)));
                    named(r, names, value.collect())
                })
                .collect()
        }
        _ => return None,
    })
}

/// A cell as an option writes it.
pub fn cell_json(c: &Cell) -> Value {
    match c {
        Cell::Empty => Value::Null,
        Cell::Num(n) => json!(n),
        Cell::Str(s) => json!(s),
    }
}

/// What a series needs from its data.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// `[x, y]` on a grid; `base_is_y` when the category axis is the y axis,
    /// so a list of plain numbers gives `[value, index]`.
    Cartesian { base_is_y: bool },
    /// `[value]`, each item named.
    Named,
    /// Each item a list of `width` numbers, as `[x, open, close, low, high]`.
    Tuple { width: usize },
}

/// A series' values as columns of numbers, handed to the chart beside the
/// option rather than written in it: a series of a million points was a
/// million small JSON arrays in the option, most of a large chart's memory.
/// Item `i` is `[x[i], y[i]]`, or `y[i]` alone without `x`, as if `data`
/// were written so; a value that is not finite is an empty cell (`'-'`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SeriesColumns {
    pub x: Option<Rc<[f64]>>,
    pub y: Rc<[f64]>,
    /// The columns stream from a store (a `ChartData`) rather than being
    /// numbers the series writes inline: an axis over them holds by default.
    pub streams: bool,
}

impl SeriesColumns {
    pub fn len(&self) -> usize {
        self.y.len().max(self.x.as_ref().map_or(0, |x| x.len()))
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The items, as [`series_data`] reads them from the same values written inline.
    pub fn data(&self, shape: Shape) -> Vec<Datum> {
        let cell = |c: Option<&f64>| match c {
            Some(v) if v.is_finite() => Cell::Num(*v),
            _ => Cell::Empty,
        };
        (0..self.len())
            .map(|i| {
                let y = cell(self.y.get(i));
                let index = Cell::Num(i as f64);
                let dims = match (&self.x, shape) {
                    (Some(x), Shape::Tuple { width: 3 }) => {
                        Dims::Row(vec![index, cell(x.get(i)), y])
                    }
                    (Some(x), _) => Dims::Pair([cell(x.get(i)), y]),
                    (None, Shape::Cartesian { base_is_y: true }) => Dims::Pair([y, index]),
                    (None, Shape::Named) => Dims::Row(vec![y]),
                    (None, _) => Dims::Pair([index, y]),
                };
                Datum {
                    dims,
                    name: None,
                    item: None,
                }
            })
            .collect()
    }
}

/// The items `series` writes itself.
pub fn series_data(series: &Value, shape: Shape) -> Vec<Datum> {
    match series.get("data") {
        Some(Value::Array(items)) => items
            .iter()
            .enumerate()
            .map(|(i, v)| inline(i, v, shape))
            .collect(),
        _ => Vec::new(),
    }
}

fn inline(i: usize, v: &Value, shape: Shape) -> Datum {
    // Read in place: a large series has an item per point, and a copy of
    // each was most of the cost of reading it.
    static NULL: Value = Value::Null;
    let (value, name, item) = match v {
        Value::Object(o) => (
            o.get("value").unwrap_or(&NULL),
            o.get("name").map(|n| Cell::from_json(n).label()),
            Some(v.clone()),
        ),
        v => (v, None, None),
    };
    let index = Cell::Num(i as f64);
    let dims = match (value, shape) {
        (Value::Array(a), _) => a.iter().map(Cell::from_json).collect(),
        (v, Shape::Cartesian { base_is_y: false }) => Dims::Pair([index, Cell::from_json(v)]),
        (v, Shape::Cartesian { base_is_y: true }) => Dims::Pair([Cell::from_json(v), index]),
        (v, Shape::Named) => Dims::Row(vec![Cell::from_json(v)]),
        (v, Shape::Tuple { .. }) => Dims::Pair([index, Cell::from_json(v)]),
    };
    let dims = match shape {
        // A tuple written without its x gets its index as x.
        Shape::Tuple { width } if dims.len() + 1 == width => std::iter::once(Cell::Num(i as f64))
            .chain(dims.iter().cloned())
            .collect(),
        _ => dims,
    };
    Datum { dims, name, item }
}

/// `lttbDownSample`: the indices of about `count / rate` points that keep
/// the line's shape, using each point's index as its x.
pub fn lttb(values: &[Option<f64>], rate: usize) -> Vec<usize> {
    let len = values.len();
    if rate <= 1 || len <= 2 {
        return (0..len).collect();
    }
    let frame = rate;
    let mut out = vec![0];
    let mut a = 0usize;
    let mut i = 1usize;
    while i < len - 1 {
        let next_start = (i + frame).min(len - 1);
        let next_end = (i + 2 * frame).min(len);
        let (mut ax, mut ay, mut n) = (0.0, 0.0, 0.0);
        for (j, v) in values.iter().enumerate().take(next_end).skip(next_start) {
            if let Some(v) = v {
                ax += j as f64;
                ay += v;
                n += 1.0;
            }
        }
        if n > 0.0 {
            ax /= n;
            ay /= n;
        } else {
            ax = next_start as f64;
            ay = values[a].unwrap_or(0.0);
        }
        let end = (i + frame).min(len - 1);
        let pa = (a as f64, values[a].unwrap_or(0.0));
        let mut best = None;
        let mut best_area = -1.0;
        let mut nan_index = None;
        for (j, v) in values.iter().enumerate().take(end).skip(i) {
            match v {
                Some(y) => {
                    let area = ((pa.0 - ax) * (y - pa.1) - (pa.0 - j as f64) * (ay - pa.1)).abs();
                    if area > best_area {
                        best_area = area;
                        best = Some(j);
                    }
                }
                None => nan_index = nan_index.or(Some(j)),
            }
        }
        // A gap keeps one of its points, so the line still breaks there.
        if let Some(n) = nan_index {
            out.push(n);
        }
        if let Some(b) = best {
            out.push(b);
            a = b;
        }
        i += frame;
    }
    out.push(len - 1);
    out.sort_unstable();
    out.dedup();
    out
}

/// `minmaxDownSample`: in each frame of `rate` points, its lowest and highest.
pub fn minmax(values: &[Option<f64>], rate: usize) -> Vec<usize> {
    if rate <= 1 {
        return (0..values.len()).collect();
    }
    let mut out = Vec::new();
    for start in (0..values.len()).step_by(rate) {
        let end = (start + rate).min(values.len());
        let mut lo: Option<(usize, f64)> = None;
        let mut hi: Option<(usize, f64)> = None;
        for (j, v) in values.iter().enumerate().take(end).skip(start) {
            if let Some(v) = v {
                if lo.is_none_or(|(_, l)| *v < l) {
                    lo = Some((j, *v));
                }
                if hi.is_none_or(|(_, h)| *v > h) {
                    hi = Some((j, *v));
                }
            }
        }
        let mut pair: Vec<usize> = [lo, hi].into_iter().flatten().map(|(j, _)| j).collect();
        pair.sort_unstable();
        pair.dedup();
        out.extend(pair);
    }
    out
}

/// Frames of `rate` points each folded to one value (`average`, `sum`,
/// `max`, `min`), kept at the frame's first index.
pub fn fold(values: &[Option<f64>], rate: usize, how: &str) -> Vec<(usize, Option<f64>)> {
    let mut out = Vec::new();
    for start in (0..values.len()).step_by(rate.max(1)) {
        let end = (start + rate.max(1)).min(values.len());
        let vs: Vec<f64> = values[start..end].iter().flatten().copied().collect();
        let v = if vs.is_empty() {
            None
        } else {
            Some(match how {
                "sum" => vs.iter().sum(),
                "max" => vs.iter().copied().fold(f64::MIN, f64::max),
                "min" => vs.iter().copied().fold(f64::MAX, f64::min),
                _ => vs.iter().sum::<f64>() / vs.len() as f64,
            })
        };
        out.push((start, v));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the series of `option` read of its datasets: each item's cells
    /// as text.
    fn read(option: Value) -> Vec<Vec<String>> {
        let t = Tables::of(&option);
        let rows = |r: &Read| {
            let items = r.data();
            let text = |d: &Datum| d.dims.iter().map(Cell::label).collect::<Vec<_>>().join(" ");
            items.iter().map(text).collect()
        };
        t.reads.values().map(rows).collect()
    }

    /// The `data` written for the one series of `option`.
    fn written(option: Value) -> Value {
        let t = Tables::of(&option);
        t.written
            .map_or(Value::Null, |o| o["series"]["data"].clone())
    }

    #[test]
    fn plain_numbers_take_their_index_on_the_category_axis() {
        let s = json!({"data": [5, "-", 7]});
        let d = series_data(&s, Shape::Cartesian { base_is_y: false });
        assert_eq!(d[0].dims, vec![Cell::Num(0.0), Cell::Num(5.0)]);
        assert_eq!(d[1].dims[1], Cell::Empty);
        let d = series_data(&s, Shape::Cartesian { base_is_y: true });
        assert_eq!(d[2].dims, vec![Cell::Num(7.0), Cell::Num(2.0)]);
    }

    #[test]
    fn a_dataset_with_a_header_row_feeds_one_series_per_column() {
        let o = json!({
            "dataset": {"source": [["product", "2015", "2016"], ["Matcha", 43.3, 85.8], ["Milk", 83.1, 73.4]]},
            "series": [{"type": "bar"}, {"type": "bar"}],
        });
        let t = Tables::of(&o);
        assert_eq!(t.reads[&1].series_name.as_deref(), Some("2016"));
        assert_eq!(read(o)[1], ["Matcha 85.8", "Milk 73.4"]);
    }

    #[test]
    fn each_series_takes_the_next_columns_whatever_its_type_and_its_grid() {
        let table = json!({"source": [["day", "o", "c", "l", "h", "n"], ["Mon", 1, 2, 3, 4, 5]]});
        let all = read(json!({
            "dataset": table,
            "xAxis": [{"type": "category"}, {"type": "category", "gridIndex": 1}],
            "yAxis": [{}, {"gridIndex": 1}],
            "series": [{"type": "candlestick"}, {"type": "bar", "xAxisIndex": 1, "yAxisIndex": 1}],
        }));
        assert_eq!(all, [["Mon 1 2 3 4"], ["Mon 5"]]);
        // One that says what it reads leaves the next column to the others.
        let all = read(json!({
            "dataset": table,
            "series": [{"type": "line", "encode": {"x": "day", "y": "h"}}, {"type": "line"}],
        }));
        assert_eq!(all, [["Mon 4"], ["Mon 1"]]);
        // Along a y axis of names.
        let lying = json!({"type": "bar", "data": null});
        let all = read(json!({
            "dataset": table, "xAxis": {"type": "value"}, "yAxis": {"type": "category"},
            "series": [lying, lying],
        }));
        assert_eq!(all, [["1 Mon"], ["2 Mon"]]);
    }

    #[test]
    fn without_an_axis_of_names_each_series_takes_a_pair_of_columns() {
        let o = json!({
            "dataset": {"source": [["a", "b", "c", "d"], [1, 2, 3, 4]]},
            "xAxis": {}, "yAxis": {},
            "series": [{"type": "scatter"}, {"type": "scatter"}],
        });
        assert_eq!(Tables::of(&o).reads[&1].series_name.as_deref(), Some("c d"));
        assert_eq!(read(o), [["1 2"], ["3 4"]]);
    }

    #[test]
    fn encode_picks_columns_by_name() {
        let table = json!({"source": [{"amount": 3, "name": "a", "score": 9}]});
        let of = |encode: Value| read(json!({"dataset": table, "series": {"encode": encode}}));
        assert_eq!(of(json!({"x": "amount", "y": "score"})), [["3 9"]]);
        // What it leaves out is the first column no other way has.
        assert_eq!(of(json!({"y": 0})), [["a 3"]]);
        assert_eq!(of(json!({"x": 2, "y": -1})), [["9 -"]]);
    }

    #[test]
    fn encode_picks_each_value_of_a_candlestick_and_a_boxplot() {
        let table = json!({"source": [["a", "b", "c", "d", "e", "day"], [1, 2, 3, 4, 5, "Mon"]]});
        let of = |kind: &str, y: Value| {
            let series = json!({"type": kind, "encode": {"x": "day", "y": y}});
            read(json!({"dataset": table, "series": series}))
        };
        assert_eq!(
            of("candlestick", json!(["d", "c", "b", "a"])),
            [["Mon 4 3 2 1"]]
        );
        assert_eq!(of("boxplot", json!([4, 3, 2, 1, 0])), [["Mon 5 4 3 2 1"]]);
        assert_eq!(of("candlestick", json!(["d", "c"])), [["Mon 4 3 - -"]]);
        let lying = json!({"type": "candlestick", "encode": {"y": "day", "x": [3, 2, 1, 0]}});
        let all = read(json!({
            "dataset": table, "xAxis": {}, "yAxis": {"type": "category"}, "series": lying,
        }));
        assert_eq!(all, [["Mon 4 3 2 1"]]);
    }

    #[test]
    fn a_heatmap_reads_x_y_and_its_value() {
        let table = json!({"source": [["day", "hour", "n", "more"], ["Mon", "8", 5, 6]]});
        let axes = json!({"type": "category"});
        let of = |series: Value| {
            let o = json!({"dataset": table, "xAxis": axes, "yAxis": axes, "series": series});
            let place = Tables::of(&o).reads[&0].place(None);
            (read(o).concat().concat(), place)
        };
        assert_eq!(
            of(json!({"type": "heatmap"})),
            ("Mon 8 5 6".to_owned(), Some(3))
        );
        let told = json!({"type": "heatmap", "encode": {"x": "hour", "y": "day", "value": "more"}});
        assert_eq!(of(told), ("8 Mon 6 5".to_owned(), Some(2)));
        // Told of a column that is not the last, it is coloured by that one.
        let told = json!({"type": "heatmap", "encode": {"value": "n"}});
        assert_eq!(of(told), ("Mon 8 5 6".to_owned(), Some(2)));
    }

    #[test]
    fn a_pie_names_its_items_from_the_words_and_sizes_them_from_the_numbers() {
        let of = |source: Value, series: Value| {
            written(json!({"dataset": {"source": source}, "series": series}))
        };
        let ab = json!([{"name": "A", "value": 1.0}, {"name": "B", "value": 2.0}]);
        let pie = json!({"type": "pie"});
        assert_eq!(
            of(json!([["kind", "n"], ["A", 1], ["B", 2]]), pie.clone()),
            ab
        );
        assert_eq!(
            of(json!([["n", "kind"], [1, "A"], [2, "B"]]), pie.clone()),
            ab
        );
        assert_eq!(
            of(
                json!([{"name": "A", "n": 1}, {"name": "B", "n": 2}]),
                pie.clone()
            ),
            ab
        );
        // Years written as words name the items, not size them.
        let years = json!([["year", "n"], ["2015", 1], ["2016", 2]]);
        assert_eq!(of(years, pie)[1], json!({"name": "2016", "value": 2.0}));
        let table = json!([["kind", "n", "m"], ["A", 1, 3]]);
        let told = json!({"type": "funnel", "encode": {"itemName": "kind", "value": "m"}});
        assert_eq!(of(table, told), json!([{"name": "A", "value": 3.0}]));
    }

    #[test]
    fn a_gauge_a_radar_and_a_parallel_read_a_dataset_too() {
        let table = json!({"source": [["kind", "n", "m"], ["A", 1, 3]]});
        let of = |series: Value| written(json!({"dataset": table, "series": series}));
        let gauge = json!({"type": "gauge", "encode": {"itemName": "kind", "value": "m"}});
        assert_eq!(of(gauge), json!([{"name": "A", "value": 3.0}]));
        let radar = json!({"type": "radar", "encode": {"itemName": "kind"}});
        assert_eq!(of(radar), json!([{"name": "A", "value": [1.0, 3.0]}]));
        assert_eq!(
            of(json!({"type": "parallel"})),
            json!([{"value": ["A", 1.0, 3.0]}])
        );
        let turned = json!({"type": "parallel", "encode": {"dim0": "m"}});
        assert_eq!(of(turned), json!([{"value": [3.0, "A", 1.0]}]));
        // A row ends where it was written to end, and in the order told.
        let ragged = json!({"source": [["A", 1, 3], ["B"], ["C", 2]], "sourceHeader": false});
        let of_ragged = |series: Value| written(json!({"dataset": ragged, "series": series}));
        assert_eq!(
            of_ragged(json!({"type": "parallel"})),
            json!([{"value": ["A", 1.0, 3.0]}, {"value": ["B"]}, {"value": ["C", 2.0]}])
        );
        assert_eq!(
            of_ragged(json!({"type": "parallel", "encode": {"dim0": 1, "dim1": 0}})),
            json!([
                {"value": [1.0, "A", 3.0]},
                {"value": [null, "B"]},
                {"value": [2.0, "C"]},
            ])
        );
        // ECharts gives these no dataset.
        for kind in ["graph", "tree", "treemap", "sunburst", "sankey"] {
            assert_eq!(of(json!({"type": kind})), Value::Null, "{kind}");
        }
    }

    #[test]
    fn a_header_is_as_many_lines_as_are_said() {
        let source = json!([["a", "b"], ["x", "y"], ["Mon", 3]]);
        let of = |header: Value| {
            let d = Dataset::parse(&json!({"source": source, "sourceHeader": header}), false);
            (d.rows.len(), d.dimensions[1].clone())
        };
        assert_eq!(of(json!(0)), (3, String::new()));
        assert_eq!(of(json!(1)), (2, "b".to_owned()));
        assert_eq!(of(json!(2)), (1, String::new()));
        assert_eq!(of(json!(9)), (0, String::new()));
        assert_eq!(of(json!(true)), (2, "b".to_owned()));
        assert_eq!(of(json!("auto")), (2, "b".to_owned()));
        assert_eq!(of(json!(false)), (3, String::new()));
        // Dimensions given by hand name the columns; the header is no item.
        let d = Dataset::parse(&json!({"source": source, "dimensions": ["p", "q"]}), false);
        assert_eq!((d.rows.len(), &*d.dimensions[1]), (2, "q"));
    }

    #[test]
    fn a_dataset_reads_by_row_by_key_and_by_column() {
        let by_row = json!({"source": [["", "Tea", "Cake"], ["sales", 30, 50]]});
        let d = Dataset::parse(&by_row, true);
        assert_eq!(d.dimensions, ["", "sales"]);
        assert_eq!(d.rows[1], [Cell::Str("Cake".into()), Cell::Num(50.0)]);
        // A key only a later object has is a column as well.
        let d = Dataset::parse(&json!({"source": [{"a": 1}, {"a": 2, "b": 3}]}), false);
        assert_eq!(d.dimensions, ["a", "b"]);
        assert_eq!(d.rows[1], [Cell::Num(2.0), Cell::Num(3.0)]);
        let d = Dataset::parse(&json!({"source": {"a": [1, 2], "b": [3]}}), false);
        let num = |cells: &[f64]| cells.iter().copied().map(Cell::Num).collect::<Vec<_>>();
        assert_eq!(d.rows, [num(&[1.0, 3.0]), num(&[2.0])]);
    }

    #[test]
    fn one_long_row_leaves_the_others_as_they_were_written() {
        let widths = |source: Value, by_row: bool| {
            let d = Dataset::parse(&json!({"source": source, "sourceHeader": false}), by_row);
            d.rows.iter().map(Vec::len).collect::<Vec<_>>()
        };
        let long: Vec<f64> = vec![1.0; 50];
        assert_eq!(widths(json!([[1, 2], long, [3]]), false), [2, 50, 1]);
        assert_eq!(widths(json!([[1, 2, 3], [4], [5, 6]]), true), [3, 3, 1]);
        assert_eq!(widths(json!({"a": [1, 2, 3], "b": [4]}), false), [2, 1, 1]);
        let of: serde_json::Map<_, _> = (0..50).map(|k| (format!("k{k:02}"), json!(k))).collect();
        assert_eq!(
            widths(json!([{"k00": 1}, of, {"k01": 1}, {}]), false),
            [1, 50, 2, 0]
        );
        // What a short row leaves out is a missing value all the same.
        let read = json!({"dataset": {"source": [["A", 1, 2], ["B"]], "sourceHeader": false}});
        let mut c = crate::Chart::new();
        c.replace_option(json!({
            "xAxis": {"type": "category"}, "yAxis": {}, "dataset": read["dataset"],
            "series": [{"type": "bar"}, {"type": "bar"}],
        }));
        c.build(
            (400.0, 300.0),
            &crate::scene::Estimate,
            crate::Anim::default(),
        );
        assert_eq!(c.describe()["axes"][0]["ticks"], json!(["A", "B"]));
        assert_eq!(c.layout().all_hits().count(), 2);
    }

    #[test]
    fn lttb_keeps_the_ends_and_the_peak() {
        let mut v: Vec<Option<f64>> = (0..1000).map(|i| Some((i as f64 / 50.0).sin())).collect();
        v[500] = Some(10.0);
        let idx = lttb(&v, 10);
        assert_eq!(idx.first(), Some(&0));
        assert_eq!(idx.last(), Some(&999));
        assert!(idx.contains(&500));
        assert!(idx.len() < 120);
    }

    #[test]
    fn minmax_keeps_each_frames_extremes() {
        let v = vec![Some(1.0), Some(5.0), Some(3.0), Some(0.0)];
        assert_eq!(minmax(&v, 2), vec![0, 1, 2, 3]);
        assert_eq!(minmax(&v, 4), vec![1, 3]);
    }
}
