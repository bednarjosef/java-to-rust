//! Which places are a `usize`: the choice with the fewest conversions.
//!
//! Each place is a vertex, and so is each sum of several parts. An edge joins two that have to be
//! the same where no conversion is to stand between them. What Rust itself says the type of is one
//! of the two ends: the length of something is a `usize`, what the program works out in 32 bits is
//! an `i32`. The cheapest cut between the two ends is the choice.

use super::*;

/// What a number is.
#[derive(Clone, Copy)]
enum Kind {
    Size,
    Int,
    /// A literal, or something that takes a conversion whichever it becomes.
    Either,
    /// What the cut says of the vertex.
    Open(usize),
}

/// What a conversion costs. The other one costs a little more, so that of two choices with as many
/// conversions the one with the `usize` is taken.
const TO_INT: u32 = 64;
const TO_SIZE: u32 = 72;

/// The two ends.
const SIZE: usize = 0;
const INT: usize = 1;

struct Cut {
    /// Where each goes, and how much more it takes. Each is next to the one the other way.
    edges: Vec<(usize, u32)>,
    out: Vec<Vec<usize>>,
}

impl Cut {
    fn vertex(&mut self) -> usize {
        self.out.push(Vec::new());
        self.out.len() - 1
    }

    fn join(&mut self, a: usize, b: usize, (there, back): (u32, u32)) {
        for (from, to, most) in [(a, b, there), (b, a, back)] {
            self.out[from].push(self.edges.len());
            self.edges.push((to, most));
        }
    }

    /// How far each vertex is from `INT` along edges that take more.
    fn levels(&self) -> Vec<Option<u32>> {
        let mut levels = vec![None; self.out.len()];
        levels[INT] = Some(0);
        let mut next = VecDeque::from([INT]);
        while let Some(at) = next.pop_front() {
            for &e in &self.out[at] {
                let from = self.edges[e].0;
                if self.edges[e ^ 1].1 > 0 && levels[from].is_none() {
                    levels[from] = levels[at].map(|n| n + 1);
                    next.push_back(from);
                }
            }
        }
        levels
    }

    /// Which vertices are on the side of `SIZE`: as many as the cheapest cut allows.
    fn sizes(mut self) -> Vec<bool> {
        loop {
            let levels = self.levels();
            if levels[SIZE].is_none() {
                return levels.iter().map(Option::is_none).collect();
            }
            // How many of the edges of each vertex are used up or lead nowhere.
            let mut tried = vec![0; self.out.len()];
            let mut way: Vec<usize> = Vec::new();
            loop {
                let at = way.last().map_or(SIZE, |&e| self.edges[e].0);
                if at == INT {
                    let most = way.iter().map(|&e| self.edges[e].1).min().unwrap_or(0);
                    for e in way.drain(..) {
                        self.edges[e].1 -= most;
                        self.edges[e ^ 1].1 += most;
                    }
                    continue;
                }
                let on = self.out[at][tried[at]..].iter().position(|&e| {
                    let (to, more) = self.edges[e];
                    more > 0 && levels[to].is_some_and(|n| Some(n + 1) == levels[at])
                });
                match on {
                    Some(n) => {
                        tried[at] += n;
                        way.push(self.out[at][tried[at]]);
                    }
                    None => {
                        // The edge that led here leads nowhere.
                        let Some(e) = way.pop() else { break };
                        tried[self.edges[e ^ 1].0] += 1;
                    }
                }
            }
        }
    }
}

struct Wishes<'f, 'a> {
    find: &'f Find<'a>,
    /// The places that are the same thing, each by one of them.
    alike: HashMap<Place, Place>,
    /// The groups that can be a `usize`.
    possible: HashSet<Place>,
    vertices: HashMap<Place, usize>,
    cut: Cut,
    /// In the body of a function value.
    inner: bool,
}

