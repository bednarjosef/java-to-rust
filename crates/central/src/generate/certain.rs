//! A field that only some kinds of an object have, and that code asks for again and again where it
//! knows that it is there, has a method that says so: `entity.data().speed` for
//! `entity.data.as_ref().unwrap().speed`.

use super::arms::Functions;
use super::edits::{Edits, at};
use hashbrown::{HashMap, HashSet};
use syn::{Fields, Item, Type};

/// How often a field has to be asked for like that.
const OFTEN: usize = 12;

/// How the code takes the value out of a field.
const WAYS: [&str; 3] = [".as_deref().unwrap()", ".as_ref().unwrap()", ".unwrap()"];

/// The program with such methods, used everywhere but in the functions that are `refused`.
pub fn certain(text: &str, refused: &HashSet<String>) -> Option<String> {
    let file = syn::parse_file(text).ok()?;
    let copied = copied(&file);
    // The structs with each field, and what is in it if it is there.
    let mut holders: HashMap<String, Vec<(&syn::ItemStruct, Option<&Type>)>> = HashMap::new();
    for i in &file.items {
        let Item::Struct(s) = i else { continue };
        let Fields::Named(fields) = &s.fields else { continue };
        for f in &fields.named {
            let name = f.ident.as_ref()?.to_string();
            let own = inside(&f.ty, "Option").filter(|_| s.generics.params.is_empty());
            holders.entry(name).or_default().push((s, own));
        }
    }
    let functions = Functions::of(text);
    let mut names: Vec<&String> = holders.keys().collect();
    names.sort();
    let mut edits = Edits::new(text);
    let mut found = false;
    for name in names {
        let [(of, Some(ty))] = holders[name][..] else { continue };
        let start = format!(".{name}");
        let places: Vec<(usize, &str)> = text
            .match_indices(&start)
            .filter_map(|(i, _)| {
                let from = i + start.len();
                let way = WAYS.into_iter().find(|w| text[from..].starts_with(w))?;
                let after = &text[from + way.len()..];
                // The place itself is needed for these.
                let taken = way == ".unwrap()" && !copied.contains(&text[at(ty)]);
                let whole = taken
                    || after.starts_with(".clone()")
                    || after.starts_with(" = ")
                    || lent_whole(&text[..i]);
                let free = !whole && functions.at(i).is_some_and(|f| !refused.contains(&f));
                free.then_some((from, way))
            })
            .collect();
        let of_it = |i: &syn::ItemImpl| matches!(&*i.self_ty, Type::Path(p) if p.path.is_ident(&of.ident));
        let mut impls = file.items.iter().filter_map(|i| match i {
            Item::Impl(i) if of_it(i) => Some(i),
            _ => None,
        });
        let named = |i: &syn::ImplItem| matches!(i, syn::ImplItem::Fn(f) if f.sig.ident == name);
        if places.len() < OFTEN || impls.clone().any(|i| i.items.iter().any(named)) {
            continue;
        }
        let held = inside(ty, "Rc").or_else(|| inside(ty, "Box"));
        let (gives, how) = match (held, &text[at(ty)]) {
            (Some(held), _) => (format!("&{}", &text[at(held)]), "as_deref()."),
            (None, "String") => ("&str".to_string(), "as_deref()."),
            (None, ty) if copied.contains(ty) => (ty.to_string(), ""),
            (None, ty) => (format!("&{ty}"), "as_ref()."),
        };
        let block = impls.find(|i| i.trait_.is_none());
        let Some(block) = block.map(|i| i.brace_token.span.open().byte_range().end) else { continue };
        let method = format!("\nfn {name}(&self) -> {gives} {{\nself.{name}.{how}unwrap()\n}}\n");
        edits.put(block..block, method);
        for (from, way) in places {
            edits.put(from..from + way.len(), "()");
        }
        found = true;
    }
    found.then(|| edits.rendered(&(0..text.len())))
}

/// Whether what the text ends before is lent to be changed, or as the counted object that it is.
fn lent_whole(before: &str) -> bool {
    let path = |c: char| c.is_alphanumeric() || "_.[]()".contains(c);
    let start = before.trim_end_matches(path);
    start.ends_with("&mut ") || start.ends_with("Rc::clone(") || start.ends_with(':')
}

/// `T` of `Option<T>`.
fn inside<'a>(t: &'a Type, of: &str) -> Option<&'a Type> {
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
        let uses: String = (0..12).map(|i| uses.replace("run", &format!("run{i}"))).collect();
        let text = format!(
            "struct Data {{\nspeed: i32,\n}}\n\nstruct Unit {{\ndata: Option<Rc<Data>>,\n}}\n\n\
             impl Unit {{\nfn new() -> Unit {{\nUnit {{ data: None }}\n}}\n}}\n\n{uses}"
        );
        let new = certain(&text, &HashSet::new()).expect("it is asked for often");
        assert!(new.contains("fn data(&self) -> &Data {\nself.data.as_deref().unwrap()\n}"), "{new}");
        assert!(new.contains("fn run3(u: &Unit) -> i32 {\nu.data().speed\n}"), "{new}");
        let one = Functions::of(&text).at(text.find("run1(").expect("it is there")).expect("a function");
        assert!(certain(&text, &HashSet::from([one])).is_none());
    }
}
