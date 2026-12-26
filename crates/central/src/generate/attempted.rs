//! A closure that is only there so that one step in it can fail: `match f() { Ok(value) => .., Err(e) => .. }`
//! for `let outcome = (|| { let value = f()?; ..; Ok(()) })(); if let Err(e) = outcome { .. }`, and no
//! closure at all in a function that gives nothing where something fails.

use super::edits::{At, Edits, at};
use super::syntax::{all_functions, arguments, goes_first, is_name, parsed, still, times, times_alone};
use super::typed::{Locals, Types};
use crate::visit::{self, Visit};
use quote::ToTokens;
use syn::{Block, Expr, Pat, ReturnType, Stmt, Type};

pub fn attempted(text: &str) -> Option<String> {
    let file = parsed(text)?;
    let types = Types::new(&file);
    let mut edits = Edits::new(text);
    let mut found = false;
    for (of, _, sig, block) in all_functions(&file) {
        let locals = Locals::new(&of, sig, block);
        let mut look = Look { types: &types, locals: &locals, text, edits: &mut edits, found: false };
        if !look.nothing_else(sig, block) {
            look.visit_block(block);
        }
        found |= look.found;
    }
    found.then(|| edits.rendered(&(0..text.len())))
}

struct Look<'a, 't> {
    types: &'a Types,
    locals: &'a Locals<'a>,
    text: &'t str,
    edits: &'a mut Edits<'t>,
    found: bool,
}

/// A closure that runs at once, and gives what comes of it a name.
struct Attempt<'a> {
    name: &'a syn::Ident,
    /// What it gives if all goes well, and what it fails with.
    gives: &'a Type,
    fails: &'a Type,
    body: &'a Block,
}

/// The step of it that can fail.
struct Step<'a> {
    before: &'a [Stmt],
    of: &'a Stmt,
    fails: &'a syn::ExprTry,
    after: &'a [Stmt],
    /// What it gives in the end, if that is not `()`.
    last: Option<&'a Expr>,
}

/// What happens to what comes of it.
struct Then {
    /// After it has gone well.
    well: Option<String>,
    /// `Err(e) => ..`, ..
    arms: Vec<String>,
    /// The only thing that is done, if something fails.
    only: Option<(String, String)>,
}

fn attempt(s: &Stmt) -> Option<Attempt<'_>> {
    let Stmt::Local(l) = s else { return None };
    let (Pat::Ident(name), Some(init)) = (&l.pat, &l.init) else { return None };
    let Expr::Call(c) = &*init.expr else { return None };
    let Expr::Paren(p) = &*c.func else { return None };
    let Expr::Closure(f) = &*p.expr else { return None };
    let ReturnType::Type(_, ty) = &f.output else { return None };
    let Type::Path(result) = &**ty else { return None };
    let result = result.path.segments.last().filter(|s| s.ident == "Result")?;
    let syn::PathArguments::AngleBracketed(of) = &result.arguments else { return None };
    let of: Vec<&Type> = of
        .args
        .iter()
        .filter_map(|a| if let syn::GenericArgument::Type(t) = a { Some(t) } else { None })
        .collect();
    let (&[gives, fails], Expr::Block(b)) = (&of[..], &*f.body) else { return None };
    let plain = init.diverge.is_none() && c.args.is_empty() && f.inputs.is_empty() && name.subpat.is_none();
    plain.then_some(Attempt { name: &name.ident, gives, fails, body: &b.block })
}

/// The ways out of a closure.
#[derive(Default)]
struct Exits<'a> {
    fails: Vec<&'a syn::ExprTry>,
    returns: Vec<&'a syn::ExprReturn>,
    /// There is something in it that cannot be read.
    macros: bool,
    locks: bool,
}

impl<'a> Exits<'a> {
    fn of(b: &'a Block) -> Exits<'a> {
        let mut exits = Exits::default();
        exits.visit_block(b);
        exits
    }
}

impl<'a> Visit<'a> for Exits<'a> {
    fn visit_expr_try(&mut self, t: &'a syn::ExprTry) {
        self.fails.push(t);
        visit::visit_expr_try(self, t);
    }

