//! An object knows itself which kind it is of: `self.shapes[id].is_circle()` for
//! `matches!(self.shapes[id].kind, ShapeKind::Circle(_))`, if the program asks for that again and again.

use super::edits::{At, Edits, at};
use super::snake;
use super::syntax::{all_functions, arguments, parsed, type_name};
use super::through::open;
use super::typed::Types;
use crate::visit::{self, Visit};
use hashbrown::{HashMap, HashSet};
use quote::ToTokens;
use std::collections::BTreeMap;
use syn::parse::Parse;
use syn::{Expr, Item, Pat, Token};

/// How often a question has to be asked to get a method.
const OFTEN: usize = 4;

/// How many kinds the name of a method tells of.
const KINDS: usize = 2;

/// Whether an object is of one of some kinds.
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct Question {
    /// The type of what answers, and its field that has the kind, if it is not the kind itself.
    of: String,
    field: Option<String>,
    /// The kinds, by the enum and its variants.
    kind: String,
    variants: Vec<String>,
}

struct Asked<'a> {
    question: Question,
    /// What is asked, and where it has its kind.
    of: &'a Expr,
    kind: &'a Expr,
    at: At,
}

/// The program with methods for what it asks often.
pub fn which(text: &str) -> Option<String> {
    let file = parsed(text)?;
    let look = Look { kinds: kinds(&file), types: Types::new(&file) };
    let mut all: BTreeMap<Question, Vec<Asked>> = BTreeMap::new();
    let mut methods: HashMap<Question, String> = HashMap::new();
    let mut names: HashSet<(String, String)> = HashSet::new();
    for (of, of_trait, sig, block) in all_functions(&file) {
        names.insert((of.clone(), sig.ident.to_string()));
        let mut asks = Asks { look: &look, within: &of, found: Vec::new() };
        asks.visit_block(block);
        let alone = match &block.stmts[..] {
            [syn::Stmt::Expr(e, None)] => asks.found.iter().find(|a| a.at == at(e)),
            _ => None,
        };
        if let Some(asked) = alone
            && sig.inputs.len() == 1
            && sig.receiver().is_some()
            && !of_trait
            && sig.ident.to_string().starts_with("is_")
            && asked.question.of == of
            && super::syntax::is_name(asked.of, "self")
        {
            methods.insert(asked.question.clone(), sig.ident.to_string());
            continue;
        }
        for asked in asks.found {
            all.entry(asked.question.clone()).or_default().push(asked);
        }
    }
    let mut edits = Edits::new(text);
    let mut changed = false;
    for (question, asked) in &all {
        // Where the name stands for something else, it is the kind itself that is asked.
        let kind = Question { of: question.kind.clone(), field: None, ..question.clone() };
        let both = [question, &kind];
        let known = both.into_iter().find_map(|q| Some((q, methods.get(q)?.clone())));
        let new = || {
            let kinds: Vec<String> = question.variants.iter().map(|v| snake(v)).collect();
            let name = format!("is_{}", kinds.join("_or_"));
            let free = |q: &&Question| {
                !names.contains(&(q.of.clone(), name.clone())) && look.types.field(&q.of, &name).is_none()
            };
            let worth = asked.len() >= OFTEN && question.variants.len() <= KINDS;
            let q = both.into_iter().filter(|_| worth).find(free)?;
            Some((q, name, place(&file, &q.of)?))
        };
        let (q, name) = match known {
            Some(known) => known,
            None => {
                let Some((q, name, (place, within))) = new() else { continue };
                let method = q.method(&name, &look.kinds);
                edits.put(place, if within { method } else { format!("\n\nimpl {} {{{method}}}\n", q.of) });
                names.insert((q.of.clone(), name.clone()));
                methods.insert(q.clone(), name.clone());
                (q, name)
            }
        };
        for a in asked {
            let of = if q.field.is_some() { a.of } else { a.kind };
            edits.instead(a.at.clone(), format!("{}.{name}()", edits.rendered(&at(of))));
            changed = true;
        }
    }
    changed.then(|| edits.rendered(&(0..text.len())))
}

