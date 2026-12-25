//! Puts the sources of the Java front end into the crate, so that the command runs wherever it is
//! copied or installed. `java.rs` compiles them when it first needs them.

use std::path::{Path, PathBuf};

fn main() {
    let set = |name: &str| PathBuf::from(std::env::var(name).expect("cargo sets it"));
    let root = set("CARGO_MANIFEST_DIR").join("../../frontends/java");
    println!("cargo:rerun-if-changed={}", root.display());
    let mut files = Vec::new();
    list(&root, &mut files);
    files.sort();
    let mut text = String::from("[\n");
    for file in &files {
        let name: Vec<_> =
            file.strip_prefix(&root).expect("under it").iter().map(|c| c.to_string_lossy()).collect();
        text.push_str(&format!("({:?}, include_str!({:?})),\n", name.join("/"), file.display().to_string()));
    }
    text.push_str("]\n");
    std::fs::write(set("OUT_DIR").join("java.rs"), text).expect("the build directory is writable");
}

fn list(directory: &Path, files: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(directory).expect("the front end's directory reads").flatten() {
        let path = entry.path();
        if path.is_dir() {
            list(&path, files);
        } else if path.extension().is_some_and(|e| e == "java") {
            files.push(path);
        }
    }
}