    fn visit_expr_return(&mut self, r: &'a syn::ExprReturn) {
        self.returns.push(r);
        visit::visit_expr_return(self, r);
    }

    fn visit_expr_closure(&mut self, _: &'a syn::ExprClosure) {}

    fn visit_item(&mut self, _: &'a syn::Item) {}

    fn visit_expr_method_call(&mut self, m: &'a syn::ExprMethodCall) {
        self.locks |= ["lock", "borrow", "borrow_mut", "read", "write"].iter().any(|l| m.method == l);
        visit::visit_expr_method_call(self, m);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        match arguments(m) {
            Some(all) => all.into_iter().for_each(|e| self.visit_expr(e)),
            None => self.macros = true,
        }
    }
}

fn is_unit(e: &Expr) -> bool {
    matches!(e, Expr::Tuple(t) if t.elems.is_empty())
        || matches!(e, Expr::Block(b) if b.block.stmts.is_empty() && b.label.is_none())
}

/// `x` in `Ok(x)`, or in `Err(x)`.
fn inside<'a>(e: &'a Expr, of: &str) -> Option<&'a Expr> {
    match e {
        Expr::Call(c) if is_name(&c.func, of) => c.args.first(),
        _ => None,
    }
}

fn step(b: &Block) -> Option<Step<'_>> {
    let exits = Exits::of(b);
    let &[fails] = &exits.fails[..] else { return None };
    if !exits.returns.is_empty() || exits.macros || exits.locks {
        return None;
    }
    let (Stmt::Expr(last, None), rest) = b.stmts.split_last()? else { return None };
    let last = inside(last, "Ok")?;
    let part = at(fails);
    let has = |s: &Stmt| at(s).start <= part.start && part.end <= at(s).end;
    let Some(i) = rest.iter().position(has) else {
        let goes = super::syntax::first_in(last, &part);
        let of = b.stmts.last()?;
        return goes.then_some(Step { before: rest, of, fails, after: &[], last: Some(last) });
    };
    let last = Some(last).filter(|e| !is_unit(e));
    goes_first(&rest[i], &part).then_some(Step {
        before: &rest[..i],
        of: &rest[i],
        fails,
        after: &rest[i + 1..],
        last,
    })
}

/// What an expression gives in the end, on each way through it.
fn ends<'a>(e: &'a Expr, out: &mut Vec<&'a Expr>) {
    let of = |b: &'a Block, out: &mut Vec<&'a Expr>| {
        if let Some(Stmt::Expr(e, None)) = b.stmts.last() {
            ends(e, out);
        }
    };
    match e {
        Expr::If(i) => {
            of(&i.then_branch, out);
            i.else_branch.iter().for_each(|(_, e)| ends(e, out));
        }
        Expr::Match(m) => m.arms.iter().for_each(|a| ends(&a.body, out)),
        Expr::Block(b) => of(&b.block, out),
        Expr::Return(_) | Expr::Macro(_) => {}
        e => out.push(e),
    }
}

