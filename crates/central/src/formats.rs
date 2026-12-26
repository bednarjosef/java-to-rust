//! A method that is given a format and the values for it, `log("%d of %s", 3, name)`, is given the
//! finished text instead: the format is a literal where the method is called, and Rust's formats are
//! literals.

use crate::dissolve::{Numbers, Targets, constructs, each_expr, each_stmt, groups};
use crate::ir::*;
use crate::specialize::{Closed, MethodKey, assigns};
use crate::touches::{Touches, UNSAID};
use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};

/// Hands texts to the methods that would format them.
pub fn formats(p: &mut Closed) {
    // A method that hands its format on to another one formats it itself after that one's turn.
    while round(p) {}
    named(p);
}

/// Writes out the formats that have a name, or are one of two.
fn named(p: &mut Closed) {
    let mut numbers = Numbers::take(p);
    let texts: HashMap<(String, String), Expr> = p
        .statics
        .iter()
        .filter(|s| s.is_final && (s.ty == Type::Str || s.ty.is_number()))
        .filter_map(|s| Some(((s.class.clone(), s.name.clone()), s.init.clone()?)))
        .collect();
    let fields = fields(p);
    let last: HashSet<(String, String)> = p
        .classes
        .iter()
        .flat_map(|(c, of)| of.fields.iter().filter(|f| f.is_final).map(|f| (c.clone(), f.name.clone())))
        .collect();
    for m in p.methods.values_mut() {
        let body = m.body.get_or_insert_default();
        let mut formats = false;
        walk(body, &mut |e| formats |= open_format(e).is_some(), &mut |_| {});
        if !formats {
            continue;
        }
        let known = Known {
            texts: &texts,
            fields: &fields,
            locals: locals(body),
            steady: steady(body, &m.params),
            last: &last,
        };
        each_stmt(body, &mut |s| {
            // `System.out.printf(wide ? "%10s" : "%5s", x);`
            if let StmtKind::Expr(e) = &mut s.kind
                && let ExprKind::Op(op, _) = &e.kind
                && op.ends_with(".printf")
                && let Some(Choice::Two(c, both)) = open_format(e).and_then(|f| known.choice(f, 0))
            {
                s.kind = Choice::Two(c, both).stmt(e, s.line, &mut numbers).kind;
            }
        });
        rewrite_stmts(body, &mut |e| {
            if let Some(f) = open_format(e).and_then(|f| known.written(f, 0)) {
                let ExprKind::Op(_, args) = &mut e.kind else { return };
                args[0] = f;
                numbers.renew(&mut args[0]);
            } else if matches!(&e.kind, ExprKind::Op(op, _) if op == "str.format")
                && let Some(Choice::Two(c, both)) = open_format(e).and_then(|f| known.choice(f, 0))
            {
                e.kind = Choice::Two(c, both).value(e, &mut numbers).kind;
            }
        });
    }
    numbers.give_back(p);
}

/// The values of the final fields that are given one in one place of the program.
fn fields(p: &Closed) -> HashMap<(String, String), Expr> {
    let mut out: HashMap<(String, String), Option<Expr>> = HashMap::new();
    for m in p.methods.values() {
        walk(
            m.body.as_deref().unwrap_or_default(),
            &mut |e| {
                if let ExprKind::Assign { target, value } = &e.kind
                    && let ExprKind::Field { class, name, .. } = &target.kind
                {
                    let key = (class.clone(), name.clone());
                    let once = !out.contains_key(&key)
                        && matches!(value.kind, ExprKind::Str(_) | ExprKind::Concat(_));
                    out.insert(key, once.then(|| (**value).clone()));
                }
            },
            &mut |_| {},
        );
    }
    let last = |(class, name): &(String, String)| {
        p.classes.get(class).is_some_and(|c| c.fields.iter().any(|f| f.name == *name && f.is_final))
    };
    out.into_iter().filter(|(k, _)| last(k)).filter_map(|(k, e)| Some((k, e?))).collect()
}

