//! The byte encodings of Node's `Buffer` (`Buffer.from(string, encoding)`,
//! `buffer.toString(encoding)`, `Buffer.byteLength`) and of `node:crypto`'s
//! `hash.update(string, encoding)` / `hash.digest(encoding)`: ports of Node 26's
//! `lib/buffer.js` (`getEncodingOps`, `base64ByteLength`), `src/api/encoding.cc`
//! (`ParseEncoding`) and `deps/nbytes` 0.1.5 (the lenient legacy base64 and hex decoders,
//! as in Node 26.15.0 and 22.24.0), so that malformed input decodes as in Node.
//! `tests/node.rs` compares them with Node on generated strings.

use super::JsString;

/// An encoding of `Buffer` (`getEncodingOps()`); `ucs2` is `Utf16le`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoding {
    Utf8,
    Utf16le,
    Latin1,
    Ascii,
    Base64,
    Base64url,
    Hex,
}

/// `getEncodingOps(encoding)` of `lib/buffer.js` for an encoding name (after `encoding +=
/// ''`): the exact spellings first, then the lower-cased name (only ASCII letters can
/// lower-case to one of these names).
pub fn encoding_ops(name: &JsString) -> Option<Encoding> {
    let lower = String::from_utf16(name.units()).ok()?.to_ascii_lowercase();
    match (name.len(), lower.as_str()) {
        (4, "utf8") => Some(Encoding::Utf8),
        (4, "ucs2") => Some(Encoding::Utf16le),
        (5, "utf-8") => Some(Encoding::Utf8),
        (5, "ascii") => Some(Encoding::Ascii),
        (5, "ucs-2") => Some(Encoding::Utf16le),
        (7, "utf16le") => Some(Encoding::Utf16le),
        (8, "utf-16le") => Some(Encoding::Utf16le),
        (6, "latin1" | "binary") => Some(Encoding::Latin1),
        (6, "base64") => Some(Encoding::Base64),
        (3, "hex") => Some(Encoding::Hex),
        (9, "base64url") => Some(Encoding::Base64url),
        _ => None,
    }
}

/// `ParseEncoding(name, default)` of Node's C++ (`hash.digest(encoding)`,
/// `hash.update(string, encoding)`): any letter case, the name read as a C string (up to
/// a NUL); `None` is `BUFFER` (a `Buffer` result, or UTF-8 when decoding a string), and
/// an unknown name is the default.
pub fn parse_encoding(name: &JsString, default: Option<Encoding>) -> Option<Encoding> {
    let units: Vec<u16> = name
        .units()
        .iter()
        .copied()
        .take_while(|&u| u != 0)
        .collect();
    let Ok(text) = String::from_utf16(&units) else {
        return default;
    };
    match text.to_ascii_lowercase().as_str() {
        "utf8" | "utf-8" => Some(Encoding::Utf8),
        "ucs2" | "ucs-2" | "utf16le" | "utf-16le" => Some(Encoding::Utf16le),
        "latin1" | "binary" => Some(Encoding::Latin1),
        "buffer" => None,
        "base64" => Some(Encoding::Base64),
        "base64url" => Some(Encoding::Base64url),
        "ascii" => Some(Encoding::Ascii),
        "hex" => Some(Encoding::Hex),
        _ => default,
    }
}

/// `normalizeEncoding(encoding)` is `'hex'` (`validateEncoding` of `hash.update`).
pub fn normalizes_to_hex(name: &JsString) -> bool {
    encoding_ops(name) == Some(Encoding::Hex)
}

/// `Buffer.byteLength(string, encoding)` for a known encoding (`ops.byteLength`).
pub fn byte_length(text: &JsString, encoding: Encoding) -> usize {
    let len = text.len();
    match encoding {
        Encoding::Utf8 => text.to_utf8().len(),
        Encoding::Utf16le => len * 2,
        Encoding::Latin1 | Encoding::Ascii => len,
        Encoding::Hex => len >> 1,
        Encoding::Base64 | Encoding::Base64url => base64_byte_length(text.units()),
    }
}

/// `base64ByteLength(str, str.length)`: up to two `=` at the end left out, then 3/4.
fn base64_byte_length(units: &[u16]) -> usize {
    let mut bytes = units.len();
    if bytes > 0 && units[bytes - 1] == 0x3D {
        bytes -= 1;
    }
    if bytes > 1 && units[bytes - 1] == 0x3D {
        bytes -= 1;
    }
    (bytes * 3) >> 2
}

/// `Buffer.from(string, encoding)`: the bytes `ops.write` writes. Base64 decodes into a
/// buffer of the size `fromStringFast` gives it (four bytes per character for short
/// strings, `byteLength` from 1,024 characters on), which can cut the result short.
pub fn write(text: &JsString, encoding: Encoding) -> Vec<u8> {
    let units = text.units();
    match encoding {
        Encoding::Utf8 => text.to_utf8(),
        Encoding::Utf16le => units.iter().flat_map(|u| u.to_le_bytes()).collect(),
        Encoding::Latin1 | Encoding::Ascii => units.iter().map(|&u| u as u8).collect(),
        Encoding::Hex => hex_decode(units),
        Encoding::Base64 | Encoding::Base64url => {
            let room = if units.len() * 4 < 4096 {
                units.len() * 4
            } else {
                base64_byte_length(units)
            };
            base64_decode(units, room)
        }
    }
}

