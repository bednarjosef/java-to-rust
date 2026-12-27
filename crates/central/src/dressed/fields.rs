//! An object is written with its parts in the order in which its type has them.

use crate::generate::edits::{Edits, at};
use crate::generate::syntax::{all_fields, arguments, names_in, parsed, times_alone};
use crate::visit::{self, Visit};
use hashbrown::{HashMap, HashSet};
use quote::ToTokens;
use syn::{Expr, FieldValue, Fields, Pat, Stmt};

/// The program with such objects, if there are others.
pub fn in_order(text: &str) -> Option<String> {
    let file = parsed(text)?;
    let named = all_fields(&file).filter_map(|(name, fields)| match fields {
        Fields::Named(f) => {
            let names = f.named.iter().filter_map(|f| f.ident.as_ref().map(ToString::to_string));
            Some((name, names.collect()))
        }
        _ => None,
    });
    let known = named.collect();
    let mut objects = Objects { edits: Edits::new(text), known, own: String::new(), found: false };
    objects.visit_file(&file);
    objects.found.then(|| objects.edits.rendered(&(0..text.len())))
}

/// The program without names for numbers and the like that only say which part of an object they are:
/// `Clock { hour: 0 }` for `let hour = 0; Clock { hour }`.
pub fn direct(text: &str) -> Option<String> {
    let file = parsed(text)?;
    let mut lets = Lets { edits: Edits::new(text), found: false };
    lets.visit_file(&file);
    lets.found.then(|| lets.edits.rendered(&(0..text.len())))
}

struct Lets<'t> {
    edits: Edits<'t>,
    found: bool,
}

impl<'a> Visit<'a> for Lets<'_> {
    fn visit_block(&mut self, b: &'a syn::Block) {
        for (i, s) in b.stmts.iter().enumerate() {
            let Stmt::Local(l) = s else { continue };
            let (Pat::Ident(name), Some(init)) = (&l.pat, &l.init) else { continue };
            let bare = |e: &Expr| matches!(e, Expr::Lit(_));
            let simple = bare(&init.expr) || matches!(&*init.expr, Expr::Unary(u) if bare(&u.expr));
            if name.mutability.is_some() || !simple {
                continue;
            }
            let rest = &b.stmts[i + 1..];
            let times: usize = rest.iter().map(|s| times_alone(s.to_token_stream(), &name.ident)).sum();
            let mut short = Shorthand { name: &name.ident, found: None };
            rest.iter().for_each(|s| short.visit_stmt(s));
            if let (1, Some(field)) = (times, short.found) {
                let value = self.edits.text(&at(&init.expr)).to_string();
                self.edits.put(at(field), format!("{}: {value}", name.ident));
                self.edits.without(at(s));
                self.found = true;
            }
        }
        visit::visit_block(self, b);
    }
}

/// Finds the part of an object that has the name and the value of a variable.
struct Shorthand<'n, 'a> {
    name: &'n syn::Ident,
    found: Option<&'a FieldValue>,
}

impl<'a> Visit<'a> for Shorthand<'_, 'a> {
    fn visit_field_value(&mut self, f: &'a FieldValue) {
        if f.colon_token.is_none() && matches!(&f.member, syn::Member::Named(n) if n == self.name) {
            self.found = Some(f);
        }
        visit::visit_field_value(self, f);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).into_iter().flatten().for_each(|e| self.visit_expr(e));
    }
}

struct Objects<'t> {
    edits: Edits<'t>,
    /// The parts of each type.
    known: HashMap<String, Vec<String>>,
    /// The type that `Self` is.
    own: String,
    found: bool,
}

/// How the value of a part can be moved among the others.
#[derive(PartialEq, Eq)]
enum Way {
    /// It is the same wherever it is worked out.
    Constant,
    /// It only looks at what it names, or takes it.
    Looks,
    Does,
}

fn way(e: &Expr) -> Way {
    const LOOKS: [&str; 9] =
        ["as_str", "clone", "cloned", "copied", "is_empty", "len", "to_owned", "to_string", "to_vec"];
    let all = |parts: &mut dyn Iterator<Item = &Expr>| {
        parts.map(way).fold(Way::Constant, |a, b| match (a, b) {
            (Way::Does, _) | (_, Way::Does) => Way::Does,
            (Way::Constant, Way::Constant) => Way::Constant,
            _ => Way::Looks,
        })
    };
    match e {
        Expr::Lit(_) => Way::Constant,
        Expr::Path(p) if p.path.segments.len() > 1 => Way::Constant,
        Expr::Path(p) => {
            let name = p.path.segments[0].ident.to_string();
            if name.starts_with(char::is_uppercase) { Way::Constant } else { Way::Looks }
        }
        Expr::Field(f) => all(&mut std::iter::once(&*f.base)),
        Expr::Paren(p) => way(&p.expr),
        Expr::Cast(c) => way(&c.expr),
        Expr::Reference(r) if r.mutability.is_none() => way(&r.expr),
        Expr::Unary(u) => way(&u.expr),
        Expr::Binary(b) if !crate::generate::syntax::is_assignment(&b.op) => {
            all(&mut [&*b.left, &*b.right].into_iter())
        }
        Expr::Array(a) => all(&mut a.elems.iter()),
        Expr::Tuple(t) => all(&mut t.elems.iter()),
        Expr::Repeat(r) => all(&mut [&*r.expr, &*r.len].into_iter()),
        Expr::Closure(_) => Way::Looks,
        Expr::Struct(s) => all(&mut s.fields.iter().map(|f| &f.expr).chain(s.rest.as_deref())),
        Expr::Macro(m) if m.mac.path.is_ident("vec") => match arguments(&m.mac) {
            Some(args) => all(&mut args.into_iter()),
            None => Way::Does,
        },
        Expr::Call(c) => {
            let Expr::Path(p) = &*c.func else { return Way::Does };
            let mut names = p.path.segments.iter().rev().map(|s| s.ident.to_string());
            let last = names.next().unwrap_or_default();
            let empty = c.args.is_empty() && ["new", "default"].contains(&last.as_str());
            let of = names.next().unwrap_or_default();
            const HOLDS: [&str; 6] = ["Box", "Cell", "Mutex", "Rc", "RefCell", "Some"];
            let holds = last == "Some" || last == "new" && HOLDS.contains(&of.as_str());
            const EMPTY: [&str; 11] = [
                "BTreeMap",
                "BTreeSet",
                "BinaryHeap",
                "FxHashMap",
                "FxHashSet",
                "HashMap",
                "HashSet",
                "IndexMap",
                "String",
                "Vec",
                "VecDeque",
            ];
            if empty && EMPTY.contains(&of.as_str()) || holds { all(&mut c.args.iter()) } else { Way::Does }
        }
        Expr::MethodCall(m) if m.args.is_empty() && LOOKS.iter().any(|l| m.method == l) => {
            match way(&m.receiver) {
                Way::Constant => Way::Constant,
                way => way,
            }
        }
        _ => Way::Does,
    }
}

