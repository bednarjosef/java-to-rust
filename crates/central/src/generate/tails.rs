//! What happens anyway needs no word: the `break 'next` at the end of a block that ends there, and the
//! `continue` at the end of a turn. A block that nothing leaves any more is no block. Neither is there
//! a choice in a choice: `if near && let Some(owner) = unit.owner` for
//! `if let Some(owner) = if near { unit.owner } else { None }`.

use super::edits::{At, Edits, at};
use super::maybe::opposite;
use super::syntax::{all_functions, bare, names_in, still};
use hashbrown::HashSet;
use quote::ToTokens;
use syn::visit::{self, Visit};
use syn::{Block, Expr, Label, Lifetime, Pat, Stmt};

/// Methods that only look at something.
const LOOKS: [&str; 5] = ["is_some", "is_none", "is_empty", "len", "is_ok"];

pub fn tails(text: &str) -> Option<String> {
    let mut out: Option<String> = ended(text);
    // What is gone can leave the end to what was before it.
    for _ in 0..4 {
        let Some(next) = once(out.as_deref().unwrap_or(text)) else { break };
        out = Some(next);
    }
    out
}

/// The program without what comes after something that never goes on: `let copy = return Err(..);`.
fn ended(text: &str) -> Option<String> {
    let file = syn::parse_file(text).ok()?;
    let mut over = Over { edits: Edits::new(text), found: false };
    all_functions(&file).for_each(|f| over.visit_block(f.3));
    over.found.then(|| over.edits.rendered(&(0..text.len())))
}

struct Over<'t> {
    edits: Edits<'t>,
    found: bool,
}

/// What never goes on in the statement, and all of it is.
fn over(s: &Stmt) -> Option<At> {
    let fails = |m: &syn::Macro| ["panic", "unreachable", "todo"].iter().any(|n| m.path.is_ident(n));
    let never = |e: &Expr| match e {
        Expr::Return(_) | Expr::Break(_) | Expr::Continue(_) => true,
        Expr::Macro(m) => fails(&m.mac),
        _ => false,
    };
    match s {
        Stmt::Local(l) => l.init.as_ref().map(|i| &*i.expr).filter(|e| never(e)).map(at),
        Stmt::Expr(e, _) => Some(e).filter(|e| never(e)).map(at),
        Stmt::Macro(m) => fails(&m.mac).then(|| at(&m.mac)),
        Stmt::Item(_) => None,
    }
}

impl<'a> Visit<'a> for Over<'_> {
    fn visit_block(&mut self, b: &'a Block) {
        let found = b.stmts.iter().enumerate().find_map(|(i, s)| over(s).map(|e| (i, e)));
        if let Some((i, e)) = found
            && let (Some(last), [first, ..]) = (b.stmts.last(), &b.stmts[i..])
            && i + 1 < b.stmts.len()
            && !b.stmts[i..].iter().any(|s| matches!(s, Stmt::Item(_)))
        {
            let semi = if matches!(last, Stmt::Expr(_, None)) { "" } else { ";" };
            let text = self.edits.text(&e).to_string();
            self.edits.put(at(first).start..at(last).end, format!("{text}{semi}"));
            self.found = true;
            return;
        }
        visit::visit_block(self, b);
    }
}

fn once(text: &str) -> Option<String> {
    let file = syn::parse_file(text).ok()?;
    let mut look = Look { edits: Edits::new(text), opened: Vec::new(), again: Vec::new(), found: false };
    all_functions(&file).for_each(|f| look.visit_block(f.3));
    look.found.then(|| look.edits.rendered(&(0..text.len())))
}

struct Look<'t> {
    edits: Edits<'t>,
    /// Where the blocks begin that are gone.
    opened: Vec<usize>,
    /// Where those begin that are written again as a whole.
    again: Vec<usize>,
    found: bool,
}

