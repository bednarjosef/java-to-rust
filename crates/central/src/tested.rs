//! Tests that have a name. `boolean marked = mark != null; char c = marked ? mark : ' ';` asks for
//! `mark` where it is used, as `mark != null ? mark : ' '` does: a test right where what it is about
//! is used can take it out at once.

use crate::dissolve::given_again;
use crate::generate::same_place;
use crate::infer::pure;
use crate::ir::*;
use crate::specialize::{Closed, declared};
use hashbrown::{HashMap, HashSet};

/// The fields that something other than a constructor gives values.
pub fn changing(p: &Closed) -> HashSet<(String, String)> {
    let mut out = HashSet::new();
    for m in p.methods.values().filter(|m| m.kind != MethodKind::Ctor) {
        let mut look = |e: &Expr| {
            if let ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } = &e.kind
                && let ExprKind::Field { class, name, .. } = &target.kind
            {
                out.insert((class.clone(), name.clone()));
            }
        };
        walk(m.body.as_deref().unwrap_or_default(), &mut look, &mut |_| {});
    }
    out
}

/// Writes the tests where what they are about is used.
pub fn tested(changing: &HashSet<(String, String)>, body: &mut Vec<Stmt>) {
    let mut tests: HashMap<String, Expr> = HashMap::new();
    walk(body, &mut |_| {}, &mut |s| {
        if let StmtKind::Let { name, ty: Type::Bool, init: Some(init) } = &s.kind
            && about(init).is_some()
        {
            tests.insert(name.clone(), init.clone());
        }
    });
    if tests.is_empty() {
        return;
    }
    let (again, names) = (given_again(body), declared(body));
    let once = |n: &str| !again.contains(n) && names.iter().filter(|o| *o == n).count() < 2;
    tests.retain(|name, test| once(name) && about(test).is_some_and(|(x, _)| steady(changing, &once, x)));
    if tests.is_empty() {
        return;
    }
    rewrite_stmts(body, &mut |e| {
        if let ExprKind::Cond { c, t, e } = &mut e.kind {
            ask(&tests, c, true, &|x| uses_expr(t, x));
            ask(&tests, c, false, &|x| uses_expr(e, x));
        }
    });
    each(body, &mut |s| {
        if let StmtKind::If { c, t, e } = &mut s.kind {
            ask(&tests, c, true, &|x| uses(t, x));
            ask(&tests, c, false, &|x| uses(e, x));
        }
    });
}

/// `Mode m = mode; if (m == null) m = Mode.ALL;`: `Mode m = mode == null ? Mode.ALL : mode;`. And
/// `x instanceof String ? (String) x : x.toString()`: a text is its own.
pub fn usual(body: &mut Vec<Stmt>) {
    rewrite_stmts(body, &mut |e| {
        if let ExprKind::Cond { c, t, e: other } = &mut e.kind
            && its_text(c, t, other)
        {
            *e = (**other).clone();
        }
    });
    crate::dissolve::each_list(body, &mut |list| {
        let mut at = 0;
        while at < list.len() {
            if let StmtKind::If { e, .. } = &mut list[at].kind
                && let [_] = e[..]
                && let Some(other) = e.pop()
            {
                if own_text(&list[at], &other) {
                    list[at] = other;
                } else if let StmtKind::If { e, .. } = &mut list[at].kind {
                    e.push(other);
                }
            }
            if let Some(next) = list.get(at + 1) {
                if let Some(value) = other(&list[at], next) {
                    let StmtKind::Let { init, .. } = &mut list[at].kind else { unreachable!("it was one") };
                    *init = Some(value);
                    list.remove(at + 1);
                } else if matches!(next.kind, StmtKind::Return(_)) && own_text(&list[at], next) {
                    list.remove(at);
                }
            }
            at += 1;
        }
    });
}

