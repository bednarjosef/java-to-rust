//! Numbers that are always the number of a character, as a program has them that goes over the code
//! points of a text: `int c = s.codePointAt(i)`. Rust's `char` is just that, so the variables, fields
//! and results that hold nothing else are of that type, and the number is made where one is needed.
//! Where -1 says that there is none, as at the end of what a program reads, the type is `Option<char>`.

use crate::ir::*;
use hashbrown::{HashMap, HashSet};

/// The number of a character that can be missing, which is -1 then: only while this runs.
const CODE: &str = "code#";

/// Where a method is: the number of its class, and its own there.
type At = (usize, usize);

/// What can hold a number: a local or a parameter of a method, a field, and what a method gives.
#[derive(Clone, PartialEq, Eq, Hash)]
enum Place {
    Local(At, String),
    Field(String, String),
    Result(At),
}

#[derive(Default)]
struct Found {
    /// All that a number is read from.
    places: HashSet<Place>,
    /// What gets a number that may be none of a character, or is used in a way not understood here.
    other: HashSet<Place>,
    /// What gets -1, and what is used in a way for which there has to be a character.
    none: HashSet<Place>,
    there: HashSet<Place>,
    /// What gets the number of a character, and what gets the number that another has.
    given: HashSet<Place>,
    ways: Vec<(Place, Place)>,
    /// How often the number is used as one of a character, less how often as a number.
    uses: HashMap<Place, i32>,
}

/// What holds the number of a character, and whether that can be missing.
type Good = HashMap<Place, bool>;

pub fn improve(p: &mut Program) {
    let methods = Methods::of(p);
    let good = found(p, &methods);
    if good.is_empty() {
        return;
    }
    let mut params: HashMap<At, Vec<Option<bool>>> = HashMap::new();
    for (i, c) in p.classes.iter().enumerate() {
        for (j, m) in c.methods.iter().enumerate() {
            let of = |q: &Param| good.get(&methods.local((i, j), &q.name)).copied();
            params.insert((i, j), m.params.iter().map(of).collect());
        }
    }
    let known = Change { methods: &methods, good: &good, params: &params };
    for (i, c) in p.classes.iter_mut().enumerate() {
        let outside = (i, usize::MAX);
        for f in &mut c.fields {
            f.init.iter_mut().for_each(|e| known.all(outside, e));
            if let Some(none) = good.get(&Place::Field(c.name.clone(), f.name.clone())) {
                f.ty = char_type(*none);
                if *none && f.init.is_none() {
                    // What a number is before it gets a value is no -1.
                    f.init = Some(Expr { id: 0, ty: Type::I32, line: 0, kind: ExprKind::Int(0) });
                }
                f.init.iter_mut().for_each(|e| to_char(e, *none));
            }
            f.init.iter_mut().for_each(|e| rewrite(e, &mut spelled));
        }
        for k in &mut c.constants {
            k.args.iter_mut().for_each(|e| known.all(outside, e));
            known.hand(methods.called(&c.name, &k.ctor), &mut k.args);
            k.args.iter_mut().for_each(|e| rewrite(e, &mut spelled));
        }
        for (j, m) in c.methods.iter_mut().enumerate() {
            let at = (i, j);
            for (q, char) in m.params.iter_mut().zip(&params[&at]) {
                if let Some(none) = char {
                    q.ty = char_type(*none);
                }
            }
            let result = methods.result(at).and_then(|r| good.get(&r)).copied();
            if let Some(none) = result {
                m.ret = char_type(none);
            }
            let Some(body) = &mut m.body else { continue };
            rewrite_stmts(body, &mut |e| known.change(at, e));
            every(body, &mut |s| match &mut s.kind {
                StmtKind::Let { name, ty, init, .. } => {
                    if let Some(none) = good.get(&methods.local(at, name)) {
                        *ty = char_type(*none);
                        init.iter_mut().for_each(|e| to_char(e, *none));
                    }
                }
                StmtKind::Expr(e) => {
                    // An assignment or a call whose value nobody asks for.
                    let of = match &mut e.kind {
                        ExprKind::Cast(of) => Some(&mut **of),
                        ExprKind::Op(name, args) if name == CODE => args.first_mut(),
                        _ => None,
                    };
                    if let Some(of) =
                        of.filter(|of| matches!(of.kind, ExprKind::Assign { .. } | ExprKind::Call { .. }))
                    {
                        let of = taken(of);
                        *e = of;
                    }
                }
                StmtKind::Return(Some(e)) => {
                    if let Some(none) = result {
                        to_char(e, none);
                    }
                }
                StmtKind::Construct { on: Type::Class(c, _), ctor, args } => {
                    known.hand(methods.called(c, ctor), args);
                }
                _ => {}
            });
            rewrite_stmts(body, &mut spelled);
        }
    }
}

