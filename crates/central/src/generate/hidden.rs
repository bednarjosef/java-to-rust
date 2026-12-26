//! A helper that has the name of a local of the function that calls it: `support::at(&items, at)`.

/// The program with the whole names of helpers where a local hides them.
pub fn by_whole_names(code: String, helpers: &[&str]) -> String {
    let functions =
        helpers.iter().filter(|h| h.starts_with(|c: char| c.is_ascii_lowercase()) && !h.ends_with('!'));
    let called: Vec<&str> = functions.copied().filter(|h| !calls(&code, h).is_empty()).collect();
    if called.is_empty() {
        return code;
    }
    let mut out = String::with_capacity(code.len());
    let mut starts: Vec<usize> = code.match_indices("\nfn ").map(|(i, _)| i).collect();
    starts.insert(0, 0);
    starts.push(code.len());
    for part in starts.windows(2) {
        let mut text = code[part[0]..part[1]].to_string();
        for helper in &called {
            if is_local(&text, helper) {
                calls(&text, helper).into_iter().rev().for_each(|i| text.insert_str(i, "support::"));
            }
        }
        out.push_str(&text);
    }
    out
}

/// Where the code calls the function.
fn calls(code: &str, name: &str) -> Vec<usize> {
    let in_name = |c: char| c.is_alphanumeric() || c == '_';
    let found = code.match_indices(name).filter(|(i, _)| {
        let (before, after) = (&code[..*i], &code[i + name.len()..]);
        let other = before.ends_with('.') || before.ends_with("::") || before.ends_with("fn ");
        !other && !before.ends_with(in_name) && (after.starts_with('(') || after.starts_with("::<"))
    });
    found.map(|(i, _)| i).collect()
}

/// Whether a parameter, a `let` or a pattern has the name.
fn is_local(code: &str, name: &str) -> bool {
    code.match_indices(name).any(|(i, _)| {
        let (before, after) = (&code[..i], &code[i + name.len()..]);
        ["let ", "mut ", "for ", "|", "(", ", ", "&"].iter().any(|b| before.ends_with(b))
            && [": ", ";", " = ", " in ", "|", ")", ", "].iter().any(|a| after.starts_with(a))
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_local_hides_a_helper() {
        let code = "use a;\nfn one(items: &[i32], at: usize) -> i32 {\nlet x = at(items, at)?;\nx.at(1)\n}\n\nfn two() {\nat(&[1], 0);\n}\n";
        let new = code.replace("let x = at(", "let x = support::at(");
        assert_eq!(super::by_whole_names(code.to_string(), &["at", "HashCode", "println!"]), new);
    }
}
