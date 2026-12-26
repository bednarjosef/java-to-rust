//! Tuples that a loop or a function value takes apart: `for (name, n) in &scores`, `|(i, x)| ..`.

use super::expr::*;
use super::ops::Items;
use super::*;
use std::collections::BTreeMap;

/// How a value comes that a loop or a function value is given.
#[derive(Debug, Clone)]
pub struct Part {
    pub ty: Ty,
    pub mode: Mode,
    /// For a tuple that is made on the way: how each of its parts comes.
    pub parts: Vec<Part>,
}

/// What the code that is given a tuple does with it.
#[derive(Debug, Default, Clone)]
pub struct Taken {
    uses: usize,
    /// The local that the program puts it in.
    local: Option<String>,
    /// What the program calls it.
    hint: Option<String>,
    parts: BTreeMap<usize, Taken>,
}

impl Taken {
    fn at(&mut self, path: &[usize]) -> &mut Taken {
        path.iter().fold(self, |w, i| w.parts.entry(*i).or_default())
    }

    /// Whether it is only ever read part by part.
    fn apart(&self) -> bool {
        self.uses > 0 && self.parts.values().map(|p| p.uses).sum::<usize>() == self.uses
    }
}

/// The way from the local `name` to a part of it, or of one of its parts.
fn path(e: &Expr, name: &str) -> Option<Vec<usize>> {
    match &e.kind {
        ExprKind::Local(n) => (n == name).then(Vec::new),
        ExprKind::Op(op, args) if op == "tuple.get" => {
            let mut out = path(&args[0], name)?;
            let ExprKind::Int(i) = args[1].kind else { return None };
            out.push(usize::try_from(i).ok()?);
            Some(out)
        }
        _ => None,
    }
}

/// What `body` does with the tuple `name`, if it only reads its parts.
pub fn wanted(body: &[Stmt], name: &str) -> Option<Taken> {
    let mut all = Taken::default();
    let mut changed = false;
    walk(
        body,
        &mut |e| {
            if let Some(p) = path(e, name) {
                let w = all.at(&p);
                w.uses += 1;
                if let ExprKind::Op(_, args) = &e.kind
                    && let Some(Expr { kind: ExprKind::Str(hint), .. }) = args.get(2)
                {
                    w.hint.get_or_insert(hint.clone());
                }
            }
            if let ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } = &e.kind {
                changed |= path(target, name).is_some();
            }
        },
        &mut |_| {},
    );
    (all.apart() && !changed).then_some(all)
}

