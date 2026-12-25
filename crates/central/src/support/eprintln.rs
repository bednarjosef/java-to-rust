/// What was printed before goes first.
macro_rules! eprintln {
    ($($text:tt)*) => {{
        crate::support::flush();
        std::eprintln!($($text)*)
    }};
}
pub(crate) use eprintln;
