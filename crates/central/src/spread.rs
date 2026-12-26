//! What methods do with all that they call. A set of fields is a row of bits, so that it costs a
//! large program next to nothing to have one for each method.

use crate::specialize::MethodKey;
use hashbrown::{HashMap, HashSet};
use std::cell::RefCell;
use std::hash::Hash;
use std::marker::PhantomData;
use std::thread::LocalKey;

/// A field or a static: the class that has it, and its name.
pub type Place = (String, String);

/// What there can be sets of: each has a number from the first time that it was in one.
pub trait Numbered: Eq + Hash + Sized + 'static {
    fn numbers() -> &'static LocalKey<RefCell<HashMap<Self, usize>>>;
}

thread_local! {
    static PLACES: RefCell<HashMap<Place, usize>> = RefCell::new(HashMap::new());
    static NODES: RefCell<HashMap<u32, usize>> = RefCell::new(HashMap::new());
    static MADE: RefCell<HashMap<Thing, usize>> = RefCell::new(HashMap::new());
}

/// The numbers that a thread knows, for another one that goes on with its sets.
#[derive(Clone)]
pub struct Numbers(HashMap<Place, usize>, HashMap<u32, usize>, HashMap<Thing, usize>);

pub fn numbers() -> Numbers {
    Numbers(PLACES.with_borrow(Clone::clone), NODES.with_borrow(Clone::clone), MADE.with_borrow(Clone::clone))
}

impl Numbers {
    pub fn go_on(self) {
        PLACES.set(self.0);
        NODES.set(self.1);
        MADE.set(self.2);
    }
}

impl Numbered for Place {
    fn numbers() -> &'static LocalKey<RefCell<HashMap<Self, usize>>> {
        &PLACES
    }
}

/// Something that is made: a container of this node's type, or an object of the family.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Thing {
    Container(u32),
    Object(usize),
}

impl Numbered for Thing {
    fn numbers() -> &'static LocalKey<RefCell<HashMap<Self, usize>>> {
        &MADE
    }
}

impl Numbered for u32 {
    fn numbers() -> &'static LocalKey<RefCell<HashMap<Self, usize>>> {
        &NODES
    }
}

#[derive(Clone, Debug)]
pub struct Set<T>(Vec<u64>, PhantomData<T>);

/// A set of fields and statics.
pub type Places = Set<Place>;

/// A set of containers, by the nodes of their types.
pub type Nodes = Set<u32>;

impl<T> Default for Set<T> {
    fn default() -> Self {
        Set(Vec::new(), PhantomData)
    }
}

impl<T: Numbered> Set<T> {
    pub fn insert(&mut self, one: T) {
        let n = T::numbers().with(|all| {
            let mut all = all.borrow_mut();
            let next = all.len();
            *all.entry(one).or_insert(next)
        });
        if self.0.len() <= n / 64 {
            self.0.resize(n / 64 + 1, 0);
        }
        self.0[n / 64] |= 1 << (n % 64);
    }

    pub fn contains(&self, one: &T) -> bool {
        let n = T::numbers().with(|all| all.borrow().get(one).copied());
        n.is_some_and(|n| self.has(n))
    }

    pub fn is_empty(&self) -> bool {
        self.0.iter().all(|bits| *bits == 0)
    }

    /// Whether `f` holds for one of them.
    pub fn any(&self, f: impl Fn(&T) -> bool) -> bool {
        T::numbers().with(|all| all.borrow().iter().any(|(one, n)| self.has(*n) && f(one)))
    }

    pub fn list(&self) -> Vec<T>
    where
        T: Clone,
    {
        T::numbers().with(|all| {
            all.borrow().iter().filter(|(_, n)| self.has(**n)).map(|(one, _)| one.clone()).collect()
        })
    }

    fn has(&self, n: usize) -> bool {
        self.0.get(n / 64).is_some_and(|bits| bits >> (n % 64) & 1 == 1)
    }

    /// Whether the two have something in common.
    pub fn meets(&self, other: &Self) -> bool {
        self.0.iter().zip(&other.0).any(|(a, b)| a & b != 0)
    }

    /// Adds what is in the other, and says whether something of it is new.
    pub fn join(&mut self, other: &Self) -> bool {
        if self.0.len() < other.0.len() {
            self.0.resize(other.0.len(), 0);
        }
        let mut new = false;
        for (a, b) in self.0.iter_mut().zip(&other.0) {
            new |= b & !*a != 0;
            *a |= b;
        }
        new
    }
}

