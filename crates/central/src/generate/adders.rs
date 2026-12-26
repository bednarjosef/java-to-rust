//! What is added to a list, and found again by its position there, is added by one function:
//! `let run = self.add_run(Run::new(..));` for `self.runs.push(Run::new(..)); let run = self.runs.len() - 1;`,
//! if the program has such a function. One is written for what is always added in the same way, such as
//! an empty list: `hits: self.add_hits()` for `hits: { self.hits.push(Vec::new()); self.hits.len() - 1 }`.

use super::edits::{At, Edits, at};
use super::syntax::{all_fields, all_functions, all_times, arguments, is_name, parsed, type_name};
use super::through::open;
use crate::unions::singular;
use crate::visit::{self, Visit};
use hashbrown::{HashMap, HashSet};
use quote::ToTokens;
use std::collections::BTreeMap;
use syn::{BinOp, Block, Expr, Pat, Stmt};

/// How often the same has to be added for that to have a function.
const OFTEN: usize = 3;

/// The program with such calls.
pub fn adders(text: &str) -> Option<String> {
    let file = parsed(text)?;
    let mut known: Vec<Adder> = Vec::new();
    let mut methods: HashSet<(String, String)> = HashSet::new();
    for (of, _, sig, block) in all_functions(&file) {
        methods.insert((of.clone(), sig.ident.to_string()));
        known.extend(adder(&of, sig, block));
    }
    let mut edits = Edits::new(text);
    let mut all: Vec<Place> = Vec::new();
    for (of, _, sig, block) in all_functions(&file) {
        if adder(&of, sig, block).is_some() {
            continue;
        }
        let words = all_times(block.to_token_stream());
        let mut places = Places { of: &of, sig, words, all: Vec::new() };
        places.visit_block(block);
        all.extend(places.all);
    }
    // What is added in the same way often enough gets a function.
    let mut same: BTreeMap<(String, String, Option<String>, String), usize> = BTreeMap::new();
    for p in &all {
        if let Some(fixed) = &p.fixed
            && !known.iter().any(|a| a.fits(p))
        {
            *same.entry((p.of.clone(), p.list.clone(), p.id.clone(), fixed.clone())).or_default() += 1;
        }
    }
    let mut new: BTreeMap<String, String> = BTreeMap::new();
    // What the positions are called, and their types.
    let fields: HashMap<String, String> = all_fields(&file)
        .flat_map(|(_, f)| f.iter().filter(|f| is_index(&f.ty)))
        .filter_map(|f| Some((f.ident.as_ref()?.to_string(), type_name(&f.ty)?)))
        .collect();
    for ((of, list, id, fixed), _) in same.into_iter().filter(|(_, n)| *n >= OFTEN) {
        // `hits` where the position of one is called that, too, and of `all_hits`, which are lists of them.
        let own = list.strip_prefix("all_").unwrap_or(&list);
        let field = fields.get(own);
        let one = if field.is_some() { own.to_string() } else { singular(own) };
        let name = format!("add_{one}");
        if open(&file, &of).is_none() || !methods.insert((of.clone(), name.clone())) {
            continue;
        }
        let place = format!("self.{list}.len() - 1");
        let (gives, place) = match &id {
            Some(id) => (id.as_str(), format!("{id}({place})")),
            None => (field.map_or("usize", String::as_str), place),
        };
        new.entry(of.clone()).or_default().push_str(&format!(
            "\n\nfn {name}(&mut self) -> {gives} {{\nself.{list}.push({fixed});\n{place}\n}}\n"
        ));
        known.push(Adder { of, list, id, fixed: Some(fixed), name });
    }
    let mut any = false;
    for p in &all {
        // One that is made for just that says more.
        let fits = |a: &&Adder| a.fits(p);
        let Some(a) = known.iter().filter(fits).max_by_key(|a| a.fixed.is_some()) else { continue };
        let value = if a.fixed.is_some() { String::new() } else { edits.rendered(&p.value) };
        let call = format!("{}.{}({value})", p.on, a.name);
        match &p.used {
            Used::Whole(part) => edits.instead(part.clone(), call),
            Used::Next(place) => {
                edits.instead(place.clone(), call);
                edits.without(p.added.clone());
            }
            // Nothing needs its place before, and what is empty can come later.
            Used::Later { place, lent: false, .. } if a.fixed.is_some() => {
                edits.instead(place.clone(), call);
                edits.without(p.added.clone());
            }
            Used::Later { name: None, .. } => continue,
            Used::Later { place, name: Some(name), .. } => {
                edits.instead(place.clone(), name.clone());
                edits.instead(p.added.clone(), format!("let {name} = {call};"));
            }
        }
        any = true;
    }
    for (of, code) in new {
        edits.put(open(&file, &of)?, code);
    }
    any.then(|| edits.rendered(&(0..text.len())))
}

