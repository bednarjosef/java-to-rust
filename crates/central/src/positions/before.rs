//! Positions that can be the one before the first: `int j = i - 1; while (j >= 0 && a[j] > x) j--;`.
//! They hold -1, and so no `usize`; what is one more than they are can be one.

use super::*;

impl<'a> Find<'a> {
    pub fn before_first(&self) -> Vec<BTreeSet<Place>> {
        let mut groups: BTreeMap<Place, BTreeSet<Place>> = BTreeMap::new();
        for (p, group) in self.alike() {
            if self.flows.contains_key(&p) || self.is_there(&p) {
                groups.entry(group).or_default().insert(p);
            }
        }
        let indexes = self.indexes();
        let mut found: Vec<BTreeSet<Place>> = groups.into_values().collect();
        found.retain(|group| {
            group.iter().all(|p| self.can_move(p))
                && group.iter().any(|p| !self.known.natural.contains(p) && self.steps_below(p))
                // Where nothing counts, -1 says that there is none.
                && !group.iter().any(|p| self.starts_below(p) && !self.steps(p))
                && group.iter().any(|p| indexes.contains(p))
        });
        found
    }

    /// The places that something is found by.
    fn indexes(&self) -> HashSet<Place> {
        let mut out = HashSet::new();
        self.found_by(&mut |m, e| out.extend(place(m, e)));
        out
    }

    /// Calls `f` on each local, field and static that an index is worked out from.
    pub fn found_by(&self, f: &mut dyn FnMut(&MethodKey, &Expr)) {
        for (m, method) in &self.p.methods {
            let mut index = |e: &Expr| {
                let read = |e: &Expr| {
                    matches!(e.kind, ExprKind::Local(_) | ExprKind::Field { .. } | ExprKind::Static { .. })
                };
                walk_expr(
                    e,
                    &mut |e| {
                        if read(e) {
                            f(m, e)
                        }
                    },
                    &mut |_| {},
                );
            };
            let mut of = |e: &Expr| match &e.kind {
                ExprKind::Index { index: i, .. } => index(i),
                ExprKind::Op(name, args) => {
                    indexes_of(name).iter().filter_map(|i| args.get(*i)).for_each(&mut index);
                }
                _ => {}
            };
            walk(method.body.as_deref().unwrap_or_default(), &mut of, &mut |_| {});
        }
    }

    /// Whether every place where it is read or gets its value is known, and none takes it as it is.
    fn can_move(&self, p: &Place) -> bool {
        let there = match p {
            Place::Local(m, n) => {
                let Some(method) = self.p.methods.get(m) else { return false };
                let ty = method.params.iter().find(|p| p.name == *n).map(|p| &p.ty);
                ty.is_none_or(is_plain)
            }
            Place::Field(class, name) => self.always_set(class, name),
            Place::Static(class, name) => {
                self.p.statics.iter().any(|s| s.class == *class && s.name == *name && s.init.is_some())
            }
            _ => false,
        };
        there
            && self.free(p)
            && !self.wide.contains(p)
            && self.flows.get(p).is_some_and(|flows| {
                flows.iter().all(|f| match f {
                    Flow::Value(..) => true,
                    Flow::Update(_, e) => {
                        matches!(e.kind, ExprKind::Update { op: BinOp::Add | BinOp::Sub, .. })
                    }
                    _ => false,
                })
            })
    }

    /// Whether every constructor of the class gives the field its value: without one it would be 0.
    fn always_set(&self, class: &str, field: &str) -> bool {
        let plain = self.p.classes.get(class).is_some_and(|c| {
            c.kind == ClassKind::Class
                && c.fields.iter().any(|f| f.name == *field && !f.is_static && is_plain(&f.ty))
        });
        let alone = |c: &String| c == class || !self.p.supers(c).any(|s| s == class);
        let sets = |s: &Stmt| match &s.kind {
            StmtKind::Expr(Expr { kind: ExprKind::Assign { target, .. }, .. }) => {
                matches!(&target.kind, ExprKind::Field { obj, class: c, name }
                    if matches!(obj.kind, ExprKind::This) && c == class && name == field)
            }
            StmtKind::Construct { on: Type::Class(c, _), .. } => c == class,
            _ => false,
        };
        let constructors: Vec<&crate::ir::Method> = self
            .p
            .methods
            .iter()
            .filter(|(k, m)| k.0 == class && m.kind == MethodKind::Ctor)
            .map(|p| p.1)
            .collect();
        plain
            && self.p.classes.keys().all(alone)
            && !constructors.is_empty()
            && constructors.iter().all(|m| m.body.as_deref().unwrap_or_default().iter().any(sets))
    }

    /// How many of its values are a constant, or have one added.
    pub fn constants(&self, p: &Place) -> u32 {
        fn has(e: &Expr) -> bool {
            match &e.kind {
                ExprKind::Int(n) => *n != 0,
                ExprKind::Binary { op: BinOp::Add | BinOp::Sub, r, .. } => matches!(r.kind, ExprKind::Int(_)),
                ExprKind::Cond { t, e, .. } => has(t) || has(e),
                _ => false,
            }
        }
        let flows = self.flows.get(p).map_or(&[][..], |f| &f[..]);
        flows.iter().filter(|f| matches!(f, Flow::Value(_, e) if has(e))).count() as u32
    }

    fn starts_below(&self, p: &Place) -> bool {
        self.flows[p].iter().any(|f| matches!(f, Flow::Value(_, Expr { kind: ExprKind::Int(-1), .. })))
    }

    fn steps(&self, p: &Place) -> bool {
        self.flows[p].iter().any(|f| matches!(f, Flow::Update(..)))
    }

    /// Whether something puts it one down.
    fn steps_below(&self, p: &Place) -> bool {
        self.flows[p].iter().any(|f| match f {
            Flow::Value(_, e) => one_less(e),
            Flow::Update(_, e) => matches!(e.kind, ExprKind::Update { op: BinOp::Sub, .. }),
            _ => false,
        })
    }
}

/// `n - 1`, or -1.
fn one_less(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Int(-1) => true,
        ExprKind::Binary { op: BinOp::Sub, r, .. } => matches!(r.kind, ExprKind::Int(1)),
        ExprKind::Cond { t, e, .. } => one_less(t) || one_less(e),
        ExprKind::Cast(e) => one_less(e),
        _ => false,
    }
}
