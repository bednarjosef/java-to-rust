//! Names for classes that the program has given none: that of the method that makes the object, of
//! the variable or of the field that gets it. `Command insert(String s) { return new Command() {..} }`
//! makes a `Command::Insert`.

use crate::ir::*;
use crate::specialize::Closed;
use hashbrown::{HashMap, HashSet};
use std::cell::RefCell;

/// Methods that say nothing of what they make.
const VAGUE: [&str; 12] =
    ["get", "make", "create", "build", "of", "from", "main", "new", "instance", "apply", "run", "iterator"];

pub fn title(p: &mut Closed) {
    let nameless: HashSet<String> = p.classes.keys().filter(|c| is_nameless(c)).cloned().collect();
    if nameless.is_empty() {
        return;
    }
    let made = |e: &Expr| {
        let mut e = e;
        while let ExprKind::Cast(inner) = &e.kind {
            e = inner;
        }
        match (&e.kind, &e.ty) {
            (ExprKind::New { .. }, Type::Class(c, _)) if nameless.contains(c) => Some(c.clone()),
            _ => None,
        }
    };
    // How often an object of the class is made, and the names that there are for it.
    let mut times: HashMap<String, usize> = HashMap::new();
    let names: RefCell<Vec<(String, String)>> = RefCell::default();
    for ((_, _), m) in &p.methods {
        let body = m.body.as_deref().unwrap_or_default();
        walk(
            body,
            &mut |e| {
                if let Some(c) = made(e) {
                    *times.entry(c).or_default() += 1;
                }
                if let ExprKind::Assign { target, value } = &e.kind
                    && let Some(c) = made(value)
                    && let ExprKind::Field { name, .. }
                    | ExprKind::Static { name, .. }
                    | ExprKind::Local(name) = &target.kind
                {
                    names.borrow_mut().push((c, name.clone()));
                }
            },
            &mut |s| match &s.kind {
                StmtKind::Let { name, init: Some(e), .. } => {
                    names.borrow_mut().extend(made(e).map(|c| (c, name.clone())))
                }
                StmtKind::Return(Some(e)) if m.kind != MethodKind::Ctor => {
                    names.borrow_mut().extend(made(e).map(|c| (c, m.short.clone())));
                }
                _ => {}
            },
        );
    }
    for s in &p.statics {
        if let Some(e) = &s.init {
            walk_expr(
                e,
                &mut |e| made(e).into_iter().for_each(|c| *times.entry(c).or_default() += 1),
                &mut |_| {},
            );
            names.borrow_mut().extend(made(e).map(|c| (c, s.name.clone())));
        }
    }
    let mut taken: HashSet<String> = p.classes.values().map(|c| c.short.clone()).collect();
    taken.extend(crate::generate::TAKEN.map(str::to_string));
    let titles: Vec<(String, String)> = names
        .into_inner()
        .iter()
        .filter(|(c, _)| times.get(c) == Some(&1))
        .filter_map(|(c, name)| Some((c.clone(), worded(name)?)))
        .collect();
    for (c, title) in &titles {
        // A name for several of them is one for none.
        let alone = titles.iter().filter(|(_, t)| t == title).count() == 1;
        if alone && taken.insert(title.clone()) {
            p.classes.get_mut(c).expect("a class that is made").short = title.clone();
        }
    }
}

/// Whether the class's name only tells it apart: `Shape$1`, or that of a function's object.
pub fn is_nameless(name: &str) -> bool {
    let last = name.split('<').next().unwrap_or(name).rsplit('$').next().unwrap_or(name);
    let number = last.strip_prefix("Lambda").unwrap_or(last);
    name.contains('$') && !number.is_empty() && number.chars().all(|c| c.is_ascii_digit())
}

/// `Insert` for `insert`, `Circle` for `newCircle`; none for a name that says too little.
fn worded(name: &str) -> Option<String> {
    let name = name.split('#').next().unwrap_or(name);
    let whole = crate::generate::snake(name);
    let whole = whole.trim_end_matches('_');
    let rest = ["get_", "make_", "create_", "build_", "new_"].iter().find_map(|w| whole.strip_prefix(w));
    let words = rest.unwrap_or(whole);
    let title = crate::generate::camel(words);
    (words.len() > 2 && !VAGUE.contains(&words) && title.starts_with(|c: char| c.is_ascii_uppercase()))
        .then_some(title)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words() {
        assert_eq!(worded("insert#3").as_deref(), Some("Insert"));
        assert_eq!(worded("newRedCircle").as_deref(), Some("RedCircle"));
        assert_eq!(worded("BY_NAME").as_deref(), Some("ByName"));
        assert_eq!(worded("create"), None);
        assert_eq!(worded("x"), None);
    }

    #[test]
    fn nameless() {
        assert!(is_nameless("Editor$2"));
        assert!(is_nameless("Rule$Lambda12"));
        assert!(!is_nameless("Editor$1Local"));
        assert!(!is_nameless("Editor"));
    }
}
