//! A list, a set, a map or a text that a loop fills right after it was made is what the loop goes
//! over, collected: `let names: Vec<_> = people.iter().map(|p| p.name).collect();` for
//! `let mut names = Vec::new(); for p in &people { names.push(p.name); }`.

use super::edits::{Edits, at};
use super::syntax::{all_functions, arguments, bare, is_name, parsed, times, type_name};
use super::typed::{Locals, Types};
use crate::visit::{self, Visit};
use quote::ToTokens;
use syn::{Block, Expr, Pat, Stmt, Type};

/// How deep such loops are within one another.
const ROUNDS: usize = 3;

pub fn gathered(text: &str) -> Option<String> {
    let mut now = None;
    for _ in 0..ROUNDS {
        let Some(next) = once(now.as_deref().unwrap_or(text)) else { break };
        now = Some(next);
    }
    now
}

fn once(text: &str) -> Option<String> {
    let file = parsed(text)?;
    let types = Types::new(&file);
    let ordered = file
        .items
        .iter()
        .any(|i| matches!(i, syn::Item::Impl(i) if i.trait_.as_ref().is_some_and(|t| t.1.is_ident("Ord"))));
    let mut edits = Edits::new(text);
    let mut found = false;
    for (of, _, sig, block) in all_functions(&file) {
        let locals = Locals::new(&of, sig, block);
        let gives = given(&sig.output);
        let mut look = Look {
            text,
            types: &types,
            locals: &locals,
            ordered,
            gives,
            edits: &mut edits,
            found: &mut found,
        };
        look.visit_block(block);
    }
    found.then(|| edits.rendered(&(0..text.len())))
}

struct Look<'a, 't> {
    text: &'t str,
    types: &'a Types,
    locals: &'a Locals<'a>,
    /// Whether the program says how some of its objects are ordered. Two that are the same by that
    /// can be told apart, and a tree that is collected keeps another one of them.
    ordered: bool,
    /// What the function gives, if it says so.
    gives: Option<&'a Type>,
    edits: &'a mut Edits<'t>,
    found: &'a mut bool,
}

/// What is made with nothing in it.
struct New<'a> {
    name: &'a syn::PatIdent,
    /// The type that the program says.
    said: Option<&'a Type>,
    /// `Vec`, `String`, ..
    of: String,
    /// How much it has room for.
    room: Option<&'a Expr>,
    /// `vec![0; n]`: how many there are, each of which the loop gives its value.
    zeros: Option<Expr>,
}

/// What a round of the loop adds: some names, and what is made with them.
struct Adds<'a> {
    names: &'a [Stmt],
    value: &'a Expr,
    /// The value of a key.
    also: Option<&'a Expr>,
}

/// Whether the block ends with what was filled.
#[derive(Clone, Copy, PartialEq)]
enum Last {
    No,
    Bare,
    /// `Ok(all)`
    Wrapped,
}

impl Last {
    fn of(e: &Expr, name: &str) -> Last {
        match e {
            Expr::Call(c) if is_name(&c.func, "Ok") || is_name(&c.func, "Some") => {
                let whole = c.args.len() == 1 && is_name(&c.args[0], name);
                if whole { Last::Wrapped } else { Last::No }
            }
            e if is_name(e, name) => Last::Bare,
            _ => Last::No,
        }
    }
}

