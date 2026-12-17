//! file-type 22.3.0 (`packages::file_type`) checked against the installed package in
//! a Node.js process: `tests/file_type/oracle.mjs` generates the inputs (every
//! `check`/`checkString` signature of `source/index.js` found with the TypeScript parser,
//! with truncations, flips and random tails; structured TIFF/PNG/EBML/ASF/ID3/BOM/ASAR/
//! tar/ISO/gzip/... inputs; seeded random and zero-heavy bytes; real files) and writes
//! `(await fileTypeFromBuffer(input))?.mime` for each; this test compares
//! [`file_type::detect`] on every one.
//!
//! Needs `node` on PATH (run it under Node 26.15.0 and 22.24.0) and the repository's
//! `node_modules` (file-type 22.3.0, typescript). Inputs that reach the ZIP gate are
//! refused by the port until ZIP is ported and are counted apart.

use std::process::Command;

use nest_ultrafast_runtime::packages::file_type;

#[test]
fn detect_equals_file_type_from_buffer() {
    let out = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("file-type-oracle.bin");
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/file_type/oracle.mjs");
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

    let (mut compared, mut refused, mut detected) = (0usize, 0usize, 0usize);
    let mut mismatches = Vec::new();
    let mut at = 0;
    while at < records.len() {
        let length = u32::from_le_bytes(records[at..at + 4].try_into().unwrap()) as usize;
        let input = &records[at + 4..at + 4 + length];
        let mime_length = records[at + 4 + length] as usize;
        let mime =
            std::str::from_utf8(&records[at + 5 + length..at + 5 + length + mime_length]).unwrap();
        at += 5 + length + mime_length;
        let expected = (!mime.is_empty()).then_some(mime);
        match file_type::try_detect(input) {
            Err(file_type::Refused) => refused += 1,
            Ok(actual) => {
                compared += 1;
                detected += usize::from(actual.is_some());
                if actual != expected && mismatches.len() < 30 {
                    let head: String = input
                        .iter()
                        .take(48)
                        .map(|byte| format!("{byte:02x}"))
                        .collect();
                    mismatches.push(format!(
                        "len {length} {head}: node {expected:?}, port {actual:?}"
                    ));
                }
                if actual != expected && mismatches.len() >= 30 {
                    mismatches.push(String::new());
                }
            }
        }
    }

    eprintln!("{summary}compared {compared} (detected {detected}), refused (ZIP gate) {refused}");
    assert!(compared > 50_000, "too few inputs compared: {compared}");
    assert!(
        mismatches.is_empty(),
        "{} mismatches:\n{}",
        mismatches.len(),
        mismatches.join("\n")
    );
}
