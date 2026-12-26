//! Which texts that functions are given are words of the program: `row.number("Speed")` lends the word,
//! also where the function keeps it, and then it is the function that makes a text of its own of it.

use crate::dissolve::Targets;
use crate::ir::*;
use crate::specialize::{Closed, MethodKey};
use hashbrown::{HashMap, HashSet};

/// What the calls give a parameter: words, texts that were made for it, and parameters of their own.
#[derive(Default)]
struct Given {
    words: usize,
    made: usize,
    passed: Vec<(MethodKey, usize)>,
}

/// The parameters that are given words more often than texts that were made for them, by their places.
pub fn said(p: &Closed) -> HashSet<(MethodKey, usize)> {
    let targets = Targets::new(p);
    let mut given: HashMap<(MethodKey, usize), Given> = HashMap::new();
    let mut see = |e: &Expr, params: &HashMap<&str, usize>, within: &MethodKey| {
        let (ExprKind::Call { args, .. } | ExprKind::New { args, .. }) = &e.kind else { return };
        if !args.iter().any(|a| a.ty == Type::Str) {
            return;
        }
        for k in targets.of(e) {
            for (i, a) in args.iter().enumerate().filter(|(_, a)| a.ty == Type::Str) {
                let to = given.entry((k.clone(), i)).or_default();
                match &a.kind {
                    ExprKind::Str(_) => to.words += 1,
                    ExprKind::Local(n) => {
                        to.passed.extend(params.get(n.as_str()).map(|j| (within.clone(), *j)));
                    }
                    ExprKind::Concat(_) | ExprKind::Call { .. } | ExprKind::Op(..) => to.made += 1,
                    _ => {}
                }
            }
        }
    };
    let nowhere = (String::new(), String::new());
    for (k, m) in &p.methods {
        let params = m.params.iter().enumerate().map(|(i, q)| (q.name.as_str(), i)).collect();
        walk(m.body.as_deref().unwrap_or_default(), &mut |e| see(e, &params, k), &mut |_| {});
    }
    let values = p.statics.iter().filter_map(|s| s.init.as_ref());
    for e in values.chain(p.classes.values().flat_map(|c| &c.constants).flat_map(|k| &k.args)) {
        walk_expr(e, &mut |e| see(e, &HashMap::new(), &nowhere), &mut |_| {});
    }
    let mut out = HashSet::new();
    loop {
        let before = out.len();
        for (at, g) in &given {
            let words = g.words + g.passed.iter().filter(|q| *q != at && out.contains(*q)).count();
            if words > 0 && words >= g.made {
                out.insert(at.clone());
            }
        }
        if out.len() == before {
            return out;
        }
    }
}
