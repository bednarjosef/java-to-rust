//! Objects that live in a list of all that the program shares are made like any others, and one
//! function puts them there: `self.add_view(View::new(name, side))`, where each way to make a view had
//! a function of its own that did both.

use super::edits::{At, Edits, at};
use super::syntax::{all_functions, all_times, arguments, parsed, times, type_name};
use crate::visit::{self, Visit};
use hashbrown::{HashMap, HashSet};
use quote::ToTokens;
use std::collections::BTreeMap;
use syn::{Expr, Pat, Stmt};

/// How many values a function that makes and adds an object can take, if it is the only one.
const FEW: usize = 7;

/// A function that makes an object and adds it to its list.
struct Maker {
    name: String,
    whole: At,
    /// From the parameters after `self` to the last.
    params: Option<At>,
    count: usize,
    /// What is worked out before the object.
    before: Option<At>,
    made: At,
    list: String,
    gives: At,
    ret: At,
}

pub fn added(text: &str) -> Option<String> {
    let file = parsed(text)?;
    let lists = lists(&file);
    let mut count: HashMap<String, usize> = HashMap::new();
    for (_, _, sig, _) in all_functions(&file) {
        *count.entry(sig.ident.to_string()).or_default() += 1;
    }
    let mut makers: BTreeMap<String, Vec<Maker>> = BTreeMap::new();
    for item in &file.items {
        let syn::Item::Impl(i) = item else { continue };
        let Some(of) = type_name(&i.self_ty).filter(|_| i.trait_.is_none()) else { continue };
        for f in &i.items {
            if let syn::ImplItem::Fn(f) = f
                && count[&f.sig.ident.to_string()] == 1
                && let Some(maker) = maker(f)
                && let Some(made) = lists.get(&(of.clone(), maker.list.clone()))
            {
                makers.entry(made.clone()).or_default().push(maker);
            }
        }
    }
    makers.retain(|_, all| {
        let one =
            |m: &Maker| (m.list.clone(), text[m.gives.clone()].to_string(), text[m.ret.clone()].to_string());
        (all.len() > 1 || all[0].count > FEW) && all.iter().all(|m| one(m) == one(&all[0]))
    });
    if makers.is_empty() {
        return None;
    }
    let mut calls = Calls { found: HashMap::new(), within: String::new() };
    calls.visit_file(&file);
    let named = all_times(file.to_token_stream());
    let mut edits = Edits::new(text);
    let mut found = false;
    for (of, all) in &makers {
        let word = super::snake(of);
        let add = format!("add_{word}");
        let own: HashSet<&str> = all.iter().map(|m| m.name.as_str()).collect();
        // Each of them is called, and not used in any other way.
        let whole = all.iter().all(|m| {
            let calls = calls.found.get(&m.name).map_or(0, Vec::len);
            calls > 0 && named[&m.name] == calls + 1
        });
        if !whole || count.contains_key(&add) && !own.contains(add.as_str()) {
            continue;
        }
        let mut names: HashSet<String> =
            all_functions(&file).filter(|f| f.0 == *of).map(|f| f.2.ident.to_string()).collect();
        let mut functions = String::new();
        for (i, m) in all.iter().enumerate() {
            let rest = m.name.strip_prefix("add_").unwrap_or(&m.name);
            let is_all = word == rest || word.ends_with(&format!("_{rest}"));
            let said = if is_all { "new" } else { rest.strip_suffix(&format!("_{word}")).unwrap_or(rest) };
            // It adds nothing any more: `new_healer`, where `healer` is a method that has another meaning.
            let new = format!("new_{}", said.strip_prefix("new_").unwrap_or(said));
            let mut all = [said.to_string(), new, m.name.clone()].into_iter();
            let name = all
                .find(|n| syn::parse_str::<syn::Ident>(n).is_ok() && !names.contains(n))
                .unwrap_or_else(|| format!("{}_{word}_{i}", m.name));
            names.insert(name.clone());
            let params = m.params.as_ref().map_or("", |q| &text[q.clone()]);
            let before = m.before.as_ref().map_or(String::new(), |b| format!("{}\n", &text[b.clone()]));
            functions.push_str(&format!(
                "fn {name}({params}) -> Self {{\n{before}{}\n}}\n\n",
                &text[m.made.clone()]
            ));
            for call in &calls.found[&m.name] {
                let of = if call.within == *of { "Self" } else { of };
                edits.put(call.name.clone(), add.clone());
                edits.put(call.args.start..call.args.start, format!("{of}::{name}("));
                edits.put(call.args.end..call.args.end, ")");
            }
            if i > 0 {
                edits.without(m.whole.clone());
                continue;
            }
            let (ret, gives) = (&text[m.ret.clone()], &text[m.gives.clone()]);
            edits.instead(
                m.whole.clone(),
                format!(
                    "fn {add}(&mut self, {word}: {of}) -> {ret} {{\nself.{}.push({word});\n{gives}\n}}",
                    m.list
                ),
            );
        }
        let is_own = |i: &&syn::ItemImpl| i.trait_.is_none() && type_name(&i.self_ty).as_ref() == Some(of);
        let block = file.items.iter().filter_map(|i| match i {
            syn::Item::Impl(i) => Some(i),
            _ => None,
        });
        let ends = file.items.iter().find_map(|i| match i {
            syn::Item::Struct(s) if s.ident == *of => Some(at(s).end),
            _ => None,
        });
        match (block.into_iter().find(is_own), ends) {
            (Some(i), _) => {
                let start = i.brace_token.span.open().byte_range().end;
                edits.put(start..start, format!("\n{functions}"));
            }
            (None, Some(end)) => edits.put(end..end, format!("\n\nimpl {of} {{\n{functions}}}\n")),
            _ => return None,
        }
        found = true;
    }
    found.then(|| edits.rendered(&(0..text.len())))
}

