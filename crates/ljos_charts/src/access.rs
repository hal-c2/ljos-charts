//! What a chart is to someone who does not see it: a graphic, named by its
//! title and described by its series and their values
//! (`ljos_charts_core::aria`). They are defaults: an author's
//! `Accessible.name` or `Accessible.description` is told in their place.
//!
//! The words are taken from the drawing a paint has just made: a change
//! costs no drawing of its own, however many come between two frames.
//!
//! Natively they are bindings on the item's `Accessible` object, which is
//! made only once an assistive technology listens or the QML names it, so a
//! chart nobody asks about never works out its words. The bindings are told
//! after the paint, outside of it. On the web a page is read from its
//! elements, so the words go on the item's element as the chart is painted,
//! and only when they changed.

use super::*;

/// `Accessible.Graphic`.
const GRAPHIC: i32 = 40;

/// A graphic without a name is passed over by some screen readers.
fn name_of(s: &Spoken) -> &str {
    if s.title.is_empty() {
        "Chart"
    } else {
        &s.title
    }
}

/// What the chart, as just drawn, says that it was not told to say yet. At
/// the first paint after what it says changed, for a chart whose data keeps
/// coming may never come to rest, and once more when the entrance and the
/// morph are over. `anew`: nothing told before counts.
fn news(state: &mut State, anim: Anim, anew: bool) -> Option<Spoken> {
    let still = anim.reveal >= 1.0 && anim.morph >= 1.0;
    let stale = std::mem::take(&mut state.stale);
    if !anew && !stale && (!still || state.told.settled) {
        return None;
    }
    state.told.settled = still;
    let words = state.chart.spoken();
    (anew || state.told.words.as_ref() != Some(&words)).then_some(words)
}

#[cfg(not(target_arch = "wasm32"))]
mod imp {
    use super::*;

    use std::time::Duration;

    use ljos::ljos_engine::{Atom, EngineError, MetaRef, NodeId, Provenance, WeakEngine};
    use ljos_quick::{Accessible, AccessibleAttached, register_accessible_defaults};

    /// How long a change waits for the paint that shows it. A chart
    /// scrolled out of view gets none, and is laid out for its words then.
    const UNPAINTED: Duration = Duration::from_millis(100);

    /// What a chart's bindings were last told.
    #[derive(Debug, Default)]
    pub(crate) struct Told {
        /// `None` until something asks.
        pub(super) words: Option<Spoken>,
        /// Told, or found to say the same, by a paint at rest.
        pub(super) settled: bool,
        /// The objects declared in the chart as the bindings last read them.
        kids: Vec<ObjectId>,
        /// `catch_up` is to come.
        due: bool,
    }

    /// The node each chart's words are read through: nothing the engine
    /// tracks says that a chart was painted, so `tell` does.
    #[derive(Default)]
    struct Words(RefCell<HashMap<ObjectId, NodeId>>);

    pub(crate) fn register(engine: &Engine) {
        register_accessible_defaults(engine, MetaRef::Static(Chart::static_meta()), defaults);
    }

    fn defaults(engine: &Engine, chart: ObjectId) -> Result<(), EngineError> {
        let meta = MetaRef::Static(Accessible::static_meta());
        let att = engine.attached_object(chart, &meta)?;
        let role = AccessibleAttached::ROLE.index;
        if matches!(
            engine.provenance(att, role),
            Some(Provenance::Default | Provenance::Animated | Provenance::Host) | None
        ) {
            engine.write_derived(att, role, Value::Int(GRAPHIC))?;
        }
        engine.bind_default(att, AccessibleAttached::NAME.index, move |e| {
            Value::String(Atom::from(name_of(&words(e, chart))))
        })?;
        engine.bind_default(att, AccessibleAttached::DESCRIPTION.index, move |e| {
            Value::String(Atom::from(words(e, chart).text.as_str()))
        })
    }

    fn words(engine: &Engine, chart: ObjectId) -> Spoken {
        let nodes = engine.extension::<Words>();
        let known = nodes.0.borrow().get(&chart).copied();
        let graph = engine.graph();
        if known.and_then(|n| graph.try_get(n)).is_none() {
            let scope = engine.object_scope(chart).unwrap_or_else(|| graph.root());
            if let Ok(node) = graph.property(scope, Value::Null) {
                graph.try_get(node);
                nodes.0.borrow_mut().insert(chart, node);
            }
        }
        // Followed here too: a chart out of view has no paint that does.
        let kids = host::children(engine, chart);
        let core = core_of(engine, chart);
        let Ok(mut state) = core.0.try_borrow_mut() else {
            return Spoken::default();
        };
        let moved = std::mem::replace(&mut state.told.kids, kids) != state.told.kids;
        if let Some(words) = state.told.words.clone() {
            drop(state);
            if moved {
                reword(engine, chart);
            }
            return words;
        }
        // A technology can ask before the chart is painted, or while its
        // window is hidden and it never is.
        let words = engine.untrack(|| now(engine, chart, &mut state));
        state.told.words = Some(words.clone());
        words
    }

