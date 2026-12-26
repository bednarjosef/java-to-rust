//! What the compiler warns of is left over from something that is gone: a value that nothing reads, a
//! statement that does nothing. What only works out such a value goes; what does more stays, without it.

use super::{Change, Part};
use crate::generate::closing;
use crate::visit::{self, Visit};
use serde_json::Value;
use syn::{Expr, Pat, Stmt};

/// Library methods that change nothing and only give a value, the closures that they are given aside.
const QUIET: [&str; 48] = [
    "abs",
    "all",
    "any",
    "as_deref",
    "as_ref",
    "as_slice",
    "as_str",
    "chain",
    "chars",
    "clone",
    "cloned",
    "collect",
    "contains",
    "contains_key",
    "copied",
    "count",
    "enumerate",
    "filter",
    "filter_map",
    "first",
    "flat_map",
    "flatten",
    "fold",
    "get",
    "into",
    "into_iter",
    "is_empty",
    "is_none",
    "is_some",
    "is_some_and",
    "is_none_or",
    "iter",
    "keys",
    "last",
    "len",
    "map",
    "map_or",
    "max",
    "min",
    "position",
    "rev",
    "skip",
    "sum",
    "take_while",
    "to_string",
    "to_vec",
    "unwrap_or",
    "zip",
];

/// The change that takes away what the compiler says is not used.
pub fn change(lint: &str, said: &Value, main: &str) -> Option<Change> {
    let span = said["spans"].as_array()?.iter().find(|s| s["is_primary"] == true)?;
    if !span["file_name"].as_str()?.ends_with("main.rs") {
        return None;
    }
    let at = |k: &str| span[k].as_u64().map(|n| n as usize);
    let (start, end) = (at("byte_start")?, at("byte_end")?);
    let parts: Vec<Part> = match lint {
        "unused_variables" => variable(main, start, end)?,
        "unused_assignments" => vec![assigned(main, start)?],
        "unused_must_use" | "path_statements" | "unnecessary_operation" | "no_effect" => {
            let stop = end + usize::from(main[end..].starts_with(';'));
            let e: Expr = syn::parse_str(&main[start..end]).ok()?;
            if quiet(&e) {
                vec![whole_lines(main, start, stop)]
            } else {
                let new = as_statement(&e, &main[start..end]);
                vec![(true, start, if new.starts_with("if ") { stop } else { end }, new)]
            }
        }
        _ => return None,
    };
    Some(Change(parts))
}

fn variable(main: &str, start: usize, end: usize) -> Option<Vec<Part>> {
    let name = &main[start..end];
    let line = main[..start].rfind('\n').map_or(0, |n| n + 1);
    let before = main[line..start].trim_start();
    if before == "let " || before == "let mut " {
        let from = start - before.len();
        let stop = statement_end(main, from)?;
        if let Ok(Stmt::Local(l)) = syn::parse_str::<Stmt>(&main[from..stop])
            && let (Pat::Ident(_) | Pat::Type(_), Some(init)) = (&l.pat, &l.init)
            && init.diverge.is_none()
        {
            if quiet(&init.expr) {
                return Some(vec![whole_lines(main, from, stop)]);
            }
            let typed = matches!(l.pat, Pat::Type(_));
            let equals = from + main[from..stop].find(" = ")? + 3;
            // Without the type, what is made may be of any.
            if !typed && matches!(*init.expr, Expr::Call(_) | Expr::MethodCall(_) | Expr::Block(_)) {
                return Some(vec![(true, from, equals, String::new())]);
            }
        }
    }
    // `Unit { name, x }` has a field of that name, which a pattern can leave out.
    let field = before.ends_with("{ ") || before.ends_with(", ") || before.is_empty();
    let more = main[end..].starts_with([',', ' ']) || main[end..].starts_with('\n');
    let shorthand = field && more && !before.contains('|') && !before.contains('(');
    Some(vec![(true, start, end, if shorthand { format!("{name}: _") } else { format!("_{name}") })])
}

/// `i += 1;`, where nothing looks at `i` after that.
fn assigned(main: &str, start: usize) -> Option<Part> {
    let stop = statement_end(main, start)?;
    let Ok(Stmt::Expr(e, Some(_))) = syn::parse_str::<Stmt>(&main[start..stop]) else { return None };
    let (to, value) = match &e {
        Expr::Assign(a) => (&a.left, &a.right),
        Expr::Binary(b) if crate::generate::syntax::is_assignment(&b.op) => (&b.left, &b.right),
        _ => return None,
    };
    (matches!(**to, Expr::Path(_)) && quiet(value)).then(|| whole_lines(main, start, stop))
}

