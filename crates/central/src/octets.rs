//! A byte goes from -128 to 127 in Java and from 0 to 255 in Rust, `u8`, and that is what a program
//! means that says `b & 0xff`, or that gets its bytes from a text or a file. They are `u8`s
//! together with all that their values go to: arrays, fields, parameters, results. Where the
//! program takes one of them for a number with a sign, it says so: `b as i8 as i32`.
//!
//! Bytes that mostly count as numbers with a sign, such as those of a table with -1 for what has no
//! value, stay as they are.

use crate::dissolve::{Numbers, each_stmt};
use crate::infer::Facts;
use crate::ir::*;
use crate::sentinels::{Names, Place};
use crate::specialize::{Closed, MethodKey};
use hashbrown::HashMap;

/// The program with such bytes, or `None` where it has none.
pub fn improve(p: &Closed, _: &Facts) -> Option<Closed> {
    if !has_bytes(p) {
        return None;
    }
    let names = Names::new(p);
    let mut look = Look::new(p, &names);
    look.program();
    let found = look.found()?;
    let mut out = p.clone();
    let mut w = Writer { names: &names, found: &found, numbers: Numbers::take(&mut out) };
    w.program(&mut out);
    w.numbers.give_back(&mut out);
    out.settle();
    crate::infer::infer(&out).errors.is_empty().then_some(out)
}

/// Whether a value of the type has bytes in it.
fn has(ty: &Type) -> bool {
    match ty {
        Type::I8 => true,
        _ => ty.parts().iter().any(has),
    }
}

/// Whether the program works with bytes, and all of what it does with them can be seen.
fn has_bytes(p: &Closed) -> bool {
    let (mut found, mut whole) = (false, false);
    let mut see = |e: &Expr| {
        found |= has(&e.ty);
        whole |= matches!(&e.kind, ExprKind::Op(name, _) if name.starts_with("json."));
    };
    for m in p.methods.values() {
        walk(m.body.as_deref().unwrap_or_default(), &mut see, &mut |_| {});
    }
    p.statics.iter().filter_map(|s| s.init.as_ref()).for_each(|e| walk_expr(e, &mut see, &mut |_| {}));
    found && !whole
}

/// The type with bytes that have no sign.
fn unsigned(ty: &Type) -> Type {
    match ty {
        Type::I8 => Type::U8,
        _ => ty.map(&mut unsigned),
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
enum Key {
    Place(Place),
    Expr(ExprId),
}

/// What the program does with the bytes of a group.
#[derive(Clone, Copy, Default)]
struct Uses {
    /// How often it takes one for a number from 0 to 255.
    plain: u32,
    /// How often it takes one for a number with a sign.
    signed: u32,
    /// It says one of them as a negative number.
    below: bool,
    /// It does something with them that is not known here.
    other: bool,
}

/// The groups of bytes that are `u8`s, and what is to be done about it.
struct Found {
    keys: HashMap<Key, bool>,
    /// The bytes that are taken with their sign.
    signed: HashMap<ExprId, ()>,
}

impl Found {
    fn is(&self, key: &Key) -> bool {
        self.keys.get(key).copied().unwrap_or(false)
    }
}

/// The method that the code is in, and where what it returns and yields goes.
#[derive(Clone, Copy)]
struct Around<'k> {
    k: &'k MethodKey,
    result: Option<u32>,
    value: Option<u32>,
}

struct Look<'a> {
    p: &'a Closed,
    names: &'a Names<'a>,
    keys: HashMap<Key, u32>,
    parents: Vec<u32>,
    uses: Vec<Uses>,
    signed: Vec<ExprId>,
}

/// All bits of a number matter.
const ALL: u64 = u64::MAX;
const BYTE: u64 = 0xff;

/// The bits of what a sum or a product is made of that those of `mask` depend on.
fn below(mask: u64) -> u64 {
    if mask == 0 { 0 } else { ALL >> mask.leading_zeros() }
}

