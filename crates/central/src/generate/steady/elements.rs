//! A name for an element of a list that several statements in a row are about.
//!
//! `self.states[chain.component].route = route; self.states[chain.component].speed = 0;` and so on goes
//! to the same place each time. With `let state = &mut self.states[chain.component];` it is found once.
//! That holds for as long as nothing else needs the list, or all that it is in: a loan ends there.
//!
//! What a method shows of an object gets a name in the same way: `let run = self.runs[id].hunt_mut();`.

use super::*;
use crate::generate::shadows::Shadows;
use crate::generate::syntax::parsed;
use proc_macro2::{TokenStream, TokenTree};

/// How often an element is needed before it gets a name.
const OFTEN: usize = 3;

/// How often what a method shows of an element is.
const OFTEN_SHOWN: usize = 2;

/// Library methods that change what they are called on, besides [`CHANGING`] and those in `_mut`.
const MORE: [&str; 10] = [
    "push_back",
    "push_front",
    "push_str",
    "entry",
    "extend",
    "pop_first",
    "pop_last",
    "shift_remove",
    "next",
    "sort_by_cached_key",
];

/// The program with such names, but in the functions that are `refused`.
pub fn elements(text: &str, refused: &HashSet<String>) -> Option<String> {
    let file = parsed(text)?;
    let known = Known::new(&file);
    if known.ids.is_empty() { None } else { lent_ones(text, &file, &known, refused) }
}

/// The program with names for what methods show of objects, but in the functions that are `refused`.
pub fn parts(text: &str, refused: &HashSet<String>) -> Option<String> {
    let file = parsed(text)?;
    let known = Known { names: Names::Parts, ..Known::new(&file) };
    if known.parts.is_empty() { None } else { lent_ones(text, &file, &known, refused) }
}

/// Whether a method does nothing but show a part of its object, or what that has the place of.
pub fn shows(sig: &syn::Signature, block: &Block) -> bool {
    fn place(e: &Expr) -> bool {
        match e {
            Expr::Path(_) => true,
            Expr::Field(f) => place(&f.base),
            Expr::Index(i) => place(&i.expr) && place(&i.index),
            Expr::Paren(p) => place(&p.expr),
            Expr::Reference(r) => place(&r.expr),
            Expr::Block(b) => matches!(&b.block.stmts[..], [Stmt::Expr(e, None)] if place(e)),
            Expr::MethodCall(m) => {
                let looks = ["as_ref", "as_mut", "as_deref", "as_deref_mut", "unwrap"];
                m.args.is_empty() && looks.iter().any(|n| m.method == n) && place(&m.receiver)
            }
            _ => false,
        }
    }
    let of_itself = sig.receiver().is_some_and(|r| r.reference.is_some()) && sig.inputs.len() < 3;
    let lent = matches!(&sig.output, syn::ReturnType::Type(_, ty) if matches!(&**ty, Type::Reference(_)));
    let [Stmt::Expr(e, None)] = &block.stmts[..] else { return false };
    let shown = match e {
        Expr::Match(m) => {
            let way =
                |e: &Expr| place(e) || matches!(e, Expr::Macro(m) if m.mac.path.is_ident("unreachable"));
            place(&m.expr) && m.arms.iter().all(|a| a.guard.is_none() && way(&a.body))
        }
        e => place(e),
    };
    of_itself && lent && shown
}

/// The program with a name for each element, or part of one, that a function needs again and again.
fn lent_ones(text: &str, file: &syn::File, known: &Known, refused: &HashSet<String>) -> Option<String> {
    let takes = Takes::of(file);
    each_function(text, file, refused, |of, text| {
        let mut now = text.to_string();
        for _ in 0..MOST {
            let Some(new) = named(known, &takes, of, &now) else { break };
            now = new;
        }
        (now != text).then_some(now)
    })
}

/// What the functions of the program change of what they are given, by their names.
#[derive(Default)]
pub struct Takes {
    receivers: HashMap<String, bool>,
    arguments: HashMap<String, Vec<bool>>,
}

impl Takes {
    pub fn of(file: &syn::File) -> Takes {
        let mut takes = Takes::default();
        all_functions(file).for_each(|(_, _, sig, _)| takes.add(sig));
        takes
    }

