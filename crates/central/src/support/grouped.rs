/// `1234567.5` as `1,234,567.5`.
pub fn grouped(mut number: String) -> String {
    let end = number.find('.').unwrap_or(number.len());
    let first = number.find(|c: char| c.is_ascii_digit()).unwrap_or(end);
    for i in (first + 1..end).rev().filter(|i| (end - i) % 3 == 0) {
        number.insert(i, ',');
    }
    number
}
