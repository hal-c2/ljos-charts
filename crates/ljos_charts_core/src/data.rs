//! A series' data: written inline or taken from a dataset through `encode`,
//! and sampled down when it has more points than pixels.
//!
//! Ported from ECharts `src/data/Source.ts` and `src/data/helper/sourceHelper.ts`
//! (`detectSourceFormat`, `makeSeriesEncodeForAxisCoordSys`,
//! `makeSeriesEncodeForNameBased`), `src/data/SeriesData.ts` (`lttbDownSample`,
//! `minmaxDownSample`, `downSample`) and `src/processor/dataSample.ts`.

use crate::option::{at, list};
use serde_json::Value;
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

/// A dataset's table, with its columns named.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Dataset {
    pub dimensions: Vec<String>,
    /// Rows of cells, one per item.
    pub rows: Vec<Vec<Cell>>,
}

impl Dataset {
    /// `dataset.source` as a table: an array of rows (the first a header row
    /// when it is all names) or an array of objects.
    pub fn parse(dataset: &Value) -> Dataset {
        let Some(Value::Array(source)) = dataset.get("source") else {
            return Dataset::default();
        };
        let mut dimensions: Vec<String> = match dataset.get("dimensions") {
            Some(Value::Array(d)) => d
                .iter()
                .map(|d| match d {
                    Value::String(s) => s.clone(),
                    v => v
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned(),
                })
                .collect(),
            _ => Vec::new(),
        };
        let mut rows = Vec::new();
        if source.first().is_some_and(Value::is_object) {
            if dimensions.is_empty()
                && let Some(Value::Object(first)) = source.first()
            {
                dimensions = first.keys().cloned().collect();
            }
            for obj in source {
                rows.push(
                    dimensions
                        .iter()
                        .map(|d| obj.get(d).map_or(Cell::Empty, Cell::from_json))
                        .collect(),
                );
            }
        } else {
            let header = match dataset.get("sourceHeader") {
                Some(Value::Bool(b)) => *b,
                // detectSourceFormat: a first row of names is a header.
                _ => {
                    dimensions.is_empty()
                        && source.first().and_then(Value::as_array).is_some_and(|r| {
                            // Names are written as strings, even "2015"; data rows hold numbers.
                            r.len() > 1
                                && r.iter().all(Value::is_string)
                                && source
                                    .get(1)
                                    .and_then(Value::as_array)
                                    .is_none_or(|n| n.iter().any(|c| !c.is_string()))
                        })
                }
            };
            let mut iter = source.iter();
            if header && let Some(Value::Array(h)) = iter.next() {
                dimensions = h.iter().map(|c| Cell::from_json(c).label()).collect();
            }
            for row in iter {
                if let Value::Array(r) = row {
                    rows.push(r.iter().map(Cell::from_json).collect());
                }
            }
        }
        let width = rows
            .iter()
            .map(Vec::len)
            .max()
            .unwrap_or(0)
            .max(dimensions.len());
        while dimensions.len() < width {
            dimensions.push(String::new());
        }
        Dataset { dimensions, rows }
    }

    /// `seriesLayoutBy: 'row'`: rows read as columns.
    pub fn transposed(&self) -> Dataset {
        let cols = self.dimensions.len();
        let mut rows = vec![Vec::new(); cols.saturating_sub(1)];
        let mut dimensions = vec![self.dimensions.first().cloned().unwrap_or_default()];
        for r in &self.rows {
            dimensions.push(r.first().map(Cell::label).unwrap_or_default());
        }
        for (c, row) in rows.iter_mut().enumerate() {
            row.push(Cell::Str(
                self.dimensions.get(c + 1).cloned().unwrap_or_default(),
            ));
            for r in &self.rows {
                row.push(r.get(c + 1).cloned().unwrap_or(Cell::Empty));
            }
        }
        Dataset { dimensions, rows }
    }

    /// The column `key` names: a dimension's name or its index.
    pub fn column(&self, key: &Value) -> Option<usize> {
        let key = match key {
            Value::Array(a) => a.first()?,
            k => k,
        };
        match key {
            Value::Number(n) => n.as_u64().map(|n| n as usize),
            Value::String(s) => self.dimensions.iter().position(|d| d == s),
            _ => None,
        }
    }
}

