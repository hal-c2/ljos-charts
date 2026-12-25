//! `fromOption`: an ECharts option, as JSON, written as the elements of a
//! `Chart`. It is for bringing an existing chart over once, not for running
//! one: what it writes is ordinary QML that binds and updates like any other,
//! and it refuses any key it has no typed property for, naming it, rather
//! than carry it along as text.
//!
//! The option's keys are those of Apache ECharts' `src/model/Global.ts`
//! (`ECUnitOption`) and each series' and component's `defaultOption`. Not
//! affiliated with or endorsed by the Apache Software Foundation.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use serde_json::{Map, Value as Json};

use crate::elements::{Description, Kind, descriptions};

/// What stops an option from being imported.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ImportError {
    #[error("the option is not an object")]
    NotAnObject,
    /// Keys with no typed property, each with where it is.
    #[error("no typed property for {}", .0.join(", "))]
    Unknown(Vec<String>),
}

/// `option` as a `root { … }` block of QML elements, indented by `indent`
/// spaces at each level.
pub fn from_option(option: &Json, root: &str) -> Result<String, ImportError> {
    let o = option.as_object().ok_or(ImportError::NotAnObject)?;
    let mut w = Writer::default();
    let ids = referenced(o);
    let mut lines: Vec<String> = Vec::new();
    for (key, v) in o {
        match key.as_str() {
            "color" => lines.push(format!("palette: {}", literal(v, Kind::Texts))),
            "backgroundColor" => lines.push(format!("backgroundColor: {}", literal(v, Kind::Text))),
            // The entrance and the changes are the app's to animate, through
            // `reveal` and `morph`; a chart that is not animated leaves them be.
            "animation" => {}
            _ => {}
        }
    }
    let order = [
        "title",
        "legend",
        "tooltip",
        "grid",
        "xAxis",
        "yAxis",
        "radar",
        "parallel",
        "parallelAxis",
        "dataZoom",
        "visualMap",
        "dataset",
        "series",
    ];
    for key in o.keys() {
        if !order.contains(&key.as_str())
            && !["color", "backgroundColor", "animation"].contains(&key.as_str())
        {
            w.unknown.push(key.clone());
        }
    }
    let has_dataset = o.get("dataset").is_some_and(|d| !list(d).is_empty());
    let has_x = o.get("xAxis").is_some_and(|d| !list(d).is_empty());
    let mut body: Vec<Vec<String>> = Vec::new();
    for slot in order {
        let Some(v) = o.get(slot) else { continue };
        for (i, item) in list(v).iter().enumerate() {
            let at = if v.is_array() {
                format!("{slot}[{i}]")
            } else {
                slot.to_owned()
            };
            let Some(item) = item.as_object() else {
                w.unknown.push(at);
                continue;
            };
            let el = Element {
                slot,
                index: i,
                at: &at,
                obj: item,
                ids: &ids,
                has_dataset,
                has_x,
            };
            if let Some(out) = el.write(&mut w) {
                body.push(out);
            }
        }
    }
    if !w.unknown.is_empty() {
        return Err(ImportError::Unknown(w.unknown));
    }
    let mut s = format!("{root} {{\n");
    for l in &lines {
        let _ = writeln!(s, "    {l}");
    }
    for el in body {
        if el.len() == 1 {
            let _ = writeln!(s, "    {} {{}}", el[0]);
            continue;
        }
        let _ = writeln!(s, "    {} {{", el[0]);
        for l in &el[1..] {
            let _ = writeln!(s, "        {l}");
        }
        s.push_str("    }\n");
    }
    s.push_str("}\n");
    Ok(s)
}

#[derive(Default)]
struct Writer {
    unknown: Vec<String>,
}

