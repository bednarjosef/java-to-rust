//! Array literals in locals that are only walked and indexed: `int[][] steps = {{0, 1}, {1, 0}}`.
//! Their lengths are known, so that they are Rust arrays and take no memory from the heap.

use super::*;
use crate::ir::rewrite;
use std::borrow::Cow;

impl Gen<'_> {
    /// `let steps = [[0, 1], [1, 0]];`, where the local can be such a table.
    pub fn table(&mut self, core: &str, e: &Expr, ty: Ty) -> Option<String> {
        let depth = levels(e)?;
        // Rust refuses to compile an index that it sees to be outside of an array: a program that
        // catches such a failure means it.
        if self.assignments.contains_key(core) || self.f.null(ty) || self.catches_machine() {
            return None;
        }
        let mut t = ty;
        for _ in 0..depth {
            let n = self.f.node(t);
            if n.shape != Shape::Array || n.written || self.pooled_node(t) {
                return None;
            }
            t = self.f.arg(t, 0);
            if self.f.null(t) {
                return None;
            }
        }
        let body = self.p.methods.get(&self.method)?.body.as_deref()?;
        if !only_looked_into(body, core, depth, least(e)) {
            return None;
        }
        let code = self.table_code(e, t);
        let name = self.declare(core, Local { declared: true, ..Local::new("", Mode::Own, ty) });
        let kind = match self.f.shape(t) {
            Shape::Prim(Type::I64 | Type::I8 | Type::U8 | Type::I16 | Type::F32) | Shape::Fn => {
                let mut kind = self.ty(t);
                let mut lengths = Vec::new();
                let mut row = e;
                while let Some(items) = items(row) {
                    lengths.push(items.len());
                    row = &items[0];
                }
                for n in lengths.into_iter().rev() {
                    kind = format!("[{kind}; {n}]");
                }
                format!(": {kind}")
            }
            _ => String::new(),
        };
        // Walking it can change the objects in it.
        let word = self.mut_word(core);
        Some(format!("let {word}{name}{kind} = {code};"))
    }

    /// `let parts: Vec<&str> = line.split(' ').collect();`, where the local is only looked into and
    /// the text that is split has a place of its own.
    pub fn parts(&mut self, core: &str, e: &Expr, ty: Ty) -> Option<String> {
        let ExprKind::Op(op, args) = &e.kind else { return None };
        let own = Repair::Own(self.method.clone(), core.to_string());
        if !matches!(op.as_str(), "str.split" | "str.split_limit")
            || self.assignments.contains_key(core)
            || self.d.has(&own)
            || self.f.null(ty)
            || self.pooled_node(ty)
            || self.f.null(self.f.arg(ty, 0))
        {
            return None;
        }
        let body = self.p.methods.get(&self.method)?.body.as_deref()?;
        if !only_looked_into(body, core, 1, i64::MAX) || self.val(&args[0], false).mode == Mode::Own {
            return None;
        }
        let code = self.val(e, false).code;
        let code = code.strip_suffix(".map(String::from).collect::<Vec<_>>()")?;
        let mark = self.mark(own);
        let local = Local { declared: true, strs: true, ..Local::new("", Mode::Own, ty) };
        let name = self.declare(core, local);
        Some(format!("let {name}: Vec<&str> = {mark}{code}.collect();"))
    }

    /// Whether `e` is a local that holds parts of a text.
    pub fn holds_parts(&self, e: &Expr) -> bool {
        matches!(&e.kind, ExprKind::Local(n) if self.locals.get(n).is_some_and(|l| l.strs))
    }

    /// A constant's value with those of the constants that it names: `{EVEN, ODD}`.
    pub fn with_constants<'e>(&self, init: &'e Expr) -> Cow<'e, Expr> {
        let table = |e: &Expr| {
            let ExprKind::Static { class, name } = &e.kind else { return None };
            let constant = self.constant(class, name)?;
            let of = self.p.statics.iter().find(|s| s.class == *class && s.name == *name)?;
            constant.then_some(of.init.as_ref()).flatten()
        };
        let mut named = false;
        walk_expr(init, &mut |e| named |= table(e).is_some(), &mut |_| {});
        if !named {
            return Cow::Borrowed(init);
        }
        let mut out = init.clone();
        rewrite(&mut out, &mut |e| {
            if let Some(value) = table(e) {
                *e = self.with_constants(value).into_owned();
            }
        });
        Cow::Owned(out)
    }

    /// How deep what `e` names of a constant table is: 1 for `STEPS[0]`, a row of `{{0, 1}, {1, 0}}`.
    pub fn constant_part(&self, e: &Expr) -> Option<usize> {
        match &e.kind {
            ExprKind::Static { class, name } if self.constant(class, name) == Some(true) => {
                let s = self.p.statics.iter().find(|s| s.class == *class && s.name == *name)?;
                levels(&self.with_constants(s.init.as_ref()?))
            }
            ExprKind::Index { array, .. } => self.constant_part(array)?.checked_sub(1).filter(|n| *n > 0),
            _ => None,
        }
    }

    /// Whether no function gets a constant's rows of arrays, or a part of it that has rows itself, as
    /// a loan: the lists of lists that such a function takes are no arrays of arrays.
    pub fn rows_stay(&self, class: &str, name: &str, init: &Expr) -> bool {
        let depth = levels(init).unwrap_or(1);
        if depth < 2 {
            return true;
        }
        let key = (class.to_string(), name.to_string());
        if let Some(known) = self.tables.borrow().get(&key) {
            return *known;
        }
        let is =
            |e: &Expr| matches!(&e.kind, ExprKind::Static { class: c, name: n } if c == class && n == name);
        let stay =
            self.p.methods.values().all(|m| rows_stay(m.body.as_deref().unwrap_or_default(), &is, depth));
        self.tables.borrow_mut().insert(key, stay);
        stay
    }

    /// The value and the type of a constant array: `[[1, 2], [2, 1]]`, `[[i32; 2]; 2]`.
    pub fn constant_table(&mut self, e: &Expr, ty: Ty) -> (String, String) {
        let whole = self.with_constants(e);
        let (mut elem, mut row, mut lengths) = (ty, &*whole, Vec::new());
        while let Some(items) = items(row) {
            elem = self.f.arg(elem, 0);
            lengths.push(items.len());
            row = &items[0];
        }
        let code = self.table_code(e, elem);
        let ty = self.ty(elem).replace("&'static str", "&str");
        (code, lengths.into_iter().rev().fold(ty, |ty, n| format!("[{ty}; {n}]")))
    }

    fn table_code(&mut self, e: &Expr, elem: Ty) -> String {
        if let ExprKind::Static { class, name } = &e.kind
            && self.constant(class, name) == Some(true)
        {
            self.statics_used.insert((class.clone(), name.clone()));
            return shout(&self.static_name(class, name));
        }
        let Some(items) = items(e) else { return self.own(e, elem) };
        let items: Vec<String> = items.iter().map(|i| self.table_code(i, elem)).collect();
        format!("[{}]", items.join(", "))
    }
}

