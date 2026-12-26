//! A text that an object keeps to go through it letter by letter, as a tokenizer does with
//! `text.charAt(pos)`, and that can have letters beyond ASCII. In a `String` the third of those can only
//! be found by going over the first two, so the object keeps a list of the letters: in place of the
//! text, or beside it where something needs the text itself as well.

use crate::dissolve::{Numbers, each_expr};
use crate::infer::Facts;
use crate::ir::*;
use crate::specialize::Closed;
use hashbrown::{HashMap, HashSet};
use std::collections::BTreeMap;

/// A field or a static, by its class and name.
type Place = (String, String);

/// What the letters of a text are kept in.
enum Kept {
    Instead,
    /// In a field of this name.
    Beside(String),
}

/// The program with such lists, or `None` where it needs none.
pub fn improve(p: &Closed, f: &Facts) -> Option<Closed> {
    if crate::simplify::caught(p, "TextIndex") {
        return None;
    }
    let mut walked = walked(p);
    walked.retain(|place| {
        let ty = f.fields.get(place).or_else(|| f.statics.get(place));
        ty.is_some_and(|t| f.wide(*t) && !f.null(*t))
            && p.classes.get(&place.0).is_none_or(|c| c.kind == ClassKind::Class)
    });
    if walked.is_empty() {
        return None;
    }
    let uses = Uses::of(p, &walked);
    let kept: BTreeMap<Place, Kept> =
        walked.into_iter().filter_map(|place| uses.kept(p, &place).map(|k| (place, k))).collect();
    if kept.is_empty() {
        return None;
    }
    let mut out = p.clone();
    let mut numbers = Numbers::take(&mut out);
    let mut letters = Letters { kept: &kept, numbers: &mut numbers };
    for m in out.methods.values_mut() {
        let Some(body) = &mut m.body else { continue };
        letters.stmts(body);
        rewrite_stmts(body, &mut |e| letters.expr(e));
    }
    for s in &mut out.statics {
        s.init.iter_mut().for_each(|e| rewrite(e, &mut |e| letters.expr(e)));
        if kept.contains_key(&(s.class.clone(), s.name.clone())) {
            s.ty = list();
            s.init = s.init.take().map(|e| letters.of(e));
        }
    }
    for e in out.classes.values_mut().flat_map(|c| &mut c.constants).flat_map(|k| &mut k.args) {
        rewrite(e, &mut |e| letters.expr(e));
    }
    numbers.give_back(&mut out);
    for ((class, name), kept) in kept {
        let Some(c) = out.classes.get_mut(&class) else { continue };
        let Some(at) = c.fields.iter().position(|f| f.name == name) else { continue };
        match kept {
            Kept::Instead => c.fields[at].ty = list(),
            Kept::Beside(name) => {
                let field = Field { name, ty: list(), init: None, ..c.fields[at].clone() };
                c.fields.insert(at + 1, field);
            }
        }
    }
    out.settle();
    Some(out)
}

fn list() -> Type {
    Type::Array(Box::new(Type::Char))
}

fn place_of(e: &Expr) -> Option<Place> {
    match &e.kind {
        ExprKind::Field { class, name, .. } | ExprKind::Static { class, name } if e.ty == Type::Str => {
            Some((class.clone(), name.clone()))
        }
        _ => None,
    }
}

/// The texts out of which a method takes a letter by a position that some object keeps, or that the
/// method is given: a loop over a text that nobody else is in the midst of does without a list.
fn walked(p: &Closed) -> HashSet<Place> {
    let mut found = HashSet::new();
    for m in p.methods.values() {
        let body = m.body.as_deref().unwrap_or_default();
        let mut in_loops: HashSet<ExprId> = HashSet::new();
        walk(body, &mut |_| {}, &mut |s| {
            if matches!(s.kind, StmtKind::Loop { .. } | StmtKind::Each { .. }) {
                walk(std::slice::from_ref(s), &mut |e| _ = in_loops.insert(e.id), &mut |_| {});
            }
        });
        walk(
            body,
            &mut |e| {
                let ExprKind::Op(op, args) = &e.kind else { return };
                if op != "str.char_at" {
                    return;
                }
                let (mut moves, mut varies) = (false, false);
                walk_expr(
                    &args[1],
                    &mut |e| match &e.kind {
                        ExprKind::Field { .. } | ExprKind::Static { .. } if e.ty != Type::Str => moves = true,
                        ExprKind::Local(_) => varies = true,
                        _ => {}
                    },
                    &mut |_| {},
                );
                if moves || varies && !in_loops.contains(&e.id) {
                    found.extend(place_of(&args[0]));
                }
            },
            &mut |_| {},
        );
    }
    found
}