/// Where the statement that starts at a place ends.
fn statement_end(text: &str, start: usize) -> Option<usize> {
    let mut at = start;
    while at < text.len() {
        match text.as_bytes()[at] {
            b';' => return Some(at + 1),
            b'(' | b'[' | b'{' => at += closing(&text[at..])? + 1,
            b'"' => {
                at += 1;
                while text.as_bytes().get(at).is_some_and(|c| *c != b'"') {
                    at += 1 + usize::from(text.as_bytes()[at] == b'\\');
                }
                at += 1;
            }
            _ => at += 1,
        }
    }
    None
}

/// Takes the statement away, with its lines if there is nothing else on them.
fn whole_lines(text: &str, start: usize, stop: usize) -> Part {
    let line = text[..start].rfind('\n').map_or(0, |n| n + 1);
    let alone = text[line..start].trim().is_empty() && text[stop..].starts_with('\n');
    if alone { (true, line, stop + 1, String::new()) } else { (true, start, stop, String::new()) }
}

/// What runs code of the program for its value, as a statement that does not have one.
fn as_statement(e: &Expr, text: &str) -> String {
    if let Expr::MethodCall(m) = e
        && m.method == "is_some_and"
        && let Some(Expr::Closure(c)) = m.args.first()
        && let Some(Pat::Ident(name)) = c.inputs.first()
    {
        use syn::spanned::Spanned;
        let (on, body) = (m.receiver.span().byte_range(), c.body.span().byte_range());
        let body = &text[body];
        let body = body.strip_prefix('{').and_then(|b| b.strip_suffix('}')).unwrap_or(body);
        return format!("if let Some({}) = {} {{ {}; }}", name.ident, &text[on], body.trim());
    }
    format!("let _ = {text}")
}

/// Whether working it out does nothing but give the value.
pub fn quiet(e: &Expr) -> bool {
    struct Loud(bool);
    impl<'a> Visit<'a> for Loud {
        fn visit_expr(&mut self, e: &'a Expr) {
            match e {
                Expr::MethodCall(m) if !QUIET.contains(&m.method.to_string().as_str()) => self.0 = true,
                Expr::Call(c) => {
                    let made = matches!(&*c.func, Expr::Path(p)
                        if p.path.segments.last().is_some_and(|s| s.ident.to_string().starts_with(char::is_uppercase)));
                    self.0 |= !made;
                }
                Expr::Assign(_)
                | Expr::Try(_)
                | Expr::Return(_)
                | Expr::Break(_)
                | Expr::Continue(_)
                | Expr::Await(_) => self.0 = true,
                Expr::Binary(b) if crate::generate::syntax::is_assignment(&b.op) => self.0 = true,
                Expr::Macro(m) if !m.mac.path.is_ident("vec") && !m.mac.path.is_ident("format") => {
                    self.0 = true;
                }
                _ => {}
            }
            visit::visit_expr(self, e);
        }
    }
    let mut loud = Loud(false);
    loud.visit_expr(e);
    !loud.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn check(lint: &str, old: &str, part: &str, new: &str) {
        let start = old.find(part).unwrap();
        let said = json!({"spans": [{
            "is_primary": true, "file_name": "main.rs", "byte_start": start, "byte_end": start + part.len(),
        }]});
        let mut text = old.to_string();
        for (_, from, to, with) in change(lint, &said, old).unwrap().0 {
            text.replace_range(from..to, &with);
        }
        assert_eq!(text, new);
    }

    #[test]
    fn what_only_works_out_a_value_goes() {
        check(
            "unused_variables",
            "fn f() {\n    let all: Vec<i32> = known.iter().copied().collect();\n    g();\n}\n",
            "all",
            "fn f() {\n    g();\n}\n",
        );
        check(
            "unused_must_use",
            "fn f() {\n    self.known.get(&id).copied();\n    g();\n}\n",
            "self.known.get(&id).copied()",
            "fn f() {\n    g();\n}\n",
        );
    }

    #[test]
    fn a_step_that_nobody_sees_goes() {
        let code = "    all.insert(i, x);\n    i += 1;\n    break;\n";
        check("unused_assignments", code, "i += 1", "    all.insert(i, x);\n    break;\n");
        check("unused_assignments", code, "i +", "    all.insert(i, x);\n    break;\n");
    }

    #[test]
    fn what_does_more_stays() {
        check("unused_variables", "    let id = self.add(3);\n", "id", "    self.add(3);\n");
        check(
            "unused_must_use",
            "    unit.is_some_and(|unit| self.stop(unit));\n",
            "unit.is_some_and(|unit| self.stop(unit))",
            "    if let Some(unit) = unit { self.stop(unit); }\n",
        );
        check(
            "unused_variables",
            "    let f = |world: &World| 3;\n",
            "world",
            "    let f = |_world: &World| 3;\n",
        );
    }
}
