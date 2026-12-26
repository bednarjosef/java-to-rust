//! Iterators that a method walks by hand. One that is only asked for what comes next is Rust's own; one
//! that changes the list on its way, or whose list is changed beside it, is a position in the list.

use super::body::Then;
use super::expr::*;
use super::ops::Items;
use super::*;

/// What an iterator is.
#[derive(Clone)]
pub enum Cursor {
    /// The position in the list.
    At(Expr),
    /// An iterator of Rust's, and what it gives. Its loop is the last that is done with it, or not.
    Over { items: Items, last: bool },
}

/// `while (it.hasNext()) { T x = it.next(); .. }`, with `it` used for nothing else in there: the
/// iterator, the element's name and the rest of the body.
fn drains<'e>(cond: &'e Expr, update: &[Stmt], body: &'e [Stmt]) -> Option<(&'e Expr, &'e str, &'e [Stmt])> {
    let ExprKind::Op(asks, of) = &cond.kind else { return None };
    let [
        Stmt {
            kind: StmtKind::Let { name, init: Some(Expr { kind: ExprKind::Op(next, from), .. }), .. },
            ..
        },
        rest @ ..,
    ] = body
    else {
        return None;
    };
    let (ExprKind::Local(it), ExprKind::Local(same)) = (&of.first()?.kind, &from.first()?.kind) else {
        return None;
    };
    let drains = asks == "iter.has_next"
        && next == "iter.next"
        && it == same
        && update.is_empty()
        && !super::body::uses(rest, it);
    drains.then_some((&of[0], name, rest))
}

/// What a method does with an iterator.
#[derive(Default)]
struct Asked {
    /// How often it is named, and how often for the next element or for whether there is one.
    named: usize,
    next: usize,
    more: usize,
    /// The loops that take all that it still has.
    drained: usize,
}

impl Asked {
    fn of(body: &[Stmt], it: &str) -> Asked {
        let is = |e: &Expr| matches!(&e.kind, ExprKind::Local(n) if n == it);
        let mut out = Asked::default();
        let mut drained = 0;
        walk(
            body,
            &mut |e| {
                out.named += usize::from(is(e));
                if let ExprKind::Op(op, args) = &e.kind
                    && args.first().is_some_and(is)
                {
                    out.next += usize::from(op == "iter.next");
                    out.more += usize::from(op == "iter.has_next");
                }
            },
            &mut |s| {
                if let StmtKind::Loop { cond: Some(cond), update, body, after: false, .. } = &s.kind
                    && drains(cond, update, body).is_some_and(|(of, ..)| is(of))
                {
                    drained += 1;
                }
            },
        );
        Asked { drained, ..out }
    }

    /// Whether it is only asked for what comes next, and for whether something does.
    fn only(&self) -> bool {
        self.named == self.next + self.more
    }
}

/// Whether the last statement that names the iterator is a loop that takes all that it still has.
fn ends_drained(rest: &[Stmt], it: &str) -> bool {
    let last = rest.iter().rfind(|s| super::body::uses(std::slice::from_ref(s), it));
    let Some(StmtKind::Loop { cond: Some(cond), update, body, .. }) = last.map(|s| &s.kind) else {
        return false;
    };
    drains(cond, update, body).is_some_and(|(of, ..)| matches!(&of.kind, ExprKind::Local(n) if n == it))
}