fn made(s: &Stmt) -> Option<New<'_>> {
    let Stmt::Local(l) = s else { return None };
    let init = l.init.as_ref().filter(|i| i.diverge.is_none())?;
    let (pat, said) = match &l.pat {
        Pat::Type(t) => (&*t.pat, Some(&*t.ty)),
        pat => (pat, None),
    };
    let Pat::Ident(name) = pat else { return None };
    if name.subpat.is_some() {
        return None;
    }
    if let Expr::Macro(m) = &*init.expr {
        let [zero, n] = arguments(&m.mac).filter(|_| m.mac.path.is_ident("vec"))?[..] else { return None };
        // `vec![a, b]` is no such list.
        let is =
            m.mac.tokens.clone().into_iter().any(|t| t.to_string() == ";") && matches!(zero, Expr::Lit(_));
        return is.then(|| New { name, said, of: "Vec".into(), room: None, zeros: Some(n.clone()) });
    }
    let Expr::Call(c) = &*init.expr else { return None };
    let Expr::Path(p) = &*c.func else { return None };
    let [of, how] = &p.path.segments.iter().collect::<Vec<_>>()[..] else { return None };
    let room = c.args.first().filter(|_| how.ident == "with_capacity" && c.args.len() == 1);
    let empty = c.args.is_empty() && (how.ident == "new" || how.ident == "default");
    let known = [
        "Vec",
        "VecDeque",
        "String",
        "BTreeMap",
        "BTreeSet",
        "FxHashMap",
        "FxHashSet",
        "HashMap",
        "HashSet",
        "IndexMap",
        "IndexSet",
    ];
    let is = (empty || room.is_some_and(calm)) && known.iter().any(|k| of.ident == k);
    is.then(|| New { name, said, of: of.ident.to_string(), room, zeros: None })
}

/// Whether room for so many is no trouble, whatever the numbers are.
fn is_plain(room: &Expr) -> bool {
    matches!(room, Expr::Lit(_) | Expr::Path(_) | Expr::MethodCall(_) | Expr::Field(_))
}

/// Whether it is the same value each time, which is made at once.
fn is_still(e: &Expr) -> bool {
    match e {
        Expr::Lit(_) => true,
        Expr::Path(p) => {
            p.path.segments.last().is_some_and(|s| s.ident.to_string().starts_with(char::is_uppercase))
        }
        Expr::Call(c) => c.args.is_empty() && super::shorter::is_empty(e),
        Expr::Macro(m) => {
            m.mac.path.is_ident("vec")
                && arguments(&m.mac).is_some_and(|all| match all[..] {
                    [one, n] => is_still(one) && calm(n),
                    _ => false,
                })
        }
        _ => false,
    }
}

