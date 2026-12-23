//! Formatters that are functions: `axisLabel.formatter` as `(value, index)
//! => text` and `tooltip.formatter` as `params => text`.
//!
//! A derived work of Apache ECharts (`src/coord/axisHelper.ts`
//! `makeLabelFormatter`, `src/model/mixin/dataFormat.ts` `getDataParams`
//! and `src/component/tooltip/TooltipView.ts`, for what a formatter is
//! called with). Not affiliated with or endorsed by the Apache Software
//! Foundation.
//!
//! The core knows no scripts, so it cannot call one. An option holds a
//! function as [`marker`], a number that stands for it, and a build that
//! needs a text only the function knows writes the question down
//! ([`Formatters::ask`]) and draws the plain text meanwhile. The host calls
//! the function, gives the core its answer, and builds again until nothing
//! is left to ask. Answers are kept for as long as a build uses them, so a
//! chart that is drawn again with the same labels asks nothing.

use crate::option::at;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

/// The key of the object that stands for a function in an option.
const FUNCTION: &str = "$function";

/// What stands in an option for the function the host knows as `id`.
pub fn marker(id: u64) -> Value {
    json!({ FUNCTION: id })
}

/// The function `v` stands for, when it stands for one.
fn function_of(v: &Value) -> Option<u64> {
    v.get(FUNCTION)?.as_u64()
}

/// What a formatter is to be called with.
#[derive(Clone, Debug, PartialEq)]
pub struct Question {
    pub function: u64,
    pub args: Vec<Value>,
    /// The arguments as text, which answers are kept by.
    key: String,
}

impl Question {
    fn new(function: u64, args: Vec<Value>) -> Self {
        let mut key = String::new();
        for a in &args {
            key.push_str(&a.to_string());
            key.push('\n');
        }
        Self {
            function,
            args,
            key,
        }
    }
}

/// What the functions of one chart's option answered, and what its last
/// build asked of them.
#[derive(Debug, Default)]
pub struct Formatters {
    /// Each function's answers, by what it was asked; `None` where it gave
    /// no text, which the plain one stands in for.
    known: HashMap<u64, HashMap<String, Option<String>>>,
    /// The questions of the build under way, or the last, each once.
    asked: RefCell<Asked>,
}

#[derive(Debug, Default)]
struct Asked {
    questions: Vec<Question>,
    seen: HashSet<(u64, String)>,
}

impl Formatters {
    /// Whether the option at `path` of `opt` is a function.
    pub fn is_function(opt: &Value, path: &str) -> bool {
        at(opt, path).and_then(function_of).is_some()
    }

    /// What the function at `path` of `opt` makes of `args`. `None` where
    /// there is no function, where it gave no text, or where the host has
    /// yet to be asked: the plain text is drawn.
    pub fn ask(&self, opt: &Value, path: &str, args: Vec<Value>) -> Option<String> {
        let function = at(opt, path).and_then(function_of)?;
        let q = Question::new(function, args);
        let answer = self
            .known
            .get(&function)
            .and_then(|k| k.get(&q.key))
            .cloned()
            .flatten();
        let mut asked = self.asked.borrow_mut();
        if asked.seen.insert((function, q.key.clone())) {
            asked.questions.push(q);
        }
        answer
    }

    /// A build begins.
    pub(crate) fn begin(&mut self) {
        *self.asked.get_mut() = Asked::default();
    }

    /// The last build's questions that have no answer yet.
    pub fn unanswered(&self) -> Vec<Question> {
        self.asked
            .borrow()
            .questions
            .iter()
            .filter(|q| self.answer_to(q).is_none())
            .cloned()
            .collect()
    }

    /// What `q` was answered, if it was: `Some(None)` where the function
    /// gave no text.
    pub fn answer_to(&self, q: &Question) -> Option<&Option<String>> {
        self.known.get(&q.function)?.get(&q.key)
    }

    /// The host's answer to `q`: the text the function made, or `None`
    /// where it threw or made something else.
    pub fn answer(&mut self, q: &Question, text: Option<String>) {
        self.known
            .entry(q.function)
            .or_default()
            .insert(q.key.clone(), text);
    }