/// The format of an operation, where that is no literal.
fn open_format(e: &Expr) -> Option<&Expr> {
    let ExprKind::Op(op, args) = &e.kind else { return None };
    let format = matches!(op.as_str(), "str.format" | "out.printf" | "err.printf");
    args.first().filter(|f| format && !matches!(f.kind, ExprKind::Str(_)))
}

/// The formats that an operation can have, and the tests that say which.
enum Choice {
    One(Expr),
    Two(Expr, Box<[Choice; 2]>),
}

impl Choice {
    /// The operation `e` with the one that it is.
    fn value(self, e: &Expr, numbers: &mut Numbers) -> Expr {
        let mut out = e.clone();
        match self {
            Choice::One(format) => {
                if let ExprKind::Op(_, args) = &mut out.kind {
                    args[0] = format;
                }
                numbers.renew(&mut out);
            }
            Choice::Two(mut c, both) => {
                numbers.renew(&mut c);
                let [t, f] = both.map(|one| Box::new(one.value(e, numbers)));
                out.kind = ExprKind::Cond { c: Box::new(c), t, e: f };
            }
        }
        out
    }

    fn stmt(self, e: &Expr, line: u32, numbers: &mut Numbers) -> Stmt {
        let kind = match self {
            Choice::Two(mut c, both) => {
                numbers.renew(&mut c);
                let [t, e] = both.map(|one| vec![one.stmt(e, line, numbers)]);
                StmtKind::If { c, t, e }
            }
            one => StmtKind::Expr(one.value(e, numbers)),
        };
        Stmt { line, kind }
    }
}

/// What the names of a method stand for that always have the same value.
struct Known<'a> {
    texts: &'a HashMap<(String, String), Expr>,
    fields: &'a HashMap<(String, String), Expr>,
    locals: HashMap<String, Expr>,
    /// The locals that are never given another value.
    steady: HashSet<String>,
    /// The fields that are never given another value.
    last: &'a HashSet<(String, String)>,
}