/// What is in the lists that structs have: the type of the elements, if it is one of the program's
/// structs without parameters.
fn lists(file: &syn::File) -> HashMap<(String, String), String> {
    let structs: HashSet<String> = (file.items.iter())
        .filter_map(|i| match i {
            syn::Item::Struct(s) if s.generics.params.is_empty() => Some(s.ident.to_string()),
            _ => None,
        })
        .collect();
    let mut out = HashMap::new();
    for item in &file.items {
        let syn::Item::Struct(s) = item else { continue };
        for f in &s.fields {
            let (Some(name), syn::Type::Path(t)) = (&f.ident, &f.ty) else { continue };
            let Some(list) = t.path.segments.last().filter(|l| l.ident == "Vec") else { continue };
            let syn::PathArguments::AngleBracketed(of) = &list.arguments else { continue };
            if let Some(syn::GenericArgument::Type(syn::Type::Path(of))) = of.args.first()
                && let Some(of) = of.path.get_ident().map(|n| n.to_string()).filter(|n| structs.contains(n))
            {
                out.insert((s.ident.to_string(), name.to_string()), of);
            }
        }
    }
    out
}

fn maker(f: &syn::ImplItemFn) -> Option<Maker> {
    let own = syn::Ident::new("self", proc_macro2::Span::call_site());
    let same = syn::Ident::new("Self", proc_macro2::Span::call_site());
    let mut inputs = f.sig.inputs.iter();
    let Some(syn::FnArg::Receiver(on)) = inputs.next() else { return None };
    let syn::ReturnType::Type(_, ret) = &f.sig.output else { return None };
    if on.mutability.is_none() || on.reference.is_none() || !f.sig.generics.params.is_empty() {
        return None;
    }
    let [before @ .., push, Stmt::Expr(gives, None)] = &f.block.stmts[..] else { return None };
    let Stmt::Expr(Expr::MethodCall(push), Some(_)) = push else { return None };
    let Expr::Field(list) = &*push.receiver else { return None };
    let (syn::Member::Named(list), Expr::Path(on)) = (&list.member, &*list.base) else { return None };
    if push.method != "push" || !on.path.is_ident("self") {
        return None;
    }
    let plain: String = gives.to_token_stream().to_string().split_whitespace().collect();
    let last = format!("self.{list}.len()-1");
    if plain != last && plain.strip_suffix(')').and_then(|p| p.strip_suffix(last.as_str())).is_none() {
        return None;
    }
    let made = push.args.first()?;
    // `let view = View { .. };`, only to be added.
    let (before, made) = match (before, made) {
        ([before @ .., Stmt::Local(l)], Expr::Path(p)) => match (&l.pat, &l.init) {
            (Pat::Ident(name), Some(init)) if init.diverge.is_none() && p.path.is_ident(&name.ident) => {
                (before, &*init.expr)
            }
            _ => return None,
        },
        _ => (before, made),
    };
    let mut apart = !matches!(made, Expr::Path(_)) && times(made.to_token_stream(), &own) == 0;
    for s in before {
        let plain = matches!(s, Stmt::Local(l) if l.init.as_ref().is_some_and(|i| i.diverge.is_none()));
        apart &= plain && times(s.to_token_stream(), &own) == 0;
    }
    if !apart || times(f.sig.to_token_stream(), &same) > 0 || times(f.block.to_token_stream(), &same) > 0 {
        return None;
    }
    let params: Vec<At> = inputs.map(at).collect();
    let span = |all: &[At]| Some(all.first()?.start..all.last()?.end);
    let statements: Vec<At> = before.iter().map(at).collect();
    Some(Maker {
        name: f.sig.ident.to_string(),
        whole: at(f),
        params: span(&params),
        count: params.len(),
        before: span(&statements),
        made: at(made),
        list: list.to_string(),
        gives: at(gives),
        ret: at(&**ret),
    })
}

