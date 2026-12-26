//! Texts: literals, and values written into them with `format!` and its kin.

use super::expr::*;
use super::ops::Items;
use super::ops::is_name;
use super::*;

/// A part of a text that is put together.
#[derive(Clone, Debug)]
pub enum Piece {
    Text(String),
    /// A value, and how it is laid out: `>8`, `?`, `x`.
    Code(String, String),
    /// A width that another part names, and its value.
    Named(String, String),
}

/// A letter of a format, or a number that the program puts into it.
enum Letter<'e> {
    Char(char),
    Number(&'e Expr),
}

/// What a text is split or searched by.
pub enum Separator {
    Text(String),
    /// Characters that pass a test, a run of them at a time if `many`.
    Class {
        test: String,
        many: bool,
    },
    /// A text with any space around it.
    Around(String),
}

const SPACE: &str = "char::is_whitespace";

impl Separator {
    /// What `split` and its kin look for.
    pub fn pattern(&self) -> String {
        match self {
            Separator::Text(t) | Separator::Around(t) if t.chars().count() == 1 => {
                format!("'{}'", escape_char(t.chars().next().expect("one")))
            }
            Separator::Text(t) | Separator::Around(t) => literal(t),
            Separator::Class { test, .. } => {
                // A few characters are a list, not a test.
                let list = test.strip_prefix("|c: char| matches!(c, ").and_then(|t| t.strip_suffix(')'));
                let one = test.strip_prefix("|c: char| c == ").filter(|c| !c.contains(" || "));
                match (list, one) {
                    (Some(l), _) if !l.contains("..=") && !l.contains(") ||") => {
                        format!("[{}]", l.replace(" | ", ", "))
                    }
                    (_, Some(c)) => c.to_string(),
                    _ => test.clone(),
                }
            }
        }
    }

    /// Whether it is any number of spaces.
    pub fn is_spaces(&self) -> bool {
        matches!(self, Separator::Class { test, many: true } if test == SPACE)
    }
}

pub fn escape_char(c: char) -> String {
    match c {
        '\'' => "\\'".into(),
        '\\' => "\\\\".into(),
        '\n' => "\\n".into(),
        '\t' => "\\t".into(),
        '\r' => "\\r".into(),
        '\0' => "\\0".into(),
        c if c.is_control() || unseen(c) || ('\u{fff0}'..='\u{ffff}').contains(&c) => {
            format!("\\u{{{:x}}}", c as u32)
        }
        c => c.to_string(),
    }
}

/// Whether the character looks like a blank, or like nothing at all, and is no blank.
fn unseen(c: char) -> bool {
    c != ' ' && c.is_whitespace()
        || matches!(c, '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2064}' | '\u{feff}')
}

pub fn escape(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\'' => out.push('\''),
            c => out.push_str(&escape_char(c)),
        }
    }
    out
}

pub fn literal(s: &str) -> String {
    format!("\"{}\"", escape(s))
}

/// Reads the few forms of regular expression that programs split texts by.
pub fn separator(pattern: &str) -> Option<Separator> {
    let chars: Vec<char> = pattern.chars().collect();
    let mut i = 0;
    let mut plain = String::new();
    let quoted = |c: char| !c.is_alphanumeric();
    // `\s*,\s*`
    if let Some(inner) = pattern.strip_prefix("\\s*").and_then(|p| p.strip_suffix("\\s*"))
        && let Some(Separator::Text(t)) = separator(inner)
    {
        return Some(Separator::Around(t));
    }
    while i < chars.len() {
        match chars[i] {
            '\\' if i + 1 < chars.len() && quoted(chars[i + 1]) => {
                plain.push(chars[i + 1]);
                i += 2;
            }
            '\\' if i + 1 < chars.len() && matches!(chars[i + 1], 'n' | 't' | 'r') => {
                plain.push(match chars[i + 1] {
                    'n' => '\n',
                    't' => '\t',
                    _ => '\r',
                });
                i += 2;
            }
            '\\' | '[' | '(' | ')' | '{' | '}' | '.' | '*' | '+' | '?' | '|' | '^' | '$' => break,
            c => {
                plain.push(c);
                i += 1;
            }
        }
    }
    if i == chars.len() {
        return Some(Separator::Text(plain));
    }
    // One class of characters, once or more.
    let (body, many) = match pattern.strip_suffix('+') {
        Some(p) if !p.ends_with('\\') => (p, true),
        _ => (pattern, false),
    };
    let single = |c: &str| -> Option<(String, bool)> {
        Some(match c {
            "\\s" => ("c.is_whitespace()".into(), false),
            "\\S" => ("!c.is_whitespace()".into(), false),
            "\\d" => ("c.is_ascii_digit()".into(), false),
            "\\D" => ("!c.is_ascii_digit()".into(), false),
            "\\w" => ("(c.is_ascii_alphanumeric() || c == '_')".into(), false),
            "\\W" => ("!(c.is_ascii_alphanumeric() || c == '_')".into(), false),
            _ => return None,
        })
    };
    if many && let Some(Separator::Text(t)) = separator(body).filter(|_| !body.is_empty()) {
        let mut letters = t.chars();
        let (Some(c), None) = (letters.next(), letters.next()) else { return None };
        return Some(Separator::Class { test: format!("|c: char| c == '{}'", escape_char(c)), many });
    }
    if body == "\\s" {
        return Some(Separator::Class { test: SPACE.into(), many });
    }
    if let Some((test, _)) = single(body) {
        let test = test.trim_start_matches('(').to_string();
        let test = if test.ends_with("'_')") && !test.starts_with('!') {
            test.trim_end_matches(')').to_string()
        } else {
            test
        };
        return Some(Separator::Class { test: format!("|c: char| {test}"), many });
    }
    let inner = body.strip_prefix('[')?.strip_suffix(']')?;
    let (inner, not) = match inner.strip_prefix('^') {
        Some(p) => (p, true),
        None => (inner, false),
    };
    let chars: Vec<char> = inner.chars().collect();
    let mut ranges: Vec<String> = Vec::new();
    let mut tests: Vec<String> = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let mut c = chars[i];
        if matches!(c, '[' | ']' | '&') {
            return None;
        }
        if c == '\\' {
            let next = *chars.get(i + 1)?;
            i += 2;
            if let Some((test, _)) = single(&format!("\\{next}")) {
                match next {
                    'd' => ranges.push("'0'..='9'".into()),
                    'w' => ranges.extend(["'0'..='9'", "'A'..='Z'", "'a'..='z'", "'_'"].map(String::from)),
                    _ => tests.push(test),
                }
                continue;
            }
            if !quoted(next) {
                return None;
            }
            c = next;
        } else {
            i += 1;
        }
        if chars.get(i) == Some(&'-') && i + 1 < chars.len() {
            ranges.push(format!("'{}'..='{}'", escape_char(c), escape_char(chars[i + 1])));
            i += 2;
        } else {
            ranges.push(format!("'{}'", escape_char(c)));
        }
    }
    // The ranges that have a name.
    const NAMED: [(&[&str], &str); 5] = [
        (&["'a'..='z'", "'A'..='Z'", "'0'..='9'"], "c.is_ascii_alphanumeric()"),
        (&["'a'..='z'", "'A'..='Z'"], "c.is_ascii_alphabetic()"),
        (&["'a'..='z'"], "c.is_ascii_lowercase()"),
        (&["'A'..='Z'"], "c.is_ascii_uppercase()"),
        (&["'0'..='9'"], "c.is_ascii_digit()"),
    ];
    for (parts, name) in NAMED {
        if parts.iter().all(|p| ranges.iter().any(|r| r == p)) {
            ranges.retain(|r| !parts.contains(&r.as_str()));
            tests.push(name.to_string());
        }
    }
    match &ranges[..] {
        [] => {}
        [one] if !one.contains("..=") => tests.push(format!("c == {one}")),
        _ => tests.push(format!("matches!(c, {})", ranges.join(" | "))),
    }
    let test = match (&tests[..], not) {
        ([one], true) if one.starts_with("c == ") => one.replacen("==", "!=", 1),
        ([one], true) => format!("!{one}").trim_start_matches("!!").to_string(),
        (all, true) => format!("!({})", all.join(" || ")),
        (all, false) => all.join(" || "),
    };
    Some(Separator::Class { test: format!("|c: char| {test}"), many })
}

