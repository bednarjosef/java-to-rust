//! `try`: a `match` on the `Result` of the one call that can fail, or of a closure around the body,
//! in which `?` hands a failure on.

use super::body::{Ret, Tail, diverges};
use super::exceptions::Fate;
use super::expr::*;
use super::*;
use std::cell::{Cell, RefCell};

/// A way out of a part of a function, but with a value or a failure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Exit {
    /// To what comes after the part.
    On,
    Return,
    /// To the loop of this label, or the one around, and whether that goes on.
    Jump(Option<String>, bool),
}

/// How a closure around a part of a function says which way that is left.
#[derive(Clone, Debug, Default)]
pub struct Exits {
    /// Some way through it gives a value.
    value: bool,
    /// That is one of a match, not of a `return`.
    yields: bool,
    others: Vec<Exit>,
    /// The label of the loop around.
    around: Option<String>,
    /// That loop's next round comes after the closure.
    next: bool,
    /// The locals from outside that get their first value in it, which it gives.
    first: Vec<String>,
}

impl Exits {
    pub fn value(&self, v: &str) -> String {
        match self.others.len() {
            0 => v.to_string(),
            1 => format!("Some({v})"),
            _ => format!("ControlFlow::Break({v})"),
        }
    }

    /// Whether all that it says is that nothing failed.
    fn is_unit(&self) -> bool {
        !self.value && self.others.len() < 2 && self.first.is_empty()
    }

    pub fn gives_value(&self) -> bool {
        self.value && !self.yields
    }

    pub fn other(&self, exit: &Exit) -> String {
        let exit = self.known(exit.clone());
        let i = self.others.iter().position(|e| *e == exit).unwrap_or_default();
        match (self.value, self.others.len()) {
            (false, 0 | 1) => "()".to_string(),
            (true, 0 | 1) => "None".to_string(),
            (true, _) => format!("ControlFlow::Continue({i})"),
            (false, 2) if i == 0 => "ControlFlow::Continue(())".to_string(),
            (false, 2) => "ControlFlow::Break(())".to_string(),
            (false, _) => i.to_string(),
        }
    }

    fn ty(&self, value: &str) -> String {
        match (self.value, self.others.len()) {
            (true, 0) => value.to_string(),
            (true, 1) => format!("Option<{value}>"),
            (true, _) => format!("ControlFlow<{value}, u8>"),
            (false, 0 | 1) => "()".to_string(),
            (false, 2) => "ControlFlow<()>".to_string(),
            (false, _) => "u8".to_string(),
        }
    }

    /// The exit under the one name that it has here.
    fn known(&self, exit: Exit) -> Exit {
        match exit {
            Exit::Jump(label, again) => {
                let label = label.filter(|l| self.around.as_ref() != Some(l));
                if self.next && again && label.is_none() { Exit::On } else { Exit::Jump(label, again) }
            }
            exit => exit,
        }
    }

    fn add(&mut self, exit: Exit) {
        let exit = self.known(exit);
        if !self.others.contains(&exit) {
            self.others.push(exit);
        }
    }
}

/// Collects the `return`s, the jumps and the values that leave a part of a function.
struct Ways<'a>(RefCell<Vec<&'a Stmt>>);

impl<'a> Ways<'a> {
    fn out_of(body: &'a [Stmt]) -> Vec<&'a Stmt> {
        let ways = Ways(RefCell::default());
        body.iter().for_each(|s| ways.stmt(s, &[], false));
        ways.0.into_inner()
    }

    /// `inner`: what a jump can go to within the part, and whether that is a loop. `matched`: there
    /// is a match within the part whose value a `yield` gives.
    fn stmt(&self, s: &'a Stmt, inner: &[(bool, Option<&'a str>)], matched: bool) {
        let leaves = match &s.kind {
            StmtKind::Return(_) => true,
            StmtKind::Yield(_) => !matched,
            StmtKind::Break(None) | StmtKind::Continue(None) => !inner.iter().any(|i| i.0),
            StmtKind::Break(l) | StmtKind::Continue(l) => !inner.iter().any(|i| i.1 == l.as_deref()),
            _ => false,
        };
        if leaves {
            self.0.borrow_mut().push(s);
        }
        let mut within = inner.to_vec();
        match &s.kind {
            StmtKind::Loop { label, .. } | StmtKind::Each { label, .. } => {
                within.push((true, label.as_deref()))
            }
            StmtKind::Labeled { label, .. } => within.push((false, Some(label))),
            _ => {}
        }
        stmt_children(s, &mut |e| self.expr(e, &within, matched), &mut |s| self.stmt(s, &within, matched));
    }

    fn expr(&self, e: &'a Expr, inner: &[(bool, Option<&'a str>)], matched: bool) {
        let matched = match &e.kind {
            ExprKind::Lambda { .. } => return,
            ExprKind::Match { .. } => matched || e.ty != Type::Void,
            _ => matched,
        };
        children(e, &mut |e| self.expr(e, inner, matched), &mut |s| self.stmt(s, inner, matched));
    }
}

/// Whether nothing but its end and a failure leaves the body.
pub fn stays(body: &[Stmt]) -> bool {
    Ways::out_of(body).is_empty()
}

/// What stands for the body of a `try`: an expression that gives a `Result`, and what to do with
/// each thing that it can give where nothing failed.
struct Attempt {
    result: String,
    /// It is an `Option`: what failed is of no use to anything.
    option: bool,
    exits: Exits,
    done: Vec<(String, String)>,
    /// Something in it does hand a failure on, now that it is written.
    fails: bool,
}

impl Attempt {
    /// Whether nothing is left to do where nothing failed.
    fn quiet(&self) -> bool {
        self.done.iter().all(|(_, code)| code.is_empty())
    }
}

type Classes = BTreeSet<String>;