/// Chooses the places that are a `usize`.
pub fn choose(find: &Find) -> HashSet<Place> {
    let alike = find.alike();
    let group = |p: &Place| alike.get(p).unwrap_or(p).clone();
    let can = |p: &Place| find.flows.contains_key(p) && find.known.natural.contains(p) && find.free(p);
    let never: HashSet<Place> =
        alike.keys().chain(find.flows.keys()).filter(|p| !can(p) && find.is_there(p)).map(group).collect();
    let possible = find.flows.keys().map(group).filter(|p| !never.contains(p)).collect();
    let mut wishes = Wishes {
        find,
        alike,
        possible,
        vertices: HashMap::new(),
        cut: Cut { edges: Vec::new(), out: vec![Vec::new(), Vec::new()] },
        inner: false,
    };
    for (k, m) in &find.p.methods {
        wishes.stmts(k, m.body.as_deref().unwrap_or_default());
    }
    wishes.inner = true;
    let nowhere = MethodKey::default();
    for s in &find.p.statics {
        if let Some(e) = &s.init {
            wishes.flow(&nowhere, Place::Static(s.class.clone(), s.name.clone()), &s.ty, e);
        }
    }
    for (name, c) in &find.p.classes {
        for k in &c.constants {
            wishes.given(&nowhere, Some((name.clone(), k.ctor.clone())), &k.args);
        }
    }
    let Wishes { alike, vertices, cut, .. } = wishes;
    let sizes = cut.sizes();
    let chosen = |p: &&Place| vertices.get(alike.get(*p).unwrap_or(*p)).is_some_and(|&v| sizes[v]);
    find.flows.keys().filter(chosen).cloned().collect()
}

impl Wishes<'_, '_> {
    fn kind(&mut self, p: &Place) -> Kind {
        let group = self.alike.get(p).unwrap_or(p);
        if !self.possible.contains(group) {
            return Kind::Int;
        }
        if let Some(&v) = self.vertices.get(group) {
            return Kind::Open(v);
        }
        let v = self.cut.vertex();
        // Where nothing asks for a `usize`, it stays what the program calls it.
        self.cut.join(v, INT, (1, 0));
        self.vertices.insert(group.clone(), v);
        Kind::Open(v)
    }

    fn join(&mut self, a: Kind, b: Kind) {
        match (a, b) {
            (Kind::Open(v), Kind::Size) | (Kind::Size, Kind::Open(v)) => self.cut.join(SIZE, v, (TO_SIZE, 0)),
            (Kind::Open(v), Kind::Int) | (Kind::Int, Kind::Open(v)) => self.cut.join(v, INT, (TO_INT, 0)),
            (Kind::Open(v), Kind::Open(w)) => self.cut.join(v, w, (TO_INT, TO_INT)),
            _ => {}
        }
    }

    /// What `e` is, a number of 32 bits. `index`: where one below zero ends the program anyway.
    fn number(&mut self, m: &MethodKey, e: &Expr, index: bool) -> Kind {
        let s = Scope { find: self.find, method: m };
        let works = if index { s.indexes(e) } else { s.fits(e) };
        let parts: Vec<(&Expr, bool)> = match &e.kind {
            ExprKind::Null => return Kind::Either,
            ExprKind::Int(_) => return if works { Kind::Either } else { Kind::Int },
            ExprKind::Cast(c) if c.ty == Type::Char => {
                self.value(m, c);
                return Kind::Either;
            }
            ExprKind::Cast(inner)
                if whole(&inner.ty) && (plain(&inner.ty) == plain(&e.ty) || s.short(inner)) =>
            {
                return self.number(m, inner, index);
            }
            ExprKind::Op(name, args) if is_length(name) => {
                self.value(m, &args[0]);
                return Kind::Size;
            }
            ExprKind::Op(name, args) if name == "math.min" || name == "math.max" => {
                args.iter().map(|a| (a, false)).collect()
            }
            ExprKind::Cond { c, t, e } => {
                self.value(m, c);
                vec![(t, false), (e, false)]
            }
            ExprKind::Binary { op: BinOp::Add | BinOp::Sub | BinOp::Mul, l, r } => {
                vec![(l, index), (r, index)]
            }
            ExprKind::Binary {
                op: BinOp::Div | BinOp::Rem | BinOp::And | BinOp::Shr | BinOp::UShr,
                l,
                r,
            } => {
                vec![(l, false), (r, false)]
            }
            _ => return self.single(m, e),
        };
        let kinds: Vec<Kind> = parts.into_iter().map(|(e, index)| self.number(m, e, index)).collect();
        if !works {
            kinds.into_iter().for_each(|k| self.join(k, Kind::Int));
            return Kind::Int;
        }
        match kinds.into_iter().filter(|k| !matches!(k, Kind::Either)).collect::<Vec<_>>()[..] {
            [] => Kind::Either,
            [one] => one,
            ref several => {
                let sum = Kind::Open(self.cut.vertex());
                several.iter().for_each(|k| self.join(sum, *k));
                sum
            }
        }
    }

    /// What `e` is that is not worked out from others.
    fn single(&mut self, m: &MethodKey, e: &Expr) -> Kind {
        self.inside(m, e);
        let of = match &e.kind {
            ExprKind::Update { target, .. } | ExprKind::Assign { target, .. } => target,
            _ => e,
        };
        self.find.holder(m, of).map_or(Kind::Int, |p| self.kind(&p))
    }