/// What sorts the entries of a map and the elements of a set for a moment.
const SORTED: [&str; 2] = [".collect::<BTreeMap<_, _>>()", ".collect::<BTreeSet<_>>()"];

impl Gen<'_> {
    /// The entries of the map, or the elements of the set, that `e` copies, sorted as loans.
    fn sorted_loan(&mut self, e: &Expr) -> Val {
        let ExprKind::Op(name, args) = &e.kind else { unreachable!("asked with a copy") };
        self.need_key(self.f.of(e));
        let v = self.container(&args[0], false);
        let sorted = SORTED[usize::from(name.starts_with("set"))];
        let code = format!("{}.iter(){sorted}", tight(&v.code, v.prec, ATOM));
        Val { code, prec: ATOM, mode: Mode::Ref, ..v }
    }

    /// The same for a map that a loop goes over, if loans are enough for that.
    pub fn sorted_loans(&mut self, e: &Expr) -> Option<Val> {
        let ExprKind::Op(name, args) = &e.kind else { return None };
        let from = self.f.of(&args[0]);
        (name == "map.copy_tree"
            && self.lent_copies.contains(&e.id)
            && *self.f.shape(from) == Shape::Map
            && self.map_kind(from) != MapKind::Tree)
            .then(|| self.sorted_loan(e))
    }

    /// The parts of `e` as text.
    fn pieces(&mut self, e: &Expr, out: &mut Vec<Piece>) {
        match &e.kind {
            ExprKind::Op(name, args) if name == "literal" => {
                let v = self.val(&args[0], false);
                out.extend(self.written(v, true));
            }
            ExprKind::Op(name, args) if name == "text.laid_out" => self.laid_out(args, out),
            ExprKind::Str(s) => out.push(Piece::Text(s.clone())),
            ExprKind::Char(c) => match char::from_u32(*c) {
                Some(c) => out.push(Piece::Text(c.to_string())),
                None => {
                    self.error("half of a character outside the first 65,536");
                }
            },
            ExprKind::Int(n) if !e.ty.is_float() => out.push(Piece::Text(n.to_string())),
            ExprKind::Bool(b) => out.push(Piece::Text(b.to_string())),
            ExprKind::Null => out.push(Piece::Text(self.nothing().into())),
            ExprKind::Concat(parts) => self.pieces_in_order(&parts.iter().collect::<Vec<_>>(), out),
            // A name in the text itself is read after all the other parts.
            ExprKind::Local(n) if self.given_later.contains(n) => {
                let ty = self.f.of(e);
                let v = self.val(e, false);
                // An object that changes is not copied: what it says now is what counts.
                if matches!(self.f.shape(ty), Shape::Class(_)) && !self.is_value(ty) {
                    let piece = match self.piece(v) {
                        Piece::Code(code, spec) if spec.is_empty() && !code.ends_with(".to_string()") => {
                            let code = code.strip_prefix('&').map_or(code.clone(), |c| format!("({c})"));
                            Piece::Code(format!("{code}.to_string()"), spec)
                        }
                        piece => piece,
                    };
                    out.push(piece);
                    return;
                }
                let code = if self.is_copy(ty) {
                    format!("{{ {} }}", v.code)
                } else {
                    format!("{}.clone()", tight(&v.code, v.prec, ATOM))
                };
                let piece = self.piece(Val { code, prec: ATOM, mode: Mode::Own, ..v });
                out.push(piece);
            }
            ExprKind::Local(n) if self.locals.get(n).is_some_and(|l| l.entry.is_some()) => {
                let Some((k, v)) = self.locals[n].entry.clone() else { unreachable!("checked") };
                let (k, v) = (self.local_val(&k), self.local_val(&v));
                out.extend(self.text_parts(k));
                out.push(Piece::Text("=".into()));
                out.extend(self.text_parts(v));
            }
            // `text(map, true)`: from the last to the first.
            ExprKind::Op(name, args) if name == "text" && args.len() == 2 => {
                let v = self.val(&args[0], false);
                let v = self.solid(v, false);
                self.from_end = true;
                out.extend(self.parts_of(&v));
            }
            ExprKind::Op(name, args)
                if name == "text" && !matches!(self.f.shape(self.f.of(&args[0])), Shape::Array) =>
            {
                self.pieces(&args[0], out)
            }
            ExprKind::Op(name, args) if name == "array.text" => self.pieces(&args[0], out),
            ExprKind::Op(name, _)
                if name == "sb.text"
                    && matches!(&shown(e).kind, ExprKind::Local(n) if self.given_later.contains(n)) =>
            {
                self.pieces(shown(e), out)
            }
            // The text of a copy is that of the original, but for its order.
            ExprKind::Op(name, args)
                if (name.starts_with("map.copy_") || name.starts_with("set.copy_"))
                    && self.f.shape(self.f.of(&args[0])) == self.f.shape(self.f.of(e)) =>
            {
                let (from, to) = (self.f.of(&args[0]), self.f.of(e));
                if self.map_kind(to) != MapKind::Tree || self.map_kind(from) == MapKind::Tree {
                    return self.pieces(&args[0], out);
                }
                let v = self.sorted_loan(e);
                out.extend(self.parts_of(&v));
            }
            ExprKind::Op(name, args) if matches!(name.as_str(), "int.hex" | "int.binary" | "int.octal") => {
                let spec = if name == "int.hex" { "x" } else { &name[4..5] };
                out.push(Piece::Code(self.prim(&args[0]).0, spec.into()));
            }
            ExprKind::Op(name, args) if name == "str.format" => match self.format_pieces(args) {
                Some(more) => out.extend(more),
                None => {
                    self.error("a format that is not a literal");
                }
            },
            _ => {
                // `a.length()` prints the same without the way through `i32`.
                if let Some(code) = self.size_part(e) {
                    out.push(Piece::Code(code, String::new()));
                    return;
                }
                let v = self.asked(e);
                let (named, null) = (is_name(&v.code), v.null);
                let place = v.mode == Mode::Place && !named && self.is_value(v.ty);
                let text = matches!(self.f.shape(v.ty), Shape::Str | Shape::Builder);
                let lent = v.mode == Mode::Ref && !named && !null && text;
                if let (Type::Opt(_), Shape::Opt) = (&e.ty, self.f.shape(v.ty)) {
                    let code = self.optional_text(&e.ty, v);
                    out.push(Piece::Code(code, String::new()));
                    return;
                }
                // The parts of a container's text are parts of this one.
                if self.is_container(v.ty) && !v.null {
                    out.extend(self.text_parts(v));
                    return;
                }
                let mut piece = self.piece(v);
                // The parts are all borrowed at once, also while a later one changes the object.
                if let Piece::Code(code, _) = &mut piece
                    && (place || lent)
                    && !code.contains("to_string()")
                {
                    let copy = Repair::Clone(e.id);
                    if self.d.has(&copy) {
                        *code = if null {
                            format!("{code}.to_string()")
                        } else if self.is_copy(self.f.of(e)) {
                            format!("{{ {code} }}")
                        } else if lent {
                            format!("{code}.to_string()")
                        } else {
                            format!("{code}.clone()")
                        };
                    } else {
                        code.insert_str(0, &self.mark(copy));
                    }
                }
                out.push(piece);
            }
        }
    }

    /// A position as part of a text.
    fn size_part(&mut self, e: &Expr) -> Option<String> {
        let (code, _) = self.plain_size(e)?;
        if !matches!(e.kind, ExprKind::Field { .. } | ExprKind::Static { .. } | ExprKind::Index { .. }) {
            return Some(code);
        }
        let copy = Repair::Clone(e.id);
        Some(if self.d.has(&copy) { format!("{{ {code} }}") } else { self.mark(copy) + &code })
    }

    fn no_text(&mut self, class: &str) -> String {
        self.error(match self.p.classes.get(class) {
            Some(c) if c.absent => format!("the text of an object of {}", c.short),
            _ => format!("the text of {class}, which says where in memory an object is"),
        })
    }

    /// `Optional[5]` or `Optional.empty`, with the language's name for the type.
    fn optional_text(&mut self, ty: &Type, v: Val) -> String {
        let name = self.p.names.get(&format!("{ty:?}")).or(self.p.names.get("Opt")).cloned();
        let Some(name) = name else { return self.error("the text of an optional value") };
        let name = name.rsplit('.').next().unwrap_or("").to_string();
        let v = self.solid(v, false);
        let t = self.f.arg(v.ty, 0);
        let code = self.adapt_ref(&v, false);
        let mode = if self.is_copy(t) || v.mode == Mode::Own { Mode::Own } else { Mode::Ref };
        let it = Val { code: "it".into(), prec: ATOM, mode, ty: t, null: false, boxed: false };
        let pieces = [Piece::Text(format!("{name}[")), self.piece(it), Piece::Text("]".into())];
        let there = self.code_of("format!", "", &pieces);
        format!("{}.map_or_else(|| \"{name}.empty\".to_string(), |it| {there})", tight(&code, ATOM, ATOM))
    }

    /// A value as part of a text.
    pub fn piece(&mut self, v: Val) -> Piece {
        let v = self.builder_there(v);
        if self.literal() {
            let mut parts = self.written(v, false);
            return match parts.len() {
                1 => parts.remove(0),
                _ => Piece::Code(self.code_of("format!", "", &parts), String::new()),
            };
        }
        let plain = |code: String| Piece::Code(code, String::new());
        let shape = self.f.shape(v.ty).clone();
        if shape == Shape::Unknown {
            return Piece::Text("null".into());
        }
        if v.null {
            let there = Val {
                code: "it".into(),
                prec: ATOM,
                mode: if self.is_copy(v.ty) { Mode::Own } else { Mode::Ref },
                null: false,
                boxed: false,
                ty: v.ty,
            };
            let lent = if self.is_copy(v.ty) || v.mode == Mode::Ref {
                v.code.clone()
            } else {
                self.adapt_ref(&v, true)
            };
            let base = tight(&lent, if lent == v.code { v.prec } else { ATOM }, ATOM);
            let pieces = self.text_parts(there);
            if self.is_text(v.ty) && matches!(&pieces[..], [Piece::Code(c, _)] if c == "it") {
                let base = match lent.strip_suffix(".as_ref()") {
                    Some(place) => format!("{place}.as_deref()"),
                    None => base,
                };
                if let Some(found) = base.strip_suffix(".map(|part| part.as_str())") {
                    return plain(format!("{found}.map_or(\"null\", |part| part.as_str())"));
                }
                let whole =
                    self.is_copy(v.ty) || [".as_deref()", ".message()"].iter().any(|w| base.ends_with(w));
                return plain(if whole {
                    format!("{base}.unwrap_or(\"null\")")
                } else {
                    format!("{base}.map_or(\"null\", |it| it)")
                });
            }
            if let [Piece::Code(name, _)] = &pieces[..]
                && matches!(name.as_str(), "it.name()" | "it.constant_name()")
            {
                return plain(format!("{base}.map_or(\"null\", |it| {name})"));
            }
            let code = self.code_of("format!", "", &pieces);
            // A number is shown where it is.
            let base =
                base.strip_suffix(".copied()").filter(|_| matches!(shape, Shape::Prim(_))).unwrap_or(&base);
            return plain(format!("{base}.map_or_else(|| \"null\".to_string(), |it| {code})"));
        }
        match &shape {
            Shape::Prim(Type::F64 | Type::F32) => Piece::Code(v.code, "?".into()),
            Shape::Prim(_) | Shape::Str | Shape::Builder => plain(v.code),
            Shape::Lib(name) if name == "Path" => {
                // The name of a file is not made a path to be shown.
                match v.code.strip_prefix("Path::new(").and_then(|c| c.strip_suffix(")")) {
                    Some(name) if name.ends_with(".file_name().unwrap()") => {
                        plain(format!("{name}.display()"))
                    }
                    _ => plain(format!("{}.display()", tight(&v.code, v.prec, ATOM))),
                }
            }
            Shape::Lib(name) if crate::kinds::is_atomic(name) => {
                plain(format!("{}.load(Ordering::SeqCst)", tight(&v.code, v.prec, ATOM)))
            }
            Shape::Lib(_) => plain(v.code),
            Shape::Class(c) => {
                let c = c.clone();
                if self.is_exception(&c) {
                    self.helpers.insert("Error");
                    self.show_errors();
                    return plain(v.code);
                }
                self.class_piece(v, &c)
            }
            Shape::List
            | Shape::Array
            | Shape::Deque
            | Shape::Set
            | Shape::Map
            | Shape::Opt
            | Shape::Entry => {
                let v = self.out_of_pool(v);
                if shape == Shape::Opt {
                    return plain(self.error("the text of an optional value in another one"));
                }
                if self.debugs(v.ty) {
                    return Piece::Code(v.code, "?".into());
                }
                let parts = self.parts_of(&v);
                plain(self.code_of("format!", "", &parts))
            }
            // Java shows where it is, which says nothing.
            Shape::Fn => Piece::Text("function".into()),
            s => plain(self.error(format!("the text of a {s:?}"))),
        }
    }

    /// The text of an object that is there.
    pub fn class_piece(&mut self, v: Val, c: &str) -> Piece {
        let plain = |code: String| Piece::Code(code, String::new());
        let base = tight(&v.code, v.prec, ATOM);
        match self.own_text(c) {
            Some(level) if level > 0 || self.pooled(c) => {
                let call = self.text_call(c, "toString/0", level);
                let owner = self.family(c).members.clone().into_iter();
                let owner = owner.filter_map(|m| self.p.implementation(&m, "toString/0")).next();
                let key = (owner.expect("the owner of its text"), "toString/0".to_string());
                // The text can be missing itself.
                let call = match (self.f.null(self.f.returns[&key]), self.lends(&key)) {
                    (false, _) => call,
                    (true, true) => format!("{call}.unwrap_or(\"null\")"),
                    (true, false) => format!("{call}.as_deref().unwrap_or(\"null\")"),
                };
                if self.by_loan(c, &self.group_of(&key), None) {
                    self.world(1);
                    let (name, prec) = (self.type_name(c), v.prec);
                    let pool = self.pool(&name);
                    // One that is made for its text is in the pool before the pool is lent.
                    let object = self.made_slot(&pool, &v.code, prec);
                    if level == 0 {
                        let i = self.family_index(c);
                        self.want(Wanted::Display(i));
                        return plain(object);
                    }
                    return plain(format!("{object}.{call}"));
                }
                plain(format!("{base}.{call}"))
            }
            Some(_) => {
                let i = self.family_index(c);
                self.want(Wanted::Display(i));
                let texts = self.p.targets(c, "toString/0");
                let prints = |o: &String| self.plan.touches.prints(&(o.clone(), "toString/0".to_string()));
                // What it prints comes before the text that it is a part of.
                if texts.iter().any(|(_, o)| prints(o)) {
                    return plain(format!("{base}.to_string()"));
                }
                plain(v.code)
            }
            None if self.family(c).form == Form::Constants => {
                let named = self.enum_named(v.ty);
                plain(format!("{base}.{named}()"))
            }
            None => plain(self.no_text(c)),
        }
    }

    /// Whether the text of the objects takes nothing but them, and is made each time.
    pub fn displays(&mut self, class: &str, group: &MethodKey, owners: &[String]) -> bool {
        self.own_text(class) == Some(0)
            && !self.pooled(class)
            && !self.is_exception(class)
            && !self.d.mutable_self.contains(group)
            && owners.iter().all(|o| {
                let key = (o.clone(), "toString/0".to_string());
                !self.lends(&key) && !self.failures.fails.contains(&key) && !self.f.null(self.f.returns[&key])
            })
    }

    /// Whether the classes of the family have a text of their own, and what of the world it needs.
    fn own_text(&mut self, class: &str) -> Option<u8> {
        let members = self.family(class).members.clone();
        let owner = members.iter().find_map(|m| self.p.implementation(m, "toString/0"))?;
        Some(self.world_of(&(owner, "toString/0".into())))
    }

    /// The call that gives the text of an object of the family, as a `String`.
    pub fn text_call(&mut self, class: &str, method: &str, level: u8) -> String {
        let mut owners: Vec<String> = self.p.targets(class, method).into_iter().map(|(_, o)| o).collect();
        owners.sort();
        owners.dedup();
        let name = if owners.len() == 1 {
            let key = (owners[0].clone(), method.to_string());
            self.want(Wanted::Method(key.clone()));
            self.method_name(&key)
        } else {
            let family = self.family(class).name.clone();
            self.want(Wanted::Dispatch(family, method.into()));
            self.dispatch_name(class, method)
        };
        if level > 0 {
            self.world(level);
            return format!("{name}(world)");
        }
        format!("{name}()")
    }

    /// Whether Rust's own `{:?}` writes a list as the program would: `[1, 2, 3]`.
    fn debugs(&self, t: Ty) -> bool {
        let n = self.f.node(t);
        match &n.shape {
            Shape::List | Shape::Array | Shape::Deque if !n.made.contains(&Made::Heap) => {
                let a = n.args[0];
                !self.f.null(a)
                    && !self.pooled_node(a)
                    && (matches!(
                        self.f.shape(a),
                        Shape::Prim(
                            Type::I8
                                | Type::U8
                                | Type::I16
                                | Type::I32
                                | Type::I64
                                | Type::Size
                                | Type::Bool
                                | Type::F32
                                | Type::F64
                        )
                    ) || self.debugs(a))
            }
            _ => false,
        }
    }

    /// The text of a value; that of a container is several parts.
    pub fn text_parts(&mut self, v: Val) -> Vec<Piece> {
        if self.literal() {
            return self.written(v, false);
        }
        let parts = self.is_container(v.ty) || *self.f.shape(v.ty) == Shape::Entry;
        if !parts || v.null || self.debugs(v.ty) {
            return vec![self.piece(v)];
        }
        let v = self.out_of_pool(v);
        self.parts_of(&v)
    }

    /// The container itself, where only its place in a pool is known.
    fn out_of_pool(&mut self, v: Val) -> Val {
        if !self.pooled_node(v.ty) {
            return v;
        }
        let v = self.which_builder(v);
        let inner = self.container_ty(v.ty);
        let pool = self.pool(&inner);
        self.world(1);
        Val { code: self.made_slot(&pool, &v.code, v.prec), prec: ATOM, mode: Mode::Place, ..v }
    }

    /// The text of a container: `[a, b]`, `{k=v}`, `k=v`.
    fn parts_of(&mut self, v: &Val) -> Vec<Piece> {
        let turned = if std::mem::take(&mut self.from_end) { ".rev()" } else { "" };
        // What was only just collected is written as it comes, sorted if that is what it is for.
        let mut new = v.code.strip_suffix(".collect()").filter(|_| v.mode == Mode::Own).map(str::to_string);
        let sets = matches!(self.f.shape(v.ty), Shape::Map | Shape::Set);
        if let Some(code) = &mut new
            && sets
            && self.map_kind(v.ty) == MapKind::Tree
            && !code.contains(".range")
            && !code.contains("::ALL")
        {
            code.push_str(SORTED[usize::from(*self.f.shape(v.ty) == Shape::Set)]);
            code.push_str(".into_iter()");
        }
        let base = tight(&v.code, v.prec, ATOM);
        let items = match &new {
            Some(items) => items.clone(),
            None if SORTED.iter().any(|s| v.code.ends_with(s)) => format!("{base}.into_iter()"),
            None if self.is_queue(v.ty) => self.queue_iter(v.ty, &base),
            None => format!("{base}.iter()"),
        } + turned;
        let text = |t: &str| Piece::Text(t.into());
        let whole = |code: String| Piece::Code(code, String::new());
        let part = |g: &mut Self, name: &str, t: Ty| {
            let copy = g.is_copy(t) && new.is_none();
            let v = Val {
                code: if copy { format!("*{name}") } else { name.into() },
                prec: if copy { UNARY } else { ATOM },
                mode: if copy {
                    Mode::Own
                } else if new.is_some() || g.f.null(t) {
                    Mode::Place
                } else {
                    Mode::Ref
                },
                null: g.f.null(t),
                boxed: false,
                ty: t,
            };
            g.text_parts(v)
        };
        match self.f.shape(v.ty) {
            Shape::Entry => {
                let (k, v) = (self.entry_part(v, 0), self.entry_part(v, 1));
                let (mut k, v) = (self.text_parts(k), self.text_parts(v));
                k.push(text("="));
                k.extend(v);
                k
            }
            Shape::Map => {
                let (kt, vt) = (self.f.arg(v.ty, 0), self.f.arg(v.ty, 1));
                let (k, v) = (part(self, "k", kt), part(self, "v", vt));
                let one: Vec<Piece> = k.into_iter().chain([text("=")]).chain(v).collect();
                let one = self.code_of("format!", "", &one);
                let all = format!("{items}.map(|(k, v)| {one}).collect::<Vec<_>>().join(\", \")");
                vec![text("{"), whole(all), text("}")]
            }
            shape => {
                let slice = matches!(shape, Shape::List | Shape::Array);
                let t = self.f.arg(v.ty, 0);
                let all = if slice && new.is_none() && self.is_text(t) && !self.f.null(t) {
                    format!("{base}.join(\", \")")
                } else {
                    let copy = self.is_copy(t);
                    let mode = if copy || new.is_some() { Mode::Own } else { Mode::Ref };
                    let items = Items {
                        code: if copy && new.is_none() { super::queues::copied(&items) } else { items },
                        elem: t,
                        mode,
                        temp: false,
                        pair: false,
                        strs: false,
                        parts: Vec::new(),
                    };
                    self.joined(items, "\", \"")
                };
                vec![text("["), whole(all), text("]")]
            }
        }
    }

    /// The locals whose object, container or text working out `e` changes.
    fn changed_in(&self, e: &Expr) -> HashSet<String> {
        let mut out = HashSet::new();
        walk_expr(
            e,
            &mut |e| {
                if let ExprKind::Call { class, method, args, .. } = &e.kind {
                    let group = self.group_of(&(class.clone(), method.clone()));
                    let changed = |i: usize| self.d.mutable_params.contains(&(group.clone(), i.to_string()));
                    out.extend(args.iter().enumerate().filter_map(|(i, a)| match &a.kind {
                        ExprKind::Local(n) if changed(i) => Some(n.clone()),
                        _ => None,
                    }));
                }
                let changed = match &e.kind {
                    ExprKind::Op(name, args) if crate::touches::changes(name) => {
                        crate::touches::changed(name, args)
                    }
                    ExprKind::Call { class, method, recv: Some(recv), .. }
                        if self.d.mutable_self.contains(&self.group_of(&(class.clone(), method.clone()))) =>
                    {
                        Some(&**recv)
                    }
                    _ => None,
                };
                if let Some(ExprKind::Local(n)) = changed.map(|e| &e.kind) {
                    out.insert(n.clone());
                }
            },
            &mut |_| {},
        );
        out
    }

    fn pieces_in_order(&mut self, parts: &[&Expr], out: &mut Vec<Piece>) {
        let outer = self.given_later.clone();
        for (i, p) in parts.iter().enumerate() {
            self.given_later = outer.clone();
            for later in &parts[i + 1..] {
                self.given_later.extend(crate::touches::assigned(later));
                self.given_later.extend(self.changed_in(later));
            }
            let from = out.len();
            self.pieces(p, out);
            // An object that a later part changes: a name in the text itself is read last.
            if let [Piece::Code(code, spec)] = &mut out[from..]
                && is_name(code)
                && self.changed_by(p, &parts[i + 1..])
            {
                now(code, spec);
            } else if let [Piece::Code(code, spec)] = &mut out[from..]
                && (lends_part(p) || self.is_changing_field(p))
                && !code.ends_with("to_string())")
                && parts[i + 1..].iter().any(|q| self.changes_text(p, q))
            {
                now(code, spec);
            } else if let [Piece::Code(code, spec)] = &mut out[from..]
                && mentions(code, "world")
                && parts[i + 1..].iter().any(|q| self.gives_world(q))
                && syn::parse_str(code).is_ok_and(|e| lends_world(&e))
            {
                now(code, spec);
            }
        }
        self.given_later = outer;
    }

    /// Whether the later part changes what this one shows, which is read, not only where it is.
    fn changes_text(&self, part: &Expr, later: &Expr) -> bool {
        let text = || Expr { kind: ExprKind::Op("text".into(), vec![part.clone()]), ty: Type::Str, ..*part };
        let ordered = |e: &Expr| self.plan.touches.ordered(self.p, e, later);
        !crate::infer::pure(later) && (ordered(part) || ordered(&text()))
    }

    /// Whether the text is that of a field with more than a value: a builder, or a list.
    fn is_changing_field(&self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Op(name, args) if matches!(name.as_str(), "text" | "sb.text") => {
                self.is_changing_field(&args[0])
            }
            ExprKind::Field { .. } => !self.is_value(self.f.of(e)),
            _ => false,
        }
    }

    /// The value whose text is wanted: one that is asked for it itself has to be there.
    fn asked(&mut self, e: &Expr) -> Val {
        let v = self.val_there(e, false);
        if self.p.needed.contains(&e.id) { self.solid(v, false) } else { v }
    }

    /// Whether one of the parts `later` changes what the text of the local `e` shows.
    fn changed_by(&self, e: &Expr, later: &[&Expr]) -> bool {
        let e = shown(e);
        let ExprKind::Local(n) = &e.kind else { return false };
        let ty = self.f.of(e);
        if self.is_value(ty) || self.given_later.contains(n) {
            return false;
        }
        // What only this name leads to changes by it alone.
        let own = !matches!(self.f.shape(ty), Shape::Class(_)) && !self.pooled_node(ty);
        if own && !self.has_objects(ty, 0) && !later.iter().any(|q| uses(q, n)) {
            return false;
        }
        let text = Expr { kind: ExprKind::Op("text".into(), vec![e.clone()]), ty: Type::Str, ..e.clone() };
        later.iter().any(|q| !crate::infer::pure(q) && self.plan.touches.ordered(self.p, &text, q))
    }

    /// `format!("..", ..)` and its kin over the texts of `parts`.
    pub fn format_macro(&mut self, name: &str, parts: &[&Expr], prefix: &str) -> String {
        let mut pieces = Vec::new();
        self.pieces_in_order(parts, &mut pieces);
        self.code_of(name, prefix, &pieces)
    }

    pub fn pieces_of(&mut self, parts: &[&Expr]) -> Vec<Piece> {
        let mut pieces = Vec::new();
        self.pieces_in_order(parts, &mut pieces);
        pieces
    }

    pub fn code_of(&mut self, name: &str, prefix: &str, pieces: &[Piece]) -> String {
        let mut text = String::new();
        let mut args = Vec::new();
        let mut named: Vec<String> = Vec::new();
        for p in pieces {
            match p {
                Piece::Named(name, code) => {
                    let arg = format!("{name} = {code}");
                    if !named.contains(&arg) {
                        named.push(arg);
                    }
                }
                Piece::Text(t) => text.push_str(&escape(&t.replace('{', "{{").replace('}', "}}"))),
                Piece::Code(code, _) if code == "true" || code == "false" => text.push_str(code),
                Piece::Code(code, spec) => {
                    let spec = if spec.is_empty() { String::new() } else { format!(":{spec}") };
                    // What is lent is written as what it lends, and what may be lent as it is.
                    let code = code.strip_suffix(".into_owned()").unwrap_or(code);
                    let (mark, bare) = super::chains::marked(code);
                    // A static that is worked out late cannot be written as it is.
                    let small = |c: &str| c.contains(|c: char| c.is_lowercase());
                    let name = code.strip_prefix('*').filter(|c| small(c)).unwrap_or(code);
                    if self.late.contains(bare) {
                        // The lock would show itself.
                        text.push_str(&format!("{{{spec}}}"));
                        args.push(format!("{mark}*{bare}"));
                    } else if is_name(name) && !matches!(name, "true" | "false") || code == "self" {
                        text.push_str(&format!("{{{name}{spec}}}"));
                    } else {
                        text.push_str(&format!("{{{spec}}}"));
                        let whole = code.starts_with('(')
                            && super::closing(code) == Some(code.len() - 1)
                            && matches!(syn::parse_str(code), Ok(syn::Expr::Paren(_)));
                        args.push(if whole { &code[1..code.len() - 1] } else { code }.to_string());
                    }
                }
            }
        }
        if name == "format!"
            && let [Piece::Code(code, spec)] = pieces
            && spec.is_empty()
            && let bare = code.trim_start_matches(['*', '&'])
            && (is_name(bare) || bare.ends_with(')') && !bare.contains(' ') || is_place(bare))
        {
            return format!("{bare}.to_string()");
        }
        if name == "format!"
            && let [Piece::Code(code, spec)] = pieces
            && spec.is_empty()
            && (code.starts_with("format!(") || code.contains(".map_or_else(|| \"null\".to_string(), "))
        {
            return code.clone();
        }
        if name == "format!" && args.is_empty() && pieces.iter().all(|p| matches!(p, Piece::Text(_))) {
            let whole: String =
                pieces.iter().map(|p| if let Piece::Text(t) = p { t.as_str() } else { "" }).collect();
            return format!("{}.to_string()", literal(&whole));
        }

        args.extend(named);
        let mut name = name.to_string();
        if matches!(name.as_str(), "print!" | "eprint!")
            && let Some(line) = text.strip_suffix("\\n")
        {
            name = name.replace("print!", "println!");
            text = line.to_string();
        }
        if name.ends_with("println!") && text.is_empty() {
            return format!("{name}()");
        }
        let more: String = args.iter().map(|a| format!(", {a}")).collect();
        format!("{name}({prefix}\"{text}\"{more})")
    }

    /// The same for a format of the program's, if it is written out where it is used.
    pub fn format_call(&mut self, name: &str, args: &[Expr], prefix: &str) -> Option<String> {
        let pieces = self.format_pieces(args)?;
        Some(self.code_of(name, prefix, &pieces))
    }

    fn format_pieces(&mut self, args: &[Expr]) -> Option<Vec<Piece>> {
        let (first, rest) = args.split_first()?;
        // The letters of the format, and between them the numbers that the program computes.
        let mut letters: Vec<Letter> = Vec::new();
        let parts =
            if let ExprKind::Concat(parts) = &first.kind { &parts[..] } else { std::slice::from_ref(first) };
        for p in parts {
            match &p.kind {
                ExprKind::Str(s) => letters.extend(s.chars().map(Letter::Char)),
                ExprKind::Char(c) => letters.push(Letter::Char(char::from_u32(*c)?)),
                ExprKind::Int(n) => letters.extend(n.to_string().chars().map(Letter::Char)),
                _ if p.ty.is_number() && p.ty != Type::Char => letters.push(Letter::Number(p)),
                _ => return None,
            }
        }
        let list: Vec<&Expr> = match rest {
            [Expr { kind: ExprKind::Items(items), .. }] => items.iter().collect(),
            _ => rest.iter().collect(),
        };
        let mut out = Vec::new();
        let mut text = String::new();
        let (mut next, mut before) = (0, 0);
        let mut chars = letters.into_iter().peekable();
        fn next_char<'e>(
            chars: &mut std::iter::Peekable<impl Iterator<Item = Letter<'e>>>,
            test: impl Fn(char) -> bool,
        ) -> Option<char> {
            match chars.next_if(|l| matches!(l, Letter::Char(c) if test(*c)))? {
                Letter::Char(c) => Some(c),
                Letter::Number(_) => None,
            }
        }
        while let Some(letter) = chars.next() {
            let c = match letter {
                Letter::Char(c) => c,
                Letter::Number(_) => return None,
            };
            if c != '%' {
                text.push(c);
                continue;
            }
            // `%<s`: the value before once more.
            let mut numbered = next_char(&mut chars, |c| c == '<').map(|_| before);
            let mut flags = String::new();
            while let Some(c) = next_char(&mut chars, |c| "-+ 0,#(".contains(c)) {
                flags.push(c);
            }
            let mut digits = String::new();
            while let Some(c) = next_char(&mut chars, |c| c.is_ascii_digit()) {
                digits.push(c);
            }
            if next_char(&mut chars, |c| c == '$').is_some() {
                // `%2$s`: the second value, whatever came before.
                numbered = Some(std::mem::take(&mut digits).parse::<usize>().ok()?.checked_sub(1)?);
                while let Some(c) = next_char(&mut chars, |c| "-+ 0,#(".contains(c)) {
                    flags.push(c);
                }
                while let Some(c) = next_char(&mut chars, |c| c.is_ascii_digit()) {
                    digits.push(c);
                }
            }
            if digits.is_empty()
                && let Some(Letter::Number(n)) = chars.next_if(|l| matches!(l, Letter::Number(_)))
            {
                let (code, _) = self.index_code(n);
                let name = match code.strip_suffix(" as usize") {
                    Some(name) if is_name(name) => name.to_string(),
                    _ => "width".to_string(),
                };
                digits = format!("{name}$");
                out.push(Piece::Named(name, code));
            }
            let mut places = None;
            if next_char(&mut chars, |c| c == '.').is_some() {
                let mut n = String::new();
                while let Some(c) = next_char(&mut chars, |c| c.is_ascii_digit()) {
                    n.push(c);
                }
                places = n.parse::<usize>().ok();
            }
            let kind = next_char(&mut chars, |_| true)?;
            match kind {
                '%' => {
                    text.push('%');
                    continue;
                }
                'n' => {
                    text.push('\n');
                    continue;
                }
                _ => {}
            }
            before = numbered.unwrap_or(next);
            let arg = *list.get(before)?;
            next += usize::from(numbered.is_none());
            let given: HashSet<String> =
                list[next..].iter().flat_map(|q| crate::touches::assigned(q)).collect();
            // A name in the text itself is read after all the other parts.
            let named = match &arg.kind {
                ExprKind::Op(name, args) if name == "same_value" => &args[0].kind,
                ExprKind::Cast(inner) => &inner.kind,
                kind => kind,
            };
            let kept = |code: String| match named {
                ExprKind::Local(n) if given.contains(n) => format!("{{ {code} }}"),
                _ => code,
            };
            if !text.is_empty() {
                out.push(Piece::Text(std::mem::take(&mut text)));
            }
            let left = flags.contains('-');
            let zero = flags.contains('0');
            let plus = if flags.contains('+') { "+" } else { "" };
            if flags.contains([' ', '#', '(']) {
                self.error(format!("the flags {flags} in a format"));
            }
            let width = digits.clone();
            let number_spec = if width.is_empty() {
                plus.to_string()
            } else if left {
                format!("<{plus}{width}")
            } else {
                format!("{plus}{}{width}", if zero { "0" } else { "" })
            };
            let text_spec = if width.is_empty() {
                String::new()
            } else if left {
                format!("<{width}")
            } else {
                format!(">{width}")
            };
            let null = {
                let t = self.f.of(arg);
                self.f.null(t)
            };
            match kind {
                'd' if !null => {
                    let written = match &arg.kind {
                        ExprKind::Int(n) => Some(n),
                        ExprKind::Cast(inner) => match &inner.kind {
                            ExprKind::Int(n) => Some(n),
                            _ => None,
                        },
                        _ => None,
                    };
                    let code = match &arg.kind {
                        _ if let Some(n) = written => n.to_string(),
                        _ => match self.size_part(arg) {
                            Some(code) => kept(code),
                            None => kept(self.prim(arg).0),
                        },
                    };
                    if flags.contains(',') {
                        self.helpers.insert("grouped");
                        out.push(Piece::Code(
                            format!("grouped({}.to_string())", tight(&code, 0, ATOM)),
                            number_spec,
                        ));
                    } else if number_spec.is_empty() && written.is_some() {
                        out.push(Piece::Text(code));
                    } else {
                        out.push(Piece::Code(code, number_spec));
                    }
                }
                'f' | 'e' if !null => {
                    let code = kept(self.prim(arg).0);
                    let code = if matches!(arg.ty, Type::F32)
                        || matches!(&arg.ty, Type::Boxed(t) if **t == Type::F32)
                    {
                        format!("{code} as f64")
                    } else {
                        code
                    };
                    let places = places.unwrap_or(6);
                    if flags.contains(',') {
                        self.helpers.insert("grouped");
                        let number = self.code_of("format!", "", &[Piece::Code(code, format!(".{places}"))]);
                        out.push(Piece::Code(format!("grouped({number})"), number_spec));
                    } else {
                        let end = if kind == 'e' { "e" } else { "" };
                        out.push(Piece::Code(code, format!("{number_spec}.{places}{end}")));
                    }
                }
                'x' | 'X' | 'o' if !null => {
                    let code = kept(self.prim(arg).0);
                    let spec = format!("{number_spec}{kind}");
                    out.push(Piece::Code(code, spec));
                }
                'c' if !null => {
                    let code = kept(self.prim(arg).0);
                    let code = if matches!(arg.ty, Type::I32) {
                        self.char_from(Some(arg), (code, 0)).0
                    } else {
                        code
                    };
                    out.push(Piece::Code(code, text_spec));
                }
                's' | 'S' | 'b' | 'd' | 'f' | 'c' => {
                    let mut inner = Vec::new();
                    let outer = self.given_later.clone();
                    self.given_later.extend(given.iter().cloned());
                    self.pieces(arg, &mut inner);
                    self.given_later = outer;
                    if text_spec.is_empty() && kind != 'S' && places.is_none() {
                        out.extend(inner);
                        continue;
                    }
                    // A width is for the whole value.
                    let class = {
                        let t = self.f.of(arg);
                        matches!(self.f.shape(t), Shape::Class(_))
                    };
                    let mut spec = text_spec;
                    if let Some(n) = places {
                        spec.push_str(&format!(".{n}"));
                    }
                    let code = match &inner[..] {
                        [Piece::Code(code, s)] if s.is_empty() && (!class || code.ends_with("name()")) => {
                            code.clone()
                        }
                        [Piece::Code(code, s)] if s == "?" && kind != 'S' => {
                            spec.push('?');
                            code.clone()
                        }
                        [Piece::Text(t)] => literal(t),
                        _ => self.code_of("format!", "", &inner),
                    };
                    let code = if kind == 'S' {
                        format!(
                            "{}.to_uppercase()",
                            tight(&code, if code.starts_with(['&', '*']) { UNARY } else { ATOM }, ATOM)
                        )
                    } else {
                        code
                    };
                    out.push(Piece::Code(code, spec));
                }
                _ => {
                    self.error(format!("%{kind} in a format"));
                }
            }
        }
        if !text.is_empty() {
            out.push(Piece::Text(text));
        }
        Some(out)
    }

    /// The text of any value, as a `String`.
    pub fn shown(&mut self, e: &Expr) -> String {
        let pieces = self.pieces_of(&[e]);
        self.code_of("format!", "", &pieces)
    }

    /// The text `e` written to `f`: what `fmt` gives.
    pub fn write_text(&mut self, e: &Expr) -> String {
        match &e.kind {
            ExprKind::Cond { c, t, e: other } => {
                let c = self.cond(c, t);
                let a = self.write_text(t);
                self.leave(c.1);
                let b = self.write_text(other);
                super::expr::two_ways(&c.0, &a, &b)
            }
            ExprKind::Concat(_) => self.format_macro("write!", &[e], "f, "),
            ExprKind::Op(name, _) if name == "str.format" || name == "text" => {
                self.format_macro("write!", &[e], "f, ")
            }
            _ => {
                let v = self.val(e, false);
                if v.null {
                    let p = self.piece(v);
                    return self.code_of("write!", "f, ", &[p]);
                }
                // What another object is shown as.
                if let Some(shown) = v.code.strip_suffix(".to_string()").filter(|s| !s.starts_with('"')) {
                    let name = shown.chars().all(|c| c.is_alphanumeric() || c == '_') && shown != "self";
                    return if name {
                        format!("write!(f, \"{{{shown}}}\")")
                    } else {
                        format!("write!(f, \"{{}}\", {shown})")
                    };
                }
                let code = self.text_ref(&v);
                format!("f.write_str({code})")
            }
        }
    }
}