impl Known<'_> {
    /// The text with the values of names in their places, if it is known at once.
    fn written(&self, e: &Expr, depth: u8) -> Option<Expr> {
        if depth > 8 {
            return None;
        }
        match &e.kind {
            ExprKind::Str(_) | ExprKind::Int(_) | ExprKind::Char(_) => Some(e.clone()),
            ExprKind::Static { class, name } => {
                self.written(self.texts.get(&(class.clone(), name.clone()))?, depth + 1)
            }
            ExprKind::Local(n) => self.written(self.locals.get(n)?, depth + 1),
            ExprKind::Field { class, name, .. } => {
                // The locals there are others.
                let there = Known { locals: HashMap::new(), steady: HashSet::new(), ..*self };
                there.written(self.fields.get(&(class.clone(), name.clone()))?, depth + 1)
            }
            ExprKind::Concat(parts) => {
                let mut out = Vec::new();
                for p in parts {
                    match self.written(p, depth + 1) {
                        Some(Expr { kind: ExprKind::Concat(more), .. }) => out.extend(more),
                        Some(p) => out.push(p),
                        // The width of a column can be a number that the program computes.
                        None if p.ty.is_number() && p.ty != Type::Char && (depth == 0 || self.alone(p)) => {
                            out.push(p.clone())
                        }
                        None => return None,
                    }
                }
                Some(Expr { kind: ExprKind::Concat(out), ..e.clone() })
            }
            // `"%-" + (12 - INDENT.length()) + "s"`
            ExprKind::Op(name, args) if name == "str.len" => {
                let ExprKind::Str(text) = self.written(&args[0], depth + 1)?.kind else { return None };
                Some(Expr { kind: ExprKind::Int(text.encode_utf16().count() as i64), ..e.clone() })
            }
            ExprKind::Binary { op, l, r } if e.ty == Type::I32 => {
                let (l, r) = (self.written(l, depth + 1)?, self.written(r, depth + 1)?);
                let (ExprKind::Int(l), ExprKind::Int(r)) = (l.kind, r.kind) else { return None };
                let n = match op {
                    BinOp::Add => l + r,
                    BinOp::Sub => l - r,
                    BinOp::Mul => l * r,
                    _ => return None,
                };
                i32::try_from(n).is_ok().then(|| Expr { kind: ExprKind::Int(n), ..e.clone() })
            }
            _ => None,
        }
    }

    /// What the format can be: one text, or one of several, as tests say that it is given or that
    /// come to the same wherever they are made.
    fn choice(&self, e: &Expr, depth: u8) -> Option<Choice> {
        match &e.kind {
            ExprKind::Cond { c, t, e } if depth == 0 || self.fixed(c) => {
                let both = [self.choice(t, depth)?, self.choice(e, depth)?];
                Some(Choice::Two((**c).clone(), Box::new(both)))
            }
            ExprKind::Local(n) if self.locals.contains_key(n) && depth == 0 => {
                self.choice(&self.locals[n], 1)
            }
            _ => self.written(e, 0).map(Choice::One),
        }
    }

    /// Whether the test only asks for names and fields that never get another value.
    fn fixed(&self, c: &Expr) -> bool {
        match &c.kind {
            ExprKind::Null
            | ExprKind::Bool(_)
            | ExprKind::Int(_)
            | ExprKind::Float(_)
            | ExprKind::Char(_)
            | ExprKind::Str(_)
            | ExprKind::Enum { .. }
            | ExprKind::This => true,
            ExprKind::Local(n) => self.steady.contains(n),
            ExprKind::Field { obj, class, name } => {
                self.last.contains(&(class.clone(), name.clone())) && self.fixed(obj)
            }
            ExprKind::Unary { e, .. } | ExprKind::Cast(e) => self.fixed(e),
            ExprKind::Binary { l, r, .. } => self.fixed(l) && self.fixed(r),
            _ => false,
        }
    }

    /// Whether the value is the same wherever it is computed.
    fn alone(&self, e: &Expr) -> bool {
        let mut alone = true;
        walk_expr(
            e,
            &mut |e| {
                alone &= match &e.kind {
                    ExprKind::Int(_) | ExprKind::Str(_) | ExprKind::Binary { .. } | ExprKind::Cast(_) => true,
                    ExprKind::Local(n) => self.steady.contains(n),
                    ExprKind::Op(name, _) => name == "str.len" || name.starts_with("math."),
                    _ => false,
                }
            },
            &mut |_| {},
        );
        alone
    }
}

fn steady(body: &[Stmt], params: &[Param]) -> HashSet<String> {
    let mut names: HashSet<String> = params.iter().map(|p| p.name.clone()).collect();
    walk(body, &mut |_| {}, &mut |s| {
        if let StmtKind::Let { name, init: Some(_), .. } = &s.kind {
            names.insert(name.clone());
        }
    });
    names.retain(|n| !assigns(body, n));
    names
}

/// The locals that keep the text that they start with.
fn locals(body: &[Stmt]) -> HashMap<String, Expr> {
    let mut out: HashMap<String, Option<Expr>> = HashMap::new();
    walk(body, &mut |_| {}, &mut |s| {
        if let StmtKind::Let { name, ty: Type::Str, init } = &s.kind {
            let twice = out.contains_key(name);
            out.insert(name.clone(), init.clone().filter(|_| !twice));
        }
    });
    out.into_iter().filter_map(|(n, e)| Some((n, e?))).filter(|(n, _)| !assigns(body, n)).collect()
}

