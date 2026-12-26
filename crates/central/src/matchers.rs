//! Patterns of texts, and what looks for them.
//!
//! A front end has an object that looks through a text for a pattern, step by step, and keeps what
//! it found last (`matcher.*`). Rust gives what is found as a value: `if let Some(found) =
//! NUMBER.captures(text)`, and `for word in WORD.find_iter(text)`. This tells which of these the
//! program does with each such object, and leaves alone what is something else.
//!
//! A pattern that is written out becomes a constant of the program, so that it is made only once,
//! and one that has to match a whole text says so itself: `^..$`.

use crate::infer::pure;
use crate::ir::*;
use crate::patterns::Pattern;
use crate::specialize::{Closed, MethodKey, Static, assigns};
use hashbrown::{HashMap, HashSet};
use std::collections::BTreeSet;

/// Where a pattern has to match.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
enum How {
    Anywhere,
    Start,
    Whole,
}

impl How {
    fn op(self) -> &'static str {
        match self {
            How::Anywhere => "regex.anywhere",
            How::Start => "regex.start",
            How::Whole => "regex.whole",
        }
    }

    fn of(op: &str) -> Option<How> {
        [How::Anywhere, How::Start, How::Whole].into_iter().find(|h| h.op() == op)
    }
}

/// Whether the operation gives a position in a text.
pub fn gives_position(op: &str) -> bool {
    matches!(op, "opt.past" | "found.start" | "found.end" | "match.start" | "match.end")
}

type Place = (String, String);

/// Whether something still looks through a text as an object that a pattern gave.
pub fn any(p: &Closed) -> bool {
    let mut found = false;
    let mut see = |e: &Expr| found |= matches!(&e.kind, ExprKind::Op(op, _) if op.starts_with("matcher."));
    p.methods.values().filter_map(|m| m.body.as_ref()).for_each(|b| walk(b, &mut see, &mut |_| {}));
    found
}

pub fn matchers(p: &mut Closed) {
    let mut any = false;
    let mut see = |e: &Expr| {
        any |= match &e.kind {
            ExprKind::Op(op, args) => {
                op.starts_with("regex.") || op.starts_with("matcher.") || needs_regex(op, args)
            }
            _ => false,
        }
    };
    for m in p.methods.values() {
        walk(m.body.as_deref().unwrap_or_default(), &mut see, &mut |_| {});
    }
    p.statics.iter().filter_map(|s| s.init.as_ref()).for_each(|e| walk_expr(e, &mut see, &mut |_| {}));
    if !any {
        return;
    }
    let mut w = Patterns { texts: texts(p), ..Patterns::default() };
    let keys: Vec<MethodKey> = p.methods.keys().cloned().collect();
    for s in &mut p.statics {
        if let Some(e) = &mut s.init {
            rewrite(e, &mut |e| w.library(e));
        }
    }
    w.find(p);
    w.unreadable(p);
    w.kinds(p);
    w.receive(p);
    let mut written = |e: &mut Expr| {
        if !matches!(&e.kind, ExprKind::Op(name, args) if name == "regex.new" && args.len() > 1) {
            return;
        }
        if let Some(text) = w.pattern(e) {
            e.kind = ExprKind::Op("regex.new".into(), vec![make(Type::Str, e.line, ExprKind::Str(text))]);
        } else if let ExprKind::Op(_, args) = &mut e.kind
            && let ExprKind::Int(flags) = args[1].kind
            && let Some(marks) = flagged("", flags).filter(|_| flags & LITERAL == 0)
        {
            args.pop();
            let text = args.pop().expect("the pattern");
            let line = e.line;
            args.push(make(
                Type::Str,
                line,
                ExprKind::Concat(vec![make(Type::Str, line, ExprKind::Str(marks)), text]),
            ));
        }
    };
    p.statics.iter_mut().filter_map(|s| s.init.as_mut()).for_each(|e| rewrite(e, &mut written));
    for m in p.methods.values_mut() {
        rewrite_stmts(m.body.get_or_insert_default(), &mut written);
    }
    for k in keys {
        let Some(mut body) = p.methods.get_mut(&k).and_then(|m| m.body.take()) else { continue };
        w.class.clone_from(&k.0);
        w.unnamed = unnamed(k.1.split('/').next().unwrap_or_default());
        rewrite_stmts(&mut body, &mut |e| w.library(e));
        w.named(&mut body);
        declared(&mut body);
        let mut names = crate::tidy::names(&p.methods[&k].params, &body);
        w.list(&mut body, &mut names);
        rewrite_stmts(&mut body, &mut |e| w.at_once(e));
        rewrite_stmts(&mut body, &mut |e| w.hoisted(e));
        p.methods.get_mut(&k).expect("a key").body = Some(body);
    }
    w.told(p);
    // Only one that is written out is sure to be a pattern.
    for m in p.methods.values_mut() {
        rewrite_stmts(m.body.get_or_insert_default(), &mut |e| {
            if let ExprKind::Op(name, args) = &mut e.kind
                && name == "regex.new"
                && !matches!(args[0].kind, ExprKind::Str(_))
            {
                *name = "regex.compile".into();
            }
        });
    }
    p.statics.append(&mut w.new);
    ends(p, &w.kinds);
    let mut next = p.exprs;
    let mut number = |e: &mut Expr| {
        if e.id == 0 {
            next += 1;
            e.id = next;
        }
    };
    for m in p.methods.values_mut() {
        rewrite_stmts(m.body.get_or_insert_default(), &mut number);
    }
    p.statics.iter_mut().filter_map(|s| s.init.as_mut()).for_each(|e| rewrite(e, &mut number));
    for c in p.classes.values_mut() {
        c.constants.iter_mut().flat_map(|k| &mut k.args).for_each(|e| rewrite(e, &mut number));
    }
    p.exprs = next + 1;
}

/// `Matcher m; if ((m = DATE.matcher(text)).matches()) ..` has the matcher before the test.
fn declared(body: &mut Vec<Stmt>) {
    let mut open: Vec<String> = Vec::new();
    walk(body, &mut |_| {}, &mut |s| {
        if let StmtKind::Let { name, ty, init: None } = &s.kind
            && is_lib(ty, "Matcher")
        {
            open.push(name.clone());
        }
    });
    let mentions = |list: &[Stmt], name: &str| {
        let mut n = 0;
        walk(list, &mut |e| n += usize::from(is_local(e, name)), &mut |_| {});
        n
    };
    for name in open {
        let all = mentions(body, &name);
        let mut found = false;
        crate::stretches::each_list(body, &mut |list| {
            for i in 0..list.len() {
                if found || mentions(&list[i..=i], &name) != all {
                    continue;
                }
                let StmtKind::If { c, .. } = &mut list[i].kind else { continue };
                let Some(first) = begins(c, &name) else { continue };
                let line = first.line;
                let ty = first.ty.clone();
                let own = Expr { kind: ExprKind::Local(name.clone()), ..first.clone() };
                let ExprKind::Assign { value, .. } = std::mem::replace(first, own).kind else { continue };
                let new = StmtKind::Let { name: name.clone(), ty, init: Some(*value) };
                list.insert(i, Stmt { line, kind: new });
                found = true;
            }
        });
        if found {
            crate::stretches::each_list(body, &mut |list| {
                list.retain(|s| !matches!(&s.kind, StmtKind::Let { name: n, init: None, .. } if *n == name));
            });
        }
    }
}

/// Where a test begins with giving the matcher its value.
fn begins<'a>(c: &'a mut Expr, name: &str) -> Option<&'a mut Expr> {
    if matches!(&c.kind, ExprKind::Assign { target, value } if is_local(target, name) && new_matcher(value).is_some())
    {
        return Some(c);
    }
    match &mut c.kind {
        ExprKind::Op(_, args) => begins(args.first_mut()?, name),
        ExprKind::Binary { l, .. } => begins(l, name),
        ExprKind::Unary { e, .. } | ExprKind::Cast(e) => begins(e, name),
        _ => None,
    }
}