impl Gen<'_> {
    /// The parts of a tuple that comes as `part`.
    fn tuple_parts(&self, part: &Part) -> Vec<Part> {
        if !part.parts.is_empty() {
            return part.parts.clone();
        }
        let args = self.f.node(part.ty).args.clone();
        args.into_iter().map(|ty| Part { ty, mode: Mode::Own, parts: Vec::new() }).collect()
    }

    /// The pattern that takes `part` apart as `want` says, with `loans` loans around it. The locals
    /// that it names go into `out`, by the way to them.
    fn unpack(
        &mut self,
        part: &Part,
        want: Option<&Taken>,
        loans: usize,
        way: &[usize],
        out: &mut Vec<(Vec<usize>, Local)>,
    ) -> String {
        let Some(want) = want.filter(|w| w.uses > 0) else { return "_".into() };
        if *self.f.shape(part.ty) == Shape::Entry && want.apart() && !self.f.null(part.ty) {
            let parts = self.tuple_parts(part);
            let through = loans + usize::from(part.mode != Mode::Own);
            let copies =
                parts.iter().all(|p| p.mode == Mode::Ref || self.is_copy(p.ty) || self.all_copies(p));
            let (mark, inner) = if copies { ("&".repeat(through), 0) } else { (String::new(), through) };
            let names: Vec<String> = parts
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    let way = [way, &[i]].concat();
                    self.unpack(p, want.parts.get(&i), inner, &way, out)
                })
                .collect();
            let comma = if names.len() == 1 { "," } else { "" };
            return format!("{mark}({}{comma})", names.join(", "));
        }
        let base = want.hint.as_deref().map_or("it".to_string(), snake);
        let core = want.local.clone();
        let copy = self.is_copy(part.ty);
        let null = self.f.null(part.ty);
        let through = loans + usize::from(part.mode != Mode::Own);
        let mode = if copy {
            Mode::Own
        } else if part.mode == Mode::Mut {
            Mode::Mut
        } else if through > 0 {
            Mode::Ref
        } else {
            Mode::Own
        };
        let mut local = Local { null, declared: true, ..Local::new("", mode, part.ty) };
        let name = match &core {
            Some(core) => self.declare(core, local.clone()),
            None => self.free_name(&base),
        };
        self.names_used.insert(name.clone());
        // What can be copied is taken out of its loan by the pattern, unless one of the loans is
        // that of the whole tuple.
        let marked = copy && part.mode == Mode::Ref && loans == 0;
        local.rust = if copy && through > 0 && !marked {
            format!("{}{name}", "*".repeat(through))
        } else {
            name.clone()
        };
        let word = match &core {
            Some(c) if local.rust == name && mode == Mode::Own => self.mut_word(c),
            _ => "",
        };
        out.push((way.to_vec(), local));
        if marked && word.is_empty() { format!("&{name}") } else { format!("{word}{name}") }
    }

    fn all_copies(&self, p: &Part) -> bool {
        !p.parts.is_empty()
            && p.parts.iter().all(|q| q.mode == Mode::Ref || self.is_copy(q.ty) || self.all_copies(q))
    }

    /// The pattern for a tuple `core` that the function value `body` is given, whose local then
    /// stands for its parts.
    pub fn tuple_apart(&mut self, core: &str, part: &Part, want: &Taken, lent: bool) -> String {
        let mut found = Vec::new();
        let pattern = self.unpack(part, Some(want), usize::from(lent), &[], &mut found);
        for (_, l) in &found {
            self.names_used.remove(l.rust.trim_start_matches('*'));
        }
        self.locals.insert(core.to_string(), tree(found, part.ty));
        pattern
    }

    /// The part `i` of the local that `e` is, if a pattern took it apart.
    pub fn part_local(&self, e: &Expr, i: usize) -> Option<Local> {
        let of = match &e.kind {
            ExprKind::Local(n) => self.locals.get(n)?.clone(),
            ExprKind::Op(op, args) if op == "tuple.get" => {
                let ExprKind::Int(j) = args[1].kind else { return None };
                self.part_local(&args[0], usize::try_from(j).ok()?)?
            }
            _ => return None,
        };
        of.parts.iter().find(|(j, _)| *j == i).map(|(_, l)| l.clone())
    }

    /// `let (top, left) = corner(..);` for `let c = corner(..); let top = c.0; let left = c.1;`, and
    /// how many statements of `rest` that took in.
    pub fn let_tuple(&mut self, name: &str, init: &Expr, ty: Ty, rest: &[Stmt]) -> Option<(String, usize)> {
        if *self.f.shape(ty) != Shape::Entry
            || self.f.null(ty)
            || self.assigned(name)
            || !matches!(init.kind, ExprKind::Call { .. } | ExprKind::Op(..))
        {
            return None;
        }
        let mut want = wanted(rest, name)?;
        let lets = self.name_parts(&mut want, name, rest);
        // Each part that is used has a name.
        if lets == 0 || want.parts.values().any(|w| w.uses > 0 && w.local.is_none()) {
            return None;
        }
        let v = self.val(init, false);
        if v.mode != Mode::Own || v.null {
            return None;
        }
        let part = Part { ty: v.ty, mode: Mode::Own, parts: Vec::new() };
        let mut found = Vec::new();
        let pattern = self.unpack(&part, Some(&want), 0, &[], &mut found);
        self.keep_parts(&want, &found);
        if want.parts.values().any(|w| w.uses > 1) {
            self.locals.insert(name.to_string(), tree(found, ty));
        }
        Some((format!("let {pattern} = {};", v.code), lets))
    }

    /// `let (r, c) = cell;` for `let r = cell.0; let c = cell.1;`.
    pub fn let_parts(&mut self, name: &str, init: &Expr, rest: &[Stmt]) -> Option<(String, usize)> {
        let ExprKind::Op(op, args) = &init.kind else { return None };
        let ExprKind::Local(of) = &args.first()?.kind else { return None };
        if op != "tuple.get" || path(init, of)?.len() != 1 || !self.locals.get(of)?.parts.is_empty() {
            return None;
        }
        let ty = self.f.of(&args[0]);
        if !self.is_copy(ty) || self.f.null(ty) {
            return None;
        }
        let mut want = Taken::default();
        let mut lets = 0;
        let first = std::iter::once((name, init));
        let others = rest.iter().map_while(|s| match &s.kind {
            StmtKind::Let { name, init: Some(e), .. } => Some((&**name, e)),
            _ => None,
        });
        for (local, e) in first.chain(others) {
            let Some(way) = path(e, of).filter(|way| way.len() == 1) else { break };
            let w = want.at(&way);
            if w.local.is_some() {
                break;
            }
            w.uses = 1;
            w.local = Some(local.to_string());
            lets += 1;
        }
        want.uses = lets;
        if lets < 2 {
            return None;
        }
        let v = self.val(&args[0], false);
        let part = Part { ty: v.ty, mode: Mode::Own, parts: Vec::new() };
        let mut found = Vec::new();
        let pattern = self.unpack(&part, Some(&want), 0, &[], &mut found);
        self.keep_parts(&want, &found);
        Some((format!("let {pattern} = {};", v.code), lets - 1))
    }

    /// Notes the locals at the start of `body` that are parts of the tuple `name`, and says how many
    /// there are.
    fn name_parts(&self, want: &mut Taken, name: &str, body: &[Stmt]) -> usize {
        let mut lets = 0;
        for s in body {
            let StmtKind::Let { name: local, init: Some(e), .. } = &s.kind else { break };
            let Some(way) = path(e, name) else { break };
            let w = want.at(&way);
            if w.local.is_some() || way.is_empty() {
                break;
            }
            w.local = Some(local.clone());
            lets += 1;
        }
        lets
    }

    /// The locals that a pattern named, as what they are from here on.
    fn keep_parts(&mut self, want: &Taken, found: &[(Vec<usize>, Local)]) {
        for (way, l) in found {
            self.names_used.remove(l.rust.trim_start_matches('*'));
            let w = way.iter().fold(want, |w, i| &w.parts[i]);
            if let Some(local) = &w.local {
                self.locals.insert(local.clone(), l.clone());
            }
        }
    }

    /// `for i, x in enumerate(xs)`, and the other loops over tuples of which the body reads parts.
    pub fn each_tuple(
        &mut self,
        label: Option<&str>,
        name: &str,
        over: &Expr,
        body: &[Stmt],
    ) -> Option<String> {
        let ty = *self.f.locals.get(&(self.method.clone(), name.to_string()))?;
        if *self.f.shape(ty) != Shape::Entry || self.f.null(ty) {
            return None;
        }
        let mut want = wanted(body, name)?;
        // `i = pair[0]` at the start names the parts.
        let lets = self.name_parts(&mut want, name, body);
        let rest = &body[lets..];
        let write = |g: &Self, w: &Taken| {
            w.local.as_ref().is_some_and(|n| g.d.exclusive_locals.contains(&(g.method.clone(), n.clone())))
        };
        let (items, start) = self.tuple_items(over, Some(&want), &write);
        let by_copy = self.d.has(&Repair::ByIndex(over.id));
        let part = if by_copy {
            Part { ty: items.elem, mode: Mode::Own, parts: Vec::new() }
        } else {
            Part { ty: items.elem, mode: items.mode, parts: items.parts.clone() }
        };
        let mut found = Vec::new();
        let sizes = start.is_some() && self.is_size_type(self.f.arg(part.ty, 0));
        let mut pattern = self.unpack(&part, Some(&want), 0, &[], &mut found);
        let mut code = items.code;
        if let Some(start) = start {
            let used = want.parts.get(&0).is_some_and(|w| w.uses > 0);
            if used && sizes && start == "0" {
                code = format!("{}.enumerate()", iterator(&code));
            } else if used && sizes {
                code = format!("({start}..).zip({code})");
            } else if want.parts.get(&0).is_none_or(|w| w.uses == 0) {
                pattern =
                    pattern.trim_start_matches("(_, ").strip_suffix(')').unwrap_or(&pattern).to_string();
            } else {
                let start =
                    if start.chars().all(|c| c.is_ascii_digit()) { format!("{start}_i64") } else { start };
                code = format!("({start}..).zip({code})");
            }
        }
        let mut again = String::new();
        let mut marks = String::new();
        for (way, l) in &found {
            let w = way.iter().fold(&want, |w, i| &w.parts[i]);
            let Some(local) = &w.local else { continue };
            let rust = l.rust.trim_start_matches('*').to_string();
            let own = self.assigned(local) || self.d.has(&Repair::Own(self.method.clone(), local.clone()));
            let mut l = l.clone();
            if l.size {
                l.natural = true;
            }
            if l.rust.starts_with('*') && self.assigned(local) {
                again.push_str(&format!("let mut {rust} = {};\n", l.rust));
                l.rust = rust;
            } else if own && l.mode == Mode::Ref {
                let how = if self.is_text(l.ty) { "to_string" } else { "clone" };
                again.push_str(&format!("let {}{rust} = {rust}.{how}();\n", self.mut_word(local)));
                l.mode = Mode::Own;
            } else if l.mode == Mode::Ref {
                marks.push_str(&self.local_mark(local, l.ty));
            }
            self.locals.insert(local.clone(), l);
        }
        if want.parts.values().any(|w| !w.apart() && w.uses > usize::from(w.local.is_some()))
            || !want.parts.values().all(|w| w.parts.is_empty())
        {
            self.locals.insert(name.to_string(), tree(found.clone(), ty));
        }
        let (tag, inner) = self.looped(label, &[over], rest, &[]);
        for (_, l) in &found {
            self.names_used.remove(l.rust.trim_start_matches('*'));
        }
        if by_copy {
            let whole = Items { code: iterator(&code), ..items };
            let elem = whole.elem;
            let all = self.owned_items(whole, elem);
            // It can be a list that is made for the loop already.
            let made = all.ends_with(".collect::<Vec<_>>()");
            code = if made { all } else { format!("{all}.collect::<Vec<_>>()") };
        } else {
            marks = format!("{}{marks}", self.mark(Repair::ByIndex(over.id)));
        }
        Some(format!("{tag}for {pattern} in {marks}{code} {{\n{again}{inner}}}"))
    }

    /// The tuples of `e` for a loop, and what they are counted from if they are.
    fn tuple_items(
        &mut self,
        e: &Expr,
        want: Option<&Taken>,
        write: &dyn Fn(&Self, &Taken) -> bool,
    ) -> (Items, Option<String>) {
        let ty = self.f.of(e);
        let elem = self.f.arg(ty, 0);
        let of = |code: String, parts: Vec<Part>| Items { parts, ..Items::own(code, elem) };
        let side = |i: usize| want.and_then(|w| w.parts.get(&i));
        let part = |s: &Items| Part { ty: s.elem, mode: s.mode, parts: s.parts.clone() };
        match &e.kind {
            ExprKind::Op(name, args) if name == "stream.counted" => {
                let s = self.side_items(&args[0], side(1), write);
                let start = self.prim(&args[1]);
                let start = tight(&start.0, start.1, 36);
                let i = Part { ty: self.f.arg(elem, 0), mode: Mode::Own, parts: Vec::new() };
                (of(s.code.clone(), vec![i, part(&s)]), Some(start))
            }
            ExprKind::Op(name, args) if name == "stream.zip" => {
                let a = self.side_items(&args[0], side(0), write);
                let b = self.side_items(&args[1], side(1), write);
                (of(format!("{}.zip({})", iterator(&a.code), b.code), vec![part(&a), part(&b)]), None)
            }
            ExprKind::Op(name, args) if name == "map.entries" => {
                let change = side(1).is_some_and(|w| write(self, w));
                let m = self.container(&args[0], change);
                let (k, v) = (self.f.arg(m.ty, 0), self.f.arg(m.ty, 1));
                let (kind, last) = match m.mode {
                    Mode::Own => (Mode::Own, Mode::Own),
                    _ if change => (Mode::Ref, Mode::Mut),
                    _ => (Mode::Ref, Mode::Ref),
                };
                let base = tight(&m.code, m.prec, UNARY);
                let code = match m.mode {
                    Mode::Place => format!("&{}{base}", if change { "mut " } else { "" }),
                    _ => m.code,
                };
                let parts = [(k, kind), (v, last)].map(|(ty, mode)| Part { ty, mode, parts: Vec::new() });
                (of(code, parts.to_vec()), None)
            }
            _ => (self.items(e, want.is_some_and(|w| write(self, w))), None),
        }
    }

    /// One side of tuples that are made on the way.
    fn side_items(&mut self, e: &Expr, want: Option<&Taken>, write: &dyn Fn(&Self, &Taken) -> bool) -> Items {
        let e = match &e.kind {
            ExprKind::Op(name, args) if name == "stream" || name == "stream.same" => &args[0],
            _ => e,
        };
        if want.is_some_and(Taken::apart) {
            let (items, start) = self.tuple_items(e, want, write);
            return match start {
                Some(start) => Items { code: format!("({start}..).zip({})", items.code), ..items },
                None => items,
            };
        }
        let s = self.items(e, want.is_some_and(|w| write(self, w)));
        // A list that is made here is walked by value.
        s
    }

    /// The same as an iterator, for a stream: `enumerate`, `zip` and the entries of a map.
    pub fn tuple_stream(&mut self, e: &Expr) -> Option<Items> {
        let ExprKind::Op(name, args) = &e.kind else { return None };
        let ty = self.f.of(e);
        let elem = self.f.arg(ty, 0);
        let part = |s: &Items| Part { ty: s.elem, mode: s.mode, parts: s.parts.clone() };
        match name.as_str() {
            "stream.counted" => {
                let s = self.stream_of(&args[0]);
                let start = self.prim(&args[1]);
                let start = tight(&start.0, start.1, 36);
                let i = Part { ty: self.f.arg(elem, 0), mode: Mode::Own, parts: Vec::new() };
                let code = if !self.is_size_type(i.ty) {
                    let kind = if start.chars().all(|c| c.is_ascii_digit()) { "_i64" } else { "" };
                    format!("({start}{kind}..).zip({})", s.code)
                } else if start == "0" {
                    format!("{}.enumerate()", s.code)
                } else {
                    format!("({start}..).zip({})", s.code)
                };
                Some(Items { parts: vec![i, part(&s)], ..Items::own(code, elem) })
            }
            "stream.zip" => {
                let (a, b) = (self.stream_of(&args[0]), self.stream_of(&args[1]));
                let code = format!("{}.zip({})", a.code, b.code);
                Some(Items { parts: vec![part(&a), part(&b)], ..Items::own(code, elem) })
            }
            "map.entries" if gives_tuples(&e.ty) => {
                let m = self.container(&args[0], false);
                let base = tight(&m.code, m.prec, ATOM);
                if m.mode == Mode::Own {
                    return Some(Items::own(format!("{base}.into_iter()"), elem));
                }
                let parts =
                    (0..2).map(|i| Part { ty: self.f.arg(m.ty, i), mode: Mode::Ref, parts: Vec::new() });
                Some(Items { parts: parts.collect(), ..Items::own(format!("{base}.iter()"), elem) })
            }
            _ => None,
        }
    }

    /// A tuple of loans as one of values.
    pub fn owned_parts(&mut self, s: &Items) -> String {
        let part = Part { ty: s.elem, mode: Mode::Own, parts: s.parts.clone() };
        let mut names = Vec::new();
        let (pattern, value) = self.owned_part(&part, &mut names);
        if pattern == value { s.code.clone() } else { format!("{}.map(|{pattern}| {value})", s.code) }
    }

    fn owned_part(&mut self, part: &Part, names: &mut Vec<String>) -> (String, String) {
        if !part.parts.is_empty() {
            let (p, v): (Vec<_>, Vec<_>) = part.parts.iter().map(|p| self.owned_part(p, names)).unzip();
            return (format!("({})", p.join(", ")), format!("({})", v.join(", ")));
        }
        let name = ["a", "b", "c", "d", "e", "f"][names.len().min(5)].to_string();
        names.push(name.clone());
        if part.mode == Mode::Own {
            return (name.clone(), name);
        }
        if self.is_copy(part.ty) {
            return (format!("&{name}"), name);
        }
        let how = if self.is_text(part.ty) { "to_string()".to_string() } else { "clone()".to_string() };
        let _ = self.cloned(&name, part.ty);
        (name.clone(), format!("{name}.{how}"))
    }
}

