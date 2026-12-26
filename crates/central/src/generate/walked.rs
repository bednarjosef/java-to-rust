//! Loops that need their positions for nothing but the elements of one list go over the elements:
//! `for &x in &numbers { sum += x; }` for `for i in 0..n { sum += numbers[i]; }`, where the list is
//! known to be as long as the loop. The same for what else goes over positions, such as
//! `numbers.iter().any(|&x| x < 0)`.

use super::changed::is_plain;
use super::edits::{At, Edits, at};
use super::lengths::{End, Lengths, Names, Params, many, params, tokens};
use super::plainly::is_quiet;
use super::steady::Takes;
use super::syntax::{all_functions, arguments, bare, is_assignment, is_name, parsed, times_alone};
use super::typed::{Locals, Types, element};
use crate::visit::{self, Visit};
use hashbrown::HashSet;
use quote::ToTokens;
use syn::{Expr, Pat, Stmt, Type};

/// How deep loops are in one another that still go over elements.
const DEEP: usize = 4;

pub fn walked(text: &str) -> Option<String> {
    let mut now: Option<String> = None;
    for _ in 0..DEEP {
        let Some(new) = once(now.as_deref().unwrap_or(text)) else { break };
        now = Some(new);
    }
    let last = finished(now.as_deref().unwrap_or(text));
    last.or(now)
}

fn once(text: &str) -> Option<String> {
    let file = parsed(text)?;
    let types = Types::new(&file);
    let params: Params = params(&file);
    let takes = Takes::of(&file);
    let mut edits = Edits::new(text);
    let mut found = false;
    for (of, _, sig, block) in all_functions(&file) {
        let locals = Locals::new(&of, sig, block);
        let lengths = Lengths::new(&types, &locals, &params, sig, block);
        let mut look = Look {
            text,
            types: &types,
            locals: &locals,
            lengths: &lengths,
            names: Names::of(sig, block),
            takes: &takes,
            edits: &mut edits,
            around: Vec::new(),
            found: false,
        };
        look.visit_block(block);
        found |= look.found;
    }
    found.then(|| edits.rendered(&(0..text.len())))
}

/// Without what makes a copy as long as it is already: `row.resize(n, 0);`, where `row` is the copy of
/// a row that has `n` elements. And `row.push(x)` for `row.resize(n + 1, 0); row[n] = x;`.
pub fn sized(text: &str) -> Option<String> {
    struct Resized<'a, 't> {
        lengths: Lengths<'a>,
        edits: &'a mut Edits<'t>,
        found: bool,
    }
    impl<'a> Visit<'a> for Resized<'_, '_> {
        fn visit_block(&mut self, block: &'a syn::Block) {
            for (i, two) in block.stmts.windows(2).enumerate() {
                if let Stmt::Local(l) = &two[0]
                    && let Pat::Ident(name) = &l.pat
                    && let Some(init) = &l.init
                    && let Expr::MethodCall(copy) = &*init.expr
                    && (copy.method == "clone" || copy.method == "to_vec")
                    && let Stmt::Expr(Expr::MethodCall(resize), Some(_)) = &two[1]
                    && resize.method == "resize"
                    && is_name(&resize.receiver, &name.ident.to_string())
                {
                    let known = self.lengths.of(&copy.receiver, at(l).start);
                    let is = |e: &Expr| self.lengths.end(e).is_some_and(|end| known.contains(&end));
                    let pushed = || {
                        let Expr::Binary(more) = &resize.args[0] else { return None };
                        let one = matches!(more.op, syn::BinOp::Add(_))
                            && matches!(&*more.right, Expr::Lit(l) if matches!(&l.lit, syn::Lit::Int(n) if n.base10_digits() == "1"));
                        let Stmt::Expr(Expr::Assign(put), Some(_)) = block.stmts.get(i + 2)? else {
                            return None;
                        };
                        let Expr::Index(place) = &*put.left else { return None };
                        let whole = one
                            && is(&more.left)
                            && is(&place.index)
                            && is_name(&place.expr, &name.ident.to_string())
                            && times_alone(put.right.to_token_stream(), &name.ident) == 0;
                        whole.then_some(put)
                    };
                    if is(&resize.args[0]) {
                        self.edits.without(at(&two[1]));
                        self.found = true;
                    } else if let Some(put) = pushed() {
                        let value = &self.edits.all()[at(&*put.right)];
                        self.edits.instead(at(put), format!("{}.push({value})", name.ident));
                        self.edits.without(at(&two[1]));
                        self.found = true;
                    }
                }
            }
            visit::visit_block(self, block);
        }
    }
    if !text.contains(".resize(") {
        return None;
    }
    let file = parsed(text)?;
    let (types, params) = (Types::new(&file), params(&file));
    let mut edits = Edits::new(text);
    let mut found = false;
    for (of, _, sig, block) in all_functions(&file) {
        let locals = Locals::new(&of, sig, block);
        let lengths = Lengths::new(&types, &locals, &params, sig, block);
        let mut look = Resized { lengths, edits: &mut edits, found: false };
        look.visit_block(block);
        found |= look.found;
    }
    found.then(|| edits.rendered(&(0..text.len())))
}

