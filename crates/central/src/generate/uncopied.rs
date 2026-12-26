//! What is copied only to look at it is lent: `let data = &self.units[id].data;` for a clone of it. When
//! a function was written, something in it could still change everything there is; now that functions
//! take what they need, many copies are of no use any more. Rustc knows which.
//!
//! And what is copied out of something that nobody uses after that is moved: `Route { stops: self.stops }`
//! in a `fn build(self)`, and `keep(order.lines)` where the order goes no further.

use super::arms::Functions;
use super::edits::{At, Edits, at};
use super::syntax::{all_functions, arguments, bare, parsed};
use crate::visit::{self, Visit};
use hashbrown::HashSet;
use syn::{Expr, Pat};

/// The program with loans in place of copies, but for those at the places in `refused`. Each is
/// between two marks, by which [`refuses`] finds it again.
pub fn uncopied(text: &str, refused: &HashSet<usize>) -> Option<String> {
    // A copy of what can change behind a loan is another thing.
    if ["Cell<", "Mutex<", "RwLock<", "Atomic"].iter().any(|w| text.contains(w)) {
        return None;
    }
    let file = parsed(text)?;
    let mut copies = Copies { edits: Edits::new(text), refused, found: false, taken: None };
    for (_, of_trait, sig, block) in all_functions(&file) {
        copies.taken = if of_trait { None } else { copies.takes(sig, block) };
        copies.visit_block(block);
    }
    copies.found.then(|| copies.edits.rendered(&(0..text.len())))
}

struct Copies<'t> {
    edits: Edits<'t>,
    refused: &'t HashSet<usize>,
    found: bool,
    /// The end of the method, where it is given its object to take apart, and the mark for that.
    taken: Option<(At, usize)>,
}

/// The field of something with a name that the expression copies or takes, and that name.
fn moved(e: &Expr) -> Option<(&Expr, &syn::Ident)> {
    let of = match e {
        Expr::MethodCall(m) if m.method == "clone" && m.args.is_empty() => &*m.receiver,
        Expr::Call(c) => match (&*c.func, c.args.first()) {
            (Expr::Path(p), Some(Expr::Reference(r)))
                if p.path.segments.len() > 1 && p.path.segments.last().is_some_and(|s| s.ident == "take") =>
            {
                &*r.expr
            }
            _ => return None,
        },
        _ => return None,
    };
    let mut start = of;
    while let Expr::Field(f) = start {
        start = &f.base;
    }
    let Expr::Path(p) = start else { return None };
    let name = p.path.get_ident()?;
    matches!(of, Expr::Field(_)).then_some((of, name))
}

/// What the function gives in the end, without the `Ok` or `Some` around it.
fn end(block: &syn::Block) -> Option<&Expr> {
    let mut e = match block.stmts.last()? {
        syn::Stmt::Expr(Expr::Return(r), _) => r.expr.as_deref()?,
        syn::Stmt::Expr(e, None) => e,
        _ => return None,
    };
    while let Expr::Call(c) = e {
        let around = matches!(&*c.func, Expr::Path(p) if p.path.is_ident("Ok") || p.path.is_ident("Some"));
        let Some(inner) = c.args.first().filter(|_| around) else { break };
        e = inner;
    }
    Some(e)
}

/// What `e` is a copy of, and whether that is a loan already.
fn copied(e: &Expr) -> Option<(&Expr, bool)> {
    match e {
        Expr::MethodCall(m) if m.method == "clone" && m.args.is_empty() => {
            let of = &*m.receiver;
            match of {
                Expr::Field(_) | Expr::Index(_) => Some((of, false)),
                // What a function gives is a loan, or the copy is of a value that nobody has.
                Expr::MethodCall(_) => Some((of, true)),
                _ => None,
            }
        }
        Expr::Call(c) => {
            let Expr::Path(p) = &*c.func else { return None };
            let names: Vec<String> = p.path.segments.iter().map(|s| s.ident.to_string()).collect();
            let shares = names.len() == 2 && matches!(&names[0][..], "Rc" | "Arc") && names[1] == "clone";
            let of = c.args.first().filter(|_| shares)?;
            Some((of, true))
        }
        _ => None,
    }
}

