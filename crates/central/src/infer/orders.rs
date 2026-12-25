//! What can tell in which order a hash table holds its elements, and what gives the same whatever
//! that order is. A table that only leads to another one is in order only if the other one is.

use super::*;

impl Infer<'_> {
    /// The containers whose elements the operation `e` takes in a way that gives the same in any
    /// order, unless what it makes shows its own.
    pub fn leave_order<'e>(&mut self, e: &Expr, name: &str, args: &'e [Expr]) -> Vec<&'e Expr> {
        let mut from = Vec::new();
        let takes = match name {
            "stream.sorted" | "stream.min" | "stream.max" => {
                matches!(&args[0].ty, Type::Stream(t) if one_of_a_kind(t))
            }
            "stream.count" => true,
            "stream.sum" => e.ty.is_int(),
            "stream.any" | "stream.all" | "stream.none" => {
                matches!(&args[1].kind, ExprKind::Lambda { body, .. } if matches!(&body[..],
                    [Stmt { kind: StmtKind::Return(Some(test)), .. }] if self.quiet(test, &[])))
            }
            "stream.collect" => {
                matches!(&e.ty, Type::Set(t) if one_of_a_kind(t))
                    && matches!(&args[1].kind, ExprKind::Op(into, given) if into == "into.set" && given.is_empty())
            }
            _ => false,
        };
        if takes {
            self.sources(&args[0], &mut from);
        }
        from
    }

    fn sources<'e>(&mut self, e: &'e Expr, from: &mut Vec<&'e Expr>) {
        let ExprKind::Op(name, args) = &e.kind else { return };
        match name.as_str() {
            "stream" => {
                self.any_order.insert(e.id);
                from.push(&args[0]);
            }
            "stream.there" => self.sources(&args[0], from),
            "stream.filter" | "stream.map" | "stream.flat_map" => {
                if let ExprKind::Lambda { body, .. } = &args[1].kind
                    && let [Stmt { kind: StmtKind::Return(Some(value)), .. }] = &body[..]
                    && self.quiet(value, &[])
                {
                    self.sources(&args[0], from);
                    if name == "stream.flat_map" {
                        self.sources(value, from);
                    }
                }
            }
            _ => {}
        }
    }

    /// The elements of `made` are in an order that comes from the order of `from`.
    pub fn order_follows(&mut self, from: &Expr, made: Ty) {
        let t = self.f.of(from);
        self.follows.push((t, made));
        if let ExprKind::Op(name, args) = &from.kind
            && views(name)
        {
            self.order_follows(&args[0], made);
        }
    }

    /// The containers whose order a loop with this body gives, if nothing else that it does depends
    /// on the order in which the elements come.
    pub fn order_free<'b>(&mut self, body: &'b [Stmt]) -> Option<Vec<&'b str>> {
        let mut own: HashSet<&str> = HashSet::new();
        walk(body, &mut |_| {}, &mut |s| {
            if let StmtKind::Let { name, .. } | StmtKind::Each { name, .. } = &s.kind {
                own.insert(name);
            }
        });
        let mut into: Vec<(&str, &Type)> = Vec::new();
        let mut parts = Vec::new();
        if !gather(body, &own, &mut into, &mut parts) || !parts.iter().all(|e| self.quiet(e, &into)) {
            return None;
        }
        Some(into.iter().filter(|(_, t)| !t.is_prim()).map(|(n, _)| *n).collect())
    }

    /// Whether working `e` out does nothing but give its value, and does not depend on what a loop
    /// gathers in the locals `into`.
    fn quiet(&mut self, e: &Expr, into: &[(&str, &Type)]) -> bool {
        if pure(e) && into.is_empty() {
            return true;
        }
        let mut fine = true;
        walk_expr(
            e,
            &mut |x| {
                fine &= match &x.kind {
                    ExprKind::Assign { .. } | ExprKind::Update { .. } => false,
                    ExprKind::Local(n) => !into.iter().any(|(i, _)| i == n),
                    _ => true,
                }
            },
            &mut |_| {},
        );
        if !fine || pure(e) {
            return fine;
        }
        let p = self.p;
        let deeds = self.touches.get_or_insert_with(|| Touches::find(p));
        deeds.quiet(p, e, &into.iter().map(|(_, t)| *t).filter(|t| !t.is_prim()).collect::<Vec<_>>())
    }
}

