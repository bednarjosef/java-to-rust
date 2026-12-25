//! `world.units[id]` for an object that others know by its id: the list of the objects is indexed
//! by the id itself, in programs that do so often enough for the few lines that it takes.

use super::expr::mentions;
use super::given::closing;
use std::ops::Range;

/// How often a program finds an object of a list by its id for that to have a form of its own.
const OFTEN: usize = 12;

const IMPORT: &str = "use std::ops::{Index, IndexMut};\n";

/// The code with `world.pool[id]` for `world.pool[id.0]`, and how many there are.
pub fn by_id(code: &str, pool: &str) -> (String, usize) {
    let start = format!(".{pool}[");
    let (mut out, mut rest, mut times) = (String::new(), code, 0);
    while let Some(at) = rest.find(&start) {
        let open = at + start.len() - 1;
        let Some(end) = closing(&rest[open..]) else { break };
        // The index can hold others: only its end is looked at here.
        let inside = &rest[open + 1..open + end];
        // What all is found in has a name, and is no field.
        let name = |c: char| c.is_alphanumeric() || c == '_';
        let named = rest[..at].ends_with(name) && !rest[..at].trim_end_matches(name).ends_with('.');
        out.push_str(&rest[..=open]);
        let id = inside.strip_suffix(".0").filter(|id| named && !id.is_empty());
        let (inside, more) = by_id(id.unwrap_or(inside), pool);
        times += more + usize::from(id.is_some());
        out.push_str(&inside);
        rest = &rest[open + end..];
    }
    out.push_str(rest);
    (out, times)
}

/// Where the closure names the id that it finds something with, if it does nothing else with it:
/// `|id| world.units[id].x` is lent the id, and `|&id|` has it. `lent`: where all such ids are. And
/// whether this one is the first of the closure.
pub fn own_name(code: &str, id: Range<usize>, lent: &[usize]) -> Option<(usize, bool)> {
    let name = &code[id.clone()];
    let head = format!("{name}| ");
    let at = code[..id.start].rfind(&head)?;
    if !code[..at].trim_end_matches('&').ends_with('|') {
        return None;
    }
    let body = at + head.len();
    let mut depth = 0;
    let end = code[body..].find(|c| {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            _ => {}
        }
        depth < 0 || depth == 0 && matches!(c, ',' | ';')
    });
    let end = body + end?;
    let part = |c: char| c.is_alphanumeric() || c == '_';
    let mut all = code[body..end]
        .match_indices(name)
        .map(|(i, _)| body + i)
        .filter(|i| !code[..*i].ends_with(part) && !code[i + name.len()..].starts_with(part));
    let first = all.next()?;
    (id.end <= end && lent.contains(&first) && all.all(|i| lent.contains(&i)))
        .then_some((at, first == id.start))
}

/// A list of the program's objects, and what finds one there.
#[derive(Clone)]
pub struct Pool {
    pub name: String,
    pub id: String,
    pub of: String,
}

/// Whether an id is no more than a number: it has no functions of its own.
fn is_number(code: &str, id: &str) -> bool {
    !code
        .lines()
        .any(|l| l.starts_with("impl") && l.trim_end_matches([' ', '{']).ends_with(&format!(" {id}")))
}

/// The code with an id that is a number: `type UnitId = usize;`.
fn as_number(code: &str, id: &str, declared: &str) -> String {
    let start = code.find(declared).unwrap_or(0);
    // What is derived for it goes, too.
    let head = &code[..start];
    let above = head.trim_end_matches('\n').rfind('\n').map_or(0, |i| i + 1);
    let from = if head[above..].starts_with("#[derive(") { above } else { start };
    let code = format!("{}type {id} = usize;\n{}", &code[..from], &code[start + declared.len()..]);
    let made = format!("{id}(");
    let (mut out, mut rest) = (String::new(), code.as_str());
    while let Some(at) = rest.find(&made) {
        let open = at + id.len();
        let Some(end) = closing(&rest[open..]).map(|n| open + n) else { break };
        out.push_str(&rest[..at]);
        let whole = !rest[..at].ends_with(|c: char| c.is_alphanumeric() || c == '_');
        let after = rest[end + 1..].trim_start();
        let alone = after.is_empty() || after.starts_with([';', ',', ')', '}']);
        match (whole, alone) {
            (false, _) => out.push_str(&rest[at..=end]),
            (true, true) => out.push_str(&rest[open + 1..end]),
            (true, false) => out.push_str(&rest[open..=end]),
        }
        rest = &rest[end + 1..];
    }
    out + rest
}

