//! The Java front end, which the crate carries with it. It is written in Java, because it uses
//! javac; it is compiled into the user's cache when it is first needed.

use crate::left::Place;
use crate::{Refusal, cache};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The front end's files, by their paths under `frontends/java`.
const FILES: &[(&str, &str)] = &include!(concat!(env!("OUT_DIR"), "/java.rs"));

/// The packages of javac's implementation that it uses.
const PACKAGES: [&str; 7] = ["api", "code", "comp", "main", "model", "tree", "util"];

/// What else the front end is told.
#[derive(Default)]
pub struct Settings {
    /// The class whose `main` starts the program; without it, the first that has one.
    pub main: Option<String>,
    pub classpath: Option<String>,
    pub processorpath: Option<String>,
    /// Refuse what has no counterpart, instead of leaving a marker for it.
    pub strict: bool,
}

/// The front end, ready to run.
pub struct Java {
    directory: PathBuf,
}

impl Java {
    pub fn installed() -> Result<Java, String> {
        let javac = std::env::var_os("PATH")
            .and_then(|path| std::env::split_paths(&path).map(|d| d.join("javac")).find(|f| f.is_file()))
            .and_then(|f| f.canonicalize().ok())
            .ok_or("there is no javac on PATH: reading Java takes a JDK, version 21 or newer")?;
        // Classes that one JDK compiled do not run on an older one.
        let mut key = DefaultHasher::new();
        (FILES, &javac, javac.metadata().and_then(|m| m.modified()).ok()).hash(&mut key);
        let cache = cache();
        let directory = cache.join(format!("front-end-{:016x}", key.finish()));
        if !directory.exists() {
            let part = cache.join(format!("front-end-{}", std::process::id()));
            let made = install(&part);
            // Another run can have been faster.
            let moved = made.is_ok() && std::fs::rename(&part, &directory).is_ok();
            if !moved {
                let _ = std::fs::remove_dir_all(&part);
            }
            made?;
        }
        Ok(Java { directory })
    }

    /// The program that the files and directories make up, in Core's JSON form.
    pub fn read(&self, paths: &[String], settings: &Settings) -> Result<String, Refusal> {
        let mut command = self.command();
        for (name, value) in [
            ("--main", &settings.main),
            ("--classpath", &settings.classpath),
            ("--processorpath", &settings.processorpath),
        ] {
            command.args(value.iter().flat_map(|v| [name, v]));
        }
        command.args(settings.strict.then_some("--strict"));
        let run = command.args(paths).stdin(Stdio::null()).output().map_err(|e| format!("java: {e}"))?;
        if run.status.success() {
            return String::from_utf8(run.stdout)
                .map_err(|e| Refusal::mistake(format!("the front end: {e}")));
        }
        let said = String::from_utf8_lossy(&run.stderr);
        let lines = said.lines().filter(|l| !l.is_empty() && !l.starts_with("Picked up ")).map(String::from);
        match run.status.code() {
            Some(1) => Err(Refusal::program(lines.map(Place::from).collect())),
            _ => Err(Refusal::mistake(lines.collect::<Vec<_>>().join("\n"))),
        }
    }

    /// What stands in the way of a program, counted, the most common first.
    pub fn survey(&self, paths: &[String], settings: &Settings) -> Result<String, Refusal> {
        let mut command = self.command();
        command.arg("--survey");
        command.args(settings.main.iter().flat_map(|m| ["--main", m]));
        command.args(settings.classpath.iter().flat_map(|c| ["--classpath", c]));
        let run = command.args(paths).stdin(Stdio::null()).output().map_err(|e| format!("java: {e}"))?;
        let said = String::from_utf8_lossy(&run.stderr);
        Ok(said.lines().filter(|l| !l.starts_with("Picked up ")).map(|l| format!("{l}\n")).collect())
    }

    /// The command that runs the front end, without what it is to read.
    fn command(&self) -> Command {
        let mut command = Command::new("java");
        // It is done before the slower compiler of the JVM would pay off. A long chain of calls is as
        // many levels deep.
        command
            .args(["-XX:TieredStopAtLevel=1", "-Xss64m"])
            .args(exports())
            .arg("-cp")
            .arg(self.directory.join("classes"));
        command.arg("JavaFrontend").arg("--library").arg(self.directory.join("library"));
        command
    }
}

fn exports() -> impl Iterator<Item = String> {
    PACKAGES
        .iter()
        .flat_map(|p| ["--add-exports".into(), format!("jdk.compiler/com.sun.tools.javac.{p}=ALL-UNNAMED")])
}

/// Writes the files into the directory, and compiles them there.
fn install(directory: &Path) -> Result<(), String> {
    let fail = |e: std::io::Error| format!("{}: {e}", directory.display());
    let mut sources = Vec::new();
    for (name, text) in FILES {
        let file = directory.join(name);
        std::fs::create_dir_all(file.parent().expect("it is in the directory")).map_err(fail)?;
        std::fs::write(&file, text).map_err(fail)?;
        if !name.starts_with("library/") {
            sources.push(file);
        }
    }
    let run = Command::new("javac")
        .args(exports())
        .args(["-nowarn", "-d"])
        .arg(directory.join("classes"))
        .args(&sources)
        .output()
        .map_err(|e| format!("javac: {e}"))?;
    if run.status.success() {
        return Ok(());
    }
    let version = Command::new("javac").arg("-version").output();
    let version = version.map(|v| String::from_utf8_lossy(&v.stdout).trim().to_string()).unwrap_or_default();
    let said = String::from_utf8_lossy(&run.stderr);
    let first = said.lines().find(|l| l.contains("error")).unwrap_or_default();
    Err(format!(
        "the JDK on PATH ({version}) does not compile the Java front end, which takes version 21 or newer: {first}"
    ))
}
