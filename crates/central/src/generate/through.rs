//! What is found through something else has a method, if code asks for it again and again:
//! `world.view(unit).x` for `world.views[world.units[unit].view].x`, and `world.owner(run)` for
//! `world.runs[run].holder().owner`.

use super::arms::Functions;
use super::certain::copied;
use super::edits::{At, Edits, at};
use super::syntax::{all_functions, arguments, is_assignment, parsed, type_name};
use super::typed::{Locals, Types, element};
use crate::visit::{self, Visit};
use hashbrown::{HashMap, HashSet};
use quote::ToTokens;
use std::collections::BTreeMap;
use syn::{Expr, Item, Type};

/// How often something has to be asked for to get a method.
const OFTEN: usize = 6;

/// How often a value has to be, which is found without another list.
const VERY_OFTEN: usize = 20;

/// What a step looks at: what is over once it is read or written, or what is lent for longer.
#[derive(Clone, Copy, PartialEq)]
pub enum What {
    Values,
    Loans,
}

/// The way to something: `T1[T2[id].path]`, or `T2[id].path` alone.
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct Way {
    /// The type that has the lists.
    of: String,
    list: Option<String>,
    through: String,
    path: String,
}

/// How a place is used.
#[derive(Clone, Copy, PartialEq)]
enum Use {
    Read,
    Written,
    Lent,
    LentToChange,
}

impl Way {
    /// What the way calls what it leads to.
    fn last(&self) -> Option<&str> {
        self.path.rsplit('.').map(|p| p.trim_end_matches("()")).find(|p| *p != "unwrap")
    }

    /// Whether the other way leads to something else of the same name.
    fn ends_like(&self, other: &Way) -> bool {
        self.of == other.of && self.last() == other.last()
    }
}

struct Found<'a> {
    way: Way,
    world: String,
    id: &'a Expr,
    at: At,
    how: Use,
}

/// The program with such methods, and the functions that have them now. Those that are `refused` stay.
pub fn through(text: &str, what: What, refused: &HashSet<String>) -> Option<(String, HashSet<String>)> {
    let file = parsed(text)?;
    let types = Types::new(&file);
    let look = Look { text, types: &types, copied: copied(&file), takes: takes(&file) };
    let functions = Functions::of(text);
    let mut all: BTreeMap<Way, Vec<Found>> = BTreeMap::new();
    let mut methods: HashMap<(Way, bool), String> = HashMap::new();
    let mut names: HashSet<(String, String)> = HashSet::new();
    for (of, _, sig, block) in all_functions(&file) {
        names.insert((of.clone(), sig.ident.to_string()));
        let locals = Locals::new(&of, sig, block);
        let mut uses = Uses { look: &look, locals: &locals, around: Vec::new(), found: Vec::new() };
        uses.visit_block(block);
        if let Some((way, changes)) = method(&uses, sig, block) {
            methods.insert((way, changes), sig.ident.to_string());
            continue;
        }
        if functions.at(at(sig).start).is_some_and(|f| !refused.contains(&f)) {
            uses.found.into_iter().for_each(|f| all.entry(f.way.clone()).or_default().push(f));
        }
    }
    let mut ways: Vec<(Way, Vec<Found>)> = all.into_iter().collect();
    ways.sort_by_key(|(_, uses)| std::cmp::Reverse(uses.len()));
    let mut made: BTreeMap<String, String> = BTreeMap::new();
    let mut found: Vec<(&Found, String)> = Vec::new();
    for (way, uses) in &ways {
        for changes in [false, true] {
            let here = |f: &&Found| match what {
                What::Values => f.how == if changes { Use::Written } else { Use::Read },
                What::Loans => f.how == if changes { Use::LentToChange } else { Use::Lent },
            };
            let times = uses.iter().filter(here).count();
            let key = (way.clone(), changes);
            let often = match way.list {
                Some(_) if methods.contains_key(&(way.clone(), !changes)) => OFTEN / 2,
                Some(_) => OFTEN,
                None => VERY_OFTEN,
            };
            if times == 0 || !methods.contains_key(&key) && times < often || way.list.is_none() && changes {
                continue;
            }
            if !methods.contains_key(&key) {
                let other = methods.get(&(way.clone(), !changes));
                let base = other.map(|n| n.trim_end_matches("_mut").to_string());
                let alone = way.list.is_some() || !ways.iter().any(|(w, _)| w != way && w.ends_like(way));
                let base = base.or_else(|| look.name(way, &names, alone));
                let made_now = base.and_then(|base| new_method(&file, &look, way, changes, &base));
                let Some((name, code)) = made_now else { continue };
                names.insert((way.of.clone(), name.clone()));
                made.entry(way.of.clone()).or_default().push_str(&code);
                methods.insert(key.clone(), name);
            }
            found.extend(uses.iter().filter(here).map(|f| (f, methods[&key].clone())));
        }
    }
    // What is within another one's place goes with it, and the inner ones come first.
    found.sort_by_key(|(f, _)| f.at.len());
    let mut edits = Edits::new(text);
    let mut changed = HashSet::new();
    for (f, name) in &found {
        let id = edits.rendered(&at(f.id));
        edits.instead(f.at.clone(), format!("{}.{name}({id})", f.world));
        changed.extend(functions.at(f.at.start));
    }
    for (of, code) in made {
        edits.put(open(&file, &of)?, code);
    }
    (!found.is_empty()).then(|| (edits.rendered(&(0..text.len())), changed))
}

