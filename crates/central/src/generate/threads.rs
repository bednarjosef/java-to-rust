//! Threads that work within a scope: `thread::scope(|scope| { scope.spawn(|| ..); .. })`.

use super::body::Tail;
use super::expr::tight;
use super::ops::Inline;
use super::*;
use crate::simplify::uses;

impl Gen<'_> {
    /// The scope at the start of `rest`, after the locals `first` and maybe others that it gives
    /// their values, with the number of statements that are written.
    pub fn scoped_values(&mut self, first: &str, rest: &[Stmt]) -> Option<(String, usize)> {
        let mut outs = HashSet::new();
        outs.insert(first);
        let mut i = 0;
        while let StmtKind::Let { name, init: None, .. } = &rest.get(i)?.kind {
            outs.insert(name);
            i += 1;
        }
        let StmtKind::Labeled { label, body } = &rest[i].kind else { return None };
        if label != crate::threads::SCOPE || outs.len() > body.len() {
            return None;
        }
        let (steps, gives) = body.split_at(body.len() - outs.len());
        let gives: Vec<(&str, &Expr)> = gives.iter().filter_map(gives_local).collect();
        let all = gives.len() == outs.len() && gives.iter().all(|(n, _)| outs.contains(n));
        all.then(|| (self.scoped(steps, &gives), i + 1))
    }

    /// The scope with the threads that `steps` start, which gives the locals their values.
    pub fn scoped(&mut self, steps: &[Stmt], gives: &[(&str, &Expr)]) -> String {
        let known = (self.locals.clone(), self.narrow.clone(), self.aliases.clone());
        let outer = std::mem::take(&mut self.pre);
        self.around.push(Around::Function);
        let mut inside = HashSet::new();
        walk(steps, &mut |_| {}, &mut |s| {
            if let StmtKind::Let { name, .. } | StmtKind::Each { name, .. } = &s.kind {
                inside.insert(name.clone());
            }
        });
        let around = std::mem::replace(&mut self.inside, inside);
        let lent = self.lent_to_threads(steps);
        let mut code = lent + &self.stmts(steps, &Tail::None);
        if code.split("move ||").skip(1).any(|task| super::expr::mentions(task, "world")) {
            code.insert_str(0, "let world = &*world;\n");
        }
        let mut values = Vec::new();
        for (out, value) in gives {
            let ty = self.f.locals[&(self.method.clone(), out.to_string())];
            values.push(self.own(value, ty));
        }
        self.around.pop();
        self.inside = around;
        code.push_str(&std::mem::replace(&mut self.pre, outer));
        (self.locals, self.narrow, self.aliases) = known;
        let tuple =
            |of: Vec<String>| if of.len() == 1 { of[0].clone() } else { format!("({})", of.join(", ")) };
        let scope = |code: String| format!("thread::scope(|scope| {{\n{code}}})");
        if gives.is_empty() {
            return format!("{};", scope(code));
        }
        let mut names = Vec::new();
        for (out, _) in gives {
            let ty = self.f.locals[&(self.method.clone(), out.to_string())];
            let null = self.f.null(ty);
            let name = self.declare(out, Local { null, declared: true, ..Local::new("", Mode::Own, ty) });
            names.push(format!("{}{name}", self.mut_word(out)));
        }
        let given = tuple(values);
        format!("let {} = {};", tuple(names), scope(format!("{code}{given}\n")))
    }

    /// What threads that also take something from within the scope borrow from around it.
    fn lent_to_threads(&mut self, steps: &[Stmt]) -> String {
        let mut functions = Vec::new();
        walk(
            steps,
            &mut |e| {
                if let ExprKind::Op(name, args) = &e.kind
                    && name == "task.spawn"
                {
                    functions.push(&args[0]);
                }
            },
            &mut |_| {},
        );
        let mut lent = String::new();
        let mut names: Vec<String> = self.locals.keys().cloned().collect();
        names.sort();
        functions.retain(|f| self.takes(f));
        for name in names {
            let l = &self.locals[&name];
            if l.mode != Mode::Own || self.is_copy(l.ty) || !super::ops::is_name(&l.rust) {
                continue;
            }
            let users: Vec<&&Expr> = functions.iter().filter(|f| uses(function_body(f), &name)).collect();
            if users.is_empty() {
                continue;
            }
            let place = Expr { id: 0, ty: Type::Void, line: 0, kind: ExprKind::Local(name.clone()) };
            let writes = !self.f.takes_turns(l.ty)
                && users.iter().any(|f| self.plan.touches.changes(self.p, function_body(f), &place));
            let l = self.locals.get_mut(&name).expect("looked up above");
            let word = if writes { "&mut " } else { "&" };
            lent.push_str(&format!("let {0} = {word}{0};\n", l.rust));
            l.mode = if writes { Mode::Mut } else { Mode::Ref };
        }
        lent
    }

    /// Whether what the function works on includes something from within the scope.
    fn takes(&self, function: &Expr) -> bool {
        let body = function_body(function);
        let mut own = HashSet::new();
        walk(
            body,
            &mut |e| {
                if let ExprKind::Lambda { params, .. } = &e.kind {
                    own.extend(params.iter().map(|q| q.name.clone()));
                }
            },
            &mut |_| {},
        );
        walk(body, &mut |_| {}, &mut |s| match &s.kind {
            StmtKind::Let { name, .. } | StmtKind::Each { name, .. } => _ = own.insert(name.clone()),
            StmtKind::Try { catches, .. } => own.extend(catches.iter().map(|c| c.name.clone())),
            _ => {}
        });
        let mut found = false;
        walk(
            body,
            &mut |e| {
                if let ExprKind::Local(n) = &e.kind {
                    found |= !own.contains(n) && self.inside.contains(n);
                }
            },
            &mut |_| {},
        );
        found
    }

    /// `scope.spawn(|| ..)`.
    pub fn spawned(&mut self, e: &Expr, function: &Expr) -> String {
        let all = BTreeSet::from(["java.lang.Throwable".to_string()]);
        let (values, panics) = self.leaving(function_body(function), &all);
        let machine = |c: &String| self.p.failures.values().any(|m| m == c);
        if !values.iter().chain(&panics).all(machine) {
            // Who starts it goes on as if nothing had been, or sees another failure.
            return self.error("a thread that can fail");
        }
        let name = crate::thread_names::of(function).map(|name| {
            let text = self.text_of(name);
            match text.trim_start_matches('&') {
                owned if owned.starts_with("format!(") || owned.ends_with(".to_string()") => {
                    owned.to_string()
                }
                _ => format!("{text}.to_string()"),
            }
        });
        let function = &crate::thread_names::without(function);
        let nothing = matches!(&e.ty, Type::Task(of) if **of == Type::Void);
        let word = if self.takes(function) { "move " } else { "" };
        let kind = if nothing { Inline::Effect } else { Inline::Own };
        let (_, body) = self.inline(function, &[], false, kind);
        match name {
            Some(name) => format!(
                "thread::Builder::new().name({name}).spawn_scoped(scope, {word}|| {}).unwrap()",
                body.code
            ),
            None => format!("scope.spawn({word}|| {})", body.code),
        }
    }

    /// Two parts of the same work, which run at once where there is a thread for the second one.
    pub fn at_once(&mut self, e: &Expr, functions: &[Expr]) -> String {
        let all = BTreeSet::from(["java.lang.Throwable".to_string()]);
        let kind = if e.ty == Type::Void { Inline::Effect } else { Inline::Own };
        let mut parts = Vec::new();
        for f in functions {
            let (values, panics) = self.leaving(function_body(f), &all);
            let machine = |c: &String| self.p.failures.values().any(|m| m == c);
            if !values.iter().chain(&panics).all(machine) {
                return self.error("work of several threads that can fail");
            }
            let (_, body) = self.inline(f, &[], false, kind);
            parts.push(format!("|| {}", body.code));
        }
        format!("rayon::join({})", parts.join(", "))
    }

    /// What happens to a number that threads share, or to one that could be.
    pub fn atomic(&mut self, name: &str, args: &[Expr], effect: bool) -> String {
        const ORDER: &str = super::items::ATOMIC_ORDER;
        let at = self.container(&args[0], false);
        let at = tight(&at.code, at.prec, ATOM);
        let number = |g: &mut Self, i: usize| g.prim(&args[i]);
        match name {
            "atomic.load" => format!("{at}.load({ORDER})"),
            "atomic.store" => format!("{at}.store({}, {ORDER})", number(self, 1).0),
            "atomic.swap" => format!("{at}.swap({}, {ORDER})", number(self, 1).0),
            "atomic.exchange" => {
                let (from, to) = (number(self, 1).0, number(self, 2).0);
                format!("{at}.compare_exchange({from}, {to}, {ORDER}, {ORDER}).is_ok()")
            }
            "atomic.add" | "atomic.sub" | "atomic.added" | "atomic.taken" => {
                let by = number(self, 1);
                let more = matches!(name, "atomic.add" | "atomic.added");
                let (word, sign) = if more { ("fetch_add", '+') } else { ("fetch_sub", '-') };
                if effect || matches!(name, "atomic.add" | "atomic.sub") {
                    return format!("{at}.{word}({}, {ORDER})", by.0);
                }
                if super::ops::is_name(&by.0) || by.0.parse::<i64>().is_ok_and(|n| n >= 0) {
                    return format!("{at}.{word}({0}, {ORDER}) {sign} {0}", by.0);
                }
                let name = self.free_name("by");
                format!("{{\nlet {name} = {};\n{at}.{word}({name}, {ORDER}) {sign} {name}\n}}", by.0)
            }
            "atomic.update" | "atomic.updated" => {
                let ty = self.f.arg(self.f.of(&args[1]), 0);
                let (value, body) = self.inline(&args[1], &[(ty, Mode::Own)], false, Inline::Own);
                if effect || name == "atomic.update" {
                    return format!("{at}.update({ORDER}, {ORDER}, |{value}| {})", body.code);
                }
                let new = self.free_name("new");
                let change = format!("|{value}| {{\n{new} = {};\n{new}\n}}", body.code);
                format!("{{\nlet mut {new} = 0;\n{at}.update({ORDER}, {ORDER}, {change});\n{new}\n}}")
            }
            "atomic.join" | "atomic.joined" => {
                let (word, after) = match joined_by(&args[2]) {
                    Some("math.max") => ("fetch_max", "max"),
                    Some("math.min") => ("fetch_min", "min"),
                    _ => {
                        return self
                            .error("a number that threads share, joined by a function of the program's");
                    }
                };
                let by = number(self, 1);
                let done = format!("{at}.{word}({}, {ORDER})", by.0);
                if effect || name == "atomic.join" { done } else { format!("{done}.{after}({})", by.0) }
            }
            _ => self.error(format!("the operation {name}")),
        }
    }
}

/// The local that the statement gives a value.
fn gives_local(s: &Stmt) -> Option<(&str, &Expr)> {
    let StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) = &s.kind else { return None };
    if let ExprKind::Local(n) = &target.kind { Some((n, value)) } else { None }
}

fn function_body(f: &Expr) -> &[Stmt] {
    if let ExprKind::Lambda { body, .. } = &f.kind { body } else { &[] }
}

/// The operation that the function gives of its two parameters, if it does no more.
fn joined_by(f: &Expr) -> Option<&str> {
    let ExprKind::Lambda { params, body, .. } = &f.kind else { return None };
    let ([a, b], [Stmt { kind: StmtKind::Return(Some(e)), .. }]) = (&params[..], &body[..]) else {
        return None;
    };
    let ExprKind::Op(name, args) = &e.kind else { return None };
    let is = |e: &Expr, q: &Param| matches!(&e.kind, ExprKind::Local(n) if *n == q.name);
    matches!(&args[..], [x, y] if is(x, a) && is(y, b)).then_some(name)
}