impl Look<'_, '_> {
    /// `let n = text.parse::<i32>().ok()?; Some(n * 2)`, for a function that ends with a closure that can
    /// fail and gives nothing then.
    fn nothing_else(&mut self, sig: &syn::Signature, b: &Block) -> bool {
        let [before @ .., first, Stmt::Expr(Expr::MethodCall(last), None)] = &b.stmts[..] else {
            return false;
        };
        let Some(new) = attempt(first) else { return false };
        let shown = |t: &Type| t.to_token_stream().to_string();
        let same = matches!(&sig.output, ReturnType::Type(_, t) if shown(t) == shown(new.gives));
        let none = last.method == "unwrap_or" && last.args.first().is_some_and(|a| is_name(a, "None"));
        if !same || !none || !is_name(&last.receiver, &new.name.to_string()) {
            return false;
        }
        let exits = Exits::of(new.body);
        let mut ends_with = Vec::new();
        let Some(Stmt::Expr(end, None)) = new.body.stmts.last() else { return false };
        ends(end, &mut ends_with);
        for r in &exits.returns {
            let Some(e) = &r.expr else { return false };
            ends(e, &mut ends_with);
        }
        let known = |e: &&Expr| inside(e, "Ok").is_some() || inside(e, "Err").is_some();
        let named = names_of(before).iter().any(|n| names_of(&new.body.stmts).contains(n));
        if named || exits.macros || !ends_with.iter().all(known) {
            return false;
        }
        for e in ends_with {
            match inside(e, "Ok") {
                Some(value) => {
                    self.edits.without(at(e).start..at(value).start);
                    self.edits.without(at(value).end..at(e).end);
                }
                None => self.edits.instead(at(e), "None"),
            }
        }
        for t in exits.fails {
            let (of, more) = match &*t.expr {
                Expr::MethodCall(m) if m.method == "ok_or" || m.method == "ok_or_else" => (&*m.receiver, "?"),
                Expr::MethodCall(m) if m.method == "map_err" => (&*m.receiver, ".ok()?"),
                e => (e, ".ok()?"),
            };
            self.edits.put(at(of).end..at(t).end, more);
            // What was wrong with one of them.
            if let Expr::MethodCall(all) = of
                && all.method == "collect"
                && let Expr::MethodCall(map) = &*all.receiver
                && let (true, Some(Expr::Closure(each))) = (map.method == "map", map.args.first())
                && let Expr::MethodCall(wrong) = &*each.body
                && wrong.method == "map_err"
            {
                self.edits.without(at(&*wrong.receiver).end..at(wrong).end);
            }
        }
        let inner = at(new.body);
        self.edits.without(at(first).start..inner.start + 1);
        self.edits.without(inner.end - 1..at(last).end);
        self.found = true;
        true
    }

