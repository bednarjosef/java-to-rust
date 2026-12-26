//! What an object is given right after it was made, it has from the outset.
//!
//! ```text
//! View view = new View();              let view = View::new(name, side);
//! view.setName(name);
//! view.setSide(side);
//! ```
//!
//! Languages with classes often make an object empty and fill it by one call after the other. Where
//! each place that makes an object of a class goes on to give it a field before it does anything else
//! with it, the value is one that the constructor takes. The field is never without it then.

use crate::dissolve::{Made, Numbers, each_list, made_empty, takes_fields};
use crate::infer::pure;
use crate::ir::*;
use crate::specialize::{Closed, MethodKey, assigns};
use crate::touches;
use hashbrown::{HashMap, HashSet};

type Field = (String, String);

/// How many statements that have nothing to do with the object can stand before the last thing that
/// it is given.
const BETWEEN: usize = 12;

/// How many values a constructor takes at the most, with those that it took before.
const MOST: usize = 24;

pub fn give(p: &mut Closed) {
    let mut refused = HashSet::new();
    while let Some(k) = given(p, &refused) {
        refused.insert(k);
    }
}

/// The program with such constructors, or the first one that cannot be one of them.
fn given(p: &mut Closed, refused: &HashSet<MethodKey>) -> Option<MethodKey> {
    // What the objects of each constructor are given by those that make them.
    let mut sites: HashMap<MethodKey, Vec<Vec<(Field, Kind)>>> = HashMap::new();
    let mut made: HashMap<MethodKey, usize> = HashMap::new();
    let mut taken: HashSet<MethodKey> = HashSet::new();
    let quiet = Quiet::new(p);
    let mut bodies: Vec<Vec<Stmt>> = p.methods.values().filter_map(|m| m.body.clone()).collect();
    for body in &mut bodies {
        let mut see = |e: &Expr| maker(e).into_iter().for_each(|k| *made.entry(k).or_default() += 1);
        walk(body, &mut see, &mut |s| {
            if let StmtKind::Construct { on: Type::Class(c, _), ctor, .. } = &s.kind {
                taken.insert((c.clone(), ctor.clone()));
            }
        });
        each_list(body, &mut |list| {
            for i in 0..list.len() {
                let Some(g) = Given::after(&list[i..], &quiet) else { continue };
                sites.entry(g.maker.clone()).or_default().push(g.said());
            }
        });
    }
    let elsewhere = p.statics.iter().filter_map(|s| s.init.as_ref());
    let constants = p.classes.values().flat_map(|c| &c.constants).flat_map(|k| &k.args);
    elsewhere.chain(constants).for_each(|e| {
        walk_expr(e, &mut |e| taken.extend(maker(e)), &mut |_| {});
    });
    let mut common: HashMap<MethodKey, Vec<Field>> = HashMap::new();
    let mut whole: HashMap<MethodKey, Vec<Field>> = HashMap::new();
    for (k, all) in sites {
        let fine = !taken.contains(&k)
            && !refused.contains(&k)
            && made.get(&k) == Some(&all.len())
            && p.classes[&k.0].kind == ClassKind::Class
            && p.methods.get(&k).is_some_and(|m| !leaves(m));
        // One that takes all fields has a place for each already: whoever makes one gives what it has.
        if takes_fields(&k.1) {
            let names = p.methods.get(&k).map_or(&[][..], |m| &m.params);
            let there: Vec<Field> = names.iter().map(|q| (k.0.clone(), q.name.clone())).collect();
            if !refused.contains(&k) && all.iter().any(|one| !by_all(&[one], Some(&there)).is_empty()) {
                whole.insert(k, there);
            }
            continue;
        }
        let all: Vec<&Vec<(Field, Kind)>> = all.iter().collect();
        let fields = if fine { by_all(&all, None) } else { Vec::new() };
        if !fields.is_empty() && p.methods[&k].params.len() + fields.len() <= MOST {
            common.insert(k, fields);
        }
    }
    if common.is_empty() && whole.is_empty() {
        return None;
    }
    let mut numbers = Numbers::take(p);
    let types: HashMap<Field, Type> = p
        .classes
        .iter()
        .flat_map(|(c, class)| class.fields.iter().map(|f| ((c.clone(), f.name.clone()), f.ty.clone())))
        .collect();
    let before = p.methods.clone();
    let mut methods = std::mem::take(&mut p.methods);
    let mut makers: Vec<(&MethodKey, &Vec<Field>)> = common.iter().collect();
    makers.sort();
    for (key, fields) in makers {
        let m = methods.get_mut(key).expect("a constructor");
        for f in fields {
            let ty = types[f].clone();
            let param = Param { name: numbers.name(&f.1), ty: ty.clone() };
            let mut make = |ty: &Type, kind| Expr { id: numbers.id(), ty: ty.clone(), line: m.line, kind };
            let this = Box::new(make(&Type::Class(key.0.clone(), Vec::new()), ExprKind::This));
            let target =
                Box::new(make(&ty, ExprKind::Field { obj: this, class: f.0.clone(), name: f.1.clone() }));
            let value = Box::new(make(&ty, ExprKind::Local(param.name.clone())));
            let gives = make(&ty, ExprKind::Assign { target, value });
            m.params.push(param);
            m.body.get_or_insert_default().push(Stmt { line: m.line, kind: StmtKind::Expr(gives) });
        }
    }
    let mut wrong: Option<MethodKey> = None;
    for m in methods.values_mut() {
        let Some(body) = &mut m.body else { continue };
        each_list(body, &mut |list| {
            let mut done: HashSet<ExprId> = HashSet::new();
            let mut i = 0;
            while i < list.len() {
                let new = made_in(&list[i]).map(|(_, e)| e.id);
                let given =
                    Given::after(&list[i..], &quiet).filter(|_| new.is_some_and(|id| done.insert(id)));
                let fields = given.and_then(|g| match whole.get(&g.maker) {
                    Some(there) => Some((by_all(&[&g.said()], Some(there)), Some(there), g)),
                    None => Some((common.get(&g.maker)?.clone(), None, g)),
                });
                match fields.filter(|(fields, ..)| !fields.is_empty()) {
                    Some((fields, there, g)) => {
                        if !g.taken(&fields, there, list, i) {
                            wrong.get_or_insert(g.maker);
                        }
                    }
                    None => i += 1,
                }
            }
        });
    }
    p.methods = if wrong.is_some() { before } else { methods };
    numbers.give_back(p);
    wrong
}