struct Call {
    name: At,
    /// What is between the brackets.
    args: At,
    within: String,
}

struct Calls {
    found: HashMap<String, Vec<Call>>,
    /// The type whose functions these are.
    within: String,
}

impl<'a> Visit<'a> for Calls {
    fn visit_item_impl(&mut self, i: &'a syn::ItemImpl) {
        self.within = type_name(&i.self_ty).unwrap_or_default();
        visit::visit_item_impl(self, i);
        self.within.clear();
    }

    fn visit_expr_method_call(&mut self, m: &'a syn::ExprMethodCall) {
        let brackets = &m.paren_token.span;
        let args = brackets.open().byte_range().end..brackets.close().byte_range().start;
        let call = Call { name: at(&m.method), args, within: self.within.clone() };
        self.found.entry(m.method.to_string()).or_default().push(call);
        visit::visit_expr_method_call(self, m);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        for e in arguments(m).unwrap_or_default() {
            self.visit_expr(e);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn what_is_made_in_two_ways_is_added_in_one() {
        let text = "struct World { views: Vec<View> }\n\
            struct View { name: String, side: i32 }\n\
            impl World {\n\
            fn add_view(&mut self, name: &str) -> usize {\n\
            let name = name.to_string();\n\
            self.views.push(View { name, side: 1 });\n\
            self.views.len() - 1\n}\n\
            fn add_far_view(&mut self, side: i32) -> usize {\n\
            self.views.push(View { name: String::new(), side });\n\
            self.views.len() - 1\n}\n\
            fn both(&mut self) { self.add_view(\"a\"); self.add_far_view(2); }\n}\n";
        let new = super::added(text).unwrap();
        assert!(new.contains("self.add_view(View::new(\"a\")); self.add_view(View::far(2));"), "{new}");
        assert!(new.contains("fn add_view(&mut self, view: View) -> usize {"), "{new}");
        assert_eq!(new.matches(".push(").count(), 1, "{new}");
        // One whose name the type has for something else already.
        let far = format!("{text}impl View {{\nfn far(&self) -> bool {{ self.side > 9 }}\n}}\n");
        let new = super::added(&far).unwrap();
        assert!(new.contains("self.add_view(View::new_far(2));"), "{new}");
    }
}
