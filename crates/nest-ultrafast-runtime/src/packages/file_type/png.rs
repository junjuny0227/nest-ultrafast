//! `detectPng` from file-type 22.3.0 `source/detectors/png.js`: PNG or APNG by walking
//! the chunks to the first `IDAT` or `acTL`. file-type: MIT License, Copyright (c) Sindre Sorhus (the full notice is in
//! `file_type/mod.rs`).

use super::tokenizer::{Error, Tokenizer, safe_ignore};

/// `maximumPngChunkCount`.
const MAXIMUM_PNG_CHUNK_COUNT: u32 = 512;

const PNG_FILE_TYPE: Option<&str> = Some("image/png"); // png
const APNG_FILE_TYPE: Option<&str> = Some("image/apng"); // apng

pub(super) fn detect_png(t: &mut Tokenizer) -> Result<Option<&'static str>, Error> {
    // APNG format (https://wiki.mozilla.org/APNG_Specification)
    // 1. Find the first IDAT (image data) chunk (49 44 41 54)
    // 2. Check if there is an "acTL" chunk before the IDAT one (61 63 54 4C)

    t.ignore(8); // ignore PNG signature

    // A buffer's size is known (`isUnknownPngStream` is false): the stream scan budget
    // and chunk-size bound do not apply.
    let mut png_chunk_count = 0;
    let mut has_seen_image_header = false;
    loop {
        png_chunk_count += 1;
        if png_chunk_count > MAXIMUM_PNG_CHUNK_COUNT {
            break;
        }

        let previous_position = t.position;
        // readChunkHeader(): `INT32_BE` length, then a 4-byte latin1 type
        let length = i32::from_be_bytes(t.read_token(4)?.try_into().unwrap_or_default());
        let kind = t.read_token(4)?;
        if length < 0 {
            return Ok(None); // Invalid chunk length
        }

        if kind == b"IHDR" {
            // PNG requires the first real image header to be a 13-byte IHDR chunk.
            if length != 13 {
                return Ok(None);
            }

            has_seen_image_header = true;
        }

        match &kind[..] {
            b"IDAT" => return Ok(PNG_FILE_TYPE),
            b"acTL" => return Ok(APNG_FILE_TYPE),
            _ => {
                if !has_seen_image_header && kind != b"CgBI" {
                    return Ok(None);
                }

                // Ignore chunk-data + CRC
                match safe_ignore(t, f64::from(length) + 4.0, t.size() as f64) {
                    Err(Error::HardLimit | Error::EndOfStream) => return Ok(PNG_FILE_TYPE),
                    Err(error) => return Err(error),
                    Ok(()) => {}
                }
            }
        }

        // Safeguard against malformed files: bail if the position did not advance.
        if t.position <= previous_position {
            break;
        }
        if t.position + 8 >= t.size() {
            break;
        }
    }

    Ok(PNG_FILE_TYPE)
}
