//! What the chart takes when an option is left out, and what the options do
//! that go with it. The numbers are what ECharts 6 gives for the same options.

use ljos_charts_core::chart::Chart;
use ljos_charts_core::color::Color;
use ljos_charts_core::model::HitShape;
use ljos_charts_core::scene::{Estimate, Fill, Mark, Point, Seg};
use ljos_charts_core::{Anim, Step};
use serde_json::{Value, json};

const SIZE: (f64, f64) = (640.0, 400.0);

fn built(option: Value) -> Chart {
    let mut c = Chart::new();
    c.replace_option(option);
    c.build(SIZE, &Estimate, Anim::default());
    c
}

/// Every text drawn.
fn texts(c: &mut Chart) -> Vec<String> {
    let text = |m: &Mark| match m {
        Mark::Text(t) => Some(t.text.clone()),
        _ => None,
    };
    let scene = c.build(SIZE, &Estimate, Anim::default());
    scene.marks.iter().filter_map(text).collect()
}

fn axis(c: &Chart, key: &str) -> Value {
    let all = c.describe()["axes"].clone();
    let all = all.as_array().unwrap();
    all.iter().find(|a| a["axis"] == key).unwrap().clone()
}

/// The labels of an axis, as they are drawn.
fn labels(c: &Chart, key: &str) -> Vec<String> {
    let labels = axis(c, key)["labels"].clone();
    let text = |l: &Value| l["text"].as_str().unwrap().replace(',', "");
    labels.as_array().unwrap().iter().map(text).collect()
}

/// The ends of an axis, its first and its last value.
fn ends(c: &Chart, key: &str) -> [f64; 2] {
    let g = &c.layout().grids[0];
    let a = g.axes.iter().find(|a| a.key == key).unwrap();
    match &a.scale {
        ljos_charts_core::scale::Scale::Value(s) => s.extent,
        s => panic!("{s:?}"),
    }
}

fn close(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6
}

#[test]
fn an_axis_without_a_type_is_a_category_axis_only_with_categories() {
    let kind = |x: Value, y: Value| {
        let c = built(json!({
            "xAxis": x, "yAxis": y,
            "series": [{"type": "bar", "data": [[1, 2], [2, 4]]}],
        }));
        ["x0", "y0"].map(|k| axis(&c, k)["type"].as_str().unwrap().to_owned())
    };
    assert_eq!(kind(json!({}), json!({})), ["value", "value"]);
    assert_eq!(kind(json!({"name": "n"}), json!({})), ["value", "value"]);
    assert_eq!(kind(json!({"data": ["A", "B"]}), json!({}))[0], "category");
    // An empty list is a list: the names may come later.
    assert_eq!(
        kind(json!({"type": "category", "data": []}), json!({}))[0],
        "category"
    );
    assert_eq!(
        kind(json!({}), json!({"data": ["A", "B", "C", "D", "E"]})),
        ["value", "category"]
    );
}

#[test]
fn bars_lie_down_beside_an_untyped_axis_with_the_categories() {
    let c = built(json!({
        "xAxis": {}, "yAxis": {"data": ["A", "B"]},
        "series": [{"type": "bar", "data": [3, 6]}],
    }));
    let width = |i| match c.layout().hit_of(0, i).unwrap().shape {
        HitShape::Rect(r) => r.w,
        ref s => panic!("{s:?}"),
    };
    assert!((width(1) - 2.0 * width(0)).abs() < 0.01);
}

fn log(x: Value, data: &[f64]) -> Chart {
    let mut axis = json!({"type": "log"});
    for (k, v) in x.as_object().unwrap() {
        axis[k] = v.clone();
    }
    let data: Vec<_> = data.iter().map(|v| json!([1, v])).collect();
    built(json!({"xAxis": {}, "yAxis": axis, "series": [{"type": "scatter", "data": data}]}))
}

#[test]
fn a_log_axis_starts_and_ends_where_it_is_told() {
    let at = |x: Value, data: &[f64]| labels(&log(x, data), "y0");
    let data = [3.0, 20.0, 300.0, 9000.0];
    assert_eq!(at(json!({}), &data), ["1", "10", "100", "1000", "10000"]);
    assert_eq!(
        at(json!({"min": 2}), &data),
        ["2", "10", "100", "1000", "10000"]
    );
    assert_eq!(
        at(json!({"max": 2000}), &data),
        ["1", "10", "100", "1000", "2000"]
    );
    assert_eq!(
        at(json!({"min": 5, "max": 500}), &data),
        ["5", "10", "100", "500"]
    );
}

#[test]
fn a_log_axis_goes_by_the_powers_of_its_base() {
    let c = log(
        json!({"logBase": 2, "min": 3, "max": 100}),
        &[3.0, 20.0, 90.0],
    );
    assert_eq!(labels(&c, "y0"), ["3", "4", "8", "16", "32", "64", "100"]);
    // One value has the powers beside it.
    assert!(close(ends(&log(json!({}), &[50.0]), "y0"), [0.0, 3.0]));
}

#[test]
fn a_stack_on_a_log_axis_has_no_foot_to_make_room_for() {
    let bars = |series: Value| {
        built(json!({"xAxis": {"data": ["A"]}, "yAxis": {"type": "log"}, "series": series}))
    };
    let bar = |v: f64| json!({"type": "bar", "stack": "s", "data": [v], "animation": false});
    let c = bars(json!([bar(10.0), bar(100.0)]));
    let [from, to] = ends(&c, "y0");
    assert!(
        (0.0..=1.0).contains(&from) && (2.0..=3.0).contains(&to),
        "{from} {to}"
    );
    // The first stands on the axis, the second on the first.
    let grid = c.layout().grids[0].rect;
    let rects: Vec<_> = c
        .layout()
        .all_hits()
        .map(|h| match h.shape {
            HitShape::Rect(r) => r,
            ref s => panic!("{s:?}"),
        })
        .collect();
    assert!((rects[0].bottom() - grid.bottom()).abs() < 1.0, "{rects:?}");
    assert!((rects[1].bottom() - rects[0].y).abs() < 1.0, "{rects:?}");

    // Nor has a range that starts at nothing.
    let c = bars(json!([{"type": "bar", "data": [{"value": 10, "low": 0, "high": 100}]}]));
    assert!(ends(&c, "y0")[0] >= -1.0, "{:?}", ends(&c, "y0"));
}

#[test]
fn a_stack_s_total_is_of_the_bars_that_go_the_same_way() {
    let c = built(json!({
        "xAxis": [{"data": ["A", "B"]}, {"type": "value"}],
        "yAxis": [{"data": ["A", "B"]}, {"type": "value"}],
        "dataZoom": {"type": "inside", "xAxisIndex": 1, "start": 0, "end": 50, "filterMode": "none"},
        "series": [
            {"type": "bar", "stack": "s", "data": [0, 10], "xAxisIndex": 0, "yAxisIndex": 1},
            {"type": "bar", "stack": "s", "data": [0, 100], "xAxisIndex": 1, "yAxisIndex": 0},
        ],
    }));
    assert!(close(ends(&c, "x1"), [0.0, 50.0]), "{:?}", ends(&c, "x1"));
}

#[test]
fn boundary_gap_gives_an_axis_room_round_its_data() {
    let at = |y: Value| {
        let mut axis = json!({"type": "value"});
        for (k, v) in y.as_object().unwrap() {
            axis[k] = v.clone();
        }
        ends(
            &built(json!({
                "xAxis": {"data": ["A", "B"]}, "yAxis": axis,
                "series": [{"type": "line", "data": [20, 60]}],
            })),
            "y0",
        )
    };
    let gap = json!(["10%", "20%"]);
    assert_eq!(at(json!({"scale": true})), [20.0, 60.0]);
    let room = json!({"scale": true, "boundaryGap": gap});
    assert_eq!(at(room), [10.0, 70.0]);
    // An end that is written stands.
    assert_eq!(at(json!({"min": 0, "boundaryGap": gap})), [0.0, 70.0]);
    assert_eq!(
        at(json!({"scale": true, "boundaryGap": [0, "50%"]})),
        [20.0, 80.0]
    );
}

