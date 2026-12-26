//! A static whose value is a number or a text that takes work to find, such as
//! `KING_TOWER = Functions.id("king_tower")`, is known when the program is ported: the work is done here,
//! and the static is written out. What the work needs - tables, objects, calls - is run as the program
//! would run it, in the order of the statics. Whatever this does not know ends the work, and the static
//! stays as it is.

use crate::ir::*;
use crate::specialize::{Closed, MethodKey, Static};
use crate::touches::Touches;
use hashbrown::HashMap;
use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::Rc;

/// How many steps the work for all statics takes at most, and how deep its calls go.
const STEPS: usize = 2_000_000;
const DEPTH: usize = 200;
/// How long a text that is written out for the work that makes it is at most.
const LONG: usize = 120;

/// Something the program could reach from several places.
struct Shared<T> {
    /// The static that was at hand when it was made.
    born: usize,
    /// Work that has not been done here can have changed it.
    stale: Cell<bool>,
    of: RefCell<T>,
}

#[derive(Clone)]
enum Value {
    Null,
    Bool(bool),
    Int(i64),
    Char(u32),
    Float(f64),
    Text(Rc<str>),
    List(Rc<Shared<Vec<Value>>>),
    Table(Rc<Shared<Table>>),
    Object(Rc<Shared<Object>>),
    Constant(Rc<str>, Rc<str>),
    Builder(Rc<Shared<String>>),
    Function(Rc<Function>),
}

struct Object {
    class: String,
    fields: HashMap<String, Value>,
}

struct Function {
    params: Vec<Param>,
    body: Vec<Stmt>,
    locals: Vec<(String, Value)>,
    this: Value,
}

/// A map, or a set, whose values say nothing.
struct Table {
    /// Whether the order of its entries is the one they came in.
    ordered: bool,
    places: HashMap<Key, usize>,
    entries: Vec<(Key, Value)>,
}

#[derive(Clone, PartialEq, Eq, Hash)]
enum Key {
    Bool(bool),
    Int(i64),
    Char(u32),
    Text(Rc<str>),
    Constant(Rc<str>, Rc<str>),
}

/// Something that is not known here.
struct Unknown;

type Known<T> = Result<T, Unknown>;

/// How a statement ends.
enum End {
    Next,
    Break(Option<String>),
    Continue(Option<String>),
    Return(Value),
    Yield(Value),
}

struct Frame {
    locals: Vec<(String, Value)>,
    this: Value,
}

struct Work<'p> {
    p: &'p Closed,
    /// The statics by class and name, each as a place in `values`, and what they hold.
    places: HashMap<&'p str, HashMap<&'p str, usize>>,
    values: Vec<Option<Value>>,
    constants: HashMap<(Rc<str>, Rc<str>), Value>,
    /// The static at hand, by its place.
    now: usize,
    /// It changed something that was there before.
    changed: bool,
    /// It came to something that fails.
    fails: bool,
    steps: usize,
    depth: usize,
    /// The statics that fail, by their places.
    failed: Vec<usize>,
}

pub fn improve(p: &mut Closed) {
    // What code gives another value is not what its first value says.
    let mut given: hashbrown::HashSet<(String, String)> = hashbrown::HashSet::new();
    let mut see = |e: &Expr| {
        if let ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } = &e.kind
            && let ExprKind::Static { class, name } = &target.kind
        {
            given.insert((class.clone(), name.clone()));
        }
    };
    p.methods.values().for_each(|m| walk(m.body.as_deref().unwrap_or_default(), &mut see, &mut |_| {}));
    p.statics.iter().filter_map(|s| s.init.as_ref()).for_each(|e| walk_expr(e, &mut see, &mut |_| {}));
    let wanted = |s: &Static| {
        let simple = matches!(s.ty, Type::Bool | Type::Char | Type::Str) || s.ty.is_number();
        simple
            && !given.contains(&(s.class.clone(), s.name.clone()))
            && s.init.as_ref().is_some_and(takes_work)
    };
    if !p.statics.iter().any(wanted) {
        return;
    }
    let (found, _) = evaluate(p, &wanted);
    for (i, kind) in found {
        let s = &mut p.statics[i];
        let init = s.init.as_mut().expect("it has been worked out");
        *init = Expr { id: init.id, ty: s.ty.clone(), line: init.line, kind };
    }
}

/// An enum whose constructor works out a field from what a constant is given: each constant is given
/// the value instead.
pub fn give(p: &mut Closed) {
    type Given = (MethodKey, usize, Vec<ExprKind>);
    let mut found: Vec<Given> = Vec::new();
    for (class, c) in p.classes.iter().filter(|(_, c)| c.kind == ClassKind::Enum) {
        let mut ctors: Vec<&String> = c.constants.iter().map(|k| &k.ctor).collect();
        ctors.dedup();
        for ctor in ctors {
            let key = (class.clone(), ctor.clone());
            let Some(m) = p.methods.get(&key) else { continue };
            let body = m.body.as_deref().unwrap_or_default();
            for (i, s) in body.iter().enumerate() {
                if let StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) = &s.kind
                    && matches!(&target.kind, ExprKind::Field { obj, .. } if matches!(obj.kind, ExprKind::This))
                    && calls(value)
                    && !m.params.iter().any(|q| crate::specialize::assigns(body, &q.name))
                {
                    let each = c.constants.iter().filter(|k| k.ctor == *ctor);
                    let values = each.map(|k| worked_out(p, m, k, value)).collect::<Option<_>>();
                    found.extend(values.map(|v| (key.clone(), i, v)));
                }
            }
        }
    }
    for (key, i, values) in found {
        let m = p.methods.get_mut(&key).expect("it was found there");
        let body = m.body.as_mut().expect("it has code");
        let StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) = &mut body[i].kind else {
            unreachable!("found above")
        };
        let ExprKind::Field { name, .. } = &target.kind else { unreachable!("found above") };
        let name = format!("{name}#given{i}");
        value.kind = ExprKind::Local(name.clone());
        let (ty, line) = (value.ty.clone(), value.line);
        m.params.push(Param { name, ty: ty.clone() });
        let constants = &mut p.classes.get_mut(&key.0).expect("it was found there").constants;
        for (k, kind) in constants.iter_mut().filter(|k| k.ctor == key.1).zip(values) {
            p.exprs += 1;
            k.args.push(Expr { id: p.exprs, ty: ty.clone(), line, kind });
        }
    }
}