impl Gen<'_> {
    /// `Iterator<T> it = list.iterator()`, with `rest` after it.
    pub fn cursor(&mut self, core: &str, ty: Ty, op: &str, over: &Expr, rest: &[Stmt]) -> String {
        let t = self.f.of(over);
        let listed = matches!(self.f.shape(t), Shape::List | Shape::Array | Shape::Deque)
            && op != "deque.iter_back"
            && crate::infer::pure(over);
        let asked = Asked::of(rest, core);
        let still = matches!(over.kind, ExprKind::Local(_)) && !self.changes(&Then::Body(rest), over);
        if asked.only() && (!listed || still && !self.is_position(core)) {
            let again = Repair::ByIndex(over.id);
            let mut items = self.source(over);
            if op == "deque.iter_back" {
                items.code = format!("{}.rev()", items.code);
            }
            let mut code = items.code.clone();
            let mut mark = String::new();
            if items.pair || !items.parts.is_empty() {
                let elem = items.elem;
                code = self.owned_items(items.clone(), elem);
                items = Items::own(String::new(), elem);
            }
            if items.mode != Mode::Own {
                if self.d.has(&again) {
                    // What it goes over changes meanwhile: it has a copy.
                    let elem = items.elem;
                    self.not_apart(elem);
                    let all = self.owned_items(Items { code, ..items }, elem);
                    code = format!("{all}.collect::<Vec<_>>().into_iter()");
                    items = Items::own(String::new(), elem);
                } else {
                    mark = self.mark(again);
                }
            }
            let peeked = if asked.more > asked.drained { ".peekable()" } else { "" };
            let name = self.declare(core, Local { declared: true, ..Local::new("", Mode::Own, ty) });
            let last = asked.drained == 1 && ends_drained(rest, core);
            items = Items { code: name.clone(), temp: true, ..items };
            self.cursors.insert(core.to_string(), Cursor::Over { items, last });
            self.d.changed |= self.d.mutable_locals.insert((self.method.clone(), core.to_string()));
            return format!("let mut {name} = {mark}{code}{peeked};");
        }
        let rust = self.declare(core, Local { declared: true, size: true, ..Local::new("", Mode::Own, ty) });
        if !listed {
            return self.error("an iterator that is walked by hand over something other than a list");
        }
        self.cursors.insert(core.to_string(), Cursor::At(over.clone()));
        self.d.changed |= self.d.mutable_locals.insert((self.method.clone(), core.to_string()));
        format!("let mut {rust} = 0;")
    }

    fn cursor_of(&self, it: &Expr) -> Option<(String, Cursor)> {
        let ExprKind::Local(n) = &it.kind else { return None };
        self.cursors.get(n).map(|c| (self.locals[n].rust.clone(), c.clone()))
    }

    /// `it.next();`, without the element.
    pub fn skipped(&mut self, args: &[Expr]) -> String {
        self.panics = true;
        match self.cursor_of(&args[0]) {
            None => self.error("an iterator that comes from elsewhere"),
            Some((it, Cursor::Over { .. })) => format!("{it}.next().unwrap()"),
            Some((at, Cursor::At(over))) => {
                let v = self.container(&over, false);
                format!("assert!({at} < {}.len());\n{at} += 1", tight(&v.code, v.prec, ATOM))
            }
        }
    }

    pub fn cursor_op(&mut self, name: &str, args: &[Expr], ty: Ty) -> Val {
        let (at, over) = match self.cursor_of(&args[0]) {
            None => {
                let code = self.error("an iterator that comes from elsewhere");
                return self.own_val(code, ATOM, ty);
            }
            Some((it, Cursor::Over { .. })) if name == "iter.has_next" => {
                return self.own_val(format!("{it}.peek().is_some()"), ATOM, ty);
            }
            Some((it, Cursor::Over { items, .. })) => {
                self.panics = true;
                let v = self.own_val(format!("{it}.next().unwrap()"), ATOM, items.elem);
                let null = self.f.null(items.elem);
                if null && items.mode == Mode::Ref {
                    // A loan of what may be missing is one of what is there, if anything.
                    let code = self.adapt_ref(&Val { null, mode: Mode::Place, ..v.clone() }, true);
                    return Val { null, mode: Mode::Ref, code, ..v };
                }
                return Val { mode: items.mode, null, ..v };
            }
            Some((at, Cursor::At(over))) => (at, over),
        };
        let v = self.container(&over, matches!(name, "iter.remove" | "iter.set"));
        let base = tight(&v.code, v.prec, ATOM);
        let elem = self.f.arg(v.ty, 0);
        match name {
            "iter.has_next" => self.own_val(format!("{at} < {base}.len()"), 50, ty),
            "iter.index" => self.own_val(format!("{at} as i32"), AS, ty),
            "iter.next" => {
                self.panics = true;
                let (copy, null) = (self.is_copy(elem), self.f.null(elem));
                let mut element = format!("{}{base}[{at} - 1]", if copy { "" } else { "&" });
                if null && !copy {
                    let place = Val {
                        null,
                        mode: Mode::Place,
                        ..self.own_val(format!("{base}[{at} - 1]"), ATOM, elem)
                    };
                    element = self.adapt_ref(&place, true);
                }
                let code = format!("{{ {at} += 1; {element} }}");
                Val {
                    null,
                    mode: if copy { Mode::Own } else { Mode::Ref },
                    ..self.own_val(code, BLOCK, elem)
                }
            }
            "iter.set" => {
                let x = self.own(&args[1], elem);
                self.own_val(format!("{base}[{at} - 1] = {x}"), 30, ty)
            }
            _ => self.own_val(format!("{{ {at} -= 1; {base}.remove({at}); }}"), BLOCK, ty),
        }
    }

    /// A loop over all that an iterator still has.
    pub fn cursor_loop(
        &mut self,
        label: Option<&str>,
        cond: &Expr,
        update: &[Stmt],
        body: &[Stmt],
    ) -> Option<String> {
        let (it, x, rest) = drains(cond, update, body)?;
        matches!(self.cursor_of(it), Some((_, Cursor::Over { .. }))).then(|| self.each(label, x, it, rest))
    }

    /// What an iterator still has, for the loop that takes it.
    pub fn left(&self, it: &Expr) -> Option<Items> {
        let (_, Cursor::Over { items, last }) = self.cursor_of(it)? else { return None };
        let code = if last { items.code.clone() } else { format!("{}.by_ref()", items.code) };
        Some(Items { code, ..items })
    }
}
