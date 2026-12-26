//! Locks only where there are threads: what the program does with a list before it starts them, and
//! after they have ended, it does with the list itself.

use super::edits::{At, Edits, at};
use super::locks::{TAKEN, Use, Uses, again_and_again, is_lock};
use super::syntax::{all_functions, arguments, is_name, parsed, times_alone};
use crate::visit::{self, Visit};
use quote::ToTokens;
use syn::{Expr, Pat, Stmt};

/// The program with its locks only there.
pub fn unlocked(text: &str) -> Option<String> {
    let places = by_place(text);
    again_and_again(places.as_deref().unwrap_or(text), |text| {
        let file = parsed(text)?;
        let mut alone = Alone { text, found: None };
        all_functions(&file).for_each(|(_, _, _, block)| alone.visit_block(block));
        alone.found
    })
    .or(places)
}

struct Alone<'t> {
    text: &'t str,
    found: Option<String>,
}

impl<'a> Visit<'a> for Alone<'_> {
    fn visit_block(&mut self, b: &'a syn::Block) {
        for (i, s) in b.stmts.iter().enumerate() {
            if self.found.is_none()
                && let Stmt::Local(l) = s
                && let Pat::Ident(name) = plain(&l.pat)
                && let Some(value) = l.init.as_ref().and_then(|i| put_behind(&i.expr))
            {
                self.found = around_threads(self.text, l, &name.ident, value, &b.stmts[i + 1..]);
            }
        }
        visit::visit_block(self, b);
    }
}

/// The text with a name that is behind a lock from where the first threads start to where the last end.
fn around_threads(
    text: &str,
    l: &syn::Local,
    name: &syn::Ident,
    value: &Expr,
    rest: &[Stmt],
) -> Option<String> {
    let times = |s: &Stmt| times_alone(s.to_token_stream(), name);
    let threads = |s: &Stmt| text[at(s)].contains("thread::scope(") && times(s) > 0;
    let first = rest.iter().position(threads)?;
    let last = rest.iter().rposition(threads)?;
    let mut edits = Edits::new(text);
    let own = |list: &[Stmt], edits: &mut Edits<'_>| -> Option<usize> {
        let mut uses = Own { name, text, at: Vec::new(), guards: Vec::new(), braces: Vec::new(), named: 0 };
        list.iter().for_each(|s| uses.visit_stmt(s));
        let all: usize = list.iter().map(times).sum();
        if uses.at.len() + uses.named != all {
            return None;
        }
        uses.guards.iter().for_each(|guard| edits.without(guard.clone()));
        uses.braces.iter().for_each(|brace| edits.put(brace.clone(), ""));
        uses.at.iter().for_each(|part| edits.put(part.clone(), name.to_string()));
        Some(all)
    };
    let before = own(&rest[..first], &mut edits)? > 0;
    if before {
        let kind = match &l.pat {
            Pat::Type(t) => {
                format!(": {}", text[at(&t.ty)].strip_prefix("Mutex<")?.strip_suffix('>')?)
            }
            _ => String::new(),
        };
        edits.put(at(&l.pat), format!("mut {name}{kind}"));
        edits.put(at(&l.init.as_ref()?.expr), &text[at(value)]);
        let start = at(&rest[first]).start;
        edits.put(start..start, format!("let {name} = Mutex::new({name});\n"));
    }
    let then = &rest[last + 1..];
    let after = after_threads(text, name, then, &own, &mut edits);
    (before || after).then(|| edits.rendered(&(0..text.len())))
}

