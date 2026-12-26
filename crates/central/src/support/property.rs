/// What can be known of the machine and of who uses it, by the names that Java has for that.
pub fn property(name: &str) -> Option<String> {
    let place = |path: std::path::PathBuf| path.display().to_string();
    Some(match name {
        "line.separator" => "\n".to_string(),
        "file.separator" => "/".to_string(),
        "path.separator" => ":".to_string(),
        "user.dir" => place(std::env::current_dir().ok()?),
        "user.home" => place(std::env::home_dir()?),
        "java.io.tmpdir" => place(std::env::temp_dir()),
        "user.name" => std::env::var("USER").ok()?,
        "file.encoding" | "native.encoding" => "UTF-8".to_string(),
        "os.arch" => std::env::consts::ARCH.to_string(),
        "os.name" => match std::env::consts::OS {
            "linux" => "Linux".to_string(),
            "macos" => "Mac OS X".to_string(),
            "windows" => "Windows".to_string(),
            other => other.to_string(),
        },
        _ => return None,
    })
}
