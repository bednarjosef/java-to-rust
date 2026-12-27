//! The constructors of a type whose objects are of several kinds. Where they fill in the same fields,
//! they are one, which is told the kind; what depends on nothing but the kind is in a table:
//! `let (weight, rate) = match kind { VehicleKind::Van => (1400, 0.05), .. };`.

use super::expr::mentions;
use super::given::{closing, split};
use crate::trim::end_of;

/// A function that makes an object, and does no more than that with what it is given.
struct Maker {
    /// Where the function is in the program.
    at: (usize, usize),
    name: String,
    /// The parameters, with their types.
    params: Vec<(String, String)>,
    /// What comes before the object, such as `world.vehicles.push(`.
    before: String,
    /// The object's kind, and what is in the other fields.
    kind: String,
    fields: Vec<(String, String)>,
    /// What comes after the object, as in the others, and what this one does with it then.
    after: String,
    more: Option<String>,
}

fn is_name(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|c| c.is_alphanumeric() || c == '_')
}

/// Whether the value is the same wherever it stands.
fn is_constant(value: &str) -> bool {
    let mut words = Vec::new();
    let mut chars = value.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        match c {
            '"' => {
                while let Some((_, c)) = chars.next() {
                    match c {
                        '\\' => drop(chars.next()),
                        '"' => break,
                        _ => {}
                    }
                }
            }
            '\'' => return false,
            '|' | '?' | '&' => return false,
            c if c.is_alphanumeric() || c == '_' => {
                let mut end = i + c.len_utf8();
                while let Some((j, c)) = chars.next_if(|(_, c)| c.is_alphanumeric() || *c == '_') {
                    end = j + c.len_utf8();
                }
                words.push(&value[i..end]);
            }
            _ => {}
        }
    }
    words.iter().all(|w| {
        w.starts_with(|c: char| c.is_ascii_digit() || c.is_uppercase())
            || matches!(*w, "true" | "false" | "to_string" | "new")
    })
}

fn is_plain(maker: &Maker, value: &str) -> bool {
    maker.params.iter().any(|(p, _)| p == value)
}

/// Reads the function that starts at `at` as one that makes an object of the type.
fn maker(code: &str, at: usize, of: &str) -> Option<Maker> {
    let end = end_of(code, at);
    let text = code[at..end].trim_end();
    let (name, rest) = text.strip_prefix("fn ")?.split_once('(')?;
    if !name.starts_with("new") || !is_name(name) {
        return None;
    }
    let open = text.len() - rest.len() - 1;
    let close = open + closing(&text[open..])?;
    let mut params = Vec::new();
    for p in split(&text[open + 1..close])? {
        let (name, ty) = p.split_once(": ")?;
        if !is_name(name) {
            return None;
        }
        params.push((name.to_string(), ty.to_string()));
    }
    let (ret, body) = text[close + 1..].split_once(" {\n")?;
    let body = body.strip_suffix('}')?;
    let start = body.find(&format!("{of} {{ kind: "))?;
    let brace = start + of.len() + 1;
    let ended = brace + closing(&body[brace..])?;
    let parts = split(&body[brace + 1..ended])?;
    let mut fields = Vec::new();
    for part in &parts[1..] {
        let (field, value) = part.split_once(": ").unwrap_or((part, part));
        if !is_name(field) {
            return None;
        }
        fields.push((field.to_string(), value.to_string()));
    }
    let kind = parts[0].strip_prefix("kind: ")?;
    if !kind.starts_with(&format!("{of}Kind::")) {
        return None;
    }
    let before = format!("{ret}\n{}", &body[..start]);
    let (mut after, mut more) = (body[ended + 1..].to_string(), None);
    if let Some(rest) = after.strip_prefix(");\nlet this = ") {
        let (id, rest) = rest.split_once(";\n")?;
        more = Some(rest.to_string());
        after = format!(");\n{id}\n");
    }
    Some(Maker {
        at: (at, end),
        name: name.to_string(),
        params,
        before,
        kind: kind.to_string(),
        fields,
        after,
        more,
    })
}

/// What the constructors give a field.
enum Field {
    /// The same, from the same parameters.
    Same(String),
    /// What the caller says, or what is the same for all of the kind.
    Param(String),
    /// What depends on the kind.
    Column,
}

