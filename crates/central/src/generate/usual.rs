//! A struct with many fields that nearly every place makes with the same values in most of them has
//! a function that gives those: `Run::new(kind, action)`, and `Run { side: -1, ..Run::new(kind, action) }`
//! for one that differs. One of dozens of fields has it for what is the same in most of the places that
//! give a field a plain value, and for the zeros: `Unit { name, speed, ..Unit::new(kind) }`.

use super::edits::{Edits, at};
use super::fields::{Structs, empty};
use super::syntax::{parsed, still, type_name};
use crate::visit::{self, Visit};
use hashbrown::{HashMap, HashSet};
use std::collections::BTreeMap;
use syn::{Expr, ExprStruct, Item};

/// The fewest places that have to make such a struct, and the fewest fields that they have in common.
const PLACES: usize = 3;
const FIELDS: usize = 4;
/// The most values that the function is given.
const GIVEN: usize = 5;

/// The most that the function of a struct of dozens of fields is given, and the fewest lines that it saves.
const FEW: usize = 3;
const SAVED: usize = 12;

/// The program with such functions, if there is a struct for one.
pub fn usual(text: &str) -> Option<String> {
    let file = parsed(text)?;
    with(text, &file, &|_, fields, all| most_have(text, fields, all))
}

/// The program with such functions for the structs of dozens of fields that nothing is empty for.
pub fn mostly(text: &str) -> Option<String> {
    let file = parsed(text)?;
    let structs = Structs::of(&file);
    with(text, &file, &|name, fields, all| {
        let has = structs.able(name) || structs.has.contains(name);
        if has { None } else { most_begin_with(text, &structs, fields, all) }
    })
}

/// What a struct has in its fields most of the time, by its name, its fields and the places that make it.
type Choose<'c> = &'c dyn Fn(&str, &[&syn::Field], &[&ExprStruct]) -> Option<Vec<Option<String>>>;

fn with(text: &str, file: &syn::File, choose: Choose) -> Option<String> {
    let mut structs: HashMap<String, &syn::FieldsNamed> = HashMap::new();
    for i in &file.items {
        if let Item::Struct(s) = i
            && s.generics.params.is_empty()
            && let syn::Fields::Named(fields) = &s.fields
            && fields.named.len() > FIELDS
        {
            structs.insert(s.ident.to_string(), fields);
        }
    }
    let mut made = Made { structs: &structs, of: None, found: BTreeMap::new() };
    made.visit_file(file);
    let mut edits = Edits::new(text);
    let mut places: Vec<(&ExprStruct, Vec<String>, Vec<String>, &str)> = Vec::new();
    for (name, all) in &made.found {
        let fields: Vec<&syn::Field> = structs[name].named.iter().collect();
        let Some(usual) = choose(name, &fields, all) else { continue };
        let taken = names_of(file, name);
        let Some(new) = ["new", "blank", "plain"].into_iter().find(|n| !taken.contains(*n)) else { continue };
        let (mut given, mut own, mut params, mut values) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for (f, value) in fields.iter().zip(&usual) {
            let word = f.ident.as_ref().expect("a named field").to_string();
            match value {
                Some(value) => {
                    values.push(format!("{word}: {value}"));
                    own.push((word, value.as_str()));
                }
                None => {
                    params.push(format!("{word}: {}", &text[at(&f.ty)]));
                    values.push(word.clone());
                    given.push(word);
                }
            }
        }
        let mut changed = false;
        for literal in all {
            let value = |word: &str| field(literal, word).expect("it has all fields");
            let differs: Vec<String> = own
                .iter()
                .filter(|(word, usual)| said(text, value(word)) != *usual)
                .map(|(word, _)| word.clone())
                .collect();
            if own.len() - differs.len() >= FIELDS / 2 && in_order(literal, &differs, &given) {
                places.push((literal, differs, given.clone(), new));
                changed = true;
            }
        }
        if !changed {
            continue;
        }
        let (params, values) = (params.join(", "), values.join(",\n"));
        let function = format!("fn {new}({params}) -> Self {{\nSelf {{\n{values},\n}}\n}}\n");
        let block = file.items.iter().find_map(|i| match i {
            Item::Impl(i) if i.trait_.is_none() && text[at(&*i.self_ty)] == **name => Some(i),
            _ => None,
        });
        if let Some(block) = block {
            let start = block.brace_token.span.open().byte_range().end;
            edits.put(start..start, format!("\n{function}\n"));
        } else {
            let end = file.items.iter().find_map(|i| match i {
                Item::Struct(s) if s.ident == name => Some(at(s).end),
                _ => None,
            })?;
            edits.put(end..end, format!("\n\nimpl {name} {{\n{function}}}\n"));
        }
    }
    if places.is_empty() {
        return None;
    }
    // One that is made in another comes first.
    places.sort_by_key(|(literal, ..)| at(*literal).len());
    for (literal, differs, given, new) in places {
        let path = &text[at(&literal.path)];
        let value = |word: &str| edits.rendered(&at(field(literal, word).expect("it has all fields")));
        let given: Vec<String> = given.iter().map(|w| value(w)).collect();
        let field = |word: &String| Some(value(word)).filter(|v| v != word).map(|v| format!("{word}: {v}, "));
        let differs: String = differs.iter().map(|w| field(w).unwrap_or_else(|| format!("{w}, "))).collect();
        let call = format!("{path}::{new}({})", given.join(", "));
        let new = if differs.is_empty() { call } else { format!("{path} {{ {differs}..{call} }}") };
        edits.instead(at(literal), new);
    }
    Some(edits.rendered(&(0..text.len())))
}