impl Gen<'_> {
    pub fn try_(
        &mut self,
        resources: &[Resource],
        body: &[Stmt],
        catches: &[Catch],
        last: &[Stmt],
        tail: &Tail,
    ) -> String {
        if !resources.is_empty() {
            return self.resources(resources, body, catches, last, tail);
        }
        if !last.is_empty() {
            // Whatever happens inside, `last` runs after it.
            let inner = [Stmt {
                line: self.line,
                kind: StmtKind::Try {
                    resources: Vec::new(),
                    body: body.to_vec(),
                    catches: catches.to_vec(),
                    last: Vec::new(),
                },
            }];
            let inner: &[Stmt] = if catches.is_empty() { body } else { &inner };
            return self.finally(inner, last, tail);
        }
        if catches.is_empty() {
            return self.block(body, tail);
        }
        let classes: Classes = catches.iter().flat_map(|c| c.classes.iter().cloned()).collect();
        let (raised, panics) = self.leaving(body, &classes);
        if raised.is_empty() && panics.is_empty() {
            // Nothing in it fails in a way that is caught here.
            let code = self.block(body, tail);
            return format!("{{\n{code}}}");
        }
        let mut left: Classes = raised.union(&panics).cloned().collect();
        let direct = if panics.is_empty() { self.direct(body, &classes, tail) } else { None };
        let mut attempt = match direct {
            Some(attempt) => attempt,
            None => {
                let attempt = self.attempt(body, classes, &panics, tail);
                if !attempt.fails {
                    let code = self.block(body, tail);
                    return format!("{{\n{code}}}");
                }
                if attempt.result.contains('\n') {
                    let name = self.free_name("outcome");
                    self.pre.push_str(&format!("let {name} = {};\n", attempt.result));
                    Attempt { result: name, ..attempt }
                } else {
                    attempt
                }
            }
        };
        self.helpers.insert("Error");
        self.kinds.extend(left.iter().cloned());
        // The arms: which failure, then what to do.
        let mut arms: Vec<(String, String)> = Vec::new();
        for c in catches {
            let mine: Vec<String> =
                left.iter().filter(|k| c.classes.iter().any(|x| self.p.extends(k, x))).cloned().collect();
            if mine.is_empty() {
                continue;
            }
            left.retain(|k| !mine.contains(k));
            arms.push(self.handler(c, &mine, left.is_empty(), tail));
        }
        if !left.is_empty() {
            let fate = self.fate_of(&left);
            arms.push(("Err(e)".into(), self.raise("e".to_string(), None, fate, false)));
        }
        if let [(pattern, handler)] = &arms[..] {
            if pattern == "Err(_)" {
                (attempt.result, attempt.option) = without_error(attempt.result);
                if let [(given, done)] = &attempt.done[..]
                    && let Some(code) = or_else(&attempt.result, given, done, handler)
                {
                    return code;
                }
            }
            if attempt.quiet() {
                let test = match (pattern.as_str(), attempt.option) {
                    ("Err(_)", true) => format!("{}.is_none()", attempt.result),
                    ("Err(_)", false) => format!("{}.is_err()", attempt.result),
                    _ => format!("let {pattern} = {}", attempt.result),
                };
                return format!("if {test} {{\n{handler}}}");
            }
        }
        let good = if attempt.option { "Some" } else { "Ok" };
        let mut code = format!("match {} {{\n", attempt.result);
        for (given, done) in &attempt.done {
            code.push_str(&arm(&format!("{good}({given})"), done));
        }
        for (pattern, handler) in &arms {
            code.push_str(&arm(if attempt.option { "None" } else { pattern }, handler));
        }
        code + "}"
    }

    /// The arm for one `catch`, of these classes. `all`: no failures but them are left.
    fn handler(&mut self, c: &Catch, mine: &[String], all: bool, tail: &Tail) -> (String, String) {
        let ty = self.f.locals[&(self.method.clone(), c.name.clone())];
        let locals = self.locals.clone();
        let rust = self.declare(&c.name, Local { declared: true, ..Local::new("", Mode::Own, ty) });
        // What only asks for the message of one kind takes that alone out of the failure.
        let alone = match mine {
            [kind] if !all && only_message(&c.body, &c.name) => self.message_pattern(kind),
            _ => None,
        };
        if let Some((name, null, _)) = &alone {
            self.names_used.insert(name.clone());
            self.messages.insert(c.name.clone(), (name.clone(), *null));
        }
        self.caught.insert(c.name.clone(), mine.to_vec());
        if asked_once(&c.body, &c.name) {
            self.asked_once.insert(c.name.clone());
        }
        let handler = self.block(&c.body, tail);
        self.asked_once.remove(&c.name);
        self.caught.remove(&c.name);
        self.messages.remove(&c.name);
        self.locals = locals;
        if let Some((name, _, pattern)) = alone {
            self.names_used.remove(&name);
            if mentions(&handler, &name) {
                return (format!("Err({pattern})"), handler);
            }
        }
        let used = mentions(&handler, &rust);
        let word = self.mut_word(&c.name);
        let pattern = if all {
            if used { format!("{word}{rust}") } else { "_".into() }
        } else {
            let kinds: Vec<String> = mine.iter().map(|k| self.kind_pattern(k)).collect();
            match (&kinds[..], used) {
                (_, false) => kinds.join(" | "),
                ([one], true) => format!("{word}{rust} @ {one}"),
                _ => format!("{word}{rust} @ ({})", kinds.join(" | ")),
            }
        };
        (format!("Err({pattern})"), handler)
    }

    /// `match f(x) { Ok(n) => rest, .. }` for a body in which only one call can fail. What comes
    /// before it goes before the match, and what comes after it into the arm.
    fn direct(&mut self, body: &[Stmt], classes: &Classes, tail: &Tail) -> Option<Attempt> {
        let at = body.iter().position(|s| self.fails(std::slice::from_ref(s), classes))?;
        let (lead, after) = (&body[..at], &body[at + 1..]);
        if self.fails(after, classes) {
            return None;
        }
        let s = &body[at];
        let (StmtKind::Let { init: Some(e), .. }
        | StmtKind::Expr(e)
        | StmtKind::Return(Some(e))
        | StmtKind::Yield(e)) = &s.kind
        else {
            return None;
        };
        let known = (self.locals.clone(), self.narrow.clone(), self.aliases.clone());
        let outer = std::mem::take(&mut self.pre);
        let mut before = self.stmts(lead, &Tail::None);
        let core = format!("({}", e.id);
        let mut rest = e.clone();
        let call = self.take_failing(&mut rest, &core, classes);
        let whole = matches!(rest.kind, ExprKind::Local(_));
        let valued =
            call.ty != Type::Void && !matches!(call.kind, ExprKind::Assign { .. } | ExprKind::Update { .. });
        let errors = self.errors.clone();
        let exits = Exits { others: vec![Exit::On], ..Exits::default() };
        self.around.push(Around::Closure { catches: classes.clone(), exits });
        let mut found = None;
        if whole && let StmtKind::Let { name, .. } = &s.kind {
            let kept = (self.locals.clone(), self.pre.clone());
            let (code, taken) = self.stmt(s, after, &Tail::None);
            found = named_call(&code).filter(|_| taken == 0 && self.locals.contains_key(name));
            if found.is_none() {
                (self.locals, self.pre) = kept;
            }
        } else if whole && !valued {
            let code = self.effect(&call);
            found = the_call(&code).map(|c| (c.to_string(), "()".to_string()));
        }
        // What stands for the statement once the call has given its value.
        let mut then = Vec::new();
        if found.is_none() && valued {
            let v = self.val(&call, false);
            let sign = ["&mut ", "&", "*"].into_iter().find(|p| v.code.starts_with(p)).unwrap_or_default();
            if let Some(code) = the_call(&v.code[sign.len()..]) {
                let name = self.free_name("value");
                let local = Local { null: v.null, boxed: v.boxed, ..Local::new("", v.mode, v.ty) };
                let local = Local { rust: format!("{sign}{name}"), declared: true, ..local };
                self.locals.insert(core.clone(), local);
                found = Some((code.to_string(), name));
                let kind = match &s.kind {
                    StmtKind::Let { name, ty, .. } => {
                        StmtKind::Let { name: name.clone(), ty: ty.clone(), init: Some(rest) }
                    }
                    StmtKind::Return(_) => StmtKind::Return(Some(rest)),
                    StmtKind::Yield(_) => StmtKind::Yield(rest),
                    _ => StmtKind::Expr(rest),
                };
                if !(whole && matches!(kind, StmtKind::Expr(_))) {
                    then.push(Stmt { line: s.line, kind });
                }
            }
        }
        self.around.pop();
        before.push_str(&std::mem::replace(&mut self.pre, outer));
        let done = found.filter(|_| !before.contains('?')).map(|(call, name)| {
            then.extend_from_slice(after);
            let code = self.stmts(&then, tail);
            let word = self.mut_word(&core);
            let given = if name == "()" || mentions(&code, name.trim_start_matches("mut ")) {
                format!("{word}{name}")
            } else {
                "_".to_string()
            };
            let done = vec![(given, code)];
            Attempt { result: call, option: false, exits: Exits::default(), done, fails: true }
        });
        (self.locals, self.narrow, self.aliases) = known;
        if done.is_some() {
            self.pre.push_str(&before);
        } else {
            self.errors = errors;
        }
        done
    }

    fn fails(&self, body: &[Stmt], classes: &Classes) -> bool {
        let (raised, panics) = self.leaving(body, classes);
        !raised.is_empty() || !panics.is_empty()
    }

    /// Takes the innermost part of `e` that holds all that can fail in it, and leaves the local
    /// `name` in its place. Everything that is worked out before it keeps its value.
    fn take_failing(&self, e: &mut Expr, name: &str, classes: &Classes) -> Expr {
        let fails = |e: &Expr| self.fails(&[Stmt { line: e.line, kind: StmtKind::Expr(e.clone()) }], classes);
        let whole = matches!(
            e.kind,
            ExprKind::Lambda { .. } | ExprKind::Match { .. } | ExprKind::Cond { .. } | ExprKind::Logic { .. }
        );
        if !whole {
            let mut parts = Vec::new();
            children(e, &mut |e| parts.push(e), &mut |_| {});
            let at = parts.iter().position(|e| fails(e));
            // The place that is assigned is looked for last.
            let place = matches!(e.kind, ExprKind::Assign { .. } | ExprKind::Update { .. });
            let at = at.filter(|at| !(place && *at == 0));
            if let Some(at) = at
                && parts[..at].iter().all(|a| {
                    constant(a) || crate::infer::pure(a) && !self.plan.touches.ordered(self.p, a, parts[at])
                })
            {
                let mut i = 0;
                let mut part = None;
                let mut without = e.clone();
                children_mut(
                    &mut without,
                    &mut |e| {
                        if i == at {
                            part = Some(e.clone());
                            // Without its id: that the value can be missing is a failure of the part.
                            *e = Expr { id: 0, kind: ExprKind::Null, ..e.clone() };
                        }
                        i += 1;
                    },
                    &mut |_| {},
                );
                if part.is_some_and(|p| p.ty != Type::Void) && !fails(&without) {
                    let mut i = 0;
                    let mut taken = None;
                    children_mut(
                        e,
                        &mut |e| {
                            if i == at {
                                taken = Some(self.take_failing(e, name, classes));
                            }
                            i += 1;
                        },
                        &mut |_| {},
                    );
                    return taken.expect("found above");
                }
            }
        }
        let kind = std::mem::replace(&mut e.kind, ExprKind::Null);
        let taken = Expr { kind, ..e.clone() };
        e.kind = ExprKind::Local(name.to_string());
        taken
    }

    /// `last` runs after `inner`, whatever happens in there.
    fn finally(&mut self, inner: &[Stmt], last: &[Stmt], tail: &Tail) -> String {
        // A resource is closed: a failure of that goes into the one that was there before it.
        let closing = matches!(last, [Stmt { kind: StmtKind::Expr(Expr { kind: ExprKind::Op(n, _), .. }), .. }] if n == "close");
        let last = &self.closing(last);
        let any = Classes::from([crate::failures::ANY.to_string()]);
        let catches = if crate::failures::shows(self.p, last) { any.clone() } else { Classes::new() };
        let (raised, panics) = self.leaving(inner, &catches);
        if raised.is_empty() && panics.is_empty() {
            return self.finally_calm(inner, last, tail);
        }
        let mut left: Classes = raised.union(&panics).cloned().collect();
        let catches = if catches.is_empty() { left.clone() } else { catches };
        let attempt = self.attempt(inner, catches, &panics, tail);
        if !attempt.fails {
            return self.finally_calm(inner, last, tail);
        }
        self.helpers.insert("Error");
        self.kinds.extend(left.iter().cloned());
        let name = self.free_name("outcome");
        self.names_used.insert(name.clone());
        let (closed, panics) = if closing { self.leaving(last, &any) } else { Default::default() };
        let mut result = name.clone();
        if closed.is_empty() && panics.is_empty() {
            let after = self.block(last, &Tail::None);
            self.names_used.remove(&name);
            if diverges(last) {
                // It leaves in a way of its own, whatever came before.
                return format!("let _ = {};\n{after}", attempt.result);
            }
            self.pre.push_str(&format!("let {name} = {};\n{after}", attempt.result));
        } else {
            left.extend(closed);
            left.extend(panics.iter().cloned());
            self.kinds.extend(left.iter().cloned());
            let close = self.attempt(last, any, &panics, &Tail::None).result;
            self.names_used.remove(&name);
            let closed = self.free_name("closed");
            self.pre.push_str(&format!("let {name} = {};\nlet {closed} = {close};\n", attempt.result));
            result = if self.asks("exc.suppressed") {
                self.helpers.insert("with_closed");
                format!("with_closed({name}, {closed})")
            } else if attempt.exits.is_unit() {
                format!("{name}.and({closed})")
            } else {
                format!("{name}.and_then(|done| {closed}.map(|()| done))")
            };
        }
        let fate = self.fate_of(&left);
        self.done_or_failed(&result, fate, &attempt.exits, tail)
    }

    /// The same, where nothing fails in `inner`.
    fn finally_calm(&mut self, inner: &[Stmt], last: &[Stmt], tail: &Tail) -> String {
        // Every way through gives a value: `last` runs once it is there.
        if matches!(tail, Tail::Return)
            && let Ret::Value(ty) = self.ret
            && let Some(inner) = giving(inner)
            && !diverges(last)
        {
            let label = self.fresh_label("value");
            self.yields.push((label.clone(), false, ty, self.around.len()));
            let (locals, narrow, aliases) = (self.locals.clone(), self.narrow.clone(), self.aliases.clone());
            let code = self.block(&inner, &Tail::Yield(ty));
            let used = self.yields.pop().is_some_and(|y| y.1);
            self.leave_known(narrow, aliases);
            self.locals = locals;
            let name = self.free_name("result");
            self.names_used.insert(name.clone());
            let after = self.block(last, &Tail::None);
            let code = if used { format!("'{label}: {{\n{code}}}") } else { peel(&code) };
            let gives = self.leave_with(&name, true);
            return format!("let {name} = {code};\n{after}{gives}");
        }
        if matches!(tail, Tail::Assign(_)) {
            let code = self.block(inner, tail);
            let name = self.free_name("value");
            self.names_used.insert(name.clone());
            let after = self.block(last, &Tail::None);
            self.names_used.remove(&name);
            return format!("{{\nlet {name} = {};\n{after}{name}\n}}", peel(&code));
        }
        self.around.push(Around::Finally(last.to_vec()));
        let code = self.block(inner, &Tail::None);
        self.around.pop();
        let after = if diverges(inner) { String::new() } else { self.block(last, &Tail::None) };
        if matches!(tail, Tail::Return) && diverges(inner) { without_return(code) } else { code + &after }
    }

    /// Goes on with what a `Result` holds, or hands its failure on.
    fn done_or_failed(&mut self, result: &str, fate: Fate, exits: &Exits, tail: &Tail) -> String {
        let value = match fate {
            Fate::Value => {
                self.handed += 1;
                format!("{result}?")
            }
            Fate::End => {
                self.panics = true;
                format!("{result}.unwrap()")
            }
            Fate::Carried | Fate::Bare => format!("{result}.unwrap_or_else(|error| panic_any(error))"),
        };
        if exits.gives_value() && exits.others.is_empty() && self.last_steps().is_empty() {
            let code = self.leave_with(&value, matches!(tail, Tail::Return));
            // What is a `Result` already is given as it is.
            return if fate == Fate::Value {
                code.replacen(&format!("Ok({value})"), result, 1)
            } else {
                code
            };
        }
        let mut done = self.done(exits, tail);
        if let [(given, code)] = &done[..] {
            return match code.as_str() {
                "" => format!("{value};"),
                "value" => value,
                code if given == "value" => match code.strip_suffix(" = value;") {
                    Some(place) => format!("{place} = {value};"),
                    None => format!("let {given} = {value};\n{code}"),
                },
                code => format!("{value};\n{code}"),
            };
        }
        if done.len() == 2 && done[1].1.is_empty() {
            let (given, code) = done.swap_remove(0);
            if given == "ControlFlow::Break(())" {
                return format!("if {value}.is_break() {{\n{code}\n}}");
            }
            return format!("if let {given} = {value} {{\n{code}\n}}");
        }
        let arms: String = done.iter().map(|(given, code)| arm(given, code)).collect();
        format!("match {value} {{\n{arms}}}")
    }

    /// The steps that `last` is: a resource that is missing is not closed.
    fn closing(&self, last: &[Stmt]) -> Vec<Stmt> {
        let [Stmt { line, kind: StmtKind::Expr(Expr { kind: ExprKind::Op(name, args), .. }) }] = last else {
            return last.to_vec();
        };
        if name != "close" {
            return last.to_vec();
        }
        let close = Stmt { line: *line, kind: StmtKind::Expr(args[0].clone()) };
        match args.get(1) {
            Some(Expr { kind: ExprKind::Binary { l, .. }, .. }) if !self.f.null(self.f.of(l)) => vec![close],
            Some(there) => {
                let kind = StmtKind::If { c: there.clone(), t: vec![close], e: Vec::new() };
                vec![Stmt { line: *line, kind }]
            }
            None => vec![close],
        }
    }

    /// The body of a `try` as a call that gives a `Result`: a closure, or the one call that it is.
    fn attempt(&mut self, body: &[Stmt], catches: Classes, panics: &Classes, tail: &Tail) -> Attempt {
        let mut exits = self.exits(body, tail);
        let started;
        let mut body = body;
        if exits.is_unit() && !diverges(body) && stays(body) {
            (exits.first, started) = self.starts(body);
            body = &started;
        }
        let (locals, narrow, aliases) = (self.locals.clone(), self.narrow.clone(), self.aliases.clone());
        let mut first = Vec::new();
        let outer = std::mem::take(&mut self.pre);
        let handed = self.handed;
        self.around.push(Around::Closure { catches, exits: exits.clone() });
        let mut code = String::new();
        match (tail, body.split_last()) {
            // Its last statement is a value.
            (Tail::Yield(_) | Tail::Assign(_), Some((last, before))) if exits.yields && !leaves(last) => {
                let to = self.given(&exits, tail);
                code.push_str(&self.stmts(before, &Tail::None));
                let v = match (&last.kind, tail) {
                    (StmtKind::Yield(e), _) => self.own_first(e, to),
                    (StmtKind::Expr(Expr { kind: ExprKind::Assign { value, .. }, .. }), Tail::Assign(_)) => {
                        self.own_first(value, to)
                    }
                    _ => {
                        self.line = last.line;
                        let v = self.stmt(last, &[], tail).0;
                        peel(&v)
                    }
                };
                code.push_str(&std::mem::take(&mut self.pre));
                match v.strip_suffix('?') {
                    // It is the `Result` that is wanted.
                    Some(result) if exits.others.is_empty() && is_outcome(result) => {
                        self.handed += 1;
                        code.push_str(&format!("{result}\n"));
                    }
                    _ => code.push_str(&format!("Ok({})\n", exits.value(&v))),
                }
            }
            _ if diverges(body) => {
                code.push_str(&self.stmts(body, &Tail::Return));
                code = without_return(code);
            }
            _ => {
                let next = if exits.next { Tail::Next } else { Tail::None };
                code.push_str(&self.stmts(body, &next));
                let mut now = Vec::new();
                for core in &exits.first {
                    let l = self.locals[core].clone();
                    if l.mode != Mode::Own && !self.is_copy(l.ty) {
                        self.d.repair(Repair::Own(self.method.clone(), core.clone()));
                    }
                    // The code knows by now that it is there.
                    now.push(match self.narrow.get(core) {
                        Some(there) if l.null && !there.null => format!("Some({})", there.rust),
                        _ => l.rust.clone(),
                    });
                    first.push((l.rust, self.ty(l.ty)));
                }
                let given = match &now[..] {
                    [] => exits.other(&Exit::On),
                    now => one_or_all(now.iter().map(String::as_str)),
                };
                code.push_str(&format!("Ok({given})\n"));
            }
        }
        self.around.pop();
        self.pre = outer;
        self.leave_known(narrow, aliases);
        self.locals = locals;
        let done = self.done(&exits, tail);
        if panics.is_empty() {
            let only = code.strip_prefix("Ok(").and_then(|c| c.strip_suffix(")\n")).or_else(|| {
                let unit = matches!(body, [Stmt { kind: StmtKind::Expr(e), .. }] if e.ty == Type::Void);
                code.strip_suffix(";\nOk(())\n").filter(|_| unit)
            });
            if let Some(call) = only.and_then(the_call) {
                return Attempt { result: call.to_string(), option: false, exits, done, fails: true };
            }
        }
        let fails =
            !panics.is_empty() || self.handed > handed || code.contains(['?']) || code.contains("Err(");
        let value = if exits.value { self.value_type(&exits, tail) } else { String::new() };
        let ty = match &first[..] {
            [] => exits.ty(&value),
            types => one_or_all(types.iter().map(|n| n.1.as_str())),
        };
        let result = if panics.is_empty() {
            format!("(|| -> Result<{ty}, {}> {{\n{code}}})()", self.error_type())
        } else {
            // What a panic carries is told from the text of one of Rust's own.
            self.tell();
            self.guards = true;
            self.helpers.insert("guard");
            let (starts, errors) = self.guard_kinds(panics);
            format!("guard(&[{starts}], &[{errors}], || -> Result<{ty}, Error> {{\n{code}}})")
        };
        Attempt { result, option: false, exits, done, fails }
    }

    /// The locals that have no value yet and get one in the body, each from a statement of its own
    /// before anything reads it, and the body with locals of its own for them.
    pub fn starts(&self, body: &[Stmt]) -> (Vec<String>, Vec<Stmt>) {
        let mut names = Vec::new();
        let mut out = Vec::with_capacity(body.len());
        for (i, s) in body.iter().enumerate() {
            let mut s = s.clone();
            let mut found = Vec::new();
            walk_stmt(
                &s,
                &mut |e| {
                    if let ExprKind::Assign { target, .. } = &e.kind
                        && let ExprKind::Local(n) = &target.kind
                        && self.locals.get(n).is_some_and(|l| !l.declared && l.mode == Mode::Own)
                        && !names.contains(n)
                        && !super::body::uses(&body[..i], n)
                    {
                        found.push((n.clone(), target.ty.clone()));
                    }
                },
                &mut |_| {},
            );
            for (name, ty) in found {
                let whole = surely_assigns(&s, &name);
                let line = s.line;
                s = match s.kind {
                    StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. })
                        if matches!(&target.kind, ExprKind::Local(n) if *n == name)
                            && !super::body::mentions_local(&value, &name) =>
                    {
                        names.push(name.clone());
                        Stmt { line, kind: StmtKind::Let { name, ty, init: Some(*value) } }
                    }
                    kind => {
                        if whole && !names.contains(&name) {
                            names.push(name.clone());
                            out.push(Stmt { line, kind: StmtKind::Let { name, ty, init: None } });
                        }
                        Stmt { line, kind }
                    }
                };
            }
            out.push(s);
        }
        (names, out)
    }

    /// The value of `e`, with what has to come before it in front of the statement.
    fn own_first(&mut self, e: &Expr, to: Ty) -> String {
        self.top = true;
        let v = self.own(e, to);
        self.top = false;
        v
    }

    /// The type of the value that a `yield` in the part gives.
    fn given(&self, _exits: &Exits, tail: &Tail) -> Ty {
        match tail {
            Tail::Yield(ty) => *ty,
            Tail::Assign(n) => self.f.locals[&(self.method.clone(), n.clone())],
            _ => self.yields.last().expect("a value is given to a match").2,
        }
    }

    fn value_type(&mut self, exits: &Exits, tail: &Tail) -> String {
        if exits.yields {
            let ty = self.given(exits, tail);
            self.ty(ty)
        } else {
            self.ret_type()
        }
    }

    /// The ways out of the body of a `try`, but its failures.
    fn exits(&mut self, body: &[Stmt], tail: &Tail) -> Exits {
        let around = self.around.iter().rev().find_map(|a| match a {
            Around::Loop { label, .. } => Some(label.clone()),
            _ => None,
        });
        let mut out =
            Exits { around: around.flatten(), next: matches!(tail, Tail::Next), ..Exits::default() };
        let gives = matches!(self.ret, Ret::Value(_) | Ret::Lent(_) | Ret::Ordering | Ret::Display);
        let assigns = matches!(tail, Tail::Assign(_));
        if !diverges(body) && !assigns {
            out.others.push(Exit::On);
        }
        let mut returns = false;
        out.yields = assigns;
        for s in Ways::out_of(body) {
            match &s.kind {
                StmtKind::Return(Some(_)) if gives => returns = true,
                StmtKind::Return(_) => out.add(Exit::Return),
                StmtKind::Break(l) => out.add(Exit::Jump(l.clone(), false)),
                StmtKind::Continue(l) => out.add(Exit::Jump(l.clone(), true)),
                _ => out.yields = true,
            }
        }
        if returns && out.yields {
            self.error("a try in a match that gives a value, out of which the function returns, too");
        }
        out.value = returns || out.yields;
        out
    }

    /// What to do for each thing that the closure around a part gives.
    fn done(&mut self, exits: &Exits, tail: &Tail) -> Vec<(String, String)> {
        let mut out = Vec::new();
        if exits.value {
            let code = match (exits.yields, tail) {
                (false, _) => self.leave_with("value", matches!(tail, Tail::Return)),
                (true, Tail::Yield(_) | Tail::Assign(_)) => "value".to_string(),
                (true, _) => {
                    let (label, used, _, depth) =
                        self.yields.last_mut().expect("a value is given to a match");
                    *used = true;
                    let (label, depth) = (label.clone(), *depth);
                    self.yielded(&label, "value".into(), depth)
                }
            };
            out.push((exits.value("value"), code));
        }
        let (on, off): (Vec<&Exit>, Vec<&Exit>) = exits.others.iter().partition(|e| **e == Exit::On);
        for exit in off.into_iter().chain(on) {
            if !exits.first.is_empty() {
                let names: Vec<String> = exits.first.iter().map(|n| self.locals[n].rust.clone()).collect();
                let code = format!("{} = value;", one_or_all(names.iter().map(String::as_str)));
                return vec![("value".to_string(), code)];
            }
            let code = match exit {
                Exit::On => String::new(),
                Exit::Return if matches!(self.ret, Ret::Made) => self.leave_with("this", false),
                Exit::Return => self.leave_with("", false),
                Exit::Jump(label, again) => self.jump(label.as_deref(), *again),
            };
            out.push((exits.other(exit), code));
        }
        // The last of several numbers stands for all others.
        if exits.others.len() > 2 || exits.value && exits.others.len() > 1 {
            let last = &mut out.last_mut().expect("just made").0;
            *last = if exits.value { "ControlFlow::Continue(_)".into() } else { "_".into() };
        }
        if out.is_empty() {
            let never = !matches!(tail, Tail::None | Tail::Next);
            out.push(("()".into(), if never { "unreachable!()".into() } else { String::new() }));
        }
        out
    }

    /// What the function that is being written returns.
    fn ret_type(&mut self) -> String {
        match self.ret {
            Ret::Value(t) => self.ty(t),
            Ret::Lent(t) => {
                let write = self.d.mutable_returns.contains(&self.group);
                self.loan_ty(t, self.f.null(t), write)
            }
            Ret::Ordering => "Ordering".to_string(),
            Ret::Display => "fmt::Result".to_string(),
            _ => "()".to_string(),
        }
    }

    /// How a guard knows the panics that Rust's own code raises, by what they begin with.
    fn guard_kinds(&mut self, panics: &BTreeSet<String>) -> (String, String) {
        let (mut starts, mut errors) = (Vec::new(), Vec::new());
        let mut known = |g: &mut Self, start: &str, class: &str| {
            let kind = g.kind_variant(class);
            let made = g.as_error(class);
            let made = made.strip_prefix(".map_err(").and_then(|m| m.strip_suffix(')')).unwrap_or(&kind);
            starts.push(format!("\"{start}\""));
            errors.push(made.to_string());
        };
        let bare = |g: &Self, class: &String| panics.contains(class) && g.failures.bare.contains(class);
        if let Some(class) = self.bare_index().filter(|c| bare(self, c)) {
            known(self, "index", &class);
        }
        let class = self.failure_class("Arithmetic");
        if bare(self, &class) {
            known(self, "attempt", &class);
        }
        let class = self.failure_class("Null");
        if bare(self, &class) {
            known(self, "called `Option", &class);
            if self.is_told(&class) {
                known(self, "Cannot ", &class);
            }
        }
        (starts.join(", "), errors.join(", "))
    }

    /// The failures that leave `body` as values and as panics, of those that `catches` or
    /// something further out can see.
    pub fn leaving(&self, body: &[Stmt], catches: &BTreeSet<String>) -> (BTreeSet<String>, BTreeSet<String>) {
        let group = |k: &MethodKey| self.group_of(k);
        let it = crate::failures::Program { p: self.p, f: self.f, group: &group };
        let mut around = self.catches().1;
        around.extend(catches.iter().cloned());
        let method = if self.function.is_some() { self.failing() } else { self.method.clone() };
        crate::failures::leaving(&it, &self.failures, &method, body, &around)
    }

    /// `try (R r = ..) { .. }`: the resource is closed after the body, however that ends.
    fn resources(
        &mut self,
        resources: &[Resource],
        body: &[Stmt],
        catches: &[Catch],
        last: &[Stmt],
        tail: &Tail,
    ) -> String {
        let (first, more) = resources.split_first().expect("asked with one");
        let line = self.line;
        let s = |kind| Stmt { line, kind };
        let inner = if more.is_empty() {
            body.to_vec()
        } else {
            vec![s(StmtKind::Try {
                resources: more.to_vec(),
                body: body.to_vec(),
                catches: Vec::new(),
                last: Vec::new(),
            })]
        };
        let whole = first.around(inner, line);
        if catches.is_empty() && last.is_empty() {
            let code = self.block(&whole, tail);
            return format!("{{\n{code}}}");
        }
        self.try_(&[], &whole, catches, last, tail)
    }
}

