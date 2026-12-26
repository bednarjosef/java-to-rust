//! What a call is given is worked out before what it is called on is borrowed: where rustc finds a
//! borrow in the way, a part of the statement gets a name of its own before it.

use super::edits::{At, Edits, at};
use super::syntax::{
    all_functions, arguments, first_in, goes_first, is_assignment, is_name, names_in, parsed, still,
    type_name,
};
use crate::visit::{self, Visit};
use hashbrown::{HashMap, HashSet};
use quote::ToTokens;
use syn::Expr;

/// Where rustc complains: the place itself, and the others that it names.
pub type Places = Vec<(usize, usize)>;

/// The program with a part worked out before for each of the complaints, if that can be done for all.
pub fn settled(text: &str, complaints: &[Places]) -> Option<String> {
    let file = parsed(text)?;
    let mut edits = Edits::new(text);
    // The names of each function where one is added.
    let mut words: HashMap<usize, HashSet<String>> = HashMap::new();
    let mut done: Vec<At> = Vec::new();
    let mut texts = Texts::default();
    texts.visit_file(&file);
    for places in complaints {
        let place = places.first()?;
        let mut find = Find { place: place.0..place.1, stands: None, calls: Vec::new(), after: &[] };
        find.visit_file(&file);
        let stands = find.stands?;
        if let Some(copy) = copied(text, find.after, places) {
            let start = at(&find.after[0]).start;
            if !done.iter().any(|d| d.start <= start && start <= d.end) {
                edits.put(start..start, format!("let {0} = *{0};\n", copy.name));
                copy.stars.into_iter().for_each(|star| edits.put(star, ""));
                done.push(start..at(find.after.last()?).end);
            }
            continue;
        }
        // What is written before the change shows what was there: a copy of that.
        let mut given =
            Given { place: place.0..place.1, places, texts: &texts, shown: Vec::new(), lent: false };
        given.visit_file(&file);
        if given.lent {
            return None;
        }
        if !given.shown.is_empty() {
            for shown in given.shown.iter().filter(|s| !done.contains(s)) {
                edits.put(shown.end..shown.end, ".clone()");
            }
            done.extend(given.shown);
            continue;
        }
        let part = part_of(&stands, &find.calls, places)?;
        // What it gives is wanted, not whether there was a failure.
        let mut whole = Whole { part: &part, found: None };
        match stands {
            Stands::Statement(s) => whole.visit_stmt(s),
            Stands::Alone(e) => whole.visit_expr(e),
        }
        let part = whole.found.filter(|w| !stands.is_all(w)).unwrap_or(part);
        // One that is done, or that is in one that is, can settle this one, too.
        if done.iter().any(|d| d.start < part.end && part.start < d.end) {
            continue;
        }
        if done.iter().any(|d| stands.at().start <= d.start && d.end <= stands.at().end) {
            continue;
        }
        let base = name_for(&file, &find.calls, &part);
        let (_, _, sig, block) =
            all_functions(&file).find(|(_, _, _, b)| at(*b).start <= part.start && part.end <= at(*b).end)?;
        let words = words.entry(at(block).start).or_insert_with(|| {
            let mut words = HashSet::new();
            names_in(sig.to_token_stream(), &mut words);
            names_in(block.to_token_stream(), &mut words);
            words
        });
        let mut name = base.clone();
        let mut n = 2;
        while !words.insert(name.clone()) {
            name = format!("{base}{n}");
            n += 1;
        }
        let line = format!("let {name} = {};\n", &text[part.clone()]);
        edits.instead(part.clone(), name);
        let whole = stands.at();
        match stands {
            Stands::Statement(_) => edits.put(whole.start..whole.start, line),
            Stands::Alone(_) => {
                edits.put(whole.start..whole.start, format!("{{\n{line}"));
                edits.put(whole.end..whole.end, "\n}");
            }
        }
        done.push(part);
    }
    (!done.is_empty()).then(|| edits.rendered(&(0..text.len())))
}

/// The names of fields that hold a text.
#[derive(Default)]
struct Texts(HashSet<String>);