/// The value that most of these have in each field, or `None` for one that each has its own in; and
/// nothing at all where the function would not be worth it.
fn most_have(text: &str, fields: &[&syn::Field], all: &[&ExprStruct]) -> Option<Vec<Option<String>>> {
    if all.len() < PLACES {
        return None;
    }
    let mut usual = Vec::new();
    let mut spared = 0;
    for f in fields {
        let name = f.ident.as_ref()?.to_string();
        let mut times: BTreeMap<&str, usize> = BTreeMap::new();
        for literal in all {
            let value = field(literal, &name)?;
            if is_plain(value) {
                *times.entry(&text[at(value)]).or_default() += 1;
            }
        }
        let most = times.into_iter().max_by_key(|(_, n)| *n).filter(|(_, n)| n * 3 >= all.len() * 2);
        spared += most.map_or(0, |(_, n)| n);
        usual.push(most.map(|(value, _)| value.to_string()));
    }
    let given = usual.iter().filter(|u| u.is_none()).count();
    let common = fields.len() - given;
    // One less is worth it where there are more than a few places.
    let enough = common >= FIELDS || common + 1 == FIELDS && given <= FEW;
    let worth = given <= GIVEN && enough && spared > 2 * fields.len() + 2 * all.len();
    worth.then_some(usual)
}

/// The plain value that more than half of the places give a field, or the one of a thing that nothing was
/// put into; `None` for a field that has neither. Most fields have to be of the first kind.
fn most_begin_with(
    text: &str,
    structs: &Structs,
    fields: &[&syn::Field],
    all: &[&ExprStruct],
) -> Option<Vec<Option<String>>> {
    let mut usual = Vec::new();
    let (mut spared, mut common) = (0, 0);
    for f in fields {
        let name = f.ident.as_ref()?.to_string();
        let blank = structs.empty(&f.ty, 0).then(|| nothing(&f.ty));
        let mut times: BTreeMap<&str, usize> = BTreeMap::new();
        for literal in all {
            let value = field(literal, &name)?;
            if is_plain(value) || is_constant(value) || empty(value) {
                *times.entry(said(text, value)).or_default() += 1;
            }
        }
        let most = times.iter().find(|(_, n)| **n * 2 > all.len()).map(|(value, _)| value.to_string());
        common += usize::from(most.is_some());
        let value = most.or(blank);
        spared += value.as_ref().map_or(0, |value| times.get(&**value).copied().unwrap_or(0));
        usual.push(value);
    }
    let given = usual.iter().filter(|u| u.is_none()).count();
    let worth =
        all.len() > 1 && given <= FEW && common * 3 >= fields.len() * 2 && spared >= fields.len() + SAVED;
    worth.then_some(usual)
}

