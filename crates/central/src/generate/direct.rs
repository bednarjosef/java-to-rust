//! What a function says in two steps where one does: `check(name)` for `check(name)?; Ok(())` at its
//! end, also where each way through a choice ends with such a call, `name.unwrap_or("null")` for
//! `name.map_or("null", |it| it)`, `name.map_or("null", F)` for `name.map(F).map_or("null", |it| it)`,
//! and `route.push(speed)` for `let item = speed; route.push(item)`. A loan that has a name for one use
//! has none, two new objects are compared without a pointer to them, and `name.map_or(0, |name| name.len())`
//! is `if let Some(name) = name { name.len() } else { 0 }`.

use super::edits::{At, Edits, at};
use super::syntax::{all_functions, arguments, is_assignment, is_name, names_in, parsed, times};
use super::typed::{Locals, Types};
use crate::visit::{self, Visit};
use hashbrown::HashSet;
use quote::ToTokens;
use syn::{Block, Expr, Pat, ReturnType, Stmt, Type};

/// The library's types whose values start out empty.
const MAKERS: [&str; 8] =
    ["Vec", "VecDeque", "String", "FxHashMap", "FxHashSet", "BTreeMap", "BTreeSet", "BinaryHeap"];

pub fn direct(text: &str) -> Option<String> {
    let file = parsed(text)?;
    let types = Types::new(&file);
    let mut edits = Edits::new(text);
    let mut found = false;
    for (of, _, sig, block) in all_functions(&file) {
        let locals = Locals::new(&of, sig, block);
        let gives = match &sig.output {
            ReturnType::Type(_, ty) => Some(&**ty),
            ReturnType::Default => None,
        };
        let mut look = Look { types: &types, locals: &locals, gives, text, edits: &mut edits, found: false };
        if let Some(ty) = gives {
            look.end(block, ty);
        }
        look.visit_block(block);
        look.loans(block, block);
        found |= look.found;
    }
    found.then(|| edits.rendered(&(0..text.len())))
}

/// How long a call is at most that stands in a line with the closure around it.
const SHORT: usize = 60;

struct Look<'a, 't> {
    types: &'a Types,
    locals: &'a Locals<'a>,
    /// What a `return` gives.
    gives: Option<&'a Type>,
    text: &'t str,
    edits: &'a mut Edits<'t>,
    found: bool,
}

impl Look<'_, '_> {
    /// The end of what gives a `ty`.
    fn end(&mut self, b: &Block, ty: &Type) {
        if let [.., Stmt::Expr(Expr::Try(t), Some(_)), Stmt::Expr(last, None)] = &b.stmts[..]
            && is_done(last)
            && self.is_as(&t.expr, ty)
        {
            let from = at(&*t.expr).end;
            self.edits.put(from..at(last).end, "");
            self.found = true;
        } else if let [.., Stmt::Expr(choice, _), Stmt::Expr(last, None)] = &b.stmts[..]
            && is_done(last)
            && let mut cuts = Vec::new()
            && self.gives(choice, ty, &mut cuts) == Some(true)
        {
            for (range, new) in cuts {
                self.edits.put(range, new);
            }
            self.edits.put(at(choice).end..at(last).end, "");
            self.found = true;
            return;
        }
        if let Some(Stmt::Expr(e, None)) = b.stmts.last() {
            self.end_of(e, ty);
        }
    }

    fn is_as(&self, e: &Expr, ty: &Type) -> bool {
        self.types.of(e, self.locals).is_some_and(|t| shown(&t) == shown(ty))
    }

    /// `return check(name);` for `check(name)?; return Ok(());`
    fn leaves(&mut self, one: &Stmt, next: &Stmt) {
        if let (Stmt::Expr(Expr::Try(t), Some(_)), Stmt::Expr(Expr::Return(r), _)) = (one, next)
            && r.expr.as_ref().is_some_and(|e| is_done(e))
            && self.gives.is_some_and(|ty| self.is_as(&t.expr, ty))
        {
            let from = at(one).start;
            self.edits.put(from..from, "return ");
            self.edits.put(at(&*t.expr).end..at(r).end, "");
            self.found = true;
        }
    }

    /// `route.push(speed)` for `let item = speed; route.push(item)`.
    fn passed(&mut self, one: &Stmt, next: &Stmt, rest: &[Stmt]) {
        let Stmt::Local(l) = one else { return };
        let (Pat::Ident(p), Some(init)) = (&l.pat, &l.init) else { return };
        let name = p.ident.to_string();
        let plain = matches!(&*init.expr, Expr::Path(p) if p.path.get_ident().is_some());
        if p.mutability.is_some()
            || p.by_ref.is_some()
            || init.diverge.is_some()
            || !(plain || is_simple(&init.expr) && name == "item")
            || rest
                .iter()
                .take_while(|s| !gives(s, &p.ident))
                .any(|s| times(s.to_token_stream(), &p.ident) > 0)
            || times(next.to_token_stream(), &p.ident) != 1
        {
            return;
        }
        let mut given = Given { name: &name, found: None };
        given.visit_stmt(next);
        if let Some(place) = given.found {
            self.edits.put(at(one).start..at(next).start, "");
            self.edits.put(place, &self.text[at(&*init.expr)]);
            self.found = true;
        }
    }

