//! What a chart is in words, for who cannot see it: its title, its series
//! and their first values.
//!
//! A derived work of Apache ECharts (`src/visual/aria.ts`, and the English
//! texts of `src/i18n/langEN.ts`). Not affiliated with or endorsed by the
//! Apache Software Foundation.

use crate::model::{Hit, Layout, Raw};
use crate::number::js_number;
use crate::option::{list, text};
use serde_json::Value;
use std::collections::BTreeSet;

/// `aria.label.series.maxCount` and `aria.label.data.maxCount`.
const MOST: usize = 10;

/// A chart in words.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Spoken {
    /// Its title, empty where it has none.
    pub title: String,
    /// What it shows; empty for a chart of no series.
    pub text: String,
}

/// `series.typeNames`.
fn type_name(kind: &str) -> &'static str {
    match kind {
        "pie" => "Pie chart",
        "bar" => "Bar chart",
        "line" => "Line chart",
        "scatter" => "Scatter plot",
        "effectScatter" => "Ripple scatter plot",
        "radar" => "Radar chart",
        "tree" => "Tree",
        "treemap" => "Treemap",
        "boxplot" => "Boxplot",
        "candlestick" => "Candlestick",
        "heatmap" => "Heat map",
        "parallel" => "Parallel coordinate map",
        "graph" => "Relationship graph",
        "sankey" => "Sankey diagram",
        "funnel" => "Funnel chart",
        "gauge" => "Gauge",
        "sunburst" => "Sunburst",
        _ => "Chart",
    }
}

/// An item's value: the number written, or several as the tooltip writes them.
fn value_of(h: &Hit) -> String {
    match &h.raw {
        Raw::Num(n) => js_number(*n),
        Raw::Json(Value::Number(n)) => js_number(n.as_f64().unwrap_or(f64::NAN)),
        _ => h.value.value_text().into_owned(),
    }
}

/// What `option` shows, laid out as `layout`, but for the series in `hidden`.
pub fn describe(option: &Value, hidden: &BTreeSet<String>, layout: &Layout) -> Spoken {
    let title = list(option, "title")
        .into_iter()
        .find_map(|t| text(t, "text"))
        .unwrap_or_default()
        .to_owned();
    let series: Vec<(usize, &str, &str)> = list(option, "series")
        .into_iter()
        .enumerate()
        .map(|(i, s)| {
            let kind = text(s, "type").unwrap_or("line");
            let own = text(s, "name").filter(|n| !n.is_empty());
            let name = own.or_else(|| layout.dataset_names.get(&i).map(String::as_str));
            (i, kind, name.unwrap_or_default())
        })
        .filter(|(_, _, name)| !hidden.contains(*name))
        .collect();
    if series.is_empty() {
        return Spoken {
            title,
            text: String::new(),
        };
    }
    let mut out = if title.is_empty() {
        "This is a chart".to_owned()
    } else {
        format!("This is a chart about \"{title}\"")
    };
    let several = series.len() > 1;
    if several {
        out += &format!(". It consists of {} series count.", series.len());
    }
    for (index, kind, name) in series.iter().take(MOST) {
        let kind = type_name(kind);
        out += &match (several, name.is_empty()) {
            (false, false) => format!(" with type {kind} named {name}."),
            (false, true) => format!(" with type {kind}."),
            (true, false) => format!(" The {index} series is a {kind} representing {name}."),
            (true, true) => format!(" The {index} series is a {kind}."),
        };
        let (items, count) = layout.first_hits(*index, MOST);
        if items.is_empty() {
            continue;
        }
        if count > items.len() {
            out += &format!(" The first {} items are: ", items.len());
        } else {
            out += " The data is as follows: ";
        }
        let said: Vec<String> = items
            .iter()
            .map(|h| {
                let value = value_of(h);
                if h.name.is_empty() {
                    value
                } else {
                    format!("the data for {} is {value}", h.name)
                }
            })
            .collect();
        out += &said.join(", ");
        out.push('.');
    }
    Spoken { title, text: out }
}

#[cfg(test)]
mod tests {
    use crate::{Anim, Chart, scene::Estimate};
    use serde_json::{Value, json};

    fn said(option: Value) -> super::Spoken {
        let mut c = Chart::new();
        c.replace_option(option);
        c.build((400.0, 300.0), &Estimate, Anim::default());
        c.spoken()
    }

    #[test]
    fn a_chart_of_one_series_is_told_as_echarts_tells_it() {
        let s = said(json!({
            "title": [{"text": "Rain"}],
            "xAxis": {"type": "category", "data": ["Mon", "Tue"]}, "yAxis": {},
            "series": [{"type": "bar", "name": "Oslo", "data": [5, 1.5]}],
        }));
        assert_eq!(s.title, "Rain");
        assert_eq!(
            s.text,
            "This is a chart about \"Rain\" with type Bar chart named Oslo. \
             The data is as follows: the data for Mon is 5, the data for Tue is 1.5."
        );
    }

    #[test]
    fn a_series_a_dataset_names_is_told_and_switched_off_by_that_name() {
        let option = json!({
            "dataset": {"source": [["product", "2015", "2016"], ["Tea", 3, 4]]},
            "xAxis": {"type": "category"}, "yAxis": {}, "legend": {},
            "series": [{"type": "bar"}, {"type": "bar"}],
        });
        let both = said(option.clone()).text;
        assert!(both.contains("2 series count"), "{both}");
        assert!(both.contains("representing 2016"), "{both}");
        let mut one = option;
        one["legend"] = json!({"selected": {"2016": false}});
        assert_eq!(
            said(one).text,
            "This is a chart with type Bar chart named 2015. \
             The data is as follows: the data for Tea is 3."
        );
    }

    #[test]
    fn several_series_are_counted_and_one_switched_off_is_not_told() {
        let option = json!({
            "xAxis": {"type": "category", "data": ["Mon"]}, "yAxis": {},
            "legend": {},
            "series": [
                {"type": "bar", "name": "A", "data": [5]},
                {"type": "line", "data": [7]},
                {"type": "line", "name": "C", "data": [8]},
            ],
        });
        assert_eq!(
            said(option.clone()).text,
            "This is a chart. It consists of 3 series count. \
             The 0 series is a Bar chart representing A. The data is as follows: the data for Mon is 5. \
             The 1 series is a Line chart. The data is as follows: the data for Mon is 7. \
             The 2 series is a Line chart representing C. The data is as follows: the data for Mon is 8."
        );
        let mut c = Chart::new();
        c.replace_option(option);
        c.set_hidden(vec!["A".into()]);
        c.build((400.0, 300.0), &Estimate, Anim::default());
        assert!(!c.spoken().text.contains("representing A"));
    }

    #[test]
    fn a_long_series_is_told_by_its_first_ten() {
        let data: Vec<i32> = (0..500).collect();
        let s = said(json!({
            "xAxis": {"type": "category"}, "yAxis": {},
            "series": [{"type": "bar", "data": data}],
        }));
        assert!(s.text.contains("The first 10 items are: "), "{}", s.text);
        assert!(s.text.ends_with("is 9."), "{}", s.text);
    }

    #[test]
    fn a_chart_of_nothing_is_not_told() {
        assert_eq!(said(json!({})).text, "");
    }
}
