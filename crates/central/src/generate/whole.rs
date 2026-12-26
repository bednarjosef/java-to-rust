//! An object is made with all that it begins with: what it is given right after it was made goes
//! into it at once, `Self { shipped: true, ..Self::new(customer) }`, also where it goes into a list of
//! all such objects first: `let view = self.add_view(View::new()); self.views[view].side = side;`.

use super::edits::{At, Edits, at};
use super::syntax::{is_name, names_in, still, type_name};
use hashbrown::{HashMap, HashSet};
use quote::ToTokens;
use syn::visit::{self, Visit};
use syn::{Block, Expr, Item, Stmt};

/// The program whose objects are made like that.
pub fn whole(text: &str) -> Option<String> {
    let file = syn::parse_file(text).ok()?;
    let mut types = Types::default();
    for i in &file.items {
        match i {
            Item::Struct(s) => {
                let fields = s.fields.iter().filter_map(|f| f.ident.as_ref().map(ToString::to_string));
                types.fields.insert(s.ident.to_string(), fields.collect());
            }
            Item::Impl(i) if i.trait_.is_none() => {
                let Some(of) = type_name(&i.self_ty) else { continue };
                for f in &i.items {
                    let syn::ImplItem::Fn(f) = f else { continue };
                    let gives = matches!(&f.sig.output, syn::ReturnType::Type(_, t)
                        if type_name(t).is_some_and(|t| t == of || t == "Self"));
                    if let Some(list) = adds(f) {
                        types.lists.insert(f.sig.ident.to_string(), list);
                    }
                    if gives && f.sig.receiver().is_none() {
                        let quiet = matches!(&f.block.stmts[..], [Stmt::Expr(e, None)] if quiet(e));
                        types.makers.insert((of.clone(), f.sig.ident.to_string()), quiet);
                    }
                }
            }
            _ => {}
        }
    }
    let mut step = Step { text, types: &types, of: None, edits: Edits::new(text), found: false };
    step.visit_file(&file);
    step.found.then(|| step.edits.rendered(&(0..text.len())))
}

#[derive(Default)]
struct Types {
    /// The fields of each struct.
    fields: HashMap<String, HashSet<String>>,
    /// The functions that make an object, and whether that is all that they do.
    makers: HashMap<(String, String), bool>,
    /// The functions that put an object into a list, with the names of the lists.
    lists: HashMap<String, String>,
}

/// The list to which the function adds what it is given, if it does nothing else.
fn adds(f: &syn::ImplItemFn) -> Option<String> {
    let [Stmt::Expr(Expr::MethodCall(push), Some(_)), Stmt::Expr(..)] = &f.block.stmts[..] else {
        return None;
    };
    let (Expr::Field(list), Some(Expr::Path(what))) = (&*push.receiver, push.args.first()) else {
        return None;
    };
    let given = |a: &syn::FnArg| {
        matches!(a, syn::FnArg::Typed(a)
        if a.pat.to_token_stream().to_string() == what.to_token_stream().to_string())
    };
    let on_self = matches!(&*list.base, Expr::Path(p) if p.path.is_ident("self"));
    (push.method == "push" && on_self && f.sig.inputs.len() == 2 && f.sig.inputs.iter().any(given))
        .then(|| list.member.to_token_stream().to_string())
}

struct Step<'a> {
    text: &'a str,
    types: &'a Types,
    /// What `Self` is.
    of: Option<String>,
    edits: Edits<'a>,
    found: bool,
}