    fn at(&self, e: &(impl syn::spanned::Spanned + 'static)) -> &str {
        &self.text[at(e)]
    }

    /// What the statement does with what comes of the closure.
    fn then(&self, s: &Stmt, name: &syn::Ident) -> Option<Then> {
        let own = name.to_string();
        let once = |arm: String| Then { well: None, arms: vec![arm], only: None };
        match s {
            Stmt::Expr(Expr::If(i), _) if i.else_branch.is_none() => {
                let body = self.at(&i.then_branch);
                let pat = match &*i.cond {
                    Expr::Let(l) if is_name(&l.expr, &own) => {
                        let Pat::TupleStruct(p) = &*l.pat else { return None };
                        p.path.is_ident("Err").then(|| self.at(&*l.pat))?
                    }
                    Expr::MethodCall(m) if m.method == "is_err" && is_name(&m.receiver, &own) => "Err(_)",
                    _ => return None,
                };
                let only = Some((pat.to_string(), body.to_string()));
                Some(Then { only, ..once(format!("{pat} => {body}")) })
            }
            Stmt::Expr(Expr::Match(m), _) if is_name(&m.expr, &own) => {
                let (well, others): (Vec<_>, Vec<_>) = m.arms.iter().partition(
                    |a| matches!(&a.pat, Pat::TupleStruct(p) if p.path.is_ident("Ok") && a.guard.is_none()),
                );
                let [well] = well[..] else { return None };
                let is_err = |p: &Pat| matches!(p, Pat::TupleStruct(p) if p.path.is_ident("Err"));
                let Pat::TupleStruct(p) = &well.pat else { return None };
                let unit = matches!(p.elems.first(), Some(Pat::Tuple(t)) if t.elems.is_empty())
                    || matches!(p.elems.first(), Some(Pat::Wild(_)));
                if !unit || !others.iter().all(|a| is_err(&a.pat)) {
                    return None;
                }
                let well = Some(&*well.body).filter(|e| !is_unit(e)).map(|e| self.at(e).to_string());
                let arms = others.iter().map(|a| self.at(*a).to_string()).collect();
                Some(Then { well, arms, only: None })
            }
            _ => None,
        }
    }

    /// What the last expression makes of what comes of the closure, as the arm for a failure.
    fn otherwise(&self, e: &Expr, name: &syn::Ident) -> Option<String> {
        let Expr::MethodCall(m) = e else { return None };
        if !is_name(&m.receiver, &name.to_string()) {
            return None;
        }
        match (m.method.to_string().as_str(), m.args.first()?) {
            ("unwrap_or_else", Expr::Closure(c)) if c.inputs.len() == 1 => {
                Some(format!("Err({}) => {}", self.at(&c.inputs[0]), self.at(&*c.body)))
            }
            ("unwrap_or", other) if still(other) => Some(format!("Err(_) => {}", self.at(other))),
            _ => None,
        }
    }

    /// Whether the step fails with what the closure fails with.
    fn is_same(&self, step: &Step, attempt: &Attempt) -> bool {
        let shown = |t: &Type| t.to_token_stream().to_string();
        match self.types.of(&step.fails.expr, self.locals) {
            Some(t) => shown(&t).ends_with(&format!(", {} >", shown(attempt.fails))),
            None => !self.text.contains("impl From<"),
        }
    }

    fn list(&mut self, all: &[Stmt]) {
        for (i, pair) in all.windows(2).enumerate() {
            let [first, second] = pair else { continue };
            let Some(new) = attempt(first) else { continue };
            let Some(step) = step(new.body) else { continue };
            let after = all[i + 1..].iter().map(|s| times(s.to_token_stream(), new.name)).sum::<usize>();
            let lifted = |s: &Stmt| match s {
                Stmt::Local(l) => match &l.pat {
                    Pat::Ident(p) => {
                        all.iter().all(|s| times(s.to_token_stream(), &p.ident) == 0)
                            || all[i + 1..].iter().all(|s| times(s.to_token_stream(), &p.ident) == 0)
                    }
                    _ => false,
                },
                Stmt::Expr(..) | Stmt::Macro(_) => true,
                Stmt::Item(_) => false,
            };
            if after != 1 || !step.before.iter().all(lifted) || !self.is_same(&step, &new) {
                continue;
            }
            let code = match second {
                Stmt::Expr(e, None) if step.last.is_some() => {
                    let Some(arm) = self.otherwise(e, new.name) else { continue };
                    let Some(well) = self.well(&step, None) else { continue };
                    self.taken(&step, well, vec![arm])
                }
                _ if step.last.is_none() && is_unit_type(new.gives) => {
                    let Some(then) = self.then(second, new.name) else { continue };
                    let nothing = matches!(step.of, Stmt::Expr(e, Some(_)) if at(e) == at(step.fails));
                    match then.only {
                        Some((pat, body)) if nothing && step.after.is_empty() && pat == "Err(_)" => {
                            let of = match &*step.fails.expr {
                                Expr::MethodCall(m) if m.method == "map_err" => &m.receiver,
                                _ => &step.fails.expr,
                            };
                            format!("if {}.is_err() {body}", self.at(&**of))
                        }
                        Some((pat, body)) if nothing && step.after.is_empty() => {
                            format!("if let {pat} = {} {body}", self.at(&*step.fails.expr))
                        }
                        _ => {
                            let Some(well) = self.well(&step, then.well.as_deref()) else { continue };
                            self.taken(&step, well, then.arms)
                        }
                    }
                }
                _ => continue,
            };
            let before: String = step.before.iter().map(|s| format!("{}\n", self.at(s))).collect();
            self.edits.instead(at(first).start..at(second).end, format!("{before}{code}"));
            self.found = true;
        }
    }

    /// The step with what happens after it, `well` being the pattern and the code if all goes well.
    fn taken(&self, step: &Step, (named, well): (String, String), arms: Vec<String>) -> String {
        let mut of = &*step.fails.expr;
        let (mut there, mut arms) = (format!("Ok({named})"), arms);
        // Nobody asks what was wrong.
        if let ([arm], Expr::MethodCall(m)) = (&mut arms[..], of)
            && arm.starts_with("Err(_) =>")
        {
            match m.method.to_string().as_str() {
                "map_err" => of = &m.receiver,
                "ok_or" | "ok_or_else" => {
                    of = &m.receiver;
                    there = format!("Some({named})");
                    *arm = arm.replacen("Err(_)", "None", 1);
                }
                _ => {}
            }
        }
        let arms: String = arms.iter().map(|a| format!("{}\n", plain(a))).collect();
        format!("match {} {{\n{}\n{arms}}}", self.at(of), plain(&format!("{there} => {well}")))
    }

    /// `value` in `Ok(value)`, and what comes after the step.
    fn well(&self, step: &Step, then: Option<&str>) -> Option<(String, String)> {
        let part = at(step.fails);
        let mut lines: Vec<String> = Vec::new();
        let named = match step.of {
            Stmt::Local(l)
                if l.init.as_ref().is_some_and(|i| i.diverge.is_none() && at(&*i.expr) == part) =>
            {
                match &l.pat {
                    Pat::Type(t) => self.at(&*t.pat),
                    p => self.at(p),
                }
                .to_string()
            }
            Stmt::Expr(e, Some(_)) if at(e) == part => {
                let ty = self.types.of(&step.fails.expr, self.locals);
                let unit = ty.is_some_and(|t| t.to_token_stream().to_string().starts_with("Result < () ,"));
                if unit { "()" } else { "_" }.to_string()
            }
            of => {
                let free = |name: &&&str| {
                    let word = syn::Ident::new(name, proc_macro2::Span::call_site());
                    let all = std::iter::once(of).chain(step.after);
                    all.map(|s| times_alone(s.to_token_stream(), &word)).sum::<usize>() == 0
                        && !then.is_some_and(|t| t.contains(**name))
                };
                let name = ["value", "given", "it"].iter().find(free)?;
                // The last expression of the closure stands without the `Ok(..)` around it.
                let whole = match (of, step.last) {
                    (Stmt::Expr(_, None), Some(last)) => at(last),
                    _ => at(of),
                };
                lines.push(self.with(whole, &part, name));
                name.to_string()
            }
        };
        lines.extend(step.after.iter().map(|s| self.at(s).to_string()));
        if let Some(last) = step.last.filter(|l| !(at(*l).start <= part.start && part.end <= at(*l).end)) {
            lines.push(self.at(last).to_string());
        }
        lines.extend(then.map(str::to_string));
        Some((named, format!("{{\n{}\n}}", lines.join("\n"))))
    }

    fn with(&self, whole: At, part: &At, name: &str) -> String {
        format!("{}{name}{}", &self.text[whole.start..part.start], &self.text[part.end..whole.end])
    }
}

/// The arm, without a block around the only line that it says.
fn plain(arm: &str) -> String {
    let arm = arm.trim_end().trim_end_matches(',');
    let line = arm.split_once("=> {").and_then(|(pat, block)| {
        let said = block.trim().strip_suffix('}')?.trim();
        let Ok(Stmt::Macro(m)) = syn::parse_str::<Stmt>(said) else {
            let e = syn::parse_str::<Expr>(said).ok()?;
            return (!matches!(e, Expr::Struct(_))).then(|| format!("{pat}=> {said},"));
        };
        let says = ["println", "print", "eprintln", "eprint"].iter().any(|p| m.mac.path.is_ident(p));
        says.then(|| format!("{pat}=> {},", said.trim_end_matches(';')))
    });
    line.unwrap_or_else(|| if arm.ends_with('}') { arm.to_string() } else { format!("{arm},") })
}

/// The names that the statements give.
fn names_of(all: &[Stmt]) -> Vec<String> {
    let name = |s: &Stmt| match s {
        Stmt::Local(l) => match &l.pat {
            Pat::Ident(p) => Some(p.ident.to_string()),
            Pat::Type(t) => Some(t.pat.to_token_stream().to_string()),
            _ => None,
        },
        _ => None,
    };
    all.iter().filter_map(name).collect()
}

fn is_unit_type(t: &Type) -> bool {
    matches!(t, Type::Tuple(t) if t.elems.is_empty())
}

impl<'a> Visit<'a> for Look<'a, '_> {
    fn visit_block(&mut self, b: &'a Block) {
        // Those inside of a closure that changes come in the next round.
        let before = self.found;
        self.found = false;
        self.list(&b.stmts);
        if !self.found {
            visit::visit_block(self, b);
        }
        self.found |= before;
    }
}

#[cfg(test)]
mod tests {
    use super::attempted;