impl Look<'_, '_> {
    fn at(&self, e: &(impl syn::spanned::Spanned + 'static)) -> &str {
        &self.text[at(e)]
    }

    /// The loop at `next` as what `new` starts with, for a list that nothing knows before it.
    fn filled(&self, new: &New, next: &Stmt, last: Last) -> Option<String> {
        let Stmt::Expr(Expr::ForLoop(l), _) = next else { return None };
        let (put, names) = l.body.stmts.split_last()?;
        let own = &new.name.ident;
        let mentions = |t: proc_macro2::TokenStream| times(t, own) > 0;
        let named = names.len() < 4
            && names.iter().all(|s| {
                matches!(s, Stmt::Local(l) if l.init.as_ref().is_some_and(|i| i.diverge.is_none() && calm(&i.expr)))
                    && !mentions(s.to_token_stream())
            });
        if l.label.is_some() || !named || mentions(l.pat.to_token_stream()) || !simple(&l.pat) {
            return None;
        }
        if let Some(n) = &new.zeros {
            return self.numbered(new, n, l, (names, put), last);
        }
        let Stmt::Expr(Expr::MethodCall(put), Some(_)) = put else { return None };
        if !is_name(&put.receiver, &own.to_string())
            || mentions(l.expr.to_token_stream())
            || mentions(put.args.to_token_stream())
        {
            return None;
        }
        let args: Vec<&Expr> = put.args.iter().collect();
        let tree = new.of.starts_with("BTree") && self.ordered;
        let adds = match (new.of.as_str(), put.method.to_string().as_str(), &args[..]) {
            ("Vec", "push", [x]) | ("VecDeque", "push_back", [x]) => Adds { names, value: x, also: None },
            ("String", "push" | "push_str", [x]) if names.is_empty() => return self.text_of(new, l, x, last),
            (of, "insert", [x]) if of.ends_with("Set") && !tree => Adds { names, value: x, also: None },
            (of, "insert", [k, v]) if of.ends_with("Map") && !tree => Adds { names, value: k, also: Some(v) },
            _ => return None,
        };
        // `let row = f(); all.push(row);`
        let adds = match (adds.names, adds.also) {
            ([Stmt::Local(row)], None) if matches!(&row.pat, Pat::Ident(n) if is_name(adds.value, &n.ident.to_string())) => {
                Adds { names: &[], value: &row.init.as_ref()?.expr, also: None }
            }
            _ => adds,
        };
        if let Expr::Range(r) = bare(&l.expr)
            && let (Some(from), Some(to)) = (&r.start, &r.end)
            && let Some(more) = match (self.at(&**from), &r.limits) {
                ("0", syn::RangeLimits::HalfOpen(_)) | ("1", syn::RangeLimits::Closed(_)) => Some(""),
                ("0", syn::RangeLimits::Closed(_)) => Some(" + 1"),
                _ => None,
            }
            && new.of == "Vec"
            && matches!(&*l.pat, Pat::Wild(_) | Pat::Ident(_))
            && adds.names.is_empty()
            && is_still(adds.value)
            && let Some((n, more)) =
                new.room.map(|n| (n, "")).or(Some((&**to, more)).filter(|(to, _)| self.is_count(to)))
        {
            let value = format!("vec![{}; {}{more}]", self.at(adds.value), self.at(n));
            return Some(self.starts(new, &value, "", last));
        }
        if !new.room.is_none_or(is_plain) {
            return None;
        }
        self.collected(new, self.walked(l)?, &l.pat, adds, (last, &l.expr))
    }

    /// `for (i, x) in xs.iter().enumerate() { all[i] = f(x); }`, for a list with one of them for each.
    fn numbered(
        &self,
        new: &New,
        n: &Expr,
        l: &syn::ExprForLoop,
        (names, put): (&[Stmt], &Stmt),
        last: Last,
    ) -> Option<String> {
        let Stmt::Expr(Expr::Assign(a), Some(_)) = put else { return None };
        let own = &new.name.ident;
        let Expr::Index(to) = &*a.left else { return None };
        if !is_name(&to.expr, &own.to_string()) || times(a.right.to_token_stream(), own) > 0 {
            return None;
        }
        let n = self.shown(n);
        let adds = Adds { names, value: &a.right, also: None };
        let is_at = |p: &Pat| matches!(p, Pat::Ident(i) if is_name(&to.index, &i.ident.to_string()));
        match (&*l.pat, bare(&l.expr)) {
            (p, Expr::Range(r)) if is_at(p) => {
                let whole = [format!("0..{n}"), format!("0..{own}.len()")].contains(&self.at(r).to_string());
                let chain = format!("(0..{n})");
                whole.then(|| self.collected(new, chain, &l.pat, adds, (last, &l.expr)))?
            }
            (Pat::Tuple(p), Expr::MethodCall(m)) if p.elems.len() == 2 && is_at(&p.elems[0]) => {
                let walked = self.at(&*m.receiver);
                let list = walked.strip_suffix(".iter()").filter(|_| m.method == "enumerate")?;
                if format!("{list}.len()") != n || times(l.expr.to_token_stream(), own) > 0 {
                    return None;
                }
                let Pat::Ident(i) = &p.elems[0] else { return None };
                let mut asked = times(adds.value.to_token_stream(), &i.ident);
                asked += adds.names.iter().map(|s| times(s.to_token_stream(), &i.ident)).sum::<usize>();
                if asked == 0 {
                    self.collected(new, walked.to_string(), &p.elems[1], adds, (last, &m.receiver))
                } else {
                    self.collected(new, self.at(m).to_string(), &l.pat, adds, (last, &l.expr))
                }
            }
            _ => None,
        }
    }

    /// The expression as the macro that has it writes it.
    fn shown(&self, e: &Expr) -> String {
        e.to_token_stream().to_string().replace(" . ", ".").replace(" ()", "()").replace(" [", "[")
    }

    /// What the loop adds, as the steps of a chain that starts with `chain`.
    fn collected(
        &self,
        new: &New,
        mut chain: String,
        pat: &Pat,
        adds: Adds,
        (last, over): (Last, &Expr),
    ) -> Option<String> {
        let (value, fails) = match (adds.value, adds.also) {
            (Expr::Try(t), None) if calm(&t.expr) => (self.at(&*t.expr).to_string(), true),
            (k, Some(v)) if calm(k) && calm(v) => (format!("({}, {})", self.at(k), self.at(v)), false),
            (x, None) if calm(x) => (self.at(x).to_string(), false),
            _ => return None,
        };
        if adds.names.is_empty() && adds.also.is_none() && self.is_whole(pat, adds.value) {
            let lent = matches!(pat, Pat::Reference(_));
            let list =
                chain.strip_suffix(".iter()").filter(|_| lent && new.of == "Vec" && self.is_list(over));
            if let Some(list) = list {
                return Some(self.starts(new, &format!("{list}.to_vec()"), "", last));
            }
            if lent {
                chain += ".copied()";
            }
        } else if adds.names.is_empty() {
            chain += &format!(".map(|{}| {value})", self.at(pat));
        } else {
            let names: Vec<&str> = adds.names.iter().map(|s| self.at(s)).collect();
            chain += &format!(".map(|{}| {{\n{}\n{value}\n}})", self.at(pat), names.join("\n"));
        }
        if fails {
            let how = self.gives.and_then(type_name).filter(|g| *g == "Result" || *g == "Option")?;
            if last == Last::Wrapped {
                return Some(format!("{chain}.collect()"));
            }
            let rest = if how == "Result" { ", _" } else { "" };
            let of = self.kind(new);
            return Some(format!("let {} = {chain}.collect::<{how}<{of}{rest}>>()?;", self.at(new.name)));
        }
        Some(self.starts(new, &format!("{chain}.collect()"), &self.kind(new), last))
    }

    /// `let mut names: Vec<_> = ..;`, or just what comes behind the `=` where that is all that is given.
    fn starts(&self, new: &New, value: &str, kind: &str, last: Last) -> String {
        let kind = match (new.said, kind) {
            (Some(said), _) => format!(": {}", self.at(said)),
            (None, "") => String::new(),
            (None, kind) => format!(": {kind}"),
        };
        if last == Last::Bare {
            value.to_string()
        } else {
            format!("let {}{kind} = {value};", self.at(new.name))
        }
    }

    /// Whether what the function gives says as much of the type as the program does here.
    fn is_said(&self, new: &New) -> bool {
        let Some(said) = new.said else { return true };
        let gives = self.gives.map(|g| g.to_token_stream().to_string());
        gives.is_some_and(|g| g.contains(&said.to_token_stream().to_string()))
    }

    fn kind(&self, new: &New) -> String {
        match new.said {
            Some(said) => self.at(said).to_string(),
            None if new.of == "String" => new.of.clone(),
            None if new.of.ends_with("Map") => format!("{}<_, _>", new.of),
            None => format!("{}<_>", new.of),
        }
    }

    /// A text that a loop puts together.
    fn text_of(&self, new: &New, l: &syn::ExprForLoop, x: &Expr, last: Last) -> Option<String> {
        if !calm(x) {
            return None;
        }
        let code = self.at(x);
        // The same piece again and again.
        if let Expr::Range(r) = bare(&l.expr)
            && let (Some(from), Some(to), syn::RangeLimits::HalfOpen(_)) = (&r.start, &r.end, &r.limits)
            && self.at(&**from) == "0"
            && matches!(&*l.pat, Pat::Wild(_))
        {
            let piece = match x {
                Expr::Lit(syn::ExprLit { lit: syn::Lit::Char(c), .. }) if c.value() != '"' => {
                    format!("\"{}\"", code[1..code.len() - 1].replace("\\'", "'"))
                }
                Expr::Lit(_) => code.to_string(),
                Expr::Path(_) => code.to_string(),
                _ => return None,
            };
            let count = self.is_count(to);
            if count && (!matches!(x, Expr::Path(_)) || self.is_kind(x, "str")) {
                return Some(self.starts(new, &format!("{piece}.repeat({})", self.at(&**to)), "", last));
            }
        }
        let mut chain = self.walked(l)?;
        if self.is_whole(&l.pat, x) {
            if let Some(text) = chain.strip_suffix(".chars()") {
                return Some(self.starts(new, &format!("{text}.to_string()"), "", last));
            }
            let list = chain.strip_suffix(".iter()").or(chain.strip_suffix(".into_iter()"));
            if let Some(list) = list.filter(|_| self.is_list(&l.expr)) {
                return Some(self.starts(new, &format!("{list}.concat()"), "", last));
            }
            if matches!(&*l.pat, Pat::Reference(_)) {
                chain += ".copied()";
            }
        } else {
            let piece = match x {
                Expr::Reference(r) => match &*r.expr {
                    e @ (Expr::MethodCall(_) | Expr::Call(_) | Expr::Macro(_)) => self.at(e).to_string(),
                    e @ (Expr::Path(_) | Expr::Field(_)) => format!("{}.as_str()", self.at(e)),
                    _ => code.to_string(),
                },
                _ => code.to_string(),
            };
            chain += &format!(".map(|{}| {piece})", self.at(&*l.pat));
        }
        Some(self.starts(new, &format!("{chain}.collect()"), "String", last))
    }

    /// What the loop goes over, as an iterator.
    fn walked(&self, l: &syn::ExprForLoop) -> Option<String> {
        const STEPS: [&str; 24] = [
            "iter",
            "into_iter",
            "chars",
            "bytes",
            "rev",
            "enumerate",
            "skip",
            "take",
            "keys",
            "values",
            "lines",
            "split_whitespace",
            "split",
            "zip",
            "step_by",
            "char_indices",
            "drain",
            "windows",
            "map",
            "filter",
            "copied",
            "cloned",
            "chain",
            "flatten",
        ];
        let over = bare(&l.expr);
        let code = self.at(over);
        Some(match over {
            Expr::Reference(r) if r.mutability.is_none() => match &*r.expr {
                Expr::Unary(u) => format!("{}.iter()", self.at(&*u.expr)),
                e @ (Expr::Path(_) | Expr::Field(_) | Expr::Index(_) | Expr::MethodCall(_)) => {
                    format!("{}.iter()", self.at(e))
                }
                _ => return None,
            },
            Expr::Range(_) => format!("({code})"),
            Expr::MethodCall(m) if STEPS.iter().any(|s| m.method == s) => code.to_string(),
            Expr::Path(_) | Expr::Field(_) if matches!(&*l.pat, Pat::Reference(_)) => {
                format!("{code}.iter()")
            }
            Expr::Path(_) | Expr::Array(_) | Expr::MethodCall(_) | Expr::Call(_) => {
                format!("{code}.into_iter()")
            }
            Expr::Struct(_) => code.to_string(),
            _ => return None,
        })
    }

    /// Whether the value is just what the pattern names.
    fn is_whole(&self, p: &Pat, x: &Expr) -> bool {
        let p = if let Pat::Reference(r) = p { &*r.pat } else { p };
        matches!(p, Pat::Ident(n) if is_name(x, &n.ident.to_string()))
    }

    /// Whether what the loop goes over is a list whose elements are next to each other.
    fn is_list(&self, over: &Expr) -> bool {
        self.types.of(bare(over), self.locals).is_some_and(|t| match t {
            Type::Slice(_) | Type::Array(_) => true,
            t => type_name(&t).is_some_and(|n| n == "Vec"),
        })
    }

    fn is_kind(&self, e: &Expr, kind: &str) -> bool {
        self.types.of(e, self.locals).and_then(|t| type_name(&t)).is_some_and(|n| n == kind)
    }

    /// Whether the expression is a `usize`, whatever stands around it.
    fn is_count(&self, e: &Expr) -> bool {
        match bare(e) {
            Expr::Lit(l) => matches!(&l.lit, syn::Lit::Int(n) if n.suffix().is_empty()),
            Expr::MethodCall(m) => m.method == "len" && m.args.is_empty(),
            Expr::Cast(c) => type_name(&c.ty).is_some_and(|n| n == "usize"),
            e => self.is_kind(e, "usize"),
        }
    }

    /// `[a, b].concat()` for a list that begins as a copy of one and gets all of the other.
    fn joined(&self, s: &Stmt, next: &[Stmt]) -> Option<(String, usize)> {
        let (new, first) = match made(s) {
            Some(new) => (new, None),
            None => {
                let Stmt::Local(l) = s else { return None };
                let (Pat::Ident(name), Some(init)) = (&l.pat, &l.init) else { return None };
                let Expr::MethodCall(copy) = &*init.expr else { return None };
                let new = New { name, said: None, of: "Vec".into(), room: None, zeros: None };
                (copy.method == "to_vec" && init.diverge.is_none()).then_some((new, Some(&*copy.receiver)))?
            }
        };
        if new.of != "Vec" || new.zeros.is_some() {
            return None;
        }
        let own = new.name.ident.to_string();
        let more = next.iter().map_while(|s| match s {
            Stmt::Expr(Expr::MethodCall(m), Some(_))
                if m.method == "extend_from_slice" && is_name(&m.receiver, &own) =>
            {
                m.args.first().filter(|a| times(a.to_token_stream(), &new.name.ident) == 0)
            }
            _ => None,
        });
        let more: Vec<&Expr> = more.collect();
        let mut parts: Vec<String> = Vec::new();
        for part in first.iter().copied().chain(more.iter().copied()) {
            parts.push(self.slice(part, first.is_some_and(|f| at(f) == at(part)))?);
        }
        if parts.len() < 2 {
            return None;
        }
        let last = match &next[more.len()..] {
            [Stmt::Expr(e, None)] if self.is_said(&new) => Last::of(e, &own),
            _ => Last::No,
        };
        let code = self.starts(&new, &format!("[{}].concat()", parts.join(", ")), "", last);
        Some((code, more.len() + usize::from(last == Last::Bare)))
    }

    /// The expression as a slice, `whole` being a list that is no loan yet.
    fn slice(&self, e: &Expr, whole: bool) -> Option<String> {
        let sliced = |e: &Expr| matches!(e, Expr::Index(i) if matches!(&*i.index, Expr::Range(_)));
        match e {
            Expr::Reference(r) if sliced(&r.expr) => Some(self.at(e).to_string()),
            Expr::Reference(r) if !whole && self.is_kind(&r.expr, "Vec") => {
                Some(format!("&{}[..]", self.at(&*r.expr)))
            }
            e if whole && sliced(e) => Some(format!("&{}", self.at(e))),
            Expr::Path(_) | Expr::Field(_) => match self.types.of(e, self.locals)? {
                Type::Reference(r) if matches!(*r.elem, Type::Slice(_)) => Some(self.at(e).to_string()),
                Type::Slice(_) => Some(self.at(e).to_string()),
                t if type_name(&t).is_some_and(|n| n == "Vec") => Some(format!("&{}[..]", self.at(e))),
                _ => None,
            },
            _ => None,
        }
    }

    fn list(&mut self, all: &[Stmt]) {
        let mut done = 0;
        for (i, s) in all.iter().enumerate() {
            if i < done {
                continue;
            }
            if let Some((code, used)) = self.joined(s, &all[i + 1..]) {
                self.edits.instead(at(s).start..at(&all[i + used]).end, code);
                *self.found = true;
                done = i + used + 1;
                continue;
            }
            let Some(new) = made(s) else { continue };
            let own = &new.name.ident;
            let Some(next) = all[i + 1..].iter().position(|s| times(s.to_token_stream(), own) > 0) else {
                continue;
            };
            let next = i + 1 + next;
            let last = match &all[next + 1..] {
                [Stmt::Expr(e, None)] if self.is_said(&new) => Last::of(e, &own.to_string()),
                _ => Last::No,
            };
            let Some(code) = self.filled(&new, &all[next], last) else { continue };
            let end = match &all[next + 1..] {
                [e] if !code.starts_with("let ") => at(e).end,
                _ => at(&all[next]).end,
            };
            self.edits.without(at(s));
            self.edits.instead(at(&all[next]).start..end, code);
            *self.found = true;
        }
    }
}

impl<'a> Visit<'a> for Look<'a, '_> {
    fn visit_block(&mut self, b: &'a Block) {
        let before = *self.found;
        *self.found = false;
        self.list(&b.stmts);
        // What is inside of what has changed has its turn in the next round.
        if !*self.found {
            visit::visit_block(self, b);
        }
        *self.found |= before;
    }

