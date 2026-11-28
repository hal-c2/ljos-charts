//! The desktop's picture of a demo, off-screen. `ljos render` knows only
//! QML's own types and `Chart` is this crate's, so the picture is made here
//! with the `ljos::render` that command uses.
//!
//! usage: picture <qml dir> <scene.qml> <width> <height> <out.png> [name=value…]
//!
//! `settle=MS` is how long the virtual clock runs before the picture (1500
//! by default: the entrance has finished). Any other `name=value` is a
//! property of the scene's root (`dark=true`, `reducedMotion=true`,
//! `probeX=250`), written as a file using the scene would write it.

use std::path::Path;

use anyhow::Context as _;

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [dir, scene, width, height, out, settings @ ..] = args.as_slice() else {
        anyhow::bail!(
            "usage: picture <qml dir> <scene.qml> <width> <height> <out.png> [name=value…]"
        );
    };
    let (settle, settings): (Vec<&String>, Vec<&String>) =
        settings.iter().partition(|s| s.starts_with("settle="));
    let settle_ms = settle
        .last()
        .map_or(Ok(1500), |s| s["settle=".len()..].parse())?;
    let picture = ljos::render::Picture::new(width.parse()?, height.parse()?).settle(settle_ms);
    ljos::render::set_fonts(ljos::render::Fonts::Bundled);
    let dir = Path::new(dir);
    if settings.is_empty() {
        return take(&picture, dir, scene, out);
    }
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
    // Beside the demo, so the types of its directory are in scope; gone
    // once the picture is taken.
    let file = format!("Picture{}.qml", std::process::id());
    let path = dir.join(&file);
    std::fs::write(&path, qml)?;
    let result = take(&picture, dir, &file, out);
    let _ = std::fs::remove_file(&path);
    result
}

fn take(picture: &ljos::render::Picture, dir: &Path, scene: &str, out: &str) -> anyhow::Result<()> {
    let engine = ljos::App::new("picture")
        .register(ljos_charts::register)
        .qml_dir(dir, scene)
        .context("the scene")?
        .build_engine();
    picture.install(&engine);
    let root = engine
        .create_from_url(scene, None, Vec::new())
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    let png = picture
        .png(&engine, root)
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    std::fs::write(out, png)?;
    Ok(())
}