/// Where the methods of a type begin, after what makes one of its objects.
pub fn open(file: &syn::File, of: &str) -> Option<At> {
    file.items.iter().find_map(|i| match i {
        Item::Impl(i) if i.trait_.is_none() && type_name(&i.self_ty).is_some_and(|n| n == of) => {
            let first = i.items.iter().map_while(|i| match i {
                syn::ImplItem::Fn(f) if f.sig.receiver().is_none() => Some(at(f).end),
                _ => None,
            });
            let at = first.last().unwrap_or(i.brace_token.span.open().byte_range().end);
            Some(at..at)
        }
        _ => None,
    })
}

/// The method that goes the way, and its name: `base`, or that with an end that tells that what it gives
/// can be changed.
fn new_method(
    file: &syn::File,
    look: &Look,
    way: &Way,
    changes: bool,
    base: &str,
) -> Option<(String, String)> {
    let Way { of, list, through, path } = way;
    open(file, of)?;
    let on = look.kept_in(way)?;
    let last = way.last()?;
    let name = if changes { format!("{base}_mut") } else { base.to_string() };
    let ids = format!("{on}Id");
    let known = file.items.iter().any(|i| match i {
        Item::Type(t) => t.ident == ids,
        Item::Struct(s) => s.ident == ids,
        _ => false,
    });
    let id = if known { ids.as_str() } else { "usize" };
    let place = format!("self.{through}[id]{path}");
    let code = match list {
        None => {
            let gives = look.gives(way)?;
            format!("\n\nfn {name}(&self, id: {id}) -> {gives} {{\n{place}\n}}\n")
        }
        Some(list) => {
            let gives = element(look.types.field(of, list)?)?;
            let inner = element(&gives).filter(|_| type_name(&gives).is_some_and(|n| n == "Vec"));
            let gives = match inner {
                Some(inner) if !changes => format!("[{}]", spelled(&inner)),
                _ => spelled(&gives),
            };
            if changes {
                format!(
                    "\n\nfn {name}(&mut self, id: {id}) -> &mut {gives} {{\nlet {last} = {place};\n\
                     &mut self.{list}[{last}]\n}}\n"
                )
            } else {
                format!("\n\nfn {name}(&self, id: {id}) -> &{gives} {{\n&self.{list}[{place}]\n}}\n")
            }
        }
    };
    Some((name, code))
}

/// The way that a function goes, if that is all that it does, and whether what it gives can be changed.
fn method(uses: &Uses, sig: &syn::Signature, block: &syn::Block) -> Option<(Way, bool)> {
    let [syn::FnArg::Receiver(_), syn::FnArg::Typed(id)] = &sig.inputs.iter().collect::<Vec<_>>()[..] else {
        return None;
    };
    let whole = match &block.stmts[..] {
        [syn::Stmt::Expr(e, None)] => e,
        [syn::Stmt::Local(l), syn::Stmt::Expr(e, None)] => {
            // `let view = self.units[id].view; &mut self.views[view]`
            let (syn::Pat::Ident(name), Some(init)) = (&l.pat, &l.init) else { return None };
            let Expr::Reference(r) = e else { return None };
            let Expr::Index(i) = &*r.expr else { return None };
            let way = uses.look.path(&init.expr, uses.locals)?;
            let list = uses.look.list_of(&i.expr, &way.1, uses.locals)?;
            let same = super::syntax::is_name(&i.index, &name.ident.to_string());
            let fits = same && r.mutability.is_some() && way.2.to_token_stream().to_string() == id_name(id);
            return fits.then_some((Way { list: Some(list), ..way.0 }, true));
        }
        _ => return None,
    };
    let (place, lent) = match whole {
        Expr::Reference(r) if r.mutability.is_none() => (&*r.expr, true),
        e => (e, false),
    };
    let whole = if lent { whole } else { place };
    let found = uses.found.iter().find(|f| f.at == at(whole) && f.way.list.is_some() == lent)?;
    (found.id.to_token_stream().to_string() == id_name(id)).then(|| (found.way.clone(), false))
}