/// Whether nothing shows of when the expression is worked out.
fn quiet(e: &Expr) -> bool {
    match e {
        Expr::Struct(s) => s.fields.iter().all(|f| quiet(&f.expr)) && s.rest.as_deref().is_none_or(quiet),
        Expr::Call(c) => {
            let library = |p: &syn::Path| {
                let of = p.segments.first().map(|s| s.ident.to_string()).unwrap_or_default();
                p.segments.len() == 1 && of == "Some"
                    || p.segments.len() == 2
                        && [
                            "Vec", "String", "HashMap", "HashSet", "BTreeMap", "BTreeSet", "VecDeque", "Rc",
                            "Box",
                        ]
                        .contains(&of.as_str())
            };
            matches!(&*c.func, Expr::Path(p) if library(&p.path)) && c.args.iter().all(quiet)
        }
        Expr::MethodCall(c) => c.method == "clone" && quiet(&c.receiver),
        Expr::Binary(b) => quiet(&b.left) && quiet(&b.right),
        Expr::Array(a) => a.elems.iter().all(quiet),
        Expr::Tuple(t) => t.elems.iter().all(quiet),
        e => still(e),
    }
}

/// What an object is first.
enum Made<'e> {
    /// `T { .. }` with all fields.
    Written(&'e syn::ExprStruct),
    /// `T::new(..)`, with the type as it is written.
    Called(At),
}

