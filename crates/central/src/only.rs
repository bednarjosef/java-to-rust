//! What the program has only one of. The object that a program makes once, such as its world or its
//! registry, needs no place where the others find it: what it has is the program's own, its methods
//! are functions, and nobody has to hold it.

use crate::dissolve::{each_list, made_empty};
use crate::generate::root::class_of;
use crate::infer::{Facts, infer, pure};
use crate::ir::*;
use crate::specialize::{Closed, MethodKey, Static, assigns, dissolved};
use crate::touches::{Touches, UNSAID};
use hashbrown::{HashMap, HashSet};
use std::collections::BTreeSet;

/// The constructor of what is left of the class: it has nothing.
const NOTHING: &str = "<nothing>/0";

/// A place that makes an object or calls a method: the method that it is in, unless it is the first
/// value of a static, and whether it can run again within that.
#[derive(Clone)]
struct Site {
    from: Option<MethodKey>,
    again: bool,
}

struct Sites {
    calls: HashMap<MethodKey, Vec<Site>>,
    /// Where objects of each class are made, and by which constructor.
    made: HashMap<String, Vec<(Site, String)>>,
    /// The classes of which two objects are compared by which ones they are.
    compared: HashSet<String>,
    /// The classes whose objects are reached by code that does something besides.
    worked_out: HashSet<String>,
}

impl Sites {
    fn find(p: &Closed) -> Sites {
        let mut out = Sites {
            calls: HashMap::new(),
            made: HashMap::new(),
            compared: HashSet::new(),
            worked_out: HashSet::new(),
        };
        for (k, m) in &p.methods {
            out.look(p, Some(k), m.body.as_deref().unwrap_or_default());
        }
        for s in &p.statics {
            if let Some(e) = &s.init {
                out.look(p, None, &[Stmt { line: e.line, kind: StmtKind::Expr(e.clone()) }]);
            }
        }
        for e in p.classes.values().flat_map(|c| &c.constants).flat_map(|c| &c.args) {
            out.look(p, None, &[Stmt { line: e.line, kind: StmtKind::Expr(e.clone()) }]);
        }
        for k in p.unsaid() {
            out.calls.entry(k.clone()).or_default().push(Site { from: None, again: true });
        }
        out
    }

    fn look(&mut self, p: &Closed, from: Option<&MethodKey>, body: &[Stmt]) {
        // What is in a loop or in a function can run more than once.
        let mut again: HashSet<*const Expr> = HashSet::new();
        {
            let mut all = |body: &[Stmt]| walk(body, &mut |e| _ = again.insert(e), &mut |_| {});
            walk(
                body,
                &mut |e| {
                    if let ExprKind::Lambda { body, .. } = &e.kind {
                        all(body);
                    }
                },
                &mut |_| {},
            );
            walk(body, &mut |_| {}, &mut |s| match &s.kind {
                StmtKind::Loop { .. } => all(std::slice::from_ref(s)),
                StmtKind::Each { body, .. } => all(body),
                _ => {}
            });
        }
        let site = |e: Option<&Expr>| Site {
            from: from.cloned(),
            again: e.is_some_and(|e| again.contains(&std::ptr::from_ref(e))),
        };
        walk(
            body,
            &mut |e| match &e.kind {
                ExprKind::Call { class, method, direct, recv, .. } => {
                    let owners = match direct {
                        true => vec![class.clone()],
                        false => p.targets(class, method).into_iter().map(|(_, o)| o).collect(),
                    };
                    for owner in owners {
                        self.calls.entry((owner, method.clone())).or_default().push(site(Some(e)));
                    }
                    if recv.as_ref().is_some_and(|r| !quiet(p, r)) {
                        self.worked_out.insert(class.clone());
                    }
                }
                ExprKind::Field { obj, class, .. } if !quiet(p, obj) => {
                    self.worked_out.insert(class.clone());
                }
                ExprKind::New { ctor, .. } => {
                    if let Type::Class(c, _) = &e.ty {
                        self.calls.entry((c.clone(), ctor.clone())).or_default().push(site(Some(e)));
                        self.made.entry(c.clone()).or_default().push((site(Some(e)), ctor.clone()));
                    }
                }
                ExprKind::Binary { op: BinOp::Eq | BinOp::Ne, l, r } => {
                    let there = |e: &Expr| !matches!(e.kind, ExprKind::Null);
                    if there(l) && there(r) {
                        for e in [l, r] {
                            if let Type::Class(c, _) = &e.ty {
                                self.compared.insert(c.clone());
                            }
                        }
                    }
                }
                _ => {}
            },
            &mut |_| {},
        );
        walk(body, &mut |_| {}, &mut |s| {
            if let StmtKind::Construct { on: Type::Class(c, _), ctor, .. } = &s.kind {
                self.calls.entry((c.clone(), ctor.clone())).or_default().push(site(None));
            }
        });
    }

    /// Whether the method runs at most once.
    fn once(&self, p: &Closed, k: &MethodKey, within: &mut Vec<MethodKey>) -> bool {
        let none = Vec::new();
        let sites = self.calls.get(k).unwrap_or(&none);
        if *k == p.entry {
            return sites.is_empty();
        }
        let [site] = &sites[..] else { return false };
        if site.again || within.contains(k) {
            return false;
        }
        within.push(k.clone());
        let once = site.from.as_ref().is_none_or(|from| self.once(p, from, within));
        within.pop();
        once
    }
}

