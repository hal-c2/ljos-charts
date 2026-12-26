//! Drives a demo on the desktop off-screen, as a person would: pointer and
//! wheel input reaches the window and goes through the items and handlers
//! the demo has, on a clock that moves only when told. The scenarios of
//! `features/` run their steps through this and through Chromium for the
//! web, with the same vocabulary.
//!
//! usage: drive <qml dir> <scene.qml> <width> <height> [name=value…]
//!
//! Reads one step per line on stdin, as JSON, and answers each with one
//! line of JSON on stdout: `{"ok":…}` or `{"error":"…"}`.
//!
//! - `{"move":[x,y]}`, `{"press":[x,y]}`, `{"release":[x,y]}`: the mouse,
//!   in window coordinates. A move with the button down after a press drags.
//! - `{"wheel":[x,y,notches]}`: a wheel turned away from the person (up)
//!   by `notches`.
//! - `{"leave":true}`: the pointer leaves the window.
//! - `{"key":"Right"}`: a key is pressed and let go.
//! - `{"advance":ms}`: time passes.
//! - `{"call":"name","args":[…]}`: calls a method of the demo's `chart`.
//! - `{"read":"name"}`: a property of the demo's root, or of an object one
//!   names (`chart.cursor`, `sales.values`).
//! - `{"write":"name","value":v}`: sets such a property.
//! - `{"events":true}`: the rows of the demo's `events` model, what its
//!   chart told.
//! - `{"spoken":true}`: what a screen reader is told of the chart: its
//!   `role`, `name` and `description`, and whether it has the `focus`.
//! - `{"logged":true}`: the warnings logged since this was last asked.

use std::io::{BufRead as _, Write as _};
use std::path::Path;
use std::{cell::RefCell, rc::Rc};

use anyhow::Context as _;
use ljos::item::{MouseButtons, PointerEvent, WheelEvent};
use ljos::keys::{KeyEvent, key};
use ljos::prelude::*;
use ljos::testing::TestWindow;
use serde_json::{Value as Json, json};

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [dir, scene, width, height, settings @ ..] = args.as_slice() else {
        anyhow::bail!("usage: drive <qml dir> <scene.qml> <width> <height> [name=value…]");
    };
    let dir = Path::new(dir);
    let engine = ljos::App::new("drive")
        .register(ljos_charts::register)
        .qml_dir(dir, scene)
        .context("the scene")?
        .build_engine();
    let logged = Rc::new(RefCell::new(Vec::new()));
    let log = Rc::clone(&logged);
    engine.add_log_listener(move |entry| {
        if entry.level == LogLevel::Warning {
            log.borrow_mut().push(entry.message.clone());
        }
    });
    let mut window = TestWindow::new(&engine, width.parse()?, height.parse()?);
    let root = engine
        .create_from_url(scene, None, Vec::new())
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    for s in settings {
        let (k, v) = s.split_once('=').context("a setting is name=value")?;
        engine
            .write_by_name(root, k, to_value(&setting(v)))
            .map_err(|e| anyhow::anyhow!("{k}: {e}"))?;
    }
    window.show(root).map_err(|e| anyhow::anyhow!("{e}"))?;
    let chart = match engine.read_by_name(root, "chart") {
        Value::Object(id) => id,
        other => anyhow::bail!("the demo has no `chart` (it is {other:?})"),
    };

    let mut held = false;
    let stdout = std::io::stdout();
    for line in std::io::stdin().lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let answer = match serde_json::from_str::<Json>(&line) {
            Ok(step) if step.get("logged").is_some() => Ok(json!(logged.take())),
            Ok(step) => step_once(&engine, &mut window, root, chart, &mut held, &step),
            Err(e) => Err(anyhow::anyhow!("not JSON: {e}")),
        };
        let out = match answer {
            Ok(v) => json!({ "ok": v }),
            Err(e) => json!({ "error": format!("{e:#}") }),
        };
        let mut lock = stdout.lock();
        writeln!(lock, "{out}")?;
        lock.flush()?;
    }
    Ok(())
}

