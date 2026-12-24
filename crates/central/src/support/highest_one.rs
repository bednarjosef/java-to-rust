/// The highest bit that is set.
pub fn highest_one(n: i32) -> i32 {
    if n == 0 { 0 } else { (1u32 << (31 - n.leading_zeros())) as i32 }
}
