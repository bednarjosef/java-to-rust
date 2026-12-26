//! A text that a loop takes letters out of by their number, and that can have letters beyond ASCII:
//! Rust finds the third of those only by going over the first two. What a loop needs is a list of
//! them, which one writes before it: `let chars: Vec<char> = text.chars().collect();`.

use crate::dissolve::Numbers;
use crate::infer::{Facts, Shape};
use crate::ir::*;
use crate::specialize::Closed;
use hashbrown::HashSet;

/// The program with such lists, or `None` where it needs none.
pub fn improve(p: &Closed, f: &Facts) -> Option<Closed> {
    if crate::simplify::caught(p, "TextIndex") {
        return None;
    }
    let mut out = p.clone();
    let kept: HashSet<(String, String)> = p
        .classes
        .values()
        .flat_map(|c| c.fields.iter().map(move |f| (c, f)))
        .filter(|(_, f)| f.is_final && !f.is_static)
        .map(|(c, f)| (c.name.clone(), f.name.clone()))
        .collect();
    let mut numbers = Numbers::take(&mut out);
    let mut found = false;
    for (k, m) in &mut out.methods {
        let Some(body) = &mut m.body else { continue };
        let mut own: Vec<String> = m.params.iter().map(|p| p.name.clone()).collect();
        walk(body, &mut |_| {}, &mut |s| {
            if let StmtKind::Let { name, init: Some(_), .. } = &s.kind {
                own.push(name.clone());
            }
        });
        own.retain(|n| {
            let ty = f.locals.get(&(k.clone(), n.clone()));
            ty.is_some_and(|t| *f.shape(*t) == Shape::Str && f.wide(*t))
                && !crate::specialize::assigns(body, n)
        });
        // A field that keeps its value is as good, but where it gets that.
        if m.kind != MethodKind::Ctor {
            walk(
                body,
                &mut |e| {
                    if let Some(text) = letter_of(e)
                        && let ExprKind::Field { class, name, .. } = &text.kind
                        && let Some(place) = place_of(text)
                        && kept.contains(&(class.clone(), name.clone()))
                        && f.wide(f.of(text))
                        && !own.contains(&place)
                    {
                        own.push(place);
                    }
                },
                &mut |_| {},
            );
        }
        if own.is_empty() {
            continue;
        }
        let fields = own.iter().filter(|n| n.starts_with("this.")).cloned();
        let known =
            m.params.iter().map(|p| p.name.clone()).filter(|n| own.contains(n)).chain(fields).collect();
        let mut letters = Letters { f, own, numbers: &mut numbers, found: false };
        letters.stmts(body, known);
        found |= letters.found;
    }
    numbers.give_back(&mut out);
    out.settle();
    found.then_some(out)
}

struct Letters<'a> {
    f: &'a Facts,
    /// The texts of the method that can have any letters, and keep their value.
    own: Vec<String>,
    numbers: &'a mut Numbers,
    found: bool,
}

/// The text that the expression takes a letter out of, by a number that is not always the same.
fn letter_of(e: &Expr) -> Option<&Expr> {
    match &e.kind {
        ExprKind::Op(op, args) if op == "str.char_at" && !matches!(args[1].kind, ExprKind::Int(_)) => {
            Some(&args[0])
        }
        _ => None,
    }
}

/// The name of a local, or of a field of the object itself.
fn place_of(e: &Expr) -> Option<String> {
    match &e.kind {
        ExprKind::Local(n) => Some(n.clone()),
        ExprKind::Field { obj, name, .. } if matches!(obj.kind, ExprKind::This) => {
            Some(format!("this.{name}"))
        }
        _ => None,
    }
}

fn is(e: &Expr, place: &str) -> bool {
    place_of(e).is_some_and(|p| p == place)
}

impl Letters<'_> {
    /// `known`: the texts that have a name where the statements begin.
    fn stmts(&mut self, body: &mut Vec<Stmt>, mut known: HashSet<String>) {
        let mut at = 0;
        while at < body.len() {
            if let StmtKind::Let { name, .. } = &body[at].kind
                && self.own.contains(name)
            {
                known.insert(name.clone());
            }
            // One that counts has its variable beside it, in a block of the two.
            let loops = |s: &Stmt| matches!(s.kind, StmtKind::Loop { .. } | StmtKind::Each { .. });
            if loops(&body[at]) || matches!(&body[at].kind, StmtKind::Block(b) if b.iter().any(loops)) {
                let mut looked: Vec<Expr> = Vec::new();
                walk(
                    &body[at..=at],
                    &mut |e| {
                        if let Some(text) = letter_of(e)
                            && let Some(n) = place_of(text)
                            && known.contains(&n)
                            && (!self.f.null(self.f.of(text)) || self.f.narrowed.contains(&text.id))
                            && !looked.iter().any(|l| is(l, &n))
                        {
                            looked.push(text.clone());
                        }
                    },
                    &mut |_| {},
                );
                for text in looked {
                    // What asks before the loop how long the text is can ask the list.
                    let from = body[..at].iter().position(|s| self.measures(s, &text)).unwrap_or(at);
                    let list = self.list(&text, &mut body[from..]);
                    body.insert(from, list);
                    at += 1;
                }
            }
            own_bodies(&mut body[at], &mut |b| self.stmts(b, known.clone()));
            at += 1;
        }
    }

    /// Whether the statement asks for the length of the text, or for a letter, and that is there.
    fn measures(&self, s: &Stmt, text: &Expr) -> bool {
        let Some(n) = place_of(text) else { return false };
        let mut found = false;
        walk(
            std::slice::from_ref(s),
            &mut |e| {
                if let ExprKind::Op(op, args) = &e.kind
                    && matches!(op.as_str(), "str.len" | "str.char_at")
                    && is(&args[0], &n)
                {
                    found |= !self.f.null(self.f.of(&args[0])) || self.f.narrowed.contains(&args[0].id);
                }
            },
            &mut |_| {},
        );
        found
    }

    /// The statement that makes a list of the letters, which the statements then use.
    fn list(&mut self, text: &Expr, body: &mut [Stmt]) -> Stmt {
        self.found = true;
        let n = place_of(text).expect("a text with a name");
        let word = if self.own.len() == 1 {
            "chars".to_string()
        } else {
            format!("{}Chars", n.trim_start_matches("this.").split('#').next().unwrap_or_default())
        };
        let name = self.numbers.name(&word);
        let ty = Type::Array(Box::new(Type::Char));
        for s in body {
            rewrite_stmt(s, &mut |e| {
                let ExprKind::Op(op, args) = &mut e.kind else { return };
                let letter = op == "str.char_at";
                if !letter && op != "str.len" || !is(&args[0], &n) {
                    return;
                }
                let line = e.line;
                let list =
                    Expr { id: self.numbers.id(), ty: ty.clone(), line, kind: ExprKind::Local(name.clone()) };
                e.id = self.numbers.id();
                e.kind = if letter {
                    let index = args.pop().expect("the number of the letter");
                    ExprKind::Index { array: Box::new(list), index: Box::new(index) }
                } else {
                    ExprKind::Op("array.len".into(), vec![list])
                };
            });
        }
        let mut text = text.clone();
        self.numbers.renew(&mut text);
        let line = text.line;
        let kind = ExprKind::Op("str.chars".into(), vec![text]);
        let init = Some(Expr { id: self.numbers.id(), ty: ty.clone(), line, kind });
        Stmt { line, kind: StmtKind::Let { name, ty, init } }
    }
}