    /// The chart in words as it is now, laid out for them alone only where
    /// no paint has shown it so.
    fn now(engine: &Engine, chart: ObjectId, state: &mut State) -> Spoken {
        sync(engine, chart, state);
        // The next paint at rest has the item's own size to go by.
        state.told.settled = false;
        if std::mem::take(&mut state.stale) || !state.painted {
            #[cfg(test)]
            LAID_OUT.with(|n| n.set(n.get() + 1));
            state.chart.spoken_at((640.0, 400.0))
        } else {
            state.chart.spoken()
        }
    }

    /// What `chart` says may have changed: the paint that follows tells it,
    /// and `catch_up` where none does.
    pub(crate) fn reword(engine: &Engine, chart: ObjectId) {
        let core = core_of(engine, chart);
        // Held, it is being read for the paint.
        let Ok(mut state) = core.0.try_borrow_mut() else {
            return;
        };
        let told = &mut state.told;
        if told.words.is_none() || std::mem::replace(&mut told.due, true) {
            return;
        }
        drop(state);
        engine.call_at(engine.now() + UNPAINTED, move |e| catch_up(e, chart));
    }

    /// Tells of the changes to `chart` no paint has shown.
    fn catch_up(engine: &Engine, chart: ObjectId) {
        if !engine.is_alive(chart) {
            return;
        }
        let core = core_of(engine, chart);
        {
            let mut state = core.0.borrow_mut();
            state.told.due = false;
            sync(engine, chart, &mut state);
            if !state.stale {
                return;
            }
            let words = now(engine, chart, &mut state);
            if state.told.words.as_ref() == Some(&words) {
                return;
            }
            state.told.words = Some(words);
        }
        notify(engine, chart);
    }

    /// Tells the bindings of `chart`, as just drawn, what it shows, once
    /// the paint is over: they may read what it holds.
    pub(crate) fn tell(engine: &WeakEngine, chart: ObjectId, core: &Core, anim: Anim) {
        let mut state = core.0.borrow_mut();
        state.painted = true;
        if state.told.words.is_none() {
            state.stale = false;
            return;
        }
        let Some(words) = news(&mut state, anim, false) else {
            return;
        };
        state.told.words = Some(words);
        drop(state);
        if let Some(engine) = engine.upgrade() {
            engine.call_at(engine.now(), move |e| notify(e, chart));
        }
    }

    /// The bindings of `chart` read its words again.
    fn notify(engine: &Engine, chart: ObjectId) {
        let nodes = engine.extension::<Words>();
        let node = nodes.0.borrow().get(&chart).copied();
        if let Some(node) = node
            && engine.graph().notify(node).is_err()
        {
            nodes.0.borrow_mut().remove(&chart);
        }
    }

    #[cfg(test)]
    thread_local! {
        /// How often a chart was laid out for its words alone.
        pub(super) static LAID_OUT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }
}

#[cfg(target_arch = "wasm32")]
mod imp {
    use super::*;

    use crate::host::{get, method};
    use ljos::ljos_web::__private::JsValue;

    /// What a chart's element was last told, and whether through the item's
    /// `Accessible` object, which the page has only when the QML names it.
    #[derive(Debug, Default)]
    pub(crate) struct Told {
        pub(super) words: Option<Spoken>,
        /// Told, or found to say the same, by a paint at rest.
        pub(super) settled: bool,
        attached: bool,
        /// The properties of that object the author wrote nothing for.
        ours: [bool; 3],
    }

    pub(crate) fn register(_: &Engine) {}

    /// The paint that follows tells it.
    pub(crate) fn reword(_: &Engine, _: ObjectId) {}

