thread_local! {
    /// What is printed and not written yet: a write for each line would take longer than the rest.
    static PRINTED: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

struct Printed;

impl fmt::Write for Printed {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        PRINTED.with_borrow_mut(|printed| printed.extend_from_slice(text.as_bytes()));
        Ok(())
    }
}

pub fn put(text: fmt::Arguments) {
    let _ = fmt::Write::write_fmt(&mut Printed, text);
    if PRINTED.with_borrow(Vec::len) > 60_000 {
        flush();
    }
}

pub fn flush() {
    let printed = PRINTED.take();
    let mut out = std::io::stdout().lock();
    let _ = std::io::Write::write_all(&mut out, &printed).and_then(|()| std::io::Write::flush(&mut out));
}

/// Writes what is left when `main` ends.
pub struct Flush;

impl Drop for Flush {
    fn drop(&mut self) {
        flush();
    }
}