/// The fields that each place gives a value before anything else can tell, in one order. The
/// constructor is given all of them first, and what else there is comes after it. `there` are those
/// that it takes already, if it takes all.
fn by_all(sites: &[&Vec<(Field, Kind)>], there: Option<&Vec<Field>>) -> Vec<Field> {
    let mut fields: Vec<Field> =
        there.cloned().unwrap_or_else(|| sites[0].iter().map(|(f, _)| f.clone()).collect());
    fields.retain(|f| sites.iter().all(|s| s.iter().any(|(own, _)| own == f)));
    loop {
        let place = |f: &Field| fields.iter().position(|own| own == f);
        // One that has to wait for another that comes after it now.
        let late = sites.iter().find_map(|site| {
            site.iter().enumerate().find_map(|(i, (field, kind))| {
                let at = place(field)?;
                let before = |(other, k): &(Field, Kind)| {
                    place(other).is_none_or(|other| other > at) && !kind.commutes(*k)
                };
                site[..i].iter().any(before).then_some(at)
            })
        });
        match late {
            Some(at) => _ = fields.remove(at),
            None => return fields,
        }
    }
}

/// What a value is worked out from.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    /// It is the same whenever it is asked for.
    Fixed,
    /// It looks at something that can change.
    Pure,
    /// Working it out can change something.
    Loud,
}

