//! Which fields running a piece of the program can read or change. Where a loop over a field's
//! list never comes back to that field, the list can be taken out of it for the loop, and all else
//! of the object is free meanwhile.

use crate::ir::*;
use crate::specialize::{Closed, MethodKey};
use std::collections::{HashMap, HashSet};

/// A field or a static: the class that has it, and its name.
type Place = (String, String);

/// What the library calls on the program's objects without the program saying so.
const UNSAID: [&str; 5] = ["toString/0", "equals/1", "hashCode/0", "compareTo/1", "compare/2"];

#[derive(Default)]
struct Found {
    places: HashSet<Place>,
    calls: HashSet<MethodKey>,
    /// It runs a function value, which can be any.
    unknown: bool,
}

/// The fields that each method touches, itself or in what it calls: none where that is not known.
#[derive(Default)]
pub struct Touches(HashMap<MethodKey, Option<HashSet<Place>>>);

impl Touches {
    pub fn find(p: &Closed) -> Touches {
        let found: HashMap<&MethodKey, Found> =
            p.methods.iter().map(|(k, m)| (k, look(p, m.body.as_deref().unwrap_or_default()))).collect();
        let mut out: HashMap<MethodKey, Option<HashSet<Place>>> =
            found.iter().map(|(k, f)| ((*k).clone(), (!f.unknown).then(|| f.places.clone()))).collect();
        loop {
            let mut changed = false;
            for (k, f) in &found {
                let Some(mut mine) = out[*k].clone() else { continue };
                let before = mine.len();
                let mut known = true;
                for c in &f.calls {
                    match out.get(c) {
                        Some(Some(more)) => mine.extend(more.iter().cloned()),
                        Some(None) => known = false,
                        None => {}
                    }
                }
                if !known || mine.len() != before {
                    changed = true;
                    out.insert((*k).clone(), known.then_some(mine));
                }
            }
            if !changed {
                return Touches(out);
            }
        }
    }

    /// Whether running `body` can touch the field.
    pub fn touched(&self, p: &Closed, body: &[Stmt], place: &Place) -> bool {
        let f = look(p, body);
        f.unknown
            || f.places.contains(place)
            || f.calls
                .iter()
                .any(|c| self.0.get(c).is_some_and(|t| t.as_ref().is_none_or(|t| t.contains(place))))
    }
}

fn look(p: &Closed, body: &[Stmt]) -> Found {
    let mut out = Found::default();
    walk(
        body,
        &mut |e| match &e.kind {
            ExprKind::Field { class, name, .. } | ExprKind::Static { class, name } => {
                out.places.insert((class.clone(), name.clone()));
            }
            ExprKind::Call { class, method, direct, .. } => {
                if *direct {
                    out.calls.insert((class.clone(), method.clone()));
                } else {
                    out.calls.extend(p.targets(class, method).into_iter().map(|(_, o)| (o, method.clone())));
                }
            }
            ExprKind::New { ctor, .. } => {
                if let Type::Class(c, _) = &e.ty {
                    out.calls.insert((c.clone(), ctor.clone()));
                }
            }
            ExprKind::Concat(_) => unsaid(p, &mut out.calls),
            ExprKind::Op(name, args) => {
                let function =
                    |a: &Expr| matches!(a.ty, Type::Fn(..)) && !matches!(a.kind, ExprKind::Lambda { .. });
                out.unknown |= name == "call" || args.iter().any(function);
                if !silent(name) && args.iter().any(|a| holds_objects(&a.ty)) {
                    unsaid(p, &mut out.calls);
                }
            }
            _ => {}
        },
        &mut |_| {},
    );
    out
}

fn unsaid(p: &Closed, calls: &mut HashSet<MethodKey>) {
    calls.extend(p.methods.keys().filter(|k| UNSAID.contains(&k.1.as_str())).cloned());
}

/// Whether the operation runs none of the program's methods, whatever it is given.
fn silent(op: &str) -> bool {
    matches!(
        op,
        "len"
            | "is_empty"
            | "clear"
            | "list.push"
            | "list.push_first"
            | "list.get"
            | "list.set"
            | "list.insert"
            | "list.remove_at"
            | "list.first"
            | "list.last"
            | "list.remove_first"
            | "list.remove_last"
            | "list.shuffle"
            | "list.reverse"
            | "array.len"
            | "iter"
            | "iter.next"
            | "iter.has_next"
            | "iter.remove"
            | "entry.key"
            | "entry.value"
            | "deque.push_front"
            | "deque.pop_front"
            | "deque.pop_back"
            | "deque.poll_back"
            | "deque.first"
            | "deque.last"
            | "same_value"
            | "non_null"
            | "is_null"
            | "map.values"
            | "map.entries"
    )
}

fn holds_objects(t: &Type) -> bool {
    matches!(t, Type::Class(..) | Type::Any | Type::Var(_)) || t.parts().iter().any(holds_objects)
}
