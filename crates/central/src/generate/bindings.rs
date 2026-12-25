//! A function that only reads the world names each object of a pool that it reads more than once:
//! `let this = &world.units[self];`. Nothing changes the object while the function runs.

use super::expr::mentions;

/// The body of a function that takes `world: &World`, with names for the objects that it reads by
/// the places in `params` and by `self`.
pub fn named(mut body: String, on_place: bool, params: &[(String, String)]) -> String {
    let mut lets = String::new();
    if on_place
        && let Some(object) = read_by(&body, "self")
        && !mentions(&body, "this")
    {
        body = body.replace(&object, "this");
        lets.push_str(&format!("let this = &{object};\n"));
    }
    for (name, ty) in params {
        let null = ty.starts_with("Option<Id<");
        if !null && !ty.starts_with("Id<") {
            continue;
        }
        let place = if null { format!("{name}.unwrap()") } else { name.clone() };
        let Some(object) = read_by(&body, &place) else { continue };
        // The object takes the name of its place, which nothing else then needs.
        if mentions(&body.replace(&object, ""), name) || null && !surely_first(&body, &object) {
            continue;
        }
        body = body.replace(&object, name);
        lets.push_str(&format!("let {name} = &{object};\n"));
    }
    format!("{lets}{body}")
}

/// `world.units[place]`, where the body reads fields of it more than once and does nothing else
/// with it.
fn read_by(body: &str, place: &str) -> Option<String> {
    let end = format!("[{place}]");
    let at = body.find(&end)?;
    let start = body[..at].rfind("world.")?;
    let pool = &body[start + 6..at];
    if !pool.chars().all(|c| c.is_alphanumeric() || c == '_') {
        return None;
    }
    let object = format!("world.{pool}{end}");
    let fields = body.matches(&format!("{object}.")).count();
    (fields > 1 && body.matches(&object).count() == fields).then_some(object)
}

/// Whether the body reads the object before it does or decides anything.
fn surely_first(body: &str, object: &str) -> bool {
    let before = &body[..body.find(object).unwrap_or(0)];
    let calls = before.char_indices().any(|(i, c)| {
        c == '(' && before[..i].ends_with(|c: char| c.is_alphanumeric() || c == '_' || c == '!')
    });
    !calls && !before.contains(['{', ';', '|', '?', '[']) && !before.contains("&&")
}