/// Whether `body` names the exception once, where it runs once at the most: it can be moved then.
fn asked_once(body: &[Stmt], name: &str) -> bool {
    let times = |body: &[Stmt]| {
        let mut n = 0;
        let is = |e: &Expr| matches!(&e.kind, ExprKind::Local(m) if m == name);
        walk(body, &mut |e| n += usize::from(is(e)), &mut |_| {});
        n
    };
    let again = Cell::new(false);
    walk(
        body,
        &mut |e| {
            if let ExprKind::Lambda { body, .. } = &e.kind {
                again.set(again.get() || times(body) > 0);
            }
        },
        &mut |s| {
            if let StmtKind::Loop { body, .. } | StmtKind::Each { body, .. } = &s.kind {
                again.set(again.get() || times(body) > 0);
            }
        },
    );
    times(body) == 1 && !again.get()
}

/// Whether all that `body` does with the exception `name` is to ask for its message.
fn only_message(body: &[Stmt], name: &str) -> bool {
    let (mut all, mut asked) = (0, 0);
    let is = |e: &Expr| matches!(&e.kind, ExprKind::Local(n) if n == name);
    walk(
        body,
        &mut |e| {
            all += usize::from(is(e));
            asked +=
                usize::from(matches!(&e.kind, ExprKind::Op(op, args) if op == "exc.message" && is(&args[0])));
        },
        &mut |_| {},
    );
    all > 0 && all == asked
}

