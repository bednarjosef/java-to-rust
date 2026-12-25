//! What the command says of a program that it cannot translate, and what to do about it.

use central::Refusal;
use central::left::Open;

/// What a message has in it, and what the author of the program can do.
const ADVICE: &[(&[&str], &str)] = &[
    (
        &["java.lang.Thread.", "java.util.concurrent.Exec", "java.util.concurrent.Compl"],
        "there are no threads yet; do the work in the order of the calls",
    ),
    (&["reflection", "java.lang.reflect", "java.lang.Class."], "name the classes and methods in the code"),
    (
        &["a format that is not a literal", "in a format"],
        "write the format into the call, with %d, %s, %f, %x, %c or %b",
    ),
    (
        &["a pattern that is not a literal", "the pattern \""],
        "write a simple pattern into the call, or look for the text with indexOf",
    ),
    (&["the order of a ConcurrentHashMap"], "use a HashMap or a TreeMap, or sort the keys"),
    (&["a load factor"], "leave the load factor out"),
    (&["one variable holds both"], "give each kind of value a variable or a type of its own"),
    (&["which says where in memory"], "give the class a toString"),
    (
        &["a stream kept in a variable", "a stream that is kept"],
        "write the stream as one chain, or keep a list",
    ),
    (&["a collector"], "write the collector where the stream is collected"),
    (
        &["several places share, by their equals"],
        "make the class a record, or use a key that is a text or a number",
    ),
    (&["the natural order of"], "give the class a compareTo, or the container a Comparator"),
    (&["a class that is missing"], "add the library with --classpath, or its sources"),
    (&["no main method"], "name the class with --main"),
    (&["an iterator"], "use a loop over the elements, or removeIf"),
];

/// The most places to show.
const SHOWN: usize = 40;

pub fn message(refusal: &Refusal) -> String {
    match refusal {
        Refusal::Program(places) => {
            let mut out = String::new();
            let mut given = Vec::new();
            for place in places.iter().take(SHOWN) {
                let place = &place.text;
                out.push_str(&format!("{place}\n"));
                if let Some(advice) = advice(place).filter(|a| !given.contains(a)) {
                    out.push_str(&format!("    -> {advice}\n"));
                    given.push(advice);
                }
            }
            if places.len() > SHOWN {
                out.push_str(&format!("and {} more; --survey counts them\n", places.len() - SHOWN));
            }
            if places.iter().all(|p| p.text.contains(": error: ")) {
                return out + "\njavac does not compile the program.";
            }
            let (these, stand) =
                if places.len() == 1 { ("This place", "stands") } else { ("These places", "stand") };
            out + &format!(
                "\n{these} of the program {stand} in the way. Change the program there, or use java-to-rust,\n\
                 which translates more of Java, into longer Rust."
            )
        }
        Refusal::Mistake(what, _) => {
            format!("{what}\n\nThis is a mistake of the translator, not of the program.")
        }
        Refusal::Around(what) => what.clone(),
    }
}

/// What the program leaves to do, a line for each place.
pub fn left(open: &[Open]) -> String {
    let mut out = String::new();
    for o in open {
        let function = o.function.as_ref().map(|f| format!(" (in fn {f})")).unwrap_or_default();
        out.push_str(&format!("{}: {}{function}\n", o.place, o.what));
    }
    let (s, stand) = if open.len() == 1 { ("", "stands") } else { ("s", "stand") };
    out + &format!(
        "{} place{s} of the program {stand} as `todo!`, or without what is said here.\n\n",
        open.len()
    )
}

fn advice(place: &str) -> Option<&'static str> {
    ADVICE.iter().find(|(signs, _)| signs.iter().any(|s| place.contains(s))).map(|(_, advice)| *advice)
}