impl Step<'_> {
    fn made<'e>(&self, e: &'e Expr) -> Option<(String, Made<'e>, bool)> {
        let named = |i: &syn::Ident| {
            if i == "Self" { self.of.clone() } else { Some(i.to_string()) }
        };
        match e {
            Expr::Struct(s) if s.rest.is_none() => {
                let of = named(s.path.get_ident()?)?;
                self.types.fields.contains_key(&of).then(|| (of, Made::Written(s), quiet(e)))
            }
            Expr::Call(c) => {
                let Expr::Path(p) = &*c.func else { return None };
                let [first, name] = &p.path.segments.iter().collect::<Vec<_>>()[..] else { return None };
                let of = named(&first.ident)?;
                let alone = self.types.makers.get(&(of.clone(), name.ident.to_string()))?;
                let quiet = *alone && c.args.iter().all(quiet);
                self.types.fields.contains_key(&of).then(|| (of, Made::Called(at(*first)), quiet))
            }
            _ => None,
        }
    }

    /// `let view = self.add_view(View::new());`, and what the view is given then.
    fn added(&mut self, b: &Block, i: usize) -> Option<()> {
        let Stmt::Local(l) = &b.stmts[i] else { return None };
        let (syn::Pat::Ident(name), Some(init)) = (&l.pat, &l.init) else { return None };
        let Expr::MethodCall(add) = &*init.expr else { return None };
        let list = self.types.lists.get(&add.method.to_string())?;
        let (of, made, alone) = self.made(add.args.first()?)?;
        let word = name.ident.to_string();
        let plain = |e: &dyn ToTokens| e.to_token_stream().to_string().replace(' ', "");
        let place = format!("{}.{list}[{word}]", plain(&add.receiver));
        // The names under which it is borrowed, each with its statement, and what it is given.
        let mut lent: Vec<(String, At)> = Vec::new();
        let mut given: Vec<(String, &Expr, At)> = Vec::new();
        let mut last = i;
        for (at_, s) in b.stmts.iter().enumerate().skip(i + 1) {
            match s {
                Stmt::Local(syn::Local { pat: syn::Pat::Ident(own), init: Some(init), .. })
                    if init.diverge.is_none()
                        && matches!(&*init.expr, Expr::Reference(r) if r.mutability.is_some() && plain(&r.expr) == place) =>
                {
                    lent.push((own.ident.to_string(), at(s)));
                    continue;
                }
                Stmt::Expr(Expr::Assign(a), Some(_)) => {
                    let Expr::Field(f) = &*a.left else { break };
                    let syn::Member::Named(field) = &f.member else { break };
                    let field = field.to_string();
                    let mut words = HashSet::new();
                    names_in(a.right.to_token_stream(), &mut words);
                    let on = plain(&f.base);
                    let there = match &made {
                        Made::Written(s) => s.fields.iter().find(|f| plain(&f.member) == field),
                        Made::Called(_) => None,
                    };
                    let fits = (on == place || lent.iter().any(|(own, _)| *own == on))
                        && !words.contains(&word)
                        && !lent.iter().any(|(own, _)| words.contains(own))
                        && self.types.fields[&of].contains(&field)
                        && given.iter().all(|(g, ..)| *g != field)
                        && there.is_none_or(|f| quiet(&f.expr))
                        && (alone || quiet(&a.right));
                    if !fits {
                        break;
                    }
                    given.push((field, &a.right, at(s)));
                    last = at_;
                }
                _ => break,
            }
        }
        if given.is_empty() {
            return None;
        }
        let own: Vec<(String, String)> = given
            .iter()
            .map(|(f, e, _)| (f.clone(), format!("{f}: {}", self.edits.rendered(&at(*e)))))
            .collect();
        let arg = at(add.args.first()?);
        let first = self.edits.rendered(&arg);
        let new = match made {
            Made::Called(of) => {
                let own: Vec<&str> = own.iter().map(|o| o.1.as_str()).collect();
                format!("{} {{ {}, ..{first} }}", &self.text[of], own.join(", "))
            }
            Made::Written(s) => {
                let fields: Vec<String> = (s.fields.iter())
                    .map(|f| match own.iter().find(|o| o.0 == plain(&f.member)) {
                        Some(o) => o.1.clone(),
                        None => self.edits.rendered(&at(f)),
                    })
                    .collect();
                format!("{} {{ {} }}", &self.text[at(&s.path)], fields.join(", "))
            }
        };
        self.edits.instead(arg, new);
        for (_, _, s) in given {
            self.edits.without(s);
        }
        // A name that nothing uses any more goes with it.
        for (own, s) in lent {
            let mut words = HashSet::new();
            b.stmts[last + 1..].iter().for_each(|s| names_in(s.to_token_stream(), &mut words));
            if !words.contains(&own) {
                self.edits.without(s);
            }
        }
        self.found = true;
        Some(())
    }

    fn block(&mut self, b: &Block) {
        for (i, s) in b.stmts.iter().enumerate() {
            if self.added(b, i).is_some() {
                continue;
            }
            let Stmt::Local(l) = s else { continue };
            let (syn::Pat::Ident(name), Some(init)) = (&l.pat, &l.init) else { continue };
            if init.diverge.is_some() || name.mutability.is_none() || name.by_ref.is_some() {
                continue;
            }
            let Some((of, made, alone)) = self.made(&init.expr) else { continue };
            let word = name.ident.to_string();
            let mut given: Vec<(String, &Expr)> = Vec::new();
            for s in &b.stmts[i + 1..] {
                let Stmt::Expr(Expr::Assign(a), Some(_)) = s else { break };
                let Expr::Field(f) = &*a.left else { break };
                let syn::Member::Named(field) = &f.member else { break };
                let mut words = HashSet::new();
                names_in(a.right.to_token_stream(), &mut words);
                let field = field.to_string();
                // What it has there first is worked out for nothing else.
                let first = match &made {
                    Made::Written(s) => {
                        s.fields.iter().find(|f| f.member.to_token_stream().to_string() == field)
                    }
                    Made::Called(_) => None,
                };
                let fits = is_name(&f.base, &word)
                    && !words.contains(&word)
                    && self.types.fields[&of].contains(&field)
                    && given.iter().all(|(g, _)| *g != field)
                    && first.is_none_or(|f| quiet(&f.expr))
                    && (alone || quiet(&a.right));
                if !fits {
                    break;
                }
                given.push((field, &a.right));
            }
            if given.is_empty() {
                continue;
            }
            let after = i + 1 + given.len();
            let value = |e: &Expr| self.edits.rendered(&at(e));
            let own: Vec<String> = given.iter().map(|(f, e)| format!("{f}: {}", value(e))).collect();
            let new = match made {
                Made::Called(of) => {
                    format!("{} {{ {}, ..{} }}", &self.text[of], own.join(", "), value(&init.expr))
                }
                Made::Written(s) => {
                    let fields = s.fields.iter().map(|f| {
                        let field = f.member.to_token_stream().to_string();
                        let new = given.iter().position(|(g, _)| *g == field);
                        new.map_or_else(|| self.edits.rendered(&at(f)), |n| own[n].clone())
                    });
                    let fields: Vec<String> = fields.collect();
                    format!("{} {{ {} }}", &self.text[at(&s.path)], fields.join(", "))
                }
            };
            let end = at(&b.stmts[after - 1]).end;
            // It is what the block gives, and has no need of a name.
            let last = matches!(&b.stmts[after..], [Stmt::Expr(e, None)] if is_name(e, &word));
            if last {
                self.edits.instead(at(s).start..at(&b.stmts[after]).end, new);
            } else {
                let start = at(s).start..at(&init.expr).start;
                let new = format!("{}{new};", &self.text[start.clone()]);
                self.edits.instead(start.start..end, new);
            }
            self.found = true;
        }
    }
}