    /// `for c in text.chars()` for `let chars = text.chars().collect::<Vec<char>>(); for &c in &chars`.
    fn walked(&mut self, one: &Stmt, next: &Stmt, rest: &[Stmt]) {
        let (Stmt::Local(l), Stmt::Expr(Expr::ForLoop(walk), _)) = (one, next) else { return };
        let (Pat::Ident(p), Some(init)) = (&l.pat, &l.init) else { return };
        let (Pat::Reference(each), Expr::Reference(over)) = (&*walk.pat, &*walk.expr) else { return };
        let Expr::MethodCall(all) = &*init.expr else { return };
        let Expr::MethodCall(chars) = &*all.receiver else { return };
        let Some(text) = (match &*chars.receiver {
            Expr::Path(text) => text.path.get_ident(),
            _ => None,
        }) else {
            return;
        };
        if all.method == "collect"
            && chars.method == "chars"
            && over.mutability.is_none()
            && is_name(&over.expr, &p.ident.to_string())
            && times(walk.body.to_token_stream(), &p.ident) == 0
            && times(walk.body.to_token_stream(), text) == 0
            && rest.iter().all(|s| times(s.to_token_stream(), &p.ident) == 0)
        {
            self.edits.put(at(one).start..at(next).start, "");
            self.edits.put(at(&*walk.pat), &self.text[at(&*each.pat)]);
            self.edits.put(at(&*walk.expr), &self.text[at(chars)]);
            self.found = true;
        }
    }

    /// `Self { rows: vec![0; size] }` for `let rows = vec![0; size]; Self { rows }`.
    fn literal(&mut self, b: &Block) {
        let Some((Stmt::Expr(last, None), before)) = b.stmts.split_last() else { return };
        let made = match last {
            Expr::Call(c) if c.args.len() == 1 => &c.args[0],
            _ => last,
        };
        let Expr::Struct(made) = made else { return };
        for s in before.iter().rev() {
            let Stmt::Local(l) = s else { return };
            let (name, Some(init)) = (&l.pat, &l.init) else { return };
            let Pat::Ident(name) = (if let Pat::Type(t) = name { &t.pat } else { name }) else { return };
            let field = made.fields.iter().find(|f| is_name(&f.expr, &name.ident.to_string()));
            let value = at(&*init.expr);
            let fresh = init.diverge.is_none() && is_fresh(&init.expr) && value.len() <= 60;
            let (Some(field), true, None) = (field, fresh, name.mutability) else { return };
            if times(last.to_token_stream(), &name.ident) != 1 {
                return;
            }
            self.edits.without(at(s));
            let label = if field.colon_token.is_none() { format!("{}: ", name.ident) } else { String::new() };
            self.edits.put(at(&field.expr), label + &self.text[value]);
            self.found = true;
        }
    }

    /// `let other = &name;`, where nothing has to do with `name` until `other` is used, once.
    fn loans(&mut self, b: &Block, whole: &Block) {
        for (i, s) in b.stmts.iter().enumerate() {
            if let Stmt::Local(l) = s
                && let (syn::Pat::Ident(new), Some(init)) = (&l.pat, &l.init)
                && let Expr::Reference(r) = &*init.expr
                && r.mutability.is_none()
                && let Expr::Path(p) = &*r.expr
                && let Some(name) = p.path.get_ident()
                && times(whole.to_token_stream(), &new.ident) == 2
                && let Some(user) =
                    b.stmts[i + 1..].iter().find(|s| times(s.to_token_stream(), &new.ident) > 0)
                && b.stmts[i + 1..]
                    .iter()
                    .take_while(|s| !std::ptr::eq(*s, user))
                    .chain([user])
                    .all(|s| times(s.to_token_stream(), name) == 0)
                && let Stmt::Expr(Expr::MethodCall(m), _) = user
                && let Some(arg) = m.args.iter().find(|a| is_name(a, &new.ident.to_string()))
            {
                self.edits.without(at(s));
                self.edits.put(at(arg), format!("&{name}"));
                self.found = true;
            }
        }
    }