/// Whether what a text is asked for takes more than the methods of Rust's texts.
fn needs_regex(op: &str, args: &[Expr]) -> bool {
    use crate::generate::{Separator, separator, whole_match};
    let ExprKind::Str(pattern) = &args.get(1).map_or(&ExprKind::Null, |a| &a.kind) else {
        return matches!(op, "str.matches" | "str.replace_all" | "str.replace_first" | "str.split");
    };
    match op {
        "str.matches" => whole_match("s", pattern).is_none(),
        "str.split" | "str.split_limit" => separator(pattern).is_none(),
        "str.replace_all" => separator(pattern).is_none_or(|s| matches!(s, Separator::Around(_))),
        "str.replace_first" => {
            !matches!(separator(pattern), Some(Separator::Text(_) | Separator::Class { many: false, .. }))
        }
        _ => false,
    }
}

/// The statics that are a text which is written out.
fn texts(p: &Closed) -> HashMap<Place, String> {
    let mut out = HashMap::new();
    // One can be made of others that come later.
    let mut before = usize::MAX;
    while before != out.len() {
        before = out.len();
        for s in p.statics.iter().filter(|s| s.is_final) {
            if let Some(text) = s.init.as_ref().and_then(|e| text_of(&out, e)) {
                out.insert((s.class.clone(), s.name.clone()), text);
            }
        }
    }
    out
}

/// What a replacement is where it is written out: a text, and whether it names parts of the match.
/// In the text, `$1` is a part as Rust's patterns name it, and `$$` a dollar.
fn replacement(text: &str) -> (String, bool) {
    let (mut out, mut parts) = (String::new(), false);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('$') => out.push_str("$$"),
                Some(c) => out.push(c),
                None => {}
            },
            '$' => {
                parts = true;
                let name: String = if chars.peek() == Some(&'{') {
                    chars.by_ref().skip(1).take_while(|c| *c != '}').collect()
                } else {
                    chars.next().into_iter().collect()
                };
                let goes_on = chars.peek().is_some_and(|c| c.is_alphanumeric() || *c == '_');
                out.push_str(&if goes_on { format!("${{{name}}}") } else { format!("${name}") });
            }
            _ => out.push(c),
        }
    }
    (out, parts)
}

/// The function that makes what is put in the place of a match, where its text is meant as it is.
fn literally(mut f: Expr) -> Option<Expr> {
    let mut marks = false;
    rewrite(&mut f, &mut |e| {
        if let ExprKind::Op(name, args) = &mut e.kind
            && name == "regex.as_it_is"
        {
            *e = args.remove(0);
        }
    });
    walk_expr(
        &f,
        &mut |e| marks |= matches!(&e.kind, ExprKind::Str(s) if s.contains(['$', '\\'])),
        &mut |_| {},
    );
    (matches!(f.kind, ExprKind::Lambda { .. }) && !marks).then_some(f)
}

/// The same as an operand of `regex.replace_all`.
fn replaced_by(e: Expr) -> Expr {
    match e.kind {
        ExprKind::Str(s) => Expr { kind: ExprKind::Str(replacement(&s).0), ..e },
        _ => e,
    }
}

fn text_of(known: &HashMap<Place, String>, e: &Expr) -> Option<String> {
    match &e.kind {
        ExprKind::Str(s) => Some(s.clone()),
        ExprKind::Char(c) => char::from_u32(*c).map(String::from),
        ExprKind::Static { class, name } => known.get(&(class.clone(), name.clone())).cloned(),
        ExprKind::Concat(parts) => parts.iter().map(|x| text_of(known, x)).collect(),
        _ => None,
    }
}

#[derive(Default)]
struct Patterns {
    texts: HashMap<Place, String>,
    /// The statics and fields that hold a pattern which is written out.
    patterns: HashMap<Place, String>,
    new: Vec<Static>,
    given: Given,
    /// The fields of enums whose constants each have a pattern, and the operand of the constructor
    /// that it is.
    kinds: HashMap<Place, (MethodKey, usize)>,
    /// The class of the method at hand, and what a pattern in it is called that has no name.
    class: String,
    unnamed: String,
}

fn make(ty: Type, line: u32, kind: ExprKind) -> Expr {
    Expr { id: 0, ty, line, kind }
}

fn op(name: &str, args: Vec<Expr>, ty: Type, line: u32) -> Expr {
    make(ty, line, ExprKind::Op(name.into(), args))
}

fn lib(name: &str) -> Type {
    Type::Lib(name.into())
}

fn is_lib(t: &Type, name: &str) -> bool {
    matches!(t, Type::Lib(n) if n == name)
}

fn is_local(e: &Expr, name: &str) -> bool {
    matches!(&e.kind, ExprKind::Local(n) if n == name)
}

/// The operands of `matcher.new`.
fn new_matcher(e: &Expr) -> Option<(&Expr, &Expr)> {
    match &e.kind {
        ExprKind::Op(name, args) if name == "matcher.new" => Some((&args[0], &args[1])),
        ExprKind::Op(name, args) if name == "needed" => new_matcher(&args[0]),
        _ => None,
    }
}

/// What the statements do with an object that looks through a text.
#[derive(Default)]
struct Uses {
    /// The tests, by how they look.
    tests: Vec<How>,
    /// Which parts of what was found are asked for.
    parts: Vec<Part>,
    replaces: usize,
    /// It goes to a method that only asks for parts.
    passed: bool,
    /// It is something else as well.
    other: bool,
}

/// The parameters that are given what a search has found, and the patterns of these.
type Given = HashMap<(MethodKey, usize), Vec<Option<String>>>;

#[derive(Clone, PartialEq, Debug)]
enum Part {
    Number(i64),
    Name(String),
}

fn part(args: &[Expr]) -> Option<Part> {
    match args.get(1).map(|a| &a.kind) {
        None => Some(Part::Number(0)),
        Some(ExprKind::Int(n)) => Some(Part::Number(*n)),
        Some(ExprKind::Str(s)) => Some(Part::Name(s.clone())),
        _ => None,
    }
}

impl Uses {
    fn of(body: &[Stmt], name: &str, given: &Given) -> Uses {
        let mut out = Uses::default();
        let mut all = 0;
        walk(body, &mut |e| out.see(e, name, given, &mut all), &mut |_| {});
        out.other |= all != 0 || assigns(body, name);
        out
    }

    /// Each time the local is named is one that an operation takes away again.
    fn see(&mut self, e: &Expr, name: &str, given: &Given, all: &mut i32) {
        *all += i32::from(is_local(e, name));
        if let ExprKind::Call { class, method, args, .. } = &e.kind {
            for (i, _) in args.iter().enumerate().filter(|(_, a)| is_local(a, name)) {
                if given.contains_key(&((class.clone(), method.clone()), i)) {
                    self.passed = true;
                    *all -= 1;
                }
            }
        }
        let ExprKind::Op(op, args) = &e.kind else { return };
        if !op.starts_with("matcher.") || !args.first().is_some_and(|a| is_local(a, name)) {
            return;
        }
        *all -= 1;
        match op.as_str() {
            "matcher.matches" => self.tests.push(How::Whole),
            "matcher.begins" => self.tests.push(How::Start),
            "matcher.find" => self.tests.push(How::Anywhere),
            "matcher.group" | "matcher.named" | "matcher.start" | "matcher.end" => match part(args) {
                Some(part) => self.parts.push(part),
                None => self.other = true,
            },
            "matcher.replace_all" | "matcher.replace_first" | "matcher.append" | "matcher.append_rest" => {
                self.replaces += 1;
            }
            "matcher.groups" => {}
            _ => self.other = true,
        }
    }
}

