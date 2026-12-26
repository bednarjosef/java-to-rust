//! Texts that an object is given after it was made: `view.name = name;` somewhere behind `new View()`.
//! If nothing ever asks whether there is one, no text at first is as good as none, and the field needs
//! no `Option`.

use crate::dissolve::{Numbers, takes_fields};
use crate::ir::*;
use crate::specialize::{Closed, MethodKey};
use crate::there::targets;
use hashbrown::{HashMap, HashSet};

type FieldKey = (String, String);

/// Gives such fields an empty text at first.
pub fn begin_empty(p: &mut Closed) {
    let mut fields = given_later(p);
    if !fields.is_empty() {
        let flows = Flows::of(p);
        let asked = flows.asked();
        let missing = flows.missing();
        fields.retain(|k| {
            let place = Place::Field(k.0.clone(), k.1.clone());
            !asked.contains(&place) && !missing.contains(&place)
        });
    }
    if fields.is_empty() {
        return;
    }
    let mut numbers = Numbers::take(p);
    let params: HashMap<MethodKey, Vec<String>> =
        whole(p).map(|(k, m)| (k.clone(), m.params.iter().map(|q| q.name.clone()).collect())).collect();
    let mut empty =
        |ty: &Type, line| Expr { id: numbers.id(), ty: ty.clone(), line, kind: ExprKind::Str(String::new()) };
    for (k, m) in &mut p.methods {
        let body = m.body.get_or_insert_default();
        rewrite_stmts(body, &mut |e| {
            let ExprKind::New { ctor, args } = &mut e.kind else { return };
            let Type::Class(c, _) = &e.ty else { return };
            let Some(names) = params.get(&(c.clone(), ctor.clone())) else { return };
            for (name, a) in names.iter().zip(args) {
                if matches!(a.kind, ExprKind::Null) && fields.contains(&(c.clone(), name.clone())) {
                    *a = empty(&Type::Str, a.line);
                }
            }
        });
        if m.kind != MethodKind::Ctor || takes_fields(&k.1) {
            continue;
        }
        let own =
            |s: &Stmt| matches!(&s.kind, StmtKind::Construct { on: Type::Class(c, _), .. } if *c == k.0);
        if body.iter().any(own) {
            continue;
        }
        let given = crate::construct::plan(body).fields;
        let begins = |s: &&Stmt| matches!(s.kind, StmtKind::Construct { .. } | StmtKind::Fields);
        let mut at = body.iter().rposition(|s| begins(&s)).map_or(0, |i| i + 1);
        let class = &p.classes[&k.0];
        for f in class.fields.iter().filter(|f| fields.contains(&(k.0.clone(), f.name.clone()))) {
            if given.contains(&f.name) {
                continue;
            }
            let value = Box::new(empty(&Type::Str, 0));
            let this = Type::Class(k.0.clone(), Vec::new());
            let obj = Box::new(Expr { kind: ExprKind::This, ..empty(&this, 0) });
            let field = ExprKind::Field { obj, class: k.0.clone(), name: f.name.clone() };
            let target = Box::new(Expr { kind: field, ..empty(&Type::Str, 0) });
            let gives = Expr { kind: ExprKind::Assign { target, value }, ..empty(&Type::Str, 0) };
            body.insert(at, Stmt { line: 0, kind: StmtKind::Expr(gives) });
            at += 1;
        }
    }
    numbers.give_back(p);
}

/// The constructors that take the values of all fields.
fn whole(p: &Closed) -> impl Iterator<Item = (&MethodKey, &Method)> {
    p.methods.iter().filter(|(k, m)| m.kind == MethodKind::Ctor && takes_fields(&k.1))
}