struct Change<'a> {
    methods: &'a Methods,
    good: &'a Good,
    params: &'a HashMap<At, Vec<Option<bool>>>,
}

impl Change<'_> {
    fn all(&self, at: At, e: &mut Expr) {
        rewrite(e, &mut |e| self.change(at, e));
    }

    fn hand(&self, to: Option<At>, args: &mut [Expr]) {
        let Some(chars) = to.and_then(|to| self.params.get(&to)) else { return };
        for (a, char) in args.iter_mut().zip(chars) {
            if let Some(none) = char {
                to_char(a, *none);
            }
        }
    }

    /// `e`, whose parts are changed already.
    fn change(&self, at: At, e: &mut Expr) {
        match &mut e.kind {
            ExprKind::Local(_) | ExprKind::Field { .. } => {
                if let Some(none) = self.methods.place(at, e).and_then(|q| self.good.get(&q)) {
                    number_of(e, *none);
                }
            }
            ExprKind::Assign { target, value } => {
                let none = match &mut target.kind {
                    ExprKind::Cast(c) if c.ty == Type::Char => {
                        self.methods.place(at, c).is_some_and(|q| self.good.contains_key(&q)).then_some(false)
                    }
                    ExprKind::Op(name, _) if name == CODE => Some(true),
                    _ => None,
                };
                if let Some(none) = none {
                    to_char(target, none);
                    to_char(value, none);
                    e.ty = Type::I32;
                    number_of(e, none);
                }
            }
            ExprKind::Call { class, method, args, .. } => {
                let to = self.methods.called(class, method);
                self.hand(to, args);
                let result = to.and_then(|to| self.methods.result(to));
                if let Some(none) = result.and_then(|r| self.good.get(&r)) {
                    number_of(e, *none);
                }
            }
            ExprKind::New { ctor, args } => {
                if let Type::Class(c, _) = &e.ty {
                    self.hand(self.methods.called(c, ctor), args);
                }
            }
            ExprKind::Binary { .. } => compared(e),
            ExprKind::Logic { .. } => together(e),
            // The character with the number -1 is this one.
            ExprKind::Cast(of) if e.ty == Type::Char => {
                if let Some(of) = coded(of) {
                    let of = taken(of);
                    let line = e.line;
                    let other = make(Type::Char, line, ExprKind::Char(0xffff));
                    e.kind = if steady(&of) {
                        choice(there(&of, true), unboxed(of), other)
                    } else {
                        ExprKind::Op("opt.or_else".into(), vec![optional(of), other])
                    };
                }
            }
            // -1 is in no class of characters.
            ExprKind::Op(name, args) if name.starts_with("char.is_") && args.len() == 1 => {
                if let ExprKind::Op(of, code) = &mut args[0].kind
                    && of == "char.of_code"
                    && let Some(of) = coded(&mut code[0]).filter(|of| steady(of))
                {
                    let of = taken(of);
                    let test = there(&of, true);
                    args[0] = unboxed(of);
                    let line = e.line;
                    let is = make(Type::Bool, line, std::mem::replace(&mut e.kind, ExprKind::Null));
                    e.kind = ExprKind::Logic { and: true, l: Box::new(test), r: Box::new(is) };
                }
            }
            ExprKind::Op(name, args)
                if matches!(name.as_str(), "str.index_of" | "str.last_index_of") && args.len() == 2 =>
            {
                if let Some(of) = coded(&mut args[1]).filter(|of| steady(of)) {
                    let of = taken(of);
                    let line = e.line;
                    let test = there(&of, true);
                    args[1] = make(Type::I32, line, ExprKind::Cast(Box::new(unboxed(of))));
                    let found = make(Type::I32, line, std::mem::replace(&mut e.kind, ExprKind::Null));
                    e.kind = choice(test, found, make(Type::I32, line, ExprKind::Int(-1)));
                }
            }
            ExprKind::Match { subject, arms } => switched(subject, arms),
            _ => {}
        }
    }
}