/// Whether nothing is lost if the object is not worked out: it is read, or given by methods that do no
/// more than to read it.
fn quiet(p: &Closed, e: &Expr) -> bool {
    reads(p, e, &mut HashSet::new())
}

/// `seen`: the methods that are looked at already, which can ask each other.
fn reads(p: &Closed, e: &Expr, seen: &mut HashSet<MethodKey>) -> bool {
    match &e.kind {
        ExprKind::Call { class, method, recv: Some(recv), args, direct: false, .. } => {
            let targets = p.targets(class, method);
            reads(p, recv, seen)
                && args.iter().all(|a| reads(p, a, seen))
                && !targets.is_empty()
                && targets.into_iter().all(|(_, owner)| {
                    let k = (owner, method.clone());
                    if seen.contains(&k) {
                        return true;
                    }
                    seen.insert(k.clone());
                    let body = p.methods.get(&k).and_then(|m| m.body.as_deref());
                    matches!(body, Some([Stmt { kind: StmtKind::Return(Some(e)), .. }]) if reads(p, e, seen))
                })
        }
        ExprKind::Field { obj, .. } => reads(p, obj, seen),
        ExprKind::Cast(e) => reads(p, e, seen),
        ExprKind::Cond { c, t, e } => reads(p, c, seen) && reads(p, t, seen) && reads(p, e, seen),
        ExprKind::New { ctor, .. } => ctor == NOTHING,
        // A lone object is there.
        ExprKind::Op(name, args) if name == "needed" => args.iter().all(|a| reads(p, a, seen)),
        _ => pure(e),
    }
}

/// The class and all that it extends.
fn own(p: &Closed, class: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut open = vec![class.to_string()];
    while let Some(c) = open.pop() {
        if p.classes.contains_key(&c) && out.insert(c.clone()) {
            open.extend(p.supers(&c).map(str::to_string));
        }
    }
    out
}

/// The classes that the program makes one object of, if it makes any, and nothing else like it.
pub fn only(p: &Closed) -> Vec<String> {
    let sites = Sites::find(p);
    let is = |class: &&String| {
        let Some([(site, ctor)]) = sites.made.get(*class).map(Vec::as_slice) else { return false };
        let own = own(p, class);
        p.classes.get(*class).is_some_and(|c| c.kind == ClassKind::Class)
            // What is left of one has nothing more to give.
            && ctor != NOTHING
            && !site.again
            && site.from.as_ref().is_none_or(|from| sites.once(p, from, &mut Vec::new()))
            && !p.created.iter().any(|c| c != *class && own.iter().any(|o| p.extends(c, o)))
            && !own.iter().any(|c| sites.compared.contains(c) || sites.worked_out.contains(c))
    };
    p.created.iter().filter(is).cloned().collect()
}

/// Those of the classes that the program makes only one object of, and all others of that kind that
/// hold one of them, or hold what does.
pub fn and_holders(p: &Closed, classes: &HashSet<String>) -> HashSet<String> {
    let all = only(p);
    let mut out: HashSet<String> = all.iter().filter(|c| classes.contains(*c)).cloned().collect();
    loop {
        let known: BTreeSet<String> = out.iter().flat_map(|c| own(p, c)).collect();
        let holds = |c: &&String| {
            let own = own(p, c);
            let mut fields = own.iter().flat_map(|c| &p.classes[c].fields);
            fields.any(|f| matches!(&f.ty, Type::Class(c, _) if known.contains(c)))
        };
        let more: Vec<String> = all.iter().filter(|c| !out.contains(*c)).filter(holds).cloned().collect();
        if more.is_empty() {
            return out;
        }
        out.extend(more);
    }
}

/// The program without the lone objects that are `wanted`, nor the one that `main` works with, as that
/// is what holds the others then.
pub fn flat(p: &Closed, mut wanted: impl FnMut(&Closed, &str) -> bool) -> Option<Closed> {
    let whole = {
        let mut p = p.clone();
        crate::made::undone(&mut p);
        p
    };
    let p = &whole;
    let root = class_of(p);
    let all = only(p);
    let mut out: Option<Closed> = None;
    for class in all.iter().filter(|c| root.as_ref() != Some(c)) {
        let from = out.as_ref().unwrap_or(p);
        if wanted(from, class)
            && let Some(with) = without(from, class)
        {
            out = Some(with);
        }
    }
    if let Some(root) = root.filter(|c| all.contains(c))
        && (out.is_some() || wanted(p, &root))
        && let Some(mut with) = without(out.as_ref().unwrap_or(p), &root)
    {
        with.whole = Some(root);
        out = Some(with);
    }
    let mut out = out?;
    forget(&mut out);
    dissolved(&mut out);
    // What they handed on is where all can find it now.
    // What is run in place then can hand on less again.
    let (mut idle, mut turn) = (0, 0);
    while idle < 2 && turn < 6 {
        let improve = [by_name, crate::passed::improve][turn % 2];
        idle += 1;
        if let Some(with) = improve(&out, &infer(&out)) {
            out = with;
            dissolved(&mut out);
            idle = 0;
        }
        turn += 1;
    }
    if crate::tokens::flags(&mut out, NOTHING) {
        dissolved(&mut out);
    }
    crate::made::improve(&mut out);
    crate::later::begin_alone(&mut out);
    Some(out)
}