/// The elements other elements name by index, which get ids.
fn referenced(o: &Map<String, Json>) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for slot in ["series", "dataZoom", "xAxis", "yAxis", "parallelAxis"] {
        for item in o.get(slot).map(list).unwrap_or_default() {
            let Some(item) = item.as_object() else {
                continue;
            };
            for (key, target) in [
                ("xAxisIndex", "xAxis"),
                ("yAxisIndex", "yAxis"),
                ("gridIndex", "grid"),
                ("radarIndex", "radar"),
                ("parallelIndex", "parallel"),
                ("datasetIndex", "dataset"),
            ] {
                // An index of what the option leaves out, `gridIndex: 0` with
                // no `grid`, is the one there always is.
                let written = o.get(target).map_or(0, |t| list(t).len()) as u64;
                out.extend(
                    indices(item.get(key))
                        .iter()
                        .filter(|i| **i < written)
                        .map(|i| format!("{target}{i}")),
                );
            }
            // A series with no data of its own reads the first dataset.
            if slot == "series" && o.contains_key("dataset") && !item.contains_key("data") {
                out.insert("dataset0".into());
            }
        }
    }
    out
}

fn indices(v: Option<&Json>) -> Vec<u64> {
    match v {
        Some(Json::Number(n)) => n.as_u64().into_iter().collect(),
        Some(Json::Array(a)) => a.iter().filter_map(Json::as_u64).collect(),
        _ => Vec::new(),
    }
}

fn list(v: &Json) -> Vec<Json> {
    match v {
        Json::Array(a) => a.clone(),
        other => vec![other.clone()],
    }
}

struct Element<'a> {
    slot: &'static str,
    index: usize,
    at: &'a str,
    obj: &'a Map<String, Json>,
    ids: &'a BTreeSet<String>,
    has_dataset: bool,
    has_x: bool,
}