/// The fields for texts that can be without one at first and that the program gives a text later,
/// wherever it makes such an object, as far as can be told.
fn given_later(p: &Closed) -> HashSet<FieldKey> {
    let mut out: HashSet<FieldKey> = HashSet::new();
    for (class, c) in p.classes.iter().filter(|(_, c)| c.kind == ClassKind::Class) {
        let texts = c.fields.iter().filter(|f| f.ty == Type::Str && !f.is_static);
        out.extend(texts.map(|f| (class.clone(), f.name.clone())));
    }
    let mut given: HashSet<FieldKey> = HashSet::new();
    for m in p.methods.values() {
        let own = |obj: &Expr| m.kind == MethodKind::Ctor && matches!(obj.kind, ExprKind::This);
        let mut look = |e: &Expr| {
            if let ExprKind::Assign { target, .. } = &e.kind
                && let ExprKind::Field { obj, class, name } = &target.kind
                && !own(obj)
            {
                given.insert((class.clone(), name.clone()));
            }
        };
        walk(m.body.as_deref().unwrap_or_default(), &mut look, &mut |_| {});
    }
    out.retain(|k| given.contains(k));
    if out.is_empty() {
        return out;
    }
    let reads = read_by(p, &out);
    let params: HashMap<&MethodKey, &Vec<Param>> = whole(p).map(|(k, m)| (k, &m.params)).collect();
    // Whether the object that is made there has no text for the field.
    let without = |e: &Expr, key: &FieldKey| {
        let (ExprKind::New { ctor, args }, Type::Class(c, _)) = (&e.kind, &e.ty) else { return false };
        let given = params.get(&(c.clone(), ctor.clone())).is_some_and(|names| {
            let at = names.iter().position(|q| q.name == key.1);
            at.is_some_and(|i| !matches!(args[i].kind, ExprKind::Null))
        });
        p.extends(c, &key.0) && !given
    };
    for m in p.methods.values() {
        let body = m.body.as_deref().unwrap_or_default();
        let mut bound: Vec<(&str, &Expr)> = Vec::new();
        let mut shown: Vec<&Expr> = Vec::new();
        let is_new = |e: &&Expr| matches!(e.kind, ExprKind::New { .. });
        walk(
            body,
            &mut |e| {
                if let ExprKind::Concat(parts) | ExprKind::Op(_, parts) = &e.kind {
                    let loud = !matches!(&e.kind, ExprKind::Op(op, _) if !is_loud(op));
                    shown.extend(parts.iter().filter(is_new).filter(|_| loud));
                }
            },
            &mut |s| {
                if let StmtKind::Let { name, init: Some(e), .. } = &s.kind
                    && is_new(&e)
                {
                    bound.push((name, e));
                }
            },
        );
        for e in shown {
            out.retain(|k| !without(e, k));
        }
        for (name, e) in bound {
            out.retain(|k| !without(e, k) || !shown_first(p, body, name, k, &reads[k]));
        }
    }
    out
}

fn is_local(e: &Expr, name: &str) -> bool {
    matches!(&e.kind, ExprKind::Local(n) if n == name)
}

/// Whether the statements look at the text of the object under the name, or show the object, before they
/// give it one.
fn shown_first(p: &Closed, body: &[Stmt], name: &str, key: &FieldKey, reads: &HashSet<MethodKey>) -> bool {
    let is_text = |e: &Expr| {
        matches!(&e.kind, ExprKind::Field { obj, class, name: field }
            if is_local(obj, name) && *class == key.0 && *field == key.1)
    };
    let mut first: Option<bool> = None;
    let mut look = |e: &Expr| {
        let shown = match &e.kind {
            // `s += "more"` looks at it as well.
            ExprKind::Assign { target, value } if is_text(target) => {
                let mut looks = false;
                walk_expr(value, &mut |e| looks |= is_text(e), &mut |_| {});
                looks
            }
            ExprKind::Concat(parts) if parts.iter().any(|a| is_local(a, name)) => true,
            ExprKind::Op(op, parts) if is_loud(op) && parts.iter().any(|a| is_local(a, name)) => true,
            ExprKind::Call { recv: Some(on), .. }
                if is_local(on, name) && targets(p, e).iter().any(|k| reads.contains(k)) =>
            {
                true
            }
            _ if is_text(e) => true,
            _ => return,
        };
        first.get_or_insert(shown);
    };
    walk(body, &mut look, &mut |_| {});
    first == Some(true)
}

fn is_loud(op: &str) -> bool {
    op.starts_with("out.") || op.starts_with("err.")
}

/// The methods that read each of the fields of their own object.
fn read_by(p: &Closed, fields: &HashSet<FieldKey>) -> HashMap<FieldKey, HashSet<MethodKey>> {
    let mut out: HashMap<FieldKey, HashSet<MethodKey>> =
        fields.iter().map(|k| (k.clone(), HashSet::new())).collect();
    for (k, m) in &p.methods {
        let mut look = |e: &Expr| {
            if let ExprKind::Field { obj, class, name } = &e.kind
                && matches!(obj.kind, ExprKind::This)
                && let Some(by) = out.get_mut(&(class.clone(), name.clone()))
            {
                by.insert(k.clone());
            }
        };
        walk(m.body.as_deref().unwrap_or_default(), &mut look, &mut |_| {});
    }
    out
}

/// Where a text can be.
#[derive(Clone, PartialEq, Eq, Hash)]
enum Place {
    Field(String, String),
    Static(String, String),
    Local(MethodKey, String),
    Returned(MethodKey),
    /// In one of the containers and arrays of the program.
    Element,
}

/// What becomes of a text.
#[derive(Clone)]
enum Use {
    /// It is shown, compared with another or read through: that it is missing is no more than empty.
    Shown,
    /// It goes to these places.
    To(Vec<Place>),
    /// Something else, such as a test whether there is one.
    Asked,
}

