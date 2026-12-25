//! What a program shares is called after what it is: after the class whose variables they were, or
//! after the structure that its one list of nodes is.

use super::ids::Pool;
use super::snake;
use super::syntax::names_in;
use hashbrown::{HashMap, HashSet};
use proc_macro2::{TokenStream, TokenTree};

const ABOUT: &str = "/// Everything that the functions of the program share.\n";

/// Names of classes that say nothing of what is in them.
const EMPTY: [&str; 9] =
    ["Main", "App", "Application", "Program", "Demo", "Test", "Example", "Solution", "Runner"];

/// The program with a name of its own for what it shares. `statics` are the program's variables, by
/// their classes, `whole` is the class of what holds all, if there is one, and `entry` is the class of
/// its main function.
pub fn named(
    text: &str,
    pools: &[Pool],
    statics: &[(String, String)],
    whole: Option<&str>,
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
    let mut ways: Vec<(String, String)> = Vec::new();
    if let [nodes] = lists[..]
        && let Some(of) = nodes.of.strip_suffix("Node").filter(|of| !of.is_empty())
    {
        ways.push((of.to_string(), snake(of)));
    }
    if let Some(whole) = whole.map(short) {
        ways.push((whole.to_string(), snake(whole)));
    }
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
        let name = snake(class);
        let name = if name.split('_').count() > 2 { "state".to_string() } else { name };
        ways.push((class.to_string(), name));
    } else if lists.is_empty() {
        ways.push(("State".to_string(), "state".to_string()));
    }
    let free = |name: &str| !words.contains(name);
    let (of, name) = ways.into_iter().find(|(of, _)| free(of) && of.starts_with(char::is_uppercase))?;
    let name = [name, "state".to_string()].into_iter().find(|n| free(n) && !is_keyword(n))?;
    let mut new: HashMap<String, String> =
        HashMap::from([("World".to_string(), of.clone()), ("world".to_string(), name)]);
    // `tree.nodes` for `tree.tree_nodes`.
    let start = format!("{}_", snake(&of));
    for f in &fields {
        if let Some(rest) = f.strip_prefix(&start)
            && free(rest)
            && !is_keyword(rest)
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
    class.rsplit(['.', '$']).next().unwrap_or(class)
}

fn is_keyword(name: &str) -> bool {
    syn::parse_str::<syn::Ident>(name).is_err()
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
        let out = named(TEXT, &[], &statics, None, "app.Main").expect("it has a name");
        assert!(out.starts_with("struct Tickets {\ncount: i32,\n}\n\nimpl Tickets {"), "{out}");
        assert!(out.contains("let mut tickets = Tickets { count: 0 };"), "{out}");
        assert!(out.contains("println!(\"{} world\", tickets.next());"), "{out}");
    }

    #[test]
    fn after_nothing_in_particular() {
        let statics = [("app.Main".to_string(), "count".to_string())];
        let out = named(TEXT, &[], &statics, None, "app.Main").expect("it has a name");
        assert!(out.contains("let mut state = State { count: 0 };"), "{out}");
    }
}