/// `c != null && (f(c) || g(c))` for `c != null && f(c) || c != null && g(c)`, and the same for `&&`.
fn together(e: &mut Expr) {
    let ExprKind::Logic { and, l, r } = &mut e.kind else { return };
    let (and, line) = (*and, r.line);
    let of = |e: &Expr, there: bool| match &e.kind {
        ExprKind::Logic { and, l, .. } if *and == there => match &l.kind {
            ExprKind::Binary { op, l, r }
                if *op == if there { BinOp::Ne } else { BinOp::Eq } && matches!(r.kind, ExprKind::Null) =>
            {
                Some((**l).clone())
            }
            _ => None,
        },
        _ => None,
    };
    // After `c != null && ..`, `c == null || ..` is only the rest of it.
    let rest = of(r, true).or_else(|| of(r, false).filter(|_| and));
    let (Some(a), Some(b)) = (of(l, true), rest) else { return };
    if !crate::generate::same_place(&a, &b) || !calm(l) {
        return;
    }
    let (ExprKind::Logic { l: test, r: one, .. }, ExprKind::Logic { r: other, .. }) =
        (&mut l.kind, &mut r.kind)
    else {
        return;
    };
    let (test, one, other) = (taken(test), taken(one), taken(other));
    let either = ExprKind::Logic { and, l: Box::new(one), r: Box::new(other) };
    let either = Box::new(make(Type::Bool, line, either));
    e.kind = ExprKind::Logic { and: true, l: Box::new(test), r: either };
}

/// Whether all that the expression does is to look at characters and texts.
fn calm(e: &Expr) -> bool {
    let mut all = true;
    walk_expr(
        e,
        &mut |e| {
            all &= match &e.kind {
                ExprKind::Op(op, _) => op.starts_with("char.") || op.starts_with("str.") || op == "needed",
                ExprKind::Assign { .. } | ExprKind::Update { .. } | ExprKind::Call { .. } => false,
                ExprKind::New { .. } | ExprKind::Lambda { .. } | ExprKind::Match { .. } => false,
                _ => true,
            }
        },
        &mut |_| {},
    );
    all
}

fn make(ty: Type, line: u32, kind: ExprKind) -> Expr {
    Expr { id: 0, ty, line, kind }
}

fn taken(e: &mut Expr) -> Expr {
    let line = e.line;
    std::mem::replace(e, make(Type::Null, line, ExprKind::Null))
}

fn char_type(none: bool) -> Type {
    if none { Type::Boxed(Box::new(Type::Char)) } else { Type::Char }
}

/// The character whose number, or -1, `e` is.
fn coded(e: &mut Expr) -> Option<&mut Expr> {
    match &mut e.kind {
        ExprKind::Op(name, args) if name == CODE => args.first_mut(),
        _ => None,
    }
}

/// Whether there is a character.
fn there(e: &Expr, is: bool) -> Expr {
    let (l, r) = (Box::new(e.clone()), Box::new(make(Type::Null, e.line, ExprKind::Null)));
    make(Type::Bool, e.line, ExprKind::Binary { op: if is { BinOp::Ne } else { BinOp::Eq }, l, r })
}

/// The character that is there.
fn unboxed(e: Expr) -> Expr {
    let (ty, line) = (e.ty.clone(), e.line);
    let needed = make(ty, line, ExprKind::Op("needed".into(), vec![e]));
    make(Type::Char, line, ExprKind::Cast(Box::new(needed)))
}

fn choice(c: Expr, t: Expr, e: Expr) -> ExprKind {
    ExprKind::Cond { c: Box::new(c), t: Box::new(t), e: Box::new(e) }
}

fn optional(e: Expr) -> Expr {
    make(Type::Opt(Box::new(e.ty.clone())), e.line, ExprKind::Op("opt.of_nullable".into(), vec![e]))
}

/// The number as Core has it, where nothing better was found for it.
fn spelled(e: &mut Expr) {
    let line = e.line;
    if let Some(of) = coded(e) {
        let of = taken(of);
        let none = make(Type::I32, line, ExprKind::Int(-1));
        let number = |c: Expr| make(Type::I32, line, ExprKind::Cast(Box::new(c)));
        if steady(&of) {
            e.kind = choice(there(&of, true), number(unboxed(of)), none);
            return;
        }
        let name = "c#code".to_string();
        let body = number(make(Type::Char, line, ExprKind::Local(name.clone())));
        let body = vec![Stmt { line, kind: StmtKind::Return(Some(body)) }];
        let ty = Type::Fn(vec![Type::Char], Box::new(Type::I32));
        let params = vec![Param { name, ty: Type::Char }];
        let f = make(ty, line, ExprKind::Lambda { params, body, method: None });
        let found = ExprKind::Op("opt.map".into(), vec![optional(of), f]);
        let found = make(Type::Opt(Box::new(Type::Boxed(Box::new(Type::I32)))), line, found);
        e.kind = ExprKind::Op("opt.or_else".into(), vec![found, none]);
    }
}

