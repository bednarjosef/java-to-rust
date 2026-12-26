//! A stream whose functions can fail is a loop: what fails in a closure cannot leave the function
//! around it, and in the body of a loop it can. So is one of which a function changes what another
//! one asks for: closures would borrow it both at once, and the body of a loop does it in turn.

use super::Ahead;
use crate::dissolve::Numbers;
use crate::ir::*;

/// What is done with each element, from the first to the last.
enum Stage<'a> {
    Filter(&'a Expr),
    Map(&'a Expr),
    Peek(&'a Expr),
}

/// What becomes of the elements that are left.
#[derive(Clone, Copy, PartialEq)]
enum End<'a> {
    List,
    /// A list that is sorted once it is whole, by the function if there is one.
    Sorted(Option<&'a Expr>),
    Set,
    /// The lists of those that the function gives the same for.
    Groups(&'a Expr),
    Count,
    Sum,
    Each(&'a Expr),
    /// Whether one of them passes the test: the answer once it is known, and what the test has to
    /// say for that.
    Found(&'a Expr, bool, bool),
}

struct Pipe<'a> {
    over: &'a Expr,
    stages: Vec<Stage<'a>>,
    end: End<'a>,
}

impl PartialEq for Expr {
    fn eq(&self, other: &Expr) -> bool {
        self.id == other.id
    }
}

/// A function of one value, written out: its parameter, what it does first, and what it gives.
fn parts(f: &Expr) -> Option<(&Param, &[Stmt], Option<&Expr>)> {
    let ExprKind::Lambda { params, body, method: None } = &f.kind else { return None };
    let [param] = &params[..] else { return None };
    let mut returns = 0;
    walk(body, &mut |_| {}, &mut |s| returns += usize::from(matches!(s.kind, StmtKind::Return(_))));
    match body.split_last() {
        Some((Stmt { kind: StmtKind::Return(Some(v)), .. }, first)) if returns == 1 => {
            Some((param, first, Some(v)))
        }
        _ if returns == 0 => Some((param, body, None)),
        _ => None,
    }
}

fn body(f: &Expr) -> &[Stmt] {
    if let ExprKind::Lambda { body, .. } = &f.kind { body } else { &[] }
}

/// What is made a list of, and how.
fn list(from: &Expr) -> (&Expr, End<'_>) {
    match &from.kind {
        ExprKind::Op(name, args) if name == "stream.sorted" => (&args[0], End::Sorted(None)),
        ExprKind::Op(name, args) if name == "stream.sorted_by" => (&args[0], End::Sorted(Some(&args[1]))),
        _ => (from, End::List),
    }
}

fn pipe(e: &Expr) -> Option<Pipe<'_>> {
    let ExprKind::Op(name, args) = &e.kind else { return None };
    let (from, end) = match (name.as_str(), &args[..]) {
        ("stream.to_list" | "stream.to_frozen_list", [from]) => list(from),
        ("stream.collect", [from, Expr { kind: ExprKind::Op(into, with), .. }]) => {
            match (into.as_str(), &with[..]) {
                ("into.list", []) => list(from),
                ("into.set", []) => (from, End::Set),
                ("into.groups", [key]) => (from, End::Groups(key)),
                _ => return None,
            }
        }
        ("stream.count", [from]) => (from, End::Count),
        ("stream.sum", [from]) if e.ty.is_number() => (from, End::Sum),
        ("stream.for_each" | "for_each", [from, f]) => (from, End::Each(f)),
        ("stream.any", [from, f]) => (from, End::Found(f, true, true)),
        ("stream.all", [from, f]) => (from, End::Found(f, false, false)),
        ("stream.none", [from, f]) => (from, End::Found(f, false, true)),
        _ => return None,
    };
    let (over, stages) = chain(from)?;
    Some(Pipe { over, stages, end })
}

/// What a stream goes over that a loop can take the place of as a whole.
pub fn source(e: &Expr) -> Option<&Expr> {
    pipe(e).map(|p| p.over)
}

/// What the stream goes over, and what is done with each element.
fn chain(from: &Expr) -> Option<(&Expr, Vec<Stage<'_>>)> {
    let mut stages = Vec::new();
    let mut at = from;
    loop {
        let ExprKind::Op(name, args) = &at.kind else { return None };
        at = match (name.as_str(), &args[..]) {
            ("stream.filter", [from, f]) => {
                stages.push(Stage::Filter(f));
                from
            }
            ("stream.map", [from, f]) => {
                stages.push(Stage::Map(f));
                from
            }
            ("stream.peek", [from, f]) => {
                stages.push(Stage::Peek(f));
                from
            }
            ("stream.same", [from]) => from,
            ("stream" | "array.stream", [over]) => {
                stages.reverse();
                return Some((over, stages));
            }
            ("stream.range" | "stream.range_closed" | "str.units", _) => {
                stages.reverse();
                return Some((at, stages));
            }
            _ => return None,
        };
    }
}

/// A stream of which all is needed for what is made of it: the elements can wait in a list.
fn waits(e: &Expr) -> Option<Pipe<'_>> {
    let ExprKind::Op(name, args) = &e.kind else { return None };
    let all = matches!(
        name.as_str(),
        "stream.max"
            | "stream.min"
            | "stream.max_by"
            | "stream.min_by"
            | "stream.collect"
            | "stream.to_array"
            | "stream.reduce"
            | "stream.sorted"
            | "stream.sorted_by"
            | "stream.average"
            | "stream.sum"
    );
    let (over, stages) = chain(args.first().filter(|_| all)?)?;
    Some(Pipe { over, stages, end: End::List })
}

impl Pipe<'_> {
    fn functions(&self) -> Vec<&Expr> {
        let mut out: Vec<&Expr> = self
            .stages
            .iter()
            .map(|s| match s {
                Stage::Filter(f) | Stage::Map(f) | Stage::Peek(f) => *f,
            })
            .collect();
        if let End::Each(f) | End::Found(f, ..) | End::Groups(f) = self.end {
            out.push(f);
        }
        out
    }
}

impl Ahead<'_> {
    /// Whether it is a stream that has to be a loop.
    pub fn wants_loop(&self, e: &Expr) -> bool {
        let Some(pipe) = pipe(e).or_else(|| waits(e)) else { return false };
        let functions = pipe.functions();
        functions.iter().all(|f| parts(f).is_some_and(|(_, _, v)| v.is_some() || pipe.is_last(f)))
            && (functions.iter().any(|f| self.fails(body(f))) || self.clash(&functions))
    }

    /// Whether one of the functions changes what another one asks for: Rust lends it to one of them.
    fn clash(&self, functions: &[&Expr]) -> bool {
        functions
            .iter()
            .enumerate()
            .any(|(i, f)| functions[i + 1..].iter().any(|g| self.touches.clash(self.p, body(f), body(g))))
    }

    /// The loop, and the name of what it makes.
    pub fn looped(&self, e: &Expr, numbers: &mut Numbers) -> Option<(Vec<Stmt>, Option<Expr>)> {
        let Some(pipe) = pipe(e) else {
            // The rest of the stream goes over the list.
            let pipe = waits(e)?;
            let mut rest = e.clone();
            let ExprKind::Op(_, args) = &mut rest.kind else { return None };
            let Type::Stream(of) = args[0].ty.clone() else { return None };
            let (before, out) = self.loop_of(&pipe, &Type::List(of), e.line, numbers)?;
            args[0].kind = ExprKind::Op("stream".into(), vec![out?]);
            return Some((before, Some(rest)));
        };
        self.loop_of(&pipe, &e.ty, e.line, numbers)
    }

    fn loop_of(
        &self,
        pipe: &Pipe,
        ty: &Type,
        line: u32,
        numbers: &mut Numbers,
    ) -> Option<(Vec<Stmt>, Option<Expr>)> {
        let stmt = |kind| Stmt { line, kind };
        // What each element is in the loop, and the lists of statements that are open in it: a
        // filter opens another one.
        let mut now: Option<Expr> = None;
        let mut first: Option<(String, Type)> = None;
        let mut open: Vec<(Option<Expr>, Vec<Stmt>)> = vec![(None, Vec::new())];
        // `more`: whether something else asks for the element afterwards.
        let mut run = |f: &Expr,
                       more: bool,
                       now: &mut Option<Expr>,
                       body: &mut Vec<Stmt>,
                       numbers: &mut Numbers| {
            let (param, before, value) = parts(f)?;
            let it = match now {
                Some(it) => it.clone(),
                None => {
                    let name = numbers.name(&param.name);
                    first = Some((name.clone(), param.ty.clone()));
                    let it =
                        Expr { id: numbers.id(), ty: param.ty.clone(), line, kind: ExprKind::Local(name) };
                    now.insert(it).clone()
                }
            };
            let mut times = usize::from(more);
            let mut count = |e: &Expr| {
                times += usize::from(matches!(&e.kind, ExprKind::Local(n) if *n == param.name));
            };
            walk(before, &mut count, &mut |_| {});
            value.iter().for_each(|v| walk_expr(v, &mut count, &mut |_| {}));
            // A value that is asked for more than once has a name.
            let it = if times > 1 && !matches!(it.kind, ExprKind::Local(_)) {
                let name = numbers.name(&param.name);
                let local =
                    Expr { id: numbers.id(), ty: it.ty.clone(), line, kind: ExprKind::Local(name.clone()) };
                body.push(stmt(StmtKind::Let { name, ty: param.ty.clone(), init: Some(it) }));
                now.insert(local).clone()
            } else {
                it
            };
            let mut put = |e: &mut Expr| {
                if matches!(&e.kind, ExprKind::Local(n) if *n == param.name) {
                    let mut new = it.clone();
                    numbers.renew(&mut new);
                    *e = new;
                }
            };
            let mut before = before.to_vec();
            rewrite_stmts(&mut before, &mut put);
            body.extend(before);
            let mut value = value.cloned();
            value.iter_mut().for_each(|v| rewrite(v, &mut put));
            Some(value)
        };
        for s in &pipe.stages {
            let body = &mut open.last_mut()?.1;
            match s {
                Stage::Filter(f) => {
                    let test = run(f, true, &mut now, body, numbers)??;
                    open.push((Some(test), Vec::new()));
                }
                Stage::Map(f) => now = run(f, false, &mut now, body, numbers)?,
                Stage::Peek(f) => {
                    run(f, true, &mut now, body, numbers)?;
                }
            }
        }
        let mut before = Vec::new();
        let mut result = None;
        let body = &mut open.last_mut()?.1;
        let op = |name: &str, args: Vec<Expr>, ty: Type, numbers: &mut Numbers| Expr {
            id: numbers.id(),
            ty,
            line,
            kind: ExprKind::Op(name.into(), args),
        };
        let mut start = |name: &str, init: Expr, numbers: &mut Numbers| {
            let name = numbers.name(name);
            let kind = StmtKind::Let { name: name.clone(), ty: ty.clone(), init: Some(init) };
            before.push(stmt(kind));
            Expr { id: numbers.id(), ty: ty.clone(), line, kind: ExprKind::Local(name) }
        };
        let again = |e: &Expr, numbers: &mut Numbers| Expr { id: numbers.id(), ..e.clone() };
        match pipe.end {
            End::Groups(f) => {
                let Type::Map(kt, vt) = ty else { return None };
                let init = op("map.new_hash", Vec::new(), ty.clone(), numbers);
                let out = start("groups", init, numbers);
                // The function is asked for one, and the list gets it.
                if let Some(it) = now.take_if(|it| !matches!(it.kind, ExprKind::Local(_))) {
                    let name = numbers.name(&parts(f)?.0.name);
                    let kind = ExprKind::Local(name.clone());
                    now = Some(Expr { id: numbers.id(), ty: it.ty.clone(), line, kind });
                    body.push(stmt(StmtKind::Let { name, ty: it.ty.clone(), init: Some(it) }));
                }
                let key = run(f, false, &mut now, body, numbers)??;
                let new = op("list.new", Vec::new(), (**vt).clone(), numbers);
                let made = Expr {
                    id: numbers.id(),
                    ty: Type::Fn(vec![(**kt).clone()], vt.clone()),
                    line,
                    kind: ExprKind::Lambda {
                        params: vec![Param { name: numbers.name("k"), ty: (**kt).clone() }],
                        body: vec![stmt(StmtKind::Return(Some(new)))],
                        method: None,
                    },
                };
                let args = vec![again(&out, numbers), key, made];
                let group = op("map.compute_if_absent", args, (**vt).clone(), numbers);
                let args = vec![group, again(&now?, numbers)];
                body.push(stmt(StmtKind::Expr(op("list.push", args, Type::Bool, numbers))));
                result = Some(out);
            }
            End::List | End::Set | End::Sorted(_) => {
                let (new, add) = if pipe.end == End::Set {
                    ("set.new_hash", "set.add")
                } else {
                    ("list.new", "list.push")
                };
                let init = op(new, Vec::new(), ty.clone(), numbers);
                let out = start("out", init, numbers);
                let args = vec![again(&out, numbers), now?];
                body.push(stmt(StmtKind::Expr(op(add, args, Type::Bool, numbers))));
                result = Some(out);
            }
            End::Count | End::Sum => {
                let zero = |numbers: &mut Numbers| {
                    let kind = if ty.is_float() { ExprKind::Float("0.0".into()) } else { ExprKind::Int(0) };
                    Expr { id: numbers.id(), ty: ty.clone(), line, kind }
                };
                let init = zero(numbers);
                let out = start(if pipe.end == End::Count { "count" } else { "sum" }, init, numbers);
                let value = match pipe.end {
                    End::Count => Expr { kind: ExprKind::Int(1), ..zero(numbers) },
                    _ => now?,
                };
                let target = Box::new(again(&out, numbers));
                let kind = ExprKind::Update {
                    target,
                    op: BinOp::Add,
                    value: Box::new(value),
                    at: ty.clone(),
                    post: false,
                };
                body.push(stmt(StmtKind::Expr(Expr { id: numbers.id(), ty: ty.clone(), line, kind })));
                result = Some(out);
            }
            End::Each(f) => {
                if let Some(value) = run(f, false, &mut now, body, numbers)? {
                    body.push(stmt(StmtKind::Expr(value)));
                }
            }
            End::Found(f, answer, when) => {
                let test = run(f, false, &mut now, body, numbers)??;
                let word = |b: bool, numbers: &mut Numbers| Expr {
                    id: numbers.id(),
                    ty: Type::Bool,
                    line,
                    kind: ExprKind::Bool(b),
                };
                let init = word(!answer, numbers);
                let out = start(if answer { "found" } else { "all" }, init, numbers);
                let c = match when {
                    true => test,
                    false => Expr {
                        id: numbers.id(),
                        ty: Type::Bool,
                        line,
                        kind: ExprKind::Unary { op: UnOp::Not, e: Box::new(test) },
                    },
                };
                let kind = ExprKind::Assign {
                    target: Box::new(again(&out, numbers)),
                    value: Box::new(word(answer, numbers)),
                };
                let set = Expr { id: numbers.id(), ty: Type::Bool, line, kind };
                let t = vec![stmt(StmtKind::Expr(set)), stmt(StmtKind::Break(None))];
                body.push(stmt(StmtKind::If { c, t, e: Vec::new() }));
                result = Some(out);
            }
        }
        let mut body = Vec::new();
        while let Some((test, mut inside)) = open.pop() {
            inside.append(&mut body);
            body = match test {
                Some(c) => vec![stmt(StmtKind::If { c, t: inside, e: Vec::new() })],
                None => inside,
            };
        }
        let (name, of) = first?;
        let over = pipe.over.clone();
        before.push(stmt(StmtKind::Each { label: None, name, ty: of, over, body }));
        if let (End::Sorted(by), Some(out)) = (pipe.end, &result) {
            let mut args = vec![again(out, numbers)];
            args.extend(by.cloned());
            let sort = if by.is_some() { "list.sort" } else { "list.sort_natural" };
            let sorted =
                Expr { id: numbers.id(), ty: Type::Void, line, kind: ExprKind::Op(sort.into(), args) };
            before.push(stmt(StmtKind::Expr(sorted)));
        }
        Some((before, result))
    }
}

impl Pipe<'_> {
    /// Whether nothing is wanted of what the function gives.
    fn is_last(&self, f: &Expr) -> bool {
        matches!(self.end, End::Each(g) if std::ptr::eq(f, g))
            || self.stages.iter().any(|s| matches!(s, Stage::Peek(g) if std::ptr::eq(f, *g)))
    }
}