    const HEAD: &str = "fn count(s: &str) -> Result<usize, String> {\nOk(s.len())\n}\n\n";

    fn body(before: &str, after: &str) {
        let wrap = |body: &str| format!("{HEAD}fn f(s: &str) {{\n{body}\n}}\n");
        assert_eq!(attempted(&wrap(before)).as_deref(), Some(&*wrap(after)));
    }

    #[test]
    fn one_step_needs_no_closure() {
        body(
            "let outcome = (|| -> Result<(), String> {\nprintln!(\"{}\", count(s)?);\nOk(())\n})();\nif let Err(e) = outcome {\nprintln!(\"{e}\");\n}",
            "match count(s) {\nOk(value) => println!(\"{}\", value),\nErr(e) => println!(\"{e}\"),\n}",
        );
        body(
            "let outcome = (|| -> Result<(), String> {\nlet n = count(s)?;\nshow(n);\nOk(())\n})();\nmatch outcome {\nOk(()) => println!(\"done\"),\nErr(e) => println!(\"{e}\"),\n}",
            "match count(s) {\nOk(n) => {\nshow(n);\nprintln!(\"done\")\n}\nErr(e) => println!(\"{e}\"),\n}",
        );
        body(
            "let outcome = (|| -> Result<String, String> {\nOk(format!(\"{} in all\", count(s)?))\n})();\noutcome.unwrap_or_else(|e| format!(\"no: {e}\"))",
            "match count(s) {\nOk(value) => format!(\"{} in all\", value),\nErr(e) => format!(\"no: {e}\"),\n}",
        );
        body(
            "let outcome = (|| -> Result<(), String> {\nshow(s.parse::<i32>().map_err(|_| no(s))?);\nOk(())\n})();\nif outcome.is_err() {\nfailed += 1;\n}",
            "match s.parse::<i32>() {\nOk(value) => {\nshow(value);\n}\nErr(_) => {\nfailed += 1;\n}\n}",
        );
    }

