//! Steps from one text of an accepted program to the next, each of which rustc has to accept as well.
//!
//! Most of the time all of them are fine at once, but for a few functions. For those it is found out
//! how many of the steps they can take, all of them in the same checks: a check of a large program
//! takes seconds, and one for each step would take most of the time of a translation. Where the places
//! that a step changes have nothing to do with each other, a function that cannot take it still takes
//! it in those of its blocks that rustc has nothing against.

use super::{Draft, Of, Oracle, Step, Text};
use crate::generate::Written;
use crate::generate::arms::Functions;
use crate::generate::syntax::{self, parsed};
use crate::generate::units::Units;
use crate::{Refusal, passed_step};
use hashbrown::{HashMap, HashSet};

/// How often the functions that cannot take a step go on with those after it.
const ROUNDS: usize = 4;

/// How often it is found out which blocks of the functions cannot take a step.
const TRIES: usize = 4;

/// What rustc has against a text.
struct Against {
    errors: usize,
    /// The places that it names.
    places: Vec<usize>,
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
    /// With the steps comes whether each place that they change is a matter of its own.
    pub(super) fn stepped(
        &self,
        main: String,
        support: Option<String>,
        steps: &[(&[Step], bool)],
    ) -> Result<Text, Refusal> {
        let singly: Vec<bool> = steps.iter().flat_map(|(all, singly)| vec![*singly; all.len()]).collect();
        let steps: Vec<Step> = steps.iter().flat_map(|(all, _)| all.iter().copied()).collect();
        let mut now = (main, support);
        // How many of the steps are over for a function.
        let mut over: HashMap<String, usize> = HashMap::new();
        for _ in 0..ROUNDS {
            let mut texts = vec![(now.clone(), Functions::of(&now.0))];
            for (i, step) in steps.iter().enumerate() {
                syntax::forget();
                let (last, _) = &texts[i];
                let next = step(&last.0, last.1.clone()).and_then(|(new, with)| {
                    // What cannot be read would keep all of the steps after it from what they do.
                    if parsed(&new).is_none() {
                        self.say(|| format!("step {i} does not write Rust"));
                        return None;
                    }
                    let stay = over.iter().filter(|(_, n)| **n > i).map(|(name, _)| name.clone()).collect();
                    Some((self.whole(&last.0, Functions::kept(&last.0, &new, &stay)), with))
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
                for step in &steps {
                    now = self.but_refused(now, step)?;
                }
                break;
            };
            if refused.is_empty() {
                return Ok(next);
            }
            now = self.furthest(&texts, &singly, next, refused, &mut over)?;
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
        singly: &[bool],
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
        let composed = |forms: &HashMap<String, Forms>, mixed: &HashMap<&String, [&str; 1]>| {
            let form = |name: &String| mixed.get(name).map(|text| &text[..]);
            let chosen = forms.iter().map(|(n, f)| (n.as_str(), form(n).unwrap_or(&f.all[f.next()].1[..])));
            Functions::with(&last.0, &chosen.collect())
        };
        let mut accepted = None;
        while forms.values().any(Forms::open) {
            let text = composed(&forms, &HashMap::new());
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
        let mut units: HashMap<&String, Units> = HashMap::new();
        for (name, f) in forms.iter().filter(|(_, f)| f.wrong > 0 && singly[f.all[f.wrong].0 - 1]) {
            if let ([old], [new]) = (&f.all[f.fine].1[..], &f.all[f.wrong].1[..]) {
                units.extend(Units::new(old, new).map(|parts| (name, parts)));
            }
        }
        for _ in 0..TRIES {
            if units.is_empty() {
                break;
            }
            let mixed: HashMap<&String, String> = units.iter().map(|(n, u)| (*n, u.text())).collect();
            let text = composed(&forms, &mixed.iter().map(|(name, text)| (*name, [&text[..]])).collect());
            let against = self.against(&text, &last.1)?;
            if against.errors == 0 {
                return Ok((text, last.1.clone()));
            }
            let functions = Functions::of(&text);
            if !units.keys().any(|name| against.functions.contains(*name)) {
                break;
            }
            units.retain(|name, u| {
                let Some(at) = functions.named(name).next() else { return false };
                let places = against.places.iter().filter(|p| at.contains(p)).map(|p| p - at.start);
                !against.functions.contains(*name) || u.without(&places.collect::<Vec<_>>())
            });
        }
        let text = composed(&forms, &HashMap::new());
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
        let (mut functions, mut places) = (HashSet::new(), Vec::new());
        if !checked.errors.is_empty() {
            let all = Functions::of(text);
            for e in &checked.errors {
                self.say(|| format!("not in this function: {}", e.rendered));
                functions.extend(e.about.iter().chain(&e.spans).filter_map(|p| all.at(p.0)));
                places.extend(e.about.iter().chain(&e.spans).map(|p| p.0));
            }
        }
        Ok(Against { errors: checked.errors.len(), places, functions })
    }
}
