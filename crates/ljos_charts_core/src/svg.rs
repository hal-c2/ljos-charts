//! A scene as SVG markup: what the DOM side of ljos-web shows when a chart
//! is drawn as elements rather than on a canvas.
//!
//! Ported in spirit from ZRender `src/svg/Painter.ts` and
//! `src/svg/graphic.ts` (`brushSVGPath`, `brushSVGTSpan`): one element per
//! mark, gradients in `<defs>`. ZRender patches a virtual DOM between
//! frames; here the whole document is written, and the host replaces it or
//! diffs it as it likes.

use std::fmt::Write as _;

use crate::color::Color;
use crate::scene::{Align, Baseline, Fill, Mark, Path, Scene, Seg, Stop};

fn num(out: &mut String, v: f64) {
    // Two decimals is a hundredth of a pixel: finer than any screen shows.
    let r = (v * 100.0).round() / 100.0;
    if r == r.trunc() {
        let _ = write!(out, "{}", r as i64);
    } else {
        let _ = write!(out, "{r}");
    }
}

fn color(out: &mut String, attr: &str, c: Color) {
    let _ = write!(
        out,
        " {attr}=\"rgb({},{},{})\"",
        (c.r * 255.0).round() as u8,
        (c.g * 255.0).round() as u8,
        (c.b * 255.0).round() as u8
    );
    if c.a < 1.0 {
        let _ = write!(
            out,
            " {attr}-opacity=\"{}\"",
            (c.a * 1000.0).round() / 1000.0
        );
    }
}

fn path_data(out: &mut String, path: &Path) {
    for seg in &path.segs {
        match *seg {
            Seg::Move(p) => {
                out.push('M');
                num(out, p.x);
                out.push(' ');
                num(out, p.y);
            }
            Seg::Line(p) => {
                out.push('L');
                num(out, p.x);
                out.push(' ');
                num(out, p.y);
            }
            Seg::Quad(c, p) => {
                out.push('Q');
                for (i, q) in [c, p].iter().enumerate() {
                    if i > 0 {
                        out.push(' ');
                    }
                    num(out, q.x);
                    out.push(' ');
                    num(out, q.y);
                }
            }
            Seg::Cubic(a, b, p) => {
                out.push('C');
                for (i, q) in [a, b, p].iter().enumerate() {
                    if i > 0 {
                        out.push(' ');
                    }
                    num(out, q.x);
                    out.push(' ');
                    num(out, q.y);
                }
            }
            Seg::Close => out.push('Z'),
        }
    }
}

fn escape(out: &mut String, text: &str) {
    for ch in text.chars() {
        match ch {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            c => out.push(c),
        }
    }
}

fn stops(defs: &mut String, stops: &[Stop]) {
    for s in stops {
        let _ = write!(defs, "<stop offset=\"{}\"", s.offset);
        color(defs, "stop-color", s.color);
        defs.push_str("/>");
    }
}

/// The fill attribute for `fill`, adding a gradient to `defs` when it is one.
fn fill_attr(out: &mut String, defs: &mut String, next_id: &mut usize, fill: &Fill) {
    match fill {
        Fill::Solid(c) => color(out, "fill", *c),
        Fill::Linear {
            start,
            end,
            stops: s,
        } => {
            let id = *next_id;
            *next_id += 1;
            let _ = write!(
                defs,
                "<linearGradient id=\"g{id}\" gradientUnits=\"userSpaceOnUse\" x1=\""
            );
            num(defs, start.x);
            defs.push_str("\" y1=\"");
            num(defs, start.y);
            defs.push_str("\" x2=\"");
            num(defs, end.x);
            defs.push_str("\" y2=\"");
            num(defs, end.y);
            defs.push_str("\">");
            stops(defs, s);
            defs.push_str("</linearGradient>");
            let _ = write!(out, " fill=\"url(#g{id})\"");
        }
        Fill::Radial {
            center,
            radius,
            stops: s,
        } => {
            let id = *next_id;
            *next_id += 1;
            let _ = write!(
                defs,
                "<radialGradient id=\"g{id}\" gradientUnits=\"userSpaceOnUse\" cx=\""
            );
            num(defs, center.x);
            defs.push_str("\" cy=\"");
            num(defs, center.y);
            defs.push_str("\" r=\"");
            num(defs, *radius);
            defs.push_str("\">");
            stops(defs, s);
            defs.push_str("</radialGradient>");
            let _ = write!(out, " fill=\"url(#g{id})\"");
        }
    }
}