    /// Drops what `function` answered, to ask it all again.
    pub fn forget(&mut self, function: u64) {
        self.known.remove(&function);
    }

    /// Keeps only what the last build used: an axis that goes on for ever
    /// does not keep the labels it no longer shows.
    pub fn prune(&mut self) {
        let seen = &self.asked.get_mut().seen;
        self.known.retain(|function, answers| {
            answers.retain(|key, _| seen.contains(&(*function, key.clone())));
            !answers.is_empty()
        });
    }

    /// The first and the last question of each function in the last build.
    /// A function reads more than its arguments (a currency, a clock's 12
    /// or 24 hours); asking these two again tells whether that changed,
    /// for two calls rather than one a label.
    pub fn probes(&self) -> Vec<Question> {
        let asked = self.asked.borrow();
        let mut ends: Vec<(u64, usize, usize)> = Vec::new();
        for (i, q) in asked.questions.iter().enumerate() {
            match ends.iter_mut().find(|(f, ..)| *f == q.function) {
                Some((_, _, last)) => *last = i,
                None => ends.push((q.function, i, i)),
            }
        }
        ends.into_iter()
            .flat_map(|(_, first, last)| [Some(first), (last != first).then_some(last)])
            .flatten()
            .map(|i| asked.questions[i].clone())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_question_is_asked_once_and_its_answer_kept() {
        let opt = json!({"axisLabel": {"formatter": marker(7)}});
        let mut f = Formatters::default();
        let ask = |f: &Formatters| f.ask(&opt, "axisLabel.formatter", vec![json!(5), json!(0)]);
        f.begin();
        assert_eq!(ask(&f), None);
        assert_eq!(ask(&f), None);
        let open = f.unanswered();
        assert_eq!(open.len(), 1);
        assert_eq!(open[0].args, [json!(5), json!(0)]);
        f.answer(&open[0], Some("$5".into()));
        f.begin();
        assert_eq!(ask(&f).as_deref(), Some("$5"));
        assert!(f.unanswered().is_empty());
    }

    #[test]
    fn a_function_that_gave_no_text_is_not_asked_again() {
        let opt = json!({"formatter": marker(1)});
        let mut f = Formatters::default();
        f.begin();
        f.ask(&opt, "formatter", vec![json!(1)]);
        let q = f.unanswered().remove(0);
        f.answer(&q, None);
        assert_eq!(f.ask(&opt, "formatter", vec![json!(1)]), None);
        assert!(f.unanswered().is_empty());
    }

    #[test]
    fn answers_no_build_uses_are_dropped() {
        let opt = json!({"formatter": marker(1)});
        let mut f = Formatters::default();
        f.begin();
        for i in 0..3 {
            f.ask(&opt, "formatter", vec![json!(i)]);
        }
        for q in f.unanswered() {
            f.answer(&q, Some("x".into()));
        }
        f.begin();
        f.ask(&opt, "formatter", vec![json!(2)]);
        f.prune();
        assert_eq!(f.known[&1].len(), 1);
    }

    #[test]
    fn a_function_is_probed_at_its_first_and_last_question() {
        let opt = json!({"a": marker(1), "b": marker(2)});
        let mut f = Formatters::default();
        f.begin();
        for i in 0..4 {
            f.ask(&opt, "a", vec![json!(i)]);
        }
        f.ask(&opt, "b", vec![json!("only")]);
        let args: Vec<Value> = f.probes().into_iter().map(|q| q.args[0].clone()).collect();
        assert_eq!(args, [json!(0), json!(3), json!("only")]);
    }

    #[test]
    fn a_template_is_no_function() {
        let opt = json!({"formatter": "{value} kg", "other": {"formatter": 3}});
        assert!(!Formatters::is_function(&opt, "formatter"));
        assert!(!Formatters::is_function(&opt, "other"));
        assert_eq!(
            Formatters::default().ask(&opt, "formatter", vec![json!(1)]),
            None
        );
    }
}