/// How many places can hold the object: variables, fields and parameters.
pub fn holders(p: &Closed, class: &str) -> usize {
    let own = own(p, class);
    let holds = |t: &Type| matches!(t, Type::Class(c, _) if own.contains(c));
    let fields = p.classes.values().flat_map(|c| &c.fields).filter(|f| holds(&f.ty)).count();
    let fields = fields + p.statics.iter().filter(|s| holds(&s.ty)).count();
    fields + p.methods.values().flat_map(|m| &m.params).filter(|q| holds(&q.ty)).count()
}

/// The program without the object of the class: what it has are statics.
fn without(p: &Closed, class: &str) -> Option<Closed> {
    let own = own(p, class);
    let mut makers = Vec::new();
    let mut constructs = HashSet::new();
    for m in p.methods.values() {
        walk(
            m.body.as_deref().unwrap_or_default(),
            &mut |e| {
                if let ExprKind::New { ctor, args } = &e.kind
                    && matches!(&e.ty, Type::Class(c, _) if c == class)
                {
                    makers.push((ctor.clone(), args.clone()));
                }
            },
            &mut |s| {
                if let StmtKind::Construct { on: Type::Class(c, _), ctor, .. } = &s.kind {
                    constructs.insert((c.clone(), ctor.clone()));
                }
            },
        );
    }
    let [(ctor, args)] = &makers[..] else { return None };
    let maker = (class.to_string(), ctor.clone());
    if constructs.contains(&maker) || !p.methods.contains_key(&maker) {
        return None;
    }
    let given = given(p, &maker, &own);
    let mut out = p.clone();
    // What a field always begins with is the static's first value.
    let mut first: HashMap<(String, String), Expr> = HashMap::new();
    if let Some(body) = &mut out.methods.get_mut(&maker).expect("asked above").body {
        let times = |place: &(String, String)| given.iter().filter(|(p, _)| p == place).count();
        let params = &p.methods[&maker].params;
        // What a parameter is given, unless it gets something else on the way, or is named again as what
        // is made for it only once.
        let argument = |n: &str| {
            let value = params.iter().position(|q| q.name == n).map(|i| &args[i])?;
            let whole = p.methods[&maker].body.as_deref().unwrap_or_default();
            let mut named = 0;
            let mut see = |e: &Expr| named += usize::from(matches!(&e.kind, ExprKind::Local(m) if m == n));
            walk(whole, &mut see, &mut |_| {});
            let literal = is_literal(value) || matches!(value.kind, ExprKind::Enum { .. });
            (!assigns(whole, n) && (literal || named == 1)).then_some(value)
        };
        let mut at = 0;
        body.retain(|s| {
            at += 1;
            let StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) = &s.kind else {
                return true;
            };
            let ExprKind::Field { class, name, .. } = &target.kind else { return true };
            let place = (class.clone(), name.clone());
            // It is made once, with these arguments.
            let value = match &value.kind {
                ExprKind::Local(n) => argument(n).unwrap_or(value),
                _ => value,
            };
            if !given.contains(&(place.clone(), at - 1)) || times(&place) > 1 || !fixed(value) {
                return true;
            }
            first.insert(place, value.clone());
            false
        });
    }
    let mut next = p.exprs;
    let mut number = || {
        next += 1;
        next - 1
    };
    let ty = Type::Class(class.to_string(), Vec::new());
    let nothing = |id: ExprId, line: u32| Expr {
        id,
        ty: ty.clone(),
        line,
        kind: ExprKind::New { ctor: NOTHING.to_string(), args: Vec::new() },
    };
    let changed = |mine: bool, e: &mut Expr| {
        let kind = match &mut e.kind {
            ExprKind::This if mine => nothing(e.id, e.line).kind,
            ExprKind::Field { class, name, .. } if own.contains(class) => {
                ExprKind::Static { class: std::mem::take(class), name: std::mem::take(name) }
            }
            // What the library calls stays with what is left of the class.
            ExprKind::Call { class: on, method, recv, direct, .. }
                if own.contains(on) && recv.is_some() && !UNSAID.contains(&method.as_str()) =>
            {
                if !*direct && let Some(owner) = p.implementation(class, method) {
                    *on = owner;
                }
                (*recv, *direct) = (None, true);
                return;
            }
            ExprKind::New { ctor, args } if e.ty == ty && *ctor != NOTHING => ExprKind::Call {
                class: class.to_string(),
                on: None,
                method: std::mem::take(ctor),
                recv: None,
                args: std::mem::take(args),
                direct: true,
                targs: Vec::new(),
            },
            _ => return,
        };
        e.kind = kind;
    };
    let short = p.classes[class].short.clone();
    for (k, m) in out.methods.iter_mut() {
        let mine = own.contains(&k.0);
        let Some(body) = &mut m.body else { continue };
        rewrite_stmts(body, &mut |e| changed(mine && m.kind != MethodKind::Static, e));
        if !mine || m.kind == MethodKind::Static {
            continue;
        }
        if m.kind == MethodKind::Ctor {
            let whole = *k == maker;
            each_list(body, &mut |list| {
                list.retain(|s| !matches!(s.kind, StmtKind::Fields));
                for s in list {
                    if let StmtKind::Construct { on: Type::Class(c, _), ctor, args } = &mut s.kind {
                        let kind = ExprKind::Call {
                            class: std::mem::take(c),
                            on: None,
                            method: std::mem::take(ctor),
                            recv: None,
                            args: std::mem::take(args),
                            direct: true,
                            targs: Vec::new(),
                        };
                        s.kind = StmtKind::Expr(Expr { id: number(), ty: Type::Void, line: s.line, kind });
                    } else if let StmtKind::Return(value @ None) = &mut s.kind
                        && whole
                    {
                        *value = Some(nothing(number(), s.line));
                    }
                }
            });
            m.ret = Type::Void;
            m.short = format!("init{short}");
            if whole {
                m.ret = ty.clone();
                let line = body.last().map_or(m.line, |s| s.line);
                body.push(Stmt { line, kind: StmtKind::Return(Some(nothing(number(), line))) });
            }
        }
        if !UNSAID.contains(&k.1.as_str()) {
            m.kind = MethodKind::Static;
        }
    }
    for e in out.statics.iter_mut().filter_map(|s| s.init.as_mut()) {
        rewrite(e, &mut |e| changed(false, e));
    }
    let constants = out.classes.values_mut().flat_map(|c| &mut c.constants).flat_map(|c| &mut c.args);
    constants.for_each(|e| rewrite(e, &mut |e| changed(false, e)));
    for c in &own {
        let of = out.classes.get_mut(c).expect("it is one of the program's");
        for f in std::mem::take(&mut of.fields) {
            let key = (c.clone(), f.name.clone());
            let init = first.remove(&key);
            // A field can say that it is not to change, and be given its value by the constructor.
            let is_final = f.is_final && init.is_some();
            if given.iter().any(|(place, _)| *place == key) {
                out.given.insert(key);
            }
            out.statics.push(Static { class: c.clone(), name: f.name, ty: f.ty, init, is_final });
        }
    }
    let empty = Method {
        name: NOTHING.to_string(),
        short,
        kind: MethodKind::Ctor,
        params: Vec::new(),
        ret: Type::Void,
        body: Some(Vec::new()),
        tparams: Vec::new(),
        tests: Vec::new(),
        line: 0,
    };
    out.methods.insert((class.to_string(), NOTHING.to_string()), empty);
    out.exprs = next;
    out.held.insert(class.to_string(), holders(p, class));
    out.lone.extend(own);
    Some(out)
}