    /// What makes a choice give what its ways end with, instead of `()`, if none of them just ends:
    /// `n => self.read(n),` for `n => self.read(n)?,`. Whether one of them has such a call.
    fn gives(&self, e: &Expr, ty: &Type, cuts: &mut Vec<(At, &'static str)>) -> Option<bool> {
        match e {
            Expr::If(i) => {
                let (_, other) = i.else_branch.as_ref()?;
                Some(self.way(&i.then_branch, ty, cuts)? | self.gives(other, ty, cuts)?)
            }
            Expr::Match(m) => {
                m.arms.iter().try_fold(false, |any, a| Some(self.gives(&a.body, ty, cuts)? | any))
            }
            Expr::Block(b) if b.label.is_none() => self.way(&b.block, ty, cuts),
            Expr::Try(t) if self.types.of(&t.expr, self.locals).is_some_and(|t| shown(&t) == shown(ty)) => {
                cuts.push((at(&*t.expr).end..at(e).end, ""));
                Some(true)
            }
            Expr::Return(r) => {
                let from = at(e).start;
                cuts.push((from..at(r.expr.as_ref()?).start, ""));
                Some(false)
            }
            Expr::Macro(m) => {
                let ends = ["panic", "todo", "unreachable"].iter().any(|n| m.mac.path.is_ident(n));
                ends.then_some(false)
            }
            _ => None,
        }
    }

    fn way(&self, b: &Block, ty: &Type, cuts: &mut Vec<(At, &'static str)>) -> Option<bool> {
        let last = b.stmts.last()?;
        let (end, any) = match last {
            Stmt::Expr(e, _) => (at(e).end, self.gives(e, ty, cuts)?),
            Stmt::Macro(m) => {
                let ends = ["panic", "todo", "unreachable"].iter().any(|n| m.mac.path.is_ident(n));
                (at(&m.mac).end, ends.then_some(false)?)
            }
            _ => return None,
        };
        cuts.push((end..at(last).end, ""));
        Some(any)
    }

    fn end_of(&mut self, e: &Expr, ty: &Type) {
        match e {
            Expr::If(i) => {
                self.end(&i.then_branch, ty);
                if let Some((_, other)) = &i.else_branch {
                    self.end_of(other, ty);
                }
            }
            Expr::Block(b) if b.label.is_none() => self.end(&b.block, ty),
            Expr::Match(m) => m.arms.iter().for_each(|a| self.end_of(&a.body, ty)),
            _ => {}
        }
    }
}

/// `let item = 1;` for `item`.
fn gives(s: &Stmt, name: &syn::Ident) -> bool {
    matches!(s, Stmt::Local(l) if matches!(&l.pat, Pat::Ident(p) if p.ident == *name)
        && l.init.as_ref().is_some_and(|i| times(i.expr.to_token_stream(), name) == 0))
}

/// Names, numbers, and what is worked out from them.
fn is_simple(e: &Expr) -> bool {
    match e {
        Expr::Path(p) => p.path.get_ident().is_some(),
        Expr::Lit(_) => true,
        Expr::Unary(u) => matches!(u.op, syn::UnOp::Neg(_) | syn::UnOp::Not(_)) && is_simple(&u.expr),
        Expr::Binary(b) => !is_assignment(&b.op) && is_simple(&b.left) && is_simple(&b.right),
        _ => false,
    }
}

/// A list, a map or a number that is made of nothing but numbers and names.
fn is_fresh(e: &Expr) -> bool {
    match e {
        Expr::Macro(m) if m.mac.path.is_ident("vec") => {
            arguments(&m.mac).is_some_and(|args| args.into_iter().all(is_fresh))
        }
        Expr::Call(c) => {
            let makes = |p: &syn::ExprPath| {
                p.path.segments.first().is_some_and(|s| MAKERS.iter().any(|name| s.ident == name))
            };
            matches!(&*c.func, Expr::Path(p) if makes(p)) && c.args.is_empty()
        }
        _ => is_simple(e),
    }
}

/// Finds where a function is given what has the name, in what runs once and at once.
struct Given<'a> {
    name: &'a str,
    found: Option<At>,
}

impl Given<'_> {
    fn arguments<'e>(&mut self, all: impl IntoIterator<Item = &'e Expr>) {
        for e in all {
            if is_name(e, self.name) {
                self.found = Some(at(e));
            } else {
                self.visit_expr(e);
            }
        }
    }
}

impl<'e> Visit<'e> for Given<'_> {
    fn visit_expr(&mut self, e: &'e Expr) {
        match e {
            Expr::Closure(_) | Expr::While(_) | Expr::Loop(_) | Expr::ForLoop(_) => {}
            Expr::Call(c) => {
                self.visit_expr(&c.func);
                self.arguments(&c.args);
            }
            Expr::MethodCall(m) => {
                self.visit_expr(&m.receiver);
                self.arguments(&m.args);
            }
            _ => visit::visit_expr(self, e),
        }
    }

    fn visit_item(&mut self, _: &'e syn::Item) {}
}

