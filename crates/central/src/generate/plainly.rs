//! What takes more words than it needs, or says something twice: `assert!(x > 0, "..")` for
//! `if x <= 0 { panic!("..") }`, `let side = if near { 1 } else { 2 };` for
//! `let mut side = 2; if near { side = 1; }`, `x.min(9)` for `if x < 9 { x } else { 9 }`,
//! `matches!(kind, "a" | "b")` for a set that is only made to look something up in it, and conditions
//! without what the rest of them already says.

use super::edits::{At, Edits, at};
use super::rounds::each_function;
use super::shorter::only;
use super::spared::{is_constant, is_one};
use super::syntax::{
    all_functions, arguments, bare, is_assignment, is_name, parsed, renamed, times, type_name,
};
use super::typed::{Locals, Types};
use crate::visit::{self, Visit};
use hashbrown::{HashMap, HashSet};
use quote::ToTokens;
use syn::{BinOp, Block, Expr, Pat, Stmt};

/// How often what is said plainly can make something else plain.
const ROUNDS: usize = 6;

/// How many parts a condition has at most that is turned round for an `assert!`.
const PARTS: usize = 3;

/// How long an arm is at most that is written without a block around what it does.
const ARM: usize = 76;

/// Methods of the library that give nothing.
const SILENT: [&str; 12] = [
    "clear",
    "extend",
    "fill",
    "push",
    "push_back",
    "push_front",
    "push_str",
    "retain",
    "reverse",
    "sort",
    "swap",
    "truncate",
];

/// Methods of the library that give something, which one of the program can be called like.
const GIVING: [&str; 8] =
    ["insert", "pop", "pop_back", "pop_front", "push_within_capacity", "remove", "replace", "take"];

/// The program with what can be said plainly.
pub fn plainly(text: &str) -> Option<String> {
    let file = parsed(text)?;
    let types = Types::new(&file);
    let mut numbers = HashMap::new();
    for i in &file.items {
        if let syn::Item::Const(c) = i
            && let Some(n) = number(&c.expr, &numbers)
        {
            numbers.insert(c.ident.to_string(), n);
        }
    }
    let mut silent: HashSet<String> = SILENT.iter().map(ToString::to_string).collect();
    let mut giving: HashSet<String> = GIVING.iter().map(ToString::to_string).collect();
    for (_, _, sig, _) in all_functions(&file) {
        let gives = !matches!(sig.output, syn::ReturnType::Default);
        if gives { &mut giving } else { &mut silent }.insert(sig.ident.to_string());
    }
    silent.retain(|name| !giving.contains(name));
    let (mut makes, mut lends) = (HashSet::new(), HashSet::new());
    for (_, _, sig, _) in all_functions(&file) {
        let loan = sig.output.to_token_stream().to_string().contains(['&', '\'']);
        if loan { &mut lends } else { &mut makes }.insert(sig.ident.to_string());
    }
    makes.retain(|name| !lends.contains(name));
    let (mut looks, mut acts) = (HashSet::new(), HashSet::new());
    for (_, _, sig, block) in all_functions(&file) {
        let only_looks = matches!(&block.stmts[..], [Stmt::Expr(e, None)] if is_quiet(e));
        if only_looks { &mut looks } else { &mut acts }.insert(sig.ident.to_string());
    }
    let library = |name: &str| name == "next" || GIVING.contains(&name);
    looks.retain(|name| !acts.contains(name) && !library(name));
    let own: HashSet<String> = all_functions(&file).map(|f| f.2.ident.to_string()).collect();
    each_function(text, &[(); ROUNDS], &mut |f, ()| {
        let locals = Locals::new(f.of, f.sig, f.block);
        let (types, numbers) = (&types, &numbers);
        let found = Vec::new();
        let (silent, looks, makes, own) = (&silent, &looks, &makes, &own);
        let mut look =
            Look { text: f.text, types, locals: &locals, numbers, own, silent, looks, makes, found };
        look.visit_block(f.block);
        look.last(f.sig, f.block);
        let mut edits = Edits::new(f.text);
        let any = !look.found.is_empty();
        for (at, new) in look.found {
            if new.is_empty() { edits.without(at) } else { edits.instead(at, new) }
        }
        any.then_some(edits)
    })
}

/// The program without the empty lines that statements left behind which are gone.
pub fn without_gaps(text: &str) -> Option<String> {
    struct Gaps<'t> {
        text: &'t str,
        found: Vec<At>,
    }
    impl<'a> Visit<'a> for Gaps<'_> {
        fn visit_block(&mut self, b: &'a Block) {
            for pair in b.stmts.windows(2) {
                let gap = at(&pair[0]).end..at(&pair[1]).start;
                let between = self.text.get(gap.clone()).unwrap_or_default();
                if between.trim().is_empty() && between.matches('\n').count() > 1 {
                    self.found.push(gap);
                }
            }
            visit::visit_block(self, b);
        }
    }
    let file = parsed(text)?;
    let mut gaps = Gaps { text, found: Vec::new() };
    gaps.visit_file(&file);
    let mut edits = Edits::new(text);
    let any = !gaps.found.is_empty();
    gaps.found.into_iter().for_each(|gap| edits.put(gap, "\n"));
    any.then(|| edits.rendered(&(0..text.len())))
}

/// The program with each type before what is implemented for it.
pub fn defined_first(text: &str) -> Option<String> {
    let file = parsed(text)?;
    let defined = |i: &syn::Item| match i {
        syn::Item::Struct(s) => Some(s.ident.to_string()),
        syn::Item::Enum(e) => Some(e.ident.to_string()),
        _ => None,
    };
    // Each item with the comments before it.
    let mut ends = vec![0];
    ends.extend(file.items.iter().map(|i| at(i).end));
    let mut order: Vec<usize> = (0..file.items.len()).collect();
    for (i, item) in file.items.iter().enumerate() {
        let Some(name) = defined(item) else { continue };
        let of = |i: &usize| matches!(&file.items[*i], syn::Item::Impl(b) if type_name(&b.self_ty).is_some_and(|n| n == name));
        let first = order.iter().position(of);
        let own = order.iter().position(|n| *n == i)?;
        // What stands before the first item belongs to the file.
        if let Some(first) = first.filter(|first| *first < own && order[*first] > 0) {
            order.remove(own);
            order.insert(first, i);
        }
    }
    if order.is_sorted() {
        return None;
    }
    let mut out: String = order.iter().map(|i| &text[ends[*i]..ends[i + 1]]).collect();
    out.push_str(&text[*ends.last()?..]);
    Some(out)
}

struct Look<'t> {
    text: &'t str,
    types: &'t Types,
    locals: &'t Locals<'t>,
    /// The constants that are whole numbers.
    numbers: &'t HashMap<String, i128>,
    /// The names of the program's own functions.
    own: &'t HashSet<String>,
    /// The functions that give nothing, by their names.
    silent: &'t HashSet<String>,
    /// The functions that do nothing but look at something, by their names.
    looks: &'t HashSet<String>,
    /// Those that give something which is no loan, by their names.
    makes: &'t HashSet<String>,
    found: Vec<(At, String)>,
}

/// The whole number that the expression is.
fn number(e: &Expr, numbers: &HashMap<String, i128>) -> Option<i128> {
    match bare(e) {
        Expr::Lit(l) => match &l.lit {
            syn::Lit::Int(i) => i.base10_parse().ok(),
            _ => None,
        },
        Expr::Path(p) => numbers.get(&p.path.get_ident()?.to_string()).copied(),
        Expr::Unary(u) if matches!(u.op, syn::UnOp::Neg(_)) => Some(-number(&u.expr, numbers)?),
        _ => None,
    }
}

/// Whether working the expression out does nothing else, and gives the same if it is done again.
pub fn is_quiet(e: &Expr) -> bool {
    quiet(e, &HashSet::new())
}

/// The same, where these functions of the program only look at something, too.
fn quiet(e: &Expr, looks: &HashSet<String>) -> bool {
    const ASKS: [&str; 14] = [
        "as_bytes",
        "as_deref",
        "as_ref",
        "as_str",
        "contains",
        "contains_key",
        "get",
        "is_empty",
        "is_none",
        "is_null",
        "is_some",
        "len",
        "abs",
        "unwrap",
    ];
    let is_it = |e: &Expr| quiet(e, looks);
    match e {
        Expr::Lit(_) | Expr::Path(_) => true,
        Expr::Paren(p) => is_it(&p.expr),
        Expr::Field(f) => is_it(&f.base),
        Expr::Cast(c) => is_it(&c.expr),
        Expr::Unary(u) => is_it(&u.expr),
        Expr::Reference(r) => r.mutability.is_none() && is_it(&r.expr),
        Expr::Index(i) => is_it(&i.expr) && is_it(&i.index),
        Expr::Binary(b) => !is_assignment(&b.op) && is_it(&b.left) && is_it(&b.right),
        Expr::MethodCall(m) => {
            (ASKS.iter().any(|a| m.method == a) || looks.contains(&m.method.to_string()))
                && is_it(&m.receiver)
                && m.args.iter().all(is_it)
        }
        _ => false,
    }
}

/// `*sum`
fn is_read(e: &Expr) -> bool {
    matches!(e, Expr::Unary(u) if matches!(u.op, syn::UnOp::Deref(_)) && matches!(&*u.expr, Expr::Path(_)))
}

/// Where the value that a name has a loan of is needed, if the name is to have the value itself.
struct Lent<'n> {
    name: &'n syn::Ident,
    found: Vec<(At, String)>,
    /// Whether it is needed for nothing else.
    fine: bool,
}

impl Lent<'_> {
    fn is(&self, e: &Expr) -> bool {
        matches!(e, Expr::Path(p) if p.path.is_ident(self.name))
    }
}

impl<'a> Visit<'a> for Lent<'_> {
    fn visit_expr(&mut self, e: &'a Expr) {
        match e {
            _ if self.is(e) => self.found.push((at(e), format!("&{}", self.name))),
            Expr::Field(f) if self.is(&f.base) => {}
            Expr::Index(i) if self.is(&i.expr) => self.visit_expr(&i.index),
            Expr::MethodCall(m) if self.is(&m.receiver) => m.args.iter().for_each(|a| self.visit_expr(a)),
            Expr::Unary(u) if self.is(&u.expr) => self.found.push((at(e), self.name.to_string())),
            Expr::Binary(b) if self.is(&b.left) || self.is(&b.right) => self.fine = false,
            Expr::Reference(r) if self.is(&r.expr) => self.fine = false,
            Expr::Cast(c) if self.is(&c.expr) => self.fine = false,
            _ => visit::visit_expr(self, e),
        }
    }

    fn visit_field_value(&mut self, f: &'a syn::FieldValue) {
        match f.colon_token {
            None if self.is(&f.expr) => self.found.push((at(f), format!("{0}: &{0}", self.name))),
            _ => visit::visit_field_value(self, f),
        }
    }

    fn visit_pat_ident(&mut self, p: &'a syn::PatIdent) {
        self.fine &= p.ident != *self.name;
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        // One that is filled in lends what it is given by itself.
        let texts = ["format", "print", "println", "write", "writeln", "panic", "assert"];
        let fills = texts.iter().any(|t| m.path.is_ident(t));
        match arguments(m) {
            Some(all) => {
                for a in all {
                    if !(fills && self.is(a)) {
                        self.visit_expr(a);
                    }
                }
            }
            None => self.fine &= times(m.tokens.clone(), self.name) == 0,
        }
    }
}

/// Where the values go in a text that is filled in, one for each. `None`, where some have a place by
/// a number or a name.
fn places(form: &str, given: &[&Expr]) -> Option<Vec<At>> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(i) = form[from..].find(['{', '}', '\\']).map(|i| i + from) {
        let rest = &form[i..];
        if rest.starts_with("{{") || rest.starts_with("}}") {
            from = i + 2;
            continue;
        }
        if rest.starts_with("\\u{") {
            from = i + rest.find('}')? + 1;
            continue;
        }
        if rest.starts_with('\\') {
            from = i + 2;
            continue;
        }
        let end = i + rest.find('}')? + 1;
        let (name, how) = form[i + 1..end - 1].split_once(':').unwrap_or((&form[i + 1..end - 1], ""));
        if name.starts_with(|c: char| c.is_ascii_digit()) || how.contains(['$', '*']) {
            return None;
        }
        if name.is_empty() {
            out.push(i..end);
        }
        from = end;
    }
    let named = given.iter().any(|e| matches!(e, Expr::Assign(_)));
    (!named && out.len() == given.len()).then_some(out)
}

/// Whether there is a pattern in the condition.
fn has_pattern(e: &Expr) -> bool {
    match e {
        Expr::Let(_) => true,
        Expr::Binary(b) => has_pattern(&b.left) || has_pattern(&b.right),
        Expr::Paren(p) => has_pattern(&p.expr),
        _ => false,
    }
}

/// The text as the left side of a comparison: `(n as usize) < size`, as `usize < ..` begins a type.
pub fn before(text: &str, e: &Expr, op: &str) -> String {
    if op == "<" && matches!(e, Expr::Cast(_)) { format!("({text})") } else { text.to_string() }
}