/// Takes the body of a loop apart: into the locals from outside of it that only gather something in
/// a way that gives the same in any order, and all other expressions.
fn gather<'b>(
    body: &'b [Stmt],
    own: &HashSet<&str>,
    into: &mut Vec<(&'b str, &'b Type)>,
    parts: &mut Vec<&'b Expr>,
) -> bool {
    body.iter().all(|s| match &s.kind {
        StmtKind::Let { init, .. } => {
            parts.extend(init);
            true
        }
        StmtKind::Expr(e) => gathers(e, own, into, parts),
        StmtKind::If { c, t, e } => {
            parts.push(c);
            gather(t, own, into, parts) && gather(e, own, into, parts)
        }
        StmtKind::Each { over, body, .. } => {
            parts.push(over);
            gather(body, own, into, parts)
        }
        StmtKind::Loop { cond, update, body, .. } => {
            parts.extend(cond);
            gather(body, own, into, parts) && gather(update, own, into, parts)
        }
        StmtKind::Block(body) => gather(body, own, into, parts),
        StmtKind::Continue(None) => true,
        _ => false,
    })
}

fn gathers<'b>(
    e: &'b Expr,
    own: &HashSet<&str>,
    into: &mut Vec<(&'b str, &'b Type)>,
    parts: &mut Vec<&'b Expr>,
) -> bool {
    let whole = |t: &Type| matches!(t, Type::I32 | Type::I64);
    match &e.kind {
        ExprKind::Update { target, op, value, at, .. } => {
            parts.push(value);
            match &target.kind {
                ExprKind::Local(n) if own.contains(n.as_str()) => target.ty.is_prim(),
                ExprKind::Local(n) if at.is_int() && matches!(op, BinOp::Add | BinOp::Sub) => {
                    into.push((n, &target.ty));
                    true
                }
                _ => false,
            }
        }
        ExprKind::Assign { target, value } => {
            parts.push(value);
            matches!(&target.kind, ExprKind::Local(n) if own.contains(n.as_str()) && target.ty.is_prim())
        }
        ExprKind::Op(name, args) => match (name.as_str(), &args[..]) {
            ("set.add", [set, x]) if one_of_a_kind(&x.ty) => {
                parts.push(x);
                matches!(&set.kind, ExprKind::Local(n) if { into.push((n, &set.ty)); !own.contains(n.as_str()) })
            }
            // One more for a key.
            ("map.put", [map, k, more]) if one_of_a_kind(&k.ty) && whole(&more.ty) => {
                if let ExprKind::Local(m) = &map.kind
                    && !own.contains(m.as_str())
                    && let ExprKind::Binary { op: BinOp::Add | BinOp::Sub, l, r } = &more.kind
                    && let ExprKind::Op(get, had) = &l.kind
                    && get == "map.get_or"
                    && matches!(&had[0].kind, ExprKind::Local(n) if n == m)
                    && pure(k)
                    && crate::tidy::alike(k, &had[1])
                {
                    into.push((m, &map.ty));
                    parts.extend([k, &had[2], r]);
                    return true;
                }
                false
            }
            _ => false,
        },
        _ => false,
    }
}

/// Whether two values of the type that are equal are the same in every way.
fn one_of_a_kind(t: &Type) -> bool {
    match t {
        Type::I32 | Type::I64 | Type::Bool | Type::Char | Type::Str => true,
        Type::Tuple(parts) => parts.iter().all(one_of_a_kind),
        _ => false,
    }
}

/// Whether the operation gives the elements of its first argument in their order.
pub fn views(name: &str) -> bool {
    matches!(
        name,
        "map.keys"
            | "map.values"
            | "map.entries"
            | "stream"
            | "list.view"
            | "map.head"
            | "map.tail"
            | "map.range"
            | "iter"
    )
}