impl Objects<'_> {
    fn sort(&mut self, s: &syn::ExprStruct) {
        let mut name: Vec<String> = s.path.segments.iter().map(|s| s.ident.to_string()).collect();
        if name.first().is_some_and(|n| n == "Self") {
            name[0].clone_from(&self.own);
        }
        let Some(order) = self.known.get(&name.join("::")) else { return };
        let place = |f: &FieldValue| {
            let syn::Member::Named(name) = &f.member else { return None };
            order.iter().position(|n| name == n)
        };
        let Some(places) = s.fields.iter().map(place).collect::<Option<Vec<usize>>>() else { return };
        if places.is_sorted() || self.edits.text(&at(s)).contains("//") {
            return;
        }
        let fields: Vec<&FieldValue> = s.fields.iter().collect();
        let names = |f: &FieldValue| {
            let mut names = HashSet::new();
            names_in(f.expr.to_token_stream(), &mut names);
            names
        };
        let apart = |a: &FieldValue, b: &FieldValue| match (way(&a.expr), way(&b.expr)) {
            (Way::Constant, _) | (_, Way::Constant) => true,
            (Way::Does, Way::Does) => false,
            (Way::Does, Way::Looks) if !matches!(b.expr, Expr::Path(_)) => false,
            (Way::Looks, Way::Does) if !matches!(a.expr, Expr::Path(_)) => false,
            _ => names(a).is_disjoint(&names(b)),
        };
        for i in 0..fields.len() {
            for j in i + 1..fields.len() {
                if places[i] > places[j] && !apart(fields[i], fields[j]) {
                    return;
                }
            }
        }
        let mut sorted: Vec<usize> = (0..fields.len()).collect();
        sorted.sort_by_key(|i| places[*i]);
        let texts: Vec<String> = sorted.iter().map(|i| self.edits.rendered(&at(fields[*i]))).collect();
        for (field, text) in fields.iter().zip(texts) {
            self.edits.instead(at(*field), text);
        }
        self.found = true;
    }
}

impl<'a> Visit<'a> for Objects<'_> {
    fn visit_item_impl(&mut self, i: &'a syn::ItemImpl) {
        self.own = crate::generate::syntax::type_name(&i.self_ty).unwrap_or_default();
        visit::visit_item_impl(self, i);
        self.own.clear();
    }

    fn visit_expr_struct(&mut self, s: &'a syn::ExprStruct) {
        // What is in it has been put in order before.
        visit::visit_expr_struct(self, s);
        self.sort(s);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).into_iter().flatten().for_each(|e| self.visit_expr(e));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_parts_of_an_object_come_in_the_order_of_its_type() {
        let text = "struct A {\n    n: i32,\n    all: Vec<B>,\n    name: String,\n}\n\nstruct B {\n    x: i32,\n    y: i32,\n}\n\nimpl A {\n    fn new(name: &str) -> Self {\n        Self { name: name.to_string(), all: vec![B { y: 2, x: 1 }], n: 0 }\n    }\n}\n";
        let new = text.replace(
            "Self { name: name.to_string(), all: vec![B { y: 2, x: 1 }], n: 0 }",
            "Self { n: 0, all: vec![B { x: 1, y: 2 }], name: name.to_string() }",
        );
        assert_eq!(in_order(text), Some(new));
    }

    #[test]
    fn a_number_that_is_only_a_part_has_no_other_name() {
        let text =
            "fn f() -> A {\n    let n = -1;\n    let m = 2;\n    let k = 3;\n    A { m, k: k + 1, n }\n}\n";
        assert_eq!(
            direct(text).as_deref(),
            Some("fn f() -> A {\n            let k = 3;\n    A { m: 2, k: k + 1, n: -1 }\n}\n")
        );
    }

    #[test]
    fn what_has_to_come_first_stays_there() {
        let text = "struct A {\n    n: usize,\n    all: Vec<i32>,\n}\n\nfn f(all: Vec<i32>, r: &mut R) {\n    let a = A { all, n: all.len() };\n    let b = A { all: r.list(), n: r.next() };\n}\n";
        assert_eq!(in_order(text), None);
    }
}