    fn visit_expr_closure(&mut self, c: &'a syn::ExprClosure) {
        let gives = given(&c.output);
        let outer = std::mem::replace(&mut self.gives, gives);
        visit::visit_expr_closure(self, c);
        self.gives = outer;
    }

    fn visit_item(&mut self, _: &'a syn::Item) {}
}

fn given(output: &syn::ReturnType) -> Option<&Type> {
    match output {
        syn::ReturnType::Type(_, ty) => Some(ty),
        syn::ReturnType::Default => None,
    }
}

/// Whether the pattern only gives names to what is there.
fn simple(p: &Pat) -> bool {
    match p {
        Pat::Wild(_) => true,
        Pat::Ident(n) => n.by_ref.is_none() && n.mutability.is_none() && n.subpat.is_none(),
        Pat::Reference(r) => r.mutability.is_none() && simple(&r.pat),
        Pat::Tuple(t) => t.elems.iter().all(simple),
        _ => false,
    }
}

/// Whether nothing in the expression leaves the loop or the function, or gives something a new value.
pub fn calm(e: &Expr) -> bool {
    struct Stays(bool);
    impl<'a> Visit<'a> for Stays {
        fn visit_expr(&mut self, e: &'a Expr) {
            self.0 &= !matches!(
                e,
                Expr::Try(_)
                    | Expr::Return(_)
                    | Expr::Break(_)
                    | Expr::Continue(_)
                    | Expr::Assign(_)
                    | Expr::ForLoop(_)
                    | Expr::While(_)
                    | Expr::Loop(_)
            );
            self.0 &= !matches!(e, Expr::Binary(b) if super::syntax::is_assignment(&b.op));
            visit::visit_expr(self, e);
        }

        fn visit_macro(&mut self, m: &'a syn::Macro) {
            match arguments(m) {
                Some(all) => all.into_iter().for_each(|e| self.visit_expr(e)),
                None => self.0 = false,
            }
        }
    }
    let mut stays = Stays(true);
    stays.visit_expr(e);
    stays.0
}

#[cfg(test)]
mod tests {
    use super::gathered;

