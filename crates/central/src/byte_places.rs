//! Places in a text with letters beyond ASCII. Java counts its letters, Rust its bytes. What a search
//! gives is a number of bytes, though, and where a method does nothing with such places but cut the same
//! text there and compare them, nobody sees the difference: `out.push_str(&text[last..found.start()])`.

use crate::infer::{Facts, Shape};
use crate::ir::*;
use crate::specialize::Closed;
use hashbrown::{HashMap, HashSet};

/// The texts in the program that are cut at places in bytes: the expressions that name them there.
pub fn find(p: &Closed, facts: &Facts) -> Vec<ExprId> {
    let mut out = Vec::new();
    for m in p.methods.values() {
        let Some(body) = &m.body else { continue };
        let mut any = false;
        walk(body, &mut |e| any |= matches!(&e.kind, ExprKind::Op(op, _) if searches(op)), &mut |_| {});
        if any {
            let mut seen = Places::new(facts);
            m.params.iter().for_each(|q| seen.declares(&q.name));
            seen.body(body);
            out.append(&mut seen.cut_in_bytes());
        }
    }
    out
}

fn searches(op: &str) -> bool {
    matches!(
        op,
        "found.start"
            | "found.end"
            | "match.start"
            | "match.end"
            | "str.index_of"
            | "str.last_index_of"
            | "str.find"
            | "str.rfind"
    )
}

/// The place of the text and those of the positions in it, for the operations that cut a text or look
/// at a part of it.
fn cuts(op: &str) -> Option<(usize, std::ops::RangeFrom<usize>)> {
    match op {
        "str.sub" | "str.sub_from" => Some((0, 1..)),
        "str.starts_with_from" => Some((0, 2..)),
        "sb.push_range" => Some((1, 2..)),
        _ => None,
    }
}

/// What a method has to do with places in texts.
struct Places<'a> {
    facts: &'a Facts,
    /// How far it has been read: what comes first has the lower number.
    at: usize,
    /// Where each local is declared, and how often.
    declared: HashMap<&'a str, (usize, usize)>,
    /// What each local is given, and whether it is a `let` that does so first.
    given: HashMap<&'a str, Vec<&'a Expr>>,
    /// The locals that are counted up or down.
    counted: HashSet<&'a str>,
    /// Where each local is given something new: from its beginning to its end.
    anew: HashMap<&'a str, Vec<(usize, usize)>>,
    /// Loops, from the first to the last.
    loops: Vec<(usize, usize)>,
    /// The text that a match was found in.
    texts: HashMap<&'a str, &'a Expr>,
    /// Every expression that may be one with places in it, and where it stands.
    uses: Vec<(usize, &'a Expr)>,
    /// How often each local is read.
    reads: HashMap<&'a str, usize>,
}

impl<'a> Places<'a> {
    fn new(facts: &'a Facts) -> Self {
        Places {
            facts,
            at: 0,
            declared: HashMap::new(),
            given: HashMap::new(),
            counted: HashSet::new(),
            anew: HashMap::new(),
            loops: Vec::new(),
            texts: HashMap::new(),
            uses: Vec::new(),
            reads: HashMap::new(),
        }
    }

    fn declares(&mut self, name: &'a str) {
        self.at += 1;
        self.declared.entry(name).or_insert((self.at, 0)).1 += 1;
    }

    fn body(&mut self, body: &'a [Stmt]) {
        body.iter().for_each(|s| self.stmt(s));
    }

    fn stmt(&mut self, s: &'a Stmt) {
        self.at += 1;
        let from = self.at;
        match &s.kind {
            StmtKind::Let { name, init, .. } => {
                if let Some(e) = init {
                    self.expr(e);
                    self.given.entry(name).or_default().push(e);
                    self.found(name, e);
                }
                self.declares(name);
                return;
            }
            StmtKind::Each { name, over, .. } => {
                self.declares(name);
                if let ExprKind::Op(op, args) = &over.kind
                    && matches!(op.as_str(), "regex.each" | "regex.each_found")
                {
                    self.texts.insert(name, &args[1]);
                }
            }
            StmtKind::Try { resources, catches, .. } => {
                resources.iter().for_each(|r| self.declares(&r.name));
                catches.iter().for_each(|c| self.declares(&c.name));
            }
            _ => {}
        }
        stmt_parts(s, &mut |part| match part {
            Part::Expr(e) => self.expr(e),
            Part::Stmt(s) => self.stmt(s),
        });
        if matches!(s.kind, StmtKind::Loop { .. } | StmtKind::Each { .. }) {
            self.loops.push((from, self.at));
        }
    }