fn id_name(id: &syn::PatType) -> String {
    id.pat.to_token_stream().to_string()
}

/// How the methods of the program take what they are about, by their type and name: whether they
/// change it. One that has no `self` is not here.
fn takes(file: &syn::File) -> HashMap<(String, String), bool> {
    let all = all_functions(file).filter_map(|(of, _, sig, _)| {
        let on = sig.receiver()?;
        Some(((of, sig.ident.to_string()), on.mutability.is_some()))
    });
    all.collect()
}

struct Look<'t> {
    text: &'t str,
    types: &'t Types,
    copied: HashSet<String>,
    takes: HashMap<(String, String), bool>,
}

impl Look<'_> {
    fn world_of(&self, e: &Expr, locals: &Locals) -> Option<String> {
        let Expr::Path(_) = e else { return None };
        let of = type_name(&self.types.of(e, locals)?)?;
        Some(if of == "Self" { locals.of().to_string() } else { of })
    }

    /// The list of what `world` stands for.
    fn list_of(&self, e: &Expr, world: &str, locals: &Locals) -> Option<String> {
        let Expr::Field(f) = e else { return None };
        let of = self.world_of(&f.base, locals)?;
        let name = f.member.to_token_stream().to_string();
        let ty = self.types.field(&of, &name)?;
        let fits = &self.text[at(&*f.base)] == world && type_name(ty).is_some_and(|n| n == "Vec");
        fits.then_some(name)
    }

    /// `world.list[id].path`, with the text of `world`, and `id`.
    fn path<'a>(&self, e: &'a Expr, locals: &Locals) -> Option<(Way, String, &'a Expr)> {
        let mut now = e;
        let mut parts = Vec::new();
        loop {
            match now {
                Expr::Field(f) => {
                    parts.push(format!(".{}", f.member.to_token_stream()));
                    now = &f.base;
                }
                Expr::MethodCall(m) if m.args.is_empty() => {
                    if m.method != "unwrap" {
                        let of = type_name(&self.types.of(&m.receiver, locals)?)?;
                        if *self.takes.get(&(of, m.method.to_string()))? {
                            return None;
                        }
                    }
                    parts.push(format!(".{}()", m.method));
                    now = &m.receiver;
                }
                Expr::Index(i) => {
                    let Expr::Field(list) = &*i.expr else { return None };
                    let world = self.text[at(&*list.base)].to_string();
                    let through = self.list_of(&i.expr, &world, locals)?;
                    let of = self.world_of(&list.base, locals)?;
                    parts.reverse();
                    let way = Way { of, list: None, through, path: parts.concat() };
                    return (!parts.is_empty()).then_some((way, world, &*i.index));
                }
                _ => return None,
            }
        }
    }

    /// The type of what is in the list that the way goes through.
    fn kept_in(&self, way: &Way) -> Option<String> {
        type_name(&element(self.types.field(&way.of, &way.through)?)?)
    }

    /// What a method can be called that goes the way: `view`, or `unit_view` if something else is called
    /// that, or other ways lead to a view as well, so that it is not `alone`.
    fn name(&self, way: &Way, names: &HashSet<(String, String)>, alone: bool) -> Option<String> {
        let last = way.last()?;
        let free = |name: &String| {
            let taken = |name: String| names.contains(&(way.of.clone(), name));
            !taken(name.clone())
                && !taken(format!("{name}_mut"))
                && self.types.field(&way.of, name).is_none()
                && syn::parse_str::<syn::Ident>(name).is_ok()
        };
        // What a method on the way gives says more than what is in the list.
        let method =
            way.path.rsplit('.').skip(1).filter_map(|p| p.strip_suffix("()")).find(|p| *p != "unwrap");
        let after = |on: String| Some(format!("{on}_{last}")).filter(free);
        let short = Some(last.to_string()).filter(|n| alone && free(n));
        short.or_else(|| after(method?.to_string())).or_else(|| after(super::snake(&self.kept_in(way)?)))
    }

    /// What is at the end of the way, if that is copied.
    fn gives(&self, way: &Way) -> Option<String> {
        let mut on = element(self.types.field(&way.of, &way.through)?)?;
        for part in way.path.split('.').filter(|p| !p.is_empty()) {
            on = match part.strip_suffix("()") {
                Some("unwrap") => inside(&on)?.clone(),
                Some(method) => self.types.gives(&type_name(&on)?, method)?,
                None => self.types.field(&type_name(&on)?, part)?.clone(),
            };
        }
        self.is_copied(&on).then(|| spelled(&on))
    }

    fn is_copied(&self, ty: &Type) -> bool {
        match type_name(ty).as_deref() {
            Some("Option") => inside(ty).is_some_and(|t| self.is_copied(t)),
            Some(name) => self.copied.contains(name),
            None => false,
        }
    }
}

