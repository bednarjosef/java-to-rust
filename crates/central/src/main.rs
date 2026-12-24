//! `central [CORE.json] --crate DIR`: turns a program in Core into a Cargo project.

use std::io::Read;
use std::process::ExitCode;

fn main() -> ExitCode {
    let result = std::thread::Builder::new().stack_size(1 << 28).spawn(run).map(|t| t.join());
    match result {
        Ok(Ok(Ok(()))) => ExitCode::SUCCESS,
        Ok(Ok(Err(message))) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
        _ => ExitCode::FAILURE,
    }
}

fn run() -> Result<(), String> {
    let mut input = None;
    let mut directory = None;
    let mut options = central::Options::default();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--crate" => directory = args.next(),
            "--explain" => options.explain = true,
            "--unchecked" => options.unchecked = true,
            _ => input = Some(arg),
        }
    }
    let text = match &input {
        Some(path) => std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?,
        None => {
            let mut text = String::new();
            std::io::stdin().read_to_string(&mut text).map_err(|e| e.to_string())?;
            text
        }
    };
    let output = central::translate(&text, &options)?;
    match directory {
        Some(d) => output.write(std::path::Path::new(&d)),
        None => {
            print!("{}", output.main);
            Ok(())
        }
    }
}
