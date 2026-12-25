//! Array literals in locals that are only walked and indexed: `int[][] steps = {{0, 1}, {1, 0}}`.
//! Their lengths are known, so that they are Rust arrays and take no memory from the heap.

use super::*;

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
            Shape::Prim(Type::I64 | Type::I8 | Type::I16 | Type::F32) => {
                let mut kind = self.ty(t);
                let mut lengths = Vec::new();
                let mut row = e;
                while let ExprKind::Items(items) = &row.kind {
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

    /// The value and the type of a constant array: `[[1, 2], [2, 1]]`, `[[i32; 2]; 2]`.
    pub fn constant_table(&mut self, e: &Expr, ty: Ty) -> (String, String) {
        let (mut elem, mut row, mut lengths) = (ty, e, Vec::new());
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