/// What ends here anyway.
#[derive(Clone, Copy)]
enum End<'a> {
    Block(&'a Lifetime),
    Turn(Option<&'a Label>),
}

impl End<'_> {
    fn is(&self, e: &Expr) -> bool {
        match (self, e) {
            (End::Block(own), Expr::Break(b)) => {
                b.expr.is_none() && b.label.as_ref().is_some_and(|l| l.ident == own.ident)
            }
            (End::Turn(own), Expr::Continue(c)) => {
                c.label.as_ref().is_none_or(|l| own.is_some_and(|own| own.name.ident == l.ident))
            }
            _ => false,
        }
    }

    /// Finds the words that say it at the end of the block.
    fn block(&self, b: &Block, cuts: &mut Vec<(At, &'static str)>) {
        match b.stmts.last() {
            Some(Stmt::Expr(e, semi)) if self.is(e) => {
                let end = semi.map_or(at(e).end, |s| at(&s).end);
                cuts.push((at(e).start..end, ""));
            }
            Some(Stmt::Expr(e, semi)) if self.gives(e).is_some() => {
                self.expr(e, cuts);
                cuts.extend(semi.map(|s| (at(&s), "")));
            }
            Some(Stmt::Expr(e, _)) => self.expr(e, cuts),
            _ => {}
        }
    }

    fn expr(&self, e: &Expr, cuts: &mut Vec<(At, &'static str)>) {
        match e {
            Expr::Block(b) => self.block(&b.block, cuts),
            Expr::If(i) => {
                if !self.is_all(&i.then_branch) {
                    self.block(&i.then_branch, cuts);
                } else if i.else_branch.is_none() && looks(&i.cond) {
                    cuts.push((at(e), ""));
                    return;
                }
                match &i.else_branch {
                    Some((_, e)) if matches!(&**e, Expr::Block(b) if self.is_all(&b.block)) => {
                        cuts.push((at(&i.then_branch).end..at(&**e).end, ""));
                    }
                    Some((_, e)) => self.expr(e, cuts),
                    None => {}
                }
            }
            Expr::Match(m) => {
                for a in &m.arms {
                    if self.is(&a.body) {
                        cuts.push((at(&*a.body), "{}"));
                    } else {
                        self.expr(&a.body, cuts);
                    }
                }
            }
            _ => {
                if let Some(value) = self.gives(e) {
                    cuts.push((at(e).start..at(value).start, ""));
                }
            }
        }
    }

    /// The value that `e` leaves the block with.
    fn gives<'e>(&self, e: &'e Expr) -> Option<&'e Expr> {
        let (End::Block(own), Expr::Break(b)) = (self, e) else { return None };
        b.expr.as_deref().filter(|_| b.label.as_ref().is_some_and(|l| l.ident == own.ident))
    }

    fn is_all(&self, b: &Block) -> bool {
        matches!(&b.stmts[..], [Stmt::Expr(e, _)] if self.is(e))
    }
}

/// How often the block is left by its name.
struct Leaves<'a>(&'a Lifetime, usize);

impl<'a> Visit<'a> for Leaves<'_> {
    fn visit_lifetime(&mut self, l: &'a Lifetime) {
        self.1 += usize::from(l.ident == self.0.ident);
    }
}

struct Names(HashSet<String>);

impl<'a> Visit<'a> for Names {
    fn visit_pat_ident(&mut self, p: &'a syn::PatIdent) {
        self.0.insert(p.ident.to_string());
    }
}

fn bound(e: &Expr) -> HashSet<String> {
    let mut all = Names(HashSet::new());
    all.visit_expr(e);
    all.0
}

/// The names of the locals of the block.
fn names(b: &Block) -> HashSet<String> {
    let mut all = Names(HashSet::new());
    for s in &b.stmts {
        if let Stmt::Local(l) = s {
            all.visit_pat(&l.pat);
        }
    }
    all.0
}

/// Whether the expression does nothing but look.
fn looks(e: &Expr) -> bool {
    match e {
        Expr::MethodCall(m) => LOOKS.iter().any(|l| m.method == l) && m.args.is_empty() && looks(&m.receiver),
        Expr::Binary(b) => looks(&b.left) && looks(&b.right) && !super::syntax::is_assignment(&b.op),
        Expr::Unary(u) => looks(&u.expr),
        Expr::Field(f) => looks(&f.base),
        Expr::Paren(p) => looks(&p.expr),
        e => still(e),
    }
}

