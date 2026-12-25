//! How long what a method lends lasts: as long as what it was found in. Where the head of a function
//! does not say that by itself, the loans get a name: `fn longer<'a>(a: &'a str, b: &'a str) -> &'a str`.

use super::*;
use crate::ir::Pat;
use std::cell::RefCell;
use std::collections::BTreeSet;

/// Where something that a method gives can come from.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Source {
    This,
    Param(usize),
    World,
}

type Sources = BTreeSet<Source>;

impl Gen<'_> {
    /// Names the loans of `list`, the parameters as the head shows them, that the result of the
    /// methods can come from: gives what stands before the parameters, and the result.
    pub fn lasting(&self, keys: &[MethodKey], list: &mut [String], result: String) -> (&'static str, String) {
        let elided = |t: &str| named(t) != t;
        if !self.lends(&keys[0]) || !elided(&result) {
            return ("", result);
        }
        let instance = self.p.methods[&keys[0]].kind == MethodKind::Instance;
        let mut from = Sources::new();
        for key in keys {
            from.extend(self.sources(key, &mut Vec::new()));
        }
        let first = usize::from(instance);
        let params = self.p.methods[&keys[0]].params.len();
        let loans: Vec<usize> = (0..list.len()).filter(|i| elided(&list[*i])).collect();
        let place = |s: &Source| match s {
            Source::This => 0,
            Source::Param(i) => first + i,
            Source::World => first + params,
        };
        let mut wanted: Vec<usize> = from.iter().map(place).filter(|i| loans.contains(i)).collect();
        let known = if instance && loans.contains(&0) {
            Some(0)
        } else {
            // One that says `'static` counts, too.
            loans.first().copied().filter(|_| list.iter().filter(|p| p.contains('&')).count() == 1)
        };
        if wanted.is_empty() && known.is_none() {
            wanted = loans;
        }
        if wanted.is_empty() || known.is_some_and(|k| wanted == [k]) {
            return ("", result);
        }
        for i in wanted {
            list[i] = named(&list[i]);
        }
        ("<'a>", named(&result))
    }

    /// Where what the method gives comes from. `within`: the methods that ask.
    fn sources(&self, key: &MethodKey, within: &mut Vec<MethodKey>) -> Sources {
        let mut out = Sources::new();
        let Some(body) = self.p.methods[key].body.as_deref() else { return out };
        if within.contains(key) || within.len() > 12 {
            return out;
        }
        within.push(key.clone());
        let values: RefCell<HashMap<&str, Vec<&Expr>>> = RefCell::new(HashMap::new());
        let given = |name, e| values.borrow_mut().entry(name).or_default().push(e);
        let mut returned = Vec::new();
        walk(
            body,
            &mut |e| match &e.kind {
                ExprKind::Assign { target, value } => {
                    if let ExprKind::Local(n) = &target.kind {
                        given(n, value);
                    }
                }
                ExprKind::Match { subject, arms } => {
                    for bound in arms.iter().flat_map(|a| &a.pats).flat_map(binds) {
                        given(bound, subject);
                    }
                }
                _ => {}
            },
            &mut |s| match &s.kind {
                StmtKind::Let { name, init: Some(init), .. } => given(name, init),
                StmtKind::Each { name, over, .. } => given(name, over),
                StmtKind::Return(Some(e)) => returned.push(e),
                _ => {}
            },
        );
        let values = values.into_inner();
        let mut seen = HashSet::new();
        while let Some(e) = returned.pop() {
            self.trace(key, e, within, &mut out, &mut |n: &str| {
                if seen.insert(n.to_string()) {
                    returned.extend(values.get(n).into_iter().flatten().copied());
                }
            });
        }
        within.pop();
        out
    }

    fn trace<'e>(
        &self,
        key: &MethodKey,
        e: &'e Expr,
        within: &mut Vec<MethodKey>,
        out: &mut Sources,
        local: &mut dyn FnMut(&'e str),
    ) {
        let method = &self.p.methods[key];
        let group = self.group_of(key);
        let mut world = |out: &mut Sources| {
            out.insert(Source::World);
        };
        match &e.kind {
            ExprKind::Local(n) => {
                if let Some(i) = method.params.iter().position(|p| p.name == *n) {
                    let ty = self.f.locals[&(key.clone(), n.clone())];
                    if self.pooled_type(ty) && !self.lent_param(key, &group, i) {
                        world(out);
                    } else {
                        out.insert(Source::Param(i));
                    }
                }
                local(n);
            }
            ExprKind::This => {
                let place = self.pooled(&key.0) && !self.by_loan(&key.0, &group, None);
                out.insert(if place { Source::World } else { Source::This });
            }
            _ if self.pooled_type(self.f.of(e)) => world(out),
            ExprKind::Field { obj: e, .. } | ExprKind::Index { array: e, .. } | ExprKind::Cast(e) => {
                self.trace(key, e, within, out, local);
            }
            ExprKind::Static { class, name } => {
                if !self.constant(class, name).is_some() {
                    world(out);
                }
            }
            ExprKind::Cond { t, e, .. } => {
                self.trace(key, t, within, out, local);
                self.trace(key, e, within, out, local);
            }
            ExprKind::Match { arms, .. } => {
                for s in arms.iter().flat_map(|a| &a.body) {
                    walk(std::slice::from_ref(s), &mut |_| {}, &mut |s| {
                        if let StmtKind::Yield(e) = &s.kind {
                            self.trace(key, e, within, out, local);
                        }
                    });
                }
            }
            ExprKind::Op(op, args) => {
                // Nothing comes of a key but that something is found by it.
                let keyed = op.starts_with("map.");
                let given = args.iter().enumerate().filter(|(i, _)| !keyed || *i != 1).map(|(_, a)| a);
                for a in given.filter(|a| !self.is_copy(self.f.of(a))) {
                    self.trace(key, a, within, out, local);
                }
            }
            ExprKind::Call { class, method, recv, args, direct, .. } => {
                let targets = if *direct {
                    vec![(class.clone(), method.clone())]
                } else {
                    let found = self.p.targets(class, method);
                    found.into_iter().map(|t| (t.1, method.clone())).collect()
                };
                let mut inner = Sources::new();
                for t in targets.iter().filter(|t| self.p.methods.contains_key(*t) && self.lends(t)) {
                    inner.extend(self.sources(t, within));
                }
                for s in inner {
                    match s {
                        Source::World => world(out),
                        Source::This => {
                            if let Some(recv) = recv {
                                self.trace(key, recv, within, out, local);
                            }
                        }
                        Source::Param(i) => {
                            if let Some(a) = args.get(i) {
                                self.trace(key, a, within, out, local);
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }

    /// Whether values of the type are places in a pool.
    fn pooled_type(&self, t: Ty) -> bool {
        matches!(self.f.shape(t), Shape::Class(c) if self.pooled(c)) || self.pooled_node(t)
    }
}

/// The type with a name for its loans.
fn named(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 6);
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('&') {
        out.push_str(before);
        out.push('&');
        // What a function is given lasts as long as its call.
        let given = out.rfind("Fn(").is_some_and(|i| !out[i..].contains(')'));
        if !after.starts_with('\'') && !given {
            out.push_str("'a ");
        }
        rest = after;
    }
    out + rest
}

fn binds(p: &Pat) -> Vec<&str> {
    match p {
        Pat::Type { bind, .. } => bind.iter().map(String::as_str).collect(),
        Pat::Record { subs, .. } => subs.iter().flat_map(binds).collect(),
        _ => Vec::new(),
    }
}
