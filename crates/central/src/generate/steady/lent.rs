//! A name for what an object's kind has, where several statements in a row are about it.
//!
//! `self.circle_mut().x = x; self.circle_mut().y = y;` asks each time what kind of object it is.
//! With `let circle = self.circle_mut();` it is asked once, for as long as nothing else needs
//! the object.

use super::elements::{Need, Needs, Reads, Takes, head};
use super::*;
use crate::generate::syntax::parsed;

/// How often it is needed before it gets a name.
const OFTEN: usize = 3;

/// The program with such names, but in the functions that are `refused`.
pub fn lent(text: &str, refused: &HashSet<String>) -> Option<String> {
    let file = parsed(text)?;
    let accessors: HashSet<(String, String)> = all_functions(&file)
        .filter(|(_, _, sig, block)| gives(sig, block))
        .map(|(of, _, sig, _)| (of, sig.ident.to_string()))
        .collect();
    if accessors.is_empty() {
        return None;
    }
    let known = Known::new(&file);
    let mut takes = Takes::default();
    all_functions(&file).for_each(|(_, _, sig, _)| takes.add(sig));
    each_function(text, &file, refused, |of, text| {
        let mut now = text.to_string();
        for _ in 0..MOST {
            let Some(new) = named(&known, &takes, &accessors, of, &now) else { break };
            now = new;
        }
        (now != text).then(|| direct(&now).unwrap_or(now))
    })
}

/// Whether the method does nothing but lend what one of the kinds of the object has.
fn gives(sig: &syn::Signature, block: &Block) -> bool {
    let lends = matches!(&sig.output, syn::ReturnType::Type(_, t) if matches!(**t, Type::Reference(_)));
    let [Stmt::Expr(Expr::Match(m), None)] = &block.stmts[..] else { return false };
    let known = |e: &Expr| match e {
        Expr::Path(p) => p.path.get_ident().is_some(),
        Expr::Macro(m) => m.mac.path.is_ident("unreachable"),
        _ => false,
    };
    let lent =
        sig.inputs.first().is_some_and(|r| matches!(r, syn::FnArg::Receiver(r) if r.reference.is_some()));
    lends && lent && sig.inputs.len() == 1 && m.arms.iter().all(|a| a.guard.is_none() && known(&a.body))
}

/// `device.circle_mut()`: where it is, the local, the kind's name, and whether it is changed.
struct Asked {
    at: At,
    on: At,
    root: String,
    part: String,
    writes: bool,
}

/// Finds all of them.
struct Find<'a> {
    known: &'a Known,
    accessors: &'a HashSet<(String, String)>,
    locals: &'a Locals<'a>,
    found: Vec<Asked>,
}

impl<'e> Visit<'e> for Find<'_> {
    fn visit_expr_method_call(&mut self, m: &'e syn::ExprMethodCall) {
        visit::visit_expr_method_call(self, m);
        let Expr::Path(p) = &*m.receiver else { return };
        let (Some(root), method) = (p.path.get_ident(), m.method.to_string()) else { return };
        let of = self.known.types.of(&m.receiver, self.locals).as_ref().and_then(type_name);
        if of.is_some_and(|of| self.accessors.contains(&(of, method.clone()))) {
            let part = method.strip_suffix("_mut");
            self.found.push(Asked {
                at: at(m),
                on: at(p),
                root: root.to_string(),
                writes: part.is_some(),
                part: part.unwrap_or(&method).to_string(),
            });
        }
    }

    fn visit_macro(&mut self, m: &'e syn::Macro) {
        arguments(m).into_iter().flatten().for_each(|e| self.visit_expr(e));
    }

    fn visit_item(&mut self, _: &'e syn::Item) {}
}

struct Run<'a> {
    first: &'a Part<'a>,
    /// Where the block ends that it is in.
    end: usize,
    uses: Vec<&'a Asked>,
}

