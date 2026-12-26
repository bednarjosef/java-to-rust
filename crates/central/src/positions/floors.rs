//! `int right = a.length - 1; while (left < right) ..`: of an empty array it is -1, but nobody can tell
//! that from 0, since nothing from zero on is less than either.

use super::*;

impl Find<'_> {
    /// The locals that would never be negative if some differences ended at zero, and those: all that
    /// the program asks of such a local, where it could be negative, is whether something that is not
    /// is less than it.
    pub fn floors(&self) -> Vec<(Place, Vec<ExprId>)> {
        let differs = |p: &Place, f: &Flow| match f {
            Flow::Value(m, e) if !self.natural(m, e, true) => match &e.kind {
                ExprKind::Binary { op: BinOp::Sub, l, r }
                    if self.natural(m, l, true) && self.natural(m, r, true) =>
                {
                    Some(Some(e.id))
                }
                _ => None,
            },
            Flow::Value(..) => Some(None),
            Flow::Update(m, e) => self.stays_above(m, e, p).then_some(None),
            _ => None,
        };
        let mut found: BTreeMap<&Place, Vec<ExprId>> = BTreeMap::new();
        for (p, flows) in &self.flows {
            if matches!(p, Place::Local(..)) && !self.known.natural.contains(p) && self.free(p) {
                let differences: Option<Vec<Option<ExprId>>> = flows.iter().map(|f| differs(p, f)).collect();
                if let Some(differences) = differences {
                    found.insert(p, differences.into_iter().flatten().collect());
                }
            }
        }
        // Where it does not matter, and what is read elsewhere.
        let (mut same, mut others) = (HashSet::new(), HashSet::new());
        self.each_expr(&mut |m, e| match &e.kind {
            ExprKind::Assign { target, .. } => _ = same.insert(target.id),
            ExprKind::Binary { op: BinOp::Lt | BinOp::Ge, l, r } if self.natural(m, l, true) => {
                same.insert(r.id);
            }
            ExprKind::Binary { op: BinOp::Gt | BinOp::Le, l, r } if self.natural(m, r, true) => {
                same.insert(l.id);
            }
            ExprKind::Local(_)
                if let Some(p) = place(m, e)
                    && found.contains_key(&p)
                    && !same.contains(&e.id)
                    && !self.natural(m, e, true) =>
            {
                others.insert(p);
            }
            _ => {}
        });
        let alone = |(p, all): (&Place, Vec<ExprId>)| {
            (!all.is_empty() && !others.contains(p)).then(|| (p.clone(), all))
        };
        found.into_iter().filter_map(alone).collect()
    }

    /// Whether the tests on the way to a step say that the local is not negative before and after it.
    fn stays_above(&self, m: &MethodKey, e: &Expr, p: &Place) -> bool {
        let ExprKind::Update { target, op, value, .. } = &e.kind else { return false };
        debug_assert_eq!(place(m, target).as_ref(), Some(p));
        let Some(env) = self.envs.get(&e.id) else { return false };
        let line = match op {
            BinOp::Add => Line::of(target),
            BinOp::Sub => Line::of_op(*op, target, value),
            _ => None,
        };
        self.natural(m, value, true) && line.is_some_and(|line| self.proves(m, line, env, 2))
    }
}
