//! The application payload: a program attached to the end of a prebuilt engine binary.
//!
//! ```text
//! [ engine executable ][ zero padding ][ program (LIR JSON) ][ trailer, 32 bytes ][ code signature? ]
//! ```
//!
//! The trailer, little-endian:
//!
//! | bytes  | field                                                     |
//! |--------|-----------------------------------------------------------|
//! | 0..8   | program length                                            |
//! | 8..16  | FNV-1a 64 checksum of the program                         |
//! | 16..20 | [`LIR_VERSION`] of the program                            |
//! | 20..24 | [`FORMAT_VERSION`] of this layout                         |
//! | 24..32 | [`MAGIC`]                                                 |
//!
//! The engine reads its own file from the end, so the engine needs no knowledge of
//! the program's size when it is built, and attaching is a copy plus an append.
//!
//! On macOS the kernel only checks the signature of the pages it maps, so an appended
//! payload does not stop the binary from running, but `codesign` rejects a file whose
//! `__LINKEDIT` segment does not reach the end ("main executable failed strict
//! validation"), and arm64 Macs need a valid signature to distribute or re-sign a
//! binary. [`attach`] therefore drops the engine's (linker-made, ad hoc) signature,
//! appends the payload and grows `__LINKEDIT` over it; signing the result again
//! (`codesign -s - -f`, the CLI does it) then covers the payload too, and puts the new
//! signature after it. [`find`] knows: on a Mach-O file the payload ends where the
//! `LC_CODE_SIGNATURE` data starts, not at the end of the file.
//!
//! The checksum catches truncation and corruption, not tampering: the code signature
//! is what protects the whole file.

use std::fmt;

use crate::LIR_VERSION;

/// The last bytes of an application binary.
pub const MAGIC: [u8; 8] = *b"NUAPPLIR";
/// The version of the layout above.
pub const FORMAT_VERSION: u32 = 1;
pub const TRAILER_LEN: usize = 32;

/// Payload and trailer end on a multiple of this, which is where `codesign` puts the
/// signature (it pads to 16 bytes).
const ALIGN: usize = 16;

/// The marker the engine binary carries so that a build can check, without running
/// it, which LIR version it reads: [`MARKER_PREFIX`], the version (u32 LE), `;`.
pub const MARKER_PREFIX: [u8; 26] = *b"nest-ultrafast-engine:lir=";

/// The marker of an engine that reads [`LIR_VERSION`].
pub const fn marker() -> [u8; 31] {
    let mut out = [0u8; 31];
    let mut i = 0;
    while i < MARKER_PREFIX.len() {
        out[i] = MARKER_PREFIX[i];
        i += 1;
    }
    let version = LIR_VERSION.to_le_bytes();
    let mut j = 0;
    while j < 4 {
        out[MARKER_PREFIX.len() + j] = version[j];
        j += 1;
    }
    out[30] = b';';
    out
}

/// The LIR version an engine binary reads, from its marker.
pub fn engine_lir_version(engine: &[u8]) -> Option<u32> {
    let end = engine
        .windows(MARKER_PREFIX.len())
        .position(|window| window == MARKER_PREFIX)?
        + MARKER_PREFIX.len();
    let version = engine.get(end..end + 4)?;
    (engine.get(end + 4) == Some(&b';'))
        .then(|| u32::from_le_bytes(version.try_into().expect("four bytes")))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PayloadError {
    /// No trailer: an engine without an application.
    Missing,
    /// A trailer, but not one this engine can read, or a payload that does not match it.
    Corrupt(String),
    /// A payload for another LIR version.
    Version { found: u32 },
    /// An engine binary that cannot get a payload.
    Engine(String),
}

impl fmt::Display for PayloadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PayloadError::Missing => f.write_str(
                "this is the nest-ultrafast engine without an application; build one with `nest-ultrafast build --engine`",
            ),
            PayloadError::Corrupt(reason) => write!(f, "the application payload is corrupt: {reason}"),
            PayloadError::Version { found } => write!(
                f,
                "the application was built for LIR version {found}, but this engine runs version {LIR_VERSION}; build it again with the nest-ultrafast that matches this engine"
            ),
            PayloadError::Engine(reason) => write!(f, "cannot attach to this engine: {reason}"),
        }
    }
}

