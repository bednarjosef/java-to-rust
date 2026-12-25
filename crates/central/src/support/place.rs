/// The position that `i` names among `len` things: one below 0 counts from the end.
pub fn place(i: i64, len: usize) -> usize {
    if i < 0 { (i + len as i64) as usize } else { i as usize }
}