impl Element<'_> {
    fn description(&self) -> Option<&'static Description> {
        let ty = self.obj.get("type").and_then(Json::as_str);
        // An axis with categories is one of categories, as ECharts takes it.
        let axis = if self.obj.contains_key("data") {
            "category"
        } else {
            "value"
        };
        let (slot, kind) = match self.slot {
            "xAxis" | "yAxis" => ("axis", Some(ty.unwrap_or(axis))),
            "series" => ("series", Some(ty.unwrap_or("line"))),
            "visualMap" => {
                let piecewise = ty == Some("piecewise")
                    || (ty.is_none()
                        && ["pieces", "splitNumber", "categories"]
                            .iter()
                            .any(|k| self.obj.contains_key(*k)));
                (
                    "visualMap",
                    Some(if piecewise { "piecewise" } else { "continuous" }),
                )
            }
            s => (s, None),
        };
        descriptions()
            .into_iter()
            .find(|d| d.slot == slot && (kind.is_none() || d.kind == kind) && d.qml != "AreaSeries")
    }

    /// The element's lines: its type name first, then each property.
    fn write(&self, w: &mut Writer) -> Option<Vec<String>> {
        let Some(d) = self.description() else {
            w.unknown.push(format!("{}.type", self.at));
            return None;
        };
        let mut out = vec![d.qml.to_owned()];
        let mut used: Vec<String> = Vec::new();
        let id = format!("{}{}", self.slot, self.index);
        if self.ids.contains(&id) {
            out.push(format!("id: {id}"));
        }
        if self.obj.contains_key("type") && d.kind.is_some() {
            used.push("type".into());
        }
        // Each property whose path the option has, the first that fits where
        // two share one.
        for (field, path, kind) in d.fields {
            if *path == "@" || used.iter().any(|u| u == path) {
                continue;
            }
            let Some(v) = at(self.obj, path) else {
                continue;
            };
            if !fits(v, *kind) {
                continue;
            }
            out.push(format!("{}: {}", camel(field), literal(v, *kind)));
            used.push((*path).to_owned());
        }
        self.special(d, &mut out, &mut used);
        for leaf in leaves(self.obj, "") {
            if !used
                .iter()
                .any(|u| leaf == *u || leaf.starts_with(&format!("{u}.")))
            {
                w.unknown.push(format!("{}.{leaf}", self.at));
            }
        }
        Some(out)
    }

    /// The properties that are not one option path: data, references,
    /// placement, and the switches an object's presence makes.
    fn special(&self, d: &Description, out: &mut Vec<String>, used: &mut Vec<String>) {
        let o = self.obj;
        let refs = [
            (
                "xAxisIndex",
                "xAxis",
                if d.slot == "dataZoom" {
                    "axis"
                } else {
                    "xAxis"
                },
            ),
            (
                "yAxisIndex",
                "yAxis",
                if d.slot == "dataZoom" {
                    "axis"
                } else {
                    "yAxis"
                },
            ),
            ("gridIndex", "grid", "plotArea"),
            ("radarIndex", "radar", "radarAxes"),
            ("parallelIndex", "parallel", "parallelArea"),
            ("datasetIndex", "dataset", "dataset"),
        ];
        for (key, slot, prop) in refs {
            // Not one this element has: said as not known below.
            if !d.fields.iter().any(|(f, _, _)| camel(f) == prop) {
                continue;
            }
            if let Some(i) = indices(o.get(key)).first() {
                let id = format!("{slot}{i}");
                if self.ids.contains(&id) {
                    out.push(format!("{prop}: {id}"));
                } else if *i > 0 {
                    continue;
                }
                used.push(key.to_owned());
            }
        }
        match d.slot {
            "axis" => {
                let first_x = self.slot == "xAxis" && self.index == 0;
                let y_after_x = self.slot == "yAxis" && self.has_x;
                if !first_x && !y_after_x {
                    out.push(format!("dimension: \"{}\"", &self.slot[..1]));
                }
            }
            "legend" => {
                if let Some(Json::Object(sel)) = o.get("selected") {
                    let hidden: Vec<Json> = sel
                        .iter()
                        .filter(|(_, v)| v.as_bool() == Some(false))
                        .map(|(k, _)| Json::String(k.clone()))
                        .collect();
                    if !hidden.is_empty() {
                        out.push(format!(
                            "hidden: {}",
                            literal(&Json::Array(hidden), Kind::Texts)
                        ));
                    }
                    used.push("selected".into());
                }
            }
            "dataset" => {}
            "series" => self.data(d, out, used),
            _ => {}
        }
        // `areaStyle: {}` alone turns the area on; its keys are properties.
        if d.fields.iter().any(|(f, p, _)| *f == "area" && *p == "@")
            && let Some(a) = o.get("areaStyle")
        {
            out.push("area: true".into());
            if a.as_object().is_some_and(Map::is_empty) {
                used.push("areaStyle".into());
            }
        }
    }

    fn data(&self, d: &Description, out: &mut Vec<String>, used: &mut Vec<String>) {
        let o = self.obj;
        let kind = d.kind.unwrap_or("line");
        let tree = matches!(kind, "tree" | "treemap" | "sunburst");
        let graph = matches!(kind, "graph" | "sankey");
        // QML has no `null` for a text: `none` says it.
        if kind == "sankey" && o.get("sort").is_some_and(Json::is_null) {
            out.push("sort: \"none\"".into());
            used.push("sort".into());
        }
        if graph {
            for (key, prop) in [
                ("data", "nodes"),
                ("nodes", "nodes"),
                ("links", "links"),
                ("edges", "links"),
            ] {
                if let Some(v) = o.get(key) {
                    out.push(format!("{prop}: {}", literal(v, Kind::Structured)));
                    used.push(key.to_owned());
                }
            }
            return;
        }
        let Some(data) = o.get("data") else {
            let reads = d.fields.iter().any(|(f, _, _)| *f == "dataset");
            if self.has_dataset && reads && !o.contains_key("datasetIndex") {
                out.push("dataset: dataset0".into());
            }
            return;
        };
        used.push("data".into());
        if tree {
            out.push(format!("root: {}", literal(data, Kind::Structured)));
            return;
        }
        if matches!(kind, "radar" | "parallel") {
            out.push(format!("rows: {}", literal(data, Kind::Structured)));
            return;
        }
        let Some(rows) = data.as_array() else {
            out.push(format!("items: {}", literal(data, Kind::Structured)));
            return;
        };
        let num = |v: &Json| v.is_number() || v.is_null() || v.as_str() == Some("-");
        let tuple = |n: usize| {
            rows.iter().all(|r| {
                r.as_array()
                    .is_some_and(|a| a.len() == n && a.iter().all(num))
            })
        };
        let cols = |n: usize| -> Vec<Json> {
            (0..n)
                .map(|c| Json::Array(rows.iter().map(|r| r[c].clone()).collect()))
                .collect()
        };
        let named = rows.iter().all(|r| {
            r.as_object().is_some_and(|m| {
                m.len() == 2
                    && m.get("name").is_some_and(Json::is_string)
                    && m.get("value").is_some_and(num)
            })
        });
        let mut put = |names: &[&str], c: Vec<Json>| {
            for (n, col) in names.iter().zip(c) {
                out.push(format!(
                    "{n}: {}",
                    literal(
                        &col,
                        if *n == "names" {
                            Kind::Texts
                        } else {
                            Kind::Numbers
                        }
                    )
                ));
            }
        };
        match kind {
            "candlestick" if tuple(4) => put(&["open", "close", "low", "high"], cols(4)),
            "boxplot" if tuple(5) => put(&["min", "q1", "median", "q3", "max"], cols(5)),
            "heatmap" if tuple(3) => put(&["xValues", "yValues", "values"], cols(3)),
            _ if rows.iter().all(num) => put(&["values"], vec![data.clone()]),
            _ if !rows.is_empty() && tuple(2) => put(&["xValues", "values"], cols(2)),
            _ if !rows.is_empty() && named => {
                let names = Json::Array(rows.iter().map(|r| r["name"].clone()).collect());
                let values = Json::Array(rows.iter().map(|r| r["value"].clone()).collect());
                put(&["names", "values"], vec![names, values]);
            }
            _ => out.push(format!("items: {}", literal(data, Kind::Structured))),
        }
    }
}