    fn found(&mut self, name: &'a str, e: &'a Expr) {
        if let ExprKind::Op(op, args) = &e.kind
            && matches!(op.as_str(), "regex.find" | "regex.captures")
        {
            self.texts.insert(name, &args[1]);
        }
    }

    fn expr(&mut self, e: &'a Expr) {
        self.at += 1;
        let from = self.at;
        match &e.kind {
            ExprKind::Local(n) => *self.reads.entry(n).or_default() += 1,
            ExprKind::Lambda { params, .. } => params.iter().for_each(|q| self.declares(&q.name)),
            ExprKind::Op(..) | ExprKind::Binary { .. } => self.uses.push((from, e)),
            ExprKind::Update { target, .. } => {
                if let ExprKind::Local(n) = &target.kind {
                    self.counted.insert(n);
                }
            }
            ExprKind::Assign { target, value } => {
                if let ExprKind::Local(n) = &target.kind {
                    self.expr(value);
                    self.given.entry(n).or_default().push(value);
                    self.anew.entry(n).or_default().push((from, self.at));
                    return;
                }
            }
            _ => {}
        }
        parts(e, &mut |part| match part {
            Part::Expr(e) => self.expr(e),
            Part::Stmt(s) => self.stmt(s),
        });
    }

    /// The text that the expression names, if it is a local that is declared once.
    fn text(&self, e: &'a Expr) -> Option<&'a str> {
        let ExprKind::Local(n) = &e.kind else { return None };
        let once = self.declared.get(n.as_str()).is_some_and(|d| d.1 == 1);
        let ty = self.facts.exprs[e.id as usize]?;
        (once && *self.facts.shape(ty) == Shape::Str).then_some(n)
    }

    /// Whether the local is the same text all the time.
    fn stays(&self, text: &str) -> bool {
        !self.anew.contains_key(text) && !self.counted.contains(text)
    }

    /// Whether the text is, at `at`, still the one that it was when `since` was declared.
    fn still(&self, text: &str, since: &str, at: usize) -> bool {
        let Some((since, 1)) = self.declared.get(since).copied() else { return false };
        let around = |l: &&(usize, usize)| l.0 < at && at <= l.1 && l.0 > since;
        self.anew.get(text).into_iter().flatten().all(|(from, to)| {
            let before = *to < since;
            let after = *from > at || *from < at && at <= *to;
            before || after && !self.loops.iter().filter(around).any(|l| l.0 < *from && *to <= l.1)
        })
    }

    /// The text that a match was found in, if that is still the one at `at`.
    fn text_of_match(&self, e: &'a Expr, at: usize) -> Option<&'a str> {
        match &e.kind {
            ExprKind::Local(n) => {
                let text = self.text(self.texts.get(n.as_str())?)?;
                let once = !self.anew.contains_key(n.as_str());
                (once && (self.stays(text) || self.still(text, n, at))).then_some(text)
            }
            _ => None,
        }
    }

    /// Whether the value is a place in the text, with what is named for it: the text or a match, and the
    /// locals among `known` that are read.
    fn is_place(&self, e: &'a Expr, at: usize, text: &str, known: &Known<'a>, named: &mut Named<'a>) -> bool {
        match &e.kind {
            ExprKind::Int(-1 | 0) | ExprKind::Null => true,
            ExprKind::Local(n) => {
                named.locals.push(n);
                known.get(n.as_str()).is_some_and(|t| *t == text)
            }
            ExprKind::Op(op, args) => match op.as_str() {
                "found.start" | "found.end" | "match.start" | "match.end" => {
                    named.texts.push(args[0].id);
                    self.text_of_match(&args[0], at) == Some(text)
                }
                "str.len" | "str.index_of" | "str.last_index_of" | "str.find" | "str.rfind"
                    if args.len() <= 2 =>
                {
                    named.texts.push(args[0].id);
                    self.stays(text) && self.text(&args[0]) == Some(text)
                }
                "opt.past" => {
                    matches!(args[1].kind, ExprKind::Int(1))
                        && self.is_place(&args[0], at, text, known, named)
                        && self.finds_a_byte(&args[0])
                }
                _ => false,
            },
            // The place after a letter that takes one byte.
            ExprKind::Binary { op: BinOp::Add, l, r } if matches!(r.kind, ExprKind::Int(1)) => {
                self.is_place(l, at, text, known, named) && self.finds_a_byte(l)
            }
            ExprKind::Cond { t, e, .. } => {
                self.is_place(t, at, text, known, named) && self.is_place(e, at, text, known, named)
            }
            _ => false,
        }
    }

    /// Whether the value is the place of a letter of ASCII that is looked for, or none.
    fn finds_a_byte(&self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Op(op, args) if op.starts_with("str.") && searches(op) => match &args[1].kind {
                ExprKind::Char(c) => *c < 128,
                ExprKind::Str(s) => s.len() == 1,
                _ => false,
            },
            ExprKind::Local(n) => {
                let given = self.given.get(n.as_str());
                given.is_some_and(|all| {
                    all.iter().all(|e| !matches!(e.kind, ExprKind::Local(_)) && self.finds_a_byte(e))
                })
            }
            _ => false,
        }
    }

    /// The text that is meant where the expression has places in it.
    fn meant(&self, e: &'a Expr, at: usize, known: &Known<'a>) -> Option<&'a str> {
        match &e.kind {
            ExprKind::Local(n) => known.get(n.as_str()).copied(),
            ExprKind::Op(op, args) if searches(op) || op == "str.len" => {
                if op.starts_with("str.") {
                    self.text(&args[0])
                } else {
                    self.text_of_match(&args[0], at)
                }
            }
            ExprKind::Op(op, args) if op == "opt.past" => self.meant(&args[0], at, known),
            ExprKind::Binary { op: BinOp::Add, l, .. } => self.meant(l, at, known),
            ExprKind::Cond { t, e, .. } => self.meant(t, at, known).or_else(|| self.meant(e, at, known)),
            _ => None,
        }
    }

