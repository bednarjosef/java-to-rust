//! The long arms of the long functions of an accepted program become functions of their own, which rustc
//! has to accept as well: it says the types of what they are given, and after that what is wrong.

use super::{Complaint, Draft, Of, Oracle};
use crate::Refusal;
use crate::generate::Written;
use crate::generate::apart::{self, Part};
use hashbrown::HashSet;

/// How often rustc is asked what is wrong.
const TRIES: usize = 12;

impl Oracle<'_> {
    /// The program with these functions, but for those that rustc has something against.
    pub(super) fn apart(&self, main: String, support: &Option<String>) -> Result<String, Refusal> {
        let mut parts = apart::parts(&main);
        if let Some(asked) = apart::asked(&main, &parts) {
            let said = self.checker.types(&asked, support)?;
            parts = apart::answered(&main, &asked, parts, &said);
        }
        let mut refused = HashSet::new();
        for _ in 0..TRIES {
            let Some(new) = apart::apart(&main, &parts, &refused) else { break };
            let written = Written { main: new, ..Written::default() };
            let draft = Draft { written, support: support.clone(), ..Draft::default() };
            let checked = self.checker.check(&[&draft], Of::Errors)?.pop().expect("one for the draft");
            if checked.errors.is_empty() {
                return Ok(draft.written.main);
            }
            let mut better = false;
            let mut wrong = HashSet::new();
            for e in &checked.errors {
                self.say(|| format!("no function of its own: {}", e.rendered));
                let places: Vec<usize> = e.about.iter().chain(&e.spans).map(|p| p.0).collect();
                let these = apart::against(&draft.written.main, &parts, &places);
                for p in parts.iter_mut().filter(|p| these.contains(&p.key())) {
                    better |= settles(p, e);
                }
                wrong.extend(these);
            }
            if better {
                continue;
            }
            if wrong.is_empty() {
                break;
            }
            for p in parts.iter_mut().filter(|p| wrong.contains(&p.key())) {
                if !p.keep_references() {
                    refused.insert(p.key());
                }
            }
        }
        Ok(main)
    }
}

/// Whether the function can be given something in another way that settles what is wrong.
fn settles(part: &mut Part, e: &Complaint) -> bool {
    let changes = e.message.strip_prefix("cannot borrow `*").and_then(|m| m.split_once("` as mutable"));
    match changes {
        Some((name, _)) => part.changes(name),
        None => {
            let lifetimes = ["borrowed data escapes", "lifetime may not live long enough"];
            lifetimes.iter().any(|says| e.message.starts_with(says)) && part.outlasts()
        }
    }
}
