//! Variables that a choice fills, branch by branch, get their values from it together:
//!
//! ```text
//! let side: i32;                                  let (side, cause) = if hidden {
//! let cause: Option<Id>;                              (owner_side, None)
//! if hidden {                                     } else {
//!     cause = None;                 becomes           (self.side(by), Some(self.actions(by)))
//!     side = owner_side;                          };
//! } else {
//!     cause = Some(self.actions(by));
//!     side = self.side(by);
//! }
//! ```
//!
//! What the choice itself is the value of, as in `let last = if hidden { first = 1; 0 } ..`, comes last.

use super::edits::{At, Edits, at};
use super::rounds::each_function;
use super::syntax::{is_assignment, is_name, still, times_alone};
use crate::visit::{self, Visit};
use quote::ToTokens;
use syn::{BinOp, Block, Expr, Pat, Stmt};

/// How many values a choice gives at most.
const MOST: usize = 3;

/// The program with such choices.
pub fn branches(text: &str) -> Option<String> {
    each_function(text, &[(); 6], &mut |f, ()| {
        let mut all = Blocks(Vec::new());
        all.visit_block(f.block);
        all.0.into_iter().find_map(|b| (0..b.stmts.len()).find_map(|n| from(f.text, b, n)))
    })
}

struct Blocks<'a>(Vec<&'a Block>);

impl<'a> Visit<'a> for Blocks<'a> {
    fn visit_block(&mut self, b: &'a Block) {
        self.0.push(b);
        visit::visit_block(self, b);
    }
}

/// A variable that has no value yet.
struct Later<'a> {
    name: &'a syn::Ident,
    changes: bool,
    /// Its type, where a value alone may not say it.
    ty: Option<&'a syn::Type>,
    decl: At,
}

fn later(s: &Stmt) -> Option<Later<'_>> {
    let Stmt::Local(l) = s else { return None };
    if l.init.is_some() {
        return None;
    }
    let (pat, ty) = match &l.pat {
        Pat::Type(t) => (&*t.pat, Some(&*t.ty)),
        pat => (pat, None),
    };
    let Pat::Ident(p) = pat else { return None };
    Some(Later { name: &p.ident, changes: p.mutability.is_some(), ty, decl: at(s) })
}

/// How often the code has the name.
fn has(code: &impl ToTokens, name: &syn::Ident) -> usize {
    times_alone(code.to_token_stream(), name)
}

/// The function where the variable that the statement declares gets its value from a choice.
fn from<'t>(text: &'t str, b: &Block, n: usize) -> Option<Edits<'t>> {
    let first = later(&b.stmts[n])?;
    let k = (n + 1..b.stmts.len()).find(|k| has(&b.stmts[*k], first.name) > 0)?;
    let choice = &b.stmts[k];
    let filled = |l: &Later| b.stmts[n + 1..k].iter().all(|s| later(s).is_some() || has(s, l.name) == 0);
    let mut vars: Vec<Later> = b.stmts[..k].iter().filter_map(later).collect();
    vars.retain(|l| has(choice, l.name) > 0 && filled(l));
    // In the order in which they get their values.
    let place = |l: &Later| {
        let mut set = Set { name: l.name, first: None };
        set.visit_stmt(choice);
        set.first
    };
    vars.sort_by_key(|l| place(l));
    let (whole, own) = match choice {
        Stmt::Expr(e, _) => (e, None),
        Stmt::Local(l) => {
            let init = l.init.as_ref().filter(|i| i.diverge.is_none())?;
            let pat = match &l.pat {
                Pat::Type(t) => &*t.pat,
                pat => pat,
            };
            let Pat::Ident(p) = pat else { return None };
            (&*init.expr, Some(p))
        }
        _ => return None,
    };
    // What a block ends with is what it is worth.
    let last = own.is_none() && k + 1 == b.stmts.len() && matches!(choice, Stmt::Expr(_, None));
    if vars.is_empty()
        || vars.iter().any(|l| place(l).is_none())
        || vars.len() + usize::from(own.is_some()) > MOST
        || last
    {
        return None;
    }
    if !matches!(whole, Expr::If(_) | Expr::Match(_)) {
        return None;
    }
    let mut edits = Edits::new(text);
    let mut fill = Fill { vars: &vars, value: own.is_some(), edits: &mut edits, kept: 0, leaves: 0 };
    fill.choice(whole)?;
    // It is no shorter where most of them have names in the branches as well.
    if fill.kept > 1 || fill.leaves < 2 {
        return None;
    }
    let rest = &b.stmts[k + 1..];
    let names = vars.iter().map(|l| {
        let mut changed = Changed { name: l.name, found: false };
        rest.iter().for_each(|s| changed.visit_stmt(s));
        format!("{}{}", if l.changes && changed.found { "mut " } else { "" }, l.name)
    });
    let names: Vec<String> = names.chain(own.map(|p| edits.text(&at(p)).to_string())).collect();
    let types = vars.iter().map(|l| l.ty);
    let head = match &names[..] {
        [one] => {
            let ty = types.into_iter().flatten().next().filter(|t| !is_plain(t));
            ty.map_or(one.clone(), |t| format!("{one}: {}", edits.text(&at(t))))
        }
        all => {
            // The types of all, or of none.
            if types.into_iter().flatten().any(|t| !is_plain(t)) {
                return None;
            }
            format!("({})", all.join(", "))
        }
    };
    // With its first word: what is put right behind something that goes would go, too.
    let word = if matches!(whole, Expr::If(_)) { "if" } else { "match" };
    edits.put(at(choice).start..at(whole).start + word.len(), format!("let {head} = {word}"));
    edits.put(at(whole).end..at(choice).end, ";");
    vars.iter().for_each(|l| edits.without(l.decl.clone()));
    Some(edits)
}

