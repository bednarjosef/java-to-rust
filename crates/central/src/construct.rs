//! How a constructor becomes an expression: Java gives an object empty fields and fills them in;
//! Rust makes it with its fields. The first statements of a constructor that only work out fields
//! become the parts of the struct; the rest runs on the finished object.

use crate::ir::*;
use crate::made::MADE;
use std::collections::HashMap;

pub enum Part<'a> {
    /// The first value of a field.
    Field(&'a str, &'a Expr),
    /// Code that does not touch the object, or only the fields that have a value already.
    Code(&'a Stmt),
}

pub struct Plan<'a> {
    pub parts: Vec<Part<'a>>,
    /// The fields that `parts` give a value.
    pub fields: Vec<String>,
    /// What runs once the object is there.
    pub rest: &'a [Stmt],
}

impl<'a> Plan<'a> {
    /// Takes the statements out that only give all elements of a new array the same value: of which
    /// field, and the value.
    pub fn even(&mut self) -> Vec<(&'a str, &'a Expr)> {
        let mut found = Vec::new();
        let mut i = 1;
        while i < self.parts.len() {
            if let (Part::Field(name, new), Part::Code(s)) = (&self.parts[i - 1], &self.parts[i])
                && let ExprKind::NewArray(dims) = &new.kind
                && let Some(x) = crate::even::value(s, &|e| is_field(e, name), dims.len())
            {
                found.push((*name, x));
                self.parts.remove(i);
            } else {
                i += 1;
            }
        }
        found
    }
}

pub fn plan(body: &[Stmt]) -> Plan<'_> {
    let mut parts: Vec<Part> = Vec::new();
    let mut fields: Vec<String> = Vec::new();
    for (i, s) in body.iter().enumerate() {
        if matches!(&s.kind, StmtKind::Expr(Expr { kind: ExprKind::Op(name, _), .. }) if name == MADE) {
            return Plan { parts: sunk(parts), fields, rest: &body[i + 1..] };
        }
        if let StmtKind::Expr(e) = &s.kind
            && let ExprKind::Assign { target, value } = &e.kind
            && let ExprKind::Field { obj, name, .. } = &target.kind
            && matches!(obj.kind, ExprKind::This)
            && known_first(value, &fields)
        {
            let known = parts.iter().position(|p| matches!(p, Part::Field(n, _) if n == name));
            match known {
                None => fields.push(name.clone()),
                // A field with a value at its declaration that the constructor replaces.
                Some(k)
                    if matches!(&parts[k], Part::Field(_, e) if crate::infer::pure(e))
                        && !reads_field(value, name) =>
                {
                    parts.remove(k);
                }
                Some(_) => return Plan { parts: sunk(parts), fields, rest: &body[i..] },
            }
            parts.push(Part::Field(name, value));
            continue;
        }
        if matches!(s.kind, StmtKind::Construct { .. }) || touches_object(s) && !only_fields(s, &fields) {
            return Plan { parts: sunk(parts), fields, rest: &body[i..] };
        }
        parts.push(Part::Code(s));
    }
    Plan { parts: sunk(parts), fields, rest: &[] }
}

/// A field that only gets what a parameter holds gets it last: the code in between has no use for
/// the field, and can still use the parameter.
fn sunk(parts: Vec<Part>) -> Vec<Part> {
    let sinks = |i: usize| {
        let (Part::Field(name, e), later) = (&parts[i], &parts[i + 1..]) else { return false };
        later.iter().any(|p| matches!(p, Part::Code(_)))
            && stays(e, later)
            && later.iter().all(|p| match p {
                Part::Code(s) => !uses_field(s, name),
                Part::Field(_, e) => !reads_field(e, name),
            })
    };
    let last: Vec<bool> = (0..parts.len()).map(sinks).collect();
    let (mut first, mut rest) = (Vec::new(), Vec::new());
    for (part, last) in parts.into_iter().zip(last) {
        if last { rest.push(part) } else { first.push(part) }
    }
    first.append(&mut rest);
    first
}

