//! Texts that an object writes to as long as it lives, and that whoever made it goes on with:
//!
//! ```text
//! void write(StringBuilder out) { Sheet sheet = new Sheet(out); sheet.head("Ada"); }
//! ```
//!
//! In Rust the sheet has the text for itself while it writes, and hands it back in the end:
//!
//! ```text
//! let mut sheet = Sheet::new(std::mem::take(out));
//! sheet.head("Ada");
//! *out = sheet.out;
//! ```
//!
//! That is only so where nobody has the object any more after its last use there.

use crate::dissolve::Numbers;
use crate::ir::*;
use crate::specialize::{Closed, MethodKey, assigns};
use crate::there::targets;
use hashbrown::{HashMap, HashSet};
use std::cell::RefCell;

/// The operation that gives the text back: to whom, and from where.
pub const BACK: &str = "sb.back";

/// A field that has the text, by its class and its name.
type Field = (String, String);

/// The parameter that a constructor puts into such a field, or that a function makes an object with.
type Keeps = HashMap<MethodKey, (usize, Field)>;

/// Has the objects hand back the texts; says whether there were any.
pub fn improve(p: &mut Closed) -> bool {
    let kept = Kept { p, known: RefCell::default() };
    let keeps = keeps(&kept);
    if keeps.is_empty() {
        return false;
    }
    let wanted = wanted(p);
    let mut done: Vec<(MethodKey, Vec<Stmt>)> = Vec::new();
    for (k, m) in &p.methods {
        let Some(body) = &m.body else { continue };
        let mut texts: HashSet<String> = HashSet::new();
        for (i, param) in m.params.iter().enumerate() {
            if param.ty == Type::Builder && wanted.contains(&(k.clone(), i)) {
                texts.insert(param.name.clone());
            }
        }
        let mut w = Lender {
            p,
            keeps: &keeps,
            kept: &kept,
            whole: body,
            names: crate::handed::names(&m.params, body),
            ret: &m.ret,
            changed: false,
        };
        let body = w.block(body.clone(), &texts, Vec::new());
        if w.changed {
            done.push((k.clone(), body));
        }
    }
    let changed = !done.is_empty();
    let mut numbers = Numbers::take(p);
    for (k, mut body) in done {
        let mut seen: HashSet<ExprId> = HashSet::new();
        rewrite_stmts(&mut body, &mut |e| {
            if e.id == 0 || !seen.insert(e.id) {
                e.id = numbers.id();
            }
        });
        p.methods.get_mut(&k).expect("a method").body = Some(body);
    }
    numbers.give_back(p);
    changed
}

/// What the expression is about, where it says no more than that something has to be there.
fn bare(e: &Expr) -> &Expr {
    match &e.kind {
        ExprKind::Op(op, args) if op == "needed" => bare(&args[0]),
        ExprKind::Cast(of) if e.ty == Type::Builder => bare(of),
        _ => e,
    }
}

fn is_local(e: &Expr, name: &str) -> bool {
    matches!(&bare(e).kind, ExprKind::Local(n) if n == name)
}

fn uses(body: &[Stmt], name: &str) -> usize {
    let mut n = 0;
    walk(body, &mut |e| n += usize::from(matches!(&e.kind, ExprKind::Local(x) if x == name)), &mut |_| {});
    n
}

/// The parameters for texts that some caller goes on with.
fn wanted(p: &Closed) -> HashSet<(MethodKey, usize)> {
    let mut out = HashSet::new();
    for m in p.methods.values() {
        let body = m.body.as_deref().unwrap_or_default();
        let given = |n: &str| m.params.iter().any(|p| p.name == n);
        let mut see = |e: &Expr| {
            let (ExprKind::Call { args, .. } | ExprKind::New { args, .. }) = &e.kind else { return };
            for (i, a) in args.iter().enumerate().filter(|(_, a)| a.ty == Type::Builder) {
                let goes_on = match &bare(a).kind {
                    ExprKind::Local(n) => given(n) || uses(body, n) > 1,
                    ExprKind::Field { .. } | ExprKind::Static { .. } | ExprKind::Index { .. } => true,
                    _ => false,
                };
                if goes_on {
                    out.extend(targets(p, e).into_iter().map(|k| (k, i)));
                }
            }
        };
        walk(body, &mut see, &mut |_| {});
    }
    out
}