/// The classes of which the program had one object that is in what it shares now, that first after
/// which this is called: the class that `main` works with, unless others were held in far more places.
/// Those are what the program is about.
pub fn whole(p: &Closed) -> Vec<&str> {
    let had = |c: &String| p.statics.iter().filter(|s| s.class == *c).count();
    let mut all: Vec<(&String, usize)> = p.held.iter().map(|(c, held)| (c, *held)).collect();
    all.sort_by_key(|(c, held)| (std::cmp::Reverse((*held, had(c))), c.len()));
    let mut whole: Vec<&str> = all.iter().map(|(c, _)| c.as_str()).collect();
    if let Some(main) = &p.whole {
        let held = p.held.get(main).map_or(1, |held| (*held).max(1));
        let more = all.iter().take_while(|(c, n)| *c != main && *n > 5 * held).count();
        whole.retain(|c| c != main);
        whole.insert(more, main);
    }
    whole
}

/// The classes of which something is left that code still hands around, though it has nothing.
pub fn left(p: &Closed) -> HashSet<String> {
    let mut out = HashSet::new();
    crate::dissolve::each_expr(p, &mut |e| {
        if let (ExprKind::New { ctor, .. }, Type::Class(c, _)) = (&e.kind, &e.ty)
            && ctor == NOTHING
        {
            out.insert(c.clone());
        }
    });
    out
}

/// How many fields what a program shares has at most without parts.
const FIELDS: usize = 16;

/// The parts of what the program shares, if that would have too many fields otherwise: each object
/// that there is one of and that has more than two fields. Says for each static in one which class that
/// was, and what the field was called there.
pub fn parts(p: &Closed) -> HashMap<(String, String), (String, String)> {
    let mut shared = p.statics.iter().filter(|s| s.ty != Type::Void && (!s.is_final || s.init.is_none()));
    if shared.clone().count() <= FIELDS {
        return HashMap::new();
    }
    let whole = whole(p);
    let of_object =
        |class: &str| whole.iter().skip(1).find(|c| p.lone.contains(class) && p.extends(c, class));
    let mut out: HashMap<(String, String), (String, String)> = HashMap::new();
    for s in &p.statics {
        let key = (s.class.clone(), s.name.clone());
        let joined = p.joined.get(&key).cloned();
        if let Some(of) = joined.or_else(|| of_object(&s.class).map(|c| (c.to_string(), s.name.clone()))) {
            out.insert(key, of);
        }
    }
    let mut fields: HashMap<String, usize> = HashMap::new();
    for of in shared.by_ref().filter_map(|s| out.get(&(s.class.clone(), s.name.clone()))) {
        *fields.entry(of.0.clone()).or_default() += 1;
    }
    out.retain(|_, of| fields.get(&of.0).is_some_and(|n| *n > 2));
    out
}

/// Whether the value is the same whenever it is worked out: a literal, or a new container.
fn fixed(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Bool(_) | ExprKind::Int(_) | ExprKind::Float(_) | ExprKind::Char(_) => true,
        ExprKind::Str(_) | ExprKind::Enum { .. } => true,
        ExprKind::Op(name, args) => made_empty(name) && args.iter().all(fixed),
        ExprKind::NewArray(dims) => dims.iter().all(fixed),
        ExprKind::Items(items) => items.iter().all(fixed),
        ExprKind::Cast(e) => fixed(e),
        _ => false,
    }
}