/// Takes what is behind the lock out of it, where more than one thing is done with it.
fn after_threads<'t>(
    text: &'t str,
    name: &syn::Ident,
    then: &[Stmt],
    own: &dyn Fn(&[Stmt], &mut Edits<'t>) -> Option<usize>,
    edits: &mut Edits<'t>,
) -> bool {
    let times = |s: &&Stmt| times_alone(s.to_token_stream(), name) > 0;
    let guard = then.iter().position(|s| {
        let Stmt::Local(l) = s else { return false };
        let named = matches!(&l.pat, Pat::Ident(p) if p.ident == *name);
        named
            && l.init
                .as_ref()
                .is_some_and(|i| is_own(&i.expr, name, text) && !matches!(&*i.expr, Expr::Unary(_)))
    });
    let Some(start) = then.iter().find(times).map(|s| at(s).start) else { return false };
    let mut found = Edits::new(text);
    let end = guard.unwrap_or(then.len());
    let Some(count) = own(&then[..end], &mut found) else { return false };
    let mut uses = Uses { name: name.to_string(), at: Vec::new(), all: true };
    if let Some(guard) = guard {
        let rest = &then[guard + 1..];
        rest.iter().for_each(|s| uses.visit_stmt(s));
        let all: usize = rest.iter().map(|s| times_alone(s.to_token_stream(), name)).sum();
        if !is_whole(&uses, all, text) || count == 0 {
            return false;
        }
        found.without(at(&then[guard]));
    } else if count < 2 {
        return false;
    }
    found.put(start..start, format!("let mut {name} = {name}.into_inner().unwrap();\n"));
    edits.append(found);
    true
}

/// Whether all uses of a guard would do for what it leads to.
fn is_whole(uses: &Uses, all: usize, text: &str) -> bool {
    // `*list` was what the guard leads to.
    let whole = |(part, kind): &(At, Use)| {
        *kind == Use::Place && !text[..part.start].ends_with('*') || text[..part.start].ends_with('&')
    };
    uses.all && uses.at.len() == all && uses.at.iter().all(whole)
}

/// The uses of a name that take its lock, each with what leads to the value.
struct Own<'a> {
    name: &'a syn::Ident,
    text: &'a str,
    at: Vec<At>,
    /// The guards with the same name that blocks have, and how often these blocks say the name.
    guards: Vec<At>,
    /// The braces that were only there for the guard's sake.
    braces: Vec<At>,
    named: usize,
}

impl<'a> Visit<'a> for Own<'_> {
    fn visit_stmt(&mut self, s: &'a Stmt) {
        let guards = self.guards.len();
        visit::visit_stmt(self, s);
        if let Stmt::Expr(Expr::Block(syn::ExprBlock { label: None, block, .. }), _) = s
            && self.guards.get(guards).is_some_and(|guard| {
                block.stmts.iter().filter(|s| matches!(s, Stmt::Local(_))).map(at).eq([guard.clone()])
            })
            && !matches!(block.stmts.last(), Some(Stmt::Expr(_, None)))
        {
            let braces = block.brace_token.span;
            self.braces.extend([braces.open().byte_range(), braces.close().byte_range()]);
        }
    }

    /// `{ let list = list.lock().unwrap(); list.push(1); list.push(2); }`
    fn visit_block(&mut self, b: &'a syn::Block) {
        let guard = b.stmts.iter().position(|s| {
            matches!(s, Stmt::Local(syn::Local { pat, init: Some(init), .. })
                if matches!(plain(pat), Pat::Ident(p) if p.ident == *self.name)
                    && !matches!(&*init.expr, Expr::Unary(_))
                    && is_own(&init.expr, self.name, self.text))
        });
        if let Some(guard) = guard {
            let rest = &b.stmts[guard + 1..];
            let mut uses = Uses { name: self.name.to_string(), at: Vec::new(), all: true };
            rest.iter().for_each(|s| uses.visit_stmt(s));
            let all = rest.iter().map(|s| times_alone(s.to_token_stream(), self.name)).sum();
            if is_whole(&uses, all, self.text) {
                b.stmts[..guard].iter().for_each(|s| self.visit_stmt(s));
                self.guards.push(at(&b.stmts[guard]));
                // The guard itself, and what it is taken from.
                self.named += all + 2;
                return;
            }
        }
        visit::visit_block(self, b);
    }

    fn visit_expr(&mut self, e: &'a Expr) {
        if is_own(e, self.name, self.text) {
            self.at.push(at(e));
            return;
        }
        visit::visit_expr(self, e);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).into_iter().flatten().for_each(|a| self.visit_expr(a));
    }
}