fn keeps(kept: &Kept) -> Keeps {
    let p = kept.p;
    let mut texts: HashSet<Field> = HashSet::new();
    for (name, c) in &p.classes {
        for f in c.fields.iter().filter(|f| !f.is_static && f.ty == Type::Builder) {
            texts.insert((name.clone(), f.name.clone()));
        }
    }
    let mut out = Keeps::new();
    if texts.is_empty() {
        return out;
    }
    // Such a field keeps its text.
    for m in p.methods.values() {
        let mut given: HashSet<Field> = HashSet::new();
        let mut see = |e: &Expr| {
            if let ExprKind::Assign { target, .. } = &e.kind
                && let ExprKind::Field { obj, class, name } = &target.kind
            {
                let field = (class.clone(), name.clone());
                let first = m.kind == MethodKind::Ctor && matches!(obj.kind, ExprKind::This);
                if !given.insert(field.clone()) || !first {
                    texts.remove(&field);
                }
            }
        };
        walk(m.body.as_deref().unwrap_or_default(), &mut see, &mut |_| {});
    }
    loop {
        let mut more = Keeps::new();
        for (k, m) in p.methods.iter().filter(|(k, _)| !out.contains_key(*k)) {
            let body = m.body.as_deref().unwrap_or_default();
            for (i, param) in m.params.iter().enumerate().filter(|(_, q)| q.ty == Type::Builder) {
                let found = if m.kind == MethodKind::Ctor {
                    kept_by(body, &param.name, &out)
                        .filter(|f| texts.contains(f) && kept.by(k, THIS) == Does::Uses)
                } else {
                    given_back(p, body, &param.name, &out)
                };
                if let Some(f) = found {
                    more.insert(k.clone(), (i, f));
                }
            }
        }
        if more.is_empty() {
            return out;
        }
        out.extend(more);
    }
}

/// The field that a constructor puts the parameter into, if it does nothing else with it.
fn kept_by(body: &[Stmt], param: &str, keeps: &Keeps) -> Option<Field> {
    let found = body.iter().find_map(|s| match &s.kind {
        StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) if is_local(value, param) => {
            match &target.kind {
                ExprKind::Field { obj, class, name } if matches!(obj.kind, ExprKind::This) => {
                    Some((class.clone(), name.clone()))
                }
                _ => None,
            }
        }
        StmtKind::Construct { on: Type::Class(c, _), ctor, args } => {
            let (i, field) = keeps.get(&(c.clone(), ctor.clone()))?;
            args.get(*i).filter(|a| is_local(a, param)).map(|_| field.clone())
        }
        _ => None,
    })?;
    (uses(body, param) == 1).then_some(found)
}

/// The field of the object that a function makes with the parameter, wherever it ends.
fn given_back(p: &Closed, body: &[Stmt], param: &str, keeps: &Keeps) -> Option<Field> {
    let (mut ends, mut other) = (Vec::new(), false);
    walk(body, &mut |e| other |= matches!(e.kind, ExprKind::Lambda { .. }) && mentions(e, param), &mut |s| {
        if let StmtKind::Return(e) = &s.kind {
            ends.push(e.as_ref());
        }
    });
    let mut field = None;
    let mut all = 0;
    for e in ends {
        let f = e.and_then(|e| makes(p, e, param, keeps))?;
        all += e.map_or(0, |e| times(e, param));
        if field.get_or_insert_with(|| f.clone()) != &f {
            return None;
        }
    }
    (!other && all == uses(body, param)).then_some(field?)
}

