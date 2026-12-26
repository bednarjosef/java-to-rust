//! Streams as Rust's iterators, and collectors as `collect` or a loop.

use super::expr::*;
use super::ops::{Inline, Items};
use super::text::Piece;
use super::*;
use crate::positions::{Counted, Numbers};

/// What a collector makes: the code that makes it empty, and the code that adds one element.
struct Sink {
    empty: String,
    add: Add,
}

/// The code that adds `it` to `place`.
type Add = Box<dyn Fn(&str, &str) -> String>;

/// The local whose elements a stream goes over.
fn goes_over(e: &Expr) -> Option<&String> {
    match &e.kind {
        ExprKind::Local(n) => Some(n),
        ExprKind::Op(name, args) if name.starts_with("stream") || name == "array.stream" => {
            goes_over(args.first()?)
        }
        _ => None,
    }
}

impl Gen<'_> {
    /// Whether a function value written out here changes its `i`th parameter.
    pub fn changes_param(&self, f: &Expr, i: usize) -> bool {
        let ExprKind::Lambda { params, .. } = &f.kind else { return false };
        params
            .get(i)
            .is_some_and(|p| self.d.exclusive_locals.contains(&(self.method.clone(), p.name.clone())))
    }

    /// The elements of any container, view or stream.
    pub fn stream_of(&mut self, e: &Expr) -> Items {
        match &e.kind {
            ExprKind::Op(name, _)
                if (name.starts_with("stream")
                    || name == "array.stream"
                    || name.starts_with("str.") && name != "str.split")
                    && !matches!(
                        name.as_str(),
                        "stream.collect" | "stream.to_array" | "stream.to_frozen_list"
                    ) =>
            {
                self.stream(e)
            }
            _ => self.source(e),
        }
    }

    /// What a loop goes over that needs no more than sorted loans of what it copies to sort it.
    pub fn sorted_items(&mut self, e: &Expr) -> Option<Items> {
        let ExprKind::Op(name, args) = &e.kind else { return None };
        let s = if name == "set.copy_tree" && self.lent_copies.contains(&e.id) {
            self.need_key(self.f.of(e));
            self.stream_of(&args[0])
        } else if name == "map.keys"
            && let Some(m) = self.sorted_loans(&args[0])
        {
            let elem = self.f.arg(m.ty, 0);
            let code = m.code.replace(".iter().collect::<BTreeMap<_, _>>()", ".keys()");
            let parts = Vec::new();
            self.copied(Items { code, elem, mode: Mode::Ref, temp: true, pair: false, strs: false, parts })
        } else {
            return None;
        };
        let plain = !s.pair && s.parts.is_empty() && !s.strs;
        plain.then(|| Items { code: format!("{}.collect::<BTreeSet<_>>()", s.code), temp: true, ..s })
    }

    /// The same of a container, as an iterator.
    pub fn source(&mut self, e: &Expr) -> Items {
        if let Some(items) = self.document_items(e) {
            return items;
        }
        let ty = self.f.of(e);
        let of = |code: String, elem: Ty, mode: Mode| Items {
            code,
            elem,
            mode,
            temp: false,
            pair: false,
            strs: false,
            parts: Vec::new(),
        };
        if let ExprKind::Op(name, args) = &e.kind {
            match name.as_str() {
                "list.view" | "same_value" => return self.source(&args[0]),
                // What is only gone over is the array itself.
                "array.to_list" if args.len() == 1 && matches!(args[0].kind, ExprKind::Local(_)) => {
                    return self.source(&args[0]);
                }
                "regex.split" | "regex.split_limit" => return self.split_items(name, args, ty),
                "str.split" => {
                    let elem = self.f.arg(ty, 0);
                    return Items { strs: true, ..of(self.split(args), elem, Mode::Ref) };
                }
                "map.keys" | "map.values" => {
                    let i = usize::from(name == "map.values");
                    let m = self.walked(&args[0]);
                    let elem = self.f.arg(m.ty, i);
                    let view = if i == 0 { "keys" } else { "values" };
                    let base = tight(&m.code, m.prec, ATOM);
                    if m.mode == Mode::Own {
                        return of(format!("{base}.into_{view}()"), elem, Mode::Own);
                    }
                    return self.copied(of(format!("{base}.{view}()"), elem, Mode::Ref));
                }
                "str.words" | "str.split_all" => return self.stream(e),
                "map.entries" if super::parts::gives_tuples(&e.ty) => return self.stream(e),
                "map.entries" => {
                    let m = self.walked(&args[0]);
                    let base = tight(&m.code, m.prec, ATOM);
                    let elem = self.f.arg(ty, 0);
                    if m.mode == Mode::Own {
                        return of(format!("{base}.into_iter()"), elem, Mode::Own);
                    }
                    return Items { pair: true, ..of(format!("{base}.iter()"), elem, Mode::Ref) };
                }
                "map.head" | "map.tail" | "map.range" | "set.head" | "set.tail" | "set.range" => {
                    let m = self.walked(&args[0]);
                    let base = tight(&m.code, m.prec, ATOM);
                    let kt = self.f.arg(m.ty, 0);
                    let bounds = self.part_of(name, args, kt);
                    if name.starts_with("set") {
                        return self.copied(of(format!("{base}.range{bounds}"), kt, Mode::Ref));
                    }
                    let (k, v) = (self.cloned("k", kt), {
                        let t = self.f.arg(m.ty, 1);
                        self.cloned("v", t)
                    });
                    return of(format!("{base}.range{bounds}.map(|(k, v)| ({k}, {v}))"), kt, Mode::Own);
                }
                "list.sub" => {
                    let v = self.op(e, name, args, false);
                    let elem = self.f.arg(v.ty, 0);
                    let base = v.code.strip_prefix('&').unwrap_or(&v.code).to_string();
                    return self.copied(of(format!("{base}.iter()"), elem, Mode::Ref));
                }
                "list.reversed" => {
                    let s = self.source(&args[0]);
                    return Items { code: format!("{}.rev()", s.code), ..s };
                }
                "str.chars" | "str.units" | "str.lines" | "str.lines_whole" | "sys.args" => {
                    return self.stream(e);
                }
                "enum.values" => {
                    let elem = self.f.arg(ty, 0);
                    let all = self.enum_all(elem);
                    return of(format!("{all}.into_iter()"), elem, Mode::Own);
                }
                "stream.collect" | "stream.to_array" | "stream.to_frozen_list" => {}
                _ if name.starts_with("stream") || name == "array.stream" => return self.stream(e),
                _ => {}
            }
        }
        if let ExprKind::Items(items) = &e.kind {
            let elem = self.f.arg(ty, 0);
            if let Some(lists) = self.lists_lent(items, elem) {
                return of(format!("[{}].into_iter()", lists.join(", ")), elem, Mode::Ref);
            }
            let items: Vec<String> = items.iter().map(|i| self.own(i, elem)).collect();
            return of(format!("[{}].into_iter()", items.join(", ")), elem, Mode::Own);
        }
        // An element that is given to the function is the function's.
        let given = matches!(&e.kind, ExprKind::Local(n) if self.flattened.last() == Some(n)
            && self.locals.get(n).is_some_and(|l| matches!(l.mode, Mode::Own | Mode::Place)));
        let v = self.walked(e);
        let elem = self.f.arg(v.ty, 0);
        let base = tight(&v.code, v.prec, ATOM);
        if v.mode == Mode::Own || given {
            return of(format!("{base}.into_iter()"), elem, Mode::Own);
        }
        self.copied(of(format!("{base}.iter()"), elem, Mode::Ref))
    }

    /// Lists that have names, for a stream that goes over them: `[first, rest]`.
    fn lists_lent(&mut self, items: &[Expr], elem: Ty) -> Option<Vec<String>> {
        let named = |i: &Expr| matches!(i.kind, ExprKind::Local(_));
        let lists = matches!(self.f.shape(elem), Shape::List | Shape::Array) && self.f.length(elem).is_none();
        if !lists || self.f.null(elem) || self.pooled_node(elem) || !items.iter().all(named) {
            return None;
        }
        let lent = items.iter().map(|i| self.val(i, false)).collect::<Vec<_>>();
        let first = lent.first()?.mode == Mode::Ref;
        let same = lent.iter().all(|v| (v.mode == Mode::Ref) == first);
        let shown = |v: Val| match v.mode {
            Mode::Ref => v.code,
            _ if same => format!("&{}", v.code),
            _ => format!("&{}[..]", v.code),
        };
        Some(lent.into_iter().map(shown).collect())
    }

    /// Loans of what can be copied become copies.
    fn copied(&mut self, s: Items) -> Items {
        if s.mode == Mode::Ref && !s.pair && self.is_copy(s.elem) {
            return Items { code: super::queues::copied(&s.code), mode: Mode::Own, ..s };
        }
        s
    }

    /// A copy of what the name lends, for a place of the second type.
    pub fn cloned_into(&mut self, name: &str, (from, to): (Ty, Ty)) -> String {
        if self.f.shape(from) != self.f.shape(to) {
            return self.cloned(name, from);
        }
        let words = self.is_text(from) && self.is_copy(from) && self.f.dynamic(to) && !self.f.null(from);
        let code = if words { format!("{name}.to_string()") } else { self.cloned(name, from) };
        if self.f.null(to) && !self.f.null(from) { format!("Some({code})") } else { code }
    }

    /// The iterator's elements as values of their own, for a place of type `elem`.
    pub fn owned_items(&mut self, s: Items, elem: Ty) -> String {
        let null = self.f.null(elem) && !self.f.null(s.elem);
        let text = self.is_text(s.elem);
        if !s.parts.is_empty() {
            return self.owned_parts(&s);
        }
        let mut code = s.code;
        if s.pair {
            let into = if self.f.node(elem).args.len() == 2 { elem } else { s.elem };
            let part = |g: &Self, i: usize| (g.f.arg(s.elem, i), g.f.arg(into, i));
            let (k, v) = (self.cloned_into("k", part(self, 0)), self.cloned_into("v", part(self, 1)));
            code = format!("{code}.map(|(k, v)| ({k}, {v}))");
        } else if s.mode != Mode::Own {
            if !self.is_value(s.elem)
                && let Some(r) = self.sharing(s.elem)
            {
                self.repair(r);
            }
            code = if self.is_copy(s.elem) {
                super::queues::copied(&code)
            } else if s.strs {
                format!("{code}.map(str::to_string)")
            } else {
                format!("{code}.cloned()")
            };
        } else if text && self.is_copy(s.elem) && self.f.dynamic(elem) {
            code = format!("{code}.map(str::to_string)");
        }
        if null { format!("{code}.map(Some)") } else { code }
    }

    /// A stream that goes to the caller as what it is. What its steps look at comes with it.
    pub fn stream_given(&mut self, e: &Expr, ty: Ty) -> String {
        if self.fails_here() {
            return self.error("a stream whose steps can fail, given to the caller");
        }
        let elem = self.f.arg(ty, 0);
        // The function is done with the container that it goes over.
        let own = self.function.is_none().then(|| goes_over(e)).flatten().cloned();
        let own = own.filter(|n| {
            let mut times = 0;
            walk_expr(
                e,
                &mut |x| times += usize::from(matches!(&x.kind, ExprKind::Local(m) if m == n)),
                &mut |_| {},
            );
            times == 1
        });
        let around = self.flattened.len();
        self.flattened.extend(own);
        let items = self.stream(e);
        self.flattened.truncate(around);
        let code = self.owned_items(items, elem);
        // What its steps change is gone from the caller.
        let changed = |i: &usize| self.d.mutable_params.contains(&(self.group.clone(), i.to_string()));
        let held: Vec<String> = self
            .locals
            .iter()
            .filter(|(_, l)| l.param.as_ref().is_some_and(changed) && mentions(&code, &l.rust))
            .map(|(n, _)| n.clone())
            .collect();
        held.iter().for_each(|n| self.own_param(n));
        super::steps::moving(&code)
    }

    /// The first of several functions, of the type that all of them have.
    fn as_function(&mut self, code: String, ty: Ty) -> String {
        match self.f.shape(ty) {
            Shape::Fn => super::given::as_type(&code, &self.ty(ty)),
            _ => code,
        }
    }

    /// The function `f` over the elements of `s`.
    fn over(&mut self, f: &Expr, s: &Items, lent: bool, kind: Inline) -> (String, Val) {
        let outer = std::mem::replace(&mut self.pair, s.pair);
        let parts = std::mem::replace(&mut self.parts, s.parts.clone());
        let out = self.inline(f, &[(s.elem, s.mode)], lent, kind);
        self.parts = parts;
        self.pair = outer;
        out
    }

    /// A step of a stream as a closure. The stream that is made of an element of another one is walked
    /// when that element is gone, so its closures keep what they use of it.
    fn step(&self, param: &str, body: &str) -> String {
        fn used(l: &Local, body: &str) -> bool {
            mentions(body, &l.rust) || l.parts.iter().any(|(_, l)| used(l, body))
        }
        let keeps = self.flattened.iter().filter_map(|n| self.locals.get(n)).any(|l| used(l, body));
        format!("{}|{param}| {body}", if keeps { "move " } else { "" })
    }

    /// The elements as `f` can take them: tuples that are made on the way only if it takes them apart.
    fn settled(&mut self, s: Items, f: &Expr) -> Items {
        if s.parts.is_empty()
            || matches!(&f.kind, ExprKind::Lambda { params, body, .. } if super::parts::wanted(body, &params[0].name).is_some())
        {
            return s;
        }
        self.whole(s)
    }

    /// Tuples that are made on the way as values of their own.
    pub fn whole(&mut self, s: Items) -> Items {
        if s.parts.is_empty() {
            return s;
        }
        Items::own(self.owned_parts(&s), s.elem)
    }

    /// Finds out whether a step of a stream changes the world: what it goes over is a copy then.
    pub fn beside_steps(&mut self, args: &[Expr]) {
        let steps = args.iter().skip(1).filter(|a| matches!(a.kind, ExprKind::Lambda { .. }));
        self.beside |= steps.into_iter().any(|f| self.changes_world(f));
    }

    /// The container that a stream goes over.
    fn walked(&mut self, e: &Expr) -> Val {
        let beside = std::mem::take(&mut self.beside);
        let v = self.container(e, false);
        if !beside || v.mode == Mode::Own || !mentions(&v.code, "world") {
            return v;
        }
        // The copy is only gone through: whatever it holds has to be the same as in the original.
        for i in 0..self.f.node(v.ty).args.len() {
            let part = self.f.arg(v.ty, i);
            if !self.is_value(part)
                && let Some(r) = self.sharing(part)
            {
                self.repair(r);
            }
        }
        let code = format!("{}.clone()", tight(&v.code, v.prec, ATOM));
        Val { code, prec: ATOM, mode: Mode::Own, ..v }
    }

    pub fn stream(&mut self, e: &Expr) -> Items {
        let of = |code: String, elem: Ty, mode: Mode| Items {
            code,
            elem,
            mode,
            temp: false,
            pair: false,
            strs: false,
            parts: Vec::new(),
        };
        let ty = self.f.of(e);
        if matches!((&e.kind, self.f.shape(ty)), (ExprKind::Call { .. }, Shape::Stream)) {
            let v = self.val(e, false);
            return of(v.code, self.f.arg(ty, 0), Mode::Own);
        }
        let ExprKind::Op(name, args) = &e.kind else {
            let code = self.error("a stream that is kept in a variable");
            return of(code, ty, Mode::Own);
        };
        let elem = if self.f.node(ty).args.is_empty() { ty } else { self.f.arg(ty, 0) };
        self.beside_steps(args);
        if let Some(s) = self.tuple_stream(e) {
            return s;
        }
        match name.as_str() {
            "stream" | "array.stream" => self.source(&args[0]),
            "opt.stream" => {
                let v = self.val(&args[0], false);
                // An element that is given to the function is the function's.
                let given = matches!(&args[0].kind, ExprKind::Local(n) if self.flattened.last() == Some(n)
                    && self.locals.get(n).is_some_and(|l| matches!(l.mode, Mode::Own | Mode::Place)));
                let own = v.mode == Mode::Own || given;
                let how = if own { "into_iter" } else { "iter" };
                let mode = if own { Mode::Own } else { Mode::Ref };
                of(format!("{}.{how}()", tight(&v.code, v.prec, ATOM)), elem, mode)
            }
            "fs.list" => {
                self.doing.push(e.id);
                let listed = self.path(e, name, args);
                self.doing.pop();
                of(listed.code, elem, Mode::Own)
            }
            "regex.stream" | "regex.stream_found" => self.regex_items(name, args, elem),
            "stream.same" | "same_value" => self.stream(&args[0]),
            "stream.range" | "stream.range_closed" | "stream.range_by" if self.is_size_type(elem) => {
                let by = match args.get(2).map(|by| &by.kind) {
                    Some(ExprKind::Int(by)) => *by,
                    _ => 1,
                };
                let test = if name.ends_with("closed") { BinOp::Le } else { BinOp::Lt };
                let counted = Counted {
                    name: "",
                    start: &args[0],
                    bound: &args[1],
                    test,
                    by,
                    up: true,
                    step: 0,
                    label: None,
                    body: &[],
                };
                let range = self.size_range(&counted, false);
                let by = if by == 1 { String::new() } else { format!(".step_by({by})") };
                of(format!("({range}){by}"), elem, Mode::Own)
            }
            "stream.range" | "stream.range_closed" => {
                let (a, b) = (self.prim(&args[0]), self.prim(&args[1]));
                let dots = if name.ends_with("closed") { "..=" } else { ".." };
                of(format!("({}{dots}{})", tight(&a.0, a.1, 36), tight(&b.0, b.1, 36)), elem, Mode::Own)
            }
            "stream.range_by" => {
                let (a, b) = (self.prim(&args[0]), self.prim(&args[1]));
                let (a, b) = (tight(&a.0, a.1, 36), tight(&b.0, b.1, 36));
                let code = match args[2].kind {
                    ExprKind::Int(1) => format!("({a}..{b})"),
                    ExprKind::Int(n) if n > 0 => format!("({a}..{b}).step_by({n})"),
                    ExprKind::Int(n) => {
                        let least = match args[1].kind {
                            ExprKind::Int(n) => (n + 1).to_string(),
                            _ => format!("{b} + 1"),
                        };
                        let by =
                            if n == -1 { String::new() } else { format!(".step_by({})", n.unsigned_abs()) };
                        format!("({least}..={a}).rev(){by}")
                    }
                    _ if self.natural(&args[2]) => {
                        self.panics = true;
                        format!("({a}..{b}).step_by({})", self.index(&args[2]))
                    }
                    _ => {
                        self.helpers.insert("stepping");
                        let by = self.prim(&args[2]).0;
                        format!("stepping({a}, {b}, {by})")
                    }
                };
                of(code, elem, Mode::Own)
            }
            "stream.reversed" => {
                let s = self.stream(&args[0]);
                Items { code: format!("{}.rev()", s.code), ..s }
            }
            "str.words" | "str.split_all" => {
                let v = self.val(&args[0], false);
                let v = self.solid(v, false);
                let base = tight(&v.code, v.prec, ATOM);
                let code = match args.get(1).map(|by| self.needle(by)) {
                    None => format!("{base}.split_whitespace()"),
                    Some(by) => match args.get(2).map(|most| &most.kind) {
                        None => format!("{base}.split({by})"),
                        Some(ExprKind::Int(most)) if *most >= 0 => {
                            format!("{base}.splitn({}, {by})", most + 1)
                        }
                        Some(_) => self.error("a split into a number of parts that is not a constant"),
                    },
                };
                Items { strs: true, ..of(code, elem, Mode::Ref) }
            }
            "stream.empty" => {
                let t = self.ty(elem);
                of(format!("std::iter::empty::<{t}>()"), elem, Mode::Own)
            }
            "stream.of_items" => match &args[0].kind {
                ExprKind::Items(_) => self.source(&args[0]),
                _ if matches!(args[0].ty, Type::Array(_)) => self.source(&args[0]),
                _ => {
                    let items: Vec<String> = args.iter().map(|a| self.own(a, elem)).collect();
                    of(format!("[{}].into_iter()", items.join(", ")), elem, Mode::Own)
                }
            },
            "str.chars" | "str.units" => {
                let v = self.val(&args[0], false);
                let v = self.solid(v, false);
                let base = tight(&v.code, v.prec, ATOM);
                if name == "str.units" {
                    return of(format!("{base}.chars().map(|c| c as i32)"), elem, Mode::Own);
                }
                of(format!("{base}.chars()"), elem, Mode::Own)
            }
            "str.lines" | "str.lines_whole" => {
                let v = self.val(&args[0], false);
                let v = self.solid(v, false);
                let how = if name == "str.lines" { "lines()" } else { "split_inclusive('\\n')" };
                Items {
                    strs: true,
                    parts: Vec::new(),
                    ..of(format!("{}.{how}", tight(&v.code, v.prec, ATOM)), elem, Mode::Ref)
                }
            }
            "input.read_lines" => {
                self.panics = true;
                of("std::io::stdin().lines().map(Result::unwrap)".into(), elem, Mode::Own)
            }
            "sys.args" => of("std::env::args()".into(), elem, Mode::Own),
            "stream.permutations" | "stream.combinations" => {
                let s = self.stream(&args[0]);
                let one = self.f.arg(elem, 0);
                let code = self.owned_items(s, one);
                let n = self.index(&args[1]);
                self.itertools = true;
                of(format!("{code}.{}({n})", &name[7..]), elem, Mode::Own)
            }
            "stream.iterate" if args[0].ty.is_int() && counts_by(&args[1]).is_some() => {
                let first = match &args[0].kind {
                    ExprKind::Int(n) if !self.is_size_type(elem) => {
                        format!("{n}_{}", super::prim(&args[0].ty))
                    }
                    _ => {
                        let first = self.prim(&args[0]);
                        tight(&first.0, first.1, 36)
                    }
                };
                let code = match counts_by(&args[1]) {
                    Some(by) if by != 1 => format!("({first}..).step_by({by})"),
                    _ => format!("({first}..)"),
                };
                of(code, elem, Mode::Own)
            }
            "stream.cycle" => {
                let s = self.stream(&args[0]);
                Items { code: format!("{}.cycle()", s.code), ..s }
            }
            "stream.iterate" => {
                let first = self.own(&args[0], elem);
                let (p, next) = self.inline(&args[1], &[(elem, Mode::Ref)], false, Inline::Own);
                of(
                    format!("std::iter::successors(Some({first}), |{p}| Some({}))", next.code),
                    elem,
                    Mode::Own,
                )
            }
            "stream.iterate_while" => {
                let first = self.own(&args[0], elem);
                let (p, next) = self.inline(&args[2], &[(elem, Mode::Ref)], false, Inline::Own);
                let (q, test) = self.inline(&args[1], &[(elem, Mode::Own)], true, Inline::Own);
                of(
                    format!(
                        "std::iter::successors(Some({first}), |{p}| Some({})).take_while(|{q}| {})",
                        next.code, test.code
                    ),
                    elem,
                    Mode::Own,
                )
            }
            "stream.generate" => {
                let (_, made) = self.inline(&args[0], &[], false, Inline::Own);
                of(format!("std::iter::repeat_with(|| {})", made.code), elem, Mode::Own)
            }
            "stream.until_none" => {
                let (_, made) = self.inline(&args[0], &[], false, Inline::Own);
                of(format!("std::iter::from_fn(|| {})", made.code), elem, Mode::Own)
            }
            "stream.there" => {
                let s = self.stream(&args[0]);
                if !self.f.null(s.elem) {
                    return Items { elem, ..s };
                }
                let boxed = match s.mode {
                    _ if !self.in_box(s.elem, true) => "",
                    Mode::Own => ".map(|it| *it)",
                    _ => ".map(|it| &**it)",
                };
                Items { code: format!("{}.flatten(){boxed}", s.code), elem, ..s }
            }
            "stream.filter" | "stream.take_while" | "stream.drop_while" => {
                let s = self.stream(&args[0]);
                let s = self.settled(s, &args[1]);
                let (p, test) = self.over(&args[1], &s, true, Inline::Own);
                let how = match name.as_str() {
                    "stream.filter" => "filter",
                    "stream.take_while" => "take_while",
                    _ => "skip_while",
                };
                Items { code: format!("{}.{how}({})", s.code, self.step(&p, &test.code)), ..s }
            }
            "stream.peek" => {
                let s = self.stream(&args[0]);
                let s = self.settled(s, &args[1]);
                let (p, body) = self.over(&args[1], &s, true, Inline::Effect);
                Items { code: format!("{}.inspect({})", s.code, self.step(&p, &body.code)), ..s }
            }
            "stream.map" => {
                let s = self.stream(&args[0]);
                if matches!(&args[1].kind, ExprKind::Op(n, _) if n == "fn.identity") {
                    return s;
                }
                let s = self.settled(s, &args[1]);
                let (p, made) = self.over(&args[1], &s, false, Inline::Value);
                // `.map(|x| x)`
                if made.code == p {
                    return Items { elem: made.ty, ..s };
                }
                let strs = made.mode == Mode::Ref && self.is_text(made.ty);
                let made_ty = if made.null { elem } else { made.ty };
                Items {
                    code: format!("{}.map({})", s.code, self.step(&p, &made.code)),
                    elem: made_ty,
                    mode: made.mode,
                    temp: false,
                    pair: false,
                    strs,
                    parts: Vec::new(),
                }
            }
            "stream.flat_map" => {
                let s = self.stream(&args[0]);
                let s = self.settled(s, &args[1]);
                let around = self.flattened.len();
                let outer: Vec<(String, bool)> = self
                    .locals
                    .iter()
                    .filter(|(n, l)| {
                        let own = l.mode == Mode::Own && !self.is_copy(l.ty);
                        (own || l.mode == Mode::Mut)
                            && !self.flattened.contains(n)
                            && super::ops::is_name(&l.rust)
                    })
                    .map(|(_, l)| (l.rust.clone(), l.mode == Mode::Mut))
                    .chain([("world".to_string(), true)])
                    .collect();
                if let ExprKind::Lambda { params, .. } = &args[1].kind {
                    self.flattened.extend(params.iter().map(|p| p.name.clone()));
                }
                let (p, mut made) = self.over(&args[1], &s, false, Inline::Stream);
                // The closures in it take what they use along: of what is outside, a loan.
                if made.code.contains("move |") {
                    let mut lets: Vec<String> = outer
                        .iter()
                        .filter(|(n, _)| mentions(&made.code, n))
                        .map(|(n, lent)| format!("let {n} = &{}{n};\n", if *lent { "*" } else { "" }))
                        .collect();
                    lets.sort();
                    if !lets.is_empty() {
                        made.code = format!("{{\n{}{}\n}}", lets.concat(), made.code);
                    }
                }
                self.flattened.truncate(around);
                let whole = made.code.strip_suffix(".into_iter()").is_some_and(|of| of == p);
                Items {
                    code: match whole {
                        true => format!("{}.flatten()", s.code),
                        false => format!("{}.flat_map({})", s.code, self.step(&p, &made.code)),
                    },
                    elem: made.ty,
                    mode: made.mode,
                    temp: false,
                    pair: false,
                    strs: false,
                    parts: Vec::new(),
                }
            }
            "stream.sorted" | "stream.sorted_by" => {
                let s = self.stream(&args[0]);
                let s = self.whole(s);
                let by = args.get(1).filter(|_| name == "stream.sorted_by");
                let outer = std::mem::replace(&mut self.pair, s.pair);
                let how = self.sorting(by, s.elem);
                self.pair = outer;
                // The elements are loans already: what compares them sees them, not loans of loans.
                let how =
                    if s.mode == Mode::Ref && !s.pair && !self.is_copy(s.elem) && how.starts_with("sort_by(")
                    {
                        how.replacen('|', "|&", 1).replacen(", ", ", &", 1)
                    } else {
                        how
                    };
                let sorted = self.free_name("sorted");
                Items {
                    code: format!(
                        "{{ let mut {sorted}: Vec<_> = {}.collect(); {sorted}.{how}; {sorted} }}.into_iter()",
                        s.code
                    ),
                    ..s
                }
            }
            "stream.distinct" => {
                let s = self.stream(&args[0]);
                let s = self.whole(s);
                if self.asked_about(s.elem).is_some() {
                    let elem = s.elem;
                    let items = self.owned_items(s, elem);
                    let all = self.distinct_by_equals(elem, &items).unwrap_or_default();
                    return of(format!("{all}.into_iter()"), elem, Mode::Own);
                }
                self.need(s.elem, "PartialEq", 0);
                self.need(s.elem, "Hash", 0);
                let copy = if s.mode != Mode::Own || self.is_copy(s.elem) { "*it" } else { "it.clone()" };
                let code = format!(
                    "{}.filter({{ let mut seen = HashSet::new(); move |it| seen.insert({copy}) }})",
                    s.code
                );
                Items { code, ..s }
            }
            "stream.limit" | "stream.skip" => {
                let s = self.stream(&args[0]);
                let n = self.count_code(&args[1]);
                Items {
                    code: format!("{}.{}({n})", s.code, if name == "stream.limit" { "take" } else { "skip" }),
                    ..s
                }
            }
            "stream.chain" => {
                let (a, b) = (self.stream(&args[0]), self.stream(&args[1]));
                if a.mode == b.mode && a.strs == b.strs && a.pair == b.pair {
                    return Items { code: format!("{}.chain({})", a.code, b.code), ..a };
                }
                let (a, b) = (self.owned_items(a, elem), self.owned_items(b, elem));
                of(format!("{a}.chain({b})"), elem, Mode::Own)
            }
            "stream.to_f64" | "stream.to_i64" => {
                let s = self.stream(&args[0]);
                let star = if s.mode == Mode::Own { "" } else { "*" };
                of(format!("{}.map(|x| {star}x as {})", s.code, &name[10..]), elem, Mode::Own)
            }
            _ => {
                let code = self.error(format!("the operation {name}"));
                of(code, elem, Mode::Own)
            }
        }
    }

    fn count_code(&mut self, e: &Expr) -> String {
        let bare = match &e.kind {
            ExprKind::Cast(inner) if inner.ty.is_int() => inner,
            _ => e,
        };
        self.index(bare)
    }

    /// The greatest or least element, as an `Option`.
    /// Of several that are equal it is the first, unless they are in no order.
    pub fn extreme(&mut self, s: Items, ordered: bool, which: &str, by: Option<&Expr>) -> Val {
        let elem = s.elem;
        let mode = s.mode;
        let of = |code: String| Val { code, prec: ATOM, mode, ty: elem, null: true, boxed: false };
        let (max, by) = (which.starts_with("max"), if which.ends_with("by") { by } else { None });
        let plain =
            by.is_none() || matches!(by.map(|b| &b.kind), Some(ExprKind::Op(n, _)) if n == "cmp.natural");
        if plain {
            match self.f.shape(elem) {
                Shape::Prim(t @ (Type::F32 | Type::F64)) => {
                    let (of_type, which) = (super::prim(t), if max { "max" } else { "min" });
                    return of(format!("{}.reduce({of_type}::{which})", s.code));
                }
                Shape::Prim(_) | Shape::Str => {
                    return of(format!("{}.{}()", s.code, if max { "max" } else { "min" }));
                }
                _ => {}
            }
        }
        let null = Expr { id: 0, ty: Type::Null, line: self.line, kind: ExprKind::Null };
        let outer = std::mem::replace(&mut self.pair, s.pair);
        if let Some((p, key, back)) = self.one_key(by.unwrap_or(&null), elem) {
            self.pair = outer;
            let most = max != back;
            if key == format!("*{p}") || p == format!("&{key}") {
                return of(format!("{}.{}()", s.code, if most { "max" } else { "min" }));
            }
            // `max_by_key` gives the last of several that are equal, `min_by_key` the first.
            return of(match (most, ordered) {
                (true, true) => format!("{}.min_by_key(|{p}| Reverse({key}))", s.code),
                (true, false) => format!("{}.max_by_key(|{p}| {key})", s.code),
                (false, _) => format!("{}.min_by_key(|{p}| {key})", s.code),
            });
        }
        let order = self.comparator(by.unwrap_or(&null), elem);
        self.pair = outer;
        if max && !ordered {
            return of(format!("{}.max_by({order})", s.code));
        }
        if max {
            // `max_by` gives the last of several that are equal, `min_by` the first.
            let order = order.strip_prefix('|').and_then(|o| {
                let (params, body) = o.split_once('|')?;
                let (a, b) = params.split_once(", ")?;
                let (x, y) = (a.trim_start_matches('&'), b.trim_start_matches('&'));
                let body = super::ops::replace_word(body, x, "\0");
                let body = super::ops::replace_word(&body, y, x).replace('\0', y);
                Some(format!("|{params}|{body}"))
            });
            let order = order.expect("a closure has two parameters");
            return of(format!("{}.min_by({order})", s.code));
        }
        of(format!("{}.min_by({order})", s.code))
    }

    /// Whether the elements of the stream or the container come in an order that means something.
    pub fn in_order(&mut self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Op(name, args)
                if !name.starts_with("stream.sorted")
                    && !args.is_empty()
                    && (name.starts_with("stream") || name.starts_with("map.") || name == "list.view") =>
            {
                self.in_order(&args[0])
            }
            _ => {
                let t = self.f.of(e);
                !matches!(self.f.shape(t), Shape::Set | Shape::Map) || self.map_kind(t) != MapKind::Hash
            }
        }
    }

    /// The texts of the elements, with `sep` between them.
    pub fn joined(&mut self, s: Items, sep: &str) -> String {
        let whole = |items: String| match sep {
            "\"\"" => format!("{items}.collect::<String>()"),
            _ => format!("{items}.collect::<Vec<_>>().join({sep})"),
        };
        if sep == "\"\"" && *self.f.shape(s.elem) == Shape::Prim(Type::Char) && !self.f.null(s.elem) {
            return whole(s.code);
        }
        if self.is_text(s.elem) && !self.f.null(s.elem) {
            return whole(match s.mode {
                Mode::Own => s.code,
                _ if s.strs => s.code,
                _ if self.is_copy(s.elem) => super::queues::copied(&s.code),
                _ => format!("{}.map(String::as_str)", s.code),
            });
        }
        let copy = self.is_copy(s.elem);
        let v = Val {
            code: "it".into(),
            prec: ATOM,
            mode: if copy {
                Mode::Own
            } else if s.mode == Mode::Own || self.f.null(s.elem) {
                Mode::Place
            } else {
                Mode::Ref
            },
            ty: s.elem,
            null: self.f.null(s.elem),
            boxed: false,
        };
        let pieces = self.text_parts(v);
        // What is a text already is put between the others as it is.
        let one = match &pieces[..] {
            [Piece::Code(c, spec)]
                if spec.is_empty()
                    && (copy || s.mode != Mode::Own)
                    && (matches!(c.as_str(), "it.name()" | "it.constant_name()")
                        || c.contains("(\"null\"")) =>
            {
                c.clone()
            }
            _ => self.code_of("format!", "", &pieces),
        };
        whole(format!("{}.map(|it| {one})", s.code))
    }

    /// The operations that end a stream.
    pub fn stream_op(&mut self, e: &Expr, name: &str, args: &[Expr], ty: Ty) -> Val {
        macro_rules! out {
            ($($code:tt)*) => {{ let code = format!($($code)*); self.own_val(code, ATOM, ty) }};
        }
        match name {
            "stream.any" | "stream.all" | "stream.none" => {
                let s = self.stream(&args[0]);
                let s = self.settled(s, &args[1]);
                let (p, test) = self.over(&args[1], &s, false, Inline::Own);
                let how = if name == "stream.all" { "all" } else { "any" };
                let code = format!("{}.{how}(|{p}| {})", s.code, test.code);
                if name == "stream.none" {
                    self.own_val(format!("!{code}"), UNARY, ty)
                } else {
                    out!("{code}")
                }
            }
            "stream.count" => {
                let s = self.stream(&args[0]);
                self.own_val(format!("{}.count() as i64", s.code), AS, ty)
            }
            "stream.sum" => {
                let s = self.stream(&args[0]);
                let kind = super::prim(match &e.ty {
                    Type::Boxed(t) => t,
                    t => t,
                });
                if e.ty == Type::F64 {
                    // The sum of nothing is `-0.0` in Rust.
                    return self.own_val(format!("0.0 + {}.sum::<f64>()", s.code), 75, ty);
                }
                out!("{}.sum::<{kind}>()", s.code)
            }
            "stream.average" => {
                let s = self.stream(&args[0]);
                self.helpers.insert("average");
                out!("average({})", as_floats(s.code, self.f.shape(s.elem)))
            }
            "stream.fold" => {
                let s = self.stream(&args[0]);
                let s = self.whole(s);
                let acc = ty;
                let first = self.own(&args[1], acc);
                let first = self.as_function(first, acc);
                if let Some(op) = simple_fold(&args[2], &args[1]) {
                    let kind = match self.f.shape(s.elem) {
                        Shape::Prim(p) if p.is_int() || p.is_float() && op == "product" => {
                            Some(super::prim(p))
                        }
                        _ => None,
                    };
                    if let Some(kind) = kind {
                        return out!("{}.{op}::<{kind}>()", s.code);
                    }
                }
                let (p, body) =
                    self.inline(&args[2], &[(acc, Mode::Own), (s.elem, s.mode)], false, Inline::Own);
                out!("{}.fold({first}, |{p}| {})", s.code, body.code)
            }
            "stream.reduce" => {
                let s = self.stream(&args[0]);
                let elem = s.elem;
                let mode = s.mode;
                let code = if mode == Mode::Own { s.code } else { self.owned_items(s, elem) };
                let (p, body) =
                    self.inline(&args[1], &[(elem, Mode::Own), (elem, Mode::Own)], false, Inline::Own);
                out!("{code}.reduce(|{p}| {})", body.code)
            }
            "stream.first" => {
                let s = self.stream(&args[0]);
                let s = self.whole(s);
                if s.pair {
                    let elem = s.elem;
                    let code = self.owned_items(s, elem);
                    return out!("{code}.next()");
                }
                Val { mode: s.mode, ..out!("{}.next()", s.code) }
            }
            "stream.min" | "stream.max" | "stream.min_by" | "stream.max_by" => {
                let s = self.stream(&args[0]);
                let s = self.whole(s);
                let pair = s.pair;
                let ordered = self.in_order(&args[0]);
                let v = self.extreme(s, ordered, &name[7..], args.get(1));
                if pair {
                    let (kt, vt) = (self.f.arg(v.ty, 0), self.f.arg(v.ty, 1));
                    let (k, x) = (self.cloned("k", kt), self.cloned("v", vt));
                    return out!("{}.map(|(k, v)| ({k}, {x}))", v.code);
                }
                Val { ty, null: false, ..v }
            }
            "stream.collect"
                if let (ExprKind::Op(from, list), ExprKind::Op(into, seps)) =
                    (&args[0].kind, &args[1].kind)
                    && from == "stream"
                    && into == "into.text"
                    && let [sep] = &seps[..]
                    && !matches!(list[0].kind, ExprKind::Op(..) | ExprKind::Items(_)) =>
            {
                self.join(sep, &list[0], ty)
            }
            "stream.collect" => {
                let s = self.stream(&args[0]);
                let code = self.collected(s, &args[1], ty);
                let block = code.starts_with('{');
                let v = self.made(code, ty);
                Val { prec: if block { BLOCK } else { v.prec }, null: false, ..v }
            }
            "stream" | "array.stream" => {
                let code = self.error("a stream that is kept in a variable");
                self.own_val(code, ATOM, ty)
            }
            _ => {
                let code = self.error(format!("the operation {name} here"));
                self.own_val(code, ATOM, ty)
            }
        }
    }

    /// What `collector` makes of the elements, as a value of type `to`.
    fn collected(&mut self, s: Items, collector: &Expr, to: Ty) -> String {
        let ExprKind::Op(name, args) = &collector.kind else {
            return self.error("a collector that is not named where it is used");
        };
        match name.as_str() {
            "into.list" => {
                let elem = self.f.arg(to, 0);
                let code = self.owned_items(s, elem);
                match code.strip_suffix(".into_iter()") {
                    // `group`: the vector that the elements of one key are in already.
                    Some(code) if code.starts_with("{ let mut sorted") || code == "group" => code.to_string(),
                    _ => format!("{code}.collect::<Vec<_>>()"),
                }
            }
            "into.set" | "into.collection" => {
                let elem = self.f.arg(to, 0);
                if let Some(class) = self.by_equals(to) {
                    let items = self.owned_items(s, elem);
                    return self.all_by_equals(&class, to, &items).code;
                }
                if matches!(self.f.shape(to), Shape::Set) {
                    self.need_key(to);
                }
                let kind = self.container_ty(to);
                let kind = kind.split('<').next().unwrap_or("Vec").to_string();
                let code = self.owned_items(s, elem);
                format!("{code}.collect::<{kind}<_>>()")
            }
            "into.text" => {
                let text = |g: &mut Self, i: usize| args.get(i).map(|a| g.text_of(a));
                let sep = text(self, 0).unwrap_or_else(|| "\"\"".into());
                let joined = self.joined(s, &sep);
                if args.len() < 3 {
                    return joined;
                }
                let mut pieces = self.pieces_of(&[&args[1]]);
                pieces.push(Piece::Code(joined, String::new()));
                pieces.extend(self.pieces_of(&[&args[2]]));
                self.code_of("format!", "", &pieces)
            }
            "into.count" => format!("{}.count() as i64", s.code),
            "into.mapping" => {
                let (p, made) = self.over(&args[0], &s, false, Inline::Value);
                let strs = made.mode == Mode::Ref && self.is_text(made.ty);
                let s = Items {
                    code: format!("{}.map(|{p}| {})", s.code, made.code),
                    elem: made.ty,
                    mode: made.mode,
                    temp: false,
                    pair: false,
                    strs,
                    parts: Vec::new(),
                };
                self.collected(s, &args[1], to)
            }
            "into.then" => {
                let inner = self.f.of(&args[0]);
                let made = self.collected(s, &args[0], inner);
                let (p, then) = self.inline(&args[1], &[(inner, Mode::Own)], false, Inline::Own);
                if super::ops::is_name(&p) && then.code.matches(p.as_str()).count() == 1 {
                    return super::ops::replace_word(&then.code, &p, &made);
                }
                format!("{{\nlet {p} = {made};\n{}\n}}", then.code)
            }
            "into.filtering" => {
                let (p, test) = self.over(&args[0], &s, true, Inline::Own);
                let s = Items { code: format!("{}.filter(|{p}| {})", s.code, test.code), ..s };
                self.collected(s, &args[1], to)
            }
            "into.fold" => {
                let start = self.own(&args[0], to);
                let start = self.as_function(start, to);
                let s = if args.len() == 3 {
                    let (p, made) = self.over(&args[1], &s, false, Inline::Own);
                    Items::own(format!("{}.map(|{p}| {})", s.code, made.code), made.ty)
                } else {
                    let code = self.owned_items(s, to);
                    Items::own(code, to)
                };
                let by = args.last().expect("a collector that folds has a function");
                let (p, made) = self.inline(by, &[(to, Mode::Own), (s.elem, Mode::Own)], false, Inline::Own);
                format!("{}.fold({start}, |{p}| {})", s.code, made.code)
            }
            "into.sum" | "into.average" => {
                let (p, made) = self.over(&args[0], &s, false, Inline::Own);
                let code = format!("{}.map(|{p}| {})", s.code, made.code);
                let float = matches!(self.f.shape(made.ty), Shape::Prim(Type::F32 | Type::F64));
                if name == "into.average" {
                    self.helpers.insert("average");
                    let code = as_floats(code, self.f.shape(made.ty));
                    return format!("average({code}).unwrap_or(0.0)");
                }
                if float {
                    return format!("0.0 + {code}.sum::<f64>()");
                }
                let kind = match self.f.shape(to) {
                    Shape::Prim(p) => super::prim(p),
                    _ => "i32",
                };
                format!("{code}.sum::<{kind}>()")
            }
            "into.min_by" | "into.max_by" => {
                let v = self.extreme(s, true, &name[5..], args.first());
                let elem = self.f.arg(to, 0);
                let dynamic = self.f.dynamic(elem);
                self.to_own(Val { null: true, ..v }, None, true, dynamic).0
            }
            "into.map" => {
                let by_equals = self.by_equals(to).is_some();
                if !by_equals {
                    self.need_key(to);
                }
                let vt = self.f.arg(to, 1);
                let (p, k, v) = self.key_and_value(&s, &args[0], &args[1], to);
                let whole = self.container_ty(to);
                let kind = whole.split('<').next().unwrap_or("").to_string();
                let kept = args.get(2).and_then(|f| match &f.kind {
                    ExprKind::Lambda { params, body, .. } => match &body[..] {
                        [
                            Stmt {
                                kind: StmtKind::Return(Some(Expr { kind: ExprKind::Local(n), .. })), ..
                            },
                        ] => params.iter().position(|p| p.name == *n),
                        _ => None,
                    },
                    _ => None,
                });
                if by_equals && (args.len() < 3 || kept.is_some()) {
                    return self.mapped_by_equals(&s.code, (&p, &k, &v), kept == Some(0), to);
                }
                // A map takes the last value of a key, in the key's first place.
                if args.len() < 3 || kept == Some(1) {
                    return format!("{}.map(|{p}| ({k}, {v})).collect::<{kind}<_, _>>()", s.code);
                }
                let map = self.free_name("map");
                if kept == Some(0) {
                    return format!(
                        "{{\nlet mut {map}: {whole} = {kind}::new();\nfor {p} in {} {{\n{map}.entry({k}).or_insert({v});\n}}\n{map}\n}}",
                        s.code
                    );
                }
                let (q, made) =
                    self.inline(&args[2], &[(vt, Mode::Ref), (vt, Mode::Ref)], false, Inline::Own);
                let mut names = q.split(", ").map(|n| n.trim_start_matches('&').to_string());
                let (old, new_name) =
                    (names.next().unwrap_or("_".into()), names.next().unwrap_or("_".into()));
                let copy = self.is_copy(vt);
                let old = if old == "_" { "old".to_string() } else { old };
                let value = if new_name == "_" { "value".to_string() } else { new_name };
                let code = if copy { super::ops::reached(&made.code, &old) } else { made.code };
                let lend = if copy { String::new() } else { format!("let {value} = &{value}; ") };
                let keep = if copy { value.clone() } else { format!("{value}.clone()") };
                format!(
                    "{{\nlet mut {map}: {whole} = {kind}::new();\nfor {p} in {} {{\nlet {value} = {v};\n{map}.entry({k}).and_modify(|{old}| {{ {lend}*{old} = {code}; }}).or_insert({keep});\n}}\n{map}\n}}",
                    s.code
                )
            }
            "into.linked_counts" => {
                let kt = self.f.arg(to, 0);
                let kind = self.container_ty(to);
                let new = kind.split('<').next().unwrap_or("").to_string();
                let (counts, item) = (self.free_name("counts"), self.free_name("item"));
                let code = self.owned_items(s, kt);
                if let Some((lets, place)) = self.entry_by_equals(to, &counts, &item, "0") {
                    return format!(
                        "{{\nlet mut {counts} = {new}::new();\nfor {item} in {code} {{\n{lets}*{place} += 1;\n}}\n{counts}\n}}"
                    );
                }
                self.need_key(to);
                let place = self.place_of(&self.own_val(counts.clone(), ATOM, to), &item, "0");
                format!(
                    "{{\nlet mut {counts}: {kind} = {new}::new();\nfor {item} in {code} {{\n*{place} += 1;\n}}\n{counts}\n}}"
                )
            }
            "into.linked_map" => {
                let s = match (&args[0].kind, &args[1].kind) {
                    (ExprKind::Lambda { .. }, ExprKind::Lambda { .. }) => {
                        let s = self.settled(s, &args[0]);
                        self.settled(s, &args[1])
                    }
                    _ => self.whole(s),
                };
                let (p, k, v) = self.key_and_value(&s, &args[0], &args[1], to);
                if self.by_equals(to).is_some() {
                    return self.mapped_by_equals(&s.code, (&p, &k, &v), false, to);
                }
                self.need_key(to);
                let whole = self.container_ty(to);
                let kind = whole.split('<').next().unwrap_or("").to_string();
                format!("{}.map(|{p}| ({k}, {v})).collect::<{kind}<_, _>>()", s.code)
            }
            "into.groups" | "into.halves" => {
                let (kt, vt) = (self.f.arg(to, 0), self.f.arg(to, 1));
                let kind = self.container_ty(to);
                let head = kind.split('<').next().unwrap_or("").to_string();
                let groups = self.free_name("groups");
                let inner = if args.len() > 1 { args.last() } else { None };
                let (p, k) = self.over(&args[0], &s, true_lent(&s), Inline::Own);
                let _ = kt;
                let item = p.trim_start_matches('&').to_string();
                let item = if item == "_" { "it".to_string() } else { item };
                let p = if p == "_" { item.clone() } else { p };
                let elem = Items {
                    code: item.clone(),
                    elem: s.elem,
                    mode: s.mode,
                    temp: false,
                    pair: s.pair,
                    strs: s.strs,
                    parts: s.parts.clone(),
                };
                let halves = name == "into.halves";
                let sink = self.sink(&elem, &item, inner, vt);
                if let Some(sink) = &sink
                    && !halves
                {
                    self.names_used.insert(item.clone());
                    if let Some((lets, place)) = self.entry_by_equals(to, &groups, &k.code, &sink.empty) {
                        let add = (sink.add)(&place, &item);
                        return format!(
                            "{{\nlet mut {groups}: {kind} = {head}::new();\nfor {p} in {} {{\n{lets}{add};\n}}\n{groups}\n}}",
                            s.code
                        );
                    }
                }
                self.need_key(to);
                if let Some(sink) = sink {
                    let place = match sink.empty.as_str() {
                        "Default::default()" => format!("{groups}.entry({}).or_default()", k.code),
                        empty => format!("{groups}.entry({}).or_insert({empty})", k.code),
                    };
                    let empty = if sink.empty == "Default::default()" {
                        "Vec::new()".to_string()
                    } else {
                        sink.empty.clone()
                    };
                    let start = if halves {
                        format!("BTreeMap::from([(false, {empty}), (true, {empty})])")
                    } else {
                        format!("{head}::new()")
                    };
                    let add = (sink.add)(&place, &item);
                    return format!(
                        "{{\nlet mut {groups}: {kind} = {start};\nfor {p} in {} {{\n{add};\n}}\n{groups}\n}}",
                        s.code
                    );
                }
                // Anything else is made of each group once it is whole.
                let one = {
                    let t = s.elem;
                    let inner = self.ty_with(t, self.f.null(t));
                    match s.mode {
                        Mode::Own => inner,
                        _ => "_".to_string(),
                    }
                };
                let parts = Items {
                    code: "group.into_iter()".into(),
                    elem: s.elem,
                    mode: s.mode,
                    temp: false,
                    pair: s.pair,
                    strs: s.strs,
                    parts: s.parts.clone(),
                };
                let whole = self.collected(parts, inner.expect("lists have a sink"), vt);
                let start = if halves {
                    "BTreeMap::from([(false, Vec::new()), (true, Vec::new())])".to_string()
                } else {
                    format!("{head}::new()")
                };
                let key_ty = self.ty(kt);
                let place = format!("entry({}).or_default()", k.code);
                format!(
                    "{{\nlet mut {groups}: {head}<{key_ty}, Vec<{one}>> = {start};\nfor {p} in {} {{\n{groups}.{place}.push({item});\n}}\n{groups}.into_iter().map(|(key, group)| (key, {whole})).collect::<{head}<_, _>>()\n}}",
                    s.code
                )
            }
            _ => self.error(format!("the collector {name}")),
        }
    }

    /// A map of what the pattern gives for each element, where the keys say what is equal.
    fn mapped_by_equals(
        &mut self,
        from: &str,
        (p, key, value): (&str, &str, &str),
        keeps: bool,
        to: Ty,
    ) -> String {
        let map = self.free_name("map");
        let line = match keeps {
            true => {
                let entry = self.entry_by_equals(to, &map, key, value);
                entry.map(|(lets, entry)| format!("{lets}{entry};"))
            }
            false => self.put_by_equals_of(to, &map, key, value),
        };
        let new = self.equal_container(true);
        format!(
            "{{\nlet mut {map} = {new}::new();\nfor {p} in {from} {{\n{}\n}}\n{map}\n}}",
            line.unwrap_or_default()
        )
    }

    /// How a set in a map takes one more element, where its elements say what is equal.
    fn added_by_equals(&mut self, to: Ty, item: &str) -> Option<Add> {
        let set = self.free_name("set");
        let (lets, add) = self.set_by_equals(to, &set, item)?;
        Some(Box::new(move |place, _| format!("let {set} = {place};\n{lets}{add}")))
    }

    /// One pattern for an element, and the key and the value that two functions make of it.
    fn key_and_value(&mut self, s: &Items, key: &Expr, value: &Expr, to: Ty) -> (String, String, String) {
        let mut one = |f: &Expr, i: usize| {
            let (p, v) = self.over(f, s, false, Inline::Own);
            let kept = self.f.arg(to, i);
            // One of the program's literals becomes a text of its own where the map has others.
            if *self.f.shape(v.ty) == Shape::Str && !self.f.dynamic(v.ty) && self.f.dynamic(kept) {
                let code = self.to_own(v.clone(), None, self.f.null(kept), true).0;
                return (p, Val { code, ..v });
            }
            (p, v)
        };
        let ((p, k), (q, v)) = (one(key, 0), one(value, 1));
        if p == q || q == "_" {
            return (p, k.code, v.code);
        }
        if p == "_" {
            return (q, k.code, v.code);
        }
        let (from, to) = (q.trim_start_matches('&'), p.trim_start_matches('&'));
        if s.pair {
            // Both take the entry apart, each what it needs.
            let parts = |x: &str| -> Vec<String> {
                x.trim_matches(['(', ')', '&']).split(", ").map(str::to_string).collect()
            };
            let (a, b) = (parts(&p), parts(&q));
            let pick = |i: usize| {
                if a.get(i).is_some_and(|x| x != "_") {
                    a[i].clone()
                } else {
                    b.get(i).cloned().unwrap_or("_".into())
                }
            };
            return (format!("({}, {})", pick(0), pick(1)), k.code, v.code);
        }
        (p.clone(), k.code, super::ops::replace_word(&v.code, from, to))
    }

    /// How a group takes one more element, where that is a step of its own.
    fn sink(&mut self, s: &Items, item: &str, inner: Option<&Expr>, to: Ty) -> Option<Sink> {
        let default = "Default::default()".to_string();
        let own = |g: &mut Self, s: &Items, t: Ty| -> String {
            // One element, as the collection keeps it.
            let elem = g.f.arg(t, 0);
            let v = Val {
                code: item.to_string(),
                prec: ATOM,
                mode: if s.mode == Mode::Own { Mode::Own } else { Mode::Ref },
                ty: s.elem,
                null: g.f.null(s.elem),
                boxed: false,
            };
            let (null, dynamic) = (g.f.null(elem), g.f.dynamic(elem));
            g.to_own(v, None, null, dynamic).0
        };
        let Some(inner) = inner else {
            let x = own(self, s, to);
            return Some(Sink { empty: default, add: Box::new(move |p, _| format!("{p}.push({x})")) });
        };
        let ExprKind::Op(name, args) = &inner.kind else { return None };
        match name.as_str() {
            "into.list" if !s.pair => {
                let x = own(self, s, to);
                Some(Sink { empty: default, add: Box::new(move |p, _| format!("{p}.push({x})")) })
            }
            "into.set" if !s.pair => {
                let x = own(self, s, to);
                if let Some(add) = self.added_by_equals(to, &x) {
                    return Some(Sink { empty: default, add });
                }
                self.need_key(to);
                Some(Sink { empty: default, add: Box::new(move |p, _| format!("{p}.insert({x})")) })
            }
            "into.count" => Some(Sink { empty: "0".into(), add: Box::new(|p, _| format!("*{p} += 1")) }),
            "into.sum" => {
                let (_, x) = self.renamed(&args[0], s, item);
                let float = matches!(self.f.shape(x.ty), Shape::Prim(Type::F32 | Type::F64));
                let zero = if float { "0.0" } else { "0" };
                Some(Sink { empty: zero.into(), add: Box::new(move |p, _| format!("*{p} += {}", x.code)) })
            }
            "into.mapping" => {
                let more = matches!(&args[1].kind, ExprKind::Op(n, _) if matches!(n.as_str(), "into.list" | "into.set"));
                if !more {
                    return None;
                }
                let (_, x) = self.renamed(&args[0], s, item);
                let set = matches!(&args[1].kind, ExprKind::Op(n, _) if n == "into.set");
                if set {
                    if let Some(add) = self.added_by_equals(to, &x.code) {
                        return Some(Sink { empty: default, add });
                    }
                    self.need_key(to);
                }
                let push = if set { "insert" } else { "push" };
                Some(Sink { empty: default, add: Box::new(move |p, _| format!("{p}.{push}({})", x.code)) })
            }
            _ => None,
        }
    }

    /// The function's value for the element that is called `item` here.
    fn renamed(&mut self, f: &Expr, s: &Items, item: &str) -> (String, Val) {
        let (p, mut v) = self.over(f, s, false, Inline::Own);
        if !s.pair {
            v.code = super::ops::replace_word(&v.code, p.trim_start_matches('&'), item);
        }
        (p, v)
    }
}