/// How tightly the expression holds together: 0 for `||`, 1 for `&&`, 2 for comparisons, and 3.
fn tightness(e: &Expr) -> u8 {
    match e {
        Expr::Binary(b) => match b.op {
            BinOp::Or(_) => 0,
            BinOp::And(_) => 1,
            _ => 2,
        },
        Expr::If(_) | Expr::Match(_) | Expr::Closure(_) | Expr::Range(_) | Expr::Let(_) | Expr::Block(_) => 0,
        _ => 3,
    }
}

/// The parts that `&&` or `||` joins, one after the other.
fn parts<'e>(e: &'e Expr, and: bool, out: &mut Vec<&'e Expr>) {
    match e {
        Expr::Binary(b) if and && matches!(b.op, BinOp::And(_)) || !and && matches!(b.op, BinOp::Or(_)) => {
            parts(&b.left, and, out);
            parts(&b.right, and, out);
        }
        _ => out.push(e),
    }
}

fn truth(e: &Expr) -> Option<bool> {
    match bare(e) {
        Expr::Unary(u) if matches!(u.op, syn::UnOp::Not(_)) => Some(!truth(&u.expr)?),
        Expr::Lit(l) => match &l.lit {
            syn::Lit::Bool(b) => Some(b.value),
            _ => None,
        },
        _ => None,
    }
}

/// The set that is made for one question, and what it is made of.
fn set_of(e: &Expr) -> Option<Vec<&Expr>> {
    let Expr::Call(c) = bare(e) else { return None };
    let Expr::Path(p) = &*c.func else { return None };
    let names: Vec<String> = p.path.segments.iter().map(|s| s.ident.to_string()).collect();
    let [.., of, how] = &names[..] else { return None };
    if !matches!(of.as_str(), "FxHashSet" | "HashSet" | "BTreeSet")
        || !matches!(how.as_str(), "from_iter" | "from")
    {
        return None;
    }
    let Some(Expr::Array(a)) = c.args.first() else { return None };
    Some(a.elems.iter().collect())
}

/// The last name of a type without what is in it, and the first type in it.
fn head(t: &syn::Type) -> Option<(&syn::Ident, Option<&syn::Type>)> {
    let syn::Type::Path(p) = t else { return None };
    let last = p.path.segments.last()?;
    let inner = match &last.arguments {
        syn::PathArguments::AngleBracketed(a) => a.args.iter().find_map(|a| match a {
            syn::GenericArgument::Type(t) => Some(t),
            _ => None,
        }),
        _ => None,
    };
    Some((&last.ident, inner))
}