impl Copies<'_> {
    /// Gives the method its object where it ends with the parts of that.
    fn takes(&mut self, sig: &syn::Signature, block: &syn::Block) -> Option<(At, usize)> {
        struct Parts(bool);
        impl<'ast> Visit<'ast> for Parts {
            fn visit_expr(&mut self, e: &'ast Expr) {
                self.0 |= moved(e).is_some_and(|(_, name)| name == "self");
                visit::visit_expr(self, e);
            }
        }
        let receiver = sig.receiver().filter(|r| r.reference.is_some() && r.colon_token.is_none())?;
        // `fn name(&self) -> String { self.name.clone() }` is asked for it again and again.
        let last = end(block).filter(|e| receiver.mutability.is_some() || moved(e).is_none())?;
        let key = at(receiver).start;
        let mut parts = Parts(false);
        parts.visit_expr(last);
        if !parts.0 || self.refused.contains(&key) {
            return None;
        }
        let (begins, ends) = super::outright::marks(key);
        let own = if receiver.mutability.is_some() { "mut self" } else { "self" };
        self.edits.put(at(receiver), format!("{begins}{own}{ends}"));
        self.found = true;
        Some((at(last), key))
    }

    /// Whether the expression is a part that is moved out of where it is, instead of a copy of it.
    fn gives(&mut self, e: &Expr) -> bool {
        let Some((of, name)) = moved(e) else { return false };
        let (whole, part) = (at(e), at(of));
        let key = match &self.taken {
            Some((last, key)) if name == "self" && last.start <= whole.start && whole.end <= last.end => *key,
            _ if name != "self" && !self.refused.contains(&whole.start) => whole.start,
            _ => return false,
        };
        let (begins, ends) = super::outright::marks(key);
        let of = self.edits.text(&part);
        self.edits.instead(whole, format!("{begins}{of}{ends}"));
        self.found = true;
        true
    }

    /// Writes a loan of what the expression is a copy of, `after` it, in place of the part.
    fn lend(&mut self, part: At, of: &Expr, lent: bool, after: &str) {
        let key = part.start;
        if self.refused.contains(&key) {
            return;
        }
        let sign = if lent { "" } else { "&" };
        let of = self.edits.text(&at(of));
        let (begins, ends) = super::outright::marks(key);
        self.edits.instead(part, format!("{begins}{sign}{of}{after}{ends}"));
        self.found = true;
    }

    /// Whether the value is looked at from now on where it is, instead of a copy of it.
    fn looked_at(&mut self, e: &Expr) -> bool {
        if let Some((of, lent)) = copied(e) {
            self.lend(at(e), of, lent, "");
            return true;
        }
        // `x.clone().unwrap()`
        if let Expr::MethodCall(m) = e
            && m.method == "unwrap"
            && let Some((of, _)) = copied(&m.receiver)
        {
            // The method takes a loan by itself.
            let of = if let Expr::Reference(r) = of { &r.expr } else { of };
            self.lend(at(e), of, true, ".as_ref().unwrap()");
            return true;
        }
        false
    }
}

