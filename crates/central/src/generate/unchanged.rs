//! The statics that hold the same from the start to the end: a `static` of Rust each, `LazyLock` where
//! its value has to be worked out. Whoever reads one needs nothing that the program shares.

use super::Gen;
use crate::infer::{Shape, Ty};
use crate::ir::*;
use crate::plan::Form;
use hashbrown::HashSet;

/// How such a static has its value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Held {
    /// It is written out.
    Written,
    /// It is worked out when something first asks for it.
    WorkedOut,
}

impl Gen<'_> {
    /// Whether nothing changes the static, nor anything in it, and how it has its value.
    pub fn held_static(&self, class: &str, name: &str) -> Option<Held> {
        let key = (class.to_string(), name.to_string());
        if let Some(known) = self.held.borrow().get(&key) {
            return *known;
        }
        let is = self.as_held(&key);
        self.held.borrow_mut().insert(key, is);
        is
    }

    fn as_held(&self, key: &(String, String)) -> Option<Held> {
        if self.d.worked_out.contains(key) || self.constant(&key.0, &key.1).is_some() {
            return None;
        }
        let s = self.p.statics.iter().find(|s| s.class == key.0 && s.name == key.1)?;
        let init = s.init.as_ref()?;
        let given = self.plan.does.values().any(|d| d.assigns.contains(key)) || self.given_at_start(key);
        let mut counts = false;
        walk_expr(init, &mut |e| counts |= sets(e).is_some(), &mut |_| {});
        let ty = self.f.statics[key];
        let made = [Stmt { line: init.line, kind: StmtKind::Expr(init.clone()) }];
        if given || counts || !self.lasts(ty, &mut Vec::new()) || self.plan.touches.tells(self.p, &made) {
            return None;
        }
        Some(if self.is_written_out(init) { Held::Written } else { Held::WorkedOut })
    }

    /// Whether the first value of a static, or what a class does at the start, sets this one:
    /// `static final int RED = next++;`
    pub fn given_at_start(&self, key: &(String, String)) -> bool {
        let given = self.given_at_start.get_or_init(|| {
            let mut given = HashSet::new();
            for init in self.p.statics.iter().filter_map(|s| s.init.as_ref()) {
                walk_expr(
                    init,
                    &mut |e| given.extend(sets(e).map(|(c, n)| (c.clone(), n.clone()))),
                    &mut |_| {},
                );
            }
            given
        });
        given.contains(key)
    }

    /// Whether values of the type never change after the start, and several threads could have them.
    fn lasts(&self, t: Ty, seen: &mut Vec<String>) -> bool {
        match self.f.shape(t) {
            Shape::Prim(_) | Shape::Str => true,
            Shape::Lib(name) => crate::kinds::is_atomic(name),
            Shape::Fn => self.f.is_pointer(t),
            Shape::Array | Shape::List | Shape::Deque | Shape::Set | Shape::Map => {
                !self.pooled_node(t)
                    && (!self.plan.changed.contains(&self.f.root(t.node))
                        || self.f.settled.contains(&self.f.root(t.node)))
                    && self.f.node(t).args.iter().all(|a| self.lasts(*a, seen))
            }
            Shape::Opt | Shape::Entry => self.f.node(t).args.iter().all(|a| self.lasts(*a, seen)),
            Shape::Class(c) => {
                if seen.contains(c) {
                    return true;
                }
                seen.push(c.clone());
                if self.is_exception(c) || self.pooled(c) {
                    return false;
                }
                let family = self.family(c).clone();
                family.form == Form::Constants
                    || !self.is_shared(c)
                        && !self.d.counted.contains(&family.name)
                        && family.classes.iter().all(|c| {
                            self.p.classes[c].fields.iter().filter(|f| !f.is_static).all(|f| {
                                let key = (c.clone(), f.name.clone());
                                !self.plan.written_fields.contains(&key)
                                    && self.lasts(self.f.fields[&key], seen)
                            })
                        })
            }
            _ => false,
        }
    }

    /// Whether the value can be written out: an object that is no more than what is written there.
    fn is_written_out(&self, e: &Expr) -> bool {
        if let ExprKind::Op(name, args) = &e.kind
            && name == "atomic.of"
        {
            return args.iter().all(|a| self.is_literal(a));
        }
        let ExprKind::New { ctor, args } = &e.kind else { return self.is_literal(e) };
        let Type::Class(class, _) = &e.ty else { return false };
        // A text of its own is made, not written out.
        let key = (class.clone(), ctor.clone());
        let params = self.p.methods.get(&key).map(|m| &m.params[..]).unwrap_or_default();
        let made = |p: &Param| self.f.dynamic(self.f.locals[&(key.clone(), p.name.clone())]);
        self.keeps_arguments(e, ctor)
            && !params.iter().any(made)
            && args.iter().all(|a| self.is_written_out(a))
    }
}