/// Whether the value takes code of the program.
fn calls(e: &Expr) -> bool {
    let mut calls = false;
    walk_expr(e, &mut |e| calls |= matches!(e.kind, ExprKind::Call { .. }), &mut |_| {});
    calls
}

/// The value that the constructor works out for the constant.
fn worked_out(p: &Closed, m: &Method, k: &Constant, value: &Expr) -> Option<ExprKind> {
    let mut w = Work {
        p,
        places: HashMap::new(),
        values: Vec::new(),
        constants: HashMap::new(),
        now: 0,
        changed: false,
        fails: false,
        steps: STEPS / 100,
        depth: 0,
        failed: Vec::new(),
    };
    let mut frame = Frame { locals: Vec::new(), this: Value::Null };
    for (q, a) in m.params.iter().zip(&k.args) {
        let mut used = false;
        walk_expr(value, &mut |e| used |= matches!(&e.kind, ExprKind::Local(n) if *n == q.name), &mut |_| {});
        if used {
            let known = w.expr(a, &mut frame).ok()?;
            frame.locals.push((q.name.clone(), known));
        }
    }
    let done = w.expr(value, &mut frame).ok()?;
    if w.changed { None } else { written(&done, &value.ty) }
}

/// Whether the value is more than what is written there, and arithmetic with that.
fn takes_work(e: &Expr) -> bool {
    let mut works = false;
    walk_expr(
        e,
        &mut |e| {
            works |= matches!(
                e.kind,
                ExprKind::Call { .. }
                    | ExprKind::New { .. }
                    | ExprKind::Op(..)
                    | ExprKind::Concat(_)
                    | ExprKind::Field { .. }
                    | ExprKind::Index { .. }
                    | ExprKind::Match { .. }
            );
        },
        &mut |_| {},
    );
    works
}

/// The enums that cannot be made: one of the constants fails.
pub fn failing(p: &Closed) -> BTreeSet<String> {
    let enums: Vec<(&String, &Class)> = p.classes.iter().filter(|(_, c)| !c.constants.is_empty()).collect();
    // The objects of those that have more than a few values are in a static of the enum.
    let table = |s: &Static| {
        matches!(&s.ty, Type::Array(of) if matches!(**of, Type::Class(..)))
            && p.classes.get(&s.class).is_some_and(|c| !c.constants.is_empty())
    };
    let (_, mut w) = evaluate(p, &table);
    let mut out: BTreeSet<String> = w.failed.iter().map(|i| p.statics[*i].class.clone()).collect();
    for (name, c) in enums {
        for k in &c.constants {
            w.fails = false;
            let known = w.constant(&name.as_str().into(), &k.name.as_str().into());
            if known.is_err() && w.fails {
                out.insert(name.clone());
            }
        }
    }
    out
}

/// The values of the statics that are wanted, by their places, as far as they can be found.
fn evaluate<'p>(p: &'p Closed, wanted: &dyn Fn(&Static) -> bool) -> (Vec<(usize, ExprKind)>, Work<'p>) {
    let last = p.statics.iter().rposition(wanted).unwrap_or(0);
    let mut places: HashMap<&str, HashMap<&str, usize>> = HashMap::new();
    for (i, s) in p.statics.iter().enumerate() {
        places.entry(&s.class).or_default().insert(&s.name, i);
    }
    let mut w = Work {
        p,
        places,
        values: vec![None; p.statics.len()],
        constants: HashMap::new(),
        now: 0,
        changed: false,
        fails: false,
        steps: STEPS,
        depth: 0,
        failed: Vec::new(),
    };
    let mut touches: Option<Touches> = None;
    let mut out = Vec::new();
    for (i, s) in p.statics.iter().enumerate().take(last + 1) {
        (w.now, w.changed, w.fails, w.depth) = (i + 1, false, false, 0);
        let mut frame = Frame { locals: Vec::new(), this: Value::Null };
        let value = match &s.init {
            None => Ok(first(&s.ty)),
            Some(init) => w.expr(init, &mut frame),
        };
        match value {
            Ok(value) => {
                if wanted(s)
                    && !w.changed
                    && let Some(kind) = written(&value, &s.ty)
                {
                    out.push((i, kind));
                }
                w.values[i] = Some(value);
            }
            Err(Unknown) => {
                if w.fails {
                    w.failed.push(i);
                }
                let Some(init) = &s.init else { continue };
                let body = [Stmt { line: init.line, kind: StmtKind::Expr(init.clone()) }];
                let touches = touches.get_or_insert_with(|| Touches::find(p));
                if touches.alters(p, &body) {
                    w.constants.values().for_each(forget);
                    for (of, value) in p.statics.iter().zip(&mut w.values) {
                        if value.is_some() && touches.touched(p, &body, &(of.class.clone(), of.name.clone()))
                        {
                            forget(&value.take().expect("it is there"));
                        }
                    }
                }
            }
        }
    }
    (out, w)
}