impl<'ast> Visit<'ast> for Copies<'_> {
    fn visit_local(&mut self, l: &'ast syn::Local) {
        let steady = matches!(&l.pat, Pat::Ident(p) if p.mutability.is_none() && p.by_ref.is_none())
            || matches!(&l.pat, Pat::TupleStruct(_));
        if steady && l.init.as_ref().is_some_and(|i| self.looked_at(&i.expr)) {
            let other = l.init.as_ref().and_then(|i| i.diverge.as_ref());
            return other.into_iter().for_each(|(_, e)| self.visit_expr(e));
        }
        visit::visit_local(self, l);
    }

    fn visit_expr(&mut self, e: &'ast Expr) {
        match e {
            // `&x.clone()`
            Expr::Reference(r) if r.mutability.is_none() => {
                if let Some((of, lent)) = copied(bare(&r.expr)) {
                    return self.lend(at(e), of, lent, "");
                }
            }
            Expr::Let(l) if self.looked_at(&l.expr) => return,
            Expr::Match(m) if self.looked_at(&m.expr) => {
                return m.arms.iter().for_each(|a| self.visit_arm(a));
            }
            // `name.map(str::to_string).as_deref()`, `x.clone().as_ref()`
            Expr::MethodCall(m) if m.args.is_empty() && (m.method == "as_deref" || m.method == "as_ref") => {
                if let Expr::MethodCall(copy) = &*m.receiver {
                    let whole = copy.method == "clone" && copy.args.is_empty();
                    let text = copy.method == "map"
                        && m.method == "as_deref"
                        && self.edits.text(&at(&copy.args)) == "str::to_string";
                    if whole || text {
                        let after = if whole { format!(".{}()", m.method) } else { String::new() };
                        return self.lend(at(e), &copy.receiver, true, &after);
                    }
                }
            }
            _ if self.gives(e) => return,
            _ => {}
        }
        visit::visit_expr(self, e);
    }

    fn visit_macro(&mut self, m: &'ast syn::Macro) {
        const WRITING: [&str; 11] = [
            "format",
            "print",
            "println",
            "eprint",
            "eprintln",
            "write",
            "writeln",
            "panic",
            "assert",
            "debug_assert",
            "unreachable",
        ];
        let writes = m.path.get_ident().is_some_and(|n| WRITING.iter().any(|w| n == w));
        for e in arguments(m).into_iter().flatten() {
            match copied(e).filter(|_| writes) {
                // What is written is only looked at.
                Some((of, _)) => self.lend(at(e), of, true, ""),
                None => self.visit_expr(e),
            }
        }
    }
}

/// Which of the loans rustc has something against, by the places that it names: those that are there;
/// else those with a name that is there; else all of the function. `whole`: all of the function in any
/// case.
pub fn refuses(text: &str, places: &[(usize, usize)], functions: &Functions, whole: bool) -> Vec<usize> {
    let mut lent: Vec<(usize, At, &str)> = Vec::new();
    // Methods that take their object now, which others may not be able to give.
    let mut takers: Vec<(usize, String)> = Vec::new();
    for (i, _) in text.match_indices("/*+") {
        let Some(Ok(key)) = text[i + 3..].split('+').next().map(str::parse::<usize>) else { continue };
        let Some(end) = text[i..].find(&super::outright::marks(key).1) else { continue };
        let before = text[..i].trim_end();
        let own = text[i..i + end].split_once("+*/").is_some_and(|(_, t)| t == "self" || t == "mut self");
        if own && before.ends_with('(') {
            takers.extend(functions.at(i).map(|name| (key, name)));
        }
        let name = before.strip_suffix('=').map_or("", |b| {
            let b = b.trim_end().trim_end_matches(')');
            &b[b.rfind(|c: char| !c.is_alphanumeric() && c != '_').map_or(0, |n| n + 1)..]
        });
        lent.push((key, i..i + end, name));
    }
    let mut out: Vec<usize> = Vec::new();
    for p in places {
        let line = text[..p.0].rfind('\n').map_or(0, |i| i + 1)..p.1.min(text.len());
        let near = text[line.clone()].len() + text[line.end..].find('\n').unwrap_or(0) + line.start;
        for (key, name) in &takers {
            let call = format!(".{}(", name.rsplit("::").next().unwrap_or_default());
            if functions.at(p.0).as_ref() == Some(name) || text[line.start..near].contains(&call) {
                out.push(*key);
            }
        }
        out.extend(lent.iter().filter(|(_, a, _)| p.0 < a.end && a.start < p.1).map(|l| l.0));
    }
    if !out.is_empty() && !whole {
        return out;
    }
    let within: HashSet<String> = places.iter().filter_map(|p| functions.at(p.0)).collect();
    lent.retain(|(_, a, _)| functions.at(a.start).is_some_and(|f| within.contains(&f)));
    let named = |name: &str| {
        !name.is_empty()
            && places.iter().any(|p| super::expr::mentions(&text[p.0..p.1.min(text.len())], name))
    };
    let by_name: Vec<usize> = lent.iter().filter(|l| named(l.2)).map(|l| l.0).collect();
    if by_name.is_empty() || whole { lent.into_iter().map(|l| l.0).collect() } else { by_name }
}