impl Patterns {
    /// Finds the patterns that are written out and have a name.
    fn find(&mut self, p: &Closed) {
        for s in p.statics.iter().filter(|s| is_lib(&s.ty, "Pattern")) {
            if let Some(text) = s.init.as_ref().and_then(|e| self.pattern(e)) {
                self.patterns.insert((s.class.clone(), s.name.clone()), text);
            }
        }
        // One that is given another pattern somewhere is not known.
        let mut given: HashMap<Place, usize> = HashMap::new();
        for m in p.methods.values() {
            walk(
                m.body.as_deref().unwrap_or_default(),
                &mut |e| {
                    let ExprKind::Assign { target, value } = &e.kind else { return };
                    if !is_lib(&target.ty, "Pattern") {
                        return;
                    }
                    if let ExprKind::Field { class, name, .. } | ExprKind::Static { class, name } =
                        &target.kind
                    {
                        let place = (class.clone(), name.clone());
                        *given.entry(place.clone()).or_default() += 1;
                        if let Some(text) = self.pattern(value) {
                            given
                                .entry(place.clone())
                                .and_modify(|n| *n += usize::from(self.patterns.contains_key(&place)));
                            self.patterns.insert(place, text);
                        } else {
                            given.insert(place, 2);
                        }
                    }
                },
                &mut |_| {},
            );
        }
        self.patterns.retain(|place, _| given.get(place).is_none_or(|n| *n < 2));
    }

    /// The pattern that the expression is, where it is written out.
    fn pattern(&self, e: &Expr) -> Option<String> {
        match &e.kind {
            ExprKind::Op(name, args) if name == "regex.new" => {
                let text = text_of(&self.texts, &args[0])?;
                let flags = match args.get(1).map(|f| &f.kind) {
                    None => 0,
                    Some(ExprKind::Int(n)) => *n,
                    _ => return None,
                };
                flagged(&text, flags)
            }
            ExprKind::Static { class, name } | ExprKind::Field { class, name, .. } => {
                self.patterns.get(&(class.clone(), name.clone())).cloned()
            }
            ExprKind::Op(name, args) if How::of(name).is_some() => self.pattern(&args[0]),
            _ => None,
        }
    }

    /// A constant with a pattern that Rust does not have stands where it is used, so that only that
    /// is refused.
    fn unreadable(&mut self, p: &mut Closed) {
        let gone: HashMap<Place, String> = p
            .statics
            .iter()
            .map(|s| (s.class.clone(), s.name.clone()))
            .filter_map(|at| Some((at.clone(), self.patterns.get(&at)?.clone())))
            .filter(|(_, text)| Pattern::read(text).is_none())
            .collect();
        if gone.is_empty() {
            return;
        }
        p.statics.retain(|s| !gone.contains_key(&(s.class.clone(), s.name.clone())));
        self.patterns.retain(|at, _| !gone.contains_key(at));
        for m in p.methods.values_mut() {
            rewrite_stmts(m.body.get_or_insert_default(), &mut |e| {
                if let ExprKind::Static { class, name } = &e.kind
                    && let Some(text) = gone.get(&(class.clone(), name.clone()))
                {
                    let text = make(Type::Str, e.line, ExprKind::Str(text.clone()));
                    e.kind = ExprKind::Op("regex.new".into(), vec![text]);
                }
            });
        }
    }

