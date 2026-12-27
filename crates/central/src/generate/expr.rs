//! Expressions: each becomes the leanest Rust that gives its value, and the places that hold a
//! value of their own, or take a loan, ask for the form they need.

/// The code as something that a method can be called on.
fn receiver(code: &str) -> String {
    match syn::parse_str::<syn::Expr>(code) {
        Ok(
            syn::Expr::Lit(_)
            | syn::Expr::Path(_)
            | syn::Expr::Field(_)
            | syn::Expr::Call(_)
            | syn::Expr::MethodCall(_)
            | syn::Expr::Index(_)
            | syn::Expr::Paren(_)
            | syn::Expr::Macro(_),
        ) => code.to_string(),
        _ => format!("({code})"),
    }
}

/// How a value is written for a field that is of a wider type.
type Turn = fn(&str) -> String;

/// What a field of a struct that is written out gets: an argument, or what it always has.
enum Filled {
    With(usize, Turn),
    Always(String),
}

use super::exceptions::Fate;
use super::numbers::undecided;
use super::unchanged::Held;
use super::*;
use crate::positions::Numbers;
use crate::unions::VALUE;

/// `x` in the form a larger expression can hold: with parentheses if it binds less tightly.
pub fn tight(code: &str, prec: u8, least: u8) -> String {
    // A field or a method is reached through a loan without a `*`.
    if least >= ATOM
        && let Some(name) = code.strip_prefix('*')
        && name.chars().all(|c| c.is_alphanumeric() || c == '_')
    {
        return name.to_string();
    }
    if prec < least { format!("({code})") } else { code.to_string() }
}

/// A number that is asked for its `min` or `max`: a loan has these as well, for other loans.
pub fn compared(code: &str, prec: u8) -> String {
    if code.starts_with('*') { format!("({code})") } else { tight(code, prec, ATOM) }
}

/// The bits of the number `e`, written as `code`, as a number of the type `unsigned`.
pub fn bits_of(e: &Expr, code: &(String, u8), unsigned: &str) -> String {
    match e.kind {
        ExprKind::Int(-1) => format!("{unsigned}::MAX"),
        ExprKind::Int(n) if n < 0 => format!("({n}_{}) as {unsigned}", unsigned.replace('u', "i")),
        _ => format!("{} as {unsigned}", tight(&code.0, code.1, AS)),
    }
}

/// Whether the code, which binds as tightly as `prec`, ends in a cast: a `<` after it starts the
/// arguments of a type.
pub fn ends_as_type(code: &str, prec: u8) -> bool {
    let mut code = code;
    while let Some(at) = code.strip_suffix("~*/").and_then(|c| c.rfind("/*~")) {
        code = &code[..at];
    }
    prec == AS
        || prec < AS
            && code.rsplit_once(" as ").is_some_and(|(_, last)| {
                last.starts_with(|c: char| c.is_ascii_lowercase())
                    && last.chars().all(|c| c.is_ascii_alphanumeric())
            })
}

/// Whether the code is a `None`, with or without the type of what is not there.
fn is_none(code: &str) -> bool {
    code == "None" || code.starts_with("None::<") && code.ends_with('>')
}

/// Whether `code` names `word` on its own.
pub fn mentions(code: &str, word: &str) -> bool {
    let is_name = |c: char| c.is_alphanumeric() || c == '_';
    code.match_indices(word).any(|(i, _)| {
        !code[..i].chars().next_back().is_some_and(|c| is_name(c) || c == '.' && !code[..i].ends_with(".."))
            && !code[i + word.len()..].chars().next().is_some_and(is_name)
    })
}

/// The words of the code that [`mentions`] finds in it.
pub fn words(code: &str) -> impl Iterator<Item = &str> {
    let each = code.split(|c: char| !(c.is_alphanumeric() || c == '_')).filter(|word| !word.is_empty());
    each.filter(|word| {
        let before = &code[..word.as_ptr() as usize - code.as_ptr() as usize];
        !before.ends_with('.') || before.ends_with("..")
    })
}

/// What [`mentions`] says of a code, for who asks for many words.
pub struct Words<'t> {
    code: &'t str,
    all: HashSet<&'t str>,
}

impl<'t> Words<'t> {
    pub fn of(code: &'t str) -> Words<'t> {
        Words { code, all: words(code).collect() }
    }

    pub fn has(&self, word: &str) -> bool {
        // One with a sign in it, such as `print!`, is not in the list as a whole.
        let sign = |c: char| !(c.is_alphanumeric() || c == '_');
        match word.split(sign).next() {
            Some(first) if first.len() < word.len() => mentions(self.code, word),
            _ => self.all.contains(word),
        }
    }
}

/// Whether `code` uses `root` as a whole, not just one of its fields.
fn whole(code: &str, root: &str) -> bool {
    let is_name = |c: char| c.is_alphanumeric() || c == '_';
    code.match_indices(root).any(|(i, _)| {
        if code[..i].chars().next_back().is_some_and(|c| is_name(c) || c == '.' && !code[..i].ends_with(".."))
        {
            return false;
        }
        let rest = &code[i + root.len()..];
        if rest.starts_with(is_name) {
            return false;
        }
        let Some(rest) = rest.strip_prefix('.') else { return true };
        rest.trim_start_matches(is_name).starts_with('(')
    })
}

fn root_name(code: &str) -> &str {
    let code = code.trim_start_matches(['&', '*', '(']).trim_start_matches("mut ");
    let end = code.find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(code.len());
    &code[..end]
}

/// Takes apart what `in_pool` writes: the statements that go first, and the place after them.
pub fn first_apart(code: &str) -> Option<(String, String)> {
    let (first, place) = code.strip_prefix("({ ")?.rsplit_once("; &")?;
    let (object, rest) = place.strip_prefix("mut ").unwrap_or(place).split_once(" })")?;
    object.starts_with("world.").then(|| (format!("{first}; "), format!("{object}{rest}")))
}

/// Whether working `arg` out while `place` is borrowed to be changed cannot be.
pub fn conflicts(place: &str, arg: &str) -> bool {
    let root = root_name(place);
    if root.is_empty() || !mentions(arg, root) {
        return false;
    }
    let indexed = place.contains(['[', '(']);
    let field = |code: &str| -> Option<String> {
        let rest = code.split_once(root)?.1.strip_prefix('.')?;
        Some(rest.split(|c: char| !(c.is_alphanumeric() || c == '_')).next()?.to_string())
    };
    let same = field(place).is_some_and(|f| mentions(arg, &format!("{root}.{f}")));
    whole(arg, root) || indexed && same || !place.contains('.')
}

/// Whether finding the object or array `e` takes nothing but fields and elements, none of which can be the
/// place `target` that gets another value: `grid[0]` for `grid[0][at]`.
fn only_leads(e: &Expr, target: &Expr) -> bool {
    let mut leads = true;
    let mut step = |e: &Expr| {
        leads &= match (&e.kind, &target.kind) {
            (ExprKind::Field { class, name, .. }, ExprKind::Field { class: of, name: given, .. }) => {
                (class, name) != (of, given)
            }
            (ExprKind::Index { array, .. }, ExprKind::Index { array: of, .. }) => array.ty != of.ty,
            (
                ExprKind::Field { .. }
                | ExprKind::Index { .. }
                | ExprKind::Static { .. }
                | ExprKind::Cast(_)
                | ExprKind::Local(_)
                | ExprKind::This
                | ExprKind::Enum { .. }
                | ExprKind::Int(_)
                | ExprKind::Char(_)
                | ExprKind::Str(_)
                | ExprKind::Binary { .. }
                | ExprKind::Unary { .. }
                | ExprKind::Is { .. }
                | ExprKind::Cond { .. },
                _,
            ) => true,
            (ExprKind::Op(op, args), _) => {
                crate::touches::reads(op) && !args.iter().any(|a| matches!(a.ty, Type::Array(_)))
            }
            _ => false,
        };
    };
    walk_expr(e, &mut step, &mut |_| {});
    leads
}

/// The name that the library has for a number.
fn known_number(text: &str, kind: &str) -> Option<(String, u8)> {
    use std::f64::consts::*;
    if kind == "f32" {
        let x = text.parse::<f32>().ok()?;
        let name =
            [(f32::MAX, "MAX"), (f32::MIN_POSITIVE, "MIN_POSITIVE")].iter().find(|(n, _)| *n == x.abs())?.1;
        return Some(if x == f32::MIN {
            ("f32::MIN".into(), ATOM)
        } else if x < 0.0 {
            (format!("-f32::{name}"), UNARY)
        } else {
            (format!("f32::{name}"), ATOM)
        });
    }
    let x = text.parse::<f64>().ok()?;
    let known = [
        (f64::MAX, "f64::MAX"),
        (f64::MIN_POSITIVE, "f64::MIN_POSITIVE"),
        (f64::EPSILON, "f64::EPSILON"),
        (PI, "std::f64::consts::PI"),
        (E, "std::f64::consts::E"),
        (TAU, "std::f64::consts::TAU"),
        (FRAC_PI_2, "std::f64::consts::FRAC_PI_2"),
        (FRAC_PI_4, "std::f64::consts::FRAC_PI_4"),
        (SQRT_2, "std::f64::consts::SQRT_2"),
        (LN_2, "std::f64::consts::LN_2"),
        (LN_10, "std::f64::consts::LN_10"),
    ];
    let name = known.iter().find(|(n, _)| *n == x.abs())?.1;
    Some(if x == -f64::MAX {
        ("f64::MIN".into(), ATOM)
    } else if x < 0.0 {
        (format!("-{name}"), UNARY)
    } else {
        (name.to_string(), ATOM)
    })
}

/// Whether evaluating `value` can change what `index` gives.
fn changes(value: &Expr, index: &Expr) -> bool {
    let mut names = Vec::new();
    let mut fields = false;
    walk_expr(
        index,
        &mut |e| match &e.kind {
            ExprKind::Local(n) => names.push(n.clone()),
            ExprKind::Field { .. } | ExprKind::Static { .. } | ExprKind::Index { .. } | ExprKind::Op(..) => {
                fields = true
            }
            _ => {}
        },
        &mut |_| {},
    );
    let mut found = fields;
    walk_expr(
        value,
        &mut |e| {
            if let ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } = &e.kind {
                found |= matches!(&target.kind, ExprKind::Local(n) if names.contains(n));
            }
        },
        &mut |_| {},
    );
    found
}

/// Whether working out `value` changes a local that `at` reads.
fn changes_local_of(value: &Expr, at: &Expr) -> bool {
    let given = crate::touches::assigned(value);
    let mut found = false;
    walk_expr(at, &mut |e| found |= matches!(&e.kind, ExprKind::Local(n) if given.contains(n)), &mut |_| {});
    found
}