/// Writes a text's length where a local that has it is the end of a part, or tested for nothing:
/// `int n = s.length(); out.append(s, 0, n);` appends `s`.
pub fn ends(body: &mut Vec<Stmt>) {
    let again = given_again(body);
    crate::dissolve::each_list(body, &mut |list| {
        for at in 0..list.len() {
            let (here, rest) = list.split_at_mut(at + 1);
            let StmtKind::Let { name, init: Some(length), .. } = &here[at].kind else { continue };
            let ExprKind::Op(op, of) = &length.kind else { continue };
            let [text @ Expr { kind: ExprKind::Local(s), .. }] = &of[..] else { continue };
            let mut stays = op == "str.len" && !again.contains(name);
            walk(
                rest,
                &mut |e| {
                    if let ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } = &e.kind {
                        stays &= !matches!(&target.kind, ExprKind::Local(n) if n == s);
                    }
                },
                &mut |_| {},
            );
            if !stays {
                continue;
            }
            let is_length = |e: &Expr| matches!(&e.kind, ExprKind::Local(n) if n == name);
            let mut put = |e: &mut Expr| match &mut e.kind {
                ExprKind::Op(op, args) if op == "str.sub" => {
                    if same_place(&args[0], text) && is_length(&args[2]) {
                        args.pop();
                        *op = "str.sub_from".into();
                    }
                }
                ExprKind::Op(op, args) if op == "sb.push_range" => {
                    if same_place(&args[1], text) && is_length(&args[3]) {
                        args[3] = length.clone();
                    }
                }
                ExprKind::Binary { l, r, .. } if matches!(r.kind, ExprKind::Int(0)) && is_length(l) => {
                    **l = length.clone();
                }
                _ => {}
            };
            rest.iter_mut().for_each(|s| rewrite_stmt(s, &mut put));
        }
    });
    rewrite_stmts(body, &mut |e| {
        if let ExprKind::Op(op, args) = &mut e.kind
            && op == "sb.push_range"
            && matches!(&args[3].kind, ExprKind::Op(len, of) if len == "str.len" && same_place(&of[0], &args[1]))
        {
            args.pop();
            let from = args.pop().expect("where it starts");
            *op = "sb.push".into();
            if !matches!(from.kind, ExprKind::Int(0)) {
                let text = args.pop().expect("what it is a part of");
                let line = text.line;
                let part = ExprKind::Op("str.sub_from".into(), vec![text, from]);
                args.push(Expr { id: 0, ty: Type::Str, line, kind: part });
            }
        }
    });
}

/// `many == 1` is answered at once where `int many = 1;` is all that gives it a value.
pub fn known(body: &mut Vec<Stmt>) {
    let mut numbers: HashMap<String, i64> = HashMap::new();
    walk(body, &mut |_| {}, &mut |s| {
        if let StmtKind::Let { name, init: Some(Expr { kind: ExprKind::Int(n), .. }), .. } = &s.kind {
            numbers.insert(name.clone(), *n);
        }
    });
    if numbers.is_empty() {
        return;
    }
    let (again, names) = (given_again(body), declared(body));
    numbers.retain(|n, _| !again.contains(n) && names.iter().filter(|o| *o == n).count() < 2);
    if numbers.is_empty() {
        return;
    }
    rewrite_stmts(body, &mut |e| {
        if let ExprKind::Binary { op, l, r } = &e.kind
            && let (ExprKind::Local(n), ExprKind::Int(than)) = (&l.kind, &r.kind)
            && let Some(answer) = numbers.get(n).and_then(|n| op.of(*n, *than))
        {
            e.kind = ExprKind::Bool(answer);
        }
    });
}

/// `s.length() >= 4 && s.substring(0, 4).equals("tel:")` asks how `s` starts. Where the letters can
/// be of any size, `str.starts_with` has a third argument.
pub fn starts(body: &mut Vec<Stmt>) {
    rewrite_stmts(body, &mut |e| {
        let ExprKind::Logic { and, l, r } = &mut e.kind else { return };
        let same = match &mut r.kind {
            ExprKind::Unary { op: UnOp::Not, e } if !*and => e,
            _ if *and => r,
            _ => return,
        };
        let mut set = false;
        walk_expr(
            l,
            &mut |e| set |= matches!(e.kind, ExprKind::Assign { .. } | ExprKind::Update { .. }),
            &mut |_| {},
        );
        let Some((asked, many)) = beginning(same).filter(|_| !set) else { return };
        let ExprKind::Op(_, args) = &asked else { return };
        let Some(least) = length_in(l, *and, &args[0]).filter(|least| *least >= many) else { return };
        same.kind = asked.clone();
        if least == many && without(l, *and, &args[0]) {
            *e = (**r).clone();
        }
    });
}