    /// `NUMBER("[0-9]+")`, whose constructor makes a pattern of the text: the constants are given the
    /// patterns themselves.
    fn kinds(&mut self, p: &mut Closed) {
        for (class, c) in &mut p.classes {
            let ctors: BTreeSet<String> = c.constants.iter().map(|k| k.ctor.clone()).collect();
            if c.constants.iter().any(|k| k.class.is_some()) {
                continue;
            }
            for ctor in ctors {
                let key = (class.clone(), ctor);
                let Some(m) = p.methods.get_mut(&key) else { continue };
                if m.params.iter().any(|q| assigns(m.body.as_deref().unwrap_or_default(), &q.name)) {
                    continue;
                }
                let params = m.params.clone();
                let names = crate::tidy::names(&m.params, m.body.as_deref().unwrap_or_default());
                for s in m.body.iter_mut().flatten() {
                    let StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) = &mut s.kind
                    else {
                        continue;
                    };
                    let ExprKind::Field { class: owner, name, .. } = &target.kind else { continue };
                    if !makes_pattern(value) || names.contains(name) {
                        continue;
                    }
                    let pattern = |k: &Constant| -> Option<Expr> {
                        let mut made = (**value).clone();
                        rewrite(&mut made, &mut |e| {
                            if let ExprKind::Local(n) = &e.kind
                                && let Some(i) = params.iter().position(|p| p.name == *n)
                            {
                                *e = k.args[i].clone();
                            }
                        });
                        let text = self.pattern(&made).filter(|t| Pattern::read(t).is_some())?;
                        let text = make(Type::Str, value.line, ExprKind::Str(text));
                        Some(op("regex.new", vec![text], lib("Pattern"), value.line))
                    };
                    let ours = |k: &&mut Constant| k.ctor == key.1;
                    let made: Option<Vec<Expr>> =
                        c.constants.iter().filter(|k| k.ctor == key.1).map(pattern).collect();
                    let Some(made) = made else { continue };
                    c.constants.iter_mut().filter(ours).zip(made).for_each(|(k, e)| k.args.push(e));
                    self.kinds.insert((owner.clone(), name.clone()), (key.clone(), m.params.len()));
                    m.params.push(Param { name: name.clone(), ty: lib("Pattern") });
                    value.kind = ExprKind::Local(name.clone());
                }
            }
        }
    }

    /// Finds the parameters that are asked for parts of what was found, and for nothing else.
    fn receive(&mut self, p: &mut Closed) {
        let mut all: Vec<(MethodKey, usize)> = Vec::new();
        for (k, m) in &p.methods {
            let only = || p.methods.keys().filter(|other| other.1 == k.1).count() == 1;
            for (i, param) in m.params.iter().enumerate().filter(|(_, x)| is_lib(&x.ty, "Matcher")) {
                let uses = Uses::of(m.body.as_deref().unwrap_or_default(), &param.name, &self.given);
                if uses.tests.is_empty() && uses.replaces == 0 && !uses.other && !uses.passed && only() {
                    all.push((k.clone(), i));
                }
            }
        }
        for (k, i) in all {
            let m = p.methods.get_mut(&k).expect("a key");
            m.params[i].ty = lib("Captures");
            let name = m.params[i].name.clone();
            rewrite_stmts(m.body.get_or_insert_default(), &mut |e| {
                if is_local(e, &name) {
                    e.ty = lib("Captures");
                }
            });
            self.given.insert((k, i), Vec::new());
        }
    }

    /// Notes the pattern whose match goes to a method.
    fn give(&mut self, body: &mut [Stmt], name: &str, pattern: Option<String>) {
        let given = &mut self.given;
        let mut see = |e: &mut Expr| {
            let ExprKind::Call { class, method, args, .. } = &mut e.kind else { return };
            for (i, a) in args.iter_mut().enumerate().filter(|(_, a)| is_local(a, name)) {
                if let Some(all) = given.get_mut(&((class.clone(), method.clone()), i)) {
                    a.ty = lib("Captures");
                    all.push(pattern.clone());
                }
            }
        };
        body.iter_mut().for_each(|s| rewrite_stmt(s, &mut see));
    }

    /// Tells the methods that are given a match which parts are sure to be there.
    fn told(&self, p: &mut Closed) {
        for ((k, i), patterns) in &self.given {
            let read = |p: &Option<String>| Pattern::read(p.as_ref()?);
            let Some(known) = patterns.iter().map(read).collect::<Option<Vec<Pattern>>>() else { continue };
            let m = p.methods.get_mut(k).expect("a key");
            let name = m.params[*i].name.clone();
            let body = m.body.get_or_insert_default();
            if patterns.iter().all(|p| *p == patterns[0]) {
                known.first().into_iter().for_each(|p| settle(body, &name, p, BTreeSet::new()));
                continue;
            }
            let sure = |e: &Expr, p: &Pattern| {
                let n = part_asked(e, "match.maybe", &name).and_then(|which| number_of(&which, p));
                n.is_some_and(|n| p.sure(&BTreeSet::new()).contains(&n))
            };
            rewrite_stmts(body, &mut |e| {
                if known.iter().all(|p| sure(e, p))
                    && let ExprKind::Op(op, _) = &mut e.kind
                {
                    *op = "match.text".into();
                }
            });
        }
    }

    fn known(&self, e: &Expr) -> Option<Pattern> {
        Pattern::read(&self.pattern(e)?)
    }

    /// The methods of a text that take a pattern, where Rust's texts do not have the like.
    fn library(&mut self, e: &mut Expr) {
        let line = e.line;
        let ExprKind::Op(name, args) = &mut e.kind else { return };
        let new = |pattern: Expr| op("regex.new", vec![pattern], lib("Pattern"), line);
        if name == "regex.matches" {
            let s = args.pop().expect("a text");
            let whole = op(How::Whole.op(), vec![new(args.pop().expect("a pattern"))], lib("Pattern"), line);
            *e = op("regex.is_match", vec![whole, s], Type::Bool, line);
            return;
        }
        if name.starts_with("str.")
            && let Some(at) = args.get_mut(1)
            && let Some(text) = text_of(&self.texts, at)
        {
            at.kind = ExprKind::Str(text);
        }
        let replaces = matches!(name.as_str(), "str.replace_all" | "str.replace_first");
        let new_text = match args.get(2).map(|a| &a.kind) {
            Some(ExprKind::Str(s)) if replaces => Some(replacement(s)),
            _ => None,
        };
        if !needs_regex(name, args) && !new_text.as_ref().is_some_and(|(_, parts)| *parts) {
            if let Some((text, _)) = new_text {
                args[2].kind = ExprKind::Str(text.replace("$$", "$"));
            }
            return;
        }
        let removes = new_text.as_ref().is_some_and(|(text, _)| text.is_empty());
        if let Some((text, _)) = new_text {
            args[2].kind = ExprKind::Str(text);
        }
        if let ExprKind::Str(text) = &args[1].kind
            && let Some(known) = Pattern::read(text)
            && (name.starts_with("str.split") && known.empty() && !(known.fancy && name == "str.split")
                || name == "str.replace_all" && known.sometimes_empty() && !removes)
        {
            return;
        }
        let (to, how) = match name.as_str() {
            "str.matches" => ("regex.is_match", How::Whole),
            "str.split" => ("regex.split", How::Anywhere),
            "str.split_limit" => ("regex.split_limit", How::Anywhere),
            "str.replace_all" => ("regex.replace_all", How::Anywhere),
            _ => ("regex.replace_first", How::Anywhere),
        };
        let mut args = std::mem::take(args).into_iter();
        let (s, pattern) = (args.next().expect("a text"), args.next().expect("a pattern"));
        let pattern = match how {
            How::Anywhere => new(pattern),
            _ => op(how.op(), vec![new(pattern)], lib("Pattern"), line),
        };
        e.kind = ExprKind::Op(to.into(), [pattern, s].into_iter().chain(args).collect());
    }

    /// A local that is a pattern which is written out becomes a constant of the program.
    fn named(&mut self, body: &mut Vec<Stmt>) {
        let mut found: Vec<(String, String, u32)> = Vec::new();
        walk(body, &mut |_| {}, &mut |s| {
            if let StmtKind::Let { name, ty, init: Some(e) } = &s.kind
                && is_lib(ty, "Pattern")
                && let Some(text) = self.pattern(e)
                && matches!(e.kind, ExprKind::Op(..))
                && Pattern::read(&text).is_some()
            {
                found.push((name.clone(), text, s.line));
            }
        });
        for (name, text, line) in found {
            if assigns(body, &name) {
                continue;
            }
            let given = name.split('#').next().unwrap_or_default();
            let vague = given.len() < 2 || ["pattern", "regex", "compiled"].contains(&given);
            let called = if vague { self.unnamed.clone() } else { given.to_string() };
            let place = self.constant(&called, text, line);
            rewrite_stmts(body, &mut |e| {
                if is_local(e, &name) {
                    e.kind = place.kind.clone();
                }
            });
            without_let(body, &name);
        }
    }

    /// A new static for the pattern, or the one that is there.
    fn constant(&mut self, base: &str, text: String, line: u32) -> Expr {
        let known = self.patterns.iter().find(|((class, _), known)| **known == text && *class == self.class);
        let name = match known {
            Some(((_, name), _)) => name.clone(),
            None => {
                let free = |n: &String| {
                    let place = (self.class.clone(), n.clone());
                    !self.patterns.contains_key(&place)
                        && !self.new.iter().any(|s| s.class == place.0 && s.name == *n)
                };
                let name = std::iter::once(base.to_string())
                    .chain((2..).map(|i| format!("{base}{i}")))
                    .find(free)
                    .expect("there is one");
                let made = make(Type::Str, line, ExprKind::Str(text.clone()));
                self.new.push(Static {
                    class: self.class.clone(),
                    name: name.clone(),
                    ty: lib("Pattern"),
                    init: Some(op("regex.new", vec![made], lib("Pattern"), line)),
                    is_final: true,
                });
                self.patterns.insert((self.class.clone(), name.clone()), text);
                name
            }
        };
        make(lib("Pattern"), line, ExprKind::Static { class: self.class.clone(), name })
    }

    /// A pattern in the middle of the code is made once, unless something keeps it.
    fn hoisted(&mut self, e: &mut Expr) {
        if let ExprKind::Op(name, args) = &mut e.kind
            && name.starts_with("regex.")
            && let Some(p) = args.first_mut()
            && matches!(&p.kind, ExprKind::Op(name, _) if name == "regex.new")
            && let Some(text) = self.pattern(p)
            && Pattern::read(&text).is_some()
        {
            *p = self.constant(&self.unnamed.clone(), text, p.line);
        }
        if let ExprKind::Op(name, args) = &e.kind
            && name == "regex.text"
            && let Some(text) = self.pattern(&args[0])
        {
            e.kind = ExprKind::Str(text);
        }
    }

    /// What the functions along a stream do with each place that a pattern finds.
    fn along(&self, e: &mut Expr) {
        let ExprKind::Op(name, args) = &mut e.kind else { return };
        if !name.starts_with("stream.") {
            return;
        }
        let Some((from, rest)) = args.split_first_mut() else { return };
        let mut looks = &*from;
        while let ExprKind::Op(of, args) = &looks.kind
            && matches!(of.as_str(), "stream.filter" | "stream.peek" | "stream.limit" | "stream.skip")
        {
            looks = &args[0];
        }
        let Some(p) = found_by(looks) else { return };
        let known = self.known(p);
        for f in rest {
            let ExprKind::Lambda { params, body, .. } = &mut f.kind else { continue };
            for p in params.iter_mut().filter(|p| is_lib(&p.ty, "Captures")) {
                if let Some(known) = &known {
                    settle(body, &p.name, known, BTreeSet::new());
                }
                if name == "stream.map" && found_by(from).is_some() && all_of_it(body, &p.name) {
                    p.ty = lib("Found");
                    if let ExprKind::Op(of, _) = &mut from.kind {
                        *of = "regex.stream_found".into();
                    }
                    from.ty = Type::Stream(Box::new(lib("Found")));
                }
            }
        }
    }

    /// Whether the pattern finds the same places in Rust, one after the other: one that sometimes
    /// matches nothing goes on in its own way.
    fn steady(&self, pattern: &Expr) -> bool {
        self.known(pattern).is_none_or(|p| !p.sometimes_empty())
    }

    /// What looks through a text once, without a name.
    fn at_once(&mut self, e: &mut Expr) {
        self.along(e);
        let line = e.line;
        let ExprKind::Op(name, args) = &mut e.kind else { return };
        if !name.starts_with("matcher.") {
            return;
        }
        if name == "matcher.groups" {
            if let Some(n) = new_matcher(&args[0]).and_then(|(p, _)| self.known(p)) {
                e.kind = ExprKind::Int(n.parts.len() as i64);
            }
            return;
        }
        if is_lib(&args[0].ty, "Captures") {
            // A function that is given what was found.
            if let Some(new) = part_of(&args[0].clone(), name, args, None, line) {
                *e = Expr { ty: e.ty.clone(), ..new };
            }
            return;
        }
        let Some((p, s)) = new_matcher(&args[0]).map(|(p, s)| (p.clone(), s.clone())) else { return };
        let removes = matches!(args.get(1).map(|a| &a.kind), Some(ExprKind::Str(s)) if s.is_empty());
        if matches!(name.as_str(), "matcher.replace_all" | "matcher.replace_with" | "matcher.all")
            && !removes
            && !self.steady(&p)
        {
            return;
        }
        *e = match name.as_str() {
            "matcher.matches" => op("regex.is_match", vec![looking(p, How::Whole), s], Type::Bool, line),
            "matcher.begins" => op("regex.is_match", vec![looking(p, How::Start), s], Type::Bool, line),
            "matcher.find" => op("regex.is_match", vec![p, s], Type::Bool, line),
            "matcher.replace_all" => {
                op("regex.replace_all", vec![p, s, replaced_by(args.remove(1))], Type::Str, line)
            }
            "matcher.replace_first" => {
                op("regex.replace_first", vec![p, s, replaced_by(args.remove(1))], Type::Str, line)
            }
            "matcher.replace_with" => {
                let Some(new) = literally(args.remove(1)) else { return };
                op("regex.replace_all", vec![p, s, new], Type::Str, line)
            }
            "matcher.all" => op("regex.stream", vec![p, s], Type::Stream(Box::new(lib("Captures"))), line),
            _ => return,
        };
    }

    fn list(&mut self, body: &mut Vec<Stmt>, names: &mut BTreeSet<String>) {
        let mut at = 0;
        while at < body.len() {
            self.local(body, at, names);
            at += 1;
        }
        for s in body {
            own_bodies(s, &mut |b| self.list(b, names));
            inner_bodies(s, &mut |b| self.list(b, names));
        }
    }

    /// A local that looks through a text, and all that is done with it.
    fn local(&mut self, body: &mut Vec<Stmt>, at: usize, names: &mut BTreeSet<String>) -> bool {
        let StmtKind::Let { name, init: Some(init), .. } = &body[at].kind else { return false };
        let Some((pattern, text)) = new_matcher(init) else { return false };
        let (name, pattern, text) = (name.clone(), pattern.clone(), text.clone());
        let line = init.line;
        // One that looks through another text from here on is another one.
        let again = body[at + 1..].iter().position(|s| {
            matches!(&s.kind, StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. })
                if is_local(target, &name) && new_matcher(value).is_some())
        });
        if let Some(i) = again {
            let i = at + 1 + i;
            let other = fresh(names, &name);
            let mut rest = body.split_off(i);
            let StmtKind::Expr(Expr { kind: ExprKind::Assign { value, .. }, .. }) = &rest[0].kind else {
                unreachable!("it is one")
            };
            let new =
                StmtKind::Let { name: other.clone(), ty: lib("Matcher"), init: Some((**value).clone()) };
            rest[0].kind = new;
            for s in &mut rest[1..] {
                rewrite_stmt(s, &mut |e| {
                    if is_local(e, &name) {
                        e.kind = ExprKind::Local(other.clone());
                    }
                });
            }
            body.append(&mut rest);
        }
        let end = again.map_or(body.len(), |i| at + 1 + i);
        if pure(&text) {
            asked_first(&mut body[at + 1..end], &name, &pattern, &text);
        }
        let region = &body[at + 1..end];
        let uses = Uses::of(region, &name, &self.given);
        if uses.other {
            return false;
        }
        let known = self.known(&pattern);
        if let Some(n) = known.as_ref().map(|p| p.parts.len()) {
            for s in &mut body[at + 1..end] {
                rewrite_stmt(s, &mut |e| {
                    if matches!(&e.kind, ExprKind::Op(op, args) if op == "matcher.groups" && is_local(&args[0], &name))
                    {
                        e.kind = ExprKind::Int(n as i64);
                    }
                });
            }
        }
        if uses.tests.is_empty() {
            return self.only_replaces(body, at, end, &name, &uses);
        }
        let walked = body[at + 1..end].iter().position(|s| walks(s, &name));
        if let Some(i) = walked {
            return uses.tests.len() == 1
                && self.each(body, (at, at + 1 + i, end), &name, known.as_ref(), names);
        }
        let how = uses.tests[0];
        if uses.replaces > 0
            || uses.tests.iter().any(|h| *h != how)
            || how == How::Anywhere && (uses.tests.len() > 1 || in_loop(&body[at + 1..end], &name))
        {
            return false;
        }
        let looks = looking(pattern, how);
        if uses.parts.is_empty() && !uses.passed {
            // Whether it is there is all that counts.
            let test = op("regex.is_match", vec![looks, text.clone()], Type::Bool, line);
            let still = pure(&text) && !changes(&body[at + 1..end], &text);
            let one = if still && uses.tests.len() == 1 { Some(test.clone()) } else { None };
            for s in &mut body[at + 1..end] {
                rewrite_stmt(s, &mut |e| {
                    if is_test(e, &name) {
                        *e = one
                            .clone()
                            .unwrap_or_else(|| make(Type::Bool, e.line, ExprKind::Local(name.clone())));
                    }
                });
            }
            if one.is_some() {
                body.remove(at);
            } else {
                body[at].kind = StmtKind::Let { name, ty: Type::Bool, init: Some(test) };
            }
            return true;
        }
        self.give(&mut body[at + 1..end], &name, self.pattern(&looks));
        let whole = !uses.passed && uses.parts.iter().all(|p| *p == Part::Number(0));
        let ty = lib(if whole { "Found" } else { "Captures" });
        let look = if whole { "regex.find" } else { "regex.captures" };
        let init = op(look, vec![looks, text], ty.clone(), line);
        body[at].kind = StmtKind::Let { name: name.clone(), ty: ty.clone(), init: Some(init) };
        let it = make(ty, line, ExprKind::Local(name.clone()));
        for s in &mut body[at + 1..end] {
            rewrite_stmt(s, &mut |e| {
                if is_test(e, &name) {
                    let null = Box::new(make(Type::Null, e.line, ExprKind::Null));
                    e.kind = ExprKind::Binary { op: BinOp::Ne, l: Box::new(it.clone()), r: null };
                } else if let ExprKind::Op(what, args) = &e.kind
                    && what.starts_with("matcher.")
                    && is_local(&args[0], &name)
                    && let Some(new) = part_of(&it, what, args, known.as_ref(), e.line)
                {
                    *e = Expr { ty: e.ty.clone(), ..new };
                }
            });
        }
        if let Some(known) = &known {
            settle(&mut body[at + 1..end], &name, known, BTreeSet::new());
        }
        true
    }

    /// `m = p.matcher(s); .. m.replaceAll(x)`
    fn only_replaces(&self, body: &mut Vec<Stmt>, at: usize, end: usize, name: &str, uses: &Uses) -> bool {
        let StmtKind::Let { init: Some(new), .. } = &body[at].kind else { return false };
        let new = new.clone();
        let (_, text) = new_matcher(&new).expect("it is one");
        if uses.replaces != 1
            || uses.passed
            || !uses.parts.is_empty()
            || !pure(text)
            || changes(&body[at + 1..end], text)
        {
            return false;
        }
        for s in &mut body[at + 1..end] {
            rewrite_stmt(s, &mut |e| {
                if is_local(e, name) {
                    *e = new.clone();
                }
            });
        }
        body.remove(at);
        true
    }

    /// `while (m.find()) { .. m.group() .. }`
    fn each(
        &mut self,
        body: &mut Vec<Stmt>,
        (at, i, end): (usize, usize, usize),
        name: &str,
        known: Option<&Pattern>,
        names: &mut BTreeSet<String>,
    ) -> bool {
        let StmtKind::Let { init: Some(new), .. } = &body[at].kind else { return false };
        let (pattern, text) = new_matcher(new).map(|(p, s)| (p.clone(), s.clone())).expect("it is one");
        let after = Uses::of(&body[i + 1..end], name, &self.given);
        let before = Uses::of(&body[at + 1..i], name, &self.given);
        let StmtKind::Loop { cond: Some(cond), update, body: inner, after: last, label } = &body[i].kind
        else {
            return false;
        };
        let uses = Uses::of(inner, name, &self.given);
        let test = [Stmt { line: cond.line, kind: StmtKind::Expr(cond.clone()) }];
        let in_test = Uses::of(&test, name, &self.given);
        if *last
            || !update.is_empty()
            || !after.parts.is_empty()
            || !before.parts.is_empty()
            || after.passed
            || before.passed
            || in_test.passed
            || after.replaces > 1
            || before.replaces > 0
            || !pure(&text)
            || !self.steady(&pattern)
            || changes(&body[at + 1..end], &text)
        {
            return false;
        }
        let whole = !uses.passed && uses.parts.iter().chain(&in_test.parts).all(|p| *p == Part::Number(0));
        let line = body[i].line;
        let ty = lib(if whole { "Found" } else { "Captures" });
        let mut inner = inner.clone();
        let label = label.clone();
        // What else has to hold for the loop to go on.
        let mut all = Vec::new();
        tests(cond, &mut all);
        let rest = all.into_iter().filter(|c| !is_test(c, name)).cloned().reduce(|l, r| {
            make(Type::Bool, line, ExprKind::Logic { and: true, l: Box::new(l), r: Box::new(r) })
        });
        if let Some(rest) = rest {
            let ends = Stmt { line, kind: StmtKind::Break(None) };
            let not = make(Type::Bool, line, ExprKind::Unary { op: UnOp::Not, e: Box::new(rest) });
            inner.insert(0, Stmt { line, kind: StmtKind::If { c: not, t: vec![ends], e: Vec::new() } });
        }
        // What was replaced goes to a text that grows, with what is between the places.
        let last = (uses.replaces > 0).then(|| fresh(names, "end"));
        let done = last.as_ref().is_none_or(|last| appends(&mut inner, name, &text, last));
        if !done || uses.replaces > 1 || last.is_none() && after.replaces > 0 {
            return false;
        }
        self.give(&mut inner, name, self.pattern(&pattern));
        let it = make(ty.clone(), line, ExprKind::Local(name.to_string()));
        rewrite_stmts(&mut inner, &mut |e| {
            if let ExprKind::Op(what, args) = &e.kind
                && what.starts_with("matcher.")
                && is_local(&args[0], name)
                && let Some(new) = part_of(&it, what, args, known, e.line)
            {
                *e = Expr { ty: e.ty.clone(), ..new };
            }
        });
        if let Some(known) = known {
            settle(&mut inner, name, known, BTreeSet::new());
        }
        let look = if whole { "regex.each_found" } else { "regex.each" };
        let over = op(look, vec![pattern, text.clone()], Type::Array(Box::new(ty.clone())), line);
        body[i].kind = StmtKind::Each { label, name: name.to_string(), ty, over, body: inner };
        if let Some(last) = last {
            let end_of = make(Type::I32, line, ExprKind::Local(last.clone()));
            for s in &mut body[i + 1..end] {
                rewrite_stmt(s, &mut |e| {
                    let ExprKind::Op(what, args) = &e.kind else { return };
                    if what == "matcher.append_rest" && is_local(&args[0], name) {
                        let from = vec![text.clone(), end_of.clone()];
                        let rest = op("str.sub_from", from, Type::Str, line);
                        *e = Expr {
                            ty: e.ty.clone(),
                            ..op("sb.push", vec![args[1].clone(), rest], Type::Builder, line)
                        };
                    }
                });
            }
            let zero = make(Type::I32, line, ExprKind::Int(0));
            body[at].kind = StmtKind::Let { name: last, ty: Type::I32, init: Some(zero) };
        } else {
            body.remove(at);
        }
        true
    }
}