/// Whether a view of a map gives its entries as tuples, which are values like any other.
pub fn gives_tuples(t: &Type) -> bool {
    matches!(t, Type::Stream(t) | Type::List(t) | Type::Set(t) if matches!(**t, Type::Tuple(_)))
}

/// The local that stands for the parts that were found, each by the way to it.
fn tree(found: Vec<(Vec<usize>, Local)>, ty: Ty) -> Local {
    let mut out = Local::new("", Mode::Own, ty);
    let mut groups: BTreeMap<usize, Vec<(Vec<usize>, Local)>> = BTreeMap::new();
    for (way, l) in found {
        if way.is_empty() {
            return l;
        }
        groups.entry(way[0]).or_default().push((way[1..].to_vec(), l));
    }
    out.parts = groups.into_iter().map(|(i, g)| (i, tree(g, ty))).collect();
    out
}

/// A thing that a `for` can walk, as an iterator.
fn iterator(code: &str) -> String {
    if let Some(c) = code.strip_prefix("&mut ") {
        return format!("{c}.iter_mut()");
    }
    match code.strip_prefix('&') {
        Some(c) => format!("{c}.iter()"),
        None if code.ends_with(')') && code.contains('.') || code.starts_with('(') => code.to_string(),
        None => format!("{code}.iter()"),
    }
}
