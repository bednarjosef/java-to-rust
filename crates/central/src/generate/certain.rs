//! A field that only some kinds of an object have, and that code asks for again and again where it
//! knows that it is there, has a method that says so: `entity.data().speed` for
//! `entity.data.as_ref().unwrap().speed`.

use super::arms::Functions;
use super::edits::{Edits, at};
use super::syntax::{all_functions, arguments, parsed, type_name};
use super::typed::{Locals, Types};
use crate::visit::{self, Visit};
use hashbrown::{HashMap, HashSet};
use quote::ToTokens;
use std::collections::BTreeMap;
use syn::{Expr, Fields, Item, Type};

/// How often a field has to be asked for like that.
const OFTEN: usize = 8;

/// How the code takes the value out of a field.
const WAYS: [&str; 4] = [".as_deref().unwrap()", ".as_ref().unwrap()", ".unwrap()", AGAIN];

/// The one that makes another `Rc` of it.
const AGAIN: &str = ".clone().unwrap()";

/// How often that is asked for, for the method to give the `Rc` and not only what is in it.
const SHARED: usize = 3;

/// Whose field it is, and what it is called.
type Of = (String, String);

/// The program with such methods, used everywhere but in the functions that are `refused`.
pub fn certain(text: &str, refused: &HashSet<String>) -> Option<String> {
    let file = parsed(text)?;
    let copied = copied(&file);
    // What is in such a field if it is there.
    let mut inner: HashMap<Of, &Type> = HashMap::new();
    let mut holders: HashMap<String, usize> = HashMap::new();
    for i in &file.items {
        let Item::Struct(s) = i else { continue };
        let Fields::Named(fields) = &s.fields else { continue };
        for f in &fields.named {
            let name = f.ident.as_ref()?.to_string();
            *holders.entry(name.clone()).or_default() += 1;
            if let Some(ty) = inside(&f.ty, "Option").filter(|_| s.generics.params.is_empty()) {
                inner.insert((s.ident.to_string(), name), ty);
            }
        }
    }
    let types = Types::new(&file);
    let mut places: BTreeMap<Of, Vec<(usize, &str)>> = BTreeMap::new();
    for (of, _, sig, block) in all_functions(&file) {
        let locals = Locals::new(&of, sig, block);
        let mut look = Look { found: Vec::new() };
        look.visit_block(block);
        for f in look.found {
            let (from, start) = (at(&f.member).end, at(&*f.base).end);
            let Some(way) = WAYS.into_iter().find(|w| text[from..].starts_with(w)) else { continue };
            let name = f.member.to_token_stream().to_string();
            let owner = types.of(&f.base, &locals).and_then(|t| type_name(&t));
            // One that no other struct has says whose it is.
            let alone = || {
                let of = inner.keys().find(|(_, n)| *n == name).filter(|_| holders[&name] == 1);
                of.map(|(of, _)| of.clone())
            };
            let Some(of) = owner.or_else(alone) else { continue };
            let Some(ty) = inner.get(&(of.clone(), name.clone())) else { continue };
            let after = &text[from + way.len()..];
            // The place itself is needed for these.
            let taken = way == ".unwrap()" && !copied.contains(&text[at(*ty)]);
            let whole = taken
                || after.starts_with(".clone()")
                || after.starts_with(" = ")
                || lent_whole(&text[..start]);
            if !whole && (way != AGAIN || inside(ty, "Rc").is_some()) {
                places.entry((of, name)).or_default().push((from, way));
            }
        }
    }
    let functions = Functions::of(text);
    let mut edits = Edits::new(text);
    let mut found = false;
    // The methods of those that had none.
    let mut blocks: BTreeMap<String, String> = BTreeMap::new();
    for ((of, name), mut places) in places {
        places.retain(|(i, _)| functions.at(*i).is_some_and(|f| !refused.contains(&f)));
        let mut shared = places.iter().filter(|(_, way)| *way == AGAIN).count() >= SHARED;
        let of_it = |i: &syn::ItemImpl| matches!(&*i.self_ty, Type::Path(p) if p.path.is_ident(&of));
        let mut impls = file.items.iter().filter_map(|i| match i {
            Item::Impl(i) if of_it(i) => Some(i),
            _ => None,
        });
        let named = |i: &syn::ImplItem| matches!(i, syn::ImplItem::Fn(f) if f.sig.ident == name);
        // The method can be there from before.
        let known = impls.clone().find_map(|i| i.items.iter().find(|i| named(i)));
        let body = known.map(|k| text[at(k)].split_once('{').map_or("", |(_, body)| body.trim_start()));
        let is = |how: &str| body.is_some_and(|b| b.starts_with(&format!("self.{name}.{how}unwrap()")));
        shared |= is("as_ref().");
        // The method itself is where the value is asked for.
        let own = known.map(at);
        let outside = |i: usize| own.as_ref().is_none_or(|own| !own.contains(&i));
        places.retain(|(i, way)| (shared || *way != AGAIN) && outside(*i));
        let ours = is("") || is("as_ref().") || is("as_deref().");
        if places.is_empty() || if known.is_some() { !ours } else { places.len() < OFTEN } {
            continue;
        }
        let ty = inner[&(of.clone(), name.clone())];
        let held = inside(ty, "Rc").or_else(|| inside(ty, "Box")).filter(|_| !shared);
        let (gives, how) = match (held, &text[at(ty)]) {
            (Some(held), _) => (format!("&{}", &text[at(held)]), "as_deref()."),
            (None, "String") => ("&str".to_string(), "as_deref()."),
            (None, ty) if copied.contains(ty) => (ty.to_string(), ""),
            (None, ty) => (format!("&{ty}"), "as_ref()."),
        };
        let method = format!("fn {name}(&self) -> {gives} {{\nself.{name}.{how}unwrap()\n}}");
        match (known, impls.find(|i| i.trait_.is_none())) {
            (Some(known), _) => _ = (!is(how)).then(|| edits.put(at(known), method)),
            (None, Some(block)) => {
                let start = block.brace_token.span.open().byte_range().end;
                edits.put(start..start, format!("\n{method}\n"));
            }
            (None, None) => blocks.entry(of).or_default().push_str(&format!("\n{method}\n")),
        }
        for (from, way) in places {
            edits.put(from..from + way.len(), if way == AGAIN { "().clone()" } else { "()" });
        }
        found = true;
    }
    for i in &file.items {
        if let Item::Struct(s) = i
            && let Some(methods) = blocks.get(&s.ident.to_string())
        {
            let end = at(s).end;
            edits.put(end..end, format!("\n\nimpl {} {{{methods}}}", s.ident));
        }
    }
    found.then(|| edits.rendered(&(0..text.len())))
}