/// `m.appendReplacement(sb, x);` puts the text since the last place there, and `x`.
fn appends(body: &mut Vec<Stmt>, name: &str, text: &Expr, last: &str) -> bool {
    let is_it = |s: &Stmt| {
        matches!(&s.kind, StmtKind::Expr(Expr { kind: ExprKind::Op(op, args), .. })
            if op == "matcher.append" && is_local(&args[0], name))
    };
    let Some(i) = body.iter().position(is_it) else { return false };
    let StmtKind::Expr(Expr { kind: ExprKind::Op(_, args), line, .. }) = body[i].kind.clone() else {
        return false;
    };
    let new = match &args[2].kind {
        ExprKind::Op(op, from) if op == "regex.as_it_is" => from[0].clone(),
        ExprKind::Str(s) if !s.contains(['$', '\\']) => args[2].clone(),
        _ => return false,
    };
    let it = make(lib("Matcher"), line, ExprKind::Local(name.to_string()));
    let end = make(Type::I32, line, ExprKind::Local(last.to_string()));
    let start = op("matcher.start", vec![it.clone()], Type::I32, line);
    let between = op("str.sub", vec![text.clone(), end.clone(), start], Type::Str, line);
    let push = |what: Expr| Stmt {
        line,
        kind: StmtKind::Expr(op("sb.push", vec![args[1].clone(), what], Type::Builder, line)),
    };
    let to = op("matcher.end", vec![it], Type::I32, line);
    let moves = make(Type::I32, line, ExprKind::Assign { target: Box::new(end), value: Box::new(to) });
    body.splice(i..=i, [push(between), push(new), Stmt { line, kind: StmtKind::Expr(moves) }]);
    true
}