/// `c == -1`, `c >= 0`, `c == 'x'` and `c < ' '`, where `c` is -1 without a character.
fn compared(e: &mut Expr) {
    let line = e.line;
    let ExprKind::Binary { op, l, r } = &mut e.kind else { return };
    let Some(turned) = op.turned() else { return };
    let equal = matches!(op, BinOp::Eq | BinOp::Ne);
    let not = *op == BinOp::Ne;
    let same = |a: Expr, b: Expr| {
        let is = make(Type::Bool, line, ExprKind::Op("equals".into(), vec![a, b]));
        if not { ExprKind::Unary { op: UnOp::Not, e: Box::new(is) } } else { is.kind }
    };
    if equal && coded(l).is_some() && coded(r).is_some() {
        if let (Some(a), Some(b)) = (coded(l), coded(r)) {
            e.kind = same(taken(a), taken(b));
        }
        return;
    }
    // `text.indexOf(c) >= 0`, which is -1 without a character.
    if let (ExprKind::Cond { c, t, e: other }, ExprKind::Int(n)) = (&mut l.kind, &r.kind)
        && matches!(other.kind, ExprKind::Int(-1))
        && matches!(&c.kind, ExprKind::Binary { op: BinOp::Ne, l, r } if matches!(r.kind, ExprKind::Null) && l.ty == char_type(true))
    {
        let holds = op.of(-1, *n) == Some(true);
        let (mut test, found) = (taken(c), taken(t));
        if let (true, ExprKind::Binary { op, .. }) = (holds, &mut test.kind) {
            *op = BinOp::Eq;
        }
        let is = ExprKind::Binary { op: *op, l: Box::new(found), r: r.clone() };
        let is = Box::new(make(Type::Bool, line, is));
        e.kind = ExprKind::Logic { and: !holds, l: Box::new(test), r: is };
        return;
    }
    let (code, other, op) = match coded(l) {
        Some(code) => (code, &mut **r, *op),
        None => match coded(r) {
            Some(code) => (code, &mut **l, turned),
            None => return,
        },
    };
    let letter = match &mut other.kind {
        ExprKind::Int(n) => match (op, *n) {
            (BinOp::Eq | BinOp::Le, -1) | (BinOp::Lt, 0) => {
                e.kind = there(code, false).kind;
                return;
            }
            (BinOp::Ne | BinOp::Gt, -1) | (BinOp::Ge, 0) => {
                e.kind = there(code, true).kind;
                return;
            }
            (_, 0..0xd800) => make(Type::Char, line, ExprKind::Char(*n as u32)),
            _ => return,
        },
        ExprKind::Cast(c) if c.ty == Type::Char => (**c).clone(),
        _ => return,
    };
    if equal {
        let boxed = make(char_type(true), line, ExprKind::Cast(Box::new(letter)));
        e.kind = same(taken(code), boxed);
        return;
    }
    if !steady(code) {
        return;
    }
    let code = taken(code);
    // -1 is less than each character.
    let less = matches!(op, BinOp::Lt | BinOp::Le);
    let test = there(&code, !less);
    let number = |c: Expr| Box::new(make(Type::I32, line, ExprKind::Cast(Box::new(c))));
    let is = ExprKind::Binary { op, l: number(unboxed(code)), r: number(letter) };
    let is = Box::new(make(Type::Bool, line, is));
    e.kind = ExprKind::Logic { and: !less, l: Box::new(test), r: is };
}

/// `switch (c) { case -1: ..; case 'x': ..; }`
fn switched(subject: &mut Expr, arms: &mut Vec<Arm>) {
    let none = coded(subject).is_some();
    if !none && !matches!(&subject.kind, ExprKind::Cast(c) if c.ty == Type::Char) || subject.ty != Type::I32 {
        return;
    }
    let letter = |q: &Pat| match q {
        Pat::Default => true,
        Pat::Const(Expr { kind: ExprKind::Int(n), .. }) => (-1..0xd800).contains(n),
        Pat::Const(Expr { kind: ExprKind::Cast(c), .. }) => matches!(c.kind, ExprKind::Char(_)),
        _ => false,
    };
    if !arms.iter().flat_map(|a| &a.pats).all(letter) {
        return;
    }
    let mut missing = false;
    for arm in arms.iter_mut() {
        for q in &mut arm.pats {
            let Pat::Const(e) = q else { continue };
            match &mut e.kind {
                ExprKind::Int(-1) => {
                    *q = Pat::Null;
                    missing = true;
                }
                ExprKind::Int(n) => (e.kind, e.ty) = (ExprKind::Char(*n as u32), Type::Char),
                ExprKind::Cast(c) => {
                    let c = taken(c);
                    *e = c;
                }
                _ => {}
            }
        }
        if !none {
            arm.pats.retain(|q| !matches!(q, Pat::Null));
        }
    }
    arms.retain(|a| !a.pats.is_empty());
    if none && !missing {
        for arm in arms.iter_mut().filter(|a| a.pats.iter().any(|q| matches!(q, Pat::Default))) {
            arm.pats.insert(0, Pat::Null);
        }
    }
    to_char(subject, none);
}

