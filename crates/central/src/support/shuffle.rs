/// Puts the elements in a random order.
pub fn shuffle<T>(items: &mut [T], random: &mut Random) {
    for i in (2..=items.len()).rev() {
        items.swap(i - 1, random.below(i as i32) as usize);
    }
}
