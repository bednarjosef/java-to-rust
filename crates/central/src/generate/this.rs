//! `this` says nothing. An object that a function makes in a list is its `id` there, and one that it only
//! looks at is what its type is: `let id = UnitId(self.units.len());`, `let lock = &mut self.locks[at];`.
//! And what a kind of a thing has is called like the kind: `Kind::Shot(shot)` for `Kind::Shot(unit_shot)`,
//! and where there are runs of many kinds, the `chain_shot_run` that a function is about is the `run`.

use super::edits::Edits;
use super::snake;
use super::syntax::{all_functions, names_in, parsed, renamed, type_name};
use super::typed::{Locals, Types};
use crate::visit::{self, Visit};
use hashbrown::HashSet;
use quote::ToTokens;
use syn::{Expr, Pat};

/// How many words a name has at least that says no more than its last one.
const WORDS: usize = 3;

/// How many types there are at least that end with such a word.
const ALIKE: usize = 3;

/// The program without a local called `this`.
pub fn this(text: &str) -> Option<String> {
    let file = parsed(text)?;
    let types = Types::new(&file);
    let kinds: Vec<String> = file
        .items
        .iter()
        .filter_map(|i| match i {
            syn::Item::Struct(syn::ItemStruct { ident, .. })
            | syn::Item::Enum(syn::ItemEnum { ident, .. }) => Some(snake(&ident.to_string())),
            _ => None,
        })
        .collect();
    let long: HashSet<&String> = kinds
        .iter()
        .filter(|k| {
            let alike = kinds.iter().filter(|o| last(o) == last(k) && o != k).count() + 1;
            k.split('_').count() >= WORDS && alike >= ALIKE
        })
        .collect();
    let mut edits = Edits::new(text);
    let mut found = false;
    for (of, _, sig, block) in all_functions(&file) {
        let mut all = These::default();
        all.visit_signature(sig);
        all.visit_block(block);
        let runs: Vec<&String> = all.names.iter().filter(|n| long.contains(n)).collect();
        if all.values.is_empty() && all.with.is_empty() && runs.is_empty() {
            continue;
        }
        let mut words = HashSet::new();
        names_in(sig.inputs.to_token_stream(), &mut words);
        names_in(block.to_token_stream(), &mut words);
        let mut better = |old: &str, names: Vec<String>, words: &mut HashSet<String>| {
            let new = names.into_iter().find(|n| is_word(n) && !words.contains(n));
            let Some(new) = new.filter(|_| !all.short.contains(old)) else { return };
            renamed(sig.inputs.to_token_stream(), old, &new, &mut edits);
            renamed(block.to_token_stream(), old, &new, &mut edits);
            words.insert(new);
            found = true;
        };
        let locals = Locals::new(&of, sig, block);
        // One that has several of them has one name for all, if they are alike.
        let names: HashSet<Option<Vec<String>>> =
            all.values.iter().map(|v| v.and_then(|v| names(v, &types, &locals))).collect();
        if names.len() == 1
            && let Some(Some(names)) = names.into_iter().next()
        {
            better("this", names, &mut words);
        }
        for (old, what) in &all.with {
            better(old, vec![what.clone()], &mut words);
        }
        for old in &runs {
            let word = last(old);
            if runs.iter().all(|o| o == old || last(o) != word) {
                better(old, vec![word.to_string()], &mut words);
            }
        }
    }
    found.then(|| edits.rendered(&(0..text.len())))
}

/// Whether it can be a name.
fn is_word(name: &str) -> bool {
    syn::parse_str::<syn::Ident>(name).is_ok()
}

/// The last word of a name.
fn last(name: &str) -> &str {
    name.rsplit('_').next().unwrap_or_default()
}

/// What such a value can be called.
fn names(value: &Expr, types: &Types, locals: &Locals) -> Option<Vec<String>> {
    if let Expr::Call(c) = value
        && let Expr::Path(p) = &*c.func
        && let Some(noun) = p.path.segments.last()?.ident.to_string().strip_suffix("Id")
    {
        let noun = snake(noun);
        return Some(vec!["id".to_string(), last(&noun).to_string(), format!("{noun}_id"), noun]);
    }
    let Expr::Reference(r) = value else { return None };
    let noun = snake(&type_name(&types.of(&r.expr, locals)?)?);
    let lists = ["vec", "map", "set", "option", "string", "str"];
    let short = last(&noun).to_string();
    (!lists.iter().any(|l| short.ends_with(l))).then(|| vec![short, noun])
}

