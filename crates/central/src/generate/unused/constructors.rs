//! A constructor that only puts what it is given into fields is said where it is called, by the names of
//! the fields: `Buff { name, speed: row.int("Speed")?, .. }` for `Buff::new(name, row.int("Speed")?, ..)`.
//! So is a method that gives its object with other values in some of the fields:
//! `Config { wait, speed, ..Default::default() }` for `Config::new(wait).with_speed(speed)`.

use super::super::edits::{At, Edits, at};
use super::super::syntax::{all_times, arguments, bare, is_name, parsed, renamed, still, times};
use super::{Call, Function, Helpers, LOUD, Program, QUIET, called};
use crate::visit::{self, Visit};
use hashbrown::{HashMap, HashSet};
use quote::ToTokens;
use syn::{Expr, FnArg, Pat, Stmt};

/// How many values nobody tells apart by their order.
const MANY: usize = 8;

/// The same where the constructor has nothing to add to them.
const PLAIN: usize = 4;

/// How many lines all the objects can take that are made with names, if there are several places.
const LINES: usize = 80;

/// The program without such functions, and those that are not as they were. Those of `refused` stay.
pub(super) fn constructors(
    text: &str,
    helpers: &Helpers,
    refused: &HashSet<String>,
) -> Option<(String, HashSet<String>)> {
    let file = parsed(text)?;
    let program = Program::new(&file, helpers);
    let (calls, named) = called(&program, &file);
    let mut heads = Heads::default();
    file.items.iter().for_each(|i| heads.visit_item(i));
    let stays = |i: usize| refused.contains(&program.functions[i].key());
    let fits = |c: &&Call| !stays(c.within) && !heads.found.contains(&c.at.start);
    let mut gone: Vec<(&Call, Vec<Place>)> = Vec::new();
    let mut makers: Vec<Option<Maker>> = Vec::new();
    for (i, f) in program.functions.iter().enumerate() {
        makers.push(if stays(i) || f.of_trait || f.of.is_empty() { None } else { Maker::of(f) });
    }
    let gives_on = |c: &Call| makers[c.to].as_ref().is_some_and(|m| m.me.is_some());
    // Where an object is made only for such a method.
    let bases: HashSet<At> =
        calls.iter().filter(|c| gives_on(c)).filter_map(|c| c.on).map(|on| at(bare(on))).collect();
    for (i, maker) in makers.iter().enumerate() {
        let Some(maker) = maker else { continue };
        let here: Vec<&Call> = calls.iter().filter(|c| c.to == i && c.within != i).collect();
        if maker.me.is_some() {
            // Where there is only the one call, or nobody else has the object, there is no need for it.
            let name = program.functions[i].sig.ident.to_string();
            let common = QUIET.contains(&&*name) || LOUD.contains(&&*name);
            let alone = here.len() == 1;
            let here = here.into_iter().filter(|c| c.sure || !common).filter(fits);
            let here = here.filter(|c| alone || c.on.is_some_and(|on| program.is_new(on, &c.of)));
            gone.extend(here.filter_map(|c| Some((c, maker.places(c, &program)?))));
            continue;
        }
        let begins = !here.is_empty() && here.iter().all(|c| bases.contains(&c.at));
        let short = maker.params.len() >= PLAIN && here.len() * maker.fields.len() <= LINES;
        // One that says something of its own is worth a name.
        let given = maker.fields.iter().all(|(_, v)| matches!(v, Value::Given(..)));
        let once = here.len() == 1 && (maker.plain || given || maker.params.len() >= MANY);
        let worth = begins || once || maker.plain && short;
        if named.contains(&i) || !worth || !here.iter().all(fits) {
            continue;
        }
        let places: Option<Vec<_>> = here.iter().map(|c| maker.places(c, &program)).collect();
        gone.extend(here.into_iter().zip(places.into_iter().flatten()));
    }
    let mut edits = Edits::new(text);
    let mut done: HashMap<usize, usize> = HashMap::new();
    let mut within: HashSet<usize> = HashSet::new();
    // One in the values of another comes first.
    gone.sort_by_key(|(c, ..)| (std::cmp::Reverse(c.at.start), c.at.end));
    for (c, places) in gone {
        if let Some(said) = makers[c.to].as_ref().and_then(|m| m.said(c, places, &program, &edits)) {
            edits.instead(c.at.clone(), said);
            *done.entry(c.to).or_default() += 1;
            within.insert(c.within);
        }
    }
    if done.is_empty() {
        return None;
    }
    let all = |i: usize| calls.iter().filter(|c| c.to == i).count();
    let gone: HashSet<usize> =
        done.into_iter().filter(|(i, n)| *n == all(*i) && !named.contains(i)).map(|(i, _)| i).collect();
    gone.iter().for_each(|i| edits.without(program.functions[*i].at.clone()));
    let places: HashSet<At> = gone.iter().map(|i| program.functions[*i].at.clone()).collect();
    for item in &file.items {
        if let syn::Item::Impl(i) = item
            && !i.items.is_empty()
            && i.items.iter().all(|f| places.contains(&at(f)))
        {
            edits.without(at(item));
        }
    }
    let changed = within.union(&gone).map(|i| program.functions[*i].key()).collect();
    Some((edits.rendered(&(0..text.len())), changed))
}