/// Whether the type is that of a position.
fn is_index(ty: &syn::Type) -> bool {
    type_name(ty).is_some_and(|n| n == "usize" || n.ends_with("Id"))
}

/// A function that adds something to a list and gives its place: anything, or always the same.
struct Adder {
    of: String,
    list: String,
    /// What the place is wrapped in: `RunId`.
    id: Option<String>,
    fixed: Option<String>,
    name: String,
}

impl Adder {
    fn fits(&self, p: &Place) -> bool {
        (&self.of, &self.list, &self.id) == (&p.of, &p.list, &p.id)
            && (self.fixed.is_none() || self.fixed == p.fixed)
    }
}

/// Where something is added to a list, and its place is asked for.
struct Place {
    of: String,
    /// What has the list: `self`.
    on: String,
    list: String,
    id: Option<String>,
    added: At,
    value: At,
    fixed: Option<String>,
    used: Used,
}

enum Used {
    /// All of it is one call.
    Whole(At),
    /// The next statement is `let id = place;`.
    Next(At),
    /// A statement after it asks for the place, which can have the name before that.
    Later {
        place: At,
        name: Option<String>,
        /// Whether what has the list is lent to a call there.
        lent: bool,
    },
}

/// The function, if that is what it does.
fn adder(of: &str, sig: &syn::Signature, block: &Block) -> Option<Adder> {
    let [Stmt::Expr(add, Some(_)), Stmt::Expr(place, None)] = &block.stmts[..] else { return None };
    let (on, list, value) = pushed(add)?;
    let (from, of_list, id) = last_place(place)?;
    if on != "self" || (&on, &list) != (&from, &of_list) {
        return None;
    }
    let fixed = match &sig.inputs.iter().collect::<Vec<_>>()[..] {
        [syn::FnArg::Receiver(_)] => Some(fixed(value)?),
        [syn::FnArg::Receiver(_), syn::FnArg::Typed(p)] => {
            let Pat::Ident(name) = &*p.pat else { return None };
            is_name(value, &name.ident.to_string()).then_some(())?;
            None
        }
        _ => return None,
    };
    Some(Adder { of: of.to_string(), list, id, fixed, name: sig.ident.to_string() })
}

/// `self`, `runs` and the value of `self.runs.push(value)`.
fn pushed(e: &Expr) -> Option<(String, String, &Expr)> {
    let Expr::MethodCall(m) = e else { return None };
    if m.method != "push" || m.args.len() != 1 {
        return None;
    }
    let (on, list) = list_of(&m.receiver)?;
    Some((on, list, &m.args[0]))
}

/// `self` and `runs` of `self.runs`.
fn list_of(e: &Expr) -> Option<(String, String)> {
    let Expr::Field(f) = e else { return None };
    let (Expr::Path(p), syn::Member::Named(list)) = (&*f.base, &f.member) else { return None };
    Some((p.path.get_ident()?.to_string(), list.to_string()))
}