/// Whether something in the statements changes what the text is.
fn changes(body: &[Stmt], text: &Expr) -> bool {
    let mut names = HashSet::new();
    let mut other = false;
    walk_expr(
        text,
        &mut |e| match &e.kind {
            ExprKind::Local(n) => _ = names.insert(n.clone()),
            ExprKind::Field { .. } | ExprKind::Static { .. } => other = true,
            _ => {}
        },
        &mut |_| {},
    );
    if other {
        walk(
            body,
            &mut |e| other &= !matches!(e.kind, ExprKind::Call { .. } | ExprKind::Assign { .. }),
            &mut |_| {},
        );
        other = !other;
    }
    other || names.iter().any(|n| assigns(body, n))
}

fn is_test(e: &Expr, name: &str) -> bool {
    matches!(&e.kind, ExprKind::Op(op, args)
        if matches!(op.as_str(), "matcher.matches" | "matcher.begins" | "matcher.find") && is_local(&args[0], name))
}

/// `if (!m.find()) { return; } do { .. } while (m.find());` asks whether there is any, and then goes
/// through all of them.
fn asked_first(body: &mut [Stmt], name: &str, pattern: &Expr, text: &Expr) {
    let uses = |s: &Stmt| crate::simplify::uses(std::slice::from_ref(s), name);
    let Some(at) = body.iter().position(uses) else { return };
    let (first, others) = body[at..].split_first_mut().expect("it is there");
    let StmtKind::If { c, t, e } = &mut first.kind else { return };
    let ExprKind::Unary { op: UnOp::Not, e: test } = &mut c.kind else { return };
    let look = |e: &Expr| is_test(e, name) && matches!(&e.kind, ExprKind::Op(op, _) if op == "matcher.find");
    if !look(test) || !e.is_empty() || !crate::simplify::leaves(t) || crate::simplify::uses(t, name) {
        return;
    }
    let Some(at) = others.iter().position(uses) else { return };
    let changed = changes(&others[..at], text);
    if let StmtKind::Loop { cond: Some(cond), after, .. } = &mut others[at].kind
        && *after
        && look(cond)
        && !changed
    {
        *after = false;
        let line = test.line;
        let there = vec![looking(pattern.clone(), How::Anywhere), text.clone()];
        **test = op("regex.is_match", there, Type::Bool, line);
    }
}