/// Which way texts go through the program.
struct Flows<'a> {
    p: &'a Closed,
    method: MethodKey,
    yields: Vec<Use>,
    functions: usize,
    to: HashMap<Place, Vec<Place>>,
    asked: HashSet<Place>,
    missing: HashSet<Place>,
}

impl<'a> Flows<'a> {
    fn of(p: &'a Closed) -> Flows<'a> {
        let mut out = Flows {
            p,
            method: p.entry.clone(),
            yields: Vec::new(),
            functions: 0,
            to: HashMap::new(),
            asked: HashSet::new(),
            missing: HashSet::new(),
        };
        for s in &p.statics {
            let place = Place::Static(s.class.clone(), s.name.clone());
            match &s.init {
                Some(e) => out.value(e, &Use::To(vec![place])),
                None if s.ty == Type::Str => _ = out.missing.insert(place),
                None => {}
            }
        }
        for (k, m) in &p.methods {
            out.method = k.clone();
            out.stmts(m.body.as_deref().unwrap_or_default());
        }
        out
    }

    /// The places from which a text goes to where something asks for it.
    fn asked(&self) -> HashSet<Place> {
        let mut from: HashMap<&Place, Vec<&Place>> = HashMap::new();
        for (a, all) in &self.to {
            all.iter().for_each(|b| from.entry(b).or_default().push(a));
        }
        spread(&self.asked, |q| from.get(q).cloned().unwrap_or_default())
    }

    /// The places to which a text that is missing goes.
    fn missing(&self) -> HashSet<Place> {
        spread(&self.missing, |q| self.to.get(q).map_or_else(Vec::new, |to| to.iter().collect()))
    }

    fn goes(&mut self, from: Place, used: &Use) {
        match used {
            Use::Shown => {}
            Use::Asked => _ = self.asked.insert(from),
            Use::To(places) => self.to.entry(from).or_default().extend(places.iter().cloned()),
        }
    }

    fn lacks(&mut self, used: &Use) {
        if let Use::To(places) = used {
            self.missing.extend(places.iter().cloned());
        }
    }

    fn local(&self, name: &str) -> Place {
        Place::Local(self.method.clone(), name.to_string())
    }

    fn place(&self, e: &Expr) -> Option<Place> {
        Some(match &e.kind {
            ExprKind::Local(n) => self.local(n),
            ExprKind::Field { class, name, .. } => Place::Field(class.clone(), name.clone()),
            ExprKind::Static { class, name } => Place::Static(class.clone(), name.clone()),
            ExprKind::Index { .. } => Place::Element,
            _ => return None,
        })
    }

    fn arguments(&mut self, to: &[MethodKey], args: &'a [Expr]) {
        for (i, a) in args.iter().enumerate() {
            let param = |k: &MethodKey| {
                let q = self.p.methods.get(k)?.params.get(i)?;
                Some(Place::Local(k.clone(), q.name.clone()))
            };
            let places: Vec<Place> = to.iter().filter_map(param).collect();
            let used = if places.is_empty() { Use::Asked } else { Use::To(places) };
            self.value(a, &used);
        }
    }

    /// The expression, whose value is used like that.
    fn value(&mut self, e: &'a Expr, used: &Use) {
        let text = e.ty == Type::Str;
        match &e.kind {
            ExprKind::Null => self.lacks(used),
            ExprKind::Local(_)
            | ExprKind::Static { .. }
            | ExprKind::Field { .. }
            | ExprKind::Index { .. } => {
                if let Some(place) = self.place(e).filter(|_| text) {
                    self.goes(place, used);
                }
                children(e, &mut |x| self.value(x, &Use::Shown), &mut |_| {});
            }
            ExprKind::Assign { target, value } => {
                let place = self.place(target);
                children(target, &mut |x| self.value(x, &Use::Shown), &mut |_| {});
                self.value(value, &place.map_or(Use::Asked, |q| Use::To(vec![q])));
                self.value(value, used);
            }
            ExprKind::Binary { op: BinOp::Eq | BinOp::Ne, l, r } => {
                let none = [l, r].iter().any(|e| matches!(e.kind, ExprKind::Null));
                let used = if none { Use::Asked } else { Use::Shown };
                self.value(l, &used);
                self.value(r, &used);
            }
            ExprKind::Cond { c, t, e } => {
                self.value(c, &Use::Shown);
                self.value(t, used);
                self.value(e, used);
            }
            ExprKind::Cast(inner) => {
                let used = if inner.ty == Type::Str && !text { &Use::Asked } else { used };
                self.value(inner, used);
            }
            ExprKind::Is { e, .. } => self.value(e, &Use::Asked),
            ExprKind::Call { recv, args, .. } => {
                recv.iter().for_each(|r| self.value(r, &Use::Shown));
                let to = targets(self.p, e);
                self.arguments(&to, args);
                if text {
                    if to.is_empty() {
                        self.lacks(used);
                    }
                    to.into_iter().for_each(|k| self.goes(Place::Returned(k), used));
                }
            }
            ExprKind::New { ctor, args } => {
                let to = targets(self.p, e);
                match &to[..] {
                    // What a field has at first is not what it is given.
                    [k] if takes_fields(ctor) => {
                        let names = self.p.methods.get(k).map_or(&[][..], |m| &m.params);
                        for (q, a) in names.iter().zip(args) {
                            let place = Place::Field(k.0.clone(), q.name.clone());
                            if !matches!(a.kind, ExprKind::Null) {
                                self.value(a, &Use::To(vec![place]));
                            }
                        }
                    }
                    _ => self.arguments(&to, args),
                }
            }
            ExprKind::Lambda { body, .. } => {
                self.functions += 1;
                self.stmts(body);
                self.functions -= 1;
            }
            ExprKind::Match { subject, arms } => {
                let none = arms.iter().any(|a| a.pats.iter().any(|q| matches!(q, Pat::Null)));
                self.value(subject, if none { &Use::Asked } else { &Use::Shown });
                self.yields.push(used.clone());
                for a in arms {
                    a.guard.iter().for_each(|g| self.value(g, &Use::Shown));
                    self.stmts(&a.body);
                }
                self.yields.pop();
            }
            ExprKind::Op(op, args) => {
                let kept = ["list.", "deque.", "stream.", "array."].iter().any(|k| op.starts_with(k));
                let asks =
                    matches!(op.as_str(), "opt.of_nullable" | "null.map" | "non_null" | "todo" | "call");
                let each = match () {
                    () if kept => Use::To(vec![Place::Element]),
                    () if asks => Use::Asked,
                    () => Use::Shown,
                };
                args.iter().for_each(|a| self.value(a, &each));
                if text && kept {
                    self.goes(Place::Element, used);
                }
                let none = ["map.", "input.", "sys.", "null.", "opt.", "deque.p", "todo", "call"];
                if text && none.iter().any(|k| op.starts_with(k)) {
                    self.lacks(used);
                }
            }
            ExprKind::NewArray(_) => {
                if holds_texts(&e.ty) {
                    self.missing.insert(Place::Element);
                }
                children(e, &mut |x| self.value(x, &Use::Shown), &mut |_| {});
            }
            ExprKind::Items(items) => {
                items.iter().for_each(|x| self.value(x, &Use::To(vec![Place::Element])));
            }
            _ => {
                children(e, &mut |x| self.value(x, &Use::Shown), &mut |_| {});
            }
        }
    }

    fn stmts(&mut self, body: &'a [Stmt]) {
        body.iter().for_each(|s| self.stmt(s));
    }

    fn stmt(&mut self, s: &'a Stmt) {
        match &s.kind {
            StmtKind::Let { name, init: Some(e), .. } => {
                let to = Use::To(vec![self.local(name)]);
                self.value(e, &to);
            }
            StmtKind::Return(Some(e)) => {
                let returned = Use::To(vec![Place::Returned(self.method.clone())]);
                self.value(e, if self.functions == 0 { &returned } else { &Use::Asked });
            }
            StmtKind::Yield(e) => {
                let used = self.yields.last().cloned().unwrap_or(Use::Asked);
                self.value(e, &used);
            }
            StmtKind::Each { name, over, body, .. } => {
                self.value(over, &Use::Shown);
                let to = Use::To(vec![self.local(name)]);
                self.goes(Place::Element, &to);
                self.stmts(body);
            }
            StmtKind::Construct { on, ctor, args } => {
                let to: Vec<MethodKey> = match on {
                    Type::Class(c, _) => vec![(c.clone(), ctor.clone())],
                    _ => Vec::new(),
                };
                self.arguments(&to, args);
            }
            _ => {
                let mut inner: (Vec<&'a Expr>, Vec<&'a Stmt>) = Default::default();
                stmt_children(s, &mut |e| inner.0.push(e), &mut |s| inner.1.push(s));
                inner.0.into_iter().for_each(|e| self.value(e, &Use::Shown));
                inner.1.into_iter().for_each(|s| self.stmt(s));
            }
        }
    }
}

/// Whether it is an array of texts, or of such arrays.
fn holds_texts(ty: &Type) -> bool {
    matches!(ty, Type::Array(t) if **t == Type::Str || holds_texts(t))
}

fn spread<'q>(from: &'q HashSet<Place>, next: impl Fn(&Place) -> Vec<&'q Place>) -> HashSet<Place> {
    let mut out = from.clone();
    let mut work: Vec<Place> = from.iter().cloned().collect();
    while let Some(q) = work.pop() {
        for to in next(&q) {
            if out.insert(to.clone()) {
                work.push(to.clone());
            }
        }
    }
    out
}