/// What is called `this`, or `this_unit`, or has a longer name than the kind that it is of.
#[derive(Default)]
struct These<'a> {
    values: Vec<Option<&'a Expr>>,
    with: Vec<(String, String)>,
    /// All names that patterns give.
    names: std::collections::BTreeSet<String>,
    /// Those that are the name of a field as well: `Unit { this }`.
    short: HashSet<String>,
}

impl<'a> Visit<'a> for These<'a> {
    fn visit_local(&mut self, l: &'a syn::Local) {
        if let (Pat::Ident(p), Some(init)) = (&l.pat, &l.init)
            && p.ident == "this"
        {
            self.values.push(Some(&init.expr));
            self.visit_expr(&init.expr);
            return;
        }
        visit::visit_local(self, l);
    }

    fn visit_pat_ident(&mut self, p: &'a syn::PatIdent) {
        let name = p.ident.to_string();
        self.names.insert(name.clone());
        if name == "this" {
            self.values.push(None);
        } else if let Some(what) = name.strip_prefix("this_")
            && !self.with.iter().any(|(n, _)| *n == name)
        {
            self.with.push((name.clone(), what.to_string()));
        }
        visit::visit_pat_ident(self, p);
    }

    fn visit_pat(&mut self, p: &'a Pat) {
        if let Pat::TupleStruct(t) = p
            && let (Some(kind), [Pat::Ident(name)]) =
                (t.path.segments.last(), &t.elems.iter().collect::<Vec<_>>()[..])
        {
            let (kind, name) = (snake(&kind.ident.to_string()), name.ident.to_string());
            if name.ends_with(&format!("_{kind}")) && !self.with.iter().any(|(n, _)| *n == name) {
                self.with.push((name, kind));
            }
        }
        visit::visit_pat(self, p);
    }

    fn visit_field_value(&mut self, f: &'a syn::FieldValue) {
        if let syn::Member::Named(n) = &f.member
            && f.colon_token.is_none()
        {
            self.short.insert(n.to_string());
        }
        visit::visit_field_value(self, f);
    }

    fn visit_field_pat(&mut self, f: &'a syn::FieldPat) {
        if let syn::Member::Named(n) = &f.member
            && f.colon_token.is_none()
        {
            self.short.insert(n.to_string());
        }
        visit::visit_field_pat(self, f);
    }
}

#[cfg(test)]
mod tests {
    use super::this;

    #[test]
    fn this_is_called_what_it_is() {
        let of = |body: &str| {
            format!(
                "struct Unit {{ health: i32 }}\nstruct World {{ units: Vec<Unit> }}\nimpl World {{\n\
                 fn add(&mut self, health: i32) -> UnitId {{ {body} }}\n}}\n"
            )
        };
        let made = "let this = UnitId(self.units.len()); self.units.push(Unit { health }); \
                    let this_unit = &self.units[this]; say(format!(\"{this:?}\"), this_unit); this";
        let new = this(&of(made)).expect("it is called that");
        assert!(new.contains("let id = UnitId("), "{new}");
        assert!(new.contains("let unit = &self.units[id]; say(format!(\"{id:?}\"), unit); id"), "{new}");
        let seen = "let this = &mut self.units[0]; this.health = health; UnitId(0)";
        let new = this(&of(seen)).expect("it is called that");
        assert!(new.contains("let unit = &mut self.units[0]; unit.health = health;"), "{new}");
        let kind = "match unit { Kind::Shot(unit_shot) => unit_shot.id, _ => UnitId(0) }";
        let new = this(&of(kind)).expect("it is called like the kind");
        assert!(new.contains("Kind::Shot(shot) => shot.id"), "{new}");
        let runs = "struct HookPullRun {}\nstruct BombRun {}\nstruct FallRun {}\n".to_string();
        let text = "let hook_pull_run = self.hook_run(); let by = hook_pull_run.by; UnitId(by)";
        let new = this(&(runs.clone() + &of(text))).expect("it is one of many runs");
        assert!(new.contains("let run = self.hook_run(); let by = run.by;"), "{new}");
        assert!(this(&(runs + &of("let hook_pull_run = 0; Hook { hook_pull_run }"))).is_none());
        let taken =
            "let this = UnitId(0); let id = 3; let unit = 4; let unit_id = 5; say(id, unit, unit_id); this";
        assert!(this(&of(taken)).is_none());
    }
}
