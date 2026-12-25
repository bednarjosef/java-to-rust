/// What was printed before goes first.
macro_rules! eprint {
    ($($text:tt)*) => {{
        crate::support::flush();
        std::eprint!($($text)*)
    }};
}
pub(crate) use eprint;