    /// Tells the element of `chart`, as just drawn, what it shows.
    pub(crate) fn tell(chart: ObjectId, core: &Core, anim: Anim) {
        let face = chart.to_js();
        let object = get(&get(&face, "$attached"), "Accessible");
        let attached = object.is_object();
        let words = {
            let mut state = core.0.borrow_mut();
            let first = state.told.words.is_none() || state.told.attached != attached;
            let Some(words) = news(&mut state, anim, first) else {
                return;
            };
            words
        };
        let values: [(&str, &str, JsValue); 3] = [
            ("role", "role", GRAPHIC.into()),
            ("name", "aria-label", name_of(&words).into()),
            (
                "description",
                "aria-description",
                words.text.as_str().into(),
            ),
        ];
        // The core is let go of: a binding on what is told may ask the chart.
        let mut ours = core.0.borrow().told.ours;
        if attached {
            let slots = get(&object, "$slots");
            let anew = !core.0.borrow().told.attached;
            for ((name, _, value), ours) in values.into_iter().zip(&mut ours) {
                let slot = get(&slots, name);
                if anew {
                    // What the author wrote plainly is given, as a default is.
                    *ours = get(&slot, "given").is_undefined();
                }
                if *ours {
                    method(&slot, "provide", &[value]);
                }
            }
        } else {
            let node = get(&face, "$node");
            for (name, attribute, value) in values {
                let value = if name == "role" { "img".into() } else { value };
                if value.as_string().is_some_and(|v| v.is_empty()) {
                    method(&node, "removeAttribute", &[attribute.into()]);
                } else {
                    method(&node, "setAttribute", &[attribute.into(), value]);
                }
            }
        }
        let told = &mut core.0.borrow_mut().told;
        told.words = Some(words);
        told.attached = attached;
        told.ours = ours;
    }
}

// By name: the crate has a `register` of its own, which `super::*` brings in.
pub(crate) use imp::register;
pub(crate) use imp::*;

#[cfg(all(test, feature = "drive", not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    use ljos::testing::TestWindow;

    /// A chart of [3, 5] in a view of its own, and a technology listening.
    fn listened_to() -> (Engine, TestWindow, ObjectId, ObjectId) {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/spoken");
        let engine = ljos::App::new("spoken")
            .register(crate::register)
            .qml_dir(dir, "Main.qml")
            .expect("the scene compiles")
            .build_engine();
        let mut window = TestWindow::new(&engine, 640.0, 400.0);
        let root = engine
            .create_from_url("Main.qml", None, Vec::new())
            .expect("the scene");
        window.show(root).expect("shown");
        window.set_accessibility_active(true).expect("the tree");
        window.advance(2000).expect("at rest");
        let Value::Object(chart) = engine.read_by_name(root, "chart") else {
            panic!("the scene has no chart");
        };
        (engine, window, root, chart)
    }

    fn told(window: &TestWindow, chart: ObjectId) -> String {
        let key = window.accessible_node(chart);
        let mut left = vec![window.accessibility_tree()];
        while let Some(n) = left.pop() {
            if key.is_some() && n.key == key {
                return n.description;
            }
            left.extend(n.children);
        }
        panic!("the chart is not in the tree");
    }

    fn sell(engine: &Engine, root: ObjectId, sold: f64) {
        engine
            .write_by_name(root, "sold", Value::Real(sold))
            .expect("written");
    }

    fn laid_out() -> usize {
        imp::LAID_OUT.with(std::cell::Cell::get)
    }

    #[test]
    fn a_change_that_is_painted_is_told_from_that_paint() {
        let (engine, mut window, root, chart) = listened_to();
        assert!(told(&window, chart).contains("Tue is 5"));
        let before = laid_out();
        for sold in 6..20 {
            sell(&engine, root, f64::from(sold));
            sell(&engine, root, f64::from(sold) + 0.5);
            window.advance(16).expect("a frame");
        }
        assert!(
            told(&window, chart).contains("Tue is 19.5"),
            "{}",
            told(&window, chart)
        );
        window.advance(2000).expect("at rest");
        assert!(told(&window, chart).contains("Tue is 19.5"));
        assert_eq!(laid_out(), before, "a change laid the chart out again");
    }

    #[test]
    fn a_chart_out_of_view_is_told_of_once_for_many_changes() {
        let (engine, mut window, root, chart) = listened_to();
        engine
            .write_by_name(root, "scrolled", Value::Real(1000.0))
            .expect("written");
        window.advance(2000).expect("at rest");
        let before = laid_out();
        for sold in 6..9 {
            sell(&engine, root, f64::from(sold));
        }
        window.advance(200).expect("time");
        assert!(
            told(&window, chart).contains("Tue is 8"),
            "{}",
            told(&window, chart)
        );
        assert!(laid_out() <= before + 1, "{} layouts", laid_out() - before);
    }
}
