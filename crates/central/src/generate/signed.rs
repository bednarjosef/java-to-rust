//! What languages do whose positions count from either end, whose whole numbers round down and stop
//! the program at the end of their range, and whose texts are made of characters. Core names these
//! operations apart from those that count from the front only and round towards zero.

use super::exceptions::Fate;
use super::expr::*;
use super::ops::{Inline, Items, root};
use super::text::Piece;
use super::*;
use crate::positions::Numbers;

impl Gen<'_> {
    /// The failure that `op` raises, under Core's name for it.
    pub fn failure_of(&self, op: &str) -> String {
        if self.p.failures.contains_key(op) {
            return op.to_string();
        }
        crate::failures::raised_by(op).unwrap_or("Argument").to_string()
    }

    /// What the program says when `op` fails for `value`, as Rust code for a text.
    pub fn message_of(&mut self, op: &str, value: Option<&Expr>) -> Option<String> {
        let key = if self.p.messages.contains_key(op) { op.to_string() } else { self.failure_of(op) };
        let text = self.p.messages.get(&key)?.clone();
        // `{}` is the value as it stands in a container, `{text}` its text.
        let (before, after, quoted) = match (text.split_once("{}"), text.split_once("{text}")) {
            (Some((before, after)), _) => (before, after, true),
            (_, Some((before, after))) => (before, after, false),
            _ => return Some(super::text::literal(&text)),
        };
        let value = value?;
        if let (ExprKind::Str(says), "or_empty") = (&value.kind, op) {
            return Some(super::text::literal(says));
        }
        let mut pieces = vec![Piece::Text(before.to_string())];
        let v = self.val(value, false);
        pieces.extend(self.written(v, quoted));
        pieces.push(Piece::Text(after.to_string()));
        Some(self.code_of("format!", "", &pieces))
    }

    /// What `option` holds, or the failure of `op`.
    fn or_stop(&mut self, op: &str, option: &str, value: Option<&Expr>) -> String {
        let class = self.failure_class(&self.failure_of(op));
        let fate = self.fate(&class, false);
        let message = if fate == Fate::End { None } else { self.message_of(op, value) };
        self.or_failure(option.to_string(), fate, &class, message)
    }

    /// Whether something in the program can tell that `op` failed.
    fn told(&self, op: &str) -> bool {
        self.seen(&self.failure_of(op)).is_some()
    }

    /// Whether the position `i` counts from the start.
    fn forward(&self, i: &Expr) -> bool {
        self.natural(i) || !matches!(i.kind, ExprKind::Int(_)) && !self.f.positions.from_end(i)
    }

    /// The position in `base` that `i` names: one below 0 counts from the end.
    fn at(&mut self, i: &Expr, base: &str, len: Option<String>) -> String {
        if let ExprKind::Int(n) = i.kind
            && n < 0
        {
            return format!("{} - {}", len.unwrap_or_else(|| format!("{base}.len()")), -n);
        }
        if self.forward(i) {
            return self.index(i);
        }
        self.helpers.insert("place");
        let i = self.prim(i).0;
        format!("place({i}, {})", len.unwrap_or_else(|| format!("{base}.len()")))
    }

    /// The set or the map of type `ty` with these items.
    fn holding(&mut self, items: &[String], ty: Ty) -> Val {
        let kind = self.container_ty(ty);
        let kind = kind.split('<').next().unwrap_or("").to_string();
        let from = if kind.starts_with("Linked") { "from_iter" } else { "from" };
        self.made(format!("{kind}::{from}([{}])", items.join(", ")), ty)
    }

    /// The element of `list` at a position that may count from the end, to change it.
    fn pick_mut(&mut self, list: Val, i: &Expr) -> String {
        self.helpers.insert("pick_mut");
        let i = self.prim(i).0;
        format!("pick_mut({}, {i})", self.lend_mut(list))
    }

    /// The loan of a container, which can be in a pool.
    fn loan(&mut self, list: &Val) -> String {
        match list.mode {
            Mode::Place | Mode::Own => format!("&{}", tight(&list.code, list.prec, UNARY)),
            _ => self.adapt_ref(list, false),
        }
    }

    fn lend_mut(&mut self, list: Val) -> String {
        match list.mode {
            Mode::Place | Mode::Own if self.pooled_node(list.ty) => {
                format!("&mut {}", tight(&list.code, list.prec, UNARY))
            }
            _ => self.adapt_mut(list, false),
        }
    }

    /// The range that a slice takes of `len` things, as it stands between brackets.
    fn range(&mut self, from: &Expr, to: &Expr, len: &str) -> String {
        let least = |g: &mut Self, e: &Expr| -> Option<String> {
            match e.kind {
                ExprKind::Null => Some(String::new()),
                ExprKind::Int(0) => Some("0".into()),
                ExprKind::Int(n) if n < 0 => Some(format!("{len}.saturating_sub({})", -n)),
                _ if g.natural(e) => {
                    let i = g.index_code(e);
                    if i.0 == len {
                        return Some(i.0);
                    }
                    Some(format!("{len}.min({})", i.0))
                }
                _ => None,
            }
        };
        let one = matches!(from.kind, ExprKind::Null | ExprKind::Int(0)) || matches!(to.kind, ExprKind::Null);
        if one && let (Some(a), Some(b)) = (least(self, from), least(self, to)) {
            return format!("{}..{b}", if a == "0" { "" } else { &a });
        }
        self.helpers.insert("span");
        let end = |g: &mut Self, e: &Expr, none: &str| match e.kind {
            ExprKind::Null => none.to_string(),
            _ => g.prim(e).0,
        };
        let (a, b) = (end(self, from, "0"), end(self, to, "i64::MAX"));
        format!("span({a}, {b}, {len})")
    }

    /// Whether the operation names its first argument more than once: also for its length.
    fn looks_twice(&self, name: &str, args: &[Expr]) -> bool {
        let start = |e: &Expr| matches!(e.kind, ExprKind::Null | ExprKind::Int(0));
        let wide = |g: &Self| name.starts_with("str.") && g.f.wide(g.f.of(&args[0]));
        match name {
            "list.at" | "str.at" => !self.forward(&args[1]) && !wide(self),
            "list.slice" | "str.slice" => {
                !(start(&args[1]) && matches!(args[2].kind, ExprKind::Null)) && !wide(self)
            }
            "list.slice_by" | "str.slice_by" => true,
            _ => false,
        }
    }

    /// The operation on something that has to be worked out first.
    fn held(&mut self, e: &Expr, name: &str, args: &[Expr], top: bool) -> Val {
        let v = self.val(&args[0], false);
        let v = self.solid(v, false);
        let v = self.collected_as(v);
        let ty = self.f.of(e);
        let own = v.mode == Mode::Own;
        // The first or the last elements of a list that nobody else has.
        if name == "list.slice" && own && !self.pooled_node(v.ty) && !self.pooled_node(ty) {
            let start = matches!(args[1].kind, ExprKind::Null | ExprKind::Int(0));
            let taken = match (&args[1], &args[2]) {
                (_, to) if start && self.natural(to) => Some(format!("take({})", self.index(to))),
                (from, Expr { kind: ExprKind::Null, .. }) if self.natural(from) => {
                    Some(format!("skip({})", self.index(from)))
                }
                _ => None,
            };
            if let Some(taken) = taken {
                let items = match v.code.strip_suffix(".collect::<Vec<_>>()") {
                    Some(items) => items.to_string(),
                    None => format!("{}.into_iter()", tight(&v.code, v.prec, ATOM)),
                };
                return self.own_val(format!("{items}.{taken}.collect::<Vec<_>>()"), ATOM, ty);
            }
        }
        let rust = self.free_name(if name.starts_with("str") { "text" } else { "items" });
        self.names_used.insert(rust.clone());
        let code = if own { v.code.clone() } else { self.adapt_ref(&v, false) };
        let key = format!("{rust}#held");
        let mode = if own { Mode::Own } else { Mode::Ref };
        self.locals.insert(key.clone(), Local { declared: true, ..Local::new(&rust, mode, v.ty) });
        let mut args = args.to_vec();
        args[0].kind = ExprKind::Local(key.clone());
        self.top = top;
        let found = self.op(e, name, &args, false);
        self.locals.remove(&key);
        let null = found.null;
        let (made, _) = self.to_own(found, None, null, self.f.dynamic(ty));
        Val { null, ..self.own_val(format!("{{ let {rust} = {code}; {made} }}"), BLOCK, ty) }
    }

    /// A text to look into, as a place.
    fn text_place(&mut self, e: &Expr) -> (String, String, bool) {
        let v = self.val(e, false);
        let v = self.solid(v, false);
        let base = tight(&v.code, v.prec, ATOM);
        (base, self.text_ref(&v), self.f.wide(self.f.of(e)))
    }

    /// The operation, if it is one of these.
    #[allow(clippy::too_many_lines)]
    pub fn signed(&mut self, e: &Expr, name: &str, args: &[Expr], write: bool, top: bool) -> Option<Val> {
        let ty = self.f.of(e);
        if !write && self.looks_twice(name, args) && !settled(&args[0]) {
            return Some(self.held(e, name, args, top));
        }
        macro_rules! out {
            ($($code:tt)*) => {{ let code = format!($($code)*); self.own_val(code, ATOM, ty) }};
        }
        macro_rules! number {
            ($i:expr) => {{
                let v = self.prim(&args[$i]);
                tight(&with_type(&v.0), v.1, ATOM)
            }};
        }
        let another = |name: &str, args: &[Expr]| Expr {
            kind: ExprKind::Op(name.to_string(), args.to_vec()),
            ..e.clone()
        };
        Some(match name {
            // ---- lists
            "list.with" | "set.with" => {
                let elem = self.f.arg(ty, 0);
                let mut items: Vec<String> = args.iter().map(|a| self.own(a, elem)).collect();
                // Each closure has a type of its own: the first says what they have in common.
                if *self.f.shape(elem) == Shape::Fn && items.len() > 1 {
                    items[0] = super::given::as_type(&items[0], &self.ty(elem));
                }
                if name == "list.with" {
                    return Some(self.made(format!("vec![{}]", items.join(", ")), ty));
                }
                self.need_key(ty);
                self.holding(&items, ty)
            }
            // A list that is kept in the order of a heap: its first item is the least.
            "list.heap_push" | "list.heap_pop" | "list.heap_make" => {
                self.helpers.insert("heap_list");
                let elem = self.f.arg(self.f.of(&args[0]), 0);
                if self.ordered_objects(elem) {
                    self.need(elem, "Ord", 0);
                } else if self.partly_ordered(elem).is_none() {
                    let code = self.error("a heap of objects with an order of their own");
                    return Some(self.own_val(code, ATOM, ty));
                }
                let x = args.get(1).map(|x| self.own(x, elem));
                let v = self.container(&args[0], true);
                let list = self.lend_mut(v);
                match x {
                    Some(x) if mentions(&x, root(&list)) => {
                        let item = self.free_name("item");
                        self.own_val(format!("{{ let {item} = {x}; heap_push({list}, {item}); }}"), BLOCK, ty)
                    }
                    Some(x) => out!("heap_push({list}, {x})"),
                    None if name == "list.heap_make" => out!("heap_make({list})"),
                    None => {
                        let code = self.or_stop(name, &format!("heap_pop({list})"), None);
                        Val { null: self.f.null(elem), ..self.own_val(code, ATOM, elem) }
                    }
                }
            }
            "list.at" => {
                let v = self.container(&args[0], write);
                let elem = self.f.arg(v.ty, 0);
                let base = tight(&v.code, v.prec, ATOM);
                let null = self.f.null(elem);
                if self.told(name) {
                    let i = self.at(&args[1], &base, None);
                    let get = if write { "get_mut" } else { "get" };
                    let code = self.or_stop(name, &format!("{base}.{get}({i})"), None);
                    if self.is_copy(elem) && !write {
                        return Some(Val { null, ..self.own_val(format!("*{code}"), UNARY, elem) });
                    }
                    let mode = if null || self.is_copy(elem) {
                        return Some(Val {
                            code: format!("*{code}"),
                            prec: UNARY,
                            mode: Mode::Place,
                            ty: elem,
                            null,
                            boxed: false,
                        });
                    } else if write {
                        Mode::Mut
                    } else {
                        Mode::Ref
                    };
                    return Some(Val { code, prec: ATOM, mode, ty: elem, null, boxed: false });
                }
                self.panics = true;
                // What is made here is looked into once.
                if base.contains('(') && !write && !self.forward(&args[1]) {
                    self.helpers.insert("pick");
                    let i = self.prim(&args[1]).0;
                    let list = self.loan(&v);
                    let copy = self.is_copy(elem);
                    return Some(Val {
                        code: format!("{}pick({list}, {i})", if copy { "*" } else { "" }),
                        prec: if copy { UNARY } else { ATOM },
                        mode: if copy { Mode::Own } else { Mode::Ref },
                        ty: elem,
                        null,
                        boxed: false,
                    });
                }
                // The length cannot be read while the list is lent out to be changed.
                if write && !self.forward(&args[1]) && !matches!(args[1].kind, ExprKind::Int(_)) {
                    let code = self.pick_mut(v, &args[1]);
                    let copy = self.is_copy(elem);
                    return Some(Val {
                        code: format!("{}{code}", if copy { "*" } else { "" }),
                        prec: if copy { UNARY } else { ATOM },
                        mode: if copy { Mode::Place } else { Mode::Mut },
                        ty: elem,
                        null,
                        boxed: false,
                    });
                }
                let i = self.at(&args[1], &base, None);
                Val {
                    code: format!("{base}[{i}]"),
                    prec: ATOM,
                    mode: Mode::Place,
                    ty: elem,
                    null,
                    boxed: false,
                }
            }
            "list.put" => {
                let t = self.f.of(&args[0]);
                let elem = self.f.arg(t, 0);
                let x = self.own(&args[2], elem);
                let v = self.container(&args[0], true);
                let base = tight(&v.code, v.prec, ATOM);
                let i = self.at(&args[1], &base, None);
                if self.told(name) {
                    let found = self.or_stop(name, &format!("{base}.get_mut({i})"), None);
                    return Some(self.own_val(format!("*{found} = {x}"), 30, ty));
                }
                self.panics = true;
                if i.contains("place(") {
                    let code = self.pick_mut(v, &args[1]);
                    return Some(self.own_val(format!("*{code} = {x}"), 30, ty));
                }
                let last = matches!(args[1].kind, ExprKind::Int(-1)) && *self.f.shape(t) == Shape::List;
                if last {
                    return Some(self.own_val(format!("*{base}.last_mut().unwrap() = {x}"), 30, ty));
                }
                if super::expr::conflicts(&format!("{base}["), &i) {
                    let at = self.free_name("at");
                    let code = format!("{{ let {at} = {i}; {base}[{at}] = {x}; }}");
                    return Some(self.own_val(code, BLOCK, ty));
                }
                self.own_val(format!("{base}[{i}] = {x}"), 30, ty)
            }
            "list.slice" => {
                let v = self.container(&args[0], write);
                let base = tight(&v.code, v.prec, ATOM);
                let range = self.range(&args[1], &args[2], &format!("{base}.len()"));
                if self.pooled_node(ty) {
                    let (from, to) = (self.f.arg(v.ty, 0), self.f.arg(ty, 0));
                    let copied =
                        self.owned_items(Items { mode: Mode::Ref, ..Items::own(String::new(), from) }, to);
                    let code = if self.is_copy(to) {
                        format!("{base}[{range}].to_vec()")
                    } else {
                        format!("{base}[{range}].iter(){copied}.collect::<Vec<_>>()")
                    };
                    return Some(self.made(code, ty));
                }
                Val {
                    code: format!("&{base}[{range}]"),
                    prec: UNARY,
                    mode: Mode::Ref,
                    ..self.own_val("", ATOM, v.ty)
                }
            }
            "list.slice_by" | "str.slice_by" => {
                let ends: Vec<String> = [(1, "0"), (2, "i64::MAX")]
                    .map(|(i, none)| match args[i].kind {
                        ExprKind::Null => none.to_string(),
                        _ => self.prim(&args[i]).0,
                    })
                    .to_vec();
                let by = self.index(&args[3]);
                if name.starts_with("str") {
                    let (base, _, wide) = self.text_place(&args[0]);
                    let len = if wide { format!("{base}.chars().count()") } else { format!("{base}.len()") };
                    self.helpers.insert("span");
                    return Some(out!(
                        "{{ let part = span({}, {}, {len}); {base}.chars().skip(part.start).take(part.len()).step_by({by}).collect::<String>() }}",
                        ends[0],
                        ends[1]
                    ));
                }
                let v = self.container(&args[0], false);
                let base = tight(&v.code, v.prec, ATOM);
                self.helpers.insert("span");
                let elem = self.f.arg(v.ty, 0);
                let items = Items { mode: Mode::Ref, ..Items::own(String::new(), elem) };
                let to = self.f.arg(ty, 0);
                let copied = self.owned_items(items, to);
                let code = format!(
                    "{base}[span({}, {}, {base}.len())].iter().step_by({by}){copied}.collect::<Vec<_>>()",
                    ends[0], ends[1]
                );
                self.made(code, ty)
            }
            "list.backwards" => {
                let again = another("list.reversed", args);
                let ExprKind::Op(_, args) = &again.kind else { unreachable!("made above") };
                self.op(&again, "list.reversed", args, false)
            }
            "list.repeated" => {
                let from = self.stream_of(&args[0]);
                let elem = self.f.arg(ty, 0);
                let n = self.index(&args[1]);
                if from.mode == Mode::Own && !self.is_copy(from.elem) {
                    let code = self.owned_items(from, elem);
                    return Some(self.made(format!("vec![{code}.collect::<Vec<_>>(); {n}].concat()"), ty));
                }
                let list = self.container(&args[0], false);
                let list = self.loan(&list);
                self.made(format!("vec![{list}; {n}].concat()"), ty)
            }
            "list.joined" => {
                let elem = self.f.arg(ty, 0);
                let (a, b) = (self.stream_of(&args[0]), self.stream_of(&args[1]));
                let (a, b) = (self.owned_items(a, elem), self.owned_items(b, elem));
                let b = b.strip_suffix(".into_iter()").map_or(b.clone(), str::to_string);
                // What joins more than two goes on where the last one ended, and a list that is written
                // here needs no heap.
                let a = match a.strip_suffix(".collect::<Vec<_>>().into_iter()") {
                    // What its functions do, they still do before the rest.
                    Some(a) if !mentions(a, "world") && !a.contains('!') => a.to_string(),
                    _ => a,
                };
                let written = |code: String, end: &str| match code.strip_prefix("vec!") {
                    Some(list) if one_list(list.strip_suffix(end).unwrap_or(list)) => list.to_string(),
                    _ => code,
                };
                let (a, b) = (written(a, ".into_iter()"), written(b, ""));
                self.made(format!("{a}.chain({b}).collect::<Vec<_>>()"), ty)
            }
            "list.take_last" => {
                let v = self.container(&args[0], true);
                let elem = self.f.arg(v.ty, 0);
                let code = format!("{}.pop()", tight(&v.code, v.prec, ATOM));
                if top && !self.told(name) {
                    self.panics = true;
                }
                let code = self.or_stop(name, &code, None);
                Val { null: self.f.null(elem), ..self.own_val(code, ATOM, elem) }
            }
            "list.take_at" => {
                let v = self.container(&args[0], true);
                let elem = self.f.arg(v.ty, 0);
                let base = tight(&v.code, v.prec, ATOM);
                let i = self.at(&args[1], &base, None);
                let null = self.f.null(elem);
                if self.told(name) {
                    let at = self.free_name("i");
                    let found = format!(
                        "Some({i}).filter(|{at}| *{at} < {base}.len()).map(|{at}| {base}.remove({at}))"
                    );
                    let code = self.or_stop(name, &found, None);
                    return Some(Val { null, ..self.own_val(code, ATOM, elem) });
                }
                self.panics = true;
                Val { null, ..self.own_val(format!("{base}.remove({i})"), ATOM, elem) }
            }
            "list.insert_near" => {
                let t = self.f.of(&args[0]);
                let elem = self.f.arg(t, 0);
                let x = self.own(&args[2], elem);
                let v = self.container(&args[0], true);
                let base = tight(&v.code, v.prec, ATOM);
                let i = if let ExprKind::Int(0) = args[1].kind {
                    "0".to_string()
                } else {
                    self.helpers.insert("span");
                    let i = self.prim(&args[1]).0;
                    format!("span({i}, i64::MAX, {base}.len()).start")
                };
                if mentions(&x, root(&base)) || i != "0" {
                    let at = self.free_name("i");
                    return Some(self.own_val(
                        format!("{{ let ({at}, item) = ({i}, {x}); {base}.insert({at}, item); }}"),
                        BLOCK,
                        ty,
                    ));
                }
                out!("{base}.insert({i}, {x})")
            }
            "list.take_out" => {
                let v = self.container(&args[0], true);
                let base = tight(&v.code, v.prec, ATOM);
                let elem = self.f.arg(v.ty, 0);
                let test = self.equals_element(&args[1], elem);
                let i = self.or_stop(name, &format!("{base}.iter().position({test})"), Some(&args[1]));
                let at = self.free_name("i");
                self.own_val(format!("{{ let {at} = {i}; {base}.remove({at}); }}"), BLOCK, ty)
            }
            "list.place_of" => {
                let v = self.container(&args[0], false);
                let elem = self.f.arg(v.ty, 0);
                let test = self.equals_element(&args[1], elem);
                let found = format!("{}.iter().position({test})", tight(&v.code, v.prec, ATOM));
                let code = self.or_stop(name, &found, Some(&args[1]));
                self.own_val(format!("{code} as i64"), AS, ty)
            }
            "str.place_of" => {
                let wide = self.f.wide(self.f.of(&args[0]));
                let base = self.text_of(&args[0]);
                let base = tight(&base, if base.starts_with('&') { UNARY } else { ATOM }, ATOM);
                let x = self.needle(&args[1]);
                let code = self.or_stop(name, &format!("{base}.find({x})"), Some(&args[1]));
                if wide {
                    let (at, chars) = (self.free_name("at"), "chars().count() as i64");
                    let code = format!("{{ let {at} = {code}; {base}[..{at}].{chars} }}");
                    return Some(self.own_val(code, BLOCK, ty));
                }
                self.own_val(format!("{code} as i64"), AS, ty)
            }
            "list.swap_at" => {
                let v = self.container(&args[0], true);
                let base = tight(&v.code, v.prec, ATOM);
                let (i, j) = (self.at(&args[1], &base, None), self.at(&args[2], &base, None));
                self.panics = true;
                if [&i, &j].iter().any(|i| conflicts(&base, i)) {
                    let (a, b) = (self.free_name("i"), self.free_name("j"));
                    return Some(self.own_val(
                        format!("{{ let ({a}, {b}) = ({i}, {j}); {base}.swap({a}, {b}); }}"),
                        BLOCK,
                        ty,
                    ));
                }
                out!("{base}.swap({i}, {j})")
            }
            // ---- maps and sets
            "map.at" => {
                let v = self.container(&args[0], write);
                self.need_key(v.ty);
                let vt = self.f.arg(v.ty, 1);
                let k = self.look(&args[1], self.f.arg(v.ty, 0));
                let base = tight(&v.code, v.prec, ATOM);
                let null = self.f.null(vt);
                if !write && !self.told(name) && self.map_kind(v.ty) != MapKind::Linked {
                    self.panics = true;
                    return Some(Val {
                        code: format!("{base}[{k}]"),
                        prec: ATOM,
                        mode: Mode::Place,
                        ty: vt,
                        null,
                        boxed: false,
                    });
                }
                let get = if write { "get_mut" } else { "get" };
                let code = self.or_stop(name, &format!("{base}.{get}({k})"), Some(&args[1]));
                if self.is_copy(vt) || null {
                    let mode = if write || !self.is_copy(vt) { Mode::Place } else { Mode::Own };
                    return Some(Val { mode, null, ..self.own_val(format!("*{code}"), UNARY, vt) });
                }
                Val { mode: if write { Mode::Mut } else { Mode::Ref }, ..self.own_val(code, ATOM, vt) }
            }
            "map.take" => {
                let v = self.container(&args[0], true);
                self.need_key(v.ty);
                let vt = self.f.arg(v.ty, 1);
                let k = self.look(&args[1], self.f.arg(v.ty, 0));
                let code = format!("{}.remove({k})", tight(&v.code, v.prec, ATOM));
                let code = self.or_stop(name, &code, Some(&args[1]));
                Val { null: self.f.null(vt), ..self.own_val(code, ATOM, vt) }
            }
            "map.linked_of" => {
                self.need_key(ty);
                let (k, v) = (self.f.arg(ty, 0), self.f.arg(ty, 1));
                let pairs: Vec<String> = args
                    .chunks(2)
                    .map(|p| format!("({}, {})", self.own(&p[0], k), self.own(&p[1], v)))
                    .collect();
                self.holding(&pairs, ty)
            }
            "set.common" | "set.union" | "set.without" | "set.either" => {
                let how = match name {
                    "set.common" => "intersection",
                    "set.union" => "union",
                    "set.without" => "difference",
                    _ => "symmetric_difference",
                };
                let elem = self.f.arg(ty, 0);
                let (a, b) = (self.container(&args[0], false), self.container(&args[1], false));
                self.need_key(a.ty);
                self.need_key(b.ty);
                self.need_key(ty);
                let b = self.loan(&b);
                let items = Items {
                    mode: Mode::Ref,
                    ..Items::own(format!("{}.{how}({b})", tight(&a.code, a.prec, ATOM)), a.ty)
                };
                let items = Items { elem: self.f.arg(a.ty, 0), ..items };
                let code = self.owned_items(items, elem);
                let kind = self.container_ty(ty);
                let kind = kind.split('<').next().unwrap_or("").to_string();
                self.made(format!("{code}.collect::<{kind}<_>>()"), ty)
            }
            "set.within" | "set.apart" => {
                let (a, b) = (self.container(&args[0], false), self.container(&args[1], false));
                self.need_key(a.ty);
                self.need_key(b.ty);
                let b = self.loan(&b);
                let how = if name == "set.within" { "is_subset" } else { "is_disjoint" };
                out!("{}.{how}({b})", tight(&a.code, a.prec, ATOM))
            }
            "set.take_out" => {
                let v = self.container(&args[0], true);
                self.need_key(v.ty);
                let elem = self.f.arg(v.ty, 0);
                let k = self.look(&args[1], elem);
                let code = format!("{}.take({k})", tight(&v.code, v.prec, ATOM));
                let code = self.or_stop(name, &code, Some(&args[1]));
                self.own_val(code, ATOM, ty)
            }
            // ---- tuples
            "tuple.new" => {
                let parts: Vec<String> = args
                    .iter()
                    .enumerate()
                    .map(|(i, a)| {
                        let t = self.f.arg(ty, i);
                        self.own(a, t)
                    })
                    .collect();
                if let [one] = &parts[..] { out!("({one},)") } else { out!("({})", parts.join(", ")) }
            }
            "tuple.get" => {
                let ExprKind::Int(i) = args[1].kind else { return None };
                let i = usize::try_from(i).ok()?;
                if let Some(l) = self.part_local(&args[0], i) {
                    return Some(self.local_val(&l));
                }
                if let ExprKind::Op(made, parts) = &args[0].kind
                    && made == "tuple.new"
                {
                    return Some(self.val(&parts[i], write));
                }
                let v = self.val(&args[0], write);
                let v = self.solid(v, write);
                let t = self.f.arg(v.ty, i);
                let code = format!("{}.{i}", tight(&v.code, v.prec, ATOM));
                let mode = if v.mode == Mode::Own { Mode::Own } else { Mode::Place };
                Val { mode, null: self.f.null(t), ..self.own_val(code, ATOM, t) }
            }
            // ---- texts
            "str.at" => {
                let value = |g: &Self, code: String, prec: u8| {
                    if e.ty == Type::Char {
                        g.own_val(code, prec, ty)
                    } else {
                        g.own_val(format!("{}.to_string()", tight(&code, prec, ATOM)), ATOM, ty)
                    }
                };
                if let Some((_, _, c)) = self.chars.iter().rev().find(|(t, i, _)| {
                    same_place(t, &args[0]) && matches!(&args[1].kind, ExprKind::Local(n) if n == i)
                }) {
                    let c = self.local_val(&c.clone());
                    return Some(if e.ty == Type::Char { c } else { value(self, c.code, c.prec) });
                }
                let (base, lent, wide) = self.text_place(&args[0]);
                if wide {
                    self.helpers.insert("letter");
                    let i = self.prim(&args[1]).0;
                    let code = self.or_stop(name, &format!("letter({lent}, {i})"), None);
                    return Some(value(self, code, ATOM));
                }
                let i = self.at(&args[1], &base, None);
                if self.told(name) {
                    let code = self.or_stop(name, &format!("{base}.as_bytes().get({i})"), None);
                    return Some(value(self, format!("*{code} as char"), AS));
                }
                self.panics = true;
                value(self, format!("{base}.as_bytes()[{i}] as char"), AS)
            }
            "str.slice" => {
                let (base, lent, wide) = self.text_place(&args[0]);
                if wide {
                    self.helpers.insert("letters");
                    let end = |g: &mut Self, e: &Expr, none: &str| match e.kind {
                        ExprKind::Null => none.to_string(),
                        _ => g.prim(e).0,
                    };
                    let (a, b) = (end(self, &args[1], "0"), end(self, &args[2], "i64::MAX"));
                    return Some(Val { mode: Mode::Ref, ..out!("letters({lent}, {a}, {b})") });
                }
                let range = self.range(&args[1], &args[2], &format!("{base}.len()"));
                Val { mode: Mode::Ref, prec: UNARY, ..out!("&{base}[{range}]") }
            }
            "str.backwards" => {
                let (base, ..) = self.text_place(&args[0]);
                out!("{base}.chars().rev().collect::<String>()")
            }
            "str.strip_start" | "str.strip_end" if args.len() == 1 => {
                let (base, ..) = self.text_place(&args[0]);
                Val { mode: Mode::Ref, ..out!("{base}.trim_{}()", &name[10..]) }
            }
            "str.strip" | "str.strip_start" | "str.strip_end" if args.len() == 2 => {
                let (base, ..) = self.text_place(&args[0]);
                let how = match name {
                    "str.strip" => "trim_matches",
                    "str.strip_start" => "trim_start_matches",
                    _ => "trim_end_matches",
                };
                let set = match &args[1].kind {
                    ExprKind::Str(s) if s.chars().count() == 1 => self.needle(&args[1]),
                    ExprKind::Str(s) => {
                        let all: Vec<String> =
                            s.chars().map(|c| format!("'{}'", super::text::escape_char(c))).collect();
                        format!("[{}]", all.join(", "))
                    }
                    _ if args[1].ty == Type::Char => self.prim(&args[1]).0,
                    _ => {
                        let set = self.text_place(&args[1]).0;
                        format!("|c| {set}.contains(c)")
                    }
                };
                Val { mode: Mode::Ref, ..out!("{base}.{how}({set})") }
            }
            "str.occurrences" => {
                let (base, ..) = self.text_place(&args[0]);
                let x = self.needle(&args[1]);
                self.own_val(format!("{base}.matches({x}).count() as i64"), AS, ty)
            }
            "str.words" | "str.split_all" | "str.lines" | "str.lines_whole" | "sys.args"
                if matches!(e.ty, Type::List(_)) =>
            {
                let s = self.stream(e);
                let elem = self.f.arg(ty, 0);
                let code = self.owned_items(s, elem);
                self.made(format!("{code}.collect::<Vec<_>>()"), ty)
            }
            "str.zero_filled" => {
                let (_, lent, _) = self.text_place(&args[0]);
                self.helpers.insert("zero_filled");
                out!("zero_filled({lent}, {})", self.index(&args[1]))
            }
            "str.title" | "str.capitalized" => {
                let (_, lent, _) = self.text_place(&args[0]);
                let helper = if name == "str.title" { "title_case" } else { "capitalized" };
                self.helpers.insert(helper);
                out!("{helper}({lent})")
            }
            "text.laid_out" => {
                let mut pieces = Vec::new();
                self.laid_out(args, &mut pieces);
                let code = self.code_of("format!", "", &pieces);
                out!("{code}")
            }
            "literal" => {
                let v = self.val(&args[0], false);
                let pieces = self.written(v, true);
                let code = self.code_of("format!", "", &pieces);
                out!("{code}")
            }
            "char.of_code" => {
                let code = match &args[0].kind {
                    ExprKind::Int(n) if u32::try_from(*n).ok().and_then(char::from_u32).is_some() => {
                        let c = char::from_u32(*n as u32).expect("checked");
                        format!("'{}'", super::text::escape_char(c))
                    }
                    _ => {
                        let small = self.most(&args[0]).is_some_and(|n| n < 256);
                        let n = self.prim(&args[0]);
                        if small && e.ty == Type::Char {
                            return Some(self.own_val(
                                format!("{} as u8 as char", tight(&n.0, n.1, AS)),
                                AS,
                                ty,
                            ));
                        }
                        self.panics = true;
                        format!("char::from_u32({} as u32).unwrap()", tight(&n.0, n.1, AS))
                    }
                };
                if e.ty == Type::Char { out!("{code}") } else { out!("{code}.to_string()") }
            }
            // ---- whole numbers
            "math.floor_div" | "math.floor_mod" => {
                let div = name == "math.floor_div";
                let float = args[0].ty.is_float();
                // Two numbers of different sizes are both taken as the larger one.
                let mixed = args[0].ty != args[1].ty && args.iter().any(|a| a.ty == Type::I64);
                let widened = |of: &Expr, code: (String, u8)| {
                    if mixed && of.ty != Type::I64 && !matches!(of.kind, ExprKind::Int(_)) {
                        (format!("{} as i64", tight(&code.0, code.1, AS)), AS)
                    } else {
                        code
                    }
                };
                let at = if mixed { &Type::I64 } else { &args[0].ty };
                let narrowed = |g: &Self, code: String, prec: u8| {
                    if mixed && e.ty == Type::I32 {
                        g.own_val(format!("{} as i32", tight(&code, prec, AS)), AS, ty)
                    } else {
                        g.own_val(code, prec, ty)
                    }
                };
                let a = self.prim(&args[0]);
                let a = widened(&args[0], a);
                let (l, a) = (tight(&a.0, a.1, 80), tight(&typed(&a.0, at), a.1, ATOM));
                let b = self.prim(&args[1]);
                let b = widened(&args[1], b);
                let r = self.divisor(name, &args[1], b);
                if float && div {
                    return Some(out!("({} / {}).floor()", with_type(&l), tight(&r.0, r.1, 81)));
                }
                if !float && self.natural(&args[0]) && self.natural(&args[1]) {
                    let sign = if div { "/" } else { "%" };
                    return Some(narrowed(self, format!("{l} {sign} {}", tight(&r.0, r.1, 81)), 80));
                }
                let positive = match &args[1].kind {
                    ExprKind::Int(n) => *n > 0,
                    ExprKind::Float(x) => x.parse::<f64>().is_ok_and(|x| x > 0.0),
                    _ => !float && self.natural(&args[1]),
                };
                if positive {
                    let how = if div { "div" } else { "rem" };
                    return Some(narrowed(self, format!("{a}.{how}_euclid({})", r.0), ATOM));
                }
                let helper = match (float, div) {
                    (true, _) => "floor_mod_f64",
                    (_, true) => "floor_div",
                    _ => "floor_mod",
                };
                self.helpers.insert(helper);
                let a = self.prim(&args[0]);
                let a = widened(&args[0], a);
                narrowed(self, format!("{helper}({}, {})", a.0, r.0), ATOM)
            }
            "int.power" => {
                self.panics = true;
                let to = match args[1].kind {
                    ExprKind::Int(n) => n.to_string(),
                    _ => format!("{} as u32", number!(1)),
                };
                out!("{}.pow({to})", number!(0))
            }
            "int.power_mod" => {
                self.helpers.insert("power_mod");
                self.panics = true;
                let n: Vec<String> = args.iter().map(|a| self.prim(a).0).collect();
                out!("power_mod({})", n.join(", "))
            }
            "int.root" => out!("{}.isqrt()", number!(0)),
            "int.gcd" => {
                self.helpers.insert("gcd");
                out!("common_divisor({}, {})", self.prim(&args[0]).0, self.prim(&args[1]).0)
            }
            // ---- floating point
            "float.quotient" | "int.quotient" => {
                let (a, b) = (self.prim(&args[0]), self.prim(&args[1]));
                let b = self.divisor(name, &args[1], b);
                self.own_val(format!("{} / {}", tight(&a.0, a.1, 80), tight(&b.0, b.1, 81)), 80, ty)
            }
            "float.in_domain" => {
                let ExprKind::Str(function) = &args[0].kind else { return None };
                let how = match function.as_str() {
                    "log" => "ln",
                    f => f,
                };
                if self.told(name) {
                    let least = if function == "sqrt" { ">=" } else { ">" };
                    let x = self.prim(&args[1]).0;
                    let code = self.or_stop(name, &format!("Some({x}).filter(|x| *x {least} 0.0)"), None);
                    return Some(out!("{code}.{how}()"));
                }
                out!("{}.{how}()", number!(1))
            }
            "list.partition_point" => {
                let v = self.container(&args[0], false);
                let elem = self.f.arg(v.ty, 0);
                let base = tight(v.code.strip_prefix('&').unwrap_or(&v.code), v.prec, ATOM);
                let (p, test) = self.inline(&args[1], &[(elem, Mode::Ref)], false, Inline::Own);
                self.own_val(format!("{base}.partition_point(|{p}| {}) as i64", test.code), AS, ty)
            }
            "args.parse" => {
                let code = self.command_op(name, args);
                self.own_val(code, ATOM, ty)
            }
            "args.value" => {
                let code = self.command_op(name, args);
                let null = self.f.null(ty);
                Val { mode: Mode::Place, null, ..self.own_val(code, ATOM, ty) }
            }
            "sys.arg" => {
                let i = self.index(&args[0]);
                let code = self.or_stop(name, &format!("std::env::args().nth({i})"), None);
                self.own_val(code, ATOM, ty)
            }
            "sys.arg_count" => self.own_val("std::env::args().len() as i64", AS, ty),
            // ---- streams, and what may be missing
            "or_else" => {
                let v = self.val(&args[0], false);
                self.or_else(v, &args[1], ty, write, top)
            }
            "or_empty" => {
                let v = self.val_there(&args[0], false);
                let option = tight(&v.code, v.prec, ATOM);
                let code = self.or_stop(name, &option, Some(&args[1]));
                Val { code, prec: ATOM, null: false, ..v }
            }
            _ => return None,
        })
    }

    /// Whether these are objects that have an order of their own, which Rust's operators can have.
    fn ordered_objects(&self, t: Ty) -> bool {
        let Shape::Class(c) = self.f.shape(t) else { return false };
        !self.f.null(t)
            && !self.pooled(c)
            && self.family(c).members.iter().any(|m| self.p.implementation(m, "compareTo/1").is_some())
    }

    /// Whether Rust's own order of the type is that of the program, and whether any two values have
    /// one: numbers with a fraction may not.
    pub fn partly_ordered(&self, t: Ty) -> Option<bool> {
        let n = self.f.node(t);
        if self.f.null(t) || self.pooled_node(t) {
            return None;
        }
        match &n.shape {
            Shape::Prim(Type::F32 | Type::F64) => Some(false),
            Shape::Prim(_) | Shape::Str => Some(true),
            Shape::List | Shape::Entry => {
                n.args.iter().map(|a| self.partly_ordered(*a)).try_fold(true, |all, a| a.map(|a| all && a))
            }
            _ => None,
        }
    }

    /// `b`, the value of `e`, as the divisor of `op`. Only where something can tell that it is 0 is
    /// that said: Rust's division of whole numbers stops there by itself.
    fn divisor(&mut self, op: &str, e: &Expr, b: (String, u8)) -> (String, u8) {
        let known = match &e.kind {
            ExprKind::Int(n) => *n != 0,
            ExprKind::Float(x) => x.parse::<f64>().is_ok_and(|x| x != 0.0),
            _ => false,
        };
        if known || !self.told(op) {
            self.panics |= !known && !e.ty.is_float();
            return b;
        }
        let zero = if e.ty.is_float() { "0.0" } else { "0" };
        let code = self.or_stop(op, &format!("Some({}).filter(|n| *n != {zero})", b.0), None);
        (code, ATOM)
    }

    /// `f"{x:>10.2f}"` and its kin.
    pub fn laid_out(&mut self, args: &[Expr], out: &mut Vec<Piece>) {
        let word = |e: &Expr| if let ExprKind::Str(s) = &e.kind { s.clone() } else { String::new() };
        let (fill, align, flags, kind) = (word(&args[1]), word(&args[2]), word(&args[3]), word(&args[6]));
        let float = args[0].ty.is_float();
        let mut size = |g: &mut Self, e: &Expr, name: &str| -> Option<String> {
            match &e.kind {
                ExprKind::Null => None,
                ExprKind::Int(n) => Some(n.to_string()),
                _ => {
                    let n = g.index(e);
                    if super::ops::is_name(&n) {
                        return Some(format!("{n}$"));
                    }
                    out.push(Piece::Named(name.to_string(), n));
                    Some(format!("{name}$"))
                }
            }
        };
        let width = size(self, &args[4], "width");
        let places = size(self, &args[5], "places");
        let mut code = match self.val(&args[0], false) {
            v if self.is_text(v.ty) => {
                let v = self.solid(v, false);
                v.code
            }
            v => v.code,
        };
        let mut spec_places = places.map(|p| format!(".{p}")).unwrap_or_default();
        let mut after = String::new();
        let (plus, zero, commas) = (flags.contains('+'), flags.contains('0'), flags.contains(','));
        let mut letter = String::new();
        match (float, kind.as_str()) {
            (true, "") => letter = "?".into(),
            (true, "e" | "g") => {
                let digits = spec_places.trim_start_matches('.').trim_end_matches('$').to_string();
                spec_places.clear();
                let helper = if kind == "e" { "scientific" } else { "significant" };
                self.helpers.insert(helper);
                code = format!("{helper}({code}, {digits})");
            }
            (true, _) => {
                if kind == "%" {
                    let v = tight(&code, if super::ops::is_name(&code) { ATOM } else { 0 }, 80);
                    code = format!("{v} * 100.0");
                    after = "%".into();
                }
                if commas {
                    self.helpers.insert("grouped");
                    code = format!("grouped(format!(\"{{:{spec_places}}}\", {code}))");
                    spec_places.clear();
                }
            }
            (false, "x" | "X" | "o" | "b") if args[0].ty != Type::Str => {
                if self.natural(&args[0]) {
                    letter = kind.clone();
                } else {
                    self.helpers.insert("in_base");
                    let base = match kind.as_str() {
                        "x" | "X" => 16,
                        "o" => 8,
                        _ => 2,
                    };
                    code = format!("in_base({code}, {base})");
                    if kind == "X" {
                        code.push_str(".to_string().to_uppercase()");
                    }
                }
            }
            _ if commas => {
                self.helpers.insert("grouped");
                code = format!(
                    "grouped({}.to_string())",
                    tight(&code, if super::ops::is_name(&code) { ATOM } else { 0 }, ATOM)
                );
            }
            _ => {}
        }
        // The sign for hundredths goes after the number and inside of its width.
        if !after.is_empty() && width.is_some() {
            code = format!("format!(\"{{:{}{spec_places}}}%\", {code})", if plus { "+" } else { "" });
            spec_places.clear();
            after.clear();
        }
        let mut spec = String::new();
        let text = matches!(self.f.shape(self.f.of(&args[0])), Shape::Str);
        if width.is_some() {
            let usual = if text { "<" } else { ">" };
            let made = ["format!", "grouped(", "scientific(", "significant("];
            let made = made.iter().any(|f| code.starts_with(f)) || code.ends_with(".to_uppercase()");
            if fill != " " {
                spec.push_str(&fill);
                spec.push_str(&align);
            } else if (align != usual || made) && !zero {
                spec.push_str(&align);
            }
        }
        if plus {
            spec.push('+');
        }
        if flags.contains('#') {
            spec.push('#');
        }
        if zero {
            spec.push('0');
        }
        spec.push_str(&width.unwrap_or_default());
        spec.push_str(&spec_places);
        spec.push_str(&letter);
        out.push(Piece::Code(code, spec));
        if !after.is_empty() {
            out.push(Piece::Text(after));
        }
    }
}