/// One step of a pattern that a whole text must match: a test of a character, and how often it holds.
struct Step {
    /// What `strip_prefix` and `trim_start_matches` take: a character or a closure.
    test: String,
    /// The characters it accepts: each of ASCII, and all others together.
    set: [bool; 129],
    least: usize,
    most: usize,
}

fn accepts(element: &str) -> Option<[bool; 129]> {
    let mut set = [false; 129];
    let mut fill = |from: char, to: char| (from as usize..=to as usize).for_each(|c| set[c.min(128)] = true);
    let (inner, not) = match element.strip_prefix('[').and_then(|e| e.strip_suffix(']')) {
        Some(e) => e.strip_prefix('^').map_or((e, false), |e| (e, true)),
        None => (element, false),
    };
    let chars: Vec<char> = inner.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        i += 1;
        if c == '\\' {
            let next = *chars.get(i)?;
            i += 1;
            match next {
                'd' => fill('0', '9'),
                's' => {
                    fill(' ', ' ');
                    fill('\t', '\r');
                }
                'w' => {
                    [('0', '9'), ('A', 'Z'), ('a', 'z'), ('_', '_')].into_iter().for_each(|(a, b)| fill(a, b))
                }
                c if !c.is_alphanumeric() => fill(c, c),
                _ => return None,
            }
        } else if chars.get(i) == Some(&'-') && i + 1 < chars.len() {
            fill(c, chars[i + 1]);
            i += 2;
        } else {
            fill(c, c);
        }
    }
    if not {
        set.iter_mut().for_each(|s| *s = !*s);
    }
    Some(set)
}