/// Without the names for the lengths of lists that nothing asks for any more, and with lists that have
/// from the start what fills them right after.
fn finished(text: &str) -> Option<String> {
    let file = parsed(text)?;
    let mut last = Last { text, edits: Edits::new(text), found: false };
    all_functions(&file).for_each(|(_, _, _, block)| last.visit_block(block));
    last.found.then(|| last.edits.rendered(&(0..text.len())))
}

struct Last<'t> {
    text: &'t str,
    edits: Edits<'t>,
    found: bool,
}

impl Last<'_> {
    /// `let mut best = vec![i32::MIN; n];`, for a list of zeros that is then filled.
    fn made_with(&mut self, first: &Stmt, second: &Stmt) -> Option<()> {
        let Stmt::Local(l) = first else { return None };
        let Pat::Ident(name) = &l.pat else { return None };
        let (before, _) = many(&l.init.as_ref()?.expr)?;
        let Stmt::Expr(Expr::MethodCall(fill), _) = second else { return None };
        let value = fill.args.first()?;
        let whole = fill.method == "fill" && is_name(&fill.receiver, &name.ident.to_string());
        if !whole
            || !matches!(before, Expr::Lit(_))
            || !is_quiet(value)
            || times_alone(value.to_token_stream(), &name.ident) > 0
        {
            return None;
        }
        self.edits.instead(at(&before), self.text[at(value)].to_string());
        self.edits.without(at(second));
        self.found = true;
        Some(())
    }
}

impl<'a> Visit<'a> for Last<'_> {
    fn visit_block(&mut self, block: &'a syn::Block) {
        for s in &block.stmts {
            if let Stmt::Local(l) = s
                && let Pat::Ident(name) = &l.pat
                && let Some(init) = &l.init
                && matches!(&*init.expr, Expr::MethodCall(m) if m.method == "len" && matches!(&*m.receiver, Expr::Path(_)))
                && times_alone(block.to_token_stream(), &name.ident) == 1
            {
                self.edits.without(at(s));
                self.found = true;
            }
        }
        for two in block.stmts.windows(2) {
            self.made_with(&two[0], &two[1]);
        }
        visit::visit_block(self, block);
    }
}

/// `from..to`, where the loop starts at a number that is written out.
struct Round<'a> {
    from: usize,
    to: &'a Expr,
    inclusive: bool,
}

fn round(e: &Expr) -> Option<Round<'_>> {
    let Expr::Range(r) = bare(e) else { return None };
    let from = match bare(r.start.as_ref()?) {
        Expr::Lit(syn::ExprLit { lit: syn::Lit::Int(n), .. }) => n.base10_parse().ok()?,
        _ => return None,
    };
    Some(Round { from, to: r.end.as_ref()?, inclusive: matches!(r.limits, syn::RangeLimits::Closed(_)) })
}

