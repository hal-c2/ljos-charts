//! What a chart is to someone who does not see it: a graphic, named by its
//! title and described by its series and their values
//! (`ljos_charts_core::aria`). They are defaults: an author's
//! `Accessible.name` or `Accessible.description` is told in their place.
//!
//! Natively they are bindings on the item's `Accessible` object, which is
//! made only once an assistive technology listens or the QML names it, so a
//! chart nobody asks about never works out its words. On the web a page is
//! read from its elements, so the words go on the item's element as the
//! chart is painted, and only when they changed.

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

#[cfg(not(target_arch = "wasm32"))]
mod imp {
    use super::*;

    use ljos::ljos_engine::{Atom, EngineError, MetaRef, NodeId, Provenance};
    use ljos_quick::{Accessible, AccessibleAttached, register_accessible_defaults};

    /// The node each chart's words are read through: nothing the engine
    /// tracks says that a legend entry was switched off, so `reword` does.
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
        let core = core_of(engine, chart);
        let Ok(mut state) = core.0.try_borrow_mut() else {
            return Spoken::default();
        };
        // A technology can ask before the chart is painted, or while its
        // window is hidden and it never is.
        sync(engine, chart, &mut state);
        if state.spoken.is_none() {
            state.spoken = Some(state.chart.spoken_at((640.0, 400.0)));
        }
        state.spoken.clone().unwrap_or_default()
    }

    /// What `chart` says may have changed.
    pub(crate) fn reword(engine: &Engine, chart: ObjectId) {
        let nodes = engine.extension::<Words>();
        let node = nodes.0.borrow().get(&chart).copied();
        if let Some(node) = node
            && engine.graph().notify(node).is_err()
        {
            nodes.0.borrow_mut().remove(&chart);
        }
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
        words: Option<Spoken>,
        /// Told, or found to say the same, by a paint at rest.
        settled: bool,
        attached: bool,
        /// The properties of that object the author wrote nothing for.
        ours: [bool; 3],
    }

    pub(crate) fn register(_: &Engine) {}

    /// The paint that follows tells it.
    pub(crate) fn reword(_: &Engine, _: ObjectId) {}

    /// Tells the element of `chart`, as just drawn, what it shows. At the
    /// first paint after what it says changed, for a chart whose data keeps
    /// coming may never come to rest, and once more when the entrance and
    /// the morph are over.
    pub(crate) fn tell(chart: ObjectId, core: &Core, anim: Anim) {
        let face = chart.to_js();
        let object = get(&get(&face, "$attached"), "Accessible");
        let attached = object.is_object();
        let words = {
            let mut state = core.0.borrow_mut();
            let first = state.told.words.is_none() || state.told.attached != attached;
            let still = anim.reveal >= 1.0 && anim.morph >= 1.0;
            if !first && state.spoken.is_some() && (!still || state.told.settled) {
                return;
            }
            let words = state.chart.spoken();
            state.spoken = Some(words.clone());
            state.told.settled = still;
            if !first && state.told.words.as_ref() == Some(&words) {
                return;
            }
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