impl Look<'_> {
    fn cut(&mut self, cuts: Vec<(At, &'static str)>) {
        self.found |= !cuts.is_empty();
        for (part, with) in cuts {
            // With its line, where nothing else is on it.
            let alone = part.start > 0
                && self.edits.text(&(part.start - 1..part.start)) == "\n"
                && self.edits.text(&(part.end..part.end + 1)) == "\n";
            let line = usize::from(with.is_empty() && alone);
            self.edits.put(part.start..part.end + line, with);
        }
    }

    /// The block without its name and its braces, where nothing leaves it; `value`: it gives the
    /// value of the block around it.
    fn opened(&mut self, b: &syn::ExprBlock, value: bool, rest: &[Stmt]) {
        let Some(label) = &b.label else { return };
        let mut after = HashSet::new();
        rest.iter().for_each(|s| names_in(s.to_token_stream(), &mut after));
        let mut leaves = Leaves(&label.name, 0);
        leaves.visit_block(&b.block);
        if leaves.1 > 0 || !names(&b.block).is_disjoint(&after) {
            return;
        }
        let braces = b.block.brace_token.span;
        let last = match b.block.stmts.last() {
            Some(Stmt::Expr(e, None)) if !value && !ends_itself(e) => ";",
            _ => "",
        };
        self.opened.push(at(label).start);
        let begins = braces.open().byte_range().end;
        let line = usize::from(self.edits.text(&(begins..begins + 1)) == "\n");
        self.edits.put(at(label).start..begins + line, "");
        let ends = braces.close().byte_range();
        let line = usize::from(self.edits.text(&(ends.start - 1..ends.start)) == "\n");
        self.edits.put(ends.start - line..ends.end, last);
        self.found = true;
    }

    /// `after`: the names in what runs once the condition holds.
    fn condition(&mut self, c: &Expr, after: &HashSet<String>) {
        match c {
            Expr::Binary(b) if matches!(b.op, syn::BinOp::And(_)) => {
                let mut then = after.clone();
                names_in(b.right.to_token_stream(), &mut then);
                self.condition(&b.left, &then);
                self.condition(&b.right, after);
            }
            Expr::Let(l) if is_some(&l.pat) => {
                let shown = |e: &dyn Fn() -> At| self.edits.text(&e()).to_string();
                let (test, value) = match bare(&l.expr) {
                    Expr::If(i) => {
                        let Some((_, other)) = &i.else_branch else { return };
                        let (Expr::Block(other), Some(value)) = (&**other, value(&i.then_branch)) else {
                            return;
                        };
                        if !matches!(self::value(&other.block), Some(e) if is_none(e)) {
                            return;
                        }
                        let test = shown(&|| at(&*i.cond));
                        let either = matches!(&*i.cond, Expr::Binary(b) if matches!(b.op, syn::BinOp::Or(_)));
                        (if either { format!("({test})") } else { test }, value)
                    }
                    Expr::Match(m) => {
                        let [one, other] = &m.arms[..] else { return };
                        let rest = match &other.pat {
                            Pat::Wild(_) => true,
                            Pat::Ident(p) => p.ident == "None" && is_some(&one.pat),
                            _ => false,
                        };
                        if !rest || other.guard.is_some() || !is_none(&other.body) || has_brace(&m.expr) {
                            return;
                        }
                        let test = format!("let {} = {}", shown(&|| at(&one.pat)), shown(&|| at(&*m.expr)));
                        let test = match &one.guard {
                            Some((_, g)) => format!("{test} && {}", shown(&|| at(&**g))),
                            None => test,
                        };
                        let value = match &*one.body {
                            Expr::Block(b) => self::value(&b.block),
                            e => Some(e),
                        };
                        let Some(value) = value else { return };
                        (test, value)
                    }
                    _ => return,
                };
                // The names that the test gives are there from now on.
                let clashes = syn::parse_str::<Expr>(&format!("if {test} {{}}"))
                    .map_or(true, |e| !bound(&e).is_disjoint(after));
                if has_brace(value) || clashes {
                    return;
                }
                let new = format!("{test} && let {} = {}", shown(&|| at(&*l.pat)), shown(&|| at(value)));
                self.edits.put(at(l), new);
                self.found = true;
            }
            _ => {}
        }
    }
}

/// The value of a block that does nothing else.
fn value(b: &Block) -> Option<&Expr> {
    match &b.stmts[..] {
        [Stmt::Expr(e, None)] => Some(e),
        _ => None,
    }
}

fn is_none(e: &Expr) -> bool {
    super::syntax::is_name(e, "None")
}

fn is_some(p: &Pat) -> bool {
    matches!(p, Pat::TupleStruct(p) if p.path.is_ident("Some"))
}

fn has_brace(e: &Expr) -> bool {
    e.to_token_stream().into_iter().any(
        |t| matches!(t, proc_macro2::TokenTree::Group(g) if g.delimiter() == proc_macro2::Delimiter::Brace),
    )
}

/// Whether the expression is a statement without a `;`.
fn ends_itself(e: &Expr) -> bool {
    matches!(
        e,
        Expr::If(_)
            | Expr::Match(_)
            | Expr::Block(_)
            | Expr::While(_)
            | Expr::ForLoop(_)
            | Expr::Loop(_)
            | Expr::Unsafe(_)
    )
}

/// Where a block is left early: a test that does something else first, or `let Some(x) = y else`.
enum Guard<'a> {
    Test(&'a syn::ExprIf, &'a [Stmt]),
    Let(&'a syn::Local),
}

/// What of `break 'next` there is at most, where the rest of the block goes into a choice instead.
const GUARDS: usize = 3;