impl Visit<'_> for Texts {
    fn visit_item_struct(&mut self, s: &syn::ItemStruct) {
        for f in &s.fields {
            let mut words = HashSet::new();
            names_in(f.ty.to_token_stream(), &mut words);
            if words.contains("String") || words.contains("str") {
                self.0.extend(f.ident.as_ref().map(ToString::to_string));
            }
        }
    }
}

/// Finds what the call or the text around the place gets before what is at the place, among what the
/// complaint names: working that out first would change it.
struct Given<'p> {
    place: At,
    places: &'p Places,
    texts: &'p Texts,
    /// The places in a text that is put together.
    shown: Vec<At>,
    /// Whether a function gets a text of a field.
    lent: bool,
}

impl Given<'_> {
    fn before<'e>(&self, args: impl Iterator<Item = &'e Expr>) -> Vec<&'e Expr> {
        let args: Vec<&Expr> = args.collect();
        let has = |e: &&Expr| at(*e).start <= self.place.start && self.place.end <= at(*e).end;
        let Some(n) = args.iter().position(has) else { return Vec::new() };
        let named = |e: &&Expr| self.places.iter().any(|p| at(*e).start <= p.0 && p.1 <= at(*e).end);
        args[..n].iter().copied().filter(named).collect()
    }

    /// Whether it is the text of a field that the function gets: `&self.name`, `self.name.as_str()`.
    fn lends_text(&self, e: &Expr) -> bool {
        match e {
            Expr::Reference(r) => r.mutability.is_none() && self.lends_text(&r.expr),
            Expr::MethodCall(m) => m.args.is_empty() && self.lends_text(&m.receiver),
            Expr::Field(f) => {
                matches!(&f.member, syn::Member::Named(n) if self.texts.0.contains(&n.to_string()))
            }
            _ => false,
        }
    }
}

impl Visit<'_> for Given<'_> {
    fn visit_expr_call(&mut self, c: &syn::ExprCall) {
        // `&self.list` is the list itself, whatever happens to it.
        self.lent |= self.before(c.args.iter()).iter().any(|e| self.lends_text(e));
        visit::visit_expr_call(self, c);
    }

    fn visit_expr_method_call(&mut self, c: &syn::ExprMethodCall) {
        self.lent |= self.before(c.args.iter()).iter().any(|e| self.lends_text(e));
        visit::visit_expr_method_call(self, c);
    }

    fn visit_macro(&mut self, m: &syn::Macro) {
        let args: Vec<&Expr> = arguments(m).into_iter().flatten().collect();
        self.shown.extend(self.before(args.iter().copied()).into_iter().filter(|e| still(e)).map(at));
        args.into_iter().for_each(|a| self.visit_expr(a));
    }
}

/// Finds `part?` and `part.unwrap()`.
struct Whole<'a> {
    part: &'a At,
    found: Option<At>,
}

impl Visit<'_> for Whole<'_> {
    fn visit_expr(&mut self, e: &Expr) {
        let inner = match e {
            Expr::Try(t) => Some(&t.expr),
            Expr::MethodCall(c) if c.method == "unwrap" => Some(&c.receiver),
            _ => None,
        };
        if inner.is_some_and(|i| at(&**i) == *self.part) {
            self.found = Some(at(e));
        }
        visit::visit_expr(self, e);
    }

    fn visit_macro(&mut self, m: &syn::Macro) {
        arguments(m).into_iter().flatten().for_each(|a| self.visit_expr(a));
    }
}

/// What a line can stand before.
#[derive(Clone, Copy)]
enum Stands<'a> {
    Statement(&'a syn::Stmt),
    /// The whole of an arm, or of a closure.
    Alone(&'a Expr),
}

impl Stands<'_> {
    fn at(&self) -> At {
        match self {
            Stands::Statement(s) => at(*s),
            Stands::Alone(e) => at(*e),
        }
    }

    /// Whether there is nothing else to it but the part, and a name for that.
    fn is_all(&self, part: &At) -> bool {
        match self {
            Stands::Statement(syn::Stmt::Local(l)) => l.init.as_ref().is_some_and(|i| at(&*i.expr) == *part),
            Stands::Statement(syn::Stmt::Expr(e, _)) => at(e) == *part,
            _ => self.at() == *part,
        }
    }

    fn has_first(&self, part: &At) -> bool {
        match self {
            Stands::Statement(s) => goes_first(s, part),
            Stands::Alone(e) => first_in(e, part),
        }
    }
}

