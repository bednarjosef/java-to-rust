//! What a closure does with the elements of a list that it gets one by one: `|&n| n < 0` takes them
//! out of the loans itself, and `|job| job.deadline` reads a loan as well as a copy.

use super::Change;
use crate::generate::closing;

/// What gives each element to its closure as it is.
const EACH: [&str; 7] = ["all", "any", "filter_map", "find_map", "flat_map", "map", "position"];

const COPIED: &str = ".copied()";

fn is_name(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The closures that get copies of the elements, as ones that get loans of them.
pub fn lent(main: &str) -> Vec<Change> {
    let closures = main.match_indices(COPIED).filter_map(|(at, _)| one(main, at));
    closures.chain(main.match_indices("vec![").filter_map(|(at, _)| list(main, at))).collect()
}

/// A list that is only written down to go through it: an array does.
fn list(main: &str, at: usize) -> Option<Change> {
    let open = at + "vec!".len();
    let end = open + closing(&main[open..])?;
    let several = main[open..end].contains(',') && !main[open..end].contains(';');
    let walked = main[end + 1..].trim_start().starts_with(".into_iter()");
    (several && walked).then(|| Change(vec![(true, at, open, String::new())]))
}

fn one(main: &str, at: usize) -> Option<Change> {
    let from = at + COPIED.len();
    let next = main[from..].trim_start().strip_prefix('.')?;
    let (method, _) = next.split_once('(').filter(|(m, _)| EACH.contains(m))?;
    let open = main.len() - next.len() + method.len();
    let end = open + closing(&main[open..])?;
    let (name, _) = main[open..end].strip_prefix("(|")?.split_once('|')?;
    let start = open + 2;
    if name.is_empty() || !name.chars().all(is_name) {
        return None;
    }
    let body = start + name.len() + 1;
    let mut change = vec![(true, at, from, String::new())];
    let mut loans = Vec::new();
    let (mut fields, mut all) = (0, 0);
    for (i, _) in main[body..end].match_indices(name) {
        let (before, after) = (&main[..body + i], &main[body + i + name.len()..]);
        if before.ends_with(is_name)
            || after.starts_with(is_name)
            || before.ends_with('.') && !before.ends_with("..")
        {
            continue;
        }
        all += 1;
        let field = after.strip_prefix('.').map(|f| f.trim_start_matches(is_name));
        fields += usize::from(field.is_some_and(|rest| !rest.starts_with('(') && !rest.starts_with("::")));
        if before.ends_with('&') && !before.ends_with("&&") && after.starts_with([')', ',']) {
            loans.push((true, body + i - 1, body + i, String::new()));
        }
    }
    if all == 0 {
        return None;
    }
    if loans.len() == all {
        change.extend(loans);
    } else if fields < all {
        change.push((true, start, start, "&".into()));
    }
    Some(Change(change))
}