/// Whether what goes there says the type, too.
fn is_plain(ty: &syn::Type) -> bool {
    match ty {
        syn::Type::Path(p) => p.path.segments.last().is_some_and(|s| match &s.arguments {
            syn::PathArguments::None => {
                let number = ["i8", "i16", "i64", "u8", "u16", "u32", "u64", "f32"];
                !number.iter().any(|n| s.ident == n)
            }
            _ => s.ident == "Option" || s.ident == "Rc",
        }),
        syn::Type::Array(_) => true,
        _ => false,
    }
}

/// Where a name gets its first value.
struct Set<'n> {
    name: &'n syn::Ident,
    first: Option<usize>,
}

impl<'a> Visit<'a> for Set<'_> {
    fn visit_expr_assign(&mut self, a: &'a syn::ExprAssign) {
        if matches!(&*a.left, Expr::Path(p) if p.path.is_ident(self.name)) {
            self.first = self.first.or(Some(at(a).start));
        }
        visit::visit_expr_assign(self, a);
    }
}

/// Whether something can change what has the name.
struct Changed<'n> {
    name: &'n syn::Ident,
    found: bool,
}

impl Changed<'_> {
    fn on(&mut self, e: &Expr) {
        match e {
            Expr::Path(p) => self.found |= p.path.is_ident(self.name),
            Expr::Field(f) => self.on(&f.base),
            Expr::Index(i) => self.on(&i.expr),
            Expr::MethodCall(m) => self.on(&m.receiver),
            Expr::Paren(p) => self.on(&p.expr),
            _ => {}
        }
    }
}

impl<'a> Visit<'a> for Changed<'_> {
    fn visit_expr(&mut self, e: &'a Expr) {
        match e {
            Expr::Assign(a) => self.on(&a.left),
            Expr::Binary(b) if is_assignment(&b.op) => self.on(&b.left),
            Expr::Reference(r) if r.mutability.is_some() => self.on(&r.expr),
            Expr::MethodCall(m) => self.on(&m.receiver),
            _ => {}
        }
        visit::visit_expr(self, e);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        // `write!(text, ..)`
        self.found |= m.path.segments.last().is_some_and(|s| s.ident.to_string().starts_with("write"))
            && has(&m.tokens, self.name) > 0;
        visit::visit_macro(self, m);
    }
}

struct Fill<'e, 't, 'v> {
    vars: &'v [Later<'v>],
    /// Whether the choice has a value of its own.
    value: bool,
    edits: &'e mut Edits<'t>,
    /// How many branches keep a name for a value, and how many there are.
    kept: usize,
    leaves: usize,
}