/// The y axis under a window of its own, over the values 20 to 60.
fn windowed(zoom: Value, y: Value, stack: bool) -> [f64; 2] {
    let mut axis = json!({"type": "value"});
    for (k, v) in y.as_object().unwrap() {
        axis[k] = v.clone();
    }
    let mut series = json!({"type": "line", "data": [20, 60]});
    let series = if stack {
        series["stack"] = json!("s");
        json!([series, series])
    } else {
        json!([series])
    };
    let mut z = json!({"type": "inside", "yAxisIndex": 0, "filterMode": "none"});
    for (k, v) in zoom.as_object().unwrap() {
        z[k] = v.clone();
    }
    let c = built(json!({
        "xAxis": {"data": ["A", "B"]}, "yAxis": axis, "dataZoom": z, "series": series,
    }));
    ends(&c, "y0")
}

#[test]
fn a_window_in_percent_is_of_what_the_axis_would_show() {
    let of = |start: f64, end: f64| json!({"start": start, "end": end});
    let plain = json!({});
    assert!(close(
        windowed(of(50.0, 100.0), plain.clone(), false),
        [30.0, 60.0]
    ));
    assert!(close(
        windowed(of(0.0, 50.0), plain.clone(), false),
        [0.0, 30.0]
    ));
    assert!(close(
        windowed(of(25.0, 75.0), plain.clone(), false),
        [15.0, 45.0]
    ));
    assert!(close(windowed(of(50.0, 100.0), plain, true), [60.0, 120.0]));
    let to_200 = json!({"max": 200});
    assert!(close(
        windowed(of(50.0, 100.0), to_200, false),
        [100.0, 200.0]
    ));
}

#[test]
fn a_filter_mode_says_what_becomes_of_an_item_outside_the_window() {
    let items = |mode: &str| {
        let c = built(json!({
            "xAxis": {"type": "value", "min": 0, "max": 10}, "yAxis": {},
            "dataZoom": {"type": "inside", "startValue": 4, "endValue": 6, "filterMode": mode},
            "series": [{"type": "scatter", "data": [[1, 5], [5, 7], [9, 40]]}],
        }));
        let drawn = c.layout().all_hits().map(|h| h.index).collect::<Vec<_>>();
        (drawn, ends(&c, "y0")[1])
    };
    // The y axis fits what is left.
    assert_eq!(items("filter"), (vec![1], 7.0));
    assert_eq!(items("weakFilter"), (vec![1], 7.0));
    // Only its place is taken away, or nothing: the axis has room for all.
    assert_eq!(items("empty"), (vec![1], 40.0));
    assert_eq!(items("none").1, 40.0);
}

#[test]
fn a_weak_filter_keeps_an_item_that_spans_the_window() {
    let open = |mode: &str| {
        let c = built(json!({
            "xAxis": {"data": ["A", "B"]}, "yAxis": {"scale": true},
            "dataZoom": {"type": "inside", "yAxisIndex": 0, "startValue": 20, "endValue": 30, "filterMode": mode},
            // Open, close, lowest, highest: A goes through the window, B is under it.
            "series": [{"type": "candlestick", "data": [[22, 28, 10, 50], [2, 3, 1, 4]]}],
        }));
        c.layout().all_hits().map(|h| h.index).collect::<Vec<_>>()
    };
    assert!(open("filter").is_empty());
    assert_eq!(open("weakFilter"), [0]);
}

#[test]
fn an_axis_that_comes_later_shares_the_window_of_a_zoom_without_one() {
    let x = |names: &str| json!({"data": names.split(' ').collect::<Vec<_>>()});
    let line = |x: usize| json!({"type": "line", "data": [1, 2, 3, 4], "xAxisIndex": x});
    let two = json!({
        "xAxis": [x("A B C D"), x("a b c d")], "series": [line(0), line(1)],
    });
    let start = || {
        built(json!({
            "xAxis": [x("A B C D")], "yAxis": {}, "series": [line(0)],
            "dataZoom": {"type": "slider", "start": 50, "end": 100},
        }))
    };
    let ticks = |c: &mut Chart| {
        c.build(SIZE, &Estimate, Anim::default());
        ["x0", "x1"].map(|k| axis(c, k)["ticks"].clone())
    };
    // As the option has it.
    let mut c = start();
    c.set_option(&two, false);
    assert_eq!(ticks(&mut c), [json!(["C", "D"]), json!(["c", "d"])]);
    // As it was moved since, and by a part on its own.
    let mut c = start();
    let frame = c.layout().sliders[0].frame;
    let at = |part: f64| Point::new(frame.x + frame.w * part, frame.y + frame.h / 2.0);
    c.press(at(0.75));
    c.pointer_move(at(0.25));
    c.release(at(0.25));
    c.set_part("xAxis", 1, x("a b c d"));
    c.set_part("series", 1, line(1));
    let [first, second] = ticks(&mut c);
    // The window ends half way between two names, which rounds up.
    assert_eq!(first, json!(["A", "B", "C"]));
    assert_eq!(second, json!(["a", "b", "c"]));
}

#[test]
fn a_least_span_over_the_greatest_is_the_one_that_holds() {
    let mut c = built(json!({
        "xAxis": {"data": ["A", "B"]}, "yAxis": {},
        "dataZoom": {"type": "inside", "minSpan": 80, "maxSpan": 20},
        "series": [{"type": "bar", "data": [1, 2]}],
    }));
    let p = c.point_of("grid:0").unwrap();
    c.pointer_move(p);
    c.wheel(p, 3.0);
    c.build(SIZE, &Estimate, Anim::default());
    assert_eq!(c.layout().all_hits().count(), 2);
}

#[test]
fn a_zoom_without_an_axis_takes_all_of_the_first_grid_s() {
    let c = built(json!({
        "grid": [{"bottom": "60%"}, {"top": "60%"}],
        "xAxis": [
            {"data": ["A", "B", "C", "D"]},
            {"data": ["a", "b", "c", "d"], "position": "top"},
            {"data": ["1", "2", "3", "4"], "gridIndex": 1},
        ],
        "yAxis": [{}, {"gridIndex": 1}],
        "dataZoom": {"type": "slider", "start": 50, "end": 100},
        "series": [
            {"type": "line", "data": [1, 2, 3, 4]},
            {"type": "line", "data": [1, 2, 3, 4], "xAxisIndex": 1},
            {"type": "line", "data": [1, 2, 3, 4], "xAxisIndex": 2, "yAxisIndex": 1},
        ],
    }));
    assert_eq!(axis(&c, "x0")["ticks"], json!(["C", "D"]));
    assert_eq!(axis(&c, "x1")["ticks"], json!(["c", "d"]));
    assert_eq!(axis(&c, "x2")["ticks"], json!(["1", "2", "3", "4"]));
}

#[test]
fn numbers_on_their_own_are_a_funnel_s_gauge_s_and_radar_s_items() {
    let c = built(json!({"series": [{"type": "funnel", "data": [60, 40]}]}));
    assert_eq!(c.layout().all_hits().count(), 2);
    let mut c = built(json!({"series": [{"type": "gauge", "data": [40]}]}));
    assert!(texts(&mut c).contains(&"40".to_owned()));
    let c = built(json!({
        "radar": {"indicator": [{"max": 9}, {"max": 9}, {"max": 9}]},
        "series": [{"type": "radar", "data": [[1, 2, 3]]}],
    }));
    assert!(c.layout().all_hits().count() > 0);
}

#[test]
fn a_gauge_s_number_counts_only_when_told_to() {
    let half_in = |detail: Value| {
        let mut c = Chart::new();
        c.replace_option(json!({
            "series": [{"type": "gauge", "detail": detail, "axisLabel": {"show": false},
                "data": [{"value": 80}]}],
        }));
        let reveal = 0.3;
        let scene = c.build(
            SIZE,
            &Estimate,
            Anim {
                reveal,
                ..Anim::default()
            },
        );
        scene
            .marks
            .iter()
            .any(|m| matches!(m, Mark::Text(t) if t.text == "80"))
    };
    assert!(half_in(json!({})));
    assert!(!half_in(json!({"valueAnimation": true})));
}

