//! What the chart takes when an option is left out, and what the options do
//! that go with it. The numbers are what ECharts 6 gives for the same options.

use ljos_charts_core::chart::Chart;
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
    let own = colours(map(Value::Null));
    assert_eq!(own[0], own[1]);
    assert_eq!(colours(map(json!(2))), own);
    for d in [1, 3] {
        let c = colours(map(json!(d)));
        assert_ne!(c[0], c[1], "dimension {d}");
    }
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
