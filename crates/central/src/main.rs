//! `central PROGRAM.java --crate DIR`: turns a program into a Cargo project.

use central::java::{Java, Settings};
use central::{Options, Output, Refusal};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::sync::Mutex;

mod advice;

const USAGE: &str = "\
Usage: central [OPTIONS] PROGRAM.java|DIR|PROGRAM.json... [-- ARGUMENTS]

Turns a program into a Cargo project that does the same: Java files, directories with Java files,
or a program in Core's JSON form (`-` reads it from standard input). Without --crate and --run,
main.rs is printed.

  --crate DIR           write the project into DIR
  --run                 build the project and run it, with the arguments after `--`
  --main CLASS          the class whose main method starts the program; else the first with one
  --classpath PATH      where javac finds the libraries that the program names
  --processorpath PATH  run the annotation processors that are there
  --survey              only count what stands in the way of the program, the most common first
  --strict              refuse a program that has something without a counterpart, instead of
                        writing `todo!` there and listing what is left to do
  --one-file            keep all of a large program in one file
  --unchecked           do not have rustc check the result, which may not compile then
  --explain             say how the result came about, and where the translator itself fails
  --help                print this
";

/// The translation makes and drops a great many small texts.
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

/// What the command is asked to do.
#[derive(Default)]
struct Task {
    paths: Vec<String>,
    settings: Settings,
    options: Options,
    directory: Option<PathBuf>,
    survey: bool,
    run: bool,
    arguments: Vec<String>,
}

/// Where the translator itself failed, for the message about it.
static FAILED: Mutex<String> = Mutex::new(String::new());