/// How many marks of a scene are as faint as what is outside a focus.
fn faint(c: &mut Chart) -> usize {
    let scene = c.build(SIZE, &Estimate, Anim::default());
    let alpha = |m: &Mark| match m {
        Mark::Rect { fill, stroke, .. } | Mark::Path { fill, stroke, .. } => match (fill, stroke) {
            (Some(Fill::Solid(c)), _) => c.a,
            (None, Some(s)) => s.color.a,
            _ => 1.0,
        },
        _ => 1.0,
    };
    let alphas = scene.marks.iter().map(alpha);
    // A sunburst's pieces are left a fifth, all others a tenth.
    alphas.filter(|a| *a > 0.0 && *a <= 0.21).count()
}

/// Whether anything fades with the pointer over `over`.
fn fades(option: Value, over: &str) -> bool {
    let mut c = built(option);
    let rest = faint(&mut c);
    let p = c.point_of(over).unwrap();
    c.pointer_move(p);
    faint(&mut c) > rest
}

#[test]
fn a_focus_fades_what_it_does_not_hold() {
    let bars = |focus: Value, scope: Value| {
        json!({
            "xAxis": {"data": ["A", "B"]}, "yAxis": {},
            "series": [
                {"type": "bar", "data": [1, 2], "emphasis": {"focus": focus, "blurScope": scope}},
                {"type": "bar", "data": [3, 4]},
            ],
        })
    };
    assert!(!fades(bars(json!("none"), Value::Null), "item:0:0"));
    // The other series, and with `self` the series' own other item too.
    assert!(fades(bars(json!("series"), Value::Null), "item:0:0"));
    assert!(fades(bars(json!("self"), Value::Null), "item:0:0"));
    assert!(!fades(bars(json!("series"), json!("series")), "item:0:0"));
    assert!(fades(bars(json!("self"), json!("series")), "item:0:0"));
    // The focus is that of the series the pointer is on.
    assert!(!fades(bars(json!("series"), Value::Null), "item:1:0"));
}

#[test]
fn a_focus_reaches_a_series_whatever_its_type_is_called() {
    let beside = |more: Value| {
        let mut other = json!({"itemStyle": {"color": "#ff0000"}});
        for (k, v) in more.as_object().unwrap() {
            other[k] = v.clone();
        }
        json!({
            "xAxis": {"data": ["A", "B"]}, "yAxis": {},
            "series": [{"type": "bar", "data": [1, 2], "emphasis": {"focus": "series"}}, other],
        })
    };
    // `k` is a candlestick, here clear of the bars, and a series that says
    // nothing a line.
    let candles = json!({"type": "k", "data": [[2, 3, 1.5, 4], [3, 4, 2.5, 5]]});
    assert!(fades(beside(candles), "item:0:0"));
    assert!(fades(beside(json!({"data": [3, 4]})), "item:0:0"));
}

#[test]
fn a_focus_reaches_another_grid_only_with_the_whole_chart_for_its_scope() {
    let two = |scope: Value| {
        json!({
            "grid": [{"bottom": "60%"}, {"top": "60%"}],
            "xAxis": [{"data": ["A"]}, {"data": ["A"], "gridIndex": 1}],
            "yAxis": [{}, {"gridIndex": 1}],
            "series": [
                {"type": "bar", "data": [1], "emphasis": {"focus": "self", "blurScope": scope}},
                {"type": "bar", "data": [3], "xAxisIndex": 1, "yAxisIndex": 1},
            ],
        })
    };
    assert!(!fades(two(Value::Null), "item:0:0"));
    assert!(fades(two(json!("global")), "item:0:0"));
}

#[test]
fn a_sunburst_fades_all_but_what_is_under_the_pointer_and_a_graph_its_neighbours() {
    let sunburst = |emphasis: Value| {
        json!({"series": [{"type": "sunburst", "emphasis": emphasis, "data": [
            {"name": "a", "value": 1, "children": [{"name": "b", "value": 1}]},
            {"name": "c", "value": 1},
        ]}]})
    };
    assert!(fades(sunburst(json!({})), "item:0:0"));
    assert!(!fades(sunburst(json!({"focus": "none"})), "item:0:0"));

    let graph = |links: Value| {
        json!({"series": [{"type": "graph", "emphasis": {"focus": "adjacency"},
            "data": [{"name": "a", "x": 0, "y": 0}, {"name": "b", "x": 9, "y": 9}],
            "links": links,
        }]})
    };
    assert!(!fades(
        graph(json!([{"source": "a", "target": "b"}])),
        "item:0:0"
    ));
    assert!(fades(graph(json!([])), "item:0:0"));
}

#[test]
fn a_heatmap_is_coloured_by_the_dimension_its_visual_map_names() {
    let colours = |vm: Value| {
        let c = built(json!({
            "xAxis": {"data": ["A", "B"]}, "yAxis": {"data": ["m", "n"]}, "visualMap": vm,
            "series": [{"type": "heatmap", "data": [[0, 0, 5, 1], [1, 1, 5, 9]]}],
        }));
        c.layout()
            .all_hits()
            .map(|h| h.color.css())
            .collect::<Vec<_>>()
    };
    let map = |d: Value| json!({"min": 0, "max": 10, "dimension": d, "inRange": {"color": ["#000000", "#ffffff"]}});
    // With none named it is the last, as in ECharts.
    let own = colours(map(Value::Null));
    assert_ne!(own[0], own[1]);
    assert_eq!(colours(map(json!(3))), own);
    let value = colours(map(json!(2)));
    assert_eq!(value[0], value[1]);
    let across = colours(map(json!(1)));
    assert_ne!(across[0], across[1]);
}

#[test]
fn a_heatmap_s_first_two_dimensions_are_x_and_y_whichever_is_the_base() {
    let colours = |d: usize| {
        let c = built(json!({
            "xAxis": {"type": "value", "min": 0, "max": 10}, "yAxis": {"data": ["m", "n"]},
            "visualMap": {"min": 0, "max": 10, "dimension": d, "inRange": {"color": ["#000000", "#ffffff"]}},
            "series": [{"type": "heatmap", "data": [[2, 0, 5], [8, 1, 5]]}],
        }));
        let colours = c.layout().all_hits().map(|h| h.color.css());
        colours.collect::<Vec<_>>()
    };
    assert_eq!(colours(0), ["rgba(51,51,51,1)", "rgba(204,204,204,1)"]);
    assert_eq!(colours(1)[0], "rgba(0,0,0,1)");
    assert_ne!(colours(1), colours(0));
    assert_eq!(colours(2)[0], colours(2)[1]);
}

fn two_areas() -> Value {
    json!({
        "tooltip": {"trigger": "axis"},
        "grid": [{"bottom": "60%"}, {"top": "60%"}],
        "xAxis": [
            {"data": ["A", "B", "C"]},
            {"data": ["A", "B", "C"], "gridIndex": 1},
        ],
        "yAxis": [{}, {"gridIndex": 1}],
        "series": [
            {"type": "line", "name": "over", "data": [1, 2, 3]},
            {"type": "line", "name": "under", "data": [4, 5, 6], "xAxisIndex": 1, "yAxisIndex": 1},
        ],
    })
}

#[test]
fn keys_across_the_axis_go_to_the_next_plot_area_at_the_same_category() {
    let mut c = built(two_areas());
    let mut press = |s| {
        let took = c.step(s).is_some();
        c.build(SIZE, &Estimate, Anim::default());
        (took, c.tooltip_text().to_owned())
    };
    // Nothing is shown yet, so there is nowhere to go down from.
    assert!(!press(Step::Down).0);
    press(Step::First);
    assert_eq!(press(Step::Right).1, "B\nover 2");
    assert_eq!(press(Step::Down), (true, "B\nunder 5".into()));
    // At the last one the key is not taken, and the tooltip stays.
    assert_eq!(press(Step::Down), (false, "B\nunder 5".into()));
    assert_eq!(press(Step::Left).1, "A\nunder 4");
    assert_eq!(press(Step::Up), (true, "A\nover 1".into()));
    assert!(!press(Step::Up).0);
}

