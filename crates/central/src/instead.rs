//! An object that another one only keeps to ask it for one thing is not kept: what it is asked for is.
//!
//! ```text
//! final class Cook extends Action {            struct CookRun {
//!     private final Recipe recipe;                 recipe: Rc<Recipe>,
//!     class Run extends ActionRun {                left: i32,
//!         int left = recipe.time();            }
//! ```
//!
//! An object of an inner class has the one around it for each of its fields that it asks for. Where that
//! is always the same field, which never changes, the object is made with what the field holds instead,
//! and nobody has to find out again of what kind the one around it was.

use crate::dissolve::{Numbers, constructs, each_stmt};
use crate::generate::unwrapped;
use crate::infer::Facts;
use crate::ir::*;
use crate::specialize::{Closed, MethodKey};
use hashbrown::{HashMap, HashSet};
use std::collections::BTreeMap;

/// A field, by its class and name.
type Place = (String, String);

/// What is asked of what a field holds.
struct Kept {
    /// The class of the object that is kept now.
    of: String,
    /// The field that is asked for, whose it is, and what it holds.
    asked: Place,
    ty: Type,
    /// The name of the field that holds it.
    name: String,
}

/// The program with such fields, or `None` where it has none.
pub fn improve(p: &Closed, f: &Facts) -> Option<Closed> {
    let mut kept = candidates(p);
    kept.retain(|_, k| is_whole_early(p, k));
    let own = made_for(p, &kept);
    kept.retain(|_, k| !own.contains(&k.asked));
    let given = given(p, f, &mut kept);
    kept.retain(|k, _| given.values().any(|g| g.field == *k));
    if kept.is_empty() {
        return None;
    }
    let mut out = p.clone();
    let mut numbers = Numbers::take(&mut out);
    replace(&mut out, &kept, &given, &mut numbers);
    numbers.give_back(&mut out);
    crate::simplify::simplify(&mut out);
    Some(out)
}

fn field_of(e: &Expr) -> Option<(&Expr, Place)> {
    let ExprKind::Field { obj, class, name } = &e.kind else { return None };
    Some((obj, (class.clone(), name.clone())))
}

/// The fields that hold an object of which only one field is asked, which never changes.
fn candidates(p: &Closed) -> BTreeMap<Place, Kept> {
    let class = |t: &Type| match t {
        Type::Class(c, _) => p.classes.get(c).filter(|c| c.kind == ClassKind::Class && !c.absent),
        _ => None,
    };
    let mut held: BTreeMap<Place, String> = BTreeMap::new();
    for c in p.classes.values().filter(|c| c.kind == ClassKind::Class && !c.name.starts_with("java.")) {
        for f in c.fields.iter().filter(|f| !f.is_static) {
            if let Some(of) = class(&f.ty).filter(|of| !of.name.starts_with("java.") && of.name != c.name) {
                held.insert((c.name.clone(), f.name.clone()), of.name.clone());
            }
        }
    }
    // How often each field stands somewhere, but where a constructor fills it.
    let mut times: HashMap<Place, usize> = HashMap::new();
    let mut asked: HashMap<Place, (HashSet<(Place, Type)>, usize)> = HashMap::new();
    let mut changing: HashSet<Place> = HashSet::new();
    let mut look = |e: &Expr, ctor: Option<&str>| match &e.kind {
        ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } => {
            let Some((obj, place)) = field_of(target) else { return };
            if ctor != Some(place.0.as_str()) || !matches!(obj.kind, ExprKind::This) {
                changing.insert(place);
            }
        }
        ExprKind::Field { obj, .. } => {
            let place = field_of(e).expect("it is one").1;
            if let Some((_, inner)) = field_of(unwrapped(obj)).filter(|(_, inner)| held.contains_key(inner)) {
                let known = asked.entry(inner).or_default();
                known.0.insert((place.clone(), e.ty.clone()));
                known.1 += 1;
            }
            if held.contains_key(&place) {
                *times.entry(place).or_default() += 1;
            }
        }
        _ => {}
    };
    for ((of, _), m) in &p.methods {
        let ctor = (m.kind == MethodKind::Ctor).then_some(of.as_str());
        walk(m.body.as_deref().unwrap_or_default(), &mut |e| look(e, ctor), &mut |_| {});
    }
    let values = p.statics.iter().filter_map(|s| s.init.as_ref());
    let constants = p.classes.values().flat_map(|c| &c.constants).flat_map(|c| &c.args);
    values.chain(constants).for_each(|e| walk_expr(e, &mut |e| look(e, None), &mut |_| {}));
    // Those that a constructor fills stand there as well.
    let mut filled: HashMap<Place, usize> = HashMap::new();
    for ((of, _), m) in p.methods.iter().filter(|(_, m)| m.kind == MethodKind::Ctor) {
        walk(
            m.body.as_deref().unwrap_or_default(),
            &mut |e| {
                if let ExprKind::Assign { target, .. } = &e.kind
                    && let Some((_, place)) = field_of(target).filter(|(_, place)| place.0 == *of)
                {
                    *filled.entry(place).or_default() += 1;
                }
            },
            &mut |_| {},
        );
    }
    let mut out = BTreeMap::new();
    for (place, of) in held {
        let Some((what, n)) = asked.remove(&place) else { continue };
        let times = times.get(&place).copied().unwrap_or(0) - filled.get(&place).copied().unwrap_or(0);
        let mut what = what.into_iter();
        let (Some((asked, ty)), None) = (what.next(), what.next()) else { continue };
        let known = p.classes.get(&asked.0).and_then(|c| c.fields.iter().find(|f| f.name == asked.1));
        let plain = matches!(&ty, Type::Class(c, _) if p.classes.contains_key(c))
            || ty == Type::Bool
            || ty == Type::Char
            || ty.is_int()
            || ty.is_float();
        let fits = plain && known.is_some_and(|f| !f.is_static && f.ty == ty);
        if n != times || !fits || changing.contains(&asked) || changing.contains(&place) {
            continue;
        }
        let Some(name) = free_name(p, &place, &asked.1) else { continue };
        out.insert(place, Kept { of, asked, ty, name });
    }
    // One that is asked for something in one that goes itself is left for the next time.
    let gone: HashSet<Place> = out.keys().cloned().collect();
    out.retain(|_, k| !gone.contains(&k.asked));
    out
}