impl Look<'_> {
    /// `let all: Vec<_> = numbers.collect(); all` at the end of a function that says what it gives.
    fn last(&mut self, sig: &syn::Signature, block: &Block) {
        let [.., Stmt::Local(l), Stmt::Expr(e, None)] = &block.stmts[..] else { return };
        let (Pat::Type(p), Some(init), syn::ReturnType::Type(_, ret)) = (&l.pat, &l.init, &sig.output) else {
            return;
        };
        let Pat::Ident(name) = &*p.pat else { return };
        let (value, ret) = match e {
            Expr::Call(c) if matches!(self.at(&*c.func), "Ok" | "Some") && c.args.len() == 1 => {
                (&c.args[0], head(ret).and_then(|h| h.1))
            }
            e => (e, Some(&**ret)),
        };
        let same = ret.and_then(head).zip(head(&p.ty)).is_some_and(|(a, b)| a.0 == b.0);
        if same && is_name(value, &name.ident.to_string()) && init.diverge.is_none() && l.attrs.is_empty() {
            let (all, place) = (at(l).start..at(e).end, at(value));
            let (before, after) = (&self.text[at(e).start..place.start], &self.text[place.end..all.end]);
            self.found.push((all, format!("{before}{}{after}", self.at(&*init.expr))));
        }
    }

    fn at(&self, e: &(impl syn::spanned::Spanned + 'static)) -> &str {
        &self.text[at(e)]
    }

    /// The text of a part of `&&` and `||`, and of what is asked with `!`.
    fn within(&self, e: &Expr, least: u8) -> String {
        let inner = bare(e);
        if tightness(inner) < least { format!("({})", self.at(inner)) } else { self.at(inner).to_string() }
    }

    fn is_float(&self, e: &Expr) -> bool {
        let known = self.types.of(e, self.locals).map(|t| t.to_token_stream().to_string());
        known.is_some_and(|t| t == "f64" || t == "f32")
            || matches!(bare(e), Expr::Lit(l) if matches!(l.lit, syn::Lit::Float(_)))
            || matches!(bare(e), Expr::Cast(c) if matches!(self.at(&*c.ty), "f64" | "f32"))
            || matches!(bare(e), Expr::Binary(b) if self.is_float(&b.left) || self.is_float(&b.right))
    }

    /// The opposite of a condition, if that is no longer than the condition.
    fn opposite(&self, e: &Expr) -> Option<String> {
        match bare(e) {
            Expr::Unary(u) if matches!(u.op, syn::UnOp::Not(_)) => Some(self.within(&u.expr, 2)),
            Expr::Binary(b) => {
                let op = match b.op {
                    BinOp::Eq(_) => "!=",
                    BinOp::Ne(_) => "==",
                    // What is no number is neither less nor more.
                    _ if self.is_float(&b.left) || self.is_float(&b.right) => return None,
                    BinOp::Lt(_) => ">=",
                    BinOp::Le(_) => ">",
                    BinOp::Gt(_) => "<=",
                    BinOp::Ge(_) => "<",
                    _ => return None,
                };
                Some(format!("{} {op} {}", before(self.at(&*b.left), &b.left, op), self.at(&*b.right)))
            }
            Expr::MethodCall(m) if m.args.is_empty() => {
                let other = match m.method.to_string().as_str() {
                    "is_none" => "is_some",
                    "is_some" => "is_none",
                    "is_ok" => "is_err",
                    "is_err" => "is_ok",
                    _ => return None,
                };
                Some(format!("{}.{other}()", self.at(&*m.receiver)))
            }
            _ => None,
        }
    }

    /// What has to hold for a condition not to: `x >= 0 && y >= 0` for `x < 0 || y < 0`.
    fn holds(&self, cond: &Expr) -> Option<String> {
        let mut all = Vec::new();
        parts(cond, false, &mut all);
        if has_pattern(cond) || all.len() > PARTS {
            return None;
        }
        let not = |e: &&Expr| match self.opposite(e) {
            Some(other) => Some((other, 0)),
            None if tightness(bare(e)) == 3 => Some((format!("!{}", self.at(bare(e))), 1)),
            None => None,
        };
        let turned: Vec<(String, usize)> = all.iter().map(not).collect::<Option<_>>()?;
        let nots: usize = turned.iter().map(|t| t.1).sum();
        // `!(a || b)` is as good as `!a && !b`.
        (nots <= 1).then(|| turned.into_iter().map(|t| t.0).collect::<Vec<_>>().join(" && "))
    }

    /// `let filter = columns.filter.clone();` and `&filter` where it is needed, for
    /// `let filter = &columns.filter.clone();`: what is made there belongs there.
    fn owned(&self, b: &Block, n: usize) -> Option<Vec<(At, String)>> {
        let Stmt::Local(l) = &b.stmts[n] else { return None };
        let (Pat::Ident(p), Some(init)) = (&l.pat, &l.init) else { return None };
        let Expr::Reference(r) = &*init.expr else { return None };
        let made = match &*r.expr {
            Expr::MethodCall(m) if m.method == "unwrap" => &m.receiver,
            Expr::Try(t) => &t.expr,
            _ => &r.expr,
        };
        let makes = match &**made {
            Expr::MethodCall(m) => {
                ["clone", "to_string", "to_vec"].iter().any(|n| m.method == n) || self.makes(&m.method)
            }
            Expr::Call(c) => match &*c.func {
                Expr::Path(p) => p.path.segments.last().is_some_and(|s| self.makes(&s.ident)),
                _ => false,
            },
            Expr::Macro(m) => m.mac.path.is_ident("format"),
            _ => false,
        };
        let plain = p.mutability.is_none() && p.by_ref.is_none() && init.diverge.is_none();
        if !plain || r.mutability.is_some() || !makes {
            return None;
        }
        let mut lent = Lent { name: &p.ident, found: Vec::new(), fine: true };
        b.stmts[n + 1..].iter().for_each(|s| lent.visit_stmt(s));
        if !lent.fine {
            return None;
        }
        lent.found.push((at(r), self.at(&*r.expr).to_string()));
        Some(lent.found)
    }

    /// Whether a function of this name gives something that belongs to who calls it.
    fn makes(&self, name: &syn::Ident) -> bool {
        self.makes.contains(&name.to_string())
    }

    /// `x == Some(1)`, for `Some(1) == x`: what is asked about comes first.
    fn turned(&self, b: &syn::ExprBinary) -> Option<String> {
        let op = match b.op {
            BinOp::Eq(_) => "==",
            BinOp::Ne(_) => "!=",
            _ => return None,
        };
        let said = |e: &Expr| match e {
            Expr::Lit(_) => true,
            Expr::Call(c) => super::syntax::is_name(&c.func, "Some"),
            _ => false,
        };
        let place =
            matches!(&*b.right, Expr::Path(_) | Expr::Field(_) | Expr::Index(_) | Expr::MethodCall(_));
        (said(&b.left) && place && is_quiet(&b.right))
            .then(|| format!("{} {op} {}", self.at(&*b.right), self.at(&*b.left)))
    }

    /// `bits.count_ones() as usize`, for `bits.count_ones() as i32 as usize`.
    fn cast(&self, c: &syn::ExprCast) -> Option<String> {
        let Expr::Cast(inner) = &*c.expr else { return None };
        let small = matches!(&*inner.expr, Expr::MethodCall(m)
            if ["trailing_zeros", "leading_zeros", "count_ones"].iter().any(|n| m.method == n));
        let number = |t: &syn::Type| matches!(self.at(t), "i32" | "u32" | "i64" | "u64" | "usize");
        (small && number(&c.ty) && number(&inner.ty))
            .then(|| format!("{} as {}", self.at(&*inner.expr), self.at(&*c.ty)))
    }

    /// `all.iter().all(|x| x > 0)`, for `!all.iter().any(|x| x <= 0)`.
    fn none(&self, u: &syn::ExprUnary) -> Option<String> {
        let (syn::UnOp::Not(_), Expr::MethodCall(m)) = (&u.op, &*u.expr) else { return None };
        let Some(Expr::Closure(c)) = m.args.first().filter(|_| m.method == "any") else { return None };
        if matches!(&*c.body, Expr::Block(_)) {
            return None;
        }
        let given = &self.text[at(c).start..at(&*c.body).start];
        Some(format!("{}.all({given}{})", self.at(&*m.receiver), self.holds(&c.body)?))
    }

    /// `name.starts_with('x')`, for `name.chars().nth(0).unwrap() == 'x'` and `name.as_bytes()[0] == b'x'`.
    fn begins(&self, b: &syn::ExprBinary) -> Option<String> {
        let not = match b.op {
            BinOp::Eq(_) => "",
            BinOp::Ne(_) => "!",
            _ => return None,
        };
        let calls = |e: &'_ Expr, name: &str| matches!(e, Expr::MethodCall(m) if m.method == name);
        let is_first = |e: &Expr| number(e, &HashMap::new()) == Some(0);
        let of = match &*b.left {
            Expr::Index(i) if is_first(&i.index) && calls(&i.expr, "as_bytes") => &*i.expr,
            Expr::MethodCall(there) if there.method == "unwrap" => match &*there.receiver {
                Expr::MethodCall(nth)
                    if nth.method == "nth"
                        && nth.args.first().is_some_and(is_first)
                        && calls(&nth.receiver, "chars") =>
                {
                    &*nth.receiver
                }
                _ => return None,
            },
            _ => return None,
        };
        let (Expr::MethodCall(of), Expr::Lit(letter)) = (of, &*b.right) else { return None };
        let letter = match &letter.lit {
            syn::Lit::Char(c) => c.value(),
            syn::Lit::Byte(c) if c.value().is_ascii() => char::from(c.value()),
            _ => return None,
        };
        Some(format!("{not}{}.starts_with({letter:?})", self.at(&*of.receiver)))
    }

    /// `if at == Some(0)`, for `if let Some(n) = at && n == 0`, where nothing else asks for `n`.
    fn known(&self, cond: &Expr, body: &Block) -> Option<String> {
        let mut all = Vec::new();
        parts(cond, true, &mut all);
        let mut said: Vec<&str> = all.iter().map(|e| self.at(*e)).collect();
        for (n, part) in all.iter().enumerate() {
            let Expr::Let(l) = part else { continue };
            let Pat::TupleStruct(some) = &*l.pat else { continue };
            let Some(Pat::Ident(name)) = some.elems.first().filter(|_| some.path.is_ident("Some")) else {
                continue;
            };
            if name.by_ref.is_some() || times(cond.to_token_stream(), &name.ident) != 2 {
                continue;
            }
            let number =
                |e: &Expr| matches!(e, Expr::Lit(l) if matches!(l.lit, syn::Lit::Int(_) | syn::Lit::Char(_)));
            let test = |e: &&Expr| match e {
                Expr::Binary(b) if matches!(b.op, BinOp::Eq(_)) && number(&b.right) => {
                    super::syntax::is_name(&b.left, &name.ident.to_string()).then(|| at(&*b.right))
                }
                _ => None,
            };
            let Some((m, value)) = all.iter().enumerate().skip(n + 1).find_map(|(m, e)| Some((m, test(e)?)))
            else {
                continue;
            };
            if times(body.to_token_stream(), &name.ident) > 0 {
                continue;
            }
            let new = format!("{} == Some({})", self.at(&*l.expr), &self.text[value]);
            said[n] = &new;
            said.remove(m);
            return Some(said.join(" && "));
        }
        None
    }

    /// `assert!(x > 0, "..")`, for `if x <= 0 { panic!("..") }`.
    fn asserted(&self, i: &syn::ExprIf) -> Option<String> {
        let mac = match &i.then_branch.stmts[..] {
            [Stmt::Macro(m)] => &m.mac,
            [Stmt::Expr(Expr::Macro(m), _)] => &m.mac,
            _ => return None,
        };
        if i.else_branch.is_some() || !mac.path.is_ident("panic") || mac.tokens.is_empty() {
            return None;
        }
        let holds = self.holds(&i.cond)?;
        let holds = match syn::parse_str::<Expr>(&holds) {
            Ok(Expr::Paren(_)) => &holds[1..holds.len() - 1],
            _ => &holds,
        };
        Some(format!("assert!({holds}, {});", self.at(&mac.tokens)))
    }

    /// A condition without what the rest of it says already.
    fn condition(&self, e: &Expr) -> Option<String> {
        let Expr::Binary(b) = e else { return None };
        let and = matches!(b.op, BinOp::And(_));
        if !and && !matches!(b.op, BinOp::Or(_)) {
            return None;
        }
        let mut all = Vec::new();
        parts(e, and, &mut all);
        let mut kept: Vec<(&Expr, String)> = Vec::new();
        let mut changed = false;
        for part in all {
            if truth(part) == Some(and) {
                changed = true;
                continue;
            }
            if truth(part) == Some(!and) {
                // What is asked before decides nothing.
                while kept.pop_if(|(k, _)| !has_pattern(k) && quiet(k, self.looks)).is_some() {}
                kept.push((part, (!and).to_string()));
                changed = true;
                break;
            }
            if is_quiet(part) && kept.iter().any(|(k, _)| self.at(bare(k)) == self.at(bare(part))) {
                changed = true;
                continue;
            }
            kept.push((part, self.at(part).to_string()));
        }
        // `s && b`, for `s && (!s || b)`.
        for i in 0..kept.len() {
            let mut inner = Vec::new();
            parts(bare(kept[i].0), !and, &mut inner);
            if inner.len() < 2 || has_pattern(kept[i].0) {
                continue;
            }
            let all: Vec<&Expr> = (0..kept.len()).filter(|k| *k != i).map(|k| kept[k].0).collect();
            let settled = |p: &&Expr| {
                let not = self.opposite(p);
                is_quiet(p)
                    && all.iter().any(|o| {
                        is_quiet(o)
                            && (not.as_deref() == Some(self.at(bare(o)))
                                || self.opposite(o).as_deref() == Some(self.at(bare(p))))
                    })
            };
            let left: Vec<&&Expr> = inner.iter().filter(|p| !settled(p)).collect();
            if left.len() < inner.len() && !left.is_empty() {
                let (join, least) = if and { (" || ", 1) } else { (" && ", 2) };
                let texts: Vec<String> = left.iter().map(|p| self.within(p, least)).collect();
                kept[i].1 = match &texts[..] {
                    [_] => self.within(left[0], u8::from(and)),
                    more => format!("({})", more.join(join)),
                };
                changed = true;
            }
        }
        if !changed {
            return None;
        }
        let join = if and { " && " } else { " || " };
        let texts: Vec<String> = kept.into_iter().map(|k| k.1).collect();
        Some(if texts.is_empty() { and.to_string() } else { texts.join(join) })
    }

    /// `ptr::eq(&self.stack, &self.stack)`
    fn is_itself(&self, c: &syn::ExprCall) -> bool {
        let one = |e: &Expr| {
            let e = if let Expr::Reference(r) = e { &r.expr } else { e };
            is_quiet(e) && matches!(e, Expr::Path(_) | Expr::Field(_))
        };
        self.at(&*c.func).ends_with("ptr::eq")
            && c.args.len() == 2
            && self.at(&c.args[0]) == self.at(&c.args[1])
            && one(&c.args[0])
    }

    /// What two numbers that are written out give.
    fn worked_out(&self, e: &Expr) -> Option<String> {
        let Expr::Binary(b) = e else { return None };
        let literal = |e: &Expr| number(e, &HashMap::new());
        let (l, r) = (literal(&b.left), literal(&b.right));
        // `SIZE == SIZE`, where two objects have the same constant.
        let constant =
            |e: &Expr| matches!(e, Expr::Path(_)) && l.is_none() && number(e, self.numbers).is_some();
        if constant(&b.left) && constant(&b.right) && self.at(&*b.left) == self.at(&*b.right) {
            match b.op {
                BinOp::Eq(_) | BinOp::Le(_) | BinOp::Ge(_) => return Some("true".to_string()),
                BinOp::Ne(_) | BinOp::Lt(_) | BinOp::Gt(_) => return Some("false".to_string()),
                _ => {}
            }
        }
        if matches!(b.op, BinOp::BitAnd(_))
            && (l == Some(0) && is_quiet(&b.right) || r == Some(0) && is_quiet(&b.left))
        {
            return Some("0".to_string());
        }
        let (l, r) = (l?, r?);
        Some(match b.op {
            BinOp::Eq(_) => (l == r).to_string(),
            BinOp::Ne(_) => (l != r).to_string(),
            BinOp::Lt(_) => (l < r).to_string(),
            BinOp::Le(_) => (l <= r).to_string(),
            BinOp::Gt(_) => (l > r).to_string(),
            BinOp::Ge(_) => (l >= r).to_string(),
            BinOp::BitAnd(_) if l >= 0 && r >= 0 => (l & r).to_string(),
            _ => return None,
        })
    }

    /// `chosen.or_else(|| self.first())`, for `if let Some(it) = chosen { Some(it) } else { self.first() }`,
    /// and `unwrap_or_else` for one that gives `it`.
    fn or_other(&self, i: &syn::ExprIf) -> Option<String> {
        let Expr::Let(l) = &*i.cond else { return None };
        let name = super::shorter::some_name(&l.pat)?;
        let Expr::Block(other) = &*i.else_branch.as_ref()?.1 else { return None };
        let (yes, no) = (only(&i.then_branch)?, only(&other.block)?);
        let there = match bare(no) {
            Expr::Reference(r) => &r.expr,
            e => e,
        };
        let plain = matches!(there, Expr::Path(_) | Expr::Lit(_)) && !super::syntax::is_name(there, "None");
        let how = match bare(yes) {
            yes if plain && super::syntax::is_name(yes, &name) => "unwrap_or",
            Expr::Call(c)
                if matches!(&*c.func, Expr::Path(p) if p.path.is_ident("Some"))
                    && matches!(c.args.first(), Some(a) if super::syntax::is_name(a, &name)) =>
            {
                "or_else"
            }
            yes if super::syntax::is_name(yes, &name) => "unwrap_or_else",
            _ => return None,
        };
        let on = bare(&l.expr);
        let known = self.types.of(on, self.locals);
        let owned = match on {
            Expr::Path(_) | Expr::Field(_) => known.is_some_and(|t| !matches!(t, syn::Type::Reference(_))),
            Expr::MethodCall(_) | Expr::Call(_) => true,
            _ => false,
        };
        if how == "unwrap_or" {
            // `&String` would do for `&str` as what a way gives, and not here.
            let loan = match bare(no) {
                Expr::Lit(l) => matches!(l.lit, syn::Lit::Str(_)),
                e => self.types.of(e, self.locals).is_none_or(|t| matches!(t, syn::Type::Reference(_))),
            };
            let text = matches!(on, Expr::MethodCall(m)
                if ["strip_prefix", "strip_suffix", "as_deref"].iter().any(|n| m.method == n));
            let fits = owned && (text || !loan);
            return fits.then(|| format!("{}.unwrap_or({})", self.at(on), self.at(no)));
        }
        let fits = owned
            && matches!(bare(no), Expr::MethodCall(_) | Expr::Call(_))
            && super::shorter::fits_closure(no)
            && at(no).len() + at(on).len() < 100;
        fits.then(|| format!("{}.{how}(|| {})", self.at(on), self.at(no)))
    }

    /// The condition of a choice said plainly, by what is done where it holds, and where it is.
    fn if_known(&self, i: &syn::ExprIf) -> Option<(At, String)> {
        Some((at(&*i.cond), self.known(&i.cond, &i.then_branch)?))
    }

    /// What a choice is, said plainly.
    fn other_choice(&self, i: &syn::ExprIf) -> Option<String> {
        self.chosen(i).or_else(|| self.only_otherwise(i))
    }

    /// Looks at the parts of a choice. What comes after `else` is a block or another choice.
    fn choice(&mut self, i: &syn::ExprIf) {
        self.visit_expr(&i.cond);
        self.visit_block(&i.then_branch);
        match i.else_branch.as_ref().map(|(_, e)| &**e) {
            Some(Expr::If(next)) => match (self.if_known(next), self.other_choice(next)) {
                (Some(found), _) => self.found.push(found),
                (None, Some(new)) => {
                    let new = if new.starts_with("if ") { new } else { format!("{{ {new} }}") };
                    self.found.push((at(next), new));
                }
                (None, None) => self.choice(next),
            },
            Some(e) => self.visit_expr(e),
            None => {}
        }
    }

    /// `x.min(9)`, for `if x < 9 { x } else { 9 }`; and `a || b`, for `if a { true } else { b }`.
    fn chosen(&self, i: &syn::ExprIf) -> Option<String> {
        if has_pattern(&i.cond) {
            return self.or_other(i);
        }
        let (_, other) = i.else_branch.as_ref()?;
        if let Expr::If(next) = &**other
            && !has_pattern(&next.cond)
            && self.at(&i.then_branch) == self.at(&next.then_branch)
        {
            let rest =
                next.else_branch.as_ref().map_or(String::new(), |(_, e)| format!(" else {}", self.at(&**e)));
            let (a, b) = (self.within(&i.cond, 0), self.within(&next.cond, 0));
            return Some(format!("if {a} || {b} {}{rest}", self.at(&i.then_branch)));
        }
        let Expr::Block(other) = &**other else { return None };
        if other.block.stmts.is_empty() && !matches!(i.then_branch.stmts.last(), Some(Stmt::Expr(_, None))) {
            return Some(format!("if {} {}", self.at(&*i.cond), self.at(&i.then_branch)));
        }
        let (yes, no) = (only(&i.then_branch)?, only(&other.block)?);
        match (truth(yes), truth(no)) {
            (Some(true), Some(false)) => return Some(self.at(&*i.cond).to_string()),
            (Some(false), Some(true)) => return self.holds(&i.cond),
            (Some(true), None) => return Some(format!("{} || {}", self.at(&*i.cond), self.within(no, 1))),
            (None, Some(false)) => {
                return Some(format!("{} && {}", self.within(&i.cond, 1), self.within(yes, 1)));
            }
            _ => {}
        }
        let Expr::Binary(b) = bare(&i.cond) else { return None };
        let less = match b.op {
            BinOp::Lt(_) | BinOp::Le(_) => true,
            BinOp::Gt(_) | BinOp::Ge(_) => false,
            _ => return None,
        };
        let (l, r) = (bare(&b.left), bare(&b.right));
        let same = |a: &Expr, b: &Expr| self.at(bare(a)) == self.at(b);
        let least = if same(yes, l) && same(no, r) {
            less
        } else if same(yes, r) && same(no, l) {
            !less
        } else {
            return None;
        };
        if !is_quiet(l) || !is_quiet(r) || self.is_float(l) || self.is_float(r) {
            return None;
        }
        // The number that is written out comes last, and it is that which has no type of its own.
        let (on, with) = if number(l, self.numbers).is_some() { (r, l) } else { (l, r) };
        let on = if tightness(on) < 3 || matches!(on, Expr::Unary(_) | Expr::Cast(_)) {
            format!("({})", self.at(on))
        } else {
            self.at(on).to_string()
        };
        Some(format!("{on}.{}({})", if least { "min" } else { "max" }, self.at(with)))
    }

    /// What a copy is made of, where the copy holds no lock meanwhile that this would.
    fn copied<'e>(&self, e: &'e Expr) -> Option<&'e Expr> {
        let Expr::MethodCall(m) = e else { return None };
        let from = self.at(&*m.receiver);
        let held = [".borrow", ".lock(", ".read(", ".write("].iter().any(|h| from.contains(h));
        // A `clone` of the program's own could leave something out.
        let copy = m.method == "clone" && !self.own.contains("clone") || m.method == "to_vec";
        (copy && m.args.is_empty() && !held).then_some(&*m.receiver)
    }

    /// `(n + 1).to_string()` for `format!("{}", n + 1)`, and `n.to_string()` for `format!("{n}")`.
    fn alone(&self, m: &syn::Macro) -> Option<String> {
        let args = arguments(m).filter(|_| m.path.is_ident("format"))?;
        let (form, value) = match args[..] {
            [Expr::Lit(syn::ExprLit { lit: syn::Lit::Str(form), .. })] => {
                let form = form.value();
                let name = form.strip_prefix('{')?.strip_suffix('}')?;
                return syn::parse_str::<syn::Ident>(name).is_ok().then(|| format!("{name}.to_string()"));
            }
            [Expr::Lit(syn::ExprLit { lit: syn::Lit::Str(form), .. }), value] => (form, bare(value)),
            _ => return None,
        };
        let code = self.at(value);
        let one = match value {
            Expr::Binary(_) | Expr::Cast(_) | Expr::Unary(_) | Expr::Reference(_) => format!("({code})"),
            Expr::Lit(_) | Expr::Paren(_) | Expr::Path(_) | Expr::Field(_) | Expr::Index(_) => {
                code.to_string()
            }
            Expr::MethodCall(_) | Expr::Call(_) => code.to_string(),
            _ => return None,
        };
        (form.value() == "{}" && !code.contains(['\n', '?'])).then(|| format!("{one}.to_string()"))
    }

    /// What a macro is given that shows a text, with the names in it, and with the texts in it that
    /// `format!` would make first: `println!("[{x}]")`, for `println!("{}", format!("[{}]", x))`.
    fn spliced(&self, m: &syn::Macro) -> Option<String> {
        const SHOW: [&str; 9] =
            ["print", "println", "eprint", "eprintln", "write", "writeln", "format", "panic", "assert"];
        if !SHOW.iter().any(|s| m.path.is_ident(s)) {
            return None;
        }
        let args = arguments(m)?;
        let (n, form) = args.iter().enumerate().find_map(|(n, e)| Some((n, self.form(e)?)))?;
        let given = &args[n + 1..];
        let holes = places(form, given)?;
        // `println!("{data}")`, for `println!("{}", data)`
        let named = |e: &&Expr| matches!(e, Expr::Path(p) if p.path.get_ident().is_some());
        if given.iter().any(named) {
            let (mut new, mut end) = (String::new(), 0);
            for (e, hole) in given.iter().zip(&holes) {
                new.push_str(&form[end..=hole.start]);
                new.push_str(if named(e) { self.at(*e) } else { "" });
                end = hole.start + 1;
            }
            new.push_str(&form[end..]);
            let mut out: Vec<String> = args[..n].iter().map(|e| self.at(*e).to_string()).collect();
            out.push(format!("\"{new}\""));
            out.extend(given.iter().filter(|e| !named(e)).map(|e| self.at(*e).to_string()));
            return Some(out.join(", "));
        }
        let (k, inner) = given.iter().enumerate().find_map(|(k, e)| {
            let e = if let Expr::Reference(r) = e { &*r.expr } else { e };
            let Expr::Macro(inner) = e else { return None };
            (inner.mac.path.is_ident("format") && form[holes[k].clone()] == *"{}").then_some((k, &inner.mac))
        })?;
        let all = arguments(inner)?;
        let (first, more) = all.split_first()?;
        let inside = self.form(first)?;
        places(inside, more)?;
        let new = format!("{}{inside}{}", &form[..holes[k].start], &form[holes[k].end..]);
        let mut out: Vec<String> = args[..n].iter().map(|e| self.at(*e).to_string()).collect();
        out.push(format!("\"{new}\""));
        out.extend(given[..k].iter().chain(more).chain(&given[k + 1..]).map(|e| self.at(*e).to_string()));
        Some(out.join(", "))
    }

    /// What is between the quotes of a text.
    fn form(&self, e: &Expr) -> Option<&str> {
        let Expr::Lit(syn::ExprLit { lit: syn::Lit::Str(_), .. }) = e else { return None };
        self.at(e).strip_prefix('"')?.strip_suffix('"')
    }

    /// The steps before a list that is only made to go over it, where it makes no difference whether
    /// all of them are taken first.
    fn steps<'e>(&self, m: &'e syn::ExprMethodCall) -> Option<&'e Expr> {
        let Expr::MethodCall(list) = &*m.receiver else { return None };
        let kind = &list.turbofish.as_ref()?.args;
        let is_list = kind.len() == 1 && self.at(kind).starts_with("Vec<");
        if m.method != "into_iter" || list.method != "collect" || !is_list {
            return None;
        }
        struct Acts<'l>(&'l HashSet<String>, bool);
        impl<'a> Visit<'a> for Acts<'_> {
            fn visit_expr(&mut self, e: &'a Expr) {
                const ACTS: [&str; 9] =
                    ["borrow_mut", "lock", "set", "push", "insert", "remove", "pop", "next", "take"];
                self.1 |= match e {
                    Expr::Assign(_) | Expr::Loop(_) | Expr::While(_) | Expr::ForLoop(_) => true,
                    Expr::Binary(b) => is_assignment(&b.op),
                    Expr::Reference(r) => r.mutability.is_some(),
                    Expr::MethodCall(m) => {
                        let one = m.method == "take" && !m.args.is_empty();
                        self.0.contains(&m.method.to_string()) || !one && ACTS.iter().any(|a| m.method == a)
                    }
                    Expr::Call(c) => match &*c.func {
                        Expr::Path(p) => {
                            p.path.segments.last().is_none_or(|s| self.0.contains(&s.ident.to_string()))
                        }
                        _ => true,
                    },
                    Expr::Macro(m) => !["format", "matches", "vec"].iter().any(|n| m.mac.path.is_ident(n)),
                    _ => false,
                };
                visit::visit_expr(self, e);
            }

            fn visit_macro(&mut self, m: &'a syn::Macro) {
                arguments(m).into_iter().flatten().for_each(|a| self.visit_expr(a));
            }
        }
        let mut acts = Acts(self.own, false);
        acts.visit_expr(&list.receiver);
        (!acts.1).then_some(&*list.receiver)
    }

    /// `x.clamp(1, 9)`, for `x.min(9).max(1)`; and `matches!(x, "a" | "b")`, for a set that is made to
    /// look for `x` in it.
    fn called(&self, m: &syn::ExprMethodCall) -> Option<String> {
        // `rows[name].clone()` for `rows.get(name).cloned().unwrap()`
        if m.method == "unwrap"
            && let Expr::MethodCall(copied) = &*m.receiver
            && (copied.method == "cloned" || copied.method == "copied")
            && let Expr::MethodCall(get) = &*copied.receiver
            && get.method == "get"
            && get.args.len() == 1
        {
            let clone = if copied.method == "cloned" { ".clone()" } else { "" };
            return Some(format!("{}[{}]{clone}", self.at(&*get.receiver), self.at(&get.args[0])));
        }
        // `text.parse().map_err(|_| "no number")`, for a failure that is left out and put back
        if let Expr::MethodCall(there) = &*m.receiver
            && there.method == "ok"
            && there.args.is_empty()
            && let Some(or) = m.args.first()
        {
            let failure = match or {
                Expr::Closure(c) if m.method == "ok_or_else" && c.inputs.is_empty() => Some(&*c.body),
                e if m.method == "ok_or" && is_quiet(e) => Some(e),
                _ => None,
            };
            if let Some(e) = failure {
                return Some(format!("{}.map_err(|_| {})", self.at(&*there.receiver), self.at(e)));
            }
        }
        // `all.iter().sum()`, for numbers that are copied before they are added
        if (m.method == "sum" || m.method == "product")
            && let Expr::MethodCall(all) = &*m.receiver
            && all.method == "copied"
        {
            let (on, whole) = (at(&*m.receiver), at(m));
            return Some(format!("{}{}", self.at(&*all.receiver), &self.text[on.end..whole.end]));
        }
        if let Some(before) = self.steps(m) {
            return Some(self.at(before).to_string());
        }
        // `line.split(',').count()`, for a list that is only made to say how long it is
        if m.method == "len"
            && let Expr::MethodCall(all) = &*m.receiver
            && all.method == "collect"
            && all.turbofish.as_ref().is_some_and(|t| self.at(t).starts_with("::<Vec<"))
        {
            let parts = match &*all.receiver {
                Expr::MethodCall(own)
                    if own.method == "map"
                        && matches!(
                            self.at(&own.args),
                            "String::from" | "str::to_string" | "str::to_owned"
                        ) =>
                {
                    &own.receiver
                }
                _ => &all.receiver,
            };
            return Some(format!("{}.count()", self.at(&**parts)));
        }
        // `rows.get(name).cloned().unwrap_or_default()`, for a copy of what is there or of nothing
        if m.method == "to_vec"
            && let Expr::MethodCall(or) = &*m.receiver
            && or.method == "unwrap_or"
            && self.at(&or.args) == "&[]"
            && let Expr::MethodCall(map) = &*or.receiver
            && map.method == "map"
            && self.at(&map.args) == "Vec::as_slice"
        {
            return Some(format!("{}.cloned().unwrap_or_default()", self.at(&*map.receiver)));
        }
        const ASKS: [&str; 9] = [
            "len",
            "is_empty",
            "contains",
            "contains_key",
            "starts_with",
            "ends_with",
            "first",
            "last",
            "get",
        ];
        if let Some(copied) = self.copied(&m.receiver)
            && ASKS.iter().any(|a| m.method == a)
        {
            let on = at(&*m.receiver);
            return Some(format!("{}{}", self.at(copied), &self.text[on.end..at(m).end]));
        }
        let [arg] = &m.args.iter().collect::<Vec<_>>()[..] else { return None };
        if let Expr::MethodCall(inner) = &*m.receiver
            && let [other] = &inner.args.iter().collect::<Vec<_>>()[..]
        {
            let (least, most) = match (m.method.to_string().as_str(), inner.method.to_string().as_str()) {
                ("max", "min") => (*arg, *other),
                ("min", "max") => (*other, *arg),
                _ => return None,
            };
            let (low, high) = (number(least, self.numbers)?, number(most, self.numbers)?);
            let on = self.at(&*inner.receiver);
            return (low <= high).then(|| format!("{on}.clamp({}, {})", self.at(least), self.at(most)));
        }
        if m.method != "contains" {
            return None;
        }
        let all = set_of(&m.receiver)?;
        let literal = |e: &&Expr| matches!(e, Expr::Lit(l) if !matches!(l.lit, syn::Lit::Float(_)));
        if !all.iter().all(literal) || all.is_empty() {
            return None;
        }
        let texts = matches!(all[0], Expr::Lit(l) if matches!(l.lit, syn::Lit::Str(_)));
        let of = |e: &Expr| self.types.of(e, self.locals).map(|t| t.to_token_stream().to_string());
        let asked = match *arg {
            Expr::Reference(r) if !texts => self.at(&*r.expr).to_string(),
            e if texts && of(e).is_some_and(|t| t == "String") => format!("{}.as_str()", self.at(e)),
            e if texts => self.at(e).to_string(),
            e => format!("*{}", self.at(e)),
        };
        Some(match &all[..] {
            [one] => format!("{} == {}", asked.trim_end_matches(".as_str()"), self.at(*one)),
            more => {
                let more: Vec<&str> = more.iter().map(|e| self.at(*e)).collect();
                format!("matches!({asked}, {})", more.join(" | "))
            }
        })
    }

    /// `let side = if near { 1 } else { 2 };`, for `let mut side = 2; if near { side = 1; }`.
    fn at_once(&self, b: &Block, n: usize) -> Option<Vec<(At, String)>> {
        let [Stmt::Local(l), Stmt::Expr(Expr::If(choice), _), rest @ ..] = &b.stmts[n..] else { return None };
        let (name, ty) = match &l.pat {
            Pat::Ident(p) => (p, String::new()),
            Pat::Type(t) => match &*t.pat {
                Pat::Ident(p) => (p, format!(": {}", self.at(&*t.ty))),
                _ => return None,
            },
            _ => return None,
        };
        let init = l.init.as_ref().filter(|i| i.diverge.is_none())?;
        // It is worked out after the condition now.
        let same = match &*init.expr {
            Expr::Lit(_) | Expr::Path(_) => true,
            Expr::Unary(u) => matches!(&*u.expr, Expr::Lit(_)),
            e => {
                super::shorter::is_empty(e)
                    || is_quiet(e) && is_quiet(&choice.cond) && choice.else_branch.is_none()
            }
        };
        if name.mutability.is_none() || name.by_ref.is_some() || !same {
            return None;
        }
        let word = &name.ident;
        let mut out = String::new();
        let mut now = choice;
        loop {
            let [before @ .., Stmt::Expr(Expr::Assign(a), Some(_))] = &now.then_branch.stmts[..] else {
                return None;
            };
            let clear = times(now.cond.to_token_stream(), word) == 0
                && times(a.right.to_token_stream(), word) == 0
                && before.iter().all(|s| times(s.to_token_stream(), word) == 0);
            if !clear || !super::syntax::is_name(&a.left, &word.to_string()) {
                return None;
            }
            let start = at(&now.then_branch).start;
            out.push_str(&format!("if {} {}", self.at(&*now.cond), &self.text[start..at(a).start]));
            out.push_str(&format!("{} }} else ", self.at(&*a.right)));
            match now.else_branch.as_ref().map(|(_, e)| &**e) {
                Some(Expr::If(next)) => now = next,
                Some(_) => return None,
                None => break,
            }
        }
        out.push_str(&format!("{{ {} }}", self.at(&*init.expr)));
        let mut later = Later { name: word.to_string(), changed: false };
        rest.iter().for_each(|s| later.visit_stmt(s));
        let word = if later.changed { format!("mut {word}") } else { word.to_string() };
        Some(vec![(at(l).start..at(&b.stmts[n + 1]).end, format!("let {word}{ty} = {out};"))])
    }

    /// `let sight = self.range(owner) + radius;`, for `let mut sight = self.range(owner); sight += radius;`,
    /// and the same for a variable that is already there.
    fn summed(&self, b: &Block, n: usize) -> Option<Vec<(At, String)>> {
        let [first, second @ Stmt::Expr(Expr::Binary(more), Some(_)), rest @ ..] = &b.stmts[n..] else {
            return None;
        };
        // How tightly `+` holds together, or `*`; and a sum of the same kind goes on.
        let hold = |op: &BinOp| match op {
            BinOp::Add(_) | BinOp::AddAssign(_) | BinOp::Sub(_) | BinOp::SubAssign(_) => 1,
            BinOp::Mul(_) | BinOp::MulAssign(_) | BinOp::Div(_) | BinOp::DivAssign(_) => 2,
            BinOp::Rem(_) | BinOp::RemAssign(_) => 2,
            _ => 0,
        };
        let sign = match more.op {
            BinOp::AddAssign(_) => "+",
            BinOp::SubAssign(_) => "-",
            BinOp::MulAssign(_) => "*",
            BinOp::DivAssign(_) => "/",
            _ => return None,
        };
        let Expr::Path(p) = &*more.left else { return None };
        let name = p.path.get_ident()?.to_string();
        let kind = self.types.of(&more.left, self.locals)?;
        let (start, value) = match first {
            Stmt::Local(l) => {
                let init = l.init.as_ref().filter(|i| i.diverge.is_none())?;
                let (of, ty) = match &l.pat {
                    Pat::Ident(p) => (p, String::new()),
                    Pat::Type(t) => match &*t.pat {
                        Pat::Ident(p) => (p, format!(": {}", self.at(&*t.ty))),
                        _ => return None,
                    },
                    _ => return None,
                };
                let mut later = Later { name: name.clone(), changed: false };
                rest.iter().for_each(|s| later.visit_stmt(s));
                let word = if later.changed { "mut " } else { "" };
                (of.ident == name).then(|| (format!("let {word}{name}{ty} = "), &*init.expr))?
            }
            Stmt::Expr(Expr::Assign(a), Some(_)) if super::syntax::is_name(&a.left, &name) => {
                (format!("{name} = "), &*a.right)
            }
            _ => return None,
        };
        let part = |e: &Expr, least: u8| {
            let inner = bare(e);
            let loose = match inner {
                Expr::Binary(b) => hold(&b.op) < least,
                e => tightness(e) < 3,
            };
            if loose { format!("({})", self.at(inner)) } else { self.at(inner).to_string() }
        };
        let own = hold(&more.op);
        // `a - (b + c)`, and a rounded number depends on what is added first.
        let whole = sign == "+" && !self.is_float(&more.left);
        let value_of = value;
        let (value, by) = (part(value, own), part(&more.right, if whole { own } else { own + 1 }));
        // Of two numbers that are known, rustc finds out what does not fit.
        let known =
            |e: &Expr| matches!(bare(e), Expr::Lit(_) | Expr::Unary(_)) || self.at(e).ends_with("::MAX");
        let fine = super::typed::is_number(&kind)
            && !(known(value_of) && known(&more.right))
            && times(more.right.to_token_stream(), &syn::Ident::new(&name, proc_macro2::Span::call_site()))
                == 0
            && !value.contains('\n')
            && value.len() + by.len() < 90;
        fine.then(|| vec![(at(first).start..at(second).end, format!("{start}{value} {sign} {by};"))])
    }

    /// `node = self.next.take();`, for `let next = self.next.take(); node = next;`.
    fn handed_on(&self, b: &Block, n: usize) -> Option<Vec<(At, String)>> {
        let [Stmt::Local(l), Stmt::Expr(Expr::Assign(a), Some(_)), rest @ ..] = &b.stmts[n..] else {
            return None;
        };
        let (Pat::Ident(name), Some(init)) = (&l.pat, &l.init) else { return None };
        let alone = is_name(&a.right, &name.ident.to_string())
            && times(a.left.to_token_stream(), &name.ident) == 0
            && rest.iter().all(|s| times(s.to_token_stream(), &name.ident) == 0);
        let fine = alone
            && init.diverge.is_none()
            && name.by_ref.is_none()
            && name.subpat.is_none()
            && l.attrs.is_empty()
            && !matches!(&*init.expr, Expr::Reference(_));
        fine.then(|| {
            let whole = at(l).start..at(&b.stmts[n + 1]).end;
            vec![(whole, format!("{} = {};", self.at(&*a.left), self.at(&*init.expr)))]
        })
    }

    /// `let before = std::mem::take(&mut self.stack);` leaves an empty one: `self.stack = Vec::new();`
    /// after it says nothing new.
    fn emptied(&self, b: &Block, n: usize) -> Option<Vec<(At, String)>> {
        let [Stmt::Local(l), Stmt::Expr(Expr::Assign(a), Some(_)), ..] = &b.stmts[n..] else { return None };
        let place = match &*l.init.as_ref()?.expr {
            Expr::Call(c)
                if self.at(&*c.func).ends_with("mem::take") && super::shorter::is_empty(&a.right) =>
            {
                self.at(&c.args[0]).strip_prefix("&mut ")?
            }
            Expr::MethodCall(m) if m.method == "take" && m.args.is_empty() && is_name(&a.right, "None") => {
                self.at(&*m.receiver)
            }
            _ => return None,
        };
        (is_quiet(&a.left) && self.at(&*a.left) == place).then(|| vec![(at(&b.stmts[n + 1]), String::new())])
    }

    /// Leaves out a container that things are only put into.
    fn unread(&self, b: &Block, n: usize) -> Option<Vec<(At, String)>> {
        let Stmt::Local(l) = &b.stmts[n] else { return None };
        let name = match &l.pat {
            Pat::Ident(p) => p,
            Pat::Type(t) => match &*t.pat {
                Pat::Ident(p) => p,
                _ => return None,
            },
            _ => return None,
        };
        let init = l.init.as_ref()?;
        if name.mutability.is_none() || !super::shorter::is_empty(&init.expr) {
            return None;
        }
        let mut puts = Puts { name: name.ident.to_string(), found: Vec::new() };
        b.stmts[n + 1..].iter().for_each(|s| puts.visit_stmt(s));
        let all: usize = b.stmts[n + 1..].iter().map(|s| times(s.to_token_stream(), &name.ident)).sum();
        if all != puts.found.len() {
            return None;
        }
        let mut out = vec![(at(l), String::new())];
        for (place, args) in puts.found {
            let does: Vec<String> =
                args.iter().filter(|a| !is_quiet(a)).map(|a| format!("{};", self.at(*a))).collect();
            // What only copies or borrows is of no use without the container.
            let copies = |a: &&&Expr| matches!(a, Expr::MethodCall(m) if m.method == "clone" || m.method == "to_string");
            let only_copies = args.iter().filter(|a| !is_quiet(a)).all(|a| copies(&a));
            out.push((place, if only_copies { String::new() } else { does.join("\n") }));
        }
        Some(out)
    }

    /// `all.extend(names.iter().map(|n| n.len()));`, for a loop that does nothing but put that into
    /// `all`; and `let all: Vec<_> = names.iter().map(|n| n.len()).collect();`, if `all` is empty so far.
    fn extended(&self, b: &Block, n: usize) -> Option<Vec<(At, String)>> {
        let Stmt::Expr(Expr::ForLoop(l), _) = &b.stmts[n] else { return None };
        let [Stmt::Expr(Expr::MethodCall(put), Some(_))] = &l.body.stmts[..] else { return None };
        let args: Vec<&Expr> = put.args.iter().collect();
        let item = match (put.method.to_string().as_str(), &args[..]) {
            ("push" | "push_back" | "insert", [item]) => self.at(*item).to_string(),
            ("insert", [key, value]) => format!("({}, {})", self.at(*key), self.at(*value)),
            _ => return None,
        };
        let text = |e: &Expr| matches!(e, Expr::Lit(l) if matches!(l.lit, syn::Lit::Char(_)));
        let owner = root(&put.receiver).to_token_stream().to_string();
        let mut inside = hashbrown::HashSet::new();
        args.iter().for_each(|a| super::syntax::names_in(a.to_token_stream(), &mut inside));
        super::syntax::names_in(l.expr.to_token_stream(), &mut inside);
        // What is put into a list at a place looks like what is put into a map.
        let of = self.types.of(&put.receiver, self.locals);
        let known = of.as_ref().and_then(super::syntax::type_name);
        let made = n.checked_sub(1).map(|n| self.at(&b.stmts[n]).to_string()).unwrap_or_default();
        if args.len() == 2 && !known.as_ref().is_some_and(|t| t.ends_with("Map")) && !made.contains("Map::") {
            return None;
        }
        let fine = l.label.is_none()
            && is_place(&put.receiver)
            && !inside.contains(&owner)
            && args.iter().all(|a| super::shorter::fits_closure(a) && !text(a));
        if !fine {
            return None;
        }
        let over = self.walked(&l.expr);
        let all = if self.at(&*l.pat) == item {
            over
        } else {
            format!("{over}.map(|{}| {item})", self.at(&*l.pat))
        };
        let before = n.checked_sub(1).map(|n| &b.stmts[n]);
        if let Some(Stmt::Local(made)) = before
            && let Some(init) = made.init.as_ref().filter(|i| i.diverge.is_none())
            && let Expr::Call(c) = &*init.expr
            && let Expr::Path(maker) = &*c.func
            && super::shorter::is_empty(&init.expr)
            && let Expr::Path(place) = &*put.receiver
        {
            let of = maker.path.segments[0].ident.to_string();
            let (name, ty) = match &made.pat {
                Pat::Ident(p) if args.len() == 2 => (p, format!("{of}<_, _>")),
                Pat::Ident(p) => (p, format!("{of}<_>")),
                Pat::Type(t) => match &*t.pat {
                    Pat::Ident(p) => (p, self.at(&*t.ty).to_string()),
                    _ => return None,
                },
                _ => return None,
            };
            if place.path.is_ident(&name.ident) && of != "String" {
                let mut later = Later { name: name.ident.to_string(), changed: false };
                b.stmts[n + 1..].iter().for_each(|s| later.visit_stmt(s));
                let word = if later.changed { "mut " } else { "" };
                let new = format!("let {word}{}: {ty} = {all}.collect();", name.ident);
                return Some(vec![(at(made).start..at(l).end, new)]);
            }
        }
        let (list, items) = (self.at(&*put.receiver), self.at(&*l.expr));
        // Copies of all there are.
        let whole = matches!(&*l.pat, Pat::Reference(r) if self.at(&*r.pat) == item);
        let new = if whole && known.is_some_and(|t| t == "Vec") && self.is_slice(&l.expr) {
            format!("{list}.extend_from_slice({items});")
        } else if whole && of.is_some_and(|t| !t.to_token_stream().into_iter().any(|t| t.to_string() == "_"))
        {
            format!("{list}.extend({items});")
        } else {
            format!("{list}.extend({all});")
        };
        Some(vec![(at(&b.stmts[n]), new)])
    }

    /// Whether the expression is a loan of a list or an array, or of a part of one.
    fn is_slice(&self, e: &Expr) -> bool {
        match e {
            Expr::Reference(r) => match &*r.expr {
                Expr::Index(i) if matches!(&*i.index, Expr::Range(_)) => true,
                e => self.is_slice(e),
            },
            e => {
                let mut ty = self.types.of(e, self.locals);
                while let Some(syn::Type::Reference(r)) = ty {
                    ty = Some(*r.elem);
                }
                ty.is_some_and(|t| match &t {
                    syn::Type::Slice(_) | syn::Type::Array(_) => true,
                    t => super::syntax::type_name(t).is_some_and(|t| t == "Vec"),
                })
            }
        }
    }

    /// What a loop goes over, as an iterator.
    fn walked(&self, e: &Expr) -> String {
        const WALKS: [&str; 22] = [
            "bytes",
            "chain",
            "chars",
            "chunks",
            "cloned",
            "copied",
            "drain",
            "enumerate",
            "filter",
            "filter_map",
            "flat_map",
            "flatten",
            "into_iter",
            "iter",
            "keys",
            "lines",
            "map",
            "rev",
            "skip",
            "take",
            "values",
            "zip",
        ];
        match e {
            Expr::Reference(r) if r.mutability.is_none() => format!("{}.iter()", self.at(&*r.expr)),
            Expr::Range(_) => format!("({})", self.at(e)),
            Expr::MethodCall(m) if WALKS.iter().any(|w| m.method == w) => self.at(e).to_string(),
            _ => format!("{}.into_iter()", self.at(e)),
        }
    }

    /// Has a set of what is written out in the only place that looks something up in it.
    fn in_its_place(&self, b: &Block, n: usize) -> Option<Vec<(At, String)>> {
        let Stmt::Local(l) = &b.stmts[n] else { return None };
        let name = match &l.pat {
            Pat::Ident(p) => p,
            Pat::Type(t) => match &*t.pat {
                Pat::Ident(p) => p,
                _ => return None,
            },
            _ => return None,
        };
        let init = &l.init.as_ref()?.expr;
        if !set_of(init)?.iter().all(|e| matches!(e, Expr::Lit(_))) {
            return None;
        }
        let mut asked = Asked { name: name.ident.to_string(), found: Vec::new() };
        b.stmts[n + 1..].iter().for_each(|s| asked.visit_stmt(s));
        let all: usize = b.stmts[n + 1..].iter().map(|s| times(s.to_token_stream(), &name.ident)).sum();
        let [place] = &asked.found[..] else { return None };
        (all == 1).then(|| vec![(at(l), String::new()), (place.clone(), self.at(&**init).to_string())])
    }

    /// One arm for those that do the same: `A | B => 0` for `A => 0, B => 0`.
    fn arms(&self, m: &syn::ExprMatch) -> Option<Vec<(At, String)>> {
        fn plain(p: &Pat) -> bool {
            match p {
                Pat::Path(_) | Pat::Lit(_) | Pat::Range(_) => true,
                // Any other name on its own is one that is given.
                Pat::Ident(i) => {
                    i.by_ref.is_none()
                        && i.mutability.is_none()
                        && i.subpat.is_none()
                        && i.ident.to_string().starts_with(char::is_uppercase)
                }
                Pat::Struct(s) => s.fields.is_empty(),
                Pat::TupleStruct(t) => t.elems.iter().all(|e| matches!(e, Pat::Wild(_) | Pat::Rest(_))),
                Pat::Or(o) => o.cases.iter().all(plain),
                _ => false,
            }
        }
        let fits = |a: &syn::Arm| a.guard.is_none() && a.attrs.is_empty();
        let mut out: Vec<(At, String)> = Vec::new();
        for (i, one) in m.arms.iter().enumerate() {
            if !fits(one) || !plain(&one.pat) && !matches!(one.pat, Pat::Wild(_)) {
                continue;
            }
            let same = |a: &&syn::Arm| fits(a) && plain(&a.pat) && self.at(&*a.body) == self.at(&*one.body);
            // Those between them can be for what a later one is for, too, if they have a guard or a name.
            let between = m.arms.iter().skip(i + 1).take_while(|a| fits(a) && plain(&a.pat));
            let more: Vec<&syn::Arm> = between.filter(same).collect();
            if matches!(one.pat, Pat::Wild(_)) {
                let before = m.arms[..i].iter().rev().take_while(|a| fits(a) && plain(&a.pat));
                out.extend(before.filter(same).map(|a| (self.whole_arm(a), String::new())));
                continue;
            }
            // The rest is for the arm without a pattern, if that does the same.
            let last = m.arms.last().filter(|a| matches!(a.pat, Pat::Wild(_)) && fits(a));
            if more.is_empty() || last.is_some_and(|a| self.at(&*a.body) == self.at(&*one.body)) {
                continue;
            }
            let all: Vec<&str> =
                std::iter::once(one).chain(more.iter().copied()).map(|a| self.at(&a.pat)).collect();
            out.push((at(&one.pat), all.join(" | ")));
            out.extend(more.iter().map(|a| (self.whole_arm(a), String::new())));
            break;
        }
        (!out.is_empty()).then_some(out)
    }

    /// `let (x, y) = if near { (a.x, a.y) } else { (b.x, b.y) };`, for a choice for each of them.
    fn paired(&self, b: &Block, n: usize) -> Option<Vec<(At, String)>> {
        type Choice<'e> = (&'e syn::Ident, &'e Expr, [&'e Expr; 2]);
        fn choice(s: &Stmt) -> Option<Choice<'_>> {
            let Stmt::Local(l) = s else { return None };
            let (Pat::Ident(name), Some(init)) = (&l.pat, &l.init) else { return None };
            let Expr::If(i) = &*init.expr else { return None };
            let Expr::Block(other) = &*i.else_branch.as_ref()?.1 else { return None };
            let plain = name.mutability.is_none() && name.by_ref.is_none() && init.diverge.is_none();
            let values = [only(&i.then_branch)?, only(&other.block)?];
            (plain && !has_pattern(&i.cond)).then_some((&name.ident, &i.cond, values))
        }
        let first = choice(&b.stmts[n])?;
        let same = |c: &Choice| self.at(c.1) == self.at(first.1);
        if !quiet(first.1, self.looks) || n > 0 && choice(&b.stmts[n - 1]).is_some_and(|c| same(&c)) {
            return None;
        }
        let more = b.stmts[n + 1..].iter().map_while(choice).take_while(same);
        let all: Vec<Choice> = std::iter::once(first).chain(more).collect();
        let long = |e: &&Expr| self.at(*e).len() > ARM || matches!(e, Expr::If(_) | Expr::Match(_));
        let asks = |c: &Choice, name: &syn::Ident| {
            c.2.iter().chain([&c.1]).any(|e| times(e.to_token_stream(), name) > 0)
        };
        let tied = |i: usize| all[..i].iter().any(|before| asks(&all[i], before.0));
        if !(2..=3).contains(&all.len())
            || all.iter().any(|c| c.2.iter().any(long))
            || (1..all.len()).any(tied)
        {
            return None;
        }
        let list = |f: &dyn Fn(&Choice) -> String| all.iter().map(f).collect::<Vec<_>>().join(", ");
        let new = format!(
            "let ({}) = if {} {{\n({})\n}} else {{\n({})\n}};",
            list(&|c| c.0.to_string()),
            self.at(first.1),
            list(&|c| self.at(c.2[0]).to_string()),
            list(&|c| self.at(c.2[1]).to_string()),
        );
        Some(vec![(at(&b.stmts[n]).start..at(&b.stmts[n + all.len() - 1]).end, new)])
    }

    /// Nothing, for `if false { .. }`, and what is done anyway, for `if true { .. }`; and
    /// `if near { log(); } let far = false;`, for `let far = if near { log(); false } else { false };`.
    fn decided(&self, b: &Block, n: usize) -> Option<Vec<(At, String)>> {
        let inner = |b: &Block| {
            let names = b.stmts.iter().any(|s| matches!(s, Stmt::Local(_) | Stmt::Item(_)));
            let all = at(b);
            (!names).then(|| self.text[all.start + 1..all.end - 1].trim().to_string())
        };
        match &b.stmts[n] {
            // What the block ends with is what it gives.
            Stmt::Expr(Expr::If(i), end)
                if n + 1 < b.stmts.len() || end.is_some() || i.else_branch.is_none() =>
            {
                let new = match (truth(&i.cond)?, &i.else_branch) {
                    (true, _) => inner(&i.then_branch)?,
                    (false, None) => String::new(),
                    (false, Some((_, e))) => match &**e {
                        Expr::Block(other) => inner(&other.block)?,
                        other => self.at(other).to_string(),
                    },
                };
                Some(vec![(at(&b.stmts[n]), new)])
            }
            Stmt::Local(l) => {
                let Expr::If(i) = &*l.init.as_ref()?.expr else { return None };
                let Expr::Block(other) = &*i.else_branch.as_ref()?.1 else { return None };
                let [first @ .., Stmt::Expr(yes, None)] = &i.then_branch.stmts[..] else { return None };
                let no = only(&other.block)?;
                let same = is_constant(no) || truth(no).is_some() || number(no, self.numbers).is_some();
                if first.is_empty() || !same || has_pattern(&i.cond) || self.at(yes) != self.at(no) {
                    return None;
                }
                let does = &self.text[at(&first[0]).start..at(&first[first.len() - 1]).end];
                let test = format!("if {} {{\n{does}\n}}\n", self.at(&*i.cond));
                let start = at(l).start;
                Some(vec![(start..start, test), (at(i), self.at(no).to_string())])
            }
            _ => None,
        }
    }

    /// `if !near { .. }`, for `if near {} else { .. }`.
    fn only_otherwise(&self, i: &syn::ExprIf) -> Option<String> {
        let (_, other) = i.else_branch.as_ref()?;
        let said = self.at(&i.then_branch).trim_matches(['{', '}']).trim().is_empty();
        if !i.then_branch.stmts.is_empty()
            || !said
            || has_pattern(&i.cond)
            || !matches!(&**other, Expr::Block(b) if b.label.is_none())
        {
            return None;
        }
        let not = self.holds(&i.cond).unwrap_or_else(|| format!("!{}", self.within(&i.cond, 3)));
        Some(format!("if {not} {}", self.at(&**other)))
    }

    /// `wait(STEP)`, for `let step = STEP; wait(step);`, and the same for `true` and `false`.
    fn constant(&self, b: &Block, n: usize) -> Option<Vec<(At, String)>> {
        let Stmt::Local(l) = &b.stmts[n] else { return None };
        let (Pat::Ident(name), Some(init)) = (&l.pat, &l.init) else { return None };
        let rest = &b.stmts[n + 1..];
        let plain = name.mutability.is_none() && name.by_ref.is_none() && init.diverge.is_none();
        let constant = is_constant(&init.expr) || truth(&init.expr).is_some();
        if !plain || !constant || !is_one(rest, &name.ident) {
            return None;
        }
        let mut edits = Edits::new(self.text);
        let own = name.ident.to_string();
        rest.iter().for_each(|s| renamed(s.to_token_stream(), &own, self.at(&*init.expr), &mut edits));
        let mut found = vec![(at(l), String::new())];
        found.extend(edits.into_list());
        (found.len() > 1).then_some(found)
    }

    /// `Order::Stop => self.stop()` for `Order::Stop => { self.stop(); }`.
    fn arm(&self, a: &syn::Arm) -> Option<String> {
        let Expr::Block(b) = &*a.body else { return None };
        let [s] = &b.block.stmts[..] else { return None };
        let e = match s {
            Stmt::Expr(e, Some(_)) => at(e),
            Stmt::Macro(m) if m.mac.path.is_ident("println") || m.mac.path.is_ident("print") => at(&m.mac),
            _ => return None,
        };
        let calls = |name: &syn::Ident| self.silent.contains(&name.to_string());
        let gives_nothing = match s {
            Stmt::Expr(Expr::Assign(_), _) => true,
            Stmt::Expr(Expr::Binary(b), _) => is_assignment(&b.op),
            Stmt::Expr(Expr::MethodCall(m), _) => calls(&m.method),
            Stmt::Expr(Expr::Call(c), _) => match &*c.func {
                Expr::Path(p) => p.path.segments.last().is_some_and(|s| calls(&s.ident)),
                _ => false,
            },
            Stmt::Macro(_) => true,
            _ => false,
        };
        let new = &self.text[e];
        let guard = a.guard.as_ref().map_or(0, |(_, g)| self.at(&**g).len() + 4);
        let long = self.at(&a.pat).len() + guard + new.len();
        // What is said about it in the source stays with it.
        let said = self.text[at(&*a.body)].contains("//");
        let plain = b.label.is_none() && b.attrs.is_empty() && !said && !new.contains('\n');
        (gives_nothing && plain && long <= ARM).then(|| new.to_string())
    }

    fn whole_arm(&self, a: &syn::Arm) -> At {
        let all = at(a);
        let comma = self.text[all.end..].starts_with(',');
        all.start..all.end + usize::from(comma)
    }
}

