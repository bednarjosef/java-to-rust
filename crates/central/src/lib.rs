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

mod construct;
mod dissolve;
mod failures;
mod fill;
mod generate;
mod grown;
mod infer;
pub mod ir;
mod layout;
mod oracle;
mod passed;
mod plan;
mod positions;
mod printing;
mod simplify;
mod specialize;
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
    let mut closed = specialize::close(&program)?;
    let mut facts = infer::infer(&closed);
    match unions::make(&closed, &facts) {
        Ok(None) => {}
        Ok(Some(with)) => {
            facts = infer::infer(&with);
            closed = with;
        }
        Err(errors) => facts.errors = errors,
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
    facts.positions = positions::find(&closed);
    facts.fixed = layout::fixed(&closed, &facts);
    oracle::settle(&program, &closed, &facts, options)
}