/// `body` with a value given where it returned one, if it returns at the end of every way through
/// it and nowhere else, and leaves in no other way.
fn giving(body: &[Stmt]) -> Option<Vec<Stmt>> {
    let (last, rest) = body.split_last()?;
    let mut leaves = false;
    for s in rest {
        walk_stmt(s, &mut |_| {}, &mut |s| {
            leaves |= matches!(s.kind, StmtKind::Return(_) | StmtKind::Break(_) | StmtKind::Continue(_));
        });
    }
    if leaves {
        return None;
    }
    let kind = match &last.kind {
        StmtKind::Return(Some(e)) => StmtKind::Yield(e.clone()),
        StmtKind::If { c, t, e } => StmtKind::If { c: c.clone(), t: giving(t)?, e: giving(e)? },
        StmtKind::Block(b) => StmtKind::Block(giving(b)?),
        StmtKind::Try { resources, body, catches, last } if resources.is_empty() && stays(last) => {
            let catches: Option<Vec<Catch>> =
                catches.iter().map(|c| Some(Catch { body: giving(&c.body)?, ..c.clone() })).collect();
            StmtKind::Try {
                resources: Vec::new(),
                body: giving(body)?,
                catches: catches?,
                last: last.clone(),
            }
        }
        _ => return None,
    };
    let mut out = rest.to_vec();
    out.push(Stmt { line: last.line, kind });
    Some(out)
}