/// Marks what the value leads to as something that is not known any more.
fn forget(value: &Value) {
    match value {
        Value::List(l) if !l.stale.replace(true) => l.of.borrow().iter().for_each(forget),
        Value::Table(t) if !t.stale.replace(true) => {
            t.of.borrow().entries.iter().for_each(|(_, v)| forget(v))
        }
        Value::Object(o) if !o.stale.replace(true) => o.of.borrow().fields.values().for_each(forget),
        Value::Builder(b) => b.stale.set(true),
        Value::Function(f) => {
            f.locals.iter().for_each(|(_, v)| forget(v));
            forget(&f.this);
        }
        _ => {}
    }
}

/// How the value is written out.
fn written(value: &Value, ty: &Type) -> Option<ExprKind> {
    Some(match value {
        Value::Bool(b) => ExprKind::Bool(*b),
        Value::Char(c) if *ty == Type::Char => ExprKind::Char(*c),
        Value::Int(n) if ty.is_int() => ExprKind::Int(*n),
        Value::Float(x) if ty.is_float() && x.is_finite() => ExprKind::Float(format!("{x:?}")),
        Value::Text(t) if t.len() <= LONG => ExprKind::Str(t.to_string()),
        _ => return None,
    })
}

/// What a place of the type holds before it is given something.
fn first(ty: &Type) -> Value {
    match ty {
        Type::Bool => Value::Bool(false),
        Type::Char => Value::Char(0),
        t if t.is_int() => Value::Int(0),
        t if t.is_float() => Value::Float(0.0),
        _ => Value::Null,
    }
}

impl Value {
    fn int(&self) -> Known<i64> {
        match self {
            Value::Int(n) => Ok(*n),
            Value::Char(c) => Ok(i64::from(*c)),
            _ => Err(Unknown),
        }
    }

    fn float(&self) -> Known<f64> {
        match self {
            Value::Float(x) => Ok(*x),
            _ => self.int().map(|n| n as f64),
        }
    }

    fn bool(&self) -> Known<bool> {
        if let Value::Bool(b) = self { Ok(*b) } else { Err(Unknown) }
    }

    fn text(&self) -> Known<Rc<str>> {
        if let Value::Text(t) = self { Ok(t.clone()) } else { Err(Unknown) }
    }

    fn key(&self) -> Known<Key> {
        Ok(match self {
            Value::Bool(b) => Key::Bool(*b),
            Value::Int(n) => Key::Int(*n),
            Value::Char(c) => Key::Char(*c),
            Value::Text(t) => Key::Text(t.clone()),
            Value::Constant(c, n) => Key::Constant(c.clone(), n.clone()),
            _ => return Err(Unknown),
        })
    }

    /// Whether the two are equal, where that does not depend on code of the program.
    fn equal(&self, other: &Value) -> Known<bool> {
        match (self, other) {
            (Value::Null, Value::Null) => Ok(true),
            (Value::Null, _) | (_, Value::Null) => Ok(false),
            (Value::Float(a), Value::Float(b)) => Ok(a == b),
            (a, b) => Ok(a.key()? == b.key()?),
        }
    }

    /// The text of it, where every language writes it the same.
    fn shown(&self) -> Known<String> {
        Ok(match self {
            Value::Bool(b) => b.to_string(),
            Value::Int(n) => n.to_string(),
            Value::Char(c) => char::from_u32(*c).ok_or(Unknown)?.to_string(),
            Value::Text(t) => t.to_string(),
            _ => return Err(Unknown),
        })
    }
}

impl Key {
    fn value(&self) -> Value {
        match self {
            Key::Bool(b) => Value::Bool(*b),
            Key::Int(n) => Value::Int(*n),
            Key::Char(c) => Value::Char(*c),
            Key::Text(t) => Value::Text(t.clone()),
            Key::Constant(c, n) => Value::Constant(c.clone(), n.clone()),
        }
    }
}

impl Table {
    fn new(ordered: bool) -> Table {
        Table { ordered, places: HashMap::new(), entries: Vec::new() }
    }

    fn get(&self, key: &Key) -> Option<&Value> {
        self.places.get(key).map(|i| &self.entries[*i].1)
    }

    /// Puts the value there, and gives the one that was there.
    fn put(&mut self, key: Key, value: Value) -> Option<Value> {
        if let Some(i) = self.places.get(&key) {
            return Some(std::mem::replace(&mut self.entries[*i].1, value));
        }
        self.places.insert(key.clone(), self.entries.len());
        self.entries.push((key, value));
        None
    }
}

/// The number as one of the type.
fn fitted(n: i64, ty: &Type) -> i64 {
    match ty {
        Type::I8 => i64::from(n as i8),
        Type::U8 => i64::from(n as u8),
        Type::I16 => i64::from(n as i16),
        Type::I32 => i64::from(n as i32),
        Type::Char => i64::from(n as u16),
        _ => n,
    }
}

impl<'p> Work<'p> {
    fn step(&mut self) -> Known<()> {
        self.steps = self.steps.checked_sub(1).ok_or(Unknown)?;
        Ok(())
    }

    fn place(&self, class: &str, name: &str) -> Known<usize> {
        self.places.get(class).and_then(|of| of.get(name)).copied().ok_or(Unknown)
    }

    fn shared<T>(&self, of: T) -> Rc<Shared<T>> {
        Rc::new(Shared { born: self.now, stale: Cell::new(false), of: RefCell::new(of) })
    }

    fn list(&self, items: Vec<Value>) -> Value {
        Value::List(self.shared(items))
    }

