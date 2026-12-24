//! What a pool holds at the end of a round of a loop, and nothing can reach any more. A pool never
//! takes back a single object: it cannot know who still refers to one. But where all that outlives
//! a round of the loop cannot hold a reference to objects of a kind, by its type, those that the
//! round made go together when it ends.

use super::*;

/// What can be reached from some values, by their types.
#[derive(Default)]
struct Reached {
    families: HashSet<usize>,
    nodes: HashSet<u32>,
    /// A function value, which can hold anything.
    unknown: bool,
}

impl Gen<'_> {
    /// The pools whose objects from one round of the loop nothing after the round can reach: the
    /// lines before the loop, and those at the end of each round.
    pub fn released(&mut self, body: &[Stmt], update: &[Stmt]) -> (String, String) {
        if self.pools.is_empty() && !self.plan.families.iter().any(|f| f.storage == Storage::Pooled) {
            return Default::default();
        }
        let mut made: Vec<String> = Vec::new();
        let mut kinds: Vec<Ty> = Vec::new();
        let found = self.creations(body);
        for (family, node) in &found {
            if let Some(i) = family {
                made.push(self.names[i].clone());
            }
            kinds.extend(node);
        }
        if made.is_empty() && kinds.is_empty() {
            return Default::default();
        }
        // What the round shares with what comes after it.
        let mut out = Reached::default();
        let mut names: BTreeSet<&str> = BTreeSet::new();
        let mut this = false;
        for part in [body, update] {
            walk(
                part,
                &mut |e| match &e.kind {
                    ExprKind::Local(n) => {
                        names.insert(n);
                    }
                    ExprKind::This => this = true,
                    _ => {}
                },
                &mut |_| {},
            );
        }
        let outer: Vec<Ty> = names.iter().filter_map(|n| self.locals.get(*n)).map(|l| l.ty).collect();
        for t in outer {
            self.reach_types(t, &mut out);
        }
        if this && self.plan.family_of.contains_key(&self.this_class) {
            let i = self.family_index(&self.this_class.clone());
            self.reach_family(i, &mut out);
        }
        for s in &self.p.statics {
            self.reach_types(self.f.statics[&(s.class.clone(), s.name.clone())], &mut out);
        }
        if out.unknown {
            return Default::default();
        }
        for t in kinds {
            made.push(self.container_ty(t));
        }
        made.sort();
        made.dedup();
        let mut kept: HashSet<String> =
            out.families.iter().filter_map(|i| self.names.get(i).cloned()).collect();
        let nodes: Vec<u32> = out.nodes.iter().copied().collect();
        for node in nodes {
            if self.d.has(&Repair::PoolNode(node)) {
                let t = self.f.whole(node);
                kept.insert(self.container_ty(t));
            }
        }
        let (mut before, mut after) = (String::new(), String::new());
        for ty in made.iter().filter(|t| !kept.contains(*t)) {
            let pool = self.pool(ty);
            self.world(2);
            if self.only_here(body, ty) {
                after.push_str(&format!("world.{pool}.clear();\n"));
            } else {
                let count = self.free_name(&format!("{pool}_before"));
                before.push_str(&format!("let {count} = world.{pool}.len();\n"));
                after.push_str(&format!("world.{pool}.truncate({count});\n"));
            }
        }
        (before, after)
    }

    /// The pooled families and containers that running the code can make objects of.
    fn creations(&self, body: &[Stmt]) -> Vec<(Option<usize>, Option<Ty>)> {
        let mut out = Vec::new();
        let mut seen: HashSet<MethodKey> = HashSet::new();
        let mut work: Vec<MethodKey> = Vec::new();
        self.creations_in(body, &mut out, &mut work);
        while let Some(k) = work.pop() {
            if seen.insert(k.clone())
                && let Some(m) = self.p.methods.get(&k)
            {
                self.creations_in(m.body.as_deref().unwrap_or_default(), &mut out, &mut work);
            }
        }
        out
    }

    fn creations_in(
        &self,
        body: &[Stmt],
        out: &mut Vec<(Option<usize>, Option<Ty>)>,
        work: &mut Vec<MethodKey>,
    ) {
        walk(
            body,
            &mut |e| match &e.kind {
                ExprKind::New { ctor, .. } => {
                    if let Type::Class(c, _) = &e.ty
                        && !self.is_exception(c)
                    {
                        work.push((c.clone(), ctor.clone()));
                        if self.pooled(c) {
                            out.push((Some(self.family_index(c)), None));
                        }
                    }
                }
                ExprKind::Call { class, method, direct, .. } => {
                    if *direct {
                        work.push((class.clone(), method.clone()));
                    } else {
                        let targets = self.p.targets(class, method);
                        work.extend(targets.into_iter().map(|(_, o)| (o, method.clone())));
                    }
                }
                ExprKind::Op(..) | ExprKind::NewArray(_) | ExprKind::Items(_) => {
                    if let Some(t) = self.f.exprs[e.id as usize]
                        && self.pooled_node(t)
                    {
                        out.push((None, Some(t)));
                    }
                }
                _ => {}
            },
            &mut |_| {},
        );
    }

    fn reach_types(&self, t: Ty, out: &mut Reached) {
        if !out.nodes.insert(self.f.root(t.node)) {
            return;
        }
        let n = self.f.node(t);
        match &n.shape {
            Shape::Class(c) if self.plan.family_of.contains_key(c) => {
                self.reach_family(self.family_index(c), out);
            }
            Shape::Fn => out.unknown = true,
            _ => {}
        }
        for a in &n.args {
            self.reach_types(*a, out);
        }
    }

    fn reach_family(&self, i: usize, out: &mut Reached) {
        if !out.families.insert(i) {
            return;
        }
        for c in &self.plan.families[i].classes {
            for x in &self.p.classes[c].fields {
                self.reach_types(self.f.fields[&(c.clone(), x.name.clone())], out);
            }
        }
    }

    /// Whether the loop with this body is in `main` and nothing outside of it makes anything for
    /// the pool: the pool is empty before each round.
    fn only_here(&mut self, body: &[Stmt], ty: &str) -> bool {
        if self.method != self.p.entry || self.function.is_some() {
            return false;
        }
        let entry = self.p.entry.clone();
        let called = self.p.methods.values().any(|m| {
            let mut found = false;
            walk(
                m.body.as_deref().unwrap_or_default(),
                &mut |e| {
                    found |= matches!(&e.kind, ExprKind::Call { class, method, .. }
                        if *class == entry.0 && *method == entry.1);
                },
                &mut |_| {},
            );
            found
        });
        if called {
            return false;
        }
        let whole = self.p.methods[&entry].body.as_deref().unwrap_or_default();
        let mut sites = [0, 0];
        for (i, code) in [whole, body].into_iter().enumerate() {
            // The first things that the code itself does towards an object of the pool.
            let mut steps: Vec<Stmt> = Vec::new();
            walk(
                code,
                &mut |e| {
                    if matches!(
                        e.kind,
                        ExprKind::New { .. }
                            | ExprKind::Call { .. }
                            | ExprKind::Op(..)
                            | ExprKind::NewArray(_)
                            | ExprKind::Items(_)
                    ) {
                        steps.push(Stmt { line: e.line, kind: StmtKind::Expr(e.clone()) });
                    }
                },
                &mut |_| {},
            );
            for s in steps {
                let made = self.creations(std::slice::from_ref(&s));
                sites[i] += usize::from(made.iter().any(|(family, node)| {
                    family.is_some_and(|f| self.names[&f] == ty)
                        || node.is_some_and(|t| self.container_ty(t) == ty)
                }));
            }
        }
        let statics = self.p.statics.iter().any(|s| {
            s.init.as_ref().is_some_and(|e| {
                let s = Stmt { line: e.line, kind: StmtKind::Expr(e.clone()) };
                !self.creations(std::slice::from_ref(&s)).is_empty()
            })
        });
        sites[0] == sites[1] && !statics
    }
}
