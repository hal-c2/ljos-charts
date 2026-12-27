//! A benchmark scene in a real desktop window, through the shell and its
//! renderer, as an application would show it. `bench/run.mjs` starts it in
//! a headless compositor (ljos-ui's `desktop:cua` sandbox), reads the
//! `BENCH` lines the scene logs and samples the process's memory.
//!
//! usage: bench <qml dir> <scene.qml> <width> <height> [name=value…]
//!
//! Each `name=value` is a property of the scene's root (`test=scatter`,
//! `n=10000`), written as a file using the scene would write it.

use std::path::Path;

use anyhow::Context as _;

fn main() -> anyhow::Result<ljos::Exit> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [dir, scene, width, height, settings @ ..] = args.as_slice() else {
        anyhow::bail!("usage: bench <qml dir> <scene.qml> <width> <height> [name=value…]");
    };
    let dir = Path::new(dir);
    let name = scene.trim_end_matches(".qml");
    let mut qml = format!("import QtQuick\n{name} {{\n");
    for s in settings {
        let (k, v) = s.split_once('=').context("a setting is name=value")?;
        let v = if v == "true" || v == "false" || v.parse::<f64>().is_ok() {
            v.to_owned()
        } else {
            format!("{v:?}")
        };
        qml.push_str(&format!("    {k}: {v}\n"));
    }
    qml.push_str("}\n");
    // Beside the scene, so the types of its directory are in scope.
    let file = format!("Bench{}", std::process::id());
    let path = dir.join(format!("{file}.qml"));
    std::fs::write(&path, qml)?;
    let app = ljos::App::new("ljos-charts bench")
        .size(width.parse()?, height.parse()?)
        .register(ljos_charts::register)
        .qml_dir(dir, &file);
    let result = match app {
        Ok(app) => app.run().map_err(|e| anyhow::anyhow!("{e}")),
        Err(e) => Err(anyhow::anyhow!("{e}")),
    };
    let _ = std::fs::remove_file(&path);
    result
}
