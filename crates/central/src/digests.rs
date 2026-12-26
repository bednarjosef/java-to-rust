//! The digests of bytes that programs ask for by name, and what Rust's crates call them.

pub struct Digest {
    names: &'static [&'static str],
    /// The type that makes it.
    pub made: &'static str,
    /// How many bytes it has.
    pub size: i64,
}

const ALL: [Digest; 6] = [
    Digest { names: &["MD5"], made: "Md5", size: 16 },
    Digest { names: &["SHA-1", "SHA1", "SHA"], made: "Sha1", size: 20 },
    Digest { names: &["SHA-224", "SHA224"], made: "Sha224", size: 28 },
    Digest { names: &["SHA-256", "SHA256"], made: "Sha256", size: 32 },
    Digest { names: &["SHA-384", "SHA384"], made: "Sha384", size: 48 },
    Digest { names: &["SHA-512", "SHA512"], made: "Sha512", size: 64 },
];

/// The digest of the name, in capital letters or not.
pub fn named(name: &str) -> Option<&'static Digest> {
    ALL.iter().find(|d| d.names.iter().any(|n| n.eq_ignore_ascii_case(name)))
}

/// The lines that let a program name those that its text uses.
pub fn uses(names: impl Fn(&str) -> bool, code: &str) -> String {
    let made = |of: &[&'static str]| -> Vec<&'static str> {
        of.iter().copied().filter(|name| names(name) && code.contains(&format!("{name}::digest("))).collect()
    };
    let (md5, sha1) = (made(&["Md5"]), made(&["Sha1"]));
    let mut sha2 = made(&["Sha224", "Sha256", "Sha384", "Sha512"]);
    if md5.is_empty() && sha1.is_empty() && sha2.is_empty() {
        return String::new();
    }
    let own = ["struct", "enum", "trait", "type"].iter().any(|kind| {
        code.lines().any(|l| {
            l.trim_start_matches("pub ").strip_prefix(kind).is_some_and(|rest| {
                rest.trim_start().split(|c: char| !c.is_alphanumeric() && c != '_').next() == Some("Digest")
            })
        })
    });
    let digest = if own { "Digest as _" } else { "Digest" };
    let mut out = String::new();
    let mut line = |of: &str, names: &mut Vec<&'static str>| {
        if names.is_empty() {
            return;
        }
        if out.is_empty() {
            names.insert(0, digest);
        }
        let all = if let [one] = names[..] { one.to_string() } else { format!("{{{}}}", names.join(", ")) };
        out.push_str(&format!("use {of}::{all};\n"));
    };
    line("sha2", &mut sha2);
    line("sha1", &mut sha1.clone());
    line("md5", &mut md5.clone());
    out
}

#[cfg(test)]
mod tests {
    use super::{named, uses};

    #[test]
    fn knows_the_names() {
        assert_eq!(named("sha-256").unwrap().made, "Sha256");
        assert_eq!(named("SHA").unwrap().size, 20);
        assert!(named("SHA-2").is_none());
    }

    #[test]
    fn asks_for_the_crates() {
        let of = |code: &str| uses(|name| code.contains(name), code);
        assert_eq!(of("Sha256::digest(b).to_vec()"), "use sha2::{Digest, Sha256};\n");
        let two = "struct Digest(Vec<u8>);\nSha512::digest(b);\nMd5::digest(b)";
        assert_eq!(of(two), "use sha2::{Digest as _, Sha512};\nuse md5::Md5;\n");
        assert_eq!(of("struct Md5;"), "");
    }
}
