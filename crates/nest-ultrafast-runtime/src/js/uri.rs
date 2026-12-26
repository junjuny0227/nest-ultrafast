//! Percent-decoding the way Node does it: `decodeURIComponent` and `querystring`'s
//! lenient `unescapeBuffer` fallback.

use super::JsString;

/// `decodeURIComponent(s)`; `None` where JavaScript throws `URIError`.
pub fn decode_uri_component(s: &JsString) -> Option<JsString> {
    let units = s.units();
    let mut out = Vec::with_capacity(units.len());
    let mut i = 0;
    while i < units.len() {
        if units[i] != u16::from(b'%') {
            out.push(units[i]);
            i += 1;
            continue;
        }
        let first = hex_byte(units, i)?;
        i += 3;
        if first < 0x80 {
            out.push(u16::from(first));
            continue;
        }
        let (count, min) = match first {
            0xC0..=0xDF => (1, 0x80),
            0xE0..=0xEF => (2, 0x800),
            0xF0..=0xF7 => (3, 0x10000),
            _ => return None,
        };
        let mut code = u32::from(first) & (0x3F >> count);
        for _ in 0..count {
            if units.get(i) != Some(&u16::from(b'%')) {
                return None;
            }
            let byte = hex_byte(units, i)?;
            if byte & 0xC0 != 0x80 {
                return None;
            }
            code = (code << 6) | u32::from(byte & 0x3F);
            i += 3;
        }
        let c = char::from_u32(code).filter(|_| code >= min)?;
        let mut buf = [0u16; 2];
        out.extend_from_slice(c.encode_utf16(&mut buf));
    }
    Some(JsString::from_units(out))
}

/// `decodeURI(s)`: `None` where it throws. The escapes of `; / ? : @ & = + $ , #` stay.
pub fn decode_uri(s: &JsString) -> Option<JsString> {
    let units = s.units();
    let (mut out, mut plain, mut i) = (Vec::with_capacity(units.len()), Vec::new(), 0);
    while i < units.len() {
        let escape = match &units[i..] {
            [percent, high, low, ..] if *percent == u16::from(b'%') => hex_digit(*high)
                .zip(hex_digit(*low))
                .map(|(h, l)| h << 4 | l),
            _ => None,
        };
        // No character's bytes go on across an escape that stays.
        if escape.is_some_and(|byte| b";/?:@&=+$,#".contains(&byte)) {
            out.extend_from_slice(
                decode_uri_component(&JsString::from_units(std::mem::take(&mut plain)))?.units(),
            );
            out.extend_from_slice(&units[i..i + 3]);
            i += 3;
        } else {
            plain.push(units[i]);
            i += 1;
        }
    }
    out.extend_from_slice(decode_uri_component(&JsString::from_units(plain))?.units());
    Some(JsString::from_units(out))
}

/// `encodeURIComponent(s)`; `None` where JavaScript throws `URIError` (a lone
/// surrogate). Everything but `A-Z a-z 0-9 - _ . ! ~ * ' ( )` becomes `%XX` escapes of
/// its UTF-8 bytes, upper-case.
pub fn encode_uri_component(s: &JsString) -> Option<JsString> {
    let mut out = String::with_capacity(s.len());
    for c in char::decode_utf16(s.units().iter().copied()) {
        let c = c.ok()?;
        if c.is_ascii_alphanumeric() || "-_.!~*'()".contains(c) {
            out.push(c);
        } else {
            let mut buf = [0u8; 4];
            for byte in c.encode_utf8(&mut buf).bytes() {
                out.push_str(&format!("%{byte:02X}"));
            }
        }
    }
    Some(JsString::from(out))
}

/// The byte of `%XX` at `i`, if both digits are hexadecimal.
fn hex_byte(units: &[u16], i: usize) -> Option<u8> {
    let hi = hex_digit(*units.get(i + 1)?)?;
    let lo = hex_digit(*units.get(i + 2)?)?;
    Some(hi << 4 | lo)
}

pub(crate) fn hex_digit(unit: u16) -> Option<u8> {
    char::from_u32(u32::from(unit))?
        .to_digit(16)
        .map(|d| d as u8)
}

/// `querystring.unescapeBuffer(s).toString()`: valid `%XX` escapes become bytes,
/// everything else is kept (as one byte per character), then the bytes are read as
/// UTF-8 with replacement characters.
pub fn unescape_buffer(s: &JsString) -> JsString {
    let units = s.units();
    let mut bytes = Vec::with_capacity(units.len());
    let mut index = 0;
    let max_length = units.len().saturating_sub(2);
    while index < units.len() {
        let mut current = units[index];
        if current == u16::from(b'%') && index < max_length {
            index += 1;
            current = units[index];
            match hex_digit(current) {
                None => {
                    bytes.push(b'%');
                    continue;
                }
                Some(high) => {
                    index += 1;
                    match hex_digit(units[index]) {
                        None => {
                            bytes.push(b'%');
                            index -= 1;
                        }
                        Some(low) => current = u16::from(high * 16 + low),
                    }
                }
            }
        }
        // A Buffer keeps the low byte of what is assigned to it.
        bytes.push(current as u8);
        index += 1;
    }
    JsString::from_utf8_lossy(&bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode(s: &str) -> Option<String> {
        decode_uri_component(&JsString::from(s)).map(|d| d.to_string_lossy())
    }

    #[test]
    fn decodes_utf8_sequences() {
        assert_eq!(
            decode("caf%C3%A9%20%F0%9F%A6%80").as_deref(),
            Some("café 🦀")
        );
        assert_eq!(decode("a%2Fb+c").as_deref(), Some("a/b+c"));
    }

    #[test]
    fn rejects_what_javascript_rejects() {
        for bad in [
            "%",
            "%E0%A4%A",
            "%FF",
            "%C0%80",
            "%ED%A0%80",
            "%E0%A4",
            "%zz",
            "%F4%90%80%80",
        ] {
            assert_eq!(decode(bad), None, "{bad}");
        }
    }

    #[test]
    fn unescape_buffer_is_lenient() {
        let unescape = |s: &str| unescape_buffer(&JsString::from(s)).to_string_lossy();
        assert_eq!(unescape("%E0%A4%A"), "\u{FFFD}%A");
        assert_eq!(unescape("100%"), "100%");
        assert_eq!(unescape("%zz%41"), "%zzA");
        assert_eq!(unescape("%4"), "%4");
    }
}
