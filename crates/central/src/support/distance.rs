/// How far apart the first characters are that differ, or else the lengths.
pub fn distance(a: &str, b: &str) -> i32 {
    let differ = a.encode_utf16().zip(b.encode_utf16()).find(|(a, b)| a != b);
    let length = |s: &str| s.encode_utf16().count() as i32;
    differ.map_or_else(|| length(a) - length(b), |(a, b)| a as i32 - b as i32)
}