impl Program<'_> {
    /// Whether the value is one that nobody has yet, and not a loan of one.
    fn is_new(&self, e: &Expr, of: &str) -> bool {
        let gives = |i: usize| !self.functions[i].sig.output.to_token_stream().to_string().contains('&');
        match bare(e) {
            Expr::Struct(_) => true,
            Expr::Call(c) => match &*c.func {
                Expr::Path(p) => self.by_path(p, of).is_some_and(gives),
                _ => false,
            },
            Expr::MethodCall(m) => {
                let all = self.methods(m);
                if all.is_empty() { m.method == "clone" } else { all.into_iter().all(gives) }
            }
            _ => false,
        }
    }
}

/// What one of the fields is.
enum Value<'a> {
    /// What the function is given at the place, and what it makes of that, if it does not take it as it is.
    Given(usize, Option<&'a Expr>),
    Own(&'a Expr),
}

struct Maker<'a> {
    /// The whole of what the function gives, and the object in it.
    whole: &'a Expr,
    object: &'a syn::ExprStruct,
    params: Vec<String>,
    fields: Vec<(String, Value<'a>)>,
    /// What gives the other fields, with the parameter in it.
    rest: Option<(&'a Expr, Option<usize>)>,
    /// Whether it does nothing but put what it is given into fields.
    plain: bool,
    /// How a method takes the other fields from its object.
    me: Option<Me>,
    /// The type.
    of: String,
}

#[derive(Clone, Copy, PartialEq)]
enum Me {
    Cloned,
    Copied,
}

/// What stands in the braces: a field that is given what is at a place, after what has to be done first.
struct Place {
    field: usize,
    first: Vec<usize>,
}

impl<'a> Maker<'a> {
    fn of(f: &Function<'a>) -> Option<Maker<'a>> {
        let [Stmt::Expr(whole, None)] = &f.block.stmts[..] else { return None };
        if !f.sig.generics.params.is_empty() {
            return None;
        }
        let object = object(whole)?;
        let of = object.path.segments.first()?;
        if of.ident != "Self" && of.ident != f.of {
            return None;
        }
        let me = match f.sig.receiver() {
            Some(_) => {
                let rest = object.rest.as_deref().filter(|_| std::ptr::eq(whole, object_of(whole)))?;
                Some(match rest.to_token_stream().to_string().as_str() {
                    "self . clone ()" => Me::Cloned,
                    "* self" | "self" => Me::Copied,
                    _ => return None,
                })
            }
            None => None,
        };
        let params: Vec<String> = f
            .sig
            .inputs
            .iter()
            .skip(usize::from(me.is_some()))
            .map(|p| match p {
                FnArg::Typed(t) if !t.ty.to_token_stream().to_string().starts_with("impl ") => {
                    match &*t.pat {
                        Pat::Ident(p)
                            if p.subpat.is_none() && p.mutability.is_none() && p.by_ref.is_none() =>
                        {
                            Some(p.ident.to_string())
                        }
                        _ => None,
                    }
                }
                _ => None,
            })
            .collect::<Option<_>>()?;
        let mut used = vec![0; params.len()];
        let mut fields = Vec::new();
        for field in &object.fields {
            let value = match &field.expr {
                Expr::Path(p) if p.path.get_ident().is_some_and(|i| params.iter().any(|n| i == n)) => {
                    let n = params.iter().position(|n| p.path.is_ident(n))?;
                    used[n] += 1;
                    Value::Given(n, None)
                }
                e => match only_one(e, &params)? {
                    Some(n) => {
                        used[n] += 1;
                        Value::Given(n, Some(e))
                    }
                    None => Value::Own(e),
                },
            };
            fields.push((field.member.to_token_stream().to_string(), value));
        }
        let rest = match object.rest.as_deref() {
            Some(_) if me.is_some() => None,
            Some(e) => {
                let n = only_one(e, &params)?;
                n.iter().for_each(|n| used[*n] += 1);
                Some((e, n))
            }
            None => None,
        };
        let taken = |n: &usize| *n == 1;
        let plain = fields.iter().all(|(_, v)| matches!(v, Value::Given(_, None)))
            && rest.as_ref().is_none_or(|(_, n)| n.is_some());
        let any = used.iter().any(taken) || me.is_some();
        let once = used.iter().all(|n| *n < 2)
            && object
                .fields
                .iter()
                .all(|f| times(f.expr.to_token_stream(), &quote::format_ident!("self")) == 0);
        let of = f.of.clone();
        (any && once).then_some(Maker { whole, object, params, fields, rest, plain, me, of })
    }

    /// The fields that are given something in the call, in the order in which that is worked out, if it
    /// can all be said there.
    fn places(&self, c: &Call, program: &Program) -> Option<Vec<Place>> {
        if c.args.len() != self.params.len() {
            return None;
        }
        let quiet = |n: usize| program.is_quiet(c.args[n], &c.of);
        let mut places = Vec::new();
        let mut first = Vec::new();
        for n in 0..c.args.len() {
            let to = self.fields.iter().position(|(_, v)| matches!(v, Value::Given(m, _) if *m == n));
            match to {
                Some(field) => places.push(Place { field, first: std::mem::take(&mut first) }),
                None if self.rest.as_ref().is_some_and(|(_, m)| *m == Some(n)) => {
                    let last = still(c.args[n]) || (0..c.args.len()).all(quiet);
                    last.then_some(())?;
                }
                None if quiet(n) => {}
                None => first.push(n),
            }
            let made = to.and_then(|f| match &self.fields[f].1 {
                Value::Given(_, how) => *how,
                Value::Own(_) => None,
            });
            made.is_none_or(|how| fits(c.args[n], how)).then_some(())?;
        }
        if (0..c.args.len()).all(quiet) {
            places.sort_by_key(|p| p.field);
        }
        first.is_empty().then_some(places)
    }

    /// What stands there now, unless something would be worked out in another order.
    fn said(&self, c: &Call, places: Vec<Place>, program: &Program, edits: &Edits) -> Option<String> {
        let text = edits.all();
        let given = |n: usize| edits.rendered(&at(c.args[n]));
        let called = &text[c.at.clone()];
        let path = called.split('(').next().unwrap_or_default().trim();
        let of = match self.me {
            Some(_) if c.of == self.of => "Self",
            Some(_) => &self.of,
            None => path.rsplit_once("::").map_or("Self", |(of, _)| of),
        };
        // What the function says itself, where it is called.
        let own = |e: &Expr, param: Option<(usize, String)>| {
            let mut there = Edits::new(text);
            renamed(e.to_token_stream(), "Self", of, &mut there);
            if let Some((n, said)) = param {
                renamed(e.to_token_stream(), &self.params[n], &said, &mut there);
            }
            there.rendered(&at(e))
        };
        let mut out: Vec<(String, String)> = Vec::new();
        for Place { field, first } in places {
            let (name, Value::Given(n, how)) = &self.fields[field] else { continue };
            let value = match how {
                None => given(*n),
                Some(Expr::MethodCall(_)) if is_name(c.args[*n], "None") => "None".to_string(),
                Some(how) => {
                    // What a method is called on is lent by itself.
                    let thing = match (how, c.args[*n]) {
                        (Expr::MethodCall(_), Expr::Reference(r)) => bare(&r.expr),
                        (_, e) => e,
                    };
                    own(how, Some((*n, edits.rendered(&at(thing)))))
                }
            };
            let alone = |n: usize| match c.args[n] {
                Expr::Reference(r) => edits.rendered(&at(&*r.expr)),
                _ => given(n),
            };
            let before: String = first.into_iter().map(|n| format!("{};\n", alone(n))).collect();
            let value = if before.is_empty() { value } else { format!("{{\n{before}{value}\n}}") };
            out.push((name.clone(), value));
        }
        for (name, value) in &self.fields {
            if let Value::Own(e) = value {
                out.push((name.clone(), own(e, None)));
            }
        }
        let mut rest = self.rest.as_ref().map(|(e, n)| own(e, n.map(|n| (n, given(n)))));
        if let (Some(me), Some(on)) = (self.me, c.on) {
            let base = edits.rendered(&at(bare(on)));
            let quiet = |e: &Expr| program.is_quiet(e, &c.of);
            let given = c.args.iter().all(|a| quiet(a));
            if let Some(whole) = Written::of(&base, of, &quiet, given, &out) {
                out.splice(..0, whole.fields);
                rest = whole.rest;
            } else {
                // It comes last there.
                let still = given || quiet(on);
                rest = Some(match (program.is_new(on, &c.of), me, bare(on)) {
                    _ if !still => return None,
                    (true, ..) | (_, Me::Copied, Expr::Field(_) | Expr::Index(_)) => base,
                    (
                        _,
                        Me::Cloned,
                        Expr::Path(_) | Expr::Field(_) | Expr::Index(_) | Expr::MethodCall(_),
                    ) => {
                        format!("{base}.clone()")
                    }
                    _ => return None,
                });
            }
        }
        let mut out: Vec<String> = out
            .into_iter()
            .map(|(name, value)| if name == value { name } else { format!("{name}: {value}") })
            .collect();
        out.extend(rest.map(|rest| format!("..{rest}")));
        let tail: String =
            self.object.path.segments.iter().skip(1).map(|s| format!("::{}", s.ident)).collect();
        let object = format!("{of}{tail} {{ {} }}", out.join(", "));
        let (whole, inner) = (at(self.whole), at(self.object));
        Some(format!("{}{object}{}", &text[whole.start..inner.start], &text[inner.end..whole.end]))
    }
}

/// An object that is written out, `Config { wait, ..Default::default() }`.
struct Written {
    fields: Vec<(String, String)>,
    rest: Option<String>,
}

impl Written {
    /// The one in the text, without the fields that get another value from `new`. Where the values of
    /// those are `still`, what gives the other fields can come after them.
    fn of(
        text: &str,
        of: &str,
        quiet: &dyn Fn(&Expr) -> bool,
        still: bool,
        new: &[(String, String)],
    ) -> Option<Written> {
        let Ok(Expr::Struct(s)) = syn::parse_str::<Expr>(text) else { return None };
        if !s.path.is_ident(of) || !still && !s.rest.as_deref().is_none_or(quiet) {
            return None;
        }
        let mut fields = Vec::new();
        for f in &s.fields {
            let name = f.member.to_token_stream().to_string();
            if new.iter().all(|(n, _)| *n != name) {
                fields.push((name, text[at(&f.expr)].to_string()));
            } else if !quiet(&f.expr) {
                return None;
            }
        }
        Some(Written { fields, rest: s.rest.as_deref().map(|e| text[at(e)].to_string()) })
    }
}

/// The expression itself, if it is an object that is written out.
fn object_of(e: &Expr) -> *const Expr {
    if matches!(e, Expr::Struct(_)) { e } else { std::ptr::null() }
}

/// `Self { .. }` in `Rc::new(Self { .. })`.
fn object(e: &Expr) -> Option<&syn::ExprStruct> {
    match e {
        Expr::Struct(s) => Some(s),
        Expr::Call(c) => {
            let Expr::Path(p) = &*c.func else { return None };
            let room = p.path.segments.len() == 2 && p.path.segments[1].ident == "new";
            let known = ["Box", "RefCell", "Rc"].iter().any(|n| p.path.segments[0].ident == n);
            (room && known && c.args.len() == 1).then(|| object(&c.args[0]))?
        }
        _ => None,
    }
}

/// Which one of the parameters is in the expression, if it is there once, and nothing else can happen in it.
fn only_one(e: &Expr, params: &[String]) -> Option<Option<usize>> {
    struct Plain(bool);
    impl<'a> Visit<'a> for Plain {
        fn visit_expr(&mut self, e: &'a Expr) {
            let calls = |name: &syn::Ident| {
                [
                    "as_deref",
                    "clone",
                    "default",
                    "from",
                    "into",
                    "map",
                    "new",
                    "to_owned",
                    "to_string",
                    "to_vec",
                ]
                .iter()
                .chain(&["unwrap_or_clone", "unwrap_or_default", "Some"])
                .any(|n| name == n)
            };
            self.0 &= match e {
                Expr::Lit(_) | Expr::Path(_) | Expr::Field(_) | Expr::Reference(_) | Expr::Paren(_) => true,
                Expr::Array(_) | Expr::Tuple(_) | Expr::Cast(_) | Expr::Unary(_) => true,
                Expr::MethodCall(m) => calls(&m.method),
                Expr::Call(c) => {
                    let last = match &*c.func {
                        Expr::Path(p) => p.path.segments.last(),
                        _ => None,
                    };
                    last.is_some_and(|s| calls(&s.ident))
                }
                Expr::Macro(m) => m.mac.path.is_ident("vec"),
                _ => false,
            };
            visit::visit_expr(self, e);
        }

        fn visit_macro(&mut self, m: &'a syn::Macro) {
            match arguments(m) {
                Some(all) => all.into_iter().for_each(|e| self.visit_expr(e)),
                None => self.0 = false,
            }
        }
    }
    let mut plain = Plain(true);
    plain.visit_expr(e);
    if !plain.0 {
        return None;
    }
    let times = all_times(e.to_token_stream());
    let there: Vec<usize> = (0..params.len()).filter(|n| times.contains_key(&params[*n])).collect();
    match there[..] {
        [] => Some(None),
        [n] if times[&params[n]] == 1 => Some(Some(n)),
        _ => None,
    }
}

/// Whether what the constructor makes of what it is given can be said of that where it is called.
fn fits(given: &Expr, how: &Expr) -> bool {
    let thing = match given {
        Expr::Reference(r) => bare(&r.expr),
        e => bare(e),
    };
    !matches!(how, Expr::MethodCall(_))
        || matches!(
            thing,
            Expr::Path(_)
                | Expr::Field(_)
                | Expr::Lit(_)
                | Expr::MethodCall(_)
                | Expr::Call(_)
                | Expr::Index(_)
        )
}

/// The calls that braces cannot stand for as they are: `if unit == Unit::new(3) {`.
#[derive(Default)]
struct Heads {
    found: HashSet<usize>,
}

impl Heads {
    fn head(&mut self, e: &Expr) {
        match e {
            Expr::Call(_) => _ = self.found.insert(at(e).start),
            Expr::Binary(b) => {
                self.head(&b.left);
                self.head(&b.right);
            }
            Expr::Unary(u) => self.head(&u.expr),
            Expr::Reference(r) => self.head(&r.expr),
            Expr::Field(f) => self.head(&f.base),
            Expr::MethodCall(m) => {
                self.found.insert(at(e).start);
                self.head(&m.receiver);
            }
            Expr::Try(t) => self.head(&t.expr),
            Expr::Cast(c) => self.head(&c.expr),
            Expr::Let(l) => self.head(&l.expr),
            _ => {}
        }
    }
}

impl<'a> Visit<'a> for Heads {
    fn visit_expr(&mut self, e: &'a Expr) {
        match e {
            Expr::If(i) => self.head(&i.cond),
            Expr::While(w) => self.head(&w.cond),
            Expr::Match(m) => self.head(&m.expr),
            Expr::ForLoop(l) => self.head(&l.expr),
            _ => {}
        }
        visit::visit_expr(self, e);
    }
}

#[cfg(test)]
mod tests {
    use super::super::unused;
    use hashbrown::HashSet;

    #[test]
    fn a_constructor_that_only_fills_in_the_fields_goes() {
        let text = "pub struct Buff { name: String, speed: i32, angle: i32, shape: Option<String>, of: i32 }\n\n\
             impl Buff {\nfn new(name: String, speed: i32, _low: i32, angle: i32, shape: Option<&str>, of: i32) -> Self {\n\
             Self { name, speed, angle, shape: shape.map(str::to_string), of }\n}\n\n\
             fn named(name: &str) -> Self {\nSelf { name: name.to_string(), speed: 0, angle: 0, shape: None, of: 1 }\n}\n}\n\n\
             struct World { seen: i32 }\n\nimpl World {\n\
             fn int(&mut self, name: &str) -> Result<i32, String> {\nself.seen += 1;\n\
             if self.seen < 9 { Ok(name.len() as i32) } else { Err(name.to_string()) }\n}\n\n\
             fn read(&mut self, name: String) -> Result<Rc<Buff>, String> {\nlet of = 3;\n\
             Ok(Rc::new(Buff::new(name.clone(), self.int(\"Speed\")?, self.int(\"Low\")?, self.int(\"Angle\")?, None, of)))\n}\n}\n\n\
             fn main() {\nlet mut w = World { seen: 0 };\n\
             println!(\"{} {}\", w.read(Buff::named(\"a\").name).unwrap().speed, Buff::named(\"b\").angle);\n}\n";
        let (new, _) = unused(text, None, &HashSet::new()).expect("there is such a function");
        let plain = |text: &str| text.split_whitespace().collect::<String>();
        let wanted = "Ok(Rc::new(Buff { name: name.clone(), speed: self.int(\"Speed\")?, \
                      angle: { self.int(\"Low\")?; self.int(\"Angle\")? }, shape: None, of }))";
        assert!(plain(&new).contains(&plain(wanted)), "{new}");
        assert!(!new.contains("fn new(") && new.contains("Buff::named(\"b\")"), "{new}");
    }

    #[test]
    fn a_chain_that_sets_fields_is_the_object() {
        let text = "#[derive(Clone, Default)]\nstruct Config { wait: i32, speed: i32, dash: bool, name: String }\n\n\
             impl Config {\nfn new(wait: i32) -> Self {\nSelf { wait, ..Default::default() }\n}\n\n\
             fn with_speed(&self, by: i32) -> Self {\nSelf { speed: by, ..self.clone() }\n}\n\n\
             fn with_dash(&self) -> Self {\nSelf { dash: true, ..self.clone() }\n}\n\n\
             fn go(&self) -> i32 {\nself.wait + self.speed\n}\n}\n\n\
             fn main() {\nlet mut n = 3;\nlet config = Config::new(n).with_speed(4).with_dash();\n\
             let other = config.with_speed(5);\nn += Config::new(2).with_speed(n).with_speed(7).go();\n\
             println!(\"{} {} {n}\", other.go(), config.with_speed(1).dash);\n}\n";
        let (new, _) = unused(text, None, &HashSet::new()).expect("there is such a chain");
        let has = |what: &str| assert!(new.contains(what), "{new}");
        has("let config = Config { wait: n, speed: 4, dash: true, ..Default::default() };");
        has("let other = config.with_speed(5);");
        has("Config { wait: 2, speed: 7, ..Default::default() }.go()");
        assert!(!new.contains("fn with_dash") && !new.contains("fn new"), "{new}");
    }
}