/// `scene` as a standalone `<svg>` of `width` × `height`.
pub fn to_svg(scene: &Scene, width: f64, height: f64) -> String {
    let mut body = String::with_capacity(scene.marks.len() * 64);
    let mut defs = String::new();
    let mut ids = 0usize;
    for mark in &scene.marks {
        match mark {
            Mark::Rect {
                rect,
                radius,
                fill,
                stroke,
            } => {
                body.push_str("<rect x=\"");
                num(&mut body, rect.x);
                body.push_str("\" y=\"");
                num(&mut body, rect.y);
                body.push_str("\" width=\"");
                num(&mut body, rect.w);
                body.push_str("\" height=\"");
                num(&mut body, rect.h);
                body.push('"');
                if *radius > 0.0 {
                    body.push_str(" rx=\"");
                    num(&mut body, *radius);
                    body.push('"');
                }
                match fill {
                    Some(f) => fill_attr(&mut body, &mut defs, &mut ids, f),
                    None => body.push_str(" fill=\"none\""),
                }
                if let Some(s) = stroke {
                    color(&mut body, "stroke", s.color);
                    body.push_str(" stroke-width=\"");
                    num(&mut body, s.width);
                    body.push('"');
                }
                body.push_str("/>");
            }
            Mark::Path { path, fill, stroke } => {
                body.push_str("<path d=\"");
                path_data(&mut body, path);
                body.push('"');
                match fill {
                    Some(f) => fill_attr(&mut body, &mut defs, &mut ids, f),
                    None => body.push_str(" fill=\"none\""),
                }
                if let Some(s) = stroke {
                    color(&mut body, "stroke", s.color);
                    body.push_str(" stroke-width=\"");
                    num(&mut body, s.width);
                    body.push_str("\" stroke-linejoin=\"round\"");
                }
                body.push_str("/>");
            }
            Mark::Shadow {
                rect,
                radius,
                blur,
                color: c,
            } => {
                let id = ids;
                ids += 1;
                let _ = write!(
                    defs,
                    "<filter id=\"f{id}\" x=\"-50%\" y=\"-50%\" width=\"200%\" height=\"200%\"><feGaussianBlur stdDeviation=\""
                );
                num(&mut defs, blur / 2.0);
                defs.push_str("\"/></filter>");
                body.push_str("<rect x=\"");
                num(&mut body, rect.x);
                body.push_str("\" y=\"");
                num(&mut body, rect.y);
                body.push_str("\" width=\"");
                num(&mut body, rect.w);
                body.push_str("\" height=\"");
                num(&mut body, rect.h);
                body.push_str("\" rx=\"");
                num(&mut body, *radius);
                body.push('"');
                color(&mut body, "fill", *c);
                let _ = write!(body, " filter=\"url(#f{id})\"/>");
            }
            Mark::Text(t) => {
                body.push_str("<text x=\"");
                num(&mut body, t.at.x);
                body.push_str("\" y=\"");
                num(&mut body, t.at.y);
                body.push_str("\" font-size=\"");
                num(&mut body, f64::from(t.size));
                body.push('"');
                if t.bold {
                    body.push_str(" font-weight=\"bold\"");
                }
                body.push_str(match t.align {
                    Align::Left => "",
                    Align::Center => " text-anchor=\"middle\"",
                    Align::Right => " text-anchor=\"end\"",
                });
                body.push_str(match t.baseline {
                    Baseline::Top => " dominant-baseline=\"hanging\"",
                    Baseline::Middle => " dominant-baseline=\"central\"",
                    Baseline::Bottom => " dominant-baseline=\"text-after-edge\"",
                });
                if t.rotate != 0.0 {
                    body.push_str(" transform=\"rotate(");
                    num(&mut body, t.rotate.to_degrees());
                    body.push(' ');
                    num(&mut body, t.at.x);
                    body.push(' ');
                    num(&mut body, t.at.y);
                    body.push_str(")\"");
                }
                color(&mut body, "fill", t.color);
                body.push('>');
                escape(&mut body, &t.text);
                body.push_str("</text>");
            }
        }
    }
    let mut out = String::with_capacity(body.len() + defs.len() + 160);
    out.push_str("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"");
    num(&mut out, width);
    out.push_str("\" height=\"");
    num(&mut out, height);
    out.push_str("\" viewBox=\"0 0 ");
    num(&mut out, width);
    out.push(' ');
    num(&mut out, height);
    out.push_str("\" font-family=\"sans-serif\">");
    if !defs.is_empty() {
        out.push_str("<defs>");
        out.push_str(&defs);
        out.push_str("</defs>");
    }
    out.push_str(&body);
    out.push_str("</svg>");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::{Estimate, Point, Rect, Stroke, Text};

    #[test]
    fn each_mark_is_one_element_and_gradients_go_in_defs() {
        let mut s = Scene::default();
        s.rect(Rect::new(0.0, 0.0, 10.0, 5.5), Fill::Solid(Color::WHITE));
        s.fill_path(
            Path::rect(Rect::new(1.0, 1.0, 2.0, 2.0)),
            Fill::Linear {
                start: Point::new(0.0, 0.0),
                end: Point::new(0.0, 1.0),
                stops: vec![
                    Stop {
                        offset: 0.0,
                        color: Color::BLACK,
                    },
                    Stop {
                        offset: 1.0,
                        color: Color::WHITE,
                    },
                ],
            },
        );
        s.stroke_path(
            Path::polyline(&[Point::new(0.0, 0.0), Point::new(3.0, 4.0)]),
            Stroke {
                color: Color::BLACK,
                width: 2.0,
            },
        );
        s.text(Text {
            at: Point::new(5.0, 5.0),
            text: "a<b".into(),
            size: 12.0,
            color: Color::BLACK,
            align: Align::Center,
            baseline: Baseline::Middle,
            bold: false,
            rotate: 0.0,
        });
        let svg = to_svg(&s, 100.0, 50.0);
        assert!(svg.contains(
            "<rect x=\"0\" y=\"0\" width=\"10\" height=\"5.5\" fill=\"rgb(255,255,255)\"/>"
        ));
        assert!(svg.contains("<defs><linearGradient id=\"g0\""));
        assert!(svg.contains("fill=\"url(#g0)\""));
        assert!(svg.contains("d=\"M0 0L3 4\""));
        assert!(svg.contains(">a&lt;b</text>"));
    }

    #[test]
    fn a_whole_chart_writes_as_svg() {
        let mut chart = crate::Chart::new();
        chart.set_option(
            &serde_json::json!({
                "xAxis": {"type": "category", "data": ["a", "b"]},
                "yAxis": {},
                "series": [{"type": "bar", "data": [1, 2]}]
            }),
            false,
        );
        let scene = chart.build((300.0, 200.0), &Estimate, crate::Anim::default());
        let svg = to_svg(&scene, 300.0, 200.0);
        assert!(svg.starts_with("<svg"));
        assert!(svg.matches("<rect").count() >= 2);
    }
}