fn shown(ty: &Type) -> String {
    ty.to_token_stream().to_string()
}

/// `Ok(())`
fn is_done(e: &Expr) -> bool {
    matches!(e, Expr::Call(c) if is_name(&c.func, "Ok")
        && matches!(c.args.first(), Some(Expr::Tuple(t)) if t.elems.is_empty()))
}

/// The test of the letter that a number stands for: `|it| char::from_u32(it as u32).is_some_and(test)`.
fn letter_test(e: &Expr) -> Option<&Expr> {
    let Expr::Closure(c) = e else { return None };
    let Expr::MethodCall(m) = &*c.body else { return None };
    let made = m.receiver.to_token_stream().to_string();
    let name = c.inputs.first()?.to_token_stream();
    let fits = m.method == "is_some_and" && made == format!("char :: from_u32 ({name} as u32)");
    m.args.first().filter(|_| fits && c.inputs.len() == 1)
}

/// `|it| it`
fn is_itself(e: &Expr) -> bool {
    matches!(e, Expr::Closure(c) if matches!(c.inputs.first(), Some(syn::Pat::Ident(p))
        if is_name(&c.body, &p.ident.to_string())))
}

impl<'a> Visit<'a> for Look<'_, '_> {
    fn visit_block(&mut self, b: &'a Block) {
        for (i, pair) in b.stmts.windows(2).enumerate() {
            self.leaves(&pair[0], &pair[1]);
            self.passed(&pair[0], &pair[1], &b.stmts[i + 2..]);
            self.walked(&pair[0], &pair[1], &b.stmts[i + 2..]);
        }
        self.literal(b);
        visit::visit_block(self, b);
    }

    fn visit_expr_closure(&mut self, c: &'a syn::ExprClosure) {
        // `|| check(name)` for `|| { check(name)?; Ok(()) }`
        if let (Expr::Block(b), ReturnType::Default) = (&*c.body, &c.output)
            && let [.., Stmt::Expr(Expr::Try(t), Some(_)), Stmt::Expr(last, None)] = &b.block.stmts[..]
            && is_done(last)
            && let Some(gives) = self.types.of(&t.expr, self.locals).map(|t| shown(&t))
        {
            let one = b.block.stmts.len() == 2;
            // `|| find(name).map(|_| ())`, where the call gives something that nobody wants.
            let nothing = gives.starts_with("Result < () ,");
            if nothing || gives.starts_with("Result <") && one && at(&*t.expr).len() < SHORT {
                let without = if nothing { "" } else { ".map(|_| ())" };
                let (from, to) =
                    if one { (at(b).start, at(b).end) } else { (at(&*t.expr).start, at(last).end) };
                self.edits.put(from..at(&*t.expr).start, "");
                self.edits.put(at(&*t.expr).end..to, without);
                self.found = true;
            }
        }
        // `|r| r.cells().collect::<String>()` for `|r| { let row: String = r.cells().collect(); row }`
        if let (Expr::Block(b), ReturnType::Default) = (&*c.body, &c.output)
            && b.label.is_none()
            && let [Stmt::Local(l), Stmt::Expr(last, None)] = &b.block.stmts[..]
            && let Some(init) = l.init.as_ref().filter(|i| i.diverge.is_none())
            && let (name, ty) = (match &l.pat {
                Pat::Type(t) => (&*t.pat, Some(&*t.ty)),
                name => (name, None),
            })
            && matches!(name, Pat::Ident(name) if name.by_ref.is_none() && is_name(last, &name.ident.to_string()))
        {
            let value = &self.text[at(&*init.expr)];
            let value = match (ty, &*init.expr) {
                (None, _) => Some(value.to_string()),
                (Some(ty), Expr::MethodCall(m)) if m.method == "collect" && m.turbofish.is_none() => {
                    value.strip_suffix("()").map(|v| format!("{v}::<{}>()", &self.text[at(ty)]))
                }
                _ => None,
            };
            if let Some(value) = value {
                self.edits.put(at(&*c.body), value);
                self.found = true;
                return;
            }
        }
        let gives = self.gives.take();
        visit::visit_expr_closure(self, c);
        self.gives = gives;
    }