impl std::error::Error for PayloadError {}

/// FNV-1a, 64 bits.
pub fn checksum(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// Whether `binary` is a (thin, 64-bit) Mach-O file: one that must be signed again
/// after [`attach`] before macOS on arm64 runs it.
pub fn is_macho(binary: &[u8]) -> bool {
    binary.get(0..4) == Some(&0xfeed_facf_u32.to_le_bytes()[..])
}

/// The application binary: `engine` with `program` attached. A Mach-O engine loses its
/// code signature and must be signed again (see the module documentation).
pub fn attach(engine: &[u8], program: &[u8]) -> Result<Vec<u8>, PayloadError> {
    if find(engine).is_ok() {
        return Err(PayloadError::Engine(
            "it already carries an application".to_owned(),
        ));
    }
    let mut out = engine.to_vec();
    let macho = macho::unsign(&mut out).map_err(PayloadError::Engine)?;
    let padding = (ALIGN - (out.len() + program.len() + TRAILER_LEN) % ALIGN) % ALIGN;
    out.resize(out.len() + padding, 0);
    out.extend_from_slice(program);
    out.extend_from_slice(&(program.len() as u64).to_le_bytes());
    out.extend_from_slice(&checksum(program).to_le_bytes());
    out.extend_from_slice(&LIR_VERSION.to_le_bytes());
    out.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
    out.extend_from_slice(&MAGIC);
    if let Some(linkedit) = macho {
        macho::cover(&mut out, linkedit).map_err(PayloadError::Engine)?;
    }
    Ok(out)
}

/// The program attached to `binary` (an application binary's whole file).
pub fn find(binary: &[u8]) -> Result<&[u8], PayloadError> {
    let mut end = macho::signature_start(binary).unwrap_or(binary.len());
    // Whatever padding a signer put before its signature.
    let signed_end = end;
    while end > 0 && binary[end - 1] == 0 && signed_end - end < 4096 {
        end -= 1;
    }
    if end < TRAILER_LEN {
        return Err(PayloadError::Missing);
    }
    let trailer = Trailer::read(binary, end);
    if trailer.magic != MAGIC {
        // A damaged magic is told apart from no trailer only by the rest of the trailer
        // checking out (see `intact_without_magic`). Where trailing zeros were skipped,
        // the magic itself may have ended in a zero, so the unskipped end is tried too.
        if [end, signed_end]
            .into_iter()
            .any(|end| intact_without_magic(binary, end))
        {
            return Err(PayloadError::Corrupt(
                "the trailer's magic is damaged, though the program it describes is intact"
                    .to_owned(),
            ));
        }
        return Err(PayloadError::Missing);
    }
    if trailer.format != FORMAT_VERSION {
        return Err(PayloadError::Corrupt(format!(
            "payload format {}, but this engine reads format {FORMAT_VERSION}",
            trailer.format
        )));
    }
    if trailer.version != LIR_VERSION {
        return Err(PayloadError::Version {
            found: trailer.version,
        });
    }
    let program = trailer.program(binary, end).ok_or_else(|| {
        PayloadError::Corrupt(format!(
            "{} bytes of program do not fit in the file",
            trailer.length
        ))
    })?;
    if checksum(program) != trailer.checksum {
        return Err(PayloadError::Corrupt("checksum mismatch".to_owned()));
    }
    Ok(program)
}

/// The fields of the [`TRAILER_LEN`] bytes before `end`, whatever they hold.
struct Trailer {
    length: u64,
    checksum: u64,
    version: u32,
    format: u32,
    magic: [u8; 8],
}

impl Trailer {
    /// `end` must be at least [`TRAILER_LEN`].
    fn read(binary: &[u8], end: usize) -> Trailer {
        let bytes: &[u8; TRAILER_LEN] = binary[end - TRAILER_LEN..end]
            .try_into()
            .expect("TRAILER_LEN bytes");
        let u64_at = |at: usize| u64::from_le_bytes(bytes[at..at + 8].try_into().expect("8 bytes"));
        let u32_at = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().expect("4 bytes"));
        Trailer {
            length: u64_at(0),
            checksum: u64_at(8),
            version: u32_at(16),
            format: u32_at(20),
            magic: bytes[24..32].try_into().expect("8 bytes"),
        }
    }

    /// The `length` bytes before the trailer that ends at `end`, if the file has them.
    fn program<'a>(&self, binary: &'a [u8], end: usize) -> Option<&'a [u8]> {
        let start = (end - TRAILER_LEN).checked_sub(usize::try_from(self.length).ok()?)?;
        Some(&binary[start..end - TRAILER_LEN])
    }
}