/// All datasets of an option, with `seriesLayoutBy` left to the series.
pub fn datasets(option: &Value) -> Vec<Dataset> {
    list(option, "dataset")
        .into_iter()
        .map(Dataset::parse)
        .collect()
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

/// The items of `series`, `nth` of the series that read `datasets`.
pub fn series_data(series: &Value, datasets: &[Dataset], shape: Shape, nth: usize) -> Vec<Datum> {
    match series.get("data") {
        Some(Value::Array(items)) => items
            .iter()
            .enumerate()
            .map(|(i, v)| inline(i, v, shape))
            .collect(),
        _ => from_dataset(series, datasets, shape, nth),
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

fn from_dataset(series: &Value, datasets: &[Dataset], shape: Shape, nth: usize) -> Vec<Datum> {
    let index = at(series, "datasetIndex")
        .and_then(Value::as_u64)
        .unwrap_or(0) as usize;
    let Some(ds) = datasets.get(index) else {
        return Vec::new();
    };
    let ds = if at(series, "seriesLayoutBy").and_then(Value::as_str) == Some("row") {
        ds.transposed()
    } else {
        ds.clone()
    };
    let encode = series.get("encode");
    let col = |keys: &[&str], default: usize| {
        keys.iter()
            .find_map(|k| encode.and_then(|e| e.get(*k)).and_then(|k| ds.column(k)))
            .unwrap_or(default)
    };
    let cols: Vec<usize> = match shape {
        // makeSeriesEncodeForAxisCoordSys: the first column is the category,
        // and each series takes the next value column.
        Shape::Cartesian { base_is_y } => {
            let base = col(if base_is_y { &["y"] } else { &["x"] }, 0);
            let value = col(if base_is_y { &["x"] } else { &["y"] }, 1 + nth);
            if base_is_y {
                vec![value, base]
            } else {
                vec![base, value]
            }
        }
        Shape::Named => vec![col(&["value"], 1 + nth)],
        Shape::Tuple { width } => (0..width).collect(),
    };
    let name_col = encode
        .and_then(|e| e.get("itemName"))
        .and_then(|k| ds.column(k))
        .or(matches!(shape, Shape::Named).then_some(0));
    ds.rows
        .iter()
        .map(|row| Datum {
            dims: cols
                .iter()
                .map(|c| row.get(*c).cloned().unwrap_or(Cell::Empty))
                .collect(),
            name: name_col.and_then(|c| row.get(c)).map(Cell::label),
            item: None,
        })
        .collect()
}

/// The dataset column a series' value comes from, for its default name.
pub fn dataset_series_name(
    series: &Value,
    datasets: &[Dataset],
    shape: Shape,
    nth: usize,
) -> Option<String> {
    if series.get("data").is_some() {
        return None;
    }
    let index = at(series, "datasetIndex")
        .and_then(Value::as_u64)
        .unwrap_or(0) as usize;
    let ds = datasets.get(index)?;
    let ds = if at(series, "seriesLayoutBy").and_then(Value::as_str) == Some("row") {
        ds.transposed()
    } else {
        ds.clone()
    };
    let encode = series.get("encode");
    let key = match shape {
        Shape::Cartesian { base_is_y } => {
            encode.and_then(|e| e.get(if base_is_y { "x" } else { "y" }))
        }
        Shape::Named => encode.and_then(|e| e.get("value")),
        Shape::Tuple { .. } => None,
    };
    let col = key.and_then(|k| ds.column(k)).unwrap_or(1 + nth);
    ds.dimensions.get(col).filter(|d| !d.is_empty()).cloned()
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
    use serde_json::json;

    #[test]
    fn plain_numbers_take_their_index_on_the_category_axis() {
        let s = json!({"data": [5, "-", 7]});
        let d = series_data(&s, &[], Shape::Cartesian { base_is_y: false }, 0);
        assert_eq!(d[0].dims, vec![Cell::Num(0.0), Cell::Num(5.0)]);
        assert_eq!(d[1].dims[1], Cell::Empty);
        let d = series_data(&s, &[], Shape::Cartesian { base_is_y: true }, 0);
        assert_eq!(d[2].dims, vec![Cell::Num(7.0), Cell::Num(2.0)]);
    }

    #[test]
    fn a_dataset_with_a_header_row_feeds_one_series_per_column() {
        let o = json!({"dataset": {"source": [["product", "2015", "2016"], ["Matcha", 43.3, 85.8], ["Milk", 83.1, 73.4]]}});
        let ds = datasets(&o);
        assert_eq!(ds[0].dimensions, vec!["product", "2015", "2016"]);
        let d = series_data(
            &json!({"type": "bar"}),
            &ds,
            Shape::Cartesian { base_is_y: false },
            1,
        );
        assert_eq!(d[1].dims, vec![Cell::Str("Milk".into()), Cell::Num(73.4)]);
        assert_eq!(
            dataset_series_name(&json!({}), &ds, Shape::Cartesian { base_is_y: false }, 1)
                .as_deref(),
            Some("2016")
        );
    }

    #[test]
    fn encode_picks_columns_by_name() {
        let o = json!({"dataset": {"source": [{"name": "a", "amount": 3, "score": 9}]}});
        let ds = datasets(&o);
        let d = series_data(
            &json!({"encode": {"x": "amount", "y": "score"}}),
            &ds,
            Shape::Cartesian { base_is_y: false },
            0,
        );
        assert_eq!(d[0].dims, vec![Cell::Num(3.0), Cell::Num(9.0)]);
    }

    #[test]
    fn a_pie_names_items_from_the_first_column() {
        let o = json!({"dataset": {"source": [["kind", "n"], ["A", 1], ["B", 2]]}});
        let d = series_data(&json!({"type": "pie"}), &datasets(&o), Shape::Named, 0);
        assert_eq!(d[1].name.as_deref(), Some("B"));
        assert_eq!(d[1].dims, vec![Cell::Num(2.0)]);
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
