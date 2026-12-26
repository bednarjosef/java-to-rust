//! Types and functions, and the program they make up.

use super::body::{Ret, Tail};
use super::expr::*;
use super::unchanged::Held;
use super::*;
use crate::construct::{self, Part};
use crate::made;

/// Where a function is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Section {
    /// In the `impl` of a family's type.
    Type(usize),
    Error,
    Free,
}

/// A parameter as its function declares it.
pub struct Parameter {
    name: String,
    word: &'static str,
    ty: String,
}

impl Parameter {
    /// Says in its type how long its loans last.
    pub fn last(&mut self, named: &dyn Fn(&str) -> String) {
        self.ty = named(&self.ty);
    }

    /// A name that `body` does not use starts with `_`.
    pub fn shown(&self, body: &str) -> String {
        if self.name.starts_with('(') {
            format!("{}: {}", self.name, self.ty)
        } else if mentions(body, &self.name) {
            format!("{}{}: {}", self.word, self.name, self.ty)
        } else {
            format!("_{}: {}", self.name, self.ty)
        }
    }
}

/// `fn around((r, c): (i64, i64))` for a function that begins with `let (r, c) = cell;` and asks for
/// nothing else of its parameter.
fn taken_apart(params: &mut [Parameter], body: &mut String) {
    while let Some((first, rest)) = body.split_once('\n')
        && let Some((pattern, of)) = first.strip_prefix("let (").and_then(|l| l.split_once(") = "))
        && let Some(of) = of.strip_suffix(';')
        && let Some(p) = params.iter_mut().find(|p| p.name == of && p.ty.starts_with('('))
        && !mentions(rest, of)
    {
        p.name = format!("({pattern})");
        *body = rest.to_string();
    }
}

/// How many statements a method can have and still be written where its call is dispatched.
const SHORT: usize = 14;

/// Values that only wait in a local for the field that they go into are worked out there: the last
/// ones in `code`, if nothing else in the struct could tell. `inner`: the fields of its kind.
fn into_fields(code: &mut String, entries: &mut [(String, String)], inner: &[(String, String)]) {
    let calm = |v: &str| {
        let v = v.strip_suffix(".to_string()").or(v.strip_suffix("::new()")).unwrap_or(v);
        v.chars().all(|c| c.is_alphanumeric() || "_.:".contains(c))
    };
    let mut moved: Vec<usize> = Vec::new();
    loop {
        let text = code.trim_end();
        let start = text.rfind('\n').map_or(0, |i| i + 1);
        let line = &text[start..];
        let Some((name, value)) = line
            .strip_prefix("let ")
            .and_then(|l| l.strip_suffix(';')?.split_once(" = "))
            .map(|(name, value)| (name.split(':').next().unwrap_or(name), value))
        else {
            return;
        };
        let whole = value.len() < 90 && !value.contains(';');
        let named: Vec<usize> = (0..entries.len()).filter(|&i| mentions(&entries[i].1, name)).collect();
        let [at] = named[..] else { return };
        if inner.iter().any(|(_, v)| mentions(v, name) || !calm(bare(v))) {
            return;
        }
        let others = (0..entries.len()).filter(|i| *i != at && !moved.contains(i));
        if !whole
            || moved.last().is_some_and(|last| at > *last)
            || bare(&entries[at].1) != name
            || !others.into_iter().all(|i| calm(bare(&entries[i].1)))
        {
            return;
        }
        entries[at].1 = value.to_string();
        moved.push(at);
        code.truncate(start);
    }
}
/// How many lines a class's part of a dispatch can have without a mark of its own.
const SHORT_ARM: usize = 4;

/// More kinds than a pattern lists where what they have in common is asked for by its name.
const MANY_KINDS: usize = 5;

/// How many statements the short arms of a function have at most together.
const MUCH: usize = 40;

/// A field of what the program shares: its name, its type and its first value.
type Shared = (String, String, String);

/// What runs once the world is there: the field that it gives a value, with that, if it is no more.
pub(super) struct Later {
    of: Option<(String, String)>,
    code: String,
    /// Nothing that runs before can change what the value comes to.
    still: bool,
}

/// Works out before the world is made what only takes other values that it starts with: gives the
/// code for that, the fields, and the code that is left for later.
fn before_the_world(mut fields: Vec<Shared>, after: Vec<Later>, main: &str) -> (String, Vec<Shared>, String) {
    let calls = |name: &str| {
        let call = format!("{name}(");
        after.iter().any(|l| l.code.contains(&call)) || main.contains(&call)
    };
    let local = |field: &str| field.replace('.', "_");
    let mut first: Vec<Shared> = Vec::new();
    let mut left = String::new();
    // What gets its value later, and whether code has run that could change any.
    let mut late: Vec<&str> = Vec::new();
    let mut open = true;
    // What the code that is left for later reads.
    let mut wanted: Vec<&str> = Vec::new();
    for later in &after {
        let Some((name, code)) = &later.of else {
            open = false;
            left.push_str(&later.code);
            continue;
        };
        let mut parts = code.split("world.");
        let mut own = parts.next().unwrap_or_default().to_string();
        let mut read: Vec<&str> = Vec::new();
        for part in parts {
            let word =
                |text: &str| text.find(|c: char| !c.is_alphanumeric() && c != '_').unwrap_or(text.len());
            let mut end = word(part);
            // A field of a part: `clock.minute`.
            let whole = |end: usize| fields.iter().any(|(f, ..)| *f == part[..end]);
            if !whole(end) && part[end..].starts_with('.') {
                end += 1 + word(&part[end + 1..]);
            }
            read.push(&part[..end]);
            own.push_str(&local(&part[..end]));
            own.push_str(&part[end..]);
        }
        let known = |n: &&str| fields.iter().any(|(f, ..)| f == n) && !late.contains(n) && !calls(n);
        let whole = (open || later.still)
            && !mentions(&own, "world")
            && !wanted.contains(&name.as_str())
            && read.iter().chain([&name.as_str()]).all(known);
        if !whole {
            // What it calls can change any of them.
            open &= !mentions(&own, "world") && read.iter().all(|n| fields.iter().any(|(f, ..)| f == n));
            wanted.extend(&read);
            late.push(name);
            left.push_str(&later.code);
            continue;
        }
        for (field, ty, value) in fields.iter_mut().filter(|(f, ..)| f == name || read.contains(&f.as_str()))
        {
            let new = if field == name { &own } else { &*value };
            let named = local(field);
            if *new != named {
                first.push((named.clone(), ty.clone(), new.clone()));
            }
            *value = named;
        }
    }
    // A number that a method is called on has to say of what type it is.
    let asked = |name: &str| {
        let method = format!("{name}.");
        first.iter().any(|(_, _, code)| {
            code.match_indices(&method).any(|(i, m)| {
                !code[..i].ends_with(|c: char| c.is_alphanumeric() || c == '_' || c == '.')
                    && code[i + m.len()..].starts_with(char::is_alphabetic)
            })
        })
    };
    // One that another one counts up on its way.
    let whole: String = first.iter().map(|(.., code)| format!("{code};\n")).collect();
    let lets = first.iter().map(|(name, ty, code)| {
        let number = code.trim_start_matches('-').chars().all(|c| c.is_ascii_digit() || c == '_' || c == '.');
        let ty = if number && asked(name) { format!(": {ty}") } else { String::new() };
        let changes = is_set(&whole, name) || whole.contains(&format!("&mut {name}"));
        format!("let {}{name}{ty} = {code};\n", if changes { "mut " } else { "" })
    });
    (lets.collect(), fields, left)
}

/// Whether the code gives the variable another value: `next += 1`.
fn is_set(code: &str, name: &str) -> bool {
    code.match_indices(name).any(|(at, _)| {
        let after = code[at + name.len()..].trim_start();
        let after = after.trim_start_matches(['+', '-', '*', '/', '%', '&', '|', '^', '<', '>']);
        let before = &code[..at];
        let whole = !before.ends_with(|c: char| c.is_alphanumeric() || c == '_' || c == '.');
        whole && !before.ends_with("let ") && after.starts_with("= ")
    })
}