impl<T: Numbered> Extend<T> for Set<T> {
    fn extend<I: IntoIterator<Item = T>>(&mut self, all: I) {
        all.into_iter().for_each(|one| self.insert(one));
    }
}

/// All of them in an order in which each comes before its callers, but for those that call it back.
fn places(callers: &[Vec<usize>]) -> Vec<usize> {
    let mut places = Vec::with_capacity(callers.len());
    let mut seen = vec![false; callers.len()];
    for start in 0..callers.len() {
        if std::mem::replace(&mut seen[start], true) {
            continue;
        }
        let mut open = vec![(start, 0)];
        while let Some((i, next)) = open.last_mut() {
            if let Some(&caller) = callers[*i].get(*next) {
                *next += 1;
                if !std::mem::replace(&mut seen[caller], true) {
                    open.push((caller, 0));
                }
            } else {
                places.push(*i);
                open.pop();
            }
        }
    }
    places.reverse();
    places
}

/// Adds to what each method does what those do that it calls, and those that they call. `join` adds
/// the second to the first.
pub fn spread<T: Default + Clone>(
    does: &mut HashMap<MethodKey, T>,
    calls: &HashMap<MethodKey, HashSet<MethodKey>>,
    join: impl Fn(&mut T, &T) -> bool,
) {
    let keys: Vec<MethodKey> = does.keys().cloned().collect();
    let numbers: HashMap<&MethodKey, usize> = keys.iter().enumerate().map(|(i, k)| (k, i)).collect();
    let mut callers: Vec<Vec<usize>> = vec![Vec::new(); keys.len()];
    let mut called: Vec<Vec<usize>> = vec![Vec::new(); keys.len()];
    for (i, k) in keys.iter().enumerate() {
        for c in calls.get(k).into_iter().flatten().filter_map(|c| numbers.get(c)) {
            callers[*c].push(i);
            called[i].push(*c);
        }
    }
    drop(numbers);
    let mut all: Vec<T> = keys.iter().map(|k| does.remove(k).unwrap_or_default()).collect();
    // What is called comes before its callers. Those that call each other come together: in the end
    // they all do the same.
    let mut group = vec![usize::MAX; keys.len()];
    for start in places(&callers) {
        if group[start] != usize::MAX {
            continue;
        }
        group[start] = start;
        let mut members = vec![start];
        let mut next = 0;
        while let Some(&i) = members.get(next) {
            next += 1;
            for &c in &called[i] {
                if group[c] == usize::MAX {
                    group[c] = start;
                    members.push(c);
                }
            }
        }
        let mut one = std::mem::take(&mut all[start]);
        for &i in &members {
            if i != start {
                join(&mut one, &all[i]);
            }
            for &c in called[i].iter().filter(|c| group[**c] != start) {
                join(&mut one, &all[c]);
            }
        }
        for &i in &members[1..] {
            all[i].clone_from(&one);
        }
        all[start] = one;
    }
    does.extend(keys.into_iter().zip(all));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn those_that_call_each_other_do_the_same() {
        let key = |n: &str| (n.to_string(), String::new());
        let of = |all: &[(&str, &[&str])]| -> HashMap<MethodKey, HashSet<MethodKey>> {
            all.iter().map(|(k, c)| (key(k), c.iter().map(|c| key(c)).collect())).collect()
        };
        let calls = of(&[
            ("main", &["odd", "print"]),
            ("odd", &["even"]),
            ("even", &["odd", "half"]),
            ("half", &["half"]),
            ("print", &[]),
        ]);
        let names = ["main", "odd", "even", "half", "print"];
        let mut does: HashMap<MethodKey, Vec<&str>> = names.iter().map(|n| (key(n), vec![*n])).collect();
        spread(&mut does, &calls, |a, b| {
            let before = a.len();
            a.extend(b);
            a.sort_unstable();
            a.dedup();
            a.len() > before
        });
        assert_eq!(does[&key("main")], ["even", "half", "main", "odd", "print"]);
        assert_eq!(does[&key("odd")], ["even", "half", "odd"]);
        assert_eq!(does[&key("even")], ["even", "half", "odd"]);
        assert_eq!(does[&key("half")], ["half"]);
        assert_eq!(does[&key("print")], ["print"]);
    }
}