fn times(e: &Expr, name: &str) -> usize {
    let mut n = 0;
    walk_expr(e, &mut |e| n += usize::from(matches!(&e.kind, ExprKind::Local(x) if x == name)), &mut |_| {});
    n
}

fn mentions(e: &Expr, name: &str) -> bool {
    times(e, name) > 0
}

/// The field of the object that `e` gives which has the text of that name, if it has it alone.
fn makes(p: &Closed, e: &Expr, name: &str, keeps: &Keeps) -> Option<Field> {
    match &e.kind {
        ExprKind::Op(op, args) if op == "needed" => makes(p, &args[0], name, keeps),
        ExprKind::Cast(of) if matches!(of.ty, Type::Class(..)) => makes(p, of, name, keeps),
        ExprKind::Cond { c, t, e } => {
            let f = makes(p, t, name, keeps)?;
            (!mentions(c, name) && makes(p, e, name, keeps)? == f).then_some(f)
        }
        ExprKind::New { args, .. } | ExprKind::Call { args, .. } => {
            let mut found: Option<&(usize, Field)> = None;
            for k in targets(p, e) {
                let this = keeps.get(&k)?;
                if *found.get_or_insert(this) != this {
                    return None;
                }
            }
            let (i, field) = found?;
            (is_local(args.get(*i)?, name) && times(e, name) == 1).then(|| field.clone())
        }
        _ => None,
    }
}

/// What a method does with an object that it is given.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Does {
    /// It uses it, and has it no more in the end.
    Uses,
    /// It gives it back, as `append` does.
    Gives,
    /// It puts it somewhere, for all that is known.
    Keeps,
}

/// The object that a method runs on, among its parameters.
const THIS: usize = usize::MAX;

struct Kept<'a> {
    p: &'a Closed,
    known: RefCell<HashMap<(MethodKey, usize), Does>>,
}

impl Kept<'_> {
    fn by(&self, k: &MethodKey, param: usize) -> Does {
        let place = (k.clone(), param);
        if let Some(d) = self.known.borrow().get(&place) {
            return *d;
        }
        // One that calls itself does no more than it does otherwise.
        self.known.borrow_mut().insert(place.clone(), Does::Uses);
        let does = self.p.methods.get(k).and_then(|m| {
            let name = if param == THIS { None } else { Some(m.params.get(param)?.name.as_str()) };
            Some(self.within(m.body.as_deref()?, name))
        });
        let does = does.unwrap_or(Does::Keeps);
        self.known.borrow_mut().insert(place, does);
        does
    }

    /// What the statements do with the local, or with the object that they run on.
    fn within(&self, body: &[Stmt], name: Option<&str>) -> Does {
        let mut out = Does::Uses;
        walk(body, &mut |_| {}, &mut |s| {
            if let (Some(k), None) = (crate::dissolve::constructs(s), name) {
                out = out.max(self.by(&k, THIS));
            }
            stmt_parts(s, &mut |part| {
                let Part::Expr(e) = part else { return };
                let does = self.expr(e, name);
                out = out.max(match (&s.kind, does) {
                    (StmtKind::Return(_), does) => does,
                    // What nobody takes goes nowhere.
                    (StmtKind::Expr(_), Does::Gives) => Does::Uses,
                    (_, Does::Gives) => Does::Keeps,
                    (_, does) => does,
                });
            });
        });
        out
    }

    /// The same for an expression, which may give the object. The statements in it are looked at by
    /// themselves.
    fn expr(&self, e: &Expr, name: Option<&str>) -> Does {
        match (&e.kind, name) {
            (ExprKind::This, None) => return Does::Gives,
            (ExprKind::Local(n), Some(name)) if n == name => return Does::Gives,
            _ => {}
        }
        let mut out = Does::Uses;
        let mut add = |does: Does, gives: Does| {
            out = out.max(if does == Does::Gives { gives } else { does });
        };
        match &e.kind {
            ExprKind::Field { obj, .. } => add(self.expr(obj, name), Does::Uses),
            ExprKind::Is { e, .. } => add(self.expr(e, name), Does::Uses),
            ExprKind::Binary { l, r, .. } => [l, r].iter().for_each(|e| add(self.expr(e, name), Does::Uses)),
            ExprKind::Concat(parts) => parts.iter().for_each(|e| add(self.expr(e, name), Does::Uses)),
            ExprKind::Op(op, args) if op == "needed" => add(self.expr(&args[0], name), Does::Gives),
            ExprKind::Cast(of) => add(self.expr(of, name), Does::Gives),
            ExprKind::Cond { c, t, e } => {
                add(self.expr(c, name), Does::Keeps);
                add(self.expr(t, name), Does::Gives);
                add(self.expr(e, name), Does::Gives);
            }
            ExprKind::Call { recv, args, .. } => {
                let to = targets(self.p, e);
                let mut given = |a: &Expr, i: usize| {
                    let does = self.expr(a, name);
                    let then = || to.iter().map(|k| self.by(k, i)).max().unwrap_or(Does::Keeps);
                    add(does, if does == Does::Gives { then() } else { does });
                };
                recv.iter().for_each(|r| given(r, THIS));
                args.iter().enumerate().for_each(|(i, a)| given(a, i));
            }
            _ => parts(e, &mut |part| {
                if let Part::Expr(e) = part {
                    add(self.expr(e, name), Does::Keeps);
                }
            }),
        }
        out
    }
}