/// The elements that a loop goes over instead of the positions.
struct Elements {
    list: String,
    places: Vec<(At, Place)>,
    written: bool,
    /// The position is asked for as well.
    numbered: bool,
    /// They are numbers and the like, which are as good as a loan.
    plain: bool,
    name: String,
    from: usize,
    /// Where the loop ends before the list does.
    to: Option<String>,
    /// The first ones are there in any case.
    cut: bool,
}

/// How the text uses an element.
#[derive(Clone, Copy, PartialEq)]
enum Place {
    Value,
    /// It looks through it: a field, a method or an index.
    Through,
    Lent,
}

struct Look<'a, 't> {
    text: &'t str,
    types: &'a Types,
    locals: &'a Locals<'a>,
    lengths: &'a Lengths<'a>,
    names: Names,
    takes: &'a Takes,
    edits: &'a mut Edits<'t>,
    /// The positions of the loops around: the first one, and where they end.
    around: Vec<(String, i64, Vec<End>)>,
    found: bool,
}

impl Look<'_, '_> {
    /// Whether the place of the list is one that is there, or that the loop asks for before it does
    /// anything else. `grid[r]` can be missing where the loop has no rounds, or has printed something.
    fn is_there(&self, list: &Expr, round: &Round, body: Body) -> bool {
        let Expr::Index(row) = list else { return true };
        let here = at(round.to).start;
        let inner = self.is_there(&row.expr, round, body);
        let ends = self.lengths.of(&row.expr, here);
        let below = |end: &End| ends.iter().any(|l| l.base == end.base && l.more >= end.more);
        let known = match self.lengths.end(&row.index) {
            Some(End { base, more }) if base.is_empty() => below(&End { base, more: more + 1 }),
            _ => self.position(&row.index).is_some_and(|(from, ends)| from >= 0 && ends.iter().any(below)),
        };
        let asked = self.lengths.asked(list, here) || tokens(round.to).contains(&tokens(list));
        let rounds = self.lengths.end(round.to).filter(|e| e.base.is_empty());
        let runs = rounds.is_some_and(|e| {
            i64::try_from(round.from).is_ok_and(|from| from < e.more + i64::from(round.inclusive))
        });
        inner && known || asked || runs && body.begins_with(&tokens(list))
    }

    /// The least and the ends of what a position of a loop around can be, `i` or `i - 1`.
    fn position(&self, e: &Expr) -> Option<(i64, Vec<End>)> {
        match bare(e) {
            Expr::Path(p) => {
                let name = p.path.get_ident()?.to_string();
                let (_, from, ends) = self.around.iter().rev().find(|a| a.0 == name)?;
                self.names.stay(&name).then(|| (*from, ends.clone()))
            }
            Expr::Binary(b) => {
                let n = self.lengths.end(&b.right).filter(|n| n.base.is_empty())?.more;
                let n = match b.op {
                    syn::BinOp::Add(_) => n,
                    syn::BinOp::Sub(_) => -n,
                    _ => return None,
                };
                let (from, ends) = self.position(&b.left)?;
                Some((from + n, ends.into_iter().map(|e| End { more: e.more + n, ..e }).collect()))
            }
            _ => None,
        }
    }

    /// What the pattern of a loop or a closure says of positions.
    fn enter(&mut self, pat: &Pat, over: &Expr) {
        let mut pat = pat;
        if let Pat::Reference(r) = pat {
            pat = &r.pat;
        }
        let (name, from, ends) = match (pat, round(over), over) {
            (Pat::Ident(i), Some(round), _) => {
                let more = i64::from(round.inclusive);
                let end = self.lengths.end(round.to).map(|e| End { more: e.more + more, ..e });
                (i, i64::try_from(round.from).unwrap_or(0), end.into_iter().collect())
            }
            (Pat::Tuple(t), _, Expr::MethodCall(m)) if m.method == "enumerate" => {
                let Some(Pat::Ident(i)) = t.elems.first() else { return };
                let Expr::MethodCall(m) = &*m.receiver else { return };
                if !(m.method == "iter" || m.method == "iter_mut") {
                    return;
                }
                (i, 0, self.lengths.of(&m.receiver, at(over).start))
            }
            _ => return,
        };
        self.around.push((name.ident.to_string(), from, ends));
    }