    fn visit_expr_method_call(&mut self, m: &'a syn::ExprMethodCall) {
        visit::visit_expr_method_call(self, m);
        // `x.iter()` for `(&x).into_iter()`
        if m.method == "into_iter"
            && let Expr::Paren(p) = &*m.receiver
            && let Expr::Reference(r) = &*p.expr
            && matches!(&*r.expr, Expr::Path(_) | Expr::Field(_) | Expr::Index(_) | Expr::MethodCall(_))
        {
            let how = if r.mutability.is_some() { "iter_mut" } else { "iter" };
            self.edits.put(at(&*m.receiver).start..at(&*r.expr).start, "");
            self.edits.put(at(&*r.expr).end..at(&m.method).end, format!(".{how}"));
            self.found = true;
        }
        // Letters that are numbers on the way to a test of letters.
        if (m.method == "all" || m.method == "any")
            && let Expr::MethodCall(first) = &*m.receiver
            && first.method == "map"
            && first.args.first().is_some_and(|f| f.to_token_stream().to_string() == "| c | c as i32")
            && let Some(test) = m.args.first().and_then(letter_test)
        {
            let step = format!("{}({})", m.method, &self.text[at(test)]);
            self.edits.put(at(&first.method).start..at(m).end, step);
            self.found = true;
        }
        if m.method == "map_or"
            && m.args.len() == 2
            && is_itself(&m.args[1])
            && matches!(&m.args[0], Expr::Lit(l) if matches!(l.lit, syn::Lit::Str(_)))
        {
            let other = &self.text[at(&m.args[0])];
            if let Expr::MethodCall(first) = &*m.receiver
                && first.method == "map"
                && let Some(Expr::Path(_)) = first.args.first()
            {
                let step = &self.text[at(&first.args[0])];
                self.edits.put(at(&first.method).start..at(m).end, format!("map_or({other}, {step})"));
                self.found = true;
            } else if lends_text(&m.receiver)
                || self.types.of(&m.receiver, self.locals).is_some_and(|t| holds_text(&t))
            {
                self.edits.put(at(&m.method).start..at(m).end, format!("unwrap_or({other})"));
                self.found = true;
            }
        }
    }

    // `Some(c @ ('/' | '"')) => out.push(c)` for `Some('/' | '"') => out.push(self.c.unwrap())`
    fn visit_expr_match(&mut self, m: &'a syn::ExprMatch) {
        visit::visit_expr_match(self, m);
        let Expr::Field(place) = &*m.expr else { return };
        let syn::Member::Named(field) = &place.member else { return };
        let asked = format!("{}.unwrap()", &self.text[at(place)]);
        for arm in &m.arms {
            let all: Vec<&Pat> = match &arm.pat {
                Pat::Or(all) => all.cases.iter().collect(),
                one => vec![one],
            };
            let Some(what) = all.into_iter().map(value_there).collect::<Option<Vec<_>>>() else { continue };
            let mut names = HashSet::new();
            names_in(arm.body.to_token_stream(), &mut names);
            let range = at(&*arm.body);
            let body = &self.text[range.clone()];
            if arm.guard.is_some()
                || body.matches(&asked).count() != 1
                || names.contains(&field.to_string())
                || !reads_first(&arm.body, &asked, self.text)
            {
                continue;
            }
            let several = what.len() > 1 || matches!(what[0], Pat::Or(_));
            let what: Vec<&str> = what.into_iter().map(|q| &self.text[at(q)]).collect();
            let what = if several { format!("({})", what.join(" | ")) } else { what.join("") };
            self.edits.put(at(&arm.pat), format!("Some({field} @ {what})"));
            let from = range.start + body.find(&asked).expect("counted above");
            self.edits.put(from..from + asked.len(), field.to_string());
            self.found = true;
        }
    }

    fn visit_expr_paren(&mut self, p: &'a syn::ExprParen) {
        if let Expr::If(i) = &*p.expr
            && let Some(new) = self.or_other(i)
        {
            self.edits.put(at(p), new);
            self.found = true;
            return;
        }
        visit::visit_expr_paren(self, p);
    }

    fn visit_expr_if(&mut self, i: &'a syn::ExprIf) {
        if let Some(new) = self.or_other(i) {
            self.edits.put(at(i), new);
            self.found = true;
            return;
        }
        visit::visit_expr_if(self, i);
    }

    fn visit_expr_binary(&mut self, b: &'a syn::ExprBinary) {
        visit::visit_expr_binary(self, b);
        // `a == b` for `Rc::new(a) == Rc::new(b)`
        if matches!(b.op, syn::BinOp::Eq(_) | syn::BinOp::Ne(_))
            && let (Some(l), Some(r)) = (behind_pointer(&b.left), behind_pointer(&b.right))
        {
            for (whole, inner) in [(&*b.left, l), (&*b.right, r)] {
                self.edits.put(at(whole).start..at(inner).start, "");
                self.edits.put(at(inner).end..at(whole).end, "");
            }
            self.found = true;
        }
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        for e in arguments(m).into_iter().flatten() {
            self.visit_expr(e);
        }
    }