fn guard<'a>(s: &'a Stmt, own: End) -> Option<Guard<'a>> {
    match s {
        Stmt::Expr(Expr::If(i), _) if i.else_branch.is_none() => match &i.then_branch.stmts[..] {
            [before @ .., Stmt::Expr(e, _)] if own.is(e) => Some(Guard::Test(i, before)),
            _ => None,
        },
        Stmt::Local(l) => {
            let Expr::Block(other) = &*l.init.as_ref()?.diverge.as_ref()?.1 else { return None };
            own.is_all(&other.block).then_some(Guard::Let(l))
        }
        _ => None,
    }
}

impl Look<'_> {
    /// `if !c { .. }` for `if c { break 'next; } ..`, where nothing else leaves the block.
    fn chosen(&self, b: &syn::ExprBlock) -> Option<String> {
        let label = b.label.as_ref()?;
        let mut leaves = Leaves(&label.name, 0);
        leaves.visit_block(&b.block);
        let own = End::Block(&label.name);
        let guards: Vec<Option<Guard>> = b.block.stmts.iter().map(|s| guard(s, own)).collect();
        let n = guards.iter().flatten().count();
        if leaves.1 != n || n == 0 || n > GUARDS || guards.last()?.is_some() {
            return None;
        }
        let mut code = String::new();
        // The tests that nothing is between.
        let mut tests: Vec<String> = Vec::new();
        let close = |tests: &mut Vec<String>, code: &mut String| {
            if !tests.is_empty() {
                code.push_str(&format!("if {} {{\n", tests.join(" && ")));
                tests.clear();
            }
        };
        let mut open = 0;
        for (s, g) in b.block.stmts.iter().zip(&guards) {
            match g {
                Some(Guard::Test(i, [])) => {
                    let (test, one) = opposite(&i.cond, &self.edits)?;
                    tests.push(if one { format!("({test})") } else { test });
                }
                Some(Guard::Test(i, before)) => {
                    open += usize::from(!tests.is_empty());
                    close(&mut tests, &mut code);
                    let before: Vec<String> = before.iter().map(|s| self.edits.rendered(&at(s))).collect();
                    let test = self.edits.rendered(&at(&*i.cond));
                    code.push_str(&format!("if {test} {{\n{}\n}} else {{\n", before.join("\n")));
                    open += 1;
                }
                Some(Guard::Let(l)) => {
                    let value = &*l.init.as_ref()?.expr;
                    if has_brace(value) {
                        return None;
                    }
                    let (pat, value) = (self.edits.rendered(&at(&l.pat)), self.edits.rendered(&at(value)));
                    tests.push(format!("let {pat} = {value}"));
                }
                None => {
                    open += usize::from(!tests.is_empty());
                    close(&mut tests, &mut code);
                    code.push_str(&self.edits.rendered(&at(s)));
                    code.push('\n');
                }
            }
        }
        code.push_str(&vec!["}"; open].join("\n"));
        Some(code)
    }
}

impl<'a> Visit<'a> for Look<'_> {
    fn visit_block(&mut self, b: &'a Block) {
        for (i, s) in b.stmts.iter().enumerate() {
            match s {
                Stmt::Expr(Expr::Block(inner), semi)
                    if inner.label.is_some()
                        && (semi.is_some() || i + 1 < b.stmts.len())
                        && let Some(new) = self.chosen(inner) =>
                {
                    self.edits.instead(at(s), new);
                    self.again.push(at(inner).start);
                    self.found = true;
                }
                Stmt::Expr(Expr::Block(inner), semi) if inner.label.is_some() => {
                    let rest = &b.stmts[i + 1..];
                    self.opened(inner, rest.is_empty() && semi.is_none(), rest);
                }
                Stmt::Expr(Expr::If(test), _)
                    if test.then_branch.stmts.is_empty()
                        && test.else_branch.is_none()
                        && looks(&test.cond)
                        && (i + 1 < b.stmts.len()) =>
                {
                    self.edits.without(at(s));
                    self.found = true;
                }
                _ => {}
            }
        }
        visit::visit_block(self, b);
    }

    fn visit_expr_block(&mut self, b: &'a syn::ExprBlock) {
        if self.again.contains(&at(b).start) {
            return;
        }
        if let Some(label) = &b.label {
            let mut cuts = Vec::new();
            End::Block(&label.name).block(&b.block, &mut cuts);
            let mut leaves = Leaves(&label.name, 0);
            leaves.visit_block(&b.block);
            if leaves.1 == 0 && !self.opened.contains(&at(label).start) {
                cuts.push((at(label).start..b.block.brace_token.span.open().byte_range().start, ""));
            }
            self.cut(cuts);
        }
        visit::visit_expr_block(self, b);
    }

    fn visit_expr_for_loop(&mut self, l: &'a syn::ExprForLoop) {
        self.turn(l.label.as_ref(), &l.body);
        visit::visit_expr_for_loop(self, l);
    }

    fn visit_expr_while(&mut self, l: &'a syn::ExprWhile) {
        self.turn(l.label.as_ref(), &l.body);
        let mut after = HashSet::new();
        names_in(l.body.to_token_stream(), &mut after);
        self.condition(&l.cond, &after);
        visit::visit_expr_while(self, l);
    }

    fn visit_expr_loop(&mut self, l: &'a syn::ExprLoop) {
        self.turn(l.label.as_ref(), &l.body);
        visit::visit_expr_loop(self, l);
    }

    fn visit_expr_if(&mut self, i: &'a syn::ExprIf) {
        let mut after = HashSet::new();
        names_in(i.then_branch.to_token_stream(), &mut after);
        self.condition(&i.cond, &after);
        visit::visit_expr_if(self, i);
    }
}

