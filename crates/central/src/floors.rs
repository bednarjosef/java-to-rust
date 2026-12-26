//! `int right = a.length - 1; while (left < right) ..`: where the one before the first position does
//! what the first one does, the difference ends at zero, and the local is a position:
//! `let mut right = a.len().saturating_sub(1);`.

use crate::dissolve::Numbers;
use crate::infer::Facts;
use crate::ir::*;
use crate::positions::{Place, floors, weighed};
use crate::specialize::Closed;
use hashbrown::HashSet;

pub fn improve(p: &Closed, facts: &Facts) -> Option<Closed> {
    let mut found = floors(p, facts);
    let mut before = None;
    while !found.is_empty() {
        let places: HashSet<Place> = found.iter().map(|(p, _)| p.clone()).collect();
        let with = ended(p, &found.iter().flat_map(|(_, all)| all).copied().collect());
        let was = &*before.get_or_insert_with(|| weighed(p, facts, &places));
        let now = weighed(&with, facts, &places);
        let many = found.len();
        found.retain(|(p, _)| now[p].is_size && now[p].conversions < was[p].conversions);
        if found.len() == many {
            return Some(with);
        }
    }
    None
}

/// The program with these differences never below zero.
fn ended(p: &Closed, differences: &HashSet<ExprId>) -> Closed {
    let mut out = p.clone();
    let mut numbers = Numbers::take(&mut out);
    for m in out.methods.values_mut() {
        let Some(body) = &mut m.body else { continue };
        rewrite_stmts(body, &mut |e| {
            if differences.contains(&e.id) {
                let (ty, line) = (e.ty.clone(), e.line);
                let zero = Expr { id: numbers.id(), ty: ty.clone(), line, kind: ExprKind::Int(0) };
                let difference = std::mem::replace(e, zero.clone());
                let kind = ExprKind::Op("math.max".into(), vec![difference, zero]);
                *e = Expr { id: numbers.id(), ty, line, kind };
            }
        });
    }
    numbers.give_back(&mut out);
    out
}