fn round(p: &mut Closed) -> bool {
    let targets = Targets::new(p);
    let mut called: HashSet<MethodKey> = HashSet::new();
    // What is in the arrays that a parameter gets, where each call writes them out.
    let mut given: HashMap<(MethodKey, usize), Option<HashSet<Type>>> = HashMap::new();
    let mut heard = |k: MethodKey, args: &[Expr]| {
        for (i, a) in args.iter().enumerate().filter(|(_, a)| matches!(a.ty, Type::Array(_))) {
            let all = given.entry((k.clone(), i)).or_insert_with(|| Some(HashSet::new()));
            match (all, &a.kind) {
                (Some(_), ExprKind::Null) => {}
                (Some(all), ExprKind::Items(items)) => all.extend(items.iter().map(|e| match &e.kind {
                    ExprKind::Cast(of) => of.ty.clone(),
                    _ => e.ty.clone(),
                })),
                (all, _) => *all = None,
            }
        }
        called.insert(k);
    };
    each_expr(p, &mut |e| {
        let (ExprKind::Call { args, .. } | ExprKind::New { args, .. }) = &e.kind else { return };
        targets.of(e).into_iter().for_each(|k| heard(k, args));
    });
    for m in p.methods.values() {
        walk(m.body.as_deref().unwrap_or_default(), &mut |_| {}, &mut |s| {
            if let (Some(k), StmtKind::Construct { args, .. }) = (constructs(s), &s.kind) {
                heard(k, args);
            }
        });
    }
    let made: HashSet<MethodKey> = p
        .classes
        .iter()
        .flat_map(|(n, c)| c.constants.iter().map(move |k| (n.clone(), k.ctor.clone())))
        .collect();
    let mut found: HashMap<MethodKey, (usize, usize)> = HashMap::new();
    let touches = OnceCell::new();
    for g in groups(p, &targets) {
        let (Some(k), 1) = (g.first(), g.len()) else { continue };
        if called.contains(k)
            && !made.contains(k)
            && *k != p.entry
            && !UNSAID.contains(&k.1.as_str())
            && let Some(at) = formatted(p, k, &given, &touches)
        {
            found.insert(k.clone(), at);
        }
    }
    if found.is_empty() {
        return false;
    }
    let mut numbers = Numbers::take(p);
    for (k, m) in &mut p.methods {
        let body = m.body.get_or_insert_default();
        if let Some(&(format, values)) = found.get(k) {
            let name = m.params[format].name.clone();
            m.params.remove(values);
            let taken = |n: &str| m.params.iter().any(|p| p.name == n) || names(body).contains(n);
            let new = if taken("text") { name.clone() } else { "text".to_string() };
            m.params.iter_mut().filter(|p| p.name == name).for_each(|p| p.name = new.clone());
            rewrite_stmts(body, &mut |e| finished(e, &name));
            rewrite_stmts(body, &mut |e| {
                if matches!(&e.kind, ExprKind::Local(n) if *n == name) {
                    e.kind = ExprKind::Local(new.clone());
                }
            });
        }
        each_stmt(body, &mut |s| {
            let k = constructs(s);
            if let (Some(&at), StmtKind::Construct { args, .. }) =
                (k.and_then(|k| found.get(&k)), &mut s.kind)
            {
                format_here(args, at, &mut numbers);
            }
        });
        rewrite_stmts(body, &mut |e| call(e, &targets, &found, &mut numbers));
    }
    let statics = p.statics.iter_mut().filter_map(|s| s.init.as_mut());
    let constants = p.classes.values_mut().flat_map(|c| &mut c.constants).flat_map(|k| &mut k.args);
    for e in statics.chain(constants) {
        rewrite(e, &mut |e| call(e, &targets, &found, &mut numbers));
    }
    numbers.give_back(p);
    true
}

fn call(e: &mut Expr, targets: &Targets, found: &HashMap<MethodKey, (usize, usize)>, numbers: &mut Numbers) {
    let to = targets.of(e);
    if let Some(&at) = to.first().and_then(|k| found.get(k))
        && let ExprKind::Call { args, .. } | ExprKind::New { args, .. } = &mut e.kind
    {
        format_here(args, at, numbers);
    }
}