/// `self`, `runs` and `RunId` of `RunId(self.runs.len() - 1)`.
fn last_place(e: &Expr) -> Option<(String, String, Option<String>)> {
    if let Expr::Call(c) = e
        && let (Expr::Path(id), 1) = (&*c.func, c.args.len())
    {
        let id = id.path.get_ident()?.to_string();
        let (on, list, None) = last_place(&c.args[0])? else { return None };
        return (id != "Some").then_some((on, list, Some(id)));
    }
    let Expr::Binary(b) = e else { return None };
    let Expr::MethodCall(len) = &*b.left else { return None };
    let one =
        matches!(&*b.right, Expr::Lit(l) if matches!(&l.lit, syn::Lit::Int(n) if n.base10_digits() == "1"));
    if !matches!(b.op, BinOp::Sub(_)) || !one || len.method != "len" {
        return None;
    }
    let (on, list) = list_of(&len.receiver)?;
    Some((on, list, None))
}

/// The code of a value that is the same wherever it is made, with nothing in it: `Vec::new()`.
fn fixed(e: &Expr) -> Option<String> {
    let Expr::Call(c) = e else { return None };
    let Expr::Path(p) = &*c.func else { return None };
    let last = p.path.segments.last()?;
    let plain = c.args.is_empty() && (last.ident == "new" || last.ident == "default");
    plain.then(|| e.to_token_stream().to_string().replace(" :: ", "::").replace(" ()", "()"))
}

/// The places of a function.
struct Places<'a> {
    of: &'a str,
    sig: &'a syn::Signature,
    /// How often its code has each name.
    words: HashMap<String, usize>,
    all: Vec<Place>,
}

impl Places<'_> {
    /// The type of what has the list, if it can be added to there.
    fn type_of(&self, on: &str) -> Option<String> {
        self.sig.inputs.iter().find_map(|p| match p {
            syn::FnArg::Receiver(_) if on == "self" => Some(self.of.to_string()),
            syn::FnArg::Typed(p) => match (&*p.pat, &*p.ty) {
                (Pat::Ident(name), syn::Type::Reference(ty)) if name.ident == on => type_name(&ty.elem),
                _ => None,
            },
            _ => None,
        })
    }

    fn at(&self, b: &Block, i: usize) -> Option<Place> {
        let Stmt::Expr(add, Some(_)) = &b.stmts[i] else { return None };
        let (on, list, value) = pushed(add)?;
        let of = self.type_of(&on)?;
        let next = i + 1;
        let asked = |s: &Stmt| {
            let mut asked =
                Asked { on: &on, list: &list, places: Vec::new(), first: None, times: 0, lent: false };
            asked.visit_stmt(s);
            asked
        };
        let (k, there) = (next..b.stmts.len()).map(|k| (k, asked(&b.stmts[k]))).find(|(_, a)| a.times > 0)?;
        let (place, id, lent) = there.places.first()?.clone();
        // What else is added there comes later.
        if there.first.is_some_and(|first| first < place.start) {
            return None;
        }
        let fixed = fixed(value);
        let used = match &b.stmts[k] {
            // `self.runs.push(run); self.runs.len() - 1`
            Stmt::Expr(e, None) if k == next && at(e) == place => Used::Whole(at(add).start..place.end),
            // `self.runs.push(run); let id = self.runs.len() - 1;`
            Stmt::Local(l) if k == next && l.init.as_ref().is_some_and(|i| at(&*i.expr) == place) => {
                Used::Next(place)
            }
            _ => {
                let again = b.stmts[k + 1..].iter().any(|s| !asked(s).places.is_empty());
                if again || there.places.len() > 1 && fixed.is_none() {
                    return None;
                }
                let name = singular(&list);
                let free = !self.words.contains_key(&name) && syn::parse_str::<syn::Ident>(&name).is_ok();
                Used::Later { place, name: free.then_some(name), lent }
            }
        };
        Some(Place { of, on, list, id, added: at(&b.stmts[i]), value: at(value), fixed, used })
    }
}

