//! For work on the porter: why a number is no `usize`. `CENTRAL_SIZES` names a file that gets a line for
//! every place that holds a whole number: whether it is one, whether it can never be negative, how much
//! it is at most, and otherwise the first thing that it gets which can be.

use super::*;
use std::fmt::Write as _;

/// How a place lost the name of never being negative.
#[derive(Default)]
pub struct Told(Option<BTreeMap<Place, String>>);

impl Told {
    /// Something to note it in, if anybody wants to know.
    pub fn asked() -> Told {
        Told(std::env::var_os("CENTRAL_SIZES").map(|_| BTreeMap::new()))
    }

    pub fn lost(&mut self, p: &Place, by: impl FnOnce() -> String) {
        if let Some(all) = &mut self.0 {
            all.entry(p.clone()).or_insert_with(by);
        }
    }
}

fn said(f: &Flow) -> String {
    let at = |m: &MethodKey, e: &Expr| {
        let what = key(e).unwrap_or_else(|| format!("{:?}", e.kind).chars().take(160).collect());
        format!("{}.{}:{} {what}", m.0, m.1, e.line)
    };
    match f {
        Flow::Value(m, e) => at(m, e),
        Flow::Update(m, e) => format!("{} (a step)", at(m, e)),
        Flow::Down(m, from, to) => format!("{} down to {}", at(m, from), at(m, to)),
        Flow::Below(m, e) => format!("up to {}", at(m, e)),
        Flow::From(p) => format!("{p:?}"),
        Flow::Checked => "an index".into(),
        Flow::Unknown => "anything".into(),
    }
}

impl Find<'_> {
    /// What takes the name from `p` right now.
    pub fn reason(&self, p: &Place) -> String {
        self.flows[p].iter().find(|f| !self.stays_flow(f)).map_or_else(String::new, said)
    }

    pub fn write_told(&self) {
        let (Some(file), Some(lost)) = (std::env::var_os("CENTRAL_SIZES"), &self.told.0) else { return };
        let mut out = String::new();
        for (p, flows) in &self.flows {
            let kind = if self.known.size.contains(p) { "usize" } else { "int" };
            let most = match self.most.get(p).copied().unwrap_or(ANY) {
                ANY.. => "any".to_string(),
                most => most.to_string(),
            };
            let natural = self.known.natural.contains(p);
            _ = write!(out, "{kind} {p:?} natural={natural} most={most} free={}", self.free(p));
            if !natural {
                let unknown = || flows.iter().find(|f| matches!(f, Flow::Unknown)).map(said);
                _ = write!(out, " <- {}", lost.get(p).cloned().or_else(unknown).unwrap_or_default());
            }
            out.push('\n');
        }
        _ = std::fs::write(file, out);
    }
}
