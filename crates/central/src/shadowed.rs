//! Fields that have the name of one that the class has from above. An object has both, and Rust
//! knows them by their names, so the one below gets the name of its class with it: `square_name`.

use crate::ir::*;
use hashbrown::{HashMap, HashSet};

pub fn improve(p: &mut Program) {
    let new = names(p);
    if new.is_empty() {
        return;
    }
    let mut change = |e: &mut Expr| {
        if let ExprKind::Field { class, name, .. } = &mut e.kind
            && let Some(other) = new.get(&(class.clone(), name.clone()))
        {
            *name = other.clone();
        }
    };
    for c in &mut p.classes {
        for f in &mut c.fields {
            if let Some(name) = new.get(&(c.name.clone(), f.name.clone())).filter(|_| !f.is_static) {
                f.name = name.clone();
            }
            f.init.iter_mut().for_each(|e| rewrite(e, &mut change));
        }
        c.constants.iter_mut().flat_map(|k| &mut k.args).for_each(|e| rewrite(e, &mut change));
        c.methods.iter_mut().filter_map(|m| m.body.as_mut()).for_each(|b| rewrite_stmts(b, &mut change));
    }
}

/// The new names of the fields that need one, by their class and name.
fn names(p: &Program) -> HashMap<(String, String), String> {
    let above: HashMap<&str, Vec<&str>> = p
        .classes
        .iter()
        .map(|c| {
            let supers =
                c.supers.iter().filter_map(|s| if let Type::Class(n, _) = s { Some(&**n) } else { None });
            (&*c.name, supers.collect())
        })
        .collect();
    let named: HashMap<&str, &Class> = p.classes.iter().map(|c| (&*c.name, c)).collect();
    let mut taken: HashSet<String> =
        p.classes.iter().flat_map(|c| &c.fields).map(|f| f.name.clone()).collect();
    let mut new: HashMap<(String, String), String> = HashMap::new();
    for c in &p.classes {
        let mut open = above[&*c.name].clone();
        let mut known: HashSet<&str> = HashSet::new();
        let mut seen = HashSet::new();
        while let Some(class) = open.pop() {
            if let Some(class) = named.get(class).filter(|_| seen.insert(class)) {
                known.extend(class.fields.iter().filter(|f| !f.is_static).map(|f| &*f.name));
                open.extend(&above[&*class.name]);
            }
        }
        for f in c.fields.iter().filter(|f| !f.is_static && known.contains(&*f.name)) {
            // The object around the object is called what it is.
            let around = match &f.ty {
                Type::Class(of, _) if f.name == "outer" => named.get(&**of),
                _ => None,
            };
            let name = match around {
                Some(around) => lower(&around.short),
                None => lower(&c.short) + &upper(&f.name),
            };
            let name = (1..).map(|n| if n == 1 { name.clone() } else { format!("{name}{n}") });
            let name = name.into_iter().find(|n| !taken.contains(n)).expect("a name");
            taken.insert(name.clone());
            new.insert((c.name.clone(), f.name.clone()), name);
        }
    }
    new
}

fn lower(name: &str) -> String {
    name.chars().take(1).flat_map(char::to_lowercase).chain(name.chars().skip(1)).collect()
}

fn upper(name: &str) -> String {
    name.chars().take(1).flat_map(char::to_uppercase).chain(name.chars().skip(1)).collect()
}
