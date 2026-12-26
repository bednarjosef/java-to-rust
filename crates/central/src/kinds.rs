//! Values of a library's own types: a JSON document, a path. Core names the type by a word that is
//! no language's (`{"Lib": "Json"}`), and this table says which of Rust's types that is. Such a
//! value never changes where another name can see it, so that it can be lent, and copied where
//! something else keeps it.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

pub struct Kind {
    /// Core's word for it.
    name: &'static str,
    /// A value of its own.
    pub owned: &'static str,
    /// What a loan leads to: `&Path`.
    pub lent: &'static str,
    /// How a loan becomes a value of its own.
    pub to_owned: &'static str,
    /// What the values have besides being equal or not.
    pub traits: &'static [&'static str],
}

const KINDS: [Kind; 12] = [
    Kind { name: "Args", owned: "Args", lent: "Args", to_owned: "clone", traits: &[] },
    Kind { name: "Json", owned: "Value", lent: "Value", to_owned: "clone", traits: &[] },
    Kind { name: "Big", owned: "BigInt", lent: "BigInt", to_owned: "clone", traits: &["Ord", "Hash"] },
    Kind { name: "Uuid", owned: "Uuid", lent: "Uuid", to_owned: "clone", traits: &["Ord", "Hash"] },
    Kind { name: "Pattern", owned: "Regex", lent: "Regex", to_owned: "clone", traits: &[] },
    Kind { name: "Found", owned: "Match<'_>", lent: "Match<'_>", to_owned: "clone", traits: &[] },
    Kind { name: "Captures", owned: "Captures<'_>", lent: "Captures<'_>", to_owned: "clone", traits: &[] },
    Kind { name: "Path", owned: "PathBuf", lent: "Path", to_owned: "to_path_buf", traits: &["Ord", "Hash"] },
    Kind { name: "AtomicI32", owned: "AtomicI32", lent: "AtomicI32", to_owned: "clone", traits: &[] },
    Kind { name: "AtomicI64", owned: "AtomicI64", lent: "AtomicI64", to_owned: "clone", traits: &[] },
    Kind { name: "Condvar", owned: "Condvar", lent: "Condvar", to_owned: "clone", traits: &[] },
    Kind { name: "AtomicBool", owned: "AtomicBool", lent: "AtomicBool", to_owned: "clone", traits: &[] },
];

pub fn kind(name: &str) -> Option<&'static Kind> {
    KINDS.iter().find(|k| k.name == name)
}

/// Whether the type is that of a number that several threads share and change.
pub fn is_atomic(name: &str) -> bool {
    name.starts_with("Atomic")
}

/// The crates that the text of a program names, as its `Cargo.toml` asks for them.
pub fn crates(text: &str) -> Vec<(&'static str, &'static str)> {
    let mut out = Vec::new();
    // The support file has it for these.
    let kept = ["EqualMap<", "EqualMap::", "EqualSet<", "EqualSet::"];
    if text.contains("use indexmap::") || kept.iter().any(|w| text.contains(w)) {
        out.push(("indexmap", "\"2\""));
    }
    if text.contains("fancy_regex::") {
        out.push(("fancy-regex", "\"0.18\""));
    } else if text.contains("regex::") {
        out.push(("regex", "\"1\""));
    }
    if text.contains("use clap::") {
        out.push(("clap", "{ version = \"4\", features = [\"derive\"] }"));
    }
    if text.contains("use itertools::") {
        out.push(("itertools", "\"0.14\""));
    }
    if text.contains("use rustc_hash::") {
        out.push(("rustc-hash", "\"2\""));
    }
    if text.contains("serde_json::") {
        // Objects keep the order of their names, as they do where most programs come from.
        out.push(("serde_json", "{ version = \"1\", features = [\"preserve_order\"] }"));
    }
    if text.contains("use uuid::") {
        let random = if text.contains("Uuid::new_v4()") {
            "{ version = \"1\", features = [\"v4\"] }"
        } else {
            "\"1\""
        };
        out.push(("uuid", random));
    }
    // What finds one by its name asks for them all.
    let digests = |of: &str| text.contains(&format!("use {of}::")) || text.contains("digest_by(");
    for (name, of) in [("sha2", "sha2"), ("sha1", "sha1"), ("md-5", "md5")] {
        if digests(of) {
            out.push((name, "\"0.10\""));
        }
    }
    if text.contains("num_bigint::") {
        out.push(("num-bigint", "\"0.4\""));
    }
    if text.contains("num_integer::") {
        out.push(("num-integer", "\"0.1\""));
    }
    if text.contains("num_traits::") {
        out.push(("num-traits", "\"0.2\""));
    }
    if text.contains("use unicode_normalization::") {
        out.push(("unicode-normalization", "\"0.1\""));
    }
    if text.contains("rayon::") {
        out.push(("rayon", "\"1\""));
    }
    out
}

