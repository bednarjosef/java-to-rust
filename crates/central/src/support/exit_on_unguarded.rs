/// Has a failure that nothing handles end the program with 1.
pub fn exit_on_panic() {
    std::panic::set_hook(Box::new(|info| {
        if GUARDED.get() == 0 {
            flush(); // buffered
            match info.payload().downcast_ref::<crate::Error>() {
                Some(error) => eprintln!("{error}"),
                None => eprintln!("{}", info.payload_as_str().unwrap_or("failed")),
            }
            std::process::exit(1);
        }
    }));
}