impl<'e> Visit<'e> for Step<'_> {
    fn visit_item_impl(&mut self, i: &'e syn::ItemImpl) {
        self.of = type_name(&i.self_ty);
        visit::visit_item_impl(self, i);
        self.of = None;
    }

    fn visit_block(&mut self, b: &'e Block) {
        visit::visit_block(self, b);
        self.block(b);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORDER: &str = "struct Order {\nof: String,\nside: i32,\nnote: Option<String>,\n}\n\n\
                         impl Order {\nfn new(of: String) -> Self {\nSelf { of, side: 1, note: None }\n}\n\n";

    fn new(body: &str) -> String {
        let text = format!("{ORDER}fn made(of: String) -> Self {{\n{body}\n}}\n}}\n");
        let new = whole(&text).unwrap_or(text);
        let (_, body) = new.split_once("fn made(of: String) -> Self {\n").expect("the function is there");
        body.strip_suffix("\n}\n}\n").expect("it ends").to_string()
    }

    #[test]
    fn what_comes_right_after_goes_into_it() {
        let code = "let mut order = Self::new(of);\norder.side = -1;\norder.note = Some(note());\norder";
        assert_eq!(new(code), "Self { side: -1, note: Some(note()), ..Self::new(of) }");
        let code =
            "let mut order = Self { of, side: 1, note: None };\norder.side = 3;\norder.check();\norder";
        let expected = "let mut order = Self { of, side: 3, note: None };\norder.check();\norder";
        assert_eq!(new(code), expected);
    }

    #[test]
    fn what_a_first_value_does_is_done() {
        let code = "let mut order = Self { of, side: count(), note: None };\norder.side = 3;\norder";
        assert_eq!(new(code), code);
    }

    #[test]
    fn what_is_added_first_has_it_too() {
        let text = |made: &str| {
            format!(
                "struct World {{ views: Vec<View> }}\nstruct View {{ name: String, side: i32 }}\n\
                 impl View {{ fn new() -> Self {{ Self {{ name: String::new(), side: 0 }} }} }}\n\
                 impl World {{\nfn add_view(&mut self, view: View) -> usize {{\nself.views.push(view);\n\
                 self.views.len() - 1\n}}\n\
                 fn tower(&mut self, name: String) -> usize {{\n{made}view\n}}\n}}\n"
            )
        };
        let old = "let view = self.add_view(View::new());\nlet this = &mut self.views[view];\n\
                   this.name = name;\nself.views[view].side = 2;\n";
        let new = "let view = self.add_view(View { name: name, side: 2, ..View::new() });\n";
        assert_eq!(whole(&text(old)), Some(text(new)));
    }

    #[test]
    fn what_needs_the_object_stays_after_it() {
        let code = "let mut order = Self::new(of);\norder.side = order.of.len() as i32;\norder";
        assert_eq!(new(code), code);
    }
}
