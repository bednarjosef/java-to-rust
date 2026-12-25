//! A struct with many fields that nearly every place makes with the same values in most of them has
//! a function that gives those: `Run::new(kind, action)`, and `Run { side: -1, ..Run::new(kind, action) }`
//! for one that differs.

use super::edits::{Edits, at};
use super::syntax::still;
use hashbrown::{HashMap, HashSet};
use std::collections::BTreeMap;
use syn::visit::{self, Visit};
use syn::{Expr, ExprStruct, Item};

/// The fewest places that have to make such a struct, and the fewest fields that they have in common.
const PLACES: usize = 3;
const FIELDS: usize = 4;
/// The most values that the function is given.
const GIVEN: usize = 5;

/// The program with such functions, if there is a struct for one.
pub fn usual(text: &str) -> Option<String> {
    let file = syn::parse_file(text).ok()?;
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
    made.visit_file(&file);
    let mut edits = Edits::new(text);
    let mut places: Vec<(&ExprStruct, Vec<String>, Vec<String>, &str)> = Vec::new();
    for (name, all) in &made.found {
        let fields: Vec<&syn::Field> = structs[name].named.iter().collect();
        let Some(usual) = most_have(text, &fields, all) else { continue };
        let taken = names_of(&file, name);
        let Some(new) = ["new", "blank", "plain"].into_iter().find(|n| !taken.contains(*n)) else { continue };
        let (mut given, mut own, mut params, mut values) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for (f, value) in fields.iter().zip(&usual) {
            let word = f.ident.as_ref().expect("a named field").to_string();
            match value {
                Some(value) => {
                    values.push(format!("{word}: {value}"));
                    own.push((word, *value));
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
                .filter(|(word, usual)| text[at(value(word))] != **usual)
                .map(|(word, _)| word.clone())
                .collect();
            // What it differs in is worked out before the others then.
            if own.len() - differs.len() >= FIELDS / 2 && differs.iter().all(|word| still(value(word))) {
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
        let differs: String = differs.iter().map(|w| format!("{w}: {}, ", value(w))).collect();
        let call = format!("{path}::{new}({})", given.join(", "));
        let new = if differs.is_empty() { call } else { format!("{path} {{ {differs}..{call} }}") };
        edits.instead(at(literal), new);
    }
    Some(edits.rendered(&(0..text.len())))
}

/// The value that most of these have in each field, or `None` for one that each has its own in; and
/// nothing at all where the function would not be worth it.
fn most_have<'t>(text: &'t str, fields: &[&syn::Field], all: &[&ExprStruct]) -> Option<Vec<Option<&'t str>>> {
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
        usual.push(most.map(|(value, _)| value));
    }
    let given = usual.iter().filter(|u| u.is_none()).count();
    let common = fields.len() - given;
    let worth = given <= GIVEN && common >= FIELDS && spared > 2 * fields.len() + 2 * all.len();
    worth.then_some(usual)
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
}