impl Kind {
    fn of(e: &Expr) -> Kind {
        match () {
            () if fixed(e) => Kind::Fixed,
            () if pure(e) => Kind::Pure,
            () => Kind::Loud,
        }
    }

    fn commutes(self, other: Kind) -> bool {
        self == Kind::Fixed || other == Kind::Fixed || self == Kind::Pure && other == Kind::Pure
    }
}

fn maker(e: &Expr) -> Option<MethodKey> {
    match (&e.kind, &e.ty) {
        (ExprKind::New { ctor, .. }, Type::Class(c, _)) => Some((c.clone(), ctor.clone())),
        _ => None,
    }
}

/// The local that a statement gives a new object, and the object.
fn made_in(s: &Stmt) -> Option<(&String, &Expr)> {
    match &s.kind {
        StmtKind::Let { name, init: Some(e), .. } if matches!(e.kind, ExprKind::New { .. }) => {
            Some((name, e))
        }
        _ => None,
    }
}

fn leaves(m: &Method) -> bool {
    let mut found = false;
    walk(m.body.as_deref().unwrap_or_default(), &mut |_| {}, &mut |s| {
        found |= matches!(s.kind, StmtKind::Return(_));
    });
    found
}

/// The constructors that do nothing but fill their object.
struct Quiet {
    all: HashSet<MethodKey>,
    /// Those that come to the same later, too: what they are given that can change, they only keep.
    late: HashSet<MethodKey>,
}

impl Quiet {
    fn new(p: &Closed) -> Quiet {
        let mut all: HashSet<MethodKey> =
            p.methods.iter().filter(|(_, m)| m.kind == MethodKind::Ctor).map(|(k, _)| k.clone()).collect();
        loop {
            let loud: Vec<MethodKey> = all
                .iter()
                .filter(|k| {
                    let mut loud = false;
                    let body = p.methods[*k].body.as_deref().unwrap_or_default();
                    let others = taken_over(body);
                    let mut see = |e: &Expr| {
                        loud |= match &e.kind {
                            ExprKind::Call { .. } | ExprKind::Static { .. } => true,
                            ExprKind::New { .. } => maker(e).is_none_or(|k| !all.contains(&k)),
                            ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } => {
                                !matches!(&target.kind, ExprKind::Local(_))
                                    && !matches!(&target.kind, ExprKind::Field { obj, .. }
                                        if matches!(obj.kind, ExprKind::This))
                            }
                            // A list that it makes for the object is the object's own.
                            ExprKind::Op(op, args) if touches::changes(op) => !touches::changed(op, args)
                                .is_some_and(|of| own_field(of).is_some_and(|f| !others.contains(f))),
                            ExprKind::Op(op, _) => {
                                ["out.", "err.", "fs.", "input.", "json.read", "rand", "sys.", "time."]
                                    .iter()
                                    .any(|k| op.starts_with(k))
                                    || op == "call"
                            }
                            _ => false,
                        }
                    };
                    let mut thrown = false;
                    walk(body, &mut see, &mut |s| {
                        thrown |= match &s.kind {
                            StmtKind::Construct { on: Type::Class(c, _), ctor, .. } => {
                                !all.contains(&(c.clone(), ctor.clone()))
                            }
                            StmtKind::Construct { .. } | StmtKind::Throw(_) => true,
                            _ => false,
                        };
                    });
                    loud || thrown
                })
                .cloned()
                .collect();
            if loud.is_empty() {
                break;
            }
            loud.iter().for_each(|k| _ = all.remove(k));
        }
        let mut late = all.clone();
        loop {
            let looks: Vec<MethodKey> =
                late.iter().filter(|k| looks_into(p, &p.methods[*k], &late)).cloned().collect();
            if looks.is_empty() {
                return Quiet { all, late };
            }
            looks.iter().for_each(|k| _ = late.remove(k));
        }
    }
}