    pub fn add(&mut self, sig: &syn::Signature) {
        let name = sig.ident.to_string();
        let mut arguments = Vec::new();
        for input in &sig.inputs {
            match input {
                syn::FnArg::Receiver(r) => {
                    *self.receivers.entry(name.clone()).or_default() |= r.mutability.is_some();
                }
                syn::FnArg::Typed(t) => {
                    arguments.push(matches!(&*t.ty, Type::Reference(r) if r.mutability.is_some()));
                }
            }
        }
        let known = self.arguments.entry(name).or_default();
        known.resize(known.len().max(arguments.len()), false);
        known.iter_mut().zip(arguments).for_each(|(known, new)| *known |= new);
    }

    /// Whether a method of this name changes what it is called on.
    pub fn receiver(&self, name: &str) -> bool {
        let library = CHANGING.contains(&name) || MORE.contains(&name) || name.ends_with("_mut");
        self.receivers.get(name).is_some_and(|m| *m) || library
    }

    /// Nothing is known of a function that is not one of the program's.
    pub fn argument(&self, name: &str, n: usize) -> bool {
        self.arguments.get(name).and_then(|a| a.get(n)).is_none_or(|m| *m)
    }
}

/// What is used of what a function is given.
pub enum What {
    /// An element of the list: what it is found by, and the loan of it, if it is one.
    Element {
        list: String,
        key: String,
        lent: Option<Lent>,
    },
    /// The list, or an element of it that has no name.
    List(String),
    /// Something of the list that a local has all of the time, and where it gets that.
    Held(String, At),
    All,
}

/// Where a loan is, and whether a function is given it.
#[derive(Clone)]
pub struct Lent {
    at: At,
    given: bool,
}

/// Where that is, on what, and whether it is changed.
pub struct Need {
    pub at: At,
    pub root: String,
    what: What,
    pub writes: bool,
}

pub struct Needs<'a> {
    takes: &'a Takes,
    paths: &'a HashMap<(usize, usize), &'a Path>,
    /// Inside of a closure, which can run at another time.
    later: bool,
    found: Vec<Need>,
}

/// `self` and `states` of `self.states`.
fn part_of(e: &Expr) -> Option<(String, String)> {
    let Expr::Field(f) = e else { return None };
    let (Expr::Path(p), syn::Member::Named(name)) = (&*f.base, &f.member) else { return None };
    Some((p.path.get_ident()?.to_string(), name.to_string()))
}

/// What a loan of the place is a loan of: `self` and `runs` for `self.runs[id].action.columns()`, and no
/// list where it is all of that. With it comes what the way there asks for.
fn lender(e: &Expr) -> Option<(String, String, Vec<&Expr>)> {
    let (mut now, mut asked) = (e, Vec::new());
    loop {
        if let Some((root, list)) = part_of(now) {
            return Some((root, list, asked));
        }
        now = match now {
            Expr::Path(p) => return Some((p.path.get_ident()?.to_string(), String::new(), asked)),
            Expr::Field(f) => &f.base,
            Expr::Paren(p) => &p.expr,
            Expr::Index(i) => {
                asked.push(&*i.index);
                &i.expr
            }
            Expr::MethodCall(m) => {
                asked.extend(&m.args);
                &m.receiver
            }
            _ => return None,
        };
    }
}

impl Needs<'_> {
    /// What a method shows, if that is what gets names.
    fn shown(&mut self, m: &syn::ExprMethodCall, place: At) -> bool {
        let Some(path) = self.paths.get(&(place.start, place.end)).filter(|_| !self.later) else {
            return false;
        };
        let Some((root, list, asked)) = lender(&m.receiver) else { return false };
        asked.into_iter().chain(&m.args).for_each(|e| self.visit_expr(e));
        let lent = Some(Lent { at: place.clone(), given: true });
        let writes = m.method.to_string().ends_with("_mut");
        self.add(place, root, What::Element { list, key: path.key.clone(), lent }, writes);
        true
    }

    /// What the block uses, where no element of a list matters.
    pub fn of(takes: &Takes, block: &Block) -> Vec<Need> {
        let mut needs = Needs { takes, paths: &HashMap::new(), later: false, found: Vec::new() };
        needs.visit_block(block);
        needs.found
    }

    fn add(&mut self, at: At, root: String, what: What, writes: bool) {
        self.found.push(Need { at, root, what, writes });
    }

    /// A place, whether it is changed, and the loan of it, if it is one. `alone` tells that what is
    /// there is needed itself, not something of it.
    fn place(&mut self, e: &Expr, writes: bool, lent: Option<Lent>, alone: bool) {
        match e {
            Expr::Paren(p) => self.place(&p.expr, writes, lent, alone),
            Expr::Unary(u) if matches!(u.op, syn::UnOp::Deref(_)) => self.place(&u.expr, writes, None, alone),
            Expr::Path(p) => {
                if let Some(name) = p.path.get_ident() {
                    self.add(at(e), name.to_string(), What::All, writes);
                }
            }
            Expr::Field(f) => match part_of(e) {
                Some((root, list)) => self.add(at(e), root, What::List(list), writes),
                None => self.place(&f.base, writes, None, false),
            },
            Expr::Index(i) => {
                self.visit_expr(&i.index);
                let Some((root, list)) = part_of(&i.expr) else {
                    self.place(&i.expr, writes, None, false);
                    return;
                };
                let place = at(e);
                let path = self.paths.get(&(place.start, place.end));
                let what = match path.filter(|_| !self.later && !(alone && lent.is_none())) {
                    Some(path) => What::Element { list, key: path.key.clone(), lent },
                    None => What::List(list),
                };
                self.add(place, root, what, writes);
            }
            e => self.visit_expr(e),
        }
    }

    fn argument(&mut self, e: &Expr, function: &str, n: usize) {
        match e {
            Expr::Path(p) if p.path.get_ident().is_some() => {
                self.place(e, self.takes.argument(function, n), None, true);
            }
            Expr::Reference(r) => {
                self.place(&r.expr, r.mutability.is_some(), Some(Lent { at: at(e), given: true }), true);
            }
            e => self.visit_expr(e),
        }
    }
}

