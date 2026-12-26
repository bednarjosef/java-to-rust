//! The operations of Core on texts, numbers, containers and optional values.

use super::exceptions::Fate;
use super::expr::*;
use super::numbers::undecided;
use super::text::Piece;
use super::*;
use crate::positions::Numbers;

/// The characters that are left out where text is shown or compared.
const UNSEEN: &str = "'\\0'..='\\x08' | '\\x0e'..='\\x1b' | '\\x7f'..='\\u{9f}' | '\\u{ad}' | '\\u{200b}'..='\\u{200f}' \
    | '\\u{202a}'..='\\u{202e}' | '\\u{2060}'..='\\u{206f}' | '\\u{feff}'";

/// What a loop can walk over.
#[derive(Clone)]
pub struct Items {
    pub code: String,
    pub elem: Ty,
    /// How it gives its elements: as values, or as loans.
    pub mode: Mode,
    /// It is made here, so nothing in the loop can conflict with it.
    pub temp: bool,
    /// The elements are entries of a map: pairs of loans.
    pub pair: bool,
    /// The elements are texts lent as `&str`, not as what holds them.
    pub strs: bool,
    /// How the parts of the elements come, for tuples that are made on the way.
    pub parts: Vec<Part>,
}

impl Items {
    /// Elements that are values of their own.
    pub fn own(code: String, elem: Ty) -> Items {
        Items { code, elem, mode: Mode::Own, temp: false, pair: false, strs: false, parts: Vec::new() }
    }
}

/// The part of a list between two positions.
fn part(list: &str, from: (String, u8), to: (String, u8)) -> String {
    let from = if from.0 == "0" { String::new() } else { tight(&from.0, from.1, 36) };
    let to = if to.0 == format!("{list}.len()") { String::new() } else { tight(&to.0, to.1, 36) };
    if from.is_empty() && to.is_empty() { list.to_string() } else { format!("{list}[{from}..{to}]") }
}

/// Whether the second operand names the encoding that has a byte for each of the first 256 characters.
fn is_latin(args: &[Expr]) -> bool {
    matches!(args, [_, Expr { kind: ExprKind::Str(of), .. }] if of == "ISO-8859-1")
}

/// What gives a function, where it is called. A field in this place would be a method.
fn callee(v: &Val) -> String {
    let code = &v.code;
    if v.prec == ATOM && code.ends_with([']', ')']) || is_name(code) {
        code.clone()
    } else {
        format!("({code})")
    }
}

/// The elements of a list or a set that is written out, if there are some.
pub fn listed(e: &Expr) -> Option<&[Expr]> {
    let ExprKind::Op(name, args) = &e.kind else { return None };
    match (name.as_str(), &args[..]) {
        ("list.of" | "set.of" | "array.to_list", [Expr { kind: ExprKind::Items(items), .. }]) => {
            Some(&items[..])
        }
        ("list.of" | "set.of", items) if items.iter().all(|i| !matches!(i.ty, Type::Array(_))) => Some(items),
        _ => None,
    }
    .filter(|items| !items.is_empty())
}

/// The text of a file of the program, which is in it.
pub fn included(file: &str) -> String {
    format!("include_str!(\"../resources/{}\")", file.trim_start_matches('/'))
}

/// The last operation in a chain of texts pushed to one builder.
fn chain<'a>(e: &'a Expr, parts: &mut Vec<&'a Expr>) -> &'a Expr {
    if let ExprKind::Op(name, args) = &e.kind
        && name == "sb.push"
    {
        let root = chain(&args[0], parts);
        parts.push(&args[1]);
        return root;
    }
    e
}

/// Whether the code of a function can reach the list `b` of the world: it needs all of the world, or
/// the part that the list is in.
pub fn reaches(code: &str, b: &str) -> bool {
    let b = b.trim_start_matches(['&', '*', '(']).trim_start_matches("mut ");
    let Some(part) = b.strip_prefix("world.") else { return false };
    let part = &part[..part.find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(part.len())];
    let part = format!("world.{part}");
    code.match_indices("world").any(|(i, _)| {
        let letter = |c: char| c.is_alphanumeric() || c == '_' || c == '.';
        let after = &code[i + "world".len()..];
        !code[..i].ends_with(letter) && !after.starts_with(|c: char| c.is_alphanumeric() || c == '_') && {
            !after.starts_with('.')
                || code[i..]
                    .strip_prefix(&part)
                    .is_some_and(|rest| !rest.starts_with(|c: char| c.is_alphanumeric() || c == '_'))
        }
    })
}

impl Gen<'_> {
    // ---- lengths and texts

    /// So many milliseconds, as a `Duration`.
    fn milliseconds(&mut self, e: &Expr) -> String {
        let own = self.p.classes.keys().any(|c| crate::simplify::simple(c) == "Duration");
        let of = if own { "std::time::" } else { "" };
        let time = match unboxed(e).kind {
            ExprKind::Int(n) => n.to_string(),
            _ => {
                let v = self.prim(e);
                format!("{} as u64", tight(&v.0, v.1, AS))
            }
        };
        format!("{of}Duration::from_millis({time})")
    }

    /// How many elements or characters, as a `usize`.
    pub fn length(&mut self, _name: &str, e: &Expr) -> String {
        if let ExprKind::Op(name, args) = &e.kind
            && matches!(
                name.as_str(),
                "map.keys" | "map.values" | "map.entries" | "list.view" | "sb.text" | "same_value"
            )
        {
            return self.length("len", &args[0]);
        }
        let t = self.f.of(e);
        if self.is_text(t) {
            let v = self.val(e, false);
            let v = self.solid(v, false);
            if self.f.wide(t) {
                return format!("{}.chars().count()", tight(&v.code, v.prec, ATOM));
            }
            return format!("{}.len()", tight(&v.code, v.prec, ATOM));
        }
        let v = self.container(e, false);
        if let Some(parts) = parts_of_text(e, &v.code) {
            return format!("{parts}.count()");
        }
        format!("{}.len()", tight(&v.code, v.prec, ATOM))
    }

    pub fn empty(&mut self, e: &Expr, not: bool, ty: Ty) -> Val {
        if let ExprKind::Op(name, args) = &e.kind
            && matches!(name.as_str(), "map.keys" | "map.values" | "map.entries" | "list.view" | "sb.text")
        {
            return self.empty(&args[0], not, ty);
        }
        let v = if self.is_text(self.f.of(e)) {
            let v = self.val(e, false);
            self.solid(v, false)
        } else {
            self.container(e, false)
        };
        let sign = if not { "!" } else { "" };
        self.own_val(
            format!("{sign}{}.is_empty()", tight(&v.code, v.prec, ATOM)),
            if not { UNARY } else { ATOM },
            ty,
        )
    }

    /// The text as `&str`, whatever holds it.
    pub fn text_ref(&mut self, v: &Val) -> String {
        if v.mode == Mode::Ref || self.is_copy(v.ty) {
            return v.code.clone();
        }
        if v.mode == Mode::Mut { v.code.clone() } else { format!("&{}", tight(&v.code, v.prec, UNARY)) }
    }

    /// The text `e` as `&str`.
    pub fn text_of(&mut self, e: &Expr) -> String {
        if matches!(e.kind, ExprKind::Null) && (e.ty == Type::Null || !self.p.needed.contains(&e.id)) {
            self.panics = true;
            return "None::<&str>.unwrap()".to_string();
        }
        let v = self.val(e, false);
        let v = self.solid(v, false);
        self.text_ref(&v)
    }

    /// What a text is searched for: a character or another text.
    pub fn needle(&mut self, e: &Expr) -> String {
        match (&e.kind, &e.ty) {
            (ExprKind::Str(s), _) if s.chars().count() == 1 => {
                format!("'{}'", super::text::escape_char(s.chars().next().expect("one")))
            }
            (ExprKind::Cast(c), Type::I32) if c.ty == Type::Char => self.prim(c).0,
            (_, Type::I32) => {
                let v = self.prim(e);
                self.char_from(Some(e), v).0
            }
            (_, Type::Char | Type::Boxed(_)) => self.prim(e).0,
            // The text of a character is the character.
            (ExprKind::Op(name, args), _) if name == "text" && args[0].ty == Type::Char => {
                self.prim(&args[0]).0
            }
            _ => self.text_of(e),
        }
    }

    /// `s.find(x)`, or the same for the part of the text from a position on, or up to one.
    fn search(&mut self, name: &str, args: &[Expr]) -> String {
        let of = self.val(&args[0], false);
        let of = self.solid(of, false);
        let base = tight(&of.code, of.prec, ATOM);
        let wide = self.f.wide(self.f.of(&args[0]));
        let x = self.needle(&args[1]);
        let Some(from) = args.get(2) else {
            let find = &name[4..];
            let count = if wide { format!(".map(|i| {base}[..i].chars().count())") } else { String::new() };
            return format!("{base}.{find}({x}){count}");
        };
        let by_char = x.starts_with('\'') || matches!(args[1].ty, Type::Char | Type::I32);
        // The last one before a position: `s[..end].rfind(x)`.
        let before = match &from.kind {
            ExprKind::Binary { op: BinOp::Sub, l, r } if matches!(r.kind, ExprKind::Int(1)) => Some(l),
            _ => None,
        };
        if name == "str.find_from" && !wide && self.natural(from) {
            let (i, prec) = self.index_code(from);
            return format!("{base}[{i}..].find({x}).map(|i| i + {})", tight(&i, prec, 61));
        }
        if name == "str.rfind_from" && !wide && by_char {
            if let Some(end) = before.filter(|e| self.natural(e)) {
                return format!("{base}[..{}].rfind({x})", self.index_code(end).0);
            }
            if self.natural(from) {
                return format!("{base}[..={}].rfind({x})", self.index_code(from).0);
            }
        }
        let helper = if name == "str.find_from" { "index_of_from" } else { "last_index_of_from" };
        let code = self.searched(helper, args);
        format!("Some({code}).filter(|i| *i >= 0).map(|i| i as usize)")
    }

    /// A search with the support library.
    fn searched(&mut self, helper: &'static str, args: &[Expr]) -> String {
        self.helpers.insert(helper);
        let s = self.text_of(&args[0]);
        let x = self.needle(&args[1]);
        let i = self.prim(&args[2]).0;
        let x = match x.strip_prefix('\'').and_then(|x| x.strip_suffix('\'')) {
            // A character that the program names, as a text of its own.
            Some("\"") => "\"\\\"\"".to_string(),
            Some("\\'") => "\"'\"".to_string(),
            Some(c) => format!("\"{c}\""),
            None if matches!(args[1].ty, Type::Char | Type::I32) => {
                format!("{}.encode_utf8(&mut [0; 4])", tight(&x, ATOM, ATOM))
            }
            None => x,
        };
        format!("{helper}({s}, {x}, {i})")
    }

    /// The parts that a chain of `append`s adds to a builder, in as many steps as it takes for each part to
    /// see what was added before it: `b.append("x").append(b.length())` has two.
    fn in_steps<'e, 'p>(&self, builder: &Expr, parts: &'p [&'e Expr]) -> Vec<&'p [&'e Expr]> {
        let place = match &builder.kind {
            ExprKind::Field { class, name, .. } | ExprKind::Static { class, name } => {
                Some((class.clone(), name.clone()))
            }
            _ => None,
        };
        let looks = |e: &Expr| {
            let mut found = false;
            walk_expr(e, &mut |e| found |= same_place(e, builder), &mut |_| {});
            let run = [Stmt { line: e.line, kind: StmtKind::Expr(e.clone()) }];
            found || place.as_ref().is_some_and(|b| self.plan.touches.touched(self.p, &run, b))
        };
        let mut steps = Vec::new();
        let mut from = 0;
        for i in 1..parts.len() {
            if !matches!(parts[i].kind, ExprKind::Str(_) | ExprKind::Char(_)) && looks(parts[i]) {
                steps.push(&parts[from..i]);
                from = i;
            }
        }
        steps.push(&parts[from..]);
        steps
    }

    /// Adds texts to a builder or a text of its own, as a statement without its semicolon.
    pub fn append(&mut self, place: &str, parts: &[&Expr]) -> String {
        let place_ = place.strip_prefix('*').map_or(place.to_string(), str::to_string);
        if let [one] = parts {
            let t = self.f.of(one);
            let boxed = matches!(&one.ty, Type::Boxed(t) if **t == Type::Char);
            if one.ty == Type::Char || boxed && !self.val(one, false).null {
                let c = self.prim(one).0;
                if !conflicts(&place_, &c) {
                    return format!("{place_}.push({c})");
                }
            }
            let there = !self.f.null(t) || !self.val(one, false).null;
            if self.is_text(t) && there && !matches!(one.kind, ExprKind::Concat(_)) {
                if let ExprKind::Op(name, args) = &one.kind
                    && name == "str.format"
                    && let Some(code) = self.format_call("write!", args, &format!("{place_}, "))
                    && !conflicts(&place_, &code)
                {
                    return format!("{code}.unwrap()");
                }
                let v = self.val(one, false);
                let code = match &one.kind {
                    ExprKind::Str(s) if s.chars().count() == 1 => {
                        return format!(
                            "{place_}.push('{}')",
                            super::text::escape_char(s.chars().next().expect("one"))
                        );
                    }
                    _ => self.text_ref(&v),
                };
                if conflicts(&place_, &code) {
                    let name = self.free_name("more");
                    let own = v.mode == Mode::Own && !v.null && self.f.dynamic(v.ty);
                    let made = if own { v.code } else { format!("{code}.to_string()") };
                    return format!("{{ let {name} = {made}; {place_}.push_str(&{name}); }}");
                }
                return format!("{place_}.push_str({code})");
            }
        }
        // What changes the world cannot be worked out while a text of the world is lent.
        let last = parts.iter().rposition(|p| self.changes_world(p)).filter(|_| mentions(&place_, "world"));
        if let Some(last) = last
            && parts[..last].iter().all(|p| matches!(p.kind, ExprKind::Str(_) | ExprKind::Char(_)))
        {
            let mut lets = String::new();
            let mut pieces = self.pieces_of(&parts[..=last]);
            for p in &mut pieces {
                if let Piece::Code(code, _) = p {
                    let name = self.free_name("text");
                    self.names_used.insert(name.clone());
                    lets.push_str(&format!("let {name} = {code}; "));
                    *code = name;
                }
            }
            pieces.extend(self.pieces_of(&parts[last + 1..]));
            return format!(
                "{{ {lets}{}.unwrap(); }}",
                self.code_of("write!", &format!("{place_}, "), &pieces)
            );
        }
        let pieces = self.pieces_of(parts);
        if pieces.iter().all(|p| matches!(p, Piece::Text(_))) {
            let text: String =
                pieces.iter().map(|p| if let Piece::Text(t) = p { t.as_str() } else { "" }).collect();
            return format!("{place_}.push_str({})", super::text::literal(&text));
        }
        // What is written cannot be lent from the text it is written to.
        if pieces.iter().any(|p| matches!(p, Piece::Code(c, _) if conflicts(&place_, c))) {
            let code = self.code_of("format!", "", &pieces);
            // The text in a list is found before what it gets is worked out.
            if last.is_some() || place_.contains('[') || parts.iter().any(|p| self.writes_this(p)) {
                let name = self.free_name("more");
                return format!("{{ let {name} = {code}; {place_}.push_str(&{name}); }}");
            }
            return format!("{place_}.push_str(&{code})");
        }
        format!("{}.unwrap()", self.code_of("write!", &format!("{place_}, "), &pieces))
    }

    /// Whether the expression calls a method that changes the object that the code is of.
    pub fn writes_this(&self, e: &Expr) -> bool {
        let mut found = false;
        walk_expr(
            e,
            &mut |e| {
                if let ExprKind::Call { class, method, recv: Some(recv), .. } = &e.kind
                    && matches!(recv.kind, ExprKind::This)
                {
                    let owners = self.p.targets(class, method).into_iter().map(|(_, o)| (o, method.clone()));
                    found |= owners.into_iter().any(|k| self.d.mutable_self.contains(&self.group_of(&k)));
                }
            },
            &mut |_| {},
        );
        found
    }

    // ---- equality

    /// Whether the two are equal, or with `not` whether they are not, as the program's `equals` has it.
    pub fn equality(&mut self, a: &Expr, b: &Expr, not: bool) -> (String, u8) {
        let (code, prec) = self.equal(a, b, not);
        (begun(code), prec)
    }

    fn equal(&mut self, a: &Expr, b: &Expr, not: bool) -> (String, u8) {
        // Nothing is lost when neither is worked out.
        if self.unlike(a, b) {
            let code: String =
                [a, b].into_iter().filter(|e| !calm(e)).map(|e| self.val(e, false).code + "; ").collect();
            return if code.is_empty() {
                (not.to_string(), ATOM)
            } else {
                (format!("{{ {code}{not} }}"), BLOCK)
            };
        }
        let one = self.f.of(a);
        if let Some(class) = self.says_equals(one) {
            let v = self.val(a, false);
            let v = if self.p.needed.contains(&a.id) { self.solid(v, false) } else { v };
            let other = self.val(b, false);
            let mut left = if v.null { self.for_equals(&v) } else { tight(&v.code, v.prec, ATOM) };
            let mut right = self.for_equals(&other);
            if !v.null {
                let equals = self.asks_equals(&class, &left, &right, other.null);
                return if not { (format!("!{equals}"), UNARY) } else { (equals, ATOM) };
            }
            let mut lets = String::new();
            // What the second changes was read before, if it is not in a variable.
            let before = !crate::infer::pure(b) && !matches!(a.kind, ExprKind::Local(_));
            for (e, code, base) in [(a, &mut left, "one"), (b, &mut right, "other")] {
                if !crate::infer::pure(e) || before && base == "one" {
                    let name = self.free_name(base);
                    lets.push_str(&format!("let {name} = {code};\n"));
                    *code = name;
                }
            }
            let equals = if other.null {
                let equals = self.asks_equals(&class, "one", "other", false);
                let missing =
                    if self.is_copy(one) { "one == other" } else { "one.is_none() && other.is_none()" };
                format!(
                    "match ({left}, {right}) {{\n(Some(one), Some(other)) => {equals},\n\
                     (one, other) => {missing},\n}}"
                )
            } else {
                let equals = self.asks_equals(&class, "it", &right, false);
                format!("{left}.is_some_and(|it| {equals})")
            };
            let (code, prec) = match (not, other.null) {
                (true, _) => {
                    (format!("!{}", tight(&equals, if other.null { BLOCK } else { ATOM }, UNARY)), UNARY)
                }
                (false, true) => (equals, BLOCK),
                (false, false) => (equals, ATOM),
            };
            return if lets.is_empty() { (code, prec) } else { (format!("{{\n{lets}{code}\n}}"), BLOCK) };
        }
        if let Some(equality) = self.equal_by_equals(a, b, not) {
            return equality;
        }
        if let Some(equality) = self.equal_elements(a, b, false, not) {
            return equality;
        }
        let operands = self.equal_operands(a, b, false);
        Self::compared(operands, not)
    }

    /// Whether the two are of kinds that have no value in common.
    fn unlike(&self, a: &Expr, b: &Expr) -> bool {
        let of = |e: &Expr| {
            let t = self.f.of(e);
            match self.f.shape(t) {
                _ if self.f.null(t) => 0,
                Shape::Str => 1,
                Shape::Prim(Type::Bool) => 2,
                // An `Integer` is equal to no `Long`, whatever the two are.
                Shape::Prim(t) => 10 + crate::touches::prim(t),
                Shape::List | Shape::Array | Shape::Deque => 4,
                Shape::Set | Shape::Map => 5,
                // The object's own `equals` is what is asked.
                Shape::Class(c) if self.p.implementation(c, "equals/1").is_none() => 6,
                Shape::Class(_) => 7,
                _ => 0,
            }
        };
        let (one, other) = (of(a), of(b));
        let apart = |g: &Self| {
            let family = |e: &Expr| match g.f.shape(g.f.of(e)) {
                Shape::Class(c) => g.plan.family_of.get(c).copied(),
                _ => None,
            };
            family(a).zip(family(b)).is_some_and(|(a, b)| a != b)
        };
        one != 0 && other != 0 && one != 7 && (one != other || one == 6 && apart(self))
    }

    /// The same of two arrays by what is in them.
    fn array_equality(&mut self, a: &Expr, b: &Expr) -> (String, u8) {
        if let Some(equality) = self.equal_elements(a, b, true, false) {
            return equality;
        }
        let operands = self.equal_operands(a, b, true);
        Self::compared(operands, false)
    }

    /// The class of objects that only their own `equals` can compare: see [`Self::told_equal`].
    fn own_equals(&self, t: Ty) -> Option<String> {
        self.says_equals(t).filter(|_| !self.f.null(t))
    }

    /// The same, for one that may be missing too.
    fn says_equals(&self, t: Ty) -> Option<String> {
        let Shape::Class(c) = self.f.shape(t) else { return None };
        self.told_equal(c).then(|| c.clone())
    }

    /// Whether only `equals` of the program can compare the objects: as places in a pool they know
    /// nothing of what is there, or what several places share is asked for what they hold.
    pub fn told_equal(&self, class: &str) -> bool {
        if self.is_exception(class) {
            return false;
        }
        (self.pooled(class) || self.compared_in_world(class)) && self.asks_contents(class)
    }

    fn compared_in_world(&self, class: &str) -> bool {
        let family = self.family(class);
        let asks = |method: &str| {
            let owner = family.members.iter().find_map(|m| self.p.implementation(m, method));
            let level = |c: String| self.d.world.get(&self.group_of(&(c, method.to_string()))).copied();
            owner.and_then(level).unwrap_or(0) > 0
        };
        family.form != Form::Constants && (asks("equals/1") || asks("hashCode/0"))
    }

    /// What `equals` is given: a place in a pool, or a loan.
    pub fn for_equals(&mut self, v: &Val) -> String {
        if self.pooled_node(v.ty) || matches!(self.f.shape(v.ty), Shape::Class(c) if self.pooled(c)) {
            tight(&v.code, v.prec, ATOM)
        } else {
            self.adapt_ref(v, v.null)
        }
    }

    /// Whether some object of the class is equal to another one: one whose `equals` is
    /// `return this == other;` is not.
    pub fn asks_contents(&self, class: &str) -> bool {
        let same = |m: &Method| {
            let Some([Stmt { kind: StmtKind::Return(Some(e)), .. }]) = m.body.as_deref() else {
                return false;
            };
            let ExprKind::Binary { op: BinOp::Eq, l, r } = &e.kind else { return false };
            let given = |e: &Expr| matches!(&e.kind, ExprKind::Local(n) if *n == m.params[0].name);
            let this = |e: &Expr| matches!(e.kind, ExprKind::This);
            this(l) && given(r) || given(l) && this(r)
        };
        let key = |owner| (owner, "equals/1".to_string());
        let of_class = |m: &&String| self.p.extends(m, class);
        let asks = |m: &String| {
            self.p.implementation(m, "equals/1").is_some_and(|o| !same(&self.p.methods[&key(o)]))
        };
        self.family(class).members.iter().filter(of_class).any(asks)
    }

    /// `it.equals(other, world)`, for two places in a pool.
    pub fn asks_equals(&mut self, class: &str, it: &str, other: &str, missing: bool) -> String {
        let (_, owner) = self.p.targets(class, "equals/1").into_iter().next().expect("one that has it");
        let key = (owner, "equals/1".to_string());
        let level = self.world_of(&key);
        let param = self.f.locals[&(key.clone(), self.p.methods[&key].params[0].name.clone())];
        let name = self.text_call(class, "equals/1", 0);
        let name = name.trim_end_matches("()");
        let world = if level > 0 { ", world" } else { "" };
        self.world(level);
        match (missing, self.f.null(param)) {
            (false, true) => format!("{it}.{name}(Some({other}){world})"),
            (true, false) => format!("{other}.is_some_and(|other| {it}.{name}(other{world}))"),
            _ => format!("{it}.{name}({other}{world})"),
        }
    }

    /// The comparison of two containers one by one where their elements, or the values of maps, are
    /// places in a pool that are equal if what is there is equal.
    fn equal_elements(&mut self, a: &Expr, b: &Expr, arrays: bool, not: bool) -> Option<(String, u8)> {
        let (s, t) = (self.f.of(a), self.f.of(b));
        let maps = *self.f.shape(s) == Shape::Map && *self.f.shape(t) == Shape::Map;
        let row = |t: Ty| matches!(self.f.shape(t), Shape::List | Shape::Array | Shape::Deque);
        if !maps && !(row(s) && row(t)) {
            return None;
        }
        let at = usize::from(maps);
        let elements = [self.f.arg(s, at), self.f.arg(t, at)];
        let apart = |g: &Self, t: Ty| g.contents_apart(t) || arrays && g.pooled_node(t);
        let deeper = |t: &Ty| self.f.node(*t).args.iter().any(|a| apart(self, *a));
        if !maps
            && !self.f.null(s)
            && !self.f.null(t)
            && let Some(class) = self.own_equals(elements[0])
            && self.own_equals(elements[1]).is_some()
        {
            let [x, y] = [a, b].map(|e| {
                let v = self.container(e, false);
                (tight(&v.code, v.prec, ATOM), v)
            });
            let same = self.asks_equals(&class, "x", "y", false);
            let mut first = String::new();
            // What is made for the comparison is asked twice.
            let [x, y] = [(x.0, a, "items"), (y.0, b, "others")].map(|(code, e, name)| {
                if place(e) {
                    return code;
                }
                let name = self.free_name(name);
                first.push_str(&format!("let {name} = {code};\n"));
                name
            });
            let lent = if self.is_copy(elements[0]) { "&" } else { "" };
            let all = format!(
                "{x}.len() == {y}.len() && {x}.iter().zip({y}.iter()).all(|({lent}x, {lent}y)| {same})"
            );
            return Some(match (first.is_empty(), not) {
                (true, false) => (all, 40),
                (true, true) => (format!("!({all})"), UNARY),
                (false, false) => (format!("{{\n{first}{all}\n}}"), BLOCK),
                (false, true) => (format!("{{\n{first}!({all})\n}}"), BLOCK),
            });
        }
        if self.f.null(s)
            || self.f.null(t)
            || !elements.iter().any(|t| apart(self, *t))
            || elements.iter().any(deeper)
        {
            return None;
        }
        elements.iter().for_each(|t| self.need_contents(*t, "PartialEq", 1));
        let null = elements.iter().any(|t| self.f.null(*t));
        let [x, y] = [a, b].map(|e| {
            let v = self.container(e, false);
            tight(&v.code, v.prec, ATOM)
        });
        // What an element stands for, by the name `it` of a loan of it.
        let mut stands = |t: Ty, it: &str| {
            if !apart(self, t) {
                return match (self.f.null(t), null) {
                    (true, _) => format!("{it}.as_ref()"),
                    (_, true) => format!("Some({it})"),
                    _ => it.to_string(),
                };
            }
            let name = match self.f.shape(t).clone() {
                Shape::Class(c) => self.type_name(&c),
                _ => self.container_ty(t),
            };
            let pool = self.pool(&name);
            self.world(1);
            match (self.f.null(t), null) {
                (true, _) => format!("{it}.map(|it| &world.{pool}[it.0])"),
                (_, true) => format!("Some(&world.{pool}[{it}.0])"),
                _ => format!("&world.{pool}[{it}.0]"),
            }
        };
        if maps {
            let (v, w) = (stands(elements[0], "value"), stands(elements[1], "it"));
            let mut first = String::new();
            // What is made for the comparison is asked twice.
            let [x, y] = [(x, a, "map"), (y, b, "other")].map(|(code, e, name)| {
                if place(e) {
                    return code;
                }
                let name = self.free_name(name);
                first.push_str(&format!("let {name} = {code};\n"));
                name
            });
            let not = if not { "!" } else { "" };
            let all = format!(
                "{x}.len() == {y}.len() && {x}.iter().all(|(key, value)| {y}.get(key).is_some_and(|it| {v} == {w}))"
            );
            return Some(match (first.is_empty(), not) {
                (true, "") => (all, 40),
                (true, _) => (format!("!({all})"), UNARY),
                (false, "") => (format!("{{\n{first}{all}\n}}"), BLOCK),
                (false, _) => (format!("{{\n{first}!({all})\n}}"), BLOCK),
            });
        }
        let [x, y] = [(x, elements[0]), (y, elements[1])].map(|(code, t)| match &stands(t, "it")[..] {
            "it" => format!("{code}.iter()"),
            it => format!("{code}.iter().map(|it| {it})"),
        });
        Some((format!("{x}.{}({y})", if not { "ne" } else { "eq" }), ATOM))
    }

    fn compared((mut x, mut y): (String, String), not: bool) -> (String, u8) {
        let equals = if not { "!=" } else { "==" };
        // An object that is made for the comparison is in its pool before anything is read there.
        let mut first = String::new();
        for side in [&mut x, &mut y] {
            if let Some((made, place)) = side.strip_prefix('*').and_then(super::expr::first_apart) {
                first.push_str(&made);
                *side = place;
            }
        }
        match first.is_empty() {
            true => (format!("{x} {equals} {y}"), 50),
            false => (format!("{{ {first}{x} {equals} {y} }}"), BLOCK),
        }
    }

    /// Two operands that `==` compares as the program's `equals` does.
    fn equal_operands(&mut self, a: &Expr, b: &Expr, arrays: bool) -> (String, String) {
        let (s, t) = (self.f.of(a), self.f.of(b));
        if let Some(operands) = self.queue_and_list(a, b) {
            return operands;
        }
        let apart = |g: &Self, t: Ty| g.contents_apart(t) || arrays && g.pooled_node(t);
        if apart(self, s) || apart(self, t) {
            self.need_contents(s, "PartialEq", 0);
            if self.f.null(s) || self.f.null(t) {
                return (self.contents_or_none(a), self.contents_or_none(b));
            }
            return (self.contents(a), self.contents(b));
        }
        let x = self.insisted(a);
        let y = self.val(b, false);
        let missing = crate::failures::absent(self.p, self.f, a);
        if !x.null && !y.null && self.is_counted(x.ty) && self.is_bare_loan(a) != self.is_bare_loan(b) {
            // The object itself on one side, and what counts it on the other.
            self.need_eq(x.ty);
            return (self.behind_count(a, &x), self.behind_count(b, &y));
        }
        let (x, y) = match x.null && y.null {
            true => (self.whole_option(x), self.whole_option(y)),
            false => (x, y),
        };
        let (x, y) = self.equal_vals(x, y);
        // Java looks for the first one after it has the second one.
        if missing && place(a) && !crate::infer::pure(b) { (y, x) } else { (x, y) }
    }

    /// `VecDeque` knows how to compare itself with a `Vec`, an array or a slice; none of these does.
    fn queue_and_list(&mut self, a: &Expr, b: &Expr) -> Option<(String, String)> {
        let of = |e: &Expr| self.f.of(e);
        let (s, t) = (of(a), of(b));
        let queue = |t: Ty| *self.f.shape(t) == Shape::Deque;
        let lists = [s, t].iter().filter(|t| *self.f.shape(**t) == Shape::List).count();
        let whole = [s, t].iter().all(|t| !self.f.null(*t) && !self.pooled_node(*t));
        if lists != 1 || !(queue(s) || queue(t)) || !whole || queue(t) && !(calm(a) || calm(b)) {
            return None;
        }
        let (queue, list) = if queue(s) { (a, b) } else { (b, a) };
        self.need_eq(s);
        let (x, y) = (self.val(queue, false), self.val(list, false));
        let by_value = |v: &Val| matches!(v.mode, Mode::Place | Mode::Own) && !v.boxed;
        let bare = |g: &mut Self, v: &Val| match by_value(v) {
            true => tight(&v.code, v.prec, 51),
            false => format!("*{}", g.adapt_ref(v, false)),
        };
        let left = bare(self, &x);
        let right = if by_value(&y) || self.lends_vec(&y) { bare(self, &y) } else { y.code };
        // `queue == [3, 2]`: an array will do.
        let items = right.strip_prefix("vec!").filter(|items| *items != "[]" && !items.contains(';'));
        let right = items.map(str::to_string).unwrap_or(right);
        Some((left, right))
    }

    /// Whether no two functions that the program writes for places of the type do the same: rustc can
    /// make one `fn` of such two.
    fn told_apart(&self, t: Ty) -> bool {
        let mut seen = HashSet::new();
        let mut apart = true;
        crate::dissolve::each_expr(self.p, &mut |e| {
            if matches!(e.kind, ExprKind::Lambda { .. })
                && self.f.root(self.f.of(e).node) == self.f.root(t.node)
            {
                apart &= seen.insert(crate::specialize::form(e));
            }
        });
        apart
    }

    /// The `Option` that the name in a loop lends, as a place.
    fn whole_option(&self, v: Val) -> Val {
        match self.locals.values().any(|l| l.lent && l.rust == v.code) {
            true => Val { code: format!("*{}", v.code), prec: UNARY, ..v },
            false => v,
        }
    }

    /// The value of an expression, or a failure if the program needs it and it is missing. For an
    /// operation that Rust has for missing values too.
    fn insisted(&mut self, e: &Expr) -> Val {
        let v = self.val(e, false);
        // The test before it in the same condition has said that it is there.
        let shown = self.there.iter().any(|t| same_spot(t, e));
        if v.code != "None" && !shown && crate::failures::absent(self.p, self.f, e) {
            self.solid(v, false)
        } else {
            v
        }
    }

    pub fn equal_vals(&mut self, x: Val, y: Val) -> (String, String) {
        self.need_eq(x.ty);
        let (x, y) = self.alike(x, y);
        let null = x.null || y.null;
        if self.is_text(x.ty) {
            let shape = |g: &mut Self, v: &Val| -> String {
                let owned = matches!(v.mode, Mode::Own | Mode::Place) || g.is_string_loan(v);
                if null && !v.null && g.f.dynamic(v.ty) && owned {
                    return format!("Some({}.as_str())", tight(&v.code, v.prec, ATOM));
                }
                if null {
                    return g.adapt_ref(v, true);
                }
                match v.mode {
                    Mode::Place if g.f.dynamic(v.ty) => tight(&v.code, v.prec, 51),
                    _ => tight(&v.code, v.prec, 51),
                }
            };
            return (shape(self, &x), shape(self, &y));
        }
        if self.is_copy(x.ty) {
            let one = |g: &mut Self, v: &Val| {
                let code = g.adapt_ref(v, null);
                tight(&code, v.prec, 51)
            };
            return (one(self, &x), one(self, &y));
        }
        // Loans on both sides, or on none.
        let by_value = |v: &Val| matches!(v.mode, Mode::Place | Mode::Own) && !v.boxed;
        if by_value(&x) && by_value(&y) && x.null == y.null {
            return (tight(&x.code, x.prec, 51), tight(&y.code, y.prec, 51));
        }
        (self.adapt_ref(&x, null), self.adapt_ref(&y, null))
    }

    /// Whether the value is a name for the loan of a `String` as it is.
    fn is_string_loan(&self, v: &Val) -> bool {
        let locals = self.locals.values().chain(self.narrow.values()).chain(self.built.values());
        let mut all = locals.chain(self.aliases.iter().map(|(_, l)| l));
        v.mode == Mode::Ref && all.any(|l| l.string == Some(true) && l.rust == v.code)
    }

    /// Rust compares only maps of the same kind, and sets: of two kinds, one becomes the other's.
    fn alike(&mut self, x: Val, y: Val) -> (Val, Val) {
        let maps = |t: Ty| matches!(self.f.shape(t), Shape::Map | Shape::Set);
        if !maps(x.ty) || !maps(y.ty) || x.null || y.null {
            return (x, y);
        }
        let mut kind = |t: Ty| self.container_ty(t).split('<').next().unwrap_or_default().to_string();
        let (to, from) = (kind(x.ty), kind(y.ty));
        if to == from {
            return (x, y);
        }
        let made = |v: &Val, name: &str| {
            v.code.strip_prefix(name).filter(|c| c.starts_with("::from(")).map(str::to_string)
        };
        if let Some(items) = made(&y, &from) {
            return (x, Val { code: format!("{to}{items}"), ..y });
        }
        if let Some(items) = made(&x, &to) {
            return (Val { code: format!("{from}{items}"), ..x }, y);
        }
        let whole = if *self.f.shape(x.ty) == Shape::Map { "<_, _>" } else { "<_>" };
        let clone = if y.mode == Mode::Own { "" } else { ".clone()" };
        let code = format!("{}{clone}.into_iter().collect::<{to}{whole}>()", tight(&y.code, y.prec, ATOM));
        (x, Val { code, prec: ATOM, mode: Mode::Own, ..y })
    }

    /// Whether values of the type are places in a pool, but equal if what is there is equal.
    fn contents_apart(&self, t: Ty) -> bool {
        match self.f.shape(t) {
            Shape::Array | Shape::Builder => false,
            Shape::Class(c) => {
                let family = self.family(c);
                family.storage == Storage::Pooled
                    && family.members.iter().all(|m| {
                        self.p.classes[m].kind == ClassKind::Record
                            && self.p.implementation(m, "equals/1").is_none()
                    })
            }
            _ => self.pooled_node(t),
        }
    }

    /// The same where one of the two can be missing: a loan of it, or `None`.
    fn contents_or_none(&mut self, e: &Expr) -> String {
        let t = self.f.of(e);
        if !self.contents_apart(t) && !self.pooled_node(t) {
            let v = self.val(e, false);
            return self.adapt_ref(&v, true);
        }
        let shape = self.f.shape(t).clone();
        let pool = match &shape {
            Shape::Class(c) if self.contents_apart(t) => self.type_name(c),
            _ => self.container_ty(t),
        };
        let pool = self.pool(&pool);
        self.world(1);
        let v = self.val(e, false);
        let code = tight(&v.code, v.prec, ATOM);
        // All of a list or an array, as the other one may be a loan of a part.
        let all = if matches!(shape, Shape::List | Shape::Array) { "[..]" } else { "" };
        match v.null {
            _ if code == "None" => code,
            true => format!("{code}.map(|it| &world.{pool}[it.0]{all})"),
            false => format!("Some(&world.{pool}[{code}.0]{all})"),
        }
    }

    /// What `e` stands for, to compare it with another such value.
    fn contents(&mut self, e: &Expr) -> String {
        let t = self.f.of(e);
        let shape = self.f.shape(t).clone();
        if self.contents_apart(t) || self.pooled_node(t) {
            let pool = match &shape {
                Shape::Class(c) => self.type_name(c),
                _ => self.container_ty(t),
            };
            let pool = self.pool(&pool);
            self.world(1);
            let v = self.val(e, false);
            let code = self.in_pool(&pool, (v.code, v.prec), e, false);
            return if code.starts_with('(') { format!("*{code}") } else { code };
        }
        let v = self.val(e, false);
        let v = self.collected_as(v);
        let there = matches!(v.mode, Mode::Place | Mode::Own);
        let code = tight(&v.code, v.prec, if there { 51 } else { UNARY });
        if there { code } else { format!("*{code}") }
    }

    /// `a.getClass() == b.getClass()`, for two objects of a family: whether they are of one kind.
    fn same_class(&mut self, a: &Expr, b: &Expr, not: bool) -> Option<(String, u8)> {
        let (ExprKind::Op(of, a), ExprKind::Op(or, b)) = (&a.kind, &b.kind) else { return None };
        let ([a], [b]) = (&a[..], &b[..]) else { return None };
        if of != "class_of" || or != "class_of" {
            return None;
        }
        let class = |e: &Expr| match self.f.shape(self.f.of(e)) {
            Shape::Class(c) if !self.is_exception(c) => Some(c.clone()),
            _ => None,
        };
        let (class, other) = (class(a)?, class(b)?);
        let family = self.family(&class).clone();
        if self.family_index(&class) != self.family_index(&other) {
            return None;
        }
        // There is one kind of them only.
        if family.members.len() == 1
            && [a, b].iter().all(|e| crate::infer::pure(e) && !self.val(e, false).null)
        {
            return Some((if not { "false" } else { "true" }.into(), ATOM));
        }
        if !matches!(family.form, Form::Flat | Form::Enum) {
            return None;
        }
        let flat = family.form == Form::Flat;
        let mut kinds = Vec::new();
        for e in [a, b] {
            if self.pooled(&class) {
                let object = self.object(e, &class, false);
                kinds.push(if flat { format!("{object}.kind") } else { format!("&{object}") });
                continue;
            }
            let v = self.val(e, false);
            if v.null {
                return None;
            }
            kinds.push(match () {
                () if flat => format!("{}.kind", tight(&v.code, v.prec, ATOM)),
                () if self.is_shared(&class) => format!("&{}", self.behind_count(e, &v)),
                () => self.adapt_ref(&v, false),
            });
        }
        let equals = if not { "!=" } else { "==" };
        if flat && family.members.iter().all(|m| self.plan.held(self.p, m).is_empty()) {
            self.kind_equal(&class);
            return Some((format!("{} {equals} {}", kinds[0], kinds[1]), 50));
        }
        let mark = if flat { "&" } else { "" };
        let [a, b] = [0, 1].map(|i| format!("std::mem::discriminant({mark}{})", kinds[i]));
        Some((format!("{a} {equals} {b}"), 50))
    }

    /// `==` on objects: whether they are the same one. The code, and how strongly it binds.
    pub fn same_object(&mut self, a: &Expr, b: &Expr, not: bool) -> (String, u8) {
        if let Some(code) = self.same_class(a, b, not) {
            return code;
        }
        let (x, y) = (self.val(a, false), self.val(b, false));
        let equals = if not { "!=" } else { "==" };
        if [&x, &y].iter().all(|v| *self.f.shape(v.ty) == Shape::Builder && self.pooled_node(v.ty)) {
            let [x, y] = [x, y].map(|v| self.which_builder(v));
            let null = x.null || y.null;
            let whole = |v: Val| if null && !v.null { format!("Some({})", v.code) } else { v.code };
            return (format!("{} {equals} {}", whole(x), whole(y)), 50);
        }
        if let Shape::Class(c) = self.f.shape(x.ty).clone() {
            let family = self.family(&c);
            if family.form == Form::Constants {
                self.need_eq(x.ty);
            } else if family.storage != Storage::Pooled && !self.is_exception(&c) {
                // Objects that nothing copies are the same where their addresses are.
                let counted = |g: &Self, e: &Expr, v: &Val| {
                    let mark = if v.mode == Mode::Ref { "" } else { "&" };
                    (!v.null && g.is_shared(&c) && !g.is_bare_loan(e)).then(|| format!("{mark}{}", v.code))
                };
                if let (Some(a), Some(b)) = (counted(self, a, &x), counted(self, b, &y)) {
                    let not = if not { "!" } else { "" };
                    return (format!("{not}Rc::ptr_eq({a}, {b})"), if not.is_empty() { ATOM } else { UNARY });
                }
                return self.same_place((a, &x), (b, &y), not);
            }
        }
        let holds = |t: Ty| {
            matches!(self.f.shape(t), Shape::Array | Shape::List | Shape::Deque | Shape::Set | Shape::Map)
        };
        // `digits == CAPITALS`: a constant array is known by what is in it, also in a copy.
        let constant = |g: &Self, e: &Expr, v: &Val| {
            matches!(&e.kind, ExprKind::Static { class, name }
                if g.constant(class, name) == Some(true) || g.held_static(class, name).is_some())
                && *g.f.shape(v.ty) == Shape::Array
                && matches!(g.f.shape(g.f.arg(v.ty, 0)), Shape::Prim(_) | Shape::Str)
        };
        if constant(self, a, &x) || constant(self, b, &y) {
            let (a, b) = self.equal_vals(x, y);
            return (begun(format!("{a} {equals} {b}")), 50);
        }
        // Nor does anything copy a list that is told from another one.
        if holds(x.ty) && holds(y.ty) && !self.pooled_node(x.ty) && !self.pooled_node(y.ty) {
            if [a, b].into_iter().any(|e| crate::sentinels::is_one(self.p, e)) {
                self.error("an empty list that is told from other empty ones by where it is");
            }
            return self.same_place((a, &x), (b, &y), not);
        }
        let null = x.null || y.null;
        if [&x, &y].iter().all(|v| *self.f.shape(v.ty) == Shape::Fn) {
            let pointers = [&x, &y].iter().all(|v| self.f.is_pointer(v.ty) && self.told_apart(v.ty));
            if !pointers && (null || [&x, &y].iter().any(|v| self.f.is_pointer(v.ty))) {
                self.error("whether two functions are the same");
            }
            let (no, prec) = if not { ("!", UNARY) } else { ("", ATOM) };
            if pointers && null {
                let is = |v: &Val| tight(&v.code, v.prec, ATOM);
                if x.null && y.null {
                    let [a, b] = [&x, &y].map(|v| format!("{}.map(|f| f as usize)", is(v)));
                    return (format!("{a} {equals} {b}"), 50);
                }
                let (some, one) = if x.null { (&x, &y) } else { (&y, &x) };
                let there = format!("{}.is_some_and(|f| std::ptr::fn_addr_eq(f, {}))", is(some), one.code);
                return (format!("{no}{there}"), prec);
            }
            if pointers {
                return (format!("{no}std::ptr::fn_addr_eq({}, {})", x.code, y.code), prec);
            }
            let [a, b] = [&x, &y].map(|v| self.adapt_ref(v, false));
            return (format!("{no}Rc::ptr_eq({a}, {b})"), prec);
        }
        if matches!(self.f.shape(x.ty), Shape::Class(c) if self.is_exception(c)) {
            // What an exception was caused by is one of those there are.
            let caused = |e: &Expr| matches!(&e.kind, ExprKind::Op(name, _) if name == "exc.cause");
            if !caused(a) && !caused(b) {
                self.error("whether two exceptions are the same object");
            }
            self.kinds_compared = true;
        }
        if let (Shape::Prim(_), Shape::Prim(_)) = (self.f.shape(x.ty), self.f.shape(y.ty)) {
            let whole = |v: Val| if null && !v.null { format!("Some({})", v.code) } else { v.code };
            return (format!("{} {equals} {}", whole(x), whole(y)), 50);
        }
        // Containers that no two places share are the same where they are in the same place.
        if !null && !self.pooled_node(x.ty) && !self.pooled_node(y.ty) {
            match (self.f.shape(x.ty), self.f.shape(y.ty)) {
                (Shape::List | Shape::Array, Shape::List | Shape::Array) => {
                    let at = |v: &Val| format!("{}.as_ptr()", tight(&v.code, v.prec, ATOM));
                    return (format!("{} {equals} {}", at(&x), at(&y)), 50);
                }
                (Shape::Map | Shape::Set, Shape::Map | Shape::Set) => {
                    let (a, b) = (self.adapt_ref(&x, false), self.adapt_ref(&y, false));
                    let (not, prec) = if not { ("!", UNARY) } else { ("", ATOM) };
                    return (format!("{not}ptr::eq({a}, {b})"), prec);
                }
                _ => {}
            }
        }
        let a = self.adapt_ref(&x, null);
        let b = self.adapt_ref(&y, null);
        (begun(format!("{a} {equals} {b}")), 50)
    }

    /// Whether two references are to the same object, by where it is.
    fn same_place(&mut self, (ea, x): (&Expr, &Val), (eb, y): (&Expr, &Val), not: bool) -> (String, u8) {
        let equals = if not { "!=" } else { "==" };
        let (mut a, mut b) = (self.object_ref(ea, x), self.object_ref(eb, y));
        // A loan of a list is one of its elements, and what a function lends of one is, too.
        let given = |e: &Expr| matches!(e.kind, ExprKind::Call { .. });
        if matches!(self.f.shape(x.ty), Shape::Array | Shape::List)
            && (a.starts_with('&') != b.starts_with('&') || given(ea) != given(eb))
        {
            if !x.null && !y.null {
                let at = |v: &Val| format!("{}.as_ptr()", tight(&v.code, v.prec, ATOM));
                return (format!("{} {equals} {}", at(x), at(y)), 50);
            }
            for code in [&mut a, &mut b] {
                if let Some(whole) = code.strip_prefix('&') {
                    *code = format!("&{}[..]", whole.trim_start_matches('*'));
                }
            }
        }
        let simple = |code: &str| code.chars().all(|c| c.is_alphanumeric() || "_.&*".contains(c));
        let raw = |code: &str, null: bool| match null {
            true => format!("{code}.map(ptr::from_ref)"),
            false => format!("Some(ptr::from_ref({code}))"),
        };
        let (may, there) = if x.null { (&a, &b) } else { (&b, &a) };
        match x.null || y.null {
            false if not => (format!("!ptr::eq({a}, {b})"), UNARY),
            false => (format!("ptr::eq({a}, {b})"), ATOM),
            true if x.null != y.null && simple(there) => {
                let test = if not { "is_none_or" } else { "is_some_and" };
                let not = if not { "!" } else { "" };
                (format!("{may}.{test}(|it| {not}ptr::eq(it, {there}))"), ATOM)
            }
            true => (format!("{} {equals} {}", raw(&a, x.null), raw(&b, y.null)), 50),
        }
    }

    /// A reference to the object, or an `Option` of one where it may be missing.
    fn object_ref(&mut self, e: &Expr, v: &Val) -> String {
        if let Shape::Class(c) = self.f.shape(v.ty)
            && self.is_shared(c)
            && !self.is_bare_loan(e)
        {
            return match v.null {
                true => self.lend_counted(e, v.clone()),
                false => format!("&{}", self.behind_count(e, v)),
            };
        }
        let code = self.adapt_ref(v, v.null);
        match code.strip_prefix('&') {
            Some(boxed) if v.boxed && !v.null => format!("&*{boxed}"),
            _ => code,
        }
    }

    /// The type is compared with `==`.
    pub fn need_eq(&mut self, t: Ty) {
        self.need(t, "PartialEq", 0);
    }

    pub fn need(&mut self, t: Ty, what: &'static str, depth: u32) {
        if self.contents_apart(t) {
            let records = match self.f.shape(t) {
                Shape::Class(c) => self.family(c).members.clone(),
                _ => Vec::new(),
            };
            let what = "a comparison of containers that hold what several places share, by what is in them";
            self.error_for(what, records);
            return;
        }
        self.need_contents(t, what, depth);
    }

    fn need_contents(&mut self, t: Ty, what: &'static str, depth: u32) {
        if depth > 8 {
            return;
        }
        let n = self.f.node(t).clone();
        if let Shape::Class(c) = &n.shape {
            let family = self.family(c).clone();
            if family.storage == Storage::Pooled && !self.contents_apart(t) {
                // They are compared by their places in the pool.
                let index = self.plan.family_of.get(c);
                let mut looked_for: Vec<String> = self.looked_for.clone();
                looked_for.retain(|c| self.plan.family_of.get(c) == index);
                if looked_for.is_empty() {
                    looked_for.push(c.clone());
                }
                if what != "Ord" && looked_for.iter().any(|c| self.asks_contents(c)) {
                    self.error(by_their_equals(&family.name));
                }
                return;
            }
            if what != "Ord" && self.told_equal(c) {
                self.error(by_their_equals(&family.name));
                return;
            }
            if self.is_exception(c) {
                return;
            }
            let index = self.family_index(c);
            if family.form == Form::Constants {
                self.derives.entry(index).or_default().insert(what);
                return;
            }
            let own = |g: &Self, m: &str| {
                family.members.iter().find_map(|c| g.p.implementation(c, m).map(|o| (o, m.to_string())))
            };
            let compares = own(self, "compareTo/1");
            if what == "Ord" {
                if compares.is_some() {
                    self.want(Wanted::Order(index));
                } else {
                    self.error(format!("the natural order of {}, which has none", family.name));
                }
                return;
            }
            let equal = own(self, "equals/1");
            // What Rust derives compares each field, as a record does that says nothing else.
            let record = match equal {
                None => family.members.iter().all(|m| self.p.classes[m].kind == ClassKind::Record),
                Some(_) => self.compares_all(&family),
            };
            if equal.is_none() && !record && family.shared {
                self.derives.entry(index).or_default().insert(if what == "Hash" {
                    "same Hash"
                } else {
                    "same"
                });
                return;
            }
            if equal.is_none() && !record {
                // Objects that are only ever equal to themselves.
                self.repair(Repair::Pool(family.name.clone()));
                return;
            }
            if equal.is_some() && !record {
                self.want(if what == "Hash" { Wanted::Hash(index) } else { Wanted::Equal(index) });
                return;
            }
            if self.derives.entry(index).or_default().insert(what) {
                let before = std::mem::take(&mut self.errors);
                let classes: std::collections::BTreeSet<String> =
                    family.members.iter().flat_map(|m| super::lineage(self.p, m)).collect();
                for m in classes {
                    for x in self.p.classes[&m].fields.clone() {
                        self.need(self.f.fields[&(m.clone(), x.name)], what, depth + 1);
                    }
                }
                let mut errors = std::mem::replace(&mut self.errors, before);
                if !errors.is_empty() {
                    // Records can say it themselves, part by part.
                    let records = |m: &&String| self.p.classes[*m].kind == ClassKind::Record;
                    let records: Vec<String> = family.members.iter().filter(records).cloned().collect();
                    errors = errors
                        .into_iter()
                        .map(|mut e| {
                            if equal.is_none() {
                                e.records.extend(records.iter().cloned());
                            }
                            e
                        })
                        .collect();
                    self.refused.insert((index, what), errors.iter().cloned().collect());
                    self.errors.append(&mut errors);
                }
            } else if let Some(refused) = self.refused.get(&(index, what)).cloned() {
                // Here as well: each place is left open by itself.
                for Place { what, records, .. } in refused {
                    self.error_for(what, records);
                }
            }
            return;
        }
        if n.shape == Shape::Fn && what == "PartialEq" {
            if self.f.is_pointer(t) && !self.told_apart(t) {
                self.error("whether two functions are the same");
            }
            return;
        }
        if !self.library_has(&n.shape, what) && what != "PartialEq" {
            self.error(format!("{what} of a {:?}", n.shape));
        }
        if what == "Ord" && !self.pooled_node(t) && matches!(n.shape, Shape::Prim(Type::F64 | Type::F32)) {
            self.error("a sorted container of floating-point numbers");
        }
        for a in &n.args {
            self.need(*a, what, depth + 1);
        }
    }

    // ---- order

    /// Two operands that `<` compares as `compareTo` does, if there are such.
    pub fn comparable(&mut self, a: &Expr, b: &Expr) -> Option<(String, String)> {
        let t = self.f.of(a);
        match self.f.shape(t) {
            Shape::Prim(Type::F32 | Type::F64) => None,
            Shape::Prim(_) => {
                let (a, b) = (self.prim(a), self.prim(b));
                Some((tight(&a.0, if a.1 == AS { 0 } else { a.1 }, 51), tight(&b.0, b.1, 51)))
            }
            Shape::Str => {
                let (x, y) = (self.val(a, false), self.val(b, false));
                let (x, y) = (self.solid(x, false), self.solid(y, false));
                let both = x.mode == Mode::Place
                    && y.mode == Mode::Place
                    && self.f.dynamic(x.ty)
                    && self.f.dynamic(y.ty);
                if both {
                    return Some((x.code, y.code));
                }
                // A loan from a container is a `&String`, which has no order with a `&str`.
                if self.string_loan(a, &x) || self.string_loan(b, &y) {
                    let whole = |v: &Val, loan: bool| {
                        let code = tight(&v.code, v.prec, ATOM);
                        if loan || v.mode == Mode::Place { format!("{code}[..]") } else { format!("*{code}") }
                    };
                    return Some((whole(&x, self.string_loan(a, &x)), whole(&y, self.string_loan(b, &y))));
                }
                Some((self.exact_str(&x), self.exact_str(&y)))
            }
            Shape::Class(c) if self.family(c).form == Form::Constants => {
                self.need(t, "Ord", 0);
                Some((self.val(a, false).code, self.val(b, false).code))
            }
            Shape::Lib(_) => {
                let (x, y) = (self.val(a, false), self.val(b, false));
                let (x, y) = (self.solid(x, false), self.solid(y, false));
                let whole = |v: &Val| match v.mode {
                    Mode::Own | Mode::Place => v.code.clone(),
                    _ => match v.code.strip_prefix('&') {
                        Some(of) => of.to_string(),
                        None => format!("*{}", tight(&v.code, v.prec, ATOM)),
                    },
                };
                Some((whole(&x), whole(&y)))
            }
            _ => None,
        }
    }

    fn string_loan(&self, e: &Expr, v: &Val) -> bool {
        let given =
            matches!(&e.kind, ExprKind::Local(n) if self.locals.get(n).is_some_and(|l| l.param.is_some()));
        !given
            && v.mode == Mode::Ref
            && v.code.chars().all(|c| c.is_alphanumeric() || c == '_')
            && self.f.dynamic(v.ty)
    }

    fn exact_str(&mut self, v: &Val) -> String {
        if matches!(v.mode, Mode::Place | Mode::Own) && self.f.dynamic(v.ty) {
            format!("{}.as_str()", tight(&v.code, v.prec, ATOM))
        } else {
            self.text_ref(v)
        }
    }

    /// The order of two values, as an `Ordering`.
    pub fn compare_vals(&mut self, a: Val, b: Val) -> (String, u8) {
        let (mut a, mut b) = (self.solid(a, false), self.solid(b, false));
        // Two lengths compare as they are.
        if let Shape::Prim(Type::I32 | Type::I64) = self.f.shape(a.ty)
            && let (Some(x), Some(y)) = (as_size(&a.code), as_size(&b.code))
        {
            (a, b) = (Val { code: x, prec: ATOM, ..a }, Val { code: y, prec: ATOM, ..b });
        }
        let sides = (a.code.clone(), b.code.clone());
        // A method reaches through a loan by itself.
        if let Some(code) = a.code.strip_prefix('*') {
            a = Val { code: code.to_string(), prec: ATOM, ..a };
        }
        let lend = |b: &Val| match b.code.strip_prefix('*') {
            Some(code) => code.to_string(),
            None => format!("&{}", tight(&b.code, b.prec, UNARY)),
        };
        match self.f.shape(a.ty).clone() {
            Shape::Prim(kind @ (Type::F32 | Type::F64)) => {
                // A literal does not say which kind it is of.
                let first = if a.code.ends_with(|c: char| c.is_ascii_digit())
                    && a.code.trim_start_matches('-').starts_with(|c: char| c.is_ascii_digit())
                {
                    format!("{}_{}", a.code, prim(&kind))
                } else {
                    a.code
                };
                (format!("{}.total_cmp({})", tight(&first, a.prec, ATOM), lend(&b)), ATOM)
            }
            Shape::Prim(_) => {
                let code = format!("{}.cmp({})", tight(&a.code, a.prec, ATOM), lend(&b));
                self.compared = Some((sides.0, sides.1, code.clone()));
                (code, ATOM)
            }
            Shape::Str | Shape::Builder => {
                if a.mode == Mode::Place
                    && b.mode == Mode::Place
                    && self.f.dynamic(a.ty) == self.f.dynamic(b.ty)
                {
                    return (format!("{}.cmp(&{})", tight(&a.code, a.prec, ATOM), b.code), ATOM);
                }
                // A loan of a text that can be copied: another such loan, or through it.
                if sides.0.starts_with('*') && a.mode == Mode::Own {
                    return match sides.1.strip_prefix('*') {
                        Some(b) if is_name(b) => (format!("{}.cmp({b})", a.code), ATOM),
                        _ => (format!("({}).cmp({})", sides.0, self.exact_str(&b)), ATOM),
                    };
                }
                // What a loan of a text is compared with is lent as one, too.
                let whole =
                    |g: &Self, v: &Val| matches!(v.mode, Mode::Place | Mode::Own) && g.f.dynamic(v.ty);
                let other = if !whole(self, &a) && whole(self, &b) && !b.code.starts_with('*') {
                    format!("&{}", tight(&b.code, b.prec, UNARY))
                } else {
                    self.exact_str(&b)
                };
                let (a, b) = (self.exact_str(&a), other);
                (format!("{}.cmp({b})", tight(&a, if a.starts_with('&') { UNARY } else { ATOM }, ATOM)), ATOM)
            }
            Shape::Class(c) => {
                if self.family(&c).form == Form::Constants {
                    self.need(a.ty, "Ord", 0);
                    let code = format!("{}.cmp(&{})", tight(&a.code, a.prec, ATOM), b.code);
                    self.compared = Some((sides.0, sides.1, code.clone()));
                    return (code, ATOM);
                }
                let Some(owner) = self.p.implementation(
                    &self.family(&c).members.first().cloned().unwrap_or_default(),
                    "compareTo/1",
                ) else {
                    return (self.error(format!("the natural order of {c}, which has none")), ATOM);
                };
                let key = (owner, "compareTo/1".to_string());
                if self.pooled(&c)
                    && (self.queues_order || self.compares_once(&key))
                    && let Some(order) = self.compared_within(&key, &a, &b)
                {
                    return order;
                }
                let level = self.world_of(&key);
                if level == 0 {
                    let i = self.family_index(&c);
                    self.want(Wanted::Order(i));
                    let b = if self.is_copy(b.ty) {
                        format!("&{}", tight(&b.code, b.prec, UNARY))
                    } else {
                        self.adapt_ref(&b, false)
                    };
                    return (format!("{}.cmp({b})", tight(&a.code, a.prec, ATOM)), ATOM);
                }
                self.want(Wanted::Method(key.clone()));
                self.world(level);
                let name = self.method_name(&key);
                let b = self.adapt_ref(&b, false);
                let sign = if self.f.orders.contains(&key) { "" } else { ".cmp(&0)" };
                (format!("{}.{name}({b}, world){sign}", tight(&a.code, a.prec, ATOM)), ATOM)
            }
            Shape::Entry | Shape::List if self.partly_ordered(a.ty).is_some() => {
                let lent = match b.code.strip_prefix('*') {
                    Some(code) => code.to_string(),
                    None => self.adapt_ref(&b, false),
                };
                let a_code = tight(&a.code, a.prec, ATOM);
                if self.partly_ordered(a.ty) == Some(true) {
                    return (format!("{a_code}.cmp({lent})"), ATOM);
                }
                (format!("{a_code}.partial_cmp({lent}).unwrap()"), ATOM)
            }
            Shape::Lib(_) => {
                self.need(a.ty, "Ord", 0);
                let b = self.adapt_ref(&b, false);
                (format!("{}.cmp({b})", tight(&a.code, a.prec, ATOM)), ATOM)
            }
            s => (self.error(format!("the order of two {s:?}")), ATOM),
        }
    }

    /// Whether the method compares one field of the two objects, and does nothing else.
    fn compares_once(&self, method: &MethodKey) -> bool {
        let field = |e: &Expr| matches!(&e.kind, ExprKind::Field { obj, .. } if !matches!(obj.kind, ExprKind::Field { .. }));
        let order = self.p.methods[method].body.as_ref().and_then(|b| super::orders::compared(b));
        order.is_some_and(
            |e| matches!(&e.kind, ExprKind::Op(name, args) if name == "compare" && args.iter().all(field)),
        )
    }

    /// What the method compares two objects by, written out for these two.
    fn compared_within(&mut self, method: &MethodKey, a: &Val, b: &Val) -> Option<(String, u8)> {
        let p = self.p;
        let m = &p.methods[method];
        let mut order = super::orders::compared(m.body.as_ref()?)?;
        let this = Param { name: "this".into(), ty: Type::Class(method.0.clone(), Vec::new()) };
        rewrite(&mut order, &mut |e| {
            if matches!(e.kind, ExprKind::This) {
                e.kind = ExprKind::Local(this.name.clone());
            }
        });
        let locals = self.locals.clone();
        let within = std::mem::replace(&mut self.method, method.clone());
        self.bind(&[this, m.params[0].clone()], &[a.clone(), b.clone()]);
        let out = self.ordering(&order);
        self.method = within;
        self.locals = locals;
        Some(out)
    }

    /// The order of two sizes that are `usize` as they are, such as lengths.
    fn sizes_compared(&mut self, a: &Expr, b: &Expr) -> Option<(String, u8)> {
        if !a.ty.is_int() || !self.natural(a) || !self.natural(b) {
            return None;
        }
        let (a, b) = (self.index_code(a), self.index_code(b));
        let sizes = !a.0.contains(" as ") && !b.0.contains(" as ");
        sizes.then(|| (format!("{}.cmp(&{})", tight(&a.0, a.1, ATOM), tight(&b.0, b.1, UNARY)), ATOM))
    }

    /// A number whose sign says how two things compare, as an `Ordering`.
    pub fn ordering(&mut self, e: &Expr) -> (String, u8) {
        match &e.kind {
            ExprKind::Int(n) => (
                format!(
                    "Ordering::{}",
                    if *n < 0 {
                        "Less"
                    } else if *n > 0 {
                        "Greater"
                    } else {
                        "Equal"
                    }
                ),
                ATOM,
            ),
            // The greatest first.
            ExprKind::Op(name, args)
                if name == "compare"
                    && args.iter().all(|a| matches!(a.kind, ExprKind::Unary { op: UnOp::Neg, .. })) =>
            {
                let turned = args.iter().rev().filter_map(|a| match &a.kind {
                    ExprKind::Unary { e, .. } => Some((**e).clone()),
                    _ => None,
                });
                let kind = ExprKind::Op(name.clone(), turned.collect());
                self.ordering(&Expr { kind, ..e.clone() })
            }
            ExprKind::Op(name, args) if name == "compare" => {
                if let Some(order) = self.sizes_compared(&args[0], &args[1]) {
                    return order;
                }
                let (a, b) = self.both(&args[0], &args[1]);
                self.compare_vals(a, b)
            }
            ExprKind::Op(name, args) if name == "call" && args.len() == 3 => {
                let (a, b) = (self.val(&args[1], false), self.val(&args[2], false));
                self.order(&args[0], a, b)
            }
            ExprKind::Op(name, args) if name == super::orders::THEN => {
                let first = self.ordering(&args[0]);
                let mut code = tight(&first.0, first.1, ATOM);
                let mut more = &args[1];
                while let ExprKind::Op(name, args) = &more.kind
                    && name == super::orders::THEN
                {
                    code = format!("{code}.then_with(|| {})", self.ordering(&args[0]).0);
                    more = &args[1];
                }
                (format!("{code}.then_with(|| {})", self.ordering(more).0), ATOM)
            }
            ExprKind::Call { method, recv: Some(a), args, .. } if method == "compareTo/1" => {
                let (a, b) = (self.val(a, false), self.val(&args[0], false));
                self.compare_vals(a, b)
            }
            ExprKind::Call { .. }
                if super::signs::called(self.p, e).is_some_and(|k| self.f.orders.contains(&k)) =>
            {
                let code = self.val(e, false).code;
                (code.strip_suffix(" as i32").unwrap_or(&code).to_string(), ATOM)
            }
            ExprKind::Op(name, _) if name == "str.compare_ignore_case" => {
                let code = self.val(e, false).code;
                (code.strip_suffix(" as i32").unwrap_or(&code).to_string(), ATOM)
            }
            ExprKind::Unary { op: UnOp::Neg, e } => {
                let v = self.ordering(e);
                (format!("{}.reverse()", tight(&v.0, v.1, ATOM)), ATOM)
            }
            // `c != 0 ? c : more`
            ExprKind::Cond { c, t, e: other } => {
                if let ExprKind::Binary { op, l, r } = &c.kind
                    && matches!(r.kind, ExprKind::Int(0))
                    && matches!(op, BinOp::Ne | BinOp::Eq)
                {
                    let (first, then) = if *op == BinOp::Ne { (t, other) } else { (other, t) };
                    if same_value(l, first) {
                        let a = self.ordering(first);
                        let b = self.ordering(then);
                        return (format!("{}.then_with(|| {})", tight(&a.0, a.1, ATOM), b.0), ATOM);
                    }
                }
                let c = self.cond(c, t);
                let a = self.ordering(t);
                self.leave(c.1);
                let b = self.ordering(other);
                super::expr::either(&c.0, a, b)
            }
            // `a - b` is how some compare numbers.
            ExprKind::Binary { op: BinOp::Sub, l, r } if e.ty.is_int() => {
                if let Some(order) = self.sizes_compared(l, r) {
                    return order;
                }
                let (a, b) = (self.val(l, false), self.val(r, false));
                self.compare_vals(a, b)
            }
            _ => {
                let v = self.prim(e);
                (format!("{}.cmp(&0)", tight(&v.0, v.1, ATOM)), ATOM)
            }
        }
    }

    /// Compares `a` and `b` in the order that the function `by` gives.
    pub fn order(&mut self, by: &Expr, a: Val, b: Val) -> (String, u8) {
        match &by.kind {
            ExprKind::Null => self.compare_vals(a, b),
            ExprKind::Op(name, args) if name.starts_with("cmp.") => match name.as_str() {
                "cmp.natural" => self.compare_vals(a, b),
                "cmp.reverse" => self.compare_vals(b, a),
                "cmp.reversed" => self.order(&args[0], b, a),
                "cmp.by" => {
                    // By a number turned around: the greatest first.
                    if let ExprKind::Lambda { body, .. } = &args[0].kind
                        && let [Stmt { kind: StmtKind::Return(Some(key)), line }] = &body[..]
                        && let ExprKind::Unary { op: UnOp::Neg, e: key } = &key.kind
                    {
                        let key = Stmt { kind: StmtKind::Return(Some((**key).clone())), line: *line };
                        let mut by = args[0].clone();
                        let ExprKind::Lambda { body, .. } = &mut by.kind else { unreachable!() };
                        *body = vec![key];
                        let (x, y) = (self.applied(&by, &[b]), self.applied(&by, &[a]));
                        return self.compare_vals(x, y);
                    }
                    let (x, y) = (self.applied(&args[0], &[a]), self.applied(&args[0], &[b]));
                    self.compare_vals(x, y)
                }
                "cmp.by_with" => {
                    let (x, y) = (self.applied(&args[0], &[a]), self.applied(&args[0], &[b]));
                    self.order(&args[1], x, y)
                }
                "cmp.then" | "cmp.then_with" => {
                    let first = self.order(&args[0], a.clone(), b.clone());
                    let more = if name == "cmp.then_with" {
                        let (x, y) = (self.applied(&args[1], &[a]), self.applied(&args[1], &[b]));
                        self.order(&args[2], x, y)
                    } else if matches!(&args[1].ty, Type::Fn(p, _) if p.len() == 2) {
                        self.order(&args[1], a, b)
                    } else {
                        let (x, y) = (self.applied(&args[1], &[a]), self.applied(&args[1], &[b]));
                        self.compare_vals(x, y)
                    };
                    (format!("{}.then_with(|| {})", tight(&first.0, first.1, ATOM), more.0), ATOM)
                }
                "cmp.by_key" | "cmp.by_value" | "cmp.by_key_with" | "cmp.by_value_with" => {
                    let side = |g: &Self, v: &Val| {
                        let i = usize::from(name.starts_with("cmp.by_value"));
                        g.entry_part(v, i)
                    };
                    let (x, y) = (side(self, &a), side(self, &b));
                    if name.ends_with("_with") { self.order(&args[0], x, y) } else { self.compare_vals(x, y) }
                }
                _ => {
                    // `None` comes before every other value.
                    let first = name == "cmp.nulls_first";
                    let plain = matches!(&args[0].kind, ExprKind::Op(n, _) if n == "cmp.natural");
                    let (x, y) = (self.adapt_ref(&a, true), self.adapt_ref(&b, true));
                    if plain && first {
                        return (format!("{}.cmp(&{y})", tight(&x, UNARY, ATOM)), ATOM);
                    }
                    let there = |g: &Self, n: &str, v: &Val| Val {
                        code: n.into(),
                        prec: ATOM,
                        mode: if g.is_copy(v.ty) { Mode::Own } else { Mode::Ref },
                        null: false,
                        boxed: false,
                        ty: v.ty,
                    };
                    let (m, n) = (self.free_name("x"), self.free_name("y"));
                    let (l, r) = (there(self, &m, &a), there(self, &n, &b));
                    let inner = self.order(&args[0], l, r).0;
                    let (p, q) = if first { (&x, &y) } else { (&y, &x) };
                    (
                        format!(
                            "match ({x}, {y}) {{\n(Some({m}), Some({n})) => {inner},\n_ => {}.is_some().cmp(&{}.is_some()),\n}}",
                            tight(p, UNARY, ATOM),
                            tight(q, UNARY, ATOM)
                        ),
                        BLOCK,
                    )
                }
            },
            ExprKind::Lambda { params, body, .. } => {
                if let Some(e) = super::orders::compared(body) {
                    let locals = self.locals.clone();
                    self.bind(params, &[a, b]);
                    let out = self.ordering(&e);
                    self.locals = locals;
                    return out;
                }
                let (locals, ret) =
                    (self.locals.clone(), std::mem::replace(&mut self.ret, super::body::Ret::Ordering));
                self.bind(params, &[a, b]);
                self.around.push(Around::Function);
                let code = self.block(body, &super::body::Tail::Return);
                self.around.pop();
                self.ret = ret;
                self.locals = locals;
                (format!("{{\n{code}}}"), BLOCK)
            }
            ExprKind::Cond { c, t, e } if crate::infer::pure(c) => {
                let test = self.cond(c, t);
                let first = self.order(t, a.clone(), b.clone());
                self.leave(test.1);
                let other = self.order(e, a, b);
                super::expr::either(&test.0, first, other)
            }
            _ => {
                let v = self.applied(by, &[a, b]);
                (format!("{}.cmp(&0)", tight(&v.code, v.prec, ATOM)), ATOM)
            }
        }
    }

    /// The key or the value of an entry.
    pub fn entry_part(&self, v: &Val, i: usize) -> Val {
        let t = self.f.arg(v.ty, i);
        let code = format!("{}.{i}", tight(&v.code, v.prec, ATOM));
        let null = self.f.null(t);
        if !self.pair {
            return Val { code, prec: ATOM, mode: Mode::Place, null, boxed: false, ty: t };
        }
        if self.is_copy(t) {
            return Val { code: format!("*{code}"), prec: UNARY, mode: Mode::Own, null, boxed: false, ty: t };
        }
        Val { code, prec: ATOM, mode: Mode::Ref, null, boxed: false, ty: t }
    }

    /// `|a, b| ..`, comparing elements of type `elem` that are lent to it.
    pub fn comparator(&mut self, by: &Expr, elem: Ty) -> String {
        let (x, y) = match &by.kind {
            ExprKind::Lambda { params, .. } => (
                snake(params[0].name.split('#').next().unwrap_or("a")),
                snake(params[1].name.split('#').next().unwrap_or("b")),
            ),
            _ => ("a".to_string(), "b".to_string()),
        };
        let (x, y) = (self.free_name(&x), self.free_name(&y));
        let copy = self.is_copy(elem);
        let null = self.f.null(elem);
        // It is given loans; what can be copied is read through them, the id of an object right away.
        let id = copy && !null && matches!(self.f.shape(elem), Shape::Class(c) if self.pooled(c));
        let v = |n: &str| Val {
            code: if copy && !id { format!("*{n}") } else { n.to_string() },
            prec: if copy && !id { UNARY } else { ATOM },
            // The loan of an element that can be missing is one of the `Option` itself.
            mode: match (copy, null) {
                (true, _) => Mode::Own,
                (_, true) => Mode::Place,
                _ => Mode::Ref,
            },
            ty: elem,
            null,
            boxed: false,
        };
        self.names_used.insert(x.clone());
        self.names_used.insert(y.clone());
        let code = self.order(by, v(&x), v(&y));
        self.names_used.remove(&x);
        self.names_used.remove(&y);
        if id { format!("|&{x}, &{y}| {}", code.0) } else { format!("|{x}, {y}| {}", code.0) }
    }

    /// What `by` compares, where that is one key of each element that can be copied: `|e| key`, and
    /// whether it puts the greatest first.
    pub fn one_key(&mut self, by: &Expr, elem: Ty) -> Option<(String, String, bool)> {
        self.compared = None;
        let order = self.comparator(by, elem);
        let (x, y, code) = self.compared.take()?;
        let (params, body) = order.strip_prefix('|')?.split_once("| ")?;
        let (p, q) = params.split_once(", ")?;
        let (a, b) = (p.trim_start_matches('&'), q.trim_start_matches('&'));
        let back = !mentions(&x, a);
        let (first, other) = if back { (b, a) } else { (a, b) };
        if code != body || mentions(&x, other) || replace_word(&x, first, other) != y {
            return None;
        }
        Some((p.to_string(), replace_word(&x, first, a), back))
    }

    // ---- function values

    /// Makes the parameters of a function other names of values that are there already.
    pub fn bind(&mut self, params: &[Param], args: &[Val]) {
        for (p, a) in params.iter().zip(args) {
            let mode = match a.mode {
                Mode::Own if !self.is_copy(a.ty) => Mode::Place,
                Mode::Place if self.is_copy(a.ty) => Mode::Own,
                m => m,
            };
            let l = Local {
                null: a.null,
                declared: true,
                boxed: a.boxed,
                ..Local::new(&tight(&a.code, a.prec, UNARY), mode, a.ty)
            };
            self.locals.insert(p.name.clone(), l);
        }
    }

    /// The function `f` applied to `args`: its body, where it is written out and one expression.
    pub fn applied(&mut self, f: &Expr, args: &[Val]) -> Val {
        if let ExprKind::Lambda { params, body, .. } = &f.kind
            && let [Stmt { kind: StmtKind::Return(Some(e)), .. }] = &body[..]
            && args.iter().zip(params).all(|(a, p)| crate_simple(&a.code) || count(e, &p.name) <= 1)
        {
            let locals = self.locals.clone();
            self.bind(params, args);
            let v = self.val(e, false);
            self.locals = locals;
            return v;
        }
        if let ExprKind::Op(name, _) = &f.kind
            && name == "fn.identity"
        {
            return args[0].clone();
        }
        let ty = self.f.of(f);
        if let ExprKind::Op(name, functions) = &f.kind
            && args.iter().all(|a| crate_simple(&a.code))
            && let Some((code, prec)) = self.composed(f, name, functions, args)
        {
            return self.own_val(code, prec, *self.f.node(ty).args.last().expect("a function has a result"));
        }
        let callee = match &f.kind {
            ExprKind::Lambda { .. } => format!("({})", self.closure_value(f)),
            _ if let Some(name) = self.closure_named(f) => name,
            _ => {
                let v = self.val(f, false);
                let v = self.solid(v, false);
                if matches!(f.kind, ExprKind::Local(_)) { v.code } else { callee(&v) }
            }
        };
        self.called(callee, ty, args)
    }

    pub fn called(&mut self, callee: String, ty: Ty, args: &[Val]) -> Val {
        let types = self.f.node(ty).args.clone();
        let mut list = Vec::new();
        let node = self.f.root(ty.node);
        for (i, (a, t)) in args.iter().zip(&types).enumerate() {
            let null = self.f.null(*t);
            let changed = !self.is_copy(*t) && self.d.mutable_given.contains(&(node, i));
            list.push(if changed { self.adapt_mut(a.clone(), null) } else { self.adapt_ref(a, null) });
        }
        if let Some(level) = self.world_of_functions(node) {
            self.world(level);
            list.push("world".into());
        }
        let ret = *types.last().expect("a function has a result");
        let code = format!("{callee}({})", list.join(", "));
        let (code, prec) = if self.function_fails(node) { self.unfold(code) } else { (code, ATOM) };
        Val { code, prec, mode: Mode::Own, ty: ret, null: self.f.null(ret), boxed: false }
    }

    /// `map.contains_key(k)`, where the program looks whether a map has a value for a key.
    pub fn has_key(&mut self, value: &Expr, there: bool, ty: Ty) -> Option<Val> {
        let ExprKind::Op(get, args) = &value.kind else { return None };
        if get != "map.get" || self.f.null(self.f.arg(self.f.of(&args[0]), 1)) {
            return None;
        }
        let has = Val { ty, null: false, ..self.op(value, "map.has", args, false) };
        let not = Val { code: format!("!{}", tight(&has.code, has.prec, UNARY)), prec: UNARY, ..has.clone() };
        Some(if there { has } else { not })
    }

    /// A function as a value that outlives this place: `move |x: i32| ..`, with copies of what it
    /// uses from here.
    pub fn closure_value(&mut self, e: &Expr) -> String {
        self.closure(e, true)
    }

    /// The copies that a function takes with it of the locals it reads, and whether it reads any.
    fn kept(&mut self, reads: BTreeMap<String, &Expr>) -> (String, bool) {
        let (mut lets, mut moved) = (String::new(), false);
        for (n, read) in reads {
            let Some(l) = self.narrow.get(&n).or(self.locals.get(&n)).cloned() else { continue };
            moved = true;
            if *self.f.shape(l.ty) == Shape::Fn && !self.is_copy(l.ty) && l.param.is_some() && !l.owned {
                // What a loan of a function leads to has no copy.
                self.own_param(&n);
            }
            if l.object {
                self.need_place(self.group.clone(), l.param);
            }
            // A copy goes along with the function, unless it is only lent here.
            if self.is_copy(l.ty) && !l.rust.contains('*') {
                continue;
            }
            let (code, l) = self.kept_as(&n, l, Some(read));
            lets.push_str(&code);
            self.narrow.remove(&n);
            self.locals.insert(n.clone(), l);
        }
        (lets, moved)
    }

    /// The local for a function that outlives it, which reads it there: a copy, unless nothing else
    /// has a use for it.
    fn kept_as(&mut self, n: &str, l: Local, read: Option<&Expr>) -> (String, Local) {
        let v = self.local_val(&l);
        let read = read.filter(|_| l.mode == Mode::Own && self.is_value(l.ty));
        let own = self.to_own(v, read, l.null, self.f.dynamic(l.ty)).0;
        let name = snake(n.split('#').next().unwrap_or(n));
        (format!("let {name} = {own};\n"), Local { mode: Mode::Own, rust: name, param: None, ..l })
    }

    fn closure(&mut self, e: &Expr, keeps: bool) -> String {
        let ExprKind::Lambda { params, body, .. } = &e.kind else { unreachable!("asked with a function") };
        let ty = self.f.of(e);
        let alone = std::mem::take(&mut self.alone) && !self.f.is_pointer(ty);
        let given = std::mem::take(&mut self.given_away);
        let first = std::mem::take(&mut self.first_given);
        let node = self.f.root(ty.node);
        let types = self.f.node(ty).args.clone();
        let saved = (self.locals.clone(), self.narrow.clone(), self.aliases.clone(), self.this.clone());
        let built = self.built.clone();
        let (mut lets, mut moved) = (String::new(), false);
        if keeps {
            let mut seen = BTreeMap::new();
            // How often the object is named, and those of its fields that have a name here.
            let (mut this, mut named, mut fields) = (0, 0, BTreeSet::new());
            walk(
                body,
                &mut |x| match &x.kind {
                    ExprKind::Local(n) => {
                        seen.entry(n.clone()).or_insert(x);
                    }
                    ExprKind::This => this += 1,
                    ExprKind::Field { obj, name, .. }
                        if matches!(obj.kind, ExprKind::This)
                            && built
                                .get(name)
                                .is_some_and(|l| l.mode != Mode::Own || l.rust.contains('*')) =>
                    {
                        named += 1;
                        fields.insert(name.clone());
                    }
                    _ => {}
                },
                &mut |_| {},
            );
            (lets, moved) = self.kept(seen);
            let this = this > named;
            for n in fields {
                moved = true;
                let (code, l) = self.kept_as(&n, built[&n].clone(), None);
                lets.push_str(&code);
                self.built.insert(n, l);
            }
            if this {
                moved = true;
                match self.this {
                    This::Index | This::Copied | This::BuiltIndex => {}
                    This::Borrowed if self.pooled(&self.this_class.clone()) => {
                        self.need_place(self.group.clone(), None);
                    }
                    _ => {
                        let t = self.this_class.clone();
                        let family = self.family(&t).clone();
                        if let Some(this) = self.this_counted() {
                            lets.push_str(&format!("let this = {this};\n"));
                            self.this = This::Built;
                        } else if family.storage == Storage::Value && self.this == This::Borrowed {
                            lets.push_str("let this = self.clone();\n");
                            self.this = This::Built;
                        } else {
                            self.repair(Repair::Pool(family.name.clone()));
                        }
                    }
                }
            }
        }
        let mut names = Vec::new();
        for (i, (p, t)) in params.iter().zip(&types).enumerate() {
            let copy = self.is_copy(*t);
            let null = self.f.null(*t);
            let place = (node, i);
            let changed = self.d.mutable_given.contains(&place);
            let mode = if copy {
                Mode::Own
            } else if changed {
                Mode::Mut
            } else {
                Mode::Ref
            };
            let local = Local { null, declared: true, given: Some(place), ..Local::new("", mode, *t) };
            let rust = self.declare(&p.name, local);
            let kind = self.param_ty(*t, changed);
            let used = super::body::uses(body, &p.name);
            // What a function takes is known where it goes, if that is a call or a plain function.
            let kind =
                if !first && (given || self.f.is_pointer(ty)) { String::new() } else { format!(": {kind}") };
            let word = if used { self.mut_word(&p.name) } else { "_" };
            names.push(format!("{word}{rust}{kind}"));
        }
        let ret = *types.last().expect("a function has a result");
        let outer = self.function.replace(node);
        let nothing = *self.f.shape(ret) == Shape::Void;
        let ret_kind = if nothing { super::body::Ret::Nothing } else { super::body::Ret::Value(ret) };
        let ret_ = std::mem::replace(&mut self.ret, ret_kind);
        // Only what the program itself calls can give a failure to its caller.
        let around = std::mem::take(&mut self.around);
        if !self.f.called.contains(&node) {
            self.around.clone_from(&around);
            self.around.push(Around::Function);
        }
        let (pre, top) = (std::mem::take(&mut self.pre), std::mem::take(&mut self.top));
        let code = match &body[..] {
            _ if self.function_fails(node) => {
                let code = self.body_code(body);
                let code = code.trim_end();
                let one = !code.contains(['\n', ';']);
                if one { code.to_string() } else { format!("{{\n{code}\n}}") }
            }
            [Stmt { kind: StmtKind::Return(Some(e)), .. }] if !nothing => {
                let code = self.own(e, ret);
                if self.pre.is_empty() {
                    code
                } else {
                    format!("{{\n{}{code}\n}}", std::mem::take(&mut self.pre))
                }
            }
            _ => {
                let tail = if nothing { super::body::Tail::None } else { super::body::Tail::Return };
                let code = self.block(body, &tail);
                match super::given::unmarked(&code).strip_suffix(";\n") {
                    Some(one) if !one.contains('\n') && (gives_nothing(one) || is_call(body, one)) => {
                        one.to_string()
                    }
                    _ => format!("{{\n{code}}}"),
                }
            }
        };
        (self.pre, self.top) = (pre, top);
        self.around = around;
        self.ret = ret_;
        self.function = outer;
        (self.locals, self.narrow, self.aliases, self.this) = saved;
        self.built = built;
        if let Some(level) = self.d.fn_world.get(&node) {
            names.push(format!("world: &{}World", if *level == 2 { "mut " } else { "" }));
        }
        let word = if keeps && moved { "move " } else { "" };
        // `?` turns what it is given into any error, and `None` can be one of anything: with nothing
        // else to say which, the type does.
        let fails = self.function_fails(node);
        let null = !nothing && self.f.null(ret);
        let open = fails && code.contains("Ok(") && !code.contains("Err(")
            || null && code.contains("None") && !code.contains("Some(");
        let closure = if alone && open {
            let ret = if nothing { "()".to_string() } else { self.ty_with(ret, null) };
            let ret = if fails { format!("Result<{ret}, {}>", self.error_type()) } else { ret };
            let body = if code.starts_with('{') { code } else { format!("{{ {code} }}") };
            format!("{word}|{}| -> {ret} {body}", names.join(", "))
        } else {
            format!("{word}|{}| {code}", names.join(", "))
        };
        if lets.is_empty() { closure } else { format!("{{\n{lets}{closure}\n}}") }
    }

    /// The name of a closure that nobody keeps.
    fn closure_named(&self, e: &Expr) -> Option<String> {
        match &e.kind {
            ExprKind::Op(name, args) if name == "needed" => self.closure_named(&args[0]),
            ExprKind::Local(n) => self.locals.get(n).filter(|l| l.closure).map(|l| l.rust.clone()),
            _ => None,
        }
    }

    /// `let check = |s: &str| s.len() > 2;`, for a function that is only called here and lent to
    /// others.
    pub fn let_closure(&mut self, core: &str, e: &Expr, ty: Ty) -> Option<String> {
        let own = Repair::Own(self.method.clone(), core.to_string());
        let plain = matches!(e.kind, ExprKind::Lambda { .. }) && !self.f.is_pointer(ty) && !self.f.null(ty);
        if !plain || self.d.has(&own) {
            return None;
        }
        self.alone = true;
        let code = self.closure(e, false);
        let changing = Repair::Changing(self.f.root(ty.node));
        let second = if self.d.has(&changing) { String::new() } else { self.mark(changing) };
        let l = Local { closure: true, declared: true, ..Local::new("", Mode::Own, ty) };
        let name = self.declare(core, l);
        // rustc says where `mut` is not needed.
        Some(format!("let mut {name} = {second}{}{code};", self.mark(own)))
    }

    /// A function lent to a call.
    pub fn lend_function(&mut self, e: &Expr, null: bool, changing: bool) -> String {
        if let Some(name) = self.closure_named(e) {
            let word = if self.changing(self.f.of(e)) { "mut " } else { "" };
            return if null { format!("Some(&{word}{name})") } else { format!("&{word}{name}") };
        }
        if let ExprKind::Lambda { .. } = &e.kind {
            let ty = self.f.of(e);
            self.given_away = true;
            let code = self.closure(e, false);
            let code = if self.changing(ty) {
                format!("&mut {code}")
            } else {
                format!("&{}{code}", self.mark(Repair::Changing(self.f.root(ty.node))))
            };
            return if null { format!("Some({code})") } else { code };
        }
        let before = std::mem::replace(&mut self.names_functions, true);
        self.given_away = matches!(e.kind, ExprKind::Op(..));
        let mut v = self.val(e, false);
        self.given_away = false;
        self.names_functions = before;
        if changing {
            v = self.apart_from_world(v);
        }
        if v.null && null {
            return self.lend_counted(e, v);
        }
        let v = self.solid(v, false);
        // One that is only made to be lent needs nobody to count who has it.
        if let ExprKind::Op(..) = &e.kind
            && let Some(closure) = v.code.strip_prefix("Rc::new(").and_then(|c| c.strip_suffix(')'))
            && closure.trim_start_matches("move ").starts_with('|')
            && !closure.contains('\n')
        {
            let ty = self.f.of(e);
            let closure = closure.trim_start_matches("move ");
            let word = if self.changing(ty) {
                "mut ".to_string()
            } else {
                self.mark(Repair::Changing(self.f.root(ty.node)))
            };
            let code = format!("&{word}{closure}");
            return if null { format!("Some({code})") } else { code };
        }
        let code = match v.mode {
            Mode::Ref if self.is_bare_loan(e) => v.code,
            Mode::Ref => format!("&**{}", tight(&v.code, v.prec, UNARY)),
            _ if v.code.starts_with("Rc::new(")
                && v.code.ends_with(')')
                && super::given::closing(&v.code[7..]) == Some(v.code.len() - 8) =>
            {
                format!("&{}", &v.code["Rc::new(".len()..v.code.len() - 1])
            }
            _ => format!("&*{}", tight(&v.code, v.prec, UNARY)),
        };
        if null { format!("Some({code})") } else { code }
    }

    /// Lends what is behind an `Rc` that can be missing.
    pub fn lend_counted(&mut self, e: &Expr, v: Val) -> String {
        let base = tight(&v.code, v.prec, ATOM);
        match v.mode {
            _ if v.code == "None" => v.code,
            Mode::Ref if self.is_bare_loan(e) => v.code,
            Mode::Ref | Mode::Mut => format!("{base}.map(Rc::as_ref)"),
            Mode::Own | Mode::Place => format!("{base}.as_deref()"),
        }
    }

    /// Whether a loan is one of the value itself, not of the `Rc` that holds it: parameters lend
    /// what is behind it.
    pub fn is_bare_loan(&self, e: &Expr) -> bool {
        if let ExprKind::Cond { t, e: other, .. } = &e.kind {
            return self.is_bare_loan(t) || self.is_bare_loan(other);
        }
        let ExprKind::Local(n) = &e.kind else {
            let class = &self.this_class;
            return matches!(e.kind, ExprKind::This)
                && !self.is_exception(class)
                && self.is_shared(class)
                && self.this == This::Borrowed
                && !self.by_count(class, &self.group);
        };
        self.narrow.get(n).or_else(|| self.locals.get(n)).is_some_and(|l| l.param.is_some() && !l.owned)
    }

    /// Whether values of the type are behind an `Rc` that is copied with them.
    pub fn is_counted(&self, t: Ty) -> bool {
        match self.f.shape(t) {
            Shape::Fn => !self.f.is_pointer(t),
            Shape::Class(c) => !self.is_exception(c) && !self.pooled(c) && self.is_shared(c),
            _ => false,
        }
    }

    /// The type of the loans that methods return: of an `Rc` itself, which can be copied then.
    pub fn loan_ty(&mut self, t: Ty, null: bool, exclusive: bool) -> String {
        if !self.is_counted(t) || exclusive {
            return self.param_ty_as(t, null, exclusive);
        }
        let inner = format!("&{}", self.ty_there(t));
        if null { format!("Option<{inner}>") } else { inner }
    }

    /// The closure that runs `f` on elements as an iterator gives them: its parameters and body.
    /// `lent` says that the iterator lends even the elements it owns, as `filter` does.
    pub fn inline(&mut self, f: &Expr, elems: &[(Ty, Mode)], lent: bool, body_kind: Inline) -> (String, Val) {
        let saved = (self.locals.clone(), self.narrow.clone(), self.aliases.clone());
        let mut patterns = Vec::new();
        let mut args = Vec::new();
        let empty = Vec::new();
        let (params, body) = match &f.kind {
            ExprKind::Lambda { params, body, .. } => (params, Some(body)),
            _ => (&empty, None),
        };
        for (i, (t, mode)) in elems.iter().enumerate() {
            let copy = self.is_copy(*t);
            let mark = if lent && (copy || *mode == Mode::Ref) { "&" } else { "" };
            let mode = if copy {
                Mode::Own
            } else if lent {
                Mode::Ref
            } else {
                *mode
            };
            let mark = if copy && !lent && elems[i].1 == Mode::Ref { "&" } else { mark };
            let null = self.f.null(*t);
            // The loan of an element that can be missing is one of the `Option` itself.
            let mode = if null && mode == Mode::Ref { Mode::Place } else { mode };
            let l = Local { null, declared: true, ..Local::new("", mode, *t) };
            let core = params
                .get(i)
                .map_or_else(|| format!("{}#given", ["x", "y", "z"][i.min(2)]), |p| p.name.clone());
            let used = body.is_none_or(|b| super::body::uses(b, &core));
            if *self.f.shape(*t) == Shape::Entry
                && !null
                && let Some(b) = body
                && let Some(want) = super::parts::wanted(b, &core)
            {
                let parts = if i == 0 { std::mem::take(&mut self.parts) } else { Vec::new() };
                let part = Part { ty: *t, mode: elems[i].1, parts };
                patterns.push(self.tuple_apart(&core, &part, &want, lent));
                continue;
            }
            if *self.f.shape(*t) == Shape::Entry
                && let Some(b) = body
                && let Some(sides) = super::body::entry_uses(b, &core)
            {
                patterns.push(self.apart(&core, *t, elems[i].1, lent, i == 0 && self.pair, sides));
                continue;
            }
            let rust = self.declare(&core, l);
            let word = if self.d.mutable_locals.contains(&(self.method.clone(), core.clone())) {
                "mut "
            } else {
                ""
            };
            patterns.push(match used {
                true if !mark.is_empty() && !word.is_empty() => format!("{mark}({word}{rust})"),
                true => format!("{mark}{word}{rust}"),
                false => "_".to_string(),
            });
            let l = self.locals[&core].clone();
            args.push(self.local_val(&l));
        }
        let ty = self.f.of(f);
        let ret = self.f.node(ty).args.last().copied();
        let (pre, top) = (std::mem::take(&mut self.pre), std::mem::take(&mut self.top));
        // What an effect fails with leaves the loop that it is in.
        let around = self.around.len();
        if body_kind != Inline::Effect {
            self.around.push(Around::Function);
        }
        let mut out = match body.map(|b| &b[..]) {
            Some([Stmt { kind: StmtKind::Return(Some(e)), .. }]) if matches!(body_kind, Inline::Stream) => {
                let s = self.stream(e);
                Val { mode: s.mode, ..self.own_val(s.code, ATOM, s.elem) }
            }
            Some([Stmt { kind: StmtKind::Return(Some(e)), .. }]) => {
                let v = self.val(e, false);
                match body_kind {
                    Inline::Value => {
                        // What an element lends can go on as a loan.
                        let from_loan = elems.iter().all(|(_, m)| *m == Mode::Ref) && !self.passing(e);
                        if v.mode != Mode::Own && !self.is_copy(v.ty) && from_loan && !v.null {
                            let code = self.adapt_ref(&v, false);
                            let code = if v.mode == Mode::Place && self.is_text(v.ty) {
                                format!("{}.as_str()", v.code)
                            } else {
                                code
                            };
                            Val { code, prec: UNARY, mode: Mode::Ref, ..v }
                        } else {
                            let ret = ret.expect("a function has a result");
                            let (null, dynamic) = (self.f.null(ret), self.f.dynamic(ret));
                            let own = self.to_own(v, Some(e), null, dynamic);
                            Val { null, ..self.own_val(own.0, own.1, ret) }
                        }
                    }
                    Inline::Own => {
                        let ret = ret.expect("a function has a result");
                        let (null, dynamic) = (self.f.null(ret), self.f.dynamic(ret));
                        let own = self.to_own(v, Some(e), null, dynamic);
                        Val { null, ..self.own_val(own.0, own.1, ret) }
                    }
                    Inline::Effect => {
                        self.own_val(self.val_code_effect(v), ATOM, args.first().map_or(ty, |a| a.ty))
                    }
                    Inline::Stream => unreachable!("taken above"),
                }
            }
            Some([Stmt { kind: StmtKind::Expr(e), .. }]) => {
                let code = self.effect(e);
                self.own_val(code, ATOM, ty)
            }
            Some(body) => {
                let nothing = ret.is_none_or(|r| *self.f.shape(r) == Shape::Void);
                let kind = match ret {
                    Some(r) if !nothing => super::body::Ret::Value(r),
                    _ => super::body::Ret::Nothing,
                };
                let outer = std::mem::replace(&mut self.ret, kind);
                self.around.push(Around::Function);
                let code = self
                    .block(body, if nothing { &super::body::Tail::None } else { &super::body::Tail::Return });
                self.around.pop();
                self.ret = outer;
                let t = ret.unwrap_or(ty);
                Val { null: self.f.null(t), ..self.own_val(format!("{{\n{code}}}"), BLOCK, t) }
            }
            None => self.applied(f, &args),
        };
        self.around.truncate(around);
        let made = std::mem::replace(&mut self.pre, pre);
        self.top = top;
        if !made.is_empty() {
            out.code = format!("{{\n{made}{}\n}}", out.code);
            out.prec = BLOCK;
        }
        (self.locals, self.narrow, self.aliases) = saved;
        (patterns.join(", "), out)
    }

    /// `all.extend_from_slice(&part[from..to])`
    fn push_part(&mut self, to: &Expr, args: &[Expr]) -> Option<String> {
        let (all, of) = (self.f.of(to), self.f.of(&args[0]));
        let (elem, inner) = (self.f.arg(all, 0), self.f.arg(of, 0));
        let same = self.f.null(inner) == self.f.null(elem) && self.f.dynamic(inner) == self.f.dynamic(elem);
        if !same || !self.is_value(inner) || self.pooled_node(all) || self.pooled_node(of) {
            return None;
        }
        self.held_twice(&args[0], elem);
        let from = self.container(&args[0], false);
        let all = self.container(to, true);
        let (from, all) = (tight(&from.code, from.prec, ATOM), tight(&all.code, all.prec, ATOM));
        let (low, high) = (self.index_code(&args[1]), self.index_code(&args[2]));
        let code = part(&from, low, high);
        (!conflicts(&all, &code)).then(|| format!("{all}.extend_from_slice(&{code})"))
    }

    /// The local or the field with a list whose elements go into another one: the list itself if
    /// nothing needs it afterwards, or a loan of it.
    fn whole_list(&mut self, e: &Expr, elem: Ty) -> Option<(String, bool)> {
        let of = self.f.of(e);
        let listed = matches!(self.f.shape(of), Shape::List | Shape::Array);
        if !listed || self.pooled_node(of) || !matches!(e.kind, ExprKind::Local(_) | ExprKind::Field { .. }) {
            return None;
        }
        let inner = self.f.arg(of, 0);
        // The elements as they are.
        let same = self.f.null(inner) == self.f.null(elem) && self.f.dynamic(inner) == self.f.dynamic(elem);
        let v = self.val(e, false);
        if v.null || !same || !self.is_value(inner) {
            return None;
        }
        if self.movable(Some(e), &v) && !self.d.has(&Repair::Clone(e.id)) {
            return Some((format!("{}{}", self.mark(Repair::Clone(e.id)), v.code), false));
        }
        Some((self.adapt_ref(&v, false), true))
    }

    /// Whether `e` is a part of a text or a path that is made for it alone, and gone after it.
    fn passing(&mut self, e: &Expr) -> bool {
        let ExprKind::Op(_, args) = &e.kind else { return false };
        let path = |g: &Self, t: Ty| matches!(g.f.shape(t), Shape::Lib(name) if name == "Path");
        let lends = |t: Ty| self.is_text(t) || path(self, t);
        let Some(of) = args.first().filter(|a| lends(self.f.of(a))) else { return false };
        let v = self.val(of, false);
        v.mode == Mode::Own && !self.is_copy(v.ty) || self.passing(of)
    }

    /// Declares the key and the value of an entry that is used for nothing else: `(k, v)`.
    fn apart(&mut self, core: &str, t: Ty, mode: Mode, lent: bool, pair: bool, sides: [bool; 2]) -> String {
        let mut names = Vec::new();
        let mut locals = Vec::new();
        for (i, base) in ["k", "v"].into_iter().enumerate() {
            let part = self.f.arg(t, i);
            let copy = self.is_copy(part);
            let rust = self.free_name(base);
            self.names_used.insert(rust.clone());
            let null = self.f.null(part);
            // A copy is read through its loan; `&(k, v)` over pairs of loans takes one loan off.
            let own = mode == Mode::Own && !lent;
            let l = if own {
                Local { null, ..Local::new(&rust, Mode::Own, part) }
            } else if copy {
                Local { null, ..Local::new(&format!("*{rust}"), Mode::Own, part) }
            } else {
                Local { null, ..Local::new(&rust, Mode::Ref, part) }
            };
            locals.push(l);
            names.push(if sides[i] { rust } else { "_".to_string() });
        }
        let v = locals.pop().expect("two sides");
        let k = locals.pop().expect("two sides");
        for l in [&k, &v] {
            self.names_used.remove(l.rust.trim_start_matches('*'));
        }
        self.locals.insert(
            core.to_string(),
            Local { entry: Some((Box::new(k), Box::new(v))), ..Local::new("", Mode::Own, t) },
        );
        format!("{}({}, {})", if lent && pair { "&" } else { "" }, names[0], names[1])
    }

    fn val_code_effect(&self, v: Val) -> String {
        v.code
    }

    /// The parts of a text, as an iterator of loans of it. Empty ones at the end do not count.
    pub fn split(&mut self, args: &[Expr]) -> String {
        let ExprKind::Str(pattern) = &args[1].kind else {
            return self.error("split with a pattern that is not a literal");
        };
        let v = self.val(&args[0], false);
        let v = self.solid(v, false);
        let s = tight(&v.code, v.prec, ATOM);
        let Some(separator) = super::text::separator(pattern) else {
            return self.error(format!("the pattern {pattern:?}"));
        };
        if pattern.is_empty() {
            return format!("{s}.split(\"\").filter(|part| !part.is_empty())");
        }
        if separator.is_spaces() {
            let s = s.strip_suffix(".trim()").unwrap_or(&s);
            return format!("{s}.split_whitespace()");
        }
        let mark = separator.pattern();
        if let super::text::Separator::Class { many: true, test } = &separator {
            // A text without any at its start has no empty part there.
            let trimmed =
                matches!(&args[0].kind, ExprKind::Op(n, _) if matches!(n.as_str(), "str.trim" | "str.strip"));
            if trimmed {
                return format!("{s}.split({mark}).filter(|part| !part.is_empty())");
            }
            self.helpers.insert("split_runs");
            return format!("split_runs({}, {test})", self.text_of(&args[0]));
        }
        let whole = matches!((&args[0].kind, &separator), (ExprKind::Str(s), super::text::Separator::Text(t))
            if !s.ends_with(t.as_str()));
        let parts = if whole {
            format!("{s}.split({mark})")
        } else {
            format!("{s}.trim_end_matches({mark}).split({mark})")
        };
        if matches!(separator, super::text::Separator::Around(_)) {
            return format!("{parts}.map(str::trim)");
        }
        parts
    }

    // ---- what a loop walks over

    pub fn items(&mut self, e: &Expr, write: bool) -> Items {
        if let Some(items) = self.left(e) {
            return items;
        }
        if let Some(items) = self.document_items(e) {
            return items;
        }
        if !write && let Some(items) = self.sorted_items(e) {
            return items;
        }
        let ty = self.f.of(e);
        if let ExprKind::Op(name, args) = &e.kind {
            match name.as_str() {
                "list.view" | "same_value" => return self.items(&args[0], write),
                "map.keys" | "map.values" => {
                    let values = name == "map.values";
                    let m = self.container(&args[0], write && values);
                    let base = tight(&m.code, m.prec, ATOM);
                    let elem = self.f.arg(m.ty, usize::from(values));
                    let copy = self.is_copy(elem);
                    if m.mode == Mode::Own {
                        return Items {
                            code: format!("{base}.into_{}()", if values { "values" } else { "keys" }),
                            elem,
                            mode: Mode::Own,
                            temp: true,
                            pair: false,
                            strs: false,
                            parts: Vec::new(),
                        };
                    }
                    let write = write && values && !copy;
                    let view = if !values {
                        "keys"
                    } else if write {
                        "values_mut"
                    } else {
                        "values"
                    };
                    return Items {
                        code: format!("{base}.{view}()"),
                        elem,
                        mode: if write { Mode::Mut } else { Mode::Ref },
                        temp: false,
                        pair: false,
                        strs: false,
                        parts: Vec::new(),
                    };
                }
                "str.chars" => {
                    let v = self.val(&args[0], false);
                    let v = self.solid(v, false);
                    let elem = self.f.arg(ty, 0);
                    return Items {
                        code: format!("{}.chars()", tight(&v.code, v.prec, ATOM)),
                        elem,
                        mode: Mode::Own,
                        temp: false,
                        pair: false,
                        strs: false,
                        parts: Vec::new(),
                    };
                }
                "regex.split" | "regex.split_limit" => return self.split_items(name, args, ty),
                "str.split" => {
                    let elem = self.f.arg(ty, 0);
                    return Items {
                        code: self.split(args),
                        elem,
                        mode: Mode::Ref,
                        temp: true,
                        pair: false,
                        strs: true,
                        parts: Vec::new(),
                    };
                }
                "enum.values" => {
                    let elem = self.f.arg(ty, 0);
                    let name = self.enum_all(elem);
                    return Items {
                        code: name,
                        elem,
                        mode: Mode::Own,
                        temp: true,
                        pair: false,
                        strs: false,
                        parts: Vec::new(),
                    };
                }
                "list.sub" | "list.reversed" | "map.head" | "map.tail" | "map.range" | "set.head"
                | "set.tail" | "set.range" | "map.entries" => {
                    return self.source(e);
                }
                "stream.collect" | "stream.to_array" | "stream.to_frozen_list" => {}
                _ if name.starts_with("stream")
                    || matches!(
                        name.as_str(),
                        "str.lines"
                            | "str.lines_whole"
                            | "str.words"
                            | "str.split_all"
                            | "str.units"
                            | "sys.args"
                    ) =>
                {
                    return self.stream(e);
                }
                _ => {}
            }
        }
        if let ExprKind::Local(n) = &e.kind
            && self.holds_parts(e)
        {
            return Items {
                code: format!("{}.iter().copied()", self.locals[n].rust),
                elem: self.f.arg(ty, 0),
                mode: Mode::Ref,
                temp: false,
                pair: false,
                strs: true,
                parts: Vec::new(),
            };
        }
        if let ExprKind::Items(items) = &e.kind {
            let elem = self.f.arg(ty, 0);
            let items: Vec<String> = items.iter().map(|i| self.own(i, elem)).collect();
            return Items {
                code: format!("[{}]", items.join(", ")),
                elem,
                mode: Mode::Own,
                temp: true,
                pair: false,
                strs: false,
                parts: Vec::new(),
            };
        }
        let v = self.container(e, write);
        if self.is_queue(v.ty) {
            let base = tight(&v.code, v.prec, ATOM);
            let own = v.mode == Mode::Own;
            let code = match (own, self.queue_of(v.ty).is_empty()) {
                (true, true) => v.code,
                (true, false) => format!("{base}.into_iter().map(|it| it.0)"),
                _ => self.queue_iter(v.ty, &base),
            };
            let elem = self.f.arg(v.ty, 0);
            let mode = if own { Mode::Own } else { Mode::Ref };
            return Items { mode, temp: own, ..Items::own(code, elem) };
        }
        let elem = self.f.arg(v.ty, 0);
        let base = tight(&v.code, v.prec, ATOM);
        let write = write && !self.is_copy(elem);
        match v.mode {
            Mode::Own => Items {
                code: v.code,
                elem,
                mode: Mode::Own,
                temp: true,
                pair: false,
                strs: false,
                parts: Vec::new(),
            },
            Mode::Ref if !write => Items {
                code: v.code,
                elem,
                mode: Mode::Ref,
                temp: false,
                pair: false,
                strs: false,
                parts: Vec::new(),
            },
            Mode::Mut | Mode::Ref => {
                let (code, mode) = if write {
                    (format!("{base}.iter_mut()"), Mode::Mut)
                } else {
                    (format!("{base}.iter()"), Mode::Ref)
                };
                Items { code, elem, mode, temp: false, pair: false, strs: false, parts: Vec::new() }
            }
            Mode::Place => {
                let (mark, mode) = if write { ("&mut ", Mode::Mut) } else { ("&", Mode::Ref) };
                Items {
                    code: format!("{mark}{}", tight(&v.code, v.prec, UNARY)),
                    elem,
                    mode,
                    temp: false,
                    pair: false,
                    strs: false,
                    parts: Vec::new(),
                }
            }
        }
    }

    /// `Kind::ALL`: the constants of an enum.
    pub fn enum_all(&mut self, t: Ty) -> String {
        let Shape::Class(c) = self.f.shape(t).clone() else {
            return self.error("the constants of something that is no enum");
        };
        let i = self.family_index(&c);
        self.enum_tables.insert(i);
        format!("{}::ALL", self.type_name(&c))
    }

    /// What is at the end of the container, as an `Option`.
    pub fn end_there(&mut self, of: &Expr, front: bool, write: bool) -> Val {
        let v = self.container(of, write);
        let b = tight(&v.code, v.prec, ATOM);
        let elem = self.f.arg(v.ty, 0);
        let node = self.f.node(v.ty);
        let whole = b.chars().all(|c| c.is_alphanumeric() || "_.[]".contains(c));
        let part = match (&node.shape, front) {
            (Shape::Set, true) if whole => "first",
            (Shape::Set, false) if whole => "last",
            (Shape::Deque, _) if node.made.contains(&Made::Heap) => "peek",
            (Shape::Deque, true) => "front",
            (Shape::Deque, false) => "back",
            (Shape::Set, true) => "iter().next",
            (Shape::Set, false) => "iter().next_back",
            (_, true) => "first",
            _ => "last",
        };
        let suffix = if write && !self.is_copy(elem) { "_mut" } else { "" };
        let mut code = format!("{b}.{part}{suffix}()");
        if self.is_queue(v.ty) && !self.queue_of(v.ty).is_empty() {
            code = format!("{b}.peek().map(|it| &it.0)");
        }
        self.lent(code, elem, write)
    }

    /// Takes the first or last element out, as an `Option`.
    pub fn take_code(&mut self, op: &str, q: &Val) -> String {
        let base = tight(&q.code, q.prec, ATOM);
        let node = self.f.node(q.ty);
        let heap = node.made.contains(&Made::Heap);
        let list = matches!(node.shape, Shape::List | Shape::Array);
        let front = op.ends_with("front") || op.ends_with("first");
        match (heap, list, front) {
            (true, ..) if self.queue_of(q.ty).is_empty() => format!("{base}.pop()"),
            (true, ..) => format!("{base}.pop().map(|it| it.0)"),
            (_, true, false) => format!("{base}.pop()"),
            (_, true, true) => format!("(!{base}.is_empty()).then(|| {base}.remove(0))"),
            (_, _, true) => format!("{base}.pop_front()"),
            _ => format!("{base}.pop_back()"),
        }
    }

    // ---- failing operations

    /// Whether something that catches it could see a failure raised here.
    pub fn seen(&self, kind: &str) -> Option<String> {
        let class = self.p.failures.get(kind)?;
        (self.fate(class, false) != Fate::End).then(|| class.clone())
    }

    /// A base, or a digit, as Rust takes it.
    pub fn radix(&mut self, e: &Expr) -> String {
        let (code, prec) = self.prim(e);
        match e.kind {
            ExprKind::Int(_) => code,
            _ => format!("{} as u32", tight(&code, prec, AS)),
        }
    }

    /// What `parse` gives for the text `from`, or the failure that it is no number.
    pub fn parsed(&mut self, name: &str, parse: String, from: &Expr, ty: Ty) -> Val {
        match self.seen(&self.failure_of(name)) {
            Some(class) => {
                let text = self.text_of(from);
                let shown = text.strip_prefix('&').filter(|t| !t.ends_with(']')).unwrap_or(&text).to_string();
                // What a call gives is asked for once, for the number and for the message.
                let mut calls = shown.contains('?') || shown.matches('(').count() > 1;
                let twice = |e: &Expr| matches!(e.kind, ExprKind::Call { .. } | ExprKind::Concat(_));
                walk_expr(from, &mut |e| calls |= twice(e), &mut |_| {});
                // No text at all is no number either.
                if name.starts_with("int.")
                    && let v = self.val(from, false)
                    && v.null
                    && let Some(at) = parse.find(&shown)
                {
                    let none = v.code == "None";
                    let place = if none { "None::<&str>".to_string() } else { self.adapt_ref(&v, true) };
                    let level = if place.starts_with(['*', '&']) { UNARY } else { ATOM };
                    let place = tight(place.trim_end_matches(".copied()"), level, ATOM);
                    let none = self.library_error(&class, Some("\"Cannot parse null string\"".into()));
                    let text = self.free_name("text");
                    let error = format!("format!(\"For input string: \\\"{{{text}}}\\\"\")");
                    let error = self.library_error(&class, Some(error));
                    let parse = format!("{}{text}{}", &parse[..at], &parse[at + shown.len()..]);
                    let code = self.unfold(format!(
                        "{place}.ok_or_else(|| {none}).and_then(|{text}| {parse}.map_err(|_| {error}))"
                    ));
                    return self.own_val(code.0, code.1, ty);
                }
                if calls && let Some(at) = parse.find(&shown) {
                    let name = self.free_name("text");
                    let error = format!("format!(\"For input string: \\\"{{{name}}}\\\"\")");
                    let error = self.library_error(&class, Some(error));
                    let parse = format!("{}{name}{}", &parse[..at], &parse[at + shown.len()..]);
                    let code = self.unfold(format!("{parse}.map_err(|_| {error})"));
                    return self.own_val(format!("{{ let {name} = {text}; {} }}", code.0), BLOCK, ty);
                }
                let message = match self.message_of(name, Some(from)) {
                    Some(message) => message,
                    None if is_name(&shown) => {
                        format!("format!(\"For input string: \\\"{{{shown}}}\\\"\")")
                    }
                    None => format!("format!(\"For input string: \\\"{{}}\\\"\", {shown})"),
                };
                let error = self.library_error(&class, Some(message));
                let code = self.unfold(format!("{parse}.map_err(|_| {error})"));
                self.own_val(code.0, code.1, ty)
            }
            None => {
                self.panics = true;
                self.own_val(format!("{parse}.unwrap()"), ATOM, ty)
            }
        }
    }

    /// The value of an `Option`, or the failure that its lack is.
    pub fn or_fail(&mut self, option: String, kind: &str, message: Option<String>) -> String {
        let class = self.failure_class(kind);
        let fate = self.fate(&class, false);
        self.or_failure(option, fate, &class, message)
    }

    /// The index `at` into the list `base`, if it is one, else the failure that it is not.
    fn within(&mut self, base: &str, at: &str, or_end: &str, fate: Fate, class: &str, says: &str) -> String {
        let number = at.strip_suffix(" as usize").unwrap_or(at);
        let message = super::text::told(says, &[number, &format!("{base}.len()")]);
        let found = format!("Some({at}).filter(|at| *at <{or_end} {base}.len())");
        self.or_failure(found, fate, class, Some(message))
    }

    /// An operation on a part that may not be there, after the test that it is. `None` where
    /// nothing sees that it is not: Rust ends the program then.
    fn in_range(&mut self, e: &Expr, name: &str, args: &[Expr], write: bool, top: bool) -> Option<Val> {
        if crate::failures::ranges(name).is_empty()
            || std::mem::take(&mut self.ranged)
            || name.starts_with("sb.") && !top
        {
            return None;
        }
        let kinds = crate::failures::apart_from_null(e);
        if kinds.is_empty() {
            return None;
        }
        let classes: BTreeSet<String> = kinds.iter().map(|k| self.failure_class(k)).collect();
        let fates: Vec<Fate> = classes.iter().map(|c| self.fate(c, true)).collect();
        let Some(fate) = fates.into_iter().find(|f| *f != Fate::End) else {
            self.panics = true;
            return None;
        };
        // The numbers are there once, for the test and for the operation.
        let mut with = args.to_vec();
        let mut before = String::new();
        let mut names = Vec::new();
        for i in [0, 2] {
            // What the numbers are tested against is there once as well.
            let Some(a) = with.get_mut(i).filter(|_| i == 0 || name == "array.copy") else { continue };
            if place(a) {
                continue;
            }
            let v = self.container(a, i == 2 || write);
            let rust = self.free_name(if i == 0 { "source" } else { "target" });
            let mutable = if v.mode == Mode::Own && (i == 2 || write) { "mut " } else { "" };
            before.push_str(&format!("let {mutable}{rust} = {};\n", v.code));
            self.names_used.insert(rust.clone());
            let core = format!("({name} {i})");
            self.locals.insert(core.clone(), Local { declared: true, ..Local::new(&rust, v.mode, v.ty) });
            a.kind = ExprKind::Local(core);
            names.push(rust);
        }
        for (i, a) in with.iter_mut().enumerate().skip(1) {
            let simple = matches!(a.kind, ExprKind::Local(_) | ExprKind::Int(_));
            if !a.ty.is_int() || simple || name == "array.copy" && i == 2 {
                continue;
            }
            let rust = self.free_name(["", "from", "to", "to", "count"][i.min(4)]);
            let size = self.natural(a);
            let code = if size { self.index(a) } else { self.prim(a).0 };
            before.push_str(&format!("let {rust} = {code};\n"));
            self.names_used.insert(rust.clone());
            let core = format!("({name} {i})");
            let ty = self.f.int(self.f.of(a));
            let local = Local { size, natural: size, declared: true, ..Local::new(&rust, Mode::Own, ty) };
            self.locals.insert(core.clone(), local);
            a.kind = ExprKind::Local(core);
            names.push(rust);
        }
        let number = |g: &mut Self, i: usize| g.prim(&with[i]).0;
        let tests = match name {
            "array.copy_of" => {
                let n = number(self, 1);
                let message = Some(format!("({n}).to_string()"));
                let class = self.failure_class("Size");
                let size = self.or_failure(format!("usize::try_from({n}).ok()"), fate, &class, message);
                before.push_str(&format!("{size};\n"));
                Vec::new()
            }
            _ => self.out_of_range(name, &with),
        };
        for (test, kind, message) in tests {
            let class = self.failure_class(kind);
            let fate = self.fate(&class, true);
            // Rust's own test ends the program where nothing sees the failure.
            if fate != Fate::End {
                let error = self.library_error(&class, Some(message));
                let raised = self.raise(error, None, fate, false);
                before.push_str(&format!("if {test} {{ {raised} }}\n"));
            }
        }
        (self.ranged, self.top) = (true, top);
        let v = self.op(e, name, &with, write);
        names.iter().for_each(|n| {
            self.names_used.remove(n);
        });
        if top {
            self.pre.push_str(&before);
            return Some(v);
        }
        Some(Val { code: format!("{{\n{before}{}\n}}", v.code), prec: BLOCK, ..v })
    }

    /// Whether the bound of a random number is more than nothing for sure.
    fn positive(&self, bounds: &[Expr]) -> bool {
        match bounds {
            [n] => match &n.kind {
                ExprKind::Int(n) => *n > 0,
                ExprKind::Binary { op: BinOp::Add, l, r } => {
                    self.natural(n) && self.natural(l) && matches!(r.kind, ExprKind::Int(1..))
                }
                _ => false,
            },
            [a, b] => matches!((&a.kind, &b.kind), (ExprKind::Int(a), ExprKind::Int(b)) if a < b),
            _ => false,
        }
    }

    /// The range of the `n` elements of the array that begin at `from`, in one piece if it has to be
    /// `whole`.
    fn part(&mut self, array: &Expr, from: &Expr, n: &Expr, whole: bool) -> String {
        let first = self.index_code(from);
        let start = if first.0 == "0" { String::new() } else { tight(&first.0, first.1, 36) };
        let end = if start.is_empty() { n.clone() } else { after(from, n) };
        if matches!(&end.kind, ExprKind::Op(name, of) if name == "array.len" && same_place(&of[0], array)) {
            return format!("{start}..");
        }
        // `cells[row * width..][..width]`
        if start.contains([' ', '(']) && !whole {
            let n = self.index_code(n);
            return format!("{start}..][..{}", tight(&n.0, n.1, 36));
        }
        let end = match self.sized_index(&end) {
            Some(end) => tight(&end.0, end.1, 36),
            None if start.is_empty() => {
                let n = self.index_code(n);
                tight(&n.0, n.1, 36)
            }
            None => {
                let n = self.index_code(n);
                format!("{} + {}", tight(&first.0, first.1, 75), tight(&n.0, n.1, 76))
            }
        };
        format!("{start}..{end}")
    }

    /// When the numbers of an operation name no part of what it works on: each test, with the
    /// failure and what that says.
    fn out_of_range(&mut self, name: &str, args: &[Expr]) -> Vec<(String, &'static str, String)> {
        let below = |g: &Self, i: usize, code: &(String, u8)| {
            (!g.natural(&args[i]))
                .then(|| super::numbers::compared(BinOp::Lt, code, &("0".to_string(), ATOM)))
        };
        let any = |tests: Vec<Option<String>>| tests.into_iter().flatten().collect::<Vec<_>>().join(" || ");
        let sizes: Vec<bool> = args.iter().map(|a| self.natural(a)).collect();
        let size = |i: usize, code: &(String, u8)| match code.0.strip_suffix(" as i32") {
            _ if matches!(args[i].kind, ExprKind::Int(_)) => code.0.clone(),
            Some(size) if sizes[i] && size.chars().all(|c| c.is_alphanumeric() || c == '_') => size.into(),
            _ => format!("({} as usize)", tight(&code.0, code.1, AS)),
        };
        let of = if name == "str.from_range" { 0 } else { usize::from(name == "sb.push_range") };
        let length = self.count(&args[of]);
        let first = self.prim(&args[of + 1]);
        let (from, start) = (first.0.clone(), size(of + 1, &first));
        let index = match name {
            "str.from_range" | "sb.push_range" => "TextIndex",
            _ if name.starts_with("sb.") => "TextIndex",
            "list.sub" | "list.swap" => "Index",
            _ => "ArrayIndex",
        };
        let told = self.is_told(&self.failure_class(index));
        let one = |at: &str| match told {
            true => super::text::told("Index {} out of bounds for length {}", &[at, &length]),
            false => "\"an index out of bounds\"".to_string(),
        };
        let low = below(self, of + 1, &first);
        match name {
            "sb.set_len" => vec![(any(vec![low]), index, one(&from))],
            "sb.insert" => vec![(any(vec![low, Some(format!("{start} > {length}"))]), index, one(&from))],
            "sb.delete_at" | "sb.set_char" => {
                vec![(any(vec![low, Some(format!("{start} >= {length}"))]), index, one(&from))]
            }
            "list.swap" => {
                let second = self.prim(&args[2]);
                let (at, end) = (second.0.clone(), size(2, &second));
                let other = any(vec![below(self, 2, &second), Some(format!("{end} >= {length}"))]);
                let test = any(vec![low, Some(format!("{start} >= {length}"))]);
                vec![(test, index, one(&from)), (other, index, one(&at))]
            }
            "array.copy" => {
                let (to, count) = (self.prim(&args[3]), self.prim(&args[4]));
                let (into, many) = (size(3, &to), size(4, &count));
                let room = self.count(&args[2]);
                let test = any(vec![
                    low,
                    below(self, 3, &to),
                    below(self, 4, &count),
                    Some(format!("{} > {length}", plus(&start, &many))),
                    Some(format!("{} > {room}", plus(&into, &many))),
                ]);
                vec![(test, index, "\"a range out of bounds\"".into())]
            }
            _ => {
                let last = self.prim(&args[of + 2]);
                let (to, end) = (last.0.clone(), size(of + 2, &last));
                let (from, to) = (tight(&from, first.1, 51), tight(&to, last.1, 51));
                let wrong = format!("{from} > {to}");
                let message = match told {
                    true => super::text::told(
                        "Range [{}, {}) out of bounds for length {}",
                        &[&from, &to, &length],
                    ),
                    false => "\"a range out of bounds\"".to_string(),
                };
                let backwards =
                    || (wrong.clone(), "Argument", "\"a range that ends before it begins\"".to_string());
                match name {
                    "sb.delete" | "sb.replace" => {
                        // What is past the end is left out.
                        let test = any(vec![low, Some(wrong), Some(format!("{start} > {length}"))]);
                        vec![(test, index, message)]
                    }
                    "str.from_range" => {
                        let test = any(vec![
                            low,
                            below(self, of + 2, &last),
                            Some(format!("{} > {length}", plus(&start, &end))),
                        ]);
                        vec![(test, index, message)]
                    }
                    "list.sub" => {
                        let past = if self.natural(&args[of + 2]) {
                            format!("{end} > {length}")
                        } else {
                            format!("{to} > {length} as i32")
                        };
                        vec![(any(vec![low, Some(past)]), index, message), backwards()]
                    }
                    // A copy can go past the end.
                    "array.copy_range" if args.len() > 3 => {
                        let test = any(vec![low, Some(wrong), Some(format!("{end} > {length}"))]);
                        vec![(test, index, message)]
                    }
                    "array.copy_range" => {
                        vec![
                            backwards(),
                            (any(vec![low, Some(format!("{start} > {length}"))]), index, message),
                        ]
                    }
                    "array.fill_range" | "array.sort_range" => {
                        vec![backwards(), (any(vec![low, Some(format!("{end} > {length}"))]), index, message)]
                    }
                    _ => {
                        vec![(any(vec![low, Some(wrong), Some(format!("{end} > {length}"))]), index, message)]
                    }
                }
            }
        }
    }

    /// An operation on a builder as a statement of its own, with what comes before it.
    fn on_builder(&mut self, e: &Expr, name: &str, args: &[Expr]) -> String {
        let outer = std::mem::take(&mut self.pre);
        self.top = true;
        let code = self.op(e, name, args, true).code;
        let before = std::mem::replace(&mut self.pre, outer);
        format!("{before}{code}")
    }

    /// Where the character of a builder starts that has the number.
    fn start_of(&mut self, builder: &Expr, number: &Expr) -> (String, u8) {
        let at = self.index_code(number);
        if at.0 == "0" || !self.f.wide(self.f.of(builder)) {
            return at;
        }
        self.helpers.insert("start_of");
        (format!("start_of({}, {})", self.text_of(builder), at.0), ATOM)
    }

    /// How many elements or units there are.
    fn count(&mut self, e: &Expr) -> String {
        let t = self.f.of(e);
        if self.is_text(t) || *self.f.shape(t) == Shape::Builder {
            let text = self.text_of(e);
            if self.f.wide(t) {
                self.helpers.insert("length");
                return format!("length({text})");
            }
            return format!("{}.len()", tight(text.trim_start_matches('&'), ATOM, ATOM));
        }
        let v = self.container(e, false);
        if let Some(parts) = parts_of_text(e, &v.code) {
            return format!("{parts}.count()");
        }
        format!("{}.len()", tight(&v.code, v.prec, ATOM))
    }

    // ---- the operations

    /// An operation for what it does.
    pub fn op_effect(&mut self, e: &Expr, name: &str, args: &[Expr]) -> String {
        let around = std::mem::replace(&mut self.looked_for, looked_for(e, name, args));
        let top = std::mem::take(&mut self.top);
        let code = match self.op_by_equals(e, name, args, false, top) {
            Some(v) => v.code,
            None => {
                self.top = top;
                self.op_effect_as_is(e, name, args)
            }
        };
        self.looked_for = around;
        code
    }

    fn op_effect_as_is(&mut self, e: &Expr, name: &str, args: &[Expr]) -> String {
        let top = std::mem::take(&mut self.top);
        match name {
            _ if super::body::frozen(self.f, e) => {
                let class = self.p.failures["Unsupported"].clone();
                let fate = self.fate(&class, false);
                if fate != Fate::End {
                    let error = self.library_error(&class, None);
                    return self.raise(error, None, fate, false).trim_end_matches(';').to_string();
                }
                self.panics = true;
                format!("panic!(\"{}\")", self.plainly(&class))
            }
            // One thread needs no lock, but the object has to be there.
            "lock" if crate::failures::absent(self.p, self.f, &args[0]) => self.insisted(&args[0]).code,
            "lock" => self.effect(&args[0]),
            crate::guards::MARK => String::new(),
            _ if name.starts_with("atomic.") => self.atomic(name, args, true),
            "out.println" | "out.print" | "err.println" | "err.print" => {
                let print = match name {
                    "out.println" => "println!",
                    "out.print" => "print!",
                    "err.println" => "eprintln!",
                    _ => "eprint!",
                };
                match args.first() {
                    None => format!("{print}()"),
                    Some(a) => {
                        if let ExprKind::Op(op, inner) = &a.kind
                            && op == "str.format"
                            && let Some(code) = self.format_call(print, inner, "")
                        {
                            return code;
                        }
                        self.format_macro(print, &[a], "")
                    }
                }
            }
            "out.flush" if self.buffered => "support::flush()".into(),
            "out.flush" => {
                self.panics = true;
                "std::io::stdout().flush().unwrap()".into()
            }
            "out.printf" | "err.printf" => {
                let print = if name.starts_with("out") { "print!" } else { "eprint!" };
                match self.format_call(print, args, "") {
                    Some(code) => code,
                    None => self.error("a format that is not a literal"),
                }
            }
            "sb.push" => {
                let mut parts = Vec::new();
                let root = chain(e, &mut parts);
                let made = matches!(&root.kind, ExprKind::Op(name, _) if name.starts_with("sb."));
                if made {
                    return self.op(e, name, args, false).code;
                }
                let v = self.val(root, true);
                if matches!(root.kind, ExprKind::Op(..)) && v.mode == Mode::Own && !v.null {
                    return self.op(e, name, args, false).code;
                }
                let v = self.solid(v, true);
                let mut codes: Vec<String> = Vec::new();
                for parts in self.in_steps(root, &parts) {
                    let mut parts_: Vec<&Expr> = Vec::new();
                    for p in parts {
                        if let ExprKind::Concat(inner) = &p.kind {
                            parts_.extend(inner)
                        } else {
                            parts_.push(p)
                        }
                    }
                    let simple =
                        parts_.iter().all(|p| p.ty == Type::Char || matches!(p.kind, ExprKind::Str(_)));
                    if simple
                        && parts_.len() > 1
                        && parts_.iter().any(|p| !matches!(p.kind, ExprKind::Str(_) | ExprKind::Char(_)))
                        && parts_.len() < 4
                    {
                        codes.extend(parts_.iter().map(|p| self.append(&v.code, &[p])));
                    } else {
                        codes.push(self.append(&v.code, &parts_));
                    }
                }
                codes.join(";\n")
            }
            "map.put" => {
                // `m.put(k, m.getOrDefault(k, 0) + 1)` is one step at the entry.
                let value = unwrapped(&args[2]);
                if let ExprKind::Binary { op, l, r } = &value.kind
                    && let ExprKind::Op(get, from) = &unwrapped(l).kind
                    && get == "map.get_or"
                    && same_place(&from[0], &args[0])
                    && same_value(&from[1], &args[1])
                    && crate::infer::pure(&args[1])
                    && !matches!(op, BinOp::Div | BinOp::Rem | BinOp::UShr)
                {
                    let m = self.container(&args[0], true);
                    let (kt, vt) = (self.f.arg(m.ty, 0), self.f.arg(m.ty, 1));
                    if !self.f.null(vt)
                        && matches!(self.f.shape(vt), Shape::Prim(p) if p.is_number())
                        && l.ty == value.ty
                        && matches!(self.f.shape(vt), Shape::Prim(p) if *p == value.ty)
                    {
                        let k = self.own(&args[1], kt);
                        let first = self.own(&from[2], vt);
                        let by = self.prim(r).0;
                        if !conflicts(&m.code, &format!("{k} {first}")) && !mentions(&by, root(&m.code)) {
                            let place = self.place_of(&m, &k, &first);
                            return format!("*{place} {}= {by}", sign(*op));
                        }
                    }
                }
                self.top = top;
                self.keyed(args, "insert", true)
            }
            "map.put_if_absent" => {
                let m = self.container(&args[0], true);
                let (kt, vt) = (self.f.arg(m.ty, 0), self.f.arg(m.ty, 1));
                let k = self.own(&args[1], kt);
                let v = self.own(&args[2], vt);
                if conflicts(&m.code, &v) {
                    // What the map is in cannot be asked while the place in it is lent.
                    let name = self.free_name("value");
                    return format!("{{ let {name} = {v}; {}; }}", self.place_of(&m, &k, &name));
                }
                self.place_of(&m, &k, &v)
            }
            "list.set" => {
                let elem = {
                    let t = self.f.of(&args[0]);
                    self.f.arg(t, 0)
                };
                let fate = self.index_fate("Index", true).0;
                if !matches!(fate, Fate::Bare | Fate::End) {
                    let v = self.own(&args[2], elem);
                    return self.store_checked(&args[0], &args[1], fate, "item", v, &args[2]);
                }
                let v = self.own(&args[2], elem);
                let l = self.container(&args[0], true);
                let place = tight(&l.code, l.prec, ATOM);
                self.store_at(&args[0], &place, &args[1], v, &args[2])
            }
            "set.add" | "list.push" | "array.push" | "deque.offer" | "deque.push_back"
            | "list.push_value" | "deque.push_front" | "deque.offer_front" | "list.push_first" => {
                self.top = top;
                self.push(name, args)
            }
            "list.remove" | "deque.remove" => {
                let l = self.container(&args[0], true);
                let base = tight(&l.code, l.prec, ATOM);
                let elem = self.f.arg(l.ty, 0);
                let (lets, test) = self.sought_in(args, elem);
                if self.is_queue(l.ty) {
                    let (first, _) = self.leave_queue(l.ty, &base, &test);
                    return first;
                }
                let gone = format!("if let Some(i) = {base}.iter().position({test}) {{ {base}.remove(i); }}");
                if lets.is_empty() { gone } else { format!("{{\n{lets}{gone}\n}}") }
            }
            "for_each" | "stream.for_each" | "iter.for_each" => {
                let write = self.changes_param(&args[1], 0);
                let items =
                    if name == "for_each" { self.items(&args[0], write) } else { self.stream(&args[0]) };
                if matches!(args[1].kind, ExprKind::Lambda { .. }) {
                    let (p, body) = self.inline(&args[1], &[(items.elem, items.mode)], false, Inline::Effect);
                    let code = body.code.trim_start_matches("{\n").to_string();
                    let code = if body.prec == BLOCK {
                        code.strip_suffix('}').unwrap_or(&code).to_string()
                    } else {
                        format!("{code};")
                    };
                    return format!("for {p} in {} {{\n{code}\n}}", items.code);
                }
                let (p, body) = self.inline(&args[1], &[(items.elem, items.mode)], false, Inline::Effect);
                format!("for {p} in {} {{\n{};\n}}", items.code, body.code)
            }
            "map.for_each" => {
                let m = self.container(&args[0], false);
                let (kt, vt) = (self.f.arg(m.ty, 0), self.f.arg(m.ty, 1));
                let (p, body) =
                    self.inline(&args[1], &[(kt, Mode::Ref), (vt, Mode::Ref)], false, Inline::Effect);
                let body = if body.prec == BLOCK { body.code } else { format!("{{\n{};\n}}", body.code) };
                let source = self.adapt_ref(&m, false);
                format!("for ({p}) in {source} {body}")
            }
            "opt.if_some" | "opt.if_some_or" => {
                let v = self.val(&args[0], false);
                let t = self.inner(v.ty);
                let mode = if self.is_copy(t) || v.mode == Mode::Own { Mode::Own } else { Mode::Ref };
                let subject = if mode == Mode::Own { v.code.clone() } else { self.adapt_ref(&v, false) };
                let (p, body) = self.inline(&args[1], &[(t, mode)], false, Inline::Effect);
                let body = if body.prec == BLOCK { body.code } else { format!("{{\n{};\n}}", body.code) };
                let mut code = format!("if let Some({p}) = {subject} {body}");
                if name == "opt.if_some_or" {
                    let (_, other) = self.inline(&args[2], &[], false, Inline::Effect);
                    let other =
                        if other.prec == BLOCK { other.code } else { format!("{{\n{};\n}}", other.code) };
                    code.push_str(&format!(" else {other}"));
                }
                code
            }
            "sb.set_len" => {
                let v = self.container(&args[0], true);
                let base = tight(&v.code, v.prec, ATOM);
                if matches!(args[1].kind, ExprKind::Int(0)) {
                    return format!("{base}.clear()");
                }
                let n = self.start_of(&args[0], &args[1]).0;
                if conflicts(&base, &n) {
                    return format!("{{ let end = {n}; {base}.truncate(end); }}");
                }
                format!("{base}.truncate({n})")
            }
            "sys.exit" => {
                let (code, prec) = self.prim(&args[0]);
                let whole = args[0].ty == Type::I64 && !matches!(args[0].kind, ExprKind::Int(_));
                let n = if whole { format!("{} as i32", tight(&code, prec, AS)) } else { code };
                format!("{}({n})", self.exit())
            }
            "todo" => self.todo(e),
            "input.close" | "sys.gc" | "list.reserve" | "list.trim" => String::new(),
            _ => {
                self.top = top;
                let v = self.op(e, name, args, false);
                v.code
            }
        }
    }

    fn exit(&self) -> &'static str {
        if self.buffered { "exit_with" } else { "std::process::exit" }
    }

    /// A place in a pool whose index is worked out with the world: the index goes first, in a local.
    fn indexed_first(&mut self, place: String, top: bool) -> (String, String) {
        if let Some((first, place)) = super::expr::first_apart(&place) {
            if top {
                self.pre.push_str(&first);
                return (place, String::new());
            }
            return (place, first);
        }
        let Some((pool, rest)) = place.split_once('[').filter(|(p, _)| p.starts_with("world.")) else {
            return (place, String::new());
        };
        let Some(index) = rest.strip_suffix(']').filter(|i| mentions(i, "world") && i.contains('(')) else {
            return (place, String::new());
        };
        let name = self.free_name("found");
        self.names_used.insert(name.clone());
        let line = format!("let {name} = {index};\n");
        let place = format!("{pool}[{name}]");
        if top {
            self.pre.push_str(&line);
            return (place, String::new());
        }
        (place, line)
    }

    /// `m.insert(k, v)`.
    fn keyed(&mut self, args: &[Expr], method: &str, _effect: bool) -> String {
        let top = std::mem::take(&mut self.top);
        let t = self.f.of(&args[0]);
        let (kt, vt) = (self.f.arg(t, 0), self.f.arg(t, 1));
        self.need_key(t);
        let k = self.own(&args[1], kt);
        let v = self.own(&args[2], vt);
        let m = self.container(&args[0], true);
        let (mut place, first) = self.indexed_first(tight(&m.code, m.prec, ATOM), top);
        let mut list = vec![("key".to_string(), k), ("value".to_string(), v)];
        let parts = [&args[1], &args[2]];
        let lets = first + &self.ahead(top, &mut place, &mut list, &args[0], &parts).unwrap_or_default();
        let code = format!("{place}.{method}({}, {})", list[0].1, list[1].1);
        if lets.is_empty() { code } else { format!("{{ {lets}{code} }}") }
    }

    /// The place of the key's value, which gets the value `first` if it has none.
    pub fn place_of(&mut self, map: &Val, key: &str, first: &str) -> String {
        let base = tight(&map.code, map.prec, ATOM);
        if is_empty_new(first) {
            format!("{base}.entry({key}).or_default()")
        } else {
            format!("{base}.entry({key}).or_insert({first})")
        }
    }

    /// `(key, value)` for each two of the items.
    pub fn pairs(&mut self, items: &[&Expr], kt: Ty, vt: Ty) -> Vec<String> {
        let functions = *self.f.shape(vt) == Shape::Fn;
        let pair = |(i, p): (usize, &[&Expr])| {
            let key = self.own(p[0], kt);
            // The others have the type of the first one.
            self.first_given = functions && i == 0 && matches!(p[1].kind, ExprKind::Lambda { .. });
            let value = self.own(p[1], vt);
            let first = functions && i == 0;
            let value = if first { super::given::as_type(&value, &self.ty(vt)) } else { value };
            format!("({key}, {value})")
        };
        items.chunks(2).enumerate().map(pair).collect()
    }

    /// A map or a set with these elements.
    fn filled(&mut self, t: Ty, items: &[String]) -> String {
        let whole = self.container_ty(t);
        let name = whole.split('<').next().unwrap_or_default();
        if items.is_empty() {
            format!("{name}::new()")
        } else {
            format!("{name}::from([{}])", items.join(", "))
        }
    }

    /// What takes a key out of a map or a set: the others keep their order, if they have one.
    pub fn removal(&mut self, t: Ty) -> &'static str {
        if self.map_kind(t) == MapKind::Linked { "shift_remove" } else { "remove" }
    }

    /// Whether two elements of the sorted set, or keys of the sorted map, can count as one by an order that
    /// the program says itself, and still be told apart.
    pub fn merges(&self, t: Ty) -> bool {
        matches!(self.f.shape(t), Shape::Set | Shape::Map)
            && self.f.node(t).made.contains(&Made::Tree)
            && matches!(self.f.shape(self.f.arg(t, 0)), Shape::Class(c)
                if self.p.implementation(c, "compareTo/1").is_some())
    }

    /// The type in Rust of the bytes in an array.
    pub fn byte_type(&self, t: Ty) -> &'static str {
        match self.f.shape(self.f.arg(t, 0)) {
            Shape::Prim(of) => super::prim(of),
            _ => "i8",
        }
    }

    /// The keys of a map, or a set's elements, are looked up: what that takes.
    pub fn need_key(&mut self, t: Ty) {
        let k = self.f.arg(t, 0);
        if self.f.node(t).made.contains(&Made::Identity)
            && let Shape::Class(c) = self.f.shape(k).clone()
        {
            let family = self.family(&c).clone();
            if family.storage != Storage::Pooled {
                self.repair(Repair::Pool(family.name.clone()));
            }
            if family.shared || self.f.node(t).made.len() > 1 {
                self.error(format!("a map or a set of {} that finds them by where they are", family.name));
            }
            return;
        }
        if let Some(class) = self.by_equals(t) {
            self.error(by_their_equals(&class));
            return;
        }
        match self.map_kind(t) {
            MapKind::Tree => self.need(k, "Ord", 0),
            MapKind::Hash | MapKind::Linked => {
                self.need(k, "PartialEq", 0);
                self.need(k, "Hash", 0);
            }
        }
    }

    /// The type has the hash code that the program's own language gives it.
    pub fn need_code(&mut self, t: Ty) {
        self.helpers.insert("HashCode");
        if matches!(self.f.shape(t), Shape::Set | Shape::Map) {
            self.helpers.insert("hash_sets");
        }
        if let Shape::Class(c) = self.f.shape(t).clone() {
            if self.told_equal(&c) {
                self.error(by_their_equals(&c));
                return;
            }
            let i = self.family_index(&c);
            if self.names.contains_key(&i) {
                self.want(Wanted::HashCode(i));
            }
        }
        for a in self.f.node(t).args.clone() {
            self.need_code(a);
        }
    }

    /// Adds one element, at the end or at the front.
    fn push(&mut self, name: &str, args: &[Expr]) -> String {
        let top = std::mem::take(&mut self.top);
        let t = self.f.of(&args[0]);
        let elem = self.f.arg(t, 0);
        let x = self.own(&args[1], elem);
        let l = self.container(&args[0], true);
        let (mut place, first) = self.indexed_first(tight(&l.code, l.prec, ATOM), top);
        let base = snake(match &args[1].kind {
            ExprKind::New { .. } | ExprKind::Call { .. } => match &args[1].ty {
                Type::Class(c, _) => &self.p.classes[c].short,
                _ => "item",
            },
            _ => "item",
        });
        let mut list = vec![(base, x)];
        let parts = [&args[1]];
        let lets = first + &self.ahead(top, &mut place, &mut list, &args[0], &parts).unwrap_or_default();
        let x = &list[0].1;
        let node = self.f.node(t).clone();
        let front = matches!(name, "deque.push_front" | "deque.offer_front" | "list.push_first");
        let code = match (&node.shape, front) {
            (Shape::Set, _) => {
                self.need_key(t);
                format!("{place}.insert({x})")
            }
            (Shape::Deque, _) if node.made.contains(&Made::Heap) => {
                format!("{place}.push({})", self.queued(t, x))
            }
            (Shape::Deque, true) => format!("{place}.push_front({x})"),
            (Shape::Deque, false) => format!("{place}.push_back({x})"),
            (_, true) => format!("{place}.insert(0, {x})"),
            _ => format!("{place}.push({x})"),
        };
        if lets.is_empty() { code } else { format!("{{ {lets}{code} }}") }
    }

    /// `|it| it == x`, and what has to be done before the search: to make what is sought.
    fn sought_in(&mut self, args: &[Expr], elem: Ty) -> (String, String) {
        // The element is a tuple, and what is looked for is one of its parts.
        let Some(Expr { kind: ExprKind::Int(at), .. }) = args.get(2) else {
            return self.sought(&args[1], elem);
        };
        let at = usize::try_from(*at).expect("the number of a part");
        let many = self.f.node(elem).args.len();
        let (lets, test) = self.sought(&args[1], self.f.arg(elem, at));
        let (it, test) = test.strip_prefix('|').and_then(|t| t.split_once("| ")).unwrap_or(("it", "false"));
        let parts: Vec<&str> =
            (0..many).map(|i| if i == at { it.trim_start_matches('&') } else { "_" }).collect();
        let lent = if it.starts_with('&') { "&" } else { "" };
        (lets, format!("|{lent}({})| {test}", parts.join(", ")))
    }

    fn sought(&mut self, x: &Expr, elem: Ty) -> (String, String) {
        let Some(class) = self.says_equals(elem) else {
            return (String::new(), self.equals_element(x, elem));
        };
        let v = self.val(x, false);
        if v.null && self.f.null(elem) {
            return (String::new(), self.equals_element(x, elem));
        }
        let (mut lets, mut other) = (String::new(), self.for_equals(&v));
        if !crate::infer::pure(x) {
            let name = self.free_name("other");
            lets = format!("let {name} = {other};\n");
            other = name;
        }
        let test = self.asks_equals(&class, "it", &other, v.null);
        let lent = if self.is_copy(elem) { "" } else { ".as_ref()" };
        let test = if self.f.null(elem) { format!("it{lent}.is_some_and(|it| {test})") } else { test };
        (lets, format!("|it| {test}"))
    }

    /// `|it| it == x`, for elements that are lent to it.
    pub fn equals_element(&mut self, x: &Expr, elem: Ty) -> String {
        self.need_eq(elem);
        let v = self.val(x, false);
        let null = self.f.null(elem);
        if v.null && !null && v.code != "None" && self.is_text(elem) == self.is_text(v.ty) {
            // What is not there is none of the elements.
            let it = match (self.is_text(elem), self.f.dynamic(elem)) {
                (true, true) => "it.as_str()",
                (true, false) => "*it",
                _ if self.is_copy(elem) => "*it",
                _ => "it",
            };
            return format!("|it| Some({it}) == {}", self.adapt_ref(&v, true));
        }
        if self.is_text(elem) && !null {
            let v = self.solid(v, false);
            let code = self.text_ref(&v);
            if self.lends_string(x, &v) == Some(true) && code == v.code {
                let (it, star) = if self.f.dynamic(elem) { ("it", "") } else { ("*it", "*") };
                return format!("|it| {it} == {star}{code}");
            }
            let code = code.strip_prefix('&').map_or(code.clone(), str::to_string);
            return format!("|it| *it == {code}");
        }
        if null && !self.is_copy(elem) && !v.boxed && v.code != "None" {
            // The elements are loans of an `Option`, and so may what is looked for be.
            let behind = self.is_counted(elem) && self.is_bare_loan(x);
            return match v.mode {
                Mode::Own | Mode::Place if v.null => format!("|it| *it == {}", v.code),
                _ => format!(
                    "|it| it.{}() == {}",
                    if behind { "as_deref" } else { "as_ref" },
                    self.adapt_ref(&v, true)
                ),
            };
        }
        if !null && !v.null && self.is_counted(elem) && self.is_bare_loan(x) {
            return format!("|it| **it == *{}", tight(&v.code, v.prec, UNARY));
        }
        let code = if self.is_copy(elem) {
            self.adapt_ref(&v, null)
        } else {
            self.adapt_ref(&v, null).trim_start_matches('&').to_string()
        };
        let star = if v.mode == Mode::Ref && !self.is_copy(elem) { "" } else { "*" };
        format!("|it| {star}it == {code}")
    }

    /// Whether what `e` has the name of is a loan of a `String`, or of its text, as far as that is known.
    fn lends_string(&self, e: &Expr, v: &Val) -> Option<bool> {
        if v.mode != Mode::Ref || !self.f.dynamic(v.ty) {
            return None;
        }
        match &e.kind {
            ExprKind::Local(n) => self.locals.get(n).filter(|l| l.param.is_none())?.string,
            // The keys of a map are.
            ExprKind::Op(op, args) if op == "entry.key" => match &args[0].kind {
                ExprKind::Local(n) => self.locals.get(n)?.entry.as_ref().map(|(k, _)| k.mode == Mode::Ref),
                _ => None,
            },
            _ => None,
        }
    }

    /// What an operation gives that looks for nothing where nothing is missing.
    pub fn finds_nothing(&mut self, name: &str, args: &[Expr], ty: Ty) -> Option<Val> {
        let [of, Expr { kind: ExprKind::Null, .. }, ..] = args else { return None };
        let of_type = self.f.of(of);
        let part = self.f.arg(of_type, usize::from(name == "map.has_value"));
        let looks = matches!(
            self.f.shape(of_type),
            Shape::List | Shape::Array | Shape::Deque | Shape::Set | Shape::Map
        );
        if !looks || self.f.null(part) || !crate::infer::pure(of) {
            return None;
        }
        let tree = matches!(self.f.shape(of_type), Shape::Set | Shape::Map)
            && self.map_kind(of_type) == MapKind::Tree;
        match name {
            // An order has no place for it.
            _ if tree && name != "map.has_value" => None,
            "has" | "map.has" | "map.has_value" | "list.remove" | "deque.remove" | "set.remove" => {
                Some(self.own_val("false", ATOM, ty))
            }
            "list.index_of" | "list.last_index_of" => Some(self.own_val("-1", UNARY, ty)),
            "map.get" | "map.remove" => {
                let code = format!("None::<{}>", self.ty_with(ty, false));
                Some(Val { null: true, ..self.own_val(code, ATOM, ty) })
            }
            "map.get_or" => Some(self.val(&args[2], false)),
            _ => None,
        }
    }

    /// A key that can be missing, for a container without a key that is: the key as code, and what a
    /// function that gets it as `it` looks up.
    fn key_there(&mut self, of: Ty, e: &Expr) -> Option<(String, &'static str)> {
        let key = self.f.arg(of, 0);
        if self.f.null(key) || !self.f.null(self.f.of(e)) || self.map_kind(of) == MapKind::Tree {
            return None;
        }
        let v = self.val_there(e, false);
        let text = self.is_text(key);
        if !v.null || v.code == "None" || text != self.is_text(v.ty) {
            return None;
        }
        let lent = text || !self.is_copy(key);
        let code = if lent { self.adapt_ref(&v, true) } else { v.code.clone() };
        Some((tight(&code, v.prec, ATOM), if lent { "it" } else { "&it" }))
    }

    /// Whether something that can be missing is in a container that has nothing missing in it.
    fn holds_what_may_miss(&mut self, of: &Val, elem: Ty, e: &Expr) -> Option<String> {
        if self.f.null(elem) || !self.f.null(self.f.of(e)) || self.is_queue(of.ty) {
            return None;
        }
        let v = self.val_there(e, false);
        if !v.null || v.code == "None" || self.is_text(elem) != self.is_text(v.ty) {
            return None;
        }
        let set = matches!(self.f.shape(of.ty), Shape::Set | Shape::Map);
        let copy = self.is_copy(elem);
        if !copy && !(self.is_text(elem) && set) {
            return None;
        }
        if let Some(class) = self.own_equals(elem).filter(|_| !set) {
            let base = tight(&v.code, v.prec, ATOM);
            let same = self.asks_equals(&class, "it", "other", false);
            let b = tight(&of.code, of.prec, ATOM);
            return Some(format!("{base}.is_some_and(|other| {b}.iter().any(|it| {same}))"));
        }
        if set {
            self.need_key(of.ty)
        } else {
            self.need_eq(elem)
        }
        let how = if *self.f.shape(of.ty) == Shape::Map { "contains_key" } else { "contains" };
        let text = self.is_text(elem);
        let base = if text { self.adapt_ref(&v, true) } else { v.code.clone() };
        let it = if text && set { "it" } else { "&it" };
        let b = tight(&of.code, of.prec, ATOM);
        // What can fail does so out here, not in a function.
        if b.contains('?') {
            return Some(format!("(if let Some(it) = {base} {{ {b}.{how}({it}) }} else {{ false }})"));
        }
        Some(format!("{}.is_some_and(|it| {b}.{how}({it}))", tight(&base, v.prec, ATOM)))
    }

    /// Whether something is one of a few constants: `matches!(name, "x" | "y")`.
    fn one_of(&mut self, among: &Expr, e: &Expr) -> Option<(String, u8)> {
        let items = match &among.kind {
            ExprKind::Items(items) => items,
            ExprKind::Op(name, args) if matches!(name.as_str(), "set.of" | "set.enum_of" | "list.of") => args,
            _ => return None,
        };
        let shown: Option<BTreeSet<String>> = items
            .iter()
            .map(unboxed)
            .map(|e| match &e.kind {
                ExprKind::Str(s) => Some(super::text::literal(s)),
                ExprKind::Int(n) => Some(n.to_string()),
                ExprKind::Char(_) => Some(self.val(e, false).code),
                ExprKind::Enum { .. } => Some(self.val(e, false).code).filter(|c| c.contains("::")),
                _ => None,
            })
            .collect();
        let shown = shown.filter(|s| !s.is_empty() && s.len() <= 16)?;
        let ty = self.f.of(&items[0]);
        let e = unboxed(e);
        let v = match e.ty {
            Type::I32 | Type::I64 | Type::Char => self.own_as(e, false, false).0,
            _ if self.is_copy(ty) && !self.is_text(ty) && !self.f.null(self.f.of(e)) => {
                let v = self.val(e, false);
                tight(&v.code, v.prec, 51)
            }
            _ if self.is_text(ty) && !self.f.null(self.f.of(e)) => self.look(e, ty),
            _ => return None,
        };
        let all = Vec::from_iter(shown);
        match &all[..] {
            [one] => Some((format!("{v} == {one}"), 50)),
            all => Some((format!("matches!({v}, {})", super::matches::one_of(all)), ATOM)),
        }
    }

    /// The key of a look-up, worked out before the map is lent where that changes the world both are
    /// in: what comes before the look-up, and the key.
    fn key_first(&mut self, map: &str, key: String, e: &Expr, top: bool) -> (String, String) {
        if !mentions(map, "world") || !mentions(&key, "world") || !self.changes_world(e) {
            return (String::new(), key);
        }
        let name = self.free_name("key");
        self.names_used.insert(name.clone());
        let (made, lent) = match (key.strip_suffix(".as_str()"), key.strip_prefix('&')) {
            (Some(made), _) => (made, format!("{name}.as_str()")),
            (None, Some(made)) => (made, format!("&{name}")),
            _ => (&*key, name.clone()),
        };
        let lets = format!("let {name} = {made};\n");
        if top {
            self.pre.push_str(&lets);
            return (String::new(), lent);
        }
        (lets, lent)
    }

    /// The loan of a key that a map or set is asked about.
    pub fn look(&mut self, k: &Expr, key: Ty) -> String {
        if self.is_size_type(key) && !self.f.null(key) {
            let (code, prec) = self.index_code(k);
            return code
                .strip_prefix('*')
                .map_or_else(|| format!("&{}", tight(&code, prec, UNARY)), str::to_string);
        }
        if self.f.null(key) {
            if *self.f.shape(key) == Shape::Str && !self.f.dynamic(key) {
                // The keys are literals, and any loan is compared with them.
                let v = self.val(k, false);
                return format!("&{}", self.adapt_ref(&v, true));
            }
            return format!("&{}", self.own(k, key));
        }
        let v = self.val(k, false);
        let v = self.solid(v, false);
        if *self.f.shape(key) == Shape::Str {
            if !self.f.dynamic(key) && v.mode == Mode::Place && self.f.dynamic(v.ty) {
                return format!("{}.as_str()", tight(&v.code, v.prec, ATOM));
            }
            // A pattern lends the `String` itself.
            let bound = matches!(k.kind, ExprKind::Field { .. }) && !v.code.contains('.');
            if v.mode == Mode::Ref && bound && self.f.dynamic(v.ty) && !self.f.dynamic(key) {
                return format!("{}.as_str()", v.code);
            }
            if v.mode == Mode::Own && self.f.dynamic(v.ty) && !self.f.dynamic(key) {
                return format!("{}.as_str()", tight(&v.code, v.prec, ATOM));
            }
            if !self.f.dynamic(key)
                && matches!(k.kind, ExprKind::Op(..))
                && self.lends_string(k, &v) == Some(true)
            {
                return format!("{}.as_str()", v.code);
            }
            // What a loop or a function value gets is a loan of a `String`.
            if v.mode == Mode::Ref
                && self.f.dynamic(v.ty)
                && !self.f.dynamic(key)
                && let ExprKind::Local(n) = &k.kind
                && let Some(l) = self.locals.get(n).filter(|l| l.param.is_none())
            {
                return match l.string {
                    Some(true) => format!("{}.as_str()", v.code),
                    Some(false) => v.code,
                    None => format!("&{}[..]", v.code),
                };
            }
            return self.text_ref(&v);
        }
        if self.is_copy(v.ty) {
            return match v.code.strip_prefix('*') {
                Some(code) => code.to_string(),
                None => format!("&{}", tight(&v.code, v.prec, UNARY)),
            };
        }
        self.adapt_ref(&v, false)
    }

    /// An optional loan from a container, copied where it can be.
    pub fn lent(&mut self, code: String, elem: Ty, write: bool) -> Val {
        let copy = self.is_copy(elem);
        if self.f.null(elem) {
            let how = match (copy, self.in_box(elem, true) || self.is_lent_as(elem), write) {
                (true, _, _) => ".copied().flatten()",
                (_, true, false) => ".and_then(|it| it.as_deref())",
                (_, false, false) => ".and_then(|it| it.as_ref())",
                (_, true, true) => ".and_then(|it| it.as_deref_mut())",
                (_, false, true) => ".and_then(|it| it.as_mut())",
            };
            let mode = match (copy, write) {
                (true, _) => Mode::Own,
                (_, true) => Mode::Mut,
                _ => Mode::Ref,
            };
            return Val {
                code: format!("{code}{how}"),
                prec: ATOM,
                mode,
                ty: elem,
                null: true,
                boxed: false,
            };
        }
        if copy {
            return Val {
                code: super::queues::copied(&code),
                prec: ATOM,
                mode: Mode::Own,
                ty: elem,
                null: true,
                boxed: false,
            };
        }
        let texts = self.is_text(elem) && !write;
        let code = if texts { format!("{code}.map(String::as_str)") } else { code };
        Val {
            code,
            prec: ATOM,
            mode: if write { Mode::Mut } else { Mode::Ref },
            ty: elem,
            null: true,
            boxed: false,
        }
    }

    /// What stands for a construct that has no counterpart.
    fn todo(&self, e: &Expr) -> String {
        let what = crate::left::marker(e).unwrap_or_default();
        format!("todo!({})", super::text::literal(&what.replace('{', "{{").replace('}', "}}")))
    }

    #[allow(clippy::too_many_lines)]
    pub fn op(&mut self, e: &Expr, name: &str, args: &[Expr], write: bool) -> Val {
        let around = std::mem::replace(&mut self.looked_for, looked_for(e, name, args));
        let top = self.top;
        let v = self
            .op_by_equals(e, name, args, write, top)
            .unwrap_or_else(|| self.op_as_is(e, name, args, write));
        self.looked_for = around;
        v
    }

    fn op_as_is(&mut self, e: &Expr, name: &str, args: &[Expr], write: bool) -> Val {
        let top = std::mem::take(&mut self.top);
        let ty = self.f.of(e);
        macro_rules! out {
            ($($code:tt)*) => {{ let code = format!($($code)*); self.own_val(code, ATOM, ty) }};
        }
        macro_rules! base {
            ($e:expr, $write:expr) => {{
                let v = self.container($e, $write);
                (tight(&v.code, v.prec, ATOM), v.ty)
            }};
        }
        #[allow(unused_macros)]
        macro_rules! number {
            ($e:expr) => {{
                let v = self.prim($e);
                tight(&v.0, v.1, ATOM)
            }};
        }
        if name == "todo" {
            let null = self.f.null(ty);
            let code = format!("{} as {}", self.todo(e), self.ty_with(ty, null));
            return Val { null, boxed: self.in_box(ty, null), ..self.own_val(code, AS, ty) };
        }
        if super::body::frozen(self.f, e) {
            let code = self.op_effect(e, name, args);
            return self.own_val(format!("{{ {code}; }}"), BLOCK, ty);
        }
        if let Some(v) = self.finds_nothing(name, args, ty) {
            return v;
        }
        if let Some(test) = super::library::made_for(name, args) {
            return out!("{test}");
        }
        if name.starts_with("stream.") {
            self.beside_steps(args);
        }
        if let Some(v) = self.signed(e, name, args, write, top) {
            return v;
        }
        if let Some(v) = self.in_range(e, name, args, write, top) {
            return v;
        }
        match name {
            // ---- any container
            "len" | "array.len" | "str.len" => {
                let code = self.length(name, &args[0]);
                self.own_val(format!("{code} as {}", super::prim(&e.ty)), AS, ty)
            }
            "is_empty" | "str.is_empty" => self.empty(&args[0], false, ty),
            "clear" if matches!(&crate::asked::unneeded(&args[0]).kind, ExprKind::Op(of, _) if of == "list.sub") =>
            {
                let ExprKind::Op(_, part) = &crate::asked::unneeded(&args[0]).kind else {
                    unreachable!("matched above")
                };
                let (b, _) = base!(&part[0], true);
                let (from, to) = (self.index_code(&part[1]), self.index_code(&part[2]));
                let from = if from.0 == "0" { String::new() } else { tight(&from.0, from.1, 36) };
                match tight(&to.0, to.1, 36) {
                    to if to == format!("{b}.len()") => out!("{b}.truncate({from})"),
                    to => out!("{b}.drain({from}..{to})"),
                }
            }
            "clear" => {
                let (b, _) = base!(&args[0], true);
                out!("{b}.clear()")
            }
            "has" | "map.has" => {
                if let ExprKind::Op(view, inner) = &args[0].kind
                    && (view == "map.keys" || view == "list.view")
                {
                    let mut again = args.to_vec();
                    again[0] = inner[0].clone();
                    return self.op(e, if view == "map.keys" { "map.has" } else { name }, &again, false);
                }
                if let Some(found) = self.one_of(&args[0], &args[1]) {
                    return self.own_val(found.0, found.1, ty);
                }
                let v = self.container(&args[0], false);
                let b = tight(&v.code, v.prec, ATOM);
                let elem = self.f.arg(v.ty, 0);
                if let Some(found) = self.holds_what_may_miss(&v, elem, &args[1]) {
                    return self.own_val(found, ATOM, ty);
                }
                let at = self.val(&args[1], false);
                if matches!(self.f.shape(v.ty), Shape::List | Shape::Array)
                    && self.is_text(elem)
                    && self.f.dynamic(elem)
                    && !self.f.null(elem)
                    && !at.null
                    && self.lends_string(&args[1], &at) == Some(true)
                {
                    self.need_eq(elem);
                    return out!("{b}.contains({})", at.code);
                }
                match self.f.shape(v.ty) {
                    Shape::Set | Shape::Map => {
                        self.need_key(v.ty);
                        let map = *self.f.shape(v.ty) == Shape::Map;
                        let k = self.look(&args[1], elem);
                        let (lets, k) = self.key_first(&b, k, &args[1], top);
                        let v = out!("{b}.contains{}({k})", if map { "_key" } else { "" });
                        in_block(&lets, v)
                    }
                    _ if self.is_copy(elem) && !self.f.null(elem) && self.says_equals(elem).is_none() => {
                        self.need_eq(elem);
                        let text = *self.f.shape(elem) == Shape::Str && self.f.dynamic(self.f.of(&args[1]));
                        let k = match text {
                            true => self.look(&args[1], elem),
                            false => {
                                let (code, prec) = self.own_as(&args[1], false, false);
                                tight(&code, prec, UNARY)
                            }
                        };
                        if self.is_queue(v.ty) {
                            let items = self.queue_iter(v.ty, &b);
                            return out!("{items}.any(|it| *it == {k})");
                        }
                        out!("{b}.contains(&{k})")
                    }
                    _ => {
                        let (lets, test) = self.sought(&args[1], elem);
                        let items = if self.is_queue(v.ty) {
                            self.queue_iter(v.ty, &b)
                        } else {
                            format!("{b}.iter()")
                        };
                        in_block(&lets, out!("{items}.any({test})"))
                    }
                }
            }
            "has_all" => {
                let from = self.stream_of(&args[1]);
                let v = self.container(&args[0], false);
                let b = tight(&v.code, v.prec, ATOM);
                let map = matches!(self.f.shape(v.ty), Shape::Set);
                if map {
                    self.need_key(v.ty);
                }
                self.need_eq(from.elem);
                let key = self.f.arg(v.ty, 0);
                let text = *self.f.shape(key) == Shape::Str;
                // Literals and texts that the program makes are looked up as each other.
                let it = match (from.mode == Mode::Own, self.f.dynamic(from.elem), self.f.dynamic(key)) {
                    (_, true, false) if text => {
                        if map {
                            "it.as_str()"
                        } else {
                            "&it.as_str()"
                        }
                    }
                    (own, false, true) if text && map => {
                        if own {
                            "it"
                        } else {
                            "*it"
                        }
                    }
                    (true, ..) => "&it",
                    (false, ..) => "it",
                };
                out!("{}.all(|it| {b}.contains({it}))", from.code)
            }
            "add_all" | "list.push_all" => {
                if let Some(items) = listed(&args[1])
                    && !self.is_queue(self.f.of(&args[0]))
                {
                    let (b, t) = base!(&args[0], true);
                    if *self.f.shape(t) == Shape::Set {
                        self.need_key(t);
                    }
                    let elem = self.f.arg(t, 0);
                    let items: Vec<String> = items.iter().map(|i| self.own(i, elem)).collect();
                    let items = format!("[{}]", items.join(", "));
                    if !conflicts(&b, &items) {
                        return out!("{b}.extend({items})");
                    }
                }
                if let ExprKind::Op(name, args_of) = &args[1].kind
                    && name == "array.copy_range"
                    && let Some(code) = self.push_part(&args[0], args_of)
                {
                    return self.own_val(code, ATOM, ty);
                }
                // What a stream gives needs no list of its own on the way.
                let from = match &args[1].kind {
                    ExprKind::Op(n, of) if n == "stream.to_frozen_list" => self.stream_of(&of[0]),
                    ExprKind::Op(n, of)
                        if n == "stream.collect"
                            && matches!(&of[1].kind, ExprKind::Op(n, _) if n == "into.list") =>
                    {
                        self.stream_of(&of[0])
                    }
                    _ => self.stream_of(&args[1]),
                };
                let (b, t) = base!(&args[0], true);
                if *self.f.shape(t) == Shape::Set {
                    self.need_key(t);
                }
                let elem = self.f.arg(t, 0);
                if !self.is_queue(t)
                    && let Some(given) = self.whole_list(&args[1], elem)
                    && !conflicts(&b, &given.0)
                {
                    let slice = given.1 && matches!(self.f.shape(t), Shape::List | Shape::Array);
                    if slice || !given.1 {
                        let how = if slice { "extend_from_slice" } else { "extend" };
                        return out!("{b}.{how}({})", given.0);
                    }
                }
                let mut code = self.owned_items(from, elem);
                if self.is_queue(t) {
                    code = self.all_queued(t, &code);
                }
                // A list that is there as a whole is no iterator to collect.
                let whole = code.strip_suffix(".into_iter()").map(str::to_string);
                let list = whole.clone().unwrap_or_else(|| format!("{code}.collect::<Vec<_>>()"));
                let code = whole.unwrap_or(code);
                if top || !mentions(&code, root(&b)) {
                    if conflicts(&b, &code) {
                        let name = self.free_name("more");
                        return self.own_val(
                            format!("{{ let {name} = {list}; {b}.extend({name}); }}"),
                            BLOCK,
                            ty,
                        );
                    }
                    return out!("{b}.extend({code})");
                }
                out!("{b}.extend({code})")
            }
            "map.put_all" => {
                let (b, t) = base!(&args[0], true);
                self.need_key(t);
                let (to_k, to_v) = (self.f.arg(t, 0), self.f.arg(t, 1));
                if let ExprKind::Op(name, given) = &args[1].kind
                    && name == "map.of"
                    && !given.iter().any(|g| matches!(g.kind, ExprKind::Items(_)))
                {
                    let pairs: Vec<String> = given
                        .chunks(2)
                        .map(|p| format!("({}, {})", self.own(&p[0], to_k), self.own(&p[1], to_v)))
                        .collect();
                    let pairs = format!("[{}]", pairs.join(", "));
                    if !conflicts(&b, &pairs) {
                        return out!("{b}.extend({pairs})");
                    }
                }
                let m = self.container(&args[1], false);
                let (kt, vt) = (self.f.arg(m.ty, 0), self.f.arg(m.ty, 1));
                let from = tight(&m.code, m.prec, ATOM);
                let mut part = |name: &str, from: Ty, to: Ty| {
                    let there = self.f.null(to) && !self.f.null(from);
                    let text =
                        *self.f.shape(from) == Shape::Str && self.f.dynamic(to) && !self.f.dynamic(from);
                    let code = match text {
                        true if self.f.null(from) => format!("{name}.map(str::to_string)"),
                        true => format!("{name}.to_string()"),
                        false => self.cloned(name, from),
                    };
                    if there { format!("Some({code})") } else { code }
                };
                let (k, v) = (part("k", kt, to_k), part("v", vt, to_v));
                out!("{b}.extend({from}.iter().map(|(k, v)| ({k}, {v})))")
            }
            "remove_all" | "retain_all" => {
                let (b, t) = base!(&args[0], true);
                let elem = self.f.arg(t, 0);
                let other = self.container(&args[1], false);
                let other_ty = other.ty;
                let o = tight(&other.code, other.prec, ATOM);
                if matches!(self.f.shape(other_ty), Shape::Set) {
                    self.need_key(other_ty);
                }
                self.need_eq(elem);
                let not = if name == "remove_all" { "!" } else { "" };
                // Both are parts of the world: the other one is out of it meanwhile.
                let (o, lets) = if mentions(&b, "world") && mentions(&o, "world") {
                    let others = self.free_name("others");
                    let lets = format!("let {others} = {o}.clone();\n");
                    (others, lets)
                } else {
                    (o, String::new())
                };
                if self.is_queue(t) {
                    let code = self.error("removeAll on a queue");
                    return self.own_val(code, ATOM, ty);
                }
                if top {
                    self.pre.push_str(&lets);
                    return out!("{b}.retain(|it| {not}{o}.contains(it))");
                }
                let changed = self.free_name("before");
                self.own_val(format!("{{ {lets}let {changed} = {b}.len(); {b}.retain(|it| {not}{o}.contains(it)); {b}.len() != {changed} }}"), BLOCK, ty)
            }
            "map.remove_if" => {
                let (b, t) = base!(&args[0], true);
                let (k, v) = (self.f.arg(t, 0), self.f.arg(t, 1));
                let not = opposite(&args[1]);
                let test = not.as_ref().unwrap_or(&args[1]);
                let (p, mut test) = self.inline(test, &[(k, Mode::Ref), (v, Mode::Ref)], false, Inline::Own);
                if not.is_none() {
                    test.code = format!("!{}", tight(&test.code, test.prec, UNARY));
                }
                let p = p.trim_start_matches('(').trim_end_matches(')');
                // `retain` lends the values for change.
                let p = p.replacen(", &", ", &mut ", 1);
                out!("{b}.retain(|{p}| {})", test.code)
            }
            "remove_if" => {
                let values = matches!(&args[0].kind, ExprKind::Op(view, _) if view == "map.values" || view == "map.keys" || view == "map.entries");
                if values {
                    let ExprKind::Op(view, inner) = &args[0].kind else { unreachable!("checked") };
                    let (b, t) = base!(&inner[0], true);
                    if view == "map.entries" {
                        let code = self.error("removeIf on a map's entries");
                        return self.own_val(code, ATOM, ty);
                    }
                    let i = usize::from(view == "map.values");
                    let elem = self.f.arg(t, i);
                    let not = opposite(&args[1]);
                    let test = not.as_ref().unwrap_or(&args[1]);
                    let (p, mut test) = self.inline(test, &[(elem, Mode::Ref)], false, Inline::Own);
                    if not.is_none() {
                        test.code = format!("!{}", tight(&test.code, test.prec, UNARY));
                    }
                    let both = if i == 1 { format!("_, {p}") } else { format!("{p}, _") };
                    let p = if i == 1 && p.starts_with('&') { format!("_, &mut {}", &p[1..]) } else { both };
                    return out!("{b}.retain(|{p}| {})", test.code);
                }
                let (b, t) = base!(&args[0], true);
                let elem = self.f.arg(t, 0);
                // The test can change what it looks at, as long as it is in a list.
                let changing = matches!(self.f.shape(t), Shape::List | Shape::Deque)
                    && !self.is_queue(t)
                    && self.changes_param(&args[1], 0)
                    && !self.is_copy(elem);
                let retain = if changing { "retain_mut" } else { "retain" };
                let mut test = self.negated_inline(&args[1], elem, changing);
                if self.is_queue(t)
                    && let Some((p, rest)) = test.strip_prefix('|').and_then(|t| t.split_once('|'))
                {
                    test = format!("|{}|{rest}", self.queued_name(t, p));
                }
                if (e.ty == Type::Void || top) && reaches(&test, &b) {
                    // The test looks at what the list is a part of: the list is out of it so long.
                    let code = self.retained(&args[0], &b, &format!("{retain}({test})"), &args[1]);
                    return self.own_val(code, ATOM, ty);
                }
                if e.ty == Type::Void || top {
                    return out!("{b}.{retain}({test})");
                }
                let before = self.free_name("before");
                self.own_val(
                    format!("{{ let {before} = {b}.len(); {b}.{retain}({test}); {b}.len() != {before} }}"),
                    BLOCK,
                    ty,
                )
            }
            "to_array"
            | "list.copy"
            | "list.frozen_copy"
            | "deque.copy"
            | "stream.to_array"
            | "stream.to_frozen_list"
            | "array.to_list"
            | "array.clone" => {
                let elem = self.f.arg(ty, 0);
                if *self.f.shape(ty) == Shape::Deque {
                    if let Some(items) = listed(&args[0]) {
                        let items: Vec<String> = items.iter().map(|i| self.own(i, elem)).collect();
                        return self.made(format!("VecDeque::from([{}])", items.join(", ")), ty);
                    }
                    let source = self.f.of(&args[0]);
                    if matches!(&args[0].kind, ExprKind::Local(_) | ExprKind::Field { .. })
                        && self.container_ty(source) == self.container_ty(ty)
                        && self.is_value(elem)
                    {
                        let v = self.container(&args[0], false);
                        return self.made(format!("{}.clone()", tight(&v.code, v.prec, ATOM)), ty);
                    }
                    let from = self.stream_of(&args[0]);
                    let code = self.owned_items(from, elem);
                    return self.made(format!("{code}.collect()"), ty);
                }
                if let ExprKind::Items(_) = &args[0].kind {
                    return self.val(&args[0], false);
                }
                if name == "array.to_list"
                    || name == "array.clone"
                    || name == "list.copy"
                    || name == "list.frozen_copy"
                    || name == "to_array"
                {
                    let simple = !matches!(&args[0].kind, ExprKind::Op(n, _) if matches!(n.as_str(), "map.keys" | "map.values" | "map.entries") || n.starts_with("stream") || n == "list.reversed" || n == "str.chars")
                        && matches!(self.f.shape(self.f.of(&args[0])), Shape::List | Shape::Array);
                    let source = self.f.arg(self.f.of(&args[0]), 0);
                    let same = self.f.null(source) == self.f.null(elem)
                        && (!self.is_text(elem) || self.f.dynamic(source) == self.f.dynamic(elem));
                    if simple && same {
                        // The copy of what nothing uses any more is what it was.
                        if let ExprKind::Local(n) = &args[0].kind
                            && self.locals.get(n).is_some_and(|l| {
                                l.mode == Mode::Own && !l.null && !l.boxed && (l.param.is_none() || l.owned)
                            })
                            && !self.narrow.contains_key(n)
                            && !self.pooled_node(self.f.of(&args[0]))
                            && !self.pooled_node(ty)
                            && !self.d.has(&Repair::Clone(e.id))
                        {
                            let v = self.val(&args[0], false);
                            let mark = self.mark(Repair::Clone(e.id));
                            return Val {
                                code: format!("{mark}{}", v.code),
                                ..self.own_val(String::new(), v.prec, ty)
                            };
                        }
                        if !self.is_value(elem)
                            && let Some(r) = self.sharing(elem)
                        {
                            self.repair(r);
                        }
                        let v = self.container(&args[0], false);
                        let code = if v.mode == Mode::Own {
                            v.code
                        } else {
                            super::queues::to_vec(&tight(&v.code, v.prec, ATOM))
                        };
                        return self.made(code, ty);
                    }
                }
                let from = self.stream_of(&args[0]);
                let code = self.owned_items(from, elem);
                let other =
                    matches!(self.f.shape(self.f.of(&args[0])), Shape::Set | Shape::Map | Shape::Deque);
                let given = code.strip_suffix(".into_iter()").filter(|_| !other);
                // A method that gives an iterator has not made a list yet.
                let lazy = matches!((&args[0].kind, &args[0].ty), (ExprKind::Call { .. }, Type::Stream(_)));
                if let Some(code) = given.filter(|_| !lazy) {
                    return self.made(code.to_string(), ty);
                }
                self.made(format!("{}.collect::<Vec<_>>()", given.unwrap_or(&code)), ty)
            }
            // ---- lists
            // Where it goes, others of its kind are queues.
            "list.new" if *self.f.shape(ty) == Shape::Deque => self.made("VecDeque::new()".into(), ty),
            "list.new" => self.made("Vec::new()".into(), ty),
            "array.empty" => {
                let n = self.array_size(&args[0]);
                self.made(if n == "0" { "Vec::new()".into() } else { format!("Vec::with_capacity({n})") }, ty)
            }
            "deque.new" => {
                let code = if self.f.node(ty).made.contains(&Made::Heap) {
                    "BinaryHeap::new()"
                } else {
                    "VecDeque::new()"
                };
                self.made(code.into(), ty)
            }
            "heap.new" | "heap.new_by" => {
                self.made_queue(e.id, args.last(), ty);
                self.made("BinaryHeap::new()".into(), ty)
            }
            "heap.copy" => {
                let elem = self.f.arg(ty, 0);
                let source = self.f.of(&args[0]);
                if self.f.node(source).made.contains(&Made::Heap) {
                    let v = self.container(&args[0], false);
                    let code = tight(&v.code, v.prec, ATOM);
                    return self.made(if v.mode == Mode::Own { code } else { format!("{code}.clone()") }, ty);
                }
                if self.f.node(source).by {
                    self.error("a queue in the order of a sorted set with an order of its own");
                }
                let from = self.stream_of(&args[0]);
                let items = self.owned_items(from, elem);
                self.made_queue(e.id, None, ty);
                let items = self.all_queued(ty, &items);
                self.made(format!("{items}.collect::<BinaryHeap<_>>()"), ty)
            }
            "list.view" | "non_null" | "same_value" | "str.same" | "stream.iter_next" => {
                let v = self.val(&args[0], write);
                if name == "non_null" && v.null && v.code != "None" {
                    let class = self.failure_class("Null");
                    let fate = self.fate(&class, false);
                    if fate != Fate::End {
                        let message = match args.get(1).map(|m| &m.kind) {
                            None => None,
                            Some(ExprKind::Str(m)) => Some(super::text::literal(m)),
                            Some(_) => Some(self.error("a message for a missing value that is worked out")),
                        };
                        let (option, mode) = self.lent_there(&v, write);
                        let code = self.or_failure(option, fate, &class, message);
                        return Val { code, prec: ATOM, mode, null: false, boxed: false, ty: v.ty };
                    }
                }
                if name == "non_null"
                    || matches!(
                        e.ty,
                        Type::I8
                            | Type::U8
                            | Type::I16
                            | Type::I32
                            | Type::I64
                            | Type::F32
                            | Type::F64
                            | Type::Bool
                            | Type::Char
                    )
                {
                    return self.solid(v, write);
                }
                v
            }
            "list.of" | "set.of" => {
                let elem = self.f.arg(ty, 0);
                let items: Option<Vec<&Expr>> = match args {
                    [Expr { kind: ExprKind::Items(items), .. }] => Some(items.iter().collect()),
                    [Expr { ty: Type::Array(_), .. }] if !matches!(self.f.shape(elem), Shape::Array) => None,
                    _ => Some(args.iter().collect()),
                };
                let code = match items {
                    // A list that shares its type with one that is worked on at both ends.
                    Some(items) if name == "list.of" && self.container_ty(ty).starts_with("VecDeque") => {
                        let items: Vec<String> = items.into_iter().map(|i| self.own(i, elem)).collect();
                        if items.is_empty() {
                            "VecDeque::new()".to_string()
                        } else {
                            format!("VecDeque::from([{}])", items.join(", "))
                        }
                    }
                    Some(items) if items.is_empty() && name == "list.of" => "Vec::new()".to_string(),
                    Some(items) => {
                        let items: Vec<String> = items.into_iter().map(|i| self.own(i, elem)).collect();
                        if name == "list.of" {
                            format!("vec![{}]", items.join(", "))
                        } else {
                            self.filled(ty, &items)
                        }
                    }
                    None => {
                        let from = self.stream_of(&args[0]);
                        format!("{}.collect()", self.owned_items(from, elem))
                    }
                };
                if name == "set.of" {
                    self.need_key(ty);
                }
                self.made(code, ty)
            }
            "list.copies" => {
                let elem = self.f.arg(ty, 0);
                let n = self.index(&args[0]);
                self.held_twice(&args[1], elem);
                let x = self.own(&args[1], elem);
                self.made(format!("vec![{x}; {n}]"), ty)
            }
            "list.push" | "deque.offer" | "deque.push_back" | "deque.push_front" | "deque.offer_front"
            | "list.push_first" => {
                let code = self.push(name, args);
                self.own_val(format!("{{ {code}; true }}"), BLOCK, ty)
            }
            "list.push_value" => {
                let code = self.push(name, args);
                self.own_val(code, ATOM, ty)
            }
            "set.add" => {
                let code = self.push(name, args);
                self.own_val(code, ATOM, ty)
            }
            "list.insert_all" => {
                let i = self.index(&args[1]);
                let from = self.stream_of(&args[2]);
                let (b, t) = base!(&args[0], true);
                let elem = self.f.arg(t, 0);
                let mut code = self.owned_items(from, elem);
                let mut before = String::new();
                if conflicts(&b, &code) || conflicts(&b, &i) {
                    before = format!("let more: Vec<_> = {code}.collect();\n");
                    code = "more".to_string();
                }
                let mut at = i;
                if !before.is_empty() && !at.chars().all(|c| c.is_ascii_digit()) {
                    before.insert_str(0, &format!("let at = {at};\n"));
                    at = "at".to_string();
                }
                let (fate, class) = self.index_fate("Index", false);
                if fate != Fate::End && at != "0" {
                    let place = self.within(&b, &at, "=", fate, &class, "Index: {}, Size: {}");
                    before.push_str(&format!("let at = {place};\n"));
                    at = "at".to_string();
                }
                let code = code.strip_suffix(".into_iter()").unwrap_or(&code);
                let code = format!("{b}.splice({at}..{at}, {code});");
                match (top, before.is_empty()) {
                    (true, true) => out!("{}", code.trim_end_matches(';')),
                    (true, false) => self.own_val(format!("{{\n{before}{code}\n}}"), BLOCK, ty),
                    _ => self.own_val(format!("{{\n{before}{code}\ntrue\n}}"), BLOCK, ty),
                }
            }
            "list.insert" => {
                let t = self.f.of(&args[0]);
                let elem = self.f.arg(t, 0);
                let i = self.index(&args[1]);
                let x = self.own(&args[2], elem);
                let (mut b, _) = base!(&args[0], true);
                let mut list = vec![("at".to_string(), i), ("item".to_string(), x)];
                let parts = [&args[1], &args[2]];
                let lets = self.ahead(top, &mut b, &mut list, &args[0], &parts).unwrap_or_default();
                let (fate, class) = self.index_fate("Index", false);
                let code = if fate == Fate::End {
                    format!("{b}.insert({}, {})", list[0].1, list[1].1)
                } else {
                    let place = self.within(&b, &list[0].1, "=", fate, &class, "Index: {}, Size: {}");
                    format!("{b}.insert({place}, {})", list[1].1)
                };
                if lets.is_empty() {
                    self.own_val(code, ATOM, ty)
                } else {
                    self.own_val(format!("{{ {lets}{code} }}"), BLOCK, ty)
                }
            }
            "list.get" => {
                if let Some(v) = self.alias_val(e, write) {
                    return v;
                }
                let fate = self.index_fate("Index", true).0;
                self.element(&args[0], &args[1], fate, "item", write)
            }
            "list.set" => {
                let t = self.f.of(&args[0]);
                let elem = self.f.arg(t, 0);
                let x = self.own(&args[2], elem);
                let fate = self.index_fate("Index", true).0;
                if !matches!(fate, Fate::Bare | Fate::End) {
                    let place = self.element(&args[0], &args[1], fate, "item", true);
                    let lent = if place.mode == Mode::Mut {
                        place.code
                    } else {
                        place.code.trim_start_matches('*').to_string()
                    };
                    return Val {
                        null: self.f.null(elem),
                        ty: elem,
                        ..out!("std::mem::replace({lent}, {x})")
                    };
                }
                let i = self.index(&args[1]);
                let (b, _) = base!(&args[0], true);
                Val { null: self.f.null(elem), ty: elem, ..out!("std::mem::replace(&mut {b}[{i}], {x})") }
            }
            "list.first" | "list.last" | "deque.first" | "deque.last" | "set.first" | "set.last"
            | "deque.peek_front" | "deque.peek_back" => {
                if let Some(v) = self.alias_val(e, write) {
                    return v;
                }
                let front = name.ends_with("first") || name.ends_with("front");
                let found = self.end_there(&args[0], front, write);
                if name.contains("peek") {
                    return found;
                }
                let code = self.or_fail(found.code, &self.failure_of(name), None);
                Val { code, null: false, ..found }
            }
            "list.max" | "list.min" | "list.max_by" | "list.min_by" => {
                let from = self.stream_of(&args[0]);
                let ordered = self.in_order(&args[0]);
                let v = self.extreme(from, ordered, &name[5..], args.get(1));
                let code = self.or_fail(v.code, "Missing", None);
                Val { code, null: false, ..v }
            }
            "list.remove_at" | "list.swap_remove" => {
                let i = self.index(&args[1]);
                let v = self.container(&args[0], true);
                let mut b = tight(&v.code, v.prec, ATOM);
                let elem = self.f.arg(v.ty, 0);
                let deque = *self.f.shape(v.ty) == Shape::Deque;
                let mut list = vec![("at".to_string(), i)];
                let lets = self.ahead(top, &mut b, &mut list, &args[0], &[&args[1]]).unwrap_or_default();
                let (fate, class) = self.index_fate("Index", false);
                if fate == Fate::End && lets.is_empty() && crate::ends::is_last(&args[1], &args[0]) {
                    let code = format!("{b}.{}().unwrap()", if deque { "pop_back" } else { "pop" });
                    return Val { null: self.f.null(elem), ..self.own_val(code, ATOM, elem) };
                }
                let at = if fate == Fate::End {
                    list[0].1.clone()
                } else {
                    self.within(&b, &list[0].1, "", fate, &class, "Index {} out of bounds for length {}")
                };
                let code = format!(
                    "{b}.{}({at}){}",
                    name[5..].trim_end_matches("_at"),
                    if deque { ".unwrap()" } else { "" }
                );
                let code =
                    if lets.is_empty() { (code, ATOM) } else { (format!("{{ {lets}{code} }}"), BLOCK) };
                Val { null: self.f.null(elem), ..self.own_val(code.0, code.1, elem) }
            }
            "deque.poll_front" | "deque.poll_back" | "deque.pop_front" | "deque.pop_back"
            | "list.remove_first" | "list.remove_last" | "set.poll_first" | "set.poll_last" => {
                let v = self.container(&args[0], true);
                let elem = self.f.arg(v.ty, 0);
                let code = if name.starts_with("set") {
                    let how = match (self.map_kind(v.ty), &name[9..]) {
                        (MapKind::Linked, "first") => "shift_remove_index(0)".to_string(),
                        (MapKind::Linked, _) => "pop()".to_string(),
                        (_, end) => format!("pop_{end}()"),
                    };
                    format!("{}.{how}", tight(&v.code, v.prec, ATOM))
                } else {
                    self.take_code(name, &v)
                };
                if name.contains("poll") {
                    if self.f.null(elem) {
                        return Val { null: true, ..self.own_val(format!("{code}.flatten()"), ATOM, elem) };
                    }
                    return Val { null: true, ..self.own_val(code, ATOM, elem) };
                }
                let code = self.or_fail(code, &self.failure_of(name), None);
                Val { null: self.f.null(elem), ..self.own_val(code, ATOM, elem) }
            }
            "list.remove" | "deque.remove" => {
                let v = self.container(&args[0], true);
                let b = tight(&v.code, v.prec, ATOM);
                let elem = self.f.arg(v.ty, 0);
                let (lets, test) = self.sought_in(args, elem);
                if self.is_queue(v.ty) {
                    let (code, gone) = self.leave_queue(v.ty, &b, &test);
                    return self.own_val(format!("{{\n{code}\n{gone}\n}}"), BLOCK, ty);
                }
                let i = self.free_name("i");
                in_block(&lets, out!("{b}.iter().position({test}).map(|{i}| {b}.remove({i})).is_some()"))
            }
            "set.remove" => {
                let v = self.container(&args[0], true);
                self.need_key(v.ty);
                let remove = self.removal(v.ty);
                if let Some((key, it)) = self.key_there(v.ty, &args[1]) {
                    return out!("{key}.is_some_and(|it| {}.{remove}({it}))", tight(&v.code, v.prec, ATOM));
                }
                let k = self.look(&args[1], self.f.arg(v.ty, 0));
                out!("{}.{remove}({k})", tight(&v.code, v.prec, ATOM))
            }
            "list.index_of" | "list.last_index_of" => {
                let v = self.container(&args[0], false);
                let elem = self.f.arg(v.ty, 0);
                let (lets, test) = self.sought(&args[1], elem);
                let position = if name == "list.index_of" { "position" } else { "rposition" };
                let found = out!(
                    "{}.iter().{position}({test}).map_or(-1, |i| i as {})",
                    tight(&v.code, v.prec, ATOM),
                    super::prim(&e.ty)
                );
                in_block(&lets, found)
            }
            "list.binary_search" | "list.binary_search_by" | "list.binary_search_range" => {
                let v = self.container(&args[0], false);
                let elem = self.f.arg(v.ty, 0);
                let copy = self.is_copy(elem);
                let (code, prec, mode) = match copy {
                    true => ("*it", UNARY, Mode::Own),
                    // A row that is there or not is a place, and what is in it can be lent.
                    false if self.f.null(elem) => ("it", ATOM, Mode::Place),
                    false => ("it", ATOM, Mode::Ref),
                };
                let null = self.f.null(elem);
                let it = Val { code: code.to_string(), prec, mode, ty: elem, null, boxed: false };
                let range = name == "list.binary_search_range";
                let key = self.val(&args[if range { 3 } else { 1 }], false);
                let test = match args.get(2).filter(|_| !range) {
                    Some(by) => self.order(by, it, key),
                    None => self.compare_vals(it, key),
                };
                // The order that the elements have by themselves needs no saying.
                let own = !self.f.null(elem) && matches!(self.f.shape(elem), Shape::Prim(_));
                let found = match test.0.strip_prefix("it.cmp(").and_then(|k| k.strip_suffix(')')) {
                    Some(key) if own => format!("binary_search({key})"),
                    _ => format!("binary_search_by(|it| {})", test.0),
                };
                // Where the element is, or `-1 - i` where it belongs at `i`.
                let mut base = tight(&v.code, v.prec, ATOM);
                if range {
                    let (from, to) = (self.index_code(&args[1]), self.index_code(&args[2]));
                    base = part(&base, from.clone(), to);
                    if from.0 != "0" {
                        let from = tight(&from.0, from.1, 75);
                        return out!(
                            "{base}.{found}.map_or_else(|i| -1 - ({from} + i) as i32, |i| ({from} + i) as i32)"
                        );
                    }
                }
                out!("{base}.{found}.map_or_else(|i| -1 - i as i32, |i| i as i32)")
            }
            "list.frequency" => {
                let from = self.stream_of(&args[0]);
                if let Some(same) = self.same_by_equals(&args[1], from.elem, from.mode == Mode::Own) {
                    let (all, number) = (self.whole(from).code, super::prim(&e.ty));
                    return self.own_val(format!("{all}.filter({same}).count() as {number}"), AS, ty);
                }
                let x = self.val(&args[1], false);
                self.need_eq(from.elem);
                let x = if self.is_text(x.ty) { self.text_ref(&x) } else { self.adapt_ref(&x, false) };
                let star = if from.mode == Mode::Own && !self.is_text(from.elem) { "*" } else { "**" };
                let x = x.strip_prefix('&').map_or(x.clone(), str::to_string);
                self.own_val(
                    format!("{}.filter(|it| {star}it == {x}).count() as {}", from.code, super::prim(&e.ty)),
                    AS,
                    ty,
                )
            }
            "list.sort"
            | "array.sort_by"
            | "list.sort_natural"
            | "array.sort"
            | "array.sort_range"
            | "array.sort_range_by" => {
                let v = self.container(&args[0], true);
                let elem = self.f.arg(v.ty, 0);
                let deque = *self.f.shape(v.ty) == Shape::Deque;
                let mut b = tight(&v.code, v.prec, ATOM);
                if deque {
                    b = format!("{b}.make_contiguous()");
                }
                if name.starts_with("array.sort_range") {
                    let (from, to) = (self.index_code(&args[1]), self.index_code(&args[2]));
                    b = part(&b, from, to);
                }
                let by = match name {
                    "list.sort" | "array.sort_by" => args.get(1),
                    "array.sort_range_by" => args.get(3),
                    _ => None,
                };
                // An order that has to be asked for is, before the list is lent to be sorted.
                let mut first = String::new();
                let mut held = None;
                if let Some(order) = by.filter(|by| matches!(by.kind, ExprKind::Call { .. })) {
                    let t = self.f.of(order);
                    let code = self.own(order, t);
                    let core = format!("order#{}", order.id);
                    let rust = self.declare(&core, Local { declared: true, ..Local::new("", Mode::Own, t) });
                    first = format!("let {rust} = {code};\n");
                    held = Some(Expr { kind: ExprKind::Local(core), ..order.clone() });
                }
                let code = self.sorting(held.as_ref().or(by), elem);
                let mut last = String::new();
                if reaches(&code, &b) && !deque && !name.contains("range") {
                    // The order looks at what the list is a part of: the list is out of it so long.
                    let place = self.held_as(&args[0]);
                    let (take, back) = super::body::taken_out(&b);
                    first.push_str(&format!("let mut {place} = {take};\n"));
                    last = format!(";\n{back} = {place}");
                    b = place;
                }
                if top {
                    self.pre.push_str(&first);
                    if last.is_empty() {
                        return out!("{b}.{code}");
                    }
                    self.pre.push_str(&format!("{b}.{code}{}", &last[..2]));
                    return out!("{}", &last[2..]);
                }
                if first.is_empty() {
                    return out!("{b}.{code}");
                }
                self.own_val(format!("{{\n{first}{b}.{code}{last}\n}}"), BLOCK, ty)
            }
            "list.rotate" => {
                let by = self.operand(&args[1]);
                let (b, _) = base!(&args[0], true);
                self.own_val(
                    format!(
                        "{{\nlet by = {by}.rem_euclid({b}.len().max(1) as i32) as usize;\n{b}.rotate_right(by);\n}}"
                    ),
                    BLOCK,
                    ty,
                )
            }
            "list.fill" => {
                let (b, _) = base!(&args[0], true);
                let elem = self.f.arg(self.f.of(&args[0]), 0);
                self.held_twice(&args[1], elem);
                let x = self.own(&args[1], elem);
                out!("{b}.fill({x})")
            }
            "list.disjoint" => {
                if let Some(code) = self.disjoint_by_equals(args) {
                    return self.own_val(code, UNARY, ty);
                }
                let from = self.stream_of(&args[0]);
                let among = self.container(&args[1], false);
                self.need_eq(from.elem);
                let it = if from.mode == Mode::Own { "&it" } else { "it" };
                out!("!{}.any(|it| {}.contains({it}))", from.code, tight(&among.code, among.prec, ATOM))
            }
            "list.reverse" => {
                let v = self.container(&args[0], true);
                let deque = *self.f.shape(v.ty) == Shape::Deque;
                out!(
                    "{}{}.reverse()",
                    tight(&v.code, v.prec, ATOM),
                    if deque { ".make_contiguous()" } else { "" }
                )
            }
            "list.reversed" => {
                let from = self.source(e);
                let elem = self.f.arg(ty, 0);
                let code = self.owned_items(from, elem);
                self.made(format!("{code}.collect::<Vec<_>>()"), ty)
            }
            "list.swap" => {
                let (i, j) = (self.index(&args[1]), self.index(&args[2]));
                let (mut b, _) = base!(&args[0], true);
                let mut list = vec![("i".to_string(), i), ("j".to_string(), j)];
                let parts = [&args[1], &args[2]];
                let lets = self.all_ahead(top, &mut b, &mut list, &args[0], &parts).unwrap_or_default();
                let code = format!("{b}.swap({}, {})", list[0].1, list[1].1);
                if lets.is_empty() {
                    self.own_val(code, ATOM, ty)
                } else {
                    self.own_val(format!("{{ {lets}{code} }}"), BLOCK, ty)
                }
            }
            "list.shuffle" => {
                let v = self.container(&args[1], true);
                let random = self.adapt_mut(v, false);
                let (b, _) = base!(&args[0], true);
                self.helpers.insert("Random");
                self.helpers.insert("shuffle");
                out!("shuffle(&mut {b}, {random})")
            }
            "list.replace_all" => {
                let (b, t) = base!(&args[0], true);
                let elem = self.f.arg(t, 0);
                let (p, body) = self.inline(&args[1], &[(elem, Mode::Ref)], false, Inline::Own);
                let p = p.trim_start_matches('&');
                if self.is_copy(elem) {
                    return self.own_val(
                        format!("for {p} in {b}.iter_mut() {{ *{p} = {}; }}", reached(&body.code, p)),
                        BLOCK,
                        ty,
                    );
                }
                self.own_val(format!("for {p} in {b}.iter_mut() {{ *{p} = {}; }}", body.code), BLOCK, ty)
            }
            "list.sub" => {
                let v = self.container(&args[0], write);
                let (from, to) = (self.index_code(&args[1]), self.index_code(&args[2]));
                let from = if from.0 == "0" { String::new() } else { tight(&from.0, from.1, 36) };
                let mark = if write { "&mut " } else { "&" };
                let code =
                    format!("{mark}{}[{from}..{}]", tight(&v.code, v.prec, ATOM), tight(&to.0, to.1, 36));
                // Where the part is kept, it is a list of its own, however the whole one is held.
                let apart = !write && self.pooled_node(v.ty) && !self.pooled_node(ty);
                Val {
                    code,
                    prec: UNARY,
                    mode: if write { Mode::Mut } else { Mode::Ref },
                    ty: if apart { ty } else { v.ty },
                    null: false,
                    boxed: false,
                }
            }
            // ---- arrays
            "array.fill" => {
                let (mut b, t) = base!(&args[0], true);
                let elem = self.f.arg(t, 0);
                self.held_twice(&args[1], elem);
                let mut list = vec![("value".to_string(), self.own(&args[1], elem))];
                let lets = self.all_ahead(top, &mut b, &mut list, &args[0], &[&args[1]]).unwrap_or_default();
                let code = format!("{b}.fill({})", list[0].1);
                if lets.is_empty() {
                    self.own_val(code, ATOM, ty)
                } else {
                    self.own_val(format!("{{ {lets}{code} }}"), BLOCK, ty)
                }
            }
            "array.fill_range" => {
                let (b, t) = base!(&args[0], true);
                let elem = self.f.arg(t, 0);
                let (from, to) = (self.index_code(&args[1]), self.index_code(&args[2]));
                self.held_twice(&args[3], elem);
                let x = self.own(&args[3], elem);
                let (from, mut to) = (tight(&from.0, from.1, 36), tight(&to.0, to.1, 36));
                // `let end = block.len() - 3;`, which is not asked for once the part is lent.
                let of = b.rsplit(['.', '*', '&', ' ']).next().unwrap_or(&b);
                if top && to == format!("{b}.len()") {
                    to.clear();
                } else if top && mentions(&to, of) {
                    let end = self.free_name("end");
                    self.pre.push_str(&format!("let {end} = {to};\n"));
                    to = end;
                }
                out!("{b}[{from}..{to}].fill({x})")
            }
            "array.copy_of" | "array.copy_range" => {
                let v = self.container(&args[0], false);
                let from_ty = self.f.arg(v.ty, 0);
                let elem = self.f.arg(ty, 0);
                self.held_twice(&args[0], elem);
                let b = tight(&v.code, v.prec, ATOM);
                if !self.f.null(from_ty) && self.f.null(elem) {
                    // What the copy has more than the array is missing.
                    let how = if name == "array.copy_range" {
                        let (from, to) = (self.index_code(&args[1]), self.index_code(&args[2]));
                        let code =
                            format!("{b}[{}..{}].iter()", tight(&from.0, from.1, 36), tight(&to.0, to.1, 36));
                        (code, String::new())
                    } else {
                        let n = self.index(&args[1]);
                        let rest = if crate::infer::no_longer(&args[0], &args[1]) {
                            ""
                        } else {
                            ".chain(std::iter::repeat(None))"
                        };
                        (format!("{b}.iter()"), format!("{rest}.take({n})"))
                    };
                    let items = Items { mode: Mode::Ref, ..Items::own(how.0, from_ty) };
                    let code = self.owned_items(items, elem);
                    return self.made(format!("{code}{}.collect::<Vec<_>>()", how.1), ty);
                }
                if name == "array.copy_range" {
                    let (from, to) = (self.index_code(&args[1]), self.index_code(&args[2]));
                    return self.made(format!("{}.to_vec()", part(&b, from, to)), ty);
                }
                let is_whole = |e: &Expr| matches!(&e.kind, ExprKind::Op(n, of) if n == "array.len" && same_place(&of[0], &args[0]));
                let whole = if v.mode == Mode::Own { v.code.clone() } else { format!("{b}.to_vec()") };
                if is_whole(&args[1]) {
                    return self.made(whole, ty);
                }
                let empty = self.empty_place(elem, self.f.null(elem));
                let n = self.index(&args[1]);
                let copy = self.free_name("copy");
                self.made(format!("{{ let mut {copy} = {whole}; {copy}.resize({n}, {empty}); {copy} }}"), ty)
            }
            "array.copy" => {
                let same = same_place(&args[0], &args[2]);
                let (a, t) = base!(&args[0], same);
                let (from, to) = (
                    self.part(&args[0], &args[1], &args[4], same),
                    self.part(&args[2], &args[3], &args[4], same),
                );
                let start = |part: &str| part.split("..").next().unwrap_or_default().to_string();
                if !same {
                    self.held_twice(&args[0], self.f.arg(t, 0));
                }
                let how = if self.is_copy(self.f.arg(t, 0)) { "copy" } else { "clone" };
                if same {
                    if how == "clone" {
                        let to = start(&to);
                        return self.own_val(
                            format!(
                                "{{ let part = {a}[{from}].to_vec(); {a}[{to}..][..part.len()].clone_from_slice(&part); }}",
                            ),
                            BLOCK,
                            ty,
                        );
                    }
                    let mut a = a;
                    let (start, end) = from.split_once("..").unwrap_or((&from, ""));
                    let to = self.index(&args[3]);
                    let mut list = [("start", start), ("end", end), ("to", &to)]
                        .map(|(name, code)| (name.to_string(), code.to_string()));
                    let parts = [&args[1], &args[3], &args[4]];
                    let lets = self.all_ahead(top, &mut a, &mut list, &args[0], &parts).unwrap_or_default();
                    let code = format!("{a}.copy_within({}..{}, {})", list[0].1, list[1].1, list[2].1);
                    return match lets.as_str() {
                        "" => self.own_val(code, ATOM, ty),
                        _ => self.own_val(format!("{{ {lets}{code} }}"), BLOCK, ty),
                    };
                }
                let (b, into) = base!(&args[2], true);
                let part = |a: &str, part: &str| match part {
                    ".." => a.to_string(),
                    _ => format!("{a}[{part}]"),
                };
                let from = part(&a, &from);
                let (source, elem) = (self.f.arg(t, 0), self.f.arg(into, 0));
                let other_form = self.f.null(source) != self.f.null(elem)
                    || self.is_text(elem) && self.f.dynamic(source) != self.f.dynamic(elem);
                if other_form && !conflicts(&b, &from) {
                    let items = Items { mode: Mode::Ref, ..Items::own(format!("{from}.iter()"), source) };
                    let items = self.owned_items(items, elem);
                    let (place, item) = (self.free_name("place"), self.free_name("item"));
                    let code = format!(
                        "{{ for ({place}, {item}) in {}.iter_mut().zip({items}) {{ *{place} = {item}; }} }}",
                        part(&b, &to)
                    );
                    return self.own_val(code, BLOCK, ty);
                }
                if conflicts(&b, &from) {
                    let mut to = start(&to);
                    let mut named = String::new();
                    if conflicts(&b, &to) {
                        named = format!("let at = {to}; ");
                        to = "at".into();
                    }
                    return self.own_val(
                        format!(
                            "{{ {named}let part = {from}.to_vec(); {b}[{to}..][..part.len()].{how}_from_slice(&part); }}",
                        ),
                        BLOCK,
                        ty,
                    );
                }
                // `let at = block.len() - 3;`, which is not asked for once the part is lent.
                if let Some((start, rest)) = to.split_once("..][..")
                    && mentions(start, b.rsplit(['.', '*', '&', ' ']).next().unwrap_or(&b))
                {
                    let at = self.free_name("at");
                    let code = format!("{b}[{at}..][..{rest}].{how}_from_slice(&{from})");
                    let named = format!("let {at} = {start};\n");
                    if top {
                        self.pre.push_str(&named);
                        return self.own_val(code, ATOM, ty);
                    }
                    return self.own_val(format!("{{ {named}{code} }}"), BLOCK, ty);
                }
                out!("{}.{how}_from_slice(&{from})", part(&b, &to))
            }
            "array.equals" => {
                let (code, prec) = self.array_equality(&args[0], &args[1]);
                self.own_val(code, prec, ty)
            }
            "array.text" => {
                let code = self.format_macro("format!", &[&args[0]], "");
                out!("{code}")
            }
            // ---- maps
            "map.new_hash" | "map.new_concurrent" | "map.new_linked" | "map.new_tree" | "set.new_hash"
            | "set.new_linked" | "set.new_tree" | "map.new_identity" | "set.new_identity" => {
                self.need_key(ty);
                let kind = self.container_ty(ty);
                let kind = kind.split('<').next().unwrap_or("").to_string();
                self.made(format!("{kind}::new()"), ty)
            }
            "map.new_tree_by" | "set.new_tree_by" => {
                let code = self.error("a sorted map or set with an order of its own");
                self.own_val(code, ATOM, ty)
            }
            "map.copy_hash"
            | "map.copy_concurrent"
            | "map.copy_linked"
            | "map.copy_tree"
            | "map.frozen_copy" => {
                if let ExprKind::Op(of, entries) = &args[0].kind
                    && of == "map.of"
                {
                    return self.map_of(entries, ty);
                }
                self.need_key(ty);
                let m = self.container(&args[0], false);
                if self.container_ty(m.ty) == self.container_ty(ty) && self.is_value(self.f.arg(ty, 1)) {
                    let code = if m.mode == Mode::Own {
                        m.code
                    } else {
                        format!("{}.clone()", tight(&m.code, m.prec, ATOM))
                    };
                    return self.made(code, ty);
                }
                let part = |g: &Self, i: usize| (g.f.arg(m.ty, i), g.f.arg(ty, i));
                let (k, v) = (self.cloned_into("k", part(self, 0)), self.cloned_into("v", part(self, 1)));
                let entries = format!("{}.iter().map(|(k, v)| ({k}, {v}))", tight(&m.code, m.prec, ATOM));
                self.made(format!("{entries}.collect()"), ty)
            }
            "set.copy_hash" | "set.copy_linked" | "set.copy_tree" | "set.frozen_copy" => {
                self.need_key(ty);
                let elem = self.f.arg(ty, 0);
                let from = self.f.of(&args[0]);
                // Of elements that count as one, `collect` keeps the last for a sorted set, not the first.
                let first = self.merges(ty) && matches!(self.f.shape(from), Shape::List | Shape::Array);
                if let Some(items) = listed(&args[0]).filter(|_| !first) {
                    let items: Vec<String> = items.iter().map(|i| self.own(i, elem)).collect();
                    let code = self.filled(ty, &items);
                    return self.made(code, ty);
                }
                if *self.f.shape(from) == Shape::Set && self.container_ty(from) == self.container_ty(ty) {
                    let s = self.container(&args[0], false);
                    let code = if s.mode == Mode::Own {
                        s.code
                    } else {
                        format!("{}.clone()", tight(&s.code, s.prec, ATOM))
                    };
                    return self.made(code, ty);
                }
                let from = self.stream_of(&args[0]);
                let code = self.owned_items(from, elem);
                self.made(format!("{code}{}.collect()", if first { ".rev()" } else { "" }), ty)
            }
            "map.of" => self.map_of(args, ty),
            "map.has_value" => {
                let (b, t) = base!(&args[0], false);
                let test = self.equals_element(&args[1], self.f.arg(t, 1));
                out!("{b}.values().any({test})")
            }
            "map.get" | "map.known" => {
                let m = self.container(&args[0], write);
                self.need_key(m.ty);
                let vt = self.f.arg(m.ty, 1);
                let write = write && !self.is_copy(vt);
                if self.f.null(ty)
                    && let Some((key, it)) = self.key_there(m.ty, &args[1])
                {
                    let get = if write { "get_mut" } else { "get" };
                    let base = tight(&m.code, m.prec, ATOM);
                    return self.lent(format!("{key}.and_then(|it| {base}.{get}({it}))"), vt, write);
                }
                let k = self.look(&args[1], self.f.arg(m.ty, 0));
                let (lets, k) = self.key_first(&m.code, k, &args[1], top);
                let base = tight(&m.code, m.prec, ATOM);
                let v = self.lent(format!("{base}.get{}({k})", if write { "_mut" } else { "" }), vt, write);
                // The map is known to have the key.
                let v = if v.null && !self.f.null(ty) { self.solid(v, write) } else { v };
                in_block(&lets, v)
            }
            "map.get_or" => {
                let m = self.container(&args[0], false);
                self.need_key(m.ty);
                let vt = self.f.arg(m.ty, 1);
                if let Some((key, it)) = self.key_there(m.ty, &args[1]) {
                    let base = tight(&m.code, m.prec, ATOM);
                    let found = self.lent(format!("{key}.and_then(|it| {base}.get({it}))"), vt, false);
                    return self.or_else(found, &args[2], ty, write, top);
                }
                let k = self.look(&args[1], self.f.arg(m.ty, 0));
                let (lets, k) = self.key_first(&m.code, k, &args[1], top);
                let found = self.lent(format!("{}.get({k})", tight(&m.code, m.prec, ATOM)), vt, false);
                let v = self.or_else(found, &args[2], ty, write, top);
                in_block(&lets, v)
            }
            "map.put" => {
                let code = self.keyed(args, "insert", false);
                let vt = self.f.arg(self.f.of(&args[0]), 1);
                let flat = if self.f.null(vt) { ".flatten()" } else { "" };
                Val {
                    null: true,
                    ..self.own_val(
                        format!("{code}{flat}"),
                        if code.starts_with('{') { BLOCK } else { ATOM },
                        vt,
                    )
                }
            }
            "map.put_if_absent" => {
                let m = self.container(&args[0], true);
                let (kt, vt) = (self.f.arg(m.ty, 0), self.f.arg(m.ty, 1));
                let b = tight(&m.code, m.prec, ATOM);
                let (k, v) = (self.own(&args[1], kt), self.own(&args[2], vt));
                let old = self.cloned("old", vt);
                Val { null: true, ..self.own_val(format!("{{ let key = {k}; let old = {b}.get(&key).map(|old| {old}); if old.is_none() {{ {b}.insert(key, {v}); }} old }}"), BLOCK, vt) }
            }
            "map.remove" => {
                let m = self.container(&args[0], true);
                self.need_key(m.ty);
                let vt = self.f.arg(m.ty, 1);
                let flat = if self.f.null(vt) { ".flatten()" } else { "" };
                let remove = self.removal(m.ty);
                if let Some((key, it)) = self.key_there(m.ty, &args[1]) {
                    let base = tight(&m.code, m.prec, ATOM);
                    let code = format!("{key}.and_then(|it| {base}.{remove}({it})){flat}");
                    return Val { null: true, ..self.own_val(code, ATOM, vt) };
                }
                let k = self.look(&args[1], self.f.arg(m.ty, 0));
                Val {
                    null: true,
                    ..self.own_val(format!("{}.{remove}({k}){flat}", tight(&m.code, m.prec, ATOM)), ATOM, vt)
                }
            }
            "map.compute_if_absent" => {
                let m = self.container(&args[0], true);
                self.need_key(m.ty);
                let (kt, vt) = (self.f.arg(m.ty, 0), self.f.arg(m.ty, 1));
                let k = self.own(&args[1], kt);
                let (p, made) = self.inline(&args[2], &[(kt, Mode::Ref)], false, Inline::Own);
                let beside = made.code.contains('?')
                    || super::expr::mentions(&made.code, m.code.trim_start_matches(['&', '*']))
                    || super::expr::mentions(&m.code, "world") && super::expr::mentions(&made.code, "world");
                let code = if is_empty_new(&made.code) {
                    self.place_of(&m, &k, &made.code)
                } else if beside {
                    // What makes the value can fail, or needs what the map is in.
                    let base = tight(&m.code, m.prec, ATOM);
                    let lent = if p == "_" { String::new() } else { format!("let {p} = &key;\n") };
                    let counted = made.code.replace(".len()", "");
                    if self.is_copy(vt) && p == "_" && !counted.contains(['(', '[', '{', '?', '/', '%']) {
                        // What there is of them so far, say.
                        let code =
                            format!("{{\nlet made = {};\n*{base}.entry({k}).or_insert(made)\n}}", made.code);
                        return Val { null: self.f.null(vt), ..self.own_val(code, BLOCK, vt) };
                    }
                    if self.is_copy(vt) {
                        let code = format!(
                            "{{\nlet key = {k};\nif let Some(&found) = {base}.get(&key) {{\nfound\n}} else \
                             {{\n{lent}let made = {};\n{base}.insert(key, made);\nmade\n}}\n}}",
                            made.code
                        );
                        return Val { null: self.f.null(vt), ..self.own_val(code, BLOCK, vt) };
                    }
                    let code = format!(
                        "{{\nlet key = {k};\nif !{base}.contains_key(&key) {{\n{lent}let made = {};\n\
                         {base}.insert(key.clone(), made);\n}}\n{base}.get_mut(&key).unwrap()\n}}",
                        made.code
                    );
                    return Val {
                        code,
                        prec: BLOCK,
                        mode: Mode::Mut,
                        ty: vt,
                        null: self.f.null(vt),
                        boxed: false,
                    };
                } else {
                    let base = tight(&m.code, m.prec, ATOM);
                    if p == "_" {
                        format!("{base}.entry({k}).or_insert_with(|| {})", made.code)
                    } else {
                        format!("{base}.entry({k}).or_insert_with_key(|{p}| {})", made.code)
                    }
                };
                if self.is_copy(vt) {
                    return Val { null: self.f.null(vt), ..self.own_val(format!("*{code}"), UNARY, vt) };
                }
                Val { code, prec: ATOM, mode: Mode::Mut, ty: vt, null: self.f.null(vt), boxed: false }
            }
            "map.compute_if_present" | "map.compute" => {
                let m = self.container(&args[0], true);
                let says = self.by_equals(m.ty);
                if says.is_none() {
                    self.need_key(m.ty);
                }
                let (kt, vt) = (self.f.arg(m.ty, 0), self.f.arg(m.ty, 1));
                let b = tight(&m.code, m.prec, ATOM);
                let present = name == "map.compute_if_present";
                let made_ty = {
                    let t = self.f.of(&args[2]);
                    *self.f.node(t).args.last().expect("a function has a result")
                };
                if present && !self.f.null(made_ty) && self.is_copy(vt) && says.is_none() {
                    let k = self.look(&args[1], kt);
                    let (p, made) =
                        self.inline(&args[2], &[(kt, Mode::Ref), (vt, Mode::Ref)], false, Inline::Own);
                    let v = p.rsplit(", ").next().unwrap_or("v").trim_start_matches('&').to_string();
                    let code = reached(&made.code, &v);
                    return self.own_val(
                        format!("if let Some({v}) = {b}.get_mut({k}) {{ *{v} = {code}; }}"),
                        BLOCK,
                        ty,
                    );
                }
                let ExprKind::Lambda { params, .. } = &args[2].kind else {
                    let code = self.error("compute with a function that is not written out");
                    return self.own_val(code, ATOM, ty);
                };
                let k = self.own(&args[1], kt);
                // What the entry is found by: its key, or the place of a key that says what it equals.
                let (first, key, at, putting) = match says {
                    Some(class) => {
                        let (lets, key, place) = self.placed(&class, &b, kt, &k);
                        let putting = format!("{place}, {key}");
                        (lets, key, place, putting)
                    }
                    None => {
                        let key = self.free_name("key");
                        (format!("let {key} = {k}; "), key.clone(), format!("&{key}"), key)
                    }
                };
                let old = snake(params[1].name.split('#').next().unwrap_or("old"));
                let locals = self.locals.clone();
                let key_val = Val {
                    code: key.clone(),
                    prec: ATOM,
                    mode: Mode::Place,
                    ty: kt,
                    null: false,
                    boxed: false,
                };
                let old_val = Val {
                    code: old.clone(),
                    prec: ATOM,
                    mode: Mode::Place,
                    ty: vt,
                    null: !present,
                    boxed: false,
                };
                let made = self.applied(&args[2], &[key_val, old_val]);
                self.locals = locals;
                let made_null = made.null;
                let code = self.to_own(made, None, made_null, self.f.dynamic(vt)).0;
                // Where the order is that of the entries, the key keeps its place.
                let linked = self.map_kind(m.ty) == MapKind::Linked;
                let ordered = linked || !at.starts_with('&');
                let taken = if !ordered {
                    format!("{b}.remove({at})")
                } else if self.is_copy(vt) {
                    format!("{b}.get({at}).copied()")
                } else if self.f.node(vt).made.contains(&Made::Heap)
                    || matches!(self.f.shape(vt), Shape::Class(_) | Shape::Fn | Shape::Opt)
                {
                    let old = self.cloned("old", vt);
                    format!("{b}.get({at}).map(|old| {old})")
                } else {
                    format!("{b}.get_mut({at}).map(std::mem::take)")
                };
                let had = if present {
                    format!("if let Some({old}) = {taken} {{ ")
                } else {
                    format!("let {old} = {taken}; ")
                };
                let put = format!("{b}.insert({putting}, new);");
                let store = if made_null {
                    let gone = if ordered {
                        format!(" else {{ {b}.{}({at}); }}", if linked { "shift_remove" } else { "remove" })
                    } else {
                        String::new()
                    };
                    format!("if let Some(new) = {code} {{ {put} }}{gone}")
                } else {
                    format!("let new = {code}; {put}")
                };
                self.own_val(
                    format!("{{ {first}{had}{store}{} }}", if present { " }" } else { "" }),
                    BLOCK,
                    ty,
                )
            }
            "map.merge" => {
                let m = self.container(&args[0], true);
                self.need_key(m.ty);
                let (kt, vt) = (self.f.arg(m.ty, 0), self.f.arg(m.ty, 1));
                let b = tight(&m.code, m.prec, ATOM);
                let k = self.own(&args[1], kt);
                let v = self.own(&args[2], vt);
                if adds(&args[3]) && matches!(self.f.shape(vt), Shape::Prim(Type::I32 | Type::I64)) {
                    let place = self.place_of(&m, &k, "0");
                    let code = format!("*{place} += {v}");
                    if e.ty == Type::Void || top {
                        return self.own_val(code, 30, ty);
                    }
                    return self.own_val(format!("{{ let sum = {place}; *sum += {v}; *sum }}"), BLOCK, vt);
                }
                let (p, made) =
                    self.inline(&args[3], &[(vt, Mode::Ref), (vt, Mode::Ref)], false, Inline::Own);
                let mut names = p.split(", ").map(|n| n.trim_start_matches('&').to_string());
                let (old, new) = (names.next().unwrap_or("_".into()), names.next().unwrap_or("_".into()));
                let copy = self.is_copy(vt);
                let old_code = if copy { reached(&made.code, &old) } else { made.code.clone() };
                let new = if new == "_" { "new".to_string() } else { new };
                let bind = if copy { String::new() } else { format!("let {new} = &{new}; ") };
                let kept = if copy { new.clone() } else { format!("{new}.clone()") };
                let join = format!("|{old}| {{ {bind}*{old} = {old_code}; }}");
                let first = format!("let {new} = {v}; ");
                let place = format!("{b}.entry({k}).and_modify({join}).or_insert({kept})");
                let last = if e.ty == Type::Void || top {
                    format!("{place};")
                } else if copy {
                    format!("*{place}")
                } else {
                    format!("{place}.clone()")
                };
                self.own_val(format!("{{ {first}{last} }}"), BLOCK, ty)
            }
            "map.replace_all" => {
                let m = self.container(&args[0], true);
                let (kt, vt) = (self.f.arg(m.ty, 0), self.f.arg(m.ty, 1));
                let (p, made) =
                    self.inline(&args[1], &[(kt, Mode::Ref), (vt, Mode::Ref)], false, Inline::Own);
                let v = p.rsplit(", ").next().unwrap_or("v").trim_start_matches('&').to_string();
                let k = p.split(", ").next().unwrap_or("_").to_string();
                let code = if self.is_copy(vt) { reached(&made.code, &v) } else { made.code };
                self.own_val(
                    format!(
                        "for ({k}, {v}) in {}.iter_mut() {{ *{v} = {code}; }}",
                        tight(&m.code, m.prec, ATOM)
                    ),
                    BLOCK,
                    ty,
                )
            }
            "map.keys" | "map.values" | "map.entries" | "map.head" | "map.tail" | "map.range"
            | "set.head" | "set.tail" | "set.range" => {
                let from = self.source(e);
                if matches!(self.f.shape(ty), Shape::Map) {
                    self.need_key(ty);
                    return self.made(format!("{}.collect()", from.code), ty);
                }
                let elem = self.f.arg(ty, 0);
                // Keys that say themselves which are equal can be gone through, and no more.
                if *self.f.shape(ty) == Shape::Set && self.by_equals(ty).is_none() {
                    self.need_key(ty);
                }
                let code = self.owned_items(from, elem);
                let kind = if *self.f.shape(ty) == Shape::List { "::<Vec<_>>" } else { "" };
                self.made(format!("{code}.collect{kind}()"), ty)
            }
            "map.first_key" | "map.last_key" => {
                let m = self.container(&args[0], false);
                let kt = self.f.arg(m.ty, 0);
                let next = if name == "map.first_key" { "next" } else { "next_back" };
                let v = self.lent(format!("{}.keys().{next}()", tight(&m.code, m.prec, ATOM)), kt, false);
                let code = self.or_fail(v.code, "Missing", None);
                Val { code, null: false, ..v }
            }
            "map.floor_key" | "map.ceiling_key" | "map.higher_key" | "map.lower_key" | "set.floor"
            | "set.ceiling" | "set.higher" | "set.lower" | "map.floor_entry" | "map.ceiling_entry"
            | "map.lower_entry" | "map.higher_entry" => {
                let m = self.container(&args[0], false);
                let kt = self.f.arg(m.ty, 0);
                let map = *self.f.shape(m.ty) == Shape::Map;
                let which = name.split('.').nth(1).unwrap_or("").split('_').next().unwrap_or("").to_string();
                let bounds = self.bounds(&args[1], kt, &which);
                let next = if matches!(which.as_str(), "floor" | "lower") { "next_back" } else { "next" };
                let b = tight(&m.code, m.prec, ATOM);
                if name.ends_with("entry") {
                    let (k, v) = (self.cloned("k", kt), self.cloned("v", self.f.arg(m.ty, 1)));
                    return Val { null: true, ..out!("{b}.range{bounds}.{next}().map(|(k, v)| ({k}, {v}))") };
                }
                let part = if map { ".map(|(k, _)| k)" } else { "" };
                self.lent(format!("{b}.range{bounds}.{next}(){part}"), kt, false)
            }
            "map.first_entry" | "map.last_entry" | "map.poll_first" | "map.poll_last" => {
                let m = self.container(&args[0], name.starts_with("map.poll"));
                let b = tight(&m.code, m.prec, ATOM);
                let linked = self.container_ty(m.ty).starts_with("IndexMap");
                if let Some(end) = name.strip_prefix("map.poll_") {
                    let poll = match (linked, end) {
                        (true, "first") => "shift_remove_index(0)".to_string(),
                        (true, _) => "pop()".to_string(),
                        _ => format!("pop_{end}()"),
                    };
                    return Val { null: true, ..out!("{b}.{poll}") };
                }
                let (k, v) = (self.cloned("k", self.f.arg(m.ty, 0)), self.cloned("v", self.f.arg(m.ty, 1)));
                Val {
                    null: true,
                    ..out!(
                        "{b}.{}{}().map(|(k, v)| ({k}, {v}))",
                        &name[4..name.len() - 6],
                        if linked { "" } else { "_key_value" }
                    )
                }
            }
            "entry.key" | "entry.value" => {
                let i = usize::from(name == "entry.value");
                if let ExprKind::Local(n) = &args[0].kind
                    && let Some(parts) = self.locals.get(n).and_then(|l| l.entry.clone())
                {
                    let l = if i == 0 { *parts.0 } else { *parts.1 };
                    if write && l.mode == Mode::Ref {
                        self.d.changed |=
                            self.d.exclusive_locals.insert((self.method.clone(), format!("{n}.value")));
                    }
                    return self.local_val(&l);
                }
                let v = self.val(&args[0], write);
                let v = self.solid(v, write);
                let part = self.entry_part(&v, i);
                let mode = if v.mode == Mode::Own && !self.is_copy(part.ty) { Mode::Own } else { part.mode };
                Val { mode, ..part }
            }
            "entry.new" => {
                let (k, v) = (self.f.arg(ty, 0), self.f.arg(ty, 1));
                out!("({}, {})", self.own(&args[0], k), self.own(&args[1], v))
            }
            "entry.set" => {
                if let ExprKind::Local(n) = &args[0].kind
                    && let Some(parts) = self.locals.get(n).and_then(|l| l.entry.clone())
                {
                    let l = *parts.1;
                    let x = self.own(&args[1], l.ty);
                    let place = if l.rust.starts_with('*') { l.rust } else { format!("*{}", l.rust) };
                    return self.own_val(format!("{place} = {x}"), 30, ty);
                }
                let code = self.error("setValue on an entry outside of the loop over its map");
                self.own_val(code, ATOM, ty)
            }
            "set.all_of" => {
                self.need_key(ty);
                let elem = self.f.arg(ty, 0);
                let all = self.enum_all(elem);
                out!("{all}.into_iter().collect()")
            }
            "set.enum_rest" | "set.enum_range" => {
                self.need_key(ty);
                let elem = self.f.arg(ty, 0);
                let all = self.enum_all(elem);
                let test = if name == "set.enum_rest" {
                    let v = self.container(&args[0], false);
                    format!("!{}.contains(it)", tight(&v.code, v.prec, ATOM))
                } else {
                    format!("({}..={}).contains(it)", self.own(&args[0], elem), self.own(&args[1], elem))
                };
                out!("{all}.into_iter().filter(|it| {test}).collect()")
            }
            "set.enum_of" => {
                self.need_key(ty);
                let elem = self.f.arg(ty, 0);
                let items: Vec<String> = args.iter().map(|a| self.own(a, elem)).collect();
                out!("{}", self.filled(ty, &items))
            }
            _ => {
                self.top = top;
                self.op_more(e, name, args, write, ty)
            }
        }
    }

    /// The value of an `Option`, or `other`.
    pub fn or_else(&mut self, v: Val, other: &Expr, to: Ty, write: bool, top: bool) -> Val {
        let base = tight(&v.code, v.prec, ATOM);
        let t = self.inner(v.ty);
        let null = self.f.null(to);
        if null {
            // `orElse(null)`: the option itself.
            if matches!(other.kind, ExprKind::Null) {
                return Val { null: true, ty: t, ..v };
            }
        }
        // A text that is made here is no `&'static str`, as the others are.
        let made = self.is_text(t) && self.f.dynamic(self.f.of(other));
        if self.is_copy(t) && !made {
            let x = match self.is_size_type(t) {
                true => (self.own(other, Ty { null: to.null, ..t }), ATOM),
                false => self.own_as(other, null, false),
            };
            let code =
                if null { format!("{base}.or({})", x.0) } else { format!("{base}.unwrap_or({})", x.0) };
            return Val { null, ..self.own_val(code, ATOM, t) };
        }
        if made && !null && !self.f.dynamic(t) {
            let x = self.own_as(other, false, true).0;
            let code = format!("{base}.map_or_else(|| {x}, str::to_string)");
            return self.own_val(code, ATOM, self.f.of(other));
        }
        let o = self.val(other, false);
        if v.mode != Mode::Own
            && (o.mode != Mode::Own || !self.f.dynamic(o.ty) && self.is_text(o.ty))
            && !null
        {
            let lent = self.adapt_ref(&v, *self.f.shape(v.ty) != Shape::Opt);
            let other = self.adapt_ref(&o, false);
            return Val {
                code: format!("{lent}.unwrap_or({other})"),
                prec: ATOM,
                mode: Mode::Ref,
                ty: t,
                null: false,
                boxed: false,
            };
        }
        // An empty container that is there only to be read.
        if v.mode != Mode::Own
            && o.mode == Mode::Own
            && !null
            && crate::infer::fresh_empty(other)
            && !self.is_text(t)
            && !write
        {
            let lent = self.adapt_ref(&v, *self.f.shape(v.ty) != Shape::Opt);
            let none = self.free_name("none");
            let code = if let Some(slice) = super::expr::as_slice(&o.code) {
                format!("{lent}.unwrap_or({slice})")
            } else if top {
                self.names_used.insert(none.clone());
                self.pre.push_str(&format!("let {none} = {};\n", o.code));
                format!("{lent}.unwrap_or(&{none})")
            } else {
                format!("{lent}.unwrap_or(&{})", o.code)
            };
            return Val { code, prec: ATOM, mode: Mode::Ref, ty: t, null: false, boxed: false };
        }
        let dynamic = self.f.dynamic(to) || self.f.dynamic(t);
        let own = self.to_own(
            Val { null: v.null || *self.f.shape(v.ty) != Shape::Opt, ..v.clone() },
            None,
            v.null,
            dynamic,
        );
        let x = self.to_own(o, Some(other), false, dynamic).0;
        let lazy = !crate_simple(&x);
        let code = if lazy {
            format!("{}.unwrap_or_else(|| {x})", tight(&own.0, own.1, ATOM))
        } else {
            format!("{}.unwrap_or({x})", tight(&own.0, own.1, ATOM))
        };
        self.own_val(code, ATOM, to)
    }

    /// `(..=k)`, `(k..)` or their equal in bounds.
    pub fn bounds(&mut self, k: &Expr, key: Ty, which: &str) -> String {
        if self.is_copy(key) && *self.f.shape(key) != Shape::Str {
            let k = self.prim(k);
            let k = tight(&k.0, k.1, 36);
            return match which {
                "floor" => format!("(..={k})"),
                "ceiling" | "tail" => format!("({k}..)"),
                "lower" | "head" => format!("(..{k})"),
                _ => {
                    format!("((Bound::Excluded({k}), Bound::Unbounded))")
                }
            };
        }
        let k = self.end_key(k, key);
        let kind = if self.is_text(key) { "::<str, _>" } else { "" };
        match which {
            "floor" => format!("{kind}((Bound::Unbounded, Bound::Included({k})))"),
            "ceiling" | "tail" => format!("{kind}((Bound::Included({k}), Bound::Unbounded))"),
            "lower" | "head" => format!("{kind}((Bound::Unbounded, Bound::Excluded({k})))"),
            _ => format!("{kind}((Bound::Excluded({k}), Bound::Unbounded))"),
        }
    }

    /// A key that a range starts or ends with, which has to be a `&str` where the keys are texts.
    fn end_key(&mut self, k: &Expr, key: Ty) -> String {
        let code = self.look(k, key);
        match code.strip_prefix('&') {
            Some(text) if self.is_text(key) && !self.f.null(key) && is_name(text) => {
                format!("{text}.as_str()")
            }
            _ => code,
        }
    }

    /// The keys that `head`, `tail` or `range` leaves of a sorted map or set.
    pub fn part_of(&mut self, name: &str, args: &[Expr], key: Ty) -> String {
        let with = |e: Option<&Expr>, or: bool| e.map_or(or, |e| matches!(e.kind, ExprKind::Bool(true)));
        let which = match &name[4..] {
            "head" if with(args.get(2), false) => "floor",
            "tail" if !with(args.get(2), true) => "higher",
            "range" => {
                let (from, to) = if args.len() == 5 { (&args[1], &args[3]) } else { (&args[1], &args[2]) };
                let (first, last) =
                    (with(args.get(2).filter(|_| args.len() == 5), true), with(args.get(4), false));
                if self.is_copy(key) && *self.f.shape(key) != Shape::Str && first {
                    let (a, b) = (self.prim(from), self.prim(to));
                    let dots = if last { "..=" } else { ".." };
                    return format!("({}{dots}{})", tight(&a.0, a.1, 36), tight(&b.0, b.1, 36));
                }
                let (a, b) = if self.is_copy(key) && *self.f.shape(key) != Shape::Str {
                    (self.prim(from).0, self.prim(to).0)
                } else {
                    (self.end_key(from, key), self.end_key(to, key))
                };
                let kind = if self.is_text(key) { "::<str, _>" } else { "" };
                let end = |with: bool| if with { "Included" } else { "Excluded" };
                return format!("{kind}((Bound::{}({a}), Bound::{}({b})))", end(first), end(last));
            }
            which => which,
        };
        if args.get(2).is_some_and(|e| !matches!(e.kind, ExprKind::Bool(_))) {
            return self.error("a range whose end is in it or not by what the program works out");
        }
        self.bounds(&args[1], key, which)
    }

    /// `name`, a loan of a value of type `t`, as a value of its own.
    pub fn cloned(&mut self, name: &str, t: Ty) -> String {
        if self.is_copy(t) {
            return format!("*{name}");
        }
        if !self.is_value(t)
            && let Some(r) = self.sharing(t)
        {
            self.repair(r);
        }
        format!("{name}.clone()")
    }

    /// The method that sorts a list's elements: `sort()`, `sort_by(|a, b| ..)`.
    pub fn sorting(&mut self, by: Option<&Expr>, elem: Ty) -> String {
        let natural = by.is_none_or(|b| {
            matches!(&b.kind, ExprKind::Null) || matches!(&b.kind, ExprKind::Op(n, _) if n == "cmp.natural")
        });
        if natural && !self.f.null(elem) {
            match self.f.shape(elem) {
                Shape::Prim(Type::F32) => return "sort_unstable_by(f32::total_cmp)".into(),
                Shape::Prim(Type::F64) => return "sort_unstable_by(f64::total_cmp)".into(),
                Shape::Prim(_) => return "sort_unstable()".into(),
                Shape::Str | Shape::Lib(_) => return "sort()".into(),
                Shape::Entry | Shape::List if self.partly_ordered(elem) == Some(true) => {
                    return "sort()".into();
                }
                _ => {}
            }
        }
        if let Some(Expr { kind: ExprKind::Op(name, args), .. }) = by
            && name == "cmp.by"
        {
            // A key that is a number or an enum's constant.
            let (p, key) = self.inline(&args[0], &[(elem, Mode::Ref)], false, Inline::Own);
            let simple = matches!(
                self.f.shape(key.ty),
                Shape::Prim(
                    Type::I32 | Type::I64 | Type::Bool | Type::Char | Type::I16 | Type::I8 | Type::U8
                )
            );
            if simple && !key.null {
                return format!("sort_by_key(|{p}| {})", key.code);
            }
        }
        let null = Expr { id: 0, ty: Type::Null, line: self.line, kind: ExprKind::Null };
        if let Some((p, key, back)) = self.one_key(by.unwrap_or(&null), elem)
            && key != format!("*{p}")
            && p != format!("&{key}")
        {
            let key = if back { format!("Reverse({key})") } else { key };
            return format!("sort_by_key(|{p}| {key})");
        }
        let code = self.comparator(by.unwrap_or(&null), elem);
        format!("sort_by({code})")
    }

    /// A name for a list while it is out of its place.
    fn held_as(&mut self, list: &Expr) -> String {
        self.free_name(&match &list.kind {
            ExprKind::Field { name, .. } | ExprKind::Static { name, .. } => snake(name),
            _ => "kept".to_string(),
        })
    }

    /// The list `b` is out of what the test looks at while the test runs over it: `test` is what is
    /// called on the list.
    pub fn retained(&mut self, list: &Expr, b: &str, test: &str, f: &Expr) -> String {
        let name = self.held_as(list);
        let (take, back) = super::body::taken_out(b);
        let place = match &list.kind {
            ExprKind::Field { class, name, .. } | ExprKind::Static { class, name } => {
                Some((class.clone(), name.clone()))
            }
            _ => None,
        };
        let alone = matches!((&f.kind, place), (ExprKind::Lambda { body, .. }, Some(place))
            if !self.plan.touches.touched(self.p, body, &place));
        let take = if alone { take } else { format!("{b}.clone()") };
        self.pre.push_str(&format!("let mut {name} = {take};\n{name}.{test};\n"));
        format!("{back} = {name}")
    }

    fn negated_inline(&mut self, f: &Expr, elem: Ty, changing: bool) -> String {
        let (not, sign) = match opposite(f) {
            Some(not) => (not, ""),
            None => (f.clone(), "!"),
        };
        let mode = if changing { Mode::Mut } else { Mode::Ref };
        let (p, v) = self.inline(&not, &[(elem, mode)], false, Inline::Own);
        if sign.is_empty() {
            return format!("|{p}| {}", v.code);
        }
        format!("|{p}| !{}", tight(&v.code, v.prec, UNARY))
    }

    // ---- values, texts, numbers

    #[allow(clippy::too_many_lines)]
    fn op_more(&mut self, e: &Expr, name: &str, args: &[Expr], write: bool, ty: Ty) -> Val {
        let top = std::mem::take(&mut self.top);
        macro_rules! out {
            ($($code:tt)*) => {{ let code = format!($($code)*); self.own_val(code, ATOM, ty) }};
        }
        macro_rules! number {
            ($i:expr) => {
                self.operand(&args[$i])
            };
        }
        macro_rules! text {
            ($i:expr) => {{
                if matches!(args[$i].kind, ExprKind::Null) {
                    self.text_of(&args[$i])
                } else {
                    let v = self.val(&args[$i], false);
                    let v = self.solid(v, false);
                    tight(&v.code, v.prec, ATOM)
                }
            }};
        }
        let float =
            args.first().is_some_and(|a| a.ty.is_float() || matches!(&a.ty, Type::Boxed(t) if t.is_float()));
        match name {
            "equals" => {
                let (code, prec) = self.equality(&args[0], &args[1], false);
                self.own_val(code, prec, ty)
            }
            "compare" => {
                if matches!(args[1].kind, ExprKind::Null) && !self.p.needed.contains(&args[1].id) {
                    let class = self.failure_class("Null");
                    let own = matches!(self.f.shape(self.f.of(&args[0])), Shape::Class(c)
                        if self.family(c).form != Form::Constants);
                    if !own && self.fate(&class, true) != Fate::End {
                        self.error("a comparison with null that is caught, of values of any kind");
                    }
                }
                if let Shape::Class(c) = self.f.shape(self.f.of(&args[0]))
                    && self.family(c).form == Form::Constants
                {
                    // The distance between the two, as Java has it.
                    let (a, b) = (self.prim(&args[0]), self.prim(&args[1]));
                    let to = super::prim(&e.ty);
                    return self.own_val(
                        format!("{} as {to} - {} as {to}", tight(&a.0, a.1, AS), tight(&b.0, b.1, AS)),
                        75,
                        ty,
                    );
                }
                if *self.f.shape(self.f.of(&args[0])) == Shape::Str {
                    let (a, b) = (self.text_of(&args[0]), self.text_of(&args[1]));
                    let a = match a.strip_prefix('&') {
                        Some(part) if part.ends_with(']') && part.contains("..") => part.to_string(),
                        Some(whole) => {
                            let prec = if whole.starts_with('*') { UNARY } else { ATOM };
                            format!("{}.as_str()", tight(whole, prec, ATOM))
                        }
                        None => tight(&a, if a.starts_with('*') { UNARY } else { ATOM }, ATOM),
                    };
                    return self.own_val(format!("{a}.cmp({b}) as i32"), AS, ty);
                }
                if let Shape::Class(c) = self.f.shape(self.f.of(&args[0])).clone()
                    && self.family(&c).form != Form::Constants
                    && self
                        .p
                        .implementation(
                            &self.family(&c).members.first().cloned().unwrap_or_default(),
                            "compareTo/1",
                        )
                        .is_some()
                {
                    return self.call(e, &c, "compareTo/1", Some(&args[0]), &args[1..], false, false, false);
                }
                let (a, b) = self.both(&args[0], &args[1]);
                let v = self.compare_vals(a, b);
                self.own_val(format!("{} as {}", tight(&v.0, v.1, AS), super::prim(&e.ty)), AS, ty)
            }
            "each.index" => {
                let i = match &args[0].kind {
                    ExprKind::Local(n) => self.counters[n].clone(),
                    _ => unreachable!("the name of a loop"),
                };
                out!("{i}")
            }
            "is_null" | "non_null_test" => {
                if let Some(v) = self.has_key(&args[0], name != "is_null", ty) {
                    return v;
                }
                let v = self.val(&args[0], false);
                if !v.null {
                    return out!("{}", name == "non_null_test");
                }
                out!("{}", super::expr::asked_for(&v, name != "is_null"))
            }
            "text" | "sb.text" => {
                let v = self.val(&args[0], false);
                if self.is_text(v.ty) {
                    if name == "text" && v.null && !self.p.needed.contains(&args[0].id) {
                        let code = self.format_macro("format!", &[&args[0]], "");
                        return out!("{code}");
                    }
                    if self
                        .cleared
                        .as_ref()
                        .is_some_and(|n| matches!(&args[0].kind, ExprKind::Local(m) if m == n))
                        && v.mode == Mode::Place
                    {
                        // The next thing the program does is to empty it.
                        self.cleared = None;
                        return out!("std::mem::take(&mut {})", v.code);
                    }
                    let v = self.solid(v, false);
                    // One of the program's literals stays one, whatever else the result can be.
                    let literal = *self.f.shape(v.ty) == Shape::Str && self.is_copy(v.ty);
                    return Val { ty: if literal { v.ty } else { ty }, ..v };
                }
                if *self.f.shape(v.ty) == Shape::Array && name == "text" {
                    let v = self.container(&args[0], false);
                    return out!("{}.iter().collect::<String>()", tight(&v.code, v.prec, ATOM));
                }
                let piece = self.shown(&args[0]);
                out!("{piece}")
            }
            "str.format" => match self.format_call("format!", args, "") {
                Some(code) => out!("{code}"),
                None => {
                    let code = self.error("a format that is not a literal");
                    self.own_val(code, ATOM, ty)
                }
            },
            "str.char_at" => {
                if let Some((_, _, c)) = self.chars.iter().rev().find(|(t, i, _)| {
                    same_place(t, &args[0]) && matches!(&args[1].kind, ExprKind::Local(n) if n == i)
                }) {
                    let c = c.clone();
                    return self.local_val(&c);
                }
                let wide = self.f.wide(self.f.of(&args[0]));
                let fate = self.index_fate("TextIndex", !wide).0;
                if !matches!(fate, Fate::Bare | Fate::End) {
                    let s = self.text_of(&args[0]);
                    let i = self.index(&args[1]);
                    let class = self.failure_class("TextIndex");
                    if !wide && !self.is_told(&class) {
                        let s = tight(s.trim_start_matches('&'), ATOM, ATOM);
                        let unit = format!("{s}.as_bytes().get({i}).map(|c| *c as char)");
                        let message = Some("\"an index out of bounds\"".into());
                        let code = self.or_failure(unit, fate, &class, message);
                        return self.own_val(code, ATOM, ty);
                    }
                    self.helpers.insert("unit");
                    let (code, prec) = self.settle(format!("unit({s}, {i})"), fate, &class);
                    return self.own_val(code, prec, ty);
                }
                let s = text!(0);
                let i = self.index(&args[1]);
                if wide {
                    self.panics = true;
                    return out!("{s}.chars().nth({i}).unwrap()");
                }
                self.own_val(format!("{s}.as_bytes()[{i}] as char"), AS, ty)
            }
            "str.last" => {
                self.panics = true;
                out!("{}.chars().next_back().unwrap()", text!(0))
            }
            "str.sub" | "str.sub_from" => {
                let fate = self.index_fate("TextIndex", false).0;
                let class = self.failure_class("TextIndex");
                let wide = self.f.wide(self.f.of(&args[0]));
                if fate != Fate::End && !wide && !self.is_told(&class) {
                    let s = self.text_of(&args[0]);
                    let from = self.index(&args[1]);
                    let from = if from == "0" { from } else { tight(&from, AS, 36) };
                    let to = args.get(2).map_or(String::new(), |a| tight(&self.index(a), AS, 36));
                    let part = format!("{}.get({from}..{to})", tight(s.trim_start_matches('&'), ATOM, ATOM));
                    let message = Some("\"a range out of bounds\"".into());
                    let code = self.or_failure(part, fate, &class, message);
                    return Val { mode: Mode::Ref, ..out!("{code}") };
                }
                if fate != Fate::End {
                    self.helpers.insert("part");
                    let s = self.text_of(&args[0]);
                    let from = self.prim(&args[1]).0;
                    let to = args.get(2).map_or("None".to_string(), |a| format!("Some({})", self.prim(a).0));
                    let (code, prec) = self.settle(format!("part({s}, {from}, {to})"), fate, &class);
                    return Val { mode: Mode::Ref, prec, ..out!("{code}") };
                }
                let s = text!(0);
                let from = self.index_code(&args[1]);
                let to = args.get(2).map(|a| self.index_code(a));
                if self.f.wide(self.f.of(&args[0])) {
                    self.helpers.insert("substring");
                    let v = self.val(&args[0], false);
                    let v = self.solid(v, false);
                    let r = self.text_ref(&v);
                    let to = to.map_or_else(|| "usize::MAX".to_string(), |t| t.0);
                    return Val { mode: Mode::Ref, ..out!("substring({r}, {}, {to})", from.0) };
                }
                let from = if from.0 == "0" { String::new() } else { tight(&from.0, from.1, 36) };
                let to = to.map_or(String::new(), |t| tight(&t.0, t.1, 36));
                Val { mode: Mode::Ref, prec: UNARY, ..out!("&{s}[{from}..{to}]") }
            }
            "list.position" | "list.rposition" => {
                let v = self.container(&args[0], false);
                let elem = self.f.arg(v.ty, 0);
                let (lets, test) = self.sought(&args[1], elem);
                let code = format!("{}.iter().{}({test})", tight(&v.code, v.prec, ATOM), &name[5..]);
                in_block(&lets, Val { null: true, ..self.own_val(code, ATOM, self.f.size(ty)) })
            }
            "str.find" | "str.rfind" | "str.find_from" | "str.rfind_from" => {
                let code = self.search(name, args);
                Val { null: true, ..self.own_val(code, ATOM, self.f.size(ty)) }
            }
            // The position after the one that may be missing, or the start.
            "opt.past" => {
                let ExprKind::Int(by) = args[1].kind else { unreachable!("a literal") };
                let v = self.val_there(&args[0], false);
                let least = by - 1;
                let i = if self.is_size_type(v.ty) { "i" } else { "i as usize" };
                let code = format!("{}.map_or({least}, |i| {i} + {by})", tight(&v.code, v.prec, ATOM));
                self.own_val(code, ATOM, self.f.size(ty))
            }
            "str.index_of" | "str.last_index_of" => {
                let find = if name == "str.index_of" { "find" } else { "rfind" };
                let x = self.needle(&args[1]);
                if self.f.wide(self.f.of(&args[0])) {
                    let (s, to) = (text!(0), super::prim(&e.ty));
                    return out!("{s}.{find}({x}).map_or(-1, |i| {s}[..i].chars().count() as {to})");
                }
                out!("{}.{find}({x}).map_or(-1, |i| i as {})", text!(0), super::prim(&e.ty))
            }
            "str.index_of_from" | "str.last_index_of_from" => {
                let find = if name == "str.index_of_from" { "index_of_from" } else { "last_index_of_from" };
                out!("{}", self.searched(find, args))
            }
            // `s.substring(0, 4).equalsIgnoreCase("tel:")`
            "str.starts_with" | "str.ends_with"
                if let [_, Expr { kind: ExprKind::Str(word), .. }, _] = args =>
            {
                let word = word.to_lowercase();
                if name == "str.ends_with" {
                    return out!("{}.to_lowercase().ends_with({word:?})", text!(0));
                }
                let start = format!("get(..{})", word.len());
                out!("{}.{start}.is_some_and(|start| start.eq_ignore_ascii_case({word:?}))", text!(0))
            }
            "str.contains" | "str.starts_with" | "str.ends_with" => {
                let x = self.needle(&args[1]);
                out!("{}.{}({x})", text!(0), &name[4..])
            }
            // A list of letters.
            "str.starts_with_from" if !self.is_text(self.f.of(&args[0])) => {
                let v = self.container(&args[0], false);
                let list = tight(&v.code, v.prec, ATOM);
                let from = self.index_code(&args[2]);
                if let ExprKind::Str(word) = &args[1].kind {
                    let letters: Vec<String> = word.chars().map(|c| format!("{c:?}")).collect();
                    let from = tight(&from.0, from.1, 36);
                    return out!("{list}[{from}..].starts_with(&[{}])", letters.join(", "));
                }
                let from = tight(&from.0, from.1, 75);
                let word = self.text_of(&args[1]);
                let word = tight(word.trim_start_matches('&'), ATOM, ATOM);
                out!("{word}.chars().enumerate().all(|(i, c)| {list}.get({from} + i) == Some(&c))")
            }
            "str.starts_with_from" => {
                let x = self.needle(&args[1]);
                let i = self.index_code(&args[2]);
                if self.f.wide(self.f.of(&args[0])) {
                    self.helpers.insert("substring");
                    let s = self.text_of(&args[0]);
                    return out!("substring({s}, {}, usize::MAX).starts_with({x})", i.0);
                }
                out!("{}[{}..].starts_with({x})", text!(0), tight(&i.0, i.1, 36))
            }
            "str.matches" => {
                let s = self.text_of(&args[0]);
                let ExprKind::Str(pattern) = &args[1].kind else {
                    let code = self.error("matches with a pattern that is not a literal");
                    return self.own_val(code, ATOM, ty);
                };
                let s = tight(&s, if s.starts_with('&') { UNARY } else { ATOM }, ATOM);
                let Some((code, run)) = super::text::whole_match(&s, pattern) else {
                    let code = self.error(format!("the pattern {pattern:?}"));
                    return self.own_val(code, ATOM, ty);
                };
                if run {
                    self.helpers.insert("take_run");
                }
                let prec = if code.starts_with('{') {
                    BLOCK
                } else if code.contains(" == ") {
                    50
                } else if code.contains(" && ") {
                    45
                } else {
                    ATOM
                };
                self.own_val(code, prec, ty)
            }
            "str.split_limit" => {
                let (ExprKind::Str(pattern), ExprKind::Int(n)) = (&args[1].kind, &args[2].kind) else {
                    let code = self.error("split with a pattern or a limit that is not a literal");
                    return self.own_val(code, ATOM, ty);
                };
                if *n == 0 {
                    return self.op(e, "str.split", args, false);
                }
                let Some(separator) = super::text::separator(pattern).filter(|_| !pattern.is_empty()) else {
                    let code = self.error(format!("the pattern {pattern:?} with a limit"));
                    return self.own_val(code, ATOM, ty);
                };
                let own = if self.f.dynamic(self.f.arg(ty, 0)) { ".map(String::from)" } else { "" };
                if let super::text::Separator::Class { test, many: true } = &separator
                    && (*n > 2 || *n < 0)
                {
                    self.helpers.insert("splitn_runs");
                    let s = self.text_of(&args[0]);
                    let most = if *n < 0 { "usize::MAX".to_string() } else { n.to_string() };
                    let code = format!("splitn_runs({s}, {most}, {test})");
                    let code = if own.is_empty() {
                        code
                    } else {
                        format!("{code}.into_iter(){own}.collect::<Vec<_>>()")
                    };
                    return out!("{code}");
                }
                let mark = separator.pattern();
                let how = if *n > 0 { format!("splitn({n}, {mark})") } else { format!("split({mark})") };
                let less = match &separator {
                    super::text::Separator::Class { many: true, .. } => {
                        format!(".map(|part| part.trim_start_matches({mark}))")
                    }
                    super::text::Separator::Around(_) => ".map(str::trim)".to_string(),
                    _ => String::new(),
                };
                out!("{}.{how}{less}{own}.collect::<Vec<_>>()", text!(0))
            }
            "str.upper" => out!("{}.to_uppercase()", text!(0)),
            "str.lower" => out!("{}.to_lowercase()", text!(0)),
            "str.normalized" => {
                let ExprKind::Str(form) = &args[1].kind else { unreachable!("the form that is meant") };
                out!("{}.{form}().collect::<String>()", text!(0))
            }
            "str.trim" | "str.strip" => {
                let s = text!(0);
                if name == "str.trim" && self.f.wide(self.f.of(&args[0])) {
                    return Val { mode: Mode::Ref, ..out!("{s}.trim_matches(|c| c <= ' ')") };
                }
                if name == "str.strip" && self.f.wide(self.f.of(&args[0])) {
                    self.helpers.insert("is_space");
                    return Val { mode: Mode::Ref, ..out!("{s}.trim_matches(is_space)") };
                }
                Val { mode: Mode::Ref, ..out!("{s}.trim()") }
            }
            "str.is_blank" if self.f.wide(self.f.of(&args[0])) => {
                self.helpers.insert("is_space");
                out!("{}.chars().all(is_space)", text!(0))
            }
            "str.is_blank" => out!("{}.trim().is_empty()", text!(0)),
            "str.repeat" => {
                let class = self.failure_class("Argument");
                let fate = self.fate(&class, false);
                if fate == Fate::End || self.natural(&args[1]) {
                    let n = self.index(&args[1]);
                    return out!("{}.repeat({n})", text!(0));
                }
                let text = text!(0);
                let n = self.prim(&args[1]).0;
                let message = Some("\"count is negative\"".into());
                let n = self.or_failure(format!("usize::try_from({n}).ok()"), fate, &class, message);
                out!("{text}.repeat({n})")
            }
            "str.replace" => {
                let most = args.get(3).map(|n| self.index(n));
                let x = self.needle(&args[1]);
                let y = match &args[2].kind {
                    ExprKind::Char(c) => super::text::literal(&char::from_u32(*c).unwrap_or('?').to_string()),
                    _ if args[2].ty == Type::Char => format!("&{}.to_string()", number!(2)),
                    _ => self.text_of(&args[2]),
                };
                match most {
                    Some(n) => out!("{}.replacen({x}, {y}, {n})", text!(0)),
                    None => out!("{}.replace({x}, {y})", text!(0)),
                }
            }
            "str.replace_all" => {
                let y = self.text_of(&args[2]);
                let ExprKind::Str(pattern) = &args[1].kind else {
                    let code = self.error("replaceAll with a pattern that is not a literal");
                    return self.own_val(code, ATOM, ty);
                };
                let Some(sep) = super::text::separator(pattern) else {
                    let code = self.error(format!("the pattern {pattern:?}"));
                    return self.own_val(code, ATOM, ty);
                };
                let empty = matches!(&args[2].kind, ExprKind::Str(s) if s.is_empty());
                if matches!(sep, super::text::Separator::Around(_)) {
                    let code = self.error(format!("the pattern {pattern:?}"));
                    return self.own_val(code, ATOM, ty);
                }
                if sep.is_spaces() && !empty {
                    return out!("{}.split_whitespace().collect::<Vec<_>>().join({y})", text!(0));
                }
                if let super::text::Separator::Class { test, many: true } = &sep
                    && !empty
                {
                    self.helpers.insert("replace_runs");
                    let s = self.text_of(&args[0]);
                    return out!("replace_runs({s}, {test}, {y})");
                }
                out!("{}.replace({}, {y})", text!(0), sep.pattern())
            }
            "str.split" => {
                let parts = self.split(args);
                let own = if self.f.dynamic(self.f.arg(ty, 0)) { ".map(String::from)" } else { "" };
                out!("{parts}{own}.collect::<Vec<_>>()")
            }
            "str.replace_first" => {
                let y = self.text_of(&args[2]);
                let found = match &args[1].kind {
                    ExprKind::Str(pattern) => super::text::separator(pattern),
                    _ => None,
                };
                match found {
                    Some(super::text::Separator::Text(t)) => {
                        out!("{}.replacen({}, {y}, 1)", text!(0), super::text::literal(&t))
                    }
                    Some(super::text::Separator::Class { test, many: false }) => {
                        out!("{}.replacen({test}, {y}, 1)", text!(0))
                    }
                    _ => {
                        let code = self.error("the first match of a pattern");
                        self.own_val(code, ATOM, ty)
                    }
                }
            }
            "str.trim_start" | "str.trim_end" => {
                Val { mode: Mode::Ref, ..out!("{}.{}()", text!(0), &name[4..]) }
            }
            "str.distance" => {
                self.helpers.insert("distance");
                out!("distance({}, {})", self.text_of(&args[0]), self.text_of(&args[1]))
            }
            "str.distance_ignore_case" => {
                self.helpers.insert("distance");
                out!("distance(&{}.to_lowercase(), &{}.to_lowercase())", text!(0), text!(1))
            }
            "str.compare_ignore_case" => {
                let code = format!("{}.to_lowercase().cmp(&{}.to_lowercase()) as i32", text!(0), text!(1));
                self.own_val(code, AS, ty)
            }
            // One byte for each character.
            "str.bytes" if is_latin(args) => {
                let bytes = if self.f.wide(self.f.of(&args[0])) {
                    "u8::try_from(c).unwrap_or(b'?')"
                } else {
                    "c as u8"
                };
                let text = text!(0);
                let of = self.byte_type(ty);
                let bytes = if of == "i8" { format!("{bytes} as i8") } else { bytes.to_string() };
                self.made(format!("{text}.chars().map(|c| {bytes}).collect::<Vec<{of}>>()"), ty)
            }
            "str.from_bytes" if is_latin(args) => {
                let v = self.val(&args[0], false);
                let v = self.solid(v, false);
                let of = self.byte_type(v.ty);
                let bytes = tight(&v.code, v.prec, ATOM);
                let bytes = bytes.strip_suffix(".to_vec()").unwrap_or(&bytes);
                let one = if of == "i8" { "char::from(b as u8)" } else { "char::from(b)" };
                out!("{bytes}.iter().map(|&b| {one}).collect::<String>()")
            }
            "str.bytes" | "str.from_bytes"
                if args.len() > 1 && !crate::settings::encoded(name, args, |_| None) =>
            {
                let of = match &args[1].kind {
                    ExprKind::Str(of) if of.starts_with("UTF-16") => of.as_str(),
                    _ => "",
                };
                let to = self.byte_type(ty);
                let cast = if to == "i8" { ".map(|b| b as i8)" } else { "" };
                let units = |end| format!("encode_utf16().flat_map(u16::to_{end}_bytes){cast}");
                match (name, of) {
                    ("str.bytes", "UTF-16BE" | "UTF-16LE") => {
                        let units = units(if of == "UTF-16BE" { "be" } else { "le" });
                        let text = text!(0);
                        self.made(format!("{text}.{units}.collect::<Vec<{to}>>()"), ty)
                    }
                    ("str.bytes", _) => {
                        self.helpers.insert("encoded");
                        let (text, of) = (self.text_of(&args[0]), self.text_of(&args[1]));
                        let signed = if to == "i8" {
                            ".into_iter().map(|b| b as i8).collect::<Vec<i8>>()"
                        } else {
                            ""
                        };
                        self.made(format!("encoded({text}, {of}){signed}"), ty)
                    }
                    _ => {
                        self.helpers.insert("decoded");
                        let v = self.val(&args[0], false);
                        let v = self.solid(v, false);
                        let bytes = if self.byte_type(v.ty) == "i8" {
                            let bytes = tight(&v.code, v.prec, ATOM);
                            format!("&{bytes}.iter().map(|&b| b as u8).collect::<Vec<_>>()")
                        } else {
                            self.adapt_ref(&v, false)
                        };
                        out!("decoded({bytes}, {})", self.text_of(&args[1]))
                    }
                }
            }
            "str.bytes" if self.byte_type(ty) == "u8" => {
                let text = text!(0);
                Val { mode: Mode::Ref, ..out!("{text}.as_bytes()") }
            }
            "str.bytes" => {
                let text = text!(0);
                self.made(format!("{text}.bytes().map(|b| b as i8).collect::<Vec<i8>>()"), ty)
            }
            "array.signed" => {
                let v = self.val(&args[0], false);
                let v = self.solid(v, false);
                let bytes = tight(&v.code, v.prec, ATOM);
                self.made(format!("{bytes}.iter().map(|&b| b as i8).collect::<Vec<_>>()"), ty)
            }
            "str.from_bytes" => {
                let v = self.container(&args[0], false);
                if self.byte_type(v.ty) == "u8" {
                    let bytes = self.adapt_ref(&v, false);
                    return out!("String::from_utf8_lossy({bytes}).into_owned()");
                }
                let bytes = tight(&v.code, v.prec, ATOM);
                let bytes = bytes.strip_suffix(".to_vec()").unwrap_or(&bytes);
                out!(
                    "String::from_utf8_lossy(&{bytes}.iter().map(|&b| b as u8).collect::<Vec<_>>()).into_owned()"
                )
            }
            "str.chars" => {
                let text = text!(0);
                self.made(format!("{text}.chars().collect::<Vec<char>>()"), ty)
            }
            "str.join" => self.join(&args[0], &args[1], ty),
            "str.equals_ignore_case" if self.f.null(self.f.of(&args[1])) => {
                // Nothing is equal to a missing text. What the text itself does comes first.
                let v = self.val(&args[1], false);
                let other = self.adapt_ref(&v, true);
                let other = tight(&other, if other == v.code { v.prec } else { ATOM }, ATOM);
                let same = if self.f.wide(self.f.of(&args[0])) || self.f.wide(self.f.of(&args[1])) {
                    "to_lowercase() == other.to_lowercase()"
                } else {
                    "eq_ignore_ascii_case(other)"
                };
                if place(&args[0]) {
                    return out!("{other}.is_some_and(|other| {}.{same})", text!(0));
                }
                let first = text!(0);
                self.own_val(
                    format!("{{ let text = {first}; {other}.is_some_and(|other| text.{same}) }}"),
                    BLOCK,
                    ty,
                )
            }
            "str.equals_ignore_case" => {
                let x = self.text_of(&args[1]);
                if self.f.wide(self.f.of(&args[0])) || self.f.wide(self.f.of(&args[1])) {
                    let y = text!(1);
                    let code = format!("{}.to_lowercase() == {y}.to_lowercase()", text!(0));
                    return self.own_val(code, 50, ty);
                }
                out!("{}.eq_ignore_ascii_case({x})", text!(0))
            }
            "str.concat" if args.iter().any(|a| crate::failures::absent(self.p, self.f, a)) => {
                out!("format!(\"{{}}{{}}\", {}, {})", text!(0), text!(1))
            }
            "str.concat" => {
                let code = self.format_macro("format!", &[&args[0], &args[1]], "");
                out!("{code}")
            }
            "str.from_range" => {
                let fate = self.index_fate("TextIndex", false).0;
                let v = self.container(&args[0], false);
                let from = self.index_code(&args[1]);
                let many = |g: &mut Self, least: u8| {
                    let n = g.index_code(&args[2]);
                    tight(&n.0, n.1, least)
                };
                // What says how many there are by where they end.
                let end = match &args[2].kind {
                    ExprKind::Binary { op: BinOp::Sub, l, r } if same_value(r, &args[1]) => Some(l),
                    _ => None,
                };
                let range = match (&args[1].kind, &args[2].kind) {
                    (ExprKind::Int(0), _) => format!("..{}", many(self, 36)),
                    (ExprKind::Int(from), ExprKind::Int(n)) => format!("{from}..{}", from + n),
                    _ if let Some(end) = end => {
                        let from = tight(&from.0, from.1, 36);
                        let whole = matches!(&end.kind, ExprKind::Op(op, of)
                            if op == "array.len" && same_value(&of[0], &args[0]));
                        let end = if whole { String::new() } else { self.index_code(end).0 };
                        format!("{from}..{end}")
                    }
                    _ => {
                        let from = tight(&from.0, from.1, 75);
                        format!("{from}..{from} + {}", many(self, 76))
                    }
                };
                let whole = tight(&v.code, v.prec, ATOM);
                // The numbers of characters.
                let numbers = !matches!(self.f.shape(self.f.arg(v.ty, 0)), Shape::Prim(Type::Char));
                let texts = if numbers {
                    ".iter().filter_map(|&c| char::from_u32(c as u32)).collect::<String>()"
                } else {
                    ".iter().collect::<String>()"
                };
                if fate != Fate::End {
                    let class = self.failure_class("TextIndex");
                    let whole = whole.trim_start_matches('&');
                    let message = Some("\"a range out of bounds\"".into());
                    let part = self.or_failure(format!("{whole}.get({range})"), fate, &class, message);
                    return out!("{part}{texts}");
                }
                out!("{whole}[{range}]{texts}")
            }
            // ---- builders
            "sb.new" => self.made("String::new()".into(), ty),
            "sb.from" if self.pooled_node(ty) => {
                let v = self.val(&args[0], false);
                let text = self.text_ref(&v);
                self.made(format!("{}.to_string()", tight(text.trim_start_matches('&'), ATOM, ATOM)), ty)
            }
            "sb.from" => {
                let v = self.val(&args[0], false);
                // A builder that is not used after this can become the new one.
                if args[0].ty == Type::Builder && !v.null && self.movable(Some(&args[0]), &v) {
                    let copy = Repair::Clone(args[0].id);
                    let code = match self.d.has(&copy) {
                        true => format!("{}.clone()", tight(&v.code, v.prec, ATOM)),
                        false => format!("{}{}", self.mark(copy), v.code),
                    };
                    return self.own_val(code, ATOM, ty);
                }
                let code = self.to_own(v, Some(&args[0]), false, true);
                self.own_val(code.0, code.1, ty)
            }
            "sb.push" => {
                let mut parts = Vec::new();
                let root = chain(e, &mut parts);
                if matches!(root.kind, ExprKind::Op(..)) {
                    let mut made = root;
                    while let ExprKind::Op(name, args) = &made.kind
                        && name.starts_with("sb.")
                        && !matches!(name.as_str(), "sb.new" | "sb.from")
                    {
                        made = &args[0];
                    }
                    if matches!(
                        made.kind,
                        ExprKind::Local(_) | ExprKind::Field { .. } | ExprKind::Static { .. }
                    ) {
                        self.error("a chain of changes to a text inside of an expression");
                    }
                    // A builder made here: the text itself.
                    let first = if self.pooled_node(ty) { String::new() } else { self.val(root, false).code };
                    let text = self.free_name("text");
                    let code = self.append(&text, &parts);
                    if self.pooled_node(ty) {
                        let first = match &root.kind {
                            ExprKind::Op(name, args) if name == "sb.from" => {
                                let v = self.val(&args[0], false);
                                let from = self.text_ref(&v);
                                format!("{}.to_string()", tight(from.trim_start_matches('&'), ATOM, ATOM))
                            }
                            _ => "String::new()".to_string(),
                        };
                        return self.made(format!("{{ let mut {text} = {first}; {code}; {text} }}"), ty);
                    }
                    return self.own_val(
                        format!("{{ let mut {text} = {first}; {code}; {text} }}"),
                        BLOCK,
                        ty,
                    );
                }
                let v = self.val(root, true);
                if matches!(root.kind, ExprKind::Call { .. }) {
                    // What a call gives, and only once.
                    let text = self.free_name("text");
                    let code = self.append(&text, &parts);
                    let start = if v.mode == Mode::Mut { "let" } else { "let mut" };
                    let code = format!("{{ {start} {text} = {}; {code}; {text} }}", v.code);
                    return Val { mode: v.mode, ..self.own_val(code, BLOCK, ty) };
                }
                let steps = self.in_steps(root, &parts);
                let steps: Vec<String> = steps.into_iter().map(|p| self.append(&v.code, p)).collect();
                let code = steps.join("; ");
                if self.pooled_node(ty) {
                    let id = self.which_builder(v);
                    return self.own_val(format!("{{ {code}; {} }}", id.code), BLOCK, ty);
                }
                let back = if v.mode == Mode::Mut { v.code.clone() } else { format!("&mut {}", v.code) };
                Val { mode: Mode::Mut, ..self.own_val(format!("{{ {code}; {back} }}"), BLOCK, ty) }
            }
            "sb.push_range" => {
                let v = self.val(&args[0], true);
                let s = self.text_of(&args[1]);
                let (a, b) = (self.index_code(&args[2]), self.index_code(&args[3]));
                if self.f.wide(self.f.of(&args[1])) {
                    self.helpers.insert("substring");
                    return out!("{}.push_str(substring({s}, {}, {}))", v.code, a.0, b.0);
                }
                let s = tight(&s, if s.starts_with('&') { UNARY } else { ATOM }, ATOM);
                out!("{}.push_str(&{s}[{}..{}])", v.code, tight(&a.0, a.1, 36), tight(&b.0, b.1, 36))
            }
            "sb.insert" | "sb.delete_at" | "sb.delete" | "sb.replace" if !top => {
                // The builder itself is the value.
                let v = self.val(&args[0], true);
                if v.mode == Mode::Own {
                    let text = self.free_name("text");
                    let l = Local { declared: true, ..Local::new(&text, Mode::Own, v.ty) };
                    self.names_used.insert(text.clone());
                    self.locals.insert("(builder)".into(), l);
                    let inner = Expr { kind: ExprKind::Local("(builder)".into()), ..args[0].clone() };
                    let mut with = args.to_vec();
                    with[0] = inner;
                    let code = self.on_builder(e, name, &with);
                    self.names_used.remove(&text);
                    return self.own_val(
                        format!("{{ let mut {text} = {}; {code}; {text} }}", v.code),
                        BLOCK,
                        ty,
                    );
                }
                let code = self.on_builder(e, name, args);
                let back = if v.mode == Mode::Mut { v.code } else { format!("&mut {}", v.code) };
                Val { mode: Mode::Mut, ..self.own_val(format!("{{ {code}; {back} }}"), BLOCK, ty) }
            }
            "sb.insert" => {
                let i = self.start_of(&args[0], &args[1]).0;
                let v = self.val(&args[0], true);
                let b = tight(&v.code, v.prec, ATOM);
                if args[2].ty == Type::Char {
                    let c = self.prim(&args[2]).0;
                    return out!("{b}.insert({i}, {c})");
                }
                let x = if self.is_text(self.f.of(&args[2])) {
                    self.text_of(&args[2])
                } else {
                    format!("&{}", self.shown(&args[2]))
                };
                out!("{b}.insert_str({i}, {x})")
            }
            "sb.reverse" => {
                let v = self.val(&args[0], true);
                if v.mode == Mode::Own {
                    return out!("{}.chars().rev().collect::<String>()", tight(&v.code, v.prec, ATOM));
                }
                let star = if v.mode == Mode::Mut { "*" } else { "" };
                if top {
                    return self.own_val(format!("{star}{0} = {0}.chars().rev().collect()", v.code), 30, ty);
                }
                let back = if v.mode == Mode::Mut { v.code.clone() } else { format!("&mut {}", v.code) };
                Val {
                    mode: Mode::Mut,
                    ..self.own_val(
                        format!("{{ {star}{0} = {0}.chars().rev().collect(); {back} }}", v.code),
                        BLOCK,
                        ty,
                    )
                }
            }
            crate::lent_texts::BACK => {
                let (to, from) = (self.val(&args[0], true), self.val(&args[1], true));
                let copy = Repair::Clone(args[1].id);
                let from = if self.movable(Some(&args[1]), &from) && !self.d.has(&copy) {
                    format!("{}{}", self.mark(copy), from.code)
                } else {
                    let of = if from.mode == Mode::Mut { "" } else { "&mut " };
                    format!("std::mem::take({of}{})", tight(&from.code, from.prec, UNARY))
                };
                let star = if to.mode == Mode::Mut { "*" } else { "" };
                self.own_val(format!("{star}{} = {from}", to.code), 30, ty)
            }
            "sb.set_len" => {
                let v = self.container(&args[0], true);
                let n = self.start_of(&args[0], &args[1]).0;
                out!("{}.truncate({n})", tight(&v.code, v.prec, ATOM))
            }
            "sb.delete_at" | "sb.delete" | "sb.replace" | "sb.set_char" => {
                let v = self.container(&args[0], true);
                let b = tight(&v.code, v.prec, ATOM);
                let wide = self.f.wide(self.f.of(&args[0]));
                let i = self.start_of(&args[0], &args[1]);
                if name == "sb.delete_at" {
                    if conflicts(&b, &i.0) {
                        return self.own_val(format!("{{ let at = {}; {b}.remove(at); }}", i.0), BLOCK, ty);
                    }
                    return out!("{b}.remove({})", i.0);
                }
                let i = tight(&i.0, i.1, 36);
                if name == "sb.set_char" {
                    let c = number!(2);
                    if wide {
                        // The new one can take more bytes than the old one.
                        let code = match i.as_str() {
                            "0" => format!("{{ {b}.remove(0); {b}.insert(0, {c}); }}"),
                            _ => format!("{{ let at = {i}; {b}.remove(at); {b}.insert(at, {c}); }}"),
                        };
                        return self.own_val(code, BLOCK, ty);
                    }
                    let c = match &args[2].kind {
                        ExprKind::Char(c) if let Some(c) = char::from_u32(*c) => {
                            format!("{:?}", c.to_string())
                        }
                        _ => format!("&{c}.to_string()"),
                    };
                    return out!("{b}.replace_range({i}..{i} + 1, {c})");
                }
                let to = self.start_of(&args[0], &args[2]);
                let to = if self.index_is_length(&args[2], &args[0]) {
                    String::new()
                } else {
                    format!("{}.min({b}.len())", tight(&to.0, to.1, ATOM))
                };
                let with = if name == "sb.replace" { self.text_of(&args[3]) } else { "\"\"".into() };
                let range = format!("{i}..{to}");
                if conflicts(&b, &range) {
                    return self.own_val(
                        format!("{{ let range = {range}; {b}.replace_range(range, {with}); }}"),
                        BLOCK,
                        ty,
                    );
                }
                out!("{b}.replace_range({range}, {with})")
            }
            // ---- characters
            // The number need not be one of a character: -1, say, where a text is at its end.
            _ if let Some(test) = self.test_of_code(name, args) => out!("{test}"),
            "char.starts_name" | "char.is_in_name" => {
                let test = if name == "char.starts_name" { "alphabetic" } else { "alphanumeric" };
                let c = number!(0);
                if c.chars().all(|c| c.is_alphanumeric() || "_.".contains(c)) {
                    let code = format!("{c}.is_{test}() || {c} == '_' || {c} == '$'");
                    return self.own_val(code, 30, ty);
                }
                out!("matches!({c}, c if c.is_{test}() || c == '_' || c == '$')")
            }
            "char.is_unseen" => out!("matches!({}, {UNSEEN})", self.prim(&args[0]).0),
            "char.is_basic" => {
                let c = number!(0);
                self.own_val(format!("{c}.len_utf16() == 1"), 50, ty)
            }
            "char.is_digit" | "char.in_digits" | "char.in_lower" | "char.in_upper" => {
                let kind = match name {
                    "char.in_lower" => "lowercase",
                    "char.in_upper" => "uppercase",
                    _ => "digit",
                };
                let v = self.prim(&args[0]);
                match super::expr::byte_of(&v.0) {
                    Some(byte) => out!("{byte}.is_ascii_{kind}()"),
                    None => out!("{}.is_ascii_{kind}()", tight(&v.0, v.1, ATOM)),
                }
            }
            "char.is_letter" | "char.is_letter_or_digit" | "char.is_upper" | "char.is_lower" => {
                let kind = match name {
                    "char.is_letter" => "alphabetic",
                    "char.is_letter_or_digit" => "alphanumeric",
                    "char.is_upper" => "uppercase",
                    _ => "lowercase",
                };
                let v = self.prim(&args[0]);
                match super::expr::byte_of(&v.0) {
                    Some(byte) => out!("{byte}.is_ascii_{kind}()"),
                    None => out!("{}.is_{kind}()", tight(&v.0, v.1, ATOM)),
                }
            }
            "char.is_space" if self.f.wide(self.f.of(&args[0])) => {
                self.helpers.insert("is_space");
                out!("is_space({})", self.prim(&args[0]).0)
            }
            "char.is_space" => out!("{}.is_whitespace()", number!(0)),
            // Rust also counts what ends a line and the like as white space.
            "char.is_blank" => {
                let c = number!(0);
                if c.chars().all(|c| c.is_alphanumeric() || c == '_') {
                    return self.own_val(format!("{c}.is_whitespace() && !{c}.is_control()"), 20, ty);
                }
                let code = format!("{{ let c = {c}; c.is_whitespace() && !c.is_control() }}");
                self.own_val(code, BLOCK, ty)
            }
            "char.upper" | "char.lower" => {
                let way = if name == "char.upper" { "upper" } else { "lower" };
                if self.f.wide(self.f.of(&args[0])) {
                    self.helpers.insert("change_case");
                    return out!("change_case({}, char::to_{way}case)", self.prim(&args[0]).0).with(|v| {
                        v.code = v
                            .code
                            .replace("change_case", &format!("to_{way}"))
                            .replace(&format!(", char::to_{way}case"), "")
                    });
                }
                out!("{}.to_ascii_{way}case()", number!(0))
            }
            "char.number" => out!("{}.to_digit(36).map_or(-1, |d| d as i32)", number!(0)),
            "char.digit" => {
                let radix = self.radix(&args[1]);
                out!("{}.to_digit({radix}).map_or(-1, |d| d as i32)", number!(0))
            }
            "char.from_digit" => {
                let (digit, radix) = (self.radix(&args[0]), self.radix(&args[1]));
                out!("char::from_digit({digit}, {radix}).unwrap_or('\\0')")
            }
            // ---- numbers
            "num.to_i8" | "num.to_i16" | "num.to_i32" | "num.to_i64" | "num.to_f32" | "num.to_f64" => {
                let v = self.prim(&args[0]);
                let to = &name[7..];
                let from = match &args[0].ty {
                    Type::Boxed(t) => (**t).clone(),
                    t => t.clone(),
                };
                if super::prim(&from) == to {
                    return self.own_val(v.0, v.1, ty);
                }
                self.own_val(format!("{} as {to}", tight(&v.0, v.1, AS)), AS, ty)
            }
            "num.add" => {
                let (a, b) = (self.prim(&args[0]), self.prim(&args[1]));
                self.arithmetic(BinOp::Add, a, b, &e.ty, &args[1], &args[0], ty)
            }
            "int.parse" | "float.parse" | "int.parse_radix" => {
                let kind = super::prim(match &e.ty {
                    Type::Boxed(t) => t,
                    t => t,
                });
                let s = text!(0);
                let tens = args.get(1).is_some_and(|r| matches!(r.kind, ExprKind::Int(10)));
                let parse = if name == "int.parse_radix" && !tens {
                    let radix = self.radix(&args[1]);
                    format!("{kind}::from_str_radix({}, {radix})", self.text_of(&args[0]))
                } else if name == "float.parse" {
                    // `1d` and `0x1p3` are numbers in Java.
                    if let ExprKind::Str(text) = &args[0].kind
                        && let number = text.trim().to_ascii_lowercase()
                        && let number = number.trim_start_matches(['+', '-'])
                        && (number.starts_with("0x") && number.contains('p')
                            || number.strip_suffix(['d', 'f']).is_some_and(|n| n.parse::<f64>().is_ok()))
                    {
                        self.error("a number written in a way that Rust does not read");
                    }
                    format!("{s}.trim().parse::<{kind}>()")
                } else {
                    format!("{s}.parse::<{kind}>()")
                };
                self.parsed(name, parse, &args[0], ty)
            }
            "int.parse_unsigned" => {
                let kind = super::prim(match &e.ty {
                    Type::Boxed(t) => t,
                    t => t,
                });
                let bits = kind.replace('i', "u");
                let text = self.text_of(&args[0]);
                let parse = match args.get(1) {
                    Some(radix) if !matches!(radix.kind, ExprKind::Int(10)) => {
                        format!("{bits}::from_str_radix({text}, {})", self.radix(radix))
                    }
                    _ => format!("{}.parse::<{bits}>()", text!(0)),
                };
                let v = self.parsed(name, parse, &args[0], ty);
                self.own_val(format!("{} as {kind}", tight(&v.code, v.prec, AS)), AS, ty)
            }
            "bool.parse" => {
                let v = self.val(&args[0], false);
                if v.code == "None" {
                    return out!("false");
                }
                if v.null {
                    // No text does not say `true` either.
                    let place = self.adapt_ref(&v, true);
                    let level = if place.starts_with(['*', '&']) { UNARY } else { ATOM };
                    let place = tight(place.trim_end_matches(".copied()"), level, ATOM);
                    return out!("{place}.is_some_and(|text| text.eq_ignore_ascii_case(\"true\"))");
                }
                out!("{}.eq_ignore_ascii_case(\"true\")", text!(0))
            }
            "bool.xor" | "bool.and" | "bool.or" => {
                let (op, prec) = match name {
                    "bool.xor" => ("^", 60),
                    "bool.and" => ("&", 65),
                    _ => ("|", 55),
                };
                let (a, b) = (self.prim(&args[0]), self.prim(&args[1]));
                self.own_val(
                    format!("{} {op} {}", tight(&a.0, a.1, prec), tight(&b.0, b.1, prec + 1)),
                    prec,
                    ty,
                )
            }
            "math.min" | "math.max" => {
                let which = &name[5..];
                if !matches!(self.f.shape(ty), Shape::Prim(_)) {
                    let (a, b) = (self.own(&args[0], ty), self.own(&args[1], ty));
                    return out!("{a}.{which}({b})");
                }
                if name == "math.max" && matches!(args[1].kind, ExprKind::Int(0)) && self.natural(&args[0]) {
                    return self.val(&args[0], false);
                }
                let mut number = |e: &Expr| match self.prim(e) {
                    (code, UNARY) if code.starts_with('*') => super::expr::compared(&code, UNARY),
                    _ => self.operand(e),
                };
                let first = number(&args[0]);
                let (first, second) = if matches!(args[0].kind, ExprKind::Int(_) | ExprKind::Float(_)) {
                    let second = number(&args[1]);
                    // Beside a number of a known type, a literal needs none.
                    let first = if undecided(&args[1]) { first } else { self.prim(&args[0]).0 };
                    (second, first)
                } else {
                    (first, self.prim(&args[1]).0)
                };
                out!("{first}.{which}({second})")
            }
            "math.abs" => {
                if let ExprKind::Binary { op: BinOp::Sub, l, r } = &unwrapped(&args[0]).kind
                    && !matches!(l.kind, ExprKind::Int(_))
                    && let (Some(l), Some(r)) = (self.plain_size(l), self.plain_size(r))
                {
                    let code = format!("{}.abs_diff({}) as i32", tight(&l.0, l.1, ATOM), r.0);
                    return self.own_val(code, AS, ty);
                }
                out!("{}.abs()", number!(0))
            }
            "math.asin" | "math.acos" | "math.atan" | "math.cbrt" | "math.log10" => {
                out!("{}.{}()", number!(0), &name[5..])
            }
            "math.atan2" | "math.hypot" => {
                out!("{}.{}({})", number!(0), &name[5..], self.prim(&args[1]).0)
            }
            "math.sqrt" | "math.floor" | "math.ceil" | "math.sin" | "math.cos" | "math.tan" | "math.exp"
            | "math.to_radians" | "math.to_degrees" | "math.sinh" | "math.cosh" | "math.tanh"
            | "math.ln_1p" | "math.exp_m1" | "math.next_up" | "math.next_down" => {
                let x = number!(0);
                out!("{x}.{}()", &name[5..])
            }
            "math.log" => out!("{}.ln()", number!(0)),
            "math.rint" => out!("{}.round_ties_even()", number!(0)),
            "math.pow" => {
                if matches!(&args[1].kind, ExprKind::Int(2))
                    || matches!(&args[1].kind, ExprKind::Float(s) if s == "2.0")
                    || matches!(&args[1].kind, ExprKind::Cast(c) if matches!(c.kind, ExprKind::Int(2)))
                {
                    let x = self.prim(&args[0]);
                    if is_name(&x.0) || x.0.split('.').all(is_name) {
                        return self.own_val(format!("{0} * {0}", x.0), 80, ty);
                    }
                    return out!("{}.powi(2)", tight(&x.0, x.1, ATOM));
                }
                let x = number!(0);
                out!("{x}.powf({})", self.prim(&args[1]).0)
            }
            "math.round" => {
                let x = if undecided(&args[0]) {
                    self.operand(&args[0])
                } else {
                    let (x, prec) = self.prim(&args[0]);
                    tight(&x, prec, 75)
                };
                let code = format!("({x} + 0.5).floor() as {}", super::prim(&e.ty));
                self.own_val(code, AS, ty)
            }
            "math.signum" => {
                self.helpers.insert("sign");
                let x = self.prim(&args[0]);
                if e.ty == Type::F32 {
                    return self.own_val(format!("sign({}.into()) as f32", tight(&x.0, x.1, ATOM)), AS, ty);
                }
                out!("sign({})", x.0)
            }
            "math.clamp" => {
                let (lo, hi) = (self.prim(&args[1]).0, self.prim(&args[2]).0);
                if float || args[0].ty != e.ty {
                    let x = self.prim(&args[0]).0;
                    let to = super::prim(&e.ty);
                    return if float {
                        out!("{}.clamp({lo}, {hi})", number!(0))
                    } else {
                        self.own_val(
                            format!("{}.clamp({lo} as i64, {hi} as i64) as {to}", tight(&x, 0, ATOM)),
                            AS,
                            ty,
                        )
                    };
                }
                out!("{}.clamp({lo}, {hi})", number!(0))
            }
            "math.add_exact" | "math.mul_exact" | "math.sub_exact" => {
                let how = &name[5..8];
                let code = format!("{}.checked_{how}({})", number!(0), self.prim(&args[1]).0);
                let message = if e.ty == Type::I64 { "\"long overflow\"" } else { "\"integer overflow\"" };
                let code = self.or_fail(code, "Arithmetic", Some(format!("{message}.to_string()")));
                out!("{code}")
            }
            "math.ceil_div" => {
                let (a, b) = (number!(0), self.operand(&args[1]));
                if self.natural(&args[0]) && self.natural(&args[1]) {
                    return self.own_val(format!("-(-{a}).div_euclid({b})"), UNARY, ty);
                }
                // The least number has no opposite.
                self.helpers.insert("floor_div");
                self.own_val(format!("-floor_div({a}, -{b})"), UNARY, ty)
            }
            "math.neg_exact" | "math.narrow_exact" | "math.abs_exact" => {
                let (code, message) = if name != "math.narrow_exact" {
                    let long = e.ty == Type::I64;
                    let message = if long { "\"long overflow\"" } else { "\"integer overflow\"" };
                    (format!("{}.checked_{}()", number!(0), &name[5..8]), message)
                } else {
                    (format!("i32::try_from({}).ok()", self.prim(&args[0]).0), "\"integer overflow\"")
                };
                let code = self.or_fail(code, "Arithmetic", Some(format!("{message}.to_string()")));
                out!("{code}")
            }
            "math.mul_high" => {
                let (a, b) = (number!(0), number!(1));
                self.own_val(format!("(({a} as i128 * {b} as i128) >> 64) as i64"), AS, ty)
            }
            "math.mul_high_unsigned" => {
                let bits = [&args[0], &args[1]].map(|n| {
                    let code = self.prim(n);
                    super::expr::bits_of(n, &code, "u64")
                });
                self.own_val(format!("(({} as u128 * {} as u128) >> 64) as i64", bits[0], bits[1]), AS, ty)
            }
            "math.mul_add" => {
                let (b, c) = (self.prim(&args[1]).0, self.prim(&args[2]).0);
                out!("{}.mul_add({b}, {c})", number!(0))
            }
            "math.copysign" => out!("{}.copysign({})", number!(0), self.prim(&args[1]).0),
            "int.signum" => out!("{}.signum()", number!(0)),
            "int.bit_count" => {
                let code = format!("{}.count_ones() as {}", number!(0), prim(&e.ty));
                self.own_val(code, AS, ty)
            }
            "int.trailing_zeros" | "int.leading_zeros" => {
                let code = format!("{}.{}() as {}", number!(0), &name[4..], prim(&e.ty));
                self.own_val(code, AS, ty)
            }
            "int.rotate_left" | "int.rotate_right" => {
                if let ExprKind::Int(n) = args[1].kind {
                    let bits = if args[0].ty == Type::I64 { 64 } else { 32 };
                    return out!("{}.{}({})", number!(0), &name[4..], n.rem_euclid(bits));
                }
                let n = self.prim(&args[1]);
                out!("{}.{}({} as u32)", number!(0), &name[4..], tight(&n.0, n.1, AS))
            }
            "int.highest_one" | "int.lowest_one" => out!("{}.isolate_{}()", number!(0), &name[4..]),
            "int.fits_i8" | "int.fits_i16" | "int.fits_u16" | "int.fits_i32" => {
                let n = self.prim(&args[0]);
                out!("{}::try_from({}).is_ok()", &name[9..], n.0)
            }
            "int.reverse_bits" | "int.swap_bytes" => out!("{}.{}()", number!(0), &name[4..]),
            "int.compare_unsigned"
            | "int.div_unsigned"
            | "int.rem_unsigned"
            | "int.text_unsigned"
            | "int.widen_unsigned" => {
                let size = super::prim(&args[0].ty).trim_start_matches('i').to_string();
                let bare: Vec<String> = args
                    .iter()
                    .map(|a| match a.kind {
                        ExprKind::Int(n) if n >= 0 => n.to_string(),
                        _ => {
                            let x = self.prim(a);
                            super::expr::bits_of(a, &x, &format!("u{size}"))
                        }
                    })
                    .collect();
                let to = super::prim(&e.ty);
                match name {
                    "int.compare_unsigned" => {
                        let other = if matches!(args[1].kind, ExprKind::Int(n) if n >= 0) {
                            bare[1].clone()
                        } else {
                            format!("({})", bare[1])
                        };
                        let code = format!("({}).cmp(&{other}) as i32", bare[0]);
                        self.own_val(code, AS, ty)
                    }
                    "int.text_unsigned" => out!("({}).to_string()", bare[0]),
                    "int.widen_unsigned" => self.own_val(format!("{} as {to}", bare[0]), AS, ty),
                    _ => {
                        let op = if name == "int.div_unsigned" { "/" } else { "%" };
                        self.own_val(format!("({} {op} {}) as {to}", bare[0], bare[1]), AS, ty)
                    }
                }
            }
            // Any base that there is no digit for counts as ten.
            "int.text_radix" if matches!(args[1].kind, ExprKind::Int(n) if n == 10 || !(2..=36).contains(&n)) =>
            {
                out!("{}.to_string()", number!(0))
            }
            "int.text_radix" => {
                self.helpers.insert("to_radix");
                let x = self.prim(&args[0]);
                let x =
                    if args[0].ty == Type::I64 { x.0 } else { format!("{} as i64", tight(&x.0, x.1, AS)) };
                let radix = self.radix(&args[1]);
                out!("to_radix({x}, {radix})")
            }
            "int.hex" | "int.binary" | "int.octal" => {
                let spec = match name {
                    "int.hex" => "x",
                    "int.octal" => "o",
                    _ => "b",
                };
                let x = self.prim(&args[0]).0;
                if is_name(&x) {
                    out!("format!(\"{{{x}:{spec}}}\")")
                } else {
                    out!("format!(\"{{:{spec}}}\", {x})")
                }
            }
            "float.is_nan" => out!("{}.is_nan()", number!(0)),
            "float.is_finite" => out!("{}.is_finite()", number!(0)),
            "float.is_infinite" => out!("{}.is_infinite()", number!(0)),
            "float.bits" => {
                let code = format!("{}.to_bits() as {}", number!(0), super::prim(&e.ty));
                self.own_val(code, AS, ty)
            }
            "float.from_bits" => {
                let (to, bits) = if e.ty == Type::F32 { ("f32", "u32") } else { ("f64", "u64") };
                let x = self.prim(&args[0]);
                out!("{to}::from_bits({} as {bits})", tight(&x.0, x.1, AS))
            }
            // ---- hashes
            "hash" | "hash_all" => self.hash(name, args, ty),
            // Any number does that is the object's own for as long as it is there.
            "identity" => self.hash("hash", args, ty),
            // ---- enums and classes
            "enum.ordinal" => {
                let v = self.val(&args[0], false);
                let v = self.solid(v, false);
                self.own_val(format!("{} as i32", tight(&v.code, v.prec, AS)), AS, ty)
            }
            "enum.name" => {
                let v = self.val(&args[0], false);
                let v = self.solid(v, false);
                let named = self.enum_named(v.ty);
                out!("{}.{named}()", tight(&v.code, v.prec, ATOM))
            }
            "enum.values" => {
                let elem = self.f.arg(ty, 0);
                let all = self.enum_all(elem);
                out!("{all}.to_vec()")
            }
            "enum.value_of" => {
                let Shape::Class(c) = self.f.shape(ty).clone() else { return out!("unreachable!()") };
                let all = self.enum_all(ty);
                let named = self.enum_named(ty);
                let s = self.text_of(&args[0]);
                let mut s = s.strip_prefix('&').map_or(s.clone(), str::to_string);
                let mut first = String::new();
                if !crate::infer::pure(&args[0]) || s.ends_with('?') {
                    // It is worked out once, and not for each constant.
                    let name = self.free_name("name");
                    first = format!("let {name} = {s};\n");
                    s = name;
                }
                let full = self.p.classes[&c].name.clone();
                let find = format!("{all}.into_iter().find(|it| it.{named}() == {s})");
                let message = if is_name(&s) {
                    format!("format!(\"No enum constant {full}.{{{s}}}\")")
                } else {
                    format!("format!(\"No enum constant {full}.{{}}\", {s})")
                };
                let code = self.or_fail(find, "Argument", Some(message));
                if first.is_empty() {
                    return out!("{code}");
                }
                self.own_val(format!("{{\n{first}{code}\n}}"), BLOCK, ty)
            }
            "class_of" => {
                let code = self.error("a class used as a value");
                self.own_val(code, ATOM, ty)
            }
            "class.asked" => {
                let ExprKind::Str(what) = &args[1].kind else { unreachable!("the name of a method") };
                let code = self.error(format!("reflection (Class.{what})"));
                self.own_val(code, ATOM, ty)
            }
            "class.name" | "class.full_name" => {
                let ExprKind::Op(of, inner) = &args[0].kind else {
                    let code = self.error("the name of a class kept in a variable");
                    return self.own_val(code, ATOM, ty);
                };
                let _ = of;
                self.class_name(&inner[0], name == "class.full_name", ty)
            }
            // ---- optional values
            "opt.none" => out!("None"),
            "opt.some" | "opt.of_nullable" => {
                let v = self.val(&args[0], false);
                let elem = self.f.arg(ty, 0);
                if name == "opt.of_nullable" && v.null {
                    if v.mode == Mode::Own || self.is_copy(v.ty) {
                        return Val { ty, null: false, ..v };
                    }
                    let code = self.adapt_ref(&v, true);
                    return Val { code, prec: ATOM, mode: Mode::Ref, ty, null: false, boxed: false };
                }
                if v.mode != Mode::Own && !self.is_copy(v.ty) {
                    let code = self.adapt_ref(&v, false);
                    return Val { mode: Mode::Ref, ..out!("Some({code})") };
                }
                let dynamic = self.f.dynamic(elem);
                let code = self.to_own(v, Some(&args[0]), false, dynamic).0;
                out!("Some({code})")
            }
            "opt.is_some" | "opt.is_none" => {
                let v = self.val(&args[0], false);
                out!("{}.{}()", tight(&v.code, v.prec, ATOM), &name[4..])
            }
            // `opt.need` is the same for a language whose failure says nothing here.
            "opt.get" | "opt.need" => {
                let v = self.val(&args[0], write);
                let t = self.inner(v.ty);
                let (code, mode) = self.opt_ref(&v, t, write);
                let message = (name == "opt.get").then(|| "\"No value present\".to_string()".into());
                let code = self.or_fail(code, "Missing", message);
                Val { code, prec: ATOM, mode, ty: t, null: false, boxed: false }
            }
            "opt.or_else" => {
                let v = self.val(&args[0], false);
                self.or_else(v, &args[1], ty, false, false)
            }
            "opt.or" => {
                let v = self.own(&args[0], ty);
                let (_, other) = self.inline(&args[1], &[], false, Inline::Own);
                out!("{}.or_else(|| {})", tight(&v, 0, ATOM), other.code)
            }
            "opt.or_else_get" => {
                let v = self.val(&args[0], false);
                let t = self.inner(v.ty);
                let (_, made) = self.inline(&args[1], &[], false, Inline::Own);
                let dynamic = self.f.dynamic(ty);
                let code = match v.mode {
                    Mode::Own => tight(&v.code, v.prec, ATOM),
                    _ if self.is_copy(t) => tight(&v.code, v.prec, ATOM),
                    _ => {
                        let own = self.to_own(v, Some(&args[0]), false, dynamic);
                        tight(&own.0, own.1, ATOM)
                    }
                };
                self.own_val(format!("{code}.unwrap_or_else(|| {})", made.code), ATOM, t)
            }
            "opt.or_else_throw" => {
                let v = self.val(&args[0], write);
                let t = self.inner(v.ty);
                let (code, mode) = self.opt_ref(&v, t, write);
                let (_, made) = self.inline(&args[1], &[], false, Inline::Own);
                self.helpers.insert("Error");
                let class = match &args[1].ty {
                    Type::Fn(_, r) => match &**r {
                        Type::Class(c, _) => c.clone(),
                        _ => String::new(),
                    },
                    _ => String::new(),
                };
                let code = match self.fate(&class, false) {
                    Fate::Value => self.unfold(format!("{code}.ok_or_else(|| {})", made.code)).0,
                    Fate::End => {
                        self.panics = true;
                        let text = made.code.strip_suffix(".to_string()").filter(|t| {
                            t.starts_with('"') && !t[1..t.len() - 1].replace("\\\"", "").contains('"')
                        });
                        let format = made.code.strip_prefix("format!(").filter(|_| made.prec == ATOM);
                        match (text, format) {
                            (Some(text), _) => format!("{code}.expect({text})"),
                            (_, Some(rest)) => format!("{code}.unwrap_or_else(|| panic!({rest})"),
                            _ => format!("{code}.unwrap_or_else(|| panic!(\"{{}}\", {}))", made.code),
                        }
                    }
                    _ => format!("{code}.unwrap_or_else(|| panic_any({}))", made.code),
                };
                Val { code, prec: ATOM, mode, ty: t, null: false, boxed: false }
            }
            // Runs what it is given, and is true.
            "done" => {
                let code = self.effect(&args[0]);
                self.own_val(format!("{{ {}; true }}", code.trim_end_matches(';')), BLOCK, ty)
            }
            "null.map" => {
                let v = self.val(&args[0], false);
                if !v.null {
                    return self.applied(&args[1], &[v]);
                }
                let t = v.ty;
                let (code, mode) = self.opt_ref(&v, t, false);
                let there = self.f.arg(self.f.of(&args[1]), 0);
                let (p, made) = self.inline(&args[1], &[(there, mode)], false, Inline::Value);
                let how = if made.null { "and_then" } else { "map" };
                let f = match made.code.strip_suffix(&format!("({p})")) {
                    Some(f)
                        if f.contains("::") && f.chars().all(|c| c.is_alphanumeric() || "_:".contains(c)) =>
                    {
                        f.to_string()
                    }
                    _ if !super::mentions(&made.code, &p) => format!("|_| {}", made.code),
                    _ => format!("|{p}| {}", made.code),
                };
                Val { mode: made.mode, ty, null: true, ..out!("{code}.{how}({f})") }
            }
            "opt.map" | "opt.flat_map" | "opt.filter" => {
                let v = self.val(&args[0], false);
                let t = self.inner(v.ty);
                let (code, mode) = self.opt_ref(&v, t, false);
                let how = &name[4..];
                if how == "filter" {
                    let (p, test) = self.inline(&args[1], &[(t, mode)], true, Inline::Own);
                    // There is only one kind that it can be.
                    if test.code == "true" {
                        return Val { mode, ..out!("{code}") };
                    }
                    return Val { mode, ..out!("{code}.filter(|{p}| {})", test.code) };
                }
                let (p, made) = self.inline(&args[1], &[(t, mode)], false, Inline::Value);
                let how = if how == "flat_map" || made.null { "and_then" } else { "map" };
                Val { mode: made.mode, ty, ..out!("{code}.{how}(|{p}| {})", made.code) }
            }
            // ---- functions
            "call" => {
                let kind = self.f.root(self.f.of(&args[0]).node);
                let changed = |g: &Self, i: usize| {
                    g.d.mutable_given.contains(&(kind, i)) && !g.is_copy(g.f.of(&args[i + 1]))
                };
                let given = args[1..].iter().enumerate();
                let mut vals: Vec<Val> = given.map(|(i, a)| self.val(a, changed(self, i))).collect();
                if let ExprKind::Op(made, _) = &args[0].kind
                    && (made.starts_with("fn.") || made.starts_with("cmp."))
                {
                    return self.applied(&args[0], &vals);
                }
                if let Some(name) = self.closure_named(&args[0]) {
                    let ty = self.f.of(&args[0]);
                    return self.called(name, ty, &vals);
                }
                let mut v = self.val(&args[0], false);
                if self.world_of_functions(self.f.root(v.ty.node)) == Some(2) {
                    v = self.apart_from_world(v);
                    vals = vals.into_iter().map(|v| self.apart_from_world(v)).collect();
                }
                let v = self.solid(v, false);
                let callee = if matches!(args[0].kind, ExprKind::Local(_)) { v.code } else { callee(&v) };
                self.called(callee, v.ty, &vals)
            }
            _ if name.starts_with("cmp.") || name.starts_with("fn.") => self.function_op(e, name, args, ty),
            // ---- the world outside
            "time.nanos" | "time.millis" => {
                self.helpers.insert("clock");
                out!("{}()", if name == "time.nanos" { "nanos" } else { "millis" })
            }
            "time.yield" => out!("thread::yield_now()"),
            "time.spin" => out!("std::hint::spin_loop()"),
            "sys.cores" => {
                let cores = "thread::available_parallelism().map_or(1, |n| n.get()) as i32";
                self.own_val(cores.to_string(), AS, ty)
            }
            "time.sleep" => {
                let time = self.milliseconds(&args[0]);
                out!("thread::sleep({time})")
            }
            crate::guards::NEW => {
                let value = self.own(&args[0], self.f.arg(ty, 0));
                let several = self.d.has(&Repair::Several(self.f.root(ty.node)));
                out!(
                    "{}",
                    if several {
                        format!("Arc::new(Mutex::new({value}))")
                    } else {
                        format!("Mutex::new({value})")
                    }
                )
            }
            crate::guards::LOCK | crate::guards::OPEN | crate::guards::READ => {
                let at = self.container(&args[0], false);
                let t = self.f.of(&args[0]);
                let of = self.f.arg(t, 0);
                let place = tight(&at.code, at.prec, ATOM);
                let v = Val { null: self.f.null(of), ..self.own_val("", UNARY, of) };
                if name == crate::guards::OPEN && !self.d.has(&Repair::Several(self.f.root(t.node))) {
                    return Val { code: format!("{place}.into_inner().unwrap()"), prec: ATOM, ..v };
                }
                Val { code: format!("*{place}.lock().unwrap()"), mode: Mode::Place, ..v }
            }
            _ if name.starts_with("atomic.") => {
                if name == "atomic.of" {
                    let kind = self.ty_there(ty);
                    let number = self.prim(&args[0]).0;
                    return match kind.strip_prefix("Arc<").and_then(|k| k.strip_suffix('>')) {
                        Some(kind) => out!("Arc::new({kind}::new({number}))"),
                        None => out!("{kind}::new({number})"),
                    };
                }
                let code = self.atomic(name, args, false);
                let sum = matches!(name, "atomic.added" | "atomic.taken") && !code.starts_with('{');
                let prec = if sum { 75 } else { ATOM };
                self.own_val(code, prec, ty)
            }
            "task.spawn" => out!("{}", self.spawned(e, &args[0])),
            crate::forks::TWO => out!("{}", self.at_once(e, args)),
            crate::waits::WAITED => {
                let (guard, condvar) = (self.val(&args[0], false).code, self.val(&args[1], false).code);
                let guard = guard.trim_start_matches('*');
                match args.get(2) {
                    None => out!("{guard} = {condvar}.wait({guard}).unwrap()"),
                    Some(time) => {
                        let time = self.milliseconds(time);
                        out!("{guard} = {condvar}.wait_timeout({guard}, {time}).unwrap().0")
                    }
                }
            }
            "condvar.new" => out!("Condvar::new()"),
            "condvar.notify" => out!("{}.notify_one()", self.val(&args[0], false).code),
            "condvar.notify_all" => out!("{}.notify_all()", self.val(&args[0], false).code),
            _ if name.starts_with("monitor.") => {
                let code = self.error("waiting for an object like this");
                self.own_val(code, ATOM, ty)
            }
            "thread.name" => out!("thread::current().name().unwrap().to_string()"),
            "task.join" => {
                let t = self.f.of(&args[0]);
                out!("{}.join().unwrap()", self.own(&args[0], t))
            }
            "task.join_all" => {
                let t = self.f.of(&args[0]);
                let all = self.own(&args[0], t);
                out!("{all}.into_iter().map(|task| task.join().unwrap()).collect::<Vec<_>>()")
            }
            "sys.exit" => out!("{}({})", self.exit(), self.prim(&args[0]).0),
            "sys.env" => Val { null: true, ..out!("std::env::var({}).ok()", self.text_of(&args[0])) },
            "sys.property" => {
                self.helpers.insert("property");
                Val { null: true, ..out!("property({})", self.text_of(&args[0])) }
            }
            "sys.known" => {
                let asked = if let ExprKind::Str(s) = &args[0].kind { s.as_str() } else { "" };
                if let Some(place) = super::library::known_place(e) {
                    self.panics |= place.ends_with(".unwrap()");
                    return out!("{place}.display().to_string()");
                }
                match asked {
                    // The words that Java has for them.
                    "os.name" => {
                        let names = r#""linux" => "Linux", "macos" => "Mac OS X", "windows" => "Windows", name => name"#;
                        let code = format!("match std::env::consts::OS {{ {names} }}");
                        Val { mode: Mode::Ref, ..self.own_val(code, BLOCK, ty) }
                    }
                    _ => out!("{}", self.error(format!("the property {asked}"))),
                }
            }
            "sys.newline" => out!("\"\\n\""),
            crate::made::MADE => out!("()"),
            crate::spent::MOVED => {
                if self.pooled_node(ty) {
                    return self.val(&args[0], false);
                }
                let here = matches!(&args[0].kind, ExprKind::Field { obj, .. } if matches!(obj.kind, ExprKind::This));
                if here && self.this == This::Taken {
                    let v = self.val(&args[0], false);
                    let mark = self.mark(Repair::Keep(self.group.clone()));
                    return Val { code: format!("{mark}{}", v.code), mode: Mode::Own, ..v };
                }
                if matches!(self.f.shape(ty), Shape::Class(_)) {
                    return self.val(&args[0], false);
                }
                // The object may be lent here, and only once all is there is it known who can give it away.
                let copies = self.is_value(self.f.arg(ty, 0)) && *self.f.shape(ty) != Shape::Map
                    || *self.f.shape(ty) == Shape::Map
                        && self.is_value(self.f.arg(ty, 0))
                        && self.is_value(self.f.arg(ty, 1));
                let v = self.container(&args[0], !copies);
                let code = tight(&v.code, v.prec, ATOM);
                let code =
                    if copies { format!("{code}.clone()") } else { format!("std::mem::take(&mut {code})") };
                self.made(code, ty)
            }
            crate::made::PLACE => {
                let class = self.this_class.clone();
                let family = self.family(&class).name.clone();
                self.d.changed |= self.d.placed.insert(family.clone());
                if !self.pooled(&class) {
                    self.repair(Repair::Pool(family));
                }
                self.world(1);
                let name = self.type_name(&class);
                let (pool, id) = (self.pool(&name), self.id_name(&name));
                out!("{id}(world.{pool}.len())")
            }
            "rand.new" | "rand.seeded" => {
                self.helpers.insert("Random");
                if name == "rand.new" {
                    self.helpers.insert("clock");
                    return self.made("Random::new(nanos())".into(), ty);
                }
                let v = self.prim(&args[0]);
                self.made(format!("Random::new({})", v.0), ty)
            }
            _ if name.starts_with("rand.") => {
                if name == "rand.gaussian" {
                    self.helpers.insert("gaussian");
                }
                // What is less than a `usize` is one, too.
                let sized = if name == "rand.below" { self.plain_size(&args[1]) } else { None };
                let in_size = sized.is_some();
                let mut list: Vec<(String, u8)> = match sized {
                    Some(n) => vec![n],
                    None => args[1..].iter().map(|a| self.prim(a)).collect(),
                };
                let v = self.container(&args[0], true);
                let class = self.failure_class("Argument");
                let bounded = matches!(name, "rand.below" | "rand.between");
                let fate = if bounded { self.fate(&class, false) } else { Fate::End };
                let fate = if self.positive(&args[1..]) { Fate::End } else { fate };
                let mut before = String::new();
                if fate != Fate::End {
                    for (base, (code, prec)) in ["from", "to"].iter().skip(2 - list.len()).zip(&mut list) {
                        if !crate_simple(code) {
                            let rust = self.free_name(if name == "rand.below" { "bound" } else { base });
                            self.names_used.insert(rust.clone());
                            before.push_str(&format!("let {rust} = {code};\n"));
                            (*code, *prec) = (rust, ATOM);
                        }
                    }
                    let (test, message) = match &list[..] {
                        [n] => (super::numbers::compared(BinOp::Le, n, &("0".into(), ATOM)), "positive"),
                        [a, b, ..] => (super::numbers::compared(BinOp::Ge, a, b), "greater than origin"),
                        [] => unreachable!("it has a bound"),
                    };
                    let error = self.library_error(&class, Some(format!("\"bound must be {message}\"")));
                    let raised = self.raise(error, None, fate, false);
                    before.push_str(&format!("if {test} {{ {raised} }}\n"));
                    if top {
                        self.pre.push_str(&std::mem::take(&mut before));
                    }
                }
                let list: Vec<String> = list.into_iter().map(|(code, _)| code).collect();
                let method = if in_size { "index" } else { &name[5..] };
                if in_size {
                    self.helpers.insert("random_index");
                }
                let code = format!("{}.{method}({})", tight(&v.code, v.prec, ATOM), list.join(", "));
                let (code, prec) = match before.as_str() {
                    "" => (code, ATOM),
                    _ => (format!("{{\n{before}{code}\n}}"), BLOCK),
                };
                if in_size {
                    let code = format!("{} as {}", tight(&code, prec, AS), super::prim(&e.ty));
                    return self.own_val(code, AS, ty);
                }
                self.own_val(code, prec, ty)
            }
            "input.new" => {
                self.helpers.insert("Input");
                self.made("Input::new()".into(), ty)
            }
            "input.line" => {
                let v = self.container(&args[0], true);
                let code = format!("{}.line()", tight(&v.code, v.prec, ATOM));
                Val { null: true, ..self.own_val(code, ATOM, ty) }
            }
            _ if name.starts_with("input.") && !name.starts_with("input.read_") => {
                let v = self.container(&args[0], true);
                let code = format!("{}.{}()", tight(&v.code, v.prec, ATOM), &name[6..]);
                if name.starts_with("input.next") {
                    let kind = crate::failures::raised_by(name).unwrap_or("Missing");
                    let code = self.or_fail(code, kind, None);
                    return out!("{code}");
                }
                out!("{code}")
            }
            // ---- cursors
            "iter.has_next" | "iter.next" | "iter.remove" | "iter.set" | "iter.index" => {
                self.cursor_op(name, args, ty)
            }
            "iter" => {
                let code = self.error("an iterator that is not a local of the method that walks it");
                self.own_val(code, ATOM, ty)
            }
            crate::found::FIRST => {
                let code =
                    self.error("an object that is found before the new value of a part of it is worked out");
                self.own_val(code, ATOM, ty)
            }
            // ---- exceptions
            _ if name.starts_with("exc.") => self.exception_op(name, args, ty),
            _ if name.starts_with("json.") => self.json(e, name, args),
            _ if name.starts_with("path.") || name.starts_with("fs.") || name.starts_with("input.read_") => {
                self.path(e, name, args)
            }
            _ if ["regex.", "found.", "match."].iter().any(|of| name.starts_with(of)) => {
                self.regex(e, name, args)
            }
            _ if name.starts_with("big.") => self.big(e, name, args),
            _ if name.starts_with("uuid.") => self.uuid(e, name, args),
            _ if name.starts_with("digest.") => self.digest(e, name, args),
            "resource" => match &args[0].kind {
                ExprKind::Str(file) if self.p.resources.contains_key(file) => {
                    let code = included(file);
                    Val { mode: Mode::Ref, ..self.own_val(code, ATOM, ty) }
                }
                _ => {
                    self.asks = true;
                    let file = self.text_of(&args[0]);
                    let code = format!("resource({file})");
                    Val { mode: Mode::Ref, null: true, ..self.own_val(code, ATOM, ty) }
                }
            },
            "lines.of" => {
                let text = self.val(&args[0], false);
                let text = self.solid(text, false);
                let code = format!("{}.lines()", tight(&text.code, text.prec, ATOM));
                self.made(code, ty)
            }
            "lines.next" => {
                let v = self.container(&args[0], true);
                let code = format!("{}.next()", tight(&v.code, v.prec, ATOM));
                Val { mode: Mode::Ref, null: true, ..self.own_val(code, ATOM, ty) }
            }
            _ if name.starts_with("stream") || name.starts_with("array.stream") => {
                self.stream_op(e, name, args, ty)
            }
            _ => {
                let code = self.error(format!("the operation {name}"));
                self.own_val(code, ATOM, ty)
            }
        }
    }

    /// A map with these keys and values, one after the other.
    fn map_of(&mut self, args: &[Expr], ty: Ty) -> Val {
        self.need_key(ty);
        let (kt, vt) = (self.f.arg(ty, 0), self.f.arg(ty, 1));
        let items: Vec<&Expr> = match args.first().map(|a| &a.kind) {
            Some(ExprKind::Items(items)) => items.iter().collect(),
            _ => args.iter().collect(),
        };
        let pairs = self.pairs(&items, kt, vt);
        let code = self.filled(ty, &pairs);
        self.made(code, ty)
    }

    /// An `Option` as one of loans or copies, for `map` and the like.
    fn opt_ref(&mut self, v: &Val, t: Ty, write: bool) -> (String, Mode) {
        if v.mode == Mode::Own || self.is_copy(t) {
            return (tight(&v.code, v.prec, ATOM), Mode::Own);
        }
        if write {
            return (tight(&v.code, v.prec, ATOM), Mode::Mut);
        }
        let code = self.adapt_ref(v, v.null);
        (tight(&code, ATOM, ATOM), Mode::Ref)
    }

    fn index_is_length(&self, i: &Expr, of: &Expr) -> bool {
        matches!(&i.kind, ExprKind::Op(name, args) if name == "str.len" && same_place(&args[0], of))
    }

    /// The function that says what a constant is called.
    pub fn enum_named(&mut self, t: Ty) -> &'static str {
        let Shape::Class(c) = self.f.shape(t).clone() else { return "name" };
        let i = self.family_index(&c);
        self.derives.entry(i).or_default().insert("name");
        self.constant_named(i)
    }

    /// `name`, unless the constants hold something that has that name.
    pub fn constant_named(&self, i: usize) -> &'static str {
        let fields =
            |c: &String| self.p.classes[c].fields.iter().any(|f| !f.is_static && snake(&f.name) == "name");
        if self.plan.families[i].classes.iter().any(fields) { "constant_name" } else { "name" }
    }

    /// The texts of `of` with `sep` between them.
    pub fn join(&mut self, sep: &Expr, of: &Expr, ty: Ty) -> Val {
        let sep = self.text_of(sep);
        if let ExprKind::Items(items) = &of.kind {
            let mut items: Vec<String> = items.iter().map(|i| self.text_of(i)).collect();
            // All of them are texts of their own, or none is.
            let made =
                |i: &str| i.starts_with('&') && (i.ends_with(".to_string()") || i.contains("format!("));
            let whole = items.iter().all(|i| made(i));
            for i in items.iter_mut().filter(|i| made(i)) {
                *i = if whole { i[1..].to_string() } else { format!("{}.as_str()", &i[1..]) };
            }
            return self.own_val(format!("[{}].join({sep})", items.join(", ")), ATOM, ty);
        }
        let t = self.f.of(of);
        let elem = self.f.arg(t, 0);
        if let ExprKind::Op(name, args) = &of.kind
            && name == "list.copies"
            && sep == "\"\""
            && args[1].ty == Type::Str
            && !self.f.null(elem)
        {
            let n = self.index(&args[0]);
            let x = self.text_of(&args[1]);
            let x = match x.strip_prefix('&') {
                Some(x) => x.to_string(),
                None if x.starts_with(['"', '*', '-']) && !x.ends_with('"') => format!("({x})"),
                None => x,
            };
            return self.own_val(format!("{x}.repeat({n})"), ATOM, ty);
        }
        if matches!(self.f.shape(t), Shape::List | Shape::Array)
            && self.is_text(elem)
            && !self.f.null(elem)
            && !matches!(of.kind, ExprKind::Op(..))
        {
            let v = self.container(of, false);
            let how = if sep == "\"\"" { "concat()".to_string() } else { format!("join({sep})") };
            return self.own_val(format!("{}.{how}", tight(&v.code, v.prec, ATOM)), ATOM, ty);
        }
        let s = self.stream_of(of);
        let code = self.joined(s, &sep);
        self.own_val(code, ATOM, ty)
    }

    /// The hash code that the program's own language gives a value.
    fn hash(&mut self, name: &str, args: &[Expr], ty: Ty) -> Val {
        let one = |g: &mut Self, a: &Expr| -> String {
            let v = g.val(a, false);
            if !v.null && matches!(g.f.shape(v.ty), Shape::Prim(Type::I32)) {
                return v.code;
            }
            if let Some(class) = g.says_equals(v.ty).or_else(|| g.within_equals(v.ty)) {
                if !v.null {
                    return g.hash_within(&class, v.ty, &tight(&v.code, v.prec, ATOM));
                }
                let (it, code) = (g.for_equals(&v), g.hash_within(&class, v.ty, "it"));
                return format!("{it}.map_or(0, |it| {code})");
            }
            g.need_code(v.ty);
            let code = if g.is_copy(v.ty) { v.code.clone() } else { g.adapt_ref(&v, v.null) };
            let code = code.trim_start_matches('&').to_string();
            format!("{}.hash_code()", tight(&code, if g.is_copy(v.ty) { v.prec } else { ATOM }, ATOM))
        };
        if name == "hash" {
            let code = one(self, &args[0]);
            return self.own_val(code, ATOM, ty);
        }
        let items: Vec<&Expr> = match &args[0].kind {
            ExprKind::Items(items) => items.iter().collect(),
            _ => args.iter().collect(),
        };
        // As far as the values are written out, so is the hash.
        let mut known = 1_i32;
        let mut code = None;
        for i in items {
            // A number that is made an object for this has the same hash.
            let i = match &i.kind {
                ExprKind::Cast(number) if number.ty == Type::I32 => number,
                _ => i,
            };
            code = match (code, &i.kind) {
                (None, ExprKind::Int(n)) if i.ty == Type::I32 => {
                    known = known.wrapping_mul(31).wrapping_add(*n as i32);
                    None
                }
                (None, _) => Some((format!("{} + {}", known.wrapping_mul(31), one(self, i)), 75)),
                (Some((code, _)), _) => {
                    Some((format!("({code}).wrapping_mul(31).wrapping_add({})", one(self, i)), ATOM))
                }
            };
        }
        let (code, prec) = code.unwrap_or((known.to_string(), if known < 0 { UNARY } else { ATOM }));
        self.own_val(code, prec, ty)
    }

    fn function_op(&mut self, e: &Expr, name: &str, args: &[Expr], ty: Ty) -> Val {
        let given = std::mem::take(&mut self.given_away);
        let types = self.f.node(ty).args.clone();
        let (_, params) = types.split_last().expect("a function has a result");
        let names: Vec<String> =
            ["a", "b", "c", "d"][..params.len().min(4)].iter().map(|n| self.free_name(n)).collect();
        let vals: Vec<Val> = names
            .iter()
            .zip(params)
            .map(|(n, t)| Val {
                code: n.clone(),
                prec: ATOM,
                mode: if self.is_copy(*t) { Mode::Place } else { Mode::Ref },
                ty: *t,
                null: self.f.null(*t),
                boxed: false,
            })
            .collect();
        let mut shown: Vec<String> = if given || self.f.is_pointer(ty) {
            names.clone()
        } else {
            names.iter().zip(params).map(|(n, t)| format!("{n}: {}", self.param_ty(*t, false))).collect()
        };
        let saved = (self.locals.clone(), self.narrow.clone());
        let mut reads = BTreeMap::new();
        for a in args {
            walk_expr(
                a,
                &mut |x| {
                    if let ExprKind::Local(n) = &x.kind {
                        reads.entry(n.clone()).or_insert(x);
                    }
                },
                &mut |_| {},
            );
        }
        let (lets, moved) = self.kept(reads);
        // What it needs of the world is for whoever calls it to give.
        let outer = self.function.replace(self.f.root(ty.node));
        let body = match self.composed(e, name, args, &vals) {
            Some((body, _)) => body,
            None => self.error(format!("the operation {name}")),
        };
        self.function = outer;
        (self.locals, self.narrow) = saved;
        if let Some(level) = self.d.fn_world.get(&self.f.root(ty.node)) {
            let word = if mentions(&body, "world") { "" } else { "_" };
            shown.push(format!("{word}world: &{}World", if *level == 2 { "mut " } else { "" }));
        }
        let closure = format!("{}|{}| {body}", if moved { "move " } else { "" }, shown.join(", "));
        if self.f.is_pointer(ty) {
            return self.own_val(closure, BLOCK, ty);
        }
        let closure = format!("Rc::new({closure})");
        if lets.is_empty() {
            self.own_val(closure, ATOM, ty)
        } else {
            self.own_val(format!("{{\n{lets}{closure}\n}}"), BLOCK, ty)
        }
    }

    /// What a function that is put together from others gives for `vals`: an expression of its own.
    fn composed(&mut self, e: &Expr, name: &str, args: &[Expr], vals: &[Val]) -> Option<(String, u8)> {
        let ty = self.f.of(e);
        let ret = *self.f.node(ty).args.last()?;
        let (null, dynamic) = (self.f.null(ret), self.f.dynamic(ret));
        if name.starts_with("cmp.") {
            let v = self.order(e, vals[0].clone(), vals[1].clone());
            return Some((format!("{} as i32", tight(&v.0, v.1, AS)), AS));
        }
        Some(match name {
            "fn.identity" => self.to_own(vals[0].clone(), None, null, dynamic),
            "fn.and_then" | "fn.compose" => {
                let (first, second) = if name == "fn.compose" { (1, 0) } else { (0, 1) };
                let middle = self.applied(&args[first], vals);
                let last = self.applied(&args[second], &[middle]);
                self.to_own(last, None, null, dynamic)
            }
            "fn.max_by" | "fn.min_by" => {
                let v = self.order(&args[0], vals[0].clone(), vals[1].clone());
                let test = if name == "fn.max_by" { "is_ge" } else { "is_le" };
                let (a, b) = (vals[0].code.clone(), vals[1].code.clone());
                (format!("if {}.{test}() {{ {a} }} else {{ {b} }}", tight(&v.0, v.1, ATOM)), BLOCK)
            }
            "fn.both" => {
                let a = self.applied(&args[0], vals).code;
                let b = self.applied(&args[1], vals).code;
                (format!("{{ {a}; {b}; }}"), BLOCK)
            }
            "fn.not" => {
                let a = self.applied(&args[0], vals);
                (format!("!{}", tight(&a.code, a.prec, UNARY)), UNARY)
            }
            "fn.and" | "fn.or" => {
                let a = self.applied(&args[0], vals);
                let b = self.applied(&args[1], vals);
                let (level, sign) = if name == "fn.and" { (45, "&&") } else { (40, "||") };
                (
                    format!("{} {sign} {}", tight(&a.code, a.prec, level), tight(&b.code, b.prec, level + 1)),
                    level,
                )
            }
            _ => return None,
        })
    }
}

/// How the body of an inlined function gives its value.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Inline {
    /// Its own, or a loan from what it was given.
    Value,
    Own,
    Effect,
    /// An iterator.
    Stream,
}

impl Val {
    fn with(mut self, f: impl FnOnce(&mut Val)) -> Val {
        f(&mut self);
        self
    }
}

/// Whether a piece of code is a name or a literal, which costs nothing to repeat.
pub fn crate_simple(code: &str) -> bool {
    let bare = code.trim_start_matches(['*', '&']);
    bare.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '.')
        || bare.starts_with('"') && bare.matches('"').count() == 2 && bare.ends_with('"')
}

/// What gives the parts of a text one after the other, for the code of a list of them.
pub fn parts_of_text<'c>(e: &Expr, code: &'c str) -> Option<&'c str> {
    let ExprKind::Op(name, _) = &e.kind else { return None };
    let list = matches!(name.as_str(), "str.split" | "str.split_limit" | "str.words" | "str.split_all");
    let parts = code.strip_suffix(".collect::<Vec<_>>()").filter(|_| list)?;
    Some(parts.strip_suffix(".map(String::from)").unwrap_or(parts))
}

pub fn is_name(code: &str) -> bool {
    !code.is_empty()
        && code.chars().all(|c| c.is_alphanumeric() || c == '_')
        && !code.starts_with(|c: char| c.is_ascii_digit())
        && code != "self"
}

pub fn root(code: &str) -> &str {
    let code = code.trim_start_matches(['&', '*', '(']);
    let end = code.find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(code.len());
    &code[..end]
}

/// The place after `n` elements from `from` on, without the parts of the sum that cancel out:
/// `a.length` for `at + 1` and `a.length - at - 1`.
fn after(from: &Expr, n: &Expr) -> Expr {
    fn terms(e: &Expr, less: bool, plus: &mut Vec<Expr>, minus: &mut Vec<Expr>, by: &mut i64) {
        match &e.kind {
            ExprKind::Int(n) => *by += if less { -n } else { *n },
            ExprKind::Binary { op: op @ (BinOp::Add | BinOp::Sub), l, r } if e.ty == Type::I32 => {
                terms(l, less, plus, minus, by);
                terms(r, less != (*op == BinOp::Sub), plus, minus, by);
            }
            _ => {
                let (into, other) = if less { (minus, plus) } else { (plus, minus) };
                match other.iter().position(|x| x == e || same_place(x, e)) {
                    Some(i) => {
                        other.remove(i);
                    }
                    None => into.push(e.clone()),
                }
            }
        }
    }
    let (mut plus, mut minus, mut by) = (Vec::new(), Vec::new(), 0);
    terms(from, false, &mut plus, &mut minus, &mut by);
    terms(n, false, &mut plus, &mut minus, &mut by);
    let made = |kind: ExprKind| Expr { id: 0, ty: Type::I32, line: n.line, kind };
    let two = |op: BinOp, l: Expr, r: Expr| {
        let (l, r) = (Box::new(l), Box::new(r));
        Expr { ty: Type::I32, ..made(ExprKind::Binary { op, l, r }) }
    };
    let number = |n: i64| made(ExprKind::Int(n));
    let mut terms = plus.into_iter();
    let Some(first) = terms.next() else { return number(by) };
    let mut all = terms.fold(first, |a, b| two(BinOp::Add, a, b));
    if by > 0 {
        all = two(BinOp::Add, all, number(by));
    }
    all = minus.into_iter().fold(all, |a, b| two(BinOp::Sub, a, b));
    if by < 0 {
        all = two(BinOp::Sub, all, number(-by));
    }
    all
}

/// `a + b`, where `a` can be nothing.
fn plus(a: &str, b: &str) -> String {
    if a == "0" { b.to_string() } else { format!("{a} + {b}") }
}

/// The size that a number was made from: `list.len() as i32`.
fn as_size(code: &str) -> Option<String> {
    let size = code.strip_suffix(" as i32").or_else(|| code.strip_suffix(" as i64"))?;
    let size = size.strip_prefix('(').and_then(|s| s.strip_suffix(')')).unwrap_or(size);
    let plain = !size.contains([' ', '-', '+', '*']);
    (plain && (size.ends_with(".len()") || size.ends_with(".count()"))).then(|| size.to_string())
}

/// The code, where the name is now a loan of the value that it was.
pub fn reached(code: &str, name: &str) -> String {
    let through = replace_word(code, name, &format!("*{name}"));
    // In the text of a format a loan does as well.
    through
        .replace(&format!("*{name}."), &format!("(*{name})."))
        .replace(&format!("{{*{name}"), &format!("{{{name}"))
}

pub fn replace_word(code: &str, word: &str, with: &str) -> String {
    let is_part = |c: char| c.is_alphanumeric() || c == '_';
    let mut out = String::new();
    let mut last = 0;
    for (i, _) in code.match_indices(word) {
        let before = code[..i].chars().next_back();
        let after = code[i + word.len()..].chars().next();
        if before.is_some_and(|c| is_part(c) || c == '.') || after.is_some_and(is_part) {
            continue;
        }
        out.push_str(&code[last..i]);
        out.push_str(with);
        last = i + word.len();
    }
    out.push_str(&code[last..]);
    out
}

fn count(e: &Expr, name: &str) -> usize {
    let mut n = 0;
    walk_expr(e, &mut |x| n += usize::from(matches!(&x.kind, ExprKind::Local(m) if m == name)), &mut |_| {});
    n
}

/// Whether a function adds its two arguments.
pub fn adds(f: &Expr) -> bool {
    joins(f, BinOp::Add)
}

/// Whether a function gives its two arguments with this sign between them.
pub fn joins(f: &Expr, sign: BinOp) -> bool {
    let ExprKind::Lambda { params, body, .. } = &f.kind else { return false };
    let [Stmt { kind: StmtKind::Return(Some(e)), .. }] = &body[..] else { return false };
    let mut e = e;
    while let ExprKind::Cast(inner) = &e.kind {
        e = inner;
    }
    let bare = |e: &Expr| -> Option<String> {
        let mut e = e;
        while let ExprKind::Cast(inner) = &e.kind {
            e = inner;
        }
        if let ExprKind::Op(name, args) = &e.kind
            && name == "same_value"
        {
            e = &args[0];
        }
        match &e.kind {
            ExprKind::Local(n) => Some(n.clone()),
            _ => None,
        }
    };
    let (l, r) = match &e.kind {
        ExprKind::Binary { op, l, r } if *op == sign => (&**l, &**r),
        ExprKind::Op(name, args) if name == "num.add" && sign == BinOp::Add => (&args[0], &args[1]),
        _ => return false,
    };
    let (Some(l), Some(r)) = (bare(l), bare(r)) else { return false };
    l != r && params.iter().any(|p| p.name == l) && params.iter().any(|p| p.name == r)
}

/// The value without what only puts a number into an object or takes it out.
pub fn unwrapped(e: &Expr) -> &Expr {
    fn plain(t: &Type) -> &Type {
        if let Type::Boxed(t) = t { t } else { t }
    }
    match &e.kind {
        ExprKind::Cast(inner) if plain(&e.ty) == plain(&inner.ty) => unwrapped(inner),
        _ => e,
    }
}

/// Whether two expressions are written the same and give the same each time.
pub fn same_value(a: &Expr, b: &Expr) -> bool {
    fn text(e: &Expr) -> Option<String> {
        Some(match &e.kind {
            ExprKind::Int(n) => n.to_string(),
            ExprKind::Str(s) => format!("{s:?}"),
            ExprKind::Char(c) => format!("'{c}"),
            ExprKind::Enum { class, name } => format!("{class}::{name}"),
            ExprKind::Cast(inner) => format!("({:?}){}", e.ty, text(inner)?),
            ExprKind::Binary { op, l, r } => format!("({}{op:?}{})", text(l)?, text(r)?),
            ExprKind::Index { array, index } => format!("{}[{}]", text(array)?, text(index)?),
            ExprKind::Op(name, args)
                if crate::infer::pure(e)
                    || matches!(name.as_str(), "list.get" | "str.char_at" | "compare" | "same_value")
                    || name.starts_with("key.new") =>
            {
                let args: Option<Vec<String>> = args.iter().map(text).collect();
                format!("{name}({})", args?.join(","))
            }
            ExprKind::Local(_) | ExprKind::This | ExprKind::Field { .. } | ExprKind::Static { .. }
                if crate::infer::pure(e) =>
            {
                path_key(e)
            }
            _ => return None,
        })
    }
    text(a).is_some_and(|a| Some(a) == text(b))
}

/// Whether the code makes a container with nothing in it, which is also its default.
pub fn is_empty_new(code: &str) -> bool {
    matches!(
        code,
        "Vec::new()"
            | "HashMap::new()"
            | "HashSet::new()"
            | "VecDeque::new()"
            | "String::new()"
            | "BTreeMap::new()"
            | "BTreeSet::new()"
            | "IndexMap::new()"
            | "EqualMap::new()"
            | "EqualSet::new()"
            | "IndexSet::new()"
    )
}

/// Whether both are the same place, elements of arrays included.
fn same_spot(a: &Expr, b: &Expr) -> bool {
    match (&a.kind, &b.kind) {
        (ExprKind::Int(a), ExprKind::Int(b)) => a == b,
        (ExprKind::Index { array: a, index: i }, ExprKind::Index { array: b, index: j }) => {
            same_spot(a, b) && same_spot(i, j)
        }
        _ => same_place(a, b),
    }
}

/// Whether an expression names a place, so that it can be written twice.
pub fn place(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Local(_) | ExprKind::This | ExprKind::Static { .. } => true,
        ExprKind::Field { obj, .. } => place(obj),
        ExprKind::Index { array, index } => {
            place(array) && matches!(index.kind, ExprKind::Local(_) | ExprKind::Int(_))
        }
        _ => false,
    }
}

/// What is put in a box, without the box.
fn unboxed(e: &Expr) -> &Expr {
    match (&e.kind, &e.ty) {
        (ExprKind::Cast(inner), Type::Boxed(t)) if inner.ty == **t => inner,
        _ => e,
    }
}

/// The function that is true where `f` is false: each value that it returns, turned round.
fn opposite(f: &Expr) -> Option<Expr> {
    fn turned(body: &mut [Stmt]) {
        for s in body {
            if let StmtKind::Return(Some(e)) = &mut s.kind {
                let kind = match &e.kind {
                    ExprKind::Bool(b) => ExprKind::Bool(!b),
                    _ => ExprKind::Unary { op: UnOp::Not, e: Box::new(e.clone()) },
                };
                *e = Expr { id: e.id, ty: Type::Bool, line: e.line, kind };
                continue;
            }
            match &mut s.kind {
                StmtKind::If { t, e, .. } => {
                    turned(t);
                    turned(e);
                }
                StmtKind::Loop { body, .. }
                | StmtKind::Each { body, .. }
                | StmtKind::Block(body)
                | StmtKind::Labeled { body, .. } => turned(body),
                StmtKind::Try { body, catches, last, .. } => {
                    turned(body);
                    catches.iter_mut().for_each(|c| turned(&mut c.body));
                    turned(last);
                }
                // The arms of a switch are left the same way, and what a function in it returns is its own.
                StmtKind::Expr(Expr { kind: ExprKind::Match { arms, .. }, .. }) => {
                    arms.iter_mut().for_each(|a| turned(&mut a.body));
                }
                _ => {}
            }
        }
    }
    let ExprKind::Lambda { params, body, .. } = &f.kind else { return None };
    let mut body = body.clone();
    turned(&mut body);
    let kind = ExprKind::Lambda { params: params.clone(), body, method: None };
    Some(Expr { kind, ..f.clone() })
}

/// The value after what has to come before it.
pub fn in_block(lets: &str, v: Val) -> Val {
    if lets.is_empty() {
        return v;
    }
    Val { code: format!("{{\n{lets}{}\n}}", v.code), prec: BLOCK, ..v }
}

fn by_their_equals(class: &str) -> String {
    format!("looking for objects of {class}, which several places share, by their equals")
}

/// Whether the body is a call of a method of the program that gives nothing, and the code is no more.
fn is_call(body: &[Stmt], code: &str) -> bool {
    let [Stmt { kind: StmtKind::Expr(Expr { kind: ExprKind::Call { .. }, ty: Type::Void, .. }), .. }] = body
    else {
        return false;
    };
    matches!(syn::parse_str::<syn::Expr>(code), Ok(syn::Expr::Call(_) | syn::Expr::MethodCall(_)))
}

/// Whether the expression is one that is only there for what it does: `println!(..)`, `n += 1` or
/// `all.push(n)`.
fn gives_nothing(code: &str) -> bool {
    const DO: [&str; 8] =
        ["push", "push_str", "push_back", "push_front", "clear", "reverse", "truncate", "extend"];
    use syn::BinOp;
    match syn::parse_str::<syn::Expr>(code) {
        Ok(syn::Expr::Macro(m)) => m.mac.path.is_ident("println"),
        Ok(syn::Expr::Assign(_)) => true,
        Ok(syn::Expr::Binary(b)) => matches!(
            b.op,
            BinOp::AddAssign(_)
                | BinOp::SubAssign(_)
                | BinOp::MulAssign(_)
                | BinOp::DivAssign(_)
                | BinOp::BitAndAssign(_)
                | BinOp::BitOrAssign(_)
        ),
        Ok(syn::Expr::MethodCall(m)) => DO.iter().any(|name| m.method == name),
        _ => false,
    }
}

/// A statement that begins with a block ends with it, so what goes on after one has brackets.
fn begun(code: String) -> String {
    match super::bindings::closed(&code, 0) {
        end if code.starts_with('{') && end < code.len() => format!("({}){}", &code[..end], &code[end..]),
        _ => code,
    }
}

/// The classes of what an operation looks for in a container, or of the keys and elements of the one
/// that it makes. None where it could be something else.
fn looked_for(e: &Expr, name: &str, args: &[Expr]) -> Vec<String> {
    fn classes(t: &Type, out: &mut Vec<String>) {
        if let Type::Class(c, _) = t {
            out.push(c.clone());
        }
        t.parts().iter().for_each(|t| classes(t, out));
    }
    let within = |t: &Type, out: &mut Vec<String>| match t {
        t if t.vague() => {}
        Type::Map(k, _) => classes(k, out),
        Type::Set(of) | Type::List(of) | Type::Deque(of) | Type::Array(of) => classes(of, out),
        _ => {}
    };
    let mut out = Vec::new();
    match name.split_once('.') {
        _ if name == "equals" => args.iter().for_each(|a| classes(&a.ty, &mut out)),
        Some(("map" | "set" | "list" | "deque" | "array", what)) => {
            let made = matches!(what, "of" | "empty") || what.starts_with("new") || args.is_empty();
            within(if made { &e.ty } else { &args[0].ty }, &mut out);
        }
        None => args.first().into_iter().for_each(|a| within(&a.ty, &mut out)),
        Some(_) => {}
    }
    out
}

/// Whether nothing is lost where the value is not worked out, or later than something else.
fn calm(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Items(items) => items.iter().all(calm),
        ExprKind::Op(op, items) if matches!(op.as_str(), "list.of" | "set.of" | "array.to_list") => {
            items.iter().all(calm)
        }
        _ => crate::infer::pure(e),
    }
}
