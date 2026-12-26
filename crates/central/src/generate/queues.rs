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
                Shape::Entry => self.partly_ordered(elem) == Some(true),
                Shape::Class(c) => {
                    let family = self.family(c);
                    family.form == Form::Constants
                        || family.storage != Storage::Pooled
                            && family
                                .members
                                .iter()
                                .any(|m| self.p.implementation(m, "compareTo/1").is_some())
                }
                Shape::Entry => self.partly_ordered(elem) == Some(true),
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
        self.queues_order = true;
        let mut code = self.order(by, a.clone(), b.clone()).0;
        self.queues_order = false;
        if looks_beside(by) {
            code = self.error("a queue in an order that looks at what changes while the elements wait");
        }
        let mut keys = Vec::new();
        if ordered && code == self.compare_vals(a.clone(), b.clone()).0 {
            code = "Reverse".into();
        } else if ordered && code == self.compare_vals(b, a).0 {
            code = String::new();
        } else if mentions(&code, "world") {
            (code, keys) = self.order_by_keys(&code, elem);
            if mentions(&code, "world") {
                code = self.error("a queue in an order that looks at objects which several places share");
            }
        }
        let code = QueueOrder { code, keys };
        let root = self.f.root(t.node);
        let known = self.d.queues.entry(root).or_default();
        if known.get(&id) != Some(&code) {
            known.insert(id, code);
            self.d.changed = true;
        }
    }

    /// The order by fields of objects in a pool, which come along with the elements. That is the
    /// same as long as the objects keep what they were made with.
    fn order_by_keys(&mut self, code: &str, elem: Ty) -> (String, Vec<(String, String)>) {
        let mut code = code.to_string();
        let mut keys = Vec::new();
        let Shape::Class(c) = self.f.shape(elem).clone() else { return (code, keys) };
        if self.f.null(elem) || !self.pooled(&c) {
            return (code, keys);
        }
        for class in super::items::lineage(self.p, &c) {
            for field in &self.p.classes[&class].fields {
                let path = |of: &str| -> Option<(String, String)> {
                    // `world.edges[other.0.0].weight`
                    let (at, _) = code.match_indices(&format!("[{of}.0.0]")).next()?;
                    let pool =
                        code[..at].rsplit(|c: char| !(c.is_alphanumeric() || "._".contains(c))).next()?;
                    Some((pool.to_string(), format!("{pool}[{of}.0.0]")))
                };
                let Some((pool, _)) = path("other").or_else(|| path("self")) else { return (code, keys) };
                let name = self.field_name(&class, &field.name);
                let ends =
                    |rest: &str| !rest.starts_with(|c: char| c.is_alphanumeric() || c == '_' || c == '(');
                let mut out = String::new();
                let mut rest = &code[..];
                let i = keys.len() + 1;
                let of = |x: &str| format!("{pool}[{x}.0.0].{name}");
                while let Some((at, x)) =
                    ["other", "self"].iter().filter_map(|x| Some((rest.find(&of(x))?, *x))).min()
                {
                    let (before, after) = (&rest[..at], &rest[at + of(x).len()..]);
                    out.push_str(before);
                    out.push_str(&if ends(after) { format!("{x}.{i}") } else { of(x) });
                    rest = after;
                }
                out.push_str(rest);
                if out == code || !self.keeps(&class, &field.name) {
                    continue;
                }
                code = out;
                let (t, null) = self.repr_of_field(&class, &field.name);
                let ty = self.ty_with(t, null);
                let copy = if self.is_copy(t) { "" } else { ".clone()" };
                keys.push((format!("{pool}[it.0].{name}{copy}"), ty));
            }
        }
        (code, keys)
    }

    /// Whether objects keep what a field of theirs got when they were made.
    fn keeps(&self, class: &str, field: &str) -> bool {
        self.p.methods.iter().all(|((owner, _), m)| {
            let own = m.kind == MethodKind::Ctor && owner == class;
            let mut kept = true;
            walk(
                m.body.as_deref().unwrap_or_default(),
                &mut |e| {
                    if let ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } = &e.kind
                        && let ExprKind::Field { obj, name, .. } = &target.kind
                    {
                        kept &= name != field || own && matches!(obj.kind, ExprKind::This);
                    }
                },
                &mut |_| {},
            );
            kept
        })
    }

    /// What comes along with the elements of a queue.
    fn queue_keys(&self, t: Ty) -> Vec<String> {
        let orders = self.d.queues.get(&self.f.root(t.node));
        let order = orders.and_then(|o| o.values().next());
        order.map(|o| o.keys.iter().map(|k| k.0.clone()).collect()).unwrap_or_default()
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
        if order.code.is_empty() || order.code == "Reverse" {
            return order.code;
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
        let keys = self.queue_keys(t);
        let wrap = self.queue_of(t);
        if keys.is_empty() {
            return if wrap.is_empty() { x.into() } else { format!("{wrap}({x})") };
        }
        self.world(1);
        let plain = x.chars().all(|c| c.is_alphanumeric() || c == '_');
        let name = if plain { x.to_string() } else { self.free_name("item") };
        let keys: Vec<String> = keys.iter().map(|k| k.replace("[it.0]", &format!("[{name}.0]"))).collect();
        let made = format!("{wrap}({name}, {})", keys.join(", "));
        match plain {
            true => made,
            false if self.top => {
                self.pre.push_str(&format!("let {name} = {x};\n"));
                made
            }
            false => format!("{{\nlet {name} = {x};\n{made}\n}}"),
        }
    }

    /// The elements of `items`, as those of the queue.
    pub fn all_queued(&mut self, t: Ty, items: &str) -> String {
        match self.queue_of(t).as_str() {
            "" => items.into(),
            wrap => match self.queue_keys(t) {
                keys if keys.is_empty() => format!("{items}.map({wrap})"),
                keys => {
                    self.world(1);
                    format!("{items}.map(|it| {wrap}(it, {}))", keys.join(", "))
                }
            },
        }
    }

    /// The parameter `p` of a function that looks at the queue's elements.
    pub fn queued_name(&mut self, t: Ty, p: &str) -> String {
        let more = if self.queue_keys(t).is_empty() { "" } else { ", .." };
        match (self.queue_of(t).as_str(), p.strip_prefix('&')) {
            ("", _) => p.into(),
            (wrap, Some(p)) => format!("&{wrap}({p}{more})"),
            (wrap, None) => format!("{wrap}({p}{more})"),
        }
    }

    /// Takes the first element out of the queue that the test finds: the statements, and the name of
    /// what says whether there was one.
    pub fn leave_queue(&mut self, t: Ty, queue: &str, test: &str) -> (String, String) {
        let gone = self.free_name("gone");
        let (p, test) = test.strip_prefix('|').and_then(|t| t.split_once("| ")).unwrap_or(("it", "false"));
        let p = self.queued_name(t, p);
        let code = format!(
            "let mut {gone} = false;\n{queue}.retain(|{p}| {gone} || {{ {gone} = {test}; !{gone} }});"
        );
        (code, gone)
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
            let mut ty = ty.clone();
            order.keys.iter().for_each(|k| ty.push_str(&format!(", {}", k.1)));
            let order = bare(&order.code);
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

/// Whether the order looks at something that is not in the two elements.
fn looks_beside(by: &Expr) -> bool {
    let own = std::cell::RefCell::new(HashSet::new());
    let beside = std::cell::Cell::new(false);
    walk_expr(
        by,
        &mut |e| match &e.kind {
            ExprKind::Lambda { params, .. } => own.borrow_mut().extend(params.iter().map(|p| p.name.clone())),
            ExprKind::Local(n) if !own.borrow().contains(n) => beside.set(true),
            ExprKind::This => beside.set(true),
            _ => {}
        },
        &mut |s| {
            if let StmtKind::Let { name, .. } | StmtKind::Each { name, .. } = &s.kind {
                own.borrow_mut().insert(name.clone());
            }
        },
    );
    beside.get()
}

/// The option or the iterator of loans as one of copies.
pub fn copied(loans: &str) -> String {
    match loans.strip_suffix(".map(|it| &it.0)") {
        Some(queued) => format!("{queued}.map(|it| it.0)"),
        None => format!("{loans}.copied()"),
    }
}

/// A list of its own from the loan of one.
pub fn to_vec(lent: &str) -> String {
    // One that a map may not have.
    let whole = lent.strip_prefix('(').and_then(|l| l.strip_suffix(')')).unwrap_or(lent);
    match whole.strip_suffix(".map(Vec::as_slice).unwrap_or(&Vec::new())") {
        Some(found) => format!("{found}.cloned().unwrap_or_default()"),
        None => format!("{lent}.to_vec()"),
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
    let mut open = 0;
    let closed = key.chars().all(|c| {
        open += i32::from(c == '(') - i32::from(c == ')');
        open >= 0
    });
    let plain = closed && open == 0 && base.chars().all(|c| c.is_alphanumeric() || "_.[]".contains(c));
    plain.then(|| format!("{base}[{key}]"))
}

/// The code of a block without its braces.
fn bare(code: &str) -> &str {
    code.strip_prefix("{ ").and_then(|c| c.strip_suffix(" }")).unwrap_or(code)
}