impl<'e> Visit<'e> for Needs<'_> {
    fn visit_expr(&mut self, e: &'e Expr) {
        match e {
            Expr::Path(_) | Expr::Field(_) | Expr::Index(_) => self.place(e, false, None, true),
            Expr::Assign(a) => {
                self.visit_expr(&a.right);
                self.place(&a.left, true, None, true);
            }
            Expr::Binary(b) if is_assignment(&b.op) => {
                self.visit_expr(&b.right);
                self.place(&b.left, true, None, true);
            }
            Expr::Reference(r) => {
                self.place(&r.expr, r.mutability.is_some(), Some(Lent { at: at(e), given: false }), true);
            }
            Expr::MethodCall(m) if self.shown(m, at(e)) => {}
            Expr::MethodCall(m) => {
                let name = m.method.to_string();
                self.place(&m.receiver, self.takes.receiver(&name), None, false);
                m.args.iter().enumerate().for_each(|(n, a)| self.argument(a, &name, n));
            }
            Expr::Call(c) => {
                let name = match &*c.func {
                    Expr::Path(p) => p.path.segments.last().map(|s| s.ident.to_string()),
                    other => {
                        self.visit_expr(other);
                        None
                    }
                };
                let name = name.unwrap_or_default();
                c.args.iter().enumerate().for_each(|(n, a)| self.argument(a, &name, n));
            }
            Expr::Closure(c) => {
                let before = std::mem::replace(&mut self.later, true);
                self.visit_expr(&c.body);
                self.later = before;
            }
            _ => visit::visit_expr(self, e),
        }
    }

    fn visit_macro(&mut self, m: &'e syn::Macro) {
        match arguments(m) {
            Some(args) => args.into_iter().for_each(|a| self.visit_expr(a)),
            None => {
                let mut names = HashSet::new();
                names_in(m.tokens.clone(), &mut names);
                names.into_iter().for_each(|name| self.add(at(m), name, What::All, true));
            }
        }
    }

    fn visit_item(&mut self, _: &'e syn::Item) {}
}

/// The uses of an element that one name can do for.
struct Loan<'a> {
    /// The statements from the one that the name comes before up to the end of the block.
    rest: &'a [Part<'a>],
    path: &'a Path,
    uses: Vec<&'a Need>,
    /// The names that it has in some of the statements already.
    has: Vec<String>,
}

/// The part of a statement that comes before the blocks in it, whatever happens then.
pub fn head(s: &Stmt) -> Option<At> {
    let of = |e: &Expr| {
        Some(match e {
            Expr::If(i) => at(&*i.cond),
            Expr::Match(m) => at(&*m.expr),
            Expr::ForLoop(f) => at(&*f.expr),
            _ => return None,
        })
    };
    match s {
        Stmt::Expr(e, _) => of(e),
        Stmt::Local(l) => of(&l.init.as_ref()?.expr),
        _ => None,
    }
}