/// The elements of a literal of an array or a list.
pub fn items(e: &Expr) -> Option<&[Expr]> {
    match &e.kind {
        ExprKind::Items(items) => Some(items),
        ExprKind::Op(name, items) if matches!(name.as_str(), "list.of" | "list.with") => Some(items),
        _ => None,
    }
}

/// How deep the literal nests, if all of its rows are as long as one another.
pub fn levels(e: &Expr) -> Option<usize> {
    let rows = items(e)?;
    let first = rows.first()?;
    let Some(length) = items(first).map(<[Expr]>::len) else {
        return rows.iter().all(|i| items(i).is_none()).then_some(1);
    };
    let below = levels(first)?;
    let alike = |e: &Expr| items(e).is_some_and(|i| i.len() == length) && levels(e) == Some(below);
    rows.iter().all(alike).then_some(below + 1)
}

/// A table of arrays as a list of lists.
pub fn lists(table: &str, depth: usize) -> String {
    match depth {
        0 | 1 => format!("{table}.to_vec()"),
        2 => format!("{table}.map(Vec::from).to_vec()"),
        _ => format!("{table}.map(|row| {}).to_vec()", lists("row", depth - 1)),
    }
}

/// Whether the code asks a table for nothing but its length, its rows without rows of their own and
/// what is in them, or takes a list of its own of it.
fn rows_stay(body: &[Stmt], is: &dyn Fn(&Expr) -> bool, depth: usize) -> bool {
    /// How many indexes `e` puts on the table.
    fn indexed(e: &Expr, is: &dyn Fn(&Expr) -> bool) -> Option<usize> {
        match &e.kind {
            ExprKind::Index { array, .. } => Some(indexed(array, is)? + 1),
            _ => is(e).then_some(0),
        }
    }
    let (mut all, mut good) = (0, 0);
    let mut rows: Vec<(String, usize)> = Vec::new();
    let part = |e: &Expr| indexed(e, is).filter(|n| n + 1 < depth);
    walk(
        body,
        &mut |e| match &e.kind {
            _ if is(e) => all += 1,
            ExprKind::Index { .. } if indexed(e, is) == Some(depth - 1) => good += 1,
            ExprKind::Op(op, args) if op == "array.len" => good += usize::from(part(&args[0]).is_some()),
            ExprKind::Items(items) => good += items.iter().filter(|i| part(i).is_some()).count(),
            _ => {}
        },
        &mut |_| {},
    );
    walk(body, &mut |_| {}, &mut |s| {
        if let StmtKind::Each { over, name, .. } = &s.kind
            && let Some(n) = part(over)
        {
            good += 1;
            rows.push((name.clone(), depth - n - 1));
        }
    });
    let row =
        |name: &str, depth| rows_stay(body, &|e| matches!(&e.kind, ExprKind::Local(n) if n == name), depth);
    all == good && rows.iter().all(|(name, depth)| *depth < 2 || row(name, *depth))
}