impl Question {
    /// The method that answers.
    fn method(&self, name: &str, kinds: &Kinds) -> String {
        let of = if self.field.is_some() { &self.kind } else { "Self" };
        let one = |v: &String| match kinds[&self.kind].iter().find(|(name, _)| name == v) {
            Some((_, syn::Fields::Unnamed(_))) => format!("{of}::{v}(..)"),
            Some((_, syn::Fields::Named(_))) => format!("{of}::{v} {{ .. }}"),
            _ => format!("{of}::{v}"),
        };
        let variants: Vec<String> = self.variants.iter().map(one).collect();
        let on = self.field.as_ref().map_or("self".to_string(), |f| format!("self.{f}"));
        format!("\n\nfn {name}(&self) -> bool {{\nmatches!({on}, {})\n}}\n", variants.join(" | "))
    }
}

/// Where a new method of a type has its place, and whether that is within an `impl`.
fn place(file: &syn::File, of: &str) -> Option<(At, bool)> {
    if let Some(at) = open(file, of) {
        return Some((at, true));
    }
    file.items
        .iter()
        .find_map(|i| match i {
            Item::Struct(s) if s.ident == of && s.generics.params.is_empty() => Some(at(i).end),
            Item::Enum(e) if e.ident == of && e.generics.params.is_empty() => Some(at(i).end),
            _ => None,
        })
        .map(|end| (end..end, false))
}

/// The variants of enums, with their fields.
type Kinds = HashMap<String, Vec<(String, syn::Fields)>>;

/// The enums that have something in their variants. What is only one of several words is compared.
fn kinds(file: &syn::File) -> Kinds {
    let all = file.items.iter().filter_map(|i| match i {
        Item::Enum(e) if e.variants.iter().any(|v| !v.fields.is_empty()) => {
            let variants = e.variants.iter().map(|v| (v.ident.to_string(), v.fields.clone()));
            Some((e.ident.to_string(), variants.collect()))
        }
        _ => None,
    });
    all.collect()
}

struct Look {
    kinds: Kinds,
    types: Types,
}

impl Look {
    /// What `matches!` asks, in the functions of a type, if it is only which kind something is.
    fn asked<'a>(&self, m: &syn::ExprMacro, of: &'a Expr, within: &str) -> Option<(Question, [&'a Expr; 2])> {
        let ask = |input: syn::parse::ParseStream| {
            Expr::parse(input)?;
            <Token![,]>::parse(input)?;
            let pat = Pat::parse_multi_with_leading_vert(input)?;
            Option::<Token![,]>::parse(input)?;
            Ok(pat)
        };
        let pat = m.mac.parse_body_with(ask).ok()?;
        let mut cases = Vec::new();
        match pat {
            Pat::Or(o) => cases.extend(o.cases),
            pat => cases.push(pat),
        }
        let mut found = cases.iter().map(|c| self.variant(c, within)).collect::<Option<Vec<_>>>()?;
        let kind = found[0].0.clone();
        if found.iter().any(|(k, _)| *k != kind) {
            return None;
        }
        let order = |v: &str| self.kinds[&kind].iter().position(|(name, _)| name == v);
        found.sort_by_key(|(_, v)| order(v));
        found.dedup();
        let variants = found.into_iter().map(|(_, v)| v).collect();
        let on = match of {
            Expr::Reference(r) => &r.expr,
            Expr::Unary(u) if matches!(u.op, syn::UnOp::Deref(_)) => &u.expr,
            e => e,
        };
        if let Expr::Field(f) = on {
            let field = f.member.to_token_stream().to_string();
            let has =
                |of: &String| self.types.field(of, &field).and_then(type_name).is_some_and(|t| t == kind);
            let all: Vec<String> = self.types.with(&field).into_iter().filter(has).collect();
            if let [one] = &all[..] {
                return Some((
                    Question { of: one.clone(), field: Some(field), kind, variants },
                    [&f.base, on],
                ));
            }
        }
        let alone = matches!(
            on,
            Expr::Path(_) | Expr::Field(_) | Expr::Index(_) | Expr::MethodCall(_) | Expr::Call(_)
        );
        alone.then(|| (Question { of: kind.clone(), field: None, kind, variants }, [on, on]))
    }

    /// The enum and the variant that a pattern names, if it asks for nothing in it.
    fn variant(&self, pat: &Pat, within: &str) -> Option<(String, String)> {
        let path = match pat {
            Pat::TupleStruct(t) if t.elems.iter().all(|e| matches!(e, Pat::Wild(_) | Pat::Rest(_))) => {
                &t.path
            }
            Pat::Struct(s) if s.fields.is_empty() => &s.path,
            Pat::Path(p) => &p.path,
            _ => return None,
        };
        let [of, variant] = &path.segments.iter().collect::<Vec<_>>()[..] else { return None };
        let of = if of.ident == "Self" { within.to_string() } else { of.ident.to_string() };
        self.kinds.contains_key(&of).then(|| (of, variant.ident.to_string()))
    }
}