/// Charts of two bars each, in boxes of left, top, width and height; the
/// bars of those that lie go to the right. One without a name is empty.
fn areas(list: &[(&str, [f64; 4], bool)]) -> Chart {
    let mut o =
        json!({"tooltip": {"trigger": "axis"}, "grid": [], "xAxis": [], "yAxis": [], "series": []});
    for (i, (name, [x, y, w, h], lies)) in list.iter().enumerate() {
        let mut push = |key: &str, v: Value| o[key].as_array_mut().unwrap().push(v);
        push(
            "grid",
            json!({"left": x, "top": y, "width": w, "height": h}),
        );
        let names = json!({"type": "category", "data": ["A", "B"], "gridIndex": i});
        let values = json!({"type": "value", "gridIndex": i});
        let empty = name.is_empty();
        let (x, y) = match (empty, lies) {
            (true, _) => (values.clone(), values),
            (_, true) => (values, names),
            _ => (names, values),
        };
        push("xAxis", x);
        push("yAxis", y);
        let data = if empty { json!([]) } else { json!([1, 2]) };
        push(
            "series",
            json!({"type": "bar", "name": name, "data": data, "xAxisIndex": i, "yAxisIndex": i}),
        );
    }
    built(o)
}

/// Where a key takes the tooltip, as "A left"; the key is not taken where
/// it says so.
fn key(c: &mut Chart, step: Step) -> String {
    if c.step(step).is_none() {
        return "not taken".into();
    }
    c.build(SIZE, &Estimate, Anim::default());
    let words = c.tooltip_text().split_whitespace();
    words.take(2).collect::<Vec<_>>().join(" ")
}

const HALF: [f64; 2] = [240.0, 140.0];

fn quarter(right: bool, low: bool) -> [f64; 4] {
    let at = |far: bool, by: f64| if far { by } else { 40.0 };
    [at(right, 360.0), at(low, 230.0), HALF[0], HALF[1]]
}

#[test]
fn keys_across_the_axis_keep_to_their_column_of_plot_areas() {
    let four = || {
        areas(&[
            ("1", quarter(false, false), false),
            ("2", quarter(true, false), false),
            ("3", quarter(false, true), false),
            ("4", quarter(true, true), false),
        ])
    };
    let mut c = four();
    // Along the axis, on into the next area: every stop there is.
    let all: Vec<String> = (0..9).map(|_| key(&mut c, Step::Right)).collect();
    assert_eq!(
        all,
        [
            "A 1", "B 1", "A 2", "B 2", "A 3", "B 3", "A 4", "B 4", "B 4"
        ]
    );
    assert_eq!(key(&mut c, Step::Up), "B 2");
    assert_eq!(key(&mut c, Step::Up), "not taken");
    assert_eq!(key(&mut c, Step::Down), "B 4");
    assert_eq!(key(&mut c, Step::Down), "not taken");
    let back: Vec<String> = (0..8).map(|_| key(&mut c, Step::Left)).collect();
    assert_eq!(
        back,
        ["A 4", "B 3", "A 3", "B 2", "A 2", "B 1", "A 1", "A 1"]
    );
    // The ends are the area's own.
    key(&mut c, Step::Down);
    assert_eq!(key(&mut c, Step::Last), "B 3");
}

#[test]
fn keys_go_between_plot_areas_side_by_side() {
    let mut c = areas(&[
        ("left", quarter(false, false), false),
        ("right", quarter(true, false), false),
    ]);
    key(&mut c, Step::Last);
    assert_eq!(key(&mut c, Step::Down), "not taken");
    assert_eq!(key(&mut c, Step::Right), "A right");
    assert_eq!(key(&mut c, Step::Left), "B left");
    // Whose bars lie: across is to the side, at the same category.
    let mut c = areas(&[
        ("left", quarter(false, false), true),
        ("right", quarter(true, false), true),
    ]);
    key(&mut c, Step::First);
    assert_eq!(key(&mut c, Step::Right), "A right");
    assert_eq!(key(&mut c, Step::Right), "not taken");
    assert_eq!(key(&mut c, Step::Left), "A left");
}

#[test]
fn keys_go_between_plot_areas_that_lie_and_that_stand() {
    let mut c = areas(&[
        ("stands", quarter(false, false), false),
        ("lies", quarter(false, true), true),
    ]);
    key(&mut c, Step::First);
    // The first category of the one that lies is at its foot: it is come
    // into at its top.
    assert_eq!(key(&mut c, Step::Down), "B lies");
    assert_eq!(key(&mut c, Step::Down), "A lies");
    // Past its end there is no other area in the list, so it stays.
    assert_eq!(key(&mut c, Step::Down), "A lies");
    assert_eq!(key(&mut c, Step::Up), "B lies");
    assert_eq!(key(&mut c, Step::Up), "B stands");
}

#[test]
fn keys_pass_over_a_plot_area_with_nowhere_to_stop() {
    let high = |k: usize| [40.0, 30.0 + 120.0 * k as f64, 500.0, 70.0];
    for empty in 0..3 {
        let named = |k: usize, name: &'static str| if k == empty { "" } else { name };
        let list = [(0, "0"), (1, "1"), (2, "2")].map(|(k, n)| (named(k, n), high(k), false));
        let left: Vec<&str> = list.iter().map(|a| a.0).filter(|n| !n.is_empty()).collect();
        let (first, last) = (format!("A {}", left[0]), format!("A {}", left[1]));
        let mut c = areas(&list);
        assert_eq!(key(&mut c, Step::Right), first, "{empty} is empty");
        assert_eq!(key(&mut c, Step::Down), last, "{empty} is empty");
        assert_eq!(key(&mut c, Step::Down), "not taken");
        assert_eq!(key(&mut c, Step::Up), first, "{empty} is empty");
        // With the pointer in the empty one the keys start as they would.
        let mut c = areas(&list);
        c.pointer_move(c.point_of(&format!("grid:{empty}")).unwrap());
        assert_eq!(key(&mut c, Step::Right), first, "{empty} is empty");
    }
}

#[test]
fn keys_pass_over_a_plot_area_whose_series_are_hidden() {
    let high = |k: usize| [40.0, 30.0 + 120.0 * k as f64, 500.0, 70.0];
    let names = ["0", "1", "2"];
    for hidden in 0..3 {
        let hide = |c: &mut Chart| {
            c.toggle_legend(names[hidden]);
            c.build(SIZE, &Estimate, Anim::default());
        };
        let list = [0, 1, 2].map(|k| (names[k], high(k), false));
        let left: Vec<&str> = (names.iter().copied())
            .filter(|n| *n != names[hidden])
            .collect();
        let at = |step: &str, k: usize| format!("{step} {}", left[k]);
        let mut c = areas(&list);
        hide(&mut c);
        // Along the axis, from the first stop shown to the last.
        for stop in [at("A", 0), at("B", 0), at("A", 1), at("B", 1), at("B", 1)] {
            assert_eq!(key(&mut c, Step::Right), stop, "{hidden} is hidden");
        }
        assert_eq!(key(&mut c, Step::Up), at("B", 0), "{hidden} is hidden");
        assert_eq!(key(&mut c, Step::Up), "not taken");
        assert_eq!(key(&mut c, Step::Down), at("B", 1), "{hidden} is hidden");
        assert_eq!(key(&mut c, Step::Down), "not taken");
        // With the pointer in the hidden one the keys start as they would.
        let mut c = areas(&list);
        hide(&mut c);
        c.pointer_move(c.point_of(&format!("grid:{hidden}")).unwrap());
        assert_eq!(key(&mut c, Step::Right), at("A", 0), "{hidden} is hidden");
    }
}

#[test]
fn an_upright_slider_leaves_room_for_its_move_handle() {
    let right = |size: Value| {
        let c = built(json!({
            "xAxis": {"data": ["A", "B", "C"]}, "yAxis": {},
            "dataZoom": {"type": "slider", "yAxisIndex": 0, "moveHandleSize": size},
            "series": [{"type": "line", "data": [1, 2, 3]}],
        }));
        let s = &c.layout().sliders[0];
        assert!(!s.horizontal);
        SIZE.0 - s.frame.right() - s.move_handle
    };
    assert_eq!(right(json!(0)), right(json!(40)));
    assert!(right(json!(40)) > 0.0);
}

#[test]
fn a_slider_s_handle_is_as_thick_as_it_is_told_and_gone_at_nothing() {
    let slider = |size: Value| {
        let c = built(json!({
            "xAxis": {"data": ["A", "B", "C"]}, "yAxis": {},
            "dataZoom": {"type": "slider", "moveHandleSize": size},
            "series": [{"type": "line", "data": [1, 2, 3]}],
        }));
        let s = &c.layout().sliders[0];
        let under = Point::new(s.frame.x + s.frame.w / 2.0, s.frame.bottom() + 9.0);
        (s.move_handle, under.y < s.frame.bottom() + s.move_handle)
    };
    assert_eq!(slider(Value::Null).0, 7.0);
    assert_eq!(slider(json!(20)), (20.0, true));
    assert_eq!(slider(json!(0)), (0.0, false));
}