/// The length of its shortest row.
fn least(e: &Expr) -> i64 {
    match &e.kind {
        ExprKind::Items(items) => items.iter().map(least).fold(items.len() as i64, i64::min),
        _ => i64::MAX,
    }
}

/// Whether all that is done with the local is to index it down to its elements, to ask for lengths
/// and to walk it. No index is a number that some row does not have.
fn only_looked_into(body: &[Stmt], name: &str, depth: usize, least: i64) -> bool {
    // How many indexes `e` puts on the local.
    fn indexed(e: &Expr, name: &str) -> Option<usize> {
        match &e.kind {
            ExprKind::Local(n) if n == name => Some(0),
            ExprKind::Index { array, .. } => Some(indexed(array, name)? + 1),
            _ => None,
        }
    }
    let (mut all, mut good) = (0, 0);
    let mut rows: Vec<(&str, usize)> = Vec::new();
    walk(
        body,
        &mut |e| match &e.kind {
            ExprKind::Local(n) if n == name => all += 1,
            ExprKind::Index { index, .. } if indexed(e, name) == Some(depth) => {
                good += usize::from(!matches!(index.kind, ExprKind::Int(n) if n < 0 || n >= least));
            }
            ExprKind::Op(op, args) if op == "array.len" => {
                good += usize::from(indexed(&args[0], name).is_some_and(|n| n < depth));
            }
            _ => {}
        },
        &mut |_| {},
    );
    walk(body, &mut |_| {}, &mut |s| {
        if let StmtKind::Each { over, name: row, .. } = &s.kind
            && let Some(n) = indexed(over, name)
            && n < depth
        {
            good += 1;
            rows.push((row, depth - n - 1));
        }
    });
    all == good
        && rows.into_iter().all(|(row, depth)| depth == 0 || only_looked_into(body, row, depth, least))
}