/// A borrowed number that is only looked at from here on, but is looked at when something else is
/// borrowed: a copy of it does as well.
struct Copied {
    name: String,
    /// The `*`s before it.
    stars: Vec<At>,
}

fn copied(text: &str, after: &[syn::Stmt], places: &Places) -> Option<Copied> {
    let end = at(after.first()?).end;
    // It is looked at after the statement, too.
    let start = at(&after[0]).start;
    let later = places.iter().find(|p| **p != places[0] && p.0 >= start)?;
    let name = text[later.0..later.1].trim_start_matches('*').to_string();
    if name.is_empty() || !name.chars().all(|c| c.is_alphanumeric() || c == '_') || name == "self" {
        return None;
    }
    let mut looks = Looks { name: &name, stars: Vec::new(), times: 0, last: 0 };
    after.iter().for_each(|s| looks.visit_stmt(s));
    let Looks { stars, times, last, .. } = looks;
    (times > 0 && stars.len() == times && last >= end).then_some(Copied { name, stars })
}

struct Looks<'n> {
    name: &'n str,
    stars: Vec<At>,
    times: usize,
    last: usize,
}

impl Visit<'_> for Looks<'_> {
    fn visit_expr_unary(&mut self, u: &syn::ExprUnary) {
        if let syn::UnOp::Deref(star) = &u.op
            && is_name(&u.expr, self.name)
        {
            self.stars.push(at(star));
        }
        visit::visit_expr_unary(self, u);
    }

    fn visit_expr_path(&mut self, p: &syn::ExprPath) {
        if p.path.is_ident(self.name) {
            self.times += 1;
            self.last = self.last.max(at(p).start);
        }
    }

    fn visit_expr_assign(&mut self, a: &syn::ExprAssign) {
        self.changed(&a.left);
        visit::visit_expr_assign(self, a);
    }

    fn visit_expr_binary(&mut self, b: &syn::ExprBinary) {
        if is_assignment(&b.op) {
            self.changed(&b.left);
        }
        visit::visit_expr_binary(self, b);
    }

    fn visit_macro(&mut self, m: &syn::Macro) {
        match arguments(m) {
            Some(args) => args.into_iter().for_each(|a| self.visit_expr(a)),
            None => self.times += 1,
        }
    }
}

impl Looks<'_> {
    /// One that is changed is none that a copy stands for.
    fn changed(&mut self, place: &Expr) {
        if matches!(place, Expr::Unary(u) if is_name(&u.expr, self.name)) {
            self.times += 1;
        }
    }
}

/// The part to work out before: something that the innermost call around the place is given and that
/// the complaint names, or else that call itself.
fn part_of(stands: &Stands, calls: &[&Expr], places: &Places) -> Option<At> {
    let within = |e: &Expr, (a, b): &(usize, usize)| at(e).start <= *a && *b <= at(e).end;
    for c in calls.iter().rev() {
        let args = match c {
            Expr::MethodCall(m) => &m.args,
            Expr::Call(f) => &f.args,
            _ => continue,
        };
        let named = args.iter().filter(|a| !still(a) && places.iter().any(|p| within(a, p)));
        for a in named {
            let a = match a {
                Expr::Reference(r) if r.mutability.is_none() => &r.expr,
                a => a,
            };
            if stands.has_first(&at(a)) {
                return Some(at(a));
            }
        }
        if !stands.is_all(&at(*c)) && stands.has_first(&at(*c)) {
            return Some(at(*c));
        }
    }
    None
}

