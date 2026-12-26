//! What a chart is to someone who does not see it: a graphic, named by its
//! title and described by its series and their values
//! (`ljos_charts_core::aria`). They are defaults: an author's
//! `Accessible.name` or `Accessible.description` is told in their place.
//!
//! The words are taken from the drawing a paint has just made: a change
//! costs no drawing of its own, however many come between two frames. The
//! toolkit asks for them, natively only once an assistive technology
//! listens or the QML reads them, and asks again when `Chart.spoken`, which
//! they read, changes: the paint counts it up, once it is over.

use super::*;

use ljos::accessible::{AccessibleDefaults, Role, register_accessible_defaults};

/// How long a change waits for the paint that shows it. A chart
/// scrolled out of view gets none, and is laid out for its words then.
#[cfg(not(target_arch = "wasm32"))]
const UNPAINTED: std::time::Duration = std::time::Duration::from_millis(100);

/// What the toolkit was last told a chart says.
#[derive(Debug, Default)]
pub(crate) struct Told {
    /// `None` until something asks.
    words: Option<Spoken>,
    /// Told, or found to say the same, by a paint at rest.
    settled: bool,
    /// The objects declared in the chart as `words` last read them.
    #[cfg(not(target_arch = "wasm32"))]
    kids: Vec<ObjectId>,
    /// `catch_up` is to come.
    #[cfg(not(target_arch = "wasm32"))]
    due: bool,
}

pub(crate) fn register(engine: &Engine) {
    register_accessible_defaults::<Chart>(
        engine,
        AccessibleDefaults {
            role: Role::Graphic,
            name: |e, chart| name_of(&words(e, chart)).to_owned(),
            description: |e, chart| words(e, chart).text,
        },
    );
}

/// A graphic without a name is passed over by some screen readers.
fn name_of(s: &Spoken) -> &str {
    if s.title.is_empty() {
        "Chart"
    } else {
        &s.title
    }
}

fn words(engine: &Engine, chart: ObjectId) -> Spoken {
    // Tracked: how `notify` has them asked for again.
    item::prop(engine, chart, Chart::SPOKEN);
    #[cfg(not(target_arch = "wasm32"))]
    follow(engine, chart);
    let core = core_of(engine, chart);
    let Ok(mut state) = core.0.try_borrow_mut() else {
        return Spoken::default();
    };
    if let Some(words) = &state.told.words {
        return words.clone();
    }
    // A page asks as soon as the chart is made, and the paint that is next
    // tells it: a layout for the words alone would be a second one.
    let words = if cfg!(target_arch = "wasm32") && !state.painted {
        Spoken::default()
    } else {
        engine.untrack(|| now(engine, chart, &mut state))
    };
    state.told.words = Some(words.clone());
    words
}

/// The chart in words as it is now, laid out for them alone only where no
/// paint has shown it so: a technology can ask before the chart is painted,
/// or while its window is hidden and it never is.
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

/// Tells the toolkit what `chart`, as just drawn, shows, where that is news
/// to it, once the paint is over: what is told may read what it holds.
pub(crate) fn tell(after: &host::AfterPaint, chart: ObjectId, core: &Core, anim: Anim) {
    {
        let mut state = core.0.borrow_mut();
        state.painted = true;
        if state.told.words.is_none() {
            state.stale = false;
            return;
        }
        let Some(words) = news(&mut state, anim) else {
            return;
        };
        state.told.words = Some(words);
    }
    after.run(move |engine| notify(engine, chart));
}

/// What the chart, as just drawn, says that it was not told to say yet. At
/// the first paint after what it says changed, for a chart whose data keeps
/// coming may never come to rest, and once more when the entrance and the
/// morph are over.
fn news(state: &mut State, anim: Anim) -> Option<Spoken> {
    let still = anim.reveal >= 1.0 && anim.morph >= 1.0;
    let stale = std::mem::take(&mut state.stale);
    if !stale && (!still || state.told.settled) {
        return None;
    }
    state.told.settled = still;
    let words = state.chart.spoken();
    (state.told.words.as_ref() != Some(&words)).then_some(words)
}

/// The words of `chart` are asked for again.
fn notify(engine: &Engine, chart: ObjectId) {
    let told = item::prop(engine, chart, Chart::SPOKEN);
    // A chart that is gone by now has nobody to tell.
    let _ = Cx::new(engine, chart).set(Chart::SPOKEN, told.wrapping_add(1));
}

/// What `chart` says may have changed. On the web the paint that follows
/// tells it.
#[cfg(target_arch = "wasm32")]
pub(crate) fn reword(_: &Engine, _: ObjectId) {}

/// What `chart` says may have changed: the paint that follows tells it, and
/// `catch_up` where none does.
#[cfg(not(target_arch = "wasm32"))]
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

/// Follows what is declared in `chart`, as its paint does: out of view it
/// has none.
#[cfg(not(target_arch = "wasm32"))]
fn follow(engine: &Engine, chart: ObjectId) {
    let kids = host::children(engine, chart);
    let core = core_of(engine, chart);
    let Ok(mut state) = core.0.try_borrow_mut() else {
        return;
    };
    let moved = state.told.kids != kids;
    state.told.kids = kids;
    drop(state);
    if moved {
        reword(engine, chart);
    }
}

/// Tells of the changes to `chart` no paint has shown.
#[cfg(not(target_arch = "wasm32"))]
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

#[cfg(test)]
thread_local! {
    /// How often a chart was laid out for its words alone.
    static LAID_OUT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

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
        LAID_OUT.with(std::cell::Cell::get)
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