/// Whether the statement is a loop that goes from place to place: `while (m.find() && ..)`.
fn walks(s: &Stmt, name: &str) -> bool {
    let StmtKind::Loop { cond: Some(cond), after: false, .. } = &s.kind else { return false };
    let mut all = Vec::new();
    tests(cond, &mut all);
    all.iter().any(|c| matches!(&c.kind, ExprKind::Op(op, _) if op == "matcher.find") && is_test(c, name))
}

/// The tests that all have to hold.
fn tests<'e>(c: &'e Expr, out: &mut Vec<&'e Expr>) {
    match &c.kind {
        ExprKind::Logic { and: true, l, r } => {
            tests(l, out);
            tests(r, out);
        }
        _ => out.push(c),
    }
}

/// The pattern that a stream of what it finds is made with.
fn found_by(e: &Expr) -> Option<&Expr> {
    match &e.kind {
        ExprKind::Op(name, args) if name == "regex.stream" => args.first(),
        _ => None,
    }
}

/// Whether the statements ask for nothing but the whole of what was found.
fn all_of_it(body: &mut [Stmt], name: &str) -> bool {
    let whole = |e: &Expr| {
        matches!(&e.kind, ExprKind::Op(op, args) if matches!(op.as_str(), "match.text" | "match.start" | "match.end")
            && is_local(&args[0], name) && matches!(args[1].kind, ExprKind::Int(0)))
    };
    let (mut named, mut asked) = (0, 0);
    walk(
        body,
        &mut |e| {
            named += usize::from(is_local(e, name));
            asked += usize::from(whole(e));
        },
        &mut |_| {},
    );
    if named != asked {
        return false;
    }
    for s in body {
        rewrite_stmt(s, &mut |e| {
            if whole(e)
                && let ExprKind::Op(op, args) = &mut e.kind
            {
                *op = format!("found.{}", &op[6..]);
                args.pop();
                args[0].ty = lib("Found");
            }
        });
    }
    true
}

/// Whether a loop within the statements looks for the next place.
fn in_loop(body: &[Stmt], name: &str) -> bool {
    let found = std::cell::Cell::new(false);
    let see = |body: &[Stmt]| found.set(found.get() || !Uses::of(body, name, &Given::new()).tests.is_empty());
    walk(
        body,
        &mut |e| {
            if let ExprKind::Lambda { body, .. } = &e.kind {
                see(body);
            }
        },
        &mut |s| {
            if matches!(s.kind, StmtKind::Loop { .. } | StmtKind::Each { .. }) {
                see(std::slice::from_ref(s));
            }
        },
    );
    found.get()
}

fn looking(pattern: Expr, how: How) -> Expr {
    if how == How::Anywhere {
        return pattern;
    }
    let line = pattern.line;
    op(how.op(), vec![pattern], lib("Pattern"), line)
}

/// The part of the match `name` that the operation asks for.
fn part_asked(e: &Expr, what: &str, name: &str) -> Option<Part> {
    match &e.kind {
        ExprKind::Op(op, args) if op == what && is_local(&args[0], name) => part(args),
        _ => None,
    }
}

/// Asks for a part as one that is there where the ones that are missing leave no other way for the
/// pattern to match: the last of `(\d+)|(\w+)|(.)`, after a test for each of the others.
fn settle(body: &mut [Stmt], name: &str, known: &Pattern, mut missing: BTreeSet<usize>) {
    let number = |e: &Expr| number_of(&part_asked(e, "match.maybe", name)?, known);
    let there = |e: &mut Expr, missing: &BTreeSet<usize>| {
        if let Some(n) = number(e)
            && known.sure(missing).contains(&n)
            && let ExprKind::Op(op, _) = &mut e.kind
        {
            *op = "match.text".into();
        }
    };
    // The part that a test asks for, and whether it is there where the test holds.
    let asked = |c: &Expr| match &c.kind {
        ExprKind::Binary { op: op @ (BinOp::Eq | BinOp::Ne), l, r } if matches!(r.kind, ExprKind::Null) => {
            Some((number(l)?, *op == BinOp::Ne))
        }
        _ => None,
    };
    for s in body {
        rewrite_stmt(s, &mut |e| {
            there(e, &missing);
            if let ExprKind::Cond { c, t, e } = &mut e.kind
                && let Some((n, is)) = asked(c)
            {
                let mut missing = missing.clone();
                missing.insert(n);
                rewrite(if is { e } else { t }, &mut |e| there(e, &missing));
            }
        });
        let StmtKind::If { c, t, e } = &mut s.kind else {
            own_bodies(s, &mut |b| settle(b, name, known, missing.clone()));
            continue;
        };
        let (mut within, mut other) = (missing.clone(), missing.clone());
        if let Some((n, is)) = asked(c) {
            if is { &mut other } else { &mut within }.insert(n);
        }
        settle(t, name, known, within);
        settle(e, name, known, other.clone());
        if e.is_empty() && crate::entries::diverges(t) {
            missing = other;
        }
    }
}

/// The number of the part, if the pattern has it.
fn number_of(which: &Part, known: &Pattern) -> Option<usize> {
    match which {
        Part::Number(n) => usize::try_from(*n).ok().filter(|n| *n <= known.parts.len()),
        Part::Name(n) => known.parts.iter().position(|p| p.as_ref() == Some(n)).map(|i| i + 1),
    }
}

/// A part of what was found.
fn part_of(it: &Expr, what: &str, args: &[Expr], known: Option<&Pattern>, line: u32) -> Option<Expr> {
    let which = part(args);
    if is_lib(&it.ty, "Found") {
        let (name, ty) = match what {
            "matcher.group" => ("found.text", Type::Str),
            "matcher.start" => ("found.start", Type::I32),
            "matcher.end" => ("found.end", Type::I32),
            _ => return None,
        };
        return Some(op(name, vec![it.clone()], ty, line));
    }
    let always = match (&which, known) {
        (Some(Part::Number(0)), _) => true,
        (Some(which), Some(all)) => all.sure(&BTreeSet::new()).contains(&number_of(which, all)?),
        _ => false,
    };
    let which = args.get(1).cloned().unwrap_or_else(|| make(Type::I32, line, ExprKind::Int(0)));
    let (name, ty) = match what {
        "matcher.group" | "matcher.named" if always => ("match.text", Type::Str),
        "matcher.group" | "matcher.named" => ("match.maybe", Type::Str),
        "matcher.start" if always => ("match.start", Type::I32),
        "matcher.end" if always => ("match.end", Type::I32),
        _ => return None,
    };
    Some(op(name, vec![it.clone(), which], ty, line))
}

/// What a pattern is called that has no name, by the method that it is in: `isEmail` has `EMAIL`.
fn unnamed(method: &str) -> String {
    let rest = ["is", "has", "get", "parse"].into_iter().find_map(|start| {
        method.strip_prefix(start).filter(|rest| rest.starts_with(|c: char| c.is_ascii_uppercase()))
    });
    match rest.unwrap_or(method) {
        "main" | "run" | "" => "pattern".to_string(),
        name if name.starts_with(|c: char| c.is_ascii_alphabetic()) => name.to_string(),
        _ => "pattern".to_string(),
    }
}

fn fresh(names: &mut BTreeSet<String>, base: &str) -> String {
    let base = base.split('#').next().unwrap_or(base);
    let name = (2..).map(|i| format!("{base}#{i}")).find(|n| !names.contains(n)).expect("there is one");
    names.insert(name.clone());
    name
}

fn without_let(body: &mut Vec<Stmt>, name: &str) {
    body.retain(|s| !matches!(&s.kind, StmtKind::Let { name: n, .. } if n == name));
    for s in body {
        own_bodies(s, &mut |b| without_let(b, name));
        inner_bodies(s, &mut |b| without_let(b, name));
    }
}