/// The field, if it is one of the object itself.
fn own_field(e: &Expr) -> Option<&str> {
    match &e.kind {
        ExprKind::Field { obj, name, .. } if matches!(obj.kind, ExprKind::This) => Some(name),
        _ => None,
    }
}

/// The fields of its object that the constructor gives something which others can have, too.
fn taken_over(body: &[Stmt]) -> HashSet<&str> {
    let mut out = HashSet::new();
    walk(
        body,
        &mut |e| {
            if let ExprKind::Assign { target, value } = &e.kind
                && !touches::fresh(value)
            {
                out.extend(own_field(target));
            }
        },
        &mut |_| {},
    );
    out
}

/// Whether the constructor asks something of what it is given that can change, instead of only keeping it.
/// `late`: those that do not, for all that is known.
fn looks_into(p: &Closed, m: &Method, late: &HashSet<MethodKey>) -> bool {
    let changes = |t: &Type| match t {
        Type::Str | Type::Boxed(_) | Type::Fn(..) => false,
        Type::Class(c, _) => p.classes.get(c).is_none_or(|c| c.kind != ClassKind::Enum),
        t => !t.is_prim(),
    };
    let body = m.body.as_deref().unwrap_or_default();
    let given: HashSet<&str> = m.params.iter().filter(|q| changes(&q.ty)).map(|q| q.name.as_str()).collect();
    if given.is_empty() {
        return false;
    }
    let is_given =
        |e: &Expr| usize::from(matches!(&e.kind, ExprKind::Local(n) if given.contains(n.as_str())));
    let (mut all, mut kept, mut handed) = (0, 0, 0);
    let mut fields: HashSet<&str> = HashSet::new();
    walk(
        body,
        &mut |e| {
            all += is_given(e);
            if let ExprKind::Assign { target, value } = &e.kind
                && is_given(value) > 0
                && let Some(field) = own_field(target)
            {
                fields.insert(field);
                kept += 1;
            }
        },
        &mut |s| {
            if let StmtKind::Construct { on: Type::Class(c, _), ctor, args } = &s.kind
                && late.contains(&Made(c, ctor))
            {
                handed += args.iter().map(is_given).sum::<usize>();
            }
        },
    );
    let mut named = 0;
    walk(body, &mut |e| named += usize::from(own_field(e).is_some_and(|f| fields.contains(f))), &mut |_| {});
    all > kept + handed || named > kept
}

/// What an object is given after it was made.
struct Given {
    maker: MethodKey,
    values: Vec<Value>,
}

struct Value {
    field: Field,
    kind: Kind,
    /// Which of the next statements gives it.
    at: usize,
}

impl Given {
    fn said(&self) -> Vec<(Field, Kind)> {
        self.values.iter().map(|v| (v.field.clone(), v.kind)).collect()
    }

    fn after(list: &[Stmt], quiet: &Quiet) -> Option<Given> {
        let (name, new) = made_in(list.first()?)?;
        let ExprKind::New { args, .. } = &new.kind else { return None };
        let maker = maker(new)?;
        let mut out = Given { maker, values: Vec::new() };
        let (is_quiet, is_late) = (quiet.all.contains(&out.maker), quiet.late.contains(&out.maker));
        let named = |s: &Stmt| {
            let mut found = false;
            walk_stmt(s, &mut |e| found |= matches!(&e.kind, ExprKind::Local(n) if n == name), &mut |_| {});
            found
        };
        // Whether all that is worked out for the object so far does as well later.
        let stays = args.iter().all(fixed);
        let mut waits = is_late && stays;
        let mut locals: Vec<&String> = args.iter().filter_map(local).collect();
        for (at, s) in list.iter().enumerate().skip(1) {
            let Some((field, value)) = gives(s, name) else {
                let one = std::slice::from_ref(s);
                if !waits || at > BETWEEN || named(s) || locals.iter().any(|l| assigns(one, l)) {
                    break;
                }
                continue;
            };
            let kind = Kind::of(value);
            let own = std::slice::from_ref(s);
            let mut names = 0;
            walk(
                own,
                &mut |e| names += u32::from(matches!(&e.kind, ExprKind::Local(m) if m == name)),
                &mut |_| {},
            );
            // The object is named where it is given the value, and nowhere in that.
            let early = !is_quiet || !stays && takes_fields(&out.maker.1);
            let early = early && kind != Kind::Fixed || !is_late && kind == Kind::Loud;
            if names > 1 || early || out.values.iter().any(|v| v.field == field) {
                break;
            }
            waits &= kind == Kind::Fixed;
            locals.extend(local(value));
            out.values.push(Value { field, kind, at });
        }
        Some(out)
    }