    fn body(before: &str, after: &str) {
        let wrap = |body: &str| {
            format!("fn f(items: &[i32], all: &[String], s: &str, n: usize) -> Result<T, E> {{\n{body}\n}}\n")
        };
        assert_eq!(gathered(&wrap(before)).as_deref(), Some(&*wrap(after)));
    }

    fn left(body: &str) {
        let text = format!("fn f(items: &[i32], all: &[String], s: &str, n: i32) {{\n{body}\n}}\n");
        assert_eq!(gathered(&text), None);
    }

    #[test]
    fn lists() {
        body(
            "let mut v = Vec::new();\nlet k = 2;\nfor &x in items {\nv.push(x * k);\n}\ng(v)",
            "let k = 2;\nlet mut v: Vec<_> = items.iter().map(|&x| x * k).collect();\ng(v)",
        );
        body(
            "let mut v = Vec::with_capacity(n);\nfor a in all {\nv.push(g(a)?);\n}\ng(v)",
            "let mut v = all.into_iter().map(|a| g(a)).collect::<Result<Vec<_>, _>>()?;\ng(v)",
        );
        body(
            "let mut v = Vec::new();\nfor a in all {\nv.push(g(a)?);\n}\nOk(v)",
            "all.into_iter().map(|a| g(a)).collect()",
        );
        body(
            "let mut v = vec![0.0; items.len()];\nfor (i, x) in items.iter().enumerate() {\nv[i] = g(x);\n}\nv",
            "items.iter().map(|x| g(x)).collect()",
        );
        body(
            "let mut v = items.to_vec();\nv.extend_from_slice(&items[1..]);\nv.push(3);\nv",
            "let mut v = [items, &items[1..]].concat();\nv.push(3);\nv",
        );
        body(
            "let mut v = Vec::with_capacity(n);\nv.extend_from_slice(&items[..2]);\nv.extend_from_slice(items);\nv",
            "[&items[..2], items].concat()",
        );
        body(
            "let mut v = vec![0; n];\nfor i in 0..n {\nlet p = g(i);\nv[i] = p * p;\n}\nh(&v)",
            "let mut v: Vec<_> = (0..n).map(|i| {\nlet p = g(i);\np * p\n}).collect();\nh(&v)",
        );
        body(
            "let mut v = Vec::with_capacity(n);\nfor _ in 0..n {\nlet mut row = Vec::with_capacity(k as usize);\nfor _ in 0..k {\nrow.push(State::Empty);\n}\nv.push(row);\n}\nv",
            "vec![vec![State::Empty; k as usize]; n]",
        );
        body("let mut v = Vec::new();\nfor &x in items {\nv.push(x);\n}\nv", "items.to_vec()");
        body(
            "let mut m = BTreeMap::new();\nfor i in 0..n {\nm.insert(i, i * i);\n}\ng(m)",
            "let mut m: BTreeMap<_, _> = (0..n).map(|i| (i, i * i)).collect();\ng(m)",
        );
    }