/// One expression without a block around it.
fn peel(code: &str) -> String {
    let code = code.trim_end();
    if code.starts_with("match ") || !code.contains('\n') {
        code.to_string()
    } else {
        format!("{{\n{code}\n}}")
    }
}

/// Whether every way through the statement that goes on after it gives the local a value.
fn surely_assigns(s: &Stmt, name: &str) -> bool {
    let all = |body: &[Stmt]| diverges(body) || body.iter().any(|s| surely_assigns(s, name));
    match &s.kind {
        StmtKind::Expr(Expr { kind: ExprKind::Assign { target, .. }, .. }) => {
            matches!(&target.kind, ExprKind::Local(n) if n == name)
        }
        StmtKind::If { t, e, .. } => all(t) && all(e),
        StmtKind::Block(body) => all(body),
        StmtKind::Try { body, catches, last, .. } => {
            all(last) && !last.is_empty() || all(body) && catches.iter().all(|c| all(&c.body))
        }
        StmtKind::Expr(Expr { kind: ExprKind::Match { arms, .. }, .. }) => {
            arms.iter().any(|a| a.pats.iter().any(|p| matches!(p, Pat::Default)))
                && arms.iter().all(|a| all(&a.body))
        }
        _ => false,
    }
}

fn constant(e: &Expr) -> bool {
    matches!(
        e.kind,
        ExprKind::Null
            | ExprKind::Bool(_)
            | ExprKind::Int(_)
            | ExprKind::Float(_)
            | ExprKind::Char(_)
            | ExprKind::Str(_)
            | ExprKind::Enum { .. }
    )
}

