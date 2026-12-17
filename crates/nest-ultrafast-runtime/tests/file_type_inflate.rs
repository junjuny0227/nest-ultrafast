//! The raw inflate under file-type's ZIP detector (`file_type::decompress_deflate_raw`,
//! `miniz_oxide`) against Node's zlib: `tests/file_type/inflate.mjs` writes >= 100,000
//! seeded raw-deflate streams (zlib's own at every level and strategy, hand-made edge
//! streams, and their mutations) with what @tokenizer/inflate 0.6.1's
//! `ZipHandler.decompressDeflateRaw` (`DecompressionStream('deflate-raw')`) makes of
//! each: the bytes, a `ZipLimitError` (more than 1 MiB), or a failure. This test
//! requires the same outcome, and for bytes the same length and hashes.
//!
//! Needs `node` on PATH (run it under Node 26.15.0 and 22.24.0) and the repository's
//! `node_modules` (@tokenizer/inflate 0.6.1).

#![cfg(feature = "file-type")]

use std::process::Command;

use nest_ultrafast_runtime::packages::file_type::{InflateError, decompress_deflate_raw};

fn hashes(data: &[u8]) -> (u32, u32) {
    let (mut fnv, mut x31) = (0x811C_9DC5u32, 0u32);
    for &byte in data {
        fnv = (fnv ^ u32::from(byte)).wrapping_mul(0x0100_0193);
        x31 = x31.wrapping_mul(31).wrapping_add(u32::from(byte));
    }
    (fnv, x31)
}

#[test]
fn inflate_equals_decompression_stream() {
    let out = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("file-type-inflate.bin");
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/file_type/inflate.mjs");
    let run = Command::new("node")
        .arg(script)
        .arg(&out)
        .output()
        .expect("run node");
    assert!(
        run.status.success(),
        "oracle failed: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    let summary = String::from_utf8_lossy(&run.stdout);
    let records = std::fs::read(&out).expect("oracle output");

    let read = |at: usize| u32::from_le_bytes(records[at..at + 4].try_into().unwrap());
    let (mut compared, mut outcomes) = (0usize, [0usize; 3]);
    let mut mismatches = Vec::new();
    let mut at = 0;
    while at < records.len() {
        let length = read(at) as usize;
        let stream = &records[at + 4..at + 4 + length];
        let tail = at + 4 + length;
        let expected = match records[tail] {
            0 => Ok((read(tail + 1) as usize, (read(tail + 5), read(tail + 9)))),
            1 => Err(InflateError::Limit),
            _ => Err(InflateError::Failed),
        };
        at = tail + 13;

        let actual = decompress_deflate_raw(stream).map(|output| (output.len(), hashes(&output)));
        compared += 1;
        outcomes[match actual {
            Ok(_) => 0,
            Err(InflateError::Limit) => 1,
            Err(InflateError::Failed) => 2,
        }] += 1;
        if actual != expected && mismatches.len() < 30 {
            let head: String = stream
                .iter()
                .take(64)
                .map(|byte| format!("{byte:02x}"))
                .collect();
            mismatches.push(format!(
                "len {length} {head}: node {expected:?}, port {actual:?}"
            ));
        }
    }

    eprintln!(
        "{summary}compared {compared}: bytes {}, limit {}, failed {}",
        outcomes[0], outcomes[1], outcomes[2]
    );
    assert!(compared >= 100_000, "too few streams compared: {compared}");
    assert!(
        mismatches.is_empty(),
        "{} mismatches:\n{}",
        mismatches.len(),
        mismatches.join("\n")
    );
}
