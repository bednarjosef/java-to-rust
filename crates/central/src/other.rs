//! Other ways to write a program, for when rustc refuses the first one and objects would have to go
//! to a pool. Each names an object by the place it is in, instead of by a local that lends it.

use crate::infer::Facts;
use crate::specialize::{Closed, MethodKey};
use crate::{elements, handed, keyed};
use std::collections::{HashMap, HashSet};

/// What was tried so far.
#[derive(Default)]
pub struct Tries {
    /// The families whose objects were named by position.
    named: HashSet<String>,
    /// Those that go to a pool in spite of it.
    pooled: HashSet<String>,
    /// How often a method was changed for a family.
    done: HashMap<(String, MethodKey), u8>,
    /// The methods that were looked at for objects that maps hold, for a family.
    keyed: HashSet<(String, MethodKey)>,
    /// The program has names for objects that were given away.
    followed: bool,
    /// The methods that were looked at for that.
    seen: HashSet<MethodKey>,
    over: bool,
}

impl Tries {
    /// The program written another way; if there is one. `methods` are those that do not work out
    /// as they are, and `family` the objects that are to go to a pool for it, if that would do.
    /// `first`: the program as it was before.
    pub fn instead(
        &mut self,
        first: &Closed,
        p: &Closed,
        f: &Facts,
        family: Option<&str>,
        methods: &[&MethodKey],
    ) -> Option<Closed> {
        if self.over {
            return None;
        }
        if let Some(next) = methods.iter().find_map(|m| handed::followed(p, f, m, &self.pooled)) {
            self.followed = true;
            return Some(next);
        }
        let family = family.filter(|x| !self.pooled.contains(*x))?;
        let classes = elements::relatives(p, family);
        for m in methods {
            if self.keyed.insert((family.to_string(), (*m).clone()))
                && let Some(next) = keyed::by_key(p, f, &classes, m)
            {
                self.named.insert(family.to_string());
                return Some(next);
            }
            let done = self.done.entry((family.to_string(), (*m).clone())).or_default();
            while *done < 2 {
                *done += 1;
                if let Some(next) = elements::by_position(p, f, &classes, m, *done == 2) {
                    self.named.insert(family.to_string());
                    return Some(next);
                }
            }
        }
        // In a pool, one object can be in a list twice, and many can know it by any name.
        self.pooled.insert(family.to_string());
        (self.named.remove(family) || self.followed).then(|| {
            self.done.clear();
            self.keyed.clear();
            self.followed = false;
            first.clone()
        })
    }

    /// The program with names for the objects that the methods give away, if they do.
    pub fn followed(&mut self, p: &Closed, f: &Facts, methods: &[&MethodKey]) -> Option<Closed> {
        let mut todo = methods.iter().filter(|m| self.seen.insert((**m).clone()));
        let next = todo.find_map(|m| handed::followed(p, f, m, &self.pooled))?;
        self.followed = true;
        Some(next)
    }

    /// Whether the program is not as it was before; from now on it is.
    pub fn give_up(&mut self) -> bool {
        !std::mem::replace(&mut self.over, true) && (!self.named.is_empty() || self.followed)
    }
}