impl Gen<'_> {
    pub fn own_val(&self, code: impl Into<String>, prec: u8, ty: Ty) -> Val {
        Val { code: code.into(), prec, mode: Mode::Own, ty, null: false, boxed: false }
    }

    /// The type of what a missing-able value holds.
    pub fn inner(&self, t: Ty) -> Ty {
        if *self.f.shape(t) == Shape::Opt { self.f.arg(t, 0) } else { t }
    }

    pub fn is_opt(&self, v: &Val) -> bool {
        v.null || *self.f.shape(v.ty) == Shape::Opt
    }

    pub fn is_text(&self, t: Ty) -> bool {
        matches!(self.f.shape(t), Shape::Str | Shape::Builder)
    }

    /// Whether a loan of a value of the type is of something else than what holds it: `&str` of a
    /// `String`, `&Path` of a `PathBuf`.
    pub fn is_lent_as(&self, t: Ty) -> bool {
        match self.f.shape(t) {
            Shape::Lib(name) => {
                crate::kinds::kind(name).is_some_and(|k| k.owned != k.lent)
                    || self.d.has(&Repair::Several(self.f.root(t.node)))
            }
            Shape::Guarded => self.d.has(&Repair::Several(self.f.root(t.node))),
            _ => self.is_text(t),
        }
    }

    // ---- values

    pub fn val(&mut self, e: &Expr, write: bool) -> Val {
        let v = self.val_there(e, write);
        self.as_int(v)
    }

    /// The same, but a `usize` stays one.
    pub fn val_there(&mut self, e: &Expr, write: bool) -> Val {
        self.doing.push(e.id);
        let v = self.val_as_is(e, write);
        let v = self.needed(v, e, write);
        self.doing.pop();
        if v.null { v } else { self.shared_text(v, Some(e), write) }
    }

    /// The text of a builder that several places share, in its pool: whoever asks for a builder wants
    /// that.
    fn shared_text(&mut self, v: Val, e: Option<&Expr>, write: bool) -> Val {
        if *self.f.shape(v.ty) != Shape::Builder || !self.pooled_node(v.ty) {
            return v;
        }
        self.world(if write { 2 } else { 1 });
        let pool = self.pool("String");
        let code = match e {
            Some(e) => self.in_pool(&pool, (v.code, v.prec), e, write),
            None => self.made_slot(&pool, &v.code, v.prec),
        };
        Val { code, prec: ATOM, mode: Mode::Place, ..v }
    }

    /// The builder itself, where `v` may only say which one of those that are shared it is.
    pub fn builder_there(&mut self, v: Val) -> Val {
        if v.null || *self.f.shape(v.ty) != Shape::Builder || !self.pooled_node(v.ty) {
            return v;
        }
        let known = self.which_builder(v.clone()).code == v.code;
        if known { self.shared_text(v, None, false) } else { v }
    }

    /// Which builder of the pool it is, for what keeps it or hands it on.
    pub fn which_builder(&mut self, v: Val) -> Val {
        if *self.f.shape(v.ty) != Shape::Builder || !self.pooled_node(v.ty) {
            return v;
        }
        let pool = format!("world.{}[", self.pool("String"));
        if let Some(id) = v.code.strip_prefix(&pool).and_then(|c| c.strip_suffix(".0]")) {
            return Val { code: id.to_string(), mode: Mode::Own, ..v };
        }
        // `{ first let found = id; &world.texts[found.0] }`
        let block = v.code.strip_prefix('(').and_then(|c| c.strip_suffix(')')).unwrap_or(&v.code);
        let id = block.rsplit_once(&pool).and_then(|(before, name)| {
            let name = name.strip_suffix(".0] }")?;
            let before = before.trim_end_matches("&mut ").trim_end_matches('&');
            let (first, id) = before.strip_prefix("{ ")?.rsplit_once(&format!("let {name} = "))?;
            let id = id.strip_suffix("; ")?;
            Some(if first.is_empty() { id.to_string() } else { format!("{{ {first}{id} }}") })
        });
        match id {
            Some(code) => {
                Val { prec: if code.starts_with('{') { BLOCK } else { ATOM }, code, mode: Mode::Own, ..v }
            }
            None => v,
        }
    }

    pub fn val_as_is(&mut self, e: &Expr, write: bool) -> Val {
        self.doing.push(e.id);
        let v = self.val_of(e, write);
        self.doing.pop();
        v
    }

    fn val_of(&mut self, e: &Expr, write: bool) -> Val {
        self.line = e.line;
        let top = std::mem::take(&mut self.top);
        let ty = self.f.of(e);
        self.can_fail(e);
        match &e.kind {
            ExprKind::Null => Val { null: true, ..self.own_val("None", ATOM, ty) },
            ExprKind::Bool(b) => self.own_val(b.to_string(), ATOM, ty),
            ExprKind::Int(n) => self.int(*n, &e.ty, ty),
            ExprKind::Float(s) => {
                let kind = if e.ty == Type::F32 { "f32" } else { "f64" };
                match s.as_str() {
                    "NaN" => self.own_val(format!("{kind}::NAN"), ATOM, ty),
                    "Infinity" | "inf" => self.own_val(format!("{kind}::INFINITY"), ATOM, ty),
                    "-Infinity" | "-inf" => self.own_val(format!("{kind}::NEG_INFINITY"), ATOM, ty),
                    _ if known_number(s, kind).is_some() => {
                        let (code, prec) = known_number(s, kind).expect("just asked");
                        self.own_val(code, prec, ty)
                    }
                    _ => {
                        let mut s = s.replace('E', "e");
                        if !s.contains(['.', 'e']) {
                            s.push_str(".0");
                        }
                        let prec = if s.starts_with('-') { UNARY } else { ATOM };
                        self.own_val(s, prec, ty)
                    }
                }
            }
            ExprKind::Char(c) => match char::from_u32(*c) {
                Some(c) => self.own_val(format!("'{}'", super::text::escape_char(c)), ATOM, ty),
                None => {
                    let code = self.error("half of a character outside the first 65,536");
                    self.own_val(code, ATOM, ty)
                }
            },
            ExprKind::Str(s) => self.own_val(super::text::literal(s), ATOM, ty),
            ExprKind::Local(n)
                if self.f.young.given.contains(&e.id)
                    && matches!(&e.ty, Type::Class(c, _) if self.is_shared(c)) =>
            {
                let v = self.local(n, false);
                self.own_val(format!("Rc::new({})", v.code), ATOM, ty)
            }
            ExprKind::Local(n) => {
                if self.locals.get(n).is_some_and(|l| l.closure) {
                    // Someone keeps it: it has to live where it can be shared.
                    self.repair(Repair::Own(self.method.clone(), n.clone()));
                }
                self.local(n, write)
            }
            ExprKind::This => self.this_val(ty, write),
            ExprKind::Field { obj, class, .. }
                if !matches!(obj.kind, ExprKind::This)
                    && self.p.classes.get(class).is_some_and(|c| !c.absent)
                    && self.p.made(class).next().is_none() =>
            {
                self.of_nobody(Some(obj), ty)
            }
            ExprKind::Field { obj, class, name } => {
                let v = self.field(e, obj, class, name, write);
                match first_apart(&v.code).filter(|_| top) {
                    Some((first, code)) => {
                        self.pre.push_str(&first);
                        Val { code, ..v }
                    }
                    None => v,
                }
            }
            ExprKind::Static { class, name } => self.static_place(class, name, write),
            ExprKind::Enum { class, name } => {
                let code = format!("{}::{}", self.type_name(class), camel(name));
                self.own_val(code, ATOM, ty)
            }
            ExprKind::Index { array, index } => {
                if let Some(v) = self.alias_val(e, write) {
                    return v;
                }
                let fate = self.element_fate(index);
                self.element(array, index, fate, "at", write)
            }
            ExprKind::Assign { target, value } => {
                if let Some((target, at)) = self.found_once(target, value, e) {
                    let code = self.assign(&target, value);
                    let v = self.val(&target, false);
                    let code_ = if self.is_copy(v.ty) { v.code.clone() } else { self.adapt_ref(&v, v.null) };
                    let mode = if self.is_copy(v.ty) { Mode::Own } else { Mode::Ref };
                    Val { code: format!("{{ {at}{code}; {code_} }}"), prec: BLOCK, mode, ..v }
                } else {
                    let code = self.error("an assignment whose value is used, to a place found by calls");
                    self.own_val(code, ATOM, ty)
                }
            }
            ExprKind::Update { target, op, value, at, post } => {
                let Some((target, first)) = self.found_once(target, value, e) else {
                    let code = self.error("a change whose value is used, of a place found by calls");
                    return self.own_val(code, ATOM, ty);
                };
                let code = self.update(&target, *op, value, at);
                let v = self.val(&target, false);
                // There is a number, if it is counted up.
                let v = self.solid(v, false);
                let text = if *post {
                    self.temps += 1;
                    let name = self.free_name("before");
                    format!("{{ {first}let {name} = {}; {code}; {name} }}", v.code)
                } else {
                    format!("{{ {first}{code}; {} }}", v.code)
                };
                Val { mode: Mode::Own, ..self.own_val(text, BLOCK, v.ty) }
            }
            ExprKind::Unary { op, e: inner } => match op {
                UnOp::Not => {
                    let code = self.negated(inner);
                    self.own_val(code.0, code.1, ty)
                }
                _ => {
                    let v = self.prim(inner);
                    if *op == UnOp::Neg && self.d.has(&Repair::Wrap(inner.id)) {
                        return self.own_val(format!("{}.wrapping_neg()", tight(&v.0, v.1, ATOM)), ATOM, ty);
                    }
                    if *op == UnOp::Neg && inner.ty.is_int() {
                        let code = self.operation(format!("-{}", tight(&v.0, v.1, UNARY)), inner);
                        return self.own_val(code, UNARY, ty);
                    }
                    let sign = if *op == UnOp::Neg { "-" } else { "!" };
                    self.own_val(format!("{sign}{}", tight(&v.0, v.1, UNARY)), UNARY, ty)
                }
            },
            ExprKind::Binary { op, l, r } => {
                let v = match self.whole_size(e) {
                    Some(v) => self.own_val(v.0, v.1, ty),
                    None => self.binary(*op, l, r, ty),
                };
                // What never comes to a value has none to compare.
                let ends = v.code.starts_with("unreachable!() ")
                    || v.code.ends_with(" unreachable!()") && crate::infer::pure(l);
                if ends { self.own_val("unreachable!()", ATOM, ty) } else { v }
            }
            ExprKind::Logic { and, l, r } => {
                if let Some(v) = self.with_there(e, ty) {
                    return v;
                }
                let (level, sign) = if *and { (45, "&&") } else { (40, "||") };
                let a = self.prim(l);
                let shown = self.there.len();
                self.shows_there(l, *and);
                let b = self.prim(r);
                self.there.truncate(shown);
                let decides = if *and { "false" } else { "true" };
                let (this, other) = (["true", "false"].contains(&a.0.as_str()), b.0 == *decides);
                if this {
                    let (code, prec) = if a.0 == decides { a } else { b };
                    return self.own_val(code, prec, ty);
                }
                if !other && ["true", "false"].contains(&b.0.as_str()) || a == b && crate::infer::pure(r) {
                    return self.own_val(a.0, a.1, ty);
                }
                if let Some((code, alone)) = super::matches::either(&a.0, &b.0, *and) {
                    return self.own_val(code, if alone { UNARY } else { level }, ty);
                }
                self.own_val(
                    format!("{} {sign} {}", tight(&a.0, a.1, level), tight(&b.0, b.1, level + 1)),
                    level,
                    ty,
                )
            }
            ExprKind::Cond { c, t, e: other } => self.conditional(c, t, other, ty, write),
            ExprKind::Cast(inner) => self.cast(e, inner, ty, write),
            ExprKind::Is { e: inner, class } => {
                let code = self.is(inner, class);
                self.own_val(code.0, code.1, ty)
            }
            ExprKind::Call { class, method, recv, args, direct, .. } => {
                self.call(e, class, method, recv.as_deref(), args, *direct, write, top)
            }
            ExprKind::New { ctor, args } => self.create(e, ctor, args),
            ExprKind::Lambda { .. } => {
                let code = self.closure_value(e);
                if self.f.is_pointer(ty) {
                    return self.own_val(code, BLOCK, ty);
                }
                self.own_val(format!("Rc::new({code})"), ATOM, ty)
            }
            ExprKind::Op(name, args) => {
                if matches!(name.as_str(), "math.min" | "math.max")
                    && let Some(v) = self.whole_size(e)
                {
                    return self.own_val(v.0, v.1, ty);
                }
                self.top = top;
                let v = self.op(e, name, args, write);
                self.top = false;
                // A list that is made here goes where its kind lives.
                if v.mode == Mode::Own && v.code.ends_with(".collect::<Vec<_>>()") && self.pooled_node(v.ty) {
                    return self.made(v.code, v.ty);
                }
                if takes_element(name) && matches!(v.mode, Mode::Own | Mode::Place) && self.f.null(v.ty) {
                    Val { boxed: self.in_box(v.ty, v.null), ..v }
                } else {
                    v
                }
            }
            ExprKind::Concat(parts) => {
                let code = self.format_macro("format!", &parts.iter().collect::<Vec<_>>(), "");
                self.own_val(code, ATOM, ty)
            }
            ExprKind::Match { subject, arms } => {
                let code = self.match_value(e, subject, arms, ty);
                self.made_as(code, BLOCK, ty, self.f.null(ty))
            }
            ExprKind::NewArray(dims) => {
                // Java has all sizes, the outer one first, before it makes anything.
                let ordered = dims.iter().filter(|d| !crate::infer::pure(d)).count() > 1;
                if !ordered {
                    let code = self.new_array(e.id, dims, ty);
                    return self.made(code, ty);
                }
                let mut before = String::new();
                let mut names = Vec::new();
                let mut sizes = dims.clone();
                for (i, d) in sizes.iter_mut().enumerate() {
                    let rust = self.free_name("size");
                    before.push_str(&format!("let {rust} = {};\n", self.prim(d).0));
                    self.names_used.insert(rust.clone());
                    let core = format!("(size {i})");
                    let t = self.f.of(d);
                    self.locals
                        .insert(core.clone(), Local { declared: true, ..Local::new(&rust, Mode::Own, t) });
                    d.kind = ExprKind::Local(core);
                    names.push(rust);
                }
                let code = self.new_array(e.id, &sizes, ty);
                names.iter().for_each(|n| {
                    self.names_used.remove(n);
                });
                self.made(format!("{{\n{before}{code}\n}}"), ty)
            }
            ExprKind::Items(items) => {
                let elem = self.f.arg(ty, 0);
                let items: Vec<String> = items.iter().map(|i| self.own(i, elem)).collect();
                let vec = if self.f.length(ty).is_some() { "" } else { "vec!" };
                self.made(format!("{vec}[{}]", items.join(", ")), ty)
            }
        }
    }

    /// An element of a list or an array. Where something sees that there is none, the helper `get`
    /// looks for it, or `get`_mut.
    pub fn element(&mut self, items: &Expr, index: &Expr, fate: Fate, get: &'static str, write: bool) -> Val {
        let a = self.container(items, write);
        let at = self.index(index);
        if !write && let Some(v) = self.part_of_text(items, &a, index, &at, fate) {
            return v;
        }
        let v = if a.code.starts_with("self.") && self.writes_this(index) {
            // `self.rows[self.next()]`: the object changes before anything of it is lent.
            let name = self.free_name("at");
            let v = self.element_at(a, name.clone(), fate, get, write);
            let (loan, mode) = match v.mode {
                Mode::Place if self.is_copy(v.ty) => ("", Mode::Own),
                Mode::Place if write => ("&mut ", Mode::Mut),
                Mode::Place => ("&", Mode::Ref),
                mode => ("", mode),
            };
            Val { code: format!("{{ let {name} = {at}; {loan}{} }}", v.code), prec: BLOCK, mode, ..v }
        } else {
            self.element_at(a, at, fate, get, write)
        };
        if !self.holds_parts(items) {
            return v;
        }
        // The element is a loan itself.
        match v.mode {
            Mode::Ref => Val { code: format!("*{}", v.code), prec: UNARY, ..v },
            _ => Val { mode: Mode::Ref, ..v },
        }
    }

    /// `line.split(',').nth(2).unwrap()`, for one of the parts that nobody has a list of.
    fn part_of_text(&mut self, e: &Expr, a: &Val, index: &Expr, at: &str, fate: Fate) -> Option<Val> {
        let parts = super::ops::parts_of_text(e, &a.code)?;
        let elem = self.f.arg(a.ty, 0);
        let class = self.failure_class("ArrayIndex");
        let ends = matches!(fate, Fate::Bare | Fate::End);
        if self.f.null(elem) || !ends && self.is_told(&class) {
            return None;
        }
        let option = if matches!(index.kind, ExprKind::Int(0)) {
            // The first part is there, whatever is at the end.
            let whole = parts.rfind(".trim_end_matches(").and_then(|from| {
                let rest = &parts[from + ".trim_end_matches".len()..];
                let (mark, rest) = rest.split_at(closing(rest)? + 1);
                (rest.strip_prefix(".split") == Some(mark)).then(|| format!("{}{rest}", &parts[..from]))
            });
            format!("{}.next()", whole.as_deref().unwrap_or(parts))
        } else {
            format!("{parts}.nth({at})")
        };
        let code = if ends {
            self.panics = true;
            format!("{option}.unwrap()")
        } else {
            self.or_failure(option, fate, &class, None)
        };
        Some(Val { code, prec: ATOM, mode: Mode::Ref, ty: elem, null: false, boxed: false })
    }

    fn element_at(&mut self, a: Val, at: String, fate: Fate, get: &'static str, write: bool) -> Val {
        let elem = self.f.arg(a.ty, 0);
        let null = self.f.null(elem);
        let boxed = self.in_box(elem, null);
        if matches!(fate, Fate::Bare | Fate::End) {
            let list = tight(&a.code, a.prec, ATOM);
            // A vector is borrowed before the index is worked out, an array after it.
            let lent = write && self.f.length(a.ty).is_none() && conflicts(&format!("{list}["), &at);
            if lent && !null && !boxed && !self.is_copy(elem) {
                let name = self.free_name("at");
                let code = format!("({{ let {name} = {at}; &mut {list}[{name}] }})");
                return Val { code, prec: ATOM, mode: Mode::Mut, ty: elem, null, boxed };
            }
            let code = format!("{list}[{at}]");
            return Val { code, prec: ATOM, mode: Mode::Place, ty: elem, null, boxed };
        }
        let (before, at) = if write && conflicts(&a.code, &at) {
            let name = self.free_name("index");
            (format!("let {name} = {at}; "), name)
        } else {
            (String::new(), at)
        };
        let through = self.pooled_node(a.ty);
        let class = self.failure_class(if get == "at" { "ArrayIndex" } else { "Index" });
        // The helper says which index it was.
        let told = self.is_told(&class);
        // The helpers take slices, which a `VecDeque` is none of.
        let deque = told && *self.f.shape(a.ty) == Shape::Deque;
        if told {
            self.helpers.insert(match (deque, write) {
                (true, _) => "no_element",
                (_, true) => "at_mut",
                _ => "at",
            });
        }
        let (code, mode) = if deque {
            let (own, mode) = if write { ("get_mut", Mode::Mut) } else { ("get", Mode::Ref) };
            let list = tight(&a.code, a.prec, ATOM);
            let length = if write { "length".to_string() } else { format!("{list}.len()") };
            let code = format!("{list}.{own}({at}).ok_or_else(|| no_element({at}, {length}))");
            let code = if write { format!("{{ let length = {list}.len(); {code} }}") } else { code };
            (code, mode)
        } else if !told {
            let (own, mode) = if write { ("get_mut", Mode::Mut) } else { ("get", Mode::Ref) };
            (format!("{}.{own}({at})", tight(&a.code, a.prec, ATOM)), mode)
        } else if write {
            let list = if through { format!("&mut {}", a.code) } else { self.adapt_mut(a, false) };
            (format!("at_mut({list}, {at})"), Mode::Mut)
        } else {
            let list = if through { format!("&{}", a.code) } else { self.adapt_ref(&a, false) };
            (format!("at({list}, {at})"), Mode::Ref)
        };
        let code = if told {
            self.settle(code, fate, &class).0
        } else {
            self.or_failure(code, fate, &class, Some("\"an index out of bounds\"".into()))
        };
        let code = if before.is_empty() { code } else { format!("{{ {before}{code} }}") };
        if null || self.is_copy(elem) {
            // The place itself, behind the loan.
            let code = format!("*{code}");
            return Val { code, prec: UNARY, mode: Mode::Place, ty: elem, null, boxed };
        }
        Val { code, prec: ATOM, mode, ty: elem, null, boxed: false }
    }

    /// Writes to an element that may not be there. Java has the value before it looks for the
    /// place, and Rust the place before it has the value, unless that is said.
    pub fn store_checked(
        &mut self,
        items: &Expr,
        index: &Expr,
        fate: Fate,
        get: &'static str,
        code: String,
        value: &Expr,
    ) -> String {
        let a = self.container(items, true);
        let i = self.index(index);
        let ahead = !crate::infer::pure(index) || !crate::infer::pure(value) && changes(value, index);
        let name = self.free_name("at");
        let at = if ahead { name.clone() } else { i.clone() };
        let place = self.element_at(a, at, fate, get, true);
        let place = if place.mode == Mode::Mut { format!("*{}", place.code) } else { place.code };
        if ahead {
            return format!("{{ let {name} = {i}; {place} = {code}; }}");
        }
        format!("{place} = {code}")
    }

    /// A container just made: in its pool, if that is where its kind lives.
    pub fn made(&mut self, code: String, ty: Ty) -> Val {
        if !self.pooled_node(ty) {
            return self.own_val(code, ATOM, ty);
        }
        let inner = self.container_ty(ty);
        self.world(2);
        let text = if mentions(&code, "world") {
            let name = self.free_name("made");
            let (push, id) = self.add_to_pool(&inner, &name);
            format!("{{ let {name} = {code}; {push}{id} }}")
        } else {
            let (push, id) = self.add_to_pool(&inner, &code);
            format!("{{ {push}{id} }}")
        };
        self.own_val(text, BLOCK, ty)
    }

    /// The container that `e` gives, itself: through its pool where it lives in one.
    pub fn container(&mut self, e: &Expr, write: bool) -> Val {
        let through = {
            let t = self.f.of(e);
            self.pooled_node(t) && *self.f.shape(t) != Shape::Builder
        };
        let v = self.val(e, write && !through);
        let v = self.solid(v, write && !through);
        let v = self.collected_as(v);
        if !through {
            return v;
        }
        let inner = self.container_ty(v.ty);
        let pool = self.pool(&inner);
        self.world(if write { 2 } else { 1 });
        Val {
            code: self.in_pool(&pool, (v.code, v.prec), e, write),
            prec: ATOM,
            mode: Mode::Place,
            null: false,
            boxed: false,
            ty: v.ty,
        }
    }

    fn int(&mut self, n: i64, kind: &Type, ty: Ty) -> Val {
        let named = match (kind, n) {
            (Type::I32, -2_147_483_648) => Some("i32::MIN"),
            (Type::I32, 2_147_483_647) => Some("i32::MAX"),
            (Type::I64, i64::MIN) => Some("i64::MIN"),
            (Type::I64, i64::MAX) => Some("i64::MAX"),
            _ => None,
        };
        let text = match (named, kind) {
            (Some(n), _) => return self.own_val(n, ATOM, ty),
            (_, Type::F32 | Type::F64) => format!("{n}.0"),
            _ if n.unsigned_abs() >= 100_000 => grouped(n),
            _ => n.to_string(),
        };
        self.own_val(text, if n < 0 { UNARY } else { ATOM }, ty)
    }

    pub fn touch_local(&mut self, n: &str) {
        let Some(l) = self.locals.get(n) else { return };
        let (mode, param) = (l.mode, l.param);
        let key = (self.method.clone(), n.to_string());
        match mode {
            Mode::Own | Mode::Place => self.d.changed |= self.d.mutable_locals.insert(key),
            Mode::Ref => match param {
                Some(i) => {
                    let key = (self.group.clone(), i.to_string());
                    self.d.changed |= self.d.mutable_params.insert(key);
                }
                None if let Some(given) = l.given => self.d.changed |= self.d.mutable_given.insert(given),
                None => self.d.changed |= self.d.exclusive_locals.insert(key),
            },
            // What an `Option` holds is lent again from a place that can change.
            Mode::Mut if l.null => self.d.changed |= self.d.mutable_locals.insert(key),
            Mode::Mut => {}
        }
    }

    pub fn local(&mut self, n: &str, write: bool) -> Val {
        if let Some(l) = self.narrow.get(n).cloned() {
            if write {
                match l.mode {
                    Mode::Ref => {
                        let key = (self.method.clone(), format!("{n}?"));
                        self.d.changed |= self.d.exclusive_locals.insert(key);
                    }
                    Mode::Own | Mode::Place => {
                        let key = (self.method.clone(), format!("{n}?"));
                        self.d.changed |= self.d.mutable_locals.insert(key);
                    }
                    Mode::Mut => {}
                }
            }
            return self.local_val(&l);
        }
        let Some(l) = self.locals.get(n).cloned() else {
            let code = self.error(format!("the local {n} is not known here"));
            let ty = self.f.locals[&(self.method.clone(), n.to_string())];
            return self.own_val(code, ATOM, ty);
        };
        if l.object {
            self.need_place(self.group.clone(), l.param);
        }
        if let Some((k, v)) = &l.entry {
            let mut part =
                |l: &Local| if self.is_copy(l.ty) { l.rust.clone() } else { self.cloned(&l.rust, l.ty) };
            let code = format!("({}, {})", part(k), part(v));
            return self.own_val(code, ATOM, self.f.locals[&(self.method.clone(), n.to_string())]);
        }
        // A small object that is still filled in is no copy of another one.
        let object = |c: &String| self.family(c).copy && self.family(c).form != Form::Constants;
        if write && (!self.is_copy(l.ty) || matches!(self.f.shape(l.ty), Shape::Class(c) if object(c))) {
            self.touch_local(n);
        }
        self.local_val(&l)
    }

    pub fn local_val(&self, l: &Local) -> Val {
        if l.size {
            return Val { null: l.null, ..self.own_val(&l.rust, ATOM, self.f.size(l.ty)) };
        }
        let mode = if l.mode == Mode::Own { Mode::Place } else { l.mode };
        let prec = if l.rust.starts_with(['*', '&']) { UNARY } else { ATOM };
        Val { code: l.rust.clone(), prec, mode, ty: l.ty, null: l.null, boxed: l.boxed }
    }

    pub fn this_val(&mut self, ty: Ty, write: bool) -> Val {
        let (code, mode) = match self.this {
            This::Borrowed if self.pooled(&self.this_class.clone()) => {
                self.need_place(self.group.clone(), None);
                ("self", Mode::Own)
            }
            This::Borrowed => {
                if write {
                    self.d.changed |= self.d.mutable_self.insert(self.group.clone());
                }
                ("self", if self.d.mutable_self.contains(&self.group) { Mode::Mut } else { Mode::Ref })
            }
            This::Copied => ("self", Mode::Place),
            This::Taken => {
                if write {
                    self.d.changed |= self.d.mutable_self.insert(self.group.clone());
                }
                ("self", Mode::Place)
            }
            This::Lent => {
                return Val {
                    code: "*self".into(),
                    prec: UNARY,
                    mode: Mode::Place,
                    ty,
                    null: false,
                    boxed: false,
                };
            }
            This::Index => ("self", Mode::Own),
            This::Built => {
                self.this_changed |= write;
                ("this", Mode::Place)
            }
            This::BuiltIndex => ("this", Mode::Own),
            This::Fields | This::None => {
                let code = self.error("an object used before it has its fields");
                return self.own_val(code, ATOM, ty);
            }
        };
        Val { code: code.into(), prec: ATOM, mode, ty, null: false, boxed: false }
    }

    /// The object `e`, as what its fields can be read from: `x`, `self`, `world.units[x]`.
    pub fn object(&mut self, e: &Expr, class: &str, write: bool) -> String {
        if self.pooled(class) {
            if let Some(object) = self.lent_object(e, write) {
                return object;
            }
            let v = self.val(e, false);
            let v = self.solid(v, false);
            self.world(if write { 2 } else { 1 });
            let name = self.type_name(class);
            let pool = self.pool(&name);
            return self.in_pool(&pool, (v.code, v.prec), e, write);
        }
        let v = self.val(e, write);
        let v = self.solid(v, write);
        tight(&v.code, v.prec, ATOM)
    }

    /// The object in a pool that `e`, written as `index`, says the place of. Where working that out
    /// changes the world, or looks into a pool that is lent to be changed, it goes before the loan.
    pub fn in_pool(&mut self, pool: &str, index: (String, u8), e: &Expr, write: bool) -> String {
        let (index, prec) = index;
        let within = write && (index.contains(&format!("world.{pool}[")) || whole(&index, "world"));
        if !within && (!mentions(&index, "world") || !index.contains('(') || !self.changes_world(e)) {
            return Self::slot(pool, &index, prec);
        }
        let (first, index) = first_apart(&index).unwrap_or((String::new(), index));
        let name = match &e.kind {
            ExprKind::Field { name, .. } if within => self.free_name(&snake(name)),
            _ => self.free_name("found"),
        };
        self.names_used.insert(name.clone());
        let loan = if write { "&mut " } else { "&" };
        format!("({{ {first}let {name} = {index}; {loan}world.{pool}[{name}.0] }})")
    }

    /// Whether working out `e` runs something that takes the world to change it.
    pub fn changes_world(&self, e: &Expr) -> bool {
        let pooled = |e: &Expr| self.f.exprs[e.id as usize].is_some_and(|t| self.pooled_node(t));
        let mut found = self.gives_world(e);
        walk_expr(
            e,
            &mut |e| {
                found |= match &e.kind {
                    ExprKind::Op(name, _) => name == "call" || pooled(e),
                    ExprKind::NewArray(_) | ExprKind::Items(_) => pooled(e),
                    _ => false,
                }
            },
            &mut |_| {},
        );
        found
    }

    /// Whether working out `e` calls a method that gets the world to change it.
    pub fn gives_world(&self, e: &Expr) -> bool {
        let mut found = false;
        walk_expr(
            e,
            &mut |e| {
                found |= match &e.kind {
                    ExprKind::Call { class, method, direct: true, .. } => {
                        self.world_of(&(class.clone(), method.clone())) == 2
                    }
                    ExprKind::Call { class, method, .. } => self
                        .p
                        .targets(class, method)
                        .into_iter()
                        .any(|(_, o)| self.world_of(&(o, method.clone())) == 2),
                    ExprKind::New { ctor, .. } => matches!(&e.ty, Type::Class(c, _)
                        if !self.is_exception(c)
                            && (self.pooled(c) || self.world_of(&(c.clone(), ctor.clone())) == 2)),
                    _ => false,
                }
            },
            &mut |_| {},
        );
        found
    }

    fn field(&mut self, e: &Expr, obj: &Expr, class: &str, name: &str, write: bool) -> Val {
        if matches!(obj.kind, ExprKind::This)
            && let Some(l) = self.built.get(name).cloned()
        {
            if let Some(v) = self.alias_val(e, write) {
                return v;
            }
            let held = !matches!(self.this, This::None | This::Fields)
                && (self.varied(class, name) || self.family(class).form == Form::Enum);
            if write && (l.mode == Mode::Own && !self.is_copy(l.ty) || held) {
                let key = (self.method.clone(), format!("this.{name}"));
                self.d.changed |= self.d.mutable_locals.insert(key);
                if held {
                    // The object is lent to be changed, as for any other of its fields.
                    self.object(obj, class, true);
                }
            }
            return self.local_val(&l);
        }
        if let Some(v) = self.alias_val(e, write) {
            return v;
        }
        if let ExprKind::Local(n) = &obj.kind
            && let Some(l) = self
                .narrow
                .get(n)
                .or(self.locals.get(n))
                .and_then(|l| l.fields.as_ref())
                .and_then(|f| f.get(name))
                .cloned()
        {
            if write && !self.is_copy(l.ty) {
                let key = (self.method.clone(), format!("{n}.{name}"));
                self.d.changed |= self.d.exclusive_locals.insert(key);
            }
            return self.local_val(&l);
        }
        let (ty, null) = self.repr_of_field(class, name);
        let form = self.family(class).form;
        if self.plan.lends(class, name) {
            if write {
                self.repair(Repair::Held(class.to_string(), name.to_string()));
            }
            let code = format!("{}.{}", self.object(obj, class, false), self.field_name(class, name));
            return Val { code, prec: ATOM, mode: Mode::Ref, ty, null, boxed: false };
        }
        if self.is_exception(class) {
            let base = self.object(obj, class, false);
            self.want(Wanted::Accessor(class.to_string(), name.to_string()));
            let mode = if self.is_copy(ty) { Mode::Own } else { Mode::Ref };
            return Val {
                code: format!("{base}.{}()", snake(name)),
                prec: ATOM,
                mode,
                ty,
                null,
                boxed: false,
            };
        }
        // What several kinds have is asked for as where each kind's own is not a struct.
        if self.family(class).parts
            && (form == Form::Enum || self.varied(class, name))
            && let members = self.members_of(class)
            && members.len() < 2
        {
            let kind = members.into_iter().next().unwrap_or_else(|| class.to_string());
            let base = self.object(obj, class, write);
            self.want(Wanted::Part(kind.clone(), write));
            let part = self.part_accessor(&kind, write);
            let (code, boxed) = (format!("{base}.{part}().{}", snake(name)), self.field_boxed(class, name));
            return Val { code, prec: ATOM, mode: Mode::Place, ty, null, boxed };
        }
        match form {
            Form::Struct | Form::Flat => {
                if self.varied(class, name) && !write {
                    // No pattern has taken the object apart here.
                    let base = self.object(obj, class, false);
                    self.want(Wanted::Accessor(class.to_string(), name.to_string()));
                    let mode = if self.is_copy(ty) { Mode::Own } else { Mode::Ref };
                    let name = self.accessor_name(class, name);
                    let code = format!("{base}.{name}()");
                    return Val { code, prec: ATOM, mode, ty, null, boxed: false };
                }
                if self.varied(class, name) {
                    let family = self.family(class).name.clone();
                    self.repair(Repair::Level(family, snake(name)));
                }
                let boxed = self.field_boxed(class, name);
                let mut base = self.object(obj, class, write);
                // A field needs no copy of the whole.
                if !write && let Some(loan) = base.strip_suffix(".copied().unwrap()") {
                    base = format!("{loan}.unwrap()");
                }
                let code = format!("{base}.{}", self.field_name(class, name));
                Val { code, prec: ATOM, mode: Mode::Place, ty, null, boxed }
            }
            Form::Enum | Form::Constants => {
                if write && form == Form::Enum && self.is_copy(ty) {
                    let family = self.family(class).name.clone();
                    self.repair(Repair::Level(family, snake(name)));
                }
                if write && form == Form::Enum && !self.is_copy(ty) {
                    let base = self.object(obj, class, true);
                    self.want(Wanted::MutAccessor(class.to_string(), name.to_string()));
                    let name = self.accessor_name(class, name);
                    return Val {
                        code: format!("{base}.{name}_mut()"),
                        prec: ATOM,
                        mode: Mode::Mut,
                        ty,
                        null,
                        boxed: false,
                    };
                }
                // Each use of a constant's field makes its value anew.
                if form == Form::Constants && (write && !self.is_copy(ty) || self.pooled_node(ty)) {
                    let code = self
                        .error(format!("the field {name} of an enum's constants, which the program changes"));
                    return self.own_val(code, ATOM, ty);
                }
                let base = self.object(obj, class, false);
                self.want(Wanted::Accessor(class.to_string(), name.to_string()));
                let pattern = matches!(self.f.shape(ty), Shape::Lib(of) if of == "Pattern");
                let own = self.is_copy(ty) || form == Form::Constants && !pattern;
                let name = self.accessor_name(class, name);
                let mode = if own { Mode::Own } else { Mode::Ref };
                Val { code: format!("{base}.{name}()"), prec: ATOM, mode, ty, null, boxed: false }
            }
        }
    }

    /// The function that finds what only the kind `class` of the objects has.
    pub fn part_accessor(&mut self, class: &str, write: bool) -> String {
        let scope = self.type_name(class);
        let base = snake(&self.variant(class));
        let name = self.function_name(&scope, &format!("part {class}"), &base, "own");
        if write { format!("{name}_mut") } else { name }
    }

    /// The struct with what only the kind `class` of the objects has.
    pub fn part_name(&self, class: &str) -> String {
        let (own, name) = (self.variant(class), self.type_name(class));
        let family = self.family_index(class);
        let of_others = self
            .plan
            .families
            .iter()
            .enumerate()
            .any(|(i, f)| i != family && f.parts && f.members.iter().any(|m| self.variant(m) == own));
        // Handles of objects and kinds are called that.
        let other = own.ends_with("Id") || own.ends_with("Kind") || super::TAKEN.contains(&own.as_str());
        if of_others || other || self.names.values().any(|n| *n == own) {
            format!("{name}{own}")
        } else {
            own
        }
    }

    /// Whether a variant of the family's kind holds the field.
    pub fn varied(&self, class: &str, name: &str) -> bool {
        self.plan.varied.contains(&(class.to_string(), name.to_string()))
    }

    pub fn accessor_name(&mut self, class: &str, name: &str) -> String {
        let scope = self.type_name(class);
        let more = snake(&self.p.classes[class].short.clone());
        // The value of a member of a union: `thing.text()`.
        let alone = self.holds_one(class);
        let base = if alone { more.clone() } else { snake(name) };
        self.function_name(&scope, &format!("field {class} {name}"), &base, &more)
    }

    /// The name of a field in its struct; two classes of a flat family can both have an `x`.
    pub fn field_name(&mut self, class: &str, name: &str) -> String {
        let family = self.family(class);
        if family.form != Form::Flat || self.varied(class, name) {
            return snake(name);
        }
        // What one kind of object holds, among the fields of all: by what it is.
        let holds = self.p.classes[class].source.is_some() && name == VALUE;
        let mut base = snake(if holds { &self.p.classes[class].short } else { name });
        let ty = self.f.fields[&(class.to_string(), name.to_string())];
        if base == "kind" {
            // The struct says by that name which kind of object it is.
            base = match self.f.shape(ty) {
                Shape::Prim(_) => "kind_id",
                Shape::Str => "kind_name",
                _ => "its_kind",
            }
            .to_string();
        }
        let classes = family.classes.clone();
        // The same name with the same type is one field; no object has both.
        let mut with: Vec<String> =
            classes.into_iter().filter(|c| self.p.classes[c].fields.iter().any(|f| f.name == name)).collect();
        with.sort_by_key(|c| self.p.classes[c].order());
        let null = |g: &Self, c: &str, t: Ty| {
            g.f.null(t) || g.plan.optional.contains(&(c.to_string(), name.to_string()))
        };
        let nulls = null(self, class, ty);
        let mine = self.ty_with(ty, nulls);
        let same = with.iter().position(|c| {
            let other = self.f.fields[&(c.clone(), name.to_string())];
            c == class || !self.p.extends(class, c) && self.ty_with(other, null(self, c, other)) == mine
        });
        match same {
            Some(0) | None => base,
            Some(i) => format!("{}_{base}", snake(&self.variant(&with[i])).trim_end_matches('_')),
        }
    }

    pub fn static_place(&mut self, class: &str, name: &str, write: bool) -> Val {
        let key = (class.to_string(), name.to_string());
        let ty = self.f.statics[&key];
        self.statics_used.insert(key);
        if let Some(array) = self.constant(class, name) {
            let name = shout(&self.static_name(class, name));
            if write && array {
                // It is given to what changes others of its kind.
                return Val { code: format!("{name}.to_vec()"), ..self.own_val(String::new(), ATOM, ty) };
            }
            let lib = matches!(self.f.shape(ty), Shape::Lib(_));
            let mode = if array || lib { Mode::Place } else { Mode::Own };
            return Val { code: name, prec: ATOM, mode, ty, null: false, boxed: false };
        }
        let null = self.f.null(ty);
        let boxed = self.in_box(ty, null);
        if let Some(held) = self.held_static(class, name) {
            let name = shout(&self.static_name(class, name));
            let (code, prec) = match held {
                Held::Written => (name, ATOM),
                Held::WorkedOut => {
                    self.late.insert(name.clone());
                    (format!("*{name}"), UNARY)
                }
            };
            return Val { code, prec, mode: Mode::Place, ty, null, boxed };
        }
        self.world(if write { 2 } else { 1 });
        let code = format!("world.{}", self.shared_place(class, name));
        Val { code, prec: ATOM, mode: Mode::Place, ty, null, boxed }
    }

    pub fn static_name(&mut self, class: &str, name: &str) -> String {
        // One for each kind of a class.
        let (own, kinds) = name.split_once('<').unwrap_or((name, ""));
        let more = match kinds {
            "" => snake(&self.p.classes[class].short.clone()),
            _ => snake(&arguments(name)),
        };
        self.function_name("statics", &format!("{class}.{name}"), &snake(own), &more)
    }

    /// Where a static is in what the program shares: `width`, or `grid.width` in a part of it.
    pub fn shared_place(&mut self, class: &str, name: &str) -> String {
        match self.shares.get(&(class.to_string(), name.to_string())) {
            Some((part, own)) => format!("{part}.{own}"),
            None => self.static_name(class, name),
        }
    }

    /// Whether a static is a constant of the program, and if so, whether it is an array.
    pub fn constant(&self, class: &str, name: &str) -> Option<bool> {
        let key = (class.to_string(), name.to_string());
        if let Some(known) = self.constants.borrow().get(&key) {
            return *known;
        }
        // One that is made of itself is none.
        self.constants.borrow_mut().insert(key.clone(), None);
        let is = self.as_constant(class, name);
        self.constants.borrow_mut().insert(key, is);
        is
    }

    /// Whether Rust knows the value when it compiles the program: a number, a text, or what is made of
    /// such.
    pub fn is_literal(&self, e: &Expr) -> bool {
        let named = |e: &Expr| {
            matches!(&e.kind, ExprKind::Static { class, name } if self.constant(class, name) == Some(false))
                && !matches!(&e.ty, Type::Lib(_))
        };
        fn literal(e: &Expr, named: Named, keeps: Keeps) -> bool {
            let literal = |e: &Expr| literal(e, named, keeps);
            match &e.kind {
                ExprKind::Static { .. } => named(e),
                ExprKind::Int(_)
                | ExprKind::Float(_)
                | ExprKind::Bool(_)
                | ExprKind::Char(_)
                | ExprKind::Str(_)
                | ExprKind::Enum { .. } => true,
                ExprKind::Unary { e, .. } => literal(e),
                ExprKind::New { ctor, args } => keeps(e, ctor) && args.iter().all(literal),
                ExprKind::Cast(inner) => {
                    let (to, from) = (crate::layout::unboxed(&e.ty), crate::layout::unboxed(&inner.ty));
                    let whole = *from == Type::Char && to.is_int();
                    (to == from || to.is_number() && from.is_number() || whole) && literal(inner)
                }
                ExprKind::Binary { op, l, r } => {
                    e.ty.is_number()
                        && literal(l)
                        && literal(r)
                        && !matches!(op, BinOp::Rem | BinOp::UShr)
                        && !l.ty.is_float()
                }
                _ => false,
            }
        }
        type Named<'n> = &'n dyn Fn(&Expr) -> bool;
        type Keeps<'k> = &'k dyn Fn(&Expr, &str) -> bool;
        literal(e, &named, &|e, ctor| self.is_copy(self.f.of(e)) && self.keeps_arguments(e, ctor))
    }

    /// Whether an object that the constructor makes is no more than its arguments, so that `Entry { name: "hp", id: 3 }` is what makes one.
    pub fn keeps_arguments(&self, new: &Expr, ctor: &str) -> bool {
        let Type::Class(class, _) = &new.ty else { return false };
        if self.family(class).members.len() > 1 || self.pooled(class) || self.is_shared(class) {
            return false;
        }
        let key = &(class.clone(), ctor.to_string());
        let Some(m) = self.p.methods.get(key) else { return false };
        let plan = crate::construct::plan(m.body.as_deref().unwrap_or_default());
        let lineage = super::items::lineage(self.p, class);
        let fields: usize = lineage.iter().map(|c| self.p.classes[c].fields.len()).sum();
        let kept = |part: &crate::construct::Part| {
            let crate::construct::Part::Field(name, Expr { kind: ExprKind::Local(n), .. }) = part else {
                return false;
            };
            let owner = super::items::owner_of(self.p, class, name).to_string();
            let from = self.f.locals[&(key.clone(), n.clone())];
            let (to, null) = self.repr_of_field(&owner, name);
            m.params.iter().any(|p| p.name == *n)
                && null == self.f.null(from)
                && self.f.dynamic(from) == self.f.dynamic(to)
                && !self.field_boxed(&owner, name)
        };
        plan.rest.is_empty()
            && plan.fields.len() == fields
            && plan.fields.len() == m.params.len()
            && plan.parts.iter().all(kept)
    }

    /// Whether `e` makes a list of values that are written out, which nothing changes: `&[1, 2, 3]` is
    /// always there, so that a function can lend it.
    pub fn is_fixed_list(&self, e: &Expr) -> bool {
        let ty = self.f.of(e);
        let elem = || self.f.arg(ty, 0);
        matches!(&e.kind, ExprKind::Op(name, _) if name == "list.of")
            && *self.f.shape(ty) == Shape::List
            && !self.pooled_node(ty)
            && self.is_copy(elem())
            && !self.f.null(elem())
            && listed(e).iter().all(|e| self.is_literal(e))
    }

    fn as_constant(&self, class: &str, name: &str) -> Option<bool> {
        let s = self.p.statics.iter().find(|s| s.class == class && s.name == name)?;
        let init = &*self.with_constants(s.init.as_ref()?);
        let key = (class.to_string(), name.to_string());
        if !s.is_final
            && (self.plan.does.values().any(|d| d.assigns.contains(&key)) || self.given_at_start(&key))
        {
            return None;
        }
        let literal = |e: &Expr| self.is_literal(e);
        if matches!(&init.kind, ExprKind::Op(name, args) if name == "regex.new" && literal(&args[0])) {
            return Some(false);
        }
        let ty = self.f.statics[&(class.to_string(), name.to_string())];
        if literal(init) && !self.f.null(ty) && self.is_copy(ty) {
            return Some(false);
        }
        // An array or a list, or rows of the same length, that nothing changes.
        fn all_literal(e: &Expr, literal: &dyn Fn(&Expr) -> bool) -> bool {
            let all = |items: &[Expr]| items.iter().all(|e| all_literal(e, literal));
            super::tables::items(e).map_or_else(|| literal(e), all)
        }
        // What changes a list like it changes another one: this one refuses to.
        let refuses = matches!(&init.kind, ExprKind::Op(name, _) if name == "list.of");
        let mut elem = ty;
        for _ in 0..super::tables::levels(init)? {
            let still = matches!(self.f.shape(elem), Shape::Array | Shape::List)
                && !self.f.null(elem)
                && (refuses || !self.f.node(elem).written)
                && !self.pooled_node(elem);
            if !still {
                return None;
            }
            elem = self.f.arg(elem, 0);
        }
        let table = !self.f.null(elem) && self.is_copy(elem) && all_literal(init, &literal);
        (table && self.rows_stay(class, name, init)).then_some(true)
    }

    // ---- forms

    /// The value where it cannot be missing.
    /// Says what an iterator is collected into, where nothing around it does.
    pub fn collected_as(&mut self, v: Val) -> Val {
        match v.code.strip_suffix(".collect()") {
            Some(from) if v.mode == Mode::Own && !v.null => {
                Val { code: format!("{from}.collect::<{}>()", self.container_ty(v.ty)), ..v }
            }
            _ => v,
        }
    }

    pub fn solid(&mut self, v: Val, write: bool) -> Val {
        if !v.null {
            return v;
        }
        self.panics = true;
        if v.code == "None" {
            let code = format!("{}.unwrap()", self.typed_none(v.ty));
            return Val { code, prec: ATOM, mode: Mode::Own, null: false, ..v };
        }
        let (option, mode) = self.lent_there(&v, write);
        let boxed = v.boxed && mode == Mode::Own;
        // What a queue lends is a place in what it is wrapped in.
        let (code, mode) = match option.strip_suffix(".map(|it| &it.0)") {
            Some(queued) if !boxed && mode == Mode::Ref => (format!("{queued}.unwrap().0"), Mode::Place),
            _ if mode == Mode::Ref
                && !boxed
                && let Some(place) = super::queues::looked_up(&option) =>
            {
                (place, Mode::Place)
            }
            _ => (super::queues::unwrapped(&option), mode),
        };
        self.shared_text(Val { code, prec: ATOM, mode, null: false, boxed, ty: v.ty }, None, write)
    }

    /// `None` where nothing else says of what.
    pub fn typed_none(&mut self, ty: Ty) -> String {
        let ty = self.ty(ty);
        match ty.strip_prefix("Option<").and_then(|t| t.strip_suffix('>')).unwrap_or(&ty) {
            "()" => "None::<i32>".to_string(),
            ty => format!("None::<{ty}>"),
        }
    }

    /// The `Option` that `v` is, of a loan of what it holds unless that can be copied or is its own.
    pub fn lent_there(&self, v: &Val, write: bool) -> (String, Mode) {
        let base = tight(&v.code, v.prec, ATOM);
        match v.mode {
            _ if self.is_copy(v.ty) => (base, Mode::Own),
            Mode::Own => (base, Mode::Own),
            Mode::Place if write => {
                (format!("{base}.{}()", if v.boxed { "as_deref_mut" } else { "as_mut" }), Mode::Mut)
            }
            Mode::Place if v.boxed || self.is_lent_as(v.ty) => (format!("{base}.as_deref()"), Mode::Ref),
            Mode::Place => (format!("{base}.as_ref()"), Mode::Ref),
            Mode::Ref => (base, Mode::Ref),
            Mode::Mut if fresh(&v.code) => (base, Mode::Mut),
            Mode::Mut if write => (format!("{base}.as_deref_mut()"), Mode::Mut),
            Mode::Mut => (format!("{base}.as_deref()"), Mode::Ref),
        }
    }

    /// A loan of the value: `&x`, `x.as_deref()`; copied where it can be.
    pub fn adapt_ref(&mut self, v: &Val, null: bool) -> String {
        if null && v.code == "None" {
            return "None".into();
        }
        if self.is_copy(v.ty) {
            return self.adapt_own_copy(v, null);
        }
        if v.null && !null {
            let v = self.solid(v.clone(), false);
            return self.adapt_ref(&v, false);
        }
        let base = tight(&v.code, v.prec, ATOM);
        let opt = *self.f.shape(v.ty) == Shape::Opt;
        let inner = self.inner(v.ty);
        let texts = self.is_text(inner) && self.f.dynamic(inner) || *self.f.shape(inner) == Shape::Builder;
        let code = match v.mode {
            Mode::Ref if null && self.lends_vec(v) => format!("{base}.map(Vec::as_slice)"),
            Mode::Ref => v.code.clone(),
            Mode::Mut if opt || v.null => format!("{base}.as_deref()"),
            Mode::Mut => v.code.clone(),
            Mode::Own | Mode::Place if opt || v.null => {
                if self.is_copy(inner) {
                    v.code.clone()
                } else if texts
                    || v.boxed
                    || matches!(self.f.shape(inner), Shape::Lib(_)) && self.is_lent_as(inner)
                    || matches!(self.f.shape(inner), Shape::List | Shape::Array) && !self.pooled_node(inner)
                {
                    format!("{base}.as_deref()")
                } else {
                    format!("{base}.as_ref()")
                }
            }
            _ if self.is_text(v.ty) && !self.f.dynamic(v.ty) && *self.f.shape(v.ty) == Shape::Str => {
                v.code.clone()
            }
            _ => {
                let v = self.collected_as(v.clone());
                if let Some(slice) = as_slice(&v.code) {
                    slice
                } else {
                    // Rust does not look through a pointer that `?` or a branch gives.
                    let within = v.code.ends_with('?') || v.prec == BLOCK;
                    let star = if within && self.is_counted(v.ty) { "*" } else { "" };
                    format!("&{star}{}", tight(&v.code, v.prec, UNARY))
                }
            }
        };
        if null && !v.null {
            // Inside of an `Option`, Rust does not look through a box by itself.
            let code = if v.boxed { code.replacen('&', "&*", 1) } else { code };
            return format!("Some({code})");
        }
        code
    }

    /// Whether the value is an `Option<&Vec<T>>`, as a look-up gives it, and no `Option<&[T]>`.
    pub fn lends_vec(&self, v: &Val) -> bool {
        const LOOKS: [&str; 10] =
            ["get", "first", "last", "front", "back", "peek", "next", "find", "min_by_key", "max_by_key"];
        if !v.null || v.mode != Mode::Ref || !matches!(self.f.shape(v.ty), Shape::List | Shape::Array) {
            return false;
        }
        let code = super::chains::marked(&v.code).1;
        if let Some(l) = self.locals.values().chain(self.narrow.values()).find(|l| l.rust == code) {
            return l.vec;
        }
        let Some(inside) = code.strip_suffix(')') else { return false };
        let mut depth = 0;
        let open = inside.char_indices().rev().find(|(_, c)| {
            depth += i32::from(*c == ')') - i32::from(*c == '(');
            depth < 0
        });
        open.is_some_and(|(open, _)| LOOKS.contains(&inside[..open].rsplit('.').next().unwrap_or_default()))
    }

    /// Whether a place of the type that can be missing holds its value in a box: a recursive type's
    /// is wherever it is kept, so that it goes from place to place as it is.
    pub fn in_box(&self, t: Ty, null: bool) -> bool {
        null && match self.f.shape(t) {
            Shape::Class(c) => !self.is_exception(c) && self.plan.recursive.contains(&self.plan.family_of[c]),
            _ => false,
        }
    }

    pub fn field_boxed(&self, class: &str, name: &str) -> bool {
        if self.plan.lends(class, name) {
            return false;
        }
        self.plan.boxed.contains(&(class.to_string(), name.to_string())) || {
            let t = self.f.fields[&(class.to_string(), name.to_string())];
            let null = self.f.null(t) || self.plan.optional.contains(&(class.to_string(), name.to_string()));
            self.in_box(t, null)
        }
    }

    /// A value of its own that was put together for a place of the type `ty`.
    pub fn made_as(&self, code: String, prec: u8, ty: Ty, null: bool) -> Val {
        Val { null, boxed: self.in_box(ty, null), ..self.own_val(code, prec, ty) }
    }

    fn adapt_own_copy(&mut self, v: &Val, null: bool) -> String {
        match (v.null, null) {
            (false, true) => format!("Some({})", v.code),
            (true, false) => {
                self.panics = true;
                super::queues::unwrapped(&tight(&v.code, v.prec, ATOM))
            }
            _ => v.code.clone(),
        }
    }

    /// A value of its own, for a place of type `to`.
    pub fn own(&mut self, e: &Expr, to: Ty) -> String {
        let null = self.f.null(to);
        self.own_there(e, to, null, self.in_box(to, null)).0
    }

    /// The same for a place of the type `to`, and how tightly the text binds.
    pub fn own_there(&mut self, e: &Expr, to: Ty, null: bool, boxed: bool) -> (String, u8) {
        if self.is_size_type(to) {
            return if null { self.size_or_none(e) } else { self.index_code(e) };
        }
        self.own_in(e, null, boxed, self.f.dynamic(to))
    }

    /// The value for a place that holds a `usize` or nothing.
    pub fn size_or_none(&mut self, e: &Expr) -> (String, u8) {
        match &e.kind {
            ExprKind::Null => return ("None".into(), ATOM),
            ExprKind::Cond { c, t, e: other } => {
                self.top = false;
                let c = self.cond(c, t);
                let a = self.size_or_none(t);
                self.leave(c.1);
                let b = self.size_or_none(other);
                return either(&c.0, a, b);
            }
            ExprKind::Cast(inner)
                if crate::positions::whole(&inner.ty) && matches!(inner.ty, Type::Boxed(_)) =>
            {
                return self.size_or_none(inner);
            }
            _ => {}
        }
        if matches!(e.ty, Type::Boxed(_)) && !matches!(e.kind, ExprKind::Cast(_)) {
            let v = self.val_there(e, false);
            if v.null {
                let code = tight(&v.code, v.prec, ATOM);
                return if self.is_size_type(v.ty) {
                    (v.code, v.prec)
                } else {
                    (format!("{code}.map(|i| i as usize)"), ATOM)
                };
            }
        }
        (format!("Some({})", self.index_code(e).0), ATOM)
    }

    /// The same, and how tightly the text binds.
    pub fn own_as(&mut self, e: &Expr, null: bool, dynamic: bool) -> (String, u8) {
        let boxed = self.in_box(self.f.of(e), null);
        self.own_in(e, null, boxed, dynamic)
    }

    /// The same, for a place that holds it in a box, or not.
    pub fn own_in(&mut self, e: &Expr, null: bool, boxed: bool, dynamic: bool) -> (String, u8) {
        match &e.kind {
            ExprKind::Null => {
                return if null {
                    ("None".into(), ATOM)
                } else {
                    // Nothing that could be missing is asked of this place: the code is never reached.
                    self.panics = true;
                    ("None.unwrap()".into(), ATOM)
                };
            }
            ExprKind::Cond { c, t, e: other } if !self.is_copy(self.f.of(e)) => {
                self.top = false;
                if let Some(v) = self.whichever(c, t, other, self.f.of(e)) {
                    return self.to_own_in(v, None, null, boxed, dynamic);
                }
                let c = self.cond(c, t);
                let a = self.own_in(t, null, boxed, dynamic);
                self.leave(c.1);
                let b = self.own_in(other, null, boxed, dynamic);
                return either(&c.0, a, b);
            }
            _ => {}
        }
        if let ExprKind::Op(name, args) = &e.kind
            && name == "opt.some"
            && !null
            && !boxed
        {
            self.top = false;
            let code = self.own_as(&args[0], false, self.f.dynamic(self.f.arg(self.f.of(e), 0))).0;
            return (format!("Some({code})"), ATOM);
        }
        let v = self.val(e, false);
        if let Some(depth) = self.constant_part(e)
            && v.mode == Mode::Place
        {
            let code = super::tables::lists(&v.code, depth);
            return self.wrap_null(code, ATOM, (false, false), (null, boxed), v.ty);
        }
        self.to_own_in(v, Some(e), null, boxed, dynamic)
    }

    /// Whether the code of `e` is a local that the value can be moved out of.
    pub fn movable(&self, e: Option<&Expr>, v: &Val) -> bool {
        match e.map(|e| &e.kind) {
            // The loan of an element that can be missing is written like the place itself.
            Some(ExprKind::Local(n)) => {
                let loan = self.narrow.get(n).or(self.locals.get(n)).is_some_and(|l| l.mode == Mode::Place);
                v.mode == Mode::Place && !loan
            }
            Some(ExprKind::Cast(inner)) => self.movable(Some(inner), v),
            Some(ExprKind::Op(name, args))
                if matches!(
                    name.as_str(),
                    "sb.text" | "same_value" | "non_null" | "list.view" | "str.same"
                ) =>
            {
                self.movable(Some(&args[0]), v)
            }
            Some(ExprKind::This) => self.this == This::Built,
            Some(ExprKind::Field { obj, name, class }) => match &obj.kind {
                ExprKind::This => self.built.contains_key(name) && v.mode == Mode::Place,
                // A part of a local's own value.
                ExprKind::Local(n) => {
                    v.mode == Mode::Place
                        && !self.is_exception(class)
                        && !self.pooled(class)
                        && matches!(self.family(class).form, Form::Struct | Form::Flat)
                        && !self.varied(class, name)
                        && self.narrow.get(n).or(self.locals.get(n)).is_some_and(|l| {
                            // Nothing moves out of an object that others may hold too.
                            l.mode == Mode::Own
                                && !l.null
                                && !self.is_copy(l.ty)
                                && !(l.boxed && self.pointer(class) == "Rc")
                        })
                }
                _ => false,
            },
            _ => false,
        }
    }

    /// Whether `e` is, or is a field of, what a test lent of a local that owns it: then the test
    /// gives the value itself from now on.
    fn lent_from(&mut self, e: Option<&Expr>) -> bool {
        let n = match e.map(|e| &e.kind) {
            Some(ExprKind::Local(n)) => n,
            Some(ExprKind::Field { obj, class, name })
                if !self.is_exception(class)
                    && !self.pooled(class)
                    && !self.varied(class, name)
                    && matches!(self.family(class).form, Form::Struct | Form::Flat) =>
            {
                let ExprKind::Local(n) = &obj.kind else { return false };
                n
            }
            _ => return false,
        };
        self.narrow.get(n).is_some_and(|l| l.mode != Mode::Own) && {
            let n = n.clone();
            self.bind_by_move(&n)
        }
    }

    pub fn to_own(&mut self, v: Val, e: Option<&Expr>, null: bool, dynamic: bool) -> (String, u8) {
        let boxed = self.in_box(v.ty, null);
        self.to_own_in(v, e, null, boxed, dynamic)
    }

    pub fn to_own_in(
        &mut self,
        v: Val,
        e: Option<&Expr>,
        null: bool,
        boxed: bool,
        dynamic: bool,
    ) -> (String, u8) {
        let v = self.which_builder(v);
        let text = *self.f.shape(v.ty) == Shape::Str;
        if v.null && v.code == "None" {
            return self.wrap_null(v.code.clone(), v.prec, (true, false), (null, false), v.ty);
        }
        if self.is_copy(v.ty) {
            if text && dynamic {
                // One of the program's literals becomes a text of its own.
                let code = if v.null {
                    owned_texts(&tight(&v.code, v.prec, ATOM))
                } else if let Some(c) = told(&v.code) {
                    c + ".to_string()"
                } else {
                    format!("{}.to_string()", tight(&v.code, v.prec, ATOM))
                };
                return self.wrap_null(code, ATOM, (v.null, false), (null, false), v.ty);
            }
            return self.wrap_null(v.code.clone(), v.prec, (v.null, false), (null, false), v.ty);
        }
        if v.mode != Mode::Own
            && let Some(e) = e
            && let Some(v) = self.moved_out(e)
        {
            return self.wrap_null(v.code, v.prec, (v.null, v.boxed), (null, boxed), v.ty);
        }
        // A view of a container is the container.
        let e = e.map(|e| {
            let mut e = e;
            while let ExprKind::Op(name, args) = &e.kind
                && matches!(name.as_str(), "same_value" | "non_null" | "list.view")
            {
                e = &args[0];
            }
            e
        });
        if let Some(Expr { kind: ExprKind::This, .. }) = e
            && let Some(code) = self.this_counted()
        {
            return self.wrap_null(code, ATOM, (false, false), (null, false), v.ty);
        }
        let base = tight(&v.code, v.prec, ATOM);
        let inner = self.inner(v.ty);
        let opt = self.is_opt(&v);
        let (code, prec) = match v.mode {
            Mode::Own => (v.code.clone(), v.prec),
            Mode::Place if self.movable(e, &v) => {
                let id = e.map_or(0, |e| e.id);
                if self.d.has(&Repair::Clone(id)) && self.is_value(v.ty) {
                    self.note_copy(v.ty);
                    (format!("{base}.clone()"), ATOM)
                } else {
                    let r = if self.is_value(v.ty) { Some(Repair::Clone(id)) } else { self.sharing(v.ty) };
                    let mark = r.map(|r| self.mark(r)).unwrap_or_default();
                    (format!("{mark}{}", v.code), v.prec)
                }
            }
            _ if self.lent_from(e) => (v.code.clone(), v.prec),
            _ if !self.is_value(v.ty) => {
                // A second reference to something that changes: it has to live where both can reach it.
                match e.map(|e| &e.kind) {
                    Some(ExprKind::Local(n))
                        if self.locals.get(n).is_some_and(|l| l.param.is_some() && !l.owned) =>
                    {
                        self.own_param(n);
                    }
                    Some(ExprKind::Local(n))
                        if self.narrow.contains_key(n)
                            && self.locals.get(n).is_some_and(|l| l.param.is_some() && !l.owned) =>
                    {
                        self.own_param(n);
                    }
                    Some(ExprKind::Local(n))
                        if self.locals.get(n).is_some_and(|l| l.item)
                            && !self.d.has(&Repair::Take(self.method.clone(), n.clone())) =>
                    {
                        self.repair(Repair::Take(self.method.clone(), n.clone()));
                    }
                    // A local that lends it: the local takes it from where it was, if that is possible.
                    Some(ExprKind::Local(n))
                        if self.locals.get(n).is_some_and(|l| {
                            l.param.is_none() && !l.item && l.declared && l.mode != Mode::Own
                        }) && !self.d.has(&Repair::Own(self.method.clone(), n.clone())) =>
                    {
                        self.repair(Repair::Own(self.method.clone(), n.clone()));
                    }
                    _ => {
                        if let Some(r) = self.lending_call(&v.code).or_else(|| self.sharing(v.ty)) {
                            self.repair(r);
                        } else {
                            let what = format!("{:?}", self.f.shape(v.ty)).to_lowercase();
                            self.error(format!("a second reference to a {what} that changes"));
                        }
                    }
                }
                (v.code.clone(), v.prec)
            }
            // The value itself, out of the box that it is in.
            Mode::Place if v.boxed && !boxed => {
                self.note_copy(v.ty);
                let v = if v.null && !null { self.solid(v, false) } else { v };
                let code = match (v.null, v.boxed) {
                    (true, _) => format!("{}.as_deref().cloned()", tight(&v.code, v.prec, ATOM)),
                    (_, true) => format!("(*{}).clone()", tight(&v.code, v.prec, UNARY)),
                    _ => format!("{}.clone()", tight(&v.code, v.prec, ATOM)),
                };
                return self.wrap_null(code, ATOM, (v.null, false), (null, false), v.ty);
            }
            Mode::Place => {
                self.note_copy(v.ty);
                // A constant is an array, whatever is made of it.
                let constant = matches!(e.map(|e| &e.kind), Some(ExprKind::Static { class, name })
                    if self.constant(class, name) == Some(true));
                let how = if constant && self.ty(v.ty).starts_with("Vec<") { "to_vec" } else { "clone" };
                (format!("{base}.{how}()"), ATOM)
            }
            Mode::Ref | Mode::Mut => {
                let class = self.shape_of(inner);
                let counted = class.is_some_and(|c| !self.is_exception(&c) && self.is_shared(&c));
                if let Some(ExprKind::Local(n)) = e.map(|e| &e.kind)
                    && self.locals.get(n).is_some_and(|l| l.param.is_some() && !l.owned)
                    && (counted || !self.narrow.contains_key(n))
                    && !self.lends_words(n)
                {
                    self.own_param(n);
                } else {
                    self.note_copy(v.ty);
                    if boxed && !v.boxed && self.pointer_to(v.ty) == "Rc" {
                        self.share_instead(&v, e);
                    }
                }
                let texts = self.is_text(inner);
                let slice = matches!(self.f.shape(inner), Shape::List | Shape::Array);
                if v.boxed && !v.null {
                    // `*x` is the pointer to the object, `**x` the object.
                    let stars = if boxed { "*" } else { "**" };
                    let code = format!("({stars}{base}).clone()");
                    return self.wrap_null(code, ATOM, (false, boxed), (null, boxed), v.ty);
                }
                if let Shape::Lib(name) = self.f.shape(inner)
                    && let Some(kind) = crate::kinds::kind(name)
                    && kind.to_owned != "clone"
                {
                    let how = kind.to_owned;
                    let code = if opt {
                        format!("{base}.map({}::{how})", kind.lent)
                    } else {
                        format!("{base}.{how}()")
                    };
                    return self.wrap_null(code, ATOM, (v.null, false), (null, boxed), v.ty);
                }
                if opt && texts {
                    return self.wrap_null(owned_texts(&base), ATOM, (v.null, false), (null, boxed), v.ty);
                }
                let how = match (opt, texts, slice) {
                    (true, _, true) if !self.lends_vec(&v) => ".map(<[_]>::to_vec)",
                    (true, _, _) => ".cloned()",
                    (false, true, _) => ".to_string()",
                    (false, _, true) => ".to_vec()",
                    _ => ".clone()",
                };
                // `text[1..].to_string()`, for what lends `&text[1..]`.
                let lent = base.strip_prefix("(&").and_then(|b| b.strip_suffix(')'));
                let lent = lent.filter(|b| !opt && !b.starts_with("mut ") && receiver(b) == *b);
                let code = format!("{}{how}", lent.unwrap_or(&base));
                return self.wrap_null(code, ATOM, (v.null, false), (null, boxed), v.ty);
            }
        };
        self.wrap_null(code, prec, (v.null, v.boxed), (null, boxed), v.ty)
    }

    /// The object is kept, and only a loan of it is at hand: what lends it can give its `Rc` instead, and
    /// nothing is copied.
    fn share_instead(&mut self, v: &Val, e: Option<&Expr>) {
        let repair = match e.map(|e| &e.kind) {
            Some(ExprKind::Local(n))
                if self
                    .locals
                    .get(n)
                    .is_some_and(|l| l.param.is_none() && !l.item && l.declared && l.mode == Mode::Ref) =>
            {
                Some(Repair::Own(self.method.clone(), n.clone()))
            }
            Some(ExprKind::Local(_)) => None,
            _ => self.lending_call(&v.code),
        };
        if let Some(repair) = repair.filter(|r| !self.d.has(r)) {
            self.repair(repair);
        }
    }

    /// The program copies a value of the type: what it leads to must not be copied with it.
    fn note_copy(&mut self, t: Ty) {
        let t = self.inner(t);
        if self.f.takes_turns(t) {
            // Both have the same number from now on.
            self.repair(Repair::Several(self.f.root(t.node)));
            return;
        }
        let Shape::Class(c) = self.f.shape(t) else { return };
        if self.is_exception(c) || self.family(c).shared {
            return;
        }
        self.d.copied.insert(self.family(c).name.clone());
        if !self.plan.recursive(c) {
            let family = self.family(c);
            if self.d.share
                && family.young
                && family.storage == Storage::Value
                && family.form == Form::Struct
                && family.classes.iter().any(|c| self.holds_much(c, 0))
            {
                self.d.changed |= self.d.shared.insert(family.name.clone());
            }
            return;
        }
        // One that holds lists beside others of its kind is worth an `Rc` wherever it is.
        let family = self.family(c);
        let holds = |c: &String| {
            let mut fields = self.p.classes[c].fields.iter();
            fields.any(|f| {
                let t = self.inner(self.f.fields[&(c.clone(), f.name.clone())]);
                self.is_container(t) && self.f.length(t).is_none() && !self.pooled_node(t)
            })
        };
        if self.d.share && family.storage == Storage::Value && family.classes.iter().any(holds) {
            let name = family.name.clone();
            self.repair(Repair::Pool(name));
            return;
        }
        let mut work = vec![c.clone()];
        while let Some(c) = work.pop() {
            let family = self.family(&c).clone();
            if family.storage != Storage::Value || self.d.counted.contains(&family.name) {
                continue;
            }
            self.d.changed |= self.d.counted.insert(family.name.clone());
            for (owner, field) in &self.plan.boxed {
                if family.classes.contains(owner)
                    && let Shape::Class(k) = self.f.shape(self.f.fields[&(owner.clone(), field.clone())])
                {
                    work.push(k.clone());
                }
            }
        }
    }

    /// Whether an object of the class has containers in it, or others of its kind behind it.
    fn holds_much(&self, class: &str, depth: u32) -> bool {
        self.p.classes[class].fields.iter().any(|f| {
            let t = self.inner(self.f.fields[&(class.to_string(), f.name.clone())]);
            match self.f.shape(t) {
                Shape::Class(c) if self.is_exception(c) || self.is_copy(t) || self.is_shared(c) => false,
                Shape::Class(c) => {
                    self.plan.recursive(c)
                        || depth < 4 && self.family(c).classes.iter().any(|c| self.holds_much(c, depth + 1))
                }
                _ => self.is_container(t) && self.f.length(t).is_none() && !self.pooled_node(t),
            }
        })
    }

    /// Whether the objects of the class are behind an `Rc` wherever they are.
    pub fn is_shared(&self, class: &str) -> bool {
        let family = self.family(class);
        family.shared || self.d.shared.contains(&family.name)
    }

    /// Whether the methods of `group` run on the `Rc` of the object, as they give it to others.
    pub fn by_count(&self, class: &str, group: &MethodKey) -> bool {
        self.is_shared(class) && self.d.by_place.contains(&(group.clone(), None))
    }

    /// The object of the method for something that keeps it, where its objects are shared.
    pub fn this_counted(&mut self) -> Option<String> {
        let class = self.this_class.clone();
        self.d.copied.insert(self.family(&class).name.clone());
        if self.is_exception(&class) || !self.is_shared(&class) {
            return None;
        }
        if self.this == This::Borrowed {
            self.need_place(self.group.clone(), None);
        } else if !self.family(&class).shared {
            return None;
        } else {
            // It is not whole yet.
            self.d.changed |= self.d.placed.insert(self.family(&class).name.clone());
        }
        Some("Rc::clone(self)".into())
    }

    /// The object that `v`, the value of `e`, leads to through its `Rc`.
    pub fn behind_count(&self, e: &Expr, v: &Val) -> String {
        let lent = matches!(v.mode, Mode::Ref | Mode::Mut) && !self.is_bare_loan(e);
        format!("{}{}", if lent { "**" } else { "*" }, tight(&v.code, v.prec, UNARY))
    }

    /// What objects of the class are held behind, where they lead to others of their kind.
    pub fn pointer(&self, class: &str) -> &'static str {
        if self.d.counted.contains(&self.family(class).name) { "Rc" } else { "Box" }
    }

    /// The same, for values of the type.
    pub fn pointer_to(&self, t: Ty) -> &'static str {
        match self.f.shape(t) {
            Shape::Class(c) if !self.is_exception(c) => self.pointer(c),
            _ => "Box",
        }
    }

    /// Whether the parameter is given words of the program: they are lent, and what is kept is a text
    /// made from them.
    fn lends_words(&self, n: &str) -> bool {
        let at = self.locals.get(n).and_then(|l| l.param).map(|i| (self.method.clone(), i));
        at.is_some_and(|at| self.plan.said.contains(&at))
    }

    /// The parameter is kept: its callers give it away instead of lending it.
    pub fn own_param(&mut self, n: &str) {
        if let Some(i) = self.locals.get(n).and_then(|l| l.param) {
            let key = (self.group.clone(), i.to_string());
            self.d.changed |= self.d.owned_params.insert(key);
        }
    }

    /// The code calls a method that lends what it returns, which could give it away instead: what it
    /// was given, or has made.
    fn lending_call(&self, code: &str) -> Option<Repair> {
        let (mark, _) = code.strip_prefix("/*~")?.split_once("~*/")?;
        let r = self.marks.get(mark.trim_end_matches('!').parse::<usize>().ok()?)?;
        matches!(r, Repair::Return(_)).then(|| r.clone())
    }

    /// What lets the objects of the type be reached from several places.
    pub fn sharing(&self, t: Ty) -> Option<Repair> {
        match self.f.shape(t) {
            Shape::Class(c) if !self.is_exception(c) => Some(Repair::Pool(self.family(c).name.clone())),
            Shape::Array | Shape::List | Shape::Deque | Shape::Set | Shape::Map => {
                if self.d.one(self.f, t) {
                    Some(Repair::PoolNode(self.f.root(t.node)))
                } else {
                    self.f
                        .node(t)
                        .args
                        .iter()
                        .find_map(|a| if self.is_value(*a) { None } else { self.sharing(*a) })
                }
            }
            Shape::Builder | Shape::Random | Shape::Input | Shape::Lines => {
                Some(Repair::PoolNode(self.f.root(t.node)))
            }
            Shape::Opt | Shape::Entry => self.f.node(t).args.iter().find_map(|a| self.sharing(*a)),
            Shape::Guarded => Some(Repair::Several(self.f.root(t.node))),
            Shape::Lib(name) if crate::kinds::is_atomic(name) => Some(Repair::Several(self.f.root(t.node))),
            _ => None,
        }
    }

    /// A value in the form that its new place has: whether it can be missing there, and whether it
    /// is behind a pointer.
    fn wrap_null(
        &mut self,
        code: String,
        prec: u8,
        from: (bool, bool),
        to: (bool, bool),
        ty: Ty,
    ) -> (String, u8) {
        if code == "None" && to.0 || from == to {
            return (code, prec);
        }
        let new = self.pointer_to(ty);
        let out = |code: &str, prec: u8| match new {
            "Rc" => (format!("Rc::unwrap_or_clone({code})"), ATOM),
            _ => (format!("*{}", tight(code, prec, UNARY)), UNARY),
        };
        let base = tight(&code, prec, ATOM);
        self.panics |= from.0 && !to.0;
        match (from, to) {
            ((true, false), (true, true)) => (format!("{base}.map({new}::new)"), ATOM),
            ((true, true), (true, false)) if new == "Rc" => {
                (format!("{base}.map(Rc::unwrap_or_clone)"), ATOM)
            }
            ((true, true), (true, false)) => (format!("{base}.map(|it| *it)"), ATOM),
            ((true, false), (false, true)) => (format!("{new}::new({base}.unwrap())"), ATOM),
            ((true, true), (false, false)) => out(&format!("{base}.unwrap()"), ATOM),
            ((true, _), (false, _)) => match base.strip_suffix(".map(|it| it.0)") {
                Some(queued) => (format!("{queued}.unwrap().0"), ATOM),
                None => (format!("{base}.unwrap()"), ATOM),
            },
            ((false, true), (false, false)) => out(&code, prec),
            ((false, true), (true, false)) => (format!("Some({})", out(&code, prec).0), ATOM),
            ((false, false), (false, true)) => (format!("{new}::new({code})"), ATOM),
            ((false, false), (true, true)) => (format!("Some({new}::new({code}))"), ATOM),
            _ => (format!("Some({code})"), ATOM),
        }
    }

    /// A number, a truth value or a character: its code and how tightly it binds.
    pub fn prim(&mut self, e: &Expr) -> (String, u8) {
        let v = self.val_there(e, false);
        let v = self.solid(v, false);
        let v = self.as_int(v);
        (v.code, v.prec)
    }

    /// A loan for a parameter of type `to`, or a copy.
    pub fn lend(&mut self, e: &Expr, to: Ty, exclusive: bool) -> String {
        self.lend_beside(e, to, exclusive, false)
    }

    /// What a call that changes the world is given of it: a value of its own, as nothing can be lent
    /// of the world meanwhile.
    pub fn apart_from_world(&mut self, v: Val) -> Val {
        if mentions(&v.code, "world") { self.own_now(v) } else { v }
    }

    /// The value as it is now, whatever becomes of where it is from.
    fn own_now(&mut self, v: Val) -> Val {
        if v.mode == Mode::Own || self.is_copy(v.ty) {
            return v;
        }
        if !self.is_value(v.ty) {
            if let Some(r) = self.sharing(v.ty) {
                self.repair(r);
            }
            return v;
        }
        let Val { ty, null, boxed, .. } = v;
        let (code, prec) = self.to_own_in(v, None, null, boxed, self.f.dynamic(ty));
        Val { code, prec, mode: Mode::Own, ty, null, boxed }
    }

    /// `changing`: whether the call that it is lent to changes the world.
    fn lend_beside(&mut self, e: &Expr, to: Ty, exclusive: bool, changing: bool) -> String {
        let null = self.f.null(to);
        if self.is_copy(to) {
            return self.own(e, to);
        }
        if matches!(e.kind, ExprKind::Null) {
            return "None".into();
        }
        if *self.f.shape(to) == Shape::Fn {
            return self.lend_function(e, null, changing);
        }
        if exclusive {
            let v = self.val(e, true);
            if changing && v.mode != Mode::Own && mentions(&v.code, "world") {
                // What is in the container has gone to a pool already, but it is still lent itself.
                let own = matches!(
                    self.f.shape(v.ty),
                    Shape::Array | Shape::List | Shape::Deque | Shape::Set | Shape::Map
                );
                let whole = || own.then(|| Repair::PoolNode(self.f.root(v.ty.node)));
                if let Some(r) = self.sharing(v.ty).filter(|r| !self.d.has(r)).or_else(whole) {
                    self.repair(r);
                }
            }
            // Lent to be changed while something else reaches it: it has to be shared.
            let mark = self.sharing(v.ty).map(|r| self.mark(r)).unwrap_or_default().replace("~*/", "!~*/");
            return format!("{mark}{}", self.adapt_mut(v, null));
        }
        let mut v = self.val(e, false);
        if changing {
            v = self.apart_from_world(v);
        }
        // A small constant one, which would go as a copy where others of its kind go.
        if *self.f.shape(to) == Shape::Array && self.is_copy(v.ty) && !v.null {
            let code = format!("&{}", tight(&v.code, v.prec, UNARY));
            return if null { format!("Some({code})") } else { code };
        }
        if v.null && null && self.is_counted(v.ty) {
            return self.lend_counted(e, v);
        }
        let code = self.adapt_ref(&v, null);
        // The items are lent as a slice, which needs no vector.
        if is_literal(e)
            && matches!(self.f.shape(to), Shape::List | Shape::Array)
            && let Some(items) = code.strip_prefix("&vec!")
        {
            return format!("&{items}");
        }
        code
    }

    /// A loan of a text as it is now, where what is worked out after it can change it.
    fn lend_copy(&mut self, e: &Expr, to: Ty) -> String {
        let v = self.val(e, false);
        let v = self.own_now(v);
        self.adapt_ref(&v, self.f.null(to))
    }

    pub fn adapt_mut(&mut self, v: Val, null: bool) -> String {
        if null && v.code == "None" || null == v.null && v.mode == Mode::Mut && fresh(&v.code) {
            return v.code;
        }
        if v.null && !null {
            let v = self.solid(v, true);
            return self.adapt_mut(v, false);
        }
        let base = tight(&v.code, v.prec, ATOM);
        let code = match v.mode {
            Mode::Mut | Mode::Ref if v.null => format!("{base}.as_deref_mut()"),
            Mode::Mut | Mode::Ref => v.code.clone(),
            _ if v.null => {
                // An array keeps its length, and goes as a slice.
                let slice = *self.f.shape(v.ty) == Shape::Array
                    && !self.f.grows(v.ty)
                    && self.f.length(v.ty).is_none()
                    && !self.pooled_node(v.ty);
                format!("{base}.{}()", if v.boxed || slice { "as_deref_mut" } else { "as_mut" })
            }
            _ => format!("&mut {}", tight(&v.code, v.prec, UNARY)),
        };
        if null && !v.null { format!("Some({code})") } else { code }
    }

    // ---- numbers

    fn binary(&mut self, op: BinOp, l: &Expr, r: &Expr, ty: Ty) -> Val {
        if let Some(code) = self.sign_test(op, l, r) {
            return self.own_val(code, ATOM, ty);
        }
        if matches!(op, BinOp::Eq | BinOp::Ne) {
            let not = op == BinOp::Ne;
            if matches!(r.kind, ExprKind::Null) || matches!(l.kind, ExprKind::Null) {
                let e = if matches!(r.kind, ExprKind::Null) { l } else { r };
                if let Some((of, _)) = crate::ends::end_of(e)
                    && (*self.f.shape(self.f.of(of)) == Shape::Str
                        || !self.f.null(self.f.arg(self.f.of(of), 0)))
                {
                    return self.empty(of, not, ty);
                }
                if let Some(v) = self.has_key(e, not, ty) {
                    return v;
                }
                let v = self.val_there(e, false);
                if !v.null {
                    let known = if not { "true" } else { "false" };
                    // What makes the value still runs, or stands open.
                    if !crate::infer::pure(e)
                        && (!self.plan.touches.quiet(self.p, e, &[]) || crate::left::has_open(e))
                    {
                        let code = format!("{{ {}; {known} }}", self.effect(e));
                        return self.own_val(code, BLOCK, ty);
                    }
                    return self.own_val(known, ATOM, ty);
                }
                return self.own_val(asked_for(&v, not), ATOM, ty);
            }
            if !l.ty.is_prim() || !r.ty.is_prim() {
                let (code, prec) = self.same_object(l, r, not);
                return self.own_val(code, prec, ty);
            }
            if l.ty == Type::Bool
                && let ExprKind::Bool(b) = r.kind
            {
                let v = if b != not { self.prim(l) } else { self.negated(l) };
                return self.own_val(v.0, v.1, ty);
            }
        }
        // `n.signum() < 0` is `n < 0`.
        if matches!(op, BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge | BinOp::Eq | BinOp::Ne)
            && matches!(r.kind, ExprKind::Int(0))
            && let ExprKind::Op(name, args) = &l.kind
            && name == "big.sign"
        {
            let a = self.val(&args[0], false);
            let a = self.solid(a, false);
            let loan = if a.mode == Mode::Ref { "*" } else { "" };
            let a = tight(&a.code, a.prec, 50);
            return self.own_val(format!("{loan}{a} {} BigInt::ZERO", sign(op)), 50, ty);
        }
        // `compare(a, b) < 0` is `a < b`.
        if matches!(op, BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge | BinOp::Eq | BinOp::Ne)
            && matches!(r.kind, ExprKind::Int(0))
            && let ExprKind::Op(name, args) = &l.kind
            && name == "compare"
            && let Some((a, b)) = self.comparable(&args[0], &args[1])
        {
            return self.own_val(format!("{a} {} {b}", sign(op)), 50, ty);
        }
        if matches!(op, BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge | BinOp::Eq | BinOp::Ne)
            && matches!(r.kind, ExprKind::Int(0))
            && matches!(&l.kind, ExprKind::Op(name, _) if name == "int.compare_unsigned")
            && let code = self.prim(l).0
            && let Some((a, b)) = code.strip_suffix(") as i32").and_then(|c| c.split_once(".cmp(&"))
        {
            let b = b.strip_prefix('(').and_then(|b| b.strip_suffix(')')).unwrap_or(b);
            return self.own_val(format!("{a} {} {b}", sign(op)), 50, ty);
        }
        if matches!(op, BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge | BinOp::Eq | BinOp::Ne) {
            // `v.len() == 0` is `v.is_empty()`.
            if let (ExprKind::Op(name, args), ExprKind::Int(0)) = (&l.kind, &r.kind)
                && matches!(name.as_str(), "len" | "array.len" | "str.len")
            {
                match op {
                    BinOp::Eq | BinOp::Le => return self.empty(&args[0], false, ty),
                    BinOp::Ne | BinOp::Gt => return self.empty(&args[0], true, ty),
                    _ => {}
                }
            }
            let made = self.compare_chars(op, l, r).or_else(|| self.compare_sizes(op, l, r));
            if let Some(v) = made.or_else(|| self.compare_small(op, l, r)) {
                return self.own_val(v.0, v.1, ty);
            }
        }
        let mut a = self.prim(l);
        if a.0 == "unreachable!()" {
            return self.own_val(a.0, ATOM, ty);
        }
        // `a.total_cmp(&b).is_lt()`, for two of which it matters how they are compared.
        if matches!(r.kind, ExprKind::Int(0))
            && matches!(&l.kind, ExprKind::Op(name, _) if name == "compare")
            && let Some(ask) = super::signs::asks_sign(op)
            && let Some(order) = a.0.strip_suffix(" as i32").filter(|o| a.1 == AS && o.ends_with(')'))
        {
            return self.own_val(format!("{order}.{ask}()"), ATOM, ty);
        }
        let mut b = self.prim(r);
        // `s.as_bytes()[i] as char == 'x'` is `s.as_bytes()[i] == b'x'`.
        if matches!(op, BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge | BinOp::Eq | BinOp::Ne)
            && l.ty == Type::Char
            && r.ty == Type::Char
            && let (Some(x), Some(y)) = (byte_of(&a.0), byte_of(&b.0))
            && (x.contains('[') || y.contains('['))
        {
            (a, b) = ((x, ATOM), (y, ATOM));
        }
        // How far a character is from another: `s.as_bytes()[i] as i32 - b'0' as i32`.
        if op == BinOp::Sub
            && let ExprKind::Cast(c) = &l.kind
            && c.ty == Type::Char
        {
            if let ExprKind::Int(c @ (48 | 65 | 97)) = r.kind {
                b = (format!("'{}' as {}", char::from(c as u8), super::prim(&l.ty)), AS);
            }
            if a.0.contains(".as_bytes()[")
                && let Some((c, number)) = b.0.split_once(" as ")
                && let Some(byte) = byte_of(c)
            {
                b.0 = format!("{byte} as {number}");
            }
        }
        self.arithmetic(op, a, b, &l.ty, r, l, ty)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn arithmetic(
        &mut self,
        op: BinOp,
        a: (String, u8),
        b: (String, u8),
        at: &Type,
        r: &Expr,
        l: &Expr,
        ty: Ty,
    ) -> Val {
        let b = distance(op, at, r).unwrap_or(b);
        // A literal does not say what kind of number a method is called on; `i64::MAX` does.
        let kind = |e: &Expr| match e.kind {
            ExprKind::Int(_) if at.is_int() && !a.0.contains("::") => format!("_{}", super::prim(at)),
            _ => String::new(),
        };
        if at.is_int()
            && let Some(code) = self.divided(op, &(format!("{}{}", a.0, kind(l)), a.1), &b, r)
        {
            return self.own_val(code, ATOM, ty);
        }
        let method =
            |name: &str| format!("{}.{name}({})", tight(&format!("{}{}", a.0, kind(l)), a.1, ATOM), b.0);
        if at.is_int()
            && !self.p.traps
            && self.d.has(&Repair::Wrap(r.id))
            && let Some(name) = wrapping(op)
        {
            if matches!(op, BinOp::Shl | BinOp::Shr | BinOp::UShr) {
                let n = format!("{} as u32", tight(&b.0, b.1, AS));
                if op == BinOp::UShr {
                    let (signed, unsigned) = if *at == Type::I64 { ("i64", "u64") } else { ("i32", "u32") };
                    let code = format!("({} as {unsigned}).{name}({n}) as {signed}", tight(&a.0, a.1, AS));
                    return self.own_val(code, AS, ty);
                }
                let a = tight(&format!("{}{}", a.0, kind(l)), a.1, ATOM);
                return self.own_val(format!("{a}.{name}({n})"), ATOM, ty);
            }
            return self.own_val(method(name), ATOM, ty);
        }
        if at.is_int() && !self.p.traps {
            let big = |e: &Expr| matches!(e.kind, ExprKind::Int(n) if n.unsigned_abs() >= 1 << 20);
            if op == BinOp::Mul
                && (big(l) || big(r))
                && !matches!((&l.kind, &r.kind), (ExprKind::Int(_), ExprKind::Int(_)))
            {
                let code = if matches!(l.kind, ExprKind::Int(_)) {
                    format!("{}.wrapping_mul({})", tight(&b.0, b.1, ATOM), a.0)
                } else {
                    method("wrapping_mul")
                };
                return self.own_val(code, ATOM, ty);
            }
            if matches!(op, BinOp::Div | BinOp::Rem)
                && !matches!(r.kind, ExprKind::Int(n) if n != -1)
                && self
                    .p
                    .methods
                    .get(&self.method)
                    .and_then(|m| m.body.as_deref())
                    .is_none_or(names_the_least)
                && !self.natural(r)
                && !self.natural(l)
            {
                return self.own_val(
                    method(if op == BinOp::Div { "wrapping_div" } else { "wrapping_rem" }),
                    ATOM,
                    ty,
                );
            }
        }
        // Numbers are moved by one of any type.
        let b = match op {
            BinOp::Shl | BinOp::Shr | BinOp::UShr if b.0.ends_with(" as i32") => {
                self.plain_size(r).unwrap_or_else(|| b.clone())
            }
            _ => b.clone(),
        };
        if op == BinOp::UShr {
            let signed = if *at == Type::I64 { "i64" } else { "i32" };
            let bits = bits_of(l, &a, &signed.replace('i', "u"));
            let code = format!("{bits} >> {}", tight(&b.0, b.1, 71));
            let code = self.operation(code, r);
            return self.own_val(format!("({code}) as {signed}"), AS, ty);
        }
        if op == BinOp::Rem && at.is_int() && matches!(r.kind, ExprKind::Int(0)) {
            return self.own_val(method("wrapping_rem"), ATOM, ty);
        }
        // Two literals would be numbers with more digits.
        let short = *at == Type::F32 && undecided(l) && undecided(r);
        let a = if short { (self.operand(l), ATOM) } else { a };
        // `a - -b`, for all that is no number of its own.
        let (op, b) = match b.0.strip_prefix('-').filter(|b| !b.starts_with(|c: char| c.is_ascii_digit())) {
            Some(rest) if op == BinOp::Sub && (b.1 == UNARY || b.1 == 80 && !b.0.contains(" as ")) => {
                (BinOp::Add, (rest.to_string(), b.1))
            }
            _ => (op, b),
        };
        let level = level(op);
        // Comparisons do not chain, and `a as i32 < b` reads as a generic type.
        let left = if level == 50 { 51 } else { level };
        let generic = matches!(op, BinOp::Lt | BinOp::Le | BinOp::Shl) && ends_as_type(&a.0, a.1);
        let left = if generic { ATOM } else { left };
        // A statement that begins with a block ends with it.
        let first = if a.0.starts_with('{') { format!("({})", a.0) } else { tight(&a.0, a.1, left) };
        let code = format!("{first} {} {}", sign(op), tight(&b.0, b.1, level + 1));
        let code = if at.is_int() && wrapping(op).is_some() { self.operation(code, r) } else { code };
        self.own_val(code, level, ty)
    }

    /// Marks where the operation, whose last operand is `r`, starts and ends, if rustc has said of
    /// one that it overflows.
    fn operation(&mut self, code: String, r: &Expr) -> String {
        if r.id == 0 || !self.d.has(&Repair::Wrap(0)) {
            return code;
        }
        let mark = self.mark(Repair::Wrap(r.id));
        format!("{mark}{code}{mark}")
    }

    /// `!e`, without the `!` where there is a way.
    pub fn negated(&mut self, e: &Expr) -> (String, u8) {
        match &e.kind {
            ExprKind::Unary { op: UnOp::Not, e } => return self.prim(e),
            ExprKind::Bool(b) => return ((!b).to_string(), ATOM),
            ExprKind::Binary { op, l, r } => {
                let other = match op {
                    BinOp::Eq => Some(BinOp::Ne),
                    BinOp::Ne => Some(BinOp::Eq),
                    // Not for floats: neither holds for a NaN.
                    BinOp::Lt if !l.ty.is_float() => Some(BinOp::Ge),
                    BinOp::Le if !l.ty.is_float() => Some(BinOp::Gt),
                    BinOp::Gt if !l.ty.is_float() => Some(BinOp::Le),
                    BinOp::Ge if !l.ty.is_float() => Some(BinOp::Lt),
                    _ => None,
                };
                if let Some(op) = other {
                    let ty = self.f.of(e);
                    let v = self.binary(op, l, r, ty);
                    return (v.code, v.prec);
                }
            }
            ExprKind::Op(name, args)
                if name == "opt.is_some"
                    || name == "opt.is_none"
                    || name == "is_null"
                    || name == "non_null_test" =>
            {
                let some = name == "opt.is_none" || name == "is_null";
                let ty = self.f.of(e);
                if let Some(v) = self.has_key(&args[0], some, ty) {
                    return (v.code, v.prec);
                }
                let v = self.val(&args[0], false);
                return (asked_for(&v, some), ATOM);
            }
            ExprKind::Op(name, args) if name == "equals" => {
                return self.equality(&args[0], &args[1], true);
            }
            ExprKind::Call { method, recv: Some(recv), .. } => {
                if let Some(own) = self.asked_of_parts(recv, method) {
                    return self.negated(&own);
                }
            }
            _ => {}
        }
        let v = self.prim(e);
        let of_class = matches!(e.kind, ExprKind::Is { .. });
        not(v, of_class)
    }

    fn cast(&mut self, e: &Expr, inner: &Expr, ty: Ty, write: bool) -> Val {
        // The tests for it are statements before it, and it is refused below without them.
        let class = self.failure_class("Cast");
        self.chosen.borrow_mut().insert((e.id, class));
        let unboxed = |t: &Type| match t {
            Type::Boxed(t) => (**t).clone(),
            t => t.clone(),
        };
        let (from, to) = (unboxed(&inner.ty), unboxed(&e.ty));
        // Only a box of the very type can be opened as it.
        if matches!(inner.ty, Type::Boxed(_)) && from != to && to.is_prim() {
            let code = self.error(format!("a cast to {to:?} of an object that holds {from:?}"));
            return self.own_val(code, ATOM, ty);
        }
        if from.is_prim() && to.is_prim() {
            // The number of an object was held as a value of any kind.
            if from != to && matches!(inner.ty, Type::Boxed(_)) {
                self.error("a cast that always fails, to another type than the object is of");
            }
            if from == to {
                let v = self.val(inner, false);
                return if matches!(e.ty, Type::Boxed(_)) { v } else { self.solid(v, false) };
            }
            if to == Type::Index {
                let (code, prec) = self.index_code(inner);
                return self.own_val(code, prec, ty);
            }
            if let ExprKind::Int(n) = inner.kind
                && to.is_number()
            {
                return self.int(n, &to, ty);
            }
            if let (ExprKind::Int(n), Type::Char) = (&inner.kind, &to)
                && let Some(c) = char::from_u32(*n as u32 & 0xffff)
            {
                return self.own_val(format!("'{}'", super::text::escape_char(c)), ATOM, ty);
            }
            // A length or a position goes to the wider types without a stop at `i32`.
            let plain = match to {
                Type::I64 | Type::F32 | Type::F64 => self.plain_size(inner),
                Type::I8 | Type::U8 | Type::I16 => self.cut_size(inner),
                _ => None,
            };
            if let Some(v) = plain {
                return self.own_val(format!("{} as {}", tight(&v.0, v.1, AS), super::prim(&to)), AS, ty);
            }
            let mut v = self.prim(inner);
            // The number of a character of one byte is the byte.
            if from == Type::Char
                && let Some(byte) = byte_of(&v.0).filter(|b| b.ends_with(']'))
            {
                v = (byte, ATOM);
            }
            // `i32::from(c)` for `c ? 1 : 0`, as a number of the type.
            if matches!(inner.kind, ExprKind::Cond { .. })
                && to.is_number()
                && let Some(c) = v.0.strip_prefix(super::prim(&from)).filter(|c| c.starts_with("::from("))
            {
                return self.own_val(format!("{}{c}", super::prim(&to)), ATOM, ty);
            }
            if from.is_float() && matches!(to, Type::I8 | Type::U8 | Type::I16 | Type::Char) {
                // It is cut to an `int` first, and that wraps.
                v = (format!("{} as i32", tight(&v.0, v.1, AS)), AS);
            }
            if to == Type::U8
                && let Some(byte) = byte_of(&v.0)
            {
                return self.own_val(byte, ATOM, ty);
            }
            if from == Type::U8 && to == Type::Char {
                return self.own_val(format!("{} as char", tight(&v.0, v.1, AS)), AS, ty);
            }
            if to == Type::Char {
                return self.to_char(inner, v, ty);
            }
            if from == Type::Char && matches!(to, Type::F32 | Type::F64) {
                return self.own_val(
                    format!("{} as u32 as {}", tight(&v.0, v.1, AS), super::prim(&to)),
                    AS,
                    ty,
                );
            }
            return self.own_val(format!("{} as {}", tight(&v.0, v.1, AS), super::prim(&to)), AS, ty);
        }
        if let (Type::Class(a, _), Type::Class(b, _)) = (&from, &to) {
            let all = self.p.made(a).all(|c| self.p.extends(c, b));
            if !all && self.p.untested.contains(&e.id) {
                // Nothing is tested here: what asks for something of that class finds out.
                if self.type_name(a) == self.type_name(b) && !self.holds_one(b) {
                    return self.val(inner, write);
                }
                let code =
                    self.error(format!("a cast to a type variable, here {b}, of what may be another class"));
                return self.own_val(code, ATOM, ty);
            }
            // Reading the value of a member of a union fails if it is another.
            if !all && !self.holds_one(b) {
                let failure = self.failure_class("Cast");
                let fate = self.cast_fate();
                let seen = self.p.failures.contains_key("Cast") && fate != Fate::End;
                // It fails here if it does: the loan or the copy that follows is of the right class.
                let mut v = self.val(inner, write);
                let null = v.null;
                if (!null || seen && !write) && (self.is_copy(v.ty) || seen) {
                    if null && !self.is_copy(v.ty) {
                        (v.code, v.prec) = (self.adapt_ref(&v, true), UNARY);
                        v.mode = Mode::Ref;
                    } else if v.mode == Mode::Place && !self.is_copy(v.ty) {
                        let sign = if write { "&mut " } else { "&" };
                        v.code = format!("{sign}{}", tight(&v.code, v.prec, UNARY));
                        v.mode = if write { Mode::Mut } else { Mode::Ref };
                    }
                    let mode = if self.is_copy(v.ty) { Mode::Own } else { v.mode };
                    // What has a name needs no other one.
                    let named = super::ops::is_name(&v.code);
                    let name = if named { v.code.as_str() } else { "it" };
                    let it = Local { declared: true, ..Local::new(name, mode, v.ty) };
                    self.locals.insert("it#cast".into(), it);
                    let e = Expr {
                        id: inner.id,
                        ty: inner.ty.clone(),
                        line: inner.line,
                        kind: ExprKind::Local("it#cast".into()),
                    };
                    let is = self.is(&e, &to);
                    // What is missing is of every class.
                    let there = if null { format!("{name}.is_some() && ") } else { String::new() };
                    let test = if seen {
                        let says = format!("\"{}\"", crate::failures::OTHER_CLASS);
                        let error = self.library_error(&failure, Some(says));
                        let fails = self.raise(error, None, fate, false);
                        format!("if {there}{} {{ {fails} }}", not(is, true).0)
                    } else {
                        self.panics = true;
                        format!("assert!({}, \"not a {}\");", is.0, self.p.classes[b].short)
                    };
                    let code = match named {
                        true => format!("{{ {test} {} }}", v.code),
                        false => format!("{{ let it = {}; {test} it }}", v.code),
                    };
                    return Val { code, prec: BLOCK, mode, null, boxed: false, ty };
                }
                if seen {
                    self.error("a cast inside an expression whose failure is caught");
                }
                // Where it is the same type in Rust, what asks for something of that class finds out.
                if self.type_name(a) != self.type_name(b) {
                    self.error("a cast inside an expression that nothing proves");
                }
            }
        }
        self.val(inner, write)
    }

    /// A number as a character. `'a' + n` is a letter or a digit, and so a byte, unless `n` is known
    /// to be more than that.
    fn to_char(&mut self, e: &Expr, v: (String, u8), ty: Ty) -> Val {
        if let ExprKind::Binary { op: op @ (BinOp::Add | BinOp::Sub), l, r } = &e.kind {
            let base = |e: &Expr| match &e.kind {
                ExprKind::Cast(c) => match c.kind {
                    ExprKind::Char(c) if c < 128 => char::from_u32(c),
                    _ => None,
                },
                ExprKind::Char(c) if *c < 128 => char::from_u32(*c),
                ExprKind::Int(c) if (32..127).contains(c) => char::from_u32(*c as u32),
                _ => None,
            };
            for (a, b) in [(l, r), (r, l)] {
                if let Some(c) = base(a)
                    && self.most(b).map_or(c.is_ascii_alphanumeric(), |n| n + i64::from(u32::from(c)) < 256)
                    && !matches!(b.kind, ExprKind::Int(_))
                    && !(*op == BinOp::Sub && std::ptr::eq(a, r))
                {
                    let n = self.plain_size(b).unwrap_or_else(|| self.prim(b));
                    let sign = if *op == BinOp::Add { '+' } else { '-' };
                    let code = format!(
                        "(b'{}' {sign} {} as u8) as char",
                        super::text::escape_char(c),
                        tight(&n.0, n.1, AS)
                    );
                    return self.own_val(code, AS, ty);
                }
            }
        }
        let (code, prec) = self.char_from(Some(e), v);
        self.own_val(code, prec, ty)
    }

    /// The character with the number, which `e` works out: its lowest 16 bits.
    pub fn char_from(&mut self, e: Option<&Expr>, (code, prec): (String, u8)) -> (String, u8) {
        let is_char = |e: &Expr| matches!(&e.kind, ExprKind::Cast(c) if c.ty == Type::Char);
        let most = e.and_then(|e| self.most(e));
        let code = tight(&code, prec, AS);
        if most.is_some_and(|n| n < 256) {
            return (format!("{code} as u8 as char"), AS);
        }
        let near = |e: &Expr| {
            matches!(&e.kind, ExprKind::Binary { op: BinOp::Add | BinOp::Sub | BinOp::Xor, l, r }
                if is_char(l) || is_char(r))
        };
        let cut = if most.is_some_and(|n| n < 0xd800) || e.is_some_and(near) { "" } else { "u16 as " };
        (format!("char::from_u32({code} as {cut}u32).unwrap()"), ATOM)
    }

    /// The test of a character by a number that may be none of one.
    pub fn test_of_code(&mut self, name: &str, args: &[Expr]) -> Option<String> {
        let [Expr { kind: ExprKind::Op(of, n), .. }] = args else { return None };
        if of != "char.of_code" || matches!(n[0].kind, ExprKind::Int(_)) {
            return None;
        }
        let wide = self.f.wide(self.f.of(&args[0]));
        let test = match name {
            "char.is_digit" => "|c| c.is_ascii_digit()",
            "char.is_letter" => "char::is_alphabetic",
            "char.is_letter_or_digit" => "char::is_alphanumeric",
            "char.is_space" if wide => {
                self.helpers.insert("is_space");
                "is_space"
            }
            "char.is_space" => "char::is_whitespace",
            "char.is_upper" => "char::is_uppercase",
            "char.is_lower" => "char::is_lowercase",
            "char.starts_name" => "|c| c.is_alphabetic() || c == '_' || c == '$'",
            "char.is_in_name" => "|c| c.is_alphanumeric() || c == '_' || c == '$'",
            _ => return None,
        };
        let n = self.prim(&n[0]);
        Some(format!("char::from_u32({} as u32).is_some_and({test})", tight(&n.0, n.1, AS)))
    }

    /// `x == null ? d : x` is `x.unwrap_or(d)`.
    fn whichever(&mut self, c: &Expr, t: &Expr, other: &Expr, ty: Ty) -> Option<Val> {
        let is = |there: bool, e: &Expr| {
            super::present::tested(c, there).is_some_and(|p| super::moves::same_spot(p, e))
        };
        let (place, or) = if is(true, t) {
            (t, other)
        } else if is(false, other) {
            (other, t)
        } else {
            return None;
        };
        let index = |e: &Expr| {
            crate::infer::pure(e)
                || matches!(&e.kind, ExprKind::Index { array, index } if crate::infer::pure(array) && crate::infer::pure(index))
        };
        if !index(place) || matches!(or.kind, ExprKind::Null) {
            return None;
        }
        let kept = (self.pre.len(), self.errors.len());
        let (v, d) = (self.val(place, false), self.val(or, false));
        if !v.null || d.null || v.code == "None" || (self.pre.len(), self.errors.len()) != kept {
            return None;
        }
        let literal = matches!(or.kind, ExprKind::Str(_));
        let taken = matches!(place.kind, ExprKind::Local(_)) && self.movable(Some(place), &v);
        let empty = crate::infer::fresh_empty(or)
            || matches!(&or.kind, ExprKind::NewArray(dims) if matches!(dims[0].kind, ExprKind::Int(0)));
        if empty
            && matches!(self.f.shape(ty), Shape::List | Shape::Array)
            && v.mode == Mode::Place
            && !v.boxed
            && !self.is_copy(ty)
        {
            // An empty slice.
            let code = format!("{}.as_deref().unwrap_or_default()", tight(&v.code, v.prec, ATOM));
            return Some(Val { mode: Mode::Ref, ..self.own_val(code, ATOM, ty) });
        }
        if (d.mode != Mode::Own || literal) && !self.is_copy(ty) && !taken {
            let d = if literal { self.text_of(or) } else { self.adapt_ref(&d, false) };
            let v = self.adapt_ref(&v, true);
            let code = format!("{}.unwrap_or({d})", tight(&v, ATOM, ATOM));
            return Some(Val { mode: Mode::Ref, ..self.own_val(code, ATOM, ty) });
        }
        let dynamic = self.f.dynamic(ty);
        let (v, d) = (self.own_as(place, true, dynamic), self.own_as(or, false, dynamic).0);
        let steps = d.contains(';') && !(d.starts_with("vec![") && d.matches(';').count() == 1);
        if steps || d.contains('?') || d.contains("return") {
            return None;
        }
        let v = tight(&v.0, v.1, ATOM);
        let cheap = !d.contains(['(', '[']) || d.ends_with("::new()");
        Some(self.own_val(
            if cheap { format!("{v}.unwrap_or({d})") } else { format!("{v}.unwrap_or_else(|| {d})") },
            ATOM,
            ty,
        ))
    }

    fn conditional(&mut self, c: &Expr, t: &Expr, other: &Expr, ty: Ty, write: bool) -> Val {
        if !write && let Some(v) = self.whichever(c, t, other, ty) {
            return v;
        }
        // The side where the element is there goes first.
        if let Some(place) = super::present::tested(c, false)
            && super::body::is_part(place)
            && super::present::reads(other, place)
            && let ExprKind::Binary { l, r, .. } = &c.kind
        {
            let c =
                Expr { kind: ExprKind::Binary { op: BinOp::Ne, l: l.clone(), r: r.clone() }, ..c.clone() };
            return self.conditional(&c, other, t, ty, write);
        }
        // The value that a name in the test has, for a test that is written once more.
        let offered = self.offered.clone();
        let test = self.cond(c, t);
        let null = self.f.null(ty);
        // One that what is known of the objects decides.
        if test.0 == "true" || test.0 == "false" {
            self.leave(test.1);
            let v = self.val(if test.0 == "true" { t } else { other }, false);
            return if v.null == null { v } else { Val { code: self.adapt_ref(&v, null), null, ..v } };
        }
        if self.is_copy(ty) {
            let a = self.own_as(t, null, false);
            self.leave(test.1);
            let b = self.own_as(other, null, false);
            if let (ExprKind::Bool(x), ExprKind::Bool(y)) = (&t.kind, &other.kind)
                && x != y
            {
                self.offered = offered;
                let v = if *x { self.prim(c) } else { self.negated(c) };
                return self.own_val(v.0, v.1, ty);
            }
            // `if c { 1 } else { 0 }` is `i32::from(c)`.
            if let (ExprKind::Int(x @ (0 | 1)), ExprKind::Int(y @ (0 | 1))) = (&t.kind, &other.kind)
                && x != y
                && !null
                && let Shape::Prim(number) = self.f.shape(ty)
                && !test.0.contains("let ")
            {
                let number = super::prim(number);
                self.offered = offered;
                let v = if *x == 1 { self.prim(c) } else { self.negated(c) };
                return self.own_val(format!("{number}::from({})", v.0), ATOM, ty);
            }
            // Whichever is there: `x.unwrap_or(y)`.
            if let Some((name, place)) = super::present::found(&test.0)
                && b.1 == ATOM
                && crate::infer::pure(other)
            {
                let (name, place) = match name.strip_prefix('&') {
                    Some(name) => (name, format!("{place}.copied()")),
                    None => (name, place),
                };
                let whole = a.0 == format!("Some({name})");
                if whole && b.0 == "None" {
                    return Val { null, ..self.own_val(place, ATOM, ty) };
                }
                let either = if a.0 == name { Some("unwrap_or") } else { whole.then_some("or") };
                if let Some(either) = either {
                    return Val { null, ..self.own_val(format!("{place}.{either}({})", b.0), ATOM, ty) };
                }
            }
            if let Some(code) = found_if(&test.0, &a.0, &b.0) {
                return Val { null, ..self.own_val(code, ATOM, ty) };
            }
            return Val { null, ..self.own_val(two_ways(&test.0, &a.0, &b.0), BLOCK, ty) };
        }
        // What one side has behind an `Rc`, the other has to have there too.
        if self.is_counted(ty) {
            for side in [t, other] {
                if let ExprKind::Local(n) = &side.kind
                    && self.is_bare_loan(side)
                {
                    self.own_param(n);
                }
            }
        }
        let a = self.val(t, write);
        let temp = |g: &Self, v: &Val, e: &Expr| {
            v.mode == Mode::Own && !matches!(e.kind, ExprKind::Null) && !g.is_copy(v.ty)
        };
        let a_temp = temp(self, &a, t);
        let lend = |g: &mut Self, v: Val| if write { g.adapt_mut(v, null) } else { g.adapt_ref(&v, null) };
        let lent = lend(self, a);
        self.leave(test.1);
        let b = self.val(other, write);
        if a_temp || temp(self, &b, other) {
            // One side is made here, so both are values of their own.
            self.offered = offered;
            let test = self.cond(c, t);
            let dynamic = self.f.dynamic(ty);
            let a = self.own_as(t, null, dynamic);
            self.leave(test.1);
            let b = self.own_as(other, null, dynamic);
            // Each closure is of a type of its own.
            let closures = a.0.starts_with("Rc::new(") && b.0.starts_with("Rc::new(");
            let function = matches!(self.f.shape(ty), Shape::Fn) && !self.f.is_pointer(ty);
            let made = a.0.strip_prefix("Some(Rc::new(").and_then(|m| m.strip_suffix("))"));
            let a = if closures && function {
                format!("{} as {}", a.0, self.ty_there(ty))
            } else if let Some(made) = made.filter(|_| function && self.names_functions) {
                format!("Some(Rc::new({made}) as {})", self.ty_there(ty))
            } else {
                a.0
            };
            return self.made_as(two_ways(&test.0, &a, &b.0), BLOCK, ty, null);
        }
        let mut lent = lent;
        let mut other = lend(self, b);
        // Each side is a loan of the same type, also where nothing says which one that is.
        if null && self.is_text(ty) && other != "None" && lent != "None" {
            match (whole_text(&lent), whole_text(&other)) {
                (Some(text), None) => lent = text,
                (None, Some(text)) => other = text,
                _ => {}
            }
        }
        let mode = if write { Mode::Mut } else { Mode::Ref };
        if let Some(code) = found_if(&test.0, &lent, &other) {
            return Val { null, mode, ..self.own_val(code, ATOM, ty) };
        }
        let code = two_ways(&test.0, &lent, &other);
        Val { null, mode, ..self.own_val(code, BLOCK, ty) }
    }

    // ---- classes

    /// The classes of the family that are `class`, of those that are made.
    pub fn members_of(&self, class: &str) -> Vec<String> {
        self.family(class).members.iter().filter(|m| self.p.extends(m, class)).cloned().collect()
    }

    /// The pattern that an object of one of `members` matches.
    pub fn pattern_of(&mut self, members: &[String]) -> String {
        if self.is_exception(&members[0]) {
            let kinds: Vec<String> = members.iter().map(|m| self.kind_pattern(m)).collect();
            return kinds.join(" | ");
        }
        let family = self.family(&members[0]).clone();
        let name = self.type_name(&members[0]);
        let mut out = Vec::new();
        for m in members {
            match family.form {
                Form::Constants => {
                    out.extend(self.constants_of(m).into_iter().map(|c| format!("{name}::{}", camel(&c))))
                }
                Form::Flat if self.plan.held(self.p, m).is_empty() => {
                    out.push(format!("{name}Kind::{}", self.variant(m)))
                }
                Form::Flat => {
                    let head = format!("{name}Kind::{}", self.variant(m));
                    out.push(self.braced(m, &head, &["..".to_string()]))
                }
                Form::Struct => out.push("_".into()),
                _ => {
                    let empty =
                        super::items::lineage(self.p, m).iter().all(|c| self.p.classes[c].fields.is_empty());
                    let head = format!("{name}::{}", self.variant(m));
                    out.push(if empty { head } else { self.braced(m, &head, &["..".to_string()]) });
                }
            }
        }
        out.join(" | ")
    }

    /// An object of the class written out, or the pattern for one: `Circle { radius: 1 }`. The one
    /// value of a member of a union has no name: `Thing::Int(1)`.
    pub fn braced(&self, class: &str, head: &str, parts: &[String]) -> String {
        if parts.is_empty() {
            return head.to_string();
        }
        if self.family(class).parts {
            return match parts {
                [rest] if rest == ".." => format!("{head}(_)"),
                _ => format!("{head}({} {{ {} }})", self.part_name(class), parts.join(", ")),
            };
        }
        if !self.holds_one(class) {
            return format!("{head} {{ {} }}", parts.join(", "));
        }
        let bare = |p: &String| {
            let by = ["ref mut ", "ref "].into_iter().find(|by| p.starts_with(by)).unwrap_or("");
            let p = &p[by.len()..];
            format!("{by}{}", p.strip_prefix("value: ").unwrap_or(p))
        };
        format!("{head}({})", parts.iter().map(bare).collect::<Vec<_>>().join(", "))
    }

    /// What a pattern calls a field: an object that is all that a variant holds by what it is.
    pub fn bound_name(&self, class: &str, name: &str) -> String {
        let c = &self.p.classes[class];
        let field = c.fields.iter().find(|f| f.name == name && name == VALUE && c.source.is_some());
        let own = match field.map(|f| &f.ty) {
            Some(Type::Class(of, _)) => self.p.classes.get(of).map(|c| snake(&c.short)),
            _ => None,
        };
        match own {
            // A function that is called there has the name.
            Some(own) if self.called.contains(&own) => format!("{}_{own}", snake(&self.type_name(class))),
            Some(own) => own,
            None if name == VALUE => {
                self.p.called.get(&(self.method.clone(), class.to_string())).map_or(snake(name), |n| snake(n))
            }
            None => snake(name),
        }
    }

    /// The constants of an enum whose class is `member`.
    pub fn constants_of(&self, member: &str) -> Vec<String> {
        let family = self.family(member);
        family
            .classes
            .iter()
            .flat_map(|c| {
                self.p.classes[c]
                    .constants
                    .iter()
                    .filter(move |k| k.class.as_deref().unwrap_or(c) == member)
                    .map(|k| k.name.clone())
            })
            .collect()
    }

    /// Whether the class is a variant that is there to hold one value: `Thing::Int(1)`.
    pub fn holds_one(&self, class: &str) -> bool {
        self.p.classes[class].source.is_some()
            && (self.family(class).form == Form::Enum || self.varied(class, VALUE))
    }

    fn is(&mut self, e: &Expr, class: &Type) -> (String, u8) {
        let Type::Class(class, _) = class else {
            // Shapes are known: a value of another shape is never here.
            let v = self.val(e, false);
            return if v.null {
                (format!("{}.is_some()", tight(&v.code, v.prec, ATOM)), ATOM)
            } else {
                ("true".into(), ATOM)
            };
        };
        let v = self.val(e, false);
        let all =
            if self.is_exception(class) { self.failures_in(e) } else { self.family(class).members.clone() };
        let members: Vec<String> = all.iter().filter(|m| self.p.extends(m, class)).cloned().collect();
        if members.is_empty() {
            return ("false".into(), ATOM);
        }
        if members.len() == all.len() {
            return if v.null {
                (format!("{}.is_some()", tight(&v.code, v.prec, ATOM)), ATOM)
            } else {
                ("true".into(), ATOM)
            };
        }
        let pattern = self.pattern_of(&members);
        let form = self.family(class).form;
        let code = if self.pooled(class) && !v.null {
            let name = self.type_name(class);
            let pool = self.pool(&name);
            self.world(1);
            self.in_pool(&pool, (v.code, v.prec), e, false)
        } else if v.null {
            // Never one of a class where it is missing.
            let name = if self.pooled(class) || self.is_copy(v.ty) {
                v.code.clone()
            } else if self.is_shared(class) {
                self.lend_counted(e, v)
            } else {
                self.adapt_ref(&v, true)
            };
            let inner = if self.pooled(class) {
                let name = self.type_name(class);
                let pool = self.pool(&name);
                self.world(1);
                Self::slot(&pool, "it", ATOM)
            } else {
                "it".to_string()
            };
            let kind = if form == Form::Flat { ".kind" } else { "" };
            return (
                format!(
                    "{}.is_some_and(|it| matches!({inner}{kind}, {pattern}))",
                    tight(&name, if name.starts_with(['&', '*']) { UNARY } else { ATOM }, ATOM)
                ),
                ATOM,
            );
        } else if form != Form::Flat && self.is_shared(class) {
            self.behind_count(e, &v)
        } else {
            tight(&v.code, v.prec, ATOM)
        };
        if form == Form::Flat && !self.is_exception(class) {
            if members.len() == 1 && all.iter().all(|m| self.plan.held(self.p, m).is_empty()) {
                self.kind_equal(class);
                return (format!("{code}.kind == {pattern}"), 50);
            }
            return (format!("matches!({code}.kind, {pattern})"), ATOM);
        }
        (format!("matches!({code}, {pattern})"), ATOM)
    }

    pub fn kind_equal(&mut self, class: &str) {
        let i = self.family_index(class);
        self.derives.entry(i).or_default().insert("kind PartialEq");
    }

    /// The place with what works out its index done before, in a local, where the place is asked for
    /// twice and finding it again would do something or find another one. `whole` gives it its value.
    fn found_once(&mut self, target: &Expr, value: &Expr, whole: &Expr) -> Option<(Expr, String)> {
        let still = |e: &Expr| {
            let mut moves = false;
            let read = |e: &Expr, by: &Expr| {
                let mut same = false;
                walk_expr(e, &mut |x| same |= same_value(x, by), &mut |_| {});
                same
            };
            walk_expr(
                value,
                &mut |x| match &x.kind {
                    ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } => {
                        moves |= read(e, target);
                    }
                    ExprKind::Call { .. } | ExprKind::New { .. } => {
                        let mut shared = |e: &Expr| {
                            moves |= matches!(e.kind, ExprKind::Field { .. } | ExprKind::Static { .. });
                        };
                        walk_expr(e, &mut shared, &mut |_| {});
                    }
                    _ => {}
                },
                &mut |_| {},
            );
            crate::infer::pure(e) && !moves
        };
        let touches = &self.plan.touches;
        let again = |e: &Expr| {
            crate::infer::pure(e)
                || !touches.ordered(self.p, e, whole)
                || only_leads(e, target) && !touches.ordered(self.p, e, value)
        };
        let array = match &target.kind {
            ExprKind::Index { array, .. } => array,
            ExprKind::Field { obj, .. } => obj,
            _ => target,
        };
        if !again(array) {
            return None;
        }
        let ExprKind::Index { index, .. } = &target.kind else {
            return Some((target.clone(), String::new()));
        };
        if still(index) {
            return Some((target.clone(), String::new()));
        }
        let (at, _) = self.index_code(index);
        let name = self.free_name("at");
        self.names_used.insert(name.clone());
        let ty = self.f.of(index);
        let local = Local { size: true, declared: true, ..Local::new(&name, Mode::Own, ty) };
        self.locals.insert(name.clone(), local);
        let index = Expr { kind: ExprKind::Local(name.clone()), ..(**index).clone() };
        let kind = ExprKind::Index { array: Box::new(array.clone()), index: Box::new(index) };
        Some((Expr { kind, ..target.clone() }, format!("let {name} = {at}; ")))
    }

    // ---- calls

    /// The arguments are worked out first where they would conflict with the loan of `place`, which
    /// is what `at` says: in statements before this one, or in a block. Where the program can tell
    /// the order, the loan is taken first, and rustc says whether it can be.
    pub fn ahead(
        &mut self,
        top: bool,
        place: &mut String,
        args: &mut [(String, String)],
        at: &Expr,
        parts: &[&Expr],
    ) -> Option<String> {
        // Rust lends the receiver of a method once its arguments are there, if it has a name: they can
        // read it as long as they change nothing. An element is lent before them.
        if !place.contains(['[', '(']) && !parts.iter().any(|p| self.changes_things(p)) {
            return None;
        }
        self.all_ahead(top, place, args, at, parts)
    }

    /// Whether working out `e` changes anything that is there before.
    fn changes_things(&self, e: &Expr) -> bool {
        let mut found = self.changes_world(e);
        walk_expr(
            e,
            &mut |e| {
                found |= match &e.kind {
                    ExprKind::Call { class, method, .. } => {
                        let group = self.group_of(&(class.clone(), method.clone()));
                        self.d.mutable_self.contains(&group)
                            || self.d.mutable_params.iter().any(|(g, _)| *g == group)
                    }
                    ExprKind::Op(name, _) => name == "call" || crate::touches::changes(name),
                    ExprKind::Assign { .. } | ExprKind::Update { .. } => true,
                    _ => false,
                }
            },
            &mut |_| {},
        );
        found
    }

    /// The same for a method of slices, which a list lends before the arguments too.
    pub fn all_ahead(
        &mut self,
        top: bool,
        place: &mut String,
        args: &mut [(String, String)],
        at: &Expr,
        parts: &[&Expr],
    ) -> Option<String> {
        // `x.set(x.get() + 1)` reads `x` while it is lent only where `get` changes nothing.
        let mut changing = false;
        for part in parts {
            let call = &mut |e: &Expr| {
                if let ExprKind::Call { class, method, recv: Some(_), .. } = &e.kind {
                    let group = self.group_of(&(class.clone(), method.clone()));
                    changing |= !self.pooled(class) && self.d.mutable_self.contains(&group);
                }
                // `m.put(k, m.remove(old))`
                changing |= matches!(&e.kind, ExprKind::Op(name, of) if crate::touches::changes(name)
                    && crate::touches::changed(name, of).is_some_and(|of| crate::fill::same(of, at)));
            };
            walk_expr(part, call, &mut |_| {});
        }
        let twice = |a: &str| changing && a.contains(&format!("{place}."));
        let last = args.iter().rposition(|(_, a)| conflicts(place, a) || twice(a))?;
        let mut lets = String::new();
        // `self` is what it is, whatever the arguments do. A part of the world cannot be held while they
        // are given the world, and has the same name after them.
        let shared = mentions(place, "world") && args.iter().any(|(_, a)| mentions(a, "world"));
        if place != "self"
            && !shared
            && !args.iter().any(|(_, a)| twice(a))
            && parts.iter().any(|a| self.plan.touches.ordered(self.p, at, a))
        {
            let name = self.free_name("place");
            self.names_used.insert(name.clone());
            lets.push_str(&format!("let {name} = &mut {place};\n"));
            *place = name;
        }
        let root = place.split(['.', '[']).next().unwrap_or_default().to_string();
        lets += &self.named_before(&mut args[..=last], &root, &[]);
        if top {
            self.pre.push_str(&lets);
            return Some(String::new());
        }
        Some(lets)
    }

    /// Gives what a call is given names before it, but for what is the same in it anyway: constants, fields
    /// of locals that nothing changes, and what `stay` names. `root`: what the call is on.
    fn named_before(&mut self, args: &mut [(String, String)], root: &str, stay: &[usize]) -> String {
        let mut lets = String::new();
        let later: Vec<String> = args.iter().map(|(_, code)| code.clone()).collect();
        for (i, (name, code)) in args.iter_mut().enumerate() {
            if stay.contains(&i)
                || code.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '\'' || c == '"')
            {
                continue;
            }
            // A field of a local is the same later, unless one of the others can change it.
            if let Some((of, _)) = code.split_once('.')
                && code.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '.')
                && !matches!(of, "self" | "world")
                && of != root
                && !later[i + 1..].iter().any(|l| l.contains(" = ") || whole(l, of))
            {
                continue;
            }
            let name = self.free_name(name);
            self.names_used.insert(name.clone());
            // What is made here lives on in the name, and is lent where it is used.
            let made = |code: &str| code.ends_with([')', '?']) && !code.starts_with(['(', '*']);
            let ends = [".as_deref()", ".as_ref()"]
                .iter()
                .find_map(|l| Some((code.strip_suffix(l).filter(|c| made(c))?, "", *l)));
            let whole = code.strip_prefix('&').filter(|c| made(c) && !c.starts_with("mut "));
            let (own, before, after) = ends.or(whole.map(|c| (c, "&", ""))).unwrap_or((code, "", ""));
            lets.push_str(&format!("let {name} = {own};\n"));
            *code = format!("{before}{name}{after}");
        }
        lets
    }

    /// A name that nothing here has.
    pub fn free_name(&mut self, base: &str) -> String {
        if !self.has_name(base) {
            return base.to_string();
        }
        let mut n = 2;
        while self.has_name(&format!("{base}{n}")) {
            n += 1;
        }
        format!("{base}{n}")
    }

    /// `zone` for a part of an object, or `target_zone` where another one has that name.
    pub fn name_in(&mut self, place: &Expr, base: &str) -> String {
        let of = match &place.kind {
            ExprKind::Field { obj, .. } => match &unwrapped(obj).kind {
                ExprKind::Local(n) | ExprKind::Field { name: n, .. } => Some(snake(n)),
                _ => None,
            },
            _ => None,
        };
        let long = of.map(|of| format!("{of}_{base}")).filter(|n| !self.has_name(n));
        match long {
            Some(long) if self.has_name(base) || self.called.contains(base) => long,
            _ => self.free_name(base),
        }
    }

    pub fn has_name(&self, n: &str) -> bool {
        let is = |l: &Local, n: &str| {
            let named = |l: &Local| l.rust.trim_start_matches(['(', '*']).trim_end_matches(')') == n;
            named(l) || l.fields.as_ref().is_some_and(|f| f.values().any(named))
        };
        self.names_used.contains(n)
            || [&self.locals, &self.narrow, &self.built].into_iter().any(|m| m.values().any(|l| is(l, n)))
            || self.aliases.iter().any(|(_, l)| is(l, n))
    }

    /// A division of whole numbers by `r`, written `b`, where something sees that it is by zero.
    pub fn divided(&mut self, op: BinOp, a: &(String, u8), b: &(String, u8), r: &Expr) -> Option<String> {
        let whole = match op {
            BinOp::Div => "checked_div",
            BinOp::Rem => "checked_rem",
            _ => return None,
        };
        if matches!(r.kind, ExprKind::Int(n) if n != 0) {
            return None;
        }
        let class = self.failure_class("Arithmetic");
        match self.fate(&class, true) {
            Fate::Bare => None,
            Fate::End => {
                self.panics = true;
                None
            }
            fate => {
                let quotient = format!("{}.{whole}({})", tight(&a.0, a.1, ATOM), b.0);
                Some(self.or_failure(quotient, fate, &class, Some("\"/ by zero\"".into())))
            }
        }
    }

    /// What asks an object of a class for something that nobody ever makes one of: it fails, since
    /// the object is missing.
    fn of_nobody(&mut self, object: Option<&Expr>, ty: Ty) -> Val {
        self.panics = true;
        let Some(object) = object.filter(|r| self.f.null(self.f.of(r))) else {
            return self.own_val("unreachable!()", ATOM, ty);
        };
        let v = self.val(object, false);
        if is_none(&v.code) {
            return self.own_val("unreachable!()", ATOM, ty);
        }
        let class = self.failure_class("Null");
        let fate = self.fate(&class, true);
        if matches!(fate, Fate::Value | Fate::Carried) && crate::infer::pure(object) {
            let error = self.library_error(&class, Some("\"a missing value\".to_string()".into()));
            let code = self.raise(error, None, fate, false);
            return self.own_val(code.trim_end_matches(';'), BLOCK, ty);
        }
        let v = self.needed(v, object, false);
        let v = self.solid(v, false);
        // The handle of an object is a value, even where no object is.
        if matches!(self.f.shape(v.ty), Shape::Class(c) if self.pooled(c)) {
            return self.own_val(format!("{{\n{};\nunreachable!()\n}}", v.code), BLOCK, ty);
        }
        // There are such objects, but none of this class.
        if matches!(self.f.shape(v.ty), Shape::Class(c) if !self.family(c).members.is_empty()) {
            return self.own_val("unreachable!()", ATOM, ty);
        }
        let star = if v.mode == Mode::Own { "" } else { "*" };
        self.own_val(format!("match {star}{} {{}}", tight(&v.code, v.prec, ATOM)), BLOCK, ty)
    }

    /// An array of a field for a call that only looks at it but changes the object: it is out of the
    /// field meanwhile, where the call never comes back to that.
    fn lifted(&mut self, call: &Expr, a: &Expr, i: usize, to: Ty, top: bool) -> Option<String> {
        let ExprKind::Field { obj, class, name } = &a.kind else { return None };
        let lift = Repair::Lift(a.id);
        let t = self.f.of(a);
        if !top || self.post.is_none() || !self.f.is_lent(to) || self.f.null(t) || !self.can_be_taken(t) {
            return None;
        }
        // All that the call does but for reading the field.
        let mut rest = call.clone();
        if let ExprKind::Call { args, .. } = &mut rest.kind {
            args[i].kind = ExprKind::Null;
        }
        let line = call.line;
        let rest = [Stmt { line, kind: StmtKind::Expr(rest) }];
        let steady = matches!(obj.kind, ExprKind::This) || self.steady(obj, &rest);
        let place = (class.clone(), name.clone());
        if !steady || self.plan.touches.touched(self.p, &rest, &place) || !self.unseen_failures(&rest) {
            return None;
        }
        if !self.d.has(&lift) {
            let mark = self.mark(lift);
            return Some(format!("{mark}{}", self.lend(a, to, false)));
        }
        let v = self.container(a, true);
        let taken = self.free_name(&snake(name));
        self.names_used.insert(taken.clone());
        let (take, back) = super::body::taken_out(&v.code);
        self.pre.push_str(&format!("let {taken} = {take};\n"));
        self.post.as_mut().expect("asked above").push_str(&format!("{back} = {taken};\n"));
        Some(format!("&{taken}"))
    }

    /// Whether arrays of the type have one owner each, who can have an empty one for a while.
    fn can_be_taken(&self, t: Ty) -> bool {
        let short = |n: usize| n <= 32 && matches!(self.f.shape(self.f.arg(t, 0)), Shape::Prim(_));
        *self.f.shape(t) == Shape::Array && self.f.length(t).is_none_or(short) && !self.pooled_node(t)
    }

    /// What a method of the object itself gives, where a match has the object's fields lent to be
    /// changed: a question about these fields, such as `at < line.len()`, can be asked right there.
    fn asked_of_parts(&self, recv: &Expr, method: &str) -> Option<Expr> {
        let of = &self.method.0;
        if !matches!(recv.kind, ExprKind::This) || self.family(of).form != Form::Enum {
            return None;
        }
        let [one] = &self.members_of(of)[..] else { return None };
        let lent =
            |name: &String| self.d.mutable_locals.contains(&(self.method.clone(), format!("this.{name}")));
        if !self.built.keys().any(lent) {
            return None;
        }
        let owner = self.p.implementation(one, method)?;
        let body = self.p.methods.get(&(owner, method.to_string()))?.body.as_deref()?;
        let [Stmt { kind: StmtKind::Return(Some(own)), .. }] = body else { return None };
        let mut fine = crate::infer::pure(own);
        let (mut this, mut fields) = (0, 0);
        walk_expr(
            own,
            &mut |e| match &e.kind {
                ExprKind::This => this += 1,
                ExprKind::Field { obj, name, .. } if matches!(obj.kind, ExprKind::This) => {
                    fields += 1;
                    fine &= self.built.contains_key(name);
                }
                ExprKind::Local(_) | ExprKind::Call { .. } | ExprKind::Lambda { .. } => fine = false,
                _ => {}
            },
            &mut |_| {},
        );
        (fine && this == fields).then(|| own.clone())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn call(
        &mut self,
        e: &Expr,
        class: &str,
        method: &str,
        recv: Option<&Expr>,
        args: &[Expr],
        direct: bool,
        write: bool,
        top: bool,
    ) -> Val {
        let ty = self.f.of(e);
        // An interface of the library asks for a method, and the object is known to be one of a class.
        let class = match recv.map(|r| &r.ty) {
            Some(Type::Class(own, _))
                if !direct
                    && self.p.classes.contains_key(own)
                    && self.p.extends(own, class)
                    && self.type_name(own) != self.type_name(class) =>
            {
                own
            }
            _ => class,
        };
        let mut owners: Vec<String> = if direct {
            vec![class.to_string()]
        } else {
            self.p.targets(class, method).into_iter().map(|(_, o)| o).collect()
        };
        owners.sort();
        owners.dedup();
        let Some(first) = owners.first().cloned() else {
            let made: Vec<&String> = self.p.made(class).collect();
            if !made.is_empty() {
                // An enum has the method from its library class.
                let enums = made.iter().all(|c| self.p.classes[*c].kind == ClassKind::Enum);
                if let Some(recv) = recv.filter(|_| enums && method == "name/0") {
                    return self.op(e, "enum.name", std::slice::from_ref(recv), false);
                }
                let code = self.error(format!("a call of {class}.{method}, which no object of it has"));
                return self.own_val(code, ATOM, ty);
            }
            let mut first = String::new();
            if recv.is_some_and(|r| self.f.null(self.f.of(r))) && !args.iter().all(crate::infer::pure) {
                if !recv.is_some_and(crate::infer::pure) {
                    let what = "a call on an object that is always missing, with arguments that do something";
                    let code = self.error(what);
                    return self.own_val(code, ATOM, ty);
                }
                // What is given is worked out before the object turns out to be missing.
                for a in args.iter().filter(|a| !crate::infer::pure(a)) {
                    first.push_str(&format!("{};\n", self.effect(a)));
                }
            }
            let v = self.of_nobody(recv, ty);
            if first.is_empty() {
                return v;
            }
            return self.own_val(format!("{{\n{first}{}\n}}", v.code), BLOCK, ty);
        };
        // The object is of the only class that has the method, whatever interface asks for it.
        let known = recv.is_some_and(|r| {
            matches!(self.f.shape(self.f.of(r)), Shape::Class(k)
                if self.family_index(k) == self.family_index(&first))
        });
        let class = match owners.len() {
            1 if known && self.family_index(class) != self.family_index(&first) => first.as_str(),
            _ => class,
        };
        let key = (first.clone(), method.to_string());
        if !self.p.methods.contains_key(&key) {
            let code = self.error(format!("a call of {class}.{method}, which is not there"));
            return self.own_val(code, ATOM, ty);
        }
        // What every constant has is asked of it directly, also where an interface declares it.
        if let ([_], Some(r)) = (&owners[..], recv)
            && let Some([Stmt { kind: StmtKind::Return(Some(own)), .. }]) =
                self.p.methods[&key].body.as_deref()
            && let ExprKind::Op(op, on) = &own.kind
            && matches!(op.as_str(), "enum.name" | "enum.ordinal")
            && matches!(on[..], [Expr { kind: ExprKind::This, .. }])
        {
            return self.op(e, &op.clone(), std::slice::from_ref(r), false);
        }
        if let Some(own) = recv.and_then(|r| self.asked_of_parts(r, method)) {
            return self.val(&own, false);
        }
        let group = self.group_of(&key);
        // The text of an object that needs nothing else is what is written for it anywhere.
        if let (Some(r), "toString/0", false) = (recv, method, direct)
            && let Shape::Class(c) = self.f.shape(self.f.of(r)).clone()
            && self.displays(&c, &group, &owners)
        {
            let v = self.val(r, false);
            let v = self.needed(v, r, false);
            let v = self.solid(v, false);
            let prec = v.prec;
            if let super::text::Piece::Code(code, _) = self.class_piece(v, &c) {
                let made = code.ends_with(".to_string()");
                let code = if made { code } else { format!("{}.to_string()", tight(&code, prec, ATOM)) };
                return self.own_val(code, ATOM, ty);
            }
        }
        let name = if owners.len() == 1 && (direct || !self.plan.for_all(class, method)) {
            self.want(Wanted::Method(key.clone()));
            self.method_name(&key)
        } else {
            self.want(Wanted::Dispatch(self.family(class).name.clone(), method.to_string()));
            self.dispatch_name(class, method)
        };
        let level = self.world_of(&key);
        let m = &self.p.methods[&key];
        let mut codes: Vec<(String, String)> = Vec::new();
        let mut lends = recv.is_some() && self.by_loan(class, &group, None);
        for (i, (a, p)) in args.iter().zip(&m.params).enumerate() {
            let to = self.f.locals[&(key.clone(), p.name.clone())];
            let at = (group.clone(), i.to_string());
            let changed = self.d.mutable_params.contains(&at);
            let code = if !changed && let Some(lifted) = self.lifted(e, a, i, to, top) {
                lifted
            } else if self.lent_param(&key, &group, i) {
                lends = true;
                let Shape::Class(c) = self.f.shape(to).clone() else { unreachable!("asked by lent_param") };
                match self.lent_object(a, false) {
                    Some(object) => object,
                    None => {
                        let mark = self.mark(Repair::Place(group.clone(), Some(i)));
                        format!("{mark}&{}", self.object(a, &c, false))
                    }
                }
            } else if self.d.owned_params.contains(&at) || self.is_copy(to) {
                self.own(a, to)
            } else {
                let exclusive = self.d.mutable_params.contains(&at);
                let changing = level == 2 || args[i + 1..].iter().any(|a| self.changes_world(a));
                let stale = !exclusive
                    && self.is_text(to)
                    && args[i + 1..]
                        .iter()
                        .any(|b| self.changes_things(b) && self.plan.touches.ordered(self.p, a, b));
                // `self.build(&self.whole)`, which changes the object that it is lent a part of.
                let within = !exclusive
                    && recv.is_some_and(|r| within(a, r))
                    && self.d.mutable_self.contains(&group)
                    && !self.pooled(class)
                    && self.is_value(self.f.of(a));
                if stale || within && self.d.has(&Repair::Clone(a.id)) {
                    self.lend_copy(a, to)
                } else if within {
                    let mark = self.mark(Repair::Clone(a.id));
                    format!("{mark}{}", self.lend_beside(a, to, exclusive, changing))
                } else {
                    self.lend_beside(a, to, exclusive, changing)
                }
            };
            codes.push((snake(p.name.split('#').next().unwrap_or("value")), code));
        }
        if level > 0 {
            self.world(level);
        }
        // The world cannot change between the loan of an object and the call.
        if lends && args.iter().any(|a| self.changes_world(a)) {
            for i in 0..args.len() {
                if self.lent_param(&key, &group, i) {
                    self.need_place(group.clone(), Some(i));
                }
            }
            if recv.is_some() && self.by_loan(class, &group, None) {
                self.need_place(group.clone(), None);
            }
        }
        // A field that is read beside a loan of its object: `run(&mut game, game.seed)`.
        let mut first = String::new();
        let path = |c: &str| c.contains('.') && c.chars().all(|c| c.is_alphanumeric() || "_.".contains(c));
        for i in 1..codes.len() {
            let known = &self.d.mutable_params;
            let given = super::chains::marked(&codes[i].1).1;
            let beside = (0..i).any(|j| {
                let lent = super::chains::marked(&codes[j].1).1.trim_start_matches("&mut ");
                known.contains(&(group.clone(), j.to_string())) && conflicts(lent, given)
            });
            // Or a number that is asked of it: `reverse(&mut list, 0, list.len())`.
            let asked = !path(given) && self.is_copy(self.f.of(&args[i])) && crate::infer::pure(&args[i]);
            // Or a new one that is as long: `sort(&mut list, &mut vec![0; list.len()])`.
            let made = !path(given)
                && crate::touches::made_of(&args[i]).is_some_and(|of| of.iter().all(crate::infer::pure));
            if beside && (path(given) || asked || made) && args[..i].iter().all(crate::infer::pure) {
                let named =
                    if path(given) { given.rsplit('.').next().unwrap_or("value") } else { &codes[i].0 };
                let name = self.free_name(named);
                self.names_used.insert(name.clone());
                let lent = ["&mut ", "&"].into_iter().find(|l| made && given.starts_with(l)).unwrap_or("");
                let word = if lent == "&mut " { "mut " } else { "" };
                let whole = if lent.is_empty() { &codes[i].1 } else { &given[lent.len()..] };
                first.push_str(&format!("let {word}{name} = {whole};\n"));
                codes[i].1 = format!("{lent}{name}");
            }
        }
        // Java works out what is given before the object turns out to be missing.
        if let Some(r) = recv
            && self.misses(r)
        {
            for i in 0..codes.len() {
                if self.plan.touches.quiet(self.p, &args[i], &[]) {
                    continue;
                }
                if !crate::infer::pure(r) || self.plan.touches.ordered(self.p, r, &args[i]) {
                    let what = "a call on an object that can be missing, where what it is given changes it";
                    let code = self.error(what);
                    return self.own_val(code, ATOM, ty);
                }
                let (mark, given) = super::chains::marked(&codes[i].1);
                let lent = ["&mut ", "&"].into_iter().find(|l| given.starts_with(l)).unwrap_or("");
                let (mark, given) = (mark.to_string(), given[lent.len()..].to_string());
                let name = self.free_name(&codes[i].0);
                self.names_used.insert(name.clone());
                let word = if lent == "&mut " { "mut " } else { "" };
                first.push_str(&format!("let {word}{name} = {given};\n"));
                codes[i].1 = format!("{mark}{lent}{name}");
            }
        }
        if top {
            self.pre.push_str(&std::mem::take(&mut first));
        }
        // A part that is lent beside its whole, which the call can change: a copy of it.
        for i in 0..codes.len() {
            let (mark, given) = super::chains::marked(&codes[i].1);
            let Some(part) = given.strip_prefix('&').filter(|part| path(part)) else { continue };
            let whole = (0..codes.len()).any(|j| {
                let lent = super::chains::marked(&codes[j].1).1.trim_start_matches("&mut ");
                self.d.mutable_params.contains(&(group.clone(), j.to_string()))
                    && part.strip_prefix(lent).is_some_and(|rest| rest.starts_with('.'))
            });
            if whole {
                self.note_copy(self.f.of(&args[i]));
                codes[i].1 = format!("{mark}&{part}.clone()");
            }
        }
        let mut prefix = String::new();
        // What is lent cannot be changed by what is worked out after it: `score(&card, card.next())`.
        let lent = |code: &str| {
            let given = super::chains::marked(code).1;
            let of = given.strip_prefix("&mut ").or(given.strip_prefix('&'))?;
            (path(of) || super::ops::is_name(of)).then(|| of.to_string()).filter(|of| !mentions(of, "world"))
        };
        let spoils = |i: usize| {
            self.changes_things(&args[i])
                && codes[..i].iter().filter_map(|(_, c)| lent(c)).any(|of| conflicts(&of, &codes[i].1))
        };
        if let Some(last) = (1..codes.len()).rev().find(|i| spoils(*i))
            && recv.is_none_or(|r| {
                crate::infer::pure(r) && !args.iter().any(|a| self.plan.touches.ordered(self.p, r, a))
            })
        {
            let stay: Vec<usize> = (0..=last).filter(|i| lent(&codes[*i].1).is_some()).collect();
            first += &self.named_before(&mut codes[..=last], "", &stay);
        }
        let mut code = match recv {
            Some(r) if self.by_loan(class, &group, None) => {
                let write = self.d.mutable_self.contains(&group);
                let mut place = self.object(r, class, write);
                if write && place.starts_with("world") {
                    let parts: Vec<&Expr> = args.iter().collect();
                    if parts.iter().any(|a| self.plan.touches.ordered(self.p, r, a)) {
                        self.need_place(group.clone(), None);
                    }
                    prefix = self.ahead(top, &mut place, &mut codes, r, &parts).unwrap_or_default();
                }
                let mark = self.mark(Repair::Place(group.clone(), None));
                format!("{mark}{place}.{name}")
            }
            Some(r) if self.takes_object(class, &group) => {
                let (object, prec) = self.own_in(r, false, false, false);
                let mark = self.mark(Repair::Keep(group.clone()));
                format!("{mark}{}.{name}", tight(&object, prec, ATOM))
            }
            Some(r) => {
                if self.by_count(class, &group) && self.is_bare_loan(r) {
                    match &r.kind {
                        ExprKind::Local(n) => self.own_param(n),
                        _ => self.need_place(self.group.clone(), None),
                    }
                }
                let write = self.d.mutable_self.contains(&group) && !self.pooled(class);
                let mut v = self.val(r, write);
                // Nothing is ever there.
                if is_none(&v.code) && args.iter().all(crate::infer::pure) {
                    self.panics = true;
                    return self.own_val("unreachable!()", ATOM, ty);
                }
                if level == 2 && !write && !self.pooled(class) {
                    v = self.apart_from_world(v);
                }
                let v = self.solid(v, write);
                let mut place = tight(&v.code, v.prec, ATOM);
                // An object within what is shared cannot be lent to a method that changes all of
                // that, nor be changed by one that looks at it.
                let within =
                    v.mode != Mode::Own && place.trim_start_matches(['&', '*', '(']).starts_with("world.");
                if within
                    && !self.pooled(class)
                    && (level == 2 || level == 1 && write)
                    && !self.is_value(v.ty)
                    && let Some(r) = self.sharing(v.ty)
                {
                    self.repair(r);
                }
                // The place of an object in a pool goes by value: it is read before the arguments.
                let shared = mentions(&place, "world");
                let changed = shared && (level == 2 || args.iter().any(|a| self.changes_world(a)));
                // Nor can a method look at an object that its arguments change.
                let changed = changed || args.iter().any(|a| self.changes_things(a));
                if !self.pooled(class) && (write || changed) {
                    let parts: Vec<&Expr> = args.iter().collect();
                    prefix = self.ahead(top, &mut place, &mut codes, r, &parts).unwrap_or_default();
                }
                format!("{place}.{name}")
            }
            // A local of the same name hides the function.
            None if [&self.locals, &self.built, &self.narrow]
                .into_iter()
                .flat_map(|m| m.values())
                .chain(self.aliases.iter().map(|(_, l)| l))
                .any(|l| l.rust.trim_start_matches(['(', '*']).trim_end_matches(')') == name) =>
            {
                format!("self::{name}")
            }
            None => name,
        };
        let mut list: Vec<String> = codes.into_iter().map(|(_, c)| c).collect();
        if level > 0 {
            list.push("world".into());
        }
        code = format!("{code}({})", list.join(", "));
        let mut prec = ATOM;
        if self.failures.fails.contains(&group) {
            (code, prec) = self.unfold(code);
        }
        prefix.insert_str(0, &first);
        if !prefix.is_empty() {
            code = format!("{{ {prefix}{code} }}");
            prec = BLOCK;
        }
        let ret = self.f.returns[&key];
        if self.f.orders.contains(&key) {
            return self.own_val(format!("{} as i32", tight(&code, prec, AS)), AS, ret);
        }
        let null = self.f.null(ret);
        let mode = if self.is_copy(ret) || !self.lends(&key) {
            Mode::Own
        } else {
            if write {
                self.d.changed |= self.d.mutable_returns.insert(group.clone());
            }
            if self.d.mutable_returns.contains(&group) { Mode::Mut } else { Mode::Ref }
        };
        if mode != Mode::Own {
            code = format!("{}{code}", self.mark(Repair::Return(group)));
        }
        let boxed = mode == Mode::Own && self.in_box(ret, null);
        Val { code, prec, mode, ty: ret, null, boxed }
    }

    /// Whether the method takes its object, which nobody uses after it, instead of a loan of it.
    pub fn takes_object(&self, class: &str, group: &MethodKey) -> bool {
        self.p.takes.contains(&(class.to_string(), group.1.clone()))
            && !self.d.has(&Repair::Keep(group.clone()))
            && !self.is_exception(class)
            && !self.pooled(class)
            && !self.is_shared(class)
            && !self.family(class).copy
            && self.family(class).form == Form::Struct
    }

    /// Whether a method gives its caller a loan of something it already has.
    pub fn lends(&self, k: &MethodKey) -> bool {
        let ret = self.f.returns[k];
        let kind = self.p.methods[k].kind;
        // What stands open in a method may lend nothing.
        let open = |s: &Stmt| matches!(&s.kind, StmtKind::Expr(e) if crate::left::is_open(e));
        kind != MethodKind::Ctor
            && !self.p.methods[k].body.as_ref().is_some_and(|b| b.first().is_some_and(open))
            && !self.is_copy(ret)
            && !self.takes_object(&k.0, &self.group_of(k))
            && !matches!(self.f.shape(ret), Shape::Fn | Shape::Void)
            && !self.d.has(&Repair::Return(self.group_of(k)))
    }

    /// The call that `value` takes the result of, where that is what the method gives, too:
    /// `return self.next()` for `return Ok(self.next()?)`.
    pub fn handed_on<'v>(&mut self, e: &Expr, value: &'v str) -> Option<&'v str> {
        let ExprKind::Call { class, method, direct, .. } = &e.kind else { return None };
        let call = value.strip_suffix('?')?;
        let within = |a: &Around| matches!(a, Around::Function | Around::Closure { .. });
        if !self.fails_here() || self.around.iter().any(within) {
            return None;
        }
        let owner = if *direct {
            class.clone()
        } else {
            self.p.targets(class, method).into_iter().map(|t| t.1).min()?
        };
        let key = (owner, method.clone());
        let given = self.f.returns[&key];
        let same = match self.ret {
            super::body::Ret::Value(ty) => !self.lends(&key) && self.ty(given) == self.ty(ty),
            super::body::Ret::Lent(ty) => {
                let (a, b) = (self.group_of(&key), self.group.clone());
                let (a, b) = (self.d.mutable_returns.contains(&a), self.d.mutable_returns.contains(&b));
                self.lends(&key)
                    && a == b
                    && self.loan_ty(given, self.f.null(given), a) == self.loan_ty(ty, self.f.null(ty), b)
            }
            _ => false,
        };
        // Past the marks before it.
        let mut code = call;
        while let Some(rest) = code.strip_prefix("/*") {
            code = rest.split_once("*/")?.1;
        }
        (same && !code.starts_with(['&', '*'])).then_some(call)
    }

    /// Takes the value out of a `Result`, or takes the failure to where it goes.
    pub fn unfold(&mut self, code: String) -> (String, u8) {
        let mut function = false;
        for a in self.around.iter().rev() {
            match a {
                Around::Closure { .. } => return (format!("{code}?"), ATOM),
                Around::Function => {
                    function = true;
                    break;
                }
                Around::Finally(_) | Around::Labeled { .. } | Around::Loop { .. } => {}
            }
        }
        if !function && self.fails_here() {
            return (format!("{code}?"), ATOM);
        }
        self.helpers.insert("Error");
        if self.watched() {
            return (format!("{code}.unwrap_or_else(|error| panic_any(error))"), ATOM);
        }
        self.panics = true;
        (format!("{code}.unwrap()"), ATOM)
    }

    fn create(&mut self, e: &Expr, ctor: &str, args: &[Expr]) -> Val {
        let ty = self.f.of(e);
        let Type::Class(class, _) = &e.ty else {
            let code = self.error("an object of no class");
            return self.own_val(code, ATOM, ty);
        };
        if self.is_exception(class) {
            let code = self.new_exception(class, ctor, args);
            return self.own_val(code, ATOM, ty);
        }
        let key = (class.clone(), ctor.to_string());
        // It gets behind its pointer once it is filled in.
        let young = self.f.young.made.contains(&e.id);
        let m = self.p.methods.get(&key).unwrap_or_else(|| panic!("{class} has no {ctor}"));
        let lent = self.lent_to(&key);
        let mut codes: Vec<(String, String)> = Vec::new();
        for (i, (a, p)) in args.iter().zip(&m.params).enumerate() {
            let to = self.f.locals[&(key.clone(), p.name.clone())];
            let at = (key.clone(), i.to_string());
            let code = if self.d.owned_params.contains(&at) || self.is_copy(to) {
                self.own(a, to)
            } else {
                let changing =
                    self.world_of(&key) == 2 || args[i + 1..].iter().any(|a| self.changes_world(a));
                self.lend_beside(a, to, self.d.mutable_params.contains(&at), changing)
            };
            let held = lent.iter().find(|(of, _)| *of == i).map(|(_, field)| field.clone());
            let mark = held.map(|field| self.mark(Repair::Held(class.clone(), field))).unwrap_or_default();
            let code = mark + &code;
            codes.push((snake(p.name.split('#').next().unwrap_or("value")), code));
        }
        if let Some(mut fields) = self.literal_form(&key) {
            // Where the order makes no difference, it is that of the struct.
            if as_they_are(args) {
                let places: Vec<&str> = super::items::lineage(self.p, class)
                    .iter()
                    .flat_map(|c| &self.p.classes[c].fields)
                    .map(|f| f.name.as_str())
                    .collect();
                fields.sort_by_key(|(name, _)| places.iter().position(|p| p == name));
            }
            // A constructor that only keeps its arguments: the struct itself, written out.
            let name = self.type_name(class);
            let family = self.family(class).form;
            let mut parts = Vec::new();
            if family == Form::Flat {
                parts.push(format!("kind: {name}Kind::{}", self.variant(class)));
            }
            for (field, filled) in &fields {
                let f = self.field_name(super::items::owner_of(self.p, class, field), field);
                let value = &match filled {
                    Filled::With(i, turn) => turn(&codes[*i].1),
                    Filled::Always(code) => code.clone(),
                };
                parts.push(if super::items::bare(value) == f {
                    value.clone()
                } else {
                    format!("{f}: {value}")
                });
            }
            let head =
                if family == Form::Enum { format!("{name}::{}", self.variant(class)) } else { name.clone() };
            let code = self.braced(class, &head, &parts);
            let code = if self.is_shared(class) && !young { format!("Rc::new({code})") } else { code };
            return self.own_val(code, ATOM, ty);
        }
        self.want(Wanted::Method(key.clone()));
        let name = self.method_name(&key);
        let level = self.world_of(&key);
        let mut list: Vec<String> = codes.into_iter().map(|(_, c)| c).collect();
        if level > 0 {
            self.world(level);
            list.push("world".into());
        }
        let code = format!("{}::{name}({})", self.type_name(class), list.join(", "));
        let (code, prec) =
            if self.failures.fails.contains(&self.group_of(&key)) { self.unfold(code) } else { (code, ATOM) };
        let (code, prec) =
            if self.is_shared(class) && !young { (format!("Rc::new({code})"), ATOM) } else { (code, prec) };
        self.own_val(code, prec, ty)
    }

    /// The parameters of a constructor that the object holds a loan of, each with the field.
    fn lent_to(&self, ctor: &MethodKey) -> Vec<(usize, String)> {
        if !self.plan.borrowed.iter().any(|(c, _)| *c == ctor.0) {
            return Vec::new();
        }
        let m = &self.p.methods[ctor];
        let plan = crate::construct::plan(m.body.as_deref().unwrap_or_default());
        let lent = plan.parts.iter().filter_map(|part| {
            let crate::construct::Part::Field(name, Expr { kind: ExprKind::Local(n), .. }) = part else {
                return None;
            };
            let i = m.params.iter().position(|p| p.name == *n)?;
            self.plan.lends(&ctor.0, name).then(|| (i, name.to_string()))
        });
        lent.collect()
    }

    /// The fields that a constructor fills with its parameters, if that is all it does. Such an
    /// object is written as a struct where it is made: always for records and variants.
    fn literal_form(&mut self, key: &MethodKey) -> Option<Vec<(String, Filled)>> {
        let fields: usize =
            super::items::lineage(self.p, &key.0).iter().map(|c| self.p.classes[c].fields.len()).sum();
        let form = self.family(&key.0).form;
        if form == Form::Flat
            || self.family(&key.0).members.len() > 1 && form != Form::Enum
            || self.pooled(&key.0)
        {
            return None;
        }
        let m = &self.p.methods[key];
        let plan = crate::construct::plan(m.body.as_deref().unwrap_or_default());
        if !plan.rest.is_empty() || plan.fields.len() != fields {
            return None;
        }
        // What every such object has is said in one place, unless there is only one to say it.
        let short = plan.fields.len() == m.params.len()
            || m.params.len() > MANY && self.common.made_once(self.p, key);
        if !short {
            return None;
        }
        let mut out: Vec<(String, Filled)> = Vec::new();
        for part in &plan.parts {
            let crate::construct::Part::Field(name, value) = part else { return None };
            if is_constant(value) {
                let owner = super::items::owner_of(self.p, &key.0, name).to_string();
                let to = self.f.fields[&(owner, name.to_string())];
                let code = self.own(value, to);
                out.push((name.to_string(), Filled::Always(code)));
                continue;
            }
            let ExprKind::Local(n) = &value.kind else { return None };
            let i = m.params.iter().position(|p| p.name == *n)?;
            let owner = super::items::owner_of(self.p, &key.0, name).to_string();
            if out.iter().any(|(_, f)| matches!(f, Filled::With(j, _) if *j == i)) {
                return None;
            }
            let at = (key.clone(), i.to_string());
            let ty = self.f.locals[&(key.clone(), n.clone())];
            let (to, null) = self.repr_of_field(&owner, name);
            // What the field needs that the value does not have: only where nothing but the literal
            // is a place for it.
            let lent = self.plan.lends(&owner, name);
            let text = !lent && *self.f.shape(ty) == Shape::Str && self.f.dynamic(ty) != self.f.dynamic(to);
            let boxed = self.field_boxed(&owner, name)
                && !self.in_box(ty, self.f.null(ty))
                && !matches!(self.f.shape(ty), Shape::Class(c) if self.is_shared(c));
            let counted = boxed && self.pointer_to(ty) == "Rc";
            let turn: Turn = match (self.f.null(ty) != null, text) {
                (false, false) if !boxed => |code| code.to_string(),
                (false, true)
                    if self.f.null(ty) && !self.f.dynamic(ty) && crate::dissolve::takes_fields(&key.1) =>
                {
                    |code| match code {
                        "None" => code.to_string(),
                        _ => format!("{}.map(str::to_string)", receiver(code)),
                    }
                }
                _ if !crate::dissolve::takes_fields(&key.1)
                    || self.f.null(ty)
                    || text && self.f.dynamic(ty) =>
                {
                    return None;
                }
                (false, false) if counted => |code| format!("Rc::new({code})"),
                (true, false) if counted => |code| format!("Some(Rc::new({code}))"),
                (false, false) => |code| format!("Box::new({code})"),
                (true, false) if boxed => |code| format!("Some(Box::new({code}))"),
                (true, false) => |code| format!("Some({code})"),
                (false, true) => |code| format!("{}.to_string()", receiver(code)),
                (true, true) => |code| format!("Some({}.to_string())", receiver(code)),
            };
            if !lent && !self.is_copy(ty) {
                self.d.changed |= self.d.owned_params.insert(at);
            }
            out.push((name.to_string(), Filled::With(i, turn)));
        }
        let given = |f: &Filled| if let Filled::With(i, _) = f { *i } else { usize::MAX };
        out.sort_by_key(|(_, f)| given(f));
        (out.iter().filter(|(_, f)| given(f) < usize::MAX).count() == m.params.len()).then_some(out)
    }

    /// The name of a method, in its type's `impl` or as a function of its own.
    pub fn method_name(&mut self, k: &MethodKey) -> String {
        let m = &self.p.methods[k];
        let (kind, short, params) = (m.kind, m.short.clone(), m.params.len());
        let class = &self.p.classes[&k.0];
        let class_short = match kind {
            // One of the kinds of its family's objects is called what it is among them.
            MethodKind::Ctor | MethodKind::Instance if self.family(&k.0).members.contains(&k.0) => {
                snake(&self.variant(&k.0))
            }
            _ => snake(class.short.strip_suffix("Methods").unwrap_or(&class.short)),
        };
        let class_short = class_short.trim_end_matches('_').to_string();
        let key = format!("{}.{}", k.0, k.1);
        let several = kind == MethodKind::Instance && {
            let family = self.family(&k.0);
            family.members.len() > 1
                && family
                    .classes
                    .iter()
                    .any(|c| *c != k.0 && self.p.methods.contains_key(&(c.clone(), k.1.clone())))
        };
        let overloads = self.overloads(k);
        let least = overloads.iter().map(|o| self.p.methods[o].params.len()).min().unwrap_or(0);
        let of_type = overloads
            .iter()
            .filter(|o| *o != k && !matches!(kind, MethodKind::Ctor))
            .find_map(|o| by_type(&self.p.methods[k].params, &self.p.methods[o].params));
        let overloads = overloads.len();
        // Overloads are told apart by what they take that the shortest one does not, or by its type.
        let more = if let Some(kind) = of_type {
            kind
        } else if overloads > 1 && params > 0 {
            let m = &self.p.methods[k];
            let own = &m.params[if m.params.len() > least { least } else { 0 }..];
            if kind == MethodKind::Ctor { with(own) } else { told_apart(own) }
        } else {
            class_short.clone()
        };
        match kind {
            MethodKind::Ctor => {
                let scope = self.type_name(&k.0);
                let one = self.family(&k.0).members.len() < 2;
                if crate::construct::copies(&self.p.methods[k]) {
                    let name = if one { "copy_of".to_string() } else { format!("copy_of_{class_short}") };
                    return self.function_name(&scope, &key, &name, &class_short);
                }
                let base = if one { "new".to_string() } else { format!("new_{class_short}") };
                // One that starts with what another object has is called after what it changes.
                if base == "new" && k.1.contains(":base,") {
                    let name = with(&self.p.methods[k].params[1..]);
                    return self.function_name(&scope, &key, &name, &class_short);
                }
                if base == "new" && overloads > 1 && params > least {
                    return self.function_name(&scope, &key, &more, &class_short);
                }
                self.function_name(&scope, &key, &base, &more)
            }
            MethodKind::Static if self.is_free(k) => {
                let mut base = snake(&short);
                if crate::support::helper(&base, self.p.traps) {
                    self.like_helpers.insert(base.clone());
                }
                if self.d.clashing.contains(&base) {
                    // A name of the support library's: what it works on tells it apart.
                    let on = self.p.methods[k]
                        .params
                        .last()
                        .map_or_else(|| class_short.clone(), |p| snake(&p.name));
                    base = format!("{base}_{on}");
                }
                self.function_name("", &key, &base, &more)
            }
            MethodKind::Static => {
                let ty = self.type_name(&k.0);
                let name = self.function_name(&ty.clone(), &key, &snake(&short), &more);
                format!("{ty}::{name}")
            }
            MethodKind::Instance => {
                let scope = self.type_name(&k.0);
                let ordered = self.p.implementation(&k.0, "compareTo/1").is_some();
                let short = match (self.kind_taken(k), spoken(&short, params), params) {
                    (Some(kind), ..) => format!("{}_{kind}", snake(&short).trim_end_matches('_')),
                    // Whatever has an order has methods of these names, and Rust takes those.
                    (None, s, 1) if ordered && s == "max" => "larger".to_string(),
                    (None, s, 1) if ordered && s == "min" => "smaller".to_string(),
                    (None, s, _) => s,
                };
                // Of those that one type has for its kinds, what they do comes first:
                // `update_page(..)`, but `page_height()`.
                let does = params > 0 || self.p.methods[k].ret == Type::Void;
                let base = match several {
                    true if does && short != "drop" => {
                        format!("{}_{class_short}", short.trim_end_matches('_'))
                    }
                    true => format!("{class_short}_{short}"),
                    // `to_string` gives a text of its own.
                    false if k.1 == "toString/0" && self.has_text(k) => "as_str".to_string(),
                    false => short,
                };
                let name = self.function_name(&scope, &key, &base, &more);
                self.by_id_of(name, &k.0, &scope)
            }
        }
    }

    /// What a method takes, where that is all that tells it from several others: `visit_text(text)` and
    /// `visit_link(link)`, for `visit(Text text)` and `visit(Link link)`.
    fn kind_taken(&self, key: &MethodKey) -> Option<String> {
        const SEVERAL: usize = 3;
        fn types(name: &str) -> Vec<&str> {
            name.split_once(':').map_or_else(Vec::new, |(_, types)| types.split(',').collect())
        }
        let own = types(&key.1);
        let all: Vec<Vec<&str>> =
            self.overloads(key).iter().map(|k| types(&k.1)).filter(|t| t.len() == own.len()).collect();
        if own.is_empty() || all.len() < SEVERAL {
            return None;
        }
        let of_program = |name: &str| self.p.classes.values().any(|c| c.short == name);
        let at = (0..own.len()).find(|i| {
            let mut seen = HashSet::new();
            all.iter().all(|t| seen.insert(t[*i]) && of_program(t[*i]))
        })?;
        Some(snake(own[at]).trim_end_matches('_').to_string())
    }

    pub fn dispatch_name(&mut self, class: &str, method: &str) -> String {
        let scope = self.type_name(class);
        let short = method.split('/').next().unwrap_or(method);
        let params = method.split(['/', ':']).nth(1).map_or(0, |n| usize::from(n != "0"));
        let short = match self.kind_taken(&(class.to_string(), method.to_string())) {
            Some(kind) => format!("{}_{kind}", snake(short).trim_end_matches('_')),
            None => spoken(short, params),
        };
        let name = self.function_name(&scope, &format!("dispatch {method}"), &short, "of");
        self.by_id_of(name, class, &scope)
    }

    /// Whether the method lends a text that is there, for which the object is all that it needs.
    fn has_text(&self, k: &MethodKey) -> bool {
        self.lends(k)
            && !self.f.null(self.f.returns[k])
            && !self.pooled(&k.0)
            && self.d.world.get(&self.group_of(k)).is_none_or(|level| *level == 0)
    }

    /// The name of a method, with a mark where others know the objects by their ids.
    fn by_id_of(&self, name: String, class: &str, scope: &str) -> String {
        if self.pooled(class) { format!("{name}{}{scope}", super::methods::MARK) } else { name }
    }

    /// Whether a method without an object is a function of its own: its class has no type to put it
    /// in, or it has nothing to do with that type.
    pub fn is_free(&self, k: &MethodKey) -> bool {
        fn names(t: &Type, class: &str) -> bool {
            matches!(t, Type::Class(n, _) if n == class) || t.parts().iter().any(|t| names(t, class))
        }
        let m = &self.p.methods[k];
        !self.has_type(&k.0) || !m.params.iter().map(|p| &p.ty).chain([&m.ret]).any(|t| names(t, &k.0))
    }

    /// Whether the class has objects, and so a type that its static methods can be in.
    pub fn has_type(&self, class: &str) -> bool {
        !self.family(class).members.is_empty() && !self.is_exception(class)
    }

    /// The size of a new array, which fails if it is negative.
    pub fn array_size(&mut self, size: &Expr) -> String {
        let n = self.index(size);
        if self.natural(size) {
            return n;
        }
        let class = self.failure_class("Size");
        let fate = self.fate(&class, true);
        if matches!(fate, Fate::End) {
            self.panics = true;
            return n;
        }
        let mut code = self.prim(size).0;
        let told = self.is_told(&class) && crate::infer::pure(size);
        // A part of it can fail itself, and not within the text of this failure.
        let failing = told && code.contains('?') && !matches!(fate, Fate::Bare);
        let name = self.free_name("size");
        let whole = failing.then(|| std::mem::replace(&mut code, name.clone()));
        let message = match (told, &size.kind) {
            (true, ExprKind::Int(n)) => format!("\"{n}\""),
            (true, _) => format!("({code}).to_string()"),
            _ => "\"a negative size\"".to_string(),
        };
        let size = format!("usize::try_from({code}).ok()");
        let out = self.or_failure(size, fate, &class, Some(message));
        whole.map_or(out.clone(), |whole| format!("{{ let {name} = {whole}; {out} }}"))
    }

    /// `id`: of the whole array.
    fn new_array(&mut self, id: u32, dims: &[Expr], ty: Ty) -> String {
        if let [Expr { kind: ExprKind::Int(0), .. }, others @ ..] = dims
            && others.iter().all(crate::infer::pure)
        {
            if self.f.length(ty).is_some() {
                return "[]".to_string();
            }
            if self.untold.contains(&id) {
                return format!("Vec::{}::new()", self.container_ty(ty).trim_start_matches("Vec"));
            }
            return "Vec::new()".to_string();
        }
        let elem = self.f.arg(ty, 0);
        let n = self.array_size(&dims[0]);
        let first = if dims.len() > 1 {
            let inner = self.new_array(id, &dims[1..], elem);
            if self.pooled_node(elem) {
                let row = self.container_ty(elem);
                self.world(2);
                let (push, id) = self.add_to_pool(&row, &inner);
                let id = if self.f.null(elem) { format!("Some({id})") } else { id };
                return match self.f.length(ty) {
                    Some(n) => format!("std::array::from_fn::<_, {n}, _>(|_| {{ {push}{id} }})"),
                    None => format!("(0..{n}).map(|_| {{ {push}{id} }}).collect()"),
                };
            }
            if self.f.null(elem) { format!("Some({inner})") } else { inner }
        } else if let Some((_, x, made)) = self.even.as_mut().filter(|(new, ..)| *new == id) {
            *made = true;
            let x = x.clone();
            self.own(&x, elem)
        } else {
            self.empty_value(elem, self.f.null(elem))
        };
        // `[x; n]` copies an array's element, and `vec![x; n]` clones a vector's, which objects may not
        // be able to do.
        match self.f.length(ty) {
            Some(n) if self.is_copy(elem) || self.f.length(elem).is_some() && dims.len() > 1 => {
                format!("[{first}; {n}]")
            }
            Some(n) if first == "None" => format!("[const {{ None }}; {n}]"),
            Some(n) => format!("std::array::from_fn::<_, {n}, _>(|_| {first})"),
            None if self.has_objects(elem, 0) => format!("(0..{n}).map(|_| {first}).collect::<Vec<_>>()"),
            None => format!("vec![{first}; {n}]"),
        }
    }

    /// Whether objects are part of a value of the type, ones that are not copied freely.
    pub fn has_objects(&self, t: Ty, depth: u32) -> bool {
        match self.f.shape(t) {
            Shape::Class(_) => !self.is_value(t),
            _ if depth > 4 || self.pooled_node(t) => false,
            _ => self.f.node(t).args.iter().any(|a| self.has_objects(*a, depth + 1)),
        }
    }

    /// The same for a place that says its type.
    pub fn empty_place(&mut self, t: Ty, null: bool) -> String {
        match self.f.shape(t) {
            Shape::Prim(p) if !null && !matches!(p, Type::Bool | Type::F32 | Type::F64 | Type::Char) => {
                "0".into()
            }
            _ => self.empty_value(t, null),
        }
    }

    /// What a place of the type holds before it is given a value.
    pub fn empty_value(&mut self, t: Ty, null: bool) -> String {
        if null {
            return "None".into();
        }
        match self.f.shape(t) {
            Shape::Prim(Type::Bool) => "false".into(),
            Shape::Prim(Type::F32 | Type::F64) => "0.0".into(),
            Shape::Prim(Type::Char) => "'\\0'".into(),
            Shape::Prim(Type::I32 | Type::Size) => "0".into(),
            Shape::Prim(p) => format!("0{}", prim(p)),
            Shape::Random => format!("{}::new(0)", self.ty(t)),
            Shape::Str if !self.f.dynamic(t) => "\"\"".into(),
            Shape::Str | Shape::Builder => "String::new()".into(),
            Shape::Class(c) if self.pooled(c) => {
                let name = self.type_name(c);
                format!("{}(usize::MAX)", self.id_name(&name))
            }
            Shape::Class(c) if self.family(c).form == Form::Constants => {
                let constants: Vec<String> = self
                    .family(c)
                    .classes
                    .iter()
                    .flat_map(|c| self.p.classes[c].constants.iter().map(|k| k.name.clone()))
                    .collect();
                format!("{}::{}", self.type_name(c), camel(&constants[0]))
            }
            Shape::Array
            | Shape::List
            | Shape::Deque
            | Shape::Set
            | Shape::Map
            | Shape::Input
            | Shape::Lines
                if self.is_copy(t) =>
            {
                let inner = self.container_ty(t);
                format!("{}(usize::MAX)", self.id_name(&inner))
            }
            Shape::Class(c) if let Some(object) = self.empty_object(&c.clone()) => object,
            Shape::Fn => {
                let args = self.f.node(t).args.clone();
                let (ret, params) = args.split_last().expect("a function has a result");
                let world = self.d.fn_world.contains_key(&self.f.root(t.node));
                let params = vec!["_"; params.len() + usize::from(world)].join(", ");
                let void = *self.f.shape(*ret) == Shape::Void;
                let ret = if void { "{}".to_string() } else { self.empty_value(*ret, self.f.null(*ret)) };
                let closure = format!("|{params}| {ret}");
                if self.f.is_pointer(t) { closure } else { format!("Rc::new({closure})") }
            }
            _ => {
                // The type says how, if its own name does.
                let ty = self.ty(t);
                match ty.split('<').next() {
                    Some(of @ ("Vec" | "VecDeque" | "BTreeMap" | "BTreeSet")) => format!("{of}::new()"),
                    Some(of @ ("FxHashMap" | "FxHashSet" | "IndexMap")) => format!("{of}::default()"),
                    _ => "Default::default()".into(),
                }
            }
        }
    }

    /// An object of the class with nothing in it, of the kind that has the least.
    fn empty_object(&mut self, class: &str) -> Option<String> {
        let family = self.family(class).clone();
        // An object of its own type has no end.
        if self.without.contains(&family.name) {
            return None;
        }
        let of = |g: &Self, m: &String| match family.form {
            Form::Enum => g.from_above(&super::items::lineage(g.p, m)),
            _ => g.from_above(&family.classes),
        };
        let fields =
            |g: &Self, m: &String| of(g, m).iter().map(|c| g.p.classes[c].fields.len()).sum::<usize>();
        let one = family.members.iter().min_by_key(|m| fields(self, m))?.clone();
        self.without.push(family.name.clone());
        let name = self.type_name(&one);
        let mut parts = Vec::new();
        if family.form == Form::Flat {
            parts.push(format!("kind: {name}Kind::{}", self.variant(&one)));
        }
        for c in of(self, &one) {
            for f in self.p.classes[&c].fields.clone() {
                let (t, null) = self.repr_of_field(&c, &f.name);
                let mut value = self.empty_place(t, null);
                if self.field_boxed(&c, &f.name) && !null {
                    value = format!("{}::new({value})", self.pointer_to(t));
                }
                parts.push(format!("{}: {value}", self.field_name(&c, &f.name)));
            }
        }
        self.without.pop();
        // What has no value of its own is a mistake that rustc finds.
        let head =
            if family.form == Form::Enum { format!("{name}::{}", self.variant(&one)) } else { name.clone() };
        let code = self.braced(&one, &head, &parts);
        Some(if self.is_shared(class) { format!("Rc::new({code})") } else { code })
    }

    // ---- assignments

    /// `target = value`, as a statement without its semicolon.
    pub fn assign(&mut self, target: &Expr, value: &Expr) -> String {
        self.can_fail(target);
        let to = self.f.of(target);
        // `x = x - a` is `x -= a`, where `a` does not change `x` itself.
        if let ExprKind::Binary { op, l, r } = &value.kind
            && matches!(op, BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem)
            && value.ty == target.ty
            && r.ty == target.ty
            && target.ty.is_number()
            && crate::infer::pure(target)
            && super::unwrapped(l).ty == target.ty
            && super::same_value(super::unwrapped(l), target)
            && !self.f.null(to)
            && (crate::infer::pure(r) || !self.changes(&super::body::Then::Expr(r), target))
        {
            self.doing.push(value.id);
            let code = self.update(target, *op, r, &target.ty);
            self.doing.pop();
            return code;
        }
        if let Some(code) = self.big_changed(target, value) {
            return code;
        }
        if let ExprKind::Local(n) = &target.kind {
            return self.assign_local(n, value, to);
        }
        // `x = x + a` on texts.
        if let ExprKind::Concat(parts) = &value.kind
            && same_place(&parts[0], target)
            && !self.f.null(to)
            && !self.changed_in_parts(&parts[1..], target)
        {
            let place = self.val(target, true);
            return self.append(&place.code, &parts[1..].iter().collect::<Vec<_>>());
        }
        let (null, boxed) = match &target.kind {
            ExprKind::Field { class, name, .. } => {
                let (_, null) = self.repr_of_field(class, name);
                (null, self.field_boxed(class, name))
            }
            _ => (self.f.null(to), self.in_box(to, self.f.null(to))),
        };
        let taken = self.alias(target).is_some_and(|l| l.mode == Mode::Own && !self.is_copy(l.ty));
        let empties = !taken && self.refills(target, value);
        if empties {
            self.aliases.retain(|(p, _)| !same_place(p, target));
            self.emptied.push(target.clone());
        }
        let code = self.own_there(value, to, null, boxed).0;
        if empties {
            self.emptied.pop();
        }
        if let ExprKind::Index { array, index } = &target.kind {
            return self.store(array, index, code, value);
        }
        self.aliases.retain(|(p, _)| !same_place(p, target));
        let place = self.val_as_is(target, true);
        if let Some((first, place)) = first_apart(&place.code) {
            return format!("{{ {first}{place} = {code}; }}");
        }
        format!("{} = {code}", place.code)
    }

    /// `array[index] = code`, in the order the program works them out.
    fn store(&mut self, array: &Expr, index: &Expr, code: String, value: &Expr) -> String {
        // `a[0] = (a = b).length` goes into what `a` was.
        let was = Stmt { line: value.line, kind: StmtKind::Expr(value.clone()) };
        if let ExprKind::Local(n) = &array.kind
            && crate::specialize::assigns(std::slice::from_ref(&was), n)
        {
            let t = self.f.of(array);
            let Some(local) = self.locals.get(n).cloned().filter(|_| self.pooled_node(t)) else {
                return self
                    .error("an element of a variable that gets another array before the element its value");
            };
            let name = self.free_name("before");
            self.names_used.insert(name.clone());
            let first = format!("let {name} = {}; ", local.rust);
            self.locals.insert(name.clone(), Local { rust: name.clone(), ..local });
            let same = Expr { kind: ExprKind::Local(name), ..array.clone() };
            return format!("{{ {first}{}; }}", self.store(&same, index, code, value));
        }
        let fate = self.element_fate(index);
        if !matches!(fate, Fate::Bare | Fate::End) {
            return self.store_checked(array, index, fate, "at", code, value);
        }
        let a = self.container(array, true);
        let place = tight(&a.code, a.prec, ATOM);
        // `a[i++] = v`: the step comes after.
        if let ExprKind::Update { target, op, value: by, at, post: true } = &index.kind
            && let ExprKind::Local(_) | ExprKind::Field { .. } = &target.kind
            && crate::infer::pure(value)
            && !reads(value, target)
        {
            let i = self.index(target);
            let step = self.update(target, *op, by, at);
            if conflicts(&place, &i) {
                let name = self.free_name("at");
                return format!("{{ let {name} = {i}; {place}[{name}] = {code}; {step}; }}");
            }
            return format!("{place}[{i}] = {code}; {step}");
        }
        self.store_at(array, &place, index, code, value)
    }

    /// `place[index] = code`: Rust works out the value first, the program the index.
    pub fn store_at(
        &mut self,
        array: &Expr,
        place: &str,
        index: &Expr,
        code: String,
        value: &Expr,
    ) -> String {
        let body = self.p.methods.get(&self.method).and_then(|m| m.body.as_deref());
        if self.plan.touches.replaces(self.p, value, array)
            && !crate::touches::only_here(self.p, body.unwrap_or_default(), array)
        {
            return self.error("a value stored in a list or an array that working the value out replaces");
        }
        let i = self.index(index);
        if conflicts(&format!("{place}["), &i)
            || !crate::infer::pure(value) && !crate::infer::pure(index)
            || self.plan.touches.ordered(self.p, index, value)
        {
            let name = self.free_name("at");
            return format!("{{ let {name} = {i}; {place}[{name}] = {code}; }}");
        }
        format!("{place}[{i}] = {code}")
    }

    /// Whether working out one of the parts gives the text another value, which the program does not add
    /// them to: `s += s += "b"`.
    fn changed_in_parts(&self, parts: &[Expr], text: &Expr) -> bool {
        parts.iter().any(|p| !crate::infer::pure(p) && self.changes(&super::body::Then::Expr(p), text))
    }

    fn assign_local(&mut self, n: &str, value: &Expr, to: Ty) -> String {
        let code = self.assigned_local(n, value, to);
        // The value can still read what the local held; what follows cannot.
        self.narrow.remove(n);
        code
    }

    fn assigned_local(&mut self, n: &str, value: &Expr, to: Ty) -> String {
        let Some(l) = self.locals.get(n).cloned() else {
            return self.error(format!("the local {n} is not known here"));
        };
        if let ExprKind::Concat(parts) = &value.kind
            && matches!(&parts[0].kind, ExprKind::Local(m) if m == n)
            && l.mode == Mode::Own
            && !l.null
            && !self.changed_in_parts(&parts[1..], &parts[0])
        {
            self.touch_local(n);
            return self.append(&l.rust, &parts[1..].iter().collect::<Vec<_>>());
        }
        if l.declared {
            self.d.changed |= self.d.mutable_locals.insert((self.method.clone(), n.to_string()));
        }
        if l.size {
            let code = if l.null { self.size_or_none(value).0 } else { self.index(value) };
            return format!("{} = {code}", l.rust);
        }
        if l.mode == Mode::Own || l.mode == Mode::Place && l.rust.starts_with('*') {
            self.emptied.push(Expr {
                id: 0,
                ty: value.ty.clone(),
                line: 0,
                kind: ExprKind::Local(n.to_string()),
            });
            let code = self.own_as(value, l.null, self.f.dynamic(l.ty)).0;
            self.emptied.pop();
            return format!("{} = {code}", l.rust);
        }
        if l.param.is_some() && self.d.has(&Repair::Own(self.method.clone(), n.to_string())) {
            // What it gets is not there as long as what the caller lends.
            self.own_param(n);
        }
        let write = l.mode == Mode::Mut;
        let v = self.val(value, write);
        if let Some(code) = self.at_home(n, &l, value, &v) {
            return code;
        }
        if v.mode == Mode::Own && !v.null | !matches!(value.kind, ExprKind::Null) && !self.is_copy(v.ty) {
            self.own_local(n, to);
            return format!("{} = {}", l.rust, v.code);
        }
        let mark = if l.param.is_some() && self.is_container(v.ty) && self.movable(Some(value), &v) {
            self.mark(Repair::Own(self.method.clone(), n.to_string()))
        } else {
            self.local_mark(n, to)
        };
        let code = if write { self.adapt_mut(v, l.null) } else { self.adapt_ref(&v, l.null) };
        format!("{} = {mark}{code}", l.rust)
    }

    /// A parameter that lends a container gets one that was made here: that one is kept by a local
    /// which lives as long as the method, and the parameter lends it.
    fn at_home(&mut self, n: &str, l: &Local, value: &Expr, v: &Val) -> Option<String> {
        let own = Repair::Own(self.method.clone(), n.to_string());
        let late = self.around.iter().any(|a| matches!(a, Around::Function | Around::Closure { .. }));
        if l.param.is_none() || l.mode != Mode::Ref || late || !self.is_container(v.ty) {
            return None;
        }
        let made = match v.mode {
            Mode::Own => !self.is_value(v.ty),
            _ => self.d.has(&own) && self.movable(Some(value), v),
        };
        if !made || self.pooled_node(v.ty) {
            return None;
        }
        let again = self.around.iter().any(|a| matches!(a, Around::Loop { .. }));
        let home = match self.homes.iter_mut().find(|(of, ..)| of == n) {
            Some((_, home, several)) => {
                *several = true;
                home.clone()
            }
            None => {
                let home = self.free_name("owned");
                self.names_used.insert(home.clone());
                self.homes.push((n.to_string(), home.clone(), again));
                home
            }
        };
        let mark = match v.mode {
            Mode::Own => String::new(),
            _ => self.sharing(v.ty).map(|r| self.mark(r)).unwrap_or_default(),
        };
        let kept = Val { code: home.clone(), prec: ATOM, mode: Mode::Place, ..v.clone() };
        let lent = self.adapt_ref(&kept, l.null);
        Some(format!("{home} = {mark}{};\n{} = {lent}", v.code, l.rust))
    }

    /// The local needs a value of its own.
    pub fn own_local(&mut self, n: &str, ty: Ty) {
        let own = Repair::Own(self.method.clone(), n.to_string());
        let param = self.locals.get(n).is_some_and(|l| l.param.is_some());
        if self.is_value(ty) && !param || self.d.has(&own) {
            self.repair(own);
        } else if param {
            self.own_param(n);
        } else {
            // Moved in, where it can be; where not, the move asks for more.
            self.repair(own);
        }
    }

    /// The mark of a loan that a local holds: a copy instead, or an object that all can reach.
    pub fn local_mark(&mut self, n: &str, ty: Ty) -> String {
        let own = Repair::Own(self.method.clone(), n.to_string());
        if self.is_value(ty) {
            self.mark(own)
        } else {
            self.sharing(ty).map(|r| self.mark(r)).unwrap_or_default()
        }
    }

    /// `target op= value`, as a statement without its semicolon.
    pub fn update(&mut self, target: &Expr, op: BinOp, value: &Expr, at: &Type) -> String {
        self.can_fail(target);
        let size = Type::Size;
        let at = if self.is_size(target) { &size } else { at };
        let ty = match &target.ty {
            _ if *at == size => Type::Size,
            Type::Boxed(t) => (**t).clone(),
            t => t.clone(),
        };
        if let ExprKind::Local(n) = &target.kind {
            self.narrow.remove(n);
            self.d.changed |= self.d.mutable_locals.insert((self.method.clone(), n.clone()));
        }
        // `x += e` reads `x` after `e` in Rust, and before it here.
        let impure = !crate::infer::pure(value);
        let first = impure && self.plan.touches.ordered(self.p, target, value);
        if let ExprKind::Local(n) = &target.kind
            && let Some(l) = self.locals.get(n).filter(|l| l.size)
        {
            let name = l.rust.clone();
            let by = self.index_code(value);
            if matches!(op, BinOp::Div | BinOp::Rem) && !matches!(value.kind, ExprKind::Int(n) if n != 0) {
                let class = self.failure_class("Arithmetic");
                match self.fate(&class, true) {
                    Fate::Bare => {}
                    Fate::End => self.panics = true,
                    fate => {
                        let how = if op == BinOp::Div { "checked_div" } else { "checked_rem" };
                        let code = format!("{name}.{how}({})", by.0);
                        let code = self.or_failure(code, fate, &class, Some("\"/ by zero\"".into()));
                        return format!("{name} = {code}");
                    }
                }
            }
            if first {
                let level = level(op);
                return format!("{name} = {name} {} {}", sign(op), tight(&by.0, by.1, level + 1));
            }
            return format!("{name} {}= {}", sign(op), by.0);
        }
        if first
            && let ExprKind::Field { obj: of, .. } | ExprKind::Index { array: of, .. } = &target.kind
            && (changes_local_of(value, of) || self.plan.touches.replaces(self.p, value, of))
        {
            return self.error("an operation on a part of an object that its right side replaces");
        }
        // Java looks for the place before it works the value out, and Rust after.
        if !crate::infer::pure(value) && ty.is_prim() && crate::failures::reaches(self.p, self.f, target) {
            let v = self.val_as_is(target, true);
            if !v.null && v.code.contains('?') {
                let place = self.free_name("place");
                let rest = self.update_place(&format!("*{place}"), op, value, at, &ty, None, first);
                return format!("{{ let {place} = &mut {}; {rest}; }}", v.code);
            }
        }
        if let ExprKind::Index { array, index } = &target.kind {
            let fate = self.element_fate(index);
            if !matches!(fate, Fate::Bare | Fate::End) {
                if impure
                    && ty.is_prim()
                    && let Some(code) = self.update_after(array, index, fate, op, value, at, &ty)
                {
                    return code;
                }
                let v = self.element(array, index, fate, "at", true);
                let place = self.free_name("place");
                let old = v.null.then(|| {
                    let v = Val { code: format!("*{place}"), ..v.clone() };
                    self.old_value(v, target)
                });
                let rest = self.update_place(&format!("*{place}"), op, value, at, &ty, old, impure);
                let code = if v.mode == Mode::Mut { v.code } else { v.code.replacen('*', "", 1) };
                if rest.matches(&place).count() == 1 && crate::infer::pure(value) {
                    return rest.replacen(&place, &code, 1);
                }
                return format!("{{ let {place} = {code}; {rest}; }}");
            }
            let a = self.container(array, true);
            let place = tight(&a.code, a.prec, ATOM);
            let i = self.index(index);
            if conflicts(&format!("{place}["), &i)
                || !crate::infer::pure(index)
                || first && self.plan.touches.ordered(self.p, index, value)
            {
                let name = self.free_name("at");
                let elem = self.f.arg(a.ty, 0);
                let place = format!("{place}[{name}]");
                let old = self.f.null(elem).then(|| {
                    let v = Val { null: true, mode: Mode::Place, ..self.own_val(&place, ATOM, elem) };
                    self.old_value(v, target)
                });
                let rest = self.update_place(&place, op, value, at, &ty, old, first);
                let once = rest.matches(&format!("[{name}]")).count() == 1;
                let moves = self.plan.touches.ordered(self.p, index, value);
                if once && !moves && crate::infer::pure(value) && !conflicts(&format!("{}[", a.code), &i) {
                    return rest.replacen(&format!("[{name}]"), &format!("[{i}]"), 1);
                }
                return format!("{{ let {name} = {i}; {rest}; }}");
            }
        }
        let v = self.val_as_is(target, true);
        let old = v.null.then(|| self.old_value(v.clone(), target));
        // The object is looked for before the right side is worked out.
        let first = first || impure && v.code.contains('?');
        self.update_place(&v.code, op, value, at, &ty, old, first)
    }

    /// `let old = at(&totals, i)?; totals[i] = old + self.size(part)?;`: nothing is lent while the right
    /// side is worked out, which leaves the array and the index as they are.
    #[allow(clippy::too_many_arguments)]
    fn update_after(
        &mut self,
        array: &Expr,
        index: &Expr,
        fate: Fate,
        op: BinOp,
        value: &Expr,
        at: &Type,
        ty: &Type,
    ) -> Option<String> {
        let touches = &self.plan.touches;
        let stays = |e: &Expr| crate::infer::pure(e) && !touches.ordered(self.p, e, value);
        if !stays(array) || !stays(index) || touches.replaces(self.p, value, array) || self.holds_parts(array)
        {
            return None;
        }
        let a = self.container(array, true);
        let place = tight(&a.code, a.prec, ATOM);
        let i = self.index(index);
        if self.f.null(self.f.arg(a.ty, 0)) || conflicts(&format!("{place}["), &i) {
            return None;
        }
        let now = self.element(array, index, fate, "at", false);
        let old = self.free_name("old");
        let r = if *ty == Type::Size { self.index_code(value) } else { self.prim(value) };
        let r = distance(op, ty, value).unwrap_or(r);
        let code = self.combined(&old, op, r, value, at, ty);
        Some(format!("{{ let {old} = {}; {place}[{i}] = {code}; }}", now.code))
    }

    /// What is in the place `v` before a step that needs it to hold something.
    fn old_value(&mut self, v: Val, target: &Expr) -> String {
        let v = self.needed(v, target, false);
        self.solid(v, false).code
    }

    /// `first`: the old value is read before `value` is worked out, which changes it.
    #[allow(clippy::too_many_arguments)]
    fn update_place(
        &mut self,
        place: &str,
        op: BinOp,
        value: &Expr,
        at: &Type,
        ty: &Type,
        old: Option<String>,
        first: bool,
    ) -> String {
        let r = if *ty == Type::Size { self.index_code(value) } else { self.prim(value) };
        let r = distance(op, ty, value).unwrap_or(r);
        let first = first || at.is_int() && self.d.has(&Repair::Wrap(value.id));
        let divides = matches!(op, BinOp::Div | BinOp::Rem)
            && ty.is_int()
            && !matches!(uncast(value).kind, ExprKind::Int(n) if n != 0 && n != -1);
        if let Some(before) = old {
            let old = Expr { id: 0, ty: ty.clone(), line: self.line, kind: ExprKind::Null };
            let t = self.f.of(value);
            let v = self.arithmetic(op, (before, ATOM), r, at, value, &old, t);
            return format!("{place} = Some({})", v.code);
        }
        if at == ty && op != BinOp::UShr && !divides && !first {
            let big = matches!(value.kind, ExprKind::Int(n) if n.unsigned_abs() >= 1 << 20)
                && op == BinOp::Mul
                && !self.p.traps;
            if big {
                let old = tight(place, if place.starts_with('*') { UNARY } else { ATOM }, ATOM);
                return format!("{place} = {old}.wrapping_mul({})", r.0);
            }
            if *ty == Type::Bool && matches!(op, BinOp::And | BinOp::Or) || *ty != Type::Char {
                let code = format!("{place} {}= {}", sign(op), r.0);
                return if ty.is_int() { self.operation(code, value) } else { code };
            }
        }
        let code = self.combined(place, op, r, value, at, ty);
        format!("{place} = {code}")
    }

    /// What a place gets that holds `before`: worked out in a wider type and cut back, as `b += 1`
    /// on a byte and `n *= 0.5` on an int are.
    fn combined(
        &mut self,
        before: &str,
        op: BinOp,
        r: (String, u8),
        value: &Expr,
        at: &Type,
        ty: &Type,
    ) -> String {
        let wide = |code: &str, prec: u8| {
            if at == ty {
                (code.to_string(), prec)
            } else {
                // A character is a whole number first.
                let first = if *ty == Type::Char && at.is_float() { "u32 as " } else { "" };
                (format!("{} as {first}{}", tight(code, prec, AS), super::prim(at)), AS)
            }
        };
        // The next letter.
        if let (Type::Char, ExprKind::Int(n @ 0..256), BinOp::Add | BinOp::Sub) = (ty, &value.kind, op)
            && !self.d.has(&Repair::Wrap(value.id))
        {
            let code = self.operation(format!("{before} as u16 {} {n}", sign(op)), value);
            return format!("char::from_u32(({code}).into()).unwrap()");
        }
        let old = Expr { id: 0, ty: at.clone(), line: self.line, kind: ExprKind::Null };
        let t = self.f.of(value);
        let left = wide(before, if before.starts_with('*') { UNARY } else { ATOM });
        let v = self.arithmetic(op, left, r, at, value, &old, t);
        if at == ty {
            v.code
        } else if *ty == Type::Char && at.is_float() {
            let whole = format!("{} as i32", tight(&v.code, v.prec, AS));
            self.char_from(None, (whole, AS)).0
        } else if *ty == Type::Char {
            self.char_from(None, (v.code, v.prec)).0
        } else if at.is_float() && matches!(ty, Type::I8 | Type::U8 | Type::I16) {
            format!("{} as i32 as {}", tight(&v.code, v.prec, AS), super::prim(ty))
        } else {
            format!("{} as {}", tight(&v.code, v.prec, AS), super::prim(ty))
        }
    }
}

