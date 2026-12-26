//! Other ways to write a program, for when rustc refuses the first one and objects would have to go
//! to a pool. Each names an object by the place it is in, instead of by a local that lends it.

use crate::infer::Facts;
use crate::specialize::{Closed, MethodKey};
use crate::{elements, handed, its_own, keyed, only};
use hashbrown::{HashMap, HashSet};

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
    /// Those of them that found something.
    again: Vec<MethodKey>,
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
        if let Some(next) = methods.iter().find_map(|m| its_own::read(p, m)) {
            self.followed = true;
            return Some(next);
        }
        let family = family.filter(|x| !self.pooled.contains(*x))?;
        let classes = elements::relatives(p, family);
        // There is no need to find what there is only one of, nor for what holds that.
        let lone = only::and_holders(p, &classes);
        if let Some(next) = only::flat(p, |_, class| lone.contains(class)) {
            self.followed = true;
            return Some(next);
        }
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

    /// What there is to know of the program before its names are followed.
    pub fn known<'a>(&self, p: &'a Closed, f: &'a Facts) -> handed::Known<'a> {
        handed::Known::new(p, f, &self.pooled)
    }

    /// Gives an object that each of the methods gives away its new name, if they do. `next`: the
    /// program, once it has a new name.
    pub fn follow(
        &mut self,
        known: &handed::Known,
        next: &mut Option<Closed>,
        methods: &[&MethodKey],
    ) -> bool {
        let mut found = false;
        for m in methods {
            if self.seen.insert((**m).clone()) && known.follow(next, m) {
                // The next one goes by what this one becomes.
                found = true;
                self.again.push((**m).clone());
            }
        }
        self.followed |= found;
        found
    }

    /// The program is another one now: what found a new name in it may find another.
    pub fn go_on(&mut self) {
        for m in self.again.drain(..) {
            let times = self.done.entry((String::new(), m.clone())).or_default();
            *times += 1;
            if *times < 4 {
                self.seen.remove(&m);
            }
        }
    }

    /// Whether the program is not as it was before; from now on it is.
    pub fn give_up(&mut self) -> bool {
        !std::mem::replace(&mut self.over, true) && (!self.named.is_empty() || self.followed)
    }
}