fn named(
    known: &Known,
    takes: &Takes,
    accessors: &HashSet<(String, String)>,
    of: &str,
    text: &str,
) -> Option<String> {
    let f: ImplItemFn = syn::parse_str(text).ok()?;
    let locals = Locals::new(of, &f.sig, &f.block);
    let mut find = Find { known, accessors, locals: &locals, found: Vec::new() };
    find.visit_block(&f.block);
    let asked = find.found;
    if asked.len() < OFTEN {
        return None;
    }
    let look = Look::of(known, &locals, &f);
    let room = Room::new(known, &locals, text, &f, &look);
    let needs = Needs::of(takes, &f.block);
    let mut best: Option<Run> = None;
    for space in &look.spaces {
        for i in 0..space.parts.len() {
            let Some(run) = longest(&room, space, i, &needs, &asked) else { continue };
            // Of those that do for as many, the last one, which is the furthest in.
            if best.as_ref().is_none_or(|b| run.uses.len() >= b.uses.len()) {
                best = Some(run);
            }
        }
    }
    let run = best?;
    let reads = Reads::of(&f.block);
    // One that something had before can have another meaning from here on, if nobody needs that any more.
    let free = |n: &String| !is_word(n) && !reads.within(n, &(run.first.at.start..run.end));
    let name = names(&run.uses[0].part).into_iter().find(free)?;
    let writes = run.uses.iter().any(|u| u.writes);
    let mut edits = Edits::new(text);
    for u in &run.uses {
        edits.instead(u.at.clone(), name.clone());
    }
    let place = run.first.at.start;
    let Asked { root, part, .. } = run.uses[0];
    let how = if writes { "_mut" } else { "" };
    edits.put(place..place, format!("let {name} = {root}.{part}{how}();\n"));
    Some(edits.rendered(&(0..text.len())))
}

/// `circle`; `run` rather than `monthly_report_export_run`.
fn names(part: &str) -> Vec<String> {
    let last = part.rsplit('_').next().unwrap_or(part).to_string();
    let long = part.matches('_').count() > 1;
    if long { vec![last, part.to_string()] } else { vec![part.to_string(), last] }
}

/// The longest run of such uses that can begin before this one of the statements.
fn longest<'a>(
    room: &Room,
    space: &'a Space<'a>,
    from: usize,
    needs: &[Need],
    asked: &'a [Asked],
) -> Option<Run<'a>> {
    let rest = &space.parts[from..];
    let first = &rest[0];
    let Node::Stmt(_) = first.node else { return None };
    let mut best: Option<Run> = None;
    let mut seen: HashSet<(&str, &str)> = HashSet::new();
    for n in asked.iter().filter(|n| inside(&n.at, &first.at)) {
        let itself = matches!(first.itself(), Some((_, made)) if made == n.at);
        // A parameter has no other name, a local has its own.
        if !seen.insert((&n.root, &n.part)) || itself || !first.always(&n.at) || room.bindings(&n.root).0 > 1
        {
            continue;
        }
        let mine = |a: &&'a Asked| a.root == n.root && a.part == n.part;
        // Whether the object is needed for something else there, and whether that changes it.
        let others = |part: &At| {
            let here = needs.iter().filter(|o| o.root == n.root && inside(&o.at, part));
            let own = |o: &&Need| asked.iter().any(|a| mine(&a) && a.on == o.at);
            here.filter(|o| !own(o)).fold((false, false), |(_, w), o| (true, w | o.writes))
        };
        let (mut all, mut other): (Vec<&Asked>, bool) = (Vec::new(), false);
        let mut fits = |part: &At| {
            let more: Vec<&Asked> = asked.iter().filter(|a| mine(a) && inside(&a.at, part)).collect();
            let (more_others, changed) = others(part);
            let writes = all.iter().chain(&more).any(|a| a.writes);
            let fits = !changed && !(writes && (other || more_others));
            if fits {
                all.extend(more);
                other |= more_others;
            }
            fits
        };
        for part in rest {
            let Node::Stmt(s) = part.node else { break };
            if !fits(&part.at) {
                if let Some(head) = head(s).filter(|_| !matches!(s, Stmt::Expr(Expr::ForLoop(_), _))) {
                    fits(&head);
                }
                break;
            }
        }
        if all.len() >= OFTEN && best.as_ref().is_none_or(|b| all.len() > b.uses.len()) {
            best = Some(Run { first, end: space.at.end, uses: all });
        }
    }
    best
}