/// A sunburst of two rings and a third under one node, and its picture.
fn rings(more: Value) -> Chart {
    let mut series = json!({"type": "sunburst", "name": "All", "animation": false, "data": [
        {"name": "a", "children": [
            {"name": "a1", "value": 3, "children": [{"name": "x", "value": 3}]},
            {"name": "a2", "value": 1},
        ]},
        {"name": "b", "value": 4},
    ]});
    for (k, v) in more.as_object().unwrap() {
        series[k] = v.clone();
    }
    built(json!({"series": [series]}))
}

/// Each item's name, its number, its inner and outer radius and its sweep in degrees.
fn sectors(c: &Chart) -> Vec<(String, usize, [f64; 3])> {
    let of = |h: &ljos_charts_core::model::Hit| match h.shape {
        HitShape::Sector { r0, r1, a0, a1, .. } => {
            let round = |v: f64| (v * 10.0).round() / 10.0;
            let sweep = round((a1 - a0).to_degrees());
            (h.name.clone(), h.index, [round(r0), round(r1), sweep])
        }
        ref s => panic!("{s:?}"),
    };
    c.layout().all_hits().map(|h| of(&h)).collect()
}

#[test]
fn a_click_on_a_sunburst_goes_into_the_node_and_its_middle_back_up() {
    let mut c = rings(json!({}));
    let whole = sectors(&c);
    let named = |n: &str, i, at| (n.to_owned(), i, at);
    assert_eq!(whole[0], named("a", 0, [0.0, 50.0, 180.0]));
    assert_eq!(whole[2], named("x", 2, [100.0, 150.0, 135.0]));

    let click = |c: &mut Chart, at: Point| {
        c.press(at);
        let r = c.release(at);
        c.build(SIZE, &Estimate, Anim::default());
        r.events.into_iter().find(|e| e["path"].is_array())
    };
    let at = c.point_of("item:0:0").unwrap();
    let told = click(&mut c, at).unwrap();
    assert_eq!(told["type"], "sunburstRootToNode");
    assert_eq!(told["path"], json!([0]));
    // ECharts' numbers: the middle takes a ring of its own.
    assert_eq!(
        sectors(&c),
        [
            named("a", 0, [37.5, 75.0, 360.0]),
            named("a1", 1, [75.0, 112.5, 270.0]),
            named("x", 2, [112.5, 150.0, 270.0]),
            named("a2", 3, [75.0, 112.5, 90.0]),
        ]
    );
    // The view's own root goes nowhere.
    let at = c.point_of("item:0:0").unwrap();
    assert_eq!(click(&mut c, at), None);

    let at = c.point_of("item:0:1").unwrap();
    assert_eq!(click(&mut c, at).unwrap()["path"], json!([0, 0]));
    assert_eq!(sectors(&c)[0], named("a1", 1, [50.0, 100.0, 360.0]));
    // Up a node at a time.
    for path in [json!([0]), json!([])] {
        let at = c.point_of("breadcrumb:0:All").unwrap();
        assert_eq!(click(&mut c, at).unwrap()["path"], path);
    }
    assert_eq!(sectors(&c), whole);

    for off in [json!(false), json!("link")] {
        let mut c = rings(json!({"nodeClick": off}));
        let at = c.point_of("item:0:0").unwrap();
        assert_eq!(click(&mut c, at), None);
    }
}

#[test]
fn a_sunburst_s_rings_keep_their_colours_as_it_is_gone_into() {
    let colours = |c: &Chart| {
        let of = |h: &ljos_charts_core::model::Hit| h.color.css();
        c.layout().all_hits().map(|h| of(&h)).collect::<Vec<_>>()
    };
    let mut c = rings(json!({}));
    // ECharts lightens by the whole tree's height, its own root included.
    let whole = colours(&c);
    assert_eq!(whole[0], "rgba(80,112,221,1)");
    // ECharts writes 109,135,226 and 138,159,232.
    assert_eq!(whole[1], "rgba(109,136,227,1)");
    assert_eq!(whole[2], "rgba(138,160,232,1)");
    let at = c.point_of("item:0:0").unwrap();
    c.press(at);
    c.release(at);
    c.build(SIZE, &Estimate, Anim::default());
    assert_eq!(colours(&c), whole[..4]);
}

/// Three lines and a legend.
fn three(legend: Value) -> Chart {
    let line = |n: &str| json!({"type": "line", "name": n, "data": [1, 2]});
    built(json!({
        "legend": legend,
        "xAxis": {"type": "category", "data": ["p", "q"]}, "yAxis": {},
        "series": [line("A"), line("B"), line("C")],
    }))
}

/// Which of the legend's names are shown.
fn selected(c: &Chart) -> Vec<bool> {
    let legend = c.describe()["legend"].clone();
    let on = |e: &Value| e["selected"].as_bool().unwrap();
    legend.as_array().unwrap().iter().map(on).collect()
}

#[test]
fn a_single_legend_shows_one_name_at_a_time() {
    let mut c = three(json!({"selectedMode": "single"}));
    assert_eq!(
        selected(&c),
        [true, false, false],
        "the first to begin with"
    );
    assert!(c.layout().all_hits().all(|h| h.series == 0));

    let click = |c: &mut Chart, name: &str| {
        let at = c.point_of(&format!("legend:{name}")).unwrap();
        let told = c.press(at).events;
        c.release(at);
        c.build(SIZE, &Estimate, Anim::default());
        told
    };
    let told = click(&mut c, "C");
    assert_eq!(told[0]["name"], "C");
    let only_c = json!({"A": false, "B": false, "C": true});
    assert_eq!(told[0]["selected"], only_c);
    assert_eq!(selected(&c), [false, false, true]);
    // The one that is shown stays.
    assert_eq!(click(&mut c, "C")[0]["selected"], only_c);
    assert_eq!(selected(&c), [false, false, true]);
    c.toggle_legend("B");
    c.build(SIZE, &Estimate, Anim::default());
    assert_eq!(selected(&c), [false, true, false]);

    // The first that the option leaves selected.
    let c = three(json!({"selectedMode": "single", "selected": {"A": false}}));
    assert_eq!(selected(&c), [false, true, false]);
}

#[test]
fn a_single_legend_goes_by_the_option_as_it_is_now() {
    type Tell = fn(&mut Chart, Value);
    let legend = json!({"selectedMode": "single"});
    let told: [(&str, Tell); 3] = [
        ("set_option", |c, l| {
            c.set_option(&json!({"legend": l}), false);
        }),
        ("replace_option", |c, l| {
            let line = |n: &str| json!({"type": "line", "name": n, "data": [1, 2]});
            c.replace_option(json!({
                "legend": l, "xAxis": {"data": ["p", "q"]}, "yAxis": {},
                "series": [line("A"), line("B"), line("C")],
            }));
        }),
        ("set_part", |c, l| c.set_part("legend", 0, l)),
    ];
    for (how, tell) in told {
        // To one at a time, and a name chosen before it is drawn again.
        let mut c = three(json!({}));
        tell(&mut c, legend.clone());
        c.toggle_legend("B");
        c.build(SIZE, &Estimate, Anim::default());
        assert_eq!(selected(&c), [false, true, false], "{how}");
        // And back to any number of them.
        tell(&mut c, json!({"selectedMode": "multiple"}));
        c.build(SIZE, &Estimate, Anim::default());
        let mut then = selected(&c);
        c.toggle_legend("C");
        c.build(SIZE, &Estimate, Anim::default());
        then[2] = !then[2];
        assert_eq!(selected(&c), then, "{how}");
    }
}

#[test]
fn a_chart_is_told_with_the_one_name_its_legend_shows() {
    let line = |n: &str| json!({"type": "line", "name": n, "data": [1, 2]});
    let mut c = Chart::new();
    c.replace_option(json!({
        "legend": {"selectedMode": "single"}, "xAxis": {"data": ["p", "q"]}, "yAxis": {},
        "series": [line("A"), line("B")],
    }));
    let before = c.spoken_at(SIZE);
    c.build(SIZE, &Estimate, Anim::default());
    assert_eq!(before, c.spoken());
    assert!(!before.text.contains('B'), "{}", before.text);
}

