//! What a pool holds at the end of a round of a loop, and nothing can reach any more. A pool never
//! takes back a single object: it cannot know who still refers to one. But where all that outlives
//! a round of the loop cannot hold a reference to objects of a kind, by its type, those that the
//! round made go together when it ends.

use super::*;
use crate::spread::{Set, Thing};

/// What can be reached from some values, by their types.
#[derive(Clone, Default)]
pub struct Reached {
    families: HashSet<usize>,
    nodes: HashSet<u32>,
    /// A function value, which can hold anything.
    unknown: bool,
}

impl Gen<'_> {
    /// The pools whose objects from one round of the loop nothing after the round can reach: the
    /// lines before the loop, and those at the end of each round.
    pub fn released(&mut self, header: &[&Expr], body: &[Stmt], update: &[Stmt]) -> (String, String) {
        let mut made: Vec<String> = Vec::new();
        let mut kinds: Vec<Ty> = Vec::new();
        for one in self.creations(body).list() {
            match one {
                Thing::Object(family) => made.push(self.names[&family].clone()),
                Thing::Container(node) => kinds.push(self.f.whole(node)),
            }
        }
        if made.is_empty() && kinds.is_empty() {
            return Default::default();
        }
        // What the round shares with what comes after it. The header counts: what it makes and what
        // it walks is there from round to round.
        let mut out = self.common.shared.get_or_init(|| self.reached_by_all()).clone();
        if out.unknown {
            return Default::default();
        }
        let header: Vec<Stmt> =
            header.iter().map(|e| Stmt { line: e.line, kind: StmtKind::Expr((*e).clone()) }).collect();
        let mut names: BTreeSet<&str> = BTreeSet::new();
        let mut this = false;
        for part in [&header[..], body, update] {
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
        for s in &header {
            if let StmtKind::Expr(e) = &s.kind {
                self.reach_types(self.f.of(e), &mut out);
            }
        }
        let outer: Vec<Ty> = names.iter().filter_map(|n| self.locals.get(*n)).map(|l| l.ty).collect();
        for t in outer {
            self.reach_types(t, &mut out);
        }
        if this && self.plan.family_of.contains_key(&self.this_class) {
            let i = self.family_index(&self.this_class.clone());
            self.reach_family(i, &mut out);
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
                after.push_str(&format!("world.{pool}.truncate(0);\n"));
            } else {
                let count = self.free_name(&format!("{pool}_before"));
                before.push_str(&format!("let {count} = world.{pool}.len();\n"));
                after.push_str(&format!("world.{pool}.truncate({count});\n"));
            }
        }
        (before, after)
    }

    /// The pooled families and containers that running the code can make objects of.
    fn creations(&self, body: &[Stmt]) -> Set<Thing> {
        let mut out = self.made_in(body);
        for k in crate::touches::direct_calls(self.p, body) {
            self.makes(&k).into_iter().for_each(|made| _ = out.join(made));
        }
        out
    }

    /// What the code makes itself.
    pub fn made_in(&self, body: &[Stmt]) -> Set<Thing> {
        let mut out = Set::default();
        walk(
            body,
            &mut |e| match &e.kind {
                ExprKind::New { .. } => {
                    if let Type::Class(c, _) = &e.ty
                        && !self.is_exception(c)
                        && self.pooled(c)
                    {
                        out.insert(Thing::Object(self.family_index(c)));
                    }
                }
                ExprKind::Op(..) | ExprKind::NewArray(_) | ExprKind::Items(_) => {
                    if let Some(t) = self.f.exprs[e.id as usize]
                        && self.pooled_node(t)
                    {
                        out.insert(Thing::Container(self.f.root(t.node)));
                    }
                }
                _ => {}
            },
            &mut |_| {},
        );
        out
    }

    /// What the statics lead to.
    fn reached_by_all(&self) -> Reached {
        let mut out = Reached::default();
        for s in &self.p.statics {
            self.reach_types(self.f.statics[&(s.class.clone(), s.name.clone())], &mut out);
        }
        out
    }

    fn reach_types(&self, t: Ty, out: &mut Reached) {
        if out.unknown || !out.nodes.insert(self.f.root(t.node)) {
            return;
        }
        let n = self.f.node(t);
        match &n.shape {
            Shape::Class(c) if self.plan.family_of.contains_key(c) => {
                self.reach_family(self.family_index(c), out);
            }
            Shape::Fn | Shape::Unknown | Shape::Class(_) => out.unknown = true,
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
        self.common.fields[i].iter().for_each(|t| self.reach_types(*t, out));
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
                let is_it = |one: Thing| match one {
                    Thing::Object(family) => self.names[&family] == ty,
                    Thing::Container(node) => self.container_ty(self.f.whole(node)) == ty,
                };
                sites[i] += usize::from(made.list().into_iter().any(is_it));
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