/// Whether the expression is a name or a part of what has one.
fn is_place(e: &Expr) -> bool {
    match e {
        Expr::Path(_) => true,
        Expr::Field(f) => is_place(&f.base),
        _ => false,
    }
}

/// Whether what has the name gets another value, or is changed.
struct Later {
    name: String,
    changed: bool,
}

/// What the expression is a part of: `ship`, for `ship.cargo[3]`.
fn root(e: &Expr) -> &Expr {
    match e {
        Expr::Field(f) => root(&f.base),
        Expr::Index(i) => root(&i.expr),
        Expr::Paren(p) => root(&p.expr),
        _ => e,
    }
}

impl<'a> Visit<'a> for Later {
    fn visit_expr(&mut self, e: &'a Expr) {
        let is = |e: &Expr| super::syntax::is_name(root(e), &self.name);
        self.changed |= match e {
            Expr::Assign(a) => is(&a.left),
            Expr::Binary(b) => is_assignment(&b.op) && is(&b.left),
            Expr::Reference(r) => r.mutability.is_some() && is(&r.expr),
            Expr::MethodCall(m) => is(&m.receiver) && !is_quiet(e),
            _ => false,
        };
        visit::visit_expr(self, e);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).unwrap_or_default().into_iter().for_each(|e| self.visit_expr(e));
    }
}