/// How often each of the texts is used, and how often in a way that a list of its letters allows.
#[derive(Default)]
struct Uses {
    all: HashMap<Place, usize>,
    fitting: HashMap<Place, usize>,
    /// How often they get a value in a statement of its own, and those that others than `this` do that for.
    set: HashMap<Place, usize>,
    writes: HashMap<Place, usize>,
    foreign: HashSet<Place>,
}

/// Whether the operation can be asked of a list of letters as well.
fn fits(op: &str, args: &[Expr]) -> bool {
    match op {
        "str.char_at" | "str.len" | "str.is_empty" | "str.starts_with_from" => true,
        // Where the part begins says how long it is, too.
        "str.sub" | "str.sub_from" => crate::infer::pure(&args[1]),
        _ => false,
    }
}

impl Uses {
    fn of(p: &Closed, places: &HashSet<Place>) -> Uses {
        let mut out = Uses::default();
        let known = |e: &Expr| place_of(e).filter(|place| places.contains(place));
        each_expr(p, &mut |e| {
            if let Some(place) = known(e) {
                *out.all.entry(place).or_default() += 1;
            }
            match &e.kind {
                ExprKind::Op(op, args) if fits(op, args) => {
                    if let Some(place) = known(&args[0]) {
                        *out.fitting.entry(place).or_default() += 1;
                    }
                }
                ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } => {
                    if let Some(place) = known(target) {
                        *out.writes.entry(place).or_default() += 1;
                    }
                }
                _ => {}
            }
        });
        for m in p.methods.values() {
            let mut set = |s: &Stmt| {
                if let StmtKind::Expr(Expr { kind: ExprKind::Assign { target, .. }, .. }) = &s.kind
                    && let Some(place) = known(target)
                {
                    if !matches!(&target.kind, ExprKind::Field { obj, .. } if matches!(obj.kind, ExprKind::This))
                    {
                        out.foreign.insert(place.clone());
                    }
                    *out.set.entry(place).or_default() += 1;
                }
            };
            in_lists(m.body.as_deref().unwrap_or_default(), &mut set);
        }
        out
    }

    fn kept(&self, p: &Closed, place: &Place) -> Option<Kept> {
        let of = |counts: &HashMap<Place, usize>| counts.get(place).copied().unwrap_or(0);
        if of(&self.writes) != of(&self.set) {
            return None;
        }
        if of(&self.all) == of(&self.fitting) + of(&self.set) {
            return Some(Kept::Instead);
        }
        let class = p.classes.get(&place.0)?;
        let field = class.fields.iter().find(|f| f.name == place.1)?;
        if field.is_static || self.foreign.contains(place) || of(&self.set) == 0 {
            return None;
        }
        let taken = |name: &str| {
            let kin = |c: &str| c == place.0 || p.extends(c, &place.0) || p.extends(&place.0, c);
            p.classes.iter().any(|(c, k)| kin(c) && k.fields.iter().any(|f| f.name == name))
        };
        let name = ["chars".to_string(), format!("{}Chars", place.1)].into_iter().find(|n| !taken(n))?;
        Some(Kept::Beside(name))
    }
}

/// Calls `f` on every statement that stands in a list of them, but for those in functions without a name.
fn in_lists(body: &[Stmt], f: &mut dyn FnMut(&Stmt)) {
    for s in body {
        f(s);
        let mut s = s.clone();
        own_bodies(&mut s, &mut |b| in_lists(b, f));
    }
}

struct Letters<'a> {
    kept: &'a BTreeMap<Place, Kept>,
    numbers: &'a mut Numbers,
}

