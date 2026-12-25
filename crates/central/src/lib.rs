//! The central layer. A front end says what a program means, in Core ([`ir`]); this crate finds the
//! leanest Rust that means the same. It knows nothing of the language the program was written in.
//!
//! 1. [`specialize`] closes the program over what can run and makes its generics concrete.
//! 2. [`infer`] finds what each value can be.
//!    [`unions`] gives the places that hold values of unlike kinds a family of their own.
//!    [`passed`] drops the parameters that say nothing new.
//!    [`layout`] finds better homes for some of what the program keeps.
//! 3. [`plan`] chooses how each class and container is held.
//! 4. [`gen`](generate) writes Rust by the plan, and moves decisions that cannot hold.
//! 5. [`oracle`] has rustc check the result: what its borrow checker refuses is moved, too.
//!    Where objects would have to go to a pool, [`other`] first looks for another way to write the
//!    program: [`handed`] names an object by where it went, and [`elements`] by its position in a
//!    list. Then steps 3 to 5 begin again.

mod among;
mod construct;
mod elements;
mod failures;
mod fill;
mod generate;
mod grown;
mod handed;
mod infer;
pub mod ir;
mod layout;
mod oracle;
mod other;
mod passed;
mod plan;
mod positions;
mod printing;
mod simplify;
mod specialize;
mod still;
mod support;
mod there;
mod tidy;
mod touches;
mod trim;
mod unions;

use std::path::Path;

#[derive(Default, Clone)]
pub struct Options {
    /// Say on standard error what was decided and why.
    pub explain: bool,
    /// Do not ask rustc: the output may not compile.
    pub unchecked: bool,
}

/// A finished translation.
pub struct Output {
    pub name: String,
    pub main: String,
    /// The helpers that the program uses, if any.
    pub support: Option<String>,
    pub overflow_checks: bool,
}

impl Output {
    pub fn write(&self, directory: &Path) -> Result<(), String> {
        let src = directory.join("src");
        let fail = |e: std::io::Error| format!("{}: {e}", directory.display());
        std::fs::create_dir_all(&src).map_err(fail)?;
        std::fs::write(src.join("main.rs"), &self.main).map_err(fail)?;
        let support = src.join("support.rs");
        match &self.support {
            Some(text) => std::fs::write(support, text).map_err(fail)?,
            None if support.exists() => std::fs::remove_file(support).map_err(fail)?,
            None => {}
        }
        let checks = self.overflow_checks;
        let manifest = format!(
            "[package]\nname = \"{}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n\
             # Whole numbers {} at the end of their range, in every build, as in the program this was written from.\n\
             [profile.dev]\noverflow-checks = {checks}\n\n\
             [profile.release]\noverflow-checks = {checks}\nlto = true\ncodegen-units = 1\n\n[workspace]\n",
            self.name,
            if checks { "stop the program" } else { "wrap around" },
        );
        std::fs::write(directory.join("Cargo.toml"), manifest).map_err(fail)
    }
}

/// Translates a program in Core's JSON form.
pub fn translate(json: &str, options: &Options) -> Result<Output, String> {
    let mut program: ir::Program =
        serde_json::from_str(json).map_err(|e| format!("not a program in Core: {e}"))?;
    for (i, c) in program.classes.iter_mut().enumerate() {
        c.place = i as u32;
    }
    specialize::open(&mut program);
    let first = improved(specialize::close(&program)?)?;
    let mut tries = other::Tries::default();
    let mut closed = first.clone();
    loop {
        let mut facts = infer::infer(&closed);
        facts.positions = positions::find(&closed);
        facts.fixed = layout::fixed(&closed, &facts);
        let mut next = None;
        let done = oracle::settle(&program, &closed, &facts, options, &mut |family, methods| {
            next = tries.instead(&first, &closed, &facts, family, methods);
            next.is_some()
        });
        match (done, next) {
            (Ok(Some(done)), _) => return Ok(done),
            (_, Some(next)) => closed = next,
            // Rust may still take the program as it was.
            (Err(_), None) if tries.give_up() => closed = first.clone(),
            (Err(e), None) => return Err(e),
            (Ok(None), None) => unreachable!("another way was found"),
        }
    }
}

/// The program with a type for each place that holds values of unlike kinds, and with better homes
/// for some of what it keeps.
fn improved(mut closed: specialize::Closed) -> Result<specialize::Closed, String> {
    let mut facts = infer::infer(&closed);
    match unions::make(&closed, &facts) {
        Ok(None) => {}
        Ok(Some(with)) => {
            facts = infer::infer(&with);
            closed = with;
        }
        Err(errors) => facts.errors = errors,
    }
    let among = among::find(&closed);
    if facts.errors.is_empty() && !among.enums.is_empty() {
        let all = among::apart(&closed, &among)?;
        match unions::hold_constants(&all, &infer::infer(&all), &among) {
            Ok(with) => {
                facts = infer::infer(&with);
                closed = with;
            }
            Err(errors) => facts.errors = errors,
        }
    }
    for improve in [passed::improve, layout::improve] {
        if facts.errors.is_empty()
            && let Some(with) = improve(&closed, &facts)
        {
            facts = infer::infer(&with);
            closed = with;
        }
    }
    if !facts.errors.is_empty() {
        let mut errors = facts.errors.clone();
        errors.sort();
        errors.dedup();
        return Err(errors.join("\n"));
    }
    Ok(closed)
}