/// Whether nothing comes after the statement, however it ends.
fn leaves(s: &Stmt) -> bool {
    matches!(
        s.kind,
        StmtKind::Return(_)
            | StmtKind::Throw(_)
            | StmtKind::Break(_)
            | StmtKind::Continue(_)
            | StmtKind::Loop { .. }
    )
}

/// Whether the code is what the `Result` of a part of the function is, or became.
pub fn is_outcome(code: &str) -> bool {
    let name = code.trim_end_matches(char::is_numeric);
    name == "outcome" || code.starts_with("with_closed(")
}

/// `a`, or `(a, b)`.
fn one_or_all<'a>(parts: impl Iterator<Item = &'a str>) -> String {
    let parts: Vec<&str> = parts.collect();
    if let [one] = parts[..] { one.to_string() } else { format!("({})", parts.join(", ")) }
}

/// The code whose last line gives its value without the word.
fn without_return(code: String) -> String {
    let start = code.trim_end().rfind('\n').map_or(0, |i| i + 1);
    match code[start..].trim_end().strip_prefix("return ").and_then(|line| line.strip_suffix(';')) {
        Some(value) => format!("{}{value}\n", &code[..start]),
        None => code,
    }
}

/// An arm of a `match`, in braces only if it is more than one expression.
pub fn arm(pattern: &str, code: &str) -> String {
    let code = code.trim_end();
    let bare = code.strip_suffix(';').unwrap_or(code);
    let leaves = ["return", "break", "continue", "panic!"]
        .iter()
        .any(|w| bare.strip_prefix(w).is_some_and(|rest| rest.is_empty() || rest.starts_with([' ', '('])));
    if code.is_empty() {
        format!("{pattern} => {{}}\n")
    } else if !bare.contains(['\n', ';']) && (leaves || bare == code) {
        format!("{pattern} => {bare},\n")
    } else {
        format!("{pattern} => {{\n{code}\n}}\n")
    }
}

