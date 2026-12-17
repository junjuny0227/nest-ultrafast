//! `detectEbml` from file-type 22.3.0 `source/detectors/ebml.js`: Matroska or WebM by
//! the EBML header's `DocType`, read through a strtok3 `TokenizerView` of the root
//! element's length. file-type: MIT License, Copyright (c) Sindre Sorhus (the full notice is in
//! `file_type/mod.rs`).

use super::tokenizer::{Error, Tokenizer, View, safe_bound, safe_ignore_view};
use super::tokens::text_decode_utf8;

/// `maximumEbmlDocumentTypeSizeInBytes`.
const MAXIMUM_EBML_DOCUMENT_TYPE_SIZE_IN_BYTES: u64 = 64;
/// `maximumEbmlElementCount`.
const MAXIMUM_EBML_ELEMENT_COUNT: u32 = 256;

/// `readField(input)` on the tokenizer (`view` = `None`) or on the header view.
fn read_field(t: &mut Tokenizer, view: Option<&View>) -> Result<Vec<u8>, Error> {
    let msb = match view {
        Some(view) => view.peek_u8(t)?,
        None => t.peek_u8()?,
    };
    let mut mask: u32 = 0x80;
    let mut ic = 0; // 0 = A, 1 = B, 2 = C, 3 = D

    while mask != 0 && (u32::from(msb) & mask) == 0 {
        ic += 1;
        mask >>= 1;
    }

    let mut id = vec![0; ic + 1];
    let length = id.len();
    match view {
        Some(view) => view.read_buffer(t, &mut id, length)?,
        None => t.read_buffer(&mut id, length, None, false)?,
    };
    Ok(id)
}

/// `getUintBE(view)` of uint8array-extras: big-endian for 1 to 6 bytes, `undefined`
/// (`None`) for any other length.
fn get_uint_be(bytes: &[u8]) -> Option<u64> {
    if bytes.is_empty() || bytes.len() > 6 {
        return None;
    }
    Some(
        bytes
            .iter()
            .fold(0u64, |value, &byte| (value << 8) | u64::from(byte)),
    )
}

/// `readElement(input)`: `{id, len}`; an id of 7 or more bytes is `undefined`.
fn read_element(t: &mut Tokenizer, view: Option<&View>) -> Result<(Option<u64>, u64), Error> {
    let id_field = read_field(t, view)?;
    let mut length_field = read_field(t, view)?;

    length_field[0] ^= (0x80u32 >> (length_field.len() - 1)) as u8;
    let nr_length = 6.min(length_field.len()); // JavaScript can max read 6 bytes integer

    let len = get_uint_be(&length_field[length_field.len() - nr_length..]).unwrap_or(0);
    Ok((get_uint_be(&id_field), len))
}

/// `readChildren(header)`: the DocType text, if found.
fn read_children(t: &mut Tokenizer, header: &View) -> Result<Option<String>, Error> {
    let mut ebml_element_count = 0;
    while header.remaining(t) > 0 {
        ebml_element_count += 1;
        if ebml_element_count > MAXIMUM_EBML_ELEMENT_COUNT {
            return Ok(None);
        }

        // (The unknown-size scan budget does not apply to a buffer.)

        let previous_position = t.position;
        let (id, len) = read_element(t, Some(header))?;

        if id == Some(0x42_82) {
            // `DocType` is a short string ("webm", "matroska", ...), reject implausible lengths to avoid large allocations.
            if len > MAXIMUM_EBML_DOCUMENT_TYPE_SIZE_IN_BYTES {
                return Ok(None);
            }

            let document_type_length =
                safe_bound(len as f64, MAXIMUM_EBML_DOCUMENT_TYPE_SIZE_IN_BYTES as f64)?;
            let raw_value = header.read_token(t, document_type_length as usize)?;
            let text = text_decode_utf8(&raw_value);
            // rawValue.split('\0', 1)[0]
            return Ok(Some(
                text.split('\0').next().unwrap_or_default().to_string(),
            )); // Return DocType
        }

        // ignore payload
        safe_ignore_view(t, header, len as f64, t.size() as f64)?;

        // Safeguard against malformed files: bail if the position did not advance.
        if t.position <= previous_position {
            return Ok(None);
        }
    }
    Ok(None)
}

pub(super) fn detect_ebml(t: &mut Tokenizer) -> Result<Option<&'static str>, Error> {
    let (_, root_length) = read_element(t, None)?;
    let header = View::new(t, root_length);
    let document_type = match read_children(t, &header) {
        Err(Error::Boundary) => return Ok(None),
        Err(error) => return Err(error),
        Ok(document_type) => document_type,
    };

    Ok(match document_type.as_deref() {
        Some("webm") => Some("video/webm"),         // webm
        Some("matroska") => Some("video/matroska"), // mkv
        _ => None,
    })
}
