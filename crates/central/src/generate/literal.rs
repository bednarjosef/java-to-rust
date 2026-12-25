//! Values as a program would write them, for languages whose containers hold texts in quotes: Rust's
//! `{:?}` wherever it reads the same.

use super::expr::*;
use super::text::Piece;
use super::*;

impl Gen<'_> {
    /// Whether what containers hold is written as the program would write it: `["a", 1.5]`.
    pub fn literal(&self) -> bool {
        self.p.manner.texts == Texts::Literal
    }

    /// The text of a value that is missing.
    pub fn nothing(&self) -> &'static str {
        if self.literal() { "None" } else { "null" }
    }

    /// The parts of a value's text. `quoted`: a text comes in quotes, and an object as the program
    /// would make it.
    pub fn written(&mut self, v: Val, quoted: bool) -> Vec<Piece> {
        let code = |code: String, spec: &str| vec![Piece::Code(code, spec.into())];
        let shape = self.f.shape(v.ty).clone();
        let text = matches!(shape, Shape::Str | Shape::Builder | Shape::Prim(Type::Char));
        if v.null {
            let lent = if self.is_copy(v.ty) || v.mode == Mode::Ref {
                v.code.clone()
            } else {
                self.adapt_ref(&v, true)
            };
            let base = tight(&lent, if lent == v.code { v.prec } else { ATOM }, ATOM);
            if text && !quoted && shape != Shape::Prim(Type::Char) {
                let base = lent.strip_suffix(".as_ref()").map_or(base, |place| format!("{place}.as_deref()"));
                return code(format!("{base}.unwrap_or(\"None\")"), "");
            }
            let mode = if self.is_copy(v.ty) { Mode::Own } else { Mode::Ref };
            let there = Val { code: "it".into(), prec: ATOM, mode, null: false, boxed: false, ty: v.ty };
            let inner = self.written(there, quoted);
            let inner = self.code_of("format!", "", &inner);
            return code(format!("{base}.map_or_else(|| \"None\".to_string(), |it| {inner})"), "");
        }
        if let Shape::Class(c) = &shape {
            if self.is_exception(c) {
                self.helpers.insert("Error");
                return if quoted {
                    code(self.error("the text of an exception in a container"), "")
                } else {
                    code(v.code, "")
                };
            }
            if quoted && let Some(owner) = self.p.implementation(c, "literal/0") {
                let level = self.world_of(&(owner, "literal/0".into()));
                let call = self.text_call(c, "literal/0", level);
                return code(format!("{}.{call}", tight(&v.code, v.prec, ATOM)), "");
            }
            return vec![self.class_piece(v, c)];
        }
        let v = if self.pooled_node(v.ty) {
            let inner = self.container_ty(v.ty);
            let pool = self.pool(&inner);
            self.world(1);
            Val { code: Self::slot(&pool, &v.code, v.prec), prec: ATOM, mode: Mode::Place, ..v }
        } else {
            v
        };
        match shape {
            Shape::Prim(Type::F32 | Type::F64) => code(v.code, "?"),
            Shape::Prim(Type::Char) | Shape::Str | Shape::Builder => {
                code(v.code, if quoted { "?" } else { "" })
            }
            Shape::Prim(_) => code(v.code, ""),
            _ if self.debugs_alike(v.ty) => {
                if self.f.node(v.ty).made.contains(&Made::Linked) {
                    self.helpers.insert("debug_linked_map");
                }
                code(v.code, "?")
            }
            _ => self.written_parts(&v, &shape),
        }
    }

    /// Whether Rust's `{:?}` writes what is in the container as the program would.
    fn debugs_alike(&self, t: Ty) -> bool {
        self.f.node(t).args.iter().all(|a| {
            let whole = matches!(self.f.shape(*a), Shape::Prim(_) | Shape::Str);
            let holds = matches!(
                self.f.shape(*a),
                Shape::List | Shape::Deque | Shape::Set | Shape::Map | Shape::Entry
            );
            !self.f.null(*a) && !self.pooled_node(*a) && (whole || holds && self.debugs_alike(*a))
        })
    }

    /// The text of a container by its elements: `[a, b]`, `(a, b)`, `{a, b}`, `{k: v}`.
    fn written_parts(&mut self, v: &Val, shape: &Shape) -> Vec<Piece> {
        let base = tight(&v.code, v.prec, ATOM);
        let args = self.f.node(v.ty).args.clone();
        let mut part = |code: String, copied: bool, t: Ty| {
            let copy = self.is_copy(t);
            let v = Val {
                code: if copy && copied { format!("*{code}") } else { code },
                prec: if copy && copied { UNARY } else { ATOM },
                mode: match (copy, copied) {
                    (true, _) => Mode::Own,
                    (_, true) => Mode::Ref,
                    _ => Mode::Place,
                },
                null: self.f.null(t),
                boxed: false,
                ty: t,
            };
            self.written(v, true)
        };
        let text = |t: &str| Piece::Text(t.into());
        let (open, close, pattern, one) = match shape {
            Shape::Entry => {
                let mut out = vec![text("(")];
                for (i, t) in args.iter().enumerate() {
                    if i > 0 {
                        out.push(text(", "));
                    }
                    out.extend(part(format!("{base}.{i}"), false, *t));
                }
                out.push(text(if args.len() == 1 { ",)" } else { ")" }));
                return out;
            }
            Shape::Map => {
                let mut one = part("k".into(), true, args[0]);
                one.push(text(": "));
                one.extend(part("v".into(), true, args[1]));
                ("{", "}", "(k, v)", one)
            }
            Shape::Set => ("{", "}", "it", part("it".into(), true, args[0])),
            Shape::List | Shape::Deque => ("[", "]", "it", part("it".into(), true, args[0])),
            s => {
                let code = self.error(format!("the text of a {s:?}"));
                return vec![Piece::Code(code, String::new())];
            }
        };
        let one = self.code_of("format!", "", &one);
        let all = format!("{base}.iter().map(|{pattern}| {one}).collect::<Vec<_>>().join(\", \")");
        vec![text(open), Piece::Code(all, String::new()), text(close)]
    }
}
