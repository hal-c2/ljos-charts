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
//! - `{"advance":ms}`: time passes.
//! - `{"call":"name","args":[…]}`: calls a method of the demo's `chart`.
//! - `{"read":"name"}`: a property of the demo's root (`lastEvent`,
//!   `eventLog`), or `chart.name` of its chart.
//! - `{"write":"name","value":v}`: sets a property of the demo's root.

use std::io::{BufRead as _, Write as _};
use std::path::Path;

use anyhow::Context as _;
use ljos::item::{MouseButtons, PointerEvent, WheelEvent};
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
        return Ok(to_json(&v));
    }
    if let Some(name) = step.get("read").and_then(Json::as_str) {
        let v = match name.strip_prefix("chart.") {
            Some(prop) => engine.read_by_name(chart, prop),
            None => engine.read_by_name(root, name),
        };
        return Ok(to_json(&v));
    }
    if let Some(name) = step.get("write").and_then(Json::as_str) {
        let v = to_value(step.get("value").unwrap_or(&Json::Null));
        engine
            .write_by_name(root, name, v)
            .map_err(|e| anyhow::anyhow!("{name}: {e}"))?;
        window.settle().map_err(|e| anyhow::anyhow!("{e}"))?;
        return Ok(Json::Null);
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

fn to_value(v: &Json) -> Value {
    match v {
        Json::Null => Value::Null,
        Json::Bool(b) => Value::Bool(*b),
        Json::Number(n) => Value::Real(n.as_f64().unwrap_or(f64::NAN)),
        Json::String(s) => Value::from(s.as_str()),
        // A method of the chart takes structured values as JSON text.
        other => Value::from(other.to_string().as_str()),
    }
}

fn to_json(v: &Value) -> Json {
    match v {
        Value::Undefined | Value::Null => Json::Null,
        Value::Bool(b) => Json::Bool(*b),
        Value::Int(n) => json!(n),
        Value::Real(n) => json!(n),
        other => Json::String(other.to_js_string().to_string()),
    }
}