impl<'a> Visit<'a> for Places<'_> {
    fn visit_block(&mut self, b: &'a Block) {
        // What is within the statements comes first.
        visit::visit_block(self, b);
        let found: Vec<Place> = (0..b.stmts.len()).filter_map(|i| self.at(b, i)).collect();
        self.all.extend(found);
    }

    fn visit_expr(&mut self, e: &'a Expr) {
        visit::visit_expr(self, e);
        // `{ self.runs.push(run); self.runs.len() - 1 }` as a value goes with its braces.
        if let Expr::Block(b) = e
            && b.label.is_none()
            && b.block.stmts.len() == 2
            && let Some(Place { used: Used::Whole(part), .. }) = self.all.last_mut()
            && at(&b.block.stmts[0]).start == part.start
        {
            *part = at(e);
        }
    }

    fn visit_expr_if(&mut self, i: &'a syn::ExprIf) {
        self.visit_expr(&i.cond);
        self.visit_block(&i.then_branch);
        match i.else_branch.as_ref().map(|(_, e)| &**e) {
            // It keeps them.
            Some(Expr::Block(b)) => self.visit_block(&b.block),
            Some(e) => self.visit_expr(e),
            None => {}
        }
    }

    fn visit_arm(&mut self, a: &'a syn::Arm) {
        match &*a.body {
            Expr::Block(b) => self.visit_block(&b.block),
            e => self.visit_expr(e),
        }
    }
}

/// Where a statement asks for the last place of a list, once each time that it runs.
struct Asked<'n> {
    on: &'n str,
    list: &'n str,
    /// With whether what has the list is lent to a call around it.
    places: Vec<(At, Option<String>, bool)>,
    lent: bool,
    /// Where it has the list for something else first, and how often it has it.
    first: Option<usize>,
    times: usize,
}

impl Asked<'_> {
    fn is_lent(&self, e: &Expr) -> bool {
        match e {
            Expr::Reference(r) => is_name(&r.expr, self.on),
            e => is_name(e, self.on),
        }
    }
}