    /// What the loop with the position `i` goes over, if that is all that it needs.
    fn elements<'e>(&mut self, i: &'e syn::Ident, round: &Round, body: Body<'e>) -> Option<Elements> {
        let mut lists = Lists { at: i, found: Vec::new(), other: false, cast: false };
        body.show(&mut lists);
        let [list] = lists.found[..] else { return None };
        if lists.other || self.names.has(&i.to_string()) && !self.names.stay(&i.to_string()) {
            return None;
        }
        let root = self.root(list)?;
        if !self.is_there(list, round, body) {
            return None;
        }
        // Another loop inside can have such a position, too.
        let mut bound = Bound(HashSet::new());
        body.show(&mut bound);
        let mut parts = HashSet::new();
        super::syntax::names_in(list.to_token_stream(), &mut parts);
        if bound.0.contains(&i.to_string()) || parts.iter().any(|p| bound.0.contains(p)) {
            return None;
        }
        let end = self.lengths.end(round.to)?;
        let end = End { more: end.more + i64::from(round.inclusive), ..end };
        let lengths = self.lengths.of(list, at(round.to).start);
        let more = lengths.iter().filter(|l| l.base == end.base).map(|l| l.more - end.more).max()?;
        if more < 0 {
            return None;
        }
        let mut uses = Uses {
            list: tokens(list),
            root: &root,
            at: i,
            takes: self.takes,
            places: Vec::new(),
            written: false,
            fine: true,
        };
        body.show(&mut uses);
        let Uses { places, written, fine, .. } = uses;
        let positions = body.times(i);
        let numbered = positions > places.len();
        if places.is_empty() || written && !fine || lists.cast && numbered {
            return None;
        }
        let part = self.types.of(list, self.locals).and_then(|t| element(&t));
        let plain = part.as_ref().is_some_and(is_plain);
        if part.is_none() && places.iter().any(|p| p.1 == Place::Value) {
            return None;
        }
        let name = self.name(list, part.as_ref(), plain, body)?;
        let to = (more > 0).then(|| self.text[at(round.to)].to_string());
        Some(Elements {
            list: self.text[at(list)].to_string(),
            places,
            written,
            numbered,
            plain: plain && !written,
            name,
            from: round.from,
            to: to.map(|to| if round.inclusive { format!("={to}") } else { to }),
            cut: i64::try_from(round.from).is_ok_and(|from| from <= end.more),
        })
    }

    /// The name that the place of a list starts with, if it is one all through the loop.
    fn root(&self, list: &Expr) -> Option<String> {
        match list {
            Expr::Path(p) => Some(p.path.get_ident()?.to_string()),
            Expr::Field(f) => self.root(&f.base),
            Expr::Index(i) => self.lengths.stays(&i.index).then(|| self.root(&i.expr)).flatten(),
            _ => None,
        }
    }

    /// What to call an element of the list.
    fn name(&self, list: &Expr, part: Option<&Type>, plain: bool, body: Body) -> Option<String> {
        let last = match list {
            Expr::Path(p) => p.path.get_ident()?.to_string(),
            Expr::Field(f) => tokens(&f.member),
            _ => String::new(),
        };
        let one = crate::unions::one_of(&last).filter(|one| !one.contains('_'));
        let kind = part.map(tokens).unwrap_or_default();
        let usual = match kind.as_str() {
            "char" => "c",
            "bool" => "flag",
            _ if plain => "x",
            _ if matches!(part, Some(Type::Array(_) | Type::Slice(_))) || kind.starts_with("Vec") => "row",
            _ => "item",
        };
        let all = [one.as_deref().unwrap_or(usual), usual, "item", "it"];
        let free = |n: &&str| body.times(&syn::Ident::new(n, proc_macro2::Span::call_site())) == 0;
        Some(all.into_iter().find(free)?.to_string())
    }

    fn put(&mut self, elements: &Elements, deref: &str) {
        let name = &elements.name;
        for (part, place) in &elements.places {
            let new = match place {
                Place::Value if !elements.plain => format!("*{deref}{name}"),
                Place::Lent if elements.plain => format!("&{name}"),
                _ => name.clone(),
            };
            self.edits.put(part.clone(), new);
        }
        self.found = true;
    }

    /// The elements without their positions, as a list that has no others.
    fn cut(&self, e: &Elements) -> String {
        let from = if e.from == 0 { String::new() } else { e.from.to_string() };
        match (&e.to, e.from) {
            (None, 0) => e.list.clone(),
            (to, _) => format!("{}[{from}..{}]", e.list, to.as_deref().unwrap_or_default()),
        }
    }

    fn for_loop(&mut self, l: &syn::ExprForLoop) -> Option<()> {
        let Pat::Ident(i) = &*l.pat else { return None };
        let round = round(&l.expr)?;
        let e = self.elements(&i.ident, &round, Body::Block(&l.body))?;
        if let [Stmt::Expr(Expr::Assign(a), _)] = &l.body.stmts[..]
            && let [(place, Place::Value)] = &e.places[..]
            && *place == at(&*a.left)
            && !e.numbered
            && e.cut
            && is_quiet(&a.right)
        {
            self.edits.put(at(l), format!("{}.fill({});", self.cut(&e), &self.text[at(&*a.right)]));
            self.found = true;
            return Some(());
        }
        self.put(&e, "");
        let how = if e.written { "iter_mut" } else { "iter" };
        let shown = if e.plain { format!("&{}", e.name) } else { e.name.clone() };
        let (pat, over) = if e.numbered || !e.cut {
            let to = e.to.as_ref().map_or(String::new(), |to| match to.strip_prefix('=') {
                Some(to) => format!(".take({to} + 1)"),
                None => format!(".take({to})"),
            });
            let from = if e.from > 0 { format!(".skip({})", e.from) } else { String::new() };
            let (pat, numbers) =
                if e.numbered { (format!("({}, {shown})", i.ident), ".enumerate()") } else { (shown, "") };
            (pat, format!("{}.{how}(){numbers}{to}{from}", e.list))
        } else {
            (shown, format!("{}.{how}()", self.cut(&e)))
        };
        self.edits.put(at(&*l.pat), pat);
        self.edits.put(at(&*l.expr), over);
        Some(())
    }

    /// `numbers.iter().any(|&x| x < 0)`, for `(0..n).any(|i| numbers[i] < 0)`. `then`: the method that
    /// is called on what this gives.
    fn closure(&mut self, m: &syn::ExprMethodCall, then: Option<&syn::Ident>) -> Option<()> {
        let round = round(&m.receiver)?;
        let Some(Expr::Closure(c)) = m.args.first() else { return None };
        let [pat] = c.inputs.iter().collect::<Vec<_>>()[..] else { return None };
        let method = m.method.to_string();
        let (pat, how) = match (method.as_str(), pat) {
            ("any" | "all" | "map" | "for_each" | "flat_map" | "filter_map", pat) => (pat, method.as_str()),
            // Where the first one is that is so.
            ("find", Pat::Reference(r)) if round.from == 0 => (&*r.pat, "position"),
            ("filter", Pat::Reference(r)) if then.is_some_and(|t| t == "count") => (&*r.pat, "filter"),
            _ => return None,
        };
        let Pat::Ident(i) = pat else { return None };
        let e = self.elements(&i.ident, &round, Body::Value(&c.body))?;
        if e.numbered || e.written || !e.cut {
            return None;
        }
        let list = self.cut(&e);
        // `sums[..n].iter().sum()`
        let only = matches!(&e.places[..], [(part, Place::Value)] if *part == at(&*c.body));
        if how == "map" && only && e.plain {
            let summed = then.is_some_and(|t| t == "sum" || t == "product");
            let copied = if summed { "" } else { ".copied()" };
            self.edits.put(at(m), format!("{list}.iter(){copied}"));
            self.found = true;
            return Some(());
        }
        self.put(&e, if how == "filter" { "*" } else { "" });
        let loans = if how == "filter" { "&&" } else { "&" };
        let shown = if e.plain { format!("{loans}{}", e.name) } else { e.name.clone() };
        self.edits.put(at(&*m.receiver), format!("{list}.iter()"));
        self.edits.put(at(&m.method), how);
        self.edits.put(at(c.inputs.first()?), shown);
        Some(())
    }
}