/// The value at dotted `path` in `o`.
fn at<'a>(o: &'a Map<String, Json>, path: &str) -> Option<&'a Json> {
    let mut parts = path.split('.');
    let mut v = o.get(parts.next()?)?;
    for p in parts {
        v = v.as_object()?.get(p)?;
    }
    Some(v)
}

/// Every leaf path of `o`; an empty object is a leaf.
fn leaves(o: &Map<String, Json>, prefix: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (k, v) in o {
        let p = if prefix.is_empty() {
            k.clone()
        } else {
            format!("{prefix}.{k}")
        };
        match v {
            Json::Object(m) if !m.is_empty() => out.extend(leaves(m, &p)),
            _ => out.push(p),
        }
    }
    out
}

fn fits(v: &Json, kind: Kind) -> bool {
    match kind {
        Kind::Number => v.is_number(),
        Kind::Int => v.as_i64().is_some(),
        Kind::Bool => v.is_boolean(),
        Kind::Text => v.is_string() || v.is_number(),
        Kind::Numbers => v
            .as_array()
            .is_some_and(|a| a.iter().all(|x| x.is_number() || x.is_null())),
        Kind::Texts => v
            .as_array()
            .is_some_and(|a| a.iter().all(|x| x.is_string() || x.is_number())),
        Kind::Structured => true,
        Kind::Element | Kind::Model => false,
    }
}