    /// `e` where its own type is wanted.
    fn value(&mut self, m: &MethodKey, e: &Expr) {
        if whole(&e.ty) {
            let kind = self.number(m, e, false);
            self.join(kind, Kind::Int);
        } else {
            self.inside(m, e);
        }
    }

    /// `e` where it does not matter which of the two it is.
    fn either(&mut self, m: &MethodKey, e: &Expr) {
        if whole(&e.ty) {
            self.number(m, e, false);
        } else {
            self.inside(m, e);
        }
    }

    /// `e` where Rust wants a `usize`.
    fn position(&mut self, m: &MethodKey, e: &Expr) {
        let kind = self.number(m, e, true);
        self.join(kind, Kind::Size);
    }

    /// `e` becomes the value of `to`.
    fn flow(&mut self, m: &MethodKey, to: Place, ty: &Type, e: &Expr) {
        if whole(ty) && (whole(&e.ty) || matches!(e.kind, ExprKind::Null)) {
            let to = self.kind(&to);
            let kind = self.number(m, e, false);
            self.join(kind, to);
            // What may be missing takes a closure to convert.
            if matches!(ty, Type::Boxed(_)) && matches!(e.ty, Type::Boxed(_)) {
                self.join(kind, to);
            }
        } else {
            self.value(m, e);
        }
    }

    fn given(&mut self, m: &MethodKey, to: Option<MethodKey>, args: &[Expr]) {
        let callee = to.and_then(|to| self.find.p.methods.get(&to).map(|callee| (to, callee)));
        let Some((to, callee)) = callee else { return args.iter().for_each(|a| self.value(m, a)) };
        for (a, p) in args.iter().zip(&callee.params) {
            self.flow(m, Place::Local(to.clone(), p.name.clone()), &p.ty, a);
        }
    }

    fn stmts(&mut self, m: &MethodKey, body: &[Stmt]) {
        for s in body {
            self.stmt(m, s);
        }
    }

    fn stmt(&mut self, m: &MethodKey, s: &Stmt) {
        match &s.kind {
            StmtKind::Let { name, init: Some(e), ty } => {
                return self.flow(m, Place::Local(m.clone(), name.clone()), ty, e);
            }
            StmtKind::Return(Some(e)) if !self.inner => {
                return self.flow(m, Place::Return(m.clone()), &self.find.p.methods[m].ret, e);
            }
            // Nothing asks for its value.
            StmtKind::Expr(e) => return self.inside(m, e),
            _ => {}
        }
        let (mut exprs, mut stmts) = (Vec::new(), Vec::new());
        stmt_children(s, &mut |e| exprs.push(e), &mut |s| stmts.push(s));
        exprs.into_iter().for_each(|e| self.value(m, e));
        stmts.into_iter().for_each(|s| self.stmt(m, s));
    }