impl<'a> Look<'a> {
    fn new(p: &'a Closed, names: &'a Names<'a>) -> Look<'a> {
        Look { p, names, keys: HashMap::new(), parents: Vec::new(), uses: Vec::new(), signed: Vec::new() }
    }

    fn found(mut self) -> Option<Found> {
        let mut all = vec![Uses::default(); self.uses.len()];
        for i in 0..self.uses.len() {
            let (one, uses) = (self.root(i as u32) as usize, self.uses[i]);
            let sum = &mut all[one];
            sum.plain += uses.plain;
            sum.signed += uses.signed;
            sum.below |= uses.below;
            sum.other |= uses.other;
        }
        let keys: Vec<(Key, u32)> = self.keys.iter().map(|(k, i)| (k.clone(), *i)).collect();
        let keys: HashMap<Key, bool> = keys
            .into_iter()
            .map(|(k, i)| {
                let of = all[self.root(i) as usize];
                let signed = of.signed + u32::from(of.below);
                (k, !of.other && (signed == 0 || of.plain > signed))
            })
            .collect();
        let signed = self.signed.into_iter().map(|e| (e, ())).collect();
        keys.values().any(|is| *is).then_some(Found { keys, signed })
    }

    fn root(&mut self, mut i: u32) -> u32 {
        while self.parents[i as usize] != i {
            let up = self.parents[self.parents[i as usize] as usize];
            self.parents[i as usize] = up;
            i = up;
        }
        i
    }

    fn key(&mut self, key: Key) -> u32 {
        let next = self.parents.len() as u32;
        let i = *self.keys.entry(key).or_insert(next);
        if i == next {
            self.parents.push(next);
            self.uses.push(Uses::default());
        }
        i
    }

    /// What holds values of the type.
    fn place(&mut self, place: Place, ty: &Type) -> Option<u32> {
        let i = has(ty).then(|| self.key(Key::Place(place)))?;
        self.odd(ty, i);
        Some(i)
    }

    fn of(&mut self, e: &Expr) -> Option<u32> {
        let i = has(&e.ty).then(|| self.key(Key::Expr(e.id)))?;
        self.odd(&e.ty, i);
        Some(i)
    }

    /// The objects of a class with a kind of its own for bytes are not followed.
    fn odd(&mut self, ty: &Type, i: u32) {
        fn is(ty: &Type) -> bool {
            matches!(ty, Type::Class(_, args) if args.iter().any(has)) || ty.parts().iter().any(is)
        }
        if is(ty) {
            self.uses[i as usize].other = true;
        }
    }

    fn join(&mut self, a: Option<u32>, b: Option<u32>) {
        if let (Some(a), Some(b)) = (a, b) {
            let (a, b) = (self.root(a), self.root(b));
            self.parents[b as usize] = a;
        } else if let Some(one) = a.or(b) {
            // The other one is of a type that says nothing of bytes.
            self.uses[one as usize].other = true;
        }
    }

    fn other(&mut self, i: Option<u32>) {
        if let Some(i) = i {
            self.uses[i as usize].other = true;
        }
    }

    /// `e` is `null`, or of a type that holds what `to` does.
    fn goes(&mut self, e: &Expr, to: Option<u32>) {
        if !matches!(e.kind, ExprKind::Null) {
            let from = self.of(e);
            self.join(to, from);
        }
    }

    fn program(&mut self) {
        let p = self.p;
        for (name, c) in &p.classes {
            for f in &c.fields {
                self.place(Place::Field(name.clone(), f.name.clone()), &f.ty);
            }
            for constant in &c.constants {
                let to = (constant.class.as_ref().unwrap_or(name).clone(), constant.ctor.clone());
                self.given(&MethodKey::default(), &to, &constant.args);
            }
        }
        let nobody = MethodKey::default();
        for s in &p.statics {
            let place = self.place(Place::Field(s.class.clone(), s.name.clone()), &s.ty);
            if let Some(e) = &s.init {
                self.goes(e, place);
                self.expr(Around { k: &nobody, result: None, value: None }, e, ALL);
            }
        }
        for (k, m) in &p.methods {
            for x in &m.params {
                self.place(self.names.local(k, &x.name), &x.ty);
            }
            let result = self.place(Place::Result(self.names.group(k)), &m.ret);
            let around = Around { k, result, value: None };
            self.stmts(around, m.body.as_deref().unwrap_or_default());
        }
    }

    fn given(&mut self, k: &MethodKey, to: &MethodKey, args: &'a [Expr]) {
        let group = self.names.group(to);
        for (i, a) in args.iter().enumerate() {
            if has(&a.ty) {
                let param = self.key(Key::Place(Place::Param(group.clone(), i)));
                self.goes(a, Some(param));
            }
            self.expr(Around { k, result: None, value: None }, a, ALL);
        }
    }

    fn stmts(&mut self, around: Around, body: &'a [Stmt]) {
        body.iter().for_each(|s| self.stmt(around, s));
    }

    fn stmt(&mut self, around: Around, s: &'a Stmt) {
        match &s.kind {
            StmtKind::Let { name, ty, init } => {
                let place = self.place(self.names.local(around.k, name), ty);
                if let Some(e) = init {
                    self.goes(e, place);
                }
            }
            StmtKind::Each { name, ty, over, .. } => {
                let place = self.place(self.names.local(around.k, name), ty);
                self.goes(over, place);
            }
            StmtKind::Return(Some(e)) => self.goes(e, around.result),
            StmtKind::Yield(e) => self.goes(e, around.value),
            StmtKind::Construct { on: Type::Class(c, _), ctor, args } => {
                return self.given(around.k, &(c.clone(), ctor.clone()), args);
            }
            StmtKind::Try { resources, .. } => {
                for r in resources {
                    let place = self.place(self.names.local(around.k, &r.name), &r.ty);
                    self.goes(&r.init, place);
                }
            }
            _ => {}
        }
        let (mut exprs, mut stmts) = (Vec::new(), Vec::new());
        stmt_children(s, &mut |e| exprs.push(e), &mut |s| stmts.push(s));
        exprs.into_iter().for_each(|e| self.expr(around, e, ALL));
        stmts.into_iter().for_each(|s| self.stmt(around, s));
    }

    /// The byte is taken with its sign.
    fn with_sign(&mut self, e: &Expr) {
        if e.ty == Type::I8 {
            if let Some(i) = self.of(e) {
                self.uses[i as usize].signed += 1;
            }
            self.signed.push(e.id);
        } else {
            let of = self.of(e);
            self.other(of);
        }
    }

    fn plain(&mut self, i: Option<u32>) {
        if let Some(i) = i {
            self.uses[i as usize].plain += 1;
        }
    }

    /// `mask`: the bits of the value that make a difference to what is around it.
    fn expr(&mut self, around: Around, e: &'a Expr, mask: u64) {
        let here = self.of(e);
        let all = |look: &mut Self, of: &mut dyn Iterator<Item = &'a Expr>| {
            of.for_each(|e| look.expr(around, e, ALL));
        };
        match &e.kind {
            ExprKind::Int(n) => {
                if let Some(i) = here {
                    self.uses[i as usize].below |= *n < 0;
                }
            }
            ExprKind::Null
            | ExprKind::Bool(_)
            | ExprKind::Float(_)
            | ExprKind::Char(_)
            | ExprKind::Str(_)
            | ExprKind::Enum { .. } => {}
            ExprKind::Local(_) | ExprKind::This | ExprKind::Field { .. } | ExprKind::Static { .. } => {
                if here.is_some() {
                    let place = self.names.place(around.k, e).map(|p| self.key(Key::Place(p)));
                    self.join(here, place);
                }
                if let ExprKind::Field { obj, .. } = &e.kind {
                    self.expr(around, obj, ALL);
                }
            }
            ExprKind::Index { array, index } => {
                if here.is_some() {
                    self.goes(array, here);
                }
                self.expr(around, array, ALL);
                // One below zero is no place in an array.
                if let ExprKind::Cast(byte) = &index.kind
                    && byte.ty == Type::I8
                {
                    return self.expr(around, byte, BYTE);
                }
                self.expr(around, index, ALL);
            }
            ExprKind::Assign { target, value } => {
                let to = self.of(target);
                self.join(to, here);
                if to.is_some() || has(&value.ty) {
                    self.goes(value, to);
                }
                all(self, &mut [&**target, &**value].into_iter());
            }
            ExprKind::Update { target, op, value, .. } => {
                let to = self.of(target);
                self.join(to, here);
                let mut bits = ALL;
                match op {
                    BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::And | BinOp::Or | BinOp::Xor
                        if to.is_some() =>
                    {
                        bits = BYTE;
                    }
                    BinOp::Shl => {}
                    _ => self.other(to),
                }
                if value.ty == Type::I8 && bits == ALL {
                    self.with_sign(value);
                }
                self.expr(around, target, ALL);
                self.expr(around, value, bits);
            }
            ExprKind::Unary { op, e: of } => {
                if has(&of.ty) {
                    self.with_sign(of);
                }
                let bits = match op {
                    UnOp::BitNot => mask,
                    UnOp::Neg => below(mask),
                    UnOp::Not => ALL,
                };
                self.expr(around, of, bits);
            }
            ExprKind::Binary { op, l, r } => self.binary(around, *op, l, r, mask),
            ExprKind::Logic { l, r, .. } => all(self, &mut [&**l, &**r].into_iter()),
            ExprKind::Cond { c, t, e: other } => {
                for part in [t, other] {
                    if here.is_some() || has(&part.ty) {
                        self.goes(part, here);
                    }
                    self.expr(around, part, mask);
                }
                self.expr(around, c, ALL);
            }
            ExprKind::Cast(inner) => self.cast(around, e, inner, mask),
            ExprKind::Is { e: of, class } => {
                let i = self.of(of);
                self.other(i);
                if has(class) {
                    self.other(i);
                }
                self.expr(around, of, ALL);
            }
            ExprKind::Call { class, method, recv, args, .. } => {
                if here.is_some() {
                    let place = self.names.place(around.k, e).map(|p| self.key(Key::Place(p)));
                    self.join(here, place);
                }
                all(self, &mut recv.iter().map(|r| &**r));
                self.given(around.k, &(class.clone(), method.clone()), args);
            }
            ExprKind::New { ctor, args } => match &e.ty {
                Type::Class(c, _) => self.given(around.k, &(c.clone(), ctor.clone()), args),
                _ => {
                    self.other(here);
                    self.unknown(args);
                    all(self, &mut args.iter());
                }
            },
            ExprKind::Lambda { params, body, method } => {
                let to = match (&e.ty, method) {
                    (Type::Class(c, _), Some(m)) => Some(self.names.group(&(c.clone(), m.clone()))),
                    _ => None,
                };
                for (i, x) in params.iter().enumerate() {
                    let place = self.place(self.names.local(around.k, &x.name), &x.ty);
                    if place.is_some() {
                        let of = match &to {
                            Some(to) => Some(self.key(Key::Place(Place::Param(to.clone(), i)))),
                            None => here,
                        };
                        self.join(place, of);
                    }
                }
                // Where the type of the function says nothing of bytes, none of its results is followed.
                let result = match &to {
                    Some(to) => self.keys.get(&Key::Place(Place::Result(to.clone()))).copied(),
                    None => here,
                };
                self.stmts(Around { result, value: None, ..around }, body);
            }
            ExprKind::Op(name, args) => {
                self.op(name, args, here);
                all(self, &mut args.iter());
            }
            ExprKind::Concat(parts) => {
                parts.iter().filter(|x| has(&x.ty)).for_each(|x| self.with_sign(x));
                all(self, &mut parts.iter());
            }
            ExprKind::Match { subject, arms } => {
                let of = self.of(subject);
                let plain = |a: &Arm| a.pats.iter().all(|p| matches!(p, Pat::Default | Pat::Const(_)));
                if subject.ty != Type::I8 || !arms.iter().all(plain) {
                    self.other(of);
                }
                self.expr(around, subject, ALL);
                for arm in arms {
                    for pat in &arm.pats {
                        if let (Pat::Const(c), Some(of)) = (pat, of) {
                            let c = has(&c.ty).then(|| self.key(Key::Expr(c.id)));
                            if c.is_some() {
                                self.join(Some(of), c);
                            } else {
                                self.other(Some(of));
                            }
                        }
                    }
                    all(self, &mut arm.guard.iter());
                    self.stmts(Around { value: here, ..around }, &arm.body);
                }
            }
            ExprKind::NewArray(sizes) => all(self, &mut sizes.iter()),
            ExprKind::Items(items) => {
                for x in items {
                    if here.is_some() || has(&x.ty) {
                        self.goes(x, here);
                    }
                }
                all(self, &mut items.iter());
            }
        }
    }

