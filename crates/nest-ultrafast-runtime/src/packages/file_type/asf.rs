//! `detectAsf` from file-type 22.3.0 `source/detectors/asf.js`: ASF audio, video or the
//! generic type by walking the header objects to the Stream Properties Object.
//! file-type: MIT License, Copyright (c) Sindre Sorhus (the full notice is in
//! `file_type/mod.rs`).

use super::tokenizer::{Error, Tokenizer, check_bytes, safe_ignore};

/// `maximumAsfHeaderObjectCount`.
const MAXIMUM_ASF_HEADER_OBJECT_COUNT: u32 = 512;

/// The `try` block: `Ok(Some(_))` returns a type, `Ok(None)` leaves the loop.
fn walk(t: &mut Tokenizer, is_malformed_asf: &mut bool) -> Result<Option<&'static str>, Error> {
    safe_ignore(t, 30.0, 30.0)?;
    // A buffer's size is known (`isUnknownFileSize` is false).
    let mut asf_header_object_count = 0;
    while t.position + 24 < t.size() {
        asf_header_object_count += 1;
        if asf_header_object_count > MAXIMUM_ASF_HEADER_OBJECT_COUNT {
            break;
        }

        let previous_position = t.position;
        // readHeader(): a 16-byte GUID, then `Number(UINT64_LE)`
        let mut id = [0u8; 16];
        t.read_buffer(&mut id, 16, None, false)?;
        let size = u64::from_le_bytes(t.read_token(8)?.try_into().unwrap_or_default()) as f64;
        let payload = size - 24.0;
        if !payload.is_finite() || payload < 0.0 {
            *is_malformed_asf = true;
            break;
        }

        if check_bytes(
            &id,
            &[
                0x91, 0x07, 0xDC, 0xB7, 0xB7, 0xA9, 0xCF, 0x11, 0x8E, 0xE6, 0x00, 0xC0, 0x0C, 0x20,
                0x53, 0x65,
            ],
        ) {
            // Sync on Stream-Properties-Object (B7DC0791-A9B7-11CF-8EE6-00C00C205365)
            let mut type_id = [0u8; 16];
            t.read_buffer(&mut type_id, 16, None, false)?;

            if check_bytes(
                &type_id,
                &[
                    0x40, 0x9E, 0x69, 0xF8, 0x4D, 0x5B, 0xCF, 0x11, 0xA8, 0xFD, 0x00, 0x80, 0x5F,
                    0x5C, 0x44, 0x2B,
                ],
            ) {
                // Found audio:
                return Ok(Some("audio/x-ms-asf")); // asf
            }

            if check_bytes(
                &type_id,
                &[
                    0xC0, 0xEF, 0x19, 0xBC, 0x4D, 0x5B, 0xCF, 0x11, 0xA8, 0xFD, 0x00, 0x80, 0x5F,
                    0x5C, 0x44, 0x2B,
                ],
            ) {
                // Found video:
                return Ok(Some("video/x-ms-asf")); // asf
            }

            break;
        }

        safe_ignore(t, payload, t.size() as f64)?;

        // Safeguard against malformed files: break if the position did not advance.
        if t.position <= previous_position {
            *is_malformed_asf = true;
            break;
        }
    }
    Ok(None)
}

pub(super) fn detect_asf(t: &mut Tokenizer) -> Result<Option<&'static str>, Error> {
    let mut is_malformed_asf = false;
    match walk(t, &mut is_malformed_asf) {
        Ok(Some(file_type)) => return Ok(Some(file_type)),
        Ok(None) => {}
        // With a known size, a truncated or oversized object is not malformed.
        Err(Error::EndOfStream | Error::HardLimit) => {}
        Err(error) => return Err(error),
    }

    if is_malformed_asf {
        return Ok(None);
    }

    // Default to ASF generic extension
    Ok(Some("application/vnd.ms-asf")) // asf
}