    /// What is named where the text is cut at places in it, or such places are compared.
    fn cut(&self, e: &'a Expr, at: usize, known: &Known<'a>) -> Option<Named<'a>> {
        let mut named = Named::default();
        let ok = match &e.kind {
            ExprKind::Op(op, args) => {
                let (of, places) = cuts(op)?;
                let text = self.text(&args[of])?;
                named.texts.push(args[of].id);
                self.wide(&args[of])
                    && args[places].iter().all(|a| self.is_place(a, at, text, known, &mut named))
            }
            ExprKind::Binary { op, l, r } if op.turned().is_some() => {
                let text = self.meant(l, at, known).or_else(|| self.meant(r, at, known))?;
                self.is_place(l, at, text, known, &mut named) && self.is_place(r, at, text, known, &mut named)
            }
            _ => false,
        };
        ok.then_some(named)
    }

    fn wide(&self, e: &Expr) -> bool {
        self.facts.exprs[e.id as usize].is_some_and(|t| self.facts.wide(t))
    }

    fn cut_in_bytes(&self) -> Vec<ExprId> {
        // The locals that may be places, each in one text.
        let mut known: Known = HashMap::new();
        loop {
            let before = known.len();
            for (n, given) in &self.given {
                let Some((at, 1)) = self.declared.get(n).copied() else { continue };
                if known.contains_key(n) || self.counted.contains(n) {
                    continue;
                }
                let text = given.iter().find_map(|e| self.meant(e, at, &known));
                let there = |t: &&str| self.stays(t) && self.declared[*t].0 < at;
                if let Some(text) = text.filter(there) {
                    known.insert(n, text);
                }
            }
            if known.len() == before {
                break;
            }
        }
        loop {
            let mut good: HashMap<&str, usize> = HashMap::new();
            let mut out: Vec<ExprId> = Vec::new();
            let mut see = |named: Named<'a>| {
                named.locals.iter().for_each(|n| *good.entry(n).or_default() += 1);
                out.extend(named.texts);
            };
            for (at, e) in &self.uses {
                self.cut(e, *at, &known).into_iter().for_each(&mut see);
            }
            let mut lost: Vec<&str> = Vec::new();
            for (n, text) in &known {
                for e in &self.given[n] {
                    let mut named = Named::default();
                    if self.is_place(e, usize::MAX, text, &known, &mut named) {
                        see(named);
                    } else {
                        lost.push(n);
                    }
                }
            }
            lost.extend(known.keys().filter(|n| good.get(*n) != self.reads.get(*n)));
            if lost.is_empty() {
                return out;
            }
            lost.into_iter().for_each(|n| _ = known.remove(n));
        }
    }
}

/// The locals that are places, and the text that each is one in.
type Known<'a> = HashMap<&'a str, &'a str>;

/// What the places in a text name: the text itself or a match in it, and locals.
#[derive(Default)]
struct Named<'a> {
    texts: Vec<ExprId>,
    locals: Vec<&'a str>,
}
