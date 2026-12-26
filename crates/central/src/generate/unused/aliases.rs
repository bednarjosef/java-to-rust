//! A function that only hands on what it is given to another one is that other one:
//! `fn object(&self, id: i32) -> &Unit { self.live(id) }` goes, and who called it says `world.live(3)`.

use super::super::edits::{Edits, at};
use super::super::syntax::{bare, parsed};
use super::{Call, Function, Helpers, LOUD, Program, QUIET, called};
use hashbrown::HashSet;
use syn::{Expr, FnArg, Pat, Stmt};

/// The program without such functions, and those that are not as they were. Those of `refused` stay.
pub(super) fn aliases(
    text: &str,
    helpers: &Helpers,
    refused: &HashSet<String>,
) -> Option<(String, HashSet<String>)> {
    let file = parsed(text)?;
    let program = Program::new(&file, helpers);
    let (calls, named) = called(&program, &file);
    let stays = |i: usize| refused.contains(&program.functions[i].key());
    let mut gone: Vec<(&Call, &Function, Inner)> = Vec::new();
    let mut aliases: HashSet<usize> = HashSet::new();
    for (i, f) in program.functions.iter().enumerate() {
        let name = f.sig.ident.to_string();
        let common = QUIET.contains(&&*name) || LOUD.contains(&&*name);
        if named.contains(&i) || stays(i) || f.of_trait || name == "main" {
            continue;
        }
        let here: Vec<&Call> = calls.iter().filter(|c| c.to == i).collect();
        // One after the other, if it is another one of them that it calls.
        let Some(inner) = Inner::of(f, &program).filter(|to| !aliases.contains(&to.function)) else {
            continue;
        };
        let fits = |c: &&Call| !stays(c.within) && (c.sure || !common) && inner.fits(c, f, &program);
        if here.is_empty() || !here.iter().all(fits) || here.iter().any(|c| c.within == inner.function) {
            continue;
        }
        aliases.insert(i);
        gone.extend(here.iter().filter_map(|c| Some((*c, f, Inner::of(f, &program)?))));
    }
    if aliases.is_empty() {
        return None;
    }
    let mut edits = Edits::new(text);
    let mut changed = HashSet::new();
    // One in the values of another comes first.
    gone.sort_by_key(|(c, ..)| std::cmp::Reverse(c.at.start));
    for (c, f, inner) in gone {
        if !aliases.contains(&c.within) {
            changed.insert(program.functions[c.within].key());
        }
        let said = inner.said(c, f, &edits);
        edits.instead(c.at.clone(), said);
    }
    for i in aliases {
        edits.without(program.functions[i].at.clone());
        changed.insert(program.functions[i].key());
    }
    Some((edits.rendered(&(0..text.len())), changed))
}

/// What such a function calls.
struct Inner {
    function: usize,
    /// How a function that is no method is called there.
    path: Option<String>,
    /// Which of its own values each one of the other's is; the first is what a method is called on.
    from: Vec<usize>,
}

impl Inner {
    fn of(f: &Function, program: &Program) -> Option<Inner> {
        let [Stmt::Expr(e, None)] = &f.block.stmts[..] else { return None };
        if !f.sig.generics.params.is_empty() {
            return None;
        }
        let own: Vec<String> = f.sig.inputs.iter().map(name).collect::<Option<_>>()?;
        let (function, path, given): (usize, _, Vec<&Expr>) = match e {
            Expr::MethodCall(m) if m.turbofish.is_none() => {
                let method = m.method.to_string();
                let common = QUIET.contains(&&*method) || LOUD.contains(&&*method);
                let to = program.by_name.get(&method).filter(|all| all.len() == 1 && !common)?[0];
                (to, None, std::iter::once(&*m.receiver).chain(&m.args).collect())
            }
            Expr::Call(c) => {
                let Expr::Path(p) = &*c.func else { return None };
                let to = program.by_path(p, &f.of)?;
                let g = &program.functions[to];
                let path = if g.of.is_empty() { String::new() } else { format!("{}::", g.of) };
                (to, Some(format!("{path}{}", g.sig.ident)), c.args.iter().collect())
            }
            _ => return None,
        };
        let from: Vec<usize> = given
            .iter()
            .map(|e| match e {
                Expr::Path(p) => own.iter().position(|n| p.path.is_ident(n)),
                _ => None,
            })
            .collect::<Option<_>>()?;
        let once = from.iter().collect::<HashSet<_>>().len() == from.len();
        let another = !std::ptr::eq(&program.functions[function], f) && !program.functions[function].of_trait;
        (once && another).then_some(Inner { function, path, from })
    }