/// Calls `f` on each statement, also on those in the functions and switches of expressions.
fn every(body: &mut Vec<Stmt>, f: &mut dyn FnMut(&mut Stmt)) {
    for s in body {
        f(s);
        inner_bodies(s, &mut |b| every(b, f));
        own_bodies(s, &mut |b| every(b, f));
    }
}

/// The number of the character that `e` is now, if there is one.
fn number_of(e: &mut Expr, none: bool) {
    let (line, ty) = (e.line, std::mem::replace(&mut e.ty, char_type(none)));
    let inner = std::mem::replace(e, make(ty, line, ExprKind::Null));
    e.kind = if none { ExprKind::Op(CODE.into(), vec![inner]) } else { ExprKind::Cast(Box::new(inner)) };
}

/// The character that `e` is the number of. `none`: where it goes, there can be none.
fn to_char(e: &mut Expr, none: bool) {
    let ty = char_type(none);
    if let Some(of) = coded(e) {
        let of = taken(of);
        *e = of;
        return;
    }
    match &mut e.kind {
        ExprKind::Cast(c) if c.ty == Type::Char => {
            if !none {
                let c = taken(c);
                *e = c;
            }
            e.ty = ty;
        }
        ExprKind::Int(-1) => (e.kind, e.ty) = (ExprKind::Null, Type::Null),
        ExprKind::Int(n) => {
            let c = ExprKind::Char(*n as u32);
            e.kind = if none { ExprKind::Cast(Box::new(make(Type::Char, e.line, c))) } else { c };
            e.ty = ty;
        }
        ExprKind::Cond { t, e: other, .. } => {
            to_char(t, none);
            to_char(other, none);
            e.ty = ty;
        }
        _ => unreachable!("not the number of a character"),
    }
}

/// The methods that calls reach.
#[derive(Default)]
struct Methods {
    /// The first of those that a call can reach in place of the method: all of them have one result.
    first: HashMap<At, At>,
    /// The method that a class has or gets from one above it.
    of: HashMap<(String, String), At>,
    /// The first ones of those that others than the program call.
    open: HashSet<At>,
    /// The places of the parameters, by their names.
    params: HashMap<(At, String), usize>,
}

impl Methods {
    fn of(p: &Program) -> Methods {
        let places: HashMap<&str, usize> = p.classes.iter().enumerate().map(|(i, c)| (&*c.name, i)).collect();
        let mut out = Methods::default();
        // An object of one of the program's interfaces that is written as a function.
        let mut functions: HashSet<String> = HashSet::new();
        for body in p.classes.iter().flat_map(|c| &c.methods).filter_map(|m| m.body.as_deref()) {
            walk(
                body,
                &mut |e| {
                    if let ExprKind::Lambda { method: Some(m), .. } = &e.kind {
                        functions.insert(m.clone());
                    }
                },
                &mut |_| {},
            );
        }
        for (i, c) in p.classes.iter().enumerate() {
            for (j, m) in c.methods.iter().enumerate() {
                out.first.insert((i, j), (i, j));
                let params = m.params.iter().enumerate();
                out.params.extend(params.map(|(k, q)| (((i, j), q.name.clone()), k)));
                if m.kind == MethodKind::Ctor {
                    out.of.insert((c.name.clone(), m.name.clone()), (i, j));
                } else if functions.contains(&m.name) || m.name == p.entry.1 {
                    out.open.insert((i, j));
                }
            }
        }
        for (i, c) in p.classes.iter().enumerate() {
            let mut above = vec![i];
            let mut at = 0;
            // The library calls the methods of what it asked for.
            let mut known = false;
            while let Some(&k) = above.get(at) {
                for t in &p.classes[k].supers {
                    match t {
                        Type::Class(n, _) if places.contains_key(&**n) => {
                            let k = places[&**n];
                            if !above.contains(&k) {
                                above.push(k);
                            }
                        }
                        _ => known = true,
                    }
                }
                at += 1;
            }
            let mut named: HashMap<&str, At> = HashMap::new();
            for &k in &above {
                for (j, m) in
                    p.classes[k].methods.iter().enumerate().filter(|(_, m)| m.kind != MethodKind::Ctor)
                {
                    let to = *named.entry(&m.name).or_insert((k, j));
                    out.join(to, (k, j));
                    if known {
                        out.open.insert((k, j));
                    }
                }
            }
            out.of.extend(named.into_iter().map(|(m, at)| ((c.name.clone(), m.to_string()), at)));
        }
        let all: Vec<At> = out.first.keys().copied().collect();
        for at in all {
            let first = out.first(at);
            out.first.insert(at, first);
        }
        out.open = out.open.iter().map(|at| out.first[at]).collect();
        out
    }