/// Whether the head of the statement gives names to parts of what it asks for.
fn takes_apart(s: &Stmt) -> bool {
    let e = match s {
        Stmt::Expr(e, _) => Some(e),
        Stmt::Local(l) => l.init.as_ref().map(|i| &*i.expr),
        _ => None,
    };
    match e {
        Some(Expr::If(i)) => has_let(&i.cond),
        Some(Expr::Match(_)) => true,
        _ => false,
    }
}

fn has_let(e: &Expr) -> bool {
    match e {
        Expr::Let(_) => true,
        Expr::Binary(b) => has_let(&b.left) || has_let(&b.right),
        _ => false,
    }
}

fn named(known: &Known, takes: &Takes, of: &str, text: &str) -> Option<String> {
    let f: ImplItemFn = syn::parse_str(text).ok()?;
    let locals = Locals::new(of, &f.sig, &f.block);
    let look = Look::of(known, &locals, &f);
    let paths = look.elements.iter().map(|(part, path)| ((part.start, part.end), path)).collect();
    let mut needs = Needs { takes, paths: &paths, later: false, found: Vec::new() };
    needs.visit_block(&f.block);
    let mut needs = needs.found;
    let reads = Reads::of(&f.block);
    needs.extend(held(known, &locals, &look, &reads));
    let room = Room::new(known, &locals, text, &f, &look);
    let parts = look.spaces.iter().flat_map(|s| (0..s.parts.len()).map(|i| &s.parts[i..]));
    let mut loans: Vec<Loan> = parts.filter_map(|rest| longest(&room, rest, &needs, &paths)).collect();
    // Of those that do for as many, the last one, which is the furthest in.
    loans.reverse();
    loans.sort_by_key(|l| std::cmp::Reverse(l.uses.len()));
    loans.iter().find_map(|loan| with_name(loan, &room, text))
}

/// The function with a name for the element.
fn with_name(loan: &Loan, room: &Room, text: &str) -> Option<String> {
    let Room { known, look, f, .. } = *room;
    let locals = look.locals;
    let place = loan.rest[0].at.start;
    // An id that is only there to find the element can give it its name.
    let end = loan.rest.last().map_or(place, |p| p.at.end);
    let uses: Vec<At> = loan.uses.iter().map(|u| u.at.clone()).collect();
    let taken = |name: &String| {
        if loan.has.contains(name) {
            return false;
        }
        let mut shadows = Shadows::new(name);
        for p in loan.rest {
            match p.node {
                Node::Stmt(s) => shadows.stmt(s, end),
                Node::Expr(e) => shadows.visit_expr(e),
            }
        }
        !shadows.fits(&uses)
    };
    let of = type_name(&known.types.of(&index_at(f, loan)?, locals)?)?;
    let all = loan.has.iter().cloned().chain(names(known, loan.path, &of));
    let Some(name) = { all }.find(|n| !taken(n) && !is_word(n)) else {
        // `stop(id: UnitId)` leaves `unit` to the unit.
        let name = snake(&of);
        if index_of(&loan.path.code) != Some(&name) || room.bindings(&name) != (1, 0) {
            return None;
        }
        let new = ["id".to_string(), format!("{name}_id")].into_iter().find(|n| !room.names.contains(n))?;
        let mut edits = Edits::new(text);
        renamed(f.to_token_stream(), &name, &new, &mut edits);
        return Some(edits.rendered(&(0..text.len())));
    };
    let writes = loan.uses.iter().any(|u| u.writes);
    let mut edits = Edits::new(text);
    for u in &loan.uses {
        let What::Element { lent, .. } = &u.what else { continue };
        let Some(lent) = lent else {
            edits.instead(u.at.clone(), name.clone());
            continue;
        };
        let parts = look.spaces.iter().flat_map(|s| &s.parts);
        let mut own = parts.filter_map(|p| Some((p, p.itself().filter(|(_, e)| *e == lent.at)?.0)));
        match own.next() {
            // It has another name for a while.
            Some((p, other)) if room.bindings(&other) == (1, 0) => {
                edits.without(p.at.clone());
                renamed(f.block.to_token_stream(), &other, &name, &mut edits);
            }
            _ if lent.given || !writes => edits.instead(lent.at.clone(), name.clone()),
            _ => {
                let how = if u.writes { "&mut *" } else { "&*" };
                edits.instead(lent.at.clone(), format!("{how}{name}"));
            }
        }
    }
    let code = &loan.path.code;
    let value = match known.names {
        Names::Parts if writes => {
            let (on, given) = code.rsplit_once('(').expect("a method shows it");
            format!("{}_mut({given}", on.trim_end_matches("_mut"))
        }
        Names::Parts => code.clone(),
        _ => format!("{}{code}", if writes { "&mut " } else { "&" }),
    };
    edits.put(place..place, format!("let {name} = {value};\n"));
    Some(edits.rendered(&(0..text.len())))
}