    /// The parts of `e`, whatever it is wanted as.
    fn inside(&mut self, m: &MethodKey, e: &Expr) {
        match &e.kind {
            ExprKind::Index { array, index } => {
                self.value(m, array);
                return self.position(m, index);
            }
            ExprKind::Op(name, args) => {
                if let (Some(r), Some((to, ty))) = (range(e), self.find.elements(e))
                    && !same_stream(name)
                {
                    self.flow(m, to.clone(), &ty, r.first);
                    self.flow(m, to, &ty, r.last);
                    return args.iter().skip(2).for_each(|by| self.value(m, by));
                }
                // `enumerate` counts in `usize`: that is worth some conversions.
                if name == "stream.counted"
                    && matches!(args[1].kind, ExprKind::Int(0))
                    && let Some((place, _)) =
                        self.find.type_of(e).and_then(|ty| self.find.part(self.find.facts.arg(ty, 0), 0))
                    && let Kind::Open(v) = self.kind(&place)
                {
                    self.cut.join(SIZE, v, (2 * TO_SIZE, 0));
                }
                if name == "tuple.new" {
                    for (i, a) in args.iter().enumerate() {
                        match self.find.type_of(e).and_then(|of| self.find.part(of, i)) {
                            Some((to, ty)) => self.flow(m, to, &ty, a),
                            None => self.value(m, a),
                        }
                    }
                    return;
                }
                return self.operation(m, name, args);
            }
            ExprKind::Concat(parts) => return parts.iter().for_each(|p| self.either(m, p)),
            ExprKind::Cast(inner) if e.ty == Type::Index && whole(&inner.ty) => {
                return self.position(m, inner);
            }
            ExprKind::Cast(inner) if matches!(e.ty, Type::I64 | Type::F64 | Type::F32) => {
                return self.either(m, inner);
            }
            ExprKind::NewArray(dims) => return dims.iter().for_each(|d| self.position(m, d)),
            ExprKind::Items(items) => {
                if let Some((to, ty)) = self.find.elements(e) {
                    return items.iter().for_each(|i| self.flow(m, to.clone(), &ty, i));
                }
            }
            ExprKind::Binary {
                op: BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge | BinOp::Eq | BinOp::Ne,
                l,
                r,
            } if matches!(l.kind, ExprKind::Null) || matches!(r.kind, ExprKind::Null) => {
                self.either(m, l);
                return self.either(m, r);
            }
            ExprKind::Binary {
                op: BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge | BinOp::Eq | BinOp::Ne,
                l,
                r,
            } if is_plain(&l.ty) && is_plain(&r.ty) => {
                let s = Scope { find: self.find, method: m };
                if s.sum(l).is_some() && s.sum(r).is_some() || s.fits(l) && s.fits(r) {
                    let (a, b) = (self.number(m, l, true), self.number(m, r, true));
                    return self.join(a, b);
                }
            }
            ExprKind::Assign { target, value } | ExprKind::Update { target, value, .. } => {
                self.inside(m, target);
                return match self.find.holder(m, target) {
                    Some(p) => self.flow(m, p, &target.ty, value),
                    None => self.value(m, value),
                };
            }
            ExprKind::Call { class, method, args, direct, recv, .. } => {
                if let Some(r) = recv {
                    self.value(m, r);
                }
                let to = self.find.targets(class, method, *direct).into_iter().next();
                return self.given(m, to, args);
            }
            ExprKind::New { ctor, args } => {
                let to = if let Type::Class(c, _) = &e.ty { Some((c.clone(), ctor.clone())) } else { None };
                return self.given(m, to, args);
            }
            ExprKind::Lambda { body, .. } => {
                let inner = std::mem::replace(&mut self.inner, true);
                self.stmts(m, body);
                self.inner = inner;
                return;
            }
            _ => {}
        }
        let (mut exprs, mut stmts) = (Vec::new(), Vec::new());
        children(e, &mut |e| exprs.push(e), &mut |s| stmts.push(s));
        exprs.into_iter().for_each(|e| self.value(m, e));
        stmts.into_iter().for_each(|s| self.stmt(m, s));
    }

    fn operation(&mut self, m: &MethodKey, name: &str, args: &[Expr]) {
        if let ("compare", [a, b]) = (name, args)
            && whole(&a.ty)
            && whole(&b.ty)
        {
            let (a, b) = (self.number(m, a, false), self.number(m, b, false));
            return self.join(a, b);
        }
        let positions: &[usize] = match name {
            "list.get" | "list.set" | "str.char_at" | "list.remove_at" | "list.swap_remove"
            | "str.sub_from" | "sb.set_char" | "sb.delete_at" | "list.insert" | "str.repeat"
            | "sb.insert" | "sb.set_len" | "array.copy_of" | "list.repeated" | "str.zero_filled"
            | "stream.limit" | "stream.skip" => &[1],
            "list.copies" | "array.empty" => &[0],
            "str.starts_with_from" => &[2],
            "sb.push_range" => &[2, 3],
            "str.sub" | "list.swap" | "sb.delete" | "sb.replace" | "list.sub" | "array.fill_range"
            | "array.copy_range" | "array.sort_range" | "str.from_range" => &[1, 2],
            "array.copy" => &[1, 3, 4],
            _ => &[],
        };
        // A number is written the same, whichever it is.
        let written = matches!(name, "text" | "sb.append")
            || name.starts_with("out.print")
            || name.starts_with("err.print");
        let added = added(name).and_then(|i| Some((i, self.find.elements(&args[0])?)));
        // Those that count from the end where they are negative.
        let from_either_end = |i: usize| match name {
            "list.at" | "list.put" | "list.take_at" | "str.at" => i == 1,
            "list.slice" | "str.slice" => i == 1 || i == 2,
            _ => false,
        };
        for (i, a) in args.iter().enumerate() {
            match &added {
                _ if from_either_end(i) && (Scope { find: self.find, method: m }).natural(a) => {
                    self.position(m, a);
                }
                _ if positions.contains(&i) => self.position(m, a),
                Some((at, (to, ty))) if *at == i => self.flow(m, to.clone(), ty, a),
                _ if written => self.either(m, a),
                _ => self.value(m, a),
            }
        }
    }
}