/// `let device = &mut world.units[id]; let run = device.run_mut();` without a name for what is only there
/// to find the other.
fn direct(text: &str) -> Option<String> {
    let f: ImplItemFn = syn::parse_str(text).ok()?;
    struct Pairs(Vec<(At, At, String)>);
    impl<'a> Visit<'a> for Pairs {
        fn visit_block(&mut self, b: &'a Block) {
            visit::visit_block(self, b);
            for (i, pair) in b.stmts.windows(2).enumerate() {
                if let [Stmt::Local(a), Stmt::Local(c)] = pair
                    && let (Pat::Ident(name), Some(init)) = (&a.pat, &a.init)
                    && let (Expr::Reference(of), Some(next)) = (&*init.expr, &c.init)
                    && let Expr::MethodCall(m) = &*next.expr
                    && m.args.is_empty()
                    && matches!(&*m.receiver, Expr::Path(p) if p.path.is_ident(&name.ident))
                    && b.stmts[i + 1..].iter().map(|s| times(s.to_token_stream(), &name.ident)).sum::<usize>()
                        == 1
                {
                    self.0.push((at(a), at(&*m.receiver), of.expr.to_token_stream().to_string()));
                }
            }
        }
    }
    let mut pairs = Pairs(Vec::new());
    pairs.visit_block(&f.block);
    if pairs.0.is_empty() {
        return None;
    }
    let mut edits = Edits::new(text);
    for (whole, on, of) in pairs.0 {
        edits.without(whole);
        edits.instead(on, of);
    }
    Some(edits.rendered(&(0..text.len())))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAD: &str = "struct Device {\nx: i32,\nkind: DeviceKind,\n}\n
enum DeviceKind {\nFrame(Frame),\nMover(Mover),\n}\n
struct Frame {\nheight: i32,\n}\n
struct Mover {\nspeed: i32,\nturn: i32,\n}\n
impl Device {\nfn mover(&self) -> &Mover {\nmatch &self.kind {\nDeviceKind::Mover(mover) => mover,\n_ => unreachable!(),\n}\n}\n
fn mover_mut(&mut self) -> &mut Mover {\nmatch &mut self.kind {\nDeviceKind::Mover(mover) => mover,\n_ => unreachable!(),\n}\n}\n
fn step(&mut self) {\nself.x += 1;\n}\n}\n\n";

    fn check(old: &str, new: &str) {
        let done = lent(&format!("{HEAD}{old}"), &HashSet::new());
        assert_eq!(done.as_deref().map(|t| t.strip_prefix(HEAD).unwrap()).unwrap_or(old), new);
    }

    #[test]
    fn what_a_kind_has_gets_a_name_where_it_is_needed_often() {
        check(
            "fn stop(device: &mut Device) {
device.mover_mut().speed = 0;
device.mover_mut().turn = device.mover().speed;
device.step();
}\n",
            "fn stop(device: &mut Device) {
let mover = device.mover_mut();
mover.speed = 0;
mover.turn = mover.speed;
device.step();
}\n",
        );
    }

    #[test]
    fn the_rest_of_the_object_can_be_read_meanwhile() {
        check(
            "fn ahead(device: &Device) -> i32 {
let way = device.mover().speed * device.mover().turn;
device.x + way + device.mover().speed
}\n",
            "fn ahead(device: &Device) -> i32 {
let mover = device.mover();
let way = mover.speed * mover.turn;
device.x + way + mover.speed
}\n",
        );
    }

    #[test]
    fn a_name_is_free_where_nobody_needs_it_any_more() {
        check(
            "fn slow(device: &mut Device) {
let mover = device.mover();
let slow = mover.speed < 3;
device.x = i32::from(slow);
device.mover_mut().speed = 0;
device.mover_mut().turn = device.mover().speed;
}\n",
            "fn slow(device: &mut Device) {
let mover = device.mover();
let slow = mover.speed < 3;
device.x = i32::from(slow);
let mover = device.mover_mut();
mover.speed = 0;
mover.turn = mover.speed;
}\n",
        );
        let text = "fn turn(device: &mut Device, mover: i32) {
device.mover_mut().speed = 0;
device.mover_mut().turn = device.mover().speed + mover;
}\n";
        check(text, text);
    }

    #[test]
    fn what_changes_the_object_ends_it() {
        let text = "fn stop(device: &mut Device) {
device.mover_mut().speed = 0;
device.x = device.mover().turn;
device.mover_mut().turn = 0;
}\n";
        check(text, text);
    }
}