/// The fields that the constructor gives a value before anything can read them, each with the
/// statement that does it.
fn given(p: &Closed, maker: &MethodKey, own: &BTreeSet<String>) -> HashSet<((String, String), usize)> {
    let touches = Touches::find(p);
    let body = p.methods[maker].body.as_deref().unwrap_or_default();
    let mut out = HashSet::new();
    for (i, s) in body.iter().enumerate() {
        if let StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) = &s.kind
            && let ExprKind::Field { class, name, obj } = &target.kind
            && matches!(obj.kind, ExprKind::This)
            && own.contains(class)
            && !matches!(value.kind, ExprKind::Null)
        {
            let place = (class.clone(), name.clone());
            let of = Stmt { line: s.line, kind: StmtKind::Expr((**value).clone()) };
            if !touches.touched(p, &body[..i], &place) && !touches.touched(p, &[of], &place) {
                out.insert((place, i));
            }
        }
    }
    out
}

/// Where a value goes, or what gives it.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
enum Place {
    Field(String, String),
    Static(String, String),
    Local(MethodKey, String),
    Result(MethodKey),
}

/// What the method gives. A call on an object can run any method of the name, so that those are one
/// place.
fn result(p: &Closed, k: &MethodKey) -> Place {
    let on_nothing = p.methods.get(k).is_some_and(|m| m.kind == MethodKind::Static);
    Place::Result((if on_nothing { k.0.clone() } else { String::new() }, k.1.clone()))
}

/// Takes away what still names lone objects, where nothing asks whether they are there: they are given
/// from one to the next, and nobody does anything with them.
fn forget(p: &mut Closed) {
    let lone = std::mem::take(&mut p.lone);
    if lone.is_empty() {
        return;
    }
    let is = |t: &Type| matches!(t, Type::Class(c, _) if lone.contains(c));
    worked_out_first(p, &is);
    let Given { asked, idle } = given_on(p, &is);
    let gone = |place: &Place| !asked.contains(place);
    let left = |c: &String| {
        let one = |k: &&MethodKey| k.1 == NOTHING && (k.0 == *c || p.extends(&k.0, c));
        Some((c.clone(), p.methods.keys().find(one)?.0.clone()))
    };
    let left: HashMap<String, String> = lone.iter().filter_map(left).collect();
    let results = p.methods.iter().filter(|(k, m)| is(&m.ret) && gone(&result(p, k)));
    let results: HashSet<MethodKey> = results.map(|(k, _)| k.clone()).collect();
    let calls: HashSet<Place> = results.iter().map(|k| result(p, k)).collect();
    let statics = p.methods.iter().filter(|(_, m)| m.kind == MethodKind::Static);
    let statics: HashSet<MethodKey> = statics.map(|(k, _)| k.clone()).collect();
    for (k, m) in &mut p.methods {
        if results.contains(k) {
            m.ret = Type::Void;
        }
        let Some(body) = &mut m.body else { continue };
        rewrite_stmts(body, &mut |e| {
            if idle.contains(&std::ptr::from_ref::<Expr>(e))
                && let Type::Class(c, _) = &e.ty
                && let Some(one) = left.get(c)
            {
                *e = Expr { id: e.id, ..nothing(one, e.line) };
            }
        });
        each_list(body, &mut |list| {
            let mut out = Vec::with_capacity(list.len());
            for mut s in std::mem::take(list) {
                let line = s.line;
                let mut run = |e: Expr| {
                    if !is_literal(&e) && !pure(&e) {
                        out.push(Stmt { line, kind: StmtKind::Expr(e) });
                    }
                };
                match &mut s.kind {
                    StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. })
                        if is(&target.ty) && place_of(k, target).is_some_and(|place| gone(&place)) =>
                    {
                        run((**value).clone());
                        continue;
                    }
                    StmtKind::Let { name, ty, init }
                        if is(ty) && gone(&Place::Local(k.clone(), name.clone())) =>
                    {
                        init.take().into_iter().for_each(run);
                        continue;
                    }
                    StmtKind::Return(value)
                        if results.contains(k)
                            && value.as_ref().is_some_and(|e| is(&e.ty) || e.ty == Type::Null) =>
                    {
                        value.take().into_iter().for_each(run);
                    }
                    _ => {}
                }
                out.push(s);
            }
            *list = out;
        });
        if results.contains(k) && matches!(body.last(), Some(Stmt { kind: StmtKind::Return(None), .. })) {
            body.pop();
        }
        rewrite_stmts(body, &mut |e| {
            if let ExprKind::Call { class, method, .. } = &e.kind
                && is(&e.ty)
            {
                let k = (class.clone(), method.clone());
                let of = if statics.contains(&k) { k.0 } else { String::new() };
                if calls.contains(&Place::Result((of, k.1))) {
                    e.ty = Type::Void;
                }
            }
        });
    }
    p.statics.retain(|s| !is(&s.ty) || !gone(&Place::Static(s.class.clone(), s.name.clone())));
    p.lone = lone;
}