#[test]
fn a_legend_without_a_selected_mode_does_nothing_when_clicked() {
    for off in [json!(false), json!("false")] {
        let mut c = three(json!({"selectedMode": off}));
        let at = c.point_of("legend:B").unwrap();
        assert_eq!(c.pointer_move(at).cursor, None);
        assert_eq!(c.press(at).events, Vec::<Value>::new());
        c.release(at);
        c.build(SIZE, &Estimate, Anim::default());
        assert_eq!(selected(&c), [true; 3]);
    }
    let mut c = three(json!({}));
    let at = c.point_of("legend:B").unwrap();
    assert_eq!(c.pointer_move(at).cursor, Some("pointer"));
}

/// The corners of each path that is filled, to a hundredth.
fn filled(c: &mut Chart) -> Vec<Vec<[f64; 2]>> {
    let scene = c.build(SIZE, &Estimate, Anim::default());
    let round = |v: f64| (v * 100.0).round() / 100.0;
    let corner = |s: &Seg| match s {
        Seg::Move(p) | Seg::Line(p) | Seg::Quad(_, p) | Seg::Cubic(_, _, p) => {
            Some([round(p.x), round(p.y)])
        }
        Seg::Close => None,
    };
    let path = |m: &Mark| match m {
        Mark::Path {
            path,
            fill: Some(_),
            ..
        } => Some(path.segs.iter().filter_map(corner).collect()),
        _ => None,
    };
    scene.marks.iter().filter_map(path).collect()
}

/// A funnel of 60, 20 and 40 in a box from 80, 60 to 560, 340.
fn funnel(more: Value) -> Chart {
    let mut series = json!({
        "type": "funnel", "animation": false,
        "left": 80, "top": 60, "right": 80, "bottom": 60,
        "data": [
            {"name": "A", "value": 60}, {"name": "B", "value": 20}, {"name": "C", "value": 40},
        ],
    });
    for (k, v) in more.as_object().unwrap() {
        series[k] = v.clone();
    }
    built(json!({"series": [series]}))
}

#[test]
fn a_horizontal_funnel_goes_from_left_to_right() {
    let box_of = |more: Value| {
        let mut all = more;
        all["orient"] = json!("horizontal");
        all["label"] = json!({"show": false});
        filled(&mut funnel(all))
    };
    // ECharts' own corners, from the wide end's top left round.
    assert_eq!(
        box_of(json!({})),
        [
            [
                [80.0, 60.0],
                [80.0, 340.0],
                [240.0, 293.33],
                [240.0, 106.67]
            ],
            [
                [240.0, 106.67],
                [240.0, 293.33],
                [400.0, 246.67],
                [400.0, 153.33]
            ],
            [
                [400.0, 153.33],
                [400.0, 246.67],
                [560.0, 200.0],
                [560.0, 200.0]
            ],
        ]
    );
    assert_eq!(
        box_of(json!({"funnelAlign": "top", "gap": 4}))[0],
        [
            [80.0, 60.0],
            [80.0, 340.0],
            [237.33, 246.67],
            [237.33, 60.0]
        ]
    );
    // The widest is A again, on the right and against the bottom.
    assert_eq!(
        box_of(json!({"funnelAlign": "bottom", "sort": "ascending"}))[2],
        [
            [400.0, 153.33],
            [400.0, 340.0],
            [560.0, 340.0],
            [560.0, 60.0]
        ]
    );
    assert_eq!(
        box_of(json!({"minSize": "20%", "maxSize": "50%"}))[0],
        [[80.0, 130.0], [80.0, 270.0], [240.0, 256.0], [240.0, 144.0]]
    );
}

#[test]
fn an_ascending_funnel_widens_to_its_foot() {
    let laid = filled(&mut funnel(
        json!({"sort": "ascending", "label": {"show": false}}),
    ));
    assert_eq!(
        laid,
        [
            [
                [320.0, 60.0],
                [320.0, 60.0],
                [400.0, 153.33],
                [240.0, 153.33]
            ],
            [
                [240.0, 153.33],
                [400.0, 153.33],
                [480.0, 246.67],
                [160.0, 246.67]
            ],
            [
                [160.0, 246.67],
                [480.0, 246.67],
                [560.0, 340.0],
                [80.0, 340.0]
            ],
        ]
    );
}

#[test]
fn a_funnel_s_names_stand_beside_it_or_under_it() {
    let name_of_a = |more: Value| {
        let mut c = funnel(more);
        let scene = c.build(SIZE, &Estimate, Anim::default());
        let text = |m: &Mark| match m {
            Mark::Text(t) if t.text == "A" => Some((t.at, t.align)),
            _ => None,
        };
        let (at, align) = scene.marks.iter().find_map(text).unwrap();
        ([at.x.round(), at.y.round()], align)
    };
    let at = |orient: &str, position: &str| {
        name_of_a(json!({"orient": orient, "label": {"position": position}}))
    };
    let centre = ljos_charts_core::scene::Align::Center;
    assert_eq!(at("horizontal", "outer"), ([160.0, 342.0], centre));
    assert_eq!(at("horizontal", "left"), ([160.0, 342.0], centre));
    assert_eq!(at("horizontal", "top"), ([160.0, 58.0], centre));
    assert_eq!(at("horizontal", "inside"), ([160.0, 200.0], centre));
    let right = ljos_charts_core::scene::Align::Right;
    for position in ["left", "top", "bottom"] {
        assert_eq!(at("vertical", position), ([95.0, 107.0], right));
    }
}

#[test]
fn a_scatter_s_symbols_have_a_border_when_it_has_a_colour() {
    let borders = |style: Value, more: Value| {
        let mut series = json!({"type": "scatter", "data": [[1, 2], [2, 4]], "itemStyle": style});
        for (k, v) in more.as_object().unwrap() {
            series[k] = v.clone();
        }
        let mut c = built(json!({"xAxis": {}, "yAxis": {}, "series": [series]}));
        let scene = c.build(SIZE, &Estimate, Anim::default());
        let edge = |m: &Mark| match m {
            Mark::Path {
                fill: Some(_),
                stroke: Some(s),
                ..
            }
            | Mark::Rect {
                fill: Some(_),
                stroke: Some(s),
                ..
            } => Some(s.width),
            _ => None,
        };
        scene.marks.iter().filter_map(edge).collect::<Vec<_>>()
    };
    let none = json!({});
    assert_eq!(
        borders(json!({"borderColor": "#111111"}), none.clone()),
        [1.0; 2]
    );
    let wide = json!({"borderColor": "#111111", "borderWidth": 3});
    assert_eq!(borders(wide.clone(), none.clone()), [3.0; 2]);
    assert_eq!(borders(wide.clone(), json!({"symbol": "rect"})), [3.0; 2]);
    assert!(borders(json!({"borderWidth": 3}), none).is_empty());
    let large = json!({"large": true, "largeThreshold": 1});
    assert!(borders(wide, large).is_empty(), "many are one shape");
}

#[test]
fn a_bar_s_corners_are_round_one_by_one_and_its_background_s_apart() {
    let mut c = built(json!({
        "xAxis": {"type": "category", "data": ["p"]}, "yAxis": {},
        "series": [{
            "type": "bar", "data": [4], "animation": false, "barWidth": 40,
            "itemStyle": {"borderRadius": [8, 0]},
            "showBackground": true, "backgroundStyle": {"borderRadius": 5},
        }],
    }));
    let bar = match c.layout().all_hits().next().unwrap().shape {
        HitShape::Rect(r) => r,
        ref s => panic!("{s:?}"),
    };
    let at = |x: f64, y: f64| [(x * 100.0).round() / 100.0, (y * 100.0).round() / 100.0];
    let drawn = filled(&mut c);
    assert_eq!(drawn.len(), 1);
    // CSS' two: the top left and bottom right, then the other two.
    let round = [at(bar.x, bar.y), at(bar.x + bar.w, bar.y + bar.h)];
    let square = [at(bar.x + bar.w, bar.y), at(bar.x, bar.y + bar.h)];
    assert!(round.iter().all(|p| !drawn[0].contains(p)), "{drawn:?}");
    assert!(square.iter().all(|p| drawn[0].contains(p)), "{drawn:?}");
    assert!(drawn[0].contains(&at(bar.x + 8.0, bar.y)));

    let scene = c.build(SIZE, &Estimate, Anim::default());
    let radii: Vec<f64> = scene
        .marks
        .iter()
        .filter_map(|m| match m {
            Mark::Rect { rect, radius, .. } if rect.w == 40.0 => Some(*radius),
            _ => None,
        })
        .collect();
    assert_eq!(radii, [5.0]);
}