/// Whether the expression lists the items of an array or a list.
pub fn is_literal(e: &Expr) -> bool {
    matches!(&e.kind, ExprKind::Items(_)) || matches!(&e.kind, ExprKind::Op(name, _) if name == "list.of")
}

/// The values of a list that is written out.
pub fn listed(e: &Expr) -> &[Expr] {
    match super::tables::items(e) {
        Some([one]) if matches!(one.kind, ExprKind::Items(_)) => {
            super::tables::items(one).unwrap_or_default()
        }
        items => items.unwrap_or_default(),
    }
}

/// Whether the code names the least number there is, the only one that has no opposite.
fn names_the_least(body: &[Stmt]) -> bool {
    let mut found = false;
    let least = |n: i64| n == i64::from(i32::MIN) || n == i64::MIN;
    walk(body, &mut |e| found |= matches!(e.kind, ExprKind::Int(n) if least(n)), &mut |_| {});
    found
}

/// The loan of a new list that nobody else has: `&[1, 2]` for `&vec![1, 2]`.
pub fn as_slice(code: &str) -> Option<String> {
    if code == "Vec::new()" {
        return Some("&[]".into());
    }
    let items = code.strip_prefix("vec!")?;
    let array = syn::parse_str::<syn::ExprArray>(items).is_ok();
    array.then(|| format!("&{items}"))
}