/// Whether the code is the elements of one list between brackets, not `[0; n]`.
fn one_list(code: &str) -> bool {
    let (mut depth, mut quoted, mut before) = (0, false, ' ');
    for (i, c) in code.char_indices() {
        let bare = !quoted && before != '\\' && before != '\'';
        match c {
            '"' if before != '\\' && before != '\'' => quoted = !quoted,
            '[' | '(' | '{' if bare => depth += 1,
            ']' | ')' | '}' if bare => {
                depth -= 1;
                if depth == 0 && i + 1 < code.len() {
                    return false;
                }
            }
            ';' if bare && depth == 1 => return false,
            _ => {}
        }
        before = c;
    }
    code.starts_with('[') && depth == 0
}

/// Whether the value is there already: naming it twice works nothing out twice.
fn settled(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Local(_) | ExprKind::This | ExprKind::Static { .. } | ExprKind::Str(_) => true,
        ExprKind::Field { obj, .. } => settled(obj),
        ExprKind::Cast(e) => settled(e),
        ExprKind::Index { array, .. } => settled(array),
        ExprKind::Op(name, args) => {
            matches!(name.as_str(), "tuple.get" | "list.at" | "map.at") && args.iter().all(settled_or_number)
        }
        _ => false,
    }
}

fn settled_or_number(e: &Expr) -> bool {
    settled(e) || crate::infer::pure(e)
}

/// A number that a method is called on has to say what it is.
fn with_type(code: &str) -> String {
    typed(code, &Type::I64)
}

/// The code of a number of the type: one that is written out does not say what it is.
fn typed(code: &str, of: &Type) -> String {
    if let Some(size) = code.strip_prefix('-')
        && size.starts_with(|c: char| c.is_ascii_digit())
    {
        return format!("-{}", typed(size, of));
    }
    if code.starts_with(|c: char| c.is_ascii_digit()) && code.chars().all(|c| c.is_ascii_digit() || c == '_')
    {
        return format!("{code}_{}", super::prim(of));
    }
    if code.contains('.') && code.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return format!("{code}_f64");
    }
    code.to_string()
}
