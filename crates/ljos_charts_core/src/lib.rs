//! Apache ECharts' option model, scales, layouts and interaction, ported to
//! Rust. A [`chart::Chart`] takes an ECharts option as JSON and draws a
//! [`scene::Scene`] of plain marks (rectangles, paths, text, shadows) that a
//! backend paints: the Ljós display list natively, the DOM and SVG on the web.
//!
//! This is a derived work of Apache ECharts and ZRender; each module names
//! the files it is ported from. Not affiliated with or endorsed by the
//! Apache Software Foundation.

pub mod aria;
pub mod cartesian;
pub mod chart;
pub mod color;
pub mod component;
pub mod curve;
pub mod data;
pub mod formatter;
pub mod layout;
pub mod model;
pub mod number;
pub mod option;
pub mod pie;
pub mod scale;
pub mod scene;
pub mod series;
pub mod svg;
pub mod theme;
pub mod visual_map;
pub mod zoom;

pub use aria::Spoken;
pub use chart::{Chart, Response, Step};
pub use formatter::Question;
pub use model::Anim;
pub use scene::{Measure, Scene};
pub use theme::Theme;
