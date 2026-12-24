thread_local! {
    /// How many callers up the stack handle a panic.
    static GUARDED: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}