/// Whether `e` is a constant, or a local that `later` leaves as it is.
fn stays(e: &Expr, later: &[Part]) -> bool {
    match &e.kind {
        ExprKind::Null | ExprKind::Bool(_) | ExprKind::Int(_) | ExprKind::Str(_) => true,
        ExprKind::Op(name, args) if name == "list.view" => stays(&args[0], later),
        ExprKind::Local(n) => {
            let mut given = false;
            let mut look = |e: &Expr| {
                if let ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } = &e.kind {
                    given |= matches!(&target.kind, ExprKind::Local(m) if m == n);
                }
            };
            for p in later {
                match p {
                    Part::Code(s) => walk_stmt(s, &mut look, &mut |_| {}),
                    Part::Field(_, e) => walk_expr(e, &mut look, &mut |_| {}),
                }
            }
            !given
        }
        _ => false,
    }
}

/// Whether the constructor is given another object of the class and nothing else, and begins with
/// what that one has.
pub fn copies(m: &Method) -> bool {
    let [Param { name: of, ty }] = &m.params[..] else { return false };
    let given = |s: &Stmt| {
        let StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) = &s.kind else {
            return false;
        };
        matches!((&target.kind, &value.kind),
            (ExprKind::Field { name, .. }, ExprKind::Field { obj, name: same, .. })
                if name == same && matches!(&obj.kind, ExprKind::Local(n) if n == of))
    };
    *ty == m.ret && m.body.iter().flatten().any(given)
}

/// `size = 0; ..; size++;` is `size = 1`, where nothing in between asks for it.
pub fn counted(body: &mut Vec<Stmt>) {
    let mut known: HashMap<String, Option<(i64, Option<usize>)>> = HashMap::new();
    let mut gone = Vec::new();
    for (i, s) in body.iter_mut().enumerate() {
        let Some(through) = through_fields(s) else { break };
        let field = |e: &Expr| match &e.kind {
            ExprKind::Field { obj, name, .. } if matches!(obj.kind, ExprKind::This) => Some(name.clone()),
            _ => None,
        };
        let StmtKind::Expr(e) = &mut s.kind else {
            known.extend(through.into_iter().map(|n| (n, None)));
            continue;
        };
        let step = match &e.kind {
            ExprKind::Assign { target, value } => match (&value.kind, field(target)) {
                (ExprKind::Int(n), Some(name)) if matches!(target.ty, Type::I32 | Type::I64) => {
                    Some((name, *n, None))
                }
                _ => None,
            },
            ExprKind::Update { target, op: op @ (BinOp::Add | BinOp::Sub), value, .. } => {
                match (&value.kind, field(target)) {
                    (ExprKind::Int(n @ 0..1000), Some(name))
                        if matches!(target.ty, Type::I32 | Type::I64) =>
                    {
                        let (before, at) = match known.get(&name) {
                            Some(None) => continue,
                            Some(Some(known)) => *known,
                            None => (0, None),
                        };
                        let n = if *op == BinOp::Add { *n } else { n.wrapping_neg() };
                        (before.abs() < 1000 && n.unsigned_abs() < 1000)
                            .then(|| (name, before + n, Some((target.clone(), value.clone(), at))))
                    }
                    _ => None,
                }
            }
            _ => None,
        };
        let Some((name, n, change)) = step else {
            known.extend(through.into_iter().map(|n| (n, None)));
            continue;
        };
        if let Some((target, mut value, at)) = change {
            value.kind = ExprKind::Int(n);
            value.ty = target.ty.clone();
            e.kind = ExprKind::Assign { target, value };
            gone.extend(at);
        }
        known.insert(name, Some((n, Some(i))));
    }
    gone.sort_unstable();
    gone.into_iter().rev().for_each(|i| drop(body.remove(i)));
}