/// The steps of a pattern without groups or alternatives, if no step has to give characters back.
fn steps(pattern: &str) -> Option<Vec<Step>> {
    let chars: Vec<char> = pattern.chars().collect();
    let mut out: Vec<Step> = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let from = i;
        match chars[i] {
            '\\' => i += 2,
            '[' => i += chars[i..].iter().position(|c| *c == ']')? + 1,
            '(' | ')' | '{' | '}' | '*' | '+' | '?' | '|' | '^' | '$' => return None,
            _ => i += 1,
        }
        let element: String = chars.get(from..i)?.iter().collect();
        let (test, set) = if element == "." {
            let mut set = [true; 129];
            set['\n' as usize] = false;
            set['\r' as usize] = false;
            ("|c: char| !matches!(c, '\\n' | '\\r' | '\\u{85}' | '\\u{2028}' | '\\u{2029}')".to_string(), set)
        } else {
            let set = accepts(&element)?;
            match separator(&element)? {
                Separator::Text(t) => (format!("'{}'", escape_char(t.chars().next()?)), set),
                Separator::Class { test, .. } => (test, set),
                Separator::Around(_) => return None,
            }
        };
        let (least, most) = match chars.get(i) {
            Some('?') => (0, 1),
            Some('*') => (0, usize::MAX),
            Some('+') => (1, usize::MAX),
            Some('{') => {
                let end = i + chars[i..].iter().position(|c| *c == '}')?;
                let count: String = chars[i + 1..end].iter().collect();
                i = end - 1;
                let (a, b) = count.split_once(',').unwrap_or((&count, &count));
                (a.parse().ok()?, if b.is_empty() { usize::MAX } else { b.parse().ok()? })
            }
            _ => (1, 1),
        };
        if (least, most) != (1, 1) || chars.get(i) == Some(&'{') {
            i += 1;
        }
        if matches!(chars.get(i), Some('?' | '+' | '*')) && (least, most) != (1, 1) {
            return None;
        }
        out.push(Step { test, set, least, most });
    }
    // What a step takes too much of could have been a later step's.
    for (i, s) in out.iter().enumerate().filter(|(_, s)| s.least != s.most) {
        for later in &out[i + 1..] {
            if s.set.iter().zip(&later.set).any(|(a, b)| *a && *b) {
                return None;
            }
            if later.least > 0 {
                break;
            }
        }
    }
    Some(out)
}