/// `Some(name.as_str())` for `Some(&name)`.
fn whole_text(code: &str) -> Option<String> {
    let syn::Expr::Call(call) = syn::parse_str::<syn::Expr>(code).ok()? else { return None };
    let some = matches!(&*call.func, syn::Expr::Path(p) if p.path.is_ident("Some"));
    let (Some(syn::Expr::Reference(_)), true) = (call.args.first(), some) else { return None };
    let text = code.strip_prefix("Some(&")?.strip_suffix(')')?;
    let prec = if text.starts_with('*') { UNARY } else { ATOM };
    Some(format!("Some({}.as_str())", tight(text, prec, ATOM)))
}

fn wrapping(op: BinOp) -> Option<&'static str> {
    Some(match op {
        BinOp::Add => "wrapping_add",
        BinOp::Sub => "wrapping_sub",
        BinOp::Mul => "wrapping_mul",
        BinOp::Div => "wrapping_div",
        BinOp::Rem => "wrapping_rem",
        BinOp::Shl => "wrapping_shl",
        BinOp::Shr | BinOp::UShr => "wrapping_shr",
        _ => return None,
    })
}

/// How far a shift by the literal `r` goes: the program counts by its low bits only.
fn distance(op: BinOp, at: &Type, r: &Expr) -> Option<(String, u8)> {
    match r.kind {
        ExprKind::Int(n) if matches!(op, BinOp::Shl | BinOp::Shr | BinOp::UShr) => {
            Some(((n & if *at == Type::I64 { 63 } else { 31 }).to_string(), ATOM))
        }
        _ => None,
    }
}