    fn read<'s, T>(&self, of: &'s Rc<Shared<T>>) -> Known<std::cell::Ref<'s, T>> {
        if of.stale.get() { Err(Unknown) } else { Ok(of.of.borrow()) }
    }

    fn change<'s, T>(&mut self, of: &'s Rc<Shared<T>>) -> Known<std::cell::RefMut<'s, T>> {
        if of.stale.get() {
            return Err(Unknown);
        }
        self.changed |= of.born != self.now;
        Ok(of.of.borrow_mut())
    }

    fn call(&mut self, key: &MethodKey, this: Value, args: Vec<Value>) -> Known<Value> {
        let m = self.p.methods.get(key).ok_or(Unknown)?;
        let body = m.body.as_deref().ok_or(Unknown)?;
        if self.depth >= DEPTH || m.params.len() != args.len() {
            return Err(Unknown);
        }
        self.depth += 1;
        let locals = m.params.iter().map(|q| q.name.clone()).zip(args).collect();
        let end = self.stmts(body, &mut Frame { locals, this });
        self.depth -= 1;
        match end? {
            End::Return(value) => Ok(value),
            _ => Ok(Value::Null),
        }
    }

    /// Runs a function that is a value.
    fn run(&mut self, f: &Value, args: Vec<Value>) -> Known<Value> {
        let Value::Function(f) = f else { return Err(Unknown) };
        if self.depth >= DEPTH || f.params.len() != args.len() {
            return Err(Unknown);
        }
        self.depth += 1;
        let mut locals = f.locals.clone();
        locals.extend(f.params.iter().map(|q| q.name.clone()).zip(args));
        let end = self.stmts(&f.body, &mut Frame { locals, this: f.this.clone() });
        self.depth -= 1;
        match end? {
            End::Return(value) => Ok(value),
            _ => Ok(Value::Null),
        }
    }

    fn make(&mut self, class: &str, ctor: &str, args: Vec<Value>) -> Known<Value> {
        let p = self.p;
        let mut fields = HashMap::new();
        for of in p.classes.iter().filter(|(c, _)| p.extends(class, c)).map(|(_, c)| c) {
            for f in of.fields.iter().filter(|f| !f.is_static) {
                fields.insert(f.name.clone(), first(&f.ty));
            }
        }
        let this = Value::Object(self.shared(Object { class: class.to_string(), fields }));
        self.call(&(class.to_string(), ctor.to_string()), this.clone(), args)?;
        Ok(this)
    }

    /// The object that a constant of an enum is.
    fn constant(&mut self, class: &Rc<str>, name: &Rc<str>) -> Known<Value> {
        let key = (class.clone(), name.clone());
        if let Some(known) = self.constants.get(&key) {
            return Ok(known.clone());
        }
        let p = self.p;
        let of = p.classes.get(&**class).ok_or(Unknown)?;
        let c = of.constants.iter().find(|c| *c.name == **name).ok_or(Unknown)?;
        let mut frame = Frame { locals: Vec::new(), this: Value::Null };
        let args = c.args.iter().map(|a| self.expr(a, &mut frame)).collect::<Known<Vec<_>>>()?;
        let made = self.make(c.class.as_deref().unwrap_or(class), &c.ctor, args)?;
        self.constants.insert(key, made.clone());
        Ok(made)
    }

    fn stmts(&mut self, body: &[Stmt], f: &mut Frame) -> Known<End> {
        let depth = f.locals.len();
        for s in body {
            match self.stmt(s, f)? {
                End::Next => {}
                end => {
                    f.locals.truncate(depth);
                    return Ok(end);
                }
            }
        }
        f.locals.truncate(depth);
        Ok(End::Next)
    }

    /// Runs the body of a loop: whether the loop goes on, or how it ends.
    fn round(&mut self, body: &[Stmt], label: Option<&String>, f: &mut Frame) -> Known<Option<End>> {
        let mine = |l: &Option<String>| l.is_none() || l.as_ref() == label;
        Ok(match self.stmts(body, f)? {
            End::Next => None,
            End::Continue(l) if mine(&l) => None,
            End::Break(l) if mine(&l) => Some(End::Next),
            end => Some(end),
        })
    }

    fn stmt(&mut self, s: &Stmt, f: &mut Frame) -> Known<End> {
        self.step()?;
        match &s.kind {
            StmtKind::Let { name, ty, init } => {
                let value = init.as_ref().map_or(Ok(first(ty)), |e| self.expr(e, f))?;
                f.locals.push((name.clone(), value));
            }
            StmtKind::Expr(e) => _ = self.expr(e, f)?,
            StmtKind::If { c, t, e } => {
                let way = if self.expr(c, f)?.bool()? { t } else { e };
                return self.stmts(way, f);
            }
            StmtKind::Loop { label, cond, update, body, after } => {
                let mut first = *after;
                loop {
                    self.step()?;
                    let goes_on = match cond {
                        Some(c) if !std::mem::take(&mut first) => self.expr(c, f)?.bool()?,
                        _ => true,
                    };
                    if !goes_on {
                        break;
                    }
                    if let Some(end) = self.round(body, label.as_ref(), f)? {
                        return Ok(end);
                    }
                    self.stmts(update, f)?;
                }
            }
            StmtKind::Each { label, name, over, body, .. } => {
                let over = self.expr(over, f)?;
                for item in self.items(&over)? {
                    self.step()?;
                    f.locals.push((name.clone(), item));
                    let end = self.round(body, label.as_ref(), f)?;
                    f.locals.pop();
                    if let Some(end) = end {
                        return Ok(end);
                    }
                }
            }
            StmtKind::Return(e) => {
                return Ok(End::Return(e.as_ref().map_or(Ok(Value::Null), |e| self.expr(e, f))?));
            }
            StmtKind::Yield(e) => return Ok(End::Yield(self.expr(e, f)?)),
            StmtKind::Break(l) => return Ok(End::Break(l.clone())),
            StmtKind::Continue(l) => return Ok(End::Continue(l.clone())),
            StmtKind::Block(body) => return self.stmts(body, f),
            StmtKind::Labeled { label, body } => {
                return Ok(match self.stmts(body, f)? {
                    End::Break(Some(l)) if l == *label => End::Next,
                    end => end,
                });
            }
            StmtKind::Construct { on: Type::Class(class, _), ctor, args } => {
                let args = args.iter().map(|a| self.expr(a, f)).collect::<Known<Vec<_>>>()?;
                self.call(&(class.clone(), ctor.clone()), f.this.clone(), args)?;
            }
            StmtKind::Fields => {}
            StmtKind::Throw(_) => {
                self.fails = true;
                return Err(Unknown);
            }
            StmtKind::Construct { .. } | StmtKind::Try { .. } => return Err(Unknown),
        }
        Ok(End::Next)
    }

    fn items(&self, of: &Value) -> Known<Vec<Value>> {
        match of {
            Value::List(l) => Ok(self.read(l)?.clone()),
            Value::Table(t) => {
                let t = self.read(t)?;
                if t.ordered || t.entries.len() < 2 {
                    Ok(t.entries.iter().map(|(k, _)| k.value()).collect())
                } else {
                    Err(Unknown)
                }
            }
            _ => Err(Unknown),
        }
    }

    fn assign(&mut self, target: &Expr, value: Value, f: &mut Frame) -> Known<()> {
        match &target.kind {
            ExprKind::Local(n) => {
                let place = f.locals.iter_mut().rev().find(|(l, _)| l == n).ok_or(Unknown)?;
                place.1 = value;
            }
            ExprKind::Static { class, name } => {
                let known = self.place(class, name)?;
                if self.values[known].is_none() {
                    return Err(Unknown);
                }
                self.values[known] = Some(value);
                self.changed = true;
            }
            ExprKind::Field { obj, name, .. } => {
                let Value::Object(o) = self.expr(obj, f)? else { return Err(Unknown) };
                self.change(&o)?.fields.insert(name.clone(), value);
            }
            ExprKind::Index { array, index } => {
                let Value::List(l) = self.expr(array, f)? else { return Err(Unknown) };
                let i = self.expr(index, f)?.int()?;
                *self.change(&l)?.get_mut(i as usize).ok_or(Unknown)? = value;
            }
            _ => return Err(Unknown),
        }
        Ok(())
    }

    fn expr(&mut self, e: &Expr, f: &mut Frame) -> Known<Value> {
        self.step()?;
        Ok(match &e.kind {
            ExprKind::Null => Value::Null,
            ExprKind::Bool(b) => Value::Bool(*b),
            ExprKind::Int(n) => Value::Int(*n),
            ExprKind::Float(x) => Value::Float(x.parse().map_err(|_| Unknown)?),
            ExprKind::Char(c) => Value::Char(*c),
            ExprKind::Str(t) => Value::Text(t.as_str().into()),
            ExprKind::Local(n) => f.locals.iter().rev().find(|(l, _)| l == n).ok_or(Unknown)?.1.clone(),
            ExprKind::This => f.this.clone(),
            ExprKind::Static { class, name } => {
                let known = self.place(class, name)?;
                self.values[known].clone().ok_or(Unknown)?
            }
            ExprKind::Enum { class, name } => Value::Constant(class.as_str().into(), name.as_str().into()),
            ExprKind::Field { obj, name, .. } => {
                let object = match self.expr(obj, f)? {
                    Value::Object(o) => o,
                    Value::Constant(class, constant) => match self.constant(&class, &constant)? {
                        Value::Object(o) => o,
                        _ => return Err(Unknown),
                    },
                    _ => return Err(Unknown),
                };
                self.read(&object)?.fields.get(name).ok_or(Unknown)?.clone()
            }
            ExprKind::Index { array, index } => {
                let Value::List(l) = self.expr(array, f)? else { return Err(Unknown) };
                let i = self.expr(index, f)?.int()?;
                self.read(&l)?.get(i as usize).ok_or(Unknown)?.clone()
            }
            ExprKind::Assign { target, value } => {
                let value = self.expr(value, f)?;
                self.assign(target, value.clone(), f)?;
                value
            }
            ExprKind::Update { target, op, value, at, post } => {
                // The place is worked out once: what finds it may do nothing else.
                if takes_calls(target) {
                    return Err(Unknown);
                }
                let before = self.expr(target, f)?;
                let by = self.expr(value, f)?;
                let after = self.binary(*op, &before, &by, at)?;
                let after = cast(&after, &target.ty)?;
                self.assign(target, after.clone(), f)?;
                if *post { before } else { after }
            }
            ExprKind::Unary { op, e: of } => {
                let value = self.expr(of, f)?;
                match (op, &value) {
                    (UnOp::Not, Value::Bool(b)) => Value::Bool(!b),
                    (UnOp::Neg, Value::Float(x)) => Value::Float(-x),
                    (UnOp::Neg, _) => self.whole(value.int()?.checked_neg(), &e.ty)?,
                    (UnOp::BitNot, _) => Value::Int(fitted(!value.int()?, &e.ty)),
                    _ => return Err(Unknown),
                }
            }
            ExprKind::Binary { op, l, r } => {
                let (l, r) = (self.expr(l, f)?, self.expr(r, f)?);
                self.binary(*op, &l, &r, &e.ty)?
            }
            ExprKind::Logic { and, l, r } => {
                let l = self.expr(l, f)?.bool()?;
                if l == *and { self.expr(r, f)? } else { Value::Bool(l) }
            }
            ExprKind::Cond { c, t, e } => {
                let way = if self.expr(c, f)?.bool()? { t } else { e };
                self.expr(way, f)?
            }
            ExprKind::Cast(of) => {
                let value = self.expr(of, f)?;
                cast(&value, &e.ty)?
            }
            ExprKind::Call { class, method, recv, args, direct, .. } => {
                let this = recv.as_ref().map_or(Ok(Value::Null), |r| self.expr(r, f))?;
                let args = args.iter().map(|a| self.expr(a, f)).collect::<Known<Vec<_>>>()?;
                let (this, of) = match this {
                    Value::Null if recv.is_some() => return Err(Unknown),
                    Value::Null => (Value::Null, class.clone()),
                    Value::Constant(c, n) => {
                        let object = self.constant(&c, &n)?;
                        let of = if let Value::Object(o) = &object {
                            self.read(o)?.class.clone()
                        } else {
                            c.to_string()
                        };
                        (Value::Constant(c, n), of)
                    }
                    Value::Object(o) => {
                        let of = self.read(&o)?.class.clone();
                        (Value::Object(o), of)
                    }
                    _ => return Err(Unknown),
                };
                let of = if *direct { class.clone() } else { of };
                let of = self.p.implementation(&of, method).ok_or(Unknown)?;
                self.call(&(of, method.clone()), this, args)?
            }
            ExprKind::New { ctor, args } => {
                let args = args.iter().map(|a| self.expr(a, f)).collect::<Known<Vec<_>>>()?;
                let Type::Class(class, _) = &e.ty else { return Err(Unknown) };
                self.make(class, ctor, args)?
            }
            ExprKind::Lambda { params, body, .. } => Value::Function(Rc::new(Function {
                params: params.clone(),
                body: body.clone(),
                locals: f.locals.clone(),
                this: f.this.clone(),
            })),
            ExprKind::Concat(parts) => {
                let mut text = String::new();
                for part in parts {
                    text.push_str(&self.expr(part, f)?.shown()?);
                }
                Value::Text(text.into())
            }
            ExprKind::Match { subject, arms } => self.choose(subject, arms, f)?,
            ExprKind::Items(items) => {
                let items = items.iter().map(|a| self.expr(a, f)).collect::<Known<Vec<_>>>()?;
                self.list(items)
            }
            ExprKind::NewArray(sizes) => {
                let [size] = &sizes[..] else { return Err(Unknown) };
                let n = usize::try_from(self.expr(size, f)?.int()?).map_err(|_| Unknown)?;
                self.steps = self.steps.checked_sub(n).ok_or(Unknown)?;
                let Type::Array(of) = &e.ty else { return Err(Unknown) };
                self.list(vec![first(of); n])
            }
            ExprKind::Op(name, args) => {
                let values = args.iter().map(|a| self.expr(a, f)).collect::<Known<Vec<_>>>()?;
                self.operation(name, &values, e)?
            }
            _ => return Err(Unknown),
        })
    }

    fn choose(&mut self, subject: &Expr, arms: &[Arm], f: &mut Frame) -> Known<Value> {
        let value = self.expr(subject, f)?;
        let depth = f.locals.len();
        for arm in arms {
            let mut fits = false;
            for pat in &arm.pats {
                fits |= match pat {
                    Pat::Default => true,
                    Pat::Null => matches!(value, Value::Null),
                    Pat::Const(c) => {
                        let c = self.expr(c, f)?;
                        value.equal(&c)?
                    }
                    _ => return Err(Unknown),
                };
            }
            let fits = fits && arm.guard.as_ref().map_or(Ok(true), |g| self.expr(g, f)?.bool())?;
            if fits {
                let end = self.stmts(&arm.body, f)?;
                f.locals.truncate(depth);
                return match end {
                    End::Yield(v) => Ok(v),
                    End::Next => Ok(Value::Null),
                    // The statement around it would have to know.
                    _ => Err(Unknown),
                };
            }
        }
        Err(Unknown)
    }

    /// The number, where it is one of the type, or becomes one as the program's arithmetic does.
    fn whole(&self, n: Option<i64>, ty: &Type) -> Known<Value> {
        let n = n.ok_or(Unknown)?;
        let fits = fitted(n, ty);
        if fits != n && self.p.traps { Err(Unknown) } else { Ok(Value::Int(fits)) }
    }

    fn binary(&mut self, op: BinOp, l: &Value, r: &Value, ty: &Type) -> Known<Value> {
        if matches!(op, BinOp::Eq | BinOp::Ne) {
            let same = match (l, r) {
                (Value::Object(a), Value::Object(b)) => Rc::ptr_eq(a, b),
                (Value::List(a), Value::List(b)) => Rc::ptr_eq(a, b),
                // Whether two equal texts are one, nobody says.
                (Value::Text(_), Value::Text(_)) => return Err(Unknown),
                (Value::Float(_), _) | (_, Value::Float(_)) => l.float()? == r.float()?,
                (Value::Int(_) | Value::Char(_), Value::Int(_) | Value::Char(_)) => l.int()? == r.int()?,
                _ => l.equal(r)?,
            };
            return Ok(Value::Bool(same == (op == BinOp::Eq)));
        }
        if let (Value::Bool(a), Value::Bool(b)) = (l, r) {
            return Ok(Value::Bool(match op {
                BinOp::And => a & b,
                BinOp::Or => a | b,
                BinOp::Xor => a ^ b,
                _ => return Err(Unknown),
            }));
        }
        if matches!(l, Value::Float(_)) || matches!(r, Value::Float(_)) {
            let (a, b) = (l.float()?, r.float()?);
            let x = match op {
                BinOp::Add => a + b,
                BinOp::Sub => a - b,
                BinOp::Mul => a * b,
                BinOp::Div => a / b,
                BinOp::Rem => a % b,
                BinOp::Lt => return Ok(Value::Bool(a < b)),
                BinOp::Le => return Ok(Value::Bool(a <= b)),
                BinOp::Gt => return Ok(Value::Bool(a > b)),
                BinOp::Ge => return Ok(Value::Bool(a >= b)),
                _ => return Err(Unknown),
            };
            return Ok(Value::Float(if *ty == Type::F32 { f64::from(x as f32) } else { x }));
        }
        let (a, b) = (l.int()?, r.int()?);
        if let Some(is) = op.of(a, b) {
            return Ok(Value::Bool(is));
        }
        let long = matches!(ty, Type::I64 | Type::Size);
        let by = if long { b & 63 } else { b & 31 } as u32;
        self.fails |= matches!(op, BinOp::Div | BinOp::Rem) && b == 0;
        let n = match op {
            BinOp::Add => a.checked_add(b),
            BinOp::Sub => a.checked_sub(b),
            BinOp::Mul => a.checked_mul(b),
            BinOp::Div => a.checked_div(b),
            BinOp::Rem => a.checked_rem(b),
            BinOp::And => Some(a & b),
            BinOp::Or => Some(a | b),
            BinOp::Xor => Some(a ^ b),
            BinOp::Shl if !self.p.traps => Some(a << by),
            BinOp::Shr if !self.p.traps => Some(a >> by),
            BinOp::UShr if long => Some((a as u64 >> by) as i64),
            BinOp::UShr => Some(i64::from(a as u32 >> by)),
            _ => None,
        };
        self.whole(n, ty)
    }

    fn operation(&mut self, name: &str, args: &[Value], e: &Expr) -> Known<Value> {
        let text = |t: String| Ok(Value::Text(t.into()));
        Ok(match (name, args) {
            ("needed" | "non_null" | "same_value", [v]) => match v {
                Value::Null if name != "same_value" => return Err(Unknown),
                v => v.clone(),
            },
            ("is_null", [v]) => Value::Bool(matches!(v, Value::Null)),
            ("equals", [a, b]) => Value::Bool(a.equal(b)?),
            ("text", [v]) => return text(v.shown()?),
            // Lists and arrays.
            ("list.new" | "array.empty", []) => self.list(Vec::new()),
            ("list.of" | "array.to_list" | "list.with", [Value::List(l)])
                if matches!(e.ty, Type::List(_)) =>
            {
                let items = self.read(l)?.clone();
                self.list(items)
            }
            ("list.of", _) => self.list(args.to_vec()),
            ("list.copy" | "list.frozen_copy" | "array.clone", [of]) => {
                let items = self.items(of)?;
                self.list(items)
            }
            ("array.len" | "len", [Value::List(l)]) => Value::Int(self.read(l)?.len() as i64),
            ("len", [Value::Table(t)]) => Value::Int(self.read(t)?.entries.len() as i64),
            ("is_empty", [Value::List(l)]) => Value::Bool(self.read(l)?.is_empty()),
            ("is_empty", [Value::Table(t)]) => Value::Bool(self.read(t)?.entries.is_empty()),
            ("list.get", [Value::List(l), i]) => self.read(l)?.get(i.int()? as usize).ok_or(Unknown)?.clone(),
            ("list.push", [Value::List(l), v]) => {
                self.change(l)?.push(v.clone());
                Value::Bool(true)
            }
            ("list.contains" | "has", [Value::List(l), v]) => {
                let l = self.read(l)?;
                let found = l.iter().map(|x| x.equal(v)).collect::<Known<Vec<_>>>()?;
                Value::Bool(found.contains(&true))
            }
            ("list.index_of", [Value::List(l), v]) => {
                let l = self.read(l)?;
                let found = l.iter().map(|x| x.equal(v)).collect::<Known<Vec<_>>>()?;
                Value::Int(found.iter().position(|x| *x).map_or(-1, |i| i as i64))
            }
            // Maps and sets.
            ("map.new_hash" | "map.new_linked" | "set.new_hash" | "set.new_linked", []) => {
                Value::Table(self.shared(Table::new(name.ends_with("linked"))))
            }
            ("map.of", _) if args.len().is_multiple_of(2) => {
                let mut table = Table::new(false);
                for pair in args.chunks(2) {
                    table.put(pair[0].key()?, pair[1].clone());
                }
                Value::Table(self.shared(table))
            }
            ("set.of", _) => {
                let mut table = Table::new(false);
                for v in args {
                    table.put(v.key()?, Value::Null);
                }
                Value::Table(self.shared(table))
            }
            ("map.put", [Value::Table(t), k, v]) => {
                let k = k.key()?;
                self.change(t)?.put(k, v.clone()).unwrap_or(Value::Null)
            }
            ("map.put_if_absent", [Value::Table(t), k, v]) => {
                let k = k.key()?;
                match self.read(t)?.get(&k) {
                    Some(known) if !matches!(known, Value::Null) => return Ok(known.clone()),
                    _ => {}
                }
                self.change(t)?.put(k, v.clone());
                Value::Null
            }
            ("map.get", [Value::Table(t), k]) => self.read(t)?.get(&k.key()?).cloned().unwrap_or(Value::Null),
            ("map.get_or", [Value::Table(t), k, v]) => self.read(t)?.get(&k.key()?).unwrap_or(v).clone(),
            ("map.has" | "set.contains" | "has", [Value::Table(t), k]) => {
                Value::Bool(self.read(t)?.get(&k.key()?).is_some())
            }
            ("set.add", [Value::Table(t), v]) => {
                let v = v.key()?;
                Value::Bool(self.change(t)?.put(v, Value::Null).is_none())
            }
            // Texts, as far as each letter is one of any language's.
            ("str.len", [v]) => Value::Int(plain(v)?.len() as i64),
            ("str.is_empty" | "is_empty", [v]) => Value::Bool(v.text()?.is_empty()),
            ("str.char_at", [v, i]) => {
                let c = *plain(v)?.as_bytes().get(i.int()? as usize).ok_or(Unknown)?;
                Value::Char(u32::from(c))
            }
            ("str.lower", [v]) => return text(plain(v)?.to_ascii_lowercase()),
            ("str.upper", [v]) => return text(plain(v)?.to_ascii_uppercase()),
            ("str.trim", [v]) => return text(plain(v)?.trim().to_string()),
            ("str.starts_with", [v, w]) => Value::Bool(v.text()?.starts_with(&*w.text()?)),
            ("str.ends_with", [v, w]) => Value::Bool(v.text()?.ends_with(&*w.text()?)),
            ("str.contains", [v, w]) => Value::Bool(v.text()?.contains(&*w.text()?)),
            ("str.index_of", [v, w]) => Value::Int(plain(v)?.find(&w.shown()?).map_or(-1, |i| i as i64)),
            ("str.sub", [v, from]) => {
                return text(plain(v)?.get(from.int()? as usize..).ok_or(Unknown)?.to_string());
            }
            ("str.sub", [v, from, to]) => {
                let range = from.int()? as usize..to.int()? as usize;
                return text(plain(v)?.get(range).ok_or(Unknown)?.to_string());
            }
            ("str.repeat", [v, n]) => {
                let n = usize::try_from(n.int()?).ok().filter(|n| *n <= LONG).ok_or(Unknown)?;
                return text(v.text()?.repeat(n));
            }
            ("sb.from", [v]) => Value::Builder(self.shared(v.text()?.to_string())),
            ("sb.new", []) => Value::Builder(self.shared(String::new())),
            ("sb.push", [Value::Builder(b), v]) => {
                let more = v.shown()?;
                self.change(b)?.push_str(&more);
                args[0].clone()
            }
            ("sb.text", [Value::Builder(b)]) => return text(self.read(b)?.clone()),
            // Numbers.
            ("int.parse", [v]) => {
                let n: i64 = v.text()?.parse().map_err(|_| Unknown)?;
                self.whole(Some(n).filter(|n| fitted(*n, &e.ty) == *n), &e.ty)?
            }
            ("math.min" | "math.max", [Value::Int(a), Value::Int(b)]) => {
                Value::Int(if name == "math.min" { *a.min(b) } else { *a.max(b) })
            }
            ("math.abs", [Value::Int(n)]) => self.whole(n.checked_abs(), &e.ty)?,
            ("math.sqrt", [Value::Float(x)]) => Value::Float(x.sqrt()),
            ("math.floor", [Value::Float(x)]) => Value::Float(x.floor()),
            ("math.ceil", [Value::Float(x)]) => Value::Float(x.ceil()),
            ("enum.values", []) => {
                let Type::Array(of) = &e.ty else { return Err(Unknown) };
                let Type::Class(class, _) = &**of else { return Err(Unknown) };
                let of = self.p.classes.get(class).ok_or(Unknown)?;
                let constant = |c: &Constant| Value::Constant(class.as_str().into(), c.name.as_str().into());
                self.list(of.constants.iter().map(constant).collect())
            }
            ("enum.name", [Value::Constant(_, n)]) => Value::Text(n.clone()),
            ("enum.ordinal", [Value::Constant(c, n)]) => {
                let of = self.p.classes.get(&**c).ok_or(Unknown)?;
                Value::Int(of.constants.iter().position(|k| *k.name == **n).ok_or(Unknown)? as i64)
            }
            ("call", [f, rest @ ..]) => {
                let f = f.clone();
                self.run(&f, rest.to_vec())?
            }
            _ => return Err(Unknown),
        })
    }
}