#[test]
fn an_item_of_a_pie_has_corners_of_its_own() {
    let mut c = built(json!({"series": [{
        "type": "pie", "radius": [50, 100], "center": [200, 200], "animation": false,
        "label": {"show": false}, "itemStyle": {"borderRadius": "10%"},
        "data": [1, {"value": 1, "itemStyle": {"borderRadius": 0}}, 2],
    }]}));
    let drawn = filled(&mut c);
    // The first quarter goes from the top to the right.
    let has = |k: usize, x: f64, y: f64| {
        let near = |p: &&[f64; 2]| (p[0] - x).abs() < 0.02 && (p[1] - y).abs() < 0.02;
        drawn[k].iter().any(|p| near(&p))
    };
    assert!(!has(0, 200.0, 100.0));
    assert!(has(0, 200.0, 200.0 - 89.44), "{:?}", drawn[0]);
    assert!(has(0, 200.0 + 89.44, 200.0), "{:?}", drawn[0]);
    assert!(has(1, 300.0, 200.0), "{:?}", drawn[1]);
}

/// What is drawn, in words.
fn drawn(c: &mut Chart, morph: f64) -> String {
    let anim = Anim {
        morph,
        ..Anim::default()
    };
    format!("{:?}", c.build(SIZE, &Estimate, anim).marks)
}

#[test]
fn a_series_that_does_not_animate_is_at_its_new_values_at_once() {
    let slices = |a: f64| json!([{"name": "a", "value": a}, {"name": "b", "value": 1}]);
    let ends = json!([{"name": "a"}, {"name": "b"}, {"name": "c"}]);
    let links = |v: f64| json!([{"source": "a", "target": "b", "value": v}, {"source": "a", "target": "c", "value": 1}]);
    let places = |x: f64| json!([{"name": "a", "x": x, "y": 0}, {"name": "b", "x": 9, "y": 9}, {"name": "c", "x": 0, "y": 5}]);
    let kinds = [
        (
            "pie",
            json!({"data": slices(1.0)}),
            json!({"data": slices(3.0)}),
        ),
        (
            "funnel",
            json!({"data": slices(9.0)}),
            json!({"data": slices(3.0)}),
        ),
        ("gauge", json!({"data": [10]}), json!({"data": [70]})),
        (
            "radar",
            json!({"data": [[1, 2, 3]]}),
            json!({"data": [[7, 8, 3]]}),
        ),
        (
            "sankey",
            json!({"data": ends, "links": links(1.0)}),
            json!({"data": ends, "links": links(5.0)}),
        ),
        (
            "graph",
            json!({"data": places(0.0)}),
            json!({"data": places(4.0)}),
        ),
    ];
    for (kind, before, after) in kinds {
        let half = |still: Value| {
            let series = |values: &Value| {
                let mut series = still.clone();
                series["type"] = json!(kind);
                for (k, v) in values.as_object().unwrap() {
                    series[k] = v.clone();
                }
                json!({
                    "radar": {"indicator": [{"max": 9}, {"max": 9}, {"max": 9}]},
                    "series": [series],
                })
            };
            let mut c = built(series(&before));
            c.set_option(&series(&after), false);
            (drawn(&mut c, 0.5), drawn(&mut c, 1.0))
        };
        let (on_the_way, there) = half(json!({}));
        assert_ne!(on_the_way, there, "{kind} moves");
        for still in [
            json!({"animation": false}),
            json!({"animationThreshold": 0}),
        ] {
            let (on_the_way, there) = half(still.clone());
            assert_eq!(on_the_way, there, "{kind} with {still}");
        }
    }
}

#[test]
fn colours_that_are_none_leave_a_radar_its_own() {
    let radar = |line: Value, area: Value| {
        let mut c = built(json!({
            "radar": {
                "indicator": [{"max": 9}, {"max": 9}, {"max": 9}],
                "splitLine": {"lineStyle": {"color": line}},
                "splitArea": {"show": true, "areaStyle": {"color": area}},
            },
            "series": [{"type": "radar", "data": [[1, 2, 3]]}],
        }));
        drawn(&mut c, 1.0)
    };
    let own = radar(Value::Null, Value::Null);
    let none = json!(["not-a-color"]);
    assert_eq!(radar(none.clone(), none), own);
    assert_eq!(radar(json!([]), json!([])), own);
    assert_ne!(radar(json!(["#ff0000"]), Value::Null), own);
    assert_ne!(radar(Value::Null, json!(["#ff0000"])), own);
}

#[test]
fn a_treemap_s_breadcrumb_is_at_the_edges_it_is_given() {
    let at = |crumb: Value| {
        let mut c = built(json!({"series": [{
            "type": "treemap", "name": "All", "animation": false, "breadcrumb": crumb,
            // Not on to the node in the middle: the root alone.
            "leafDepth": 1,
            "data": [{"name": "a", "value": 1}, {"name": "b", "value": 2}],
        }]}));
        c.build(SIZE, &Estimate, Anim::default());
        c.point_of("breadcrumb:0:All").unwrap()
    };
    let own = at(json!({}));
    assert!((own.x - SIZE.0 / 2.0).abs() < 1.0, "{own:?}");
    let left = at(json!({"left": 10}));
    let right = at(json!({"right": 10}));
    assert!(left.x < own.x && own.x < right.x, "{left:?} {right:?}");
    // As far from one side as from the other.
    assert!(
        (left.x - (SIZE.0 - right.x)).abs() < 12.0,
        "{left:?} {right:?}"
    );
    let top = at(json!({"top": 10}));
    assert!(top.y < 50.0 && own.y > 350.0, "{top:?} {own:?}");
}

#[test]
fn a_parallel_axis_with_names_and_no_type_is_one_of_categories() {
    let words = |more: Value| {
        let mut named = json!({"dim": 1, "data": ["low", "high"]});
        for (k, v) in more.as_object().unwrap() {
            named[k] = v.clone();
        }
        texts(&mut built(json!({
            "parallelAxis": [{"dim": 0}, named],
            "series": [{"type": "parallel", "data": [[1, "low"], [2, "high"]]}],
        })))
    };
    let has = |all: &[String]| ["low", "high"].iter().all(|w| all.iter().any(|t| t == w));
    assert!(has(&words(json!({}))));
    assert!(!has(&words(json!({"type": "value"}))));
}

/// A parallel chart of two axes, the first with `more`.
fn lines(more: Value, data: Value) -> Chart {
    let mut first = json!({"dim": 0});
    for (k, v) in more.as_object().unwrap() {
        first[k] = v.clone();
    }
    built(json!({
        "parallelAxis": [first, {"dim": 1}],
        "series": [{"type": "parallel", "data": data}],
    }))
}

/// Where each line of a parallel chart meets its first axis, from 0 at the
/// foot to 1; none where it does not.
fn met(c: &Chart) -> Vec<(usize, f64)> {
    let band = c.layout().brushes[0].clone();
    let on = |p: Point| (p.x - band.rect.x - band.rect.w / 2.0).abs() < 1.0;
    let of = |h: &ljos_charts_core::model::Hit| match h.shape {
        HitShape::Circle(p, _) if on(p) => {
            let up = (band.rect.bottom() - p.y) / band.rect.h;
            Some((h.index, (up * 100.0).round() / 100.0))
        }
        _ => None,
    };
    c.layout().all_hits().filter_map(|h| of(&h)).collect()
}

#[test]
fn a_parallel_axis_whose_data_is_null_is_one_of_values() {
    let data = json!([[0, 10], [5, 20], [10, 30]]);
    let c = lines(json!({"data": null}), data.clone());
    assert_eq!(met(&c), met(&lines(json!({}), data)));
    assert_eq!(met(&c), [(0, 0.0), (1, 0.5), (2, 1.0)]);
}