/// The text with the statics that are worked out late, by their names, asked as what they hold where a
/// method, an index or a loop does that by itself: `TABLE.len()` for `(*TABLE).len()`.
pub fn asked_directly(text: &str, late: &HashSet<String>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    let word = |t: &str| t.find(|c: char| !c.is_ascii_alphanumeric() && c != '_').unwrap_or(t.len());
    while let Some(i) = rest.find(['(', '&']) {
        let (before, at) = rest.split_at(i);
        out.push_str(before);
        let inside = past_marks(&at[1..]);
        let marks = &at[1..at.len() - inside.len()];
        let bare = if at.starts_with('&') { inside } else { inside.strip_prefix('*').unwrap_or("") };
        let (name, after) = bare.split_at(word(bare));
        let known = late.contains(name);
        let asks = |t: &str| t.strip_prefix(')').is_some_and(|t| past_marks(t).starts_with(['.', '[']));
        if known && at.starts_with('(') && asks(after) {
            out.push_str(marks);
            out.push_str(name);
            rest = &after[1..];
        } else if known && at.starts_with('&') && after.trim_start().starts_with('{') && walked(&out) {
            out.push_str(marks);
            out.push_str(name);
            out.push_str(".iter()");
            rest = after;
        } else {
            out.push_str(&at[..1]);
            rest = &at[1..];
        }
    }
    out + rest
}

/// The text without the marks that it begins with.
fn past_marks(mut text: &str) -> &str {
    while let Some((_, after)) = text.strip_prefix("/*").and_then(|t| t.split_once("*/")) {
        text = after;
    }
    text
}

/// Whether what comes after the text is what a loop walks.
fn walked(text: &str) -> bool {
    let mut before = text;
    while let Some(i) = before.strip_suffix("*/").and_then(|t| t.rfind("/*")) {
        before = &before[..i];
    }
    before.ends_with(" in ")
}

/// The static that the expression itself gives another value.
fn sets(e: &Expr) -> Option<(&String, &String)> {
    let (ExprKind::Assign { target, .. } | ExprKind::Update { target, .. }) = &e.kind else { return None };
    if let ExprKind::Static { class, name } = &target.kind { Some((class, name)) } else { None }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn late_statics_are_asked_as_what_they_hold() {
        let late: HashSet<String> = [String::from("TABLE")].into();
        let ask = |text: &str| asked_directly(text, &late);
        assert_eq!(ask("(*TABLE).len() + (*TABLE)[1]"), "TABLE.len() + TABLE[1]");
        assert_eq!(ask("(/*~2~*/*TABLE)/*~3~*/.iter()"), "/*~2~*/TABLE/*~3~*/.iter()");
        assert_eq!(ask("for x in /*~3~*/&TABLE {"), "for x in /*~3~*/TABLE.iter() {");
        assert_eq!(ask("sum(&TABLE) + (*OTHER).len()"), "sum(&TABLE) + (*OTHER).len()");
        assert_eq!(ask("match &TABLE {"), "match &TABLE {");
    }
}