    fn cast(&mut self, around: Around, e: &Expr, inner: &'a Expr, mask: u64) {
        match (has(&e.ty), has(&inner.ty)) {
            (true, true) => {
                let (to, from) = (self.of(e), self.of(inner));
                self.join(to, from);
            }
            (true, false) if !inner.ty.is_prim() && !matches!(inner.kind, ExprKind::Null) => {
                let to = self.of(e);
                self.other(to);
            }
            (false, true) if inner.ty != Type::I8 || !e.ty.is_prim() => {
                let from = self.of(inner);
                self.other(from);
            }
            // The character that a byte is has the number that it has without a sign.
            (false, true) if e.ty == Type::Char => {
                let from = self.of(inner);
                self.plain(from);
            }
            (false, true) if mask & !BYTE != 0 => self.with_sign(inner),
            _ => {}
        }
        let bits = match &e.ty {
            Type::I8 => mask & BYTE,
            Type::I16 | Type::Char => mask & 0xffff,
            Type::I32 => mask & 0xffff_ffff,
            Type::I64 if mask >> 31 != 0 => ALL,
            Type::I64 => mask,
            _ => ALL,
        };
        self.expr(around, inner, bits);
    }

    fn binary(&mut self, around: Around, op: BinOp, l: &'a Expr, r: &'a Expr, mask: u64) {
        let byte = |e: &'a Expr| match &e.kind {
            ExprKind::Cast(byte) if byte.ty == Type::I8 && e.ty.is_int() => Some(&**byte),
            _ => None,
        };
        let number = |e: &Expr| if let ExprKind::Int(n) = e.kind { Some(n) } else { None };
        if has(&l.ty) || has(&r.ty) {
            if matches!(op, BinOp::Eq | BinOp::Ne) {
                let (a, b) = (self.of(l), self.of(r));
                let null = [l, r].iter().any(|e| matches!(e.kind, ExprKind::Null));
                if !null {
                    self.join(a, b);
                }
            } else {
                [l, r].into_iter().filter(|e| has(&e.ty)).for_each(|e| self.with_sign(e));
            }
        }
        let (mut a, mut b) = (ALL, ALL);
        match op {
            BinOp::And => {
                let of = |e: &Expr| number(e).map_or(mask, |n| mask & n as u64);
                (a, b) = (of(r), of(l));
                for (x, n) in [(l, r), (r, l)] {
                    if let (Some(x), Some(0..=0xff)) = (byte(x), number(n)) {
                        let of = self.of(x);
                        self.plain(of);
                    }
                }
            }
            BinOp::Or | BinOp::Xor => (a, b) = (mask, mask),
            BinOp::Add | BinOp::Sub | BinOp::Mul => (a, b) = (below(mask), below(mask)),
            BinOp::Shl => {
                a = match number(r) {
                    Some(n @ 0..=31) => mask >> n,
                    _ => below(mask),
                }
            }
            BinOp::Shr | BinOp::UShr => {
                a = match number(r) {
                    Some(n @ 0..=31) if mask.leading_zeros() > 32 + n as u32 => mask << n,
                    _ => ALL,
                }
            }
            BinOp::Eq | BinOp::Ne => {
                if let (Some(x), Some(y)) = (byte(l), byte(r)) {
                    let (x, y) = (self.of(x), self.of(y));
                    self.join(x, y);
                    (a, b) = (BYTE, BYTE);
                }
                for (x, n, bits) in [(l, r, &mut a), (r, l, &mut b)] {
                    if byte(x).is_some() && number(n).is_some_and(|n| (-128..128).contains(&n)) {
                        *bits = BYTE;
                    }
                }
            }
            _ if above(op, l, r).is_some() => a = BYTE,
            _ => {}
        }
        self.expr(around, l, a);
        self.expr(around, r, b);
    }

    /// What becomes of bytes in an operation.
    fn op(&mut self, name: &str, args: &'a [Expr], here: Option<u32>) {
        match name {
            "needed" | "non_null" | "same_value" | "len" | "is_empty" | "list.push" | "list.get"
            | "list.set" | "list.new" | "list.clear" => {}
            "str.bytes" | "fs.read_bytes" => return self.plain(here),
            "str.from_bytes" | "digest.of" | "fs.write_bytes" | "fs.append_bytes" => {
                if name == "digest.of" {
                    self.plain(here);
                }
                for a in args {
                    let of = self.of(a);
                    self.plain(of);
                }
                return;
            }
            "array.text" => {
                if let Some(i) = self.of(&args[0]).filter(|_| args[0].ty == Type::Array(Box::new(Type::I8))) {
                    self.uses[i as usize].signed += 1;
                    self.signed.push(args[0].id);
                    return;
                }
                return self.unknown(args);
            }
            "array.len" | "array.copy" | "array.copy_of" | "array.copy_range" | "array.clone"
            | "array.fill" | "array.fill_range" | "array.equals" | "array.empty" => {}
            _ => {
                self.other(here);
                return self.unknown(args);
            }
        }
        let all: Vec<u32> = args.iter().filter_map(|a| self.of(a)).chain(here).collect();
        all.windows(2).for_each(|w| self.join(Some(w[0]), Some(w[1])));
    }

    /// Something takes the values as they are in Java.
    fn unknown(&mut self, args: &'a [Expr]) {
        args.iter().filter(|a| has(&a.ty)).for_each(|a| self.with_sign(a));
    }
}