/// Whether the bytes before `end` are a trailer that is intact except for its magic:
/// this format version, and a length and FNV-1a 64 checksum that describe the bytes
/// before it. An engine without a program ends with whatever its linker put last (a
/// string table, section headers), so a mere resemblance to the magic, or a length or
/// version field out of range, says nothing; 96 bits that must agree with each other
/// and with the program do.
fn intact_without_magic(binary: &[u8], end: usize) -> bool {
    if end < TRAILER_LEN {
        return false;
    }
    let trailer = Trailer::read(binary, end);
    trailer.format == FORMAT_VERSION
        && trailer
            .program(binary, end)
            .is_some_and(|program| checksum(program) == trailer.checksum)
}

/// Just enough of the Mach-O format (64-bit, little-endian: arm64 and x86_64 macOS) to
/// move the end of `__LINKEDIT` and find the code signature.
mod macho {
    const MH_MAGIC_64: u32 = 0xfeed_facf;
    const HEADER_LEN: usize = 32;
    const LC_SEGMENT_64: u32 = 0x19;
    const LC_CODE_SIGNATURE: u32 = 0x1d;
    /// arm64 pages; a multiple of x86_64's.
    const PAGE: u64 = 0x4000;

    fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
        Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
    }

    fn u64_at(bytes: &[u8], at: usize) -> Option<u64> {
        Some(u64::from_le_bytes(bytes.get(at..at + 8)?.try_into().ok()?))
    }

    fn put_u32(bytes: &mut [u8], at: usize, value: u32) {
        bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }

    fn put_u64(bytes: &mut [u8], at: usize, value: u64) {
        bytes[at..at + 8].copy_from_slice(&value.to_le_bytes());
    }

    /// Where the load commands we care about are.
    struct Layout {
        ncmds: u32,
        sizeofcmds: u32,
        /// The offset of the `__LINKEDIT` `LC_SEGMENT_64` command.
        linkedit: Option<usize>,
        /// The offset of the `LC_CODE_SIGNATURE` command.
        signature: Option<usize>,
    }

    /// `None` for a file that is not a thin 64-bit little-endian Mach-O.
    fn layout(bytes: &[u8]) -> Option<Result<Layout, String>> {
        if u32_at(bytes, 0)? != MH_MAGIC_64 {
            return None;
        }
        let ncmds = u32_at(bytes, 16)?;
        let sizeofcmds = u32_at(bytes, 20)?;
        let mut layout = Layout {
            ncmds,
            sizeofcmds,
            linkedit: None,
            signature: None,
        };
        let mut at = HEADER_LEN;
        for _ in 0..ncmds {
            let (Some(cmd), Some(size)) = (u32_at(bytes, at), u32_at(bytes, at + 4)) else {
                return Some(Err("truncated load commands".to_owned()));
            };
            if size < 8 {
                return Some(Err("invalid load command".to_owned()));
            }
            match cmd {
                LC_SEGMENT_64 if bytes.get(at + 8..at + 24) == Some(b"__LINKEDIT\0\0\0\0\0\0") => {
                    layout.linkedit = Some(at);
                }
                LC_CODE_SIGNATURE => layout.signature = Some(at),
                _ => {}
            }
            at += size as usize;
        }
        Some(Ok(layout))
    }

    /// Where the code signature starts, on a signed Mach-O file.
    pub fn signature_start(bytes: &[u8]) -> Option<usize> {
        let layout = layout(bytes)?.ok()?;
        let dataoff = u32_at(bytes, layout.signature? + 8)? as usize;
        (dataoff <= bytes.len()).then_some(dataoff)
    }

    /// Removes the code signature of a Mach-O file (what `codesign --remove-signature`
    /// does) and checks that `__LINKEDIT` ends the file. Returns where the `__LINKEDIT`
    /// command is, or `None` when `bytes` is not Mach-O.
    pub fn unsign(bytes: &mut Vec<u8>) -> Result<Option<usize>, String> {
        let Some(layout) = layout(bytes) else {
            return Ok(None);
        };
        let mut layout = layout?;
        if let Some(command) = layout.signature {
            let dataoff = u32_at(bytes, command + 8).ok_or("truncated signature command")?;
            let size = u32_at(bytes, command + 4).ok_or("truncated signature command")?;
            // Drop the command: later ones move up, the freed bytes become zero.
            let end = HEADER_LEN + layout.sizeofcmds as usize;
            bytes.copy_within(command + size as usize..end, command);
            bytes[end - size as usize..end].fill(0);
            layout.ncmds -= 1;
            layout.sizeofcmds -= size;
            put_u32(bytes, 16, layout.ncmds);
            put_u32(bytes, 20, layout.sizeofcmds);
            // The signature data is the end of the file.
            if dataoff as usize > bytes.len() {
                return Err("the code signature lies past the end of the file".to_owned());
            }
            bytes.truncate(dataoff as usize);
            layout = self::layout(bytes).ok_or("not Mach-O after removing the signature")??;
            let linkedit = layout.linkedit.ok_or("no __LINKEDIT segment")?;
            let fileoff = u64_at(bytes, linkedit + 40).ok_or("truncated __LINKEDIT")?;
            put_u64(
                bytes,
                linkedit + 48,
                (dataoff as u64).saturating_sub(fileoff),
            );
        }
        let linkedit = layout.linkedit.ok_or("no __LINKEDIT segment")?;
        let fileoff = u64_at(bytes, linkedit + 40).ok_or("truncated __LINKEDIT")?;
        let filesize = u64_at(bytes, linkedit + 48).ok_or("truncated __LINKEDIT")?;
        if fileoff + filesize != bytes.len() as u64 {
            return Err("__LINKEDIT does not end the file".to_owned());
        }
        Ok(Some(linkedit))
    }

    /// Grows `__LINKEDIT` to the end of the file (in the file and in memory).
    pub fn cover(bytes: &mut [u8], linkedit: usize) -> Result<(), String> {
        let vmsize = u64_at(bytes, linkedit + 32).ok_or("truncated __LINKEDIT")?;
        let fileoff = u64_at(bytes, linkedit + 40).ok_or("truncated __LINKEDIT")?;
        let filesize = bytes.len() as u64 - fileoff;
        put_u64(bytes, linkedit + 48, filesize);
        put_u64(
            bytes,
            linkedit + 32,
            vmsize.max(filesize.div_ceil(PAGE) * PAGE),
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn engine() -> Vec<u8> {
        b"#!/not/an/executable\nengine bytes".to_vec()
    }

    #[test]
    fn attaches_and_finds_the_program() {
        let program = br#"{"lirVersion":1}"#;
        let binary = attach(&engine(), program).unwrap();
        assert!(binary.starts_with(&engine()));
        assert_eq!(binary.len() % ALIGN, 0);
        assert_eq!(&binary[binary.len() - 8..], b"NUAPPLIR");
        assert_eq!(find(&binary).unwrap(), program);
    }

    #[test]
    fn an_engine_alone_has_no_program() {
        assert_eq!(find(&engine()), Err(PayloadError::Missing));
        assert_eq!(find(b""), Err(PayloadError::Missing));
        // An engine whose last bytes happen to look like a trailer is still an engine
        // alone: a near-magic, this format version, a length that fits, but no program
        // with that checksum.
        let mut lookalike = engine();
        lookalike.extend_from_slice(&3u64.to_le_bytes());
        lookalike.extend_from_slice(&0u64.to_le_bytes());
        lookalike.extend_from_slice(&LIR_VERSION.to_le_bytes());
        lookalike.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
        lookalike.extend_from_slice(b"NUAPPLIX");
        assert_eq!(find(&lookalike), Err(PayloadError::Missing));
    }

    #[test]
    fn a_damaged_magic_is_told_from_no_trailer() {
        let binary = attach(&engine(), b"{\"program\":1}").unwrap();
        let damaged = Err(PayloadError::Corrupt(
            "the trailer's magic is damaged, though the program it describes is intact".to_owned(),
        ));
        // One flipped bit, and the whole magic overwritten.
        let mut flipped = binary.clone();
        let last = binary.len() - 1;
        flipped[last] ^= 1;
        assert_eq!(find(&flipped), damaged);
        let mut overwritten = binary.clone();
        overwritten[last - 7..].copy_from_slice(b"garbage!");
        assert_eq!(find(&overwritten), damaged);
        // A magic that now ends in zeros, which `find` first skips as signer padding.
        let mut zeroed = binary.clone();
        zeroed[last - 1..].fill(0);
        assert_eq!(find(&zeroed), damaged);
        // The magic and the program both damaged: nothing left to recognize it by, so
        // it reads as no trailer (the format cannot tell these apart).
        let mut both = flipped.clone();
        both[binary.len() - TRAILER_LEN - 3] ^= 0x40;
        assert_eq!(find(&both), Err(PayloadError::Missing));
    }

    #[test]
    fn a_corrupt_payload_is_reported() {
        let binary = attach(&engine(), b"{\"program\":true}").unwrap();
        // One flipped bit in the program.
        let mut flipped = binary.clone();
        flipped[binary.len() - TRAILER_LEN - 3] ^= 0x40;
        assert_eq!(
            find(&flipped),
            Err(PayloadError::Corrupt("checksum mismatch".to_owned()))
        );
        // Truncated at the front: the length points before the file starts.
        let start = binary.len() - TRAILER_LEN - 10;
        assert!(matches!(
            find(&binary[start..]),
            Err(PayloadError::Corrupt(_))
        ));
        // Another layout.
        let mut format = binary.clone();
        format[binary.len() - 12] = 9;
        assert!(matches!(find(&format), Err(PayloadError::Corrupt(_))));
    }

    #[test]
    fn another_lir_version_is_refused() {
        let mut binary = attach(&engine(), b"{}").unwrap();
        let at = binary.len() - 16;
        binary[at..at + 4].copy_from_slice(&(LIR_VERSION + 1).to_le_bytes());
        assert_eq!(
            find(&binary),
            Err(PayloadError::Version {
                found: LIR_VERSION + 1
            })
        );
    }

    #[test]
    fn an_application_cannot_get_a_second_program() {
        let binary = attach(&engine(), b"{}").unwrap();
        assert!(matches!(
            attach(&binary, b"{}"),
            Err(PayloadError::Engine(_))
        ));
    }

    #[test]
    fn zero_padding_before_a_signature_is_skipped() {
        let mut binary = attach(&engine(), b"[1]").unwrap();
        binary.extend_from_slice(&[0; 48]);
        assert_eq!(find(&binary).unwrap(), b"[1]");
    }

    #[test]
    fn checksum_is_fnv1a() {
        assert_eq!(checksum(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(checksum(b"a"), 0xaf63_dc4c_8601_ec8c);
    }

    #[test]
    fn marker_carries_the_version() {
        let mut engine = b"....".to_vec();
        engine.extend_from_slice(&marker());
        engine.extend_from_slice(b"....");
        assert_eq!(engine_lir_version(&engine), Some(LIR_VERSION));
        assert_eq!(engine_lir_version(b"no marker"), None);
    }

    /// A minimal Mach-O: header, `__TEXT`, `__LINKEDIT` and a code signature at the end.
    fn signed_macho() -> Vec<u8> {
        let mut bytes = vec![0u8; 0x1000];
        let put32 =
            |b: &mut Vec<u8>, at: usize, v: u32| b[at..at + 4].copy_from_slice(&v.to_le_bytes());
        let put64 =
            |b: &mut Vec<u8>, at: usize, v: u64| b[at..at + 8].copy_from_slice(&v.to_le_bytes());
        put32(&mut bytes, 0, 0xfeed_facf);
        put32(&mut bytes, 16, 3); // ncmds
        put32(&mut bytes, 20, 72 + 72 + 16); // sizeofcmds
        // __TEXT
        let text = 32;
        put32(&mut bytes, text, 0x19);
        put32(&mut bytes, text + 4, 72);
        bytes[text + 8..text + 14].copy_from_slice(b"__TEXT");
        put64(&mut bytes, text + 48, 0x800);
        // LC_CODE_SIGNATURE before __LINKEDIT, to check that later commands move up.
        let sig = text + 72;
        put32(&mut bytes, sig, 0x1d);
        put32(&mut bytes, sig + 4, 16);
        put32(&mut bytes, sig + 8, 0xF00);
        put32(&mut bytes, sig + 12, 0x100);
        let linkedit = sig + 16;
        put32(&mut bytes, linkedit, 0x19);
        put32(&mut bytes, linkedit + 4, 72);
        bytes[linkedit + 8..linkedit + 18].copy_from_slice(b"__LINKEDIT");
        put64(&mut bytes, linkedit + 32, 0x4000); // vmsize
        put64(&mut bytes, linkedit + 40, 0x800); // fileoff
        put64(&mut bytes, linkedit + 48, 0x800); // filesize: to the end
        bytes[0xF00..].fill(0xAB); // the signature
        bytes
    }

    #[test]
    fn a_macho_engine_loses_its_signature_and_linkedit_covers_the_payload() {
        let engine = signed_macho();
        assert_eq!(macho::signature_start(&engine), Some(0xF00));
        let binary = attach(&engine, b"{\"x\":1}").unwrap();
        // No signature command any more, two commands left.
        assert_eq!(u32::from_le_bytes(binary[16..20].try_into().unwrap()), 2);
        assert_eq!(u32::from_le_bytes(binary[20..24].try_into().unwrap()), 144);
        assert_eq!(macho::signature_start(&binary), None);
        // The old signature bytes are gone.
        assert!(!binary.contains(&0xAB));
        // __LINKEDIT moved up to where the signature command was, and reaches the end.
        let linkedit = 32 + 72;
        assert_eq!(&binary[linkedit + 8..linkedit + 18], b"__LINKEDIT");
        let filesize = u64::from_le_bytes(binary[linkedit + 48..linkedit + 56].try_into().unwrap());
        assert_eq!(0x800 + filesize, binary.len() as u64);
        assert_eq!(find(&binary).unwrap(), b"{\"x\":1}");
    }

    #[test]
    fn after_signing_the_payload_ends_where_the_signature_starts() {
        let engine = signed_macho();
        let mut binary = attach(&engine, b"[true]").unwrap();
        // What `codesign` does: a signature command and the signature after the payload.
        let end = binary.len();
        let sizeofcmds = u32::from_le_bytes(binary[20..24].try_into().unwrap()) as usize;
        let at = 32 + sizeofcmds;
        binary[16..20].copy_from_slice(&3u32.to_le_bytes());
        binary[20..24].copy_from_slice(&((sizeofcmds + 16) as u32).to_le_bytes());
        binary[at..at + 4].copy_from_slice(&0x1du32.to_le_bytes());
        binary[at + 4..at + 8].copy_from_slice(&16u32.to_le_bytes());
        binary[at + 8..at + 12].copy_from_slice(&(end as u32).to_le_bytes());
        binary.extend_from_slice(&[0xCD; 64]);
        assert_eq!(find(&binary).unwrap(), b"[true]");
    }
}
