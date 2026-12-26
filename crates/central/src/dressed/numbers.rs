//! A number that the source writes in base 16 is written so here: `0xffff` for `65_535`.

use crate::generate::edits::Edits;
use crate::generate::syntax::{all_functions, parsed};
use hashbrown::HashSet;
use proc_macro2::{TokenStream, TokenTree};
use quote::ToTokens;
use syn::Item;

/// Numbers up to this look the same, or are read as easily.
const SMALL: u64 = 16;

/// The program with such numbers, but for those in the `refused` functions, and which functions have some.
pub fn in_hex(
    text: &str,
    known: &HashSet<i64>,
    refused: &HashSet<String>,
) -> Option<(String, HashSet<String>)> {
    if known.is_empty() {
        return None;
    }
    let file = parsed(text)?;
    let mut edits = Edits::new(text);
    let mut changed = HashSet::new();
    for item in &file.items {
        let (Item::Const(_) | Item::Static(_)) = item else { continue };
        look(item.to_token_stream(), known, &mut edits);
    }
    for (of, _, sig, block) in all_functions(&file) {
        let function = format!("{of}::{}", sig.ident);
        if !refused.contains(&function) && look(block.to_token_stream(), known, &mut edits) {
            changed.insert(function);
        }
    }
    let new = edits.rendered(&(0..text.len()));
    (new != text).then_some((new, changed))
}

/// Writes the numbers of a piece of code so; says whether there are any.
fn look(code: TokenStream, known: &HashSet<i64>, edits: &mut Edits) -> bool {
    let all: Vec<TokenTree> = code.into_iter().collect();
    let is = |t: Option<&TokenTree>, c: char| matches!(t, Some(TokenTree::Punct(p)) if p.as_char() == c);
    let mut found = false;
    for (i, t) in all.iter().enumerate() {
        match t {
            TokenTree::Group(g) => found |= look(g.stream(), known, edits),
            TokenTree::Literal(l) => {
                let part = l.span().byte_range();
                let text = edits.text(&part);
                let start = text.find(['i', 'u']).unwrap_or(text.len());
                let (digits, kind) = text.split_at(start);
                let before = i.checked_sub(1).map(|i| &all[i]);
                // `x.0` has a number, too.
                if is(before, '.') && !is(i.checked_sub(2).map(|i| &all[i]), '.') {
                    continue;
                }
                let Ok(value) = digits.replace('_', "").parse::<u64>() else { continue };
                if value <= SMALL {
                    continue;
                }
                let operand = i.checked_sub(2).map(|i| &all[i]);
                let is_minus = is(before, '-')
                    && match operand {
                        None => true,
                        Some(TokenTree::Punct(p)) => p.as_char() != '\'',
                        Some(TokenTree::Ident(word)) => word == "return" || word == "in",
                        Some(_) => false,
                    };
                if !is_minus {
                    if i64::try_from(value).is_ok_and(|n| known.contains(&n)) {
                        edits.put(part, format!("{}{}", hex(value), suffix(kind)));
                        found = true;
                    }
                    continue;
                }
                let Some(signed) = 0i64.checked_sub_unsigned(value).filter(|n| known.contains(n)) else {
                    continue;
                };
                // All of an argument, or of what a constant is.
                let ends = all.get(i + 1);
                let whole = (operand.is_none() || is(operand, ',') || is(operand, '='))
                    && (ends.is_none() || is(ends, ',') || is(ends, ';'));
                let new = match i32::try_from(signed) {
                    Ok(n) if kind.is_empty() => format!("{}_u32 as i32", hex(u64::from(n as u32))),
                    _ => format!("{}_u64 as i64", hex(signed as u64)),
                };
                let from = before.map_or(part.start, |t| t.span().byte_range().start);
                edits.put(from..part.end, if whole { new } else { format!("({new})") });
                found = true;
            }
            _ => {}
        }
    }
    found
}

/// The number in base 16, in groups if it is long.
fn hex(n: u64) -> String {
    let digits = format!("{n:x}");
    if digits.len() <= 4 {
        return format!("0x{digits}");
    }
    let mut out = String::from("0x");
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(4) {
            out.push('_');
        }
        out.push(c);
    }
    out
}

/// The type after a number.
fn suffix(kind: &str) -> String {
    if kind.is_empty() { String::new() } else { format!("_{kind}") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_look_as_in_the_source() {
        let text = "const MASK: i32 = 65_535;\n\nfn f(x: i32, y: (i32, i64)) -> i32 {\n    let h = x.wrapping_mul(-1_640_531_527) & 255;\n    println!(\"{}\", y.0 as i64 & 4_294_967_295_i64);\n    h - 255 + -1_640_531_527 + 100\n}\n";
        let new = "const MASK: i32 = 0xffff;\n\nfn f(x: i32, y: (i32, i64)) -> i32 {\n    let h = x.wrapping_mul(0x9e37_79b9_u32 as i32) & 0xff;\n    println!(\"{}\", y.0 as i64 & 0xffff_ffff_i64);\n    h - 0xff + (0x9e37_79b9_u32 as i32) + 100\n}\n";
        let known = HashSet::from([65_535, 255, -1_640_531_527, 4_294_967_295]);
        assert_eq!(in_hex(text, &known, &HashSet::new()).map(|(new, _)| new).as_deref(), Some(new));
    }
}