/// Whether the code uses the object only through fields that have a value already, which can then
/// be locals until the object is made.
fn only_fields(s: &Stmt, fields: &[String]) -> bool {
    through_fields(s).is_some_and(|names| names.iter().all(|n| fields.contains(n)))
}

/// The fields of the object that the code names, if that is all it does with the object.
fn through_fields(s: &Stmt) -> Option<Vec<String>> {
    let mut names = Vec::new();
    let mut ok = true;
    let mut objects = 0;
    walk_stmt(
        s,
        &mut |e| match &e.kind {
            ExprKind::This => objects += 1,
            ExprKind::Field { obj, name, .. } if matches!(obj.kind, ExprKind::This) => {
                names.push(name.clone());
            }
            // A function that is kept would hold the field.
            ExprKind::Lambda { .. } => ok &= !uses_this(e),
            _ => {}
        },
        &mut |_| {},
    );
    (ok && !returns(s) && objects == names.len()).then_some(names)
}

/// Whether the code names the field `name` of the object.
pub fn uses_field(s: &Stmt, name: &str) -> bool {
    let mut found = false;
    walk_stmt(s, &mut |e| found |= is_field(e, name), &mut |_| {});
    found
}

/// Whether the code assigns the field `name` of the object.
pub fn sets_field(s: &Stmt, name: &str) -> bool {
    let mut found = false;
    walk_stmt(
        s,
        &mut |e| {
            if let ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } = &e.kind {
                found |= is_field(target, name);
            }
        },
        &mut |_| {},
    );
    found
}

fn is_field(e: &Expr, name: &str) -> bool {
    matches!(&e.kind, ExprKind::Field { obj, name: n, .. } if n == name && matches!(obj.kind, ExprKind::This))
}

fn reads_field(e: &Expr, name: &str) -> bool {
    let mut found = false;
    walk_expr(
        e,
        &mut |e| {
            if let ExprKind::Field { obj, name: n, .. } = &e.kind {
                found |= n == name && matches!(obj.kind, ExprKind::This);
            }
        },
        &mut |_| {},
    );
    found
}

/// Whether `e` uses the object only to read fields that have their value already.
pub fn known_first(e: &Expr, fields: &[String]) -> bool {
    fn check(e: &Expr, fields: &[String]) -> bool {
        match &e.kind {
            ExprKind::This | ExprKind::Lambda { .. } => !uses_this(e),
            ExprKind::Field { obj, name, .. } if matches!(obj.kind, ExprKind::This) => fields.contains(name),
            _ => {
                let mut ok = true;
                let mut stmts = Vec::new();
                children(e, &mut |c| ok &= check(c, fields), &mut |s| stmts.push(s));
                ok && !stmts.iter().any(|s| touches_object(s))
            }
        }
    }
    check(e, fields)
}

/// Whether something in the expression names the object.
pub fn uses_this(e: &Expr) -> bool {
    let mut found = false;
    walk_expr(e, &mut |e| found |= matches!(e.kind, ExprKind::This), &mut |_| {});
    found
}

fn touches_object(s: &Stmt) -> bool {
    let mut this = false;
    walk_stmt(s, &mut |e| this |= matches!(e.kind, ExprKind::This), &mut |_| {});
    this || returns(s)
}

/// Whether the constructor can end in the statement. What a function in it gives is the function's.
pub fn returns(s: &Stmt) -> bool {
    fn of(e: &Expr) -> bool {
        let (mut inside, mut parts) = (false, false);
        if !matches!(e.kind, ExprKind::Lambda { .. }) {
            children(e, &mut |x| parts |= of(x), &mut |s| inside |= returns(s));
        }
        inside || parts
    }
    let (mut inside, mut parts) = (matches!(s.kind, StmtKind::Return(_)), false);
    stmt_children(s, &mut |e| parts |= of(e), &mut |s| inside |= returns(s));
    inside || parts
}
