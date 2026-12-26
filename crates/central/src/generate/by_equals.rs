//! Maps and sets of objects that several places share, and whose class says itself which are equal.
//! In Rust such an object is a number in a pool, so its `Hash` and `Eq` know nothing of what is in it.
//! These containers are told each time: `signs.find(word.hash_code(world), |it| word.equals(*it, world))`
//! is the place of the key, and what is done to the map takes that place.

use super::expr::*;
use super::ops::{Inline, in_block, is_name};
use super::*;
use std::collections::BTreeSet;

/// The classes that the program names for the keys of each map and the elements of each set, by the
/// node of the container.
pub type Keys = HashMap<u32, BTreeSet<String>>;

fn keys(p: &Closed, f: &Facts) -> Keys {
    fn see(f: &Facts, t: Ty, ty: &Type, out: &mut Keys) {
        if let Type::Map(k, _) | Type::Set(k) = ty
            && matches!(f.shape(t), Shape::Map | Shape::Set)
        {
            let class = if let Type::Class(c, _) = &**k { c.clone() } else { String::new() };
            out.entry(f.root(t.node)).or_default().insert(class);
        }
        let parts = ty.parts();
        let args = &f.node(t).args;
        if parts.len() == args.len() {
            args.iter().zip(parts).for_each(|(t, ty)| see(f, *t, &ty, out));
        }
    }
    let mut out = Keys::default();
    let mut look = |e: &Expr| {
        if let Some(t) = f.exprs.get(e.id as usize).copied().flatten() {
            see(f, t, &e.ty, &mut out);
        }
    };
    for m in p.methods.values() {
        walk(m.body.as_deref().unwrap_or_default(), &mut look, &mut |_| {});
    }
    p.statics.iter().filter_map(|s| s.init.as_ref()).for_each(|e| walk_expr(e, &mut look, &mut |_| {}));
    out
}

/// Where a key is in a container.
struct Key {
    /// What comes before.
    lets: String,
    /// The key as the container gets it.
    key: String,
    /// The call that finds it.
    find: String,
    /// The name of a key that may be missing, where the container has none that is.
    maybe: Option<String>,
}

/// What is done with a key, or with its place, if there is one.
fn if_there(maybe: &Option<String>, how: &str, code: String) -> String {
    match maybe {
        Some(name) => format!("{name}.{how}(|{name}| {code})"),
        None => code,
    }
}