/// `buffer.toString(encoding)` of the bytes (`ops.slice`).
pub fn slice(bytes: &[u8], encoding: Encoding) -> JsString {
    match encoding {
        Encoding::Utf8 => JsString::from_utf8_lossy(bytes),
        Encoding::Utf16le => JsString::from_units(
            bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|&pair| u16::from_le_bytes(pair))
                .collect(),
        ),
        Encoding::Latin1 => JsString::from_latin1(bytes),
        Encoding::Ascii => {
            JsString::from_units(bytes.iter().map(|&b| u16::from(b & 0x7F)).collect())
        }
        Encoding::Hex => {
            let mut out = String::with_capacity(bytes.len() * 2);
            for byte in bytes {
                out.push_str(&format!("{byte:02x}"));
            }
            JsString::from(out.as_str())
        }
        Encoding::Base64 => JsString::from(base64_encode(bytes, true).as_str()),
        Encoding::Base64url => JsString::from(base64_encode(bytes, false).as_str()),
    }
}

fn base64_encode(bytes: &[u8], standard: bool) -> String {
    use base64::Engine;
    if standard {
        base64::engine::general_purpose::STANDARD.encode(bytes)
    } else {
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
    }
}

/// `unbase64_table` of nbytes: both alphabets (`+`/`-` = 62, `/`/`_` = 63); `-2` for
/// whitespace, `-1` for anything else.
const UNBASE64: [i8; 256] = {
    let mut table = [-1i8; 256];
    let mut i = 0;
    while i < 26 {
        table[b'A' as usize + i] = i as i8;
        table[b'a' as usize + i] = 26 + i as i8;
        i += 1;
    }
    let mut d = 0;
    while d < 10 {
        table[b'0' as usize + d] = 52 + d as i8;
        d += 1;
    }
    table[b'+' as usize] = 62;
    table[b'-' as usize] = 62;
    table[b'/' as usize] = 63;
    table[b'_' as usize] = 63;
    table[b'\t' as usize] = -2;
    table[b'\n' as usize] = -2;
    table[b'\r' as usize] = -2;
    table[b' ' as usize] = -2;
    table
};

/// `Unbase64(c)` of nbytes 0.1.5: a code unit above `0xFF` is never a base64 digit
/// (nbytes before 0.1.5, in Node 26.13.0 and 22.22.x, cast it to `uint8_t`, so
/// `U+0141` read as `A`).
fn lookup(unit: u16) -> u8 {
    u8::try_from(unit).map_or(-1, |byte| UNBASE64[usize::from(byte)]) as u8
}

/// `nbytes::Base64Decode(dst, dstlen, src, srclen)`, the decoder Node falls back to when
/// the input is not forgiving-base64 (and which gives the same bytes when it is).
pub fn base64_decode(src: &[u16], dstlen: usize) -> Vec<u8> {
    let srclen = src.len();
    let mut size = srclen;
    let decoded_size = if size < 2 {
        0
    } else {
        if src[size - 1] == u16::from(b'=') {
            size -= 1;
            if src[size - 1] == u16::from(b'=') {
                size -= 1;
            }
        }
        if size > 1 {
            (size / 4) * 3 + (size % 4).div_ceil(2)
        } else {
            0
        }
    };
    let mut dst = Vec::new();
    let available = dstlen.min(decoded_size);
    let max_k = available / 3 * 3;
    let mut max_i = srclen / 4 * 4;
    let mut i = 0;
    while i < max_i && dst.len() < max_k {
        let txt = [
            lookup(src[i]),
            lookup(src[i + 1]),
            lookup(src[i + 2]),
            lookup(src[i + 3]),
        ];
        let v = u32::from_be_bytes(txt);
        if v & 0x8080_8080 != 0 {
            if !group_slow(&mut dst, dstlen, src, &mut i) {
                return dst;
            }
            max_i = i + (srclen - i) / 4 * 4;
        } else {
            dst.push((((v >> 22) & 0xFC) | ((v >> 20) & 0x03)) as u8);
            dst.push((((v >> 12) & 0xF0) | ((v >> 10) & 0x0F)) as u8);
            dst.push((((v >> 2) & 0xC0) | (v & 0x3F)) as u8);
            i += 4;
        }
    }
    if i < srclen && dst.len() < dstlen {
        group_slow(&mut dst, dstlen, src, &mut i);
    }
    dst
}

/// `Base64DecodeGroupSlow`: one group of four legal characters, skipping illegal ones;
/// false where decoding stops (a `=`, the end, or a full destination).
fn group_slow(dst: &mut Vec<u8>, dstlen: usize, src: &[u16], i: &mut usize) -> bool {
    let srclen = src.len();
    let mut hi = 0u8;
    for step in 0..4 {
        let lo = loop {
            let c = src[*i];
            let lo = lookup(c);
            *i += 1;
            if lo < 64 {
                break lo;
            }
            if c == u16::from(b'=') || *i >= srclen {
                return false;
            }
        };
        match step {
            1 => dst.push(((hi & 0x3F) << 2) | ((lo & 0x30) >> 4)),
            2 => dst.push(((hi & 0x0F) << 4) | ((lo & 0x3C) >> 2)),
            3 => dst.push(((hi & 0x03) << 6) | (lo & 0x3F)),
            _ => {}
        }
        if *i >= srclen || dst.len() >= dstlen {
            return false;
        }
        hi = lo;
    }
    true
}

/// `nbytes::HexDecode`: pairs of hex digits up to the first pair that is not one (an odd
/// last digit is left out); a code unit above `0xFF` is never a digit (`Unhex`).
fn hex_decode(src: &[u16]) -> Vec<u8> {
    let digit = |unit: u16| char::from(u8::try_from(unit).ok()?).to_digit(16);
    src.as_chunks::<2>()
        .0
        .iter()
        .map_while(|&[high, low]| Some((digit(high)? << 4 | digit(low)?) as u8))
        .collect()
}
