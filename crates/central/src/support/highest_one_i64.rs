/// The highest bit that is set.
pub fn highest_one_i64(n: i64) -> i64 {
    if n == 0 { 0 } else { (1u64 << (63 - n.leading_zeros())) as i64 }
}