    #[test]
    fn texts() {
        body(
            "let mut t = String::new();\nfor c in s.chars() {\nt.push(up(c));\n}\nOk(t)",
            "let mut t: String = s.chars().map(|c| up(c)).collect();\nOk(t)",
        );
        body(
            "let mut t = String::new();\nfor _ in 0..n {\nt.push('*');\n}\nOk(t)",
            "let mut t = \"*\".repeat(n);\nOk(t)",
        );
        body(
            "let mut t = String::new();\nfor a in all {\nt.push_str(a);\n}\nOk(t)",
            "let mut t = all.concat();\nOk(t)",
        );
    }

    #[test]
    fn what_looks_at_it_meanwhile() {
        left("let mut v = Vec::new();\nfor &x in items {\nv.push(v.len());\n}\ng(v)");
        left("let mut v = vec![0; n];\nfor i in 0..n {\nv[i] = v[i - 1];\n}\ng(v)");
        left("let mut v = vec![0; n + 1];\nfor i in 0..n {\nv[i] = i;\n}\ng(v)");
        left("let mut v = Vec::new();\nv.push(1);\nfor &x in items {\nv.push(x);\n}\ng(v)");
        left("let mut v = Vec::new();\nfor &x in items {\nv.push(if x > 1 { x } else { break });\n}\ng(v)");
        left("let mut v = Vec::new();\nfor &x in items {\nv.push(x);\nn += 1;\n}\ng(v)");
    }
}