    /// Whether the call can be one of the other function: nothing is worked out in another order.
    fn fits(&self, c: &Call, f: &Function, program: &Program) -> bool {
        let given = given(c);
        let quiet = |i: usize| program.is_quiet(given[i], &c.of);
        let sorted = self.from.is_sorted();
        given.len() == f.sig.inputs.len()
            && (0..given.len()).all(|i| if self.from.contains(&i) { sorted || quiet(i) } else { quiet(i) })
    }

    fn said(&self, c: &Call, f: &Function, edits: &Edits) -> String {
        let given = given(c);
        let on = |i: usize| c.on.is_some() && i == 0;
        let value = |i: usize| {
            let said = edits.rendered(&at(given[i]));
            // What a method is called on is lent by itself.
            let lent = match f.sig.inputs.first() {
                Some(FnArg::Receiver(r)) if on(i) && !matches!(given[i], Expr::Path(_)) => r,
                _ => return said,
            };
            match (&lent.reference, &lent.mutability) {
                (Some(_), Some(_)) => format!("&mut {said}"),
                (Some(_), None) => format!("&{said}"),
                _ => said,
            }
        };
        let method = &f.block.stmts[0];
        match (&self.path, method) {
            (None, Stmt::Expr(Expr::MethodCall(m), _)) => {
                let mut thing = bare(given[self.from[0]]);
                while let Expr::Reference(r) = thing {
                    thing = bare(&r.expr);
                }
                let plain = matches!(
                    thing,
                    Expr::Path(_) | Expr::Field(_) | Expr::Index(_) | Expr::MethodCall(_) | Expr::Call(_)
                );
                let thing = edits.rendered(&at(thing));
                let thing = if plain { thing } else { format!("({thing})") };
                let args: Vec<String> = self.from[1..].iter().map(|i| value(*i)).collect();
                format!("{thing}.{}({})", m.method, args.join(", "))
            }
            (path, _) => {
                let args: Vec<String> = self.from.iter().map(|i| value(*i)).collect();
                format!("{}({})", path.as_deref().unwrap_or_default(), args.join(", "))
            }
        }
    }
}

/// What is given in the call, with what it is called on.
fn given<'a>(c: &Call<'a>) -> Vec<&'a Expr> {
    c.on.into_iter().chain(c.args.iter().copied()).collect()
}

fn name(p: &FnArg) -> Option<String> {
    match p {
        FnArg::Receiver(_) => Some("self".to_string()),
        FnArg::Typed(t) => match &*t.pat {
            Pat::Ident(p) if p.subpat.is_none() => Some(p.ident.to_string()),
            _ => None,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::super::unused;
    use hashbrown::HashSet;

    #[test]
    fn another_name_for_a_function_goes() {
        let text = "enum Test { One, Two }\n\nimpl Test {\n\
             fn water(self, x: i32, world: &World) -> bool {\nworld.has_water(x)\n}\n}\n\n\
             impl World {\nfn has_water(&self, x: i32) -> bool {\nself.at == x\n}\n\n\
             fn side(&self, unit: &Unit) -> i32 {\nunit.side_of(self)\n}\n\n\
             fn go(&self, test: Test, x: i32) -> bool {\ntest.water(x + 1, self) && self.side(&self.units[0]) > 0\n}\n\n\
             fn run(&self) -> bool {\nself.go(Test::One, 3) || self.go(Test::Two, 4)\n}\n}\n\n\
             impl Unit {\nfn side_of(&self, world: &World) -> i32 {\nself.of + world.at\n}\n}\n\n\
             fn main() {\nprintln!(\"{}\", World::new().run());\n}\n";
        let (new, _) = unused(text, None, &HashSet::new()).expect("there are such functions");
        assert!(new.contains("self.has_water(x + 1) && self.units[0].side_of(self) > 0"), "{new}");
        assert!(new.contains("fn go(&self, x: i32) -> bool") && !new.contains("Test"), "{new}");
        assert!(!new.contains("fn side("), "{new}");
    }
}
