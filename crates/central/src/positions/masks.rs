//! `int mask = cells.length - 1; int at = hash & mask;`: where a size is a power of two, one less than
//! it cuts any number down to a position. No size is 0 there, or nothing would have a place at all.

use super::*;

impl Find<'_> {
    /// Notes each `size - 1` that becomes the value of something that is a mask wherever it is read.
    pub fn find_masks(&mut self) {
        let (mut cuts, mut others) = (HashSet::new(), HashSet::new());
        self.each_expr(&mut |_, e| {
            if let ExprKind::Binary { op: BinOp::And, l, r } = &e.kind {
                cuts.extend([l, r].map(|x| uncast(x).id));
            }
        });
        let mut masks: BTreeSet<Place> = BTreeSet::new();
        self.each_expr(&mut |m, e| {
            let written = match &e.kind {
                ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } => Some(target.id),
                _ => None,
            };
            cuts.extend(written);
            if let Some(p) = place(m, e) {
                if cuts.contains(&e.id) {
                    masks.insert(p)
                } else {
                    others.insert(p)
                };
            }
        });
        for p in masks.into_iter().filter(|p| !others.contains(p)) {
            let one_less = |f: &Flow| match f {
                Flow::Value(_, e)
                    if matches!(&e.kind, ExprKind::Binary { op: BinOp::Sub, r, .. }
                    if matches!(r.kind, ExprKind::Int(1))) =>
                {
                    Some(e.id)
                }
                _ => None,
            };
            let all: Option<Vec<ExprId>> = self.flows.get(&p).and_then(|f| f.iter().map(one_less).collect());
            self.masks.extend(all.into_iter().flatten());
        }
    }

    /// Calls `f` on every expression of the program, those around others first.
    pub fn each_expr(&self, f: &mut dyn FnMut(&MethodKey, &Expr)) {
        let nowhere = MethodKey::default();
        for (m, method) in &self.p.methods {
            walk(method.body.as_deref().unwrap_or_default(), &mut |e| f(m, e), &mut |_| {});
        }
        let given = self.p.classes.values().flat_map(|c| &c.constants).flat_map(|k| &k.args);
        for e in self.p.statics.iter().filter_map(|s| s.init.as_ref()).chain(given) {
            walk_expr(e, &mut |e| f(&nowhere, e), &mut |_| {});
        }
    }
}

fn uncast(e: &Expr) -> &Expr {
    match &e.kind {
        ExprKind::Cast(inner) if whole(&e.ty) && whole(&inner.ty) => uncast(inner),
        _ => e,
    }
}
