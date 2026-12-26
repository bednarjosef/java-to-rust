/// How many bytes a digest by the algorithm has, or 0 if there is no such algorithm.
pub fn digest_size(algorithm: &str) -> i32 {
    match algorithm.to_ascii_uppercase().as_str() {
        "MD5" => 16,
        "SHA" | "SHA-1" => 20,
        "SHA-224" => 28,
        "SHA-256" => 32,
        "SHA-384" => 48,
        "SHA-512" => 64,
        _ => 0,
    }
}