fn true_lent(_: &Items) -> bool {
    false
}

/// `reduce(0, Integer::sum)` is a sum.
fn simple_fold(f: &Expr, first: &Expr) -> Option<&'static str> {
    let mut start = first;
    while let ExprKind::Cast(inner) = &start.kind {
        start = inner;
    }
    match &start.kind {
        ExprKind::Int(0) if super::ops::adds(f) => Some("sum"),
        ExprKind::Int(1) if super::ops::joins(f, BinOp::Mul) => Some("product"),
        ExprKind::Float(x) if x.parse() == Ok(1.0) && super::ops::joins(f, BinOp::Mul) => Some("product"),
        _ => None,
    }
}

/// The numbers that `code` iterates over, as `f64`.
fn as_floats(code: String, elem: &Shape) -> String {
    match elem {
        Shape::Prim(Type::F64) => code,
        Shape::Prim(Type::I64) => format!("{code}.map(|n| n as f64)"),
        _ => format!("{code}.map(f64::from)"),
    }
}

/// The number above 0 that the function adds to what it is given, if it does only that.
fn counts_by(f: &Expr) -> Option<i64> {
    let ExprKind::Lambda { params, body, .. } = &f.kind else { return None };
    let [Stmt { kind: StmtKind::Return(Some(e)), .. }] = &body[..] else { return None };
    match &e.kind {
        ExprKind::Binary { op: BinOp::Add, l, r } => match (&l.kind, &r.kind) {
            (ExprKind::Local(n), ExprKind::Int(by)) if *n == params[0].name && *by > 0 => Some(*by),
            _ => None,
        },
        _ => None,
    }
}