/// The byte that a character is made of: that of `s.as_bytes()[i] as char`, or of an ASCII literal.
pub fn byte_of(code: &str) -> Option<String> {
    if let Some(byte) = code.strip_suffix(" as char") {
        return (byte.contains(".as_bytes()[") && byte.ends_with(']')).then(|| byte.to_string());
    }
    let inside = code.strip_prefix('\'')?.strip_suffix('\'')?;
    (inside.is_ascii() && (inside.len() == 1 || inside.len() == 2 && inside.starts_with('\\')))
        .then(|| format!("b{code}"))
}

/// Whether an operation gives an element as its container holds it.
fn takes_element(op: &str) -> bool {
    matches!(
        op,
        "list.get"
            | "list.set"
            | "list.first"
            | "list.last"
            | "list.remove_at"
            | "list.swap_remove"
            | "list.remove_first"
            | "list.remove_last"
            | "deque.first"
            | "deque.last"
            | "deque.peek_front"
            | "deque.peek_back"
            | "deque.poll_front"
            | "deque.poll_back"
            | "deque.pop_front"
            | "deque.pop_back"
            | "map.get"
            | "map.known"
            | "map.put"
            | "map.remove"
            | "entry.key"
            | "entry.value"
    )
}

/// Digits in groups of three: `1_000_000`.
pub fn grouped(n: i64) -> String {
    let digits = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push('_');
        }
        out.push(c);
    }
    if n < 0 { format!("-{out}") } else { out }
}