    #[test]
    fn nothing_comes_of_what_fails() {
        let text = |body: &str| format!("{HEAD}fn f(s: &str) -> Option<i32> {{\n{body}\n}}\n");
        let before = "let outcome = (|| -> Result<Option<i32>, String> {\nlet n = s.parse::<i32>().map_err(|_| no(s))?;\nif n < 0 {\nreturn Err(no(s));\n}\nif count(s)? > 3 {\nreturn Ok(None);\n}\nOk(Some(n))\n})();\noutcome.unwrap_or(None)";
        let after = "let n = s.parse::<i32>().ok()?;\nif n < 0 {\nreturn None;\n}\nif count(s).ok()? > 3 {\nreturn None;\n}\nSome(n)";
        let lines = |t: &str| t.replace('\n', "");
        let shown = attempted(&text(before)).map(|t| lines(&t));
        assert_eq!(shown, Some(lines(&text(after))));
    }

    #[test]
    fn two_steps_do() {
        let text = |body: &str, then: &str| {
            format!(
                "{HEAD}fn f(s: &str) {{\nlet outcome = (|| -> Result<(), String> {{\n{body}\nOk(())\n}})();\n{then}\n}}\n"
            )
        };
        let caught = "if let Err(e) = outcome {\nshow(e);\n}";
        assert_eq!(attempted(&text("show(count(s)? + count(s)?);", caught)), None);
        // What is said before it fails is said.
        assert_eq!(attempted(&text("show(told(), count(s)?);", caught)), None);
        assert_eq!(attempted(&text("show(count(s)?);", "g(outcome);")), None);
    }
}