/// Writes into the patterns themselves where they have to match. One that is also looked for in
/// other ways gets a second constant.
fn ends(p: &mut Closed, kinds: &HashMap<Place, (MethodKey, usize)>) {
    let mut hows: HashMap<Place, BTreeSet<How>> = HashMap::new();
    let place = |e: &Expr| match &e.kind {
        ExprKind::Static { class, name } | ExprKind::Field { class, name, .. } => {
            Some((class.clone(), name.clone()))
        }
        _ => None,
    };
    // A look at the pattern itself counts for one anywhere, once the marked ones are taken out.
    let mut all: HashMap<Place, usize> = HashMap::new();
    let mut marked: HashMap<Place, usize> = HashMap::new();
    let mut see = |e: &Expr| {
        if let ExprKind::Op(name, args) = &e.kind
            && let Some(how) = How::of(name)
            && let Some(at) = place(&args[0])
        {
            hows.entry(at.clone()).or_default().insert(how);
            *marked.entry(at).or_default() += 1;
        }
        if is_lib(&e.ty, "Pattern")
            && let Some(at) = place(e)
        {
            *all.entry(at).or_default() += 1;
        }
        // To give it its value is no look, if that is made for it.
        if let ExprKind::Assign { target, value } = &e.kind
            && let Some(at) = place(target)
            && (makes_pattern(value) || kinds.contains_key(&at))
        {
            *marked.entry(at).or_default() += 1;
        }
    };
    for m in p.methods.values() {
        walk(m.body.as_deref().unwrap_or_default(), &mut see, &mut |_| {});
    }
    p.statics.iter().filter_map(|s| s.init.as_ref()).for_each(|e| walk_expr(e, &mut see, &mut |_| {}));
    let elsewhere: HashSet<Place> = p
        .statics
        .iter()
        .filter(|s| s.init.as_ref().is_some_and(|e| !makes_pattern(e) && !matches!(e.kind, ExprKind::Null)))
        .map(|s| (s.class.clone(), s.name.clone()))
        .collect();
    let once: HashMap<Place, How> = hows
        .iter()
        .filter(|(at, hows)| hows.len() == 1 && all.get(*at) == marked.get(*at) && !elsewhere.contains(*at))
        .map(|(at, hows)| (at.clone(), *hows.first().expect("there is one")))
        .collect();
    for (at, how) in &once {
        let Some(((class, ctor), i)) = kinds.get(at) else { continue };
        let constants = &mut p.classes.get_mut(class).expect("its class").constants;
        constants.iter_mut().filter(|k| k.ctor == *ctor).for_each(|k| anchor(&mut k.args[*i], *how));
    }
    let mut all: Vec<Static> = Vec::new();
    for mut s in std::mem::take(&mut p.statics) {
        let mut more = Vec::new();
        wanted(&mut s, &hows, &once, &mut more);
        all.push(s);
        all.append(&mut more);
    }
    p.statics = all;
    let statics: HashSet<Place> = p.statics.iter().map(|s| (s.class.clone(), s.name.clone())).collect();
    let mut fix = |e: &mut Expr| {
        if let ExprKind::Assign { target, value } = &mut e.kind
            && let Some(how) = place(target).and_then(|at| once.get(&at))
            && makes_pattern(value)
        {
            anchor(value, *how);
        }
        let ExprKind::Op(name, args) = &mut e.kind else { return };
        let Some(how) = How::of(name) else { return };
        let Some(at) = place(&args[0]) else { return };
        if once.contains_key(&at) {
            *e = args.remove(0);
            return;
        }
        let other = (at.0, second(&at.1, how));
        if statics.contains(&other) {
            e.kind = ExprKind::Static { class: other.0, name: other.1 };
        }
    };
    for m in p.methods.values_mut() {
        rewrite_stmts(m.body.get_or_insert_default(), &mut fix);
    }
    p.statics.iter_mut().filter_map(|s| s.init.as_mut()).for_each(|e| rewrite(e, &mut fix));
}

fn makes_pattern(e: &Expr) -> bool {
    matches!(&e.kind, ExprKind::Op(name, _) if name == "regex.new" || name == "regex.compile")
}

/// Has the new pattern say itself where it matches.
fn anchor(e: &mut Expr, how: How) {
    let ExprKind::Op(_, args) = &mut e.kind else { return };
    let text = &mut args[0];
    if let ExprKind::Str(text) = &mut text.kind {
        *text = ended(text, how);
        return;
    }
    let part = |s: &str| make(Type::Str, text.line, ExprKind::Str(s.into()));
    let end = if how == How::Whole { ")$" } else { ")" };
    let kind = ExprKind::Concat(vec![part("^(?:"), text.clone(), part(end)]);
    *text = make(Type::Str, text.line, kind);
}

/// Writes into the constant where its pattern has to match, or makes others that say it.
fn wanted(
    s: &mut Static,
    hows: &HashMap<Place, BTreeSet<How>>,
    once: &HashMap<Place, How>,
    more: &mut Vec<Static>,
) {
    let at = (s.class.clone(), s.name.clone());
    let Some(hows) = hows.get(&at) else { return };
    let Some(init) = s.init.as_mut().filter(|e| makes_pattern(e)) else { return };
    if let Some(how) = once.get(&at) {
        anchor(init, *how);
        return;
    }
    let ExprKind::Op(_, args) = &init.kind else { return };
    let [Expr { kind: ExprKind::Str(text), .. }] = &args[..] else { return };
    for how in hows {
        let made = make(Type::Str, 0, ExprKind::Str(ended(text, *how)));
        more.push(Static {
            class: s.class.clone(),
            name: second(&s.name, *how),
            ty: lib("Pattern"),
            init: Some(op("regex.new", vec![made], lib("Pattern"), 0)),
            is_final: true,
        });
    }
}

fn second(name: &str, how: How) -> String {
    format!("{name}{}", if how == How::Whole { "_WHOLE" } else { "_START" })
}

/// The option for a text that has no pattern in it.
const LITERAL: i64 = 16;

/// The pattern with what its flags say written in front of it.
fn flagged(text: &str, flags: i64) -> Option<String> {
    if flags & !(2 | 4 | 8 | 32 | 64 | LITERAL) != 0 {
        return None;
    }
    let mut text = text.to_string();
    if flags & LITERAL != 0 {
        text = text
            .chars()
            .flat_map(|c| (!c.is_alphanumeric()).then_some('\\').into_iter().chain([c]))
            .collect();
    }
    let marks: String = [(2, 'i'), (8, 'm'), (32, 's'), (4, 'x')]
        .into_iter()
        .filter(|(n, _)| flags & n != 0)
        .map(|m| m.1)
        .collect();
    Some(if marks.is_empty() { text } else { format!("(?{marks}){text}") })
}

/// The pattern for a text that it has to match from its start, or as a whole.
fn ended(text: &str, how: How) -> String {
    let (marks, rest) = match text.strip_prefix("(?").and_then(|t| t.split_once(')')) {
        Some((marks, rest)) if marks.chars().all(|c| c.is_ascii_alphabetic()) => {
            (format!("(?{marks})"), rest)
        }
        _ => (String::new(), text),
    };
    let several = marks.contains('m');
    let (start, end) = if several { ("\\A", "\\z") } else { ("^", "$") };
    let end = if how == How::Whole { end } else { "" };
    if Pattern::read(rest).is_none_or(|p| p.has_ways()) {
        return format!("{marks}{start}(?:{rest}){end}");
    }
    let start = if rest.starts_with('^') { "" } else { start };
    let end = if rest.ends_with('$') && !rest.ends_with("\\$") { "" } else { end };
    format!("{marks}{start}{rest}{end}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_where_a_pattern_has_to_match() {
        assert_eq!(ended("a+", How::Whole), "^a+$");
        assert_eq!(ended("a|b", How::Whole), "^(?:a|b)$");
        assert_eq!(ended("(?i)a|b", How::Start), "(?i)^(?:a|b)");
        assert_eq!(ended("^x$", How::Whole), "^x$");
        assert_eq!(ended("(a|b)", How::Whole), "^(a|b)$");
    }
}