impl Fill<'_, '_, '_> {
    /// Whether the code has one of the names.
    fn mentions(&self, code: &impl ToTokens) -> bool {
        self.vars.iter().any(|l| has(code, l.name) > 0)
    }

    /// Lets each branch of the choice give the values.
    fn choice(&mut self, e: &Expr) -> Option<()> {
        match e {
            Expr::If(i) => {
                let (_, other) = i.else_branch.as_ref()?;
                if self.mentions(&i.cond) {
                    return None;
                }
                self.block(&i.then_branch)?;
                self.choice(other)
            }
            Expr::Block(b) if b.label.is_none() => self.block(&b.block),
            Expr::Match(m) => {
                if self.mentions(&m.expr) {
                    return None;
                }
                for a in &m.arms {
                    if a.guard.as_ref().is_some_and(|(_, g)| self.mentions(g)) || self.mentions(&a.pat) {
                        return None;
                    }
                    match &*a.body {
                        e @ (Expr::If(_) | Expr::Match(_) | Expr::Block(_)) => self.choice(e)?,
                        e if leaves(e) => {}
                        // `Side::Left => at = 3,`
                        Expr::Assign(s) if self.vars.len() == 1 && !self.value => {
                            if !is_name(&s.left, &self.vars[0].name.to_string()) || self.mentions(&s.right) {
                                return None;
                            }
                            self.leaves += 1;
                            self.edits.put(at(s).start..at(&s.right).start, "");
                        }
                        _ => return None,
                    }
                }
                Some(())
            }
            _ => None,
        }
    }

    fn block(&mut self, b: &Block) -> Option<()> {
        let last = b.stmts.last()?;
        if matches!(last, Stmt::Expr(e, _) if leaves(e))
            || matches!(last, Stmt::Macro(m) if stops(&m.mac.path))
        {
            return (!self.mentions(b)).then_some(());
        }
        let before = &b.stmts[..b.stmts.len() - 1];
        // A choice within the choice.
        if let Stmt::Expr(e @ (Expr::If(_) | Expr::Match(_)), end) = last
            && self.mentions(e)
            && !before.iter().any(|s| self.mentions(s))
        {
            self.choice(e)?;
            if end.is_some() {
                self.edits.put(at(e).end..at(last).end, "");
            }
            return Some(());
        }
        self.leaves += 1;
        let (stmts, own) = match (self.value, last) {
            (true, Stmt::Expr(e, None)) => (before, Some(e)),
            (true, _) => return None,
            _ => (&b.stmts[..], None),
        };
        let sets = |s: &Stmt, l: &Later| match s {
            Stmt::Expr(Expr::Assign(a), Some(_)) => {
                matches!(&*a.left, Expr::Path(p) if p.path.is_ident(l.name)) && has(&a.right, l.name) == 0
            }
            _ => false,
        };
        // From where on there is nothing but the values.
        let single = |s: &Stmt| self.vars.iter().any(|l| sets(s, l) && has(b, l.name) == 1);
        let tail = stmts.iter().rposition(|s| !single(s)).map_or(0, |i| i + 1);
        let mut values = Vec::new();
        // Up to where the values are from that came already, and whether they only look at something.
        let (mut from, mut quiet) = (0, true);
        for l in self.vars {
            let i = stmts.iter().position(|s| has(s, l.name) > 0)?;
            let Stmt::Expr(Expr::Assign(a), _) = &stmts[i] else { return None };
            if !sets(&stmts[i], l) {
                return None;
            }
            let once = has(b, l.name) == 1;
            let fixed = matches!(&*a.right, Expr::Lit(_)) || is_constant(&a.right);
            if once && (fixed || i >= tail && (i >= from || quiet && still(&a.right))) {
                values.push(self.edits.text(&at(&a.right)).to_string());
                self.edits.without(at(&stmts[i]));
                from = from.max(i);
                quiet &= fixed || still(&a.right);
            } else {
                let mut changed = Changed { name: l.name, found: false };
                stmts[i + 1..].iter().for_each(|s| changed.visit_stmt(s));
                let start = at(&stmts[i]).start;
                self.edits.put(start..start, if changed.found { "let mut " } else { "let " });
                values.push(l.name.to_string());
                self.kept += 1;
            }
        }
        match own {
            Some(e) => {
                values.push(self.edits.text(&at(e)).to_string());
                self.edits.put(at(e), tuple(&values));
            }
            None => {
                let end = at(b).end - 1;
                self.edits.put(end..end, format!("{}\n", tuple(&values)));
            }
        }
        Some(())
    }
}

fn tuple(values: &[String]) -> String {
    match values {
        [one] => one.clone(),
        all => format!("({})", all.join(", ")),
    }
}