#[cfg(test)]
mod tests {
    use super::super::outright::unmarked;
    use super::*;

    fn of(body: &str) -> Option<String> {
        let text = format!("fn f() {{\n{body}\n}}\n");
        let new = unmarked(&uncopied(&text, &HashSet::new())?);
        Some(new.lines().skip(1).collect::<Vec<_>>().join("\n").trim_end_matches(['\n', '}']).to_string())
    }

    #[test]
    fn what_is_looked_at_is_lent() {
        assert_eq!(of("let data = unit.data.clone();").unwrap(), "let data = &unit.data;");
        assert_eq!(of("let data = unit.data().clone();").unwrap(), "let data = unit.data();");
        assert_eq!(of("let row = Rc::clone(&unit.row);").unwrap(), "let row = &unit.row;");
        assert_eq!(
            of("let row = unit.row.clone().unwrap();").unwrap(),
            "let row = unit.row.as_ref().unwrap();"
        );
        assert_eq!(of("find(&unit.name.clone(), 1);").unwrap(), "find(&unit.name, 1);");
        assert_eq!(of("find(name.map(str::to_string).as_deref());").unwrap(), "find(name);");
        assert_eq!(of("println!(\"{}\", unit.name.clone());").unwrap(), "println!(\"{}\", unit.name);");
        let text = of("let Some(row) = unit.row.clone() else { return };").unwrap();
        assert_eq!(text, "let Some(row) = &unit.row else { return };");
    }

    #[test]
    fn what_nobody_uses_any_more_is_moved() {
        assert_eq!(of("keep(order.lines.clone());").unwrap(), "keep(order.lines);");
        let text = "impl Builder {\nfn build(&mut self) -> Result<Route, Error> {\nself.check()?;\nOk(Route { path: self.path, \
                    stops: self.stops.clone(), fares: std::mem::take(&mut self.fares) })\n}\nfn name(&self) -> \
                    String {\nself.name.clone()\n}\n}\nfn f(b: &mut Builder) {\nlet x = b.build();\n}\n";
        let new = uncopied(text, &HashSet::new()).unwrap();
        let plain = unmarked(&new);
        assert!(plain.contains("fn build(mut self)"), "{plain}");
        assert!(plain.contains("stops: self.stops, fares: self.fares })"), "{plain}");
        assert!(plain.contains("fn name(&self) -> String {\nself.name.clone()"), "{plain}");
        let scan =
            "impl Scanner {\nfn scan(&mut self) -> Vec<Token> {\nself.all();\nself.tokens.clone()\n}\n}\n";
        let new_scan = unmarked(&uncopied(scan, &HashSet::new()).unwrap());
        assert!(new_scan.contains("fn scan(mut self)") && new_scan.contains("\nself.tokens\n"), "{new_scan}");
        // Rustc has something against the call.
        let call = new.find("b.build()").unwrap();
        let refused = refuses(&new, &[(call, call + 1)], &Functions::of(&new), false);
        assert_eq!(uncopied(text, &refused.into_iter().collect()), None);
    }

    #[test]
    fn what_is_kept_or_changed_is_a_copy() {
        assert_eq!(of("let mut all = self.all.clone();\nall.push(1);"), None);
        assert_eq!(of("units.push(unit.clone());"), None);
        assert_eq!(of("names.push(self.name.clone());\nself.step();"), None);
        assert_eq!(of("let count: Cell<i32> = Cell::new(1);\nlet data = unit.data.clone();"), None);
    }

    #[test]
    fn one_that_rustc_refuses_is_found_by_its_name() {
        let text = "fn f() {\nlet a = x.a.clone();\nlet b = x.b.clone();\nkeep(b);\n}\n";
        let new = uncopied(text, &HashSet::new()).unwrap();
        let used = new.find("keep(b)").unwrap() + 5;
        let refused = refuses(&new, &[(used, used + 1)], &Functions::of(&new), false);
        assert_eq!(refused, [text.find("x.b").unwrap()]);
        let new = uncopied(text, &refused.into_iter().collect()).unwrap();
        assert_eq!(unmarked(&new), "fn f() {\nlet a = &x.a;\nlet b = x.b.clone();\nkeep(b);\n}\n");
    }
}
