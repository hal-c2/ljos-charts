//! The elements a `Chart` is declared from: series, axes and components,
//! each a native type whose typed properties map onto one part of Apache
//! ECharts' option (docs/DESIGN.md section 2, which has the whole mapping).
//!
//! A derived work of Apache ECharts' option model (`src/model/Global.ts`,
//! `src/model/Series.ts`, `src/model/Component.ts`, and the option types in
//! `src/coord/*/AxisModel.ts`, `src/component/*/*Model.ts` and
//! `src/chart/*/*Series.ts`). Not affiliated with or endorsed by the Apache
//! Software Foundation.
//!
//! Every property has a `change` hook, [`touched`]: a change marks only its
//! element dirty and asks the chart to paint again, and the chart's read
//! then reads only the dirty elements back into the core.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use ljos::item;
#[cfg(not(target_arch = "wasm32"))]
use ljos::ljos_engine::{ConvertError, TypeTag};
use ljos::prelude::*;
use serde_json::{Map, Value as Json};

thread_local! {
    /// Each element's chart, as the chart's last read found it.
    static CHART_OF: RefCell<HashMap<ObjectId, ObjectId>> = RefCell::new(HashMap::new());
    /// Elements changed since their chart last read them.
    static DIRTY: RefCell<HashSet<ObjectId>> = RefCell::new(HashSet::new());
    /// Rows added to the end of a series' model or store since its chart
    /// last read it, as `(first, count)`.
    static APPENDS: RefCell<HashMap<ObjectId, Vec<(usize, usize)>>> = RefCell::new(HashMap::new());
}

/// What every element property calls when it changes, however it does.
pub(crate) fn touched(cx: &Cx<'_>, _: PropIndex) {
    touch(cx.engine, cx.this);
}

/// Marks `element` to be read again whole, and has its chart paint and
/// play its change.
pub(crate) fn touch(engine: &Engine, element: ObjectId) {
    DIRTY.with(|d| d.borrow_mut().insert(element));
    changed(engine, element);
}

/// Rows `first..first + count` were added to the end of `element`'s data.
pub(crate) fn appended(engine: &Engine, element: ObjectId, first: usize, count: usize) {
    APPENDS.with(|a| {
        a.borrow_mut()
            .entry(element)
            .or_default()
            .push((first, count))
    });
    changed(engine, element);
}

fn changed(engine: &Engine, element: ObjectId) {
    if let Some(chart) = CHART_OF.with(|c| c.borrow().get(&element).copied()) {
        item::repaint(engine, chart);
        crate::access::reword(engine, chart);
        let _ = crate::Chart::emit_animate(&Cx::new(engine, chart));
    }
}

/// The rows added to `element` since it was last read; clears them.
pub(crate) fn take_appends(element: ObjectId) -> Vec<(usize, usize)> {
    APPENDS.with(|a| a.borrow_mut().remove(&element).unwrap_or_default())
}

/// `element` is gone from its chart.
pub(crate) fn forget(element: ObjectId) {
    CHART_OF.with(|c| c.borrow_mut().remove(&element));
    DIRTY.with(|d| d.borrow_mut().remove(&element));
    APPENDS.with(|a| a.borrow_mut().remove(&element));
}

pub(crate) fn adopt(element: ObjectId, chart: ObjectId) {
    CHART_OF.with(|c| c.borrow_mut().insert(element, chart));
}

/// Whether `element` changed since it was last read; clears the mark.
pub(crate) fn take_dirty(element: ObjectId) -> bool {
    DIRTY.with(|d| d.borrow_mut().remove(&element))
}