/// The program with the constructors of the type made one.
fn one(code: &str, of: &str) -> Option<String> {
    if code.contains(&format!("{of}::new(")) {
        return None;
    }
    let starts = code.match_indices("fn new").filter(|(i, _)| *i == 0 || code[..*i].ends_with(['\n', ' ']));
    let mut makers: Vec<Maker> = starts.filter_map(|(i, _)| maker(code, i, of)).collect();
    let first = makers.first()?;
    let (before, after) = (first.before.clone(), first.after.clone());
    makers.retain(|m| m.before == before && m.after == after);
    if makers.len() < 2 || makers.iter().any(|m| m.params.iter().any(|(p, _)| p == "kind")) {
        return None;
    }
    let first = &makers[0];
    let (ret, before) = before.split_once('\n')?;
    // What each field is given, in the order of the first constructor.
    let value = |m: &Maker, f: &str| m.fields.iter().find(|x| x.0 == f).map(|x| x.1.clone());
    let mut fields: Vec<(String, Field)> = Vec::new();
    let mut table: Vec<(String, Vec<String>)> = Vec::new();
    // The parameters of all, after one another as in each of them.
    let mut params: Vec<(String, String)> = Vec::new();
    for (f, given) in &first.fields {
        let values: Option<Vec<String>> = makers.iter().map(|m| value(m, f)).collect();
        let values = values?;
        let field = if values.iter().all(|v| v == given) && !is_plain(first, given) {
            Field::Same(given.clone())
        } else if let Some(m) = makers.iter().zip(&values).find(|(m, v)| is_plain(m, v)) {
            let fine = makers.iter().zip(&values).all(|(m, v)| is_plain(m, v) || is_constant(v));
            let same = makers.iter().zip(&values).all(|(o, v)| v == m.1 || !is_plain(o, v));
            if !fine {
                return None;
            }
            Field::Param(if same { m.1.clone() } else { f.clone() })
        } else if values.iter().all(|v| is_constant(v)) {
            // One that is like another is said once.
            if let Some((other, _)) = table.iter().find(|(_, v)| *v == values) {
                Field::Same(other.clone())
            } else {
                table.push((f.clone(), values));
                Field::Column
            }
        } else {
            return None;
        };
        fields.push((f.clone(), field));
    }
    if makers.iter().any(|m| m.fields.len() != fields.len()) {
        return None;
    }
    // The same end for all goes behind the table: `label.to_string()`.
    for (name, values) in &mut table {
        if values.iter().all(|v| v.starts_with('"') && v.ends_with(".to_string()")) {
            for v in values.iter_mut() {
                v.truncate(v.len() - ".to_string()".len());
            }
            for (_, f) in &mut fields {
                match f {
                    Field::Same(other) if other == name => *other = format!("{name}.to_string()"),
                    _ => {}
                }
            }
            let (_, f) = fields.iter_mut().find(|(f, _)| f == name)?;
            *f = Field::Same(format!("{name}.to_string()"));
        }
    }
    // What a constructor calls the one that the merged one calls `p`.
    let own = |m: &Maker, p: &str| -> Option<String> {
        for (f, field) in &fields {
            if matches!(field, Field::Param(n) if n == p) {
                return value(m, f);
            }
        }
        m.params.iter().any(|(n, _)| n == p).then(|| p.to_string())
    };
    for m in &makers {
        let mut last = 0;
        for (p, ty) in &m.params {
            let uses = |text: &str| usize::from(mentions(text, p));
            let whole: usize = m.fields.iter().map(|(_, v)| uses(v)).sum();
            if uses(&m.kind) > 0 {
                if whole > 0 || uses(before) > 0 {
                    return None;
                }
                continue;
            }
            let by_name = m.fields.iter().any(|(_, v)| v != p && mentions(v, p)) || uses(before) > 0;
            let given = fields.iter().find_map(|(f, field)| match field {
                Field::Param(n) if value(m, f).as_deref() == Some(p) => Some(n.clone()),
                _ => None,
            });
            let named = match given {
                Some(n) if n == *p => n,
                Some(n) if !by_name && whole == 1 => n,
                None if by_name || uses(&after) > 0 => p.clone(),
                _ => return None,
            };
            match params.iter().position(|(n, _)| *n == named) {
                Some(i) if params[i].1 != *ty => return None,
                Some(i) => last = i + 1,
                None => {
                    params.insert(last, (named, ty.clone()));
                    last += 1;
                }
            }
        }
    }
    // Nothing in the function has two meanings.
    let columns: Vec<String> = table.iter().map(|t| t.0.clone()).collect();
    let taken = |n: &str| params.iter().any(|(p, _)| p == n) || mentions(before, n);
    if columns.iter().any(|c| taken(c))
        || taken("kind")
        || params.iter().any(|(p, _)| p == "world") != before.contains("world.")
    {
        return None;
    }
    // The world comes last.
    if let Some(i) = params.iter().position(|(p, _)| p == "world") {
        let world = params.remove(i);
        params.push(world);
    }
    let mut text = String::new();
    if !table.is_empty() {
        // The kinds of the type, each with a line of the table.
        let declared = code.find(&format!("enum {of}Kind {{"))?;
        let open = declared + format!("enum {of}Kind ").len();
        let all = split(&code[open + 1..open + closing(&code[open..])?])?;
        let all: Vec<&str> = all.iter().map(|v| v.split([' ', '{', '(']).next().unwrap_or(v)).collect();
        let mut rows: Vec<(Vec<String>, String)> = Vec::new();
        let mut known = Vec::new();
        for (i, m) in makers.iter().enumerate() {
            let short = m.kind.split(" {").next()?;
            let bare = short.rsplit("::").next()?;
            let row: Vec<&str> = table.iter().map(|(_, v)| v[i].as_str()).collect();
            let row = if row.len() == 1 { row[0].to_string() } else { format!("({})", row.join(", ")) };
            let kind = if m.kind == short { short.to_string() } else { format!("{short} {{ .. }}") };
            if known.contains(&bare) {
                // Made in two ways, which are the same but for the caller's part.
                if !rows.iter().any(|(k, r)| k.contains(&kind) && *r == row) {
                    return None;
                }
                continue;
            }
            known.push(bare);
            match rows.iter_mut().find(|(_, r)| *r == row) {
                Some((kinds, _)) => kinds.push(kind),
                None => rows.push((vec![kind], row)),
            }
        }
        if all.iter().any(|k| !known.contains(k)) {
            return None;
        }
        let names = if columns.len() == 1 { columns[0].clone() } else { format!("({})", columns.join(", ")) };
        text.push_str(&format!("let {names} = match kind {{\n"));
        for (kinds, row) in rows {
            text.push_str(&format!("{} => {row},\n", kinds.join(" | ")));
        }
        text.push_str("};\n");
    }
    let filled: Vec<String> = fields
        .iter()
        .map(|(f, field)| match field {
            Field::Same(v) | Field::Param(v) if v != f => format!("{f}: {v}"),
            _ => f.clone(),
        })
        .collect();
    let list: Vec<String> = params.iter().map(|(p, ty)| format!("{p}: {ty}")).collect();
    let list = [vec![format!("kind: {of}Kind")], list].concat().join(", ");
    let filled = [vec!["kind".to_string()], filled].concat().join(", ");
    text = format!("fn new({list}){ret} {{\n{text}{before}{of} {{ {filled} }}{after}}}\n");
    // Those that do more keep their names, and call it.
    let call = |m: &Maker, args: &dyn Fn(&str) -> Option<String>| -> Option<String> {
        let mut kind = m.kind.clone();
        for (p, _) in &m.params {
            if mentions(&kind, p) {
                kind = put(&kind, p, &args(p)?);
            }
        }
        let mut given = vec![kind];
        for (p, _) in &params {
            let own = own(m, p)?;
            given.push(if is_plain(m, &own) { args(&own)? } else { own });
        }
        Some(format!("{of}::new({})", given.join(", ")))
    };
    let mut gone = 0;
    let mut out = code.to_string();
    for (i, m) in makers.iter().enumerate().rev() {
        let mut instead = String::new();
        if let Some(more) = &m.more {
            let list: Vec<String> = m.params.iter().map(|(p, ty)| format!("{p}: {ty}")).collect();
            let made = call(m, &|p| Some(p.to_string()))?;
            instead = format!("fn {}({}){ret} {{\nlet this = {made};\n{more}}}\n", m.name, list.join(", "));
        }
        gone += (m.at.1 - m.at.0).saturating_sub(instead.len());
        if i == 0 {
            instead = format!("{text}\n{instead}");
        }
        out.replace_range(m.at.0..m.at.1, &instead);
    }
    if text.len() >= gone {
        return None;
    }
    // From the last to the first: the calls within the arguments of others are written first.
    let mut from = out.len();
    while let Some(at) = out[..from].rfind(&format!("{of}::new_")) {
        from = at;
        let called = at + of.len() + 2;
        let end = called + out[called..].find(|c: char| !(c.is_alphanumeric() || c == '_'))?;
        let Some(m) = makers.iter().find(|m| m.name == out[called..end]) else { continue };
        if m.more.is_some() {
            continue;
        }
        if !out[end..].starts_with('(') {
            return None;
        }
        let close = end + closing(&out[end..])?;
        let args = split(&out[end + 1..close])?;
        if args.len() != m.params.len() {
            return None;
        }
        let arg = |p: &str| m.params.iter().position(|(n, _)| n == p).map(|i| args[i].to_string());
        let call = call(m, &arg)?;
        out.replace_range(at..=close, &call);
    }
    Some(out)
}