/// A test whether the whole text `s` matches `pattern`; and whether it asks for `take_run`.
pub fn whole_match(s: &str, pattern: &str) -> Option<(String, bool)> {
    let words: Vec<Separator> = pattern.split('|').map(separator).collect::<Option<_>>().unwrap_or_default();
    let words: Vec<String> = words
        .iter()
        .map_while(|w| if let Separator::Text(t) = w { Some(literal(t)) } else { None })
        .collect();
    if words.len() == pattern.split('|').count() {
        return Some((
            if words.len() == 1 {
                format!("{s} == {}", words[0])
            } else {
                format!("matches!({s}, {})", words.join(" | "))
            },
            false,
        ));
    }
    let steps = steps(pattern)?;
    let run = steps.iter().enumerate().any(|(i, s)| !simple(s, i + 1 == steps.len()));
    Some((rest(s, &steps), run))
}

fn simple(s: &Step, last: bool) -> bool {
    let counted = !s.set[128] && (last || s.least == s.most);
    counted || matches!((s.least, s.most), (0 | 1, usize::MAX) | (0, 1) | (1, 1))
}

fn rest(s: &str, steps: &[Step]) -> String {
    let Some((step, more)) = steps.split_first() else { return format!("{s}.is_empty()") };
    let test = &step.test;
    let bound = |code: String| {
        let after = rest("rest", more);
        if s == "rest" {
            format!("let rest = {code};\n{after}")
        } else {
            format!("{{\nlet rest = {code};\n{after}\n}}")
        }
    };
    let all = if test.starts_with('\'') {
        format!("{s}.chars().all(|c| c == {test})")
    } else {
        format!("{s}.chars().all({})", test.replacen("|c: char|", "|c|", 1))
    };
    match (step.least, step.most) {
        (0, usize::MAX) if more.is_empty() => all,
        (1, usize::MAX) if more.is_empty() => format!("!{s}.is_empty() && {all}"),
        (0, usize::MAX) => bound(format!("{s}.trim_start_matches({test})")),
        (0, 1) => bound(format!("{s}.strip_prefix({test}).unwrap_or({s})")),
        (1, 1) => format!("{s}.strip_prefix({test}).is_some_and(|rest| {})", braced(&rest("rest", more))),
        (1, usize::MAX) => {
            let after = format!("{s}.strip_prefix({test}).map(|rest| rest.trim_start_matches({test}))");
            format!("{after}.is_some_and(|rest| {})", braced(&rest("rest", more)))
        }
        // As many bytes as characters.
        (a, b) if more.is_empty() && !step.set[128] => {
            if a == b {
                format!("{s}.len() == {a} && {all}")
            } else if b == usize::MAX {
                format!("{s}.len() >= {a} && {all}")
            } else {
                format!("({a}..={b}).contains(&{s}.len()) && {all}")
            }
        }
        (a, b) if a == b && !step.set[128] => {
            let head = all.replacen(s, "head", 1);
            let after = braced(&rest("rest", more));
            format!("{s}.split_at_checked({a}).is_some_and(|(head, rest)| {head} && {after})")
        }
        (a, b) => {
            let most = if b == usize::MAX { "usize::MAX".to_string() } else { b.to_string() };
            format!("take_run({s}, {test}, {a}, {most}).is_some_and(|rest| {})", braced(&rest("rest", more)))
        }
    }
}