/// What is left of the lone object of the class.
fn nothing(class: &str, line: u32) -> Expr {
    let kind = ExprKind::New { ctor: NOTHING.to_string(), args: Vec::new() };
    Expr { id: 0, ty: Type::Class(class.to_string(), Vec::new()), line, kind }
}

/// Works out the object that is made as an argument before the statement that needs it, if what comes
/// before it there stays what it is.
fn worked_out_first(p: &mut Closed, is: &dyn Fn(&Type) -> bool) {
    let still = |e: &Expr| matches!(e.kind, ExprKind::Local(_)) || is_literal(e);
    for m in p.methods.values_mut() {
        each_list(m.body.get_or_insert_default(), &mut |list| {
            let mut out = Vec::with_capacity(list.len());
            for mut s in std::mem::take(list) {
                let value = match &mut s.kind {
                    StmtKind::Let { init: Some(e), .. } | StmtKind::Return(Some(e)) => Some(e),
                    StmtKind::Expr(Expr { kind: ExprKind::Assign { value, .. }, .. }) => Some(&mut **value),
                    StmtKind::Expr(e) => Some(e),
                    _ => None,
                };
                if let Some(Expr {
                    kind: ExprKind::New { args, .. } | ExprKind::Call { args, recv: None, .. },
                    ..
                }) = value
                    && let Some(e) = args.iter_mut().find(|a| !still(a))
                    && matches!(e.kind, ExprKind::Call { recv: None, .. })
                    && is(&e.ty)
                    && let Type::Class(c, _) = &e.ty
                {
                    let first = Expr { id: e.id, ..nothing(c, e.line) };
                    let first = std::mem::replace(e, first);
                    out.push(Stmt { line: s.line, kind: StmtKind::Expr(first) });
                }
                out.push(s);
            }
            *list = out;
        });
    }
}

fn is_literal(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Bool(_) | ExprKind::Int(_) | ExprKind::Float(_) | ExprKind::Char(_) => true,
        ExprKind::Str(_) | ExprKind::Null => true,
        ExprKind::New { ctor, .. } => ctor == NOTHING,
        _ => false,
    }
}

fn place_of(k: &MethodKey, e: &Expr) -> Option<Place> {
    match &e.kind {
        ExprKind::Local(n) => Some(Place::Local(k.clone(), n.clone())),
        ExprKind::Field { class, name, obj } if pure(obj) => Some(Place::Field(class.clone(), name.clone())),
        ExprKind::Static { class, name } => Some(Place::Static(class.clone(), name.clone())),
        _ => None,
    }
}

/// How lone objects go from one place to the next.
struct Given {
    /// The places of which something asks more than to give what they hold to another place.
    asked: HashSet<Place>,
    /// What is only given to places that nothing asks, by where it is, as copies can have the same
    /// number.
    idle: HashSet<*const Expr>,
}