/// What the part is called: as the function calls it that is given it, or after what gives it.
fn name_for(file: &syn::File, calls: &[&Expr], part: &At) -> String {
    let function = |name: &str| all_functions(file).find(|(_, _, sig, _)| sig.ident == name);
    for c in calls.iter().rev() {
        // What is taken out is called after what gives it.
        let mut from = *c;
        while let Expr::MethodCall(m) = from
            && ["unwrap", "expect", "copied", "cloned"].iter().any(|n| m.method == n)
            && matches!(&*m.receiver, Expr::MethodCall(_) | Expr::Call(_))
        {
            from = &m.receiver;
        }
        let (name, args) = match from {
            Expr::MethodCall(m) => (m.method.to_string(), &m.args),
            Expr::Call(f) => (called(&f.func), &f.args),
            _ => continue,
        };
        // The value of one that can fail, too.
        if at(*c) == *part || at(*c).start == part.start && at(*c).end + 1 == part.end {
            let given = function(&name).and_then(|(_, _, sig, _)| match &sig.output {
                syn::ReturnType::Type(_, ty) => noun_of(ty),
                syn::ReturnType::Default => None,
            });
            return given.unwrap_or_else(|| noun(&name));
        }
        let place = args.iter().position(|a| at(a).start <= part.start && part.end <= at(a).end);
        let Some(place) = place else { continue };
        let params = function(&name).map(|(_, _, sig, _)| {
            let typed = sig.inputs.iter().filter_map(|p| match p {
                syn::FnArg::Typed(t) => Some(t.pat.to_token_stream().to_string()),
                syn::FnArg::Receiver(_) => None,
            });
            typed.collect::<Vec<_>>()
        });
        if let Some(name) = params.and_then(|p| p.get(place).cloned())
            && name.chars().all(|c| c.is_alphanumeric() || c == '_')
        {
            return name;
        }
        return "given".to_string();
    }
    "given".to_string()
}

fn called(f: &Expr) -> String {
    match f {
        Expr::Path(p) => p.path.segments.last().map(|s| s.ident.to_string()).unwrap_or_default(),
        _ => String::new(),
    }
}

/// A name after the type: `account` for an `Option<AccountId>`.
fn noun_of(ty: &syn::Type) -> Option<String> {
    let syn::Type::Path(p) = ty else { return None };
    let last = p.path.segments.last()?;
    if let syn::PathArguments::AngleBracketed(args) = &last.arguments {
        let wraps = last.ident == "Option" || last.ident == "Result";
        let first = args.args.iter().find_map(|a| match a {
            syn::GenericArgument::Type(t) => Some(t),
            _ => None,
        });
        return first.filter(|_| wraps).and_then(noun_of);
    }
    let name = type_name(ty)?;
    let id = name.strip_suffix("Id").filter(|n| !n.is_empty());
    let own = !matches!(name.as_str(), "String" | "Self") && name.starts_with(char::is_uppercase);
    own.then(|| super::snake(id.unwrap_or(&name)))
}

/// A name after the function that gives it.
fn noun(function: &str) -> String {
    let verbs = ["get_", "new_", "add_", "make_", "create_", "find_", "next_", "read_", "take_", "to_"];
    let rest = verbs.iter().find_map(|v| function.strip_prefix(v)).filter(|r| !r.is_empty());
    match (rest, function) {
        (Some(rest), _) => rest.to_string(),
        (None, "get" | "find" | "new" | "take" | "poll" | "remove") => "found".to_string(),
        (None, other) => other.trim_start_matches("r#").to_string(),
    }
}

/// Finds what stands around a place, and the calls between them.
struct Find<'a> {
    place: At,
    stands: Option<Stands<'a>>,
    calls: Vec<&'a Expr>,
    /// The statement with the place, and those of its block that come after it.
    after: &'a [syn::Stmt],
}

impl<'a> Find<'a> {
    fn has(&self, part: &At) -> bool {
        part.start <= self.place.start && self.place.end <= part.end
    }

    fn stand(&mut self, stands: Stands<'a>) {
        self.stands = Some(stands);
        self.calls.clear();
    }
}