fn braced(code: &str) -> String {
    if code.starts_with("let ") { format!("{{\n{code}\n}}") } else { code.to_string() }
}

/// The text of a literal as that of a format, in which a brace is two, but for those of `\u{1b}`.
pub fn with_braces(literal: &str) -> String {
    let mut out = String::new();
    let mut parts = literal.split("\\u{");
    let double = |s: &str| s.replace('{', "{{").replace('}', "}}");
    out.push_str(&double(parts.next().unwrap_or_default()));
    for part in parts {
        let (code, rest) = part.split_once('}').unwrap_or((part, ""));
        out.push_str(&format!("\\u{{{code}}}{}", double(rest)));
    }
    out
}

/// `format!(..)` for `text`, with each `{}` in it replaced by one of `codes`: by its name inside of
/// the text, if it is one.
pub fn told(text: &str, codes: &[&str]) -> String {
    let mut out = String::new();
    let mut rest = Vec::new();
    let mut parts = text.split("{}");
    out.push_str(parts.next().unwrap_or_default());
    for (part, code) in parts.zip(codes) {
        let plain = code.strip_prefix('"').and_then(|c| c.strip_suffix('"')).filter(|c| !c.contains('"'));
        if is_name(code) {
            out.push_str(&format!("{{{code}}}"));
        } else if let Some(plain) = plain {
            out.push_str(&with_braces(plain));
        } else {
            out.push_str("{}");
            rest.push(*code);
        }
        out.push_str(part);
    }
    if !out.contains(['{', '}']) {
        return format!("\"{out}\".to_string()");
    }
    let rest: String = rest.iter().map(|c| format!(", {c}")).collect();
    format!("format!(\"{out}\"{rest})")
}