/// The fields that something is taken out of.
struct Look<'a> {
    found: Vec<&'a syn::ExprField>,
}

impl<'a> Visit<'a> for Look<'a> {
    fn visit_expr_method_call(&mut self, m: &'a syn::ExprMethodCall) {
        if m.method == "unwrap" {
            let on = match &*m.receiver {
                Expr::MethodCall(m) if ["as_ref", "as_deref", "clone"].iter().any(|n| m.method == n) => {
                    &m.receiver
                }
                _ => &m.receiver,
            };
            if let Expr::Field(f) = &**on {
                self.found.push(f);
            }
        }
        visit::visit_expr_method_call(self, m);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).unwrap_or_default().into_iter().for_each(|e| self.visit_expr(e));
    }
}

/// Whether what the text ends before is lent to be changed, or as the counted object that it is.
fn lent_whole(before: &str) -> bool {
    let path = |c: char| c.is_alphanumeric() || "_.[]()".contains(c);
    let start = before.trim_end_matches(path);
    start.ends_with("&mut ") || start.ends_with("Rc::clone(") || start.ends_with(':')
}

/// `T` of `Option<T>`.
pub fn inside<'a>(t: &'a Type, of: &str) -> Option<&'a Type> {
    let Type::Path(p) = t else { return None };
    let last = p.path.segments.last().filter(|s| s.ident == of)?;
    let syn::PathArguments::AngleBracketed(args) = &last.arguments else { return None };
    match args.args.first() {
        Some(syn::GenericArgument::Type(t)) => Some(t),
        _ => None,
    }
}