/// One element's properties, sorted by where they go.
#[derive(Clone, Debug, Default)]
pub(crate) struct Parts {
    /// The component list the element is one of: `series`, `xAxis`, `legend`, …
    pub slot: &'static str,
    /// The `type` it writes (`line`, `value`, `slider`), if any.
    pub kind: Option<&'static str>,
    /// The option keys its plain properties set.
    pub frag: Map<String, Json>,
    /// Numeric columns: `values`, `xValues`, `open`, …
    pub cols: Vec<(&'static str, Vec<f64>)>,
    /// Text columns: `names`, `categories`, `hidden`, …
    pub texts: Vec<(&'static str, Vec<String>)>,
    /// Structured values: `root`, `nodes`, `links`, `items`, …
    pub structs: Vec<(&'static str, Json)>,
    /// Other elements it names: `xAxis`, `yAxis`, `source`, …
    pub refs: Vec<(&'static str, ObjectId)>,
    /// Role names and other words that are not option keys.
    pub words: Vec<(&'static str, String)>,
    /// A model to read the data from.
    pub model: Option<Value>,
    /// Formatters that are functions, by the option path each stands at.
    pub funcs: Vec<(&'static str, Value)>,
    /// Just read, so `funcs` are still to be put in `frag`.
    pub fresh: bool,
}

impl Parts {
    pub fn col(&self, name: &str) -> Option<&[f64]> {
        self.cols
            .iter()
            .find(|(n, c)| *n == name && !c.is_empty())
            .map(|(_, c)| c.as_slice())
    }
    pub fn text(&self, name: &str) -> Option<&[String]> {
        self.texts
            .iter()
            .find(|(n, c)| *n == name && !c.is_empty())
            .map(|(_, c)| c.as_slice())
    }
    pub fn structured(&self, name: &str) -> Option<&Json> {
        self.structs
            .iter()
            .find(|(n, v)| *n == name && !v.is_null())
            .map(|(_, v)| v)
    }
    pub fn reference(&self, name: &str) -> Option<ObjectId> {
        self.refs.iter().find(|(n, _)| *n == name).map(|(_, o)| *o)
    }
    pub fn word(&self, name: &str) -> Option<&str> {
        self.words
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, w)| w.as_str())
    }
}

/// Sets `path` (`lineStyle.width`) in `out` to `v`, making the objects on the way.
pub(crate) fn put_path(out: &mut Map<String, Json>, path: &str, v: Json) {
    match path.split_once('.') {
        None => {
            out.insert(path.to_owned(), v);
        }
        Some((head, rest)) => {
            let next = out
                .entry(head.to_owned())
                .or_insert_with(|| Json::Object(Map::new()));
            if !next.is_object() {
                *next = Json::Object(Map::new());
            }
            if let Json::Object(m) = next {
                put_path(m, rest, v);
            }
        }
    }
}

/// How a property's value goes into [`Parts`]. A path that starts with `@`
/// is not an option key: the value goes to its column, word or reference
/// under the property's name.
pub(crate) trait Part: LjosValue {
    /// What a value of the property is, for the importer's checks.
    const KIND: Kind;
    fn put(&self, name: &'static str, path: &'static str, out: &mut Parts);

    /// Puts property `name` of `obj` as the engine holds it. A value a
    /// script made (`Array.from(…)`, an object literal, an element's id)
    /// stays with the engine and the field does not follow it, so the
    /// property is read, and a script's value copied out as data.
    #[cfg(not(target_arch = "wasm32"))]
    fn take(
        engine: &Engine,
        obj: ObjectId,
        name: &'static str,
        path: &'static str,
        out: &mut Parts,
    ) {
        let v = engine.read_by_name(obj, &camel(name));
        if let Ok(x) = Self::from_value(&engine.deep_copy(&v)) {
            x.put(name, path, out);
        }
    }
}

/// `x_axis` as QML writes it: `xAxis`.
#[cfg(not(target_arch = "wasm32"))]
fn camel(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut up = false;
    for c in name.chars() {
        if c == '_' {
            up = true;
        } else if up {
            out.extend(c.to_uppercase());
            up = false;
        } else {
            out.push(c);
        }
    }
    out
}

/// The kinds of value a property holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Number,
    Int,
    Bool,
    Text,
    Numbers,
    Texts,
    /// A structured value: objects and arrays as written.
    Structured,
    /// Another element.
    Element,
    Model,
}

/// What the importer knows of an element type: its name, where it goes,
/// and each property's QML name, option path and kind.
#[derive(Debug)]
pub struct Description {
    pub qml: &'static str,
    pub slot: &'static str,
    pub kind: Option<&'static str>,
    pub fields: &'static [(&'static str, &'static str, Kind)],
}

impl Part for Option<f64> {
    const KIND: Kind = Kind::Number;
    fn put(&self, name: &'static str, path: &'static str, out: &mut Parts) {
        if let Some(v) = self
            && let Some(n) = serde_json::Number::from_f64(*v)
        {
            put_path(&mut out.frag, path, Json::Number(n));
        }
        let _ = name;
    }
}

impl Part for Option<i32> {
    const KIND: Kind = Kind::Int;
    fn put(&self, _: &'static str, path: &'static str, out: &mut Parts) {
        if let Some(v) = self {
            put_path(&mut out.frag, path, Json::from(*v));
        }
    }
}

impl Part for Option<bool> {
    const KIND: Kind = Kind::Bool;
    fn put(&self, name: &'static str, path: &'static str, out: &mut Parts) {
        let Some(v) = self else { return };
        if path.starts_with('@') {
            out.words.push((name, v.to_string()));
        } else {
            put_path(&mut out.frag, path, Json::Bool(*v));
        }
    }
}

impl Part for Option<String> {
    const KIND: Kind = Kind::Text;
    fn put(&self, name: &'static str, path: &'static str, out: &mut Parts) {
        let Some(v) = self else { return };
        if path.starts_with('@') {
            out.words.push((name, v.clone()));
        } else {
            put_path(&mut out.frag, path, Json::String(v.clone()));
        }
    }
}

/// A column of a series' numbers. A `null` in it is no value, which the
/// core holds as NaN: as plain numbers a list with one would be read as 0
/// there natively, and as no list at all on the web.
#[derive(Clone, Debug, Default)]
pub struct Numbers(pub Vec<f64>);

type Holed = Vec<Option<f64>>;

impl Numbers {
    fn of(v: Holed) -> Self {
        Numbers(v.into_iter().map(|n| n.unwrap_or(f64::NAN)).collect())
    }
    fn holed(&self) -> Holed {
        self.0.iter().map(|n| (!n.is_nan()).then_some(*n)).collect()
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl LjosValue for Numbers {
    fn type_tag() -> TypeTag {
        Holed::type_tag()
    }
    fn to_value(&self) -> Value {
        self.holed().to_value()
    }
    fn from_value(v: &Value) -> Result<Self, ConvertError> {
        Holed::from_value(v).map(Self::of)
    }
}

#[cfg(target_arch = "wasm32")]
impl LjosValue for Numbers {
    type Wire = <Holed as LjosValue>::Wire;
    fn from_js(value: &ljos::ljos_web::wasm_bindgen::JsValue) -> Result<Self, ConvertError> {
        Holed::from_js(value).map(Self::of)
    }
    fn to_js(&self) -> ljos::ljos_web::wasm_bindgen::JsValue {
        self.holed().to_js()
    }
    fn into_wire(self) -> Self::Wire {
        self.holed().into_wire()
    }
    fn from_wire(wire: Self::Wire) -> Result<Self, ConvertError> {
        Holed::from_wire(wire).map(Self::of)
    }
    fn same(&self, other: &Self) -> bool {
        self.0.len() == other.0.len()
            && self
                .0
                .iter()
                .zip(&other.0)
                .all(|(a, b)| a == b || (a.is_nan() && b.is_nan()))
    }
}

impl Part for Numbers {
    const KIND: Kind = Kind::Numbers;
    fn put(&self, name: &'static str, path: &'static str, out: &mut Parts) {
        self.0.put(name, path, out);
    }
}

impl Part for Vec<f64> {
    const KIND: Kind = Kind::Numbers;
    fn put(&self, name: &'static str, path: &'static str, out: &mut Parts) {
        if path.starts_with('@') {
            out.cols.push((name, self.clone()));
        } else if !self.is_empty() {
            put_path(&mut out.frag, path, Json::from(self.clone()));
        }
    }
}

impl Part for Vec<String> {
    const KIND: Kind = Kind::Texts;
    fn put(&self, name: &'static str, path: &'static str, out: &mut Parts) {
        if path.starts_with('@') {
            out.texts.push((name, self.clone()));
        } else if !self.is_empty() {
            put_path(&mut out.frag, path, Json::from(self.clone()));
        }
    }
}

/// A structured property (`root`, `nodes`, `items`, …): a `var`, so that
/// what a script writes, objects and arrays, is kept as written.
#[derive(Clone, Debug, Default)]
pub struct Data(pub Value);

#[cfg(not(target_arch = "wasm32"))]
impl LjosValue for Data {
    fn type_tag() -> TypeTag {
        TypeTag::Var
    }
    fn to_value(&self) -> Value {
        self.0.clone()
    }
    fn from_value(v: &Value) -> Result<Self, ConvertError> {
        Ok(Data(v.clone()))
    }
}

// On the web a `var` is the JavaScript value itself, read as data when
// the chart reads it.
#[cfg(target_arch = "wasm32")]
impl LjosValue for Data {
    type Wire = <Value as LjosValue>::Wire;
    fn from_js(value: &ljos::ljos_web::wasm_bindgen::JsValue) -> Result<Self, ConvertError> {
        Value::from_js(value).map(Data)
    }
    fn to_js(&self) -> ljos::ljos_web::wasm_bindgen::JsValue {
        self.0.to_js()
    }
    fn into_wire(self) -> Self::Wire {
        self.0.into_wire()
    }
    fn from_wire(wire: Self::Wire) -> Result<Self, ConvertError> {
        Value::from_wire(wire).map(Data)
    }
    fn same(&self, other: &Self) -> bool {
        self.0.same(&other.0)
    }
}

impl Part for Data {
    const KIND: Kind = Kind::Structured;
    /// Takes the value as data: [`Part::take`] copied a script's out.
    fn put(&self, name: &'static str, path: &'static str, out: &mut Parts) {
        #[cfg(not(target_arch = "wasm32"))]
        let data = <Json as LjosValue>::from_value(&self.0);
        #[cfg(target_arch = "wasm32")]
        let data = <Json as LjosValue>::from_js(&self.0.0);
        if let Ok(j) = data {
            j.put(name, path, out);
        }
    }
}

impl Part for Json {
    const KIND: Kind = Kind::Structured;
    fn put(&self, name: &'static str, path: &'static str, out: &mut Parts) {
        if self.is_null() {
            return;
        }
        if path.starts_with('@') {
            out.structs.push((name, self.clone()));
        } else {
            put_path(&mut out.frag, path, self.clone());
        }
    }
}

/// A formatter: ECharts' template as text, or a function that makes the
/// text. A `var`, as a property of either kind is in QML.
#[derive(Clone, Debug, Default)]
pub struct Formatter(pub Value);

#[cfg(not(target_arch = "wasm32"))]
impl LjosValue for Formatter {
    fn type_tag() -> TypeTag {
        TypeTag::Var
    }
    fn to_value(&self) -> Value {
        self.0.clone()
    }
    fn from_value(v: &Value) -> Result<Self, ConvertError> {
        Ok(Formatter(v.clone()))
    }
}

#[cfg(target_arch = "wasm32")]
impl LjosValue for Formatter {
    type Wire = <Value as LjosValue>::Wire;
    fn from_js(value: &ljos::ljos_web::wasm_bindgen::JsValue) -> Result<Self, ConvertError> {
        Value::from_js(value).map(Formatter)
    }
    fn to_js(&self) -> ljos::ljos_web::wasm_bindgen::JsValue {
        self.0.to_js()
    }
    fn into_wire(self) -> Self::Wire {
        self.0.into_wire()
    }
    fn from_wire(wire: Self::Wire) -> Result<Self, ConvertError> {
        Value::from_wire(wire).map(Formatter)
    }
    fn same(&self, other: &Self) -> bool {
        self.0.same(&other.0)
    }
}

impl Part for Formatter {
    const KIND: Kind = Kind::Text;
    /// Puts a template as the option's text. Anything else that is no
    /// function is no formatter, and the plain text is drawn.
    fn put(&self, _: &'static str, path: &'static str, out: &mut Parts) {
        #[cfg(target_arch = "wasm32")]
        if crate::host::is_function(&self.0) {
            out.funcs.push((path, self.0.clone()));
            return;
        }
        if let Json::String(template) = crate::host::json_of(&self.0) {
            put_path(&mut out.frag, path, Json::String(template));
        }
    }

    /// A function stays the engine's own value, to be called: copied out
    /// as data it would be none.
    #[cfg(not(target_arch = "wasm32"))]
    fn take(
        engine: &Engine,
        obj: ObjectId,
        name: &'static str,
        path: &'static str,
        out: &mut Parts,
    ) {
        let v = engine.read_by_name(obj, &camel(name));
        if engine.is_callable(&v) {
            out.funcs.push((path, v));
        } else {
            Formatter(engine.deep_copy(&v)).put(name, path, out);
        }
    }
}

impl Part for Option<ObjectId> {
    const KIND: Kind = Kind::Element;
    fn put(&self, name: &'static str, _: &'static str, out: &mut Parts) {
        if let Some(o) = self {
            out.refs.push((name, *o));
        }
    }
}

impl Part for Value {
    const KIND: Kind = Kind::Model;
    fn put(&self, _: &'static str, _: &'static str, out: &mut Parts) {
        #[cfg(not(target_arch = "wasm32"))]
        let none = matches!(self, Value::Undefined | Value::Null);
        #[cfg(target_arch = "wasm32")]
        let none = self.is_nullish();
        if !none {
            out.model = Some(self.clone());
        }
    }
}

/// An element: what it reads into [`Parts`].
pub(crate) trait Element: LjosType {
    /// What `obj`, one of these, holds now.
    fn parts(engine: &Engine, obj: ObjectId) -> Parts;
}

/// The `type` an element writes, if it names one.
const fn kind_of(kinds: &[&'static str]) -> Option<&'static str> {
    match kinds {
        [k, ..] => Some(k),
        [] => None,
    }
}

/// Declares an element type: its QML name, the component list it is one of,
/// the `type` it writes, and each property with the option path it sets.
macro_rules! element {
    (
        $(#[$doc:meta])*
        $name:ident as $qml:literal in $slot:literal $(/ $kind:literal)? {
            $( $(#[$fdoc:meta])* $field:ident : $ty:ty => $path:literal ),* $(,)?
        }
    ) => {
        $(#[$doc])*
        #[derive(Debug, Default, LjosObject)]
        #[ljos(module = "Ljos.Charts", name = $qml, extends = QtObject)]
        pub struct $name {
            #[ljos(base)]
            pub object: QtObject,
            $(
                $(#[$fdoc])*
                #[ljos(notify, change = crate::elements::touched)]
                pub $field: $ty,
            )*
        }

        impl $name {
            /// What the importer knows of this type.
            pub const DESCRIPTION: Description = Description {
                qml: $qml,
                slot: $slot,
                kind: kind_of(&[$($kind)?]),
                fields: &[$( (stringify!($field), $path, <$ty as Part>::KIND) ),*],
            };
        }

        impl Element for $name {
            #[cfg(not(target_arch = "wasm32"))]
            fn parts(engine: &Engine, obj: ObjectId) -> Parts {
                let mut out = Parts { slot: $slot, kind: None $(.or(Some($kind)))?, ..Parts::default() };
                $( <$ty as Part>::take(engine, obj, stringify!($field), $path, &mut out); )*
                out
            }

            // On the web every write, a script's too, reaches the struct
            // through the face, so the fields are what the element holds.
            #[cfg(target_arch = "wasm32")]
            fn parts(engine: &Engine, obj: ObjectId) -> Parts {
                let mut out = Parts { slot: $slot, kind: None $(.or(Some($kind)))?, ..Parts::default() };
                let _ = engine.with(obj, |e: &Self| {
                    $( <$ty as Part>::put(&e.$field, stringify!($field), $path, &mut out); )*
                });
                out
            }
        }
    };
}

/// [`element!`] for a series: the properties every series has, those of the
/// groups it names, then its own.
///
/// A group is what some series read and others do not: a series names it
/// only if it reads all of it, so that no series has a property that does
/// nothing (`properties.rs` checks each of them on each type).
macro_rules! series {
    (
        $(#[$doc:meta])*
        $name:ident as $qml:literal = $kind:literal, $($group:ident)* { $($own:tt)* }
    ) => {
        series! {
            @ [$(#[$doc])* $name as $qml in "series" / $kind] [$($group)*]
            {
                /// The series' name: the legend's and the tooltip's.
                name: Option<String> => "name",
                /// The series' colour, in place of the palette's.
                color: Option<String> => "itemStyle.color",
                /// What stays as it is while an item is hovered, and the rest
                /// blurs: `self` (the item), `series`, `adjacency` (a node's
                /// links and the nodes at their ends), `trajectory` (all that
                /// flows through a sankey's node), `ancestor`, `descendant`,
                /// `relative` (both, in a tree), or `none`.
                emphasis_focus: Option<String> => "emphasis.focus",
                /// How far the blur goes: `series`, `coordinateSystem` (the
                /// series in the same plot area, the default) or `global`.
                emphasis_blur_scope: Option<String> => "emphasis.blurScope",
                animation: Option<bool> => "animation",
                /// How many values a series moves with; one with more is
                /// changed at once (2000).
                animation_threshold: Option<f64> => "animationThreshold",
            }
            {$($own)*}
        }
    };
    (@ [$($head:tt)*] [] {$($had:tt)*} {$($own:tt)*}) => {
        element! { $($head)* { $($had)* $($own)* } }
    };
    // All its marks at once; the colour's own alpha says it elsewhere.
    (@ $head:tt [opacity $($more:ident)*] {$($had:tt)*} $own:tt) => {
        series! {
            @ $head [$($more)*]
            {
                $($had)*
                opacity: Option<f64> => "itemStyle.opacity",
            }
            $own
        }
    };
    // An item's words.
    (@ $head:tt [labels $($more:ident)*] {$($had:tt)*} $own:tt) => {
        series! {
            @ $head [$($more)*]
            {
                $($had)*
                label_visible: Option<bool> => "label.show",
                /// ECharts' template: `{a}` series, `{b}` name, `{c}` value.
                label_formatter: Option<String> => "label.formatter",
                label_color: Option<String> => "label.color",
                label_size: Option<f64> => "label.fontSize",
            }
            $own
        }
    };
    (@ $head:tt [label_position $($more:ident)*] {$($had:tt)*} $own:tt) => {
        series! {
            @ $head [$($more)*]
            {
                $($had)*
                label_position: Option<String> => "label.position",
            }
            $own
        }
    };
    (@ $head:tt [label_rotate $($more:ident)*] {$($had:tt)*} $own:tt) => {
        series! {
            @ $head [$($more)*]
            {
                $($had)*
                /// Degrees against the clock.
                label_rotate: Option<f64> => "label.rotate",
            }
            $own
        }
    };
    // Rows of its own, one for each item.
    (@ $head:tt [rows $($more:ident)*] {$($had:tt)*} $own:tt) => {
        series! {
            @ $head [$($more)*]
            {
                $($had)*
                /// The name of each item (pie slices, funnel steps).
                names: Vec<String> => "@",
                /// ECharts' per-item form, `{ name, value, itemStyle, label }`.
                items: Data => "@",
                /// An item model to read the values from, by its roles.
                model: Value => "@",
                /// A `ChartData` that holds the columns in Rust.
                source: Option<ObjectId> => "@",
            }
            $own
        }
    };
    // One number for each item.
    (@ $head:tt [values $($more:ident)*] {$($had:tt)*} $own:tt) => {
        series! {
            @ $head [$($more)*]
            {
                $($had)*
                /// The values: y on a cartesian chart, the size of a slice.
                /// A `null` among them is no value: a gap in a line (which
                /// `connectNulls` closes), a bar that is not there.
                values: Numbers => "@",
                /// The column of the model, `ChartData` or `Dataset` the
                /// values are read from.
                value_role: Option<String> => "@",
            }
            $own
        }
    };
    // The rows of a `Dataset`.
    (@ $head:tt [dataset $($more:ident)*] {$($had:tt)*} $own:tt) => {
        series! {
            @ $head [$($more)*]
            {
                $($had)*
                /// A `Dataset` whose columns the roles name.
                dataset: Option<ObjectId> => "@",
                /// The column the items' names are read from.
                name_role: Option<String> => "@",
                /// ECharts' `{ x, y, itemName, seriesName, … }`: which columns
                /// of the dataset each is read from, by name or index. A role
                /// says the same of what it is for, and wins.
                encode: Data => "encode",
                /// `column` (a series is a column of the dataset) or `row`.
                series_layout_by: Option<String> => "seriesLayoutBy",
            }
            $own
        }
    };
    // Stands on a plot area's two axes.
    (@ $head:tt [axes $($more:ident)*] {$($had:tt)*} $own:tt) => {
        series! {
            @ $head [$($more)*]
            {
                $($had)*
                /// Where each item stands along the axis, on a value or time x axis.
                x_values: Numbers => "@",
                x_role: Option<String> => "@",
                /// The axis this series is on; the first x axis by default.
                x_axis: Option<ObjectId> => "@",
                /// The axis this series is on; the first y axis by default.
                y_axis: Option<ObjectId> => "@",
            }
            $own
        }
    };
}

/// The properties every cartesian axis has, those of the groups it names
/// (`numbers`: a scale of numbers, with ends and steps), then its own.
macro_rules! axis {
    (
        $(#[$doc:meta])*
        $name:ident as $qml:literal = $kind:literal, numbers { $($own:tt)* }
    ) => {
        axis! {
            $(#[$doc])*
            $name as $qml = $kind, {
                min: Option<f64> => "min",
                max: Option<f64> => "max",
                split_number: Option<i32> => "splitNumber",
                $($own)*
            }
        }
    };
    (
        $(#[$doc:meta])*
        $name:ident as $qml:literal = $kind:literal, { $($own:tt)* }
    ) => {
        element! {
            $(#[$doc])*
            $name as $qml in "axis" / $kind {
                /// `x` (horizontal) or `y` (vertical). Unset, the first axis
                /// declared is x and the next y.
                dimension: Option<String> => "@",
                name: Option<String> => "name",
                /// `start`, `middle`, `end`: where the name sits.
                name_location: Option<String> => "nameLocation",
                inverse: Option<bool> => "inverse",
                /// `bottom`/`top` for x, `left`/`right` for y.
                position: Option<String> => "position",
                offset: Option<f64> => "offset",
                split_lines: Option<bool> => "splitLine.show",
                split_areas: Option<bool> => "splitArea.show",
                label_rotate: Option<f64> => "axisLabel.rotate",
                /// ECharts' template, `{value} kg`, or a function that makes
                /// each label: `(value, index) => text`. `value` is the
                /// number, the milliseconds of a time or the category's name,
                /// and `index` the label's place, or its category's.
                ///
                /// A label whose function throws, or returns something that
                /// is neither text nor a number, is written as it would be
                /// without one, and a warning says so once. The labels are
                /// asked for again each time the chart is drawn anew: when
                /// what they show changes, a property the function reads, or
                /// the pointer moves over it. In between, during an entrance
                /// or a morph, only the first and the last label are asked
                /// for, so a property read for another label alone is
                /// followed from its end.
                label_formatter: Formatter => "axisLabel.formatter",
                /// The labels' text size, in place of the chart's.
                label_size: Option<f64> => "axisLabel.fontSize",
                label_color: Option<String> => "axisLabel.color",
                /// How far the labels are from the axis line (8).
                label_margin: Option<f64> => "axisLabel.margin",
                /// The labels on the plot's side of the line.
                labels_inside: Option<bool> => "axisLabel.inside",
                labels_visible: Option<bool> => "axisLabel.show",
                ticks_visible: Option<bool> => "axisTick.show",
                /// The ticks on the plot's side of the line.
                ticks_inside: Option<bool> => "axisTick.inside",
                tick_length: Option<f64> => "axisTick.length",
                tick_color: Option<String> => "axisTick.lineStyle.color",
                line_visible: Option<bool> => "axisLine.show",
                line_color: Option<String> => "axisLine.lineStyle.color",
                line_width: Option<f64> => "axisLine.lineStyle.width",
                /// The line crosses the other axis at its zero, where that is
                /// in view (true), or stays at the plot's edge.
                on_zero: Option<bool> => "axisLine.onZero",
                split_line_color: Option<String> => "splitLine.lineStyle.color",
                split_line_width: Option<f64> => "splitLine.lineStyle.width",
                /// `solid` or `dashed`.
                split_line_type: Option<String> => "splitLine.lineStyle.type",
                /// How far the name is from the axis (15).
                name_gap: Option<f64> => "nameGap",
                name_size: Option<f64> => "nameTextStyle.fontSize",
                name_color: Option<String> => "nameTextStyle.color",
                /// Whether the axis is drawn at all; its scale stays.
                visible: Option<bool> => "show",
                /// The plot area this axis belongs to; the first by default.
                plot_area: Option<ObjectId> => "@",
                $($own)*
            }
        }
    };
}

element! {
    /// The chart's title (`title`).
    Title as "Title" in "title" {
        text: Option<String> => "text",
        subtext: Option<String> => "subtext",
        left: Option<String> => "left",
        top: Option<String> => "top",
        right: Option<String> => "right",
        bottom: Option<String> => "bottom",
        text_align: Option<String> => "textAlign",
        text_size: Option<f64> => "textStyle.fontSize",
        text_color: Option<String> => "textStyle.color",
        subtext_size: Option<f64> => "subtextStyle.fontSize",
        subtext_color: Option<String> => "subtextStyle.color",
        /// Between the title and the text under it (10).
        item_gap: Option<f64> => "itemGap",
        visible: Option<bool> => "show",
    }
}

element! {
    /// The legend (`legend`): one entry per series, or per item of a pie.
    Legend as "Legend" in "legend" {
        /// `horizontal` or `vertical`.
        orient: Option<String> => "orient",
        left: Option<String> => "left",
        top: Option<String> => "top",
        right: Option<String> => "right",
        bottom: Option<String> => "bottom",
        /// `true`/`multiple`: a click shows or hides its entry. `single`: one
        /// entry is shown at a time, the one clicked. `false`: a click does
        /// nothing.
        selected_mode: Option<String> => "selectedMode",
        /// The names shown, in this order; all by default.
        names: Vec<String> => "data",
        /// The names shown as deselected, their series hidden.
        hidden: Vec<String> => "@",
        icon: Option<String> => "icon",
        item_gap: Option<f64> => "itemGap",
        /// `plain`, or `scroll`: the names on one line, a page at a time.
        kind: Option<String> => "type",
        /// The legend's width in pixels; a scroll legend pages within it.
        width: Option<f64> => "width",
        /// The entry a scroll legend's page starts from.
        scroll_index: Option<f64> => "scrollDataIndex",
        /// The page text: `{current}` and `{total}` stand for the pages.
        page_formatter: Option<String> => "pageFormatter",
        text_size: Option<f64> => "textStyle.fontSize",
        text_color: Option<String> => "textStyle.color",
        /// The size of the mark before each name (25 by 14).
        item_width: Option<f64> => "itemWidth",
        item_height: Option<f64> => "itemHeight",
        padding: Option<f64> => "padding",
        visible: Option<bool> => "show",
    }
}

element! {
    /// The tooltip (`tooltip`).
    Tooltip as "Tooltip" in "tooltip" {
        /// `item`, `axis` or `none`.
        trigger: Option<String> => "trigger",
        /// The axis pointer: `line`, `shadow`, `cross` or `none`.
        pointer: Option<String> => "axisPointer.type",
        /// ECharts' template, `{a}` series, `{b}` name, `{c}` value, or a
        /// function that makes the text, line breaks and all. With `trigger:
        /// "axis"` it is given an array, a point for each series at the
        /// pointer; otherwise the one point under it. A point has
        /// `seriesName`, `seriesIndex`, `seriesType`, `name`, `dataIndex`,
        /// `value` (null where a `null` is written; a list that is too
        /// short gives no point) and `color`, one of an axis `axisValue`
        /// and `axisValueLabel` too, and a pie's `percent`.
        ///
        /// Empty text shows no box. Where the function throws, or returns
        /// something that is neither text nor a number, the box reads as it
        /// would without one, and a warning says so once.
        formatter: Formatter => "formatter",
        text_size: Option<f64> => "textStyle.fontSize",
        text_color: Option<String> => "textStyle.color",
        background_color: Option<String> => "backgroundColor",
        border_color: Option<String> => "borderColor",
        border_width: Option<f64> => "borderWidth",
        padding: Option<f64> => "padding",
        /// The axis pointer's line: its colour, its width and `solid` or
        /// `dashed`.
        pointer_color: Option<String> => "axisPointer.lineStyle.color",
        pointer_width: Option<f64> => "axisPointer.lineStyle.width",
        pointer_line_type: Option<String> => "axisPointer.lineStyle.type",
        /// The band a `shadow` pointer shades.
        pointer_shadow_color: Option<String> => "axisPointer.shadowStyle.color",
        visible: Option<bool> => "show",
    }
}

element! {
    /// The rectangle a cartesian chart plots in (`grid`).
    PlotArea as "PlotArea" in "grid" {
        left: Option<String> => "left",
        top: Option<String> => "top",
        right: Option<String> => "right",
        bottom: Option<String> => "bottom",
        width: Option<String> => "width",
        height: Option<String> => "height",
        /// The rectangle takes in the axes' labels.
        contain_label: Option<bool> => "containLabel",
    }
}

axis! {
    /// An axis of numbers (`xAxis`/`yAxis` with `type: "value"`).
    ValueAxis as "ValueAxis" = "value", numbers {
        /// Fit the values without taking in zero.
        scale: Option<bool> => "scale",
        /// Keep the extent and ticks while the data moves inside
        /// them: grown at once when data leaves, fitted again when it
        /// shrinks to under half. Unset, an axis over a `ChartData`
        /// holds and one over values or a model fits every change.
        stable: Option<bool> => "stable",
        /// The least a step between ticks is: 1 keeps a count's ticks whole.
        min_interval: Option<f64> => "minInterval",
        /// The room beyond the data at the low and the high end, as parts of
        /// its extent: `[0.1, 0.1]`, or `["10%", "10%"]`. An end that `min`
        /// or `max` sets has none.
        boundary_gap: Data => "boundaryGap",
    }
}

axis! {
    /// An axis of named bands (`type: "category"`).
    CategoryAxis as "CategoryAxis" = "category", {
        categories: Vec<String> => "data",
        /// A gap of half a band at either end, which bars want and lines may not.
        boundary_gap: Option<bool> => "boundaryGap",
        /// A tick at each label, rather than at the edges of its band.
        ticks_at_labels: Option<bool> => "axisTick.alignWithLabel",
        /// Labels skipped between two shown on this axis: 0
        /// shows every one, 1 every other. Unset, as many as fit.
        label_interval: Option<i32> => "axisLabel.interval",
    }
}

axis! {
    /// An axis of times, in milliseconds since 1970 (`type: "time"`).
    TimeAxis as "TimeAxis" = "time", numbers {
        /// Keep the extent and ticks while the data moves inside
        /// them: grown at once when data leaves, fitted again when it
        /// shrinks to under half. Unset, an axis over a `ChartData`
        /// holds and one over values or a model fits every change.
        stable: Option<bool> => "stable",
        /// The least a step between ticks is, in milliseconds.
        min_interval: Option<f64> => "minInterval",
        /// As a `ValueAxis`' `boundaryGap`.
        boundary_gap: Data => "boundaryGap",
    }
}

axis! {
    /// An axis of numbers on a log scale (`type: "log"`).
    LogAxis as "LogAxis" = "log", numbers {
        /// What each tick is a power of (10).
        log_base: Option<f64> => "logBase",
        /// As a `ValueAxis`' `boundaryGap`, of the values' exponents.
        boundary_gap: Data => "boundaryGap",
    }
}

element! {
    /// A zoom window over an axis (`dataZoom`): by wheel and drag inside
    /// the plot, or by a slider below it.
    DataZoom as "DataZoom" in "dataZoom" {
        /// `inside` or `slider`.
        kind: Option<String> => "type",
        /// The axis it windows; the first x axis by default.
        axis: Option<ObjectId> => "@",
        /// The window, in percent of the data.
        start: Option<f64> => "start",
        end: Option<f64> => "end",
        /// The window, in the axis' values.
        start_value: Option<f64> => "startValue",
        end_value: Option<f64> => "endValue",
        /// The window by the categories it starts and ends at.
        start_category: Option<String> => "startValue",
        end_category: Option<String> => "endValue",
        /// `filter`, `weakFilter`, `empty`, `none`.
        filter_mode: Option<String> => "filterMode",
        /// The narrowest and the widest the window can be made, in percent.
        min_span: Option<f64> => "minSpan",
        max_span: Option<f64> => "maxSpan",
        /// The window moves and keeps its width.
        zoom_lock: Option<bool> => "zoomLock",
        /// An `inside` zoom that answers no wheel or drag.
        disabled: Option<bool> => "disabled",
        /// Whether the wheel zooms (true), of an `inside` zoom.
        zoom_on_mouse_wheel: Option<bool> => "zoomOnMouseWheel",
        /// Whether a `slider` is drawn; its window holds without it.
        visible: Option<bool> => "show",
        /// `horizontal` or `vertical`; as the axis it windows by default.
        orient: Option<String> => "orient",
        left: Option<String> => "left",
        right: Option<String> => "right",
        top: Option<String> => "top",
        bottom: Option<String> => "bottom",
        width: Option<String> => "width",
        height: Option<String> => "height",
        /// The slider's colours: its box, its border and its window.
        background_color: Option<String> => "backgroundColor",
        border_color: Option<String> => "borderColor",
        filler_color: Option<String> => "fillerColor",
        handle_color: Option<String> => "handleStyle.color",
        handle_border_color: Option<String> => "handleStyle.borderColor",
        /// The height of the strip over the slider that moves its window
        /// (7); 0 leaves it out.
        move_handle_size: Option<f64> => "moveHandleSize",
        /// The data's outline in the slider (true).
        data_shadow: Option<bool> => "showDataShadow",
        /// The values at the window's ends while it is dragged (true).
        details: Option<bool> => "showDetail",
        text_size: Option<f64> => "textStyle.fontSize",
        text_color: Option<String> => "textStyle.color",
    }
}

/// The properties a colour map (`visualMap`) has, then its own.
macro_rules! visual_map {
    (
        $(#[$doc:meta])*
        $name:ident as $qml:literal = $kind:literal {
            $( $(#[$fdoc:meta])* $field:ident : $ty:ty => $path:literal ),* $(,)?
        }
    ) => {
        element! {
            $(#[$doc])*
            $name as $qml in "visualMap" / $kind {
                min: Option<f64> => "min",
                max: Option<f64> => "max",
                /// The colours from `min` to `max`.
                colors: Vec<String> => "inRange.color",
                /// The column of the data it colours by: the one a heatmap's
                /// `valueRole` names, else the last.
                dimension: Option<i32> => "dimension",
                /// The series it colours, by their index; all by default.
                series: Vec<f64> => "seriesIndex",
                /// `horizontal` or `vertical`.
                orient: Option<String> => "orient",
                left: Option<String> => "left",
                top: Option<String> => "top",
                right: Option<String> => "right",
                bottom: Option<String> => "bottom",
                visible: Option<bool> => "show",
                /// The texts at the high end and the low end.
                text: Vec<String> => "text",
                /// Decimals the labels are written with (0).
                precision: Option<i32> => "precision",
                /// `{value}` (and `{value2}` for a piece's high end) in a label.
                formatter: Option<String> => "formatter",
                /// The colour of what is out of range or switched off.
                inactive_color: Option<String> => "inactiveColor",
                item_width: Option<f64> => "itemWidth",
                item_height: Option<f64> => "itemHeight",
                /// The side the labels are on: `left`, `right`, `top`,
                /// `bottom`; `auto` takes the one with the chart on it.
                align: Option<String> => "align",
                /// The room about the map, inside its place (15).
                padding: Option<f64> => "padding",
                /// How far a text is from the bar or its symbol (10).
                text_gap: Option<f64> => "textGap",
                text_size: Option<f64> => "textStyle.fontSize",
                text_color: Option<String> => "textStyle.color",
                $( $(#[$fdoc])* $field : $ty => $path ),*
            }
        }
    };
}

visual_map! {
    /// A continuous colour map (`visualMap` with `type: "continuous"`).
    ColorScale as "ColorScale" = "continuous" {
        /// The values shown, `[low, high]`, which the handles move; the
        /// whole of `min` to `max` by default.
        range: Vec<f64> => "range",
        /// Handles to drag the range with.
        calculable: Option<bool> => "calculable",
        /// Whether the range is told while a handle moves (true), or once
        /// it is let go.
        realtime: Option<bool> => "realtime",
        /// How long the handles are, in pixels or percent of the bar's
        /// width (`120%`).
        handle_size: Option<String> => "handleSize",
        handle_border_color: Option<String> => "handleStyle.borderColor",
        handle_border_width: Option<f64> => "handleStyle.borderWidth",
    }
}

visual_map! {
    /// A colour map in steps (`visualMap` with `type: "piecewise"`).
    ColorSteps as "ColorSteps" = "piecewise" {
        split_number: Option<i32> => "splitNumber",
        /// `[{ min, max, label, color }]`, in place of `splitNumber` equal steps.
        pieces: Data => "pieces",
        /// A piece below `min` and one above `max`.
        min_open: Option<bool> => "minOpen",
        max_open: Option<bool> => "maxOpen",
        /// `multiple` (pieces switch on and off), `single` (one on at a
        /// time) or `none` (clicks do nothing).
        selected_mode: Option<String> => "selectedMode",
        item_gap: Option<f64> => "itemGap",
        /// `{ "0": false }`: the pieces that start switched off, by index.
        selected: Data => "selected",
        /// The pieces' labels; without `text`, they are shown.
        show_label: Option<bool> => "showLabel",
    }
}

element! {
    /// A table several series read by column (`dataset`).
    Dataset as "Dataset" in "dataset" {
        /// The rows, the first naming the columns unless `dimensions` does.
        rows: Data => "source",
        /// An item model to read the rows from, one column per role.
        model: Value => "@",
        dimensions: Vec<String> => "dimensions",
        /// Whether the first row names the columns, or how many rows do;
        /// `auto` looks at what is in it.
        source_header: Data => "sourceHeader",
    }
}

element! {
    /// The radar's axes (`radar`).
    RadarAxes as "RadarAxes" in "radar" {
        /// `[{ name, max }]`, one per axis.
        indicators: Data => "indicator",
        /// `polygon` or `circle`.
        shape: Option<String> => "shape",
        center: Vec<String> => "center",
        radius: Option<String> => "radius",
        split_number: Option<i32> => "splitNumber",
        /// Where the first axis points, in degrees against the clock (90).
        start_angle: Option<f64> => "startAngle",
        /// Whether the axes go round with the clock (false).
        clockwise: Option<bool> => "clockwise",
        names_visible: Option<bool> => "axisName.show",
        name_color: Option<String> => "axisName.color",
        name_size: Option<f64> => "axisName.fontSize",
        /// How far a name is from its axis' end (15).
        name_gap: Option<f64> => "axisNameGap",
        lines_visible: Option<bool> => "axisLine.show",
        line_color: Option<String> => "axisLine.lineStyle.color",
        line_width: Option<f64> => "axisLine.lineStyle.width",
        split_lines: Option<bool> => "splitLine.show",
        /// The rings' colours, taken in turn from the middle out.
        split_line_colors: Vec<String> => "splitLine.lineStyle.color",
        split_line_width: Option<f64> => "splitLine.lineStyle.width",
        split_areas: Option<bool> => "splitArea.show",
        /// The colours between the rings, taken in turn.
        split_area_colors: Vec<String> => "splitArea.areaStyle.color",
        split_area_opacity: Option<f64> => "splitArea.areaStyle.opacity",
    }
}

element! {
    /// The rectangle a parallel chart's axes stand in (`parallel`). ECharts
    /// leaves 80 pixels each side, which on a phone's width is most of it.
    ParallelArea as "ParallelArea" in "parallel" {
        left: Option<String> => "left",
        top: Option<String> => "top",
        right: Option<String> => "right",
        bottom: Option<String> => "bottom",
        width: Option<String> => "width",
        height: Option<String> => "height",
        /// `horizontal` (the axes stand side by side) or `vertical`.
        layout: Option<String> => "layout",
        /// What its axes have where they do not say: ECharts' axis option,
        /// `{ type, nameGap, axisLabel, … }`.
        axis_defaults: Data => "parallelAxisDefault",
    }
}

element! {
    /// One axis of a parallel chart (`parallelAxis`).
    ParallelAxis as "ParallelAxis" in "parallelAxis" {
        name: Option<String> => "name",
        /// The column of each row this axis shows; the axis' place by default.
        column: Option<i32> => "dim",
        /// `value` or `category`.
        kind: Option<String> => "type",
        categories: Vec<String> => "data",
        min: Option<f64> => "min",
        max: Option<f64> => "max",
        inverse: Option<bool> => "inverse",
        /// Fit the values without taking in zero.
        scale: Option<bool> => "scale",
        split_number: Option<i32> => "splitNumber",
        /// How far the name is from the axis (15).
        name_gap: Option<f64> => "nameGap",
        labels_visible: Option<bool> => "axisLabel.show",
        label_color: Option<String> => "axisLabel.color",
        line_visible: Option<bool> => "axisLine.show",
        line_color: Option<String> => "axisLine.lineStyle.color",
        /// How wide the band about the axis a drag brushes is (20).
        brush_width: Option<f64> => "areaSelectStyle.width",
        brush_color: Option<String> => "areaSelectStyle.color",
        brush_opacity: Option<f64> => "areaSelectStyle.opacity",
        brush_border_color: Option<String> => "areaSelectStyle.borderColor",
        brush_border_width: Option<f64> => "areaSelectStyle.borderWidth",
        /// The `ParallelArea` it stands in; the first by default.
        parallel_area: Option<ObjectId> => "@",
    }
}

series! {
    /// A line through the values (`series` with `type: "line"`).
    LineSeries as "LineSeries" = "line", labels label_position label_rotate rows values dataset axes {
        /// Curved between its points: `true`, or from 0 (straight) to 1. The
        /// curve stays between the values it joins.
        smooth: Data => "smooth",
        /// `x` or `y`: the curve keeps going one way along that axis.
        smooth_monotone: Option<String> => "smoothMonotone",
        /// `start`, `middle` or `end`: a stepped line.
        step: Option<String> => "step",
        /// Series with the same stack are drawn one on another.
        stack: Option<String> => "stack",
        symbol: Option<String> => "symbol",
        symbol_size: Option<f64> => "symbolSize",
        show_symbol: Option<bool> => "showSymbol",
        /// Symbols where they are too many to see apart, too.
        show_all_symbol: Option<bool> => "showAllSymbol",
        line_width: Option<f64> => "lineStyle.width",
        line_type: Option<String> => "lineStyle.type",
        line_opacity: Option<f64> => "lineStyle.opacity",
        line_color: Option<String> => "lineStyle.color",
        connect_nulls: Option<bool> => "connectNulls",
        /// `lttb`, `average`, `min`, `max`, `minmax`, `sum`.
        sampling: Option<String> => "sampling",
        /// Fill the area under the line.
        area: Option<bool> => "@",
        area_color: Option<String> => "areaStyle.color",
        area_opacity: Option<f64> => "areaStyle.opacity",
        /// Cut to the plot area (true).
        clip: Option<bool> => "clip",
        /// Series of a higher `z` are drawn over the others; a line's is 3.
        z: Option<f64> => "z",
    }
}

series! {
    /// A line with the area under it filled: a `LineSeries` with `area` set.
    AreaSeries as "AreaSeries" = "line", labels label_position label_rotate rows values dataset axes {
        /// As a `LineSeries`' `smooth`; the area follows the curve.
        smooth: Data => "smooth",
        smooth_monotone: Option<String> => "smoothMonotone",
        step: Option<String> => "step",
        stack: Option<String> => "stack",
        symbol: Option<String> => "symbol",
        symbol_size: Option<f64> => "symbolSize",
        show_symbol: Option<bool> => "showSymbol",
        /// Symbols where they are too many to see apart, too.
        show_all_symbol: Option<bool> => "showAllSymbol",
        line_width: Option<f64> => "lineStyle.width",
        line_type: Option<String> => "lineStyle.type",
        line_opacity: Option<f64> => "lineStyle.opacity",
        line_color: Option<String> => "lineStyle.color",
        connect_nulls: Option<bool> => "connectNulls",
        sampling: Option<String> => "sampling",
        area_color: Option<String> => "areaStyle.color",
        area_opacity: Option<f64> => "areaStyle.opacity",
        clip: Option<bool> => "clip",
        /// As a `LineSeries`' `z`.
        z: Option<f64> => "z",
    }
}

series! {
    /// Bars from the axis to the values (`type: "bar"`).
    BarSeries as "BarSeries" = "bar", opacity labels label_position label_rotate rows values dataset axes {
        stack: Option<String> => "stack",
        /// Pixels, or a share of the band as `"60%"`; so are the limits.
        bar_width: Data => "barWidth",
        bar_max_width: Data => "barMaxWidth",
        bar_min_width: Data => "barMinWidth",
        /// The shortest a bar is, in pixels, so a small value beside a large
        /// one is still seen.
        bar_min_height: Option<f64> => "barMinHeight",
        /// Between bars of one category, as a share of a bar.
        bar_gap: Data => "barGap",
        /// Between categories: pixels, or a share of the band.
        bar_category_gap: Data => "barCategoryGap",
        border_radius: Option<f64> => "itemStyle.borderRadius",
        /// Each corner's radius: top left, top right, bottom right, bottom left.
        corner_radii: Vec<f64> => "itemStyle.borderRadius",
        border_color: Option<String> => "itemStyle.borderColor",
        border_width: Option<f64> => "itemStyle.borderWidth",
        show_background: Option<bool> => "showBackground",
        background_color: Option<String> => "backgroundStyle.color",
        /// The background's own corners (0); the bar's are `borderRadius`.
        background_radius: Option<f64> => "backgroundStyle.borderRadius",
        /// The low end of each bar's range, drawn as a whisker to `high`
        /// through the bar's middle; a bar without one has no range.
        low: Numbers => "@",
        /// The high end of each bar's range.
        high: Numbers => "@",
        low_role: Option<String> => "@",
        high_role: Option<String> => "@",
        /// The whisker's colour; the theme's text colour by default.
        range_color: Option<String> => "rangeStyle.color",
        /// The whisker's width in pixels, 1 by default.
        range_width: Option<f64> => "rangeStyle.width",
        /// As a `LineSeries`' `z`; a bar's is 2.
        z: Option<f64> => "z",
    }
}

series! {
    /// A symbol at each point (`type: "scatter"`).
    ScatterSeries as "ScatterSeries" = "scatter", opacity labels label_position label_rotate rows values dataset axes {
        symbol: Option<String> => "symbol",
        symbol_size: Option<f64> => "symbolSize",
        /// The symbols have no border without a colour; it is 1 wide.
        border_color: Option<String> => "itemStyle.borderColor",
        border_width: Option<f64> => "itemStyle.borderWidth",
        /// Draws all the points as one shape, of one colour, once there are
        /// `largeThreshold` (2000) of them.
        large: Option<bool> => "large",
        large_threshold: Option<f64> => "largeThreshold",
        z: Option<f64> => "z",
    }
}

series! {
    /// Slices of a circle or ring (`type: "pie"`).
    PieSeries as "PieSeries" = "pie", opacity labels label_position rows values dataset {
        /// `[outer]` or `[inner, outer]`, in pixels or as `"40%"`.
        radius: Vec<String> => "radius",
        center: Vec<String> => "center",
        /// `radius` or `area`: a Nightingale rose.
        rose_type: Option<String> => "roseType",
        start_angle: Option<f64> => "startAngle",
        clockwise: Option<bool> => "clockwise",
        end_angle: Option<f64> => "endAngle",
        pad_angle: Option<f64> => "padAngle",
        /// The least a slice takes, in degrees, so a small one is still seen.
        min_angle: Option<f64> => "minAngle",
        /// Slices of the same size where every value is 0 (true); none otherwise.
        still_show_zero_sum: Option<bool> => "stillShowZeroSum",
        /// How far a selected slice moves out (10).
        selected_offset: Option<f64> => "selectedOffset",
        /// How much larger a slice under the pointer is drawn (5).
        emphasis_scale_size: Option<f64> => "emphasis.scaleSize",
        label_line_visible: Option<bool> => "labelLine.show",
        /// The label line's length out from the slice, then along to the label.
        label_line_length: Option<f64> => "labelLine.length",
        label_line_length2: Option<f64> => "labelLine.length2",
        label_line_color: Option<String> => "labelLine.lineStyle.color",
        /// Labels are moved apart where they would meet (true).
        avoid_label_overlap: Option<bool> => "avoidLabelOverlap",
        border_radius: Option<f64> => "itemStyle.borderRadius",
        /// Each corner's radius: the inner edge's start and end, then the
        /// outer edge's.
        corner_radii: Vec<f64> => "itemStyle.borderRadius",
        border_color: Option<String> => "itemStyle.borderColor",
        border_width: Option<f64> => "itemStyle.borderWidth",
    }
}

series! {
    /// Open, close, low and high per category (`type: "candlestick"`).
    CandlestickSeries as "CandlestickSeries" = "candlestick", rows dataset axes {
        open: Numbers => "@",
        close: Numbers => "@",
        low: Numbers => "@",
        high: Numbers => "@",
        open_role: Option<String> => "@",
        close_role: Option<String> => "@",
        low_role: Option<String> => "@",
        high_role: Option<String> => "@",
        up_color: Option<String> => "itemStyle.color",
        down_color: Option<String> => "itemStyle.color0",
        up_border_color: Option<String> => "itemStyle.borderColor",
        down_border_color: Option<String> => "itemStyle.borderColor0",
        border_width: Option<f64> => "itemStyle.borderWidth",
        /// As a `BarSeries`' widths.
        bar_width: Data => "barWidth",
        bar_max_width: Data => "barMaxWidth",
        bar_min_width: Data => "barMinWidth",
        z: Option<f64> => "z",
    }
}

series! {
    /// A box and whiskers per category (`type: "boxplot"`).
    BoxplotSeries as "BoxplotSeries" = "boxplot", rows dataset axes {
        min: Numbers => "@",
        q1: Numbers => "@",
        median: Numbers => "@",
        q3: Numbers => "@",
        max: Numbers => "@",
        min_role: Option<String> => "@",
        q1_role: Option<String> => "@",
        median_role: Option<String> => "@",
        q3_role: Option<String> => "@",
        max_role: Option<String> => "@",
        box_width: Vec<String> => "boxWidth",
        border_color: Option<String> => "itemStyle.borderColor",
        border_width: Option<f64> => "itemStyle.borderWidth",
        /// As a `LineSeries`' `z`; a box's is 2.
        z: Option<f64> => "z",
    }
}

series! {
    /// A cell per x and y, coloured by its value (`type: "heatmap"`).
    HeatmapSeries as "HeatmapSeries" = "heatmap", labels label_position label_rotate rows values dataset axes {
        /// The y of each cell; its colour comes from `values`.
        y_values: Numbers => "@",
        y_role: Option<String> => "@",
        /// The cells have no border without a width.
        border_color: Option<String> => "itemStyle.borderColor",
        border_width: Option<f64> => "itemStyle.borderWidth",
        /// As a `LineSeries`' `z`; a heatmap's is 2.
        z: Option<f64> => "z",
    }
}

series! {
    /// A polygon per row over the radar's axes (`type: "radar"`).
    RadarSeries as "RadarSeries" = "radar", dataset {
        /// `[{ name, value: [...] }]`, one polygon each.
        rows: Data => "@",
        symbol: Option<String> => "symbol",
        symbol_size: Option<f64> => "symbolSize",
        line_width: Option<f64> => "lineStyle.width",
        line_color: Option<String> => "lineStyle.color",
        area: Option<bool> => "@",
        area_color: Option<String> => "areaStyle.color",
        area_opacity: Option<f64> => "areaStyle.opacity",
        /// The `RadarAxes` it is drawn over; the first by default.
        radar_axes: Option<ObjectId> => "@",
    }
}

series! {
    /// A dial (`type: "gauge"`).
    GaugeSeries as "GaugeSeries" = "gauge", rows values dataset {
        min: Option<f64> => "min",
        max: Option<f64> => "max",
        start_angle: Option<f64> => "startAngle",
        end_angle: Option<f64> => "endAngle",
        split_number: Option<i32> => "splitNumber",
        radius: Option<String> => "radius",
        center: Vec<String> => "center",
        progress: Option<bool> => "progress.show",
        progress_width: Option<f64> => "progress.width",
        pointer: Option<bool> => "pointer.show",
        detail_formatter: Option<String> => "detail.formatter",
        /// The number in the middle counts to a new value.
        detail_animates: Option<bool> => "detail.valueAnimation",
        detail_visible: Option<bool> => "detail.show",
        /// A colour, or `inherit` for the item's.
        detail_color: Option<String> => "detail.color",
        detail_size: Option<f64> => "detail.fontSize",
        /// Where the number stands from the centre: `[x, y]`, in pixels or
        /// percent of the radius.
        detail_offset: Vec<String> => "detail.offsetCenter",
        /// The items' names.
        title_visible: Option<bool> => "title.show",
        title_color: Option<String> => "title.color",
        title_size: Option<f64> => "title.fontSize",
        title_offset: Vec<String> => "title.offsetCenter",
        /// Whether the dial goes from `startAngle` with the clock (true).
        clockwise: Option<bool> => "clockwise",
        pointer_color: Option<String> => "pointer.itemStyle.color",
        /// In pixels, or percent of the radius (`60%`).
        pointer_length: Option<String> => "pointer.length",
        pointer_width: Option<f64> => "pointer.width",
        /// Whether several values' arcs lie over each other (true) or each
        /// takes a part of the width.
        progress_overlap: Option<bool> => "progress.overlap",
        /// A dot over the pointers' middle.
        anchor: Option<bool> => "anchor.show",
        anchor_size: Option<f64> => "anchor.size",
        anchor_color: Option<String> => "anchor.itemStyle.color",
        axis_line_visible: Option<bool> => "axisLine.show",
        axis_line_width: Option<f64> => "axisLine.lineStyle.width",
        /// `[[0.3, "green"], [1, "red"]]`: each colour and how far round the
        /// dial it goes, from 0 to 1.
        axis_line_colors: Data => "axisLine.lineStyle.color",
        axis_labels_visible: Option<bool> => "axisLabel.show",
        /// A colour, or `auto` for the arc's at the label's place.
        axis_label_color: Option<String> => "axisLabel.color",
        axis_label_size: Option<f64> => "axisLabel.fontSize",
        axis_label_distance: Option<f64> => "axisLabel.distance",
        /// ECharts' template: `{value} km/h`.
        axis_label_formatter: Option<String> => "axisLabel.formatter",
        split_lines: Option<bool> => "splitLine.show",
        split_line_color: Option<String> => "splitLine.lineStyle.color",
        split_line_width: Option<f64> => "splitLine.lineStyle.width",
        split_line_length: Option<f64> => "splitLine.length",
        split_line_distance: Option<f64> => "splitLine.distance",
        ticks_visible: Option<bool> => "axisTick.show",
        /// The ticks between two split lines (5).
        tick_split_number: Option<i32> => "axisTick.splitNumber",
        tick_color: Option<String> => "axisTick.lineStyle.color",
        tick_width: Option<f64> => "axisTick.lineStyle.width",
        tick_length: Option<f64> => "axisTick.length",
        tick_distance: Option<f64> => "axisTick.distance",
    }
}

series! {
    /// Steps narrowing by value (`type: "funnel"`).
    FunnelSeries as "FunnelSeries" = "funnel", labels label_position rows values dataset {
        min: Option<f64> => "min",
        max: Option<f64> => "max",
        min_size: Option<String> => "minSize",
        max_size: Option<String> => "maxSize",
        /// `descending`, `ascending` or `none`.
        sort: Option<String> => "sort",
        gap: Option<f64> => "gap",
        /// `vertical`, or `horizontal`: from left to right.
        orient: Option<String> => "orient",
        /// `left`, `right` or `center`; `top` or `bottom` when horizontal.
        funnel_align: Option<String> => "funnelAlign",
        label_line_visible: Option<bool> => "labelLine.show",
        label_line_length: Option<f64> => "labelLine.length",
        border_color: Option<String> => "itemStyle.borderColor",
        border_width: Option<f64> => "itemStyle.borderWidth",
        left: Option<String> => "left",
        top: Option<String> => "top",
        right: Option<String> => "right",
        bottom: Option<String> => "bottom",
        width: Option<String> => "width",
        height: Option<String> => "height",
    }
}

series! {
    /// Nodes and the links between them (`type: "graph"`).
    GraphSeries as "GraphSeries" = "graph", labels {
        /// `none` (the nodes' own x and y), `circular` or `force`.
        layout: Option<String> => "layout",
        /// `[{ name, x, y, value, category, symbolSize }]`.
        nodes: Data => "@",
        /// `[{ source, target, value, lineStyle, label }]`, by node name or index.
        links: Data => "@",
        categories: Data => "categories",
        symbol: Option<String> => "symbol",
        symbol_size: Option<f64> => "symbolSize",
        /// The view pans and zooms by drag and wheel.
        roam: Option<bool> => "roam",
        /// Where a drag or the wheel moves the view: over the graph's box
        /// (`selfRect`) or anywhere on the chart (`global`).
        roam_trigger: Option<String> => "roamTrigger",
        /// How far the view zooms out and in (`scaleLimit`).
        scale_min: Option<f64> => "scaleLimit.min",
        scale_max: Option<f64> => "scaleLimit.max",
        /// How much of the view's zoom the nodes take: 0 keeps their size.
        node_scale_ratio: Option<f64> => "nodeScaleRatio",
        /// The symbols at a link's two ends: `none`, `arrow`, `circle`, …
        edge_symbols: Vec<String> => "edgeSymbol",
        edge_symbol_size: Vec<f64> => "edgeSymbolSize",
        edge_label_visible: Option<bool> => "edgeLabel.show",
        edge_label_size: Option<f64> => "edgeLabel.fontSize",
        edge_label_color: Option<String> => "edgeLabel.color",
        edge_label_formatter: Option<String> => "edgeLabel.formatter",
        /// `middle`, `start`, `end`, `insideStart`, `insideEndTop`, …
        edge_label_position: Option<String> => "edgeLabel.position",
        /// How far a label at an end is from its node (5).
        edge_label_distance: Option<f64> => "edgeLabel.distance",
        line_width: Option<f64> => "lineStyle.width",
        line_opacity: Option<f64> => "lineStyle.opacity",
        line_color: Option<String> => "lineStyle.color",
        curveness: Option<f64> => "lineStyle.curveness",
        repulsion: Option<f64> => "force.repulsion",
        edge_length: Option<f64> => "force.edgeLength",
        gravity: Option<f64> => "force.gravity",
        /// How much of its speed a node keeps from step to step (0.6).
        friction: Option<f64> => "force.friction",
        /// The labels of a circular graph point out from its middle.
        rotate_labels: Option<bool> => "circular.rotateLabel",
        /// The box the graph is laid out in; the whole chart without them.
        left: Option<String> => "left",
        top: Option<String> => "top",
        right: Option<String> => "right",
        bottom: Option<String> => "bottom",
        width: Option<String> => "width",
        height: Option<String> => "height",
    }
}

series! {
    /// A tree of nodes (`type: "tree"`).
    TreeSeries as "TreeSeries" = "tree", labels label_rotate {
        /// `{ name, value, children: [...] }`.
        root: Data => "@",
        /// `orthogonal` or `radial`.
        layout: Option<String> => "layout",
        /// `LR`, `RL`, `TB`, `BT`.
        orient: Option<String> => "orient",
        initial_tree_depth: Option<i32> => "initialTreeDepth",
        /// `curve` or `polyline`.
        edge_shape: Option<String> => "edgeShape",
        line_color: Option<String> => "lineStyle.color",
        line_width: Option<f64> => "lineStyle.width",
        /// How far a curved edge bends (0.5).
        curveness: Option<f64> => "lineStyle.curveness",
        /// A click on a node folds or unfolds it.
        expand_and_collapse: Option<bool> => "expandAndCollapse",
        symbol: Option<String> => "symbol",
        symbol_size: Option<f64> => "symbolSize",
        left: Option<String> => "left",
        top: Option<String> => "top",
        right: Option<String> => "right",
        bottom: Option<String> => "bottom",
        width: Option<String> => "width",
        height: Option<String> => "height",
    }
}

series! {
    /// Nested rectangles by value (`type: "treemap"`).
    TreemapSeries as "TreemapSeries" = "treemap", labels {
        root: Data => "@",
        leaf_depth: Option<i32> => "leafDepth",
        /// `zoomToNode`, `link` or `false`.
        node_click: Option<String> => "nodeClick",
        /// The path from the root to the node shown, to click back up.
        breadcrumb: Option<bool> => "breadcrumb.show",
        breadcrumb_color: Option<String> => "breadcrumb.itemStyle.color",
        breadcrumb_text_color: Option<String> => "breadcrumb.itemStyle.textStyle.color",
        breadcrumb_text_size: Option<f64> => "breadcrumb.itemStyle.textStyle.fontSize",
        breadcrumb_height: Option<f64> => "breadcrumb.height",
        /// The width of a step whose node has no name (25).
        breadcrumb_empty_width: Option<f64> => "breadcrumb.emptyItemWidth",
        breadcrumb_left: Option<String> => "breadcrumb.left",
        breadcrumb_top: Option<String> => "breadcrumb.top",
        breadcrumb_right: Option<String> => "breadcrumb.right",
        breadcrumb_bottom: Option<String> => "breadcrumb.bottom",
        /// `[{ itemStyle: { borderWidth, gapWidth, borderColor }, … }]`: the
        /// style of each depth, from the root down.
        levels: Data => "levels",
        /// `desc`, `asc` or `none`: the order the children are laid in.
        sort: Option<String> => "sort",
        /// The width to height a rectangle is laid out towards (1.618).
        square_ratio: Option<f64> => "squareRatio",
        /// The least area, in square pixels, of a node that is drawn (10).
        visible_min: Option<f64> => "visibleMin",
        /// The part of the chart's area a click makes a node take (0.1024).
        zoom_to_node_ratio: Option<f64> => "zoomToNodeRatio",
        gap_width: Option<f64> => "itemStyle.gapWidth",
        border_color: Option<String> => "itemStyle.borderColor",
        border_width: Option<f64> => "itemStyle.borderWidth",
        left: Option<String> => "left",
        top: Option<String> => "top",
        right: Option<String> => "right",
        bottom: Option<String> => "bottom",
        width: Option<String> => "width",
        height: Option<String> => "height",
    }
}

series! {
    /// Nested rings by value (`type: "sunburst"`).
    SunburstSeries as "SunburstSeries" = "sunburst", labels {
        root: Data => "@",
        radius: Vec<String> => "radius",
        center: Vec<String> => "center",
        sort: Option<String> => "sort",
        /// `rootToNode`: a click on a ring shows it alone, and one in the
        /// middle goes back up. `false`: it does nothing.
        node_click: Option<String> => "nodeClick",
        /// `radial`, `tangential`, or none: how the labels turn with their ring.
        label_turn: Option<String> => "label.rotate",
        start_angle: Option<f64> => "startAngle",
        clockwise: Option<bool> => "clockwise",
        border_color: Option<String> => "itemStyle.borderColor",
        border_width: Option<f64> => "itemStyle.borderWidth",
    }
}

series! {
    /// Flows between nodes (`type: "sankey"`).
    SankeySeries as "SankeySeries" = "sankey", labels label_position {
        nodes: Data => "@",
        links: Data => "@",
        orient: Option<String> => "orient",
        node_width: Option<f64> => "nodeWidth",
        node_gap: Option<f64> => "nodeGap",
        /// `justify`, `left`, `right`.
        node_align: Option<String> => "nodeAlign",
        layout_iterations: Option<i32> => "layoutIterations",
        curveness: Option<f64> => "lineStyle.curveness",
        /// A colour, or `source`, `target` or `gradient`: that of the nodes
        /// a link joins.
        line_color: Option<String> => "lineStyle.color",
        line_opacity: Option<f64> => "lineStyle.opacity",
        /// `none` keeps each column's nodes in the order written, where they
        /// are otherwise moved to where their links go.
        sort: Option<String> => "sort",
        left: Option<String> => "left",
        top: Option<String> => "top",
        right: Option<String> => "right",
        bottom: Option<String> => "bottom",
        width: Option<String> => "width",
        height: Option<String> => "height",
    }
}

series! {
    /// A line per row across the parallel axes (`type: "parallel"`).
    ParallelSeries as "ParallelSeries" = "parallel", dataset {
        /// One array of values per line, one value per axis.
        rows: Data => "@",
        line_width: Option<f64> => "lineStyle.width",
        line_color: Option<String> => "lineStyle.color",
        line_opacity: Option<f64> => "lineStyle.opacity",
        /// Bends the lines: `true`, or how much from 0 to 1 (0.3).
        smooth: Data => "smooth",
        /// The `ParallelArea` whose axes it crosses; the first by default.
        parallel_area: Option<ObjectId> => "@",
        /// A line's opacity while it is inside every brushed interval (1).
        active_opacity: Option<f64> => "activeOpacity",
        /// A line's opacity while it is outside one (0.05).
        inactive_opacity: Option<f64> => "inactiveOpacity",
    }
}

/// Calls `$m!` with every element type.
macro_rules! every_element {
    ($m:ident) => {
        $m!(
            Title,
            Legend,
            Tooltip,
            PlotArea,
            ValueAxis,
            CategoryAxis,
            TimeAxis,
            LogAxis,
            DataZoom,
            ColorScale,
            ColorSteps,
            Dataset,
            RadarAxes,
            ParallelArea,
            ParallelAxis,
            LineSeries,
            AreaSeries,
            BarSeries,
            ScatterSeries,
            PieSeries,
            CandlestickSeries,
            BoxplotSeries,
            HeatmapSeries,
            RadarSeries,
            GaugeSeries,
            FunnelSeries,
            GraphSeries,
            TreeSeries,
            TreemapSeries,
            SunburstSeries,
            SankeySeries,
            ParallelSeries
        )
    };
}
pub(crate) use every_element;

/// The parts of `obj` if it is an element, read untracked.
pub(crate) fn parts_of(engine: &Engine, obj: ObjectId) -> Option<Parts> {
    macro_rules! try_each {
        ($($t:ident),*) => {
            $(
                if engine.with(obj, |_: &$t| ()).is_ok() {
                    let mut p = $t::parts(engine, obj);
                    if stringify!($t) == "AreaSeries" {
                        p.words.push(("area", "true".to_owned()));
                    }
                    p.fresh = true;
                    return Some(p);
                }
            )*
        };
    }
    every_element!(try_each);
    None
}

/// What the importer knows of every element type, in the order it writes them.
pub fn descriptions() -> Vec<&'static Description> {
    macro_rules! each {
        ($($t:ident),*) => { vec![$(&$t::DESCRIPTION),*] };
    }
    every_element!(each)
}