/// The value as the program says it, with one word for an empty text.
fn said<'t>(text: &'t str, value: &Expr) -> &'t str {
    match &text[at(value)] {
        "\"\".to_string()" | "String::from(\"\")" => "String::new()",
        said => said,
    }
}

/// What a thing of the type is that nothing was put into.
fn nothing(ty: &syn::Type) -> String {
    if matches!(ty, syn::Type::Reference(_)) {
        return "\"\"".to_string();
    }
    let name = type_name(ty).unwrap_or_default();
    match name.as_str() {
        "bool" => "false".to_string(),
        "f32" | "f64" => "0.0".to_string(),
        "i8" | "i16" | "i32" | "i64" | "u8" | "u16" | "u32" | "u64" | "isize" | "usize" => "0".to_string(),
        "Option" => "None".to_string(),
        "String" | "Vec" | "VecDeque" => format!("{name}::new()"),
        _ => "Default::default()".to_string(),
    }
}

fn is_constant(e: &Expr) -> bool {
    let last = |p: &syn::ExprPath| p.path.segments.last().map(|s| s.ident.to_string());
    matches!(e, Expr::Path(p) if last(p).is_some_and(|n| n.len() > 1 && !n.contains(char::is_lowercase)))
}

/// Whether what the struct differs in can be worked out before what the function is given.
fn in_order(literal: &ExprStruct, differs: &[String], given: &[String]) -> bool {
    let is = |f: &&syn::FieldValue, all: &[String]| matches!(&f.member, syn::Member::Named(n) if all.iter().any(|a| n == a));
    let moving = |f: &&syn::FieldValue| !still(&f.expr) && (is(f, differs) || is(f, given));
    let mut late = false;
    literal.fields.iter().filter(moving).all(|f| {
        late |= is(&f, given);
        !(late && is(&f, differs))
    })
}

/// Whether the expression is the same everywhere, and makes something new each time.
fn is_plain(e: &Expr) -> bool {
    match e {
        Expr::Lit(_) => true,
        Expr::Unary(u) => is_plain(&u.expr),
        Expr::Path(p) => p.path.is_ident("None"),
        Expr::Call(c) => {
            c.args.is_empty()
                && matches!(&*c.func, Expr::Path(p) if p.path.segments.len() == 2
                    && p.path.segments[1].ident == "new"
                    && ["Vec", "String", "HashMap", "HashSet", "BTreeMap", "BTreeSet", "VecDeque"]
                        .iter()
                        .any(|of| p.path.segments[0].ident == of))
        }
        _ => false,
    }
}

fn field<'a>(literal: &'a ExprStruct, name: &str) -> Option<&'a Expr> {
    let is_it = |f: &&syn::FieldValue| matches!(&f.member, syn::Member::Named(n) if n == name);
    literal.fields.iter().find(is_it).map(|f| &f.expr)
}

/// The functions that the type has.
fn names_of(file: &syn::File, name: &str) -> HashSet<String> {
    let mut out = HashSet::new();
    for i in &file.items {
        if let Item::Impl(i) = i
            && matches!(&*i.self_ty, syn::Type::Path(p) if p.path.is_ident(name))
        {
            out.extend(i.items.iter().filter_map(|i| match i {
                syn::ImplItem::Fn(f) => Some(f.sig.ident.to_string()),
                _ => None,
            }));
        }
    }
    out
}

/// Where the structs are made, by their names.
struct Made<'a, 's> {
    structs: &'s HashMap<String, &'a syn::FieldsNamed>,
    /// What `Self` is.
    of: Option<String>,
    found: BTreeMap<String, Vec<&'a ExprStruct>>,
}

impl<'a> Visit<'a> for Made<'a, '_> {
    fn visit_item_impl(&mut self, i: &'a syn::ItemImpl) {
        self.of = match &*i.self_ty {
            syn::Type::Path(p) => p.path.get_ident().map(ToString::to_string),
            _ => None,
        };
        visit::visit_item_impl(self, i);
        self.of = None;
    }