    /// Has the constructor take the values of these fields, for the object that is made at `i`:
    /// after what it takes already, or in the `places` of those.
    fn taken(&self, fields: &[Field], places: Option<&Vec<Field>>, list: &mut Vec<Stmt>, i: usize) -> bool {
        let place = |f: &Field| self.values.iter().find(|v| v.field == *f).map(|v| v.at);
        let Some(gone) = fields.iter().map(place).collect::<Option<Vec<usize>>>() else { return false };
        let last = gone.iter().copied().max().unwrap_or(0);
        let mut given: HashMap<usize, Expr> = HashMap::new();
        let (mut before, mut after) = (Vec::new(), Vec::new());
        let mut old = list.splice(i..=i + last, []).enumerate();
        let (_, mut made) = old.next().expect("there is one that makes the object");
        for (n, s) in old {
            match s.kind {
                StmtKind::Expr(Expr { kind: ExprKind::Assign { value, .. }, .. }) if gone.contains(&n) => {
                    given.insert(n, *value);
                }
                _ if self.values.iter().any(|v| v.at == n) => after.push(s),
                _ => before.push(s),
            }
        }
        if let StmtKind::Let { init: Some(Expr { kind: ExprKind::New { args, .. }, .. }), .. } =
            &mut made.kind
        {
            for (f, n) in fields.iter().zip(&gone) {
                let Some(value) = given.remove(n) else { return false };
                match places {
                    None => args.push(value),
                    Some(places) => match places.iter().position(|own| own == f) {
                        Some(at) if is_empty(&args[at]) => args[at] = value,
                        _ => return false,
                    },
                }
            }
        }
        before.push(made);
        before.extend(after);
        list.splice(i..i, before);
        true
    }
}

/// Whether nothing is lost with the value.
fn is_empty(e: &Expr) -> bool {
    fixed(e) || matches!(&e.kind, ExprKind::Op(op, args) if made_empty(op) && args.iter().all(fixed))
}

fn local(e: &Expr) -> Option<&String> {
    match &e.kind {
        ExprKind::Local(n) => Some(n),
        ExprKind::Cast(e) => local(e),
        _ => None,
    }
}

/// Whether the value is the same whenever it is asked for, unless a local gets another one.
fn fixed(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Null
        | ExprKind::Bool(_)
        | ExprKind::Int(_)
        | ExprKind::Float(_)
        | ExprKind::Char(_)
        | ExprKind::Str(_)
        | ExprKind::Local(_)
        | ExprKind::Enum { .. } => true,
        ExprKind::Cast(e) => e.ty.is_prim() && fixed(e),
        _ => false,
    }
}

/// `view.name = value`, for the object of this name.
fn gives<'a>(s: &'a Stmt, object: &str) -> Option<(Field, &'a Expr)> {
    let StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) = &s.kind else { return None };
    let ExprKind::Field { obj, class, name } = &target.kind else { return None };
    let on = match &obj.kind {
        ExprKind::Op(op, inner) if op == "needed" => &inner[0],
        _ => obj,
    };
    matches!(&on.kind, ExprKind::Local(n) if n == object).then(|| ((class.clone(), name.clone()), &**value))
}
