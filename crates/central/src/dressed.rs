//! The last touches, once the program is settled: what a person does to code that is done. None of it
//! changes what the program does, and none of it needs rustc's word.

mod bytes;
mod closures;
mod counted;
mod derives;
mod fields;
mod found;
mod loops;
mod numbers;
mod order;
mod owned;
mod paragraphs;
mod plain;
mod variants;

pub use counted::counted;
pub use loops::taking;
pub use numbers::in_hex;
pub use owned::owned;

use hashbrown::HashSet;

/// The program and its library, ready to be looked at.
pub fn dressed(main: String, support: Option<String>) -> (String, Option<String>) {
    let mut main = main;
    let touches = [
        variants::plain,
        fields::direct,
        fields::in_order,
        bytes::bytes,
        plain::unwrapped,
        found::at_once,
        plain::called,
        plain::short,
        closures::named,
        order::together,
        order::made_first,
    ];
    for touch in touches {
        main = touch(&main).unwrap_or(main);
    }
    let support = support.map(|text| closures::named(&text).unwrap_or(text));
    let (main, support) = derives::shown(main, support);
    let done = |text: &str| {
        let text = crate::oracle::format(text);
        paragraphs::spaced(&text).unwrap_or(text)
    };
    (done(&main), support.as_deref().map(done))
}

/// One of the touches by itself, for those who work on it.
pub fn touch(name: &str, text: &str) -> Option<String> {
    match name {
        "closures" => closures::named(text),
        "brackets" => plain::unwrapped(text),
        "bytes" => bytes::bytes(text),
        "called" => plain::called(text),
        "counted" => Some(counted::counted(text, &HashSet::new())?.0),
        "derives" => Some(derives::shown(text.to_string(), None).0),
        "direct" => fields::direct(text),
        "fields" => fields::in_order(text),
        "found" => found::at_once(text),
        "first" => order::made_first(text),
        "loops" => Some(loops::taking(text, &HashSet::new())?.0),
        "order" => order::together(text),
        "owned" => Some(owned::owned(text, &HashSet::new())?.0),
        "paragraphs" => paragraphs::spaced(text),
        "short" => plain::short(text),
        "variants" => variants::plain(text),
        _ => None,
    }
}
