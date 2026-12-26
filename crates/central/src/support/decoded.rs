/// The text that the bytes stand for in the encoding.
pub fn decoded(bytes: &[i8], encoding: &str) -> String {
    let bytes: Vec<u8> = bytes.iter().map(|&b| b as u8).collect();
    let units = |unit: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = bytes.chunks_exact(2).map(|b| unit([b[0], b[1]])).collect();
        String::from_utf16_lossy(&units)
    };
    match encoding {
        "UTF-8" => String::from_utf8_lossy(&bytes).into_owned(),
        "US-ASCII" => bytes.iter().map(|&b| if b.is_ascii() { b.into() } else { '\u{fffd}' }).collect(),
        "ISO-8859-1" => bytes.iter().map(|&b| char::from(b)).collect(),
        // It says at its start which of the two it is.
        "UTF-16" if bytes.starts_with(&[0xff, 0xfe]) => units(u16::from_le_bytes).trim_start_matches('\u{feff}').to_string(),
        "UTF-16" => units(u16::from_be_bytes).trim_start_matches('\u{feff}').to_string(),
        "UTF-16BE" => units(u16::from_be_bytes),
        "UTF-16LE" => units(u16::from_le_bytes),
        _ => panic!("{encoding} is not known"),
    }
}