struct Asks<'a, 'l> {
    look: &'l Look,
    /// The type whose functions these are.
    within: &'l str,
    found: Vec<Asked<'a>>,
}

impl<'a> Visit<'a> for Asks<'a, '_> {
    fn visit_expr(&mut self, e: &'a Expr) {
        if let Expr::Macro(m) = e
            && m.mac.path.is_ident("matches")
            && let Some([of]) = arguments(&m.mac).as_deref()
            && let Some((question, [of, kind])) = self.look.asked(m, of, self.within)
        {
            self.found.push(Asked { question, of, kind, at: at(e) });
        }
        visit::visit_expr(self, e);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).into_iter().flatten().for_each(|a| self.visit_expr(a));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHAPES: &str = "enum ShapeKind { Circle(Circle), Line { length: i32 }, Point }
struct Shape { id: i32, kind: ShapeKind }
struct World { shapes: Vec<Shape> }
";

    #[test]
    fn what_kind_it_is_an_object_says_itself() {
        let text = format!(
            "{SHAPES}impl World {{
fn a(&self, id: usize) -> bool {{ matches!(self.shapes[id].kind, ShapeKind::Circle(_)) }}
fn b(&self, id: usize) -> bool {{ id > 2 && !matches!(self.shapes[id].kind, ShapeKind::Circle(..)) }}
fn c(&self, id: usize) -> bool {{ self.a(id) || matches!(&self.shapes[id + 1].kind, ShapeKind::Circle(_)) }}
fn d(&self) {{ println!(\"{{}}\", matches!(self.shapes[0].kind, ShapeKind::Circle(_))); }}
fn e(&self) -> bool {{ matches!(self.shapes[0].kind, ShapeKind::Line {{ .. }}) }}
fn f(&self) -> bool {{ matches!(self.shapes[0].kind, ShapeKind::Line {{ length: 3 }}) }}
}}
"
        );
        let new = which(&text).expect("it changes");
        for part in [
            "impl Shape {\n\nfn is_circle(&self) -> bool {\nmatches!(self.kind, ShapeKind::Circle(..))\n}\n}",
            "fn a(&self, id: usize) -> bool { self.shapes[id].is_circle() }",
            "id > 2 && !self.shapes[id].is_circle()",
            "self.a(id) || self.shapes[id + 1].is_circle()",
            "println!(\"{}\", self.shapes[0].is_circle());",
            "matches!(self.shapes[0].kind, ShapeKind::Line { .. })",
        ] {
            assert!(new.contains(part), "{part}: {new}");
        }
        assert_eq!(which(&new), None);
    }

    #[test]
    fn a_method_that_answers_already_is_asked() {
        let text = format!(
            "{SHAPES}impl Shape {{\nfn is_circle(&self) -> bool {{ matches!(self.kind, ShapeKind::Point | ShapeKind::Circle(_)) }}\n}}
fn f(shape: &Shape) -> bool {{ matches!(shape.kind, ShapeKind::Circle(_) | ShapeKind::Point) }}\n"
        );
        let new = which(&text).expect("it changes");
        assert!(new.contains("fn f(shape: &Shape) -> bool { shape.is_circle() }"), "{new}");
        // For one that is only a circle, there is the kind to ask.
        let ask = "matches!(shape.kind, ShapeKind::Circle(_)) && ".repeat(OFTEN);
        let new = which(&format!("{text}fn g(shape: &Shape) -> bool {{ {ask}true }}\n")).expect("it changes");
        let asked = "shape.kind.is_circle() && ".repeat(OFTEN);
        assert!(new.contains(&format!("fn g(shape: &Shape) -> bool {{ {asked}true }}")), "{new}");
        assert!(
            new.contains("impl ShapeKind {\n\nfn is_circle(&self) -> bool {\nmatches!(self, Self::Circle(..))"),
            "{new}"
        );
    }
}