/// The value of a kind, `Kind::Truck { trailers, wheels: n }`, with `value` for the parameter.
fn put(kind: &str, param: &str, value: &str) -> String {
    let mut out = kind.to_string();
    let is_name = |c: char| c.is_alphanumeric() || c == '_';
    let places: Vec<usize> = kind.match_indices(param).map(|(i, _)| i).collect();
    for i in places.into_iter().rev() {
        let end = i + param.len();
        if kind[..i].ends_with(is_name) || kind[end..].starts_with(is_name) || kind[end..].starts_with(": ") {
            continue;
        }
        let short = kind[..i].ends_with(['{', ',', ' ']) && !kind[..i].ends_with(": ");
        let short = short && kind[end..].trim_start().starts_with([',', '}']);
        let value = if short && value != param { format!("{param}: {value}") } else { value.to_string() };
        out.replace_range(i..end, &value);
    }
    out
}

/// The program with one constructor for each type whose constructors are alike.
pub fn merged(program: &str) -> Option<String> {
    let mut code = program.to_string();
    let mut found = false;
    let mut types = Vec::new();
    for (i, _) in program.match_indices("enum ") {
        let name: String = program[i + 5..].chars().take_while(|c| c.is_alphanumeric()).collect();
        if let Some(of) = name.strip_suffix("Kind").filter(|n| !n.is_empty()) {
            types.push(of.to_string());
        }
    }
    for of in types {
        if let Some(less) = one(&code, &of) {
            code = less;
            found = true;
        }
    }
    found.then_some(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: &str = "enum VehicleKind { Van, Cart { load: i32 }, Trailer }\n\nimpl Vehicle {\n";

    #[test]
    fn a_table() {
        let code = format!(
            "{START}fn new_van(id: i32) -> Vehicle {{\nVehicle {{ kind: VehicleKind::Van, id, name: \"Van\", \
             weight: 1400, limit: 1400, driver: None }}\n}}\n\
             fn new_cart(id: i32, load: i32) -> Vehicle {{\nVehicle {{ kind: VehicleKind::Cart {{ load }}, id, \
             name: \"Cart\", weight: 80, limit: 80, driver: None }}\n}}\n\
             fn new_trailer(id: i32, name: &'static str) -> Vehicle {{\nVehicle {{ kind: VehicleKind::Trailer, id, name, \
             weight: 80, limit: 80, driver: None }}\n}}\n}}\n\
             fn main() {{\nadd(Vehicle::new_van(1), Vehicle::new_cart(f(2), 3), Vehicle::new_trailer(4, \"a\"));\n}}\n"
        );
        let expected = format!(
            "{START}fn new(kind: VehicleKind, id: i32, name: &'static str) -> Vehicle {{\n\
             let weight = match kind {{\nVehicleKind::Van => 1400,\n\
             VehicleKind::Cart {{ .. }} | VehicleKind::Trailer => 80,\n}};\n\
             Vehicle {{ kind, id, name, weight, limit: weight, driver: None }}\n}}\n\n}}\n\
             fn main() {{\nadd(Vehicle::new(VehicleKind::Van, 1, \"Van\"), \
             Vehicle::new(VehicleKind::Cart {{ load: 3 }}, f(2), \"Cart\"), \
             Vehicle::new(VehicleKind::Trailer, 4, \"a\"));\n}}\n"
        );
        assert_eq!(merged(&code), Some(expected));
    }

    #[test]
    fn one_that_does_more() {
        let make = |name: &str, weight: i32, end: &str| {
            format!(
                "fn new_{}(x: f64, world: &mut World) -> VehicleId {{\nworld.vehicles.push(Vehicle {{ kind: \
                 VehicleKind::{name}, x, weight: {weight}, driver: None, name: \"{name}\" }});\n{end}\n}}\n",
                name.to_lowercase()
            )
        };
        let id = "VehicleId(world.vehicles.len() - 1)";
        let code = format!(
            "enum VehicleKind {{ Van, Trailer, Barge }}\n\n{}{}{}",
            make("Van", 9, &format!("let this = {id};\nthis.start(world);\nthis")),
            make("Trailer", 8, id),
            make("Barge", 7, id)
        );
        let merged = merged(&code).unwrap();
        assert!(merged.contains(
            "fn new_van(x: f64, world: &mut World) -> VehicleId {\nlet this = Vehicle::new(VehicleKind::Van, x, \
             world);\nthis.start(world);\nthis\n}\n"
        ));
        assert!(merged.contains("VehicleKind::Barge => (7, \"Barge\"),\n"));
    }

    #[test]
    fn other_fields() {
        let code = format!(
            "{START}fn new_van(id: i32) -> Vehicle {{\nVehicle {{ kind: VehicleKind::Van, id: id * 2 }}\n}}\n\
             fn new_trailer(id: i32) -> Vehicle {{\nVehicle {{ kind: VehicleKind::Trailer, id }}\n}}\n}}\n"
        );
        assert_eq!(merged(&code), None);
    }
}
