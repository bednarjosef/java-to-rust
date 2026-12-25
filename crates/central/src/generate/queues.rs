//! Queues that give the least element first: Rust's `BinaryHeap`, which gives the greatest.

use super::expr::*;
use super::*;

impl Gen<'_> {
    pub fn is_queue(&self, t: Ty) -> bool {
        self.f.node(t).made.contains(&Made::Heap)
    }

    /// The order that a queue is made with, which is that of all queues of its kind.
    pub fn made_queue(&mut self, id: ExprId, by: Option<&Expr>, t: Ty) {
        let elem = self.f.arg(t, 0);
        let copy = self.is_copy(elem);
        let v = |code: &str| Val {
            code: code.into(),
            prec: ATOM,
            mode: if copy { Mode::Own } else { Mode::Place },
            ty: elem,
            null: self.f.null(elem),
            boxed: false,
        };
        let (a, b) = (v("other.0"), v("self.0"));
        let null = Expr { id: 0, ty: Type::Null, line: self.line, kind: ExprKind::Null };
        let by = by.unwrap_or(&null);
        let ordered = !self.f.null(elem)
            && match self.f.shape(elem) {
                Shape::Prim(p) => !matches!(p, Type::F32 | Type::F64),
                Shape::Str => true,
                Shape::Class(c) => {
                    let family = self.family(c);
                    family.form == Form::Constants
                        || family.members.iter().any(|m| self.p.implementation(m, "compareTo/1").is_some())
                }
                _ => false,
            };
        let of = match self.f.shape(elem).clone() {
            Shape::Class(c) if !ordered && !self.f.null(elem) && !self.pooled(&c) => Some(c),
            _ => None,
        };
        if let Some(c) = of {
            // The objects get this order as their own.
            let of = |code: &str| Val {
                code: if copy { format!("*{code}") } else { code.into() },
                prec: if copy { UNARY } else { ATOM },
                mode: if copy { Mode::Own } else { Mode::Ref },
                ..a.clone()
            };
            let code = self.order(by, of("other"), of("self")).0;
            let family = self.family(&c).name.clone();
            let known = self.d.waiting.entry(family).or_default();
            if known.0.get(&id) != Some(&code) {
                known.0.insert(id, code);
                self.d.changed = true;
            }
            known.1 = known.0.values().any(|o| Some(o) != known.0.values().next());
        }
        let mut code = self.order(by, a.clone(), b.clone()).0;
        if ordered && code == self.compare_vals(a.clone(), b.clone()).0 {
            code = "Reverse".into();
        } else if ordered && code == self.compare_vals(b, a).0 {
            code = String::new();
        } else if mentions(&code, "world") {
            code = self.error("a queue in an order that looks at objects which several places share");
        }
        let root = self.f.root(t.node);
        let known = self.d.queues.entry(root).or_default();
        if known.get(&id) != Some(&code) {
            known.insert(id, code);
            self.d.changed = true;
        }
    }

    /// What the elements of a queue are wrapped in: `Reverse`, a type of the program that has an
    /// order, or nothing.
    pub fn queue_of(&mut self, t: Ty) -> String {
        let Some(orders) = self.d.queues.get(&self.f.root(t.node)) else { return "Reverse".into() };
        let mut orders = orders.values();
        let order = orders.next().cloned().unwrap_or_default();
        if orders.any(|o| *o != order) {
            return self.error("one variable for queues of different orders");
        }
        if order.is_empty() || order == "Reverse" {
            return order;
        }
        let elem = self.f.arg(t, 0);
        if let Shape::Class(c) = self.f.shape(elem).clone()
            && let Some((orders, false)) = self.d.waiting.get(&self.family(&c).name)
            && let Some(order) = orders.values().next().cloned()
        {
            let order = bare(&order);
            let i = self.family_index(&c);
            let name = self.names[&i].clone();
            self.put_impl(i, "order", format!("/// The one that a queue gives first is the greatest.\nimpl Ord for {name} {{\nfn cmp(&self, other: &{name}) -> Ordering {{\n{order}\n}}\n}}\n\nimpl PartialOrd for {name} {{\nfn partial_cmp(&self, other: &{name}) -> Option<Ordering> {{\nSome(self.cmp(other))\n}}\n}}\n"));
            return String::new();
        }
        let ty = self.ty(elem);
        let key = (ty, order);
        if let Some(name) = self.queued.get(&key) {
            return name.clone();
        }
        let short = match self.f.shape(elem) {
            Shape::Class(c) => self.type_name(&c.clone()),
            _ => String::new(),
        };
        let taken = |g: &Self, name: &str| {
            g.names.values().any(|n| n == name) || g.queued.values().any(|n| n == name)
        };
        let mut name = format!("Queued{short}");
        let mut i = 2;
        while taken(self, &name) {
            name = format!("Queued{short}{i}");
            i += 1;
        }
        self.queued.insert(key, name.clone());
        name
    }

    /// `x` as an element of the queue.
    pub fn queued(&mut self, t: Ty, x: &str) -> String {
        match self.queue_of(t).as_str() {
            "" => x.into(),
            wrap => format!("{wrap}({x})"),
        }
    }

    /// The elements of `items`, as those of the queue.
    pub fn all_queued(&mut self, t: Ty, items: &str) -> String {
        match self.queue_of(t).as_str() {
            "" => items.into(),
            wrap => format!("{items}.map({wrap})"),
        }
    }

    /// The parameter `p` of a function that looks at the queue's elements.
    pub fn queued_name(&mut self, t: Ty, p: &str) -> String {
        match (self.queue_of(t).as_str(), p.strip_prefix('&')) {
            ("", _) => p.into(),
            (wrap, Some(p)) => format!("&{wrap}({p})"),
            (wrap, None) => format!("{wrap}({p})"),
        }
    }

    /// `.iter()` of a queue, which gives loans of what was put into it.
    pub fn queue_iter(&mut self, t: Ty, base: &str) -> String {
        match self.queue_of(t).as_str() {
            "" => format!("{base}.iter()"),
            _ => format!("{base}.iter().map(|it| &it.0)"),
        }
    }

    /// The types that the elements of queues are wrapped in, with their orders.
    pub fn queue_types(&self) -> String {
        let mut out = String::new();
        for ((ty, order), name) in &self.queued {
            let order = bare(order);
            out.push_str(&format!(
                "/// What waits in a queue. The greatest is the one that comes out first.\nstruct {name}({ty});\n\n\
                 impl Ord for {name} {{\nfn cmp(&self, other: &{name}) -> Ordering {{\n{order}\n}}\n}}\n\n\
                 impl PartialOrd for {name} {{\nfn partial_cmp(&self, other: &{name}) -> Option<Ordering> {{\nSome(self.cmp(other))\n}}\n}}\n\n\
                 impl PartialEq for {name} {{\nfn eq(&self, other: &{name}) -> bool {{\nself.cmp(other).is_eq()\n}}\n}}\n\n\
                 impl Eq for {name} {{}}\n\n"
            ));
        }
        out
    }
}

/// The option or the iterator of loans as one of copies.
pub fn copied(loans: &str) -> String {
    match loans.strip_suffix(".map(|it| &it.0)") {
        Some(queued) => format!("{queued}.map(|it| it.0)"),
        None => format!("{loans}.copied()"),
    }
}

/// What the option holds, where the program is sure that it holds something.
pub fn unwrapped(option: &str) -> String {
    if let Some(place) = option.strip_suffix(".copied()").and_then(looked_up) {
        return place;
    }
    match option.strip_suffix(".map(|it| it.0)") {
        Some(queued) => format!("{queued}.unwrap().0"),
        None => format!("{option}.unwrap()"),
    }
}

/// `map[k]` for `map.get(k)`, which has to find something.
pub fn looked_up(option: &str) -> Option<String> {
    let (base, key) = option.strip_suffix(')')?.split_once(".get(")?;
    let plain = !key.contains(['(', ')']) && base.chars().all(|c| c.is_alphanumeric() || "_.[]".contains(c));
    plain.then(|| format!("{base}[{key}]"))
}

/// The code of a block without its braces.
fn bare(code: &str) -> &str {
    code.strip_prefix("{ ").and_then(|c| c.strip_suffix(" }")).unwrap_or(code)
}