impl<'a> Visit<'a> for Look<'_, '_> {
    fn visit_expr_for_loop(&mut self, l: &'a syn::ExprForLoop) {
        if self.for_loop(l).is_none() {
            let around = self.around.len();
            self.enter(&l.pat, &l.expr);
            visit::visit_expr_for_loop(self, l);
            self.around.truncate(around);
        }
    }

    fn visit_expr_method_call(&mut self, m: &'a syn::ExprMethodCall) {
        if let Expr::MethodCall(first) = &*m.receiver
            && self.closure(first, Some(&m.method)).is_some()
        {
            m.args.iter().for_each(|a| self.visit_expr(a));
        } else if self.closure(m, None).is_none() {
            let around = self.around.len();
            if let Some(Expr::Closure(c)) = m.args.first()
                && let Some(pat) = c.inputs.first()
            {
                self.enter(pat, &m.receiver);
            }
            visit::visit_expr_method_call(self, m);
            self.around.truncate(around);
        }
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).into_iter().flatten().for_each(|e| self.visit_expr(e));
    }

    fn visit_item(&mut self, _: &'a syn::Item) {}
}

/// What a loop or a closure does for each position.
#[derive(Clone, Copy)]
enum Body<'a> {
    Block(&'a syn::Block),
    Value(&'a Expr),
}

impl<'a> Body<'a> {
    /// Whether the first thing that it does asks for the place.
    fn begins_with(self, place: &str) -> bool {
        match self {
            Body::Block(b) => b.stmts.first().is_some_and(|s| tokens(s).contains(place)),
            Body::Value(e) => tokens(e).contains(place),
        }
    }

    fn show(self, to: &mut impl Visit<'a>) {
        match self {
            Body::Block(b) => to.visit_block(b),
            Body::Value(e) => to.visit_expr(e),
        }
    }

    fn times(self, name: &syn::Ident) -> usize {
        times_alone(
            match self {
                Body::Block(b) => b.to_token_stream(),
                Body::Value(e) => e.to_token_stream(),
            },
            name,
        )
    }
}

/// The names that something gets.
struct Bound(HashSet<String>);

impl<'a> Visit<'a> for Bound {
    fn visit_pat_ident(&mut self, p: &'a syn::PatIdent) {
        self.0.insert(p.ident.to_string());
        visit::visit_pat_ident(self, p);
    }
}

/// `i` or `i as usize`, and whether it is the second.
fn position(e: &Expr, i: &syn::Ident) -> Option<bool> {
    match bare(e) {
        Expr::Cast(c) => is_name(bare(&c.expr), &i.to_string()).then_some(true),
        e => is_name(e, &i.to_string()).then_some(false),
    }
}

/// The lists that are asked for the element at the position.
struct Lists<'a> {
    at: &'a syn::Ident,
    found: Vec<&'a Expr>,
    /// One is asked for the element next to it, or the like.
    other: bool,
    cast: bool,
}