impl Gen<'_> {
    /// The class to ask, for a map or a set that goes by what its keys say is equal.
    pub fn by_equals(&self, t: Ty) -> Option<String> {
        let node = self.f.node(t);
        if !matches!(node.shape, Shape::Map | Shape::Set) {
            return None;
        }
        let key = node.args[0];
        let Shape::Class(c) = self.f.shape(key) else { return None };
        // Some containers go by an order, others by which object it is.
        let other = [Made::Tree, Made::Identity].iter().any(|made| node.made.contains(made));
        if other || !self.told_equal(c) {
            return None;
        }
        let keys = self.known.keys.get_or_init(|| keys(self.p, self.f));
        let said = keys.get(&self.f.root(t.node))?;
        let known = |k: &&String| self.plan.family_of.get(*k) == self.plan.family_of.get(c);
        if said.iter().all(|k| known(&k)) {
            if !said.iter().any(|k| self.asks_contents(k)) {
                return None;
            }
            if let [one] = &said.iter().collect::<Vec<_>>()[..] {
                return Some((*one).clone());
            }
        }
        Some(c.clone())
    }

    /// The name of the container that goes by what its elements say.
    pub fn equal_container(&mut self, map: bool) -> &'static str {
        let name = if map { "EqualMap" } else { "EqualSet" };
        self.helpers.insert(name);
        name
    }

    /// Lines that have to come before: in front of the statement, or in the block of the expression.
    fn before(&mut self, top: bool, lets: String) -> String {
        if top {
            self.pre.push_str(&lets);
            return String::new();
        }
        lets
    }

    /// Where the key is in the container. `goes_in`: it can become one of its keys.
    fn place_of_key(&mut self, class: &str, base: &str, key: &Expr, of: Ty, goes_in: bool) -> Key {
        self.need_both(class);
        let keys = self.f.arg(of, 0);
        let copy = self.is_copy(keys);
        let v = match goes_in && !copy {
            true => {
                let own = self.own(key, keys);
                Val { null: self.f.null(keys), ..self.own_val(own, BLOCK, keys) }
            }
            false => self.val(key, false),
        };
        // Whether one of the keys that are there can be the missing one.
        let null = self.f.null(keys);
        if matches!(key.kind, ExprKind::Null) {
            let find = format!("{base}.find(0, |it| it.is_none())");
            return Key { lets: String::new(), key: "None".into(), find, maybe: None };
        }
        let (mut lets, mut it) = (String::new(), tight(&v.code, v.prec, ATOM));
        // One that is not there is lent as what is not there.
        let lends = v.null && !copy && !goes_in && v.mode != Mode::Ref;
        if !is_name(&it) || lends {
            let base = match &key.kind {
                ExprKind::Field { name, .. } => snake(name),
                _ => snake(&self.p.classes[class].short),
            };
            it = self.free_name(&base);
            self.names_used.insert(it.clone());
            let code = if copy || v.mode == Mode::Own { v.code.clone() } else { self.adapt_ref(&v, v.null) };
            lets = format!("let {it} = {code};\n");
        }
        let find = self.finds(class, base, &it, keys, v.null);
        let key = if null && !v.null { format!("Some({it})") } else { it.clone() };
        Key { lets, key, find, maybe: (v.null && !null).then_some(it) }
    }

    /// The call that finds the key of this name in the container, where `missing` says whether the
    /// name can stand for none.
    fn finds(&mut self, class: &str, base: &str, it: &str, keys: Ty, missing: bool) -> String {
        let (copy, null) = (self.is_copy(keys), self.f.null(keys));
        let mut code = self.asks_code(class, it);
        let same = if null {
            let same = self.asks_equals(class, it, "it", false);
            if missing && copy {
                code = format!("{it}.map_or(0, |{it}| {code})");
                format!("match ({it}, *it) {{ (Some({it}), Some(it)) => {same}, ({it}, it) => {it} == it }}")
            } else if missing {
                code = format!("{it}.as_ref().map_or(0, |{it}| {code})");
                format!(
                    "match (&{it}, it) {{ (Some({it}), Some(it)) => {same}, ({it}, it) => {it}.is_none() && it.is_none() }}"
                )
            } else {
                format!("it{}.is_some_and(|it| {same})", if copy { "" } else { ".as_ref()" })
            }
        } else {
            self.asks_equals(class, it, if copy { "*it" } else { "it" }, false)
        };
        format!("{base}.find({code}, |it| {same})")
    }

    /// Lines that add all that comes from `items`: elements, or pairs of a key and a value.
    fn adds(&mut self, class: &str, base: &str, of: Ty, items: &str) -> String {
        let keys = self.f.arg(of, 0);
        let map = *self.f.shape(of) == Shape::Map;
        // Names of the loop alone, which others can have after it.
        let key = self.free_name(&snake(&self.p.classes[class].short));
        let place = self.free_name("place");
        let find = self.finds(class, base, &key, keys, self.f.null(keys));
        let (each, given) = match map {
            true => (format!("({key}, value)"), format!("{key}, value")),
            false => (key.clone(), key),
        };
        format!("for {each} in {items} {{\nlet {place} = {find};\n{base}.insert({place}, {given});\n}}\n")
    }

    /// A new container with all that comes from `items`.
    pub fn all_by_equals(&mut self, class: &str, ty: Ty, items: &str) -> Val {
        let name = self.equal_container(*self.f.shape(ty) == Shape::Map);
        let all = self.free_name("all");
        let adds = self.adds(class, &all, ty, items);
        self.own_val(format!("{{\nlet mut {all} = {name}::new();\n{adds}{all}\n}}"), BLOCK, ty)
    }

    /// What is given as a whole: the elements of a list or a set, or the pairs of a map.
    fn all_of(&mut self, given: &[Expr], ty: Ty) -> String {
        let elem = self.f.arg(ty, 0);
        let map = *self.f.shape(ty) == Shape::Map;
        let mut parts = given;
        if let [Expr { kind: ExprKind::Items(items), .. }] = given {
            parts = items;
        } else if let [one] = given {
            if map {
                let m = self.container(one, false);
                let (k, v) = (self.cloned("k", self.f.arg(m.ty, 0)), self.cloned("v", self.f.arg(m.ty, 1)));
                return format!("{}.iter().map(|(k, v)| ({k}, {v}))", tight(&m.code, m.prec, ATOM));
            }
            if let Some(items) = super::ops::listed(one) {
                let items: Vec<String> = items.iter().map(|i| self.own(i, elem)).collect();
                return format!("[{}]", items.join(", "));
            }
            let from = self.stream_of(one);
            return self.owned_items(from, elem);
        }
        let items: Vec<String> = if map {
            let value = self.f.arg(ty, 1);
            parts
                .chunks(2)
                .map(|p| format!("({}, {})", self.own(&p[0], elem), self.own(&p[1], value)))
                .collect()
        } else {
            parts.iter().map(|i| self.own(i, elem)).collect()
        };
        format!("[{}]", items.join(", "))
    }

    /// Makes such a container of what another one has, or adds all of that to it.
    fn many_by_equals(&mut self, e: &Expr, name: &str, args: &[Expr], top: bool) -> Option<Val> {
        let ty = self.f.of(e);
        if matches!(name, "set.of" | "map.of") || name.contains(".copy_") || name.ends_with(".frozen_copy") {
            let class = self.by_equals(ty)?;
            if args.is_empty() || matches!(args, [Expr { kind: ExprKind::Items(i), .. }] if i.is_empty()) {
                let name = self.equal_container(name.starts_with("map"));
                return Some(self.made(format!("{name}::new()"), ty));
            }
            let items = self.all_of(args, ty);
            return Some(self.all_by_equals(&class, ty, &items));
        }
        let of = self.f.of(&args[0]);
        let class = self.by_equals(of)?;
        self.need_both(&class);
        if name == "map.merge" {
            return Some(self.merged(&class, e, args, top));
        }
        let mut items = self.all_of(&args[1..], of);
        let m = self.container(&args[0], true);
        let base = tight(&m.code, m.prec, ATOM);
        let mut lets = String::new();
        if conflicts(&base, &items) {
            let more = self.free_name("more");
            self.names_used.insert(more.clone());
            lets = format!("let {more}: Vec<_> = {items}.collect();\n");
            items = more;
        }
        let adds = self.adds(&class, &base, of, &items);
        Some(self.own_val(format!("{{\n{lets}{adds}}}"), BLOCK, ty))
    }

    /// `map.merge(key, value, join)`: the value goes in, or what `join` makes of it and the old one.
    fn merged(&mut self, class: &str, e: &Expr, args: &[Expr], top: bool) -> Val {
        let (of, ty) = (self.f.of(&args[0]), self.f.of(e));
        let vt = self.f.arg(of, 1);
        let copy = self.is_copy(vt);
        let given = self.own(&args[2], vt);
        let m = self.container(&args[0], true);
        let base = tight(&m.code, m.prec, ATOM);
        let Key { mut lets, key, find, .. } = self.place_of_key(class, &base, &args[1], of, true);
        let place = self.found_at(&mut lets, &find);
        if super::ops::adds(&args[3]) && matches!(self.f.shape(vt), Shape::Prim(Type::I32 | Type::I64)) {
            let code = format!("*{base}.or_insert_with({place}, {key}, || 0) += {given}");
            if e.ty == Type::Void || top {
                let lets = self.before(top, lets);
                return in_block(&lets, self.own_val(code, 30, ty));
            }
        }
        let (p, made) = self.inline(&args[3], &[(vt, Mode::Ref), (vt, Mode::Ref)], false, Inline::Own);
        if made.null && !self.f.null(vt) {
            let code = self.error("merging values, which can take the key out again");
            return self.own_val(code, ATOM, ty);
        }
        let mut names = p.split(", ").map(|n| n.trim_start_matches('&').to_string());
        let (old, new) = (names.next().unwrap_or("_".into()), names.next().unwrap_or("_".into()));
        let new = if new == "_" { "new".to_string() } else { new };
        let (had, lent) = if copy {
            (format!("Some(&{old})"), String::new())
        } else {
            (format!("Some({old})"), format!("let {new} = &{new};\n"))
        };
        lets.push_str(&format!("let {new} = {given};\n"));
        lets.push_str(&format!(
            "let {new} = match {base}.get({place}) {{\n{had} => {{\n{lent}{}\n}}\nNone => {new},\n}};\n",
            made.code
        ));
        let last = if e.ty == Type::Void || top {
            format!("{base}.insert({place}, {key}, {new})")
        } else {
            format!(
                "{{\n{base}.insert({place}, {key}, {new}{});\n{new}\n}}",
                if copy { "" } else { ".clone()" }
            )
        };
        let v = self.own_val(last, ATOM, ty);
        let lets = self.before(top, lets);
        in_block(&lets, v)
    }

    /// All objects of the class can be asked for both.
    fn need_both(&mut self, class: &str) {
        let asks = |method: &str| self.p.made(class).all(|c| self.p.implementation(c, method).is_some());
        if !asks("equals/1") || !asks("hashCode/0") {
            self.error(format!(
                "looking for objects of {class}, which several places share, where not all say what is equal"
            ));
        }
    }

    /// `it.hash_code(world)`, for a place in a pool.
    pub fn asks_code(&mut self, class: &str, it: &str) -> String {
        let (_, owner) = self.p.targets(class, "hashCode/0").into_iter().next().unwrap_or_default();
        let level = self.world_of(&(owner, "hashCode/0".to_string()));
        format!("{it}.{}", self.text_call(class, "hashCode/0", level))
    }

    /// An operation that looks a key up in such a container, or makes one.
    pub fn op_by_equals(
        &mut self,
        e: &Expr,
        name: &str,
        args: &[Expr],
        write: bool,
        top: bool,
    ) -> Option<Val> {
        if matches!(name, "map.new_hash" | "map.new_linked" | "set.new_hash" | "set.new_linked") {
            let ty = self.f.of(e);
            self.by_equals(ty)?;
            let name = self.equal_container(name.starts_with("map"));
            return Some(self.made(format!("{name}::new()"), ty));
        }
        let many = matches!(name, "map.merge" | "add_all" | "map.put_all" | "set.of" | "map.of")
            || name.contains(".copy_")
            || name.ends_with(".frozen_copy");
        if many {
            return self.many_by_equals(e, name, args, top);
        }
        let looks = matches!(
            name,
            "has"
                | "map.has"
                | "map.get"
                | "map.get_or"
                | "map.put"
                | "map.put_if_absent"
                | "map.remove"
                | "map.compute_if_absent"
                | "set.add"
                | "set.remove"
        );
        if !looks {
            return None;
        }
        let of = self.f.of(&args[0]);
        let class = self.by_equals(of)?;
        let ty = self.f.of(e);
        if let Some(v) = self.finds_nothing(name, args, ty) {
            return Some(v);
        }
        let map = *self.f.shape(of) == Shape::Map;
        let value = |g: &Self| g.f.arg(of, 1);
        let changes = !matches!(name, "has" | "map.has" | "map.get" | "map.get_or");
        let own = matches!(name, "map.put" | "map.put_if_absent").then(|| self.own(&args[2], value(self)));
        let m = self.container(&args[0], changes || write && map);
        let base = tight(&m.code, m.prec, ATOM);
        let goes_in = matches!(name, "map.put" | "map.put_if_absent" | "map.compute_if_absent" | "set.add");
        let Key { mut lets, key, find, maybe } = self.place_of_key(&class, &base, &args[1], of, goes_in);
        let own = own.map(|own| {
            if crate::infer::pure(&args[2]) {
                return own;
            }
            // The value is worked out before the map is asked.
            let name = self.free_name("value");
            self.names_used.insert(name.clone());
            lets.push_str(&format!("let {name} = {own};\n"));
            name
        });
        let none = |code: String, ty: Ty, g: &Self| Val { null: true, ..g.own_val(code, ATOM, ty) };
        let v = match name {
            "has" | "map.has" => {
                let there = format!("{find}.is_ok()");
                self.own_val(if_there(&maybe, "is_some_and", there), ATOM, ty)
            }
            "map.get" | "map.get_or" if !write || self.is_copy(value(self)) || name == "map.get_or" => {
                let found = if_there(&maybe, "and_then", format!("{base}.get({find})"));
                let found = self.lent(found, value(self), false);
                match name {
                    "map.get" if found.null && !self.f.null(ty) => self.solid(found, false),
                    "map.get" => found,
                    _ => {
                        let v = self.or_else(found, &args[2], ty, write, top);
                        let lets = self.before(top, lets);
                        return Some(in_block(&lets, v));
                    }
                }
            }
            "map.get" => {
                let place = self.found_at(&mut lets, &if_there(&maybe, "map", find));
                let maybe = maybe.map(|_| place.clone());
                let found = if_there(&maybe, "and_then", format!("{base}.get_mut({place})"));
                let v = self.lent(found, value(self), true);
                if v.null && !self.f.null(ty) { self.solid(v, true) } else { v }
            }
            "map.put" | "map.put_if_absent" => {
                let own = own.unwrap_or_default();
                return Some(self.put_by_equals(own, (lets, key, find), &base, of, name, top));
            }
            "map.compute_if_absent" => {
                let (kt, vt) = (self.f.arg(of, 0), value(self));
                let (p, made) = self.inline(&args[2], &[(kt, Mode::Ref)], false, Inline::Own);
                let place = self.found_at(&mut lets, &find);
                if p != "_" && p != key {
                    lets.push_str(&match p.strip_prefix('&') {
                        Some(name) => format!("let {name} = {key};\n"),
                        None => format!("let {p} = &{key};\n"),
                    });
                }
                let of_key = p != "_" && !self.is_copy(kt) && mentions(&made.code, &p);
                let first = if of_key || mentions(&made.code, "world") || made.code.contains('?') {
                    // What makes the value needs what the map is in, or the key.
                    lets.push_str(&format!(
                        "if {place}.is_err() {{\nlet made = {};\n{base}.insert({place}, {key}, made);\n}}\n",
                        made.code
                    ));
                    format!("{base}.get_mut({place}.or(Ok({base}.len() - 1))).unwrap()")
                } else {
                    let make = match made.code.strip_suffix("()") {
                        Some(new) if is_name(&new.replace("::", "_")) => new.to_string(),
                        _ => format!("|| {}", made.code),
                    };
                    format!("{base}.or_insert_with({place}, {key}, {make})")
                };
                if self.is_copy(vt) {
                    Val { null: self.f.null(vt), ..self.own_val(format!("*{first}"), UNARY, vt) }
                } else {
                    Val {
                        code: first,
                        prec: ATOM,
                        mode: Mode::Mut,
                        ty: vt,
                        null: self.f.null(vt),
                        boxed: false,
                    }
                }
            }
            "set.add" => {
                let place = self.found_at(&mut lets, &find);
                self.own_val(format!("{base}.insert({place}, {key})"), ATOM, ty)
            }
            _ => {
                let place = self.found_at(&mut lets, &if_there(&maybe, "map", find));
                let maybe = maybe.map(|_| place.clone());
                let remove = self.removal(of);
                let how = if map { "and_then" } else { "is_some_and" };
                let code = if_there(&maybe, how, format!("{base}.{remove}({place})"));
                if map {
                    let flat = if self.f.null(value(self)) { ".flatten()" } else { "" };
                    none(format!("{code}{flat}"), value(self), self)
                } else {
                    self.own_val(code, ATOM, ty)
                }
            }
        };
        let lets = self.before(top, lets);
        Some(in_block(&lets, v))
    }

    /// The place, found before the container is lent to be changed.
    fn found_at(&mut self, lets: &mut String, find: &str) -> String {
        let place = self.free_name("place");
        self.names_used.insert(place.clone());
        lets.push_str(&format!("let {place} = {find};\n"));
        place
    }

    /// `map.insert(place, key, value)`, which gives what was there.
    fn put_by_equals(
        &mut self,
        value: String,
        (mut lets, key, find): (String, String, String),
        base: &str,
        of: Ty,
        name: &str,
        top: bool,
    ) -> Val {
        let vt = self.f.arg(of, 1);
        let place = self.found_at(&mut lets, &find);
        let flat = if self.f.null(vt) { ".flatten()" } else { "" };
        let code = if name == "map.put_if_absent" {
            let old = self.cloned("old", vt);
            lets.push_str(&format!(
                "let old = {base}.get({place}).map(|old| {old});\nif old.is_none() {{\n\
                 {base}.insert({place}, {key}, {value});\n}}\n"
            ));
            format!("old{flat}")
        } else {
            format!("{base}.insert({place}, {key}, {value}){flat}")
        };
        let v = Val { null: true, ..self.own_val(code, ATOM, vt) };
        let lets = self.before(top, lets);
        in_block(&lets, v)
    }
}