/// `x.substring(0, 4).equals("tel:")` as the question how `x` starts, or how it ends, and how many
/// characters that asks for.
fn beginning(e: &Expr) -> Option<(ExprKind, i64)> {
    let ExprKind::Op(equal, args) = &e.kind else { return None };
    let any_case = match equal.as_str() {
        "equals" => false,
        "str.equals_ignore_case" => true,
        _ => return None,
    };
    let (part, word) = match &args[..] {
        [part, word @ Expr { kind: ExprKind::Str(_), .. }] => (part, word),
        [word @ Expr { kind: ExprKind::Str(_), .. }, part] => (part, word),
        _ => return None,
    };
    let (ExprKind::Str(text), ExprKind::Op(_, of)) = (&word.kind, &part.kind) else { return None };
    let many = text.encode_utf16().count() as i64;
    let length =
        |e: &Expr| matches!(&e.kind, ExprKind::Op(len, x) if len == "str.len" && same_place(&x[0], &of[0]));
    let before_end = |from: &Expr| {
        matches!(&from.kind, ExprKind::Binary { op: BinOp::Sub, l, r }
        if length(l) && matches!(r.kind, ExprKind::Int(n) if n == many))
    };
    let ask = match (&part.kind, &of[..]) {
        (
            ExprKind::Op(op, _),
            [_, Expr { kind: ExprKind::Int(0), .. }, Expr { kind: ExprKind::Int(to), .. }],
        ) if op == "str.sub" && *to == many => "str.starts_with",
        (ExprKind::Op(op, _), [_, from]) if op == "str.sub_from" && before_end(from) => "str.ends_with",
        (ExprKind::Op(op, _), [_, from, to]) if op == "str.sub" && before_end(from) && length(to) => {
            "str.ends_with"
        }
        _ => return None,
    };
    if any_case && !text.is_ascii() || !pure(&of[0]) {
        return None;
    }
    let mut asked = vec![of[0].clone(), word.clone()];
    if any_case {
        asked.push(Expr { id: 0, ty: Type::Bool, line: e.line, kind: ExprKind::Bool(true) });
    }
    Some((ExprKind::Op(ask.into(), asked), many))
}

/// How long the text at least is where the condition is `truth`, as far as one of its tests says it.
fn length_in(c: &Expr, truth: bool, text: &Expr) -> Option<i64> {
    match &c.kind {
        ExprKind::Logic { and, l, r } if *and == truth => {
            length_in(l, truth, text).max(length_in(r, truth, text))
        }
        ExprKind::Unary { op: UnOp::Not, e } => length_in(e, !truth, text),
        ExprKind::Binary { op, l, r } => {
            let length = |e: &Expr| matches!(&e.kind, ExprKind::Op(len, of) if len == "str.len" && same_place(&of[0], text));
            let (op, n) = match (&l.kind, &r.kind) {
                (_, ExprKind::Int(n)) if length(l) => (*op, *n),
                (ExprKind::Int(n), _) if length(r) => (op.turned()?, *n),
                _ => return None,
            };
            match (op, truth) {
                (BinOp::Ge, true) | (BinOp::Lt, false) => Some(n),
                (BinOp::Gt, true) | (BinOp::Le, false) => Some(n + 1),
                _ => None,
            }
        }
        _ => None,
    }
}

/// Takes the test for the length out of the condition. True if it is nothing else.
fn without(c: &mut Expr, truth: bool, text: &Expr) -> bool {
    if let ExprKind::Logic { and, l, r } = &mut c.kind
        && *and == truth
    {
        let rest = match (without(l, truth, text), without(r, truth, text)) {
            (true, true) => return true,
            (true, false) => r,
            (false, true) => l,
            (false, false) => return false,
        };
        *c = (**rest).clone();
        return false;
    }
    length_in(c, truth, text).is_some()
}

/// Whether `if (x instanceof String) s = (String) x;`, without anything else, and `other` give the
/// same text to the same thing.
fn own_text(s: &Stmt, other: &Stmt) -> bool {
    let StmtKind::If { c, t, e } = &s.kind else { return false };
    let ([one], []) = (&t[..], &e[..]) else { return false };
    let given = |s: &'_ Stmt| match &s.kind {
        StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) => {
            let ExprKind::Local(n) = &target.kind else { return None };
            Some((Some(n.clone()), (**value).clone()))
        }
        StmtKind::Return(Some(value)) => Some((None, value.clone())),
        _ => None,
    };
    let (Some(a), Some(b)) = (given(one), given(other)) else { return false };
    a.0 == b.0 && its_text(c, &a.1, &b.1)
}