impl<'a> Visit<'a> for Lists<'a> {
    fn visit_expr_index(&mut self, i: &'a syn::ExprIndex) {
        match position(&i.index, self.at) {
            Some(cast) => {
                self.cast |= cast;
                let code = tokens(&*i.expr);
                if self.found.iter().all(|l| tokens(*l) != code) {
                    self.found.push(&i.expr);
                }
            }
            None => self.other |= times_alone(i.index.to_token_stream(), self.at) > 0,
        }
        visit::visit_expr_index(self, i);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        match arguments(m) {
            Some(all) => all.into_iter().for_each(|e| self.visit_expr(e)),
            None => self.other = true,
        }
    }
}

/// How the body uses the list.
struct Uses<'a> {
    list: String,
    root: &'a str,
    at: &'a syn::Ident,
    takes: &'a Takes,
    places: Vec<(At, Place)>,
    written: bool,
    /// Whether it uses the list for its elements only.
    fine: bool,
}

impl Uses<'_> {
    fn is_element(&self, e: &Expr) -> bool {
        matches!(e, Expr::Index(i) if tokens(&*i.expr) == self.list && position(&i.index, self.at).is_some())
    }

    /// Whether the place is an element, or in one.
    fn reaches(&self, e: &Expr) -> bool {
        self.is_element(e)
            || match e {
                Expr::Field(f) => self.reaches(&f.base),
                Expr::Index(i) => self.reaches(&i.expr),
                _ => false,
            }
    }

    fn through(&mut self, e: &Expr) {
        match self.is_element(e) {
            true => self.places.push((at(e), Place::Through)),
            false => self.visit_expr(e),
        }
    }
}