/// How tightly the operator binds.
pub fn level(op: BinOp) -> u8 {
    match op {
        BinOp::Mul | BinOp::Div | BinOp::Rem => 80,
        BinOp::Add | BinOp::Sub => 75,
        BinOp::Shl | BinOp::Shr | BinOp::UShr => 70,
        BinOp::And => 65,
        BinOp::Xor => 60,
        BinOp::Or => 55,
        _ => 50,
    }
}

pub fn sign(op: BinOp) -> &'static str {
    match op {
        BinOp::Add => "+",
        BinOp::Sub => "-",
        BinOp::Mul => "*",
        BinOp::Div => "/",
        BinOp::Rem => "%",
        BinOp::And => "&",
        BinOp::Or => "|",
        BinOp::Xor => "^",
        BinOp::Shl => "<<",
        BinOp::Shr | BinOp::UShr => ">>",
        BinOp::Lt => "<",
        BinOp::Le => "<=",
        BinOp::Gt => ">",
        BinOp::Ge => ">=",
        BinOp::Eq => "==",
        BinOp::Ne => "!=",
    }
}

/// Whether two expressions are the same local or the same path of fields from one.
pub fn same_place(a: &Expr, b: &Expr) -> bool {
    match (&a.kind, &b.kind) {
        (ExprKind::Local(x), ExprKind::Local(y)) => x == y,
        (ExprKind::This, ExprKind::This) => true,
        (ExprKind::Field { obj: x, name: m, class: c }, ExprKind::Field { obj: y, name: n, class: d }) => {
            m == n && c == d && same_place(x, y)
        }
        (ExprKind::Static { class: c, name: m }, ExprKind::Static { class: d, name: n }) => c == d && m == n,
        (ExprKind::Op(x, a), ExprKind::Op(y, b)) if x == crate::guards::LOCK && x == y => {
            same_place(&a[0], &b[0])
        }
        // What is under a key as long as the program names it by that.
        (ExprKind::Op(x, a), ExprKind::Op(y, b)) if x == "map.known" && x == y => {
            same_place(&a[0], &b[0])
                && match (&a[1].kind, &b[1].kind) {
                    (ExprKind::Str(x), ExprKind::Str(y)) => x == y,
                    (ExprKind::Int(x), ExprKind::Int(y)) => x == y,
                    _ => same_place(&a[1], &b[1]),
                }
        }
        _ => false,
    }
}