    fn first(&self, mut at: At) -> At {
        while self.first[&at] != at {
            at = self.first[&at];
        }
        at
    }

    fn join(&mut self, a: At, b: At) {
        let (a, b) = (self.first(a), self.first(b));
        self.first.insert(a.max(b), a.min(b));
    }

    /// The method that the call names.
    fn called(&self, class: &str, method: &str) -> Option<At> {
        self.of.get(&(class.to_string(), method.to_string())).copied()
    }

    /// A local, or a parameter, which is the same place in all methods that a call can reach.
    fn local(&self, at: At, name: &str) -> Place {
        match self.params.get(&(at, name.to_string())) {
            Some(i) => Place::Local(self.first[&at], format!("#{i}")),
            None => Place::Local(at, name.to_string()),
        }
    }

    /// The place that the expression reads, or that an assignment to it writes.
    fn place(&self, at: At, e: &Expr) -> Option<Place> {
        match &e.kind {
            ExprKind::Local(n) => Some(self.local(at, n)),
            ExprKind::Field { class, name, .. } => Some(Place::Field(class.clone(), name.clone())),
            _ => None,
        }
    }

    /// What the method gives, unless others ask for it.
    fn result(&self, at: At) -> Option<Place> {
        let first = self.first[&at];
        (!self.open.contains(&first)).then_some(Place::Result(first))
    }
}

fn found(p: &Program, only: &Methods) -> Good {
    let mut found = Found::default();
    for (i, c) in p.classes.iter().enumerate() {
        for f in c.fields.iter().filter(|f| !f.is_static) {
            let place = Place::Field(c.name.clone(), f.name.clone());
            if f.ty != Type::I32 {
                found.other.insert(place.clone());
            }
            if let Some(e) = &f.init {
                found.write((i, usize::MAX), only, place, e);
            }
        }
        for f in c.fields.iter().filter(|f| f.is_static) {
            found.other.insert(Place::Field(c.name.clone(), f.name.clone()));
        }
        for e in c.fields.iter().filter_map(|f| f.init.as_ref()) {
            walk_expr(e, &mut |e| found.expr((i, usize::MAX), only, p, e), &mut |_| {});
        }
        for k in &c.constants {
            found.hand((i, usize::MAX), only, p, only.called(&c.name, &k.ctor), &k.args);
            for e in &k.args {
                walk_expr(e, &mut |e| found.expr((i, usize::MAX), only, p, e), &mut |_| {});
            }
        }
        for (j, m) in c.methods.iter().enumerate() {
            found.method(p, only, (i, j), m);
        }
    }
    found.good()
}