#[test]
fn a_number_on_a_parallel_axis_of_names_is_the_place_of_one() {
    let named = json!({"data": ["A", "B"]});
    let data = json!([[0, 10], [1, 20], ["A", 30], [2, 40], ["C", 50], [null, 60]]);
    let mut c = lines(named, data);
    // Only the first two are there, and what is neither has no place.
    assert_eq!(met(&c), [(0, 0.25), (1, 0.75), (2, 0.25)]);
    // An interval of the axis takes them by the same places.
    let shown = |c: &mut Chart| {
        let scene = c.build(SIZE, &Estimate, Anim::default());
        let lines = scene.marks.iter().filter_map(|m| match m {
            Mark::Path { stroke, .. } => stroke.as_ref().map(|s| s.color.a),
            _ => None,
        });
        lines.take(3).collect::<Vec<_>>()
    };
    let whole = shown(&mut c);
    c.brush(0, 0, Some([0.6, 1.4]), &mut Default::default());
    let brushed = shown(&mut c);
    assert!(brushed[1] > brushed[0], "{whole:?} {brushed:?}");
    assert_eq!(brushed[0], brushed[2]);
}

#[test]
fn a_parallel_axis_of_categories_without_names_has_those_of_its_data() {
    let data = json!([["low", 1], [7, 2], ["low", 3], [null, 4], ["high", 5]]);
    let mut c = lines(json!({"type": "category"}), data);
    let at = |k: f64| ((k + 0.5) / 3.0 * 100.0).round() / 100.0;
    assert_eq!(
        met(&c),
        [(0, at(0.0)), (1, at(1.0)), (2, at(0.0)), (4, at(2.0))]
    );
    let texts = texts(&mut c);
    assert!(
        ["low", "7", "high"]
            .iter()
            .all(|n| texts.iter().any(|t| t == n))
    );
}

#[test]
fn an_item_without_a_name_has_the_label_its_formatter_gives() {
    let label = |formatter: Value| json!({"show": true, "formatter": formatter});
    let charts: [fn(Value) -> Value; 3] = [
        |label| json!({"type": "funnel", "label": label, "data": [{"value": 41}, {"value": 43}]}),
        |label| {
            json!({"type": "graph", "layout": "none", "label": label, "data": [
                {"x": 0, "y": 0, "value": 41}, {"x": 9, "y": 9, "value": 43},
            ]})
        },
        |label| {
            json!({"type": "tree", "label": label, "leaves": {"label": label}, "data": [
                {"value": 41, "children": [{"value": 43}]},
            ]})
        },
    ];
    for series in charts {
        let of = |formatter: Value| {
            let mut words = texts(&mut built(json!({"series": [series(label(formatter))]})));
            words.sort();
            words
        };
        assert_eq!(of(json!("<{c}>")), ["<41>", "<43>"]);
        // With no name and nothing that makes one of its value: none.
        assert_eq!(of(Value::Null), [""; 0]);
    }
}

/// The labels of a series over the categories `p` and `q`: what each says,
/// where, and how far it is turned.
fn label_of(series: Value) -> Vec<(String, f64, f64)> {
    let mut c = built(json!({
        "xAxis": {"type": "category", "data": ["p", "q"], "axisLabel": {"show": false}},
        "yAxis": {"min": 0, "max": 10, "axisLabel": {"show": false}},
        "series": [series],
    }));
    let scene = c.build(SIZE, &Estimate, Anim::default());
    let text = |m: &Mark| match m {
        Mark::Text(t) => Some((t.text.clone(), t.at.y.round(), t.rotate)),
        _ => None,
    };
    scene.marks.iter().filter_map(text).collect()
}

#[test]
fn every_series_on_two_axes_labels_its_items_by_the_same_options() {
    for kind in ["line", "bar", "scatter"] {
        let of = |label: Value| {
            label_of(json!({"type": kind, "name": "s", "data": [4, 8], "label": label}))
        };
        let said = |l: &[(String, f64, f64)]| l.iter().map(|t| t.0.clone()).collect::<Vec<_>>();
        assert!(of(json!({})).is_empty(), "{kind}: none unless asked for");
        let plain = of(json!({"show": true}));
        assert_eq!(said(&plain), ["4", "8"], "{kind}");
        let told = of(json!({"show": true, "formatter": "{a} {b}"}));
        assert_eq!(said(&told), ["s p", "s q"], "{kind}");
        let at = |position: &str| of(json!({"show": true, "position": position}))[0].1;
        assert!(at("top") < at("bottom"), "{kind}");
        let turned = of(json!({"show": true, "rotate": 90}));
        assert_ne!(turned[0].2, plain[0].2, "{kind}");
    }
}

#[test]
fn an_entrance_is_each_series_own() {
    let entering = |series: Value, reveal: f64| {
        let mut c = built(json!({
            "xAxis": {"type": "category", "data": ["p", "q"]}, "yAxis": {},
            "radar": {"indicator": [{"name": "a", "max": 9}, {"name": "b", "max": 9}, {"name": "c", "max": 9}]},
            "parallelAxis": [{"dim": 0}, {"dim": 1}],
            "series": [series],
        }));
        let anim = Anim {
            reveal,
            ..Anim::default()
        };
        format!("{:?}", c.build(SIZE, &Estimate, anim))
    };
    let tree = json!([{"name": "r", "value": 5, "children": [{"name": "a", "value": 3}, {"name": "b", "value": 2}]}]);
    let links = json!([{"source": "a", "target": "b", "value": 2}]);
    for (kind, data) in [
        ("line", json!([4, 8])),
        ("bar", json!([4, 8])),
        ("scatter", json!([4, 8])),
        ("candlestick", json!([[1, 4, 0, 6], [3, 2, 1, 5]])),
        ("boxplot", json!([[1, 2, 3, 4, 5], [2, 3, 4, 5, 6]])),
        ("pie", json!([4, 8])),
        ("funnel", json!([4, 8])),
        ("gauge", json!([4, 8])),
        ("radar", json!([[4, 8, 2], [1, 2, 3]])),
        ("parallel", json!([[4, 8], [1, 2]])),
        ("treemap", tree.clone()),
        ("sunburst", tree.clone()),
        ("tree", tree.clone()),
        (
            "graph",
            json!([{"name": "a", "x": 1, "y": 1}, {"name": "b", "x": 5, "y": 3}]),
        ),
        ("sankey", json!([{"name": "a"}, {"name": "b"}])),
    ] {
        let mut series = json!({"type": kind, "name": "s", "data": data, "layout": "none"});
        if matches!(kind, "graph" | "sankey") {
            series["links"] = links.clone();
        }
        if kind == "tree" {
            series["layout"] = json!("orthogonal");
        }
        let rest = entering(series.clone(), 1.0);
        assert_ne!(entering(series.clone(), 0.4), rest, "{kind} comes in");
        for (key, value) in [
            ("animation", json!(false)),
            ("animationThreshold", json!(1)),
        ] {
            let mut still = series.clone();
            still[key] = value;
            assert_eq!(entering(still, 0.4), rest, "{kind} with {key}");
        }
    }
}

/// The colours a chart of one series fills with, each once.
fn fills(series: Value) -> Vec<Color> {
    let mut c = built(json!({"series": [series]}));
    let mut found = Vec::new();
    for mark in c.build(SIZE, &Estimate, Anim::default()).marks {
        if let Mark::Path {
            fill: Some(Fill::Solid(color)),
            ..
        } = mark
            && !found.contains(&color)
        {
            found.push(color);
        }
    }
    found
}

#[test]
fn a_series_colour_is_every_slice_s_and_every_ring_s_that_has_none() {
    let red = Color::parse("#ff0000").unwrap();
    let blue = Color::parse("#0000ff").unwrap();
    for kind in ["pie", "funnel", "sunburst"] {
        let series = json!({
            "type": kind, "animation": false, "label": {"show": false},
            "itemStyle": {"color": "#ff0000"},
            "data": [
                {"name": "a", "value": 3, "children": [{"name": "x", "value": 3}]},
                {"name": "b", "value": 4, "itemStyle": {"color": "#0000ff"}},
                {"name": "c", "value": 2},
            ],
        });
        let mut found = fills(series);
        found.sort_by(|a, b| b.r.total_cmp(&a.r));
        assert_eq!(found, [red, blue], "{kind}");
    }
}
