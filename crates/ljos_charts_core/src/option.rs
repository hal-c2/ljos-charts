//! Reading an ECharts option, which is plain JSON.
//!
//! An option is read leniently, as ECharts reads it: a component written as
//! an object or as a list of them, a length as a number or a percentage, a
//! missing field as its default. `setOption`'s merge is ported from ECharts
//! `src/model/Global.ts` (`mergeOption`) and `src/util/model.ts`
//! (`mappingToExists`, by index).

use crate::color::Color;
use serde_json::{Map, Value};

/// A component that may be one object or a list of them.
pub fn list<'a>(option: &'a Value, key: &str) -> Vec<&'a Value> {
    match option.get(key) {
        Some(Value::Array(items)) => items.iter().filter(|v| v.is_object()).collect(),
        Some(v @ Value::Object(_)) => vec![v],
        _ => Vec::new(),
    }
}

/// The items of a series' list `key`: objects, and the plain numbers and
/// arrays ECharts takes in an object's place.
pub fn items<'a>(option: &'a Value, key: &str) -> Vec<&'a Value> {
    match option.get(key) {
        Some(Value::Array(items)) => items.iter().collect(),
        _ => Vec::new(),
    }
}

/// An item's value: its `value`, or the item itself where it is no object.
pub fn item_value(item: &Value) -> &Value {
    match item {
        Value::Object(o) => o.get("value").unwrap_or(&Value::Null),
        plain => plain,
    }
}

/// The value at a dotted path, as `a.b.c`.
pub fn at<'a>(v: &'a Value, path: &str) -> Option<&'a Value> {
    let mut cur = v;
    for key in path.split('.') {
        cur = cur.get(key)?;
    }
    (!cur.is_null()).then_some(cur)
}

pub fn num(v: &Value, path: &str) -> Option<f64> {
    at(v, path).and_then(|v| match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    })
}

pub fn text<'a>(v: &'a Value, path: &str) -> Option<&'a str> {
    at(v, path).and_then(Value::as_str)
}

pub fn flag(v: &Value, path: &str) -> Option<bool> {
    at(v, path).and_then(Value::as_bool)
}

pub fn color(v: &Value, path: &str) -> Option<Color> {
    text(v, path).and_then(Color::parse)
}

/// Whether a component is shown: `show` is true unless written false.
pub fn shown(v: &Value) -> bool {
    flag(v, "show").unwrap_or(true)
}

/// The first of `path`'s values that is set, else `default`.
pub fn num_or(v: &Value, paths: &[&str], default: f64) -> f64 {
    paths.iter().find_map(|p| num(v, p)).unwrap_or(default)
}

/// Keys whose lists merge item by item; any other list is replaced.
const COMPONENT_LISTS: [&str; 14] = [
    "series",
    "xAxis",
    "yAxis",
    "grid",
    "legend",
    "dataZoom",
    "dataset",
    "title",
    "tooltip",
    "visualMap",
    "radar",
    "polar",
    "parallel",
    "parallelAxis",
];

/// `setOption(next)` without `notMerge`: `next` laid over `base`.
pub fn merge(base: &mut Value, next: &Value) {
    merge_at(base, next, true);
}

fn merge_at(base: &mut Value, next: &Value, top: bool) {
    match (base, next) {
        (Value::Object(b), Value::Object(n)) => {
            for (k, v) in n {
                if top && COMPONENT_LISTS.contains(&k.as_str()) {
                    merge_components(b, k, v);
                } else {
                    match b.get_mut(k) {
                        Some(existing) if existing.is_object() && v.is_object() => {
                            merge_at(existing, v, false)
                        }
                        _ => {
                            b.insert(k.clone(), v.clone());
                        }
                    }
                }
            }
        }
        (b, n) => *b = n.clone(),
    }
}

fn merge_components(base: &mut Map<String, Value>, key: &str, next: &Value) {
    let as_list = |v: &Value| match v {
        Value::Array(a) => a.clone(),
        Value::Null => Vec::new(),
        v => vec![v.clone()],
    };
    let mut old = base.get(key).map(as_list).unwrap_or_default();
    let new = as_list(next);
    for (i, item) in new.iter().enumerate() {
        // mappingToExists: an item with an id merges into the old one with it.
        let id = item.get("id");
        let slot = id
            .and_then(|id| old.iter().position(|o| o.get("id") == Some(id)))
            .unwrap_or(i);
        if slot < old.len() {
            merge_at(&mut old[slot], item, false);
        } else {
            old.push(item.clone());
        }
    }
    base.insert(key.to_owned(), Value::Array(old));
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_component_is_an_object_or_a_list() {
        let o = json!({"xAxis": {"type": "category"}, "yAxis": [{}, {}]});
        assert_eq!(list(&o, "xAxis").len(), 1);
        assert_eq!(list(&o, "yAxis").len(), 2);
        assert!(list(&o, "grid").is_empty());
    }

    #[test]
    fn set_option_merges_series_by_index_and_replaces_data() {
        let mut o = json!({"series": [{"type": "bar", "name": "a", "data": [1, 2, 3]}], "title": {"text": "x"}});
        merge(&mut o, &json!({"series": [{"data": [4, 5]}]}));
        assert_eq!(o["series"][0]["type"], "bar");
        assert_eq!(o["series"][0]["data"], json!([4, 5]));
        assert_eq!(o["title"]["text"], "x");
        let mut o = json!({"parallelAxis": [{"dim": 0, "name": "p"}, {"dim": 1, "name": "q"}]});
        merge(&mut o, &json!({"parallelAxis": [{"min": 3}]}));
        assert_eq!(
            o["parallelAxis"],
            json!([{"dim": 0, "name": "p", "min": 3}, {"dim": 1, "name": "q"}])
        );
    }
}
