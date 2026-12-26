//! Not finished, and not part of the build yet: `there.rs` has no `mod start;`, and rustc has never seen
//! this. It is to run in `there.rs` right before what is demanded is worked out:
//! `start::from_the_start(p, &effects, &fills, &mut out.values);`.

use super::*;

/// A field that every constructor of its class fills, and that nothing changes afterwards, is there for all
/// that comes once the object is made. Only what runs while one is made can find it empty.
pub fn from_the_start(p: &Closed, effects: &Effects, fills: &Fills, out: &mut HashSet<ExprId>) {
    let body = |k: &MethodKey| p.methods.get(k).and_then(|m| m.body.as_deref()).unwrap_or_default();
    let mut makers: HashMap<&str, Vec<&MethodKey>> = HashMap::new();
    for (k, _) in p.methods.iter().filter(|(_, m)| m.kind == MethodKind::Ctor) {
        makers.entry(&k.0).or_default().push(k);
    }
    let mut filled: HashSet<FieldKey> = HashSet::new();
    for (class, all) in &makers {
        let of = |k: &MethodKey| -> HashSet<FieldKey> {
            let own =
                |f: &&Fact| f.fields.len() == 1 && f.fields[0].0 == *class && f.name.starts_with("this.");
            fills.get(k).into_iter().flatten().filter(own).map(|f| f.fields[0].clone()).collect()
        };
        let mut fields = of(all[0]);
        all[1..].iter().for_each(|k| fields = &fields & &of(k));
        filled.extend(fields);
    }
    for (k, m) in &p.methods {
        let mut changed: Vec<FieldKey> = Vec::new();
        let own = |f: &FieldKey| m.kind == MethodKind::Ctor && f.0 == k.0;
        let mut look = |e: &Expr| {
            changed.extend(assigned_field(e).filter(|f| !own(f)));
            if let ExprKind::Lambda { body, .. } = &e.kind {
                walk(body, &mut |x| changed.extend(assigned_field(x)), &mut |_| {});
            }
        };
        walk(body(k), &mut look, &mut |_| {});
        changed.iter().for_each(|f| _ = filled.remove(f));
    }
    let mut classes: Vec<&String> = filled.iter().map(|f| &f.0).collect();
    classes.sort_unstable();
    classes.dedup();
    // What only has to do with a list runs nothing of what is in it.
    let lists = |op: &str| {
        let (of, does) = op.split_once('.').unwrap_or(("", op));
        matches!(does, "len" | "is_empty") || matches!(of, "list" | "deque") && (adds(op) || does == "get")
    };
    // What runs from some methods on, and whether that can run any function that is kept somewhere.
    let reached = |from: Vec<MethodKey>| {
        let mut seen: HashSet<MethodKey> = from.iter().cloned().collect();
        let (mut work, mut functions) = (from, false);
        while let Some(k) = work.pop() {
            let mut next: Vec<MethodKey> = Vec::new();
            let mut look = |e: &Expr| {
                functions |= matches!(&e.kind, ExprKind::Op(op, args) if op == "call"
                    || !lists(op) && args.iter().any(|a| runs(&a.ty)));
                next.extend(effects.calls.of(p, e).iter().cloned());
            };
            let mut supers: Vec<MethodKey> = Vec::new();
            walk(body(&k), &mut look, &mut |s| {
                if let StmtKind::Construct { on: Type::Class(c, _), ctor, .. } = &s.kind {
                    supers.push((c.clone(), ctor.clone()));
                }
            });
            work.extend(next.into_iter().chain(supers).filter(|k| seen.insert(k.clone())));
        }
        (seen, functions)
    };
    let mut kept: Vec<MethodKey> = p.methods.keys().filter(|k| is_unseen(k)).cloned().collect();
    for k in p.methods.keys() {
        let mut look = |e: &Expr| {
            if let ExprKind::Lambda { body, .. } = &e.kind {
                walk(body, &mut |x| kept.extend(effects.calls.of(p, x).iter().cloned()), &mut |_| {});
            }
        };
        walk(body(k), &mut look, &mut |_| {});
    }
    kept.sort_unstable();
    kept.dedup();
    let kept = reached(kept).0;
    for class in classes {
        let from =
            makers.iter().filter(|(c, _)| p.extends(c, class)).flat_map(|(_, all)| all.iter().copied());
        let (seen, functions) = reached(from.cloned().collect());
        for k in p.methods.keys().filter(|k| !seen.contains(*k) && !(functions && kept.contains(*k))) {
            let mut inside: HashSet<ExprId> = HashSet::new();
            let mut found: Vec<ExprId> = Vec::new();
            let mut look = |e: &Expr| {
                if let ExprKind::Field { class: c, name, .. } = &e.kind
                    && c == class
                    && filled.contains(&(c.clone(), name.clone()))
                {
                    found.push(e.id);
                }
                if let ExprKind::Lambda { body, .. } = &e.kind
                    && functions
                {
                    walk(body, &mut |x| _ = inside.insert(x.id), &mut |_| {});
                }
            };
            walk(body(k), &mut look, &mut |_| {});
            out.extend(found.into_iter().filter(|id| !inside.contains(id)));
        }
    }
}