impl<'a> Visit<'a> for Uses<'_> {
    fn visit_expr(&mut self, e: &'a Expr) {
        if self.is_element(e) {
            self.places.push((at(e), Place::Value));
            return;
        }
        match e {
            Expr::Assign(a) => self.written |= self.reaches(&a.left),
            Expr::Binary(b) if is_assignment(&b.op) => self.written |= self.reaches(&b.left),
            Expr::MethodCall(m) if self.takes.receiver(&m.method.to_string()) => {
                self.written |= self.reaches(&m.receiver);
            }
            Expr::Reference(r) if r.mutability.is_some() => self.written |= self.reaches(&r.expr),
            _ => {}
        }
        match e {
            Expr::Reference(r) if self.is_element(&r.expr) => self.places.push((at(e), Place::Lent)),
            Expr::MethodCall(m) => {
                self.through(&m.receiver);
                m.args.iter().for_each(|a| self.visit_expr(a));
            }
            Expr::Field(f) => {
                // Another field of the object that has the list.
                if !is_name(&f.base, self.root) {
                    self.through(&f.base);
                } else if tokens(e) == self.list {
                    self.fine = false;
                }
            }
            Expr::Index(i) => {
                self.through(&i.expr);
                self.visit_expr(&i.index);
            }
            Expr::Path(p) if p.path.is_ident(self.root) => self.fine = false,
            _ => visit::visit_expr(self, e),
        }
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).into_iter().flatten().for_each(|e| self.visit_expr(e));
    }

    fn visit_item(&mut self, _: &'a syn::Item) {
        self.fine = false;
    }
}

#[cfg(test)]
mod tests {
    use super::walked;

    fn becomes(before: &str, after: &str) {
        let wrap = |body: &str| {
            format!(
                "fn f(rows: &[Vec<i32>], n: usize) -> bool {{\nlet mut a = vec![0; n];\nlet b = vec![0; n + 1];\n{body}\n}}\n"
            )
        };
        assert_eq!(walked(&wrap(before)).unwrap_or(wrap(before)), wrap(after));
    }