impl<'a> Visit<'a> for Asked<'_> {
    fn visit_expr(&mut self, e: &'a Expr) {
        if let Some((on, list, id)) = last_place(e)
            && (on.as_str(), list.as_str()) == (self.on, self.list)
        {
            self.places.push((at(e), id, self.lent));
            self.times += 1;
            return;
        }
        if list_of(e).is_some_and(|(on, list)| (on.as_str(), list.as_str()) == (self.on, self.list)) {
            self.first = self.first.or(Some(at(e).start));
            self.times += 1;
        }
        match e {
            Expr::Closure(_) | Expr::ForLoop(_) | Expr::While(_) | Expr::Loop(_) => {
                // Not once: it is no place that something else can take.
                let known = self.places.len();
                visit::visit_expr(self, e);
                if self.places.len() > known {
                    self.places.truncate(known);
                    self.first = self.first.or(Some(at(e).start));
                }
            }
            Expr::MethodCall(m)
                if is_name(&m.receiver, self.on) || m.args.iter().any(|a| self.is_lent(a)) =>
            {
                let before = std::mem::replace(&mut self.lent, true);
                visit::visit_expr(self, e);
                self.lent = before;
            }
            _ => visit::visit_expr(self, e),
        }
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).unwrap_or_default().iter().for_each(|a| self.visit_expr(a));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORLD: &str = "struct World {\nruns: Vec<Run>,\nhits: Vec<Vec<i32>>,\n}\n\nimpl World {\nfn new() -> Self {\n\
                         Self { runs: Vec::new(), hits: Vec::new() }\n}\n}\n";
    const ADD: &str = "fn add(&mut self, run: Run) -> RunId {\nself.runs.push(run);\n\
                       RunId(self.runs.len() - 1)\n}\n";

    fn whole(functions: &str) -> String {
        format!("{WORLD}\nimpl World {{\n{functions}}}\n")
    }

    #[test]
    fn what_has_a_function_uses_it() {
        let text = "fn start(&mut self, n: i32) -> RunId {\nself.runs.push(Run::new(n));\n\
                    let id = RunId(self.runs.len() - 1);\nself.runs[id].step();\nid\n}\n\
                    fn again(&mut self, n: i32) -> RunId {\nself.runs.push(Run::new(n));\n\
                    RunId(self.runs.len() - 1)\n}\n\
                    fn later(&mut self, n: i32) {\nself.runs.push(Run::new(n));\nlet left = n - 1;\n\
                    self.go(left, RunId(self.runs.len() - 1));\n}\n";
        let new = "fn start(&mut self, n: i32) -> RunId {\nlet id = self.add(Run::new(n));\n\
                   self.runs[id].step();\nid\n}\n\
                   fn again(&mut self, n: i32) -> RunId {\nself.add(Run::new(n))\n}\n\
                   fn later(&mut self, n: i32) {\nlet run = self.add(Run::new(n));\nlet left = n - 1;\n\
                   self.go(left, run);\n}\n";
        assert_eq!(adders(&whole(&format!("{ADD}{text}"))), Some(whole(&format!("{ADD}{new}"))));
        assert_eq!(adders(&whole(text)), None);
    }

    #[test]
    fn what_is_often_added_gets_a_function() {
        let text = "fn start(&mut self) {\nself.hits.push(Vec::new());\n\
                    let run = Run { hits: self.hits.len() - 1, old: { self.hits.push(Vec::new()); self.hits.len() - 1 } };\n\
                    self.go(run);\n}\n\
                    fn pick(&mut self, by: i32) -> usize {\nmatch by {\n1 => {\nself.hits.push(Vec::new());\n\
                    self.hits.len() - 1\n}\n_ => 0,\n}\n}\n";
        let new = "fn start(&mut self) {\n\
                   let run = Run { hits: self.add_hit(), old: self.add_hit() };\nself.go(run);\n}\n\
                   fn pick(&mut self, by: i32) -> usize {\nmatch by {\n1 => {\nself.add_hit()\n}\n_ => 0,\n}\n}\n";
        let done = adders(&whole(text)).expect("three of them");
        assert!(done.ends_with(&whole(new)[WORLD.len()..]), "{done}");
        let own = "fn add_hit(&mut self) -> usize {\nself.hits.push(Vec::new());\nself.hits.len() - 1\n}";
        assert!(done.contains(own), "{done}");
    }

    #[test]
    fn the_function_is_called_as_the_position_is() {
        let world = "type HitsId = usize;\n\nstruct World {\nall_hits: Vec<Vec<i32>>,\n}\n\nstruct Run {\nhits: HitsId,\n}\n\n";
        let text = "fn start(&mut self) {\nself.go({ self.all_hits.push(Vec::new()); self.all_hits.len() - 1 });\n\
                    self.go({ self.all_hits.push(Vec::new()); self.all_hits.len() - 1 });\n\
                    self.go({ self.all_hits.push(Vec::new()); self.all_hits.len() - 1 });\n}\n";
        let done = adders(&format!("{world}impl World {{\n{text}}}\n")).expect("three of them");
        assert!(
            done.contains("fn add_hits(&mut self) -> HitsId {\nself.all_hits.push(Vec::new());"),
            "{done}"
        );
        assert_eq!(done.matches("self.go(self.add_hits());").count(), 3, "{done}");
    }

    #[test]
    fn a_call_that_is_lent_all_gets_a_name() {
        let add = "fn add(&mut self) -> usize {\nself.hits.push(Vec::new());\nself.hits.len() - 1\n}\n";
        let of = |body: &str| whole(&format!("{add}fn f(&mut self, n: i32) {{\n{body}\n}}\n"));
        assert_eq!(
            adders(&of("self.hits.push(Vec::new());\nself.go(n, self.hits.len() - 1);")),
            Some(of("let hit = self.add();\nself.go(n, hit);"))
        );
    }

    #[test]
    fn what_is_not_the_place_of_that_one() {
        for body in [
            // For each of them.
            "self.runs.push(Run::new(n));\nfor i in 0..n {\nself.go(i, RunId(self.runs.len() - 1));\n}",
            "self.runs.push(Run::new(n));\nself.runs.push(Run::new(1));\nself.go(n, RunId(self.runs.len() - 1), RunId(self.runs.len() - 1));",
            "self.runs.push(Run::new(n));\nself.go(n, self.runs.len() - 1);",
        ] {
            let text = whole(&format!("{ADD}fn f(&mut self, n: i32) {{\n{body}\n}}\n"));
            assert_eq!(adders(&text), None, "{body}");
        }
    }
}