struct Lender<'a> {
    p: &'a Closed,
    keeps: &'a Keeps,
    kept: &'a Kept<'a>,
    /// All of the method.
    whole: &'a [Stmt],
    names: HashSet<String>,
    ret: &'a Type,
    changed: bool,
}

/// An object that has a text of somebody else.
struct Object {
    name: String,
    ty: Type,
    text: String,
    field: Field,
}

impl Lender<'_> {
    /// `texts`: the names of texts that go on after the block; `own`: those that the blocks around
    /// it declare.
    fn block(&mut self, body: Vec<Stmt>, texts: &HashSet<String>, own: Vec<String>) -> Vec<Stmt> {
        let mut out: Vec<Stmt> = Vec::new();
        let mut rest = body.into_iter().collect::<std::collections::VecDeque<_>>();
        let mut own = own;
        let outer: HashSet<String> = texts.iter().cloned().chain(own.iter().cloned()).collect();
        while let Some(s) = rest.pop_front() {
            if let Some((object, first, then)) = self.object(&s, &outer) {
                let mut after: Vec<Stmt> = then.into_iter().chain(rest.iter().cloned()).collect();
                if self.lend(&object, &mut after) {
                    self.changed = true;
                    out.push(first);
                    rest = after.into();
                    continue;
                }
            }
            if let StmtKind::Let { name, ty: Type::Builder, .. } = &s.kind {
                own.push(name.clone());
            }
            out.push(self.inside(s, texts, &own));
        }
        out
    }

    fn inside(&mut self, mut s: Stmt, texts: &HashSet<String>, own: &[String]) -> Stmt {
        let mut go = |b: &mut Vec<Stmt>| *b = self.block(std::mem::take(b), texts, own.to_vec());
        match &mut s.kind {
            StmtKind::If { t, e, .. } => [t, e].into_iter().for_each(go),
            StmtKind::Loop { body, .. }
            | StmtKind::Each { body, .. }
            | StmtKind::Block(body)
            | StmtKind::Labeled { body, .. } => go(body),
            StmtKind::Try { body, catches, last, .. } => {
                go(body);
                catches.iter_mut().for_each(|c| go(&mut c.body));
                go(last);
            }
            _ => {}
        }
        s
    }

    /// The object that the statement makes with one of the texts, the statement that gives it its
    /// name, and what is left of the statement then.
    fn object(&mut self, s: &Stmt, texts: &HashSet<String>) -> Option<(Object, Stmt, Option<Stmt>)> {
        let of = |e: &Expr| texts.iter().find_map(|t| Some((t.clone(), makes(self.p, e, t, self.keeps)?)));
        if let StmtKind::Let { name, ty, init: Some(e) } = &s.kind
            && let Some((text, field)) = of(e)
        {
            let object = Object { name: name.clone(), ty: ty.clone(), text, field };
            return Some((object, s.clone(), None));
        }
        // `new Sheet(out).head("Ada");`
        let mut then = s.clone();
        let mut e = match &mut then.kind {
            StmtKind::Let { init: Some(e), .. } | StmtKind::Return(Some(e)) | StmtKind::Expr(e) => e,
            _ => return None,
        };
        let (text, field) = loop {
            // What is worked out first.
            e = match &mut e.kind {
                ExprKind::Call { recv, args, .. } => {
                    recv.as_deref_mut().into_iter().chain(args).find(|e| !stays(e))?
                }
                ExprKind::Op(op, args) if op == "needed" => &mut args[0],
                _ => return None,
            };
            if let Some(found) = of(e) {
                break found;
            }
        };
        let Type::Class(class, _) = &e.ty else { return None };
        let short = &self.p.classes.get(class)?.short;
        let mut base = short.clone();
        base[..1].make_ascii_lowercase();
        let name = self.free(&base);
        let (ty, line) = (e.ty.clone(), s.line);
        let made = std::mem::replace(e, make(ty.clone(), line, ExprKind::Local(name.clone())));
        let first = StmtKind::Let { name: name.clone(), ty: ty.clone(), init: Some(made) };
        Some((Object { name, ty, text, field }, Stmt { line, kind: first }, Some(then)))
    }

    fn free(&mut self, base: &str) -> String {
        let mut name = base.to_string();
        for n in 2.. {
            if !self.names.contains(&name) {
                break;
            }
            name = format!("{base}{n}");
        }
        self.names.insert(name.clone());
        name
    }

    /// Has the object hand back its text after its last use in what follows, if nobody else has it.
    fn lend(&mut self, object: &Object, after: &mut Vec<Stmt>) -> bool {
        let Object { name, text, .. } = object;
        let last = after.iter().rposition(|s| uses(std::slice::from_ref(s), name) > 0).map_or(0, |i| i + 1);
        let lives = &after[..last];
        if assigns(self.whole, text)
            || assigns(after, name)
            || in_function(self.whole, text)
            || in_function(after, name)
            || self.kept.within(lives, Some(name)) != Does::Uses
            || leaves(lives, 0, &[])
        {
            return false;
        }
        let mut lives: Vec<Stmt> = after.drain(..last).collect();
        let line = lives.last().map_or(0, |s| s.line);
        // The text has the object's name as long as that is there.
        rewrite_stmts(&mut lives, &mut |e| {
            if matches!(&e.kind, ExprKind::Local(n) if n == text) {
                *e = self.text(object, e.line);
            }
        });
        let mut lives = self.ended(lives, object);
        if !matches!(lives.last().map(|s| &s.kind), Some(StmtKind::Return(_) | StmtKind::Throw(_))) {
            lives.push(self.back(object, line));
        }
        lives.append(after);
        *after = lives;
        true
    }

    fn text(&self, object: &Object, line: u32) -> Expr {
        let obj = Box::new(make(object.ty.clone(), line, ExprKind::Local(object.name.clone())));
        let (class, name) = object.field.clone();
        make(Type::Builder, line, ExprKind::Field { obj, class, name })
    }

    fn back(&self, object: &Object, line: u32) -> Stmt {
        let to = make(Type::Builder, line, ExprKind::Local(object.text.clone()));
        let kind = ExprKind::Op(BACK.into(), vec![to, self.text(object, line)]);
        Stmt { line, kind: StmtKind::Expr(make(Type::Void, line, kind)) }
    }

    /// The statements, which hand back the text wherever they end the method.
    fn ended(&mut self, body: Vec<Stmt>, object: &Object) -> Vec<Stmt> {
        let mut out = Vec::new();
        for mut s in body {
            let line = s.line;
            match &mut s.kind {
                StmtKind::Return(e) => {
                    let plain =
                        e.as_ref().is_none_or(|e| crate::infer::pure(e) && !mentions(e, &object.name));
                    if !plain && let Some(e) = e {
                        let name = self.free("result");
                        let ty = self.ret.clone();
                        let named = make(e.ty.clone(), line, ExprKind::Local(name.clone()));
                        let init = Some(std::mem::replace(e, named));
                        out.push(Stmt { line, kind: StmtKind::Let { name, ty, init } });
                    }
                    out.push(self.back(object, line));
                }
                StmtKind::If { t, e, .. } => {
                    for b in [t, e] {
                        *b = self.ended(std::mem::take(b), object);
                    }
                }
                StmtKind::Loop { body, .. }
                | StmtKind::Each { body, .. }
                | StmtKind::Block(body)
                | StmtKind::Labeled { body, .. } => *body = self.ended(std::mem::take(body), object),
                StmtKind::Try { body, catches, last, .. } => {
                    *body = self.ended(std::mem::take(body), object);
                    for c in catches {
                        c.body = self.ended(std::mem::take(&mut c.body), object);
                    }
                    *last = self.ended(std::mem::take(last), object);
                }
                _ => {}
            }
            out.push(s);
        }
        out
    }
}

