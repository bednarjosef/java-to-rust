//! A field that has the name of one that its superclass has gets a name of its own: an object has
//! both, and what is known of a field is known by its name.

use crate::ir::*;
use crate::specialize::Closed;
use hashbrown::{HashMap, HashSet};

pub fn improve(p: &mut Closed) {
    let mut names: HashMap<(String, String), String> = HashMap::new();
    for (c, class) in &p.classes {
        for f in class.fields.iter().filter(|f| !f.is_static) {
            let above = p.supers(c).any(|s| p.declaring(s, &f.name).is_some());
            if above {
                names.insert((c.clone(), f.name.clone()), String::new());
            }
        }
    }
    if names.is_empty() {
        return;
    }
    let mut taken: HashSet<String> =
        p.classes.values().flat_map(|c| &c.fields).map(|f| f.name.clone()).collect();
    for ((class, field), name) in &mut names {
        *name = own(&p.classes[class].short, field);
        while !taken.insert(name.clone()) {
            name.push('2');
        }
    }
    for (c, class) in &mut p.classes {
        for f in &mut class.fields {
            if let Some(name) = names.get(&(c.clone(), f.name.clone())) {
                f.name.clone_from(name);
            }
        }
    }
    let mut rename = |e: &mut Expr| {
        if let ExprKind::Field { class, name, .. } = &mut e.kind
            && let Some(own) = names.get(&(class.clone(), name.clone()))
        {
            name.clone_from(own);
        }
    };
    for body in p.methods.values_mut().filter_map(|m| m.body.as_mut()) {
        rewrite_stmts(body, &mut rename);
    }
    p.statics.iter_mut().filter_map(|s| s.init.as_mut()).for_each(|e| rewrite(e, &mut rename));
}

/// `movedOuter`, for the field `outer` of a class `Moved`.
fn own(class: &str, field: &str) -> String {
    let turned = |s: &str, up: bool| {
        let mut rest = s.chars();
        let first = rest.next().map(|c| if up { c.to_ascii_uppercase() } else { c.to_ascii_lowercase() });
        first.into_iter().chain(rest).collect::<String>()
    };
    turned(class, false) + &turned(field, true)
}