/// The statements that put something into the container of a name.
struct Puts<'a> {
    name: String,
    found: Vec<(At, Vec<&'a Expr>)>,
}

impl<'a> Visit<'a> for Puts<'a> {
    fn visit_stmt(&mut self, s: &'a Stmt) {
        const PUT: [&str; 7] = ["push", "push_back", "push_front", "insert", "extend", "clear", "remove"];
        if let Stmt::Expr(Expr::MethodCall(m), Some(_)) = s
            && super::syntax::is_name(&m.receiver, &self.name)
            && PUT.iter().any(|p| m.method == p)
        {
            self.found.push((at(s), m.args.iter().collect()));
            return;
        }
        visit::visit_stmt(self, s);
    }
}

/// The places that look something up in what has the name.
struct Asked {
    name: String,
    found: Vec<At>,
}

impl<'a> Visit<'a> for Asked {
    fn visit_expr_method_call(&mut self, m: &'a syn::ExprMethodCall) {
        if m.method == "contains" && super::syntax::is_name(&m.receiver, &self.name) {
            self.found.push(at(&*m.receiver));
        }
        visit::visit_expr_method_call(self, m);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).unwrap_or_default().into_iter().for_each(|e| self.visit_expr(e));
    }
}

impl<'a> Visit<'a> for Look<'_> {
    fn visit_expr(&mut self, e: &'a Expr) {
        let new = match e {
            Expr::Binary(b) => {
                let new = self
                    .condition(e)
                    .or_else(|| self.worked_out(e))
                    .or_else(|| self.turned(b).or_else(|| self.begins(b)));
                if new.is_none() {
                    // `*sum - 1` for `(*sum) - 1`
                    for side in [&b.left, &b.right] {
                        match &**side {
                            Expr::Paren(p) if is_read(&p.expr) => {
                                self.found.push((at(p), self.at(&*p.expr).to_string()))
                            }
                            side => self.visit_expr(side),
                        }
                    }
                    return;
                }
                new
            }
            Expr::If(i) => match self.if_known(i).or_else(|| Some((at(i), self.other_choice(i)?))) {
                Some(found) => {
                    self.found.push(found);
                    return;
                }
                None => return self.choice(i),
            },
            Expr::Paren(p) if let Expr::If(i) = &*p.expr => self.or_other(i),
            Expr::MethodCall(m) => self.called(m),
            // `rows.clone()[n]`
            Expr::Index(i) if let Some(rows) = self.copied(&i.expr) => {
                Some(format!("{}[{}]", self.at(rows), self.at(&*i.index)))
            }
            Expr::Macro(m) => self.alone(&m.mac),
            Expr::Unary(u) => self.none(u),
            Expr::Call(c) if self.is_itself(c) => Some("true".to_string()),
            Expr::Cast(c) => self.cast(c),
            Expr::Match(m) => match self.arms(m) {
                Some(found) => {
                    self.found.extend(found);
                    return;
                }
                None => None,
            },
            _ => None,
        };
        if let Some(new) = new {
            self.found.push((at(e), new));
            return;
        }
        let before = self.found.len();
        visit::visit_expr(self, e);
        // `!(*it == 4)`: what comes in the place of a call can hold together less than the call did.
        let tight = match e {
            Expr::Unary(u) => &*u.expr,
            Expr::MethodCall(m) => &*m.receiver,
            Expr::Cast(c) => &*c.expr,
            _ => return,
        };
        let place = at(tight);
        let new = self.found[before..].iter_mut().find(|(at, _)| *at == place);
        if let Some((_, new)) = new
            && syn::parse_str::<Expr>(new).is_ok_and(|e| tightness(&e) < 3)
        {
            *new = format!("({new})");
        }
    }

    fn visit_block(&mut self, b: &'a Block) {
        for (n, s) in b.stmts.iter().enumerate() {
            let new = self
                .decided(b, n)
                .or_else(|| self.paired(b, n))
                .or_else(|| self.at_once(b, n))
                .or_else(|| self.owned(b, n))
                .or_else(|| self.unread(b, n));
            let new = new.or_else(|| self.in_its_place(b, n));
            let new = new
                .or_else(|| self.summed(b, n))
                .or_else(|| self.handed_on(b, n))
                .or_else(|| self.emptied(b, n))
                .or_else(|| self.constant(b, n));
            let new = new.or_else(|| {
                // A list that is made right before is left to the loop behind it.
                (n + 1 < b.stmts.len()).then(|| self.extended(b, n + 1)).flatten()
            });
            let new = new.or_else(|| if n == 0 { self.extended(b, 0) } else { None });
            let new = new.or_else(|| match s {
                Stmt::Expr(Expr::If(i), _) => Some(vec![(at(s), self.asserted(i)?)]),
                // `if known { look()?; }` for `!known || look()?;`
                Stmt::Expr(Expr::Binary(b), Some(_)) => {
                    let edits = Edits::new(self.text);
                    let cond = match b.op {
                        BinOp::And(_) => self.at(&*b.left).to_string(),
                        BinOp::Or(_) => super::maybe::opposite(&b.left, &edits)?.0,
                        _ => return None,
                    };
                    Some(vec![(at(s), format!("if {cond} {{\n{};\n}}", self.at(&*b.right)))])
                }
                // `let time = time;`
                Stmt::Local(l)
                    if matches!((&l.pat, &l.init), (Pat::Ident(p), Some(i)) if p.mutability.is_none()
                        && p.by_ref.is_none()
                        && matches!(&*i.expr, Expr::Path(of) if of.path.is_ident(&p.ident))) =>
                {
                    Some(vec![(at(s), String::new())])
                }
                // `rows[at];` ends the program where there is no such row.
                Stmt::Expr(Expr::Index(i), Some(_)) if !matches!(&*i.index, Expr::Lit(_)) => {
                    let lent = if matches!(&*i.index, Expr::Range(_)) { "&" } else { "" };
                    Some(vec![(at(s), format!("_ = {lent}{};", self.at(i)))])
                }
                // `rows[3];`
                Stmt::Expr(e @ (Expr::Index(_) | Expr::Field(_) | Expr::Path(_) | Expr::Lit(_)), Some(_))
                    if is_quiet(e) =>
                {
                    Some(vec![(at(s), String::new())])
                }
                // `assert!(true, "..");`
                Stmt::Macro(m)
                    if m.mac.path.is_ident("assert")
                        && arguments(&m.mac)
                            .is_some_and(|a| a.first().is_some_and(|c| truth(c) == Some(true))) =>
                {
                    Some(vec![(at(s), String::new())])
                }
                // `text.push_str("");`
                Stmt::Expr(Expr::MethodCall(m), Some(_))
                    if m.method == "push_str" && self.at(&m.args) == "\"\"" && is_quiet(&m.receiver) =>
                {
                    Some(vec![(at(s), String::new())])
                }
                _ => None,
            });
            if let Some(new) = new {
                self.found.extend(new);
                return;
            }
            self.visit_stmt(s);
        }
    }

    fn visit_arm(&mut self, a: &'a syn::Arm) {
        match self.arm(a) {
            Some(new) => {
                let comma = if a.comma.is_some() { "" } else { "," };
                self.found.push((at(&*a.body), format!("{new}{comma}")));
            }
            None => visit::visit_arm(self, a),
        }
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        if let Some(new) = self.spliced(m) {
            self.found.push((at(&m.tokens), new));
            return;
        }
        arguments(m).unwrap_or_default().into_iter().for_each(|e| self.visit_expr(e));
    }

    /// `for &x in all.values()`, for `for x in all.values().copied()`.
    fn visit_expr_for_loop(&mut self, l: &'a syn::ExprForLoop) {
        if let (Pat::Ident(p), Expr::MethodCall(m)) = (&*l.pat, &*l.expr)
            && p.mutability.is_none()
            && m.method == "copied"
        {
            self.found.push((at(p), format!("&{}", p.ident)));
            self.found.push((at(&l.expr), self.at(&*m.receiver).to_string()));
            self.visit_block(&l.body);
            return;
        }
        visit::visit_expr_for_loop(self, l);
    }

    fn visit_item(&mut self, _: &'a syn::Item) {}
}