impl Found {
    fn method(&mut self, p: &Program, only: &Methods, at: At, m: &Method) {
        let called = m.kind == MethodKind::Ctor || !only.open.contains(&only.first[&at]);
        let result = Place::Result(only.first[&at]);
        for q in &m.params {
            if q.ty != Type::I32 || !called {
                self.other.insert(only.local(at, &q.name));
            }
        }
        let body = m.body.as_deref().unwrap_or_default();
        let mut functions = false;
        let mut whole: HashSet<*const Expr> = HashSet::new();
        let mut assigned = Vec::new();
        let fits: std::cell::RefCell<HashSet<*const Expr>> = Default::default();
        let cell = std::cell::RefCell::new(&mut *self);
        walk(
            body,
            &mut |e| {
                let mut fit = fits.borrow_mut();
                match &e.kind {
                    ExprKind::Lambda { params, .. } => {
                        functions = true;
                        for q in params {
                            cell.borrow_mut().other.insert(only.local(at, &q.name));
                        }
                    }
                    ExprKind::Assign { value, .. } => {
                        assigned.push(e);
                        given(value, &mut fit);
                    }
                    ExprKind::Call { args, .. } => args.iter().for_each(|a| given(a, &mut fit)),
                    ExprKind::New { args, .. } => args.iter().for_each(|a| given(a, &mut fit)),
                    ExprKind::Binary { op, l, r } => {
                        for (one, other, op) in [(l, r, Some(*op)), (r, l, op.turned())] {
                            if op.is_some_and(|op| told(op, other)) {
                                fit.insert(&raw const **one);
                            }
                        }
                    }
                    ExprKind::Match { subject, .. } => {
                        fit.insert(&raw const **subject);
                    }
                    _ => {}
                }
                cell.borrow_mut().expr(at, only, p, e);
            },
            &mut |s| {
                let mut found = cell.borrow_mut();
                let mut fit = fits.borrow_mut();
                match &s.kind {
                    StmtKind::Let { name, ty, init, .. } => {
                        let place = only.local(at, name);
                        if *ty != Type::I32 {
                            found.other.insert(place);
                        } else if let Some(e) = init {
                            given(e, &mut fit);
                            found.write(at, only, place, e);
                        }
                    }
                    StmtKind::Expr(e) => {
                        if matches!(e.kind, ExprKind::Call { .. })
                            && let Some(from) = found.read(at, only, e)
                        {
                            *found.uses.entry(from).or_default() += 1;
                        }
                        whole.insert(e);
                        fit.insert(e);
                    }
                    StmtKind::Each { name, .. } => {
                        found.other.insert(only.local(at, name));
                    }
                    StmtKind::Return(Some(e)) => {
                        given(e, &mut fit);
                        found.write(at, only, result.clone(), e);
                    }
                    StmtKind::Construct { on: Type::Class(c, _), ctor, args } => {
                        args.iter().for_each(|a| given(a, &mut fit));
                        found.hand(at, only, p, only.called(c, ctor), args);
                    }
                    _ => {}
                }
            },
        );
        let fit = fits.into_inner();
        for e in assigned.into_iter().filter(|e| !whole.contains(&std::ptr::from_ref(*e))) {
            if let ExprKind::Assign { target, .. } = &e.kind
                && !fit.contains(&std::ptr::from_ref(e))
            {
                self.other.extend(only.place(at, target));
            }
        }
        if functions || m.ret != Type::I32 {
            self.other.insert(result);
        }
    }

    /// `e` gives its number to the place.
    fn write(&mut self, at: At, only: &Methods, to: Place, e: &Expr) {
        match &e.kind {
            ExprKind::Cast(c) if c.ty == Type::Char && e.ty == Type::I32 => {
                self.given.insert(to);
            }
            ExprKind::Int(-1) if e.ty == Type::I32 => {
                self.none.insert(to);
            }
            ExprKind::Int(n)
                if e.ty == Type::I32 && u32::try_from(*n).is_ok_and(|n| char::from_u32(n).is_some()) => {}
            ExprKind::Cond { t, e, .. } => {
                self.write(at, only, to.clone(), t);
                self.write(at, only, to, e);
            }
            _ => match self.read(at, only, e) {
                Some(from) if e.ty == Type::I32 => {
                    *self.uses.entry(from.clone()).or_default() += 1;
                    self.ways.push((from, to));
                }
                _ => {
                    self.other.insert(to);
                }
            },
        }
    }

    fn read(&self, at: At, only: &Methods, e: &Expr) -> Option<Place> {
        match &e.kind {
            ExprKind::Call { class, method, .. } => only.called(class, method).and_then(|to| only.result(to)),
            _ => only.place(at, e),
        }
    }

    fn hand(&mut self, at: At, only: &Methods, p: &Program, to: Option<At>, args: &[Expr]) {
        let Some((i, j)) = to else { return };
        for (a, q) in args.iter().zip(&p.classes[i].methods[j].params) {
            if q.ty == Type::I32 {
                self.write(at, only, only.local((i, j), &q.name), a);
            }
        }
    }