fn given_on(p: &Closed, is: &dyn Fn(&Type) -> bool) -> Given {
    let at = |e: &Expr| std::ptr::from_ref(e);
    let mut asked: HashSet<Place> = HashSet::new();
    let mut to: HashMap<*const Expr, Vec<Place>> = HashMap::new();
    // What a statement can work out on its own.
    let mut whole: HashSet<*const Expr> = HashSet::new();
    let mut targets: HashSet<*const Expr> = HashSet::new();
    let bodies = || p.methods.iter().map(|(k, m)| (k, m.body.as_deref().unwrap_or_default()));
    let params = |k: &MethodKey| {
        let params = p.methods.get(k).map(|m| m.params.iter());
        params.into_iter().flatten().map(|q| Place::Local(k.clone(), q.name.clone())).collect::<Vec<_>>()
    };
    for (k, body) in bodies() {
        let mut inner: HashSet<*const Expr> = HashSet::new();
        walk(
            body,
            &mut |e| {
                if let ExprKind::Lambda { body, method, .. } = &e.kind {
                    // A function that stands for the method gives what it gives.
                    asked.extend(method.iter().map(|m| Place::Result((String::new(), m.clone()))));
                    walk(body, &mut |e| _ = inner.insert(at(e)), &mut |_| {});
                }
            },
            &mut |_| {},
        );
        let mut args = |args: &[Expr], callees: &[MethodKey]| {
            let places: Vec<Vec<Place>> = callees.iter().map(params).collect();
            for (i, a) in args.iter().enumerate().filter(|(_, a)| is(&a.ty)) {
                let places: Vec<Place> = places.iter().filter_map(|q| q.get(i).cloned()).collect();
                ways(a, &mut |a| _ = to.insert(at(a), places.clone()));
            }
        };
        walk(
            body,
            &mut |e| match &e.kind {
                ExprKind::Call { class, method, direct: true, args: given, .. } => {
                    args(given, &[(class.clone(), method.clone())]);
                }
                ExprKind::Call { class, method, args: given, .. } => {
                    let callees = p.targets(class, method).into_iter().map(|(_, o)| (o, method.clone()));
                    args(given, &callees.collect::<Vec<_>>());
                }
                ExprKind::New { ctor, args: given } => {
                    if let Type::Class(c, _) = &e.ty {
                        args(given, &[(c.clone(), ctor.clone())]);
                    }
                }
                _ => {}
            },
            &mut |_| {},
        );
        walk(body, &mut |_| {}, &mut |s| {
            if let StmtKind::Construct { on: Type::Class(c, _), ctor, args: given } = &s.kind {
                args(given, &[(c.clone(), ctor.clone())]);
            }
        });
        let mut statement = |e: &Expr, places: &[Place], whole: &mut HashSet<*const Expr>| {
            ways(e, &mut |e| _ = to.insert(at(e), places.to_vec()));
            if !inner.contains(&at(e)) {
                whole.insert(at(e));
            }
        };
        walk(body, &mut |_| {}, &mut |s| match &s.kind {
            StmtKind::Expr(e) => {
                statement(e, &[], &mut whole);
                if let ExprKind::Assign { target, value } = &e.kind
                    && is(&target.ty)
                    && let Some(place) = place_of(k, target)
                {
                    targets.insert(at(target));
                    statement(value, &[place], &mut whole);
                }
            }
            StmtKind::Let { name, init: Some(e), .. } if is(&e.ty) => {
                statement(e, &[Place::Local(k.clone(), name.clone())], &mut whole);
            }
            StmtKind::Return(Some(e)) if is(&e.ty) && !inner.contains(&at(e)) => {
                statement(e, &[result(p, k)], &mut whole);
            }
            _ => {}
        });
    }
    let mut from: HashMap<Place, Vec<Place>> = HashMap::new();
    let mut idle: Vec<(&Expr, &Vec<Place>)> = Vec::new();
    for (k, body) in bodies() {
        walk(
            body,
            &mut |e| {
                if !is(&e.ty) || targets.contains(&at(e)) {
                    return;
                }
                let source = match &e.kind {
                    ExprKind::Call { class, method, .. } => Some(result(p, &(class.clone(), method.clone()))),
                    ExprKind::Assign { target, .. } if !targets.contains(&at(target)) => place_of(k, target),
                    _ => place_of(k, e),
                };
                let Some(places) = to.get(&at(e)) else {
                    asked.extend(source);
                    return;
                };
                let alone = whole.contains(&at(e)) && matches!(e.kind, ExprKind::Call { .. });
                if quiet(p, e) {
                    idle.push((e, places));
                } else if !alone {
                    asked.extend(places.iter().cloned());
                }
                for place in places {
                    from.entry(place.clone()).or_default().extend(source.clone());
                }
                if matches!(e.kind, ExprKind::Assign { .. }) {
                    asked.extend(source);
                }
            },
            &mut |_| {},
        );
    }
    let mut open: Vec<Place> = asked.iter().cloned().collect();
    while let Some(place) = open.pop() {
        for source in from.get(&place).into_iter().flatten() {
            if asked.insert(source.clone()) {
                open.push(source.clone());
            }
        }
    }
    let idle = idle.into_iter().filter(|(_, to)| !to.iter().any(|q| asked.contains(q)));
    Given { idle: idle.map(|(e, _)| at(e)).collect(), asked }
}

/// Calls `f` on `e` and on what it can be the value of.
fn ways(e: &Expr, f: &mut dyn FnMut(&Expr)) {
    f(e);
    match &e.kind {
        ExprKind::Cond { t, e, .. } => {
            ways(t, f);
            ways(e, f);
        }
        ExprKind::Cast(e) => ways(e, f),
        ExprKind::Op(name, args) if name == "needed" => args.iter().for_each(|a| ways(a, f)),
        _ => {}
    }
}

/// The program with what the static has named by the static, where a parameter, a field or a local can
/// hold nothing else. Lone objects were handed on with what they had: their lists, and the others'.
fn by_name(p: &Closed, f: &Facts) -> Option<Closed> {
    let mut times: HashMap<(&str, &str), usize> = HashMap::new();
    for (k, m) in &p.methods {
        let once = k.1.starts_with("<init>") && p.lone.contains(&k.0);
        let mut see = |e: &Expr| {
            if let ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } = &e.kind
                && let ExprKind::Static { class, name } = &target.kind
                && let Some(s) = p.statics.iter().find(|s| s.class == *class && s.name == *name)
            {
                *times.entry((&s.class, &s.name)).or_default() += if once { 1 } else { 2 };
            }
        };
        walk(m.body.as_deref().unwrap_or_default(), &mut see, &mut |_| {});
    }
    let first = |s: &Static| {
        let given = times.get(&(s.class.as_str(), s.name.as_str())).copied().unwrap_or(0);
        given + usize::from(s.init.as_ref().is_some_and(|e| !matches!(e.kind, ExprKind::Null)))
    };
    let object = |t: &Type| !t.is_prim() && !matches!(t, Type::Str | Type::Void | Type::Any);
    let fixed: HashMap<(&str, &str), &Static> = p
        .statics
        .iter()
        .filter(|s| object(&s.ty) && first(s) == 1)
        .map(|s| ((s.class.as_str(), s.name.as_str()), s))
        .collect();
    if fixed.is_empty() {
        return None;
    }
    let sources = sources(p, &object);
    // What each place can hold, as far as it is known: `None` for more than one thing.
    let mut held: HashMap<&Place, Option<(&str, &str)>> = HashMap::new();
    let mut going = true;
    while going {
        going = false;
        for (place, from) in &sources {
            if matches!(held.get(place), Some(None)) {
                continue;
            }
            let mut all: Option<Option<(&str, &str)>> = None;
            for source in from {
                let one = match source {
                    Some(Place::Static(c, n)) => {
                        Some(fixed.get_key_value(&(c.as_str(), n.as_str())).map(|(k, _)| *k))
                    }
                    Some(q) if sources.contains_key(q) => held.get(q).copied(),
                    _ => Some(None),
                };
                all = match (all, one) {
                    (all, None) => all,
                    (None, one) => one,
                    (Some(a), Some(b)) => Some(a.filter(|a| Some(*a) == b)),
                };
            }
            if let Some(all) = all
                && held.get(place) != Some(&all)
            {
                held.insert(place, all);
                going = true;
            }
        }
    }
    let there = |place: &Place| match place {
        Place::Field(c, n) => f.fields.get(&(c.clone(), n.clone())).is_some_and(|t| !f.null(*t)),
        _ => true,
    };
    let held: HashMap<&Place, &Static> = held
        .into_iter()
        .filter(|(place, _)| there(place))
        .filter_map(|(place, s)| Some((place, fixed[&s?])))
        .collect();
    if held.is_empty() {
        return None;
    }
    let mut out = p.clone();
    let mut changed = false;
    for (k, m) in &mut out.methods {
        let Some(body) = &mut m.body else { continue };
        // A place that is given something keeps its own name there.
        let mut targets: HashSet<*const Expr> = HashSet::new();
        let mut see = |e: &Expr| {
            if let ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } = &e.kind {
                targets.insert(std::ptr::from_ref(&**target));
            }
        };
        walk(body, &mut see, &mut |_| {});
        rewrite_stmts(body, &mut |e| {
            if object(&e.ty)
                && !targets.contains(&std::ptr::from_ref::<Expr>(e))
                && let Some(place) = place_of(k, e)
                && !matches!(place, Place::Static(..))
                && let Some(s) = held.get(&place)
            {
                e.kind = ExprKind::Static { class: s.class.clone(), name: s.name.clone() };
                e.ty = s.ty.clone();
                changed = true;
            }
        });
    }
    changed.then_some(out)
}

