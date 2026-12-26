//! Steps from one text of an accepted program to the next, each of which rustc has to accept as well.
//!
//! Most of the time all of them are fine at once, but for a few functions. For those it is found out
//! how many of the steps they can take, all of them in the same checks: a check of a large program
//! takes seconds, and one for each step would take most of the time of a translation.

use super::{Draft, Of, Oracle, Step, Text};
use crate::generate::Written;
use crate::generate::arms::Functions;
use crate::{Refusal, passed_step};
use hashbrown::{HashMap, HashSet};

/// How often the functions that cannot take a step go on with those after it.
const ROUNDS: usize = 4;

/// What rustc has against a text.
struct Against {
    errors: usize,
    /// The functions that it names.
    functions: HashSet<String>,
}

/// What a function looked like from one of the steps to the next.
struct Forms<'t> {
    /// Each with the number of steps before it.
    all: Vec<(usize, Vec<&'t str>)>,
    /// The last one that rustc accepts, as far as is known, and the first one that it does not.
    fine: usize,
    wrong: usize,
}

impl Forms<'_> {
    fn open(&self) -> bool {
        self.wrong > self.fine + 1
    }

    /// The one to look at next.
    fn next(&self) -> usize {
        if self.open() { (self.fine + self.wrong) / 2 } else { self.fine }
    }
}

impl Oracle<'_> {
    /// The program after several steps, with the functions that cannot take one of them without that.
    pub(super) fn stepped(
        &self,
        main: String,
        support: Option<String>,
        steps: &[Step],
    ) -> Result<Text, Refusal> {
        let mut now = (main, support);
        // How many of the steps are over for a function.
        let mut over: HashMap<String, usize> = HashMap::new();
        for _ in 0..ROUNDS {
            let mut texts = vec![(now.clone(), Functions::of(&now.0))];
            for (i, step) in steps.iter().enumerate() {
                let (last, _) = &texts[i];
                let next = step(&last.0, last.1.clone()).map(|(new, with)| {
                    let stay = over.iter().filter(|(_, n)| **n > i).map(|(name, _)| name.clone()).collect();
                    (self.whole(&last.0, Functions::kept(&last.0, &new, &stay)), with)
                });
                let next = next.unwrap_or_else(|| last.clone());
                let functions = Functions::of(&next.0);
                texts.push((next, functions));
            }
            passed_step("  all steps");
            let all = &texts[steps.len()].0;
            if *all == now {
                break;
            }
            let Some((next, refused)) = self.but(&now, all)? else {
                // What is wrong is not in the functions.
                for step in steps {
                    now = self.but_refused(now, step)?;
                }
                break;
            };
            if refused.is_empty() {
                return Ok(next);
            }
            now = self.furthest(&texts, next, refused, &mut over)?;
        }
        Ok(now)
    }

    /// The text of a step with the functions as they were that it made something of which is not Rust.
    fn whole(&self, last: &str, new: String) -> String {
        let broken = Functions::broken(last, &new);
        if broken.is_empty() {
            return new;
        }
        self.say(|| format!("not Rust: {broken:?}"));
        Functions::kept(last, &new, &broken.into_keys().collect())
    }

    /// The last of the texts, but with each of the functions that rustc refuses there in the last form
    /// that it accepts. `known` has them as they were in the first text.
    fn furthest(
        &self,
        texts: &[(Text, Functions)],
        known: Text,
        refused: HashSet<String>,
        over: &mut HashMap<String, usize>,
    ) -> Result<Text, Refusal> {
        let mut forms: HashMap<String, Forms> = HashMap::new();
        for name in refused {
            let mut all: Vec<(usize, Vec<&str>)> = Vec::new();
            for (n, ((text, _), functions)) in texts.iter().enumerate() {
                let form: Vec<&str> = functions.named(&name).map(|at| &text[at]).collect();
                if all.last().is_none_or(|(_, last)| *last != form) {
                    all.push((n, form));
                }
            }
            let wrong = all.len() - 1;
            forms.insert(name, Forms { all, fine: 0, wrong });
        }
        let last = &texts[texts.len() - 1].0;
        let composed = |forms: &HashMap<String, Forms>| {
            let chosen = forms.iter().map(|(name, f)| (name.as_str(), &f.all[f.next()].1[..])).collect();
            Functions::with(&last.0, &chosen)
        };
        let mut accepted = None;
        while forms.values().any(Forms::open) {
            let text = composed(&forms);
            let against = self.against(&text, &last.1)?;
            if against.errors > 0 && !forms.keys().any(|name| against.functions.contains(name)) {
                // The forms do not fit what is around them.
                over.extend(forms.into_keys().map(|name| (name, texts.len())));
                return Ok(known);
            }
            for (name, f) in forms.iter_mut().filter(|(_, f)| f.open()) {
                let tried = f.next();
                *(if against.functions.contains(name) { &mut f.wrong } else { &mut f.fine }) = tried;
            }
            if against.errors == 0 {
                accepted = Some(text);
            }
        }
        // What no step changes is not refused for one of them.
        let steps = |f: &Forms| if f.wrong == 0 { texts.len() } else { f.all[f.wrong].0 };
        over.extend(forms.iter().map(|(name, f)| (name.clone(), steps(f))));
        let text = composed(&forms);
        if text == known.0 || accepted.is_some_and(|accepted| accepted == text) {
            return Ok((text, last.1.clone()));
        }
        let Some((next, others)) = self.but(&known, &(text, last.1.clone()))? else { return Ok(known) };
        over.extend(others.into_iter().map(|name| (name, texts.len())));
        Ok(next)
    }

    /// The program after a step, with the functions as they were where rustc has something against what
    /// becomes of them.
    pub(super) fn but_refused(&self, now: Text, step: Step) -> Result<Text, Refusal> {
        let Some((new, with)) = step(&now.0, now.1.clone()) else { return Ok(now) };
        let new = (self.whole(&now.0, new), with);
        Ok(self.but(&now, &new)?.map_or(now, |(text, _)| text))
    }

    /// The new program, with the functions as they are now where rustc has something against the new
    /// ones, and which those are; nothing if none of it can stay.
    fn but(&self, now: &Text, new: &Text) -> Result<Option<(Text, HashSet<String>)>, Refusal> {
        let mut refused: HashSet<String> = HashSet::new();
        for _ in 0..8 {
            let text = Functions::kept(&now.0, &new.0, &refused);
            if text == now.0 && new.1 == now.1 {
                break;
            }
            let against = self.against(&text, &new.1)?;
            if against.errors == 0 {
                return Ok(Some(((text, new.1.clone()), refused)));
            }
            let known = refused.len();
            refused.extend(against.functions);
            if refused.len() == known {
                break;
            }
        }
        Ok(None)
    }

    fn against(&self, text: &str, support: &Option<String>) -> Result<Against, Refusal> {
        let written = Written { main: text.to_string(), ..Written::default() };
        let draft = Draft { written, support: support.clone(), ..Draft::default() };
        let checked = self.checker.check(&[&draft], Of::Errors)?.pop().expect("one for the draft");
        let mut functions = HashSet::new();
        if !checked.errors.is_empty() {
            let all = Functions::of(text);
            for e in &checked.errors {
                self.say(|| format!("not in this function: {}", e.rendered));
                functions.extend(e.about.iter().chain(&e.spans).filter_map(|p| all.at(p.0)));
            }
        }
        Ok(Against { errors: checked.errors.len(), functions })
    }
}