/// Puts the text in the place of the format and its values.
fn format_here(args: &mut Vec<Expr>, (format, values): (usize, usize), numbers: &mut Numbers) {
    let values = args.remove(values);
    let first = std::mem::replace(&mut args[format], Expr { kind: ExprKind::Null, ..values.clone() });
    let plain = matches!(&values.kind, ExprKind::Items(items) if items.is_empty())
        && matches!(&first.kind, ExprKind::Str(s) if !s.contains('%'));
    args[format] = match plain {
        true => first,
        false => Expr {
            id: numbers.id(),
            ty: Type::Str,
            line: first.line,
            kind: ExprKind::Op("str.format".into(), vec![first, values]),
        },
    };
}

fn names(body: &[Stmt]) -> HashSet<String> {
    let mut out = HashSet::new();
    walk(
        body,
        &mut |e| match &e.kind {
            ExprKind::Local(n) => _ = out.insert(n.clone()),
            ExprKind::Lambda { params, .. } => out.extend(params.iter().map(|p| p.name.clone())),
            _ => {}
        },
        &mut |_| {},
    );
    out
}

/// Where the method takes a format and the values for it, if it does nothing with them but that.
/// `given`: what is in the arrays that parameters get.
fn formatted(
    p: &Closed,
    k: &MethodKey,
    given: &HashMap<(MethodKey, usize), Option<HashSet<Type>>>,
    touches: &OnceCell<Touches>,
) -> Option<(usize, usize)> {
    let m = &p.methods[k];
    let body = m.body.as_deref()?;
    let touches = || touches.get_or_init(|| Touches::find(p));
    m.params.iter().enumerate().find_map(|(i, format)| {
        if format.ty != Type::Str {
            return None;
        }
        let j = m.params.iter().position(|v| {
            matches!(v.ty, Type::Array(_)) && !assigns(body, &v.name) && !assigns(body, &format.name) && {
                let (mut each, mut both) = ([0, 0], 0);
                walk(
                    body,
                    &mut |e| match &e.kind {
                        ExprKind::Local(n) if *n == format.name => each[0] += 1,
                        ExprKind::Local(n) if *n == v.name => each[1] += 1,
                        _ => both += usize::from(formats_with(e, &format.name, &v.name)),
                    },
                    &mut |_| {},
                );
                both > 0 && each == [both, both]
            }
        })?;
        // The values as they are at the start are the values that are written.
        let v = &m.params[j];
        let of: Vec<Type> = match (given.get(&(k.clone(), j)), &v.ty) {
            (Some(Some(all)), _) => all.iter().cloned().collect(),
            (_, Type::Array(of)) => vec![(**of).clone()],
            _ => return None,
        };
        let steady = |t: &Type| t.is_prim() || matches!(t, Type::Str | Type::Boxed(_));
        if of.iter().all(steady) {
            return Some((i, j));
        }
        // What a constructor puts into fields before changes nothing that a value can say.
        let sets = |s: &&Stmt| {
            let still = |e: &Expr| {
                let alone = Stmt { line: s.line, kind: StmtKind::Expr(e.clone()) };
                uses(std::slice::from_ref(s), &v.name) == 0
                    && !touches().alters(p, &[alone])
            };
            match &s.kind {
                StmtKind::Fields => true,
                StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) => {
                    let own = matches!(&target.kind, ExprKind::Field { obj, .. } if matches!(obj.kind, ExprKind::This));
                    m.kind == MethodKind::Ctor && own && still(value)
                }
                StmtKind::Expr(e) => still(e),
                _ => false,
            }
        };
        // Nor does what a method does first, if no text of an object has to do with it.
        let written = |of: Type| {
            let local = |x: &Param, ty: &Type| Expr { kind: ExprKind::Local(x.name.clone()), ..any(ty) };
            let args = vec![local(format, &Type::Str), local(v, &Type::Array(Box::new(of)))];
            let kind = ExprKind::Op("str.format".into(), args);
            Stmt { line: 0, kind: StmtKind::Expr(Expr { kind, ..any(&Type::Str) }) }
        };
        let text: Vec<Stmt> = of.into_iter().map(written).collect();
        let apart = |s: &&Stmt| {
            matches!(s.kind, StmtKind::Expr(_) | StmtKind::Let { .. })
                && uses(std::slice::from_ref(s), &v.name) == 0
                && !touches().meet(p, std::slice::from_ref(s), &text)
        };
        let first = body.iter().find(|s| !sets(s) && !apart(s))?;
        let used = uses(body, &v.name);
        let at_once = uses(std::slice::from_ref(first), &v.name) == used
            && !matches!(first.kind, StmtKind::Loop { .. } | StmtKind::Each { .. } | StmtKind::Try { .. });
        // What comes before it in the statement, or whether it comes at all, makes no difference.
        let anywhere = || {
            let mut rest = first.clone();
            rewrite_stmt(&mut rest, &mut |e| {
                if formats_with(e, &format.name, &v.name) {
                    e.kind = ExprKind::Str(String::new());
                }
            });
            !touches().alters(p, &text) && !touches().meet(p, &[rest], &text)
        };
        let first_of_all = used == 1 && crate::dissolve::takes_first(first, &v.name);
        (at_once && (first_of_all || anywhere())).then_some((i, j))
    })
}

