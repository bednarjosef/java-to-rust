/// The bytes of the text in the encoding.
pub fn encoded(text: &str, encoding: &str) -> Vec<i8> {
    let units = |bytes: fn(u16) -> [u8; 2]| text.encode_utf16().flat_map(bytes).collect();
    let bytes: Vec<u8> = match encoding {
        "UTF-8" => text.as_bytes().to_vec(),
        "US-ASCII" => text.chars().map(|c| if c.is_ascii() { c as u8 } else { b'?' }).collect(),
        "ISO-8859-1" => text.chars().map(|c| u8::try_from(c).unwrap_or(b'?')).collect(),
        "UTF-16" => [0xfe, 0xff].into_iter().chain(text.encode_utf16().flat_map(u16::to_be_bytes)).collect(),
        "UTF-16BE" => units(u16::to_be_bytes),
        "UTF-16LE" => units(u16::to_le_bytes),
        _ => panic!("{encoding} is not known"),
    };
    bytes.into_iter().map(|b| b as i8).collect()
}