    fn visit_item(&mut self, _: &'a syn::Item) {}
}

impl Look<'_, '_> {
    /// `name.map_or(0, |name| name.len())` for `if let Some(name) = name { name.len() } else { 0 }`.
    fn or_other(&self, i: &syn::ExprIf) -> Option<String> {
        let Expr::Let(l) = &*i.cond else { return None };
        let Pat::TupleStruct(some) = &*l.pat else { return None };
        let (true, [Pat::Ident(name)]) =
            (some.path.is_ident("Some"), &some.elems.iter().collect::<Vec<_>>()[..])
        else {
            return None;
        };
        if name.mutability.is_some() || name.by_ref.is_some() {
            return None;
        }
        let (of, lent) = match &*l.expr {
            Expr::Reference(r) if r.mutability.is_none() => (&*r.expr, ".as_ref()"),
            e => (e, ""),
        };
        let place = matches!(of, Expr::Path(_) | Expr::Field(_) | Expr::MethodCall(_) | Expr::Call(_));
        let Expr::Block(other) = &*i.else_branch.as_ref()?.1 else { return None };
        let ([Stmt::Expr(found, None)], [Stmt::Expr(other, None)]) =
            (&i.then_branch.stmts[..], &other.block.stmts[..])
        else {
            return None;
        };
        let literal = |e: &Expr| matches!(e, Expr::Lit(_));
        let known = match other {
            Expr::Unary(u) => literal(&u.expr),
            e => literal(e) || is_name(e, "None"),
        };
        let name = name.ident.to_string();
        if !place || !known || !is_plain(found) || is_name(found, &name) {
            return None;
        }
        let (of, found, other) = (&self.text[at(of)], &self.text[at(found)], &self.text[at(other)]);
        let new = match other {
            "false" => format!("{of}{lent}.is_some_and(|{name}| {found})"),
            "true" => format!("{of}{lent}.is_none_or(|{name}| {found})"),
            "None" => match found.strip_prefix("Some(").and_then(|f| f.strip_suffix(')')) {
                Some(_) => return None,
                None => format!("{of}{lent}.and_then(|{name}| {found})"),
            },
            _ => format!("{of}{lent}.map_or({other}, |{name}| {found})"),
        };
        (new.len() <= 80 && !new.contains('\n')).then_some(new)
    }
}

/// Whether the expression is short of anything that leaves it, changes something, or has statements.
fn is_plain(e: &Expr) -> bool {
    struct Plain(bool);
    impl<'a> Visit<'a> for Plain {
        fn visit_expr(&mut self, e: &'a Expr) {
            self.0 &= match e {
                Expr::Binary(b) => !is_assignment(&b.op),
                Expr::Path(_)
                | Expr::Lit(_)
                | Expr::Field(_)
                | Expr::Index(_)
                | Expr::MethodCall(_)
                | Expr::Call(_)
                | Expr::Cast(_)
                | Expr::Paren(_)
                | Expr::Reference(_)
                | Expr::Unary(_) => true,
                _ => false,
            };
            visit::visit_expr(self, e);
        }
    }
    let mut plain = Plain(true);
    plain.visit_expr(e);
    plain.0
}

/// The values that `Some(..)` is for.
fn value_there(pat: &Pat) -> Option<&Pat> {
    let Pat::TupleStruct(p) = pat else { return None };
    let what = p.elems.first().filter(|_| p.path.is_ident("Some") && p.elems.len() == 1)?;
    let value = |q: &Pat| matches!(q, Pat::Lit(_) | Pat::Range(_));
    let fits = if let Pat::Or(all) = what { all.cases.iter().all(value) } else { value(what) };
    fits.then_some(what)
}

/// Whether the call `e` gives this to what it calls, and nothing before it changes anything.
fn reads_first(e: &Expr, asked: &str, text: &str) -> bool {
    fn quiet(e: &Expr) -> bool {
        const LOOKS: [&str; 6] = ["as_mut", "as_ref", "as_deref", "as_deref_mut", "unwrap", "len"];
        match e {
            Expr::Path(_) | Expr::Lit(_) => true,
            Expr::Field(f) => quiet(&f.base),
            Expr::Reference(r) => quiet(&r.expr),
            Expr::MethodCall(m) => {
                LOOKS.contains(&&*m.method.to_string()) && quiet(&m.receiver) && m.args.is_empty()
            }
            _ => false,
        }
    }
    let args: Vec<&Expr> = match e {
        Expr::MethodCall(m) => std::iter::once(&*m.receiver).chain(&m.args).collect(),
        Expr::Call(c) => c.args.iter().collect(),
        _ => return false,
    };
    let before = args.iter().take_while(|a| &text[at(**a)] != asked).count();
    before < args.len() && args[..before].iter().all(|a| quiet(a))
}

/// The object that is put behind a pointer: `a` in `Rc::new(a)`.
fn behind_pointer(e: &Expr) -> Option<&Expr> {
    let Expr::Call(c) = e else { return None };
    let Expr::Path(p) = &*c.func else { return None };
    let is_new = p.path.segments.len() == 2
        && matches!(p.path.segments[0].ident.to_string().as_str(), "Rc" | "Box")
        && p.path.segments[1].ident == "new";
    // `Row { .. } == other` begins a block where a condition ends.
    c.args.first().filter(|a| is_new && !matches!(a, Expr::Struct(_)))
}

/// `found.as_deref()`, and `found.and_then(|it| it.as_deref())`
fn lends_text(e: &Expr) -> bool {
    let Expr::MethodCall(m) = e else { return false };
    m.method == "as_deref"
        || m.method == "and_then" && matches!(m.args.first(), Some(Expr::Closure(c)) if lends_text(&c.body))
}

/// `Option<&str>`
fn holds_text(ty: &Type) -> bool {
    let Type::Path(p) = ty else { return false };
    let Some(last) = p.path.segments.last().filter(|s| s.ident == "Option") else { return false };
    let syn::PathArguments::AngleBracketed(args) = &last.arguments else { return false };
    matches!(args.args.first(), Some(syn::GenericArgument::Type(Type::Reference(r)))
        if matches!(&*r.elem, Type::Path(p) if p.path.is_ident("str")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_last_call_gives_is_given() {
        let check = "fn check(n: i32) -> Result<(), String> {\nif n > 3 {\nErr(String::new())\n} else {\nOk(())\n}\n}\n\n";
        let text =
            format!("{check}fn all(n: i32) -> Result<(), String> {{\ncheck(1)?;\ncheck(n)?;\nOk(())\n}}\n");
        let new = format!("{check}fn all(n: i32) -> Result<(), String> {{\ncheck(1)?;\ncheck(n)\n}}\n");
        assert_eq!(direct(&text).as_deref(), Some(&*new));
        // Another failure becomes this one on the way.
        let other =
            text.replace("fn all(n: i32) -> Result<(), String>", "fn all(n: i32) -> Result<(), Error>");
        assert_eq!(direct(&other), None);
    }

    #[test]
    fn what_a_closure_calls_last_is_what_it_gives() {
        let check = "fn check(n: i32) -> Result<(), String> {\nOk(())\n}\n\n";
        let text = format!("{check}fn all() {{\nfails(|| {{\ncheck(1)?;\nOk(())\n}});\n}}\n");
        let new = format!("{check}fn all() {{\nfails(|| check(1));\n}}\n");
        assert_eq!(direct(&text), Some(new));
        // What it gives else is dropped.
        let other = |text: &str| text.replace("i32) -> Result<()", "i32) -> Result<i32");
        let new = format!("{check}fn all() {{\nfails(|| check(1).map(|_| ()));\n}}\n");
        assert_eq!(direct(&other(&text)), Some(other(&new)));
    }

    #[test]
    fn a_closure_gives_its_value_without_a_name() {
        let text = "fn f(rows: &[Row]) -> Vec<String> {\nrows.iter().map(|r| {\nlet row: String = r.cells().collect();\nrow\n}).collect()\n}\n";
        let new = "fn f(rows: &[Row]) -> Vec<String> {\nrows.iter().map(|r| r.cells().collect::<String>()).collect()\n}\n";
        assert_eq!(direct(text).as_deref(), Some(new));
        assert_eq!(direct(&text.replace("collect();", "sum();")), None);
    }

    #[test]
    fn letters_are_tested_as_letters() {
        let text = "fn f(part: &str) -> bool {\npart.chars().map(|c| c as i32)\
                    .all(|it| char::from_u32(it as u32).is_some_and(|c| c.is_ascii_digit()))\n}\n";
        let new = "fn f(part: &str) -> bool {\npart.chars().all(|c| c.is_ascii_digit())\n}\n";
        assert_eq!(direct(text).as_deref(), Some(new));
    }

    #[test]
    fn a_text_that_can_be_missing_has_another() {
        let head = "fn show(name: Option<&str>, kept: Option<&String>) {\n";
        let text = format!(
            "{head}println!(\"{{}} {{}}\", name.map_or(\"null\", |it| it), kept.map_or(\"null\", |it| it));\n}}\n"
        );
        let new = text.replacen("map_or(\"null\", |it| it)", "unwrap_or(\"null\")", 1);
        assert_eq!(direct(&text).as_deref(), Some(&*new));
    }

    #[test]
    fn what_an_arm_is_for_has_a_name() {
        let text = |arm: &str| {
            format!(
                "fn add(&mut self, out: &mut String) {{\nmatch self.c {{\n{arm},\n_ => self.step(),\n}}\n}}\n"
            )
        };
        assert_eq!(
            direct(&text("Some('/' | '\"') => out.push(self.c.unwrap())")),
            Some(text("Some(c @ ('/' | '\"')) => out.push(c)"))
        );
        assert_eq!(direct(&text("Some('/') => self.next().push(self.c.unwrap())")), None);
    }

    #[test]
    fn a_choice_in_a_sum_is_a_call() {
        let text = |of: &str| format!("fn sum(n: i32, x: Option<Row>) -> i32 {{\nn + {of}\n}}\n");
        let new = |of: &str| direct(&text(of));
        assert_eq!(
            new("(if let Some(x) = &x { x.len } else { -1 })"),
            Some(text("x.as_ref().map_or(-1, |x| x.len)"))
        );
        assert_eq!(new("(if let Some(x) = x { x.len()? } else { -1 })"), None);
    }

    #[test]
    fn what_a_call_gives_is_returned() {
        let head = "fn check(n: i32) -> Result<(), String> {\nErr(String::new())\n}\n\n";
        let text = format!(
            "{head}fn all(n: i32) -> Result<(), String> {{\nif n > 3 {{\ncheck(n)?;\nreturn Ok(());\n}}\nOk(())\n}}\n"
        );
        let new = text.replace("check(n)?;\nreturn Ok(());", "return check(n);");
        assert_eq!(direct(&text).as_deref(), Some(&*new));
    }

    #[test]
    fn what_can_be_missing_has_a_way_of_its_own() {
        let text = |code: &str| format!("fn cost(name: Option<&str>) -> i32 {{\n{code}\n}}\n");
        let new = |code: &str| direct(&text(code));
        assert_eq!(
            new("3 + (if let Some(name) = name { size(name) } else { -1 })"),
            Some(text("3 + name.map_or(-1, |name| size(name))"))
        );
        assert_eq!(
            new("keep(if let Some(it) = &self.kept { it.done } else { false })"),
            Some(text("keep(self.kept.as_ref().is_some_and(|it| it.done))"))
        );
        assert_eq!(new("if let Some(name) = name { read(name)? } else { 0 }"), None);
    }

    #[test]
    fn what_is_compared_needs_no_pointer() {
        let text = "fn same(n: i32) -> bool {\nRc::new(Row::new(n)) == Rc::new(Row::new(2))\n}\n";
        let new = "fn same(n: i32) -> bool {\nRow::new(n) == Row::new(2)\n}\n";
        assert_eq!(direct(text).as_deref(), Some(new));
    }

    #[test]
    fn what_an_object_is_made_of_needs_no_name() {
        let text = |body: &str| format!("fn new(size: usize) -> Grid {{\n{body}\n}}\n");
        let new = |body: &str| direct(&text(body));
        assert_eq!(
            new("let rows = vec![Vec::new(); size];\nlet n = 1;\nGrid { n, rows, size }"),
            Some(text("Grid { n: 1, rows: vec![Vec::new(); size], size }"))
        );
        assert_eq!(new("let rows = read(size);\nGrid { rows }"), None);
        assert_eq!(new("let rows = vec![0];\nGrid { len: rows.len(), rows }"), None);
    }

    #[test]
    fn what_is_given_once_needs_no_name() {
        let text = |body: &str| format!("fn add(v: &mut Vec<i32>, speed: i32, n: i32) {{\n{body}\n}}\n");
        let new = |body: &str| direct(&text(body));
        assert_eq!(new("let item = speed;\nv.push(item);"), Some(text("v.push(speed);")));
        assert_eq!(new("let item = -speed;\nv.push(item);"), Some(text("v.push(-speed);")));
        let twice = "let item = speed;\nv.push(item);\nlet item = n;\nv.push(item);";
        assert_eq!(new(twice), Some(text("v.push(speed);\nv.push(n);")));
        // A name that says something, one that is needed again, and one that is needed later.
        assert_eq!(new("let change = -speed;\nv.push(change);"), None);
        assert_eq!(new("let item = speed;\nv.push(item);\nv.push(item);"), None);
        assert_eq!(new("let item = speed;\nfor _ in 0..n {\nv.push(item);\n}"), None);
    }

    #[test]
    fn each_way_gives_what_its_call_does() {
        let read = "fn read(n: i32) -> Result<(), String> {\nOk(())\n}\n\n";
        let text = format!(
            "{read}fn all(n: i32) -> Result<(), String> {{\nmatch n {{\n1 => {{\nread(1)?;\n}}\n2 => read(2)?,\n_ => {{\nreturn Err(String::new());\n}}\n}}\nOk(())\n}}\n"
        );
        let new = format!(
            "{read}fn all(n: i32) -> Result<(), String> {{\nmatch n {{\n1 => {{\nread(1)\n}}\n2 => read(2),\n_ => {{\nErr(String::new())\n}}\n}}\n}}\n"
        );
        assert_eq!(direct(&text).as_deref(), Some(&*new));
        // One that just ends has to say that it is done.
        assert_eq!(direct(&text.replace("read(2)?", "drop(n)")), None);
    }
}