fn step_once(
    engine: &Engine,
    window: &mut TestWindow,
    root: ObjectId,
    chart: ObjectId,
    held: &mut bool,
    step: &Json,
) -> anyhow::Result<Json> {
    let point = |v: &Json| -> anyhow::Result<(f64, f64)> {
        let x = v.get(0).and_then(Json::as_f64).context("x")?;
        let y = v.get(1).and_then(Json::as_f64).context("y")?;
        Ok((x, y))
    };
    let now = window.now();
    if let Some(p) = step.get("move") {
        let (x, y) = point(p)?;
        let buttons = if *held {
            MouseButtons::LEFT
        } else {
            MouseButtons::empty()
        };
        return Ok(json!(
            window.pointer(&PointerEvent::moved(x, y, buttons, now))
        ));
    }
    if let Some(p) = step.get("press") {
        let (x, y) = point(p)?;
        *held = true;
        return Ok(json!(window.pointer(&PointerEvent::press(x, y, now))));
    }
    if let Some(p) = step.get("release") {
        let (x, y) = point(p)?;
        *held = false;
        return Ok(json!(window.pointer(&PointerEvent::release(x, y, now))));
    }
    if let Some(p) = step.get("wheel") {
        let (x, y) = point(p)?;
        let notches = p.get(2).and_then(Json::as_f64).context("notches")?;
        return Ok(json!(
            window.wheel(&WheelEvent::notches(x, y, 0.0, notches, now))
        ));
    }
    if step.get("leave").is_some() {
        return Ok(json!(window.pointer(&PointerEvent::leave(now))));
    }
    if let Some(name) = step.get("key").and_then(Json::as_str) {
        let key = match name {
            "Left" => key::LEFT,
            "Right" => key::RIGHT,
            "Up" => key::UP,
            "Down" => key::DOWN,
            "Home" => key::HOME,
            "End" => key::END,
            "Escape" => key::ESCAPE,
            "Tab" => key::TAB,
            other => anyhow::bail!("no such key: {other}"),
        };
        let taken = window.key(&KeyEvent::press(key));
        window.key(&KeyEvent::release(key));
        return Ok(json!(taken));
    }
    if step.get("spoken").is_some() {
        window
            .set_accessibility_active(true)
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        let node = window.accessible_node(chart);
        let mut left = vec![window.accessibility_tree()];
        while let Some(n) = left.pop() {
            if node.is_some() && n.key == node {
                return Ok(json!({
                    "role": n.role,
                    "name": n.name,
                    "description": n.description,
                    "focus": n.focused,
                }));
            }
            left.extend(n.children);
        }
        return Ok(Json::Null);
    }
    if let Some(ms) = step.get("advance") {
        window
            .advance(ms.as_u64().context("ms")?)
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        return Ok(Json::Null);
    }
    if let Some(name) = step.get("call").and_then(Json::as_str) {
        let args: Vec<Value> = step
            .get("args")
            .and_then(Json::as_array)
            .map(|a| a.iter().map(to_value).collect())
            .unwrap_or_default();
        let v = engine
            .invoke_by_name(chart, name, &args)
            .map_err(|e| anyhow::anyhow!("{name}: {e}"))?;
        window.settle().map_err(|e| anyhow::anyhow!("{e}"))?;
        return Ok(to_json(engine, &v));
    }
    if let Some(name) = step.get("read").and_then(Json::as_str) {
        let (obj, prop) = owner(engine, root, name)?;
        return Ok(to_json(engine, &engine.read_by_name(obj, prop)));
    }
    if let Some(name) = step.get("write").and_then(Json::as_str) {
        let (obj, prop) = owner(engine, root, name)?;
        let v = to_value(step.get("value").unwrap_or(&Json::Null));
        engine
            .write_by_name(obj, prop, v)
            .map_err(|e| anyhow::anyhow!("{name}: {e}"))?;
        window.settle().map_err(|e| anyhow::anyhow!("{e}"))?;
        return Ok(Json::Null);
    }
    if step.get("events").is_some() {
        let model = engine.model_from_value(&engine.read_by_name(root, "events"), Some(root));
        let roles = model.role_names();
        let rows: Vec<Json> = (0..model.row_count())
            .map(|r| {
                Json::Object(
                    roles
                        .iter()
                        .map(|role| {
                            (
                                role.to_string(),
                                to_json(engine, &model.data(engine, r, role)),
                            )
                        })
                        .collect(),
                )
            })
            .collect();
        return Ok(Json::Array(rows));
    }
    anyhow::bail!("no such step: {step}")
}

/// A setting's text as the value it reads as: a boolean, a number or text.
fn setting(v: &str) -> Json {
    match v {
        "true" => Json::Bool(true),
        "false" => Json::Bool(false),
        _ => v
            .parse::<f64>()
            .map_or_else(|_| Json::String(v.to_owned()), |n| json!(n)),
    }
}

/// The object `path` names from the demo's root, and the property it ends
/// with: `values` is the root's, `sales.values` that of its `sales`.
fn owner<'a>(
    engine: &Engine,
    root: ObjectId,
    path: &'a str,
) -> anyhow::Result<(ObjectId, &'a str)> {
    let mut obj = root;
    let mut parts: Vec<&str> = path.split('.').collect();
    let last = parts.pop().context("a property")?;
    for p in parts {
        obj = match engine.read_by_name(obj, p) {
            Value::Object(id) => id,
            other => anyhow::bail!("{p} is not an object (it is {other:?})"),
        };
    }
    Ok((obj, last))
}

/// A step's value as the engine's: arrays as lists, objects as records.
fn to_value(v: &Json) -> Value {
    match v {
        Json::Number(n) => Value::Real(n.as_f64().unwrap_or(f64::NAN)),
        other => LjosValue::to_value(other),
    }
}

fn to_json(engine: &Engine, v: &Value) -> Json {
    match engine.plain(v) {
        Value::Undefined | Value::Null => Json::Null,
        Value::Real(n) if !n.is_finite() => Json::Null,
        v @ (Value::Bool(_)
        | Value::Int(_)
        | Value::Real(_)
        | Value::String(_)
        | Value::List(_)
        | Value::Map(_)) => <Json as LjosValue>::from_value(&v)
            .unwrap_or_else(|_| Json::String(v.to_js_string().to_string())),
        other => Json::String(other.to_js_string().to_string()),
    }
}
