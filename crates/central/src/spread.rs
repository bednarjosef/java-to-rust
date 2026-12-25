//! What methods do with all that they call. A set of fields is a row of bits, so that it costs a
//! large program next to nothing to have one for each method.

use crate::specialize::MethodKey;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

/// A field or a static: the class that has it, and its name.
pub type Place = (String, String);

thread_local! {
    /// The number of each field that some set has had in it.
    static NUMBERS: RefCell<HashMap<Place, usize>> = RefCell::new(HashMap::new());
}

/// A set of fields and statics.
#[derive(Clone, Default, Debug)]
pub struct Places(Vec<u64>);

impl Places {
    pub fn insert(&mut self, place: Place) {
        let n = NUMBERS.with(|all| {
            let mut all = all.borrow_mut();
            let next = all.len();
            *all.entry(place).or_insert(next)
        });
        if self.0.len() <= n / 64 {
            self.0.resize(n / 64 + 1, 0);
        }
        self.0[n / 64] |= 1 << (n % 64);
    }

    pub fn contains(&self, place: &Place) -> bool {
        let n = NUMBERS.with(|all| all.borrow().get(place).copied());
        n.is_some_and(|n| self.has(n))
    }

    pub fn is_empty(&self) -> bool {
        self.0.iter().all(|bits| *bits == 0)
    }

    /// Whether `f` holds for one of the places.
    pub fn any(&self, f: impl Fn(&Place) -> bool) -> bool {
        NUMBERS.with(|all| all.borrow().iter().any(|(place, n)| self.has(*n) && f(place)))
    }

    fn has(&self, n: usize) -> bool {
        self.0.get(n / 64).is_some_and(|bits| bits >> (n % 64) & 1 == 1)
    }

    /// Whether the two have a place in common.
    pub fn meets(&self, other: &Places) -> bool {
        self.0.iter().zip(&other.0).any(|(a, b)| a & b != 0)
    }

    /// Adds the places of the other, and says whether there were new ones.
    pub fn join(&mut self, other: &Places) -> bool {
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

/// Adds to what each method does what those do that it calls, and those that they call. `join` adds
/// the second to the first, and says whether that has changed it.
pub fn spread<T: Default>(
    does: &mut HashMap<MethodKey, T>,
    calls: &HashMap<MethodKey, HashSet<MethodKey>>,
    join: impl Fn(&mut T, &T) -> bool,
) {
    let keys: Vec<MethodKey> = does.keys().cloned().collect();
    let numbers: HashMap<&MethodKey, usize> = keys.iter().enumerate().map(|(i, k)| (k, i)).collect();
    let mut callers: Vec<Vec<usize>> = vec![Vec::new(); keys.len()];
    for (i, k) in keys.iter().enumerate() {
        for called in calls.get(k).into_iter().flatten().filter_map(|c| numbers.get(c)) {
            callers[*called].push(i);
        }
    }
    let mut all: Vec<T> = keys.iter().map(|k| does.remove(k).unwrap_or_default()).collect();
    let mut open: Vec<usize> = (0..keys.len()).collect();
    let mut waits = vec![true; keys.len()];
    while let Some(i) = open.pop() {
        waits[i] = false;
        let one = std::mem::take(&mut all[i]);
        for &caller in callers[i].iter().filter(|c| **c != i) {
            if join(&mut all[caller], &one) && !std::mem::replace(&mut waits[caller], true) {
                open.push(caller);
            }
        }
        all[i] = one;
    }
    drop(numbers);
    does.extend(keys.into_iter().zip(all));
}