/// Whether the text is one that a container lends.
fn lends_part(e: &Expr) -> bool {
    let (name, args) = match &e.kind {
        ExprKind::Op(name, args) => (name, args),
        ExprKind::Field { .. } => return e.ty == Type::Str,
        _ => return false,
    };
    if name.starts_with("str.sub") || name == "str.trim" {
        return matches!(args[0].kind, ExprKind::Field { .. }) || lends_part(&args[0]);
    }
    let Some((of, what)) = name.split_once('.') else { return false };
    let what = what.split('_').next().unwrap_or(what);
    e.ty == Type::Str
        && matches!(of, "list" | "deque" | "set" | "map" | "entry")
        && matches!(
            what,
            "get" | "first" | "last" | "floor" | "ceiling" | "higher" | "lower" | "peek" | "key" | "value"
        )
}

/// Whether the text is a way through fields and elements to a value: `jobs[i].name`.
fn is_place(code: &str) -> bool {
    let mut code = code;
    while let Some((_, rest)) = code.strip_prefix("/*").and_then(|c| c.split_once("*/")) {
        code = rest;
    }
    code.starts_with(|c: char| c.is_alphabetic())
        && code.chars().all(|c| c.is_alphanumeric() || "_.[]".contains(c))
}

/// Makes the text of a value at once.
fn now(code: &mut String, spec: &mut String) {
    if spec.is_empty() {
        code.push_str(".to_string()");
    } else {
        *code = format!("format!(\"{{:{spec}}}\", {code})");
        spec.clear();
    }
}