    fn expr(&mut self, at: At, only: &Methods, p: &Program, e: &Expr) {
        if let Some(from) = self.read(at, only, e).filter(|_| e.ty == Type::I32) {
            *self.uses.entry(from.clone()).or_default() -= 1;
            self.places.insert(from);
        }
        let char = |found: &mut Self, e: &Expr, n: i32| {
            if let Some(from) = found.read(at, only, e) {
                *found.uses.entry(from).or_default() += n;
            }
        };
        match &e.kind {
            ExprKind::Cast(c) if e.ty == Type::Char => char(self, c, 2),
            ExprKind::Op(name, args) if name == "char.of_code" => char(self, &args[0], 2),
            ExprKind::Op(name, args) if !name.starts_with("char.is_") => {
                for a in args {
                    if let ExprKind::Op(of, code) = &a.kind
                        && of == "char.of_code"
                    {
                        self.there.extend(self.read(at, only, &code[0]));
                    }
                }
            }
            ExprKind::Cast(a) => {
                if let ExprKind::Op(of, code) = &a.kind
                    && of == "char.of_code"
                {
                    self.there.extend(self.read(at, only, &code[0]));
                }
            }
            ExprKind::Binary { op, l, r } if op.of(0, 0).is_some() => {
                let letter = |e: &Expr| match &e.kind {
                    ExprKind::Cast(c) => c.ty == Type::Char,
                    ExprKind::Int(n) => (-1..0xd800).contains(n),
                    _ => self.read(at, only, e).is_some(),
                };
                let (left, right) = (letter(l), letter(r));
                if left && right {
                    char(self, l, 1);
                    char(self, r, 1);
                }
            }
            ExprKind::Assign { target, value } => {
                if let Some(to) = only.place(at, target) {
                    *self.uses.entry(to.clone()).or_default() += 1;
                    self.write(at, only, to, value);
                }
            }
            ExprKind::Update { target, .. } => self.other.extend(only.place(at, target)),
            ExprKind::Match { subject, arms } => {
                let letter = |q: &Pat| match q {
                    Pat::Default => true,
                    Pat::Const(Expr { kind: ExprKind::Int(n), .. }) => (-1..0xd800).contains(n),
                    Pat::Const(Expr { kind: ExprKind::Cast(c), .. }) => c.ty == Type::Char,
                    _ => false,
                };
                if arms.iter().flat_map(|a| &a.pats).all(letter) {
                    char(self, subject, 2);
                }
            }
            ExprKind::Call { class, method, args, .. } => {
                self.hand(at, only, p, only.called(class, method), args);
            }
            ExprKind::New { ctor, args } => {
                if let Type::Class(c, _) = &e.ty {
                    self.hand(at, only, p, only.called(c, ctor), args);
                }
            }
            _ => {}
        }
    }

    /// The places that hold nothing but numbers of characters, and are used as those.
    fn good(self) -> Good {
        let mut good: HashSet<Place> =
            self.places.iter().filter(|q| !self.other.contains(*q) && self.uses[*q] >= 0).cloned().collect();
        loop {
            let (given, none) = (self.reach(&self.given, &good), self.reach(&self.none, &good));
            let bad: HashSet<Place> = good
                .iter()
                .filter(|q| {
                    !given.contains(q)
                        || none.contains(q) && self.there.contains(*q)
                        || self.ways.iter().any(|(from, to)| to == *q && !good.contains(from))
                })
                .cloned()
                .collect();
            if bad.is_empty() {
                let none: HashSet<Place> = none.into_iter().cloned().collect();
                return good.into_iter().map(|q| (q.clone(), none.contains(&q))).collect();
            }
            good.retain(|q| !bad.contains(q));
        }
    }

    /// The good places that get what one of these has.
    fn reach<'a>(&'a self, from: &'a HashSet<Place>, good: &HashSet<Place>) -> HashSet<&'a Place> {
        let mut all: HashSet<&Place> = from.iter().filter(|q| good.contains(*q)).collect();
        loop {
            let known = all.len();
            let more = self.ways.iter().filter(|(from, to)| all.contains(from) && good.contains(to));
            all.extend(more.map(|(_, to)| to).collect::<Vec<_>>());
            if all.len() == known {
                return all;
            }
        }
    }
}

/// Whether a comparison with this says all of a number that may be -1 in one look at it.
fn told(op: BinOp, other: &Expr) -> bool {
    match (&other.kind, op) {
        (ExprKind::Int(n), BinOp::Eq | BinOp::Ne) => (-1..0xd800).contains(n),
        (ExprKind::Cast(c), BinOp::Eq | BinOp::Ne) => c.ty == Type::Char,
        // As `c >= 0` and `0 > c`.
        (ExprKind::Int(0), BinOp::Lt | BinOp::Ge) => true,
        _ => false,
    }
}

/// What the value is, where it is given to something: each of its ways.
fn given(e: &Expr, fit: &mut HashSet<*const Expr>) {
    fit.insert(e);
    if let ExprKind::Cond { t, e, .. } = &e.kind {
        given(t, fit);
        given(e, fit);
    }
}

/// Whether the expression can be written twice.
fn steady(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Local(_) | ExprKind::This | ExprKind::Static { .. } => true,
        ExprKind::Field { obj, .. } => steady(obj),
        ExprKind::Op(name, args) if name == "needed" => steady(&args[0]),
        _ => false,
    }
}
