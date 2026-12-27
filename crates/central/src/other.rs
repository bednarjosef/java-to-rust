//! Other ways to write a program, for when rustc refuses the first one and objects would have to go
//! to a pool. Each names an object by the place it is in, instead of by a local that lends it.

use crate::infer::{Facts, infer};
use crate::ir::Type;
use crate::specialize::{Closed, MethodKey};
use crate::{elements, handed, its_own, keyed, only, through};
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
    /// The ways that were taken from the first program to this one.
    ways: Vec<Way>,
    /// The program was changed by something else as well.
    apart: bool,
    /// The methods that were looked at for that.
    seen: HashSet<MethodKey>,
    /// Those of them that found something.
    again: Vec<MethodKey>,
    over: bool,
}

/// A program written another way than the one before it.
struct Way {
    program: Closed,
    /// The family that it is for, if it is for one.
    family: String,
    /// The one before and the method in which it follows a name to where the object went, which it does
    /// for objects that are not in a pool.
    follows: Option<Box<(Closed, MethodKey)>>,
    /// The program is not only written with positions of the family.
    followed: bool,
    /// What was tried up to there.
    done: HashMap<(String, MethodKey), u8>,
    keyed: HashSet<(String, MethodKey)>,
}

impl Way {
    /// Whether it is another one, or none, once the family is in a pool.
    fn is_about(&self, family: &str, pooled: &HashSet<String>) -> bool {
        let Some((p, method)) = self.follows.as_deref() else { return self.family == family };
        let facts = infer(p);
        let with = |pooled: &HashSet<String>| {
            let next = handed::followed(p, &facts, method, pooled)?;
            Some(format!("{:?}", next.methods[method].body))
        };
        let before = pooled.iter().filter(|x| *x != family).cloned().collect();
        with(&before) != with(pooled)
    }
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
        for m in methods {
            if let Some(next) = handed::followed(p, f, m, &self.pooled) {
                let follows = Box::new((p.clone(), (*m).clone()));
                return Some(self.way(next, "", Some(follows), true));
            }
        }
        if let Some(next) = methods.iter().find_map(|m| its_own::read(p, m)) {
            return Some(self.way(next, "", None, true));
        }
        let family = family.filter(|x| !self.pooled.contains(*x));
        let classes = family.map(|x| elements::relatives(p, x)).unwrap_or_default();
        let fits = |t: &Type| match t {
            Type::Class(c, _) => classes.contains(c),
            _ => family.is_none() && !t.parts().is_empty() && !matches!(t, Type::Fn(..) | Type::Boxed(_)),
        };
        if let Some(next) = methods.iter().find_map(|m| through::owners(p, f, m, &fits)) {
            return Some(self.way(next, family.unwrap_or_default(), None, true));
        }
        let family = family?;
        // There is no need to find what there is only one of, nor for what holds that.
        let lone = only::and_holders(p, &classes);
        if let Some(next) = only::flat(p, |_, class| lone.contains(class)) {
            return Some(self.way(next, family, None, true));
        }
        for m in methods {
            if self.keyed.insert((family.to_string(), (*m).clone()))
                && let Some(next) = keyed::by_key(p, f, &classes, m)
            {
                self.named.insert(family.to_string());
                return Some(self.way(next, family, None, false));
            }
            loop {
                let done = self.done.entry((family.to_string(), (*m).clone())).or_default();
                if *done == 2 {
                    break;
                }
                *done += 1;
                let all = *done == 2;
                if let Some(next) = elements::by_position(p, f, &classes, m, all) {
                    self.named.insert(family.to_string());
                    return Some(self.way(next, family, None, false));
                }
            }
        }
        // In a pool, one object can be in a list twice, and many can know it by any name.
        self.pooled.insert(family.to_string());
        if !self.named.remove(family) && !self.followed {
            return None;
        }
        // From the first program, the ways would be the same as long as they are not about the family.
        let about = |w: &Way| w.is_about(family, &self.pooled);
        let same = self.ways.iter().position(about).unwrap_or(self.ways.len());
        if !std::mem::take(&mut self.apart) && same == self.ways.len() {
            return None;
        }
        self.ways.truncate(same);
        self.followed = self.ways.iter().any(|w| w.followed);
        let last = self.ways.last();
        self.done = last.map(|w| w.done.clone()).unwrap_or_default();
        self.keyed = last.map(|w| w.keyed.clone()).unwrap_or_default();
        Some(last.map_or(first, |w| &w.program).clone())
    }

    /// Remembers a way to write the program.
    fn way(
        &mut self,
        next: Closed,
        family: &str,
        follows: Option<Box<(Closed, MethodKey)>>,
        followed: bool,
    ) -> Closed {
        self.followed |= followed;
        if !self.apart {
            let (done, keyed) = (self.done.clone(), self.keyed.clone());
            let family = family.to_string();
            self.ways.push(Way { program: next.clone(), family, follows, followed, done, keyed });
        }
        next
    }

    /// The first program is another one now, for a reason that has nothing to do with this.
    pub fn changed(&mut self) {
        self.ways.clear();
        self.apart = true;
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
