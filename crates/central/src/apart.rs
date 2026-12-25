//! A loop that fills several arrays becomes one for each of them, and an array is made right before
//! the loop that fills it, so that both can be one chain: `int[] parent = new int[n], size = new
//! int[n]; for (int i = 0; i < n; i++) { parent[i] = i; size[i] = 1; }` is a list of the numbers
//! up to `n`, and one of `n` ones.
//!
//! In a constructor, a field that a loop fills right after it is made is a local until then.

use crate::fill::same;
use crate::infer::pure;
use crate::ir::*;
use crate::specialize::{assigns, rename};
use hashbrown::HashMap;
use std::collections::BTreeSet;

/// `names`: those that the method has for its locals.
pub fn apart(constructor: bool, names: &mut BTreeSet<String>, body: &mut Vec<Stmt>) {
    let mut j = 0;
    while j < body.len() {
        let made = making(constructor, &body[..j]);
        if let Some(loops) = split(constructor, names, &body[made..j], &body[j]) {
            body.splice(j..=j, loops);
        }
        if let Some(fill) = crate::even::evenly(names, &body[made..j], &body[j]) {
            body[j].kind = fill;
        }
        if j > 0
            && let (before, [s, ..]) = body.split_at_mut(j)
            && crate::even::copies(&mut before[j - 1], s)
        {
            body.remove(j);
            continue;
        }
        if let Some(i) = maker(constructor, &body[made..j], &body[j]).map(|i| i + made)
            && i + 1 < j
        {
            let maker = body.remove(i);
            body.insert(j - 1, maker);
        }
        j += 1;
    }
    for s in body {
        // What catches a failure in a constructor could find that the fields were made in turn.
        let constructor = constructor && !matches!(s.kind, StmtKind::Try { .. });
        for inside in bodies_mut(s) {
            apart(constructor, names, inside);
        }
    }
}

/// `x` and the value, for `T x = value;` and, in a constructor, `this.x = value;`.
fn set(constructor: bool, s: &Stmt) -> Option<(Expr, &Expr)> {
    match &s.kind {
        StmtKind::Let { name, init: Some(e), .. } => {
            let local = Expr { id: 0, ty: e.ty.clone(), line: e.line, kind: ExprKind::Local(name.clone()) };
            Some((local, e))
        }
        StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. })
            if constructor && is_own(target) =>
        {
            Some(((**target).clone(), &**value))
        }
        _ => None,
    }
}

fn is_own(e: &Expr) -> bool {
    matches!(&e.kind, ExprKind::Field { obj, .. } if matches!(obj.kind, ExprKind::This))
}

/// The array that the statement gives new values, and does nothing else that could be told.
fn fills(constructor: bool, s: &Stmt) -> Option<Expr> {
    if let Some((array, _, _)) = crate::even::fills(s) {
        return Some(array.clone());
    }
    match round(constructor, s)?.sets[..] {
        [(place, value)] if pure(value) => Some(place.clone()),
        _ => None,
    }
}

/// Where the statements at the end start that only make something, or fill it, and do nothing else.
fn making(constructor: bool, before: &[Stmt]) -> usize {
    let makes = |s: &Stmt| {
        if fills(constructor, s).is_some() {
            return true;
        }
        set(constructor, s).is_some_and(|(_, value)| match &value.kind {
            ExprKind::NewArray(dims) => dims.iter().all(pure),
            _ => pure(value) || crate::infer::fresh_empty(value),
        })
    };
    before.iter().rposition(|s| !makes(s)).map_or(0, |i| i + 1)
}

/// What a round of a counting loop sets: the place, and its new value.
struct Round<'a> {
    i: &'a str,
    sets: Vec<(&'a Expr, &'a Expr)>,
}

/// The loop `for (int i = ..) { a[i] = ..; b[i] = ..; }`, if it does no more than that.
fn round(constructor: bool, s: &Stmt) -> Option<Round<'_>> {
    let StmtKind::Block(block) = &s.kind else { return None };
    let [
        Stmt { kind: StmtKind::Let { name: i, init: Some(_), .. }, .. },
        Stmt { kind: StmtKind::Loop { body, after: false, .. }, .. },
    ] = &block[..]
    else {
        return None;
    };
    let mut sets = Vec::new();
    for s in body {
        let StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) = &s.kind else {
            return None;
        };
        let ExprKind::Index { array, index } = &target.kind else { return None };
        let named = matches!(array.kind, ExprKind::Local(_)) || constructor && is_own(array);
        if !named || !matches!(&index.kind, ExprKind::Local(n) if n == i) {
            return None;
        }
        sets.push((&**array, &**value));
    }
    Some(Round { i, sets })
}

fn names_place(e: &Expr, place: &Expr) -> bool {
    let mut found = false;
    walk_expr(e, &mut |e| found |= same(e, place), &mut |_| {});
    found
}