impl Gen<'_> {
    pub fn put(&mut self, section: Section, key: &MethodKey, text: String) {
        let class = self.p.moved.get(key).or_else(|| self.p.classes.get(&key.0)).map_or(0, |c| c.order());
        let line = self.p.methods.get(key).map_or(u32::MAX, |m| m.line);
        let text = if self.p.methods.contains_key(key) {
            let name = text.split_once("fn ").map_or("", |(_, t)| t.split(['(', '<']).next().unwrap_or(""));
            let name = match section {
                Section::Type(i) => format!("{}::{name}", self.names[&i]),
                Section::Error => format!("Error::{name}"),
                _ => name.to_string(),
            };
            self.functions.insert(key.clone(), name);
            self.here(vec![key.clone()], text)
        } else {
            text
        };
        self.written.insert((section, class, line, key.clone()), text);
    }

    /// Names the objects of pools that the functions reach often.
    pub fn name_objects(&mut self) {
        let types: HashMap<String, String> =
            self.pools.iter().map(|(ty, pool)| (pool.clone(), ty.clone())).collect();
        if types.is_empty() {
            return;
        }
        let mut changing = super::bindings::Changing::default();
        self.written.values().for_each(|t| changing.add(t));
        for (key, text) in std::mem::take(&mut self.written) {
            let reload = Repair::Reload(key.3.clone());
            let text = if self.d.has(&reload) || text.matches("world.").count() < 3 {
                text
            } else {
                let mark = self.mark(reload);
                super::bindings::named(&text, &changing, &types, mark)
            };
            self.written.insert(key, text);
        }
    }

    /// The text, marked as what became of the methods.
    fn here(&mut self, methods: Vec<MethodKey>, text: String) -> String {
        let mark = self.mark(Repair::Here(methods));
        let text = self.with_kinds(text);
        format!("{mark}\n{text}{mark}\n")
    }

    pub fn section(&self, section: Section) -> String {
        let texts: Vec<&str> =
            self.written.iter().filter(|(k, _)| k.0 == section).map(|(_, t)| t.as_str()).collect();
        texts.join("\n")
    }

    pub fn write(&mut self, w: Wanted) {
        match w {
            Wanted::Method(key) => self.write_method(&key),
            Wanted::Dispatch(family, method) => self.write_dispatch(&family, &method),
            Wanted::Accessor(class, name) => self.write_accessor(&class, &name),
            Wanted::MutAccessor(class, name) => self.write_mut_accessor(&class, &name),
            Wanted::Part(class, write) => self.write_part(&class, write),
            Wanted::Display(i) => {
                let text = self.of_objects(i, "toString/0", Ret::Display, "", "");
                self.shown_unchanged(i);
                let mut text = super::shown::straight(&text).unwrap_or(text);
                let mut to = "f";
                let fields = self.plan.families[i].classes.iter().flat_map(|c| &self.p.classes[c].fields);
                if fields.map(|f| snake(&f.name)).any(|f| f == "f") {
                    // A field has the name that this usually has.
                    to = "out";
                    for call in ["write!(f, ", "f.write_str(", "f.write_char("] {
                        text = text.replace(call, &call.replacen("f.", "out.", 1).replace("(f,", "(out,"));
                    }
                }
                self.put_impl(i, "display", format!("impl fmt::Display for {} {{\nfn fmt(&self, {to}: &mut fmt::Formatter) -> fmt::Result {{\n{text}\n}}\n}}\n", self.names[&i]));
            }
            Wanted::Order(i) => {
                let name = self.names[&i].clone();
                let text = self.of_objects(i, "compareTo/1", Ret::Ordering, "other", "*");
                self.put_impl(i, "order", format!("impl Ord for {name} {{\nfn cmp(&self, other: &{name}) -> Ordering {{\n{text}\n}}\n}}\n\nimpl PartialOrd for {name} {{\nfn partial_cmp(&self, other: &{name}) -> Option<Ordering> {{\nSome(self.cmp(other))\n}}\n}}\n"));
            }
            Wanted::Equal(i) => {
                let name = self.names[&i].clone();
                let class = self.plan.families[i].name.clone();
                let (owners, _) = self.implementations(i, "equals/1");
                let or_nothing = owners.iter().find(|(owner, _)| {
                    let key = (owner.clone(), "equals/1".to_string());
                    let param = self.p.methods[&key].params[0].name.clone();
                    self.f.null(self.f.locals[&(key, param)])
                });
                let text = if let Some((owner, _)) = or_nothing.filter(|_| !self.pooled(&class)) {
                    // The method can be asked about nothing, too.
                    self.start(&(owner.clone(), "equals/1".to_string()));
                    self.asks_equals(&class, "self", "other", false)
                } else {
                    let ret = self.returned(i, "equals/1");
                    self.of_objects(i, "equals/1", ret, "other", "*")
                };
                self.put_impl(i, "equal", format!("impl PartialEq for {name} {{\nfn eq(&self, other: &{name}) -> bool {{\n{text}\n}}\n}}\n\nimpl Eq for {name} {{}}\n"));
            }
            Wanted::Hash(i) => {
                let name = self.names[&i].clone();
                if let Some(text) = self.hash_of_compared(i) {
                    self.put_impl(i, "hash", format!("impl Hash for {name} {{\nfn hash<H: Hasher>(&self, state: &mut H) {{\n{text}}}\n}}\n"));
                    return;
                }
                self.want(Wanted::HashCode(i));
                self.put_impl(i, "hash", format!("impl Hash for {name} {{\nfn hash<H: Hasher>(&self, state: &mut H) {{\nstate.write_i32(self.hash_code());\n}}\n}}\n"));
            }
            Wanted::HashCode(i) => {
                self.helpers.insert("HashCode");
                let owner =
                    self.plan.families[i].members.iter().find_map(|m| self.p.implementation(m, "hashCode/0"));
                let pooled = self.plan.families[i].storage == Storage::Pooled;
                let name = self.names[&i].clone();
                let name = if pooled { self.id_name(&name) } else { name };
                let text = if owner.is_some() {
                    let ret = self.returned(i, "hashCode/0");
                    self.of_objects(i, "hashCode/0", ret, "", "")
                } else if pooled {
                    // An object that is only equal to itself.
                    "self.0 as i32".into()
                } else {
                    self.hash_of_fields(i)
                };
                self.put_impl(
                    i,
                    "hash code",
                    format!("impl HashCode for {name} {{\nfn hash_code(&self) -> i32 {{\n{text}\n}}\n}}\n"),
                );
            }
            Wanted::ClassName(i, full) => {
                let family = self.plan.families[i].clone();
                if self.is_exception(&family.name) {
                    // Written with the kinds of failures, once all of them are known.
                    self.tell();
                    self.error_names.insert(full);
                    return;
                }
                let mut arms = String::new();
                for m in &family.members {
                    let class = &self.p.classes[m];
                    let name = super::text::literal(&if full {
                        crate::simplify::binary(class.source.as_ref().unwrap_or(&class.name))
                    } else {
                        crate::simplify::simple(class.source.as_ref().unwrap_or(&class.name)).to_string()
                    });
                    let pattern = self.pattern_of(std::slice::from_ref(m));
                    arms.push_str(&format!("{pattern} => {name},\n"));
                }
                let subject = if family.form == Form::Flat { "self.kind" } else { "self" };
                let name = if full { "class_name" } else { "short_name" };
                let text = format!("fn {name}(&self) -> &'static str {{\nmatch {subject} {{\n{arms}}}\n}}\n");
                self.put(Section::Type(i), &(family.name.clone(), format!("~{name}")), text);
            }
        }
    }

    fn returned(&self, i: usize, method: &str) -> Ret {
        let owner = self.plan.families[i].members.iter().find_map(|m| self.p.implementation(m, method));
        owner.map_or(Ret::Nothing, |o| Ret::Value(self.f.returns[&(o, method.to_string())]))
    }

    pub fn put_impl(&mut self, i: usize, what: &'static str, mut text: String) {
        let method = match what {
            "display" => "toString/0",
            "order" => "compareTo/1",
            "equal" => "equals/1",
            "hash code" => "hashCode/0",
            _ => "",
        };
        let members = &self.plan.families[i].members;
        let owners: BTreeSet<String> =
            members.iter().filter_map(|m| self.p.implementation(m, method)).collect();
        let methods: Vec<MethodKey> = owners.into_iter().map(|o| (o, method.to_string())).collect();
        if !methods.is_empty() {
            let word = text.split_once("fn ").and_then(|(_, t)| t.split(['(', '<']).next()).unwrap_or("");
            let name = format!("{}::{word}", self.names[&i]);
            for k in &methods {
                self.functions.insert(k.clone(), name.clone());
            }
            text = self.here(methods, text);
        }
        self.impls.insert((i, what), text);
    }

    /// The hash of a record: of its parts, as Java's records have it.
    fn hash_of_fields(&mut self, i: usize) -> String {
        let family = self.plan.families[i].clone();
        if family.form == Form::Constants {
            return "*self as i32".into();
        }
        let mut arms = Vec::new();
        for m in &family.members {
            let fields: Vec<String> = self.p.classes[m].fields.iter().map(|f| f.name.clone()).collect();
            let mut code = "0".to_string();
            let mut names = Vec::new();
            for f in &fields {
                let ty = self.f.fields[&(m.clone(), f.clone())];
                self.need_code(ty);
                let rust = snake(f);
                let base = if family.form == Form::Struct { format!("self.{rust}") } else { rust.clone() };
                names.push(rust);
                let one = format!("{base}.hash_code()");
                code =
                    if code == "0" { one } else { format!("({code}).wrapping_mul(31).wrapping_add({one})") };
            }
            let head = format!("{}::{}", self.names[&i], self.variant(m));
            arms.push((self.braced(m, &head, &names), code));
        }
        if let ([(_, code)], Form::Struct) = (&arms[..], family.form) {
            return code.replacen('(', "", usize::from(code.starts_with('('))).replacen(
                ')',
                "",
                usize::from(code.starts_with('(')),
            );
        }
        let arms: String = arms.into_iter().map(|(p, c)| format!("{p} => {c},\n")).collect();
        format!("match self {{\n{arms}}}")
    }

    // ---- functions

    /// Starts a function: nothing of the last one is left.
    fn start(&mut self, key: &MethodKey) {
        crate::left::at(key);
        self.method = key.clone();
        self.group = self.group_of(key);
        self.begun.insert(key.clone());
        self.locals.clear();
        self.narrow.clear();
        self.aliases.clear();
        self.built.clear();
        self.names_used.clear();
        self.homes.clear();
        self.around.clear();
        self.yields.clear();
        self.chars.clear();
        self.cursors.clear();
        self.emptied.clear();
        self.vacated.clear();
        self.given_up = None;
        self.pre.clear();
        self.top = false;
        self.pair = false;
        self.parts.clear();
        self.function = None;
        self.this_changed = false;
        self.this = This::None;
        self.this_class = key.0.clone();
        self.line = 0;
        self.count_uses(key);
    }

    /// Finds which locals the method reads and how often it assigns each.
    fn count_uses(&mut self, key: &MethodKey) {
        self.reads.clear();
        self.called.clear();
        self.assignments.clear();
        let Some(m) = self.p.methods.get(key) else { return };
        let mut targets = HashSet::new();
        self.untold.clear();
        let (reads, called, assignments, untold) =
            (&mut self.reads, &mut self.called, &mut self.assignments, &mut self.untold);
        walk(
            m.body.as_deref().unwrap_or_default(),
            &mut |e| match &e.kind {
                ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } => {
                    if let ExprKind::Local(n) = &target.kind {
                        *assignments.entry(n.clone()).or_insert(0) += 1;
                        if matches!(e.kind, ExprKind::Assign { .. }) {
                            targets.insert(target.id);
                        }
                    }
                }
                ExprKind::Local(n) if !targets.contains(&e.id) => {
                    reads.insert(n.clone());
                }
                ExprKind::Op(_, args) => {
                    let new = args.first().filter(|a| matches!(a.kind, ExprKind::NewArray(_)));
                    untold.extend(new.map(|a| a.id));
                }
                ExprKind::Call { recv: None, method, .. } => {
                    called.insert(snake(method.split('/').next().unwrap_or(method)));
                }
                _ => {}
            },
            &mut |_| {},
        );
    }

    /// Declares the parameters of a method, and gives them as its head shows them.
    pub fn parameters(&mut self, key: &MethodKey) -> Vec<Parameter> {
        self.start(key);
        self.declare_parameters(key, &[])
    }

    /// The same, under the names of another method's, where there are any.
    fn declare_parameters(&mut self, key: &MethodKey, names: &[String]) -> Vec<Parameter> {
        let group = self.group_of(key);
        let params = self.p.methods[key].params.clone();
        let mut out = Vec::new();
        for (i, p) in params.iter().enumerate() {
            let ty = self.f.locals[&(key.clone(), p.name.clone())];
            let at = (group.clone(), i.to_string());
            let object = self.lent_param(key, &group, i);
            let copy = self.is_copy(ty) && !object;
            let owned = !copy && self.d.owned_params.contains(&at);
            let exclusive = self.d.mutable_params.contains(&at);
            let mode = if copy || owned {
                Mode::Own
            } else if exclusive {
                Mode::Mut
            } else {
                Mode::Ref
            };
            let shown = if let (true, Shape::Class(c)) = (object, self.f.shape(ty).clone()) {
                format!("&{}", self.type_name(&c))
            } else if copy || owned {
                self.ty(ty)
            } else {
                self.param_ty(ty, exclusive)
            };
            let l = Local {
                size: self.is_size_type(ty),
                object,
                null: self.f.null(ty),
                param: Some(i),
                owned,
                declared: true,
                ..Local::new("", mode, ty)
            };
            let name = match names.get(i) {
                Some(n) => {
                    self.locals.insert(p.name.clone(), Local { rust: n.clone(), ..l });
                    n.clone()
                }
                None => self.declare(&p.name, l),
            };
            let word =
                if self.d.mutable_locals.contains(&(key.clone(), p.name.clone())) { "mut " } else { "" };
            out.push(Parameter { name, word, ty: shown });
        }
        out
    }

    /// The object of the method: how it is reached, and the parameter that says so.
    fn receiver(&mut self, key: &MethodKey) -> &'static str {
        let class = &key.0;
        if self.is_exception(class) {
            self.this = This::Borrowed;
            return "&self";
        }
        let family = self.family(class);
        if self.by_loan(class, &self.group, None) {
            self.this = This::Borrowed;
            if self.d.mutable_self.contains(&self.group) { "&mut self" } else { "&self" }
        } else if family.storage == Storage::Pooled && family.form != Form::Constants {
            self.this = This::Index;
            "self"
        } else if family.copy {
            self.this = This::Copied;
            "self"
        } else if self.takes_object(class, &self.group) {
            self.this = This::Taken;
            if self.d.mutable_self.contains(&self.group) { "mut self" } else { "self" }
        } else {
            self.this = This::Borrowed;
            match self.d.mutable_self.contains(&self.group) {
                true => "&mut self",
                false if self.by_count(class, &self.group) => "self: &Rc<Self>",
                false => "&self",
            }
        }
    }

    /// The type that a method gives, and what `return` does in it.
    fn result(&mut self, key: &MethodKey) -> String {
        let ret = self.f.returns[key];
        let lends = self.lends(key);
        let ty = if *self.f.shape(ret) == Shape::Void {
            self.ret = Ret::Nothing;
            "()".to_string()
        } else if lends {
            self.ret = Ret::Lent(ret);
            self.loan_ty(ret, self.f.null(ret), self.d.mutable_returns.contains(&self.group))
        } else if self.f.orders.contains(key) {
            self.ret = Ret::Ordering;
            "Ordering".to_string()
        } else {
            self.ret = Ret::Value(ret);
            if *self.f.shape(ret) == Shape::Stream {
                let elem = self.f.arg(ret, 0);
                format!("impl Iterator<Item = {}>", self.ty(elem))
            } else {
                self.ty(ret)
            }
        };
        self.result_of(ty)
    }

    fn result_of(&mut self, ty: String) -> String {
        if self.failures.fails.contains(&self.failing()) {
            self.helpers.insert("Error");
            format!(" -> Result<{ty}, {}>", self.error_type())
        } else if ty == "()" {
            String::new()
        } else {
            format!(" -> {ty}")
        }
    }

    /// The world, after the other parameters.
    pub fn world_param(&self, list: &mut Vec<String>) {
        match self.d.world.get(&self.group) {
            Some(2) => list.push("world: &mut World".into()),
            Some(1) => list.push("world: &World".into()),
            _ => {}
        }
    }

    fn body_text(&mut self, body: &[Stmt]) -> String {
        let code = self.body_code(body);
        let homes = std::mem::take(&mut self.homes);
        let word = |several| if several { "mut " } else { "" };
        // A loan that a parameter is given lasts longer than the method, and what it lends then
        // does not: a local of its name can have either.
        let lets = homes.iter().map(|(n, home, several)| {
            let name = self.locals.get(n).map_or(n.as_str(), |l| &l.rust);
            format!("let {}{home};\nlet mut {name} = {name};\n", word(*several))
        });
        lets.collect::<String>() + &code
    }

    pub fn body_code(&mut self, body: &[Stmt]) -> String {
        if matches!(self.ret, Ret::Nothing)
            && self.failures.fails.contains(&self.failing())
            && !super::body::diverges(body)
        {
            let code = self.block(body, &Tail::None);
            // `outcome?; Ok(())` is `outcome`.
            let end = code.strip_suffix("?;\n").map(|c| c.rsplit_once('\n').unwrap_or(("", c)));
            return match end {
                Some((before, last)) if super::tries::is_outcome(last) => {
                    format!("{before}\n{last}\n")
                }
                _ => format!("{code}Ok(())\n"),
            };
        }
        self.block(body, &Tail::Return)
    }

    fn write_method(&mut self, key: &MethodKey) {
        let m = &self.p.methods[key];
        if m.kind == MethodKind::Ctor {
            if self.is_exception(&key.0) {
                self.write_error_ctor(key)
            } else {
                self.write_ctor(key)
            }
            return;
        }
        if *key == self.p.entry {
            return self.write_main(key);
        }
        let name = self.method_name(key);
        let mut params = self.parameters(key);
        let mut list = Vec::new();
        if m.kind == MethodKind::Instance {
            list.push(self.receiver(key).to_string());
        }
        let result = self.result(key);
        let code = m.body.as_deref().unwrap_or_default();
        let apart = m.kind == MethodKind::Instance && self.reads_kind(code) && !self.is_exception(&key.0);
        let loan = if apart { self.mark_for(&[(key.clone(), code)]) } else { "" };
        let fields = if apart { self.bind_fields(&key.0, loan) } else { Vec::new() };
        let mut body = self.body_text(code);
        let parts = self.fields_bound(&fields, &body);
        if !parts.is_empty() {
            let pattern = self.fields_pattern(&self.members_of(&key.0), &fields, &parts);
            let pattern = if pattern.contains(" | ") { format!("({pattern})") } else { pattern };
            let object = self.kind_of_this(self.family_index(&key.0), loan, &lent(&parts));
            body = format!("let {pattern} = {object} else {{\nunreachable!()\n}};\n{body}");
        }
        taken_apart(&mut params, &mut body);
        for p in params.iter_mut().filter(|p| body.contains(&format!("let mut {0} = {0};\n", p.name))) {
            p.word = "";
        }
        list.extend(params.iter().map(|p| p.shown(&body)));
        self.world_param(&mut list);
        let short = name.rsplit("::").next().unwrap_or(&name).to_string();
        let (loans, result) = self.lasting(std::slice::from_ref(key), &mut list, result);
        let text = format!("fn {short}{loans}({}){result} {{\n{body}}}\n", list.join(", "));
        let section = if self.is_exception(&key.0) && m.kind == MethodKind::Instance {
            Section::Error
        } else if m.kind == MethodKind::Static && self.is_free(key) {
            Section::Free
        } else {
            Section::Type(self.family_index(&key.0))
        };
        self.put(section, key, text);
        self.check_loans(key);
    }

    fn write_main(&mut self, key: &MethodKey) {
        let params = self.parameters(key);
        let result = self.result(key);
        let m = &self.p.methods[key];
        let mut body = self.body_text(m.body.as_deref().unwrap_or_default());
        for p in &params {
            if super::syntax::asks(&body, &p.name) {
                body = if p.ty.starts_with('&') {
                    super::arguments::arguments(&body, &p.name, p.word)
                } else {
                    let (word, name) = (&p.word, &p.name);
                    format!("let {word}{name}: Vec<String> = std::env::args().skip(1).collect();\n{body}")
                };
            }
        }
        self.functions.insert(key.clone(), "main".into());
        let body = self.here(vec![key.clone()], body);
        self.main = Some((body, !result.is_empty()));
    }

    /// A constructor: the struct with its fields, then what is left to run on the object.
    fn write_ctor(&mut self, key: &MethodKey) {
        let class = key.0.clone();
        let name = self.method_name(key);
        let ty_name = self.type_name(&class);
        let pooled = self.pooled(&class);
        let mut params = self.parameters(key);
        self.this = This::Fields;
        self.ret = Ret::Nothing;
        let body = self.p.methods[key].body.clone().unwrap_or_default();
        let mut plan = construct::plan(&body);
        let is_place = |e: &Expr| matches!(&e.kind, ExprKind::Op(name, _) if name == made::PLACE);
        let mut placed = false;
        walk(&body, &mut |e| placed |= is_place(e), &mut |_| {});
        if placed && made::crowded(self.p, &self.plan.touches, &class, &body) {
            self.error("an object that others know before it is there");
        }
        let even = plan.even();
        let mut code = String::new();
        let mut entries: Vec<(String, String)> = Vec::new();
        // What the variant of the kind holds.
        let mut inner: Vec<(String, String)> = Vec::new();
        // A value that waits for the struct is worked out after those that get a name before it: it
        // gets one too where the program could tell.
        let mut ahead = vec![false; plan.parts.len()];
        for (i, part) in plan.parts.iter().enumerate().rev() {
            let Part::Field(name, e) = part else { continue };
            let later = &plan.parts[i + 1..];
            ahead[i] = later.iter().zip(&ahead[i + 1..]).any(|(p, named)| match p {
                Part::Field(_, x) => {
                    reads_field(x, name) || *named && self.plan.touches.ordered(self.p, e, x)
                }
                Part::Code(s) => {
                    // A new container that is empty is the same one wherever it is made.
                    let same = match &e.kind {
                        ExprKind::Int(_) | ExprKind::Str(_) | ExprKind::Bool(_) => true,
                        ExprKind::Op(name, args) => args.is_empty() && name.ends_with(".new"),
                        _ => false,
                    };
                    construct::uses_field(s, name) || !same
                }
            });
        }
        for (i, part) in plan.parts.iter().enumerate() {
            match part {
                Part::Code(_) if i > 0 && matches!(plan.parts[i - 1], Part::Code(_)) => {}
                Part::Code(_) => {
                    let run = plan.parts[i..].iter().map_while(|p| match p {
                        Part::Code(s) => Some((*s).clone()),
                        Part::Field(..) => None,
                    });
                    code.push_str(&self.stmts(&run.collect::<Vec<_>>(), &Tail::None));
                }
                Part::Field(name, e) => {
                    self.line = e.line;
                    let owner = self.p.declaring(&class, name).expect("a field of the class").to_string();
                    let (t, null) = self.repr_of_field(&owner, name);
                    let boxed = self.field_boxed(&owner, name);
                    self.top = true;
                    let outer = std::mem::replace(
                        &mut self.even,
                        even.iter().find(|(n, _)| n == name).map(|(_, x)| (e.id, (*x).clone(), false)),
                    );
                    let lent = self.plan.lends(&owner, name);
                    let mut value =
                        if lent { self.lend(e, t, false) } else { self.own_there(e, t, null, boxed).0 };
                    self.even = outer;
                    self.top = false;
                    code.push_str(&std::mem::take(&mut self.pre));
                    let rust = self.field_name(&owner, name);
                    let later = &plan.parts[i + 1..];
                    let read = later.iter().any(|p| match p {
                        Part::Field(_, e) => reads_field(e, name),
                        Part::Code(s) => construct::uses_field(s, name),
                    });
                    let changed =
                        later.iter().any(|p| matches!(p, Part::Code(s) if construct::sets_field(s, name)));
                    let place =
                        self.d.mutable_locals.contains(&(self.method.clone(), format!("this.{name}")))
                            || self.f.node(t).written
                                && later
                                    .iter()
                                    .any(|p| matches!(p, Part::Code(s) if construct::uses_field(s, name)));
                    if ahead[i] {
                        // A parameter of the field's name can stand for it.
                        let local = if value == rust && read && !changed && !place {
                            rust.clone()
                        } else {
                            self.free_name(&rust)
                        };
                        let same = value == local || value == rust;
                        if !same || !read || changed || place {
                            let kind = if value.ends_with("new()")
                                || value.contains("collect()")
                                || value == "None"
                                || value.contains("Default::default()")
                            {
                                let t = self.ty_with(t, null);
                                format!(": {}", if boxed && !null { "_".into() } else { t })
                            } else {
                                String::new()
                            };
                            // The field that it goes into has a type.
                            let typed = Repair::Typed(self.method.clone(), format!("this.{name}"));
                            let (mark, kind) = if kind.is_empty()
                                || ["dyn ", "fn("].iter().any(|k| kind.contains(k))
                                || self.d.has(&typed)
                            {
                                (String::new(), kind)
                            } else {
                                (self.mark(typed), String::new())
                            };
                            if value != local || changed || place {
                                let word = if changed || place { "mut " } else { "" };
                                code.push_str(&format!("{mark}let {word}{local}{kind} = {value};\n"));
                            }
                        }
                        self.names_used.insert(local.clone());
                        let mode = if lent { Mode::Ref } else { Mode::Own };
                        self.built.insert(
                            name.to_string(),
                            Local { null, boxed, declared: true, ..Local::new(&local, mode, t) },
                        );
                        value = local;
                    }
                    if self.varied(&owner, name) {
                        inner.push((rust, value));
                    } else {
                        entries.push((rust, value));
                    }
                }
            }
        }
        code = super::given::given_in(&code);
        // The first values of the language for the rest, and nothing for what other classes have.
        let family = self.family(&class).clone();
        let mut owners = vec![class.clone()];
        let mut at = 0;
        while at < owners.len() {
            let more: Vec<String> = self.p.supers(&owners[at]).map(str::to_string).collect();
            owners.extend(more);
            at += 1;
        }
        for c in &family.classes {
            for f in self.p.classes[c].fields.clone() {
                let rust = self.field_name(c, &f.name);
                let varied = self.varied(c, &f.name);
                if varied && !owners.contains(c) {
                    continue;
                }
                let into = if varied { &mut inner } else { &mut entries };
                if into.iter().any(|(n, _)| *n == rust) {
                    continue;
                }
                if owners.contains(c) || family.form == Form::Flat {
                    let (t, null) = self.repr_of_field(c, &f.name);
                    into.push((rust, self.empty_place(t, null)));
                }
            }
        }
        // In the order of the struct, but for calls that could tell.
        let quiet = |v: &str| {
            !v.contains('(')
                || [":new()", ".to_string()", ".clone()", ".len()"].iter().any(|e| v.ends_with(e))
        };
        if entries.iter().filter(|(_, v)| !quiet(v)).count() < 2 {
            let order = self.fields_of(&family.classes);
            entries.sort_by_key(|(n, _)| order.iter().position(|f| f == n));
        }
        into_fields(&mut code, &mut entries, &inner);
        // What is moved into a field goes last, so that the others can still read it.
        let moved = |v: &str| v.chars().all(|c| c.is_alphanumeric() || c == '_');
        let read = |v: &str, by: &[(String, String)]| {
            moved(bare(v)) && by.iter().any(|(_, w)| bare(w) != bare(v) && mentions(w, bare(v)))
        };
        let ordered = |list: Vec<(String, String)>| {
            let (last, first): (Vec<_>, Vec<_>) = list.iter().cloned().partition(|(_, v)| read(v, &list));
            first.into_iter().chain(last)
        };
        let kind_last = inner.iter().any(|(_, v)| read(v, &entries));
        let mut parts = Vec::new();
        let mut kind = None;
        if family.form == Form::Flat {
            let head = self.head(&class);
            let inner: Vec<String> =
                ordered(inner).map(|(n, v)| if bare(&v) == n { v } else { format!("{n}: {v}") }).collect();
            kind = Some(format!("kind: {}", self.braced(&class, &head, &inner)));
        }
        parts.extend(kind.take_if(|_| !kind_last));
        parts.extend(ordered(entries).map(|(n, v)| if bare(&v) == n { v } else { format!("{n}: {v}") }));
        parts.extend(kind);
        if let Some(rest) = self.rest_of(&class, &plan, &mut parts) {
            parts.push(format!("..{rest}"));
        }
        let mut made = match family.form {
            Form::Flat => format!("{ty_name} {{ {} }}", parts.join(", ")),
            _ => self.braced(&class, &self.head(&class), &parts),
        };
        let result_ty = if pooled {
            self.id_name(&ty_name)
        } else if self.plan.holds_loan(&class) {
            self.last_as_objects(key, &mut params, &plan);
            format!("{ty_name}<'a>")
        } else {
            ty_name.clone()
        };
        if pooled {
            self.world(2);
            if mentions(&made, "world") {
                let local = self.free_name(&snake(&ty_name));
                code.push_str(&format!("let {local} = {made};\n"));
                made = local;
            }
            let (push, id) = self.add_to_pool(&ty_name, &made);
            code.push_str(&push);
            // Its place has a name already, but where that went into the one field that has it.
            let named = self.locals.get(made::THIS).map(|this| this.rust.clone());
            made = named.filter(|this| code.contains(&format!("let {this} = "))).unwrap_or(id);
        }
        self.ret = Ret::Nothing;
        let result = self.result_of(result_ty);
        let fails = result.contains("Result<");
        let mut value = made;
        if !plan.rest.is_empty() {
            self.built.clear();
            self.this = if pooled { This::BuiltIndex } else { This::Built };
            self.names_used.insert("this".into());
            self.ret = Ret::Made;
            let rest = self.block(plan.rest, &Tail::None);
            self.ret = Ret::Nothing;
            let word = if self.this_changed && !pooled { "mut " } else { "" };
            if value != "this" {
                code.push_str(&format!("let {word}this = {value};\n"));
            }
            code.push_str(&rest);
            value = "this".into();
        }
        if fails {
            value = format!("Ok({value})");
        }
        code.push_str(&value);
        let mut list: Vec<String> = params.iter().map(|p| p.shown(&code)).collect();
        self.world_param(&mut list);
        let text = format!("fn {name}({}){result} {{\n{code}\n}}\n", list.join(", "));
        let section = Section::Type(self.family_index(&class));
        self.put(section, key, text);
    }

    /// Where most fields of a new object are those of another one that the constructor is given, that
    /// one stands for them all: `Card { cost, ..base }`. Takes those fields out of `parts`.
    fn rest_of(&mut self, class: &str, plan: &construct::Plan, parts: &mut Vec<String>) -> Option<String> {
        if self.family(class).form != Form::Struct || self.pooled(class) {
            return None;
        }
        let mut found: BTreeMap<&str, Vec<String>> = BTreeMap::new();
        let mut copied = true;
        for part in &plan.parts {
            let Part::Field(name, e) = part else { continue };
            let ExprKind::Field { obj, class: owner, name: from } = &unwrapped(e).kind else { continue };
            let ExprKind::Local(base) = &obj.kind else { continue };
            let of = self.p.declaring(class, name).expect("a field of the class");
            if from != name || owner != of || !matches!(&obj.ty, Type::Class(c, _) if c == class) {
                continue;
            }
            let (t, _) = self.repr_of_field(owner, name);
            copied &= self.is_copy(t);
            let rust = self.field_name(owner, name);
            found.entry(base).or_default().push(rust);
        }
        let (base, fields) = found.into_iter().max_by_key(|(_, fields)| fields.len())?;
        let local = self.locals.get(base)?.clone();
        if fields.len() < 2 || local.param.is_none() || local.null {
            return None;
        }
        let shared = self.is_shared(class);
        let rest = match local.mode {
            Mode::Own if shared => format!("Rc::unwrap_or_clone({})", local.rust),
            Mode::Own => local.rust.clone(),
            _ if copied => format!("*{}", local.rust),
            _ => {
                self.own_param(base);
                format!("{}.clone()", local.rust)
            }
        };
        parts.retain(|p| !fields.iter().any(|f| p.strip_prefix(&**f).is_some_and(|p| p.starts_with(": "))));
        Some(rest)
    }

    /// The classes in the order in which a struct has their fields: a superclass's first.
    pub fn from_above(&self, classes: &[String]) -> Vec<String> {
        let mut classes = classes.to_vec();
        classes.sort_by_key(|c| (classes_above(self.p, c), self.p.classes[c].order()));
        classes
    }

    /// The names of the fields of a struct for the classes, in its order.
    fn fields_of(&mut self, classes: &[String]) -> Vec<String> {
        let mut out = Vec::new();
        for c in self.from_above(classes) {
            for f in &self.p.classes[&c].fields {
                out.push(self.field_name(&c, &f.name));
            }
        }
        out
    }

    // ---- methods that depend on the object's class

    /// The implementations of a method in a family, each with the classes that run it.
    fn implementations(&self, i: usize, method: &str) -> (Vec<(String, Vec<String>)>, bool) {
        let mut owners: Vec<(String, Vec<String>)> = Vec::new();
        let mut all = true;
        for m in &self.plan.families[i].members {
            let Some(owner) = self.p.implementation(m, method) else {
                all = false;
                continue;
            };
            match owners.iter_mut().find(|(o, _)| *o == owner) {
                Some((_, classes)) => classes.push(m.clone()),
                None => owners.push((owner, vec![m.clone()])),
            }
        }
        (owners, all)
    }

    fn write_dispatch(&mut self, family: &str, method: &str) {
        let i = self.family_index(family);
        let (owners, all) = self.implementations(i, method);
        let first = (owners[0].0.clone(), method.to_string());
        let name = self.dispatch_name(family, method);
        let params = self.parameters(&first);
        let mut list = vec![self.receiver(&first).to_string()];
        let result = self.result(&first);
        let names: Vec<String> = params.iter().map(|p| p.name.clone()).collect();
        let body = self.arms(i, method, &owners, all, &names, true);
        let mut params = params;
        for (o, _) in &owners {
            let key = (o.clone(), method.to_string());
            for (p, q) in params.iter_mut().zip(&self.p.methods[&key].params) {
                if self.d.mutable_locals.contains(&(key.clone(), q.name.clone())) {
                    p.word = "mut ";
                }
            }
        }
        list.extend(params.iter().map(|p| p.shown(&body)));
        self.world_param(&mut list);
        let keys: Vec<MethodKey> = owners.iter().map(|o| (o.0.clone(), method.to_string())).collect();
        let (loans, result) = self.lasting(&keys, &mut list, result);
        let text = format!("fn {name}{loans}({}){result} {{\n{body}\n}}\n", list.join(", "));
        let text = self.here(keys, text);
        self.put(Section::Type(i), &(family.to_string(), format!("~{method}")), text);
        for (o, _) in &owners {
            self.check_loans(&(o.clone(), method.to_string()));
        }
    }

    /// What a match on the object of the method looks at.
    /// `bound`: the fields that its patterns give names.
    fn kind_of_this(&mut self, i: usize, loan: &str, bound: &[String]) -> String {
        let class = self.plan.families[i].name.clone();
        let mark = if loan.is_empty() { String::new() } else { self.level_mark(&class, bound) };
        let kind = if self.plan.families[i].form == Form::Flat { ".kind" } else { "" };
        match self.this {
            This::Index => {
                self.world(if loan == "&mut " { 2 } else { 1 });
                let pool = self.pool(&self.names[&i].clone());
                format!("{loan}{mark}world.{pool}[self.0]{kind}")
            }
            _ if !kind.is_empty() => format!("{loan}{mark}self{kind}"),
            This::Copied => format!("{mark}self"),
            _ if self.by_count(&class, &self.group) => {
                format!("{mark}{}**self", if loan.is_empty() { "" } else { "&" })
            }
            _ if loan.is_empty() => "*self".to_string(),
            _ => format!("{mark}self"),
        }
    }

    /// Whether the code reads something of its object that the kind holds.
    fn reads_kind(&self, body: &[Stmt]) -> bool {
        let mut found = false;
        walk(
            body,
            &mut |e| {
                if let ExprKind::Field { obj, class, name } = &e.kind {
                    found |= matches!(obj.kind, ExprKind::This) && self.in_variant(class, name);
                }
            },
            &mut |_| {},
        );
        found
    }

    /// Whether a variant of the object, or of its kind, has the field.
    fn in_variant(&self, class: &str, name: &str) -> bool {
        !self.family(class).parts && (self.family(class).form == Form::Enum || self.varied(class, name))
    }

    /// How a match on the object of these methods lends the fields that they read, if copies of them
    /// do not do: `&` or `&mut `.
    fn mark_for(&self, methods: &[(MethodKey, &[Stmt])]) -> &'static str {
        if self.this == This::Copied {
            return "";
        }
        let (mut lent, mut changed) = (false, false);
        for (key, body) in methods {
            let mut see = |e: &Expr| {
                if let ExprKind::Field { obj, class, name } = &e.kind
                    && matches!(obj.kind, ExprKind::This)
                    && self.in_variant(class, name)
                {
                    let field = (class.clone(), name.clone());
                    changed |= self.d.mutable_locals.contains(&(key.clone(), format!("this.{name}")));
                    // Not a copy where calls change it, so that rustc tells of a use after that.
                    lent |= !self.is_copy(self.f.fields[&field]) || self.changed_by_calls(body, &field);
                }
            };
            walk(body, &mut see, &mut |_| {});
        }
        if changed {
            "&mut "
        } else if lent {
            "&"
        } else {
            ""
        }
    }

    /// Whether something that the code calls can give the field another value.
    fn changed_by_calls(&self, body: &[Stmt], field: &(String, String)) -> bool {
        let mut found = self.plan.unseen_assigns.contains(field);
        let mut see = |e: &Expr| {
            let assigns = |k: MethodKey| self.plan.assigns(&k, field);
            found |= match &e.kind {
                ExprKind::Call { class, method, direct: true, .. } => {
                    let owner = self.p.implementation(class, method).unwrap_or_else(|| class.clone());
                    assigns((owner, method.clone()))
                }
                ExprKind::Call { class, method, .. } => {
                    self.p.targets(class, method).into_iter().any(|(_, o)| assigns((o, method.clone())))
                }
                ExprKind::New { ctor, .. } => {
                    matches!(&e.ty, Type::Class(c, _) if assigns((c.clone(), ctor.clone())))
                }
                _ => false,
            }
        };
        walk(body, &mut see, &mut |_| {});
        found
    }

    /// Has the objects in a pool if their text changes them, which Rust's `Display` cannot.
    fn shown_unchanged(&mut self, i: usize) {
        let family = self.plan.families[i].clone();
        let changes = |m: &String| {
            let owner = self.p.implementation(m, "toString/0");
            owner
                .is_some_and(|o| self.d.mutable_self.contains(&self.group_of(&(o, "toString/0".to_string()))))
        };
        if family.storage != Storage::Pooled
            && family.form != Form::Constants
            && family.members.iter().any(changes)
        {
            self.repair(Repair::Pool(family.name));
        }
    }

    /// Gives the fields that a pattern takes from the object names: those of an enum's variant, or
    /// those that the kind of the object holds. `loan`: how the match lends them.
    fn bind_fields(&mut self, class: &str, loan: &str) -> Vec<(String, String)> {
        let mut fields: Vec<(String, String)> = Vec::new();
        for c in lineage(self.p, class) {
            fields.extend(self.p.classes[&c].fields.iter().map(|f| (c.clone(), f.name.clone())));
        }
        fields.retain(|(c, f)| self.in_variant(c, f));
        for (c, f) in &fields {
            let (t, null) = self.repr_of_field(c, f);
            let boxed = self.field_boxed(c, f);
            let rust = self.free_name(&self.bound_name(c, f));
            let l = if loan == "&mut " || loan == "&" && (null || self.is_copy(t)) {
                Local { null, boxed, declared: true, ..Local::new(&format!("*{rust}"), Mode::Place, t) }
            } else {
                self.field_local(&rust, t, null, boxed)
            };
            self.built.insert(f.clone(), l);
        }
        fields
    }

    /// Those of the fields that the code reads, as the pattern for them has them.
    fn fields_bound(&self, fields: &[(String, String)], code: &str) -> Vec<String> {
        let mut parts = Vec::new();
        for (_, f) in fields {
            let name = self.built[f].rust.trim_start_matches('*');
            if mentions(code, name) {
                let rust = snake(f);
                parts.push(if rust == name { rust } else { format!("{rust}: {name}") });
            }
        }
        parts
    }

    /// The pattern for objects of the classes that binds `parts` of the fields that all of them have.
    fn fields_pattern(&self, classes: &[String], fields: &[(String, String)], parts: &[String]) -> String {
        let flat = self.family(&classes[0]).form == Form::Flat;
        let one = |c: &String| {
            let all = if flat {
                self.plan.held(self.p, c).len()
            } else {
                lineage(self.p, c).iter().map(|c| self.p.classes[c].fields.len()).sum()
            };
            let mut parts = parts.to_vec();
            if parts.len() < fields.len() || all > fields.len() {
                parts.push("..".into());
            }
            if all == 0 {
                parts.clear();
            }
            self.braced(c, &self.head(c), &parts)
        };
        classes.iter().map(one).collect::<Vec<_>>().join(" | ")
    }

    /// The `match` that runs each class's own implementation.
    fn arms(
        &mut self,
        i: usize,
        method: &str,
        owners: &[(String, Vec<String>)],
        all: bool,
        names: &[String],
        call: bool,
    ) -> String {
        let family = self.plan.families[i].clone();
        let this = self.this.clone();
        let ret = self.ret.clone();
        let mut arms: Vec<(String, String)> = Vec::new();
        let mut bound: Vec<String> = Vec::new();
        let size = |body: &[Stmt]| {
            let mut size = 0;
            walk(body, &mut |_| {}, &mut |_| size += 1);
            size
        };
        // Where there are many kinds, the function only says which does what.
        let short = |(owner, _): &(String, Vec<String>)| {
            let m = &self.p.methods[&(owner.clone(), method.to_string())];
            Some(size(m.body.as_deref().unwrap_or_default())).filter(|n| *n <= SHORT)
        };
        let much = owners.iter().filter_map(short).sum::<usize>() > MUCH;
        let most = if much { SHORT_ARM } else { SHORT };
        // What a variant holds is there only where the object is matched.
        let alone = |g: &Self, key: &MethodKey, body: &[Stmt]| {
            call && (size(body) > most && !g.reads_kind(body) || g.called_alone(key))
        };
        let here: Vec<(MethodKey, &[Stmt])> = owners
            .iter()
            .map(|(owner, _)| (owner.clone(), method.to_string()))
            .map(|key| (key.clone(), self.p.methods[&key].body.as_deref().unwrap_or_default()))
            .filter(|(key, body)| !alone(self, key, body))
            .collect();
        let loan = self.mark_for(&here);
        // What most kinds do alike asks for a field by its name: a pattern would list them all.
        let most_kinds = owners
            .iter()
            .filter(|(_, classes)| {
                all && call && loan != "&mut " && family.form == Form::Enum && classes.len() > MANY_KINDS
            })
            .max_by_key(|(_, classes)| classes.len())
            .map(|(owner, _)| owner);
        let mut others = None;
        for (owner, classes) in owners {
            let key = (owner.clone(), method.to_string());
            let m = &self.p.methods[&key];
            let body = m.body.clone().unwrap_or_default();
            let of_most = most_kinds == Some(owner) && self.reads_kind(&body);
            let mut pattern = self.pattern_of(classes);
            if alone(self, &key, &body) {
                self.want(Wanted::Method(key.clone()));
                let name = self.method_name(&key);
                let mut list = names.to_vec();
                if self.world_of(&key) > 0 {
                    list.push("world".into());
                }
                let world = self.world_of(&key);
                if world > 0 {
                    self.group = self.group_of(&key);
                    self.world(world);
                }
                arms.push((pattern, format!("self.{name}({}),", list.join(", "))));
                continue;
            }
            self.start(&key);
            self.this = this.clone();
            self.ret = ret.clone();
            self.declare_parameters(&key, names);
            for n in names {
                self.names_used.insert(n.clone());
            }
            let fields = if of_most { Vec::new() } else { self.bind_fields(owner, loan) };
            let mut code = self.body_text(&body);
            if of_most {
                pattern = "_".into();
            } else if family.form == Form::Enum || !fields.is_empty() {
                let parts = self.fields_bound(&fields, &code);
                let more: Vec<String> = lent(&parts).into_iter().filter(|f| !bound.contains(f)).collect();
                bound.extend(more);
                pattern = self.fields_pattern(classes, &fields, &parts);
            }
            if code.trim().is_empty() {
                code = "{}".into();
            } else if code.trim_end().lines().count() == 1
                && !code.trim_end().ends_with(';')
                && crate::trim::end_of(&code, 0) >= code.trim_end().len()
            {
                code = format!("{},", code.trim_end());
            } else if code.lines().count() > SHORT_ARM {
                code = format!("{{\n{}}}", self.here(vec![key.clone()], format!("{}\n", code.trim_end())));
            } else {
                code = format!("{{\n{code}}}");
            }
            if of_most {
                others = Some((pattern, code));
            } else {
                arms.push((pattern, code));
            }
        }
        if !all && method == "hashCode/0" {
            // Any number does for an object that is equal to itself only.
            let number = if family.storage == Storage::Pooled { "self.0 as i32," } else { "0," };
            arms.push(("_".into(), number.into()));
        } else if !all {
            if method == "equals/1" {
                // Every object has it.
                self.error("equals of a class that leaves it to Object, among others that have their own");
            }
            self.panics = true;
            arms.push(("_".into(), "unreachable!(),".into()));
        }
        // Classes that do the same share an arm.
        let mut shared: Vec<(String, String)> = Vec::new();
        for (p, c) in arms {
            match shared.iter_mut().find(|(_, d)| *d == c) {
                Some((q, _))
                    if !p
                        .replace("(..)", "")
                        .replace(" { .. }", "")
                        .replace(" | ", "")
                        .contains([' ', '(']) =>
                {
                    q.push_str(&format!(" | {p}"))
                }
                _ => shared.push((p, c)),
            }
        }
        shared.extend(others);
        if let [(p, code)] = &shared[..]
            && !p.replace("{ .. }", "").contains('{')
        {
            let code = code.trim_end_matches(',');
            return code
                .strip_prefix("{\n")
                .and_then(|c| c.strip_suffix('}'))
                .unwrap_or(code)
                .trim_end()
                .to_string();
        }
        self.this = this;
        let subject = self.kind_of_this(i, loan, &bound);
        let nothing = matches!(self.ret, Ret::Nothing) && !self.failures.fails.contains(&self.failing());
        super::matches::matched(&subject, shared, nothing)
    }

    /// The body of a trait's method, from the program's `method` for each class of the family.
    /// `other`: the name of its parameter, and what reads a copy through it.
    fn of_objects(&mut self, i: usize, method: &str, ret: Ret, other: &str, star: &str) -> String {
        let (owners, all) = self.implementations(i, method);
        if !all && !owners.is_empty() && matches!(method, "equals/1" | "hashCode/0") {
            let name = self.plan.families[i].name.clone();
            self.error(format!("comparing objects of {name}, where not all say what is equal"));
        }
        let Some((first, _)) = owners.first() else {
            // An enum's own name.
            self.derives.entry(i).or_default().insert("name");
            return format!("f.write_str(self.{}())", self.constant_named(i));
        };
        let key = (first.clone(), method.to_string());
        self.start(&key);
        self.receiver(&key);
        if self.this == This::Copied {
            self.this = This::Lent;
        }
        self.ret = ret;
        if self.world_of(&key) > 0 {
            let what = format!("{method} of {first}, which uses the world where Rust gives it none");
            // Whichever of them it is that does.
            let methods = owners.iter().map(|(c, _)| (c.clone(), method.to_string())).collect();
            self.error_in(what, methods);
        }
        let copy = self.plan.families[i].copy;
        let names: Vec<String> = if other.is_empty() {
            Vec::new()
        } else {
            vec![if copy { format!("{star}{other}") } else { other.to_string() }]
        };
        let text = self.arms(i, method, &owners, all, &names, false);
        let text = text.trim_end().trim_end_matches(',').to_string();
        if self.by_count(&key.0, &self.group) && !text.contains("match self") {
            // The trait lends the object, and what it calls here may keep it: one just like it does.
            self.d.copied.insert(self.plan.families[i].name.clone());
            if let Ok(tokens) = text.parse() {
                let mut edits = super::edits::Edits::new(&text);
                super::syntax::renamed(tokens, "self", "this", &mut edits);
                let text = edits.rendered(&(0..text.len()));
                return format!("let this = Rc::new(self.clone());\n{text}");
            }
        }
        text
    }

    /// The function that reads a field which only some of an enum's classes have, or which each of
    /// an enum's constants has a value for.
    /// What the kind of an object has, where the program knows which kind it is.
    fn write_part(&mut self, class: &str, write: bool) {
        self.start(&(class.to_string(), "~part".to_string()));
        let name = self.part_accessor(class, write);
        let (part, head) = (self.part_name(class), self.head(class));
        let word = if write { "mut " } else { "" };
        let kind = if self.family(class).form == Form::Flat { ".kind" } else { "" };
        let of = if kind.is_empty() { "self".into() } else { format!("&{word}self{kind}") };
        let others = if self.family(class).members.len() > 1 { "_ => unreachable!(),\n" } else { "" };
        let it = snake(&self.variant(class));
        let text = format!(
            "fn {name}(&{word}self) -> &{word}{part} {{\nmatch {of} {{\n{head}({it}) => {it},\n{others}}}\n}}\n"
        );
        let key = (class.to_string(), format!("~part {write}"));
        self.put(Section::Type(self.family_index(class)), &key, text);
    }

    fn write_accessor(&mut self, class: &str, name: &str) {
        let (t, null) = self.repr_of_field(class, name);
        let rust = snake(name);
        let key = (class.to_string(), format!("~{name}"));
        self.start(&key);
        let copy = self.is_copy(t);
        let boxed = self.field_boxed(class, name);
        let lent = if copy { self.ty_with(t, null) } else { self.loan_ty(t, null, false) };
        let there = |g: &mut Self| {
            // The pattern lends the field.
            let v = Val {
                code: if copy { format!("*{rust}") } else { format!("(*{rust})") },
                prec: if copy { UNARY } else { ATOM },
                mode: Mode::Place,
                ty: t,
                null,
                boxed,
            };
            if copy {
                v.code
            } else {
                g.adapt_ref(&v, null)
                    .replace("&(*", "&*")
                    .replace(&format!("&*{rust})"), &format!("&*{rust}"))
                    .replace(&format!("(*{rust})."), &format!("{rust}."))
            }
        };
        if self.is_exception(class) {
            let members: Vec<String> =
                self.p.created.iter().filter(|c| self.p.extends(c, class)).cloned().collect();
            let value = there(self);
            let value = value.strip_prefix("&*").map_or(value.clone(), str::to_string);
            let kinds: Vec<String> =
                members.iter().map(|m| format!("Error::{} {{ {rust}, .. }}", self.kind_variant(m))).collect();
            let text = format!(
                "fn {rust}(&self) -> {lent} {{\nmatch self {{\n{} => {value},\n_ => unreachable!(),\n}}\n}}\n",
                kinds.join(" | ")
            );
            self.put(Section::Error, &key, text);
            return;
        }
        let i = self.family_index(class);
        let family = self.plan.families[i].clone();
        let fn_name = self.accessor_name(class, name);
        let ty_name = self.names[&i].clone();
        if family.form == Form::Constants {
            let mut arms: Vec<(String, String)> = Vec::new();
            let mut others = "";
            for c in &family.classes {
                for k in self.p.classes[c].constants.clone() {
                    // The constants whose body does not have the field are never asked for it.
                    if !self.p.extends(k.class.as_deref().unwrap_or(c), class) {
                        others = "_ => unreachable!(),\n";
                        continue;
                    }
                    let value = self.constant_field(c, &k, class, name);
                    let pattern = format!("{ty_name}::{}", camel(&k.name));
                    match arms.iter_mut().find(|(_, v)| *v == value) {
                        Some((p, _)) => p.push_str(&format!(" | {pattern}")),
                        None => arms.push((pattern, value)),
                    }
                }
            }
            let mut ty = self.ty_with(t, null);
            let mut made = String::new();
            if matches!(self.f.shape(t), Shape::Lib(of) if of == "Pattern") {
                // Each is made once.
                for (p, v) in &mut arms {
                    let name = shout(p.split(" | ").next().and_then(|p| p.rsplit("::").next()).unwrap_or(p));
                    let new = std::mem::replace(v, format!("&{name}"));
                    made.push_str(&format!("static {name}: LazyLock<Regex> = LazyLock::new(|| {new});\n"));
                }
                ty = "&'static Regex".into();
            }
            let text = if let [(_, v)] = &arms[..] {
                format!("fn {fn_name}(self) -> {ty} {{\n{made}{v}\n}}\n")
            } else {
                let arms: String = arms.iter().map(|(p, v)| format!("{p} => {v},\n")).collect();
                format!("fn {fn_name}(self) -> {ty} {{\n{made}match self {{\n{arms}{others}}}\n}}\n")
            };
            self.put(Section::Type(i), &key, text);
            return;
        }
        let members = self.members_of(class);
        let object = if family.form == Form::Flat { "&self.kind" } else { "self" };
        let value = there(self);
        let value = value.strip_prefix("&*").map_or(value.clone(), str::to_string);
        let patterns: Vec<String> = members.iter().map(|m| self.one_field(m, &self.head(m), &rust)).collect();
        let what = self.p.classes[class].source.as_deref().map(|of| match of.split_once('<') {
            Some((of, _)) => crate::simplify::simple(of).to_string(),
            None => of.to_string(),
        });
        let rest = match what {
            _ if members.len() == family.members.len() => String::new(),
            Some(what) => {
                self.panics = true;
                format!("_ => panic!(\"not a {what}\"),\n")
            }
            None => "_ => unreachable!(),\n".into(),
        };
        let text = format!(
            "fn {fn_name}(&self) -> {lent} {{\nmatch {object} {{\n{} => {value},\n{rest}}}\n}}\n",
            patterns.join(" | ")
        );
        self.put(Section::Type(i), &key, text);
    }

    /// The pattern that takes one field of an object.
    fn one_field(&self, member: &str, head: &str, field: &str) -> String {
        let alone = self.holds_one(member);
        let parts = if alone { vec![field.to_string()] } else { vec![field.to_string(), "..".into()] };
        self.braced(member, head, &parts)
    }

    fn write_mut_accessor(&mut self, class: &str, name: &str) {
        let (t, null) = self.repr_of_field(class, name);
        let rust = snake(name);
        let key = (class.to_string(), format!("~{name}~mut"));
        self.start(&key);
        let boxed = self.field_boxed(class, name);
        let lent = self.param_ty_as(t, null, true);
        let v = Val {
            code: rust.clone(),
            prec: ATOM,
            mode: if null || boxed { Mode::Place } else { Mode::Mut },
            ty: t,
            null,
            boxed,
        };
        let value = self.adapt_mut(v, null);
        let i = self.family_index(class);
        let members = self.members_of(class);
        let ty_name = self.names[&i].clone();
        let fn_name = self.accessor_name(class, name);
        let patterns: Vec<String> = members
            .iter()
            .map(|m| self.one_field(m, &format!("{ty_name}::{}", self.variant(m)), &rust))
            .collect();
        let rest =
            if members.len() == self.plan.families[i].members.len() { "" } else { "_ => unreachable!(),\n" };
        let text = format!(
            "fn {fn_name}_mut(&mut self) -> {lent} {{\nmatch self {{\n{} => {value},\n{rest}}}\n}}\n",
            patterns.join(" | ")
        );
        self.put(Section::Type(i), &key, text);
    }

    /// Refuses the constants of an enum whose making a program can tell from giving their fields'
    /// values where they are asked for: one that runs code of its own, or one that fails in a program
    /// that goes on after such a failure.
    fn check_constants(&mut self, i: usize) {
        for c in self.plan.families[i].classes.clone() {
            if self.p.failing.contains(&c) {
                self.error("an enum whose making fails, in a program that sees that");
                return;
            }
            for k in self.p.classes[&c].constants.clone() {
                let Some(m) = self.p.methods.get(&(c.clone(), k.ctor.clone())).cloned() else { continue };
                self.method = (c.clone(), k.ctor.clone());
                self.line = k.args.first().map_or(m.line, |a| a.line);
                let body = m.body.unwrap_or_default();
                if left_open(&body).is_some() {
                    continue;
                }
                let plan = construct::plan(&body);
                if !plan.rest.is_empty() || plan.parts.iter().any(|p| matches!(p, Part::Code(_))) {
                    self.error("an enum whose constructor does more than fill in its fields");
                    return;
                }
            }
        }
    }

    /// The value that the constant `k` gives to a field.
    fn constant_field(&mut self, class: &str, k: &Constant, owner: &str, name: &str) -> String {
        if self.plan.written_fields.contains(&(owner.to_string(), name.to_string())) {
            return self.error(format!("the field {name} of an enum's constants, which the program changes"));
        }
        let key = (class.to_string(), k.ctor.clone());
        let (t, null) = self.repr_of_field(owner, name);
        let Some(m) = self.p.methods.get(&key).cloned() else {
            return self.empty_place(t, null);
        };
        let body = m.body.unwrap_or_default();
        if let Some(marker) = left_open(&body) {
            return self.val(marker, false).code;
        }
        let plan = construct::plan(&body);
        if !plan.rest.is_empty() || plan.parts.iter().any(|p| matches!(p, Part::Code(_))) {
            return self.error("an enum whose constructor does more than fill in its fields");
        }
        self.start(&key);
        self.method = (class.to_string(), format!("constant {}", k.name));
        let args: Vec<Val> = k.args.iter().map(|a| self.val(a, false)).collect();
        self.method = key.clone();
        self.bind(&m.params, &args);
        for part in &plan.parts {
            let Part::Field(n, e) = part else { continue };
            let own = k.class.as_deref().unwrap_or(class);
            let (ty, null_) = self.repr_of_field(owner_of(self.p, own, n), n);
            if *n != name {
                let v = self.val(e, false);
                self.built.insert(
                    n.to_string(),
                    Local { null: v.null, declared: true, ..Local::new(&v.code, v.mode, v.ty) },
                );
                continue;
            }
            // The argument itself, so that it is written as what the field wants.
            if let ExprKind::Local(p) = &e.kind
                && let Some(i) = m.params.iter().position(|q| q.name == *p)
            {
                self.method = (class.to_string(), format!("constant {}", k.name));
                return self.own_there(&k.args[i], ty, null_, self.in_box(ty, null_)).0;
            }
            return self.own_there(e, ty, null_, self.in_box(ty, null_)).0;
        }
        self.empty_place(t, null)
    }

    // ---- the program

    /// Whether a value of the type has numbers in it that Rust has no `Eq` for.
    fn fractions_in(&self, t: Ty) -> bool {
        fn within(g: &Gen<'_>, t: Ty, seen: &mut HashSet<String>) -> bool {
            let n = g.f.node(t);
            if let Shape::Class(c) = &n.shape {
                let family = g.family(c);
                let records = || {
                    family.members.iter().all(|m| {
                        g.p.classes[m].kind == ClassKind::Record
                            && g.p.implementation(m, "equals/1").is_none()
                    })
                };
                // One that has an equality of its own has all of it.
                return !g.is_exception(c)
                    && !family.members.is_empty()
                    && family.storage == Storage::Value
                    && seen.insert(family.name.clone())
                    && (records() || g.compares_all(family))
                    && family.members.iter().any(|m| {
                        let mut fields = g.p.classes[m].fields.iter();
                        fields.any(|f| within(g, g.f.fields[&(m.clone(), f.name.clone())], seen))
                    });
            }
            matches!(n.shape, Shape::Prim(Type::F32 | Type::F64))
                || n.args.iter().any(|a| within(g, *a, seen))
        }
        within(self, t, &mut HashSet::new())
    }

    /// Whether the type that such values are written with has `Clone`: an object that changes, and that
    /// only one place has, is never copied.
    fn can_be_copied(&self, t: Ty) -> bool {
        let n = self.f.node(t);
        match &n.shape {
            Shape::Class(c) if !self.is_exception(c) && !self.is_shared(c) => {
                let family = self.family(c);
                family.storage != Storage::Owned || family.copy
            }
            _ => n.args.iter().all(|a| self.can_be_copied(*a)),
        }
    }

    /// Whether a failure of the program holds an object of the family.
    fn in_errors(&self, i: usize) -> bool {
        let mut seen = HashSet::new();
        let mut work: Vec<Ty> = Vec::new();
        for k in &self.kinds {
            work.extend(self.error_fields(k).iter().map(|f| self.f.fields[f]));
        }
        while let Some(t) = work.pop() {
            let n = self.f.node(t);
            work.extend(&n.args);
            if let Shape::Class(c) = &n.shape
                && !self.is_exception(c)
                && self.p.classes.contains_key(c)
                // Of an object in a pool, there is only its place.
                && !self.pooled(c)
                && seen.insert(self.family_index(c))
            {
                for m in &self.family(c).members {
                    work.extend(self.error_fields(m).iter().map(|f| self.f.fields[f]));
                }
            }
        }
        seen.contains(&i)
    }

    /// Whether the order of the objects is the one that Rust derives: by each field, from the first to
    /// the last.
    fn plain_order(&self, i: usize) -> bool {
        let family = &self.plan.families[i];
        let (Form::Struct, [class], Some(order)) =
            (family.form, &family.classes[..], self.impls.get(&(i, "order")))
        else {
            return false;
        };
        let order = crate::oracle::without_marks(order);
        let Some(order) = order.split_once("-> Ordering {\n").and_then(|(_, o)| o.split_once("\n}\n")) else {
            return false;
        };
        let mut rest = order.0.trim();
        for (at, f) in self.p.classes[class].fields.iter().enumerate() {
            let name = snake(&f.name);
            if at > 0 {
                let Some(next) = rest.strip_prefix(".then_with(|| ") else { return false };
                rest = next;
            }
            let test = [format!("self.{name}.cmp(&other.{name})"), format!("self.{name}.cmp(other.{name})")];
            let Some(next) = test.iter().find_map(|t| rest.strip_prefix(&**t)) else { return false };
            let Some(next) = (if at > 0 { next.strip_prefix(')') } else { Some(next) }) else { return false };
            rest = next;
        }
        rest.is_empty() && !self.p.classes[class].fields.is_empty()
    }

    fn type_text(&mut self, i: usize) -> String {
        let text = self.whole_type(i);
        if !self.plan.looking.contains(&i) {
            return text;
        }
        // Where its functions say how long the loans last, the type gives that a name for them.
        let name = &self.names[&i];
        let mut items: Vec<String> = vec![String::new()];
        for line in text.split_inclusive('\n') {
            if ["#[derive(", "impl ", "struct "].iter().any(|w| line.starts_with(w)) {
                items.push(String::new());
            }
            items.last_mut().expect("there is one").push_str(line);
        }
        let whole = items.into_iter().map(|item| {
            let says = item.contains("&'a ") || item.contains("<'a>");
            let (head, looks) = if says { ("impl<'a>", "<'a>") } else { ("impl", "<'_>") };
            item.replacen(&format!("struct {name} {{"), &format!("struct {name}<'a> {{"), 1)
                .replacen(&format!("impl {name} {{"), &format!("{head} {name}{looks} {{"), 1)
                .replacen(&format!(" for {name} {{"), &format!(" for {name}<'_> {{"), 1)
        });
        whole.collect()
    }

    fn whole_type(&mut self, i: usize) -> String {
        let family = self.plan.families[i].clone();
        let name = self.names[&i].clone();
        let derived = self.derives.get(&i).cloned().unwrap_or_default();
        let mut out = String::new();
        if family.form == Form::Constants {
            self.check_constants(i);
            let mut derives = vec!["Clone", "Copy", "PartialEq", "Eq"];
            if derived.contains("Hash") {
                derives.push("Hash");
            }
            if derived.contains("Ord") {
                derives.extend(["PartialOrd", "Ord"]);
            }
            let constants: Vec<String> = family
                .classes
                .iter()
                .flat_map(|c| self.p.classes[c].constants.iter().map(|k| k.name.clone()))
                .collect();
            let list: String = constants.iter().map(|c| format!("{},\n", camel(c))).collect();
            if self.in_errors(i) {
                derives.push("Debug");
            }
            out.push_str(&format!("#[derive({})]\nenum {name} {{\n{list}}}\n\n", derives.join(", ")));
            let mut own = String::new();
            if self.enum_tables.contains(&i) {
                let all: Vec<String> = constants.iter().map(|c| format!("{name}::{}", camel(c))).collect();
                own.push_str(&format!(
                    "const ALL: [{name}; {}] = [{}];\n\n",
                    constants.len(),
                    all.join(", ")
                ));
            }
            if derived.contains("name") {
                let arms: String = constants
                    .iter()
                    .map(|c| format!("{name}::{} => {},\n", camel(c), super::text::literal(c)))
                    .collect();
                let named = self.constant_named(i);
                own.push_str(&format!(
                    "fn {named}(self) -> &'static str {{\nmatch self {{\n{arms}}}\n}}\n\n"
                ));
            }
            own.push_str(&self.section(Section::Type(i)));
            if !own.is_empty() {
                out.push_str(&format!("impl {name} {{\n{own}}}\n\n"));
            }
        } else {
            // Objects that change, or are told apart by where they are, are never copied: without
            // `Clone`, rustc makes sure of it.
            let counts = family.classes.iter().any(|c| {
                let mut fields = self.p.classes[c].fields.iter();
                fields.any(|x| self.f.takes_turns(self.f.fields[&(c.clone(), x.name.clone())]))
            });
            let copied = family.storage == Storage::Value && !(counts && family.shared) || family.copy;
            let mut derives = if copied { vec!["Clone"] } else { Vec::new() };
            if family.copy {
                derives.push("Copy");
            }
            if self.in_errors(i) {
                derives.push("Debug");
            }
            let mut by_hand = String::new();
            if derived.contains("PartialEq") || derived.contains("Hash") {
                let floats = family.members.iter().any(|m| {
                    self.p.classes[m]
                        .fields
                        .iter()
                        .any(|f| self.fractions_in(self.f.fields[&(m.clone(), f.name.clone())]))
                });
                let functions = family.members.iter().any(|m| {
                    let mut fields = self.p.classes[m].fields.iter();
                    fields.any(|f| *self.f.shape(self.f.fields[&(m.clone(), f.name.clone())]) == Shape::Fn)
                });
                if functions && derived.contains("PartialEq") {
                    by_hand.push_str(&self.enum_equality(&name, &family.members, false));
                } else if floats && !derived.contains("Hash") {
                    derives.push("PartialEq");
                } else if floats && family.form == Form::Struct {
                    // Every number is equal to itself, and 0.0 is not -0.0.
                    let fields = self.p.classes[&family.members[0]].fields.clone();
                    let mut tests = Vec::new();
                    let mut hashes = String::new();
                    for f in &fields {
                        let t = self.f.fields[&(family.members[0].clone(), f.name.clone())];
                        let rust = snake(&f.name);
                        let bits = if matches!(self.f.shape(t), Shape::Prim(Type::F32 | Type::F64))
                            && !self.f.null(t)
                        {
                            ".to_bits()"
                        } else {
                            ""
                        };
                        tests.push(format!("self.{rust}{bits} == other.{rust}{bits}"));
                        hashes.push_str(&format!("self.{rust}{bits}.hash(state);\n"));
                    }
                    by_hand.push_str(&format!("impl PartialEq for {name} {{\nfn eq(&self, other: &{name}) -> bool {{\n{}\n}}\n}}\n\nimpl Eq for {name} {{}}\n\n", tests.join(" && ")));
                    if derived.contains("Hash") {
                        by_hand.push_str(&format!("impl Hash for {name} {{\nfn hash<H: Hasher>(&self, state: &mut H) {{\n{hashes}}}\n}}\n\n"));
                    }
                } else if floats && family.form == Form::Enum {
                    by_hand.push_str(&self.enum_equality(&name, &family.members, derived.contains("Hash")));
                } else {
                    derives.extend(["PartialEq", "Eq"]);
                    if derived.contains("Hash") {
                        match self.hash_by_hand(&name, &family.members, family.form) {
                            Some(hash) => by_hand.push_str(&hash),
                            None => derives.push("Hash"),
                        }
                    }
                }
            }
            if derived.contains("same") || derived.contains("same Hash") {
                by_hand.push_str(&format!("impl PartialEq for {name} {{\n/// Each is equal to itself only.\nfn eq(&self, other: &{name}) -> bool {{\nptr::eq(self, other)\n}}\n}}\n\nimpl Eq for {name} {{}}\n\n"));
            }
            if derived.contains("same Hash") {
                by_hand.push_str(&format!("impl Hash for {name} {{\nfn hash<H: Hasher>(&self, state: &mut H) {{\nptr::hash(self, state);\n}}\n}}\n\n"));
            }
            let equal = derives.contains(&"Eq");
            if self.plain_order(i) && (equal || !self.impls.contains_key(&(i, "equal"))) {
                self.impls.remove(&(i, "order"));
                derives.extend(if equal {
                    &["PartialOrd", "Ord"][..]
                } else {
                    &["PartialEq", "Eq", "PartialOrd", "Ord"]
                });
            } else if self.impls.contains_key(&(i, "order"))
                && !self.impls.contains_key(&(i, "equal"))
                && !(equal || derived.contains("same") || derived.contains("same Hash"))
            {
                by_hand.push_str(&format!("impl PartialEq for {name} {{\nfn eq(&self, other: &{name}) -> bool {{\nself.cmp(other) == Ordering::Equal\n}}\n}}\n\nimpl Eq for {name} {{}}\n\n"));
            }
            let derives = match &derives[..] {
                [] => String::new(),
                _ => format!("#[derive({})]\n", derives.join(", ")),
            };
            let mut parts = String::new();
            match family.form {
                Form::Enum => {
                    out.push_str(&format!("{derives}enum {name} {{\n"));
                    for m in &family.members {
                        let fields: Vec<String> =
                            lineage(self.p, m).iter().flat_map(|c| self.fields_text(c, None)).collect();
                        let variant = self.variant(m);
                        if fields.is_empty() {
                            out.push_str(&format!("{variant},\n"));
                        } else if family.parts {
                            let part = self.part_name(m);
                            out.push_str(&format!("{variant}({part}),\n"));
                            parts.push_str(&struct_text(&derives, &part, &fields));
                        } else {
                            out.push_str(&format!("{},\n", self.braced(m, &variant, &fields)));
                        }
                    }
                    out.push_str("}\n\n");
                    out.push_str(&parts);
                }
                _ => {
                    let flat = family.form == Form::Flat;
                    let mut fields: Vec<String> = Vec::new();
                    if flat {
                        fields.push(format!("kind: {name}Kind"));
                    }
                    for c in &self.from_above(&family.classes) {
                        for f in self.fields_text(c, Some(false)) {
                            if !fields.contains(&f) {
                                fields.push(f);
                            }
                        }
                    }
                    if fields.is_empty() {
                        out.push_str(&format!("{derives}struct {name};\n\n"));
                    } else {
                        let list: String = fields.iter().map(|f| format!("{f},\n")).collect();
                        out.push_str(&format!("{derives}struct {name} {{\n{list}}}\n\n"));
                    }
                    if flat {
                        let equal = if derived.contains("kind PartialEq") || derived.contains("PartialEq") {
                            if derived.contains("Hash") { ", PartialEq, Eq, Hash" } else { ", PartialEq, Eq" }
                        } else {
                            ""
                        };
                        let mut list = String::new();
                        let mut own_parts = Vec::new();
                        let mut copy = true;
                        for m in &family.members {
                            let held: Vec<String> = lineage(self.p, m)
                                .iter()
                                .flat_map(|c| self.fields_text(c, Some(true)))
                                .collect();
                            copy &= self
                                .plan
                                .held(self.p, m)
                                .iter()
                                .all(|x| self.is_copy(self.f.fields[x]) && !self.plan.boxed.contains(x));
                            if family.parts && !held.is_empty() {
                                let part = self.part_name(m);
                                list.push_str(&format!("{}({part}),\n", self.variant(m)));
                                own_parts.push((part, held));
                            } else {
                                list.push_str(&format!("{},\n", self.braced(m, &self.variant(m), &held)));
                            }
                        }
                        let copied = family.members.iter().all(|m| {
                            self.plan.held(self.p, m).iter().all(|x| self.can_be_copied(self.f.fields[x]))
                        });
                        let mut derives: Vec<&str> = Vec::new();
                        derives.extend(copied.then_some("Clone"));
                        derives.extend(copy.then_some("Copy"));
                        derives.extend(equal.split(", ").filter(|x| !x.is_empty()));
                        let derives = match &derives[..] {
                            [] => String::new(),
                            _ => format!("#[derive({})]\n", derives.join(", ")),
                        };
                        out.push_str(&format!("{derives}enum {name}Kind {{\n{list}}}\n\n"));
                        for (part, held) in own_parts {
                            out.push_str(&struct_text(&derives, &part, &held));
                        }
                    }
                }
            }
            let mut own = String::new();
            let functions = self.section(Section::Type(i));
            // Functions that do not run on an object are the type's even where objects are indices.
            if family.storage == Storage::Pooled {
                let (on, off): (Vec<String>, Vec<String>) = self
                    .written
                    .iter()
                    .filter(|(k, _)| k.0 == Section::Type(i))
                    .map(|(_, t)| t.clone())
                    .partition(|t| {
                        t.split(')').next().is_some_and(|h| h.contains("(self"))
                            && !t.starts_with("fn class_name")
                            && !t.starts_with("fn short_name")
                    });
                own.push_str(&off.join("\n"));
                if !own.is_empty() {
                    out.push_str(&format!("impl {name} {{\n{own}}}\n\n"));
                }
                if !on.is_empty() {
                    let id = self.id_name(&name);
                    out.push_str(&format!("impl {id} {{\n{}}}\n\n", on.join("\n")));
                }
            } else {
                own.push_str(&functions);
                if !own.is_empty() {
                    out.push_str(&format!("impl {name} {{\n{own}}}\n\n"));
                }
            }
            out.push_str(&by_hand);
        }
        for ((_, _), text) in self.impls.iter().filter(|((j, _), _)| *j == i) {
            out.push_str(text);
            out.push('\n');
        }
        out
    }

    /// Equality, and hashing, of an enum with numbers whose bits are what counts.
    fn enum_equality(&mut self, name: &str, members: &[String], hash: bool) -> String {
        let (mut equal, mut hashes) = (String::new(), String::new());
        for m in members {
            let head = format!("{name}::{}", self.variant(m));
            let (mut a, mut b, mut tests, mut hashed) = (Vec::new(), Vec::new(), Vec::new(), String::new());
            let mut fields = Vec::new();
            for c in lineage(self.p, m) {
                fields.extend(self.p.classes[&c].fields.iter().map(|f| (c.clone(), f.name.clone())));
            }
            for (i, (c, f)) in fields.iter().enumerate() {
                let t = self.f.fields[&(c.clone(), f.clone())];
                let rust = snake(f);
                let n = if fields.len() > 1 { i.to_string() } else { String::new() };
                let float = matches!(self.f.shape(t), Shape::Prim(Type::F32 | Type::F64));
                let bits = if float && !self.f.null(t) { ".to_bits()" } else { "" };
                a.push(format!("{rust}: a{n}"));
                b.push(format!("{rust}: b{n}"));
                tests.push(match self.f.shape(t) {
                    Shape::Fn => format!("Rc::ptr_eq(a{n}, b{n})"),
                    _ => format!("a{n}{bits} == b{n}{bits}"),
                });
                hashed.push_str(&format!("a{n}{bits}.hash(state);\n"));
            }
            let (left, right) = (self.braced(m, &head, &a), self.braced(m, &head, &b));
            let tests = if tests.is_empty() { "true".to_string() } else { tests.join(" && ") };
            equal.push_str(&format!("({left}, {right}) => {tests},\n"));
            hashes.push_str(&format!("{left} => {{\n{hashed}}}\n"));
        }
        let mut out = format!(
            "impl PartialEq for {name} {{\nfn eq(&self, other: &{name}) -> bool {{\nmatch (self, other) {{\n{equal}_ => false,\n}}\n}}\n}}\n\nimpl Eq for {name} {{}}\n\n"
        );
        if hash {
            out.push_str(&format!("impl Hash for {name} {{\nfn hash<H: Hasher>(&self, state: &mut H) {{\nmatch self {{\n{hashes}}}\n}}\n}}\n\n"));
        }
        out
    }

    /// `Hash` for what holds maps or sets that have no order, and so no hash of their own: how many
    /// things are in them says enough. None where the derived one will do.
    fn hash_by_hand(&mut self, name: &str, members: &[String], form: Form) -> Option<String> {
        if !matches!(form, Form::Enum | Form::Struct) {
            return None;
        }
        let (mut arms, mut unordered) = (Vec::new(), false);
        for m in members {
            let mut names = Vec::new();
            let mut hashed = String::new();
            for c in lineage(self.p, m) {
                for f in self.p.classes[&c].fields.iter().map(|f| f.name.clone()).collect::<Vec<_>>() {
                    let t = self.f.fields[&(c.clone(), f.clone())];
                    let counted = matches!(self.f.shape(t), Shape::Map | Shape::Set)
                        && !self.f.null(t)
                        && self.map_kind(t) != MapKind::Tree;
                    unordered |= counted;
                    let rust = self.field_name(&c, &f);
                    let of = if form == Form::Struct { "self." } else { "" };
                    let size = if counted { ".len()" } else { "" };
                    hashed.push_str(&format!("{of}{rust}{size}.hash(state);\n"));
                    names.push(rust);
                }
            }
            if form == Form::Struct {
                arms.push(hashed);
                continue;
            }
            let head = format!("{name}::{}", self.variant(m));
            arms.push(match names.is_empty() {
                true => format!("{head} => {{}}\n"),
                false => format!("{} => {{\n{hashed}}}\n", self.braced(m, &head, &names)),
            });
        }
        let mut body = arms.concat();
        if form == Form::Enum {
            body = format!("std::mem::discriminant(self).hash(state);\nmatch self {{\n{body}}}\n");
        }
        unordered.then(|| {
            format!("impl Hash for {name} {{\nfn hash<H: Hasher>(&self, state: &mut H) {{\n{body}}}\n}}\n\n")
        })
    }

    /// The declarations of the class's fields: all, or only those that the kind holds or does not.
    fn fields_text(&mut self, class: &str, held: Option<bool>) -> Vec<String> {
        let mut out = Vec::new();
        for f in self.p.classes[class].fields.clone() {
            if held.is_some_and(|held| held != self.varied(class, &f.name)) {
                continue;
            }
            let (t, null) = self.repr_of_field(class, &f.name);
            if self.plan.lends(class, &f.name) {
                let ty = super::lasting::named(&self.param_ty_as(t, null, false));
                out.push(format!("{}: {ty}", self.field_name(class, &f.name)));
                continue;
            }
            let mut ty = self.ty_with(t, false).replace("<'_>", "<'a>");
            if self.field_boxed(class, &f.name) {
                ty = format!("{}<{ty}>", self.pointer_to(t));
            }
            let ty = if null { format!("Option<{ty}>") } else { ty };
            out.push(format!("{}: {ty}", self.field_name(class, &f.name)));
        }
        out
    }

    /// A static that another one is made of is used too.
    fn use_what_statics_need(&mut self) {
        for s in self.p.statics.iter().rev() {
            if s.ty == Type::Void || self.statics_used.contains(&(s.class.clone(), s.name.clone())) {
                let mut see = |e: &Expr| {
                    if let ExprKind::Static { class, name } = &e.kind {
                        self.statics_used.insert((class.clone(), name.clone()));
                    }
                };
                s.init.iter().for_each(|e| walk_expr(e, &mut see, &mut |_| {}));
            }
        }
    }

    /// The statics that the program changes, or that are not plain constants: `(name, type, value)`;
    /// and what gives some of them their value once the world is there.
    pub(super) fn statics(&mut self) -> (String, Vec<Shared>, Vec<Later>) {
        let mut constants = String::new();
        let mut fields = Vec::new();
        let mut after = Vec::new();
        self.use_what_statics_need();
        // The code that runs before the static at hand has its value, and the classes that it is of.
        let mut earlier: Vec<Stmt> = Vec::new();
        let mut begun: Vec<String> = Vec::new();
        for s in self.p.statics.clone() {
            let key = (s.class.clone(), s.name.clone());
            if !self.statics_used.contains(&key) && s.ty != Type::Void {
                continue;
            }
            let ty = self.f.statics[&key];
            let method = (s.class.clone(), format!("static {}", s.name));
            self.start(&method);
            self.group = method.clone();
            if s.ty == Type::Void {
                let run = Stmt { line: 0, kind: StmtKind::Expr(s.init.clone().expect("code has a value")) };
                after.push(Later {
                    of: None,
                    code: self.stmts(std::slice::from_ref(&run), &Tail::None),
                    still: false,
                });
                earlier.push(run);
                begun.push(s.class.clone());
                continue;
            }
            // As soon as other code looks at a class, all of its statics get their values.
            let own = begun.iter().any(|c| *c == s.class || self.p.extends(&s.class, c));
            let touched = own && self.plan.touches.touched(self.p, &earlier, &key);
            let name = self.static_name(&s.class, &s.name);
            if let Some(array) = self.constant(&s.class, &s.name) {
                let init = s.init.as_ref().expect("a constant has a value");
                if touched && !s.is_final {
                    let of = self.p.classes.get(&s.class).map_or(s.class.as_str(), |c| c.short.as_str());
                    self.error(format!("`{of}.{}`, which is read before it has its value", s.name));
                }
                let name = shout(&name);
                if let ExprKind::Op(_, args) = &init.kind
                    && matches!(&s.ty, Type::Lib(of) if of == "Pattern")
                {
                    let code = self.made_regex(&args[0], self.f.wide(self.f.arg(ty, 0)));
                    constants
                        .push_str(&format!("static {name}: LazyLock<Regex> = LazyLock::new(|| {code});\n"));
                    continue;
                }
                if array {
                    let (code, ty) = self.constant_table(init, ty);
                    constants.push_str(&format!("const {name}: {ty} = {code};\n"));
                } else {
                    let code = self.own(init, ty);
                    let ty = self.ty(ty).replace("&'static str", "&str");
                    constants.push_str(&format!("const {name}: {ty} = {code};\n"));
                }
                continue;
            }
            let null = self.f.null(ty);
            let shown = self.ty(ty);
            let name = match self.held_static(&s.class, &s.name) {
                None => self.shared_place(&s.class, &s.name),
                Some(_) => name,
            };
            if let Some(held) = self.held_static(&s.class, &s.name) {
                let init = s.init.as_ref().expect("it has a value");
                self.top = true;
                let code = self.own(init, ty);
                self.top = false;
                let pre = std::mem::take(&mut self.pre);
                if self.d.world.get(&method).is_some_and(|l| *l > 0)
                    || touched
                    || code.contains('?')
                    || pre.contains('?')
                {
                    self.d.changed |= self.d.worked_out.insert(key);
                    continue;
                }
                let name = shout(&name);
                constants.push_str(&match held {
                    Held::Written => format!("static {name}: {shown} = {code};\n"),
                    Held::WorkedOut if pre.is_empty() => {
                        format!("static {name}: LazyLock<{shown}> = LazyLock::new(|| {code});\n")
                    }
                    Held::WorkedOut => {
                        format!("static {name}: LazyLock<{shown}> = LazyLock::new(|| {{\n{pre}{code}\n}});\n")
                    }
                });
                continue;
            }
            let empty = self.empty_place(ty, null);
            let Some(init) = &s.init else {
                fields.push((name, shown, empty));
                continue;
            };
            self.top = true;
            let code = self.own(init, ty);
            self.top = false;
            let pre = std::mem::take(&mut self.pre);
            let plain = pre.is_empty() && self.d.world.get(&method).is_none_or(|l| *l == 0);
            if plain && !touched {
                fields.push((name, shown, code));
            } else {
                if !plain {
                    earlier.push(Stmt { line: 0, kind: StmtKind::Expr(init.clone()) });
                    begun.push(s.class.clone());
                }
                let of = pre.is_empty().then(|| (name.clone(), code.clone()));
                let still = !touched && self.is_still(init);
                after.push(Later { of, code: format!("{pre}world.{name} = {code};\n"), still });
                fields.push((name, shown, empty));
            }
        }
        (constants, fields, after)
    }

    /// Whether the value only takes texts, numbers and patterns that stay as they are, and nothing of the
    /// program runs for it.
    fn is_still(&self, init: &Expr) -> bool {
        let mut still = true;
        let mut see = |e: &Expr| match &e.kind {
            ExprKind::Static { class, name } => {
                let one = self.p.statics.iter().find(|s| s.class == *class && s.name == *name);
                let plain = matches!(&e.ty, Type::Lib(of) if of == "Pattern")
                    || matches!(e.ty, Type::Str)
                    || e.ty.is_prim();
                still &= plain && one.is_some_and(|s| s.is_final);
            }
            ExprKind::Call { .. } | ExprKind::New { .. } => still = false,
            _ => {}
        };
        walk_expr(init, &mut see, &mut |_| {});
        still
    }

    /// The structs of the parts of what the program shares, by their names, and its fields with one for
    /// each part.
    fn in_parts(&self, fields: Vec<Shared>) -> (BTreeMap<String, String>, Vec<Shared>) {
        let mut parts: BTreeMap<String, String> = BTreeMap::new();
        let mut out: Vec<Shared> = Vec::new();
        for (name, ty, value) in fields {
            let Some((part, own)) = name.split_once('.') else {
                out.push((name, ty, value));
                continue;
            };
            let of = &self.share_types[part];
            let i = out.iter().position(|(n, ..)| n == part).unwrap_or_else(|| {
                out.push((part.to_string(), of.clone(), format!("{of} {{\n")));
                out.len() - 1
            });
            out[i].2.push_str(&format!("{own}: {value},\n"));
            let fields = parts.entry(of.clone()).or_insert_with(|| format!("struct {of} {{\n"));
            fields.push_str(&format!("{own}: {ty},\n"));
        }
        parts.values_mut().for_each(|part| part.push_str("}\n\n"));
        for (_, ty, value) in out.iter_mut().filter(|(_, ty, _)| parts.contains_key(ty)) {
            debug_assert!(value.starts_with(&**ty));
            value.push('}');
        }
        (parts, out)
    }

    pub fn assemble(&mut self) -> String {
        let (constants, statics, after) = self.statics();
        let (first, statics, after) =
            before_the_world(statics, after, self.main.as_ref().map_or("", |m| &m.0));
        let (parts, statics) = self.in_parts(statics);
        let mut order: Vec<usize> = (0..self.plan.families.len()).collect();
        order.retain(|i| self.names.get(i).is_none_or(|n| !parts.contains_key(n)));
        order.sort_by_key(|i| {
            let f = &self.plan.families[*i];
            f.members.iter().chain([&f.name]).map(|m| self.p.classes[m].order()).min()
        });
        let free = self.section(Section::Free);
        let (main, fails) = self.main.clone().expect("the program has a main function");
        // A type is there if what is written names it.
        let mut texts: BTreeMap<usize, String> = BTreeMap::new();
        let mut named: HashSet<String> = HashSet::new();
        let list = statics.iter().flat_map(|(_, ty, code)| [ty, code]);
        [&free, &main, &constants, &after, &first]
            .into_iter()
            .chain(list)
            .for_each(|t| words(t).for_each(|w| _ = named.get_or_insert_with(w, str::to_string)));
        loop {
            let mut found = Vec::new();
            for i in &order {
                if texts.contains_key(i)
                    || self.plan.families[*i].members.is_empty()
                    || self.is_exception(&self.plan.families[*i].name.clone())
                {
                    continue;
                }
                let name = self.names[i].clone();
                let has = !self.section(Section::Type(*i)).is_empty()
                    || self.pools.contains_key(&name)
                    || named.contains(&name);
                if has {
                    found.push(*i);
                }
            }
            if found.is_empty() {
                break;
            }
            for i in found {
                let text = self.type_text(i);
                words(&text).for_each(|w| _ = named.get_or_insert_with(w, str::to_string));
                texts.insert(i, text);
            }
        }
        let mut code = self.command_struct(&format!(
            "{free}{main}{}",
            texts.values().map(String::as_str).collect::<String>()
        ));
        if !constants.is_empty() {
            code.push_str(&constants);
            code.push('\n');
        }
        let world = !self.pools.is_empty() || !statics.is_empty();
        if world {
            code.push_str("/// Everything that the functions of the program share.\nstruct World {\n");
            for (ty, name) in &self.pools {
                code.push_str(&format!("{name}: Vec<{ty}>,\n"));
            }
            for (name, ty, _) in &statics {
                code.push_str(&format!("{name}: {ty},\n"));
            }
            code.push_str("}\n\n");
            parts.values().for_each(|part| code.push_str(part));
        }
        for ty in
            self.pools.keys().filter(|t| !self.names.values().any(|n| n == *t)).cloned().collect::<Vec<_>>()
        {
            let id = self.id_type(&ty);
            code.push_str(&id);
        }
        for i in &order {
            if let Some(t) = texts.get(i) {
                let id = self.id_type(&self.names[i].clone());
                code.push_str(&id);
                code.push_str(t);
            }
        }
        code.push_str(&self.queue_types());
        if self.helpers.contains("Error") || !self.kinds.is_empty() {
            let rest = format!("{code}{free}{main}");
            let error = self.error_types(&rest);
            code.push_str(&error);
        }
        code = self.shown_ids(code);
        code.push_str(&free);
        code.push('\n');
        if self.asks {
            code.push_str(&self.resource_function());
        }
        let mut start = String::new();
        if self.buffered {
            self.helpers.extend(["output", "print", "println", "eprint", "eprintln", "exit_with"]);
            start.push_str("let _flush = Flush;\n");
        }
        if world && (mentions(&main, "world") || !after.is_empty()) {
            start.push_str(&first);
            start.push_str("let world = &mut World {\n");
            for name in self.pools.values() {
                start.push_str(&format!("{name}: Vec::new(),\n"));
            }
            for (name, _, value) in &statics {
                let short = if name == value { String::new() } else { format!("{name}: ") };
                start.push_str(&format!("{short}{value},\n"));
            }
            start.push_str("};\n");
            start.push_str(&after);
        }
        if fails {
            let main = main.trim_end();
            let error = self.error_type();
            code.push_str(&format!("fn main() -> Result<(), {error}> {{\n{start}{main}\n}}\n"));
        } else {
            code.push_str(&format!("fn main() {{\n{start}{main}}}\n"));
        }
        if code.contains("thread::scope") || code.contains("rayon::") {
            // Several threads can have it at once.
            code = super::ops::replace_word(&code, "Rc", "Arc");
        }
        if code.contains(ATOMIC_ORDER) && mentions(&code.replace(ATOMIC_ORDER, ""), "Ordering") {
            // The one of comparisons goes by that name.
            code = code.replace(ATOMIC_ORDER, &format!("atomic::{ATOMIC_ORDER}"));
        }
        let (uses, helpers) = {
            let words = Words::of(&code);
            let uses = self.uses(&code, &words);
            let helpers = crate::support::names(&self.helpers).into_iter().filter(|h| words.has(h));
            (uses, helpers.collect::<Vec<_>>())
        };
        let code = super::hidden::by_whole_names(code, &helpers);
        format!("{uses}{code}")
    }

    /// The types with a text for the places in pools that others show for themselves.
    fn shown_ids(&self, mut code: String) -> String {
        let ids: Vec<&String> = {
            let shown = code.split("\n\n").filter(|item| {
                let derives = item.split_once("#[derive(").and_then(|i| i.1.split_once(')'));
                derives.is_some_and(|i| i.0.contains("Debug"))
            });
            let shown: HashSet<&str> = shown.flat_map(words).collect();
            self.ids.values().filter(|id| shown.contains(id.as_str())).collect()
        };
        for id in ids {
            let plain = format!("({ID_DERIVES})]\nstruct {id}(usize);");
            code = code.replacen(&plain, &plain.replacen(')', ", Debug)", 1), 1);
        }
        code
    }

    /// What the program names from elsewhere.
    fn uses(&mut self, code: &str, words: &Words) -> String {
        let mut out = String::new();
        let mut collections = Vec::new();
        for c in ["BTreeMap", "BTreeSet", "BinaryHeap", "HashMap", "HashSet", "VecDeque"] {
            if words.has(c) {
                collections.push(c);
            }
        }
        let list = |v: &[&str]| if v.len() == 1 { v[0].to_string() } else { format!("{{{}}}", v.join(", ")) };
        if words.has("ControlFlow") {
            out.push_str("use std::ops::ControlFlow;\n");
        }
        let compared = words.has("Ordering") && mentions(&code.replace(ATOMIC_ORDER, ""), "Ordering");
        if compared || words.has("Reverse") {
            let v = ["Ordering", "Reverse"].into_iter().filter(|w| *w == "Reverse" || compared);
            let v: Vec<&str> = v.filter(|w| words.has(w)).collect();
            out.push_str(&format!("use std::cmp::{};\n", list(&v)));
        }
        if words.has("Infallible") {
            out.push_str("use std::convert::Infallible;\n");
        }
        if !collections.is_empty() {
            out.push_str(&format!("use std::collections::{};\n", list(&collections)));
        }
        let linked: Vec<&str> = ["IndexMap", "IndexSet"].into_iter().filter(|c| words.has(c)).collect();
        if !linked.is_empty() {
            out.insert_str(0, &format!("use indexmap::{};\n", list(&linked)));
        }
        if code.contains("#[derive(Parser)]") {
            out.push_str("use clap::Parser;\n");
        }
        if self.itertools {
            out.push_str("use itertools::Itertools;\n");
        }
        let format = code.contains("fmt::");
        let write = code.split("write!(").skip(1).any(|rest| !rest.starts_with("f,"))
            || code.contains("f.write_char(");
        match (format, write) {
            (true, true) => out.push_str("use std::fmt::{self, Write};\n"),
            (true, false) => out.push_str("use std::fmt;\n"),
            (false, true) => out.push_str("use std::fmt::Write;\n"),
            _ => {}
        }
        if code.contains(".write_all(") || code.contains("stdout().flush()") {
            let bare = !write && !words.has("Write");
            out.push_str(if bare { "use std::io::Write;\n" } else { "use std::io::Write as _;\n" });
        }
        if code.contains("H: Hasher") {
            out.push_str("use std::hash::{Hash, Hasher};\n");
        }
        if code.contains("Bound::Excluded") || code.contains("Bound::Included") {
            out.push_str("use std::ops::Bound;\n");
        }
        if words.has("panic_any") {
            out.push_str("use std::panic::panic_any;\n");
        }
        if code.contains("ptr::") {
            out.push_str("use std::ptr;\n");
        }
        if words.has("Rc") {
            out.push_str("use std::rc::Rc;\n");
        }
        let own = code.contains(&format!("atomic::{ATOMIC_ORDER}"));
        let order = code.contains(ATOMIC_ORDER).then_some(if own { "self" } else { "Ordering" });
        let atomics = ["AtomicBool", "AtomicI32", "AtomicI64"].into_iter().filter(|c| words.has(c));
        let mut atomics: Vec<&str> = atomics.chain(order).collect();
        atomics.sort_by_key(|n| *n != "self");
        if !atomics.is_empty() {
            out.push_str(&format!("use std::sync::atomic::{};\n", list(&atomics)));
        }
        let shared: Vec<&str> =
            ["Arc", "Condvar", "LazyLock", "Mutex"].into_iter().filter(|w| words.has(w)).collect();
        if !shared.is_empty() {
            out.push_str(&format!("use std::sync::{};\n", list(&shared)));
        }
        if code.contains("thread::") {
            out.push_str("use std::thread;\n");
        }
        if mentions(code, "Duration")
            && !["struct", "enum", "trait"].iter().any(|w| code.contains(&format!("{w} Duration ")))
        {
            out.push_str("use std::time::Duration;\n");
        }
        if code.contains("fs::") {
            out.push_str("use std::fs;\n");
        }
        for (named, of) in
            [("ToPrimitive", ".to_f64()"), ("Signed", ".abs()")].into_iter().filter(|_| words.has("BigInt"))
        {
            if code.contains(of) {
                out = format!("use num_traits::{named};\n{out}");
            }
        }
        if code.contains(".mod_floor(") || code.contains("Integer::gcd(") {
            out = format!("use num_integer::Integer;\n{out}");
        }
        if ["nfc", "nfd", "nfkc", "nfkd"].iter().any(|form| code.contains(&format!(".{form}()."))) {
            out = format!("use unicode_normalization::UnicodeNormalization;\n{out}");
        }
        out = crate::digests::uses(|name| words.has(name), code) + &out;
        if mentions(code, "Uuid") && self.f.uses_library("Uuid") {
            out = format!("use uuid::Uuid;\n{out}");
        }
        if words.has("BigInt") {
            out = format!("use num_bigint::BigInt;\n{out}");
        }
        let patterns: Vec<&str> =
            ["Captures", "Match", "Regex"].into_iter().filter(|w| words.has(w)).collect();
        if self.f.uses_library("Pattern") && !patterns.is_empty() {
            let of = if self.f.fancy { "fancy_regex" } else { "regex" };
            out = format!("use {of}::{};\n{out}", list(&patterns));
        }
        if code.contains("Lines<") {
            out.push_str("use std::str::Lines;\n");
        }
        let paths: Vec<&str> = ["MAIN_SEPARATOR_STR", "Path", "PathBuf"]
            .into_iter()
            .filter(|w| words.has(w) && (self.f.uses_library("Path") || w.starts_with("MAIN")))
            .collect();
        if !paths.is_empty() {
            out.push_str(&format!("use std::path::{};\n", list(&paths)));
        }
        if self.f.uses_library("Json") && words.has("Value") {
            out = format!("use serde_json::Value;\n{out}");
        }
        for name in crate::support::names(&self.helpers) {
            if self.like_helpers.contains(name) {
                self.d.changed |= self.d.clashing.insert(name.to_string());
            }
        }
        let names: Vec<&str> = crate::support::names(&self.helpers)
            .into_iter()
            .filter(|n| used(code, words, n))
            .map(|n| n.trim_end_matches('!'))
            .collect();
        if !names.is_empty() {
            out = format!("mod support;\n\n{out}use support::{};\n", list(&names));
        }
        if !out.is_empty() {
            out.push('\n');
        }
        out
    }
}

