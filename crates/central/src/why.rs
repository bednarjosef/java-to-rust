//! For work on the porter: why the program has an `Option` somewhere. `CENTRAL_WHY` names a file that
//! gets a line for every field, parameter, local and result that can be missing, with the places that
//! hand it on, back to the one where nothing is there. After them, a line for each value that goes into
//! a container as an `Option` because something asks whether it is there, with the way to that place.

use crate::infer::{Facts, Q};
use crate::specialize::MethodKey;
use hashbrown::HashMap;
use std::collections::VecDeque;
use std::fmt::Write as _;

/// Where the program says that one value can be missing if another one can.
pub struct Why {
    file: std::ffi::OsString,
    begins: HashMap<Q, (MethodKey, u32)>,
    steps: HashMap<(Q, Q), (MethodKey, u32)>,
    from: HashMap<Q, Q>,
    asked: HashMap<Q, (MethodKey, u32)>,
    /// The ways from what is in a container to where it is asked for.
    kept: Vec<Vec<Q>>,
}

impl Why {
    /// Something to write it down in, if anybody wants to know.
    pub fn asked() -> Option<Box<Why>> {
        let file = std::env::var_os("CENTRAL_WHY")?;
        let (begins, steps, from, asked, kept) = Default::default();
        Some(Box::new(Why { file, begins, steps, from, asked, kept }))
    }

    pub fn begins(&mut self, q: Q, method: &MethodKey, line: u32) {
        self.begins.entry(q).or_insert_with(|| (method.clone(), line));
    }

    pub fn leads(&mut self, from: Q, to: Q, method: &MethodKey, line: u32) {
        self.steps.entry((from, to)).or_insert_with(|| (method.clone(), line));
    }

    /// `to` can be missing, as `from` can.
    pub fn found(&mut self, from: Q, to: Q) {
        self.from.entry(to).or_insert(from);
    }

    pub fn asks(&mut self, q: Q, method: &MethodKey, line: u32) {
        self.asked.entry(q).or_insert_with(|| (method.clone(), line));
    }

    /// These are in containers; `next` tells where a value goes.
    pub fn keeps(&mut self, all: impl Iterator<Item = Q>, next: &dyn Fn(Q) -> Vec<Q>) {
        for start in all {
            let mut from: HashMap<Q, Q> = HashMap::new();
            let mut work = VecDeque::from([start]);
            while let Some(q) = work.pop_front() {
                if self.asked.contains_key(&q) {
                    let mut way: Vec<Q> = std::iter::successors(Some(q), |q| from.get(q).copied()).collect();
                    way.reverse();
                    self.kept.push(way);
                    break;
                }
                for to in next(q) {
                    if to != start && !from.contains_key(&to) {
                        from.insert(to, q);
                        work.push_back(to);
                    }
                }
            }
        }
    }

    pub fn write(&self, facts: &Facts) {
        let mut names: HashMap<Q, String> = HashMap::new();
        names.extend(facts.fields.iter().map(|((c, f), t)| (t.null, format!("field {c}.{f}"))));
        names.extend(facts.statics.iter().map(|((c, f), t)| (t.null, format!("static {c}.{f}"))));
        names.extend(facts.returns.iter().map(|((c, m), t)| (t.null, format!("result {c}.{m}"))));
        names.extend(facts.locals.iter().map(|(((c, m), n), t)| (t.null, format!("local {n} of {c}.{m}"))));
        let at = |(m, line): &(MethodKey, u32)| format!("{}.{}:{line}", m.0, m.1);
        let mut lines: Vec<String> = Vec::new();
        for (q, name) in names.iter().filter(|(q, _)| facts.on[**q as usize]) {
            let mut line = name.clone();
            let mut now = *q;
            while let Some(from) = self.from.get(&now) {
                let step = self.steps.get(&(*from, now)).map(at).unwrap_or_default();
                _ = write!(line, " <- {} [{step}]", names.get(from).map_or("", |n| n));
                now = *from;
            }
            _ = write!(line, " <- nothing [{}]", self.begins.get(&now).map(at).unwrap_or_default());
            lines.push(line);
        }
        for way in &self.kept {
            let mut line = "kept".to_string();
            for (i, q) in way.iter().enumerate() {
                let step = i.checked_sub(1).and_then(|before| self.steps.get(&(way[before], *q))).map(at);
                _ = write!(line, " {} [{}] ->", names.get(q).map_or("", |n| n), step.unwrap_or_default());
            }
            let last = way.last().and_then(|q| self.asked.get(q)).map(at);
            _ = write!(line, " asked [{}]", last.unwrap_or_default());
            lines.push(line);
        }
        lines.sort();
        lines.dedup();
        let _ = std::fs::write(&self.file, lines.join("\n") + "\n");
    }
}