/// What the last of the lists on the way finds it by: `id` for `self.runs[id].hunt()`.
fn index_of(code: &str) -> Option<&str> {
    let code = code.trim_end_matches("()");
    code[code.rfind(['[', '('])? + 1..].split([']', ')']).next()
}

/// The expression of the first use.
fn index_at(f: &ImplItemFn, loan: &Loan) -> Option<Expr> {
    struct Find<'a>(&'a At, Option<Expr>);
    impl<'e> Visit<'e> for Find<'_> {
        fn visit_expr(&mut self, e: &'e Expr) {
            if self.1.is_none() {
                if at(e) == *self.0 {
                    self.1 = Some(e.clone());
                } else {
                    visit::visit_expr(self, e);
                }
            }
        }
        fn visit_macro(&mut self, m: &'e syn::Macro) {
            arguments(m).into_iter().flatten().for_each(|e| self.visit_expr(e));
        }
    }
    let mut find = Find(&loan.uses[0].at, None);
    find.visit_block(&f.block);
    find.1
}

/// What the element of a type can be called: `movement_state`, `state`, or `owner_state`. A list that
/// is in a list is called as that one is.
fn names(known: &Known, path: &Path, of: &str) -> Vec<String> {
    if known.names == Names::Parts {
        let (on, id) = path.code.rsplit_once('(').unwrap_or((&path.code, ""));
        let base = on.rsplit('.').next().unwrap_or_default().trim_end_matches("_mut").to_string();
        if id != ")" || !known.own.contains(of) {
            return vec![base];
        }
        // `run` for a `HunterNetAttackRun`
        let whole = snake(of);
        let short = whole.rsplit('_').next().unwrap_or(&whole).to_string();
        let long = whole.matches('_').count() > 1;
        return if long { vec![short, whole, base] } else { vec![whole, base] };
    }
    let (list, index) = path.code.rsplit_once('[').unwrap_or((&path.code, ""));
    let last = |code: &str| code.rsplit('.').next().unwrap_or_default().to_string();
    if !known.own.contains(of) {
        return vec![last(list)];
    }
    let whole = snake(of);
    let short = whole.rsplit('_').next().unwrap_or(&whole).to_string();
    let index = last(index.trim_end_matches(']').trim_end_matches(".unwrap()"));
    let long = (!index.ends_with(&short) && index != "id").then(|| format!("{index}_{short}"));
    [whole, short].into_iter().chain(long).collect()
}

/// Where each name is read, or given.
pub struct Reads(HashMap<String, Vec<usize>>);

impl Reads {
    /// Whether the name stands anywhere in this part of the function.
    pub fn within(&self, name: &str, part: &At) -> bool {
        self.0.get(name).is_some_and(|all| all.iter().any(|place| part.contains(place)))
    }

    pub fn of(block: &Block) -> Reads {
        let mut reads = Reads(HashMap::new());
        reads.code(block.to_token_stream(), false);
        reads
    }

    fn code(&mut self, code: TokenStream, mut part: bool) {
        for t in code {
            let before = std::mem::replace(&mut part, false);
            match t {
                TokenTree::Group(g) => self.code(g.stream(), false),
                TokenTree::Punct(p) => part = p.as_char() == '.',
                // That of a field or a method is something else's.
                TokenTree::Ident(_) if before => {}
                t => {
                    let place = at(&t).start;
                    let mut names = HashSet::new();
                    names_in(t.into(), &mut names);
                    names.into_iter().for_each(|n| self.0.entry(n).or_default().push(place));
                }
            }
        }
    }
}

