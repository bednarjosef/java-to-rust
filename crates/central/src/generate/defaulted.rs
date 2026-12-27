//! What code says again and again where a field has nothing, one method says: `account.name()` for
//! `account.name.as_deref().unwrap_or("null")`.

use super::arms::Functions;
use super::certain::{copied, inside};
use super::edits::{Edits, at};
use super::syntax::{all_functions, arguments, parsed, type_name};
use super::typed::{Locals, Types};
use crate::visit::{self, Visit};
use hashbrown::{HashMap, HashSet};
use quote::ToTokens;
use std::collections::BTreeMap;
use std::ops::Range;
use syn::{Expr, Fields, Item, Lit, Type};

/// Where a program says something, by what it says.
type Said = BTreeMap<String, Vec<Range<usize>>>;

/// How often a program has to say it.
const OFTEN: usize = 3;

/// The program with such methods, used everywhere but in the functions that are `refused`, and the
/// functions that use them.
pub fn defaulted(text: &str, refused: &HashSet<String>) -> Option<(String, HashSet<String>)> {
    let file = parsed(text)?;
    let copied = copied(&file);
    // What each such method would give, by the type and the field.
    let mut gives: HashMap<(String, String), String> = HashMap::new();
    let mut named: HashSet<String> = HashSet::new();
    for i in &file.items {
        match i {
            Item::Struct(s) if s.generics.params.is_empty() => {
                let Fields::Named(fields) = &s.fields else { continue };
                for f in &fields.named {
                    let (Some(name), Some(ty)) = (&f.ident, inside(&f.ty, "Option")) else { continue };
                    let ty = match &text[at(ty)] {
                        "String" => "&str",
                        ty if ty.starts_with("&'static ") => ty,
                        ty if copied.contains(ty) => ty,
                        _ => continue,
                    };
                    gives.insert((s.ident.to_string(), name.to_string()), ty.to_string());
                }
            }
            Item::Trait(t) => named.extend(t.items.iter().filter_map(|i| match i {
                syn::TraitItem::Fn(f) => Some(f.sig.ident.to_string()),
                _ => None,
            })),
            _ => {}
        }
    }
    let types = Types::new(&file);
    let functions: Vec<_> = all_functions(&file).collect();
    let taken: HashSet<(String, String)> =
        functions.iter().map(|(of, _, sig, _)| (of.clone(), sig.ident.to_string())).collect();
    // Where each field is asked for, by what is said instead.
    let mut places: BTreeMap<(String, String), Said> = BTreeMap::new();
    for (of, _, sig, block) in &functions {
        let locals = Locals::new(of, sig, block);
        let mut look = Look(Vec::new());
        look.visit_block(block);
        for (f, whole) in look.0 {
            let Some(owner) = types.of(&f.base, &locals).and_then(|t| type_name(&t)) else { continue };
            let key = (owner, f.member.to_token_stream().to_string());
            if gives.contains_key(&key) && !taken.contains(&key) && !named.contains(&key.1) {
                let from = at(&f.member).end;
                let said = &text[from..whole.end];
                places.entry(key).or_default().entry(said.to_string()).or_default().push(from..whole.end);
            }
        }
    }
    let users = Functions::of(text);
    let mut edits = Edits::new(text);
    let mut changed = HashSet::new();
    for ((of, name), said) in places {
        let Some((said, mut places)) = said.into_iter().max_by_key(|(_, all)| all.len()) else { continue };
        places.retain(|place| users.at(place.start).is_some_and(|f| !refused.contains(&f)));
        let block = file.items.iter().find_map(|i| match i {
            Item::Impl(i)
                if i.trait_.is_none() && matches!(&*i.self_ty, Type::Path(p) if p.path.is_ident(&of)) =>
            {
                Some(i)
            }
            _ => None,
        });
        let Some(block) = block.filter(|_| places.len() >= OFTEN) else { continue };
        let start = block.brace_token.span.open().byte_range().end;
        let gives = &gives[&(of, name.clone())];
        edits.put(start..start, format!("\nfn {name}(&self) -> {gives} {{\nself.{name}{said}\n}}\n"));
        changed.extend(places.iter().filter_map(|place| users.at(place.start)));
        places.into_iter().for_each(|place| edits.put(place, "()"));
    }
    (!changed.is_empty()).then(|| (edits.rendered(&(0..text.len())), changed))
}

/// The fields that a constant stands in for, with the whole of what says so.
struct Look<'a>(Vec<(&'a syn::ExprField, Range<usize>)>);

impl<'a> Visit<'a> for Look<'a> {
    fn visit_expr_method_call(&mut self, m: &'a syn::ExprMethodCall) {
        let constant =
            |e: &Expr| matches!(e, Expr::Lit(l) if matches!(l.lit, Lit::Str(_) | Lit::Int(_) | Lit::Bool(_)));
        if m.method == "unwrap_or" && m.args.first().is_some_and(constant) {
            let on = match &*m.receiver {
                Expr::MethodCall(m) if m.method == "as_deref" => &m.receiver,
                _ => &m.receiver,
            };
            if let Expr::Field(f) = &**on {
                self.0.push((f, at(m)));
            }
        }
        visit::visit_expr_method_call(self, m);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).unwrap_or_default().into_iter().for_each(|e| self.visit_expr(e));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_field_with_the_same_words_for_nothing_has_a_method() {
        let types = "struct Account { name: Option<String>, age: Option<i32> } impl Account { fn new() -> Account { todo!() } } \
                     struct Row { name: Option<String> } impl Row { fn name(&self) -> i32 { 1 } } ";
        let uses = |of: &str, place: &str, n: usize| -> String {
            (0..n)
                .map(|i| {
                    format!("fn at_{i}_{}(it: &{of}) {{ println!(\"{{}}\", it.{place}); }} ", place.len())
                })
                .collect()
        };
        let name = "name.as_deref().unwrap_or(\"null\")";
        let text =
            format!("{types}{}{}", uses("Account", name, OFTEN), uses("Account", "age.unwrap_or(0)", 2));
        let (new, _) = defaulted(&text, &HashSet::new()).expect("it is said often");
        assert!(
            new.contains("fn name(&self) -> &str {\nself.name.as_deref().unwrap_or(\"null\")\n}"),
            "{new}"
        );
        assert_eq!(new.matches("it.name()").count(), OFTEN, "{new}");
        assert!(new.contains("it.age.unwrap_or(0)"), "{new}");
        // One that has such a method already keeps it.
        assert_eq!(defaulted(&format!("{types}{}", uses("Row", name, OFTEN)), &HashSet::new()), None);
        let one = HashSet::from(["::at_0_33".to_string()]);
        let text = format!("{types}{}", uses("Account", name, OFTEN + 1));
        let (new, _) = defaulted(&text, &one).expect("there are enough others");
        assert_eq!(new.matches("it.name()").count(), OFTEN, "{new}");
    }
}