fn spelled(ty: &Type) -> String {
    ty.to_token_stream().to_string().replace(" <", "<").replace("< ", "<").replace(" >", ">")
}

/// `T` of `Option<T>`.
fn inside(ty: &Type) -> Option<&Type> {
    let Type::Path(p) = ty else { return None };
    let last = p.path.segments.last().filter(|s| s.ident == "Option")?;
    let syn::PathArguments::AngleBracketed(args) = &last.arguments else { return None };
    match args.args.first() {
        Some(syn::GenericArgument::Type(t)) => Some(t),
        _ => None,
    }
}

/// What gives something of its own, whatever it is asked of.
const ASKS: [&str; 10] = [
    "clone",
    "contains",
    "contains_key",
    "ends_with",
    "is_empty",
    "is_none",
    "is_some",
    "len",
    "starts_with",
    "to_string",
];

/// What lends a part of what it is asked of, whatever that is.
const LENDS: [&str; 8] = ["as_deref", "as_ref", "as_slice", "as_str", "first", "get", "iter", "last"];

struct Uses<'a, 'l> {
    look: &'l Look<'l>,
    locals: &'l Locals<'l>,
    /// The expressions that the one that is looked at is in.
    around: Vec<&'a Expr>,
    found: Vec<Found<'a>>,
}

impl<'a> Uses<'a, '_> {
    /// How the place is used that the expression is, or that is in it.
    fn how(&self, e: &'a Expr) -> Option<Use> {
        let mut place = e;
        for around in self.around.iter().rev() {
            match around {
                Expr::Paren(_) | Expr::Field(_) => place = around,
                Expr::Index(i) if at(&*i.expr) == at(place) => place = around,
                Expr::MethodCall(m) if at(&*m.receiver) == at(place) => {
                    let name = m.method.to_string();
                    let ty = self.look.types.of(place, self.locals);
                    // What is lent of a list is not the list.
                    if name == "clone" && ty.as_ref().and_then(type_name).is_some_and(|n| n == "Vec") {
                        return None;
                    }
                    if ASKS.contains(&name.as_str()) || ty.as_ref().is_some_and(|t| self.look.is_copied(t)) {
                        return Some(Use::Read);
                    }
                    if LENDS.contains(&name.as_str()) {
                        return Some(Use::Lent);
                    }
                    let changes = self.look.takes.get(&(type_name(&ty?)?, name));
                    return changes.map(|c| if *c { Use::LentToChange } else { Use::Lent });
                }
                Expr::Assign(a) if at(&*a.left) == at(place) => return Some(Use::Written),
                Expr::Binary(b) if is_assignment(&b.op) && at(&*b.left) == at(place) => {
                    return Some(Use::Written);
                }
                Expr::Binary(_) => return Some(Use::Read),
                Expr::Reference(r) => {
                    return Some(if r.mutability.is_some() { Use::LentToChange } else { Use::Lent });
                }
                Expr::Match(_) | Expr::Let(_) => {
                    let ty = self.look.types.of(place, self.locals)?;
                    return Some(if self.look.is_copied(&ty) { Use::Read } else { Use::Lent });
                }
                _ => break,
            }
        }
        // It is copied, or it is what a text is filled in with.
        Some(Use::Read)
    }
}