/// The text, if each of its letters is one byte.
fn plain(v: &Value) -> Known<Rc<str>> {
    v.text().and_then(|t| if t.is_ascii() { Ok(t) } else { Err(Unknown) })
}

/// Whether finding the place does more than looking.
fn takes_calls(e: &Expr) -> bool {
    let mut takes = false;
    let mut see = |e: &Expr| {
        takes |= matches!(
            e.kind,
            ExprKind::Call { .. }
                | ExprKind::New { .. }
                | ExprKind::Op(..)
                | ExprKind::Assign { .. }
                | ExprKind::Update { .. }
        );
    };
    walk_expr(e, &mut see, &mut |_| {});
    takes
}

/// The value as one of the type.
fn cast(value: &Value, ty: &Type) -> Known<Value> {
    let to = if let Type::Boxed(t) = ty { t } else { ty };
    Ok(match value {
        Value::Float(x) if to.is_float() => {
            Value::Float(if *to == Type::F32 { f64::from(*x as f32) } else { *x })
        }
        Value::Float(x) => match to {
            Type::I64 => Value::Int(*x as i64),
            Type::I32 => Value::Int(i64::from(*x as i32)),
            _ => return Err(Unknown),
        },
        Value::Int(_) | Value::Char(_) => {
            let n = value.int()?;
            match to {
                Type::F64 => Value::Float(n as f64),
                Type::F32 => Value::Float(f64::from(n as f32)),
                Type::Char => Value::Char(fitted(n, to) as u32),
                t if t.is_int() => Value::Int(fitted(n, t)),
                Type::Any => value.clone(),
                _ => return Err(Unknown),
            }
        }
        // Whether an object is one of the class, nothing asks here.
        Value::Object(_) | Value::Constant(..) if matches!(to, Type::Class(..)) => value.clone(),
        Value::Null | Value::Bool(_) | Value::Text(_) => value.clone(),
        _ if ty == to && !matches!(to, Type::Class(..) | Type::Any) => value.clone(),
        _ => return Err(Unknown),
    })
}
