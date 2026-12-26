//! What a program shares is called after what it is: after the class whose variables they were, or
//! after the structure that its one list of nodes is.

use super::edits::at;
use super::ids::Pool;
use super::snake;
use super::syntax::{all_functions, names_in};
use hashbrown::{HashMap, HashSet};
use proc_macro2::{TokenStream, TokenTree};
use quote::ToTokens;
use syn::visit::{self, Visit};

const ABOUT: &str = "/// Everything that the functions of the program share.\n";

/// Names of classes that say nothing of what is in them.
const EMPTY: [&str; 9] =
    ["Main", "App", "Application", "Program", "Demo", "Test", "Example", "Solution", "Runner"];

/// The program with a name of its own for what it shares. `statics` are the program's variables, by
/// their classes, `whole` are the classes of what can hold all, the best one first, and `entry` is the class
/// of its main function.
pub fn named(
    text: &str,
    pools: &[Pool],
    statics: &[(String, String)],
    whole: &[&str],
    entry: &str,
) -> Option<String> {
    let file = syn::parse_file(text).ok()?;
    let world = file.items.iter().find_map(|i| match i {
        syn::Item::Struct(s) if s.ident == "World" => Some(s),
        _ => None,
    })?;
    let fields: Vec<String> =
        world.fields.iter().filter_map(|f| f.ident.as_ref().map(ToString::to_string)).collect();
    let lists: Vec<&Pool> = pools.iter().filter(|p| fields.contains(&p.name)).collect();
    let tokens: TokenStream = text.parse().ok()?;
    let mut words = HashSet::new();
    names_in(tokens.clone(), &mut words);
    let mut ways: Vec<String> = Vec::new();
    if let [nodes] = lists[..]
        && let Some(of) = nodes.of.strip_suffix("Node").filter(|of| !of.is_empty())
    {
        ways.push(of.to_string());
    }
    ways.extend(whole.iter().map(|c| short(c).to_string()));
    // The class with most of the variables.
    let mut classes: HashMap<&str, usize> = HashMap::new();
    for (class, name) in statics {
        let name = snake(name);
        if fields.iter().any(|f| *f == name || f.strip_prefix(&name).is_some_and(|r| r.starts_with('_'))) {
            *classes.entry(short(class)).or_insert(0) += 1;
        }
    }
    let most = classes.iter().max_by(|a, b| a.1.cmp(b.1).then_with(|| b.0.cmp(a.0))).map(|(c, _)| *c);
    let class = most.unwrap_or_else(|| short(entry));
    if !EMPTY.contains(&class) {
        ways.push(class.to_string());
    } else if lists.is_empty() {
        ways.push("State".to_string());
    }
    // It has the name already if that is what the program calls it.
    let free = |name: &str| {
        !words.contains(name) || name == "World" && whole.first().is_some_and(|c| short(c) == name)
    };
    let of = ways.into_iter().find(|of| free(of) && of.starts_with(char::is_uppercase))?;
    // `battle` for a `Standard1v1Battle`: what it is, without what kind of one.
    let whole = snake(&of);
    let noun = whole.rsplit('_').next().unwrap_or(&whole);
    let mut locals = Locals::default();
    locals.visit_file(&file);
    let fits = |n: &&str| !locals.0.contains(*n) && !is_keyword(n);
    let name = [noun, &whole, "state", "world"].into_iter().find(fits)?;
    let mut new: HashMap<String, String> =
        HashMap::from([("World".to_string(), of.clone()), ("world".to_string(), name.to_string())]);
    // `tree.nodes` for `tree.tree_nodes`, where no struct has both.
    let structs: Vec<HashSet<String>> = file
        .items
        .iter()
        .filter_map(|i| match i {
            syn::Item::Struct(s) => {
                Some(s.fields.iter().filter_map(|f| f.ident.as_ref()).map(ToString::to_string).collect())
            }
            _ => None,
        })
        .collect();
    let starts = [format!("{whole}_"), format!("{name}_")];
    for f in &fields {
        if let Some(rest) = starts.iter().find_map(|start| f.strip_prefix(start))
            && fits(&rest)
            && !structs.iter().any(|s| s.contains(f) && s.contains(rest))
        {
            new.insert(f.clone(), rest.to_string());
        }
    }
    let mut out = String::new();
    let mut from = 0;
    replaced(tokens, &mut |at, word| {
        let Some(new) = new.get(word) else { return };
        out.push_str(&text[from..at.start]);
        out.push_str(new);
        from = at.end;
    });
    out.push_str(&text[from..]);
    Some(out.replacen(ABOUT, "", 1))
}

/// The program with `world` for `world_`, where nothing of ours has that name any more.
pub fn plain(text: &str) -> Option<String> {
    if !text.contains("world_") {
        return None;
    }
    let file = syn::parse_file(text).ok()?;
    // A field or a function of the name is known in other places, too.
    let known = |words: TokenStream| {
        let mut found = HashSet::new();
        names_in(words, &mut found);
        found.contains("world_")
    };
    let inside = |i: &syn::Item| matches!(i, syn::Item::Fn(_) | syn::Item::Impl(_));
    let mut functions = all_functions(&file);
    if file.items.iter().filter(|i| !inside(i)).any(|i| known(i.to_token_stream()))
        || functions.any(|(_, _, sig, _)| sig.ident == "world_")
    {
        return None;
    }
    let mut out = String::new();
    let mut from = 0;
    for (_, _, sig, block) in all_functions(&file) {
        let of = at(sig).start..at(block).end;
        let tokens: TokenStream = text[of.clone()].parse().ok()?;
        let mut words = HashSet::new();
        names_in(tokens.clone(), &mut words);
        if of.start < from
            || !words.contains("world_")
            || words.contains("world")
            || text[of.clone()].contains("{world")
        {
            continue;
        }
        replaced(tokens, &mut |at, word| {
            if word == "world_" {
                out.push_str(&text[from..of.start + at.start]);
                out.push_str("world");
                from = of.start + at.end;
            }
        });
    }
    out.push_str(&text[from..]);
    (from > 0).then_some(out)
}