impl Look<'_> {
    fn turn(&mut self, label: Option<&Label>, body: &Block) {
        let mut cuts = Vec::new();
        End::Turn(label).block(body, &mut cuts);
        self.cut(cuts);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_ends_with_its_value() {
        let text = "fn f() -> i32 {\nlet n = 'value: {\nlet a = 1;\ng();\nbreak 'value a;\n};\nif n > 7 {\n'value: {\ng();\nbreak 'value 7;\n}\n} else {\n'value: {\nif n > 1 {\nbreak 'value 3;\n}\nif n > 0 {\nbreak 'value 2;\n} else {\nn\n}\n}\n}\n}\n";
        let new = "fn f() -> i32 {\nlet n = {\nlet a = 1;\ng();\na\n};\nif n > 7 {\ng();\n7\n} else {\n'value: {\nif n > 1 {\nbreak 'value 3;\n}\nif n > 0 {\n2\n} else {\nn\n}\n}\n}\n}\n";
        assert_eq!(tails(text).as_deref(), Some(new));
    }

    #[test]
    fn what_ends_anyway_is_not_said() {
        let text = "fn f() {\n'next: {\nmatch a {\nA::B => {\ng();\nbreak 'next;\n}\n_ => break 'next,\n}\n}\ni += 1;\n}\n";
        let out = tails(text).expect("it says so twice");
        let flat: String = out.split_whitespace().collect();
        assert_eq!(flat, "fnf(){matcha{A::B=>{g();}_=>{},}i+=1;}");
        let text = "fn f() {\nfor x in y {\nif x > 1 {\ng(x);\n} else {\ncontinue;\n}\n}\n}\n";
        assert_eq!(tails(text).expect("it says so"), "fn f() {\nfor x in y {\nif x > 1 {\ng(x);\n}\n}\n}\n");
    }

    #[test]
    fn a_block_that_something_deep_leaves_stays() {
        let text = "fn f() {\n'next: {\nfor x in y {\nif x {\nbreak 'next;\n}\n}\ng();\n}\ni += 1;\n}\n";
        assert!(tails(text).is_none());
    }

    #[test]
    fn what_is_left_early_is_a_choice() {
        let text = "fn f() {\n'next: {\nif a || !b {\nbreak 'next;\n}\nlet Some(x) = c else {\nbreak 'next;\n};\nlet y = x + 1;\nif y > 7 {\nh();\nbreak 'next;\n}\ng(y);\n}\ni += 1;\n}\n";
        let new = "fn f() {\nif !a && b && let Some(x) = c {\nlet y = x + 1;\nif y > 7 {\nh();\n} else {\ng(y);\n}\n}\ni += 1;\n}\n";
        assert_eq!(tails(text).as_deref(), Some(new));
    }

    #[test]
    fn a_choice_within_a_test_is_a_test() {
        let text = "fn f() -> i32 {\nif let Some(o) = if let Some(u) = u && near { u.p } else { None } {\no\n} else {\n0\n}\n}\n";
        let out = tails(text).expect("it is one");
        assert!(out.contains("if let Some(u) = u && near && let Some(o) = u.p {\no\n} else {"), "{out}");
        let text =
            "fn f() {\nif let Some(o) = match u { Some(u) if near => u.p, _ => None } {\ng(o);\n}\n}\n";
        let out = tails(text).expect("it is one");
        assert!(out.contains("if let Some(u) = u && near && let Some(o) = u.p {"), "{out}");
    }
}