fn main() -> ExitCode {
    let task = match Task::read(std::env::args().skip(1)) {
        Ok(Some(task)) => task,
        Ok(None) => {
            print!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Err(what) => {
            eprintln!("{what}\n`central --help` lists what there is");
            return ExitCode::from(2);
        }
    };
    if !task.options.explain {
        std::panic::set_hook(Box::new(|info| {
            let place = info.location().map(|l| format!(" ({}:{})", l.file(), l.line())).unwrap_or_default();
            let what = info.payload_as_str().unwrap_or("it stops").lines().next().unwrap_or_default();
            *FAILED.lock().unwrap_or_else(|e| e.into_inner()) = format!("{what}{place}");
        }));
    }
    // Programs with deep expressions take a deep stack.
    let done = std::thread::Builder::new().stack_size(1 << 28).spawn(move || task.perform());
    match done.map(|t| t.join()) {
        Ok(Ok(Ok(code))) => code,
        Ok(Ok(Err(refusal))) => {
            eprintln!("{}", advice::message(&refusal));
            ExitCode::FAILURE
        }
        _ => {
            // The message itself can fail, where nobody reads it any more, and says so there.
            let failed = std::mem::take(&mut *FAILED.lock().unwrap_or_else(|e| e.into_inner()));
            eprintln!("{}", advice::message(&Refusal::Mistake(failed, Vec::new())));
            ExitCode::FAILURE
        }
    }
}

impl Task {
    fn read(mut args: impl Iterator<Item = String>) -> Result<Option<Task>, String> {
        let mut task = Task::default();
        while let Some(arg) = args.next() {
            let mut value = || args.next().ok_or(format!("{arg} takes a value"));
            match arg.as_str() {
                "--crate" => task.directory = Some(value()?.into()),
                "--main" => task.settings.main = Some(value()?),
                "--classpath" => task.settings.classpath = Some(value()?),
                "--processorpath" => task.settings.processorpath = Some(value()?),
                "--run" => task.run = true,
                "--survey" => task.survey = true,
                "--explain" => task.options.explain = true,
                "--strict" => (task.options.strict, task.settings.strict) = (true, true),
                "--one-file" => task.options.one_file = true,
                "--unchecked" => task.options.unchecked = true,
                "--help" | "-h" => return Ok(None),
                "--" => task.arguments = args.by_ref().collect(),
                a if a.starts_with("--") => return Err(format!("there is no option {a}")),
                _ => task.paths.push(arg),
            }
        }
        if let Some(directory) = task.directory.as_ref().filter(|d| !central::can_write(d)) {
            return Err(format!("{} has a Cargo project that was not made here", directory.display()));
        }
        match task.paths.iter().find(|p| *p != "-" && !Path::new(p).exists()) {
            Some(path) => Err(format!("there is no {path}")),
            None if task.paths.is_empty() => Err("no program is given".into()),
            None => Ok(Some(task)),
        }
    }

    fn perform(self) -> Result<ExitCode, Refusal> {
        // For work on the porter: `CENTRAL_STEP=direct central main.rs` prints what that step makes of it.
        if let (Ok(step), [one]) = (std::env::var("CENTRAL_STEP"), &self.paths[..]) {
            let text = std::fs::read_to_string(one).map_err(|e| format!("{one}: {e}"))?;
            let support = std::fs::read_to_string(Path::new(one).with_file_name("support.rs")).ok();
            print!("{}", central::step(&step, &text, support.as_deref()).unwrap_or(text));
            return Ok(ExitCode::SUCCESS);
        }
        let core = match &self.paths[..] {
            [one] if one == "-" => std::io::read_to_string(std::io::stdin()).map_err(|e| e.to_string())?,
            [one] if one.ends_with(".json") => {
                std::fs::read_to_string(one).map_err(|e| format!("{one}: {e}"))?
            }
            paths if self.survey => {
                print!("{}", Java::installed()?.survey(paths, &self.settings)?);
                return Ok(ExitCode::SUCCESS);
            }
            paths => Java::installed()?.read(paths, &self.settings)?,
        };
        // On standard output there is one file.
        let one_file = self.options.one_file || self.directory.is_none() && !self.run;
        let output = central::translate(&core, &Options { one_file, ..self.options.clone() })?;
        if !output.open.is_empty() {
            eprint!("{}", advice::left(&output.open));
        }
        let directory = match &self.directory {
            Some(directory) => directory.clone(),
            None if self.run => central::cache().join("run").join(&output.name),
            None => {
                print!("{}", output.main);
                return Ok(ExitCode::SUCCESS);
            }
        };
        output.write(&directory)?;
        if self.directory.is_some() {
            self.summary(&output, &directory);
        }
        if self.run { self.run(&output.name, &directory) } else { Ok(ExitCode::SUCCESS) }
    }

    fn summary(&self, output: &Output, directory: &Path) {
        let whole: usize = output.code().map(|text| text.lines().count()).sum();
        let support = output.support.as_ref().map_or(0, |s| s.lines().count());
        let mut java = 0;
        for path in &self.paths {
            java += lines(Path::new(path));
        }
        let from = if java > 0 { format!("{java} lines of Java are now ") } else { String::new() };
        let own =
            if support > 0 { format!(", {support} of them its support library") } else { String::new() };
        eprintln!("{from}{} lines of Rust{own}, in {}", whole, directory.display());
        if !self.run {
            let manifest = directory.join("Cargo.toml");
            eprintln!("Run them with: cargo run --release --manifest-path {}", manifest.display());
        }
    }

    /// Builds and runs the project, and ends as the program does.
    fn run(&self, name: &str, directory: &Path) -> Result<ExitCode, Refusal> {
        let target = directory.join("target");
        let build = Command::new("cargo")
            .args(["build", "--release", "--quiet", "--manifest-path"])
            .arg(directory.join("Cargo.toml"))
            .arg("--target-dir")
            .arg(&target)
            .output()
            .map_err(|e| format!("cargo, which builds the program: {e}"))?;
        if !build.status.success() {
            return Err(Refusal::Mistake(
                String::from_utf8_lossy(&build.stderr).trim_end().to_string(),
                Vec::new(),
            ));
        }
        let program = target.join("release").join(name);
        let ended = Command::new(&program).args(&self.arguments).status();
        let ended = ended.map_err(|e| format!("{}: {e}", program.display()))?;
        Ok(ExitCode::from(ended.code().unwrap_or(1) as u8))
    }
}

/// How many lines the Java files at the path have.
fn lines(path: &Path) -> usize {
    if path.is_dir() {
        return std::fs::read_dir(path).into_iter().flatten().flatten().map(|e| lines(&e.path())).sum();
    }
    let mut text = Vec::new();
    match std::fs::File::open(path) {
        Ok(mut f) if path.extension().is_some_and(|e| e == "java") => {
            f.read_to_end(&mut text).map_or(0, |_| text.split(|b| *b == b'\n').count() - 1)
        }
        _ => 0,
    }
}