/// `list.lock().unwrap()`, `*list.lock().unwrap()`
fn is_own(e: &Expr, name: &syn::Ident, text: &str) -> bool {
    let e = if let Expr::Paren(p) = e { &p.expr } else { e };
    let e = match e {
        Expr::Unary(u) if matches!(u.op, syn::UnOp::Deref(_)) => &u.expr,
        e => e,
    };
    is_lock(e) && text[at(e)].strip_suffix(TAKEN) == Some(&name.to_string())
}

/// The program with an array for the threads of a loop, each of which writes to its own place in it:
/// `for (i, sum) in sums.iter_mut().enumerate() { scope.spawn(move || *sum = add(i)); }`. Nothing of
/// it is behind a lock then.
fn by_place(text: &str) -> Option<String> {
    again_and_again(text, |text| {
        let file = parsed(text)?;
        let mut arrays = Arrays { text, found: None };
        all_functions(&file).for_each(|(_, _, _, block)| arrays.visit_block(block));
        arrays.found
    })
}

struct Arrays<'t> {
    text: &'t str,
    found: Option<String>,
}

impl<'a> Visit<'a> for Arrays<'_> {
    fn visit_block(&mut self, b: &'a syn::Block) {
        for (i, s) in b.stmts.iter().enumerate() {
            if let Stmt::Local(l) = s
                && let Pat::Ident(name) = plain(&l.pat)
                && let Some(value) = l.init.as_ref().and_then(|i| put_behind(&i.expr))
                && self.found.is_none()
            {
                self.found = written_by_place(self.text, l, &name.ident, value, &b.stmts[i + 1..]);
            }
        }
        visit::visit_block(self, b);
    }
}

/// The pattern without its type.
fn plain(p: &Pat) -> &Pat {
    if let Pat::Type(t) = p { &t.pat } else { p }
}

/// What the expression puts behind a lock that only loans lead to.
fn put_behind(e: &Expr) -> Option<&Expr> {
    let Expr::Call(c) = e else { return None };
    let of = c.func.to_token_stream().to_string().replace(' ', "");
    (of == "Mutex::new" && c.args.len() == 1).then(|| &c.args[0])
}

fn written_by_place(
    text: &str,
    l: &syn::Local,
    name: &syn::Ident,
    value: &Expr,
    rest: &[Stmt],
) -> Option<String> {
    let mut uses = Places { name, edits: Edits::new(text), text, known: 0, loops: Vec::new(), by: None };
    rest.iter().for_each(|s| uses.visit_stmt(s));
    let all: usize = rest.iter().map(|s| times_alone(s.to_token_stream(), name)).sum();
    let Head { at: head, i, end } = uses.by.filter(|_| uses.known == all)?;
    let mut edits = uses.edits;
    let one = crate::unions::singular(&name.to_string());
    // As many threads as there are places, or fewer.
    let whole = text[at(value)].ends_with(&format!("; {end}]")) || end == format!("{name}{TAKEN}.len()");
    let some = if whole { String::new() } else { format!(".take({end})") };
    edits.instead(head, format!("({i}, {one}) in {name}.iter_mut().enumerate(){some}"));
    edits.put(at(&l.init.as_ref()?.expr), &text[at(value)]);
    let kind = match &l.pat {
        Pat::Type(t) => {
            let kind = text[at(&t.ty)].strip_prefix("Mutex<")?.strip_suffix('>')?;
            format!(": {kind}")
        }
        _ => String::new(),
    };
    edits.put(at(&l.pat), format!("mut {name}{kind}"));
    Some(edits.rendered(&(0..text.len())))
}