fn make(ty: Type, line: u32, kind: ExprKind) -> Expr {
    Expr { id: 0, ty, line, kind }
}

/// Whether the value is the same after an object has been made.
fn stays(e: &Expr) -> bool {
    match &bare(e).kind {
        ExprKind::This | ExprKind::Int(_) | ExprKind::Bool(_) | ExprKind::Str(_) | ExprKind::Null => true,
        ExprKind::Local(_) => bare(e).ty != Type::Builder,
        _ => false,
    }
}

/// Whether a function value names the local, which can run at any time.
fn in_function(body: &[Stmt], name: &str) -> bool {
    let mut found = false;
    walk(body, &mut |e| found |= matches!(e.kind, ExprKind::Lambda { .. }) && mentions(e, name), &mut |_| {});
    found
}

/// Whether the statements go on somewhere outside of them, but for the end of the method.
fn leaves(body: &[Stmt], loops: usize, labels: &[&str]) -> bool {
    body.iter().any(|s| match &s.kind {
        StmtKind::Break(None) | StmtKind::Continue(None) => loops == 0,
        StmtKind::Break(Some(l)) | StmtKind::Continue(Some(l)) => !labels.contains(&l.as_str()),
        StmtKind::Yield(_) => true,
        StmtKind::If { t, e, .. } => leaves(t, loops, labels) || leaves(e, loops, labels),
        StmtKind::Loop { label, body, .. } | StmtKind::Each { label, body, .. } => {
            let labels: Vec<&str> = labels.iter().copied().chain(label.as_deref()).collect();
            leaves(body, loops + 1, &labels)
        }
        StmtKind::Block(body) => leaves(body, loops, labels),
        StmtKind::Labeled { label, body } => {
            let labels: Vec<&str> = labels.iter().copied().chain([label.as_str()]).collect();
            leaves(body, loops, &labels)
        }
        // What is thrown there goes to the ones that catch it, and the text with it.
        StmtKind::Try { body, catches, last, .. } => {
            leaves(body, loops, labels)
                || catches.iter().any(|c| leaves(&c.body, loops, labels))
                || leaves(last, loops, labels)
        }
        _ => false,
    })
}