/// The program with its lists of objects indexed by their ids, if any of them is worth it: an id is
/// just a number, unless it has functions, which need a type of their own.
pub fn indexed(program: &str, pools: &[Pool]) -> Option<String> {
    let mut code = program.to_string();
    let (mut found, mut indexes) = (false, false);
    for Pool { name, id, of } in pools {
        let declared = format!("struct {id}(usize);\n");
        if !code.contains(&declared) {
            continue;
        }
        let (with, times) = by_id(&code, name);
        if is_number(&code, id) {
            code = as_number(&with, id, &declared);
            found = true;
            continue;
        }
        let taken = ["struct", "enum", "trait", "type"].iter().any(|kind| {
            ["Index", "IndexMut"].iter().any(|name| mentions(program, &format!("{kind} {name}")))
        });
        if times < OFTEN || taken {
            continue;
        }
        let own = format!(
            "{declared}\nimpl Index<{id}> for Vec<{of}> {{\ntype Output = {of};\n\n\
             fn index(&self, id: {id}) -> &{of} {{\n&self[id.0]\n}}\n}}\n\n\
             impl IndexMut<{id}> for Vec<{of}> {{\nfn index_mut(&mut self, id: {id}) -> &mut {of} {{\n\
             &mut self[id.0]\n}}\n}}\n"
        );
        code = with.replacen(&declared, &own, 1);
        (found, indexes) = (true, true);
    }
    if !indexes {
        return found.then_some(code);
    }
    // With the other names from elsewhere, if there are any.
    let line = |start: &str| {
        if code.starts_with(start) { Some(0) } else { code.find(&format!("\n{start}")).map(|i| i + 1) }
    };
    match (line("use "), line("mod support;\n")) {
        (Some(at), _) => code.insert_str(at, IMPORT),
        (None, Some(at)) => code.insert_str(at + "mod support;\n".len(), &format!("\n{IMPORT}")),
        _ => code.insert_str(0, &format!("{IMPORT}\n")),
    }
    found.then_some(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_in_the_other() {
        let code = "world.units[world.units[self.0].target.0].hit(world.units[at].x, rows[self.0]);";
        let expected = "world.units[world.units[self].target].hit(world.units[at].x, rows[self.0]);";
        assert_eq!(by_id(code, "units"), (expected.to_string(), 2));
    }

    #[test]
    fn an_id_that_is_lent() {
        let code = "units.iter().filter(|id| world.units[id].at > world.units[id].to).count()";
        let lent: Vec<usize> = code.match_indices("[id]").map(|(i, _)| i + 1).collect();
        let bar = code.find("id|").expect("a parameter");
        assert_eq!(own_name(code, lent[0]..lent[0] + 2, &lent), Some((bar, true)));
        assert_eq!(own_name(code, lent[1]..lent[1] + 2, &lent), Some((bar, false)));
        // It is lent on where it is no index.
        let code = "units.iter().filter(|id| world.units[id].sees(id)).count()";
        let at = code.find("[id]").expect("an index") + 1;
        assert_eq!(own_name(code, at..at + 2, &[at]), None);
    }

    #[test]
    fn a_number() {
        let pool = Pool { name: "rows".into(), id: "RowId".into(), of: "Row".into() };
        let code = "#[derive(Clone, Copy)]\nstruct RowId(usize);\n\nfn new(world: &mut World) -> Option<RowId> {\n\
                    Some(RowId(world.rows.len() - 1))\n}\n";
        let expected = "type RowId = usize;\n\nfn new(world: &mut World) -> Option<RowId> {\n\
                        Some(world.rows.len() - 1)\n}\n";
        assert_eq!(indexed(code, &[pool]).as_deref(), Some(expected));
    }
}