/// The name of what is asked for, if the object has nothing else that is called so.
fn free_name(p: &Closed, (class, field): &Place, asked: &str) -> Option<String> {
    let related = |c: &str| c == class || p.extends(c, class) || p.extends(class, c);
    let names: HashSet<&str> = p
        .classes
        .values()
        .filter(|c| related(&c.name))
        .flat_map(|c| &c.fields)
        .map(|f| f.name.as_str())
        .collect();
    let mut letters = asked.chars();
    let first = letters.next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
    let long = format!("{field}{first}{}", letters.as_str());
    [asked.to_string(), long].into_iter().find(|n| n == field || !names.contains(n.as_str()))
}

/// Whether nobody gets hold of such an object before it has the field: its constructors only fill it.
fn is_whole_early(p: &Closed, k: &Kept) -> bool {
    let mut fine = true;
    for ((of, _), m) in p.methods.iter().filter(|(_, m)| m.kind == MethodKind::Ctor) {
        if *of != k.of && !p.extends(&k.of, of) {
            continue;
        }
        let (mut all, mut plain) = (0, 0);
        walk(
            m.body.as_deref().unwrap_or_default(),
            &mut |e| match &e.kind {
                ExprKind::This => all += 1,
                ExprKind::Field { obj, .. } if matches!(obj.kind, ExprKind::This) => plain += 1,
                _ => {}
            },
            &mut |_| {},
        );
        fine &= all == plain;
    }
    fine
}

/// Of the fields that are asked for, those that hold an object which changes and was made for the one
/// that has the field: `new Doubled(new Digits(text))`. Kept by itself, it would have two holders.
fn made_for(p: &Closed, kept: &BTreeMap<Place, Kept>) -> HashSet<Place> {
    let mut asked: HashSet<Place> = kept
        .values()
        .filter(|k| matches!(&k.ty, Type::Class(c, _) if p.classes[c].kind != ClassKind::Enum))
        .map(|k| k.asked.clone())
        .collect();
    if asked.is_empty() {
        return asked;
    }
    let mut changed: HashSet<&str> = HashSet::new();
    let mut own: HashSet<Place> = HashSet::new();
    let mut from: HashMap<(MethodKey, usize), Place> = HashMap::new();
    for (key, m) in &p.methods {
        walk(
            m.body.as_deref().unwrap_or_default(),
            &mut |e| {
                let target = match &e.kind {
                    ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } => target,
                    _ => return,
                };
                let ExprKind::Field { obj, class, .. } = &target.kind else { return };
                if m.kind != MethodKind::Ctor || !matches!(obj.kind, ExprKind::This) {
                    changed.insert(class);
                    return;
                }
                let Some(place) = field_of(target).map(|(_, place)| place).filter(|x| asked.contains(x))
                else {
                    return;
                };
                let ExprKind::Assign { value, .. } = &e.kind else { return };
                match &unwrapped(value).kind {
                    ExprKind::New { .. } => _ = own.insert(place),
                    ExprKind::Local(n) => {
                        let i = m.params.iter().position(|q| q.name == *n);
                        from.extend(i.map(|i| ((key.clone(), i), place)));
                    }
                    _ => {}
                }
            },
            &mut |_| {},
        );
    }
    crate::dissolve::each_expr(p, &mut |e| {
        if let (ExprKind::New { ctor, args }, Type::Class(c, _)) = (&e.kind, &e.ty) {
            let key = (c.clone(), ctor.clone());
            for (i, _) in
                args.iter().enumerate().filter(|(_, a)| matches!(unwrapped(a).kind, ExprKind::New { .. }))
            {
                own.extend(from.get(&(key.clone(), i)).cloned());
            }
        }
    });
    let changes = |ty: &Type| match ty {
        Type::Class(c, _) => changed.iter().any(|x| x == c || p.extends(x, c) || p.extends(c, x)),
        _ => false,
    };
    asked.retain(|place| own.contains(place) && kept.values().any(|k| k.asked == *place && changes(&k.ty)));
    asked
}

