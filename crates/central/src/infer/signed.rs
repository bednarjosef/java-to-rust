//! What the operations give that `generate/signed.rs` writes: those of languages whose positions
//! count from either end, tuples, and what is made of several streams side by side.

use super::*;

impl Infer<'_> {
    /// The type of the operation's value, if it is one of these.
    pub fn signed(&mut self, e: &Expr, name: &str, args: &[Expr], t: &[Ty]) -> Option<Ty> {
        let plain = |g: &mut Self| g.fresh(&e.ty);
        Some(match name {
            "list.with" | "set.with" => {
                let r = plain(self);
                let to = self.arg(r, 0);
                for a in t {
                    self.flow(*a, to);
                }
                if name == "set.with" { self.made(r, Made::Hash) } else { r }
            }
            "list.heap_push" | "list.heap_pop" | "list.heap_make" => {
                self.write(&args[0], t[0]);
                let a = self.arg(t[0], 0);
                match t.get(1) {
                    Some(x) => self.flow(*x, a),
                    None if name == "list.heap_pop" => return Some(self.view(a)),
                    None => {}
                }
                plain(self)
            }
            "list.at" => {
                let a = self.arg(t[0], 0);
                self.view(a)
            }
            "list.put" | "list.insert_near" => {
                self.write(&args[0], t[0]);
                let a = self.arg(t[0], 0);
                self.flow(t[2], a);
                plain(self)
            }
            // A slice that is only read is a loan of the list.
            "list.slice" => {
                let r = plain(self);
                let (from, to) = (self.arg(t[0], 0), self.arg(r, 0));
                self.same(from, to);
                self.mark(r.open);
                r
            }
            "list.slice_by" | "list.backwards" | "list.repeated" | "list.joined" => {
                let r = plain(self);
                let to = self.arg(r, 0);
                for l in &t[..if name == "list.joined" { 2 } else { 1 }] {
                    let from = self.arg(*l, 0);
                    self.flow(from, to);
                }
                self.mark(r.open);
                r
            }
            "list.take_last" | "list.take_at" => {
                self.write(&args[0], t[0]);
                let a = self.arg(t[0], 0);
                self.view(a)
            }
            "list.take_out" | "list.swap_at" | "set.take_out" => {
                self.write(&args[0], t[0]);
                plain(self)
            }
            "list.place_of" | "str.place_of" => plain(self),
            "map.at" | "map.take" => {
                if name == "map.take" {
                    self.write(&args[0], t[0]);
                }
                let v = self.arg(t[0], 1);
                self.view(v)
            }
            "map.linked_of" => {
                let r = plain(self);
                for (i, a) in t.iter().enumerate() {
                    let to = self.arg(r, i % 2);
                    self.flow(*a, to);
                }
                self.made(r, Made::Linked)
            }
            "set.common" | "set.union" | "set.without" | "set.either" => {
                // Rust compares sets of one type only.
                let (a, b) = (self.arg(t[0], 0), self.arg(t[1], 0));
                self.same(a, b);
                let r = plain(self);
                let to = self.arg(r, 0);
                for s in &t[..if matches!(name, "set.union" | "set.either") { 2 } else { 1 }] {
                    let from = self.arg(*s, 0);
                    self.flow(from, to);
                }
                self.made(r, Made::Hash)
            }
            "set.within" | "set.apart" => {
                let (a, b) = (self.arg(t[0], 0), self.arg(t[1], 0));
                self.same(a, b);
                plain(self)
            }
            "tuple.new" => {
                let r = plain(self);
                for (i, a) in t.iter().enumerate() {
                    let to = self.arg(r, i);
                    self.flow(*a, to);
                }
                r
            }
            "tuple.get" => {
                let ExprKind::Int(i) = args[1].kind else { return None };
                let part = self.arg(t[0], usize::try_from(i).ok()?);
                self.view(part)
            }
            "or_else" => {
                let there = self.present(t[0]);
                let r = self.view(there);
                self.flow(t[1], r);
                r
            }
            "or_empty" => self.present(t[0]),
            "stream.counted" => {
                let r = plain(self);
                let pair = self.arg(r, 0);
                let (from, to) = (self.arg(t[0], 0), self.arg(pair, 1));
                self.flow(from, to);
                r
            }
            "stream.zip" => {
                let r = plain(self);
                let pair = self.arg(r, 0);
                for (i, s) in t.iter().enumerate() {
                    let (from, to) = (self.arg(*s, 0), self.arg(pair, i));
                    self.flow(from, to);
                }
                r
            }
            "stream.reversed" => self.view(t[0]),
            "stream.range_by" => plain(self),
            // ---- what the program is given from outside
            "input.read_all" | "sys.arg" | "input.read_line" => {
                let r = plain(self);
                self.mark(r.dynamic);
                self.mark(r.wide);
                if name == "input.read_line" { self.missing(r) } else { r }
            }
            "args.parse" => plain(self),
            "stream.cycle" => self.view(t[0]),
            "list.partition_point" => {
                let a = self.arg(t[0], 0);
                self.call(t[1], &[a]);
                plain(self)
            }
            "args.value" => {
                let r = plain(self);
                self.mark(r.dynamic);
                self.mark(r.wide);
                if let Type::List(_) = e.ty {
                    let one = self.arg(r, 0);
                    self.mark(one.dynamic);
                    self.mark(one.wide);
                }
                let ExprKind::Str(field) = &args[1].kind else { return Some(r) };
                let asked = self.p.command.iter().flat_map(|c| &c.arguments).find(|a| a.name == *field);
                if asked.is_some_and(|a| a.optional) { self.missing(r) } else { r }
            }
            "input.read_lines" | "sys.args" => {
                let r = plain(self);
                let line = self.arg(r, 0);
                self.mark(line.dynamic);
                self.mark(line.wide);
                r
            }
            "str.lines_whole" => {
                let r = plain(self);
                let line = self.arg(r, 0);
                self.edge(t[0].wide, line.wide);
                r
            }
            "stream.permutations" | "stream.combinations" => {
                let r = plain(self);
                let list = self.arg(r, 0);
                let (from, to) = (self.arg(t[0], 0), self.arg(list, 0));
                self.flow(from, to);
                self.mark(list.open);
                r
            }
            "literal" | "text.laid_out" => {
                self.shown(&args[0]);
                let r = plain(self);
                self.mark(r.dynamic);
                r
            }
            "char.of_code" => {
                let r = plain(self);
                self.mark(r.dynamic);
                self.mark(r.wide);
                r
            }
            _ => return None,
        })
    }
}
