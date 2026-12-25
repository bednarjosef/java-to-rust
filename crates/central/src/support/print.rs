macro_rules! print {
    ($($text:tt)*) => { crate::support::put(format_args!($($text)*)) };
}
pub(crate) use print;