/// `NONE`, `-1`, `None`
fn is_constant(e: &Expr) -> bool {
    match e {
        Expr::Path(p) => {
            let last = p.path.segments.last().map(|s| s.ident.to_string()).unwrap_or_default();
            last.starts_with(char::is_uppercase)
        }
        Expr::Unary(u) => matches!(u.op, syn::UnOp::Neg(_) | syn::UnOp::Not(_)) && is_constant(&u.expr),
        Expr::Lit(_) => true,
        Expr::Binary(b) => {
            matches!(b.op, BinOp::Add(_) | BinOp::Sub(_) | BinOp::Mul(_))
                && is_constant(&b.left)
                && is_constant(&b.right)
        }
        _ => false,
    }
}

/// Whether what comes after it does not run.
fn leaves(e: &Expr) -> bool {
    match e {
        Expr::Return(_) | Expr::Break(_) | Expr::Continue(_) => true,
        Expr::Macro(m) => stops(&m.mac.path),
        _ => false,
    }
}

fn stops(path: &syn::Path) -> bool {
    ["panic", "unreachable", "todo", "unimplemented"].iter().any(|m| path.is_ident(m))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn whole(body: &str) -> String {
        format!("fn f(&mut self, s: bool, x: i32) -> i32 {{\n{body}\n}}\n")
    }

    fn becomes(text: &str, new: &str) {
        let lines = |text: &str| text.lines().filter(|l| !l.trim().is_empty()).collect::<Vec<_>>().join("\n");
        assert_eq!(branches(&whole(text)).map(|t| lines(&t)), Some(lines(&whole(new))));
    }

    #[test]
    fn values_from_one_choice() {
        becomes(
            "let side: i32;\nlet cause: Option<Id>;\nlet view = self.view(x);\n\
             if s {\ncause = None;\nside = x;\n} else if x > 3 {\npanic!(\"{view}\");\n} else {\n\
             cause = Some(self.actions(x));\nside = self.side(x);\n}\ng(side, cause)",
            "let view = self.view(x);\n\
             let (cause, side) = if s {\n(None, x)\n} else if x > 3 {\npanic!(\"{view}\");\n} else {\n\
             (Some(self.actions(x)), self.side(x))\n};\ng(side, cause)",
        );
    }

    #[test]
    fn the_choice_has_a_value_too() {
        becomes(
            "let first: i32;\nlet last: i32 = if s {\nfirst = -SPAN;\nSPAN\n} else {\nself.step();\nfirst = 1;\n\
             if x > 1 { 0 } else { SPAN }\n};\nfirst + last",
            "let (first, last) = if s {\n(-SPAN, SPAN)\n} else {\nself.step();\n\
             (1, if x > 1 { 0 } else { SPAN })\n};\nfirst + last",
        );
        becomes(
            "let col: i32;\nlet row = if s {\ncol = x / 2;\n3\n} else {\nlet p = self.end();\nif p < 0 {\n\
             col = p;\nx\n} else {\ncol = p >> 16;\np & 9\n}\n};\ncol + row",
            "let (col, row) = if s {\n(x / 2, 3)\n} else {\nlet p = self.end();\nif p < 0 {\n(p, x)\n} else {\n\
             (p >> 16, p & 9)\n}\n};\ncol + row",
        );
    }

    #[test]
    fn a_value_that_changes_in_a_branch() {
        becomes(
            "let mut range: i32;\nif s {\nrange = self.special;\n} else {\nrange = self.range;\nif x > 2 {\n\
             range = x;\n}\n}\nrange += 3;\nrange",
            "let mut range = if s {\nself.special\n} else {\nlet mut range = self.range;\nif x > 2 {\n\
             range = x;\n}\nrange\n};\nrange += 3;\nrange",
        );
    }

    #[test]
    fn what_is_done_first_stays_first() {
        // `next` can change what `last` is.
        becomes(
            "let a: i32;\nlet b: i32;\nif s {\na = 1;\nb = 2;\n} else {\nb = self.last;\na = self.next();\n}\ng(a, b)",
            "let (a, b) = if s {\n(1, 2)\n} else {\nlet b = self.last;\n(self.next(), b)\n};\ng(a, b)",
        );
    }

    #[test]
    fn what_can_not_be_said_like_that() {
        for text in [
            // One branch leaves it for later.
            "let a: i32;\nif s {\na = 1;\n}\nif !s {\na = 2;\n}\na",
            "let a: i32;\nloop {\nif s {\na = 1;\nbreak;\n}\n}\na",
            // The type is said only there.
            "let a: u8;\nlet b: i32;\nif s {\na = 1;\nb = 2;\n} else {\na = 2;\nb = 3;\n}\ng(a, b)",
        ] {
            assert_eq!(branches(&whole(text)), None, "{text}");
        }
    }
}