/// What locals have of the lists, for as long as something reads them.
fn held(known: &Known, locals: &Locals, look: &Look, reads: &Reads) -> Vec<Need> {
    let mut out: Vec<Need> = Vec::new();
    let mut by_name: HashMap<String, (String, String, bool)> = HashMap::new();
    let mut parts: Vec<(&Part, &At)> =
        look.spaces.iter().flat_map(|s| s.parts.iter().map(move |p| (p, &s.at))).collect();
    parts.sort_by_key(|(p, _)| p.at.start);
    for (p, space) in parts {
        let Node::Stmt(Stmt::Local(l)) = p.node else { continue };
        let (Pat::Ident(name), Some(init)) = (&l.pat, &l.init) else { continue };
        if known.types.of(&init.expr, locals).is_some_and(|t| known.is_small(&t)) {
            continue;
        }
        let (mut e, mut writes, mut of) = (&*init.expr, false, None);
        while of.is_none() {
            of = part_of(e);
            e = match e {
                Expr::Reference(r) => {
                    writes |= r.mutability.is_some();
                    &r.expr
                }
                Expr::MethodCall(m) if m.method == "clone" => break,
                Expr::MethodCall(m) => {
                    writes |= m.method.to_string().ends_with("_mut");
                    &m.receiver
                }
                Expr::Field(f) => &f.base,
                Expr::Index(i) => &i.expr,
                Expr::Paren(p) => &p.expr,
                Expr::Path(p) => {
                    if let Some((root, list, changes)) =
                        p.path.get_ident().and_then(|n| by_name.get(&n.to_string()))
                    {
                        writes |= changes;
                        of = Some((root.clone(), list.clone()));
                    }
                    break;
                }
                _ => break,
            };
        }
        let Some((root, list)) = of else { continue };
        let name = name.ident.to_string();
        let last = reads.0.get(&name).into_iter().flatten().filter(|at| inside(&(**at..**at), space)).max();
        by_name.insert(name, (root.clone(), list.clone(), writes));
        let made = at(&*init.expr);
        out.push(Need {
            at: p.at.end..last.map_or(p.at.end, |l| *l),
            root,
            what: What::Held(list, made),
            writes,
        });
    }
    out
}

/// The longest loan of an element that can begin before the first of the statements.
fn longest<'a>(
    room: &Room,
    rest: &'a [Part<'a>],
    needs: &'a [Need],
    paths: &HashMap<(usize, usize), &'a Path>,
) -> Option<Loan<'a>> {
    let first = &rest[0];
    let Node::Stmt(_) = first.node else { return None };
    let mut best: Option<Loan> = None;
    let mut seen: HashSet<&str> = HashSet::new();
    for n in needs.iter().filter(|n| inside(&n.at, &first.at)) {
        let What::Element { list, key, .. } = &n.what else { continue };
        let path = *paths.get(&(n.at.start, n.at.end))?;
        if !seen.insert(key) || path.roots.iter().any(|r| *r > first.at.start) || !first.always(&n.at) {
            continue;
        }
        let shown = room.known.names == Names::Parts;
        let has_name = matches!(first.itself(), Some((_, made)) if inside(&n.at, &made) && loan_of(n, &made));
        let until = room.until(first.at.start, path);
        // A local that gets its name again is another one.
        let mine = |o: &&Need| {
            let other = paths.get(&(o.at.start, o.at.end));
            o.root == n.root
                && matches!(&o.what, What::Element { key: k, .. } if k == key)
                && other.is_some_and(|other| other.roots == path.roots)
        };
        // What stands in the way of a loan, that changes the element or not.
        let stops = |part: &At, writes: bool| {
            needs.iter().filter(|o| o.root == n.root && !mine(o)).any(|o| {
                let same = match &o.what {
                    What::Element { list: l, .. } | What::List(l) => same(l, list) && inside(&o.at, part),
                    What::Held(l, made) => {
                        let own = needs.iter().any(|u| mine(&u) && loan_of(u, made));
                        same(l, list) && !own && o.at.start < part.end && part.start < o.at.end
                    }
                    What::All => inside(&o.at, part),
                };
                same && (writes || o.writes)
            })
        };
        let uses = |part: &At| -> Vec<&'a Need> {
            needs.iter().filter(|o| inside(&o.at, part) && mine(o)).collect()
        };
        let mut all: Vec<&Need> = Vec::new();
        let mut has: Vec<String> = Vec::new();
        for (i, part) in rest.iter().enumerate() {
            let Node::Stmt(s) = part.node else { break };
            let more = uses(&part.at);
            let writes = |more: &[&Need]| all.iter().chain(more).any(|u| u.writes);
            // `let unit = &mut self.units[id];` is one already.
            let own = part.itself().filter(|(_, made)| uses(made).iter().any(|u| loan_of(u, made)));
            if let Some((name, made)) = own {
                let until = needs.iter().find(|n| matches!(&n.what, What::Held(_, m) if *m == made));
                let fits = until.is_some_and(|n| !stops(&n.at, writes(&more)));
                if !shown && i > 0 || !(fits && room.bindings(&name) == (1, 0)) {
                    break;
                }
                has.push(name);
            }
            let before = first.at.start..part.at.start;
            let fits = |part: &At, more: &[&Need]| {
                let writes = writes(more);
                !stops(part, writes)
                    && !(writes && stops(&before, true))
                    && more.iter().all(|u| u.at.start < until)
            };
            if fits(&part.at, &more) {
                all.extend(more);
                continue;
            }
            // `if state.speed > 0 {` can still have it, whatever comes then.
            if let Some(head) = head(s) {
                let more = uses(&head);
                // What a pattern takes from it is needed for longer.
                let kept = writes(&more) && takes_apart(s);
                if fits(&head, &more) && !kept && !matches!(s, Stmt::Expr(Expr::ForLoop(_), _)) {
                    all.extend(more);
                }
            }
            break;
        }
        // What has a name already gets no other, but has it wherever that is looked up again.
        let again = has_name && !shown;
        let often = match shown && index_of(&path.code).is_some() || again {
            true => OFTEN_SHOWN,
            false => OFTEN,
        };
        if all.len() >= often && best.as_ref().is_none_or(|b| all.len() > b.uses.len()) {
            best = Some(Loan { rest, path, uses: all, has });
        }
    }
    best
}