fn any(ty: &Type) -> Expr {
    Expr { id: 0, ty: ty.clone(), line: 0, kind: ExprKind::Null }
}

fn uses(body: &[Stmt], name: &str) -> usize {
    let mut n = 0;
    walk(body, &mut |e| n += usize::from(matches!(&e.kind, ExprKind::Local(x) if x == name)), &mut |_| {});
    n
}

/// Whether the operation writes the values in the way of the format, with more text around it at most.
fn formats_with(e: &Expr, format: &str, values: &str) -> bool {
    let ExprKind::Op(op, args) = &e.kind else { return false };
    let ("str.format" | "out.printf" | "err.printf", [f, v]) = (op.as_str(), &args[..]) else { return false };
    let own = |e: &Expr, name: &str| matches!(&e.kind, ExprKind::Local(n) if n == name);
    own(v, values)
        && match &f.kind {
            ExprKind::Concat(parts) => {
                parts.iter().filter(|p| own(p, format)).count() == 1
                    && parts
                        .iter()
                        .all(|p| own(p, format) || matches!(&p.kind, ExprKind::Str(s) if cooked(s).is_some()))
            }
            _ => own(f, format),
        }
}

/// A part of a format that takes no value, as text.
fn cooked(s: &str) -> Option<String> {
    let mut out = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        out.push(match c {
            '%' => match chars.next()? {
                'n' => '\n',
                '%' => '%',
                _ => return None,
            },
            c => c,
        });
    }
    Some(out)
}

/// The operation on the finished text.
fn finished(e: &mut Expr, format: &str) {
    let ExprKind::Op(op, args) = &mut e.kind else { return };
    let [f, Expr { kind: ExprKind::Local(values), .. }] = &mut args[..] else { return };
    let values = values.clone();
    let (f, op) = (f.clone(), op.clone());
    if !formats_with(e, format, &values) {
        return;
    }
    let mut text = f;
    if let ExprKind::Concat(parts) = &mut text.kind {
        for p in parts {
            if let ExprKind::Str(s) = &mut p.kind {
                *s = cooked(s).unwrap_or_default();
            }
        }
    }
    match op.strip_suffix("printf") {
        Some(to) => e.kind = ExprKind::Op(format!("{to}print"), vec![text]),
        None => *e = text,
    }
}