impl<'a> Visit<'a> for Find<'a> {
    fn visit_block(&mut self, b: &'a syn::Block) {
        if let Some(i) = b.stmts.iter().position(|s| self.has(&at(s))) {
            self.after = &b.stmts[i..];
        }
        visit::visit_block(self, b);
    }

    fn visit_stmt(&mut self, s: &'a syn::Stmt) {
        if self.has(&at(s)) {
            self.stand(Stands::Statement(s));
            visit::visit_stmt(self, s);
        }
    }

    fn visit_arm(&mut self, a: &'a syn::Arm) {
        if self.has(&at(&*a.body)) && !matches!(&*a.body, Expr::Block(_)) {
            self.stand(Stands::Alone(&a.body));
        }
        visit::visit_arm(self, a);
    }

    fn visit_expr_closure(&mut self, c: &'a syn::ExprClosure) {
        if self.has(&at(&*c.body)) && !matches!(&*c.body, Expr::Block(_)) {
            self.stand(Stands::Alone(&c.body));
        }
        visit::visit_expr_closure(self, c);
    }

    fn visit_expr(&mut self, e: &'a Expr) {
        if self.has(&at(e)) {
            if matches!(e, Expr::MethodCall(_) | Expr::Call(_)) {
                self.calls.push(e);
            }
            visit::visit_expr(self, e);
        }
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        for a in arguments(m).into_iter().flatten() {
            self.visit_expr(a);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at_all(text: &str, marks: &[&str]) -> Places {
        marks.iter().map(|m| text.find(m).map(|n| (n, n + m.len())).expect("it is there")).collect()
    }

    #[test]
    fn a_call_in_an_index() {
        let text = "impl Bank {\nfn find(&self, n: &str) -> Result<AccountId, Error> { todo!() }\n\
                    fn pay(&mut self) -> Result<(), Error> {\nself.accounts[self.find(\"a\")?.0].take(1)\n}\n}\n";
        let new = settled(text, &[at_all(text, &["self.find(\"a\")"])]).expect("there is a way");
        assert!(new.contains("let account = self.find(\"a\")?;\nself.accounts[account.0].take(1)"), "{new}");
    }

    #[test]
    fn what_is_shown_before_a_change() {
        let text = "struct Log { name: String, n: i32 }\nimpl Log {\nfn next(&mut self) -> i32 { todo!() }\n\
                    fn a(&mut self) {\nprintln!(\"{} {}\", self.name, self.next());\n}\n\
                    fn b(&mut self) {\nnote(&self.name, self.next());\n}\n}\n";
        let place = |within: &str, what: &str| {
            let from = text.find(within).expect("it is there");
            let at = from + text[from..].find(what).expect("it is there");
            (at, at + what.len())
        };
        let shown = vec![place("fn a", "self.next()"), place("fn a", "self.name")];
        let new = settled(text, &[shown]).expect("there is a way");
        assert!(new.contains("println!(\"{} {}\", self.name.clone(), self.next());"), "{new}");
        let given = vec![place("fn b", "self.next()"), place("fn b", "&self.name")];
        assert!(settled(text, &[given]).is_none());
    }

    #[test]
    fn a_copy_of_a_number() {
        let text = "fn f(&mut self) {\nif let Some(n) = &mut self.n {\n*n += 1;\nself.note(&line(*n));\n\
                    if *n == 2 { return; }\n}\n}\n";
        let text = &format!("impl Queue {{\n{text}}}\n");
        let mut places = at_all(text, &["self.note(", "*n == 2"]);
        places[1].1 = places[1].0 + 2;
        let new = settled(text, &[places]).expect("there is a way");
        assert!(new.contains("*n += 1;\nlet n = *n;\nself.note(&line(n));\nif n == 2 {"), "{new}");
    }

    #[test]
    fn an_argument_in_an_arm() {
        let text = "impl Queue {\nfn note(&mut self, line: &str) {}\nfn run(&mut self, h: H) {\n\
                    match &mut self.handlers[0] {\nH::A { prefix } => self.note(&format!(\"{}\", *prefix)),\n}\n}\n}\n";
        let places = at_all(text, &["self.note(&", "*prefix"]);
        let new = settled(text, &[places]).expect("there is a way");
        assert!(new.contains("=> {\nlet line = format!(\"{}\", *prefix);\nself.note(&line)\n}"), "{new}");
    }
}