/// A parameter of a constructor that gets the object for a field.
struct Given {
    field: Place,
    name: String,
    /// The constructor does something else with the object, too, such as to hand it on to the class above.
    whole: bool,
}

/// The parameters of constructors that get the objects now, and for which field. Those fields are left
/// alone that get their object any other way, or one that may be missing.
fn given(p: &Closed, f: &Facts, kept: &mut BTreeMap<Place, Kept>) -> BTreeMap<(MethodKey, usize), Given> {
    let mut out = BTreeMap::new();
    let mut refused: HashSet<Place> = HashSet::new();
    for (key, m) in p.methods.iter().filter(|(_, m)| m.kind == MethodKind::Ctor) {
        let body = m.body.as_deref().unwrap_or_default();
        for place in kept.keys().filter(|place| place.0 == key.0) {
            let mut from: Vec<Option<usize>> = Vec::new();
            walk(
                body,
                &mut |e| {
                    if let ExprKind::Assign { target, value } = &e.kind
                        && field_of(target).is_some_and(|(_, it)| it == *place)
                    {
                        from.push(match &unwrapped(value).kind {
                            ExprKind::Local(n) => m.params.iter().position(|q| q.name == *n),
                            _ => None,
                        });
                    }
                },
                &mut |_| {},
            );
            // One that leaves it to another constructor of the class.
            let on = body.iter().filter_map(constructs).any(|(of, _)| of == key.0);
            match from[..] {
                [Some(i)] if !on && !assigned(body, &m.params[i].name) => {
                    let name = m.params[i].name.clone();
                    let whole = times(body, &name) > 1;
                    out.insert((key.clone(), i), Given { field: place.clone(), name, whole });
                }
                [] if on => {}
                _ => _ = refused.insert(place.clone()),
            }
        }
    }
    // What the calls give.
    let mut look = |key: MethodKey, args: &[Expr]| {
        for (i, a) in args.iter().enumerate() {
            let Some(Given { field: place, .. }) = out.get(&(key.clone(), i)) else { continue };
            let there = match &unwrapped(a).kind {
                ExprKind::This | ExprKind::New { .. } => true,
                _ => !f.null(f.of(a)),
            };
            if !there {
                refused.insert(place.clone());
            }
        }
    };
    let look = std::cell::RefCell::new(&mut look);
    let news = |e: &Expr| {
        if let (ExprKind::New { ctor, args }, Type::Class(c, _)) = (&e.kind, &e.ty) {
            (look.borrow_mut())((c.clone(), ctor.clone()), args);
        }
    };
    for m in p.methods.values() {
        walk(m.body.as_deref().unwrap_or_default(), &mut |e| news(e), &mut |s| {
            if let (Some(key), StmtKind::Construct { args, .. }) = (constructs(s), &s.kind) {
                (look.borrow_mut())(key, args);
            }
        });
    }
    let values = p.statics.iter().filter_map(|s| s.init.as_ref());
    let constants = p.classes.values().flat_map(|c| &c.constants).flat_map(|c| &c.args);
    values.chain(constants).for_each(|e| walk_expr(e, &mut |e| news(e), &mut |_| {}));
    kept.retain(|place, _| !refused.contains(place));
    out.retain(|_, given| kept.contains_key(&given.field));
    out
}

/// How often the statements name the local.
fn times(body: &[Stmt], name: &str) -> usize {
    let mut n = 0;
    walk(body, &mut |e| n += usize::from(matches!(&e.kind, ExprKind::Local(l) if l == name)), &mut |_| {});
    n
}

/// Whether the statements give the local another value.
fn assigned(body: &[Stmt], name: &str) -> bool {
    let mut any = false;
    walk(
        body,
        &mut |e| {
            if let ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } = &e.kind {
                any |= matches!(&target.kind, ExprKind::Local(l) if l == name);
            }
        },
        &mut |_| {},
    );
    any
}

