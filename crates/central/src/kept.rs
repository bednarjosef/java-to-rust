//! Sets and tables that many start from and few add to. Whoever takes a copy has the same one until
//! something comes into it that was not there.

use hashbrown::{HashMap, HashSet};
use std::hash::Hash;
use std::ops::Deref;
use std::sync::Arc;

#[derive(Debug, Clone)]
pub struct Kept<T>(Arc<HashSet<T>>);

impl<T> Default for Kept<T> {
    fn default() -> Self {
        Kept(Arc::default())
    }
}

impl<T> Deref for Kept<T> {
    type Target = HashSet<T>;

    fn deref(&self) -> &HashSet<T> {
        &self.0
    }
}

impl<T: Clone + Eq + Hash> Kept<T> {
    pub fn insert(&mut self, one: T) -> bool {
        !self.0.contains(&one) && Arc::make_mut(&mut self.0).insert(one)
    }

    /// Adds what is in the other one, which most often is still the same.
    pub fn join(&mut self, other: &Self) {
        if !Arc::ptr_eq(&self.0, &other.0) {
            other.0.iter().for_each(|one| {
                if !self.0.contains(one) {
                    Arc::make_mut(&mut self.0).insert(one.clone());
                }
            });
        }
    }
}

/// How much each needs of something: that only grows.
#[derive(Debug, Clone)]
pub struct Levels<K>(Arc<HashMap<K, u8>>);

impl<K> Default for Levels<K> {
    fn default() -> Self {
        Levels(Arc::default())
    }
}

impl<K> Deref for Levels<K> {
    type Target = HashMap<K, u8>;

    fn deref(&self) -> &HashMap<K, u8> {
        &self.0
    }
}

impl<K: Clone + Eq + Hash> Levels<K> {
    /// Notes that it needs this much, and says whether that is more than before.
    pub fn raise(&mut self, one: &K, level: u8) -> bool {
        let before = self.0.get(one).copied();
        if before.is_none_or(|n| n < level) {
            Arc::make_mut(&mut self.0).insert(one.clone(), level);
        }
        before.unwrap_or(0) < level
    }

    pub fn join(&mut self, other: &Self) {
        if !Arc::ptr_eq(&self.0, &other.0) {
            other.0.iter().for_each(|(one, level)| _ = self.raise(one, *level));
        }
    }
}