/// In which order threads see what happens to a number that they share: in one.
pub const ATOMIC_ORDER: &str = "Ordering::SeqCst";

/// The code without the mark in front of it.
pub fn bare(code: &str) -> &str {
    code.strip_prefix("/*~").and_then(|c| c.split_once("~*/")).map_or(code, |(_, c)| c)
}

/// Whether the code names a helper: a macro is followed by `!`, and a trait by its methods.
fn used(code: &str, words: &Words, name: &str) -> bool {
    match name {
        "HashCode" => code.contains("HashCode") || code.contains(".hash_code()"),
        _ => words.has(name),
    }
}

/// The class that has the field, for one that may inherit it.
pub fn owner_of<'a>(p: &'a Closed, class: &'a str, field: &str) -> &'a str {
    p.declaring(class, field).unwrap_or(class)
}

fn classes_above(p: &Closed, class: &str) -> usize {
    p.supers(class).filter(|s| p.classes.contains_key(*s)).map(|s| 1 + classes_above(p, s)).max().unwrap_or(0)
}

/// Whether `e` reads the object's own field.
fn reads_field(e: &Expr, name: &str) -> bool {
    let mut found = false;
    walk_expr(
        e,
        &mut |e| {
            if let ExprKind::Field { obj, name: n, .. } = &e.kind {
                found |= n == name && matches!(obj.kind, ExprKind::This);
            }
        },
        &mut |_| {},
    );
    found
}

/// The class and those it extends, the highest first.
pub fn lineage(p: &Closed, class: &str) -> Vec<String> {
    let mut out = Vec::new();
    for s in p.supers(class) {
        for c in lineage(p, s) {
            if !out.contains(&c) {
                out.push(c);
            }
        }
    }
    out.push(class.to_string());
    out
}

/// The fields that parts of a pattern give names, `age` or `age: age2`.
fn lent(parts: &[String]) -> Vec<String> {
    parts.iter().map(|p| p.split(':').next().unwrap_or(p).to_string()).collect()
}

/// A struct with the fields, which has the same `derives` as what it is a part of.
fn struct_text(derives: &str, name: &str, fields: &[String]) -> String {
    format!("{derives}struct {name} {{\n{},\n}}\n\n", fields.join(",\n"))
}

/// The marker of a method that is left open, which is all of its body then.
fn left_open(body: &[Stmt]) -> Option<&Expr> {
    match body {
        [Stmt { kind: StmtKind::Expr(e), .. }] => crate::left::marker(e).map(|_| e),
        _ => None,
    }
}
