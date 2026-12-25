pub fn exit_with(code: i32) -> ! {
    flush();
    std::process::exit(code)
}
