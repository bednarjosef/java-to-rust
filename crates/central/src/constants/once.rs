//! A number or a text that several classes declare, each for itself, under the same name is declared
//! once: `PAGE_SIZE`, where Java has a private one in each class that counts in pages.

use crate::ir::*;
use crate::specialize::Closed;
use hashbrown::HashMap;
use std::collections::BTreeMap;

/// Numbers below this one can be the same without a reason, such as those of states.
const SMALL: i64 = 10;

/// How many classes have to declare one that is so small, and none of them another one.
const ENOUGH: usize = 3;

pub fn improve(p: &mut Closed) {
    let mut by_name: BTreeMap<&str, Vec<(usize, String)>> = BTreeMap::new();
    for (i, s) in p.statics.iter().enumerate() {
        let value = s.init.as_ref().filter(|_| s.is_final).and_then(written);
        by_name.entry(&s.name).or_default().push((i, value.unwrap_or_default()));
    }
    let mut instead: HashMap<(String, String), (String, String)> = HashMap::new();
    let name = |i: usize| (p.statics[i].class.clone(), p.statics[i].name.clone());
    for all in by_name.values().filter(|all| all.len() > 1) {
        let mut same: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        for (i, value) in all.iter().filter(|(_, value)| !value.is_empty()) {
            let of = same.entry(value).or_default();
            if of.first().is_none_or(|first| p.statics[*first].ty == p.statics[*i].ty) {
                of.push(*i);
            }
        }
        for (value, places) in same {
            let small = value.parse().is_ok_and(|n: i64| n.abs() < SMALL);
            if small && (places.len() < ENOUGH || places.len() < all.len()) {
                continue;
            }
            let (first, others) = places.split_first().expect("there is one");
            others.iter().for_each(|i| _ = instead.insert(name(*i), name(*first)));
        }
    }
    if instead.is_empty() {
        return;
    }
    let mut change = |e: &mut Expr| {
        if let ExprKind::Static { class, name } = &mut e.kind
            && let Some((c, n)) = instead.get(&(class.clone(), name.clone()))
        {
            class.clone_from(c);
            name.clone_from(n);
        }
    };
    for m in p.methods.values_mut() {
        m.body.iter_mut().for_each(|body| rewrite_stmts(body, &mut change));
    }
    for c in p.classes.values_mut().flat_map(|c| &mut c.constants) {
        c.args.iter_mut().for_each(|e| rewrite(e, &mut change));
    }
    p.statics.iter_mut().filter_map(|s| s.init.as_mut()).for_each(|e| rewrite(e, &mut change));
    p.statics.retain(|s| !instead.contains_key(&(s.class.clone(), s.name.clone())));
}

/// The number or the text that is written there.
fn written(e: &Expr) -> Option<String> {
    match &e.kind {
        ExprKind::Int(n) => Some(n.to_string()),
        ExprKind::Float(x) => Some(format!("{x:?}")),
        ExprKind::Str(s) => Some(format!("{s:?}")),
        ExprKind::Unary { op: UnOp::Neg, e } => written(e).map(|n| format!("-{n}")),
        ExprKind::Cast(e) => written(e),
        _ => None,
    }
}
