//! The value reads file-type 22.3.0 makes: token-types 6.2.0 (`UINT16_*`, `UINT32_*`,
//! `StringType` through @borewit/text-codec's `textDecode`), `source/tokens.js`
//! (`tarHeaderChecksumMatches`, `uint32SyncSafeToken`) and the built-ins its checks
//! call (`TextDecoder`, `JSON.parse`, `String.prototype.trim`, `Number.parseInt`).
//! token-types, @borewit/text-codec: MIT License, Copyright (c) 2026/2025 Borewit;
//! file-type: MIT License, Copyright (c) Sindre Sorhus (the full notice is in
//! `file_type/mod.rs`).

use crate::js::{JsString, json};

/// `UINT16_BE`/`UINT16_LE.get(buffer, offset)`.
pub(super) fn uint16(buffer: &[u8], offset: usize, big_endian: bool) -> u16 {
    let bytes = [buffer[offset], buffer[offset + 1]];
    if big_endian {
        u16::from_be_bytes(bytes)
    } else {
        u16::from_le_bytes(bytes)
    }
}

/// `UINT32_BE`/`UINT32_LE.get(buffer, offset)`.
pub(super) fn uint32(buffer: &[u8], offset: usize, big_endian: bool) -> u32 {
    let bytes = [
        buffer[offset],
        buffer[offset + 1],
        buffer[offset + 2],
        buffer[offset + 3],
    ];
    if big_endian {
        u32::from_be_bytes(bytes)
    } else {
        u32::from_le_bytes(bytes)
    }
}

pub(super) fn uint16_be(buffer: &[u8], offset: usize) -> u16 {
    uint16(buffer, offset, true)
}

pub(super) fn uint32_be(buffer: &[u8], offset: usize) -> u32 {
    uint32(buffer, offset, true)
}

/// `new DataView(buffer.buffer).getUint32(offset, true)`.
pub(super) fn uint32_le(buffer: &[u8], offset: usize) -> u32 {
    uint32(buffer, offset, false)
}

/// `uint32SyncSafeToken.get(buffer, 0)`: 28 bits, the msb of each byte is 0.
pub(super) fn uint32_sync_safe(buffer: &[u8]) -> u32 {
    (u32::from(buffer[3]) & 0x7F)
        | ((u32::from(buffer[2]) & 0x7F) << 7)
        | ((u32::from(buffer[1]) & 0x7F) << 14)
        | ((u32::from(buffer[0]) & 0x7F) << 21)
}

/// `StringType(n, 'ascii')`: text-codec's `decodeASCII` keeps `byte & 0x7F`.
pub(super) fn ascii(bytes: &[u8]) -> Vec<u8> {
    bytes.iter().map(|byte| byte & 0x7F).collect()
}

/// `new TextDecoder('utf-8').decode(bytes)` (and `StringType(n)`'s default `utf-8`):
/// a leading BOM is dropped and each maximal invalid subpart becomes U+FFFD.
pub(super) fn text_decode_utf8(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    String::from_utf8_lossy(bytes).into_owned()
}

/// ECMAScript `WhiteSpace` or `LineTerminator` (what `trim` and `parseInt` skip).
fn is_js_whitespace(c: char) -> bool {
    matches!(
        c,
        '\u{9}'..='\u{D}'
            | ' '
            | '\u{A0}'
            | '\u{1680}'
            | '\u{2000}'..='\u{200A}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202F}'
            | '\u{205F}'
            | '\u{3000}'
            | '\u{FEFF}'
    )
}

/// `new Token.StringType(4, 'latin1').get(buffer, 8).replace('\0', ' ').trim()`: the
/// `ftyp` major brand (only the first NUL is replaced).
pub(super) fn brand_major(bytes: &[u8]) -> String {
    let text: String = bytes.iter().map(|&byte| char::from(byte)).collect();
    text.replacen('\0', " ", 1)
        .trim_matches(is_js_whitespace)
        .to_string()
}

/// `/^\d+$/v.test(version) && version >= 1000 && version <= 1050` on the 4 latin1
/// characters after `AC` (the comparisons convert the string with `Number`).
pub(super) fn is_dwg_version(version: &[u8]) -> bool {
    if !version.iter().all(u8::is_ascii_digit) {
        return false;
    }
    let value = version
        .iter()
        .fold(0u32, |value, digit| value * 10 + u32::from(digit - b'0'));
    (1000..=1050).contains(&value)
}

/// `tarHeaderChecksumMatches(buffer)`: `Number.parseInt(new StringType(6).get(buffer,
/// 148), 8)` (utf-8 text) against the byte sum with the checksum field read as spaces.
pub(super) fn tar_header_checksum_matches(buffer: &[u8]) -> bool {
    let Some(read_sum) = parse_int_octal(&text_decode_utf8(&buffer[148..154])) else {
        return false; // Number.isNaN(readSum)
    };

    let mut sum: i64 = 8 * 0x20; // Initialize signed bit sum
    sum += buffer[..148]
        .iter()
        .map(|&byte| i64::from(byte))
        .sum::<i64>();
    sum += buffer[156..512]
        .iter()
        .map(|&byte| i64::from(byte))
        .sum::<i64>();
    read_sum == sum
}

/// `Number.parseInt(text, 8)`: leading whitespace, a sign, then the longest run of
/// octal digits; none is NaN (`None`).
fn parse_int_octal(text: &str) -> Option<i64> {
    let text = text.trim_start_matches(is_js_whitespace);
    let (negative, digits) = match text.as_bytes().first() {
        Some(b'-') => (true, &text[1..]),
        Some(b'+') => (false, &text[1..]),
        _ => (false, text),
    };
    let run: Vec<i64> = digits
        .bytes()
        .take_while(|byte| (b'0'..=b'7').contains(byte))
        .map(|byte| i64::from(byte - b'0'))
        .collect();
    if run.is_empty() {
        return None;
    }
    let value = run.iter().fold(0i64, |value, digit| value * 8 + digit);
    Some(if negative { -value } else { value })
}

/// `JSON.parse(new TextDecoder().decode(header)).files` is truthy; a throw (bad JSON, a
/// `null` document) is `false`, as file-type's `catch {}` makes it.
pub(super) fn asar_header_has_files(header: &[u8]) -> bool {
    let text = JsString::from(text_decode_utf8(header).as_str());
    let Ok(json) = json::parse(&text) else {
        return false;
    };
    json.get(&JsString::from("files"))
        .map(|files| files.truthy())
        .unwrap_or(false)
}
