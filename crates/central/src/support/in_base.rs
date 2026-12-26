/// A whole number in the base 2, 8 or 16, with its sign.
pub fn in_base(n: i64, base: u32) -> impl Display {
    std::fmt::from_fn(move |f| {
        let size = n.unsigned_abs();
        let (prefix, text) = match base {
            2 => ("0b", format!("{size:b}")),
            8 => ("0o", format!("{size:o}")),
            _ => ("0x", format!("{size:x}")),
        };
        f.pad_integral(n >= 0, prefix, &text)
    })
}