/// Whether a loan of one is in the way of a loan of the other. Without a list it is one of everything.
fn same(a: &str, b: &str) -> bool {
    a == b || a.is_empty() || b.is_empty()
}

/// Whether the use is a loan that is all of the expression.
fn loan_of(n: &Need, whole: &At) -> bool {
    matches!(&n.what, What::Element { lent: Some(lent), .. } if lent.at == *whole)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAD: &str = "type UnitId = usize;\n
struct Unit {\nspeed: i32,\nroute: Vec<i32>,\nname: String,\n}\n
struct World {\nunits: Vec<Unit>,\ntime: i32,\n}\n
impl World {\nfn tick(&mut self) {\nself.time += 1;\n}\n\nfn show(unit: &Unit) {}\n}\n\n";

    fn check(old: &str, new: &str) {
        let done = elements(&format!("{HEAD}{old}"), &HashSet::new());
        assert_eq!(done.as_deref().map(|t| t.strip_prefix(HEAD).unwrap()).unwrap_or(old), new);
    }

    #[test]
    fn an_element_that_is_needed_often_has_a_name() {
        check(
            "fn stop(id: UnitId, world: &mut World) {
world.units[id].speed = world.time;
world.units[id].route.clear();
if world.units[id].name.is_empty() {
world.tick();
}
}\n",
            "fn stop(id: UnitId, world: &mut World) {
let unit = &mut world.units[id];
unit.speed = world.time;
unit.route.clear();
if unit.name.is_empty() {
world.tick();
}
}\n",
        );
    }

    #[test]
    fn an_id_that_only_finds_the_element_gives_it_its_name() {
        check(
            "fn stop(unit: UnitId, world: &mut World) {
world.units[unit].speed = 0;
world.units[unit].route.clear();
world.units[unit].name.push('!');
}\n",
            "fn stop(unit: UnitId, world: &mut World) {
let unit = &mut world.units[unit];
unit.speed = 0;
unit.route.clear();
unit.name.push('!');
}\n",
        );
    }

    #[test]
    fn the_name_that_an_element_has_is_used_again() {
        check(
            "fn stop(id: UnitId, world: &mut World) {
let unit = &mut world.units[id];
unit.speed = 0;
world.units[id].route.clear();
}\n",
            "fn stop(id: UnitId, world: &mut World) {
let unit = &mut world.units[id];
unit.speed = 0;
unit.route.clear();
}\n",
        );
    }

    #[test]
    fn an_id_gives_its_name_also_where_a_text_is_filled_in() {
        check(
            "fn show_all(unit: UnitId, world: &World) {
println!(\"{} {} {}\", world.units[unit].name, world.units[unit].speed, world.units[unit].route.len());
}\n",
            "fn show_all(unit: UnitId, world: &World) {
let unit = &world.units[unit];
println!(\"{} {} {}\", unit.name, unit.speed, unit.route.len());
}\n",
        );
    }

    #[test]
    fn an_id_that_is_needed_later_leaves_its_name() {
        check(
            "fn stop(unit: UnitId, world: &mut World) {
world.units[unit].speed = 0;
world.units[unit].route.clear();
world.units[unit].name.push('!');
world.tick();
world.units[unit].speed += 1;
}\n",
            "fn stop(id: UnitId, world: &mut World) {
let unit = &mut world.units[id];
unit.speed = 0;
unit.route.clear();
unit.name.push('!');
world.tick();
world.units[id].speed += 1;
}\n",
        );
    }

    #[test]
    fn a_loan_ends_where_all_is_needed() {
        let text = "fn stop(id: UnitId, world: &mut World) {
world.units[id].speed = 0;
world.tick();
world.units[id].route.clear();
world.tick();
world.units[id].speed += 1;
}\n";
        check(text, text);
    }

    #[test]
    fn a_loan_ends_where_another_element_is_changed() {
        let text = "fn swap(id: UnitId, other: UnitId, world: &mut World) {
world.units[id].speed = 0;
world.units[other].speed = 0;
world.units[id].route.clear();
world.units[other].route.clear();
world.units[id].speed += 1;
}\n";
        check(text, text);
    }

    #[test]
    fn what_is_only_read_is_lent_for_that() {
        check(
            "fn all(id: UnitId, world: &World) -> i32 {
World::show(&world.units[id]);
world.units[id].speed + world.units[id].route[0]
}\n",
            "fn all(id: UnitId, world: &World) -> i32 {
let unit = &world.units[id];
World::show(unit);
unit.speed + unit.route[0]
}\n",
        );
    }

    const SHOWN: &str = "type RunId = usize;\n