#[cfg(test)]
mod tests {
    use super::plainly;

    /// The same for whole functions.
    fn whole_becomes(text: &str, new: &str) {
        assert_eq!(plainly(text).as_deref(), Some(new));
    }

    fn becomes(text: &str, new: &str) {
        let whole = |body: &str| format!("fn f(x: i32, y: i32, s: bool, k: &str, d: f64) {{\n{body}\n}}\n");
        assert_eq!(plainly(&whole(text)).as_deref(), Some(whole(new).as_str()));
    }

    fn stays(text: &str) {
        assert_eq!(
            plainly(&format!("fn f(x: i32, y: i32, s: bool, k: &str, d: f64) {{\n{text}\n}}\n")),
            None
        );
    }

    #[test]
    fn types_come_before_what_they_do() {
        let text = "use std::fmt;\n\nimpl A {}\n\n/// It.\nstruct A;\n\nstruct B;\n\nimpl B {}\n";
        let new = "use std::fmt;\n\n/// It.\nstruct A;\n\nimpl A {}\n\nstruct B;\n\nimpl B {}\n";
        assert_eq!(super::defined_first(text).as_deref(), Some(new));
        assert_eq!(super::defined_first(new), None);
    }

    #[test]
    fn a_comparison_for_a_call_stays_together() {
        becomes("!HashSet::from([4]).contains(&x)", "!(x == 4)");
        becomes("if !HashSet::from([4, 5]).contains(&x) { g(); }", "if !matches!(x, 4 | 5) { g(); }");
        becomes("HashSet::from([4]).contains(&x).then(g)", "(x == 4).then(g)");
    }

