//! Arrays that a method is only lent: it looks at them, or lends them on, and neither changes nor
//! keeps them. `sum(int[] row)` says nothing about the arrays that it is given, so a constant and a
//! buffer that is filled again and again can both go there, and each keeps the form that is best for
//! it: `const DIGITS: [char; 16]`, and a `Vec` that an object owns.

use crate::ir::*;
use crate::specialize::{Closed, MethodKey};
use hashbrown::{HashMap, HashSet};

/// A parameter, by its method and its place there.
pub type Place = (MethodKey, usize);

/// The parameters that are only lent an array.
pub fn find(p: &Closed) -> HashSet<Place> {
    let mut lent = HashSet::new();
    // Where each hands its array on: it is lent only if those are.
    let mut goes: Vec<(Place, Place)> = Vec::new();
    for (k, m) in &p.methods {
        let Some(body) = &m.body else { continue };
        let is_one = |(_, q): &(usize, &crate::ir::Param)| matches!(q.ty, Type::Array(_));
        let params: Vec<(usize, &crate::ir::Param)> = m.params.iter().enumerate().filter(is_one).collect();
        if params.is_empty() || *k == p.entry {
            continue;
        }
        let mut uses = Uses { p, all: HashMap::new(), fine: HashMap::new(), goes: Vec::new() };
        walk(body, &mut |e| uses.expr(e), &mut |_| {});
        walk(body, &mut |_| {}, &mut |s| uses.stmt(s));
        for (i, q) in params {
            let count = |of: &HashMap<&str, usize>| of.get(&*q.name).copied().unwrap_or(0);
            if count(&uses.all) == count(&uses.fine) && !p.tied.contains(&(k.clone(), i)) {
                lent.insert((k.clone(), i));
                let on = uses.goes.iter().filter(|(name, _)| *name == q.name);
                goes.extend(on.map(|(_, to)| ((k.clone(), i), to.clone())));
            }
        }
    }
    loop {
        let before = lent.len();
        for (from, to) in &goes {
            if !lent.contains(to) {
                lent.remove(from);
            }
        }
        if lent.len() == before {
            return lent;
        }
    }
}

/// How often a method names each of its locals.
struct Uses<'a> {
    p: &'a Closed,
    all: HashMap<&'a str, usize>,
    /// How often it only looks at it there, or lends it on.
    fine: HashMap<&'a str, usize>,
    goes: Vec<(&'a str, Place)>,
}

impl<'a> Uses<'a> {
    fn expr(&mut self, e: &'a Expr) {
        match &e.kind {
            ExprKind::Local(n) => *self.all.entry(n).or_insert(0) += 1,
            ExprKind::Index { array, .. } => self.looks(array),
            ExprKind::Binary { op: BinOp::Eq | BinOp::Ne, l, r } if matches!(r.kind, ExprKind::Null) => {
                self.looks(l);
            }
            ExprKind::Op(name, args) if matches!(name.as_str(), "array.equals" | "digest.of") => {
                args.iter().for_each(|a| self.looks(a))
            }
            ExprKind::Op(name, args) if looks(name) => args.iter().take(1).for_each(|a| self.looks(a)),
            ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } => self.changes(target),
            ExprKind::Call { class, method, args, direct, .. } => {
                let targets = if *direct {
                    vec![class.clone()]
                } else {
                    self.p.targets(class, method).into_iter().map(|(_, owner)| owner).collect()
                };
                self.hands(&targets, method, args);
            }
            ExprKind::New { ctor, args } if ctor != "library" => {
                if let Type::Class(c, _) = &e.ty {
                    self.hands(std::slice::from_ref(c), ctor, args);
                }
            }
            // What a function has can be there when the method is long gone.
            ExprKind::Lambda { body, .. } => walk(body, &mut |e| self.keeps(e), &mut |_| {}),
            _ => {}
        }
    }

    fn stmt(&mut self, s: &'a Stmt) {
        if let StmtKind::Each { over, .. } = &s.kind {
            self.looks(over);
        }
    }

    fn looks(&mut self, e: &'a Expr) {
        if let ExprKind::Local(n) = &e.kind {
            *self.fine.entry(n).or_insert(0) += 1;
        }
    }

    /// One more use than there are fine ones.
    fn keeps(&mut self, e: &'a Expr) {
        if let ExprKind::Local(n) = &e.kind {
            *self.all.entry(n).or_insert(0) += 1;
        }
    }

    fn changes(&mut self, target: &'a Expr) {
        match &target.kind {
            ExprKind::Index { array, .. } => self.changes(array),
            _ => self.keeps(target),
        }
    }

    fn hands(&mut self, owners: &[String], method: &str, args: &'a [Expr]) {
        for (i, a) in args.iter().enumerate() {
            if let ExprKind::Local(n) = &a.kind {
                let to = owners.iter().map(|c| (c.clone(), method.to_string()));
                let to: Vec<MethodKey> = to.filter(|k| self.p.methods.contains_key(k)).collect();
                if !to.is_empty() {
                    self.looks(a);
                    self.goes.extend(to.into_iter().map(|k| (n.as_str(), (k, i))));
                }
            }
        }
    }
}

/// Whether the operation only looks at the array that it is given first, and gives nothing of it but
/// a copy.
fn looks(op: &str) -> bool {
    const LOOKS: [&str; 9] = [
        "array.len",
        "array.copy_range",
        "array.copy_of",
        "array.clone",
        "array.copy",
        "array.text",
        "str.from_bytes",
        "str.from_range",
        "text",
    ];
    LOOKS.contains(&op)
}