/// `f(x)` for `f(x)?`: one call, with no sign before it and nothing else that hands a failure on.
fn the_call(code: &str) -> Option<&str> {
    let call = code.strip_suffix('?')?;
    let (mut depth, mut text, mut skip) = (0, false, false);
    let mut plain = String::new();
    for c in call.chars() {
        if std::mem::take(&mut skip) {
            continue;
        }
        match c {
            '\\' if text => skip = true,
            '"' => text = !text,
            _ if text => {}
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            '?' => return None,
            _ if depth == 0 => plain.push(c),
            _ => {}
        }
        if depth < 0 {
            return None;
        }
    }
    // The marks of repairs look like this.
    let plain = match (plain.split_once("/*"), plain.rsplit_once("*/")) {
        (Some(("", _)), Some((_, rest))) => rest,
        _ => &plain,
    };
    let whole = !plain.contains([' ', '\n', ';', '|']) && !plain.starts_with(['&', '*', '-', '!']);
    (whole && !text && !mentions(call, "return")).then_some(call)
}

/// `f(x)` and `n` for `let n = f(x)?;`.
fn named_call(code: &str) -> Option<(String, String)> {
    let (name, value) = code.trim_end().strip_prefix("let ")?.split_once(" = ")?;
    let call = the_call(value.strip_suffix(';')?)?;
    let name = name.split(':').next()?.trim();
    Some((call.to_string(), name.to_string()))
}