struct HunterNetRun {\nhits: i32,\nowner: RunId,\n}\n
enum Kind {\nNet(HunterNetRun),\nIdle,\n}\n
struct Run {\nkind: Kind,\ndone: bool,\n}\n
impl Run {
fn net(&self) -> &HunterNetRun {\nmatch &self.kind {\nKind::Net(net) => net,\n_ => unreachable!(),\n}\n}\n
fn net_mut(&mut self) -> &mut HunterNetRun {\nmatch &mut self.kind {\nKind::Net(net) => net,\n_ => unreachable!(),\n}\n}
}\n
struct World {\nruns: Vec<Run>,\ntime: i32,\n}\n
impl World {\nfn tick(&mut self) {\nself.time += 1;\n}\n}\n\n";

    fn shown(old: &str, new: &str) {
        let done = parts(&format!("{SHOWN}{old}"), &HashSet::new());
        assert_eq!(done.as_deref().map(|t| t.strip_prefix(SHOWN).unwrap()).unwrap_or(old), new);
    }

    #[test]
    fn what_a_method_shows_of_an_element_has_a_name() {
        shown(
            "fn hit(id: RunId, world: &mut World) {
if world.runs[id].net().hits > world.time {
world.runs[id].net_mut().hits -= 1;
}
if world.time > 1 {
let run = world.time;
world.show(run);
}
world.tick();
let net = world.runs[id].net();
println!(\"{}\", net.hits);
println!(\"{}\", world.runs[id].net().owner);
world.runs[id].done = true;
}\n",
            "fn hit(id: RunId, world: &mut World) {
let run = world.runs[id].net_mut();
if run.hits > world.time {
run.hits -= 1;
}
if world.time > 1 {
let run = world.time;
world.show(run);
}
world.tick();
let net = world.runs[id].net();
println!(\"{}\", net.hits);
println!(\"{}\", net.owner);
world.runs[id].done = true;
}\n",
        );
    }

    #[test]
    fn what_a_local_shows_has_a_name_if_nothing_else_needs_the_local() {
        shown(
            "fn hit(run: &mut Run) {
run.net_mut().hits += 1;
run.net_mut().hits *= 2;
run.net_mut().owner = 0;
run.done = run.net().hits > 9;
}\n",
            "fn hit(run: &mut Run) {
let hunter_net_run = run.net_mut();
hunter_net_run.hits += 1;
hunter_net_run.hits *= 2;
hunter_net_run.owner = 0;
run.done = run.net().hits > 9;
}\n",
        );
        let text = "fn hit(run: &mut Run) {
run.net_mut().hits += 1;
run.done = true;
run.net_mut().hits *= 2;
run.done = false;
run.net_mut().owner = 0;
}\n";
        shown(text, text);
    }

    #[test]
    fn one_that_changes_nothing_goes_with_other_looks() {
        shown(
            "fn sum(a: RunId, b: RunId, world: &World) -> i32 {
let both = world.runs[a].net().hits + world.runs[b].net().hits;
both + world.runs[a].net().owner as i32
}\n",
            "fn sum(a: RunId, b: RunId, world: &World) -> i32 {
let run = world.runs[a].net();
let both = run.hits + world.runs[b].net().hits;
both + run.owner as i32
}\n",
        );
    }
}