/// The number without the casts between kinds of whole numbers around it.
pub fn uncast(e: &Expr) -> &Expr {
    match &e.kind {
        ExprKind::Cast(inner) if e.ty.is_int() && inner.ty.is_int() => uncast(inner),
        _ => e,
    }
}

/// A name for the path of an expression, or its place if it is none.
pub fn path_key(e: &Expr) -> String {
    match &e.kind {
        ExprKind::Local(n) => n.clone(),
        ExprKind::This => "this".into(),
        ExprKind::Field { obj, name, .. } => format!("{}.{name}", path_key(obj)),
        ExprKind::Static { class, name } => format!("{class}.{name}"),
        ExprKind::Index { array, index } => format!("{}[{}]", path_key(array), path_key(index)),
        ExprKind::Op(op, args) if op == "list.get" || op == "map.known" => {
            format!("{}[{}]", path_key(&args[0]), path_key(&args[1]))
        }
        _ => format!("#{}", e.id),
    }
}

/// Whether `e` reads the place `target`.
pub fn reads(e: &Expr, target: &Expr) -> bool {
    let mut found = false;
    walk_expr(e, &mut |x| found |= same_place(x, target), &mut |_| {});
    found
}

/// The condition of `if c { "true" } else { "false" }`, which is what it is called.
fn told(code: &str) -> Option<String> {
    let c = code.strip_prefix("if ")?.strip_suffix(" { \"true\" } else { \"false\" }")?;
    let plain = !c.contains([' ', '{']) && !c.starts_with(['!', '*']);
    (!c.contains("let ")).then(|| if plain { c.to_string() } else { format!("({c})") })
}