/// A `Result` whose failure nobody looks at, without what only made that. Whether an `Option` is
/// left of it.
fn without_error(result: String) -> (String, bool) {
    let mut depth = 0;
    let mut start = None;
    // Strings are skipped from their end: a quote within one has a backslash before it.
    let bytes = result.as_bytes();
    let mut i = bytes.len();
    let mut text = false;
    while i > 0 {
        i -= 1;
        match bytes[i] {
            b'"' if i == 0 || bytes[i - 1] != b'\\' => text = !text,
            _ if text => {}
            b')' => depth += 1,
            b'(' => {
                depth -= 1;
                if depth == 0 {
                    start = Some(i);
                    break;
                }
            }
            _ if depth == 0 => break,
            _ => {}
        }
    }
    let Some(start) = start else { return (result, false) };
    for (name, option) in [(".map_err", false), (".ok_or_else", true), (".ok_or", true)] {
        if let Some(inner) = result[..start].strip_suffix(name) {
            return (inner.to_string(), option);
        }
    }
    // What is made of something that has to be there: `x.and_then(|x| x.parse().ok())`.
    if let Some(there) = result[..start].strip_suffix(".and_then")
        && let (there, true) = without_error(there.to_string())
        && let Some((param, made)) = result[start + 1..result.len() - 1].split_once("| ")
        && let (made, false) = without_error(made.to_string())
        && made.len() < result.len() - start - param.len() - 4
    {
        return (format!("{there}.and_then({param}| {made}.ok())"), true);
    }
    (result, false)
}

/// `f(x).unwrap_or(-1)`, where all that a failure leads to is one constant.
fn or_else(result: &str, given: &str, done: &str, handler: &str) -> Option<String> {
    let (done, handler) = (done.trim(), handler.trim());
    let within =
        |code: &'_ str| code.strip_prefix("Ok(").and_then(|c| c.strip_suffix(')')).map(str::to_string);
    if let (Some(done), Some(handler)) = (within(done), within(handler)) {
        return or_else(result, given, &done, &handler).map(|code| format!("Ok({code})"));
    }
    let text = handler.len() > 1
        && handler.starts_with('"')
        && handler.find('"') != handler.rfind('"')
        && handler[1..handler.len() - 1].chars().all(|c| c != '"' && c != '\n');
    let constant = !handler.is_empty()
        && handler
            .trim_start_matches('-')
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '.' | ':'));
    (done == given && (text || constant)).then(|| format!("{result}.unwrap_or({handler})"))
}
