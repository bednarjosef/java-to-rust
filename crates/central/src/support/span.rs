/// The positions of `len` things from `from` to `to`, as far as there are any. An end below 0
/// counts from the end.
pub fn span(from: i64, to: i64, len: usize) -> std::ops::Range<usize> {
    let end = |i: i64| (if i < 0 { i + len as i64 } else { i }).clamp(0, len as i64) as usize;
    end(from)..end(to).max(end(from))
}