/// Whether the code gives a value that has no name yet: that of a call.
fn fresh(code: &str) -> bool {
    code.ends_with(')') || code.starts_with("if ")
}

/// What a method is called: in Rust, `to_string` takes nothing but the object.
fn spoken(short: &str, params: usize) -> String {
    if params > 0 && short == "toString" { "to_text".to_string() } else { snake(short) }
}

/// What a function that takes these is called: `with_name_speed`, as long as that says something.
pub fn with(params: &[Param]) -> String {
    if params.len() > 3 {
        return "from_parts".to_string();
    }
    let names: Vec<String> =
        params.iter().map(|p| snake(&p.name).trim_end_matches('_').to_string()).collect();
    format!("with_{}", names.join("_"))
}

/// What tells a method from those of its name that take less: `draw_at(x, y)`,
/// `draw_with_offset(offset_x, offset_y)`, and `draw_with_color(x, y, color)`.
fn told_apart(params: &[Param]) -> String {
    let names: Vec<String> =
        params.iter().map(|p| snake(&p.name).trim_end_matches('_').to_string()).collect();
    let is_place = |n: &str| matches!(n, "x" | "y" | "z");
    let [first, .., last] = &names[..] else { return with(params) };
    if names.iter().all(|n| is_place(n)) {
        return "at".to_string();
    }
    let words = first.split('_').zip(last.split('_')).take_while(|(a, b)| a == b).map(|(a, _)| a);
    let words: Vec<&str> = words.collect();
    let shared = words.join("_");
    if !shared.is_empty() && names.iter().all(|n| n.starts_with(&format!("{shared}_"))) {
        return format!("with_{shared}");
    }
    // A name of one letter says nothing on its own.
    let telling = names.iter().rfind(|n| n.len() > 2).unwrap_or(last);
    format!("with_{telling}")
}

/// The word that tells a function from another that takes things of the same names: that for the
/// first that has another type there.
fn by_type(params: &[Param], others: &[Param]) -> Option<String> {
    if params.len() != others.len() || params.iter().zip(others).any(|(a, b)| a.name != b.name) {
        return None;
    }
    params.iter().zip(others).map(|(a, b)| (type_word(&a.ty), type_word(&b.ty))).find(|(a, b)| a != b)?.0
}

/// What a type is called in the name of a function: `max_f64`, `sort_strs`.
fn type_word(ty: &Type) -> Option<String> {
    let word = match ty {
        Type::Bool => "bool",
        Type::I8 => "i8",
        Type::U8 => "u8",
        Type::I16 => "i16",
        Type::I32 => "i32",
        Type::I64 => "i64",
        Type::Char => "char",
        Type::F32 => "f32",
        Type::F64 => "f64",
        Type::Str => "str",
        Type::Builder => "string",
        // It is always called without one.
        Type::Null => "none",
        Type::List(_) => "list",
        Type::Set(_) => "set",
        Type::Map(..) => "map",
        Type::Deque(_) => "queue",
        Type::Boxed(of) | Type::Opt(of) => return type_word(of),
        Type::Array(of) => {
            return match &**of {
                Type::Array(of) => Some(format!("{}_rows", type_word(of)?)),
                of => Some(format!("{}s", type_word(of)?)),
            };
        }
        Type::Class(class, _) => {
            return Some(snake(class.rsplit(['.', '$']).next()?).trim_end_matches('_').to_string());
        }
        _ => return None,
    };
    Some(word.to_string())
}

/// How many arguments are too many for a function to take, as clippy has it.
const MANY: usize = 7;

fn is_constant(e: &Expr) -> bool {
    matches!(e.kind, ExprKind::Null | ExprKind::Bool(_) | ExprKind::Int(_) | ExprKind::Float(_))
}

/// `if let Some(x) = place && test { x } else { 7 }` is `place.filter(|x| test).unwrap_or(7)`.
fn found_if(test: &str, a: &str, b: &str) -> Option<String> {
    let (first, tests) = test.split_once(" && ")?;
    let (name, place) = super::present::found(first)?;
    let literal = syn::parse_str::<syn::Expr>(b).is_ok_and(|b| match b {
        syn::Expr::Lit(_) => true,
        syn::Expr::Unary(b) => matches!(*b.expr, syn::Expr::Lit(_)),
        _ => false,
    });
    // The test has a loan of it, which methods look through.
    let through = tests.matches(name).count() == tests.matches(&format!("{name}.")).count();
    let lent = if through { name.to_string() } else { format!("&{name}") };
    let code = format!("{place}.filter(|{lent}| {tests}).unwrap_or({b})");
    let short = code.len() < 80 && !tests.contains("let ") && !tests.contains('?');
    (literal && a == name && short).then_some(code)
}

/// The one of the two values that the test decides for, if what is known decides it, or both.
pub fn either(test: &str, a: (String, u8), b: (String, u8)) -> (String, u8) {
    match test {
        "true" => a,
        "false" => b,
        _ => (two_ways(test, &a.0, &b.0), BLOCK),
    }
}

/// `if test { a } else { b }`, where `b` can be such an expression itself.
pub fn two_ways(test: &str, a: &str, b: &str) -> String {
    let test = super::body::headed(test);
    if b.starts_with("if ") && whole_if(b) {
        return format!("if {test} {{ {a} }} else {b}");
    }
    format!("if {test} {{ {a} }} else {{ {b} }}")
}

/// Whether the values are only names, each of them once, and constants.
fn as_they_are(values: &[Expr]) -> bool {
    let mut names = HashSet::new();
    values.iter().all(|v| match &v.kind {
        ExprKind::Local(n) => names.insert(n),
        ExprKind::Null => true,
        ExprKind::Op(name, args) => args.is_empty() && crate::dissolve::made_empty(name),
        _ => crate::dissolve::is_const(v),
    })
}

/// Whether the text, which starts with an `if`, is that expression and nothing more.
pub fn whole_if(code: &str) -> bool {
    let mut depth = 0;
    let mut quoted = None;
    let mut chars = code.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        match (quoted, c) {
            (Some(_), '\\') => _ = chars.next(),
            (Some(q), c) if c == q => quoted = None,
            (Some(_), _) => {}
            (None, '"') => quoted = Some('"'),
            // A character, and not the name of a lifetime.
            (None, '\'') if code[i + 1..].starts_with('\\') || code[i + 1..].chars().nth(1) == Some('\'') => {
                quoted = Some('\'');
            }
            (None, '{' | '(' | '[') => depth += 1,
            (None, '}' | ')' | ']') => {
                depth -= 1;
                let rest = code[i + 1..].trim_start();
                if depth == 0 && c == '}' && !rest.is_empty() && !rest.starts_with("else") {
                    return false;
                }
            }
            _ => {}
        }
    }
    true
}

/// The option with a text of its own for the one that it lends.
fn owned_texts(option: &str) -> String {
    if let Some(found) = option.strip_suffix(".map(String::as_str)") {
        return format!("{found}.cloned()");
    }
    match option.strip_suffix(".map(|part| part.as_str())") {
        Some(found) => format!("{found}.map(|part| part.as_str().to_string())"),
        None => format!("{option}.map(str::to_string)"),
    }
}

/// The test whether the value that can be missing is there, or is not.
pub fn asked_for(v: &Val, there: bool) -> String {
    match v.code.strip_suffix(".ok()") {
        Some(result) => format!("{result}.{}()", if there { "is_ok" } else { "is_err" }),
        None => {
            let test = if there { "is_some" } else { "is_none" };
            format!("{}.{test}()", tight(&v.code, v.prec, ATOM))
        }
    }
}

/// The opposite of a test. `of_class`: it is one of the class of an object.
fn not((code, prec): (String, u8), of_class: bool) -> (String, u8) {
    match code.as_str() {
        "true" => ("false".into(), ATOM),
        "false" => ("true".into(), ATOM),
        // `shape.kind != ShapeKind::Circle`
        _ if of_class
            && code.matches(" == ").count() == 1
            && !code.contains(['{', '|'])
            && !code.contains(" && ")
            && prec < UNARY =>
        {
            (code.replace(" == ", " != "), prec)
        }
        _ => (format!("!{}", tight(&code, prec, UNARY)), UNARY),
    }
}

/// Whether the place is a part of the object, by the fields that lead there.
fn within(part: &Expr, whole: &Expr) -> bool {
    match &part.kind {
        ExprKind::Field { obj, .. } => same_place(obj, whole) || within(obj, whole),
        ExprKind::Index { array, .. } => within(array, whole),
        _ => false,
    }
}