/// What rustc needs to know about the crates that the text names, which are built once and kept.
pub fn externs(text: &str) -> Result<Vec<String>, String> {
    static BUILT: Mutex<BTreeMap<String, Result<Vec<String>, String>>> = Mutex::new(BTreeMap::new());
    let used = crates(text);
    if used.is_empty() {
        return Ok(Vec::new());
    }
    let names: Vec<&str> = used.iter().map(|c| c.0).collect();
    let mut all = BUILT.lock().map_err(|e| e.to_string())?;
    all.entry(names.join("+")).or_insert_with_key(|name| built(&used, name)).clone()
}

fn built(crates: &[(&str, &str)], name: &str) -> Result<Vec<String>, String> {
    let home = std::env::var_os("HOME").map_or_else(std::env::temp_dir, PathBuf::from);
    let directory = home.join(".cache/java-to-rust/crates").join(name);
    let fail = |e: std::io::Error| format!("{}: {e}", directory.display());
    std::fs::create_dir_all(directory.join("src")).map_err(fail)?;
    let lines: String = crates.iter().map(|(name, version)| format!("{name} = {version}\n")).collect();
    let manifest = format!(
        "[package]\nname = \"crates\"\nversion = \"0.0.0\"\nedition = \"2024\"\n\n[dependencies]\n{lines}\n[workspace]\n"
    );
    let file = directory.join("Cargo.toml");
    if std::fs::read_to_string(&file).ok().as_deref() != Some(&manifest) {
        std::fs::write(directory.join("src/lib.rs"), "").map_err(fail)?;
        std::fs::write(&file, manifest).map_err(fail)?;
    }
    let run = Command::new("cargo")
        .args(["build", "--quiet", "--message-format=json"])
        .current_dir(&directory)
        .output()
        .map_err(|e| format!("cargo, which builds the crates that the program uses: {e}"))?;
    if !run.status.success() {
        return Err(format!("cargo failed: {}", String::from_utf8_lossy(&run.stderr)));
    }
    // Cargo may keep each crate in a directory of its own, so rustc is told of all of them.
    let mut out = Vec::new();
    let mut places = BTreeSet::new();
    for line in String::from_utf8_lossy(&run.stdout).lines() {
        let Ok(message) = serde_json::from_str::<serde_json::Value>(line) else { continue };
        let name = message["target"]["name"].as_str().unwrap_or_default();
        // The package `md-5` makes the crate `md5`.
        let package = message["package_id"].as_str().unwrap_or_default();
        let ours = crates.iter().any(|c| package.contains(&format!("#{}@", c.0)));
        for file in message["filenames"].as_array().into_iter().flatten().filter_map(|f| f.as_str()) {
            places.extend(Path::new(file).parent().map(Path::to_path_buf));
            if ours && file.ends_with(".rlib") {
                out.extend(["--extern".to_string(), format!("{name}={file}")]);
            }
        }
    }
    for place in places {
        out.extend(["-L".to_string(), format!("dependency={}", place.display())]);
    }
    Ok(out)
}