fn replace(
    p: &mut Closed,
    kept: &BTreeMap<Place, Kept>,
    given: &BTreeMap<(MethodKey, usize), Given>,
    numbers: &mut Numbers,
) {
    for (place, k) in kept {
        let c = p.classes.get_mut(&place.0).expect("it has the field");
        let field = c.fields.iter_mut().find(|f| f.name == place.1).expect("it is there");
        (field.name, field.ty) = (k.name.clone(), k.ty.clone());
    }
    for (key, m) in &mut p.methods {
        let mine: Vec<(usize, &Kept, &String)> = given
            .iter()
            .filter(|((k, _), given)| k == key && !given.whole)
            .map(|((_, i), given)| (*i, &kept[&given.field], &given.name))
            .collect();
        for (i, k, old) in mine {
            // The parameter is called like the field, unless something else is.
            let free = times(m.body.as_deref().unwrap_or_default(), &k.name) == 0
                && m.params.iter().all(|q| q.name != k.name);
            let new = if free { &k.name } else { old };
            m.params[i] = Param { name: new.clone(), ty: k.ty.clone() };
            m.body.iter_mut().for_each(|body| {
                rewrite_stmts(body, &mut |e| {
                    if matches!(&e.kind, ExprKind::Local(n) if n == old) {
                        e.kind = ExprKind::Local(new.clone());
                        e.ty = k.ty.clone();
                    }
                });
            });
        }
    }
    let mut takes: HashMap<&MethodKey, Vec<(usize, &Kept)>> = HashMap::new();
    for ((key, i), given) in given.iter().filter(|(_, given)| !given.whole) {
        takes.entry(key).or_default().push((*i, &kept[&given.field]));
    }
    let wholes: HashSet<(&MethodKey, &String)> =
        given.iter().filter(|(_, given)| given.whole).map(|((key, _), given)| (key, &given.name)).collect();
    let numbers = std::cell::RefCell::new(numbers);
    let part = |of: &mut Expr, k: &Kept| {
        let (id, line) = (numbers.borrow_mut().id(), of.line);
        let nothing = Expr { id: 0, ty: Type::Null, line, kind: ExprKind::Null };
        let obj = Box::new(std::mem::replace(of, nothing));
        let kind = ExprKind::Field { obj, class: k.asked.0.clone(), name: k.asked.1.clone() };
        *of = Expr { id, ty: k.ty.clone(), line, kind };
    };
    let ask = |key: &MethodKey, args: &mut Vec<Expr>| {
        takes.get(key).into_iter().flatten().for_each(|(i, k)| part(&mut args[*i], k));
    };
    let change = |e: &mut Expr, key: Option<&MethodKey>| {
        // What was asked for something is what was asked for. The new field can have the name of the old
        // one, so what is asked of that in turn is still to be told from it.
        if let Some((obj, asked)) = field_of(e)
            && let Some((_, place)) = field_of(unwrapped(obj))
            && let Some(k) = kept.get(&place).filter(|k| k.asked == asked)
        {
            let ExprKind::Field { obj, .. } = std::mem::replace(&mut e.kind, ExprKind::Null) else { return };
            let ExprKind::Field { obj: on, .. } = unwrapped(&obj).kind.clone() else { return };
            e.kind = ExprKind::Field { obj: on, class: place.0, name: k.name.clone() };
            return;
        }
        match &mut e.kind {
            ExprKind::New { ctor, args } => {
                if let Type::Class(c, _) = &e.ty {
                    ask(&(c.clone(), ctor.clone()), args);
                }
            }
            ExprKind::Assign { target, value } => {
                if let ExprKind::Field { class, name, .. } = &mut target.kind
                    && let Some(k) = kept.get(&(class.clone(), name.clone()))
                {
                    if let (Some(key), ExprKind::Local(from)) = (key, &unwrapped(value).kind)
                        && wholes.contains(&(key, from))
                    {
                        part(value, k);
                    }
                    name.clone_from(&k.name);
                    target.ty.clone_from(&k.ty);
                    value.ty.clone_from(&k.ty);
                    e.ty.clone_from(&k.ty);
                }
            }
            _ => {}
        }
    };
    for (key, m) in &mut p.methods {
        m.body.iter_mut().for_each(|body| rewrite_stmts(body, &mut |e| change(e, Some(key))));
    }
    for s in &mut p.statics {
        s.init.iter_mut().for_each(|e| rewrite(e, &mut |e| change(e, None)));
    }
    for c in p.classes.values_mut().flat_map(|c| &mut c.constants) {
        c.args.iter_mut().for_each(|e| rewrite(e, &mut |e| change(e, None)));
    }
    // What a constructor hands on to another one of the class above.
    for m in p.methods.values_mut() {
        m.body.iter_mut().for_each(|body| {
            each_stmt(body, &mut |s| {
                if let Some(key) = constructs(s)
                    && let StmtKind::Construct { args, .. } = &mut s.kind
                {
                    ask(&key, args);
                }
            });
        });
    }
}