/// `b >= 128` for `b < 0`, whether the byte has a sign.
fn above(op: BinOp, l: &Expr, r: &Expr) -> Option<BinOp> {
    let byte = matches!(&l.kind, ExprKind::Cast(b) if matches!(b.ty, Type::I8 | Type::U8) && l.ty.is_int());
    let ExprKind::Int(n) = r.kind else { return None };
    match (op, n) {
        (BinOp::Lt, 0) | (BinOp::Le, -1) if byte => Some(BinOp::Ge),
        (BinOp::Ge, 0) | (BinOp::Gt, -1) if byte => Some(BinOp::Lt),
        _ => None,
    }
}

struct Writer<'a> {
    names: &'a Names<'a>,
    found: &'a Found,
    numbers: Numbers,
}

impl Writer<'_> {
    fn typed(&self, ty: &mut Type, place: Place) {
        if self.found.is(&Key::Place(place)) {
            *ty = unsigned(ty);
        }
    }

    fn program(&mut self, out: &mut Closed) {
        for (name, c) in &mut out.classes {
            for f in &mut c.fields {
                self.typed(&mut f.ty, Place::Field(name.clone(), f.name.clone()));
            }
            let args = c.constants.iter_mut().flat_map(|c| &mut c.args);
            args.for_each(|e| rewrite(e, &mut |e| self.expr(&MethodKey::default(), e)));
        }
        for s in &mut out.statics {
            self.typed(&mut s.ty, Place::Field(s.class.clone(), s.name.clone()));
            s.init.iter_mut().for_each(|e| rewrite(e, &mut |e| self.expr(&MethodKey::default(), e)));
        }
        for (k, m) in &mut out.methods {
            for x in &mut m.params {
                self.typed(&mut x.ty, self.names.local(k, &x.name));
            }
            self.typed(&mut m.ret, Place::Result(self.names.group(k)));
            let Some(body) = &mut m.body else { continue };
            rewrite_stmts(body, &mut |e| self.expr(k, e));
            self.lets(k, body);
        }
    }

    /// The types of the locals that the statements name.
    fn lets(&self, k: &MethodKey, body: &mut [Stmt]) {
        each_stmt(body, &mut |s| match &mut s.kind {
            StmtKind::Let { name, ty, .. } | StmtKind::Each { name, ty, .. } => {
                self.typed(ty, self.names.local(k, name));
            }
            StmtKind::Try { resources, .. } => {
                resources.iter_mut().for_each(|r| self.typed(&mut r.ty, self.names.local(k, &r.name)));
            }
            _ => {}
        });
    }

    fn expr(&mut self, k: &MethodKey, e: &mut Expr) {
        let is = self.found.is(&Key::Expr(e.id));
        if is {
            e.ty = unsigned(&e.ty);
            if let ExprKind::Int(n) = &mut e.kind {
                *n &= 0xff;
            }
        }
        match &mut e.kind {
            ExprKind::Lambda { params, body, .. } => {
                for x in params {
                    self.typed(&mut x.ty, self.names.local(k, &x.name));
                }
                self.lets(k, body);
            }
            ExprKind::Match { arms, .. } => arms.iter_mut().for_each(|a| self.lets(k, &mut a.body)),
            ExprKind::Binary { op, l, r } => {
                let byte =
                    |e: &Expr| matches!(&e.kind, ExprKind::Cast(b) if b.ty == Type::U8 && e.ty.is_int());
                match op {
                    // `b & 0xff`
                    BinOp::And => {
                        let whole = |x: &Expr, n: &Expr| byte(x) && matches!(n.kind, ExprKind::Int(0xff));
                        let of = if whole(l, r) {
                            Some((**l).clone())
                        } else if whole(r, l) {
                            Some((**r).clone())
                        } else {
                            None
                        };
                        if let Some(of) = of.filter(|of| of.ty == e.ty) {
                            *e = of;
                            return;
                        }
                    }
                    BinOp::Eq | BinOp::Ne => {
                        let above = |x: &Expr, n: &mut Expr| {
                            if byte(x)
                                && let ExprKind::Int(n @ -128..0) = &mut n.kind
                            {
                                *n += 256;
                            }
                        };
                        above(l, r);
                        above(r, l);
                    }
                    _ => {
                        if byte(l)
                            && let Some(turned) = above(*op, l, r)
                        {
                            (*op, r.kind) = (turned, ExprKind::Int(128));
                        }
                    }
                }
            }
            ExprKind::Cast(inner) if e.ty == Type::U8 => {
                if let ExprKind::Int(n) = inner.kind {
                    e.kind = ExprKind::Int(n & 0xff);
                } else if let Some(short) = bits(inner) {
                    e.kind = short.kind;
                }
            }
            _ => {}
        }
        if is && self.found.signed.contains_key(&e.id) {
            let mut signed = Expr { id: self.numbers.id(), ty: Type::I8, line: e.line, kind: ExprKind::Null };
            std::mem::swap(&mut signed, e);
            e.kind = if signed.ty == Type::U8 {
                ExprKind::Cast(Box::new(signed))
            } else {
                e.ty = Type::Array(Box::new(Type::I8));
                ExprKind::Op("array.signed".into(), vec![signed])
            };
        }
    }
}

