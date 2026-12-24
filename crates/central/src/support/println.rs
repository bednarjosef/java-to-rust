macro_rules! println {
    () => { crate::support::put(format_args!("\n")) };
    ($($text:tt)*) => { crate::support::put(format_args!("{}\n", format_args!($($text)*))) };
}
pub(crate) use println;