impl<'a> Visit<'a> for Uses<'a, '_> {
    fn visit_expr(&mut self, e: &'a Expr) {
        let found = match e {
            Expr::Index(i) => self.look.path(&i.index, self.locals).and_then(|(way, world, id)| {
                let list = self.look.list_of(&i.expr, &world, self.locals)?;
                Some((Way { list: Some(list), ..way }, world, id))
            }),
            // Two steps from the list, or more.
            Expr::Field(_) | Expr::MethodCall(_) => {
                let far = |way: &Way| way.path.matches('.').count() > 1 && !way.path.ends_with(')');
                self.look.path(e, self.locals).filter(|(way, ..)| far(way))
            }
            _ => None,
        };
        if let Some((way, world, id)) = found
            && let Some(how) = self.how(e)
            && (way.list.is_some() || how == Use::Read && self.look.gives(&way).is_some())
        {
            // `world.view(unit)`, for `&world.views[world.units[unit].view]`.
            let lent = self.around.last().filter(|_| way.list.is_some());
            let lent = lent.filter(|a| matches!(a, Expr::Reference(_)));
            self.found.push(Found { way, world, id, at: at(*lent.unwrap_or(&e)), how });
        }
        self.around.push(e);
        visit::visit_expr(self, e);
        self.around.pop();
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        let around = std::mem::take(&mut self.around);
        arguments(m).unwrap_or_default().into_iter().for_each(|e| self.visit_expr(e));
        self.around = around;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORLD: &str = "type UnitId = usize;
struct View { x: i32, name: String }
struct Holder { owner: UnitId }
struct Unit { view: usize, held: Option<Holder> }
impl Unit { fn holder(&self) -> &Holder { self.held.as_ref().unwrap() } }
struct World { views: Vec<View>, units: Vec<Unit> }
";

    fn step(text: &str, what: What) -> String {
        through(text, what, &HashSet::new()).map_or(text.to_string(), |(new, _)| new)
    }

    #[test]
    fn what_is_found_through_something_else_has_a_method() {
        let reads: String = (0..6)
            .map(|n| {
                format!(
                    "fn x{n}(&self, unit: UnitId) -> i32 {{ self.views[self.units[unit].view].x + {n} }}\n"
                )
            })
            .collect();
        let text = format!(
            "{WORLD}impl World {{\n{reads}}}\n\
             fn go(world: &mut World, a: UnitId) {{ world.views[world.units[a].view].x = 1; }}\n\
             fn say(world: &World, a: UnitId) {{ println!(\"{{}}\", world.views[world.units[a].view].name); }}\n\
             fn lent(world: &World, a: UnitId) {{ let view = &world.views[world.units[a].view]; show(view); }}\n\
             fn part(world: &World, a: UnitId) {{ log(world.views[world.units[a].view].name.as_str()); }}\n"
        );
        let new = step(&text, What::Values);
        let method = "fn view(&self, id: UnitId) -> &View {\n&self.views[self.units[id].view]\n}";
        assert!(new.contains(method), "{new}");
        assert!(new.contains("fn x3(&self, unit: UnitId) -> i32 { self.view(unit).x + 3 }"), "{new}");
        assert!(new.contains("println!(\"{}\", world.view(a).name)"), "{new}");
        // One place that changes it is not worth a method.
        assert!(new.contains("world.views[world.units[a].view].x = 1;"), "{new}");
        assert!(new.contains("let view = &world.views["), "{new}");
        let more = step(&new, What::Loans);
        assert!(more.contains("let view = world.view(a); show(view);"), "{more}");
        assert!(more.contains("log(world.view(a).name.as_str());"), "{more}");
        assert_eq!(more.matches(method).count(), 1);
        assert_eq!(step(&more, What::Values), more);
    }

    #[test]
    fn a_value_far_away_has_a_method() {
        let one = |n: usize| {
            format!("fn f{n}(world: &World, a: UnitId) -> UnitId {{ world.units[a].holder().owner }}\n")
        };
        let text =
            |n| format!("{WORLD}impl World {{\nfn new() {{}}\n}}\n{}", (0..n).map(one).collect::<String>());
        let new = step(&text(20), What::Values);
        assert!(
            new.contains("fn owner(&self, id: UnitId) -> UnitId {\nself.units[id].holder().owner\n}"),
            "{new}"
        );
        assert!(new.contains("fn f7(world: &World, a: UnitId) -> UnitId { world.owner(a) }"), "{new}");
        assert_eq!(step(&text(5), What::Values), text(5));
    }
}