/// The types that are copied: numbers, and those of the program that say so.
pub fn copied(file: &syn::File) -> HashSet<String> {
    let numbers = ["bool", "char", "f32", "f64", "i32", "i64", "u8", "u32", "u64", "usize"];
    let mut out: HashSet<String> = numbers.iter().map(ToString::to_string).collect();
    let copy = |attrs: &[syn::Attribute]| {
        attrs.iter().any(|a| {
            matches!(&a.meta, syn::Meta::List(l) if l.path.is_ident("derive")
                && l.tokens.to_string().split(", ").any(|d| d.trim() == "Copy"))
        })
    };
    for i in &file.items {
        match i {
            Item::Struct(s) if copy(&s.attrs) => _ = out.insert(s.ident.to_string()),
            Item::Enum(e) if copy(&e.attrs) => _ = out.insert(e.ident.to_string()),
            Item::Type(t) if matches!(&*t.ty, Type::Path(p) if p.path.is_ident("usize")) => {
                out.insert(t.ident.to_string());
            }
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_field_that_is_asked_for_often_has_a_method() {
        let uses = "fn run(u: &Unit) -> i32 {\nu.data.as_ref().unwrap().speed\n}\n";
        let uses: String = (0..OFTEN).map(|i| uses.replace("run", &format!("run{i}"))).collect();
        let text = format!(
            "struct Data {{\nspeed: i32,\n}}\n\nstruct Unit {{\ndata: Option<Rc<Data>>,\n}}\n\n\
             impl Unit {{\nfn new() -> Unit {{\nUnit {{ data: None }}\n}}\n}}\n\n{uses}"
        );
        let new = certain(&text, &HashSet::new()).expect("it is asked for often");
        assert!(new.contains("fn data(&self) -> &Data {\nself.data.as_deref().unwrap()\n}"), "{new}");
        assert!(new.contains("fn run3(u: &Unit) -> i32 {\nu.data().speed\n}"), "{new}");
        // It is the first method.
        let without = text.replace("impl Unit {\nfn new() -> Unit {\nUnit { data: None }\n}\n}\n\n", "");
        let new = certain(&without, &HashSet::new()).expect("it is asked for often");
        assert!(new.contains("}\n\nimpl Unit {\nfn data(&self) -> &Data {\nself.data"), "{new}");
        // Where the `Rc` is needed, it gives that.
        let again: String = (0..3)
            .map(|i| {
                format!(
                    "fn keep{i}(u: &Unit) {{
keep(u.data.clone().unwrap());
}}
"
                )
            })
            .collect();
        let new = certain(&format!("{text}{again}"), &HashSet::new()).expect("it is asked for often");
        assert!(
            new.contains(
                "fn data(&self) -> &Rc<Data> {
self.data.as_ref().unwrap()
}"
            ),
            "{new}"
        );
        assert!(new.contains("keep(u.data().clone());") && new.contains("u.data().speed"), "{new}");
        // One that has the method already gets no other.
        let more = format!("{new}fn age(u: &Unit) -> i32 {{\nu.data.as_ref().unwrap().age\n}}\n");
        let more = certain(&more, &HashSet::new()).expect("there is a method for that");
        assert!(more.contains("u.data().age") && more.matches("fn data(").count() == 1, "{more}");
        assert!(more.contains("{\nself.data.as_ref().unwrap()\n}"), "{more}");
        // Whose field it is follows from what has it.
        let text = text + "struct Row {\ndata: Option<i32>,\n}\n";
        assert!(certain(&text, &HashSet::new()).is_some_and(|t| t.contains("u.data().speed")));
        let one = Functions::of(&text).at(text.find("run1(").expect("it is there")).expect("a function");
        assert!(certain(&text, &HashSet::from([one])).is_none());
    }
}