/// The names that locals and functions have.
#[derive(Default)]
struct Locals(HashSet<String>);

impl<'a> Visit<'a> for Locals {
    fn visit_pat_ident(&mut self, p: &'a syn::PatIdent) {
        if p.ident != "world" {
            self.0.insert(p.ident.to_string());
        }
        visit::visit_pat_ident(self, p);
    }

    fn visit_signature(&mut self, s: &'a syn::Signature) {
        self.0.insert(s.ident.to_string());
        visit::visit_signature(self, s);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        self.within(m.tokens.clone(), &mut false);
    }
}

impl Locals {
    /// The names among the arguments of a macro, and those that its text names in braces.
    fn within(&mut self, tokens: TokenStream, field: &mut bool) {
        for t in tokens {
            match t {
                TokenTree::Ident(i) if !*field && i != "world" => _ = self.0.insert(i.to_string()),
                TokenTree::Group(g) => self.within(g.stream(), &mut false),
                TokenTree::Literal(l) => {
                    let text = l.to_string();
                    let named = text.split('{').skip(1);
                    let named =
                        named.filter_map(|n| n.split(|c: char| !(c.is_alphanumeric() || c == '_')).next());
                    self.0.extend(named.map(str::to_string));
                }
                TokenTree::Punct(p) => {
                    *field = p.as_char() == '.' && !*field;
                    continue;
                }
                _ => {}
            }
            *field = false;
        }
    }
}

/// The program with the name `World` for its own class of that name, which had to have another for as
/// long as what is shared could need it.
pub fn returned(text: &str) -> Option<String> {
    let file = syn::parse_file(text).ok()?;
    let ours = file.items.iter().find_map(|i| {
        match i {
            syn::Item::Struct(s) => Some(&s.ident),
            syn::Item::Enum(e) => Some(&e.ident),
            _ => None,
        }
        .filter(|n| n.to_string().ends_with("World"))
    })?;
    let tokens: TokenStream = text.parse().ok()?;
    let mut words = HashSet::new();
    names_in(tokens.clone(), &mut words);
    if words.contains("World") {
        return None;
    }
    let mut out = String::new();
    let mut from = 0;
    replaced(tokens, &mut |at, word| {
        if ours == word {
            out.push_str(&text[from..at.start]);
            out.push_str("World");
            from = at.end;
        }
    });
    out.push_str(&text[from..]);
    Some(out)
}

fn short(class: &str) -> &str {
    class.split('<').next().unwrap_or(class).rsplit(['.', '$']).next().unwrap_or(class)
}

/// Whether Rust keeps the word for itself; `gen` is one that syn does not know of.
pub fn is_keyword(name: &str) -> bool {
    name == "gen" || syn::parse_str::<syn::Ident>(name).is_err()
}

fn replaced(tokens: TokenStream, f: &mut impl FnMut(std::ops::Range<usize>, &str)) {
    for t in tokens {
        match t {
            TokenTree::Ident(i) => f(i.span().byte_range(), &i.to_string()),
            TokenTree::Group(g) => replaced(g.stream(), f),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "/// Everything that the functions of the program share.\nstruct World {\ncount: i32,\n}\n\n\
                        impl World {\nfn next(&mut self) -> i32 { self.count += 1; self.count }\n}\n\n\
                        fn main() {\nlet mut world = World { count: 0 };\nprintln!(\"{} world\", world.next());\n}\n";

    #[test]
    fn after_the_class() {
        let statics = [("app.Tickets".to_string(), "count".to_string())];
        let out = named(TEXT, &[], &statics, &[], "app.Main").expect("it has a name");
        assert!(out.starts_with("struct Tickets {\ncount: i32,\n}\n\nimpl Tickets {"), "{out}");
        assert!(out.contains("let mut tickets = Tickets { count: 0 };"), "{out}");
        assert!(out.contains("println!(\"{} world\", tickets.next());"), "{out}");
    }

    #[test]
    fn a_short_name_that_only_fields_have() {
        let text = TEXT.replace("count", "tickets").replace("{} world", "{} tickets");
        let statics = [("app.AllMyTickets".to_string(), "tickets".to_string())];
        let out = named(&text, &[], &statics, &[], "app.Main").expect("it has a name");
        assert!(out.contains("let mut tickets = AllMyTickets { tickets: 0 };"), "{out}");
        assert!(out.contains("println!(\"{} tickets\", tickets.next());"), "{out}");
        let taken = text.replace("fn main() {", "fn main() {\nlet tickets = 1;");
        let out = named(&taken, &[], &statics, &[], "app.Main").expect("it has a name");
        assert!(out.contains("let mut all_my_tickets = AllMyTickets"), "{out}");
    }

    #[test]
    fn after_nothing_in_particular() {
        let statics = [("app.Main".to_string(), "count".to_string())];
        let out = named(TEXT, &[], &statics, &[], "app.Main").expect("it has a name");
        assert!(out.contains("let mut state = State { count: 0 };"), "{out}");
    }
}