    #[test]
    fn what_a_function_ends_with() {
        let text = "fn f(n: &[i32]) -> Vec<i32> {\nlet all: Vec<_> = n.iter().copied().collect();\nall\n}\n\
                    fn g(n: &[i32]) -> Result<Vec<i32>, String> {\nlet all: Vec<_> = n.to_vec();\nOk(all)\n}\n\
                    fn h(n: &[i32]) -> usize {\nlet all: HashSet<_> = n.iter().collect();\nall.len()\n}\n";
        let new = plainly(text).unwrap();
        assert!(new.contains("{\nn.iter().copied().collect()\n}"), "{new}");
        assert!(new.contains("{\nOk(n.to_vec())\n}"), "{new}");
        assert!(new.contains("all.len()"), "{new}");
    }

    #[test]
    fn what_is_there_is_looked_up() {
        becomes("g(rows.get(k).cloned().unwrap());", "g(rows[k].clone());");
        becomes("g(a.sizes.get(&x).copied().unwrap() + 1);", "g(a.sizes[&x] + 1);");
        stays("g(rows.get(k).unwrap());");
    }

    #[test]
    fn what_a_text_begins_with_is_asked() {
        becomes("g(k.chars().nth(0).unwrap() == '\\'');", "g(k.starts_with('\\''));");
        becomes("g(k.as_bytes()[0] != b'x' && s);", "g(!k.starts_with('x') && s);");
        stays("g(k.as_bytes()[1] == b'x');");
        stays("g(all[0] == b'x');");
    }

    #[test]
    fn copies_that_are_only_asked() {
        becomes("g(rows.clone()[2] + rows[0].clone().len());", "g(rows[2] + rows[0].len());");
        stays("let more = rows.clone();\ng(rows.borrow().clone().len());");
    }

    #[test]
    fn what_is_made_here_belongs_here() {
        becomes(
            "let all = &rows.clone();\nif s {\ng(all, all.len());\n}\nh(*all, P { all });",
            "let all = rows.clone();\nif s {\ng(&all, all.len());\n}\nh(all, P { all: &all });",
        );
        stays("let all = &rows.clone();\nif all == k {\ng(all);\n}");
        stays("let all = &rows.of(k);\ng(all);");
    }

    #[test]
    fn what_is_done_only_if_something_holds() {
        becomes("!s || h(x)?;\ng(y);", "if s {\nh(x)?;\n}\ng(y);");
        becomes("let n = (*sum) - 1;\ng(n, (*sum).len());", "let n = *sum - 1;\ng(n, (*sum).len());");
    }

    #[test]
    fn what_is_decided_already() {
        becomes("if false {\ng(x);\n}\ng(y);", "g(y);");
        becomes("if !true && s {\ng(x);\n} else {\ng(y);\n}\ng(1);", "g(y);\ng(1);");
        becomes(
            "if x > 1 && h(x) && rows.is_empty() && false {\ng(x);\n}\ng(y);",
            "if x > 1 && h(x) && false {\ng(x);\n}\ng(y);",
        );
        becomes("if x > 1 && rows.is_empty() && false {\ng(x);\n}\ng(y);", "g(y);");
        becomes(
            "let far = if s {\ng(x);\nfalse\n} else {\nfalse\n};\nh(far, x);",
            "if s {\ng(x);\n}\nh(false, x);",
        );
        becomes("if s {\ng(x);\nif false {\ng(y);\n}\n}", "if s {\ng(x);\n}");
        stays("let far = if s {\ng(x);\nfalse\n} else {\ntrue\n};\nh(far, x);");
    }

    #[test]
    fn choices_that_belong_together() {
        becomes(
            "let a = if s { x } else { y };\nlet b = if s { y } else { 0 };\ng(a, b);",
            "let (a, b) = if s {\n(x, y)\n} else {\n(y, 0)\n};\ng(a, b);",
        );
        stays("let a = if s { x } else { y };\nlet b = if s { a } else { 0 };\ng(a, b);");
        stays("let a = if h(x) { x } else { y };\nlet b = if h(x) { y } else { 0 };\ng(a, b);");
    }