/// One loop for each of the arrays that the loop fills, all of which `made` makes.
fn split(constructor: bool, names: &mut BTreeSet<String>, made: &[Stmt], s: &Stmt) -> Option<Vec<Stmt>> {
    let round = round(constructor, s)?;
    let new = |place: &Expr| {
        let made = made.iter().filter_map(|s| set(constructor, s));
        made.into_iter().any(|(p, value)| same(&p, place) && matches!(value.kind, ExprKind::NewArray(_)))
    };
    let apart = |i: usize, (place, value): &(&Expr, &Expr)| {
        new(place)
            && pure(value)
            && round.sets.iter().all(|(other, _)| !names_place(value, other))
            && round.sets[..i].iter().all(|(other, _)| !same(other, place))
    };
    if round.sets.len() < 2 || !round.sets.iter().enumerate().all(|(i, set)| apart(i, set)) {
        return None;
    }
    let (i, count) = (round.i.to_string(), round.sets.len());
    let one = |at: usize| {
        let mut one = s.clone();
        let StmtKind::Block(block) = &mut one.kind else { unreachable!("a round is one") };
        let StmtKind::Loop { body, .. } = &mut block[1].kind else { unreachable!("a round is one") };
        *body = vec![body.swap_remove(at)];
        if at == 0 {
            return one;
        }
        let name = free(names, &i);
        let mut all = vec![one];
        rename(&mut all, &HashMap::from([(i.clone(), ExprKind::Local(name))]));
        all.remove(0)
    };
    Some((0..count).map(one).collect())
}

/// A name that the method does not have yet.
fn free(names: &mut BTreeSet<String>, name: &str) -> String {
    let base = name.split('#').next().unwrap_or(name);
    let new = (2..).map(|n| format!("{base}#{n}")).find(|n| !names.contains(n)).expect("there is one");
    names.insert(new.clone());
    new
}

/// Which of the statements in `made` makes the array that the loop fills, if that can come later.
fn maker(constructor: bool, made: &[Stmt], s: &Stmt) -> Option<usize> {
    let filled;
    let place = match round(constructor, s) {
        Some(Round { sets, .. }) => match sets[..] {
            [(place, _)] => place,
            _ => return None,
        },
        None => {
            filled = fills(constructor, s)?;
            &filled
        }
    };
    let i = made.iter().rposition(|s| set(constructor, s).is_some_and(|(p, _)| same(&p, place)))?;
    let (_, new) = set(constructor, &made[i])?;
    let ExprKind::NewArray(dims) = &new.kind else { return None };
    let after = &made[i + 1..];
    let calm = after.iter().all(|s| {
        if fills(constructor, s).is_some() {
            let mut found = false;
            walk_stmt(s, &mut |e| found |= same(e, place), &mut |_| {});
            return !found;
        }
        let (other, value) = set(constructor, s).expect("it only makes something");
        !names_place(value, place)
            && dims.iter().all(|d| !names_place(d, &other))
            && !matches!(&other.kind, ExprKind::Local(n) if assigns(after, n))
    });
    calm.then_some(i)
}

/// Makes what a loop of a constructor fills a local, which the field gets when it is whole.
pub fn fields(names: &mut BTreeSet<String>, body: &mut Vec<Stmt>) {
    let mut at = 0;
    while at + 1 < body.len() {
        let name = filled(&body[at], &body[at + 1]).map(|(place, name)| (place, free(names, &name)));
        at += 1;
        let Some((place, name)) = name else { continue };
        let local = Expr { id: 0, kind: ExprKind::Local(name.clone()), ..place.clone() };
        let StmtKind::Expr(Expr { kind: ExprKind::Assign { value, .. }, .. }) = &body[at - 1].kind else {
            unreachable!("a field gets a value")
        };
        let init = Some((**value).clone());
        body[at - 1].kind = StmtKind::Let { name, ty: place.ty.clone(), init };
        rewrite_stmt_whole(&mut body[at], &mut |e| {
            if same(e, &place) {
                *e = local.clone();
            }
        });
        let line = body[at].line;
        let set = Expr {
            id: 0,
            ty: place.ty.clone(),
            line,
            kind: ExprKind::Assign { target: Box::new(place), value: Box::new(local) },
        };
        body.insert(at + 1, Stmt { line, kind: StmtKind::Expr(set) });
        at += 2;
    }
}

/// The field that is made empty, and filled by the loop after it, which does nothing else with the
/// object.
fn filled(new: &Stmt, s: &Stmt) -> Option<(Expr, String)> {
    let (place, value) = set(true, new)?;
    let ExprKind::Field { name, .. } = &place.kind else { return None };
    let sized = |e: &Expr| matches!(&e.kind, ExprKind::Op(op, args) if matches!(op.as_str(), "array.empty" | "list.sized") && pure(&args[0]));
    let looped = match &s.kind {
        StmtKind::Block(b) => matches!(b.last().map(|s| &s.kind), Some(StmtKind::Loop { .. })),
        kind => matches!(kind, StmtKind::Each { .. }),
    };
    if !looped || !(crate::infer::fresh_empty(value) || sized(value)) {
        return None;
    }
    let (mut all, mut fields, mut named, mut pushes) = (0, 0, 0, 0);
    let mut leaves = false;
    walk_stmt(
        s,
        &mut |e| match &e.kind {
            ExprKind::This => all += 1,
            ExprKind::Field { obj, .. } if matches!(obj.kind, ExprKind::This) => {
                fields += 1;
                named += usize::from(same(e, &place));
            }
            ExprKind::Op(op, args) if matches!(op.as_str(), "list.push" | "array.push" | "set.add") => {
                pushes += usize::from(same(&args[0], &place));
            }
            _ => {}
        },
        &mut |s| leaves |= matches!(s.kind, StmtKind::Return(_)),
    );
    (all == fields && named == 1 && pushes == 1 && !leaves).then(|| (place.clone(), name.clone()))
}

/// Calls `f` on all of the expressions in the statement.
fn rewrite_stmt_whole(s: &mut Stmt, f: &mut dyn FnMut(&mut Expr)) {
    let mut one = vec![std::mem::replace(s, Stmt { line: 0, kind: StmtKind::Block(Vec::new()) })];
    rewrite_stmts(&mut one, f);
    *s = one.remove(0);
}