    // These are worked out while the program is built.
    fn visit_item_const(&mut self, _: &'a syn::ItemConst) {}

    fn visit_item_static(&mut self, _: &'a syn::ItemStatic) {}

    fn visit_expr_struct(&mut self, e: &'a ExprStruct) {
        let name = e.path.get_ident().map(ToString::to_string);
        let name = if name.as_deref() == Some("Self") { self.of.clone() } else { name };
        if let Some(name) = name
            && let Some(fields) = self.structs.get(&name)
            && e.rest.is_none()
            && e.fields.len() == fields.named.len()
        {
            self.found.entry(name).or_default().push(e);
        }
        visit::visit_expr_struct(self, e);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_function_gives_what_most_have() {
        let made = |of: &str, side: &str| {
            format!(
                "fn {of}(kind: Kind) -> Run {{\nRun {{ kind, side: {side}, due: Vec::new(), left: 0, late: false, \
                 name: None, at: 0 }}\n}}\n"
            )
        };
        let text = format!(
            "struct Run {{\nkind: Kind,\nside: i32,\ndue: Vec<i32>,\nleft: i32,\nlate: bool,\n\
             name: Option<String>,\nat: usize,\n}}\n\n{}{}{}{}",
            made("a", "0"),
            made("b", "0"),
            made("c", "-1"),
            made("d", "0")
        );
        let new = usual(&text).expect("there are four of them");
        assert!(new.contains("fn new(kind: Kind) -> Self {"), "{new}");
        assert!(new.contains("fn a(kind: Kind) -> Run {\nRun::new(kind)\n}"), "{new}");
        assert!(new.contains("Run { side: -1, ..Run::new(kind) }"), "{new}");
    }

    #[test]
    fn three_fields_are_enough_where_many_places_have_them() {
        let made = |n: usize| {
            let one = |i: usize| {
                format!(
                    "fn f{i}(kind: Kind, id: usize) -> Run {{\nRun {{ kind, id, left: 0, late: false, at: None }}\n}}\n"
                )
            };
            let all: String = (0..n).map(one).collect();
            format!(
                "struct Run {{\nkind: Kind,\nid: usize,\nleft: i32,\nlate: bool,\nat: Option<usize>,\n}}\n\n{all}"
            )
        };
        assert!(usual(&made(9)).is_none());
        let new = usual(&made(12)).expect("there are twelve of them");
        assert!(new.contains("fn f8(kind: Kind, id: usize) -> Run {\nRun::new(kind, id)\n}"), "{new}");
    }

    #[test]
    fn what_most_begin_with_is_said_once() {
        let fields: Vec<String> = (0..24).map(|i| format!("n{i}: i32")).collect();
        let zeros =
            |but: usize| -> String { (0..24).filter(|i| *i != but).map(|i| format!("n{i}: 0, ")).collect() };
        let text = format!(
            "struct Unit {{ name: String, kind: Kind, owner: usize, {} }}\n\
             fn a(name: String) -> Unit {{ Unit {{ name, kind: Kind::Tower, owner: usize::MAX, n3: 7, {} }} }}\n\
             fn b(name: String, n: i32) -> Unit {{ Unit {{ name, kind: Kind::Troop(n), owner: usize::MAX, n5: n, {} }} }}\n",
            fields.join(", "),
            zeros(3),
            zeros(5)
        );
        let new = mostly(&text).expect("most fields are zero");
        assert!(new.contains("fn new(kind: Kind) -> Self {\nSelf {\nname: String::new(),\nkind,\nowner: usize::MAX,\nn0: 0,"), "{new}");
        assert!(new.contains("{ Unit { name, n3: 7, ..Unit::new(Kind::Tower) } }"), "{new}");
        assert!(new.contains("{ Unit { name, n5: n, ..Unit::new(Kind::Troop(n)) } }"), "{new}");
        assert_eq!(mostly(&new), None);
        // What is worked out after the kind can see what that did.
        let late = text.replace("n5: n,", "n5: next(),").replace("Kind::Troop(n)", "troop()");
        let late = mostly(&late).expect("the first of them can still take it");
        assert!(late.contains("kind: troop(), owner: usize::MAX, n5: next(), n0: 0"), "{late}");
        assert!(mostly(&text.replace("Kind::Troop(n)", "troop()")).is_some());
    }
}