/// `a ^ b` of two bytes, for the bits of `(a & 0xff) ^ (b & 0xff)`.
fn bits(e: &Expr) -> Option<Expr> {
    // `whole`: what is above the lowest 8 bits makes a difference.
    fn go(e: &Expr, whole: bool) -> Option<Expr> {
        match &e.kind {
            ExprKind::Cast(byte) if byte.ty == Type::U8 => Some((**byte).clone()),
            ExprKind::Int(n) if !whole || (0..=0xff).contains(n) => {
                Some(Expr { ty: Type::U8, kind: ExprKind::Int(n & 0xff), ..e.clone() })
            }
            ExprKind::Binary { op, l, r } => {
                let r = match op {
                    BinOp::And | BinOp::Or | BinOp::Xor => Box::new(go(r, whole)?),
                    BinOp::Shr | BinOp::UShr | BinOp::Shl if matches!(r.kind, ExprKind::Int(0..=7)) => {
                        r.clone()
                    }
                    _ => return None,
                };
                let whole = match op {
                    BinOp::Shl if whole => return None,
                    BinOp::Shr | BinOp::UShr => true,
                    _ => whole,
                };
                let l = Box::new(go(l, whole)?);
                Some(Expr { ty: Type::U8, kind: ExprKind::Binary { op: *op, l, r }, ..e.clone() })
            }
            _ => None,
        }
    }
    // A number alone is one already.
    go(e, false).filter(|e| matches!(e.kind, ExprKind::Binary { .. }))
}