/// The uses of an array behind a lock, with what they become where threads have a place in it each.
struct Places<'a, 't> {
    name: &'a syn::Ident,
    edits: Edits<'t>,
    text: &'t str,
    /// The uses that are known.
    known: usize,
    /// The loops around, and whether a thread of its own runs what is there.
    loops: Vec<(&'a syn::ExprForLoop, bool)>,
    /// The loop whose threads write to the places.
    by: Option<Head>,
}

/// The head of a loop, its variable, and how far it goes.
struct Head {
    at: At,
    i: String,
    end: String,
}

impl<'a> Places<'a, '_> {
    /// The loop variable that says the place, in `sums.lock().unwrap()[i]`.
    fn place(&self, e: &Expr) -> Option<&'a syn::ExprForLoop> {
        let Expr::Index(x) = e else { return None };
        let (of, true) = self.loops.last()? else { return None };
        let Pat::Ident(i) = &*of.pat else { return None };
        let Expr::Range(r) = &*of.expr else { return None };
        let whole = matches!(r.start.as_deref(), Some(Expr::Lit(l)) if l.to_token_stream().to_string() == "0")
            && matches!(r.limits, syn::RangeLimits::HalfOpen(_));
        (whole && is_name(&x.index, &i.ident.to_string()) && self.is_own(&x.expr)).then_some(of)
    }

    fn is_own(&self, e: &Expr) -> bool {
        is_own(e, self.name, self.text)
    }
}

impl<'a> Visit<'a> for Places<'a, '_> {
    fn visit_stmt(&mut self, s: &'a Stmt) {
        if let Stmt::Local(l) = s
            && let Pat::Ident(p) = &l.pat
            && p.ident == *self.name
            && let Some(init) = &l.init
        {
            let lent = matches!(&*init.expr, Expr::Reference(r) if is_name(&r.expr, &self.name.to_string()));
            if lent || self.is_own(&init.expr) && self.loops.is_empty() {
                // From here on it is the same array.
                self.known += 2;
                self.edits.without(at(s));
                return;
            }
        }
        visit::visit_stmt(self, s);
    }

    fn visit_expr(&mut self, e: &'a Expr) {
        let name = crate::unions::singular(&self.name.to_string());
        if let Some(of) = self.place(e) {
            let head = at(&of.pat).start..at(&of.expr).end;
            if self.by.as_ref().is_some_and(|by| by.at != head) || *self.name == name {
                self.known = usize::MAX / 2;
                return;
            }
            self.known += 1;
            self.edits.put(at(e), format!("*{name}"));
            if self.by.is_none() {
                let Expr::Range(r) = &*of.expr else { return };
                let end = r.end.as_ref().map(|e| self.text[at(e)].to_string()).unwrap_or_default();
                self.by = Some(Head { at: head, i: self.text[at(&of.pat)].to_string(), end });
            }
            return;
        }
        match e {
            _ if self.is_own(e) && self.loops.iter().all(|l| !l.1) => {
                self.known += 1;
                self.edits.put(at(e), self.name.to_string());
            }
            Expr::ForLoop(l) => {
                self.visit_expr(&l.expr);
                self.loops.push((l, false));
                self.visit_block(&l.body);
                self.loops.pop();
            }
            Expr::MethodCall(m) if m.method == "spawn" || m.method == "spawn_scoped" => {
                // Straight in the loop: once for each place.
                let was = self.loops.last().map(|l| l.1);
                if let Some(l) = self.loops.last_mut() {
                    l.1 = true;
                }
                visit::visit_expr(self, e);
                if let (Some(l), Some(was)) = (self.loops.last_mut(), was) {
                    l.1 = was;
                }
            }
            e => visit::visit_expr(self, e),
        }
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).into_iter().flatten().for_each(|a| self.visit_expr(a));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn main(body: &str) -> String {
        format!("fn main() {{\n{body}}}\n")
    }

    #[test]
    fn nothing_is_locked_when_the_threads_have_ended() {
        let threads = "let list = Mutex::new(Vec::new());\n\
                       thread::scope(|scope| { scope.spawn(|| list.lock().unwrap().push(1)); });\n";
        let after = "let n = list.lock().unwrap().len();\n\
                     {\n\
                     let list = list.lock().unwrap();\n\
                     println!(\"{} {}\", list[0], list.len());\n\
                     }\n";
        let own = "let mut list = list.into_inner().unwrap();\nlet n = list.len();\n\
                   \n\
                   println!(\"{} {}\", list[0], list.len());\n\
                   \n";
        let found = unlocked(&main(&format!("{threads}{after}"))).expect("one lock less");
        assert_eq!(found, main(&format!("{threads}{own}")));
    }
}