    #[test]
    fn a_text_within_a_text() {
        becomes("println!(\"{}\", format!(\"[{}]\", x + 1));", "println!(\"[{}]\", x + 1);");
        becomes(
            "write!(k, \"{x} {} {{{}}} {:?}\", y, format!(\"{y}-{:2}{}\", x + 1, d), k).unwrap();",
            "write!(k, \"{x} {y} {{{y}-{:2}{d}}} {k:?}\", x + 1).unwrap();",
        );
        stays("println!(\"{:9}\", format!(\"[{}]\", x + 1));");
        stays("println!(\"{0} {0}\", format!(\"[{}]\", x + 1));");
    }

    #[test]
    fn a_failure_is_put_in_place_of_another() {
        becomes(
            "g(k.parse().ok().ok_or_else(|| k.to_string())?);",
            "g(k.parse().map_err(|_| k.to_string())?);",
        );
        becomes("g(k.parse().ok().ok_or(\"no\")?);", "g(k.parse().map_err(|_| \"no\")?);");
        stays("g(k.find('x').ok_or(\"no\")?);");
    }

    #[test]
    fn numbers_are_added_as_they_are() {
        becomes("g(rows.values().copied().sum::<i32>());", "g(rows.values().sum::<i32>());");
    }

    #[test]
    fn a_name_for_what_the_next_statement_hands_on() {
        becomes("let next = g.take();\ng = next;\nh(x);", "g = g.take();\nh(x);");
        stays("let next = g.take();\ng = next;\nh(next);");
    }

    #[test]
    fn a_constant_is_equal_to_itself() {
        let text = "const N: i32 = 3;\nfn f(x: i32) {\nassert!(N == N, \"no\");\ng(N >= x);\n}\n";
        let new = "const N: i32 = 3;\nfn f(x: i32) {\ng(N >= x);\n}\n";
        assert_eq!(plainly(text).as_deref(), Some(new));
        becomes("g(ptr::eq(&o.rows, &o.rows), ptr::eq(k, m));", "g(true, ptr::eq(k, m));");
    }

    #[test]
    fn a_place_that_may_be_missing_is_asked_for() {
        becomes("rows[at];\ng();", "_ = rows[at];\ng();");
        becomes("rows[3];\ng();", "g();");
    }

    #[test]
    fn what_is_taken_leaves_nothing() {
        becomes(
            "let old = std::mem::take(&mut o.rows);\no.rows = Vec::new();\ng(old, o);",
            "let old = std::mem::take(&mut o.rows);\ng(old, o);",
        );
        becomes(
            "let old = o.next.take();\no.next = None;\ng(old, o);",
            "let old = o.next.take();\ng(old, o);",
        );
        stays("let old = std::mem::take(&mut o.rows);\no.cells = Vec::new();\ng(old, o);");
    }

    #[test]
    fn a_list_in_the_middle_of_a_chain() {
        becomes(
            "g(k.chars().take(2).collect::<Vec<_>>().into_iter().map(|c| h(c)).max());",
            "g(k.chars().take(2).map(|c| h(c)).max());",
        );
        stays("g(k.chars().map(|c| f(c)).collect::<Vec<_>>().into_iter().map(|c| h(c)).max());");
        becomes("for c in rows.values().copied() {\ng(c);\n}", "for &c in rows.values() {\ng(c);\n}");
        becomes(
            "for c in rows.get(k).map(Vec::as_slice).unwrap_or(&[]).to_vec() {\ng(c);\n}",
            "for c in rows.get(k).cloned().unwrap_or_default() {\ng(c);\n}",
        );
    }

    #[test]
    fn nothing_is_put_behind_a_text() {
        whole_becomes(
            "fn f(n: i32, s: &mut String) { if n > 1 { s.push('x'); } else { s.push_str(\"\"); } }",
            "fn f(n: i32, s: &mut String) { if n > 1 { s.push('x'); } }",
        );
    }

    #[test]
    fn a_list_that_is_only_counted() {
        whole_becomes(
            "fn f(s: &str) -> usize { s.split(',').map(String::from).collect::<Vec<_>>().len() }",
            "fn f(s: &str) -> usize { s.split(',').count() }",
        );
        stays("fn f(s: &str) -> usize { s.chars().collect::<HashSet<_>>().len() }");
    }

    #[test]
    fn what_is_there_or_another() {
        whole_becomes(
            "fn f(s: &str) -> &str { if let Some(rest) = s.strip_prefix('+') { rest } else { s } }",
            "fn f(s: &str) -> &str { s.strip_prefix('+').unwrap_or(s) }",
        );
    }

    #[test]
    fn a_value_alone_as_text() {
        becomes(
            "g(&format!(\"{}\", x + 1), format!(\"{}\", k.len()));",
            "g(&(x + 1).to_string(), k.len().to_string());",
        );
        stays("g(format!(\"{:3}\", x + 1), format!(\"{}!\", k.len()));");
    }

    #[test]
    fn what_must_hold_is_asserted() {
        becomes("if x <= 0 {\npanic!(\"no {x}\");\n}", "assert!(x > 0, \"no {x}\");");
        becomes(
            "if n.iter().any(|x| x != 2) {\npanic!(\"no\")\n}",
            "assert!(n.iter().all(|x| x == 2), \"no\");",
        );
        becomes("if !s {\npanic!(\"no\")\n}", "assert!(s, \"no\");");
        becomes("if x as u8 >= 3 {\npanic!(\"no\")\n}", "assert!((x as u8) < 3, \"no\");");
        becomes("if x < 0 || !s {\npanic!(\"no\");\n}", "assert!(x >= 0 && s, \"no\");");
        stays("if x < 0 && s {\npanic!(\"no\");\n}");
        stays("if d < 0.5 {\npanic!(\"no\");\n}");
    }

    #[test]
    fn a_condition_says_nothing_twice() {
        becomes("g(s || s);", "g(s);");
        becomes("g((!s || x > 1) && s);", "g(x > 1 && s);");
        becomes("g(x > 1 && (0 & 1 == 0 || y > 2));", "g(x > 1);");
        stays("g(h() || h());");
    }

    #[test]
    fn what_is_known_inside_is_compared_as_a_whole() {
        becomes("if let Some(n) = at && n == 0 && s {\ng(x);\n}", "if at == Some(0) && s {\ng(x);\n}");
        becomes(
            "if s && let Some(c) = next() && y > 1 && c == 'a' {\ng(x);\n}",
            "if s && next() == Some('a') && y > 1 {\ng(x);\n}",
        );
        stays("if let Some(n) = at && n == 0 {\ng(n);\n}");
        stays("if let Some(n) = at && n == 0 {\ng(format!(\"{n}!\"));\n}");
    }

    #[test]
    fn a_choice_of_two_numbers_is_the_least_or_the_most() {
        becomes("g(if x < 9 { x } else { 9 });", "g(x.min(9));");
        becomes("g(if x < 1 { 1 } else if x > 9 { 9 } else { x });", "g(if x < 1 { 1 } else { x.min(9) });");
        becomes("g(if 9 < x { x } else { 9 });", "g(x.max(9));");
        becomes("g(x.min(9).max(1));", "g(x.clamp(1, 9));");
        stays("g(if d < 9.0 { d } else { 9.0 });");
    }

    #[test]
    fn a_set_for_one_question_is_a_pattern() {
        becomes("g(FxHashSet::from_iter([\"a\", \"b\"]).contains(k));", "g(matches!(k, \"a\" | \"b\"));");
        becomes("g(FxHashSet::from_iter([1, 2]).contains(&x));", "g(matches!(x, 1 | 2));");
        becomes("g(FxHashSet::from_iter([\"a\"]).contains(k));", "g(k == \"a\");");
        becomes("let all = FxHashSet::from_iter([1, 2]);\ng(all.contains(&x));", "g(matches!(x, 1 | 2));");
    }

    #[test]
    fn what_a_choice_gives_is_given_at_once() {
        becomes("let mut n = 2;\nif s {\nn = 1;\n}\ng(n);", "let n = if s {\n1 } else { 2 };\ng(n);");
        becomes(
            "let mut n = 2;\nif s {\nn = 1;\n}\nn += 1;\ng(n);",
            "let mut n = if s {\n1 } else { 2 };\nn += 1;\ng(n);",
        );
        stays("let mut n = 2;\nif s {\nn = n + 1;\n}\ng(n);");
    }

    #[test]
    fn what_nobody_reads_is_not_there() {
        becomes("let mut all = Vec::new();\nall.push(x);\nall.push(h(x));\ng(x);", "h(x);\ng(x);");
        becomes("k[0];\ng(x);", "g(x);");
        stays("let mut all = Vec::new();\nall.push(x);\ng(&all);");
    }

    #[test]
    fn what_a_loop_only_collects_is_collected() {
        becomes(
            "let mut all = Vec::new();\nfor i in 0..x {\nall.push(i * 2);\n}\ng(&all);",
            "let all: Vec<_> = (0..x).map(|i| i * 2).collect();\ng(&all);",
        );
        becomes(
            "let mut all = FxHashMap::default();\nfor n in names {\nall.insert(n, 1);\n}\ng(&all);",
            "let all: FxHashMap<_, _> = names.into_iter().map(|n| (n, 1)).collect();\ng(&all);",
        );
        becomes("g();\nfor n in &names {\nall.push(n);\n}", "g();\nall.extend(names.iter());");
        becomes(
            "let mut all = Vec::new();\nall.push(1);\nfor &n in &names[2..] {\nall.push(n);\n}\ng(all);",
            "let mut all = Vec::new();\nall.push(1);\nall.extend_from_slice(&names[2..]);\ng(all);",
        );
        stays("for n in names {\nall.insert(n, 1);\n}");
        stays("for n in names {\nall.push(h(n)?);\n}");
        stays("for n in names {\nall.push(all.len());\n}");
    }

    #[test]
    fn a_number_is_worked_out_at_once() {
        becomes("let mut a: i32 = h(x);\na += y;\ng(a);", "let a: i32 = h(x) + y;\ng(a);");
        becomes(
            "let mut a: i32 = x - y;\na *= y + 1;\na = 3;",
            "let mut a: i32 = (x - y) * (y + 1);\na = 3;",
        );
        becomes("let mut a: f64 = d;\na += d + 1.0;\ng(a);", "let a: f64 = d + (d + 1.0);\ng(a);");
        stays("let mut a: i32 = h(x);\na += h(a);\ng(a);");
        stays("let mut a = k.to_string();\na += k;\ng(a);");
    }

    #[test]
    fn what_stands_for_nothing_is_said_behind_it() {
        becomes(
            "let a = x.checked_add(1);\nlet b = if let Some(a) = h2(x) { Some(a) } else { k.find(y) };",
            "let a = x.checked_add(1);\nlet b = h2(x).or_else(|| k.find(y));",
        );
        becomes("g(if let Some(a) = h2(x) { a } else { h(y) });", "g(h2(x).unwrap_or_else(|| h(y)));");
        stays("g(if let Some(a) = h2(x) { a } else { h(y)? });");
    }

    #[test]
    fn what_is_only_shown_is_a_text() {
        becomes("let a = format!(\"{}\", b[i] as char);", "let a = (b[i] as char).to_string();");
        becomes("let a = format!(\"{x}\");", "let a = x.to_string();");
        stays("let a = format!(\"{x:?}\");");
        becomes("let a = format!(\"{}{}\", x, y);", "let a = format!(\"{x}{y}\");");
        becomes("if !(a(x) || b(x)) { panic!(\"not {x}\"); }", "assert!(a(x) || b(x), \"not {x}\");");
    }

    #[test]
    fn nothing_is_left_of_a_statement() {
        let text = "fn f() {\n    g();\n\n    h(\"a\n\nb\");\n}\n\nfn g() {}\n";
        assert_eq!(
            super::without_gaps(text).unwrap(),
            "fn f() {\n    g();\nh(\"a\n\nb\");\n}\n\nfn g() {}\n"
        );
    }

    #[test]
    fn nothing_is_not_said_first() {
        becomes("if x == 3 {\n} else {\ng(y);\n}", "if x != 3 {\ng(y);\n}");
        becomes("if x == 3 && s {\n} else {\ng(y);\n}", "if !(x == 3 && s) {\ng(y);\n}");
    }

    #[test]
    fn a_constant_has_one_name() {
        becomes("let step = STEP;\ng(step + 1);\nh(\"{step}\");", "g(STEP + 1);\nh(\"{STEP}\");");
        stays("let step = STEP;\nlet n = Room { step };");
        stays("let mut step = STEP;\ng(step);");
    }

    #[test]
    fn an_arm_that_does_one_thing_has_no_block() {
        becomes(
            "match x {\n1 => {\nf(2, 0, s, k, d);\n}\n2 => {\nv.insert(3);\n}\n_ => {\ny += 2;\n}\n}",
            "match x {\n1 => f(2, 0, s, k, d),\n2 => {\nv.insert(3);\n}\n_ => y += 2,\n}",
        );
    }

    #[test]
    fn arms_that_do_the_same_are_one() {
        becomes(
            "match x {\n1 => g(),\n2 => h(),\n3 => g(),\n_ => i(),\n}",
            "match x {\n1 | 3 => g(),\n2 => h(),\n_ => i(),\n}",
        );
        becomes("match x {\n1 => g(),\n2 => h(),\n_ => h(),\n}", "match x {\n1 => g(),\n_ => h(),\n}");
        stays("match x {\n1 => g(),\nn if n > 3 => h(),\n5 => g(),\n_ => h(),\n}");
    }
}