/// What gives each parameter, field and local that holds an object its values: other places, or `None`
/// for anything else. A place that something else can give a value is not among them.
fn sources(p: &Closed, is: &dyn Fn(&Type) -> bool) -> HashMap<Place, Vec<Option<Place>>> {
    let mut out: HashMap<Place, Vec<Option<Place>>> = HashMap::new();
    let mut bound: Vec<Place> = Vec::new();
    let mut give = |k: Option<&MethodKey>, place: Place, value: &Expr| {
        let none = (String::new(), String::new());
        out.entry(place).or_default().push(place_of(k.unwrap_or(&none), value));
    };
    let args = |k: Option<&MethodKey>, args: &[Expr], callee: &MethodKey, give: &mut Give| {
        let Some(m) = p.methods.get(callee) else { return };
        for (q, a) in m.params.iter().zip(args).filter(|(q, _)| is(&q.ty)) {
            give(k, Place::Local(callee.clone(), q.name.clone()), a);
        }
    };
    type Give<'a> = dyn FnMut(Option<&MethodKey>, Place, &Expr) + 'a;
    let mut each = |k: Option<&MethodKey>, body: &[Stmt]| {
        walk(
            body,
            &mut |e| match &e.kind {
                ExprKind::Call { class, method, direct: true, args: given, .. } => {
                    args(k, given, &(class.clone(), method.clone()), &mut give);
                }
                ExprKind::Call { class, method, args: given, .. } => {
                    for (_, owner) in p.targets(class, method) {
                        args(k, given, &(owner, method.clone()), &mut give);
                    }
                }
                ExprKind::New { ctor, args: given } => {
                    if let Type::Class(c, _) = &e.ty {
                        args(k, given, &(c.clone(), ctor.clone()), &mut give);
                    }
                }
                ExprKind::Assign { target, value } if is(&target.ty) => {
                    let none = (String::new(), String::new());
                    let place = match &target.kind {
                        ExprKind::Field { class, name, .. } => {
                            Some(Place::Field(class.clone(), name.clone()))
                        }
                        _ => place_of(k.unwrap_or(&none), target),
                    };
                    if let Some(place) = place {
                        give(k, place, value);
                    }
                }
                _ => {}
            },
            &mut |_| {},
        );
        walk(body, &mut |_| {}, &mut |s| match &s.kind {
            StmtKind::Construct { on: Type::Class(c, _), ctor, args: given } => {
                args(k, given, &(c.clone(), ctor.clone()), &mut give);
            }
            StmtKind::Let { name, ty, init: Some(e) } if is(ty) => {
                give(k, Place::Local(k.expect("it is in a method").clone(), name.clone()), e);
            }
            StmtKind::Each { name, .. } => bound.extend(k.map(|k| Place::Local(k.clone(), name.clone()))),
            _ => {}
        });
    };
    for (k, m) in &p.methods {
        each(Some(k), m.body.as_deref().unwrap_or_default());
    }
    let inits = p.statics.iter().filter_map(|s| s.init.as_ref());
    let constants = p.classes.values().flat_map(|c| &c.constants).flat_map(|c| &c.args);
    for e in inits.chain(constants) {
        each(None, &[Stmt { line: e.line, kind: StmtKind::Expr(e.clone()) }]);
    }
    bound.iter().for_each(|place| _ = out.remove(place));
    // What the library calls gets something from it.
    for (class, method) in p.unsaid() {
        let key = (class.clone(), method.clone());
        out.retain(|place, _| !matches!(place, Place::Local(k, _) if *k == key));
    }
    out
}