    #[test]
    fn elements_of_a_list_that_is_as_long() {
        becomes("for i in 0..n {\ng(a[i], a[i] + 1);\n}", "for &x in a.iter() {\ng(x, x + 1);\n}");
        becomes("for i in 0..n {\na[i] += i;\n}", "for (i, x) in a.iter_mut().enumerate() {\n*x += i;\n}");
        becomes("for i in 0..n {\ng(b[i]);\n}", "for &x in b[..n].iter() {\ng(x);\n}");
        becomes("for i in 1..=n {\ng(b[i]);\n}", "for &x in b[1..].iter() {\ng(x);\n}");
        becomes("for i in 1..n {\ng(a[i]);\n}", "for &x in a.iter().skip(1) {\ng(x);\n}");
        becomes("for i in 0..n {\nb[i] = -1;\n}", "b[..n].fill(-1);");
        becomes(
            "let mut c = vec![0; n];\nfor i in 0..n {\nc[i] = -1;\n}\ng(c)",
            "let mut c = vec![-1; n];\ng(c)",
        );
        becomes("(0..n).any(|i| a[i] < 2)", "a.iter().any(|&x| x < 2)");
        becomes("(0..n).filter(|&i| a[i] < 2).count() > 3", "a.iter().filter(|&&x| x < 2).count() > 3");
    }

    #[test]
    fn rows_of_a_list() {
        becomes(
            "let m = rows.len();\nfor i in 0..m {\nif rows[i].len() != m {\nreturn false;\n}\nfor j in 0..m {\ng(rows[i][j]);\n}\n}",
            "let m = rows.len();\nfor row in rows.iter() {\nif row.len() != m {\nreturn false;\n}\nfor &x in row.iter() {\ng(x);\n}\n}",
        );
    }

    #[test]
    fn rows_that_can_be_missing() {
        let wrap = |body: &str| format!("fn f(a: &[[i32; 3]], r: usize) {{\n{body}\n}}\n");
        let becomes = |before: &str, after: &str| {
            assert_eq!(walked(&wrap(before)).unwrap_or(wrap(before)), wrap(after));
        };
        becomes("for i in 0..3 {\ng(a[r][i]);\n}", "for &x in a[r].iter() {\ng(x);\n}");
        let later = "for i in 0..3 {\nh();\ng(a[r][i]);\n}";
        becomes(later, later);
        let all = "for r in 0..a.len() {\ng(r, a);\nfor i in 0..3 {\nh();\ng(a[r][i]);\n}\n}";
        let rows =
            "for (r, row) in a.iter().enumerate() {\ng(r, a);\nfor &x in row.iter() {\nh();\ng(x);\n}\n}";
        becomes(all, rows);
        let after = all.replace("0..a.len()", "0..=a.len()");
        becomes(&after, &after);
    }

    #[test]
    fn copies_as_long_as_they_should_be() {
        let wrap = |body: &str| {
            format!(
                "fn f(rows: &[Vec<i32>]) {{\nlet n = rows.len();\nfor row in rows {{\nif row.len() != n {{\nreturn;\n}}\n}}\nlet mut copy = rows[0].clone();\n{body}g(copy);\n}}\n"
            )
        };
        assert_eq!(super::sized(&wrap("copy.resize(n, 0);\n")), Some(wrap("")));
        assert_eq!(super::sized(&wrap("copy.resize(n + 1, 0);\n")), None);
        let one = wrap("copy.resize(n + 1, 0);\ncopy[n] = 7;\n");
        assert_eq!(super::sized(&one), Some(wrap("copy.push(7);\n")));
        assert_eq!(super::sized(&one.replace("copy[n]", "copy[0]")), None);
    }

    #[test]
    fn positions_that_are_needed() {
        let stays = |body: &str| becomes(body, body);
        stays("for i in 0..n {\ng(a[i], b[i]);\n}");
        stays("for i in 0..n {\ng(a[i], a[i + 1]);\n}");
        stays("for i in 0..=n {\ng(a[i]);\n}");
        stays("for i in 0..n {\na[i] = a[0];\n}");
        stays("a.push(1);\nfor i in 0..n {\ng(a[i]);\n}");
        stays("let k = h();\nfor i in 0..k {\ng(a[i]);\n}");
    }
}
