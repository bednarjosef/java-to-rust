//! A place in an array that moves on when it is asked for, such as `next(count)` of a buffer, comes
//! before the copy that starts there:
//!
//! ```text
//! let from = input.next(count);
//! text[..count].copy_from_slice(&input.bytes[from..][..count]);
//! ```

use super::Ahead;
use crate::dissolve::Numbers;
use crate::ir::*;

impl Ahead<'_> {
    /// The statements that find the places, where one does more than count.
    pub fn placed(&self, s: &mut Stmt, numbers: &mut Numbers) -> Vec<Stmt> {
        let line = s.line;
        let StmtKind::Expr(Expr { kind: ExprKind::Op(name, args), .. }) = &mut s.kind else {
            return Vec::new();
        };
        if name != "array.copy" || self.is_busy(&args[0]) || self.is_busy(&args[2]) {
            return Vec::new();
        }
        let Some(last) = [1, 3].into_iter().rfind(|i| self.is_busy(&args[*i])) else { return Vec::new() };
        let mut out = Vec::new();
        for i in [1, 3] {
            if i > last || matches!(args[i].kind, ExprKind::Int(_)) {
                continue;
            }
            let name = numbers.name(if i == 1 { "from" } else { "at" });
            let ty = args[i].ty.clone();
            let local = Expr { id: numbers.id(), ty: ty.clone(), line, kind: ExprKind::Local(name.clone()) };
            let init = Some(std::mem::replace(&mut args[i], local));
            out.push(Stmt { line, kind: StmtKind::Let { name, ty, init } });
        }
        out
    }
}