/// `x instanceof String`, `(String) x` and `x.toString()`.
fn its_text(c: &Expr, itself: &Expr, text: &Expr) -> bool {
    let (ExprKind::Is { e: x, class: Type::Str }, ExprKind::Op(op, args)) = (&c.kind, &text.kind) else {
        return false;
    };
    op == "text"
        && itself.ty == Type::Str
        && matches!(&itself.kind, ExprKind::Cast(e) if same_place(e, x))
        && same_place(&args[0], x)
}

/// The value of a local with the one that it gets if there is none.
fn other(first: &Stmt, second: &Stmt) -> Option<Expr> {
    let StmtKind::Let { name, ty, init: Some(x) } = &first.kind else { return None };
    let StmtKind::If { c, t, e } = &second.kind else { return None };
    let ([Stmt { kind: StmtKind::Expr(set), .. }], []) = (&t[..], &e[..]) else { return None };
    let ExprKind::Assign { target, value } = &set.kind else { return None };
    let itself = |e: &Expr| matches!(&e.kind, ExprKind::Local(n) if n == name);
    let (tested, there) = about(c)?;
    if there || !itself(tested) || !itself(target) || uses_expr(value, target) || ty.is_prim() {
        return None;
    }
    let make = |ty: Type, kind: ExprKind| Expr { id: 0, ty, line: x.line, kind };
    let kind = if pure(x) {
        let null = Box::new(make(Type::Null, ExprKind::Null));
        let test = ExprKind::Binary { op: BinOp::Eq, l: Box::new(x.clone()), r: null };
        ExprKind::Cond { c: Box::new(make(Type::Bool, test)), t: value.clone(), e: Box::new(x.clone()) }
    } else if pure(value) {
        let found =
            make(Type::Opt(Box::new(x.ty.clone())), ExprKind::Op("opt.of_nullable".into(), vec![x.clone()]));
        ExprKind::Op("opt.or_else".into(), vec![found, (**value).clone()])
    } else {
        return None;
    };
    Some(make(ty.clone(), kind))
}

fn each(body: &mut Vec<Stmt>, f: &mut dyn FnMut(&mut Stmt)) {
    for s in body {
        f(s);
        own_bodies(s, &mut |b| each(b, f));
        inner_bodies(s, &mut |b| each(b, f));
    }
}

/// What a test for `null` is about, and whether it finds that it is there.
fn about(e: &Expr) -> Option<(&Expr, bool)> {
    let ExprKind::Binary { op: op @ (BinOp::Eq | BinOp::Ne), l, r } = &e.kind else { return None };
    let there = *op == BinOp::Ne;
    match (&l.kind, &r.kind) {
        (_, ExprKind::Null) => Some((l, there)),
        (ExprKind::Null, _) => Some((r, there)),
        _ => None,
    }
}

/// Whether the place has the same value for as long as the method runs.
fn steady(changing: &HashSet<(String, String)>, once: &dyn Fn(&str) -> bool, x: &Expr) -> bool {
    match &x.kind {
        ExprKind::Local(n) => once(n),
        ExprKind::This => true,
        ExprKind::Field { obj, class, name } => {
            !changing.contains(&(class.clone(), name.clone())) && steady(changing, once, obj)
        }
        _ => false,
    }
}

/// Puts a test in the place of its name in the condition `c`, where what runs if that is `truth`
/// uses what the test found.
fn ask(tests: &HashMap<String, Expr>, c: &mut Expr, truth: bool, used: &dyn Fn(&Expr) -> bool) {
    match &mut c.kind {
        ExprKind::Logic { and, l, r } if *and == truth => {
            ask(tests, l, truth, used);
            ask(tests, r, truth, used);
        }
        ExprKind::Unary { op: UnOp::Not, e } => ask(tests, e, !truth, used),
        ExprKind::Local(n) => {
            let Some(test) = tests.get(n) else { return };
            let (x, there) = about(test).expect("only such tests are kept");
            if there == truth && used(x) {
                c.kind = test.kind.clone();
            }
        }
        _ => {}
    }
}

fn uses(body: &[Stmt], x: &Expr) -> bool {
    let mut found = false;
    walk(body, &mut |e| found |= same_place(e, x), &mut |_| {});
    found
}

fn uses_expr(e: &Expr, x: &Expr) -> bool {
    let mut found = false;
    walk_expr(e, &mut |e| found |= same_place(e, x), &mut |_| {});
    found
}