/// `v` as a QML literal of `kind`.
fn literal(v: &Json, kind: Kind) -> String {
    match (kind, v) {
        // A position in pixels may be written as a number; the property is text.
        (Kind::Text, Json::Number(n)) => format!("\"{n}\""),
        (Kind::Texts, Json::Array(a)) => {
            let items: Vec<String> = a
                .iter()
                .map(|x| match x {
                    Json::Number(n) => format!("\"{n}\""),
                    x => x.to_string(),
                })
                .collect();
            format!("[{}]", items.join(", "))
        }
        (Kind::Numbers, Json::Array(a)) => {
            let items: Vec<String> = a
                .iter()
                .map(|x| {
                    if x.is_number() {
                        x.to_string()
                    } else {
                        "NaN".to_owned()
                    }
                })
                .collect();
            format!("[{}]", items.join(", "))
        }
        _ => js(v),
    }
}

/// `v` written as a JavaScript literal, keys bare where they can be.
fn js(v: &Json) -> String {
    match v {
        Json::Object(m) if m.is_empty() => "({})".to_owned(),
        Json::Object(m) => format!("({})", object(m)),
        Json::Array(a) => format!("[{}]", a.iter().map(inner).collect::<Vec<_>>().join(", ")),
        other => other.to_string(),
    }
}

fn inner(v: &Json) -> String {
    match v {
        Json::Object(m) => object(m),
        Json::Array(a) => format!("[{}]", a.iter().map(inner).collect::<Vec<_>>().join(", ")),
        other => other.to_string(),
    }
}

fn object(m: &Map<String, Json>) -> String {
    // JSON keeps no order; a reader looks for the name first, and children last.
    let rank = |k: &str| match k {
        "name" => 0,
        "value" => 1,
        "children" => 3,
        _ => 2,
    };
    let mut keys: Vec<(&String, &Json)> = m.iter().collect();
    keys.sort_by_key(|(k, _)| rank(k));
    let fields: Vec<String> = keys
        .into_iter()
        .map(|(k, v)| {
            let bare = k
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
                && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
            let key = if bare {
                k.clone()
            } else {
                Json::String(k.clone()).to_string()
            };
            format!("{key}: {}", inner(v))
        })
        .collect();
    format!("{{ {} }}", fields.join(", "))
}

