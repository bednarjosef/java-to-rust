//! Which functions a large program has to have written again once some decisions have moved: those
//! that the decisions are about, and those that call them. Writing only these until nothing moves
//! takes a fraction of the time that writing all of it does; all of it is written once at the end,
//! and that is what counts.

use crate::infer::{Facts, Shape};
use crate::ir::*;
use crate::plan::{Decisions, Plan, Repair};
use crate::specialize::{Closed, MethodKey};
use hashbrown::{HashMap, HashSet};
use std::hash::Hash;

/// How the functions of a program depend on one another. Those that decisions are made for together
/// go by one name.
pub struct Links {
    groups: HashMap<MethodKey, MethodKey>,
    callers: HashMap<MethodKey, HashSet<MethodKey>>,
    /// The function that each expression is in.
    within: HashMap<ExprId, MethodKey>,
    /// Those that work with the functions or the containers of a kind.
    kinds: HashMap<u32, HashSet<MethodKey>>,
    /// Those that work with the objects of a family.
    objects: HashMap<String, HashSet<MethodKey>>,
}

impl Links {
    pub fn find(p: &Closed, f: &Facts, plan: &Plan) -> Links {
        let group = |k: &MethodKey| crate::generate::group_of(p, plan, k);
        let mut out = Links {
            groups: p.methods.keys().map(|k| (k.clone(), group(k))).collect(),
            callers: HashMap::new(),
            within: HashMap::new(),
            kinds: HashMap::new(),
            objects: HashMap::new(),
        };
        for (k, m) in &p.methods {
            let here = &group(k);
            let mut called: HashSet<MethodKey> = HashSet::new();
            let mut kinds: HashSet<u32> = HashSet::new();
            let mut objects: HashSet<&String> = HashSet::new();
            let family = |c: &String| plan.family_of.get(c).map(|i| &plan.families[*i].name);
            objects.extend(family(&k.0));
            let mut kind = |t: crate::infer::Ty| match f.shape(t) {
                Shape::Fn | Shape::List | Shape::Array | Shape::Map | Shape::Set | Shape::Deque => {
                    kinds.insert(f.root(t.node));
                }
                Shape::Class(c) => objects.extend(family(c)),
                _ => {}
            };
            let params = m.params.iter().filter_map(|q| f.locals.get(&(k.clone(), q.name.clone())));
            params.for_each(|t| kind(*t));
            let within = &mut out.within;
            walk(
                m.body.as_deref().unwrap_or_default(),
                &mut |e| {
                    within.insert(e.id, here.clone());
                    f.exprs.get(e.id as usize).copied().flatten().into_iter().for_each(&mut kind);
                    match &e.kind {
                        ExprKind::Call { class, method, direct: true, .. } => {
                            called.insert(group(&(class.clone(), method.clone())));
                        }
                        ExprKind::Call { class, method, .. } => {
                            let to = p.targets(class, method).into_iter();
                            called.extend(to.map(|(_, owner)| group(&(owner, method.clone()))));
                        }
                        ExprKind::New { ctor, .. } => {
                            if let Type::Class(c, _) = &e.ty {
                                called.insert(group(&(c.clone(), ctor.clone())));
                            }
                        }
                        _ => {}
                    }
                },
                &mut |_| {},
            );
            for to in called {
                out.callers.entry(to).or_default().insert(here.clone());
            }
            for n in kinds {
                out.kinds.entry(n).or_default().insert(here.clone());
            }
            for c in objects {
                out.objects.entry(c.clone()).or_default().insert(here.clone());
            }
        }
        out
    }

    /// The functions to write again since the decisions were `old`, or `None` if those are most of
    /// them.
    pub fn affected(&self, old: &Decisions, new: &Decisions) -> Option<HashSet<MethodKey>> {
        let mut objects: Vec<&String> = moved(&old.counted, &new.counted).collect();
        objects.extend(moved(&old.shared, &new.shared));
        objects.extend(moved(&old.placed, &new.placed));
        let functions = new.fn_world.iter().filter(|(k, n)| old.fn_world.get(*k) != Some(n));
        let mut kinds: Vec<u32> = functions.map(|(k, _)| *k).collect();
        kinds.extend(moved(&old.mutable_given, &new.mutable_given).map(|(k, _)| *k));
        // What only matters where it is, and what those who call it have to know, too.
        let mut here: HashSet<&MethodKey> = HashSet::new();
        let mut around: HashSet<&MethodKey> = HashSet::new();
        for r in moved(&old.repairs, &new.repairs) {
            match r {
                Repair::Level(c, _) | Repair::Parts(c) | Repair::Pool(c) => objects.push(c),
                Repair::PoolNode(kind) | Repair::Changing(kind) => kinds.push(*kind),
                Repair::Clone(id)
                | Repair::Lift(id)
                | Repair::ByIndex(id)
                | Repair::Loop(id)
                | Repair::Wrap(id) => here.extend(self.within.get(id)),
                Repair::Own(k, _)
                | Repair::Take(k, _)
                | Repair::Lend(k, _)
                | Repair::Unnamed(k, _)
                | Repair::Start(k, _)
                | Repair::Typed(k, _)
                | Repair::Reload(k) => {
                    here.insert(k);
                }
                Repair::Return(k) | Repair::Place(k, _) | Repair::Keep(k) => {
                    around.insert(k);
                }
                // The types of others that hold such objects say it, too.
                Repair::Several(_) | Repair::Held(..) => return None,
                Repair::Here(_) => {}
            }
        }
        around.extend(moved(&old.owned_params, &new.owned_params).map(|(k, _)| k));
        around.extend(moved(&old.mutable_params, &new.mutable_params).map(|(k, _)| k));
        around.extend(moved(&old.mutable_self, &new.mutable_self));
        around.extend(moved(&old.mutable_returns, &new.mutable_returns));
        around.extend(moved(&old.by_place, &new.by_place).map(|(k, _)| k));
        around.extend(new.world.iter().filter(|(k, n)| old.world.get(*k) != Some(n)).map(|(k, _)| k));
        here.extend(moved(&old.mutable_locals, &new.mutable_locals).map(|(k, _)| k));
        here.extend(moved(&old.exclusive_locals, &new.exclusive_locals).map(|(k, _)| k));
        here.extend(moved(&old.moved_names, &new.moved_names).map(|(k, _)| k));
        let group = |k: &MethodKey| self.groups.get(k).unwrap_or(k).clone();
        let mut out: HashSet<MethodKey> = here.into_iter().map(group).collect();
        for k in around {
            let k = group(k);
            out.extend(self.callers.get(&k).into_iter().flatten().cloned());
            out.insert(k);
        }
        for kind in kinds {
            out.extend(self.kinds.get(&kind).into_iter().flatten().cloned());
        }
        for family in objects {
            out.extend(self.objects.get(family).into_iter().flatten().cloned());
        }
        (out.len() * 3 < self.groups.len() * 2).then_some(out)
    }
}

fn moved<'a, T: Eq + Hash>(old: &'a HashSet<T>, new: &'a HashSet<T>) -> impl Iterator<Item = &'a T> {
    new.symmetric_difference(old)
}
