//! What the generator asks of the whole program again and again, worked out once.

use super::Gen;
use crate::ir::{ExprKind, walk};
use crate::specialize::MethodKey;
use crate::spread::{Set, Thing, spread};
use crate::touches;
use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub struct Known {
    ops: OnceCell<HashSet<String>>,
    alone: OnceCell<HashSet<MethodKey>>,
    overloads: OnceCell<HashMap<(String, String), Vec<MethodKey>>>,
    makes: OnceCell<HashMap<MethodKey, Set<Thing>>>,
}

fn short(method: &str) -> &str {
    method.split_once('/').map_or(method, |(name, _)| name)
}

impl Gen<'_> {
    /// Whether the program has the operation somewhere.
    pub fn asks(&self, op: &str) -> bool {
        let ops = self.known.ops.get_or_init(|| {
            let mut ops = HashSet::new();
            for m in self.p.methods.values() {
                walk(
                    m.body.as_deref().unwrap_or_default(),
                    &mut |e| {
                        if let ExprKind::Op(n, _) = &e.kind
                            && !ops.contains(n)
                        {
                            ops.insert(n.clone());
                        }
                    },
                    &mut |_| {},
                );
            }
            ops
        });
        ops.contains(op)
    }

    /// Whether some call runs exactly this method, so that it needs a function of its own.
    pub fn called_alone(&self, key: &MethodKey) -> bool {
        let alone = self.known.alone.get_or_init(|| {
            let mut alone = HashSet::new();
            let mut see = |e: &crate::ir::Expr| {
                let ExprKind::Call { class, method, direct, .. } = &e.kind else { return };
                let of = |class: &str| (class.to_string(), method.clone());
                if *direct {
                    alone.insert(of(class));
                } else if !self.plan.for_all(class, method) {
                    let targets = self.p.targets(class, method);
                    if let Some((_, first)) = targets.first()
                        && targets.iter().all(|(_, o)| o == first)
                    {
                        alone.insert(of(first));
                    }
                }
            };
            for m in self.p.methods.values() {
                walk(m.body.as_deref().unwrap_or_default(), &mut see, &mut |_| {});
            }
            alone
        });
        alone.contains(key)
    }

    /// The methods of the class that are called the same as this one, which is one of them.
    pub fn overloads(&self, key: &MethodKey) -> &[MethodKey] {
        let all = self.known.overloads.get_or_init(|| {
            let mut all: HashMap<(String, String), Vec<MethodKey>> = HashMap::new();
            for k in self.p.methods.keys() {
                all.entry((k.0.clone(), short(&k.1).to_string())).or_default().push(k.clone());
            }
            all
        });
        all.get(&(key.0.clone(), short(&key.1).to_string())).map_or(&[], Vec::as_slice)
    }

    /// What the method makes, with all that it calls.
    pub fn makes(&self, key: &MethodKey) -> Option<&Set<Thing>> {
        let all = self.known.makes.get_or_init(|| {
            let (mut makes, mut calls) = (HashMap::new(), HashMap::new());
            for (k, m) in &self.p.methods {
                let body = m.body.as_deref().unwrap_or_default();
                makes.insert(k.clone(), self.made_in(body));
                calls.insert(k.clone(), touches::direct_calls(self.p, body));
            }
            makes.insert(touches::unsaid(), Set::default());
            calls.insert(touches::unsaid(), self.p.unsaid().cloned().collect());
            spread(&mut makes, &calls, Set::join);
            makes
        });
        all.get(key)
    }
}