/// The value whose text the expression is.
fn shown(e: &Expr) -> &Expr {
    match &e.kind {
        ExprKind::Op(name, args) if matches!(name.as_str(), "text" | "sb.text") && args.len() == 1 => {
            shown(&args[0])
        }
        _ => e,
    }
}

/// Whether the code gives a loan of what the functions share.
fn lends_world(e: &syn::Expr) -> bool {
    use syn::Expr::*;
    match e {
        Reference(e) => lends_world(&e.expr),
        Field(e) => lends_world(&e.base),
        Index(e) => lends_world(&e.expr),
        Paren(e) => lends_world(&e.expr),
        Path(e) => e.path.is_ident("world"),
        Block(e) => matches!(e.block.stmts.last(), Some(syn::Stmt::Expr(e, None)) if lends_world(e)),
        MethodCall(e) => {
            let lends = ["as_str", "as_deref", "as_ref", "unwrap", "unwrap_or", "expect"];
            lends.iter().any(|name| e.method == name) && lends_world(&e.receiver)
        }
        _ => false,
    }
}

/// Whether the expression names the local.
fn uses(e: &Expr, name: &str) -> bool {
    let mut found = false;
    walk_expr(e, &mut |e| found |= matches!(&e.kind, ExprKind::Local(n) if n == name), &mut |_| {});
    found
}
