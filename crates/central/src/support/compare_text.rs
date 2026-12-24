/// How far apart two texts are: at the first unit that differs, or in length.
pub fn compare_text(a: &str, b: &str) -> i32 {
    let differ = a.encode_utf16().zip(b.encode_utf16()).find(|(x, y)| x != y);
    differ.map_or_else(|| length(a) as i32 - length(b) as i32, |(x, y)| x as i32 - y as i32)
}