impl Letters<'_> {
    /// A list of the letters of the text.
    fn of(&mut self, text: Expr) -> Expr {
        let line = text.line;
        Expr { id: self.numbers.id(), ty: list(), line, kind: ExprKind::Op("str.chars".into(), vec![text]) }
    }

    /// Gives the lists their value where the texts get theirs.
    fn stmts(&mut self, body: &mut Vec<Stmt>) {
        let mut at = 0;
        while at < body.len() {
            own_bodies(&mut body[at], &mut |b| self.stmts(b));
            let line = body[at].line;
            if let StmtKind::Expr(Expr { ty, kind: ExprKind::Assign { target, value }, .. }) =
                &mut body[at].kind
                && let Some(place) = place_of(target)
                && let Some(kept) = self.kept.get(&place)
            {
                match kept {
                    Kept::Instead => {
                        let text = std::mem::replace(
                            &mut **value,
                            Expr { kind: ExprKind::Null, ..(**target).clone() },
                        );
                        **value = self.of(text);
                        *ty = list();
                    }
                    Kept::Beside(name) => {
                        // What has a name can be asked before the object takes it.
                        let named = matches!(value.kind, ExprKind::Local(_));
                        let mut text = if named { (**value).clone() } else { (**target).clone() };
                        self.numbers.renew(&mut text);
                        let mut list = (**target).clone();
                        self.numbers.renew(&mut list);
                        list.ty = self::list();
                        if let ExprKind::Field { name: n, .. } = &mut list.kind {
                            n.clone_from(name);
                        }
                        let value = Box::new(self.of(text));
                        let kind = ExprKind::Assign { target: Box::new(list), value };
                        let set = Expr { id: self.numbers.id(), ty: self::list(), line, kind };
                        body.insert(
                            if named { at } else { at + 1 },
                            Stmt { line, kind: StmtKind::Expr(set) },
                        );
                        at += 1;
                    }
                }
            }
            at += 1;
        }
    }

    /// Has the expression ask the list where it asked the text.
    fn expr(&mut self, e: &mut Expr) {
        if let Some(place) = place_of(e)
            && let Some(Kept::Instead) = self.kept.get(&place)
        {
            // What asks for the text has its turn after this.
            e.ty = list();
            return;
        }
        let ExprKind::Op(op, args) = &mut e.kind else { return };
        if !fits(op, args) {
            return;
        }
        let text = &mut args[0];
        if let Some(place) = place_of(text)
            && let Some(Kept::Beside(name)) = self.kept.get(&place)
            && let ExprKind::Field { name: n, .. } = &mut text.kind
        {
            n.clone_from(name);
            text.ty = list();
            text.id = self.numbers.id();
        }
        if text.ty != list() {
            return;
        }
        let line = e.line;
        let mut args = std::mem::take(args);
        e.kind = match op.as_str() {
            "str.char_at" => {
                let index = Box::new(args.pop().expect("the number of the letter"));
                let letter = ExprKind::Index { array: Box::new(args.remove(0)), index };
                if e.ty == Type::Char {
                    letter
                } else {
                    let letter = Expr { id: self.numbers.id(), ty: Type::Char, line, kind: letter };
                    ExprKind::Cast(Box::new(letter))
                }
            }
            "str.len" => ExprKind::Op("array.len".into(), args),
            "str.is_empty" => ExprKind::Op("is_empty".into(), args),
            "str.starts_with_from" => ExprKind::Op(std::mem::take(op), args),
            _ => {
                let to = if args.len() > 2 {
                    args.remove(2)
                } else {
                    let mut list = args[0].clone();
                    self.numbers.renew(&mut list);
                    let kind = ExprKind::Op("array.len".into(), vec![list]);
                    Expr { id: self.numbers.id(), ty: Type::I32, line, kind }
                };
                let many = if matches!(args[1].kind, ExprKind::Int(0)) {
                    to
                } else {
                    let mut from = args[1].clone();
                    self.numbers.renew(&mut from);
                    let kind = ExprKind::Binary { op: BinOp::Sub, l: Box::new(to), r: Box::new(from) };
                    Expr { id: self.numbers.id(), ty: Type::I32, line, kind }
                };
                args.push(many);
                ExprKind::Op("str.from_range".into(), args)
            }
        };
        e.id = self.numbers.id();
    }
}