fn camel(snake: &str) -> String {
    let mut out = String::new();
    let mut up = false;
    for c in snake.chars() {
        if c == '_' {
            up = true;
        } else if up {
            out.push(c.to_ascii_uppercase());
            up = false;
        } else {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_bar_chart_becomes_its_elements() {
        let qml = from_option(
            &json!({
                "legend": {},
                "xAxis": { "type": "category", "data": ["Mon", "Tue"] },
                "yAxis": { "type": "value" },
                "series": [{ "name": "Direct", "type": "bar", "data": [120, 200],
                             "label": { "show": true, "position": "top" } }]
            }),
            "Chart",
        )
        .unwrap();
        assert_eq!(
            qml,
            "Chart {\n    Legend {}\n    CategoryAxis {\n        categories: [\"Mon\", \"Tue\"]\n    }\n    ValueAxis {}\n    BarSeries {\n        name: \"Direct\"\n        labelVisible: true\n        labelPosition: \"top\"\n        values: [120, 200]\n    }\n}\n"
        );
    }

    #[test]
    fn an_unknown_key_is_refused_by_where_it_is() {
        let e = from_option(
            &json!({ "series": [{ "type": "bar", "itemStyle": { "shadowBlur": 3 } }] }),
            "Chart",
        );
        assert_eq!(
            e,
            Err(ImportError::Unknown(vec![
                "series[0].itemStyle.shadowBlur".into()
            ]))
        );
    }

    #[test]
    fn pairs_become_x_values_and_values() {
        let qml = from_option(
            &json!({ "series": { "type": "scatter", "data": [[1, 2], [3, 4]] } }),
            "Chart",
        )
        .unwrap();
        assert!(
            qml.contains("xValues: [1, 3]\n        values: [2, 4]"),
            "{qml}"
        );
    }

    #[test]
    fn a_named_axis_gets_an_id_its_series_names() {
        let qml = from_option(
            &json!({ "xAxis": {}, "yAxis": [{}, {}], "series": [{ "type": "line", "yAxisIndex": 1, "data": [1] }] }),
            "Chart",
        )
        .unwrap();
        assert!(qml.contains("id: yAxis1"), "{qml}");
        assert!(qml.contains("yAxis: yAxis1"), "{qml}");
    }

    #[test]
    fn an_axis_without_a_type_is_one_of_categories_only_with_some() {
        let written = |x: Json| {
            let option =
                json!({ "xAxis": x, "yAxis": {}, "series": [{ "type": "line", "data": [1] }] });
            from_option(&option, "Chart").unwrap()
        };
        assert!(!written(json!({})).contains("CategoryAxis"));
        assert!(
            written(json!({ "data": ["A"] }))
                .contains("CategoryAxis {\n        categories: [\"A\"]")
        );
    }

    #[test]
    fn radars_and_parallels_are_named_by_id() {
        let axes = |i: u8| json!({ "indicator": [{ "name": "a" }], "startAngle": i });
        let qml = from_option(
            &json!({
                "radar": [axes(1), axes(2)],
                "parallel": [{ "left": 1 }, { "left": 2 }],
                "parallelAxis": [{ "dim": 0, "parallelIndex": 1 }],
                "series": [
                    { "type": "radar", "radarIndex": 1, "data": [{ "value": [1] }] },
                    { "type": "parallel", "parallelIndex": 1, "data": [[1]] }
                ]
            }),
            "Chart",
        )
        .unwrap();
        for line in ["id: radar1", "radarAxes: radar1", "id: parallel1"] {
            assert!(qml.lines().any(|l| l.trim() == line), "no {line} in {qml}");
        }
        assert_eq!(qml.matches("parallelArea: parallel1").count(), 2, "{qml}");
    }

    #[test]
    fn a_number_or_a_share_is_written_as_it_was() {
        let qml = from_option(
            &json!({
                "xAxis": { "type": "category", "axisLabel": { "fontSize": 10 } },
                "series": [
                    { "type": "bar", "barMinHeight": 2, "barMaxWidth": 24, "barWidth": "60%", "data": [1] },
                    { "type": "line", "smooth": 0.3, "smoothMonotone": "x", "data": [1] },
                    { "type": "line", "smooth": true, "data": [1] }
                ]
            }),
            "Chart",
        )
        .unwrap();
        for line in [
            "labelSize: 10",
            "barMinHeight: 2",
            "barMaxWidth: 24",
            "barWidth: \"60%\"",
            "smooth: 0.3",
            "smoothMonotone: \"x\"",
            "smooth: true",
        ] {
            assert!(qml.lines().any(|l| l.trim() == line), "no {line} in {qml}");
        }
    }

    #[test]
    fn a_table_is_named_by_the_series_that_read_one() {
        let table = json!({ "source": [["day", "sold"], ["Mon", 3]] });
        let qml = from_option(
            &json!({
                "dataset": table,
                "series": [
                    { "type": "funnel", "encode": { "value": "sold" } },
                    { "type": "sankey", "data": [], "links": [], "sort": null }
                ]
            }),
            "Chart",
        )
        .unwrap();
        assert_eq!(qml.matches("dataset: dataset0").count(), 1, "{qml}");
        assert!(qml.contains("encode: ({ value: \"sold\" })"), "{qml}");
        assert!(qml.contains("sort: \"none\""), "{qml}");
        let e = from_option(
            &json!({ "dataset": table, "series": [{ "type": "graph", "datasetIndex": 0, "data": [] }] }),
            "Chart",
        );
        assert_eq!(
            e,
            Err(ImportError::Unknown(vec!["series[0].datasetIndex".into()]))
        );
    }
}
