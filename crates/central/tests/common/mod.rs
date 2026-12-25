//! What the tests share: running Java, and keeping what it gives (docs/testing.md).

use std::path::Path;
use std::process::Command;

pub fn support_cases() -> String {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/java/SupportCases.java");
    let args = std::env::var("SUPPORT_CASES").unwrap_or_default();
    let run = Command::new("java").arg(&source).args(args.split_whitespace()).output().expect("java");
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    String::from_utf8(run.stdout).expect("UTF-8")
}
