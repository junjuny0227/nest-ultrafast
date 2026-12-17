//! npm `file-type` 22.3.0's `fileTypeFromBuffer(buffer)?.mime`, the detection
//! `@nestjs/common`'s `FileTypeValidator` runs on an uploaded file's bytes (12.5.0 to
//! 12.7.2 pin file-type exactly at 22.3.0).
//!
//! Ported statement by statement from `file-type/source/index.js` (`FileTypeParser`:
//! `fromBuffer`, `parseTokenizer`, `detectConfident`, `detectImprecise`, the TIFF readers
//! and `scanMpeg`), in source order and with its `return` layout (each return names the
//! `ext` in a comment), so a diff against the next file-type stays mechanical. The deep
//! readers live in [`png`], [`ebml`] and [`asf`] (`source/detectors/*.js`), the strtok3
//! 10.8.0 `BufferTokenizer` in [`tokenizer`], and `source/tokens.js`, `parser.js` and the
//! token-types 6.2.0 reads in [`tokens`]. Only `mime` is observable through Nest, and a
//! throw from file-type reads as "not detected" there (`file-type.validator.js`), so
//! [`detect`] returns the mime or `None`.
//!
//! Quirks kept on purpose (checked against Node in `tests/file_type.rs`):
//! - every `detectConfident`/`detectImprecise` call starts from a ZERO-FILLED 4100-byte
//!   sample (`this.buffer = new Uint8Array(4100)`), and a peek writes only the bytes
//!   that exist, so a check past the end compares with 0 (`[0, 0, 1]` is an icon);
//! - detection reads the whole buffer, not only the sample: ID3 skips its tag and
//!   detects again, a UTF-8 BOM is skipped and detection repeats (at most 256
//!   re-entries), TIFF follows its IFD offset, PNG/EBML/ASF walk their chunks, and ISO
//!   9660 is read at offset 32,769;
//! - gzip is the constant `application/gzip`: `detectGzip` swallows every inflate or
//!   inner-detection failure, and `gz` and `tar.gz` share the mime.
//!
//! ZIP (`PK 03 04`, `detectZip` with `@tokenizer/inflate`) is not ported yet: such an
//! input is [`Refused`] (see [`try_detect`]).
//!
//! file-type and uint8array-extras: MIT License, Copyright (c) Sindre Sorhus
//! <sindresorhus@gmail.com> (https://sindresorhus.com). strtok3, token-types:
//! MIT License, Copyright (c) 2026 Borewit; @borewit/text-codec: MIT License,
//! Copyright (c) 2025 Borewit. Permission is hereby granted, free of charge, to any
//! person obtaining a copy of this software and associated documentation files (the
//! "Software"), to deal in the Software without restriction, including without
//! limitation the rights to use, copy, modify, merge, publish, distribute, sublicense,
//! and/or sell copies of the Software, and to permit persons to whom the Software is
//! furnished to do so, subject to the following conditions: The above copyright notice
//! and this permission notice shall be included in all copies or substantial portions
//! of the Software. THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND,
//! EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
//! FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS
//! OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN
//! AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH
//! THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.

mod asf;
mod ebml;
mod png;
mod tokenizer;
mod tokens;

use tokenizer::{Error, Tokenizer, check_bytes, safe_ignore};

/// `reasonableDetectionSizeInBytes`: the sample every detector call starts from.
const REASONABLE_DETECTION_SIZE_IN_BYTES: usize = 4100;
/// `maximumDetectionReentryCount` (UTF-8 BOM and ID3 re-entries).
const MAXIMUM_DETECTION_REENTRY_COUNT: u32 = 256;
/// `maximumTiffTagCount`.
const MAXIMUM_TIFF_TAG_COUNT: u16 = 512;

/// An input whose detection reaches a part of file-type not ported yet: the `PK 03 04`
/// gate (`detectZip`). The caller answers it as a refusal, never as "not detected".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Refused;

/// `(await fileTypeFromBuffer(bytes))?.mime`, a throw read as `None` (as
/// `FileTypeValidator` reads it). An input [`try_detect`] refuses also gives `None`
/// here: callers that can meet one use [`try_detect`].
pub fn detect(bytes: &[u8]) -> Option<&'static str> {
    try_detect(bytes).ok().flatten()
}

/// [`detect`], with the inputs that reach a part not ported yet ([`Refused`]) told apart.
pub fn try_detect(bytes: &[u8]) -> Result<Option<&'static str>, Refused> {
    // `fromBuffer`: `if (!(buffer?.length > 1)) return;`
    if bytes.len() <= 1 {
        return Ok(None);
    }

    let mut tokenizer = Tokenizer::new(bytes);
    let mut parser = Parser {
        buffer: Vec::new(),
        reentry: 0,
    };
    match parser.parse_tokenizer(&mut tokenizer, 0) {
        Ok(file_type) => Ok(file_type),
        Err(Error::Refused) => Err(Refused),
        // Any other throw leaves `fileTypeFromBuffer`; Nest reads it as "not detected".
        Err(_) => Ok(None),
    }
}

/// `detectGzip(tokenizer)` for an input of known size: it inflates the rest and
/// detects again only to tell `tar.gz` from `gz`, swallows every inflate or inner
/// detection failure, and both answers share this mime.
fn detect_gzip() -> &'static str {
    "application/gzip"
}

/// `FileTypeParser`: `this.buffer` and `this.detectionReentryCount`.
struct Parser {
    buffer: Vec<u8>,
    reentry: u32,
}

type Detected = Result<Option<&'static str>, Error>;

impl Parser {
    /// `parseTokenizer(tokenizer, detectionReentryCount = 0)`, with the detectors
    /// `[core, core.imprecise]` (Nest passes no `customDetectors`).
    fn parse_tokenizer(&mut self, t: &mut Tokenizer, detection_reentry_count: u32) -> Detected {
        self.reentry = detection_reentry_count;
        let initial_position = t.position;
        // Iterate through all file-type detectors
        for imprecise in [false, true] {
            let detected = if imprecise {
                self.detect_imprecise(t)
            } else {
                self.detect_confident(t)
            };
            let file_type = match detected {
                Ok(file_type) => file_type,
                Err(Error::EndOfStream | Error::HardLimit) => return Ok(None),
                Err(error) => return Err(error),
            };

            if file_type.is_some() {
                return Ok(file_type);
            }

            if initial_position != t.position {
                return Ok(None); // Cannot proceed scanning of the tokenizer is at an arbitrary position
            }
        }
        Ok(None)
    }

    fn check(&self, header: &[u8], offset: usize) -> bool {
        check_bytes(&self.buffer[offset.min(self.buffer.len())..], header)
    }

    /// `check(header, {offset, mask})`: `header[i] !== (mask[i] & buffer[i + offset])`,
    /// where a read past the sample is `undefined` and `mask & undefined` is 0.
    fn check_mask(&self, header: &[u8], offset: usize, mask: &[u8]) -> bool {
        header
            .iter()
            .zip(mask)
            .enumerate()
            .all(|(index, (header, mask))| {
                *header == mask & self.buffer.get(index + offset).copied().unwrap_or(0)
            })
    }

    /// `checkString(header, {offset})`: every header here is ASCII, one byte per character.
    fn check_string(&self, header: &[u8], offset: usize) -> bool {
        self.check(header, offset)
    }

    /// `checkString(header, {offset, encoding: 'utf-16be' | 'utf-16le'})`.
    fn check_utf16(&self, header: &[u8], offset: usize, big_endian: bool) -> bool {
        let bytes: Vec<u8> = header
            .iter()
            .flat_map(|&code| if big_endian { [0, code] } else { [code, 0] })
            .collect();
        self.check(&bytes, offset)
    }

    /// `await tokenizer.peekBuffer(this.buffer, {length, mayBeLess: true})`.
    fn peek_sample(&mut self, t: &mut Tokenizer, length: u64) -> Result<usize, Error> {
        t.peek_buffer(&mut self.buffer, length as usize, None, true)
    }

    // Detections with a high degree of certainty in identifying the correct file type
    fn detect_confident(&mut self, t: &mut Tokenizer) -> Detected {
        self.buffer = vec![0; REASONABLE_DETECTION_SIZE_IN_BYTES];

        // A buffer's size is known: `hasUnknownFileSize(tokenizer)` is false, so the
        // early gzip peek for streams does not run.

        self.peek_sample(t, 32)?;

        // -- 2-byte signatures --

        if self.check(&[0x42, 0x4D], 0) {
            return Ok(Some("image/bmp")); // bmp
        }

        if self.check(&[0x0B, 0x77], 0) {
            return Ok(Some("audio/vnd.dolby.dd-raw")); // ac3
        }

        if self.check(&[0x78, 0x01], 0) {
            return Ok(Some("application/x-apple-diskimage")); // dmg
        }

        if self.check(&[0x4D, 0x5A], 0) {
            return Ok(Some("application/x-msdownload")); // exe
        }

        if self.check(&[0x25, 0x21], 0) {
            self.peek_sample(t, 24)?;

            if self.check_string(b"PS-Adobe-", 2) && self.check_string(b" EPSF-", 14) {
                return Ok(Some("application/eps")); // eps
            }

            return Ok(Some("application/postscript")); // ps
        }

        if self.check(&[0x1F, 0xA0], 0) || self.check(&[0x1F, 0x9D], 0) {
            return Ok(Some("application/x-compress")); // Z
        }

        if self.check(&[0xC7, 0x71], 0) {
            return Ok(Some("application/x-cpio")); // cpio
        }

        if self.check(&[0x60, 0xEA], 0) {
            return Ok(Some("application/x-arj")); // arj
        }

        // -- 3-byte signatures --

        if self.check(&[0xEF, 0xBB, 0xBF], 0) {
            // UTF-8-BOM
            if self.reentry >= MAXIMUM_DETECTION_REENTRY_COUNT {
                return Ok(None);
            }

            self.reentry += 1;
            // Strip off UTF-8-BOM
            t.ignore(3);
            return self.detect_confident(t);
        }

        if self.check(&[0x47, 0x49, 0x46], 0) {
            return Ok(Some("image/gif")); // gif
        }

        if self.check(&[0x49, 0x49, 0xBC], 0) {
            return Ok(Some("image/vnd.ms-photo")); // jxr
        }

        if self.check(&[0x1F, 0x8B, 0x8], 0) {
            return Ok(Some(detect_gzip()));
        }

        if self.check(&[0x42, 0x5A, 0x68], 0) {
            return Ok(Some("application/x-bzip2")); // bz2
        }

        if self.check_string(b"ID3", 0) {
            safe_ignore(t, 6.0, 6.0)?; // Skip ID3 header until the header size
            let id3_header_length = tokens::uint32_sync_safe(&t.read_token(4)?);
            // `isUnknownFileSize` is false for a buffer, so the stream bounds never apply.
            if t.position + u64::from(id3_header_length) > t.size() {
                return Ok(Some("audio/mpeg")); // mp3
            }

            match safe_ignore(t, f64::from(id3_header_length), t.size() as f64) {
                Err(Error::EndOfStream) => return Ok(None),
                Err(error) => return Err(error),
                Ok(()) => {}
            }

            if self.reentry >= MAXIMUM_DETECTION_REENTRY_COUNT {
                return Ok(None);
            }

            self.reentry += 1;
            return self.parse_tokenizer(t, self.reentry); // Skip ID3 header, recursion
        }

        // Musepack, SV7
        if self.check_string(b"MP+", 0) {
            return Ok(Some("audio/x-musepack")); // mpc
        }

        if (self.buffer[0] == 0x43 || self.buffer[0] == 0x46) && self.check(&[0x57, 0x53], 1) {
            return Ok(Some("application/x-shockwave-flash")); // swf
        }

        // -- 4-byte signatures --

        // Requires a sample size of 4 bytes
        if self.check(&[0xFF, 0xD8, 0xFF], 0) {
            if self.check(&[0xF7], 3) {
                // JPG7/SOF55, indicating a ISO/IEC 14495 / JPEG-LS file
                return Ok(Some("image/jls")); // jls
            }

            return Ok(Some("image/jpeg")); // jpg
        }

        if self.check(&[0x4F, 0x62, 0x6A, 0x01], 0) {
            return Ok(Some("application/avro")); // avro
        }

        if self.check_string(b"FLIF", 0) {
            return Ok(Some("image/flif")); // flif
        }

        if self.check_string(b"8BPS", 0) {
            return Ok(Some("image/vnd.adobe.photoshop")); // psd
        }

        // Musepack, SV8
        if self.check_string(b"MPCK", 0) {
            return Ok(Some("audio/x-musepack")); // mpc
        }

        if self.check_string(b"FORM", 0) {
            return Ok(Some("audio/aiff")); // aif
        }

        // Core Audio Format (CAF), version 1, followed by the required Audio Description chunk.
        if self.check_string(b"caff", 0)
            && self.check(&[0x00, 0x01], 4)
            && self.check_string(b"desc", 8)
        {
            return Ok(Some("audio/x-caf")); // caf (Non-standard)
        }

        if self.check_string(b"icns", 0) {
            return Ok(Some("image/icns")); // icns
        }

        // Zip-based file formats
        // Need to be before the `zip` check
        if self.check(&[0x50, 0x4B, 0x3, 0x4], 0) {
            // Local file header signature
            return Err(Error::Refused); // `detectZip(tokenizer)`: not ported yet (see `Refused`)
        }

        if self.check_string(b"OggS", 0) {
            // This is an OGG container
            t.ignore(28);
            let mut kind = [0u8; 8];
            t.read_buffer(&mut kind, 8, None, false)?;

            // Needs to be before `ogg` check
            if check_bytes(&kind, &[0x4F, 0x70, 0x75, 0x73, 0x48, 0x65, 0x61, 0x64]) {
                return Ok(Some("audio/ogg; codecs=opus")); // opus
            }

            // If ' theora' in header.
            if check_bytes(&kind, &[0x80, 0x74, 0x68, 0x65, 0x6F, 0x72, 0x61]) {
                return Ok(Some("video/ogg")); // ogv
            }

            // If '\x01video' in header.
            if check_bytes(&kind, &[0x01, 0x76, 0x69, 0x64, 0x65, 0x6F, 0x00]) {
                return Ok(Some("video/ogg")); // ogm
            }

            // If ' FLAC' in header  https://xiph.org/flac/faq.html
            if check_bytes(&kind, &[0x7F, 0x46, 0x4C, 0x41, 0x43]) {
                return Ok(Some("audio/ogg")); // oga
            }

            // 'Speex  ' in header https://en.wikipedia.org/wiki/Speex
            if check_bytes(&kind, &[0x53, 0x70, 0x65, 0x65, 0x78, 0x20, 0x20]) {
                return Ok(Some("audio/ogg")); // spx
            }

            // If '\x01vorbis' in header
            if check_bytes(&kind, &[0x01, 0x76, 0x6F, 0x72, 0x62, 0x69, 0x73]) {
                return Ok(Some("audio/ogg")); // ogg
            }

            // Default OGG container https://www.iana.org/assignments/media-types/application/ogg
            return Ok(Some("application/ogg")); // ogx
        }

        if self.check(&[0x50, 0x4B], 0)
            && [0x3, 0x5, 0x7].contains(&self.buffer[2])
            && [0x4, 0x6, 0x8].contains(&self.buffer[3])
        {
            return Ok(Some("application/zip")); // zip
        }

        if self.check_string(b"MThd", 0) {
            return Ok(Some("audio/midi")); // mid
        }

        if self.check_string(b"wOFF", 0)
            && (self.check(&[0x00, 0x01, 0x00, 0x00], 4) || self.check_string(b"OTTO", 4))
        {
            return Ok(Some("font/woff")); // woff
        }

        if self.check_string(b"wOF2", 0)
            && (self.check(&[0x00, 0x01, 0x00, 0x00], 4) || self.check_string(b"OTTO", 4))
        {
            return Ok(Some("font/woff2")); // woff2
        }

        if self.check(&[0xD4, 0xC3, 0xB2, 0xA1], 0) || self.check(&[0xA1, 0xB2, 0xC3, 0xD4], 0) {
            return Ok(Some("application/vnd.tcpdump.pcap")); // pcap
        }

        // Sony DSD Stream File (DSF)
        if self.check_string(b"DSD ", 0) {
            return Ok(Some("audio/x-dsf")); // dsf (Non-standard)
        }

        if self.check_string(b"LZIP", 0) {
            return Ok(Some("application/lzip")); // lz
        }

        if self.check_string(b"fLaC", 0) {
            return Ok(Some("audio/flac")); // flac
        }

        if self.check(&[0x42, 0x50, 0x47, 0xFB], 0) {
            return Ok(Some("image/bpg")); // bpg
        }

        if self.check_string(b"wvpk", 0) {
            return Ok(Some("audio/wavpack")); // wv
        }

        if self.check_string(b"%PDF", 0) {
            // Assume this is just a normal PDF
            return Ok(Some("application/pdf")); // pdf
        }

        if self.check(&[0x00, 0x61, 0x73, 0x6D], 0) {
            return Ok(Some("application/wasm")); // wasm
        }

        // TIFF, little-endian type
        if self.check(&[0x49, 0x49], 0) {
            let file_type = self.read_tiff_header(t, false)?;
            if file_type.is_some() {
                return Ok(file_type);
            }
        }

        // TIFF, big-endian type
        if self.check(&[0x4D, 0x4D], 0) {
            let file_type = self.read_tiff_header(t, true)?;
            if file_type.is_some() {
                return Ok(file_type);
            }
        }

        if self.check_string(b"MAC ", 0) {
            return Ok(Some("audio/ape")); // ape
        }

        // https://github.com/file/file/blob/master/magic/Magdir/matroska
        if self.check(&[0x1A, 0x45, 0xDF, 0xA3], 0) {
            // Root element: EBML
            return ebml::detect_ebml(t);
        }

        if self.check_string(b"SQLi", 0) {
            return Ok(Some("application/x-sqlite3")); // sqlite
        }

        if self.check(&[0x4E, 0x45, 0x53, 0x1A], 0) {
            return Ok(Some("application/x-nintendo-nes-rom")); // nes
        }

        if self.check_string(b"Cr24", 0) {
            return Ok(Some("application/x-google-chrome-extension")); // crx
        }

        if self.check_string(b"MSCF", 0) || self.check_string(b"ISc(", 0) {
            return Ok(Some("application/vnd.ms-cab-compressed")); // cab
        }

        if self.check(&[0xED, 0xAB, 0xEE, 0xDB], 0) {
            return Ok(Some("application/x-rpm")); // rpm
        }

        if self.check(&[0xC5, 0xD0, 0xD3, 0xC6], 0) {
            return Ok(Some("application/eps")); // eps
        }

        if self.check(&[0x28, 0xB5, 0x2F, 0xFD], 0) {
            return Ok(Some("application/zstd")); // zst
        }

        if self.check(&[0x7F, 0x45, 0x4C, 0x46], 0) {
            return Ok(Some("application/x-elf")); // elf
        }

        if self.check(&[0x21, 0x42, 0x44, 0x4E], 0) {
            return Ok(Some("application/vnd.ms-outlook")); // pst
        }

        if self.check_string(b"PAR1", 0) || self.check_string(b"PARE", 0) {
            return Ok(Some("application/vnd.apache.parquet")); // parquet
        }

        if self.check_string(b"ttcf", 0) {
            return Ok(Some("font/collection")); // ttc
        }

        if self.check(&[0xFE, 0xED, 0xFA, 0xCE], 0) // 32-bit, big-endian
            || self.check(&[0xFE, 0xED, 0xFA, 0xCF], 0) // 64-bit, big-endian
            || self.check(&[0xCE, 0xFA, 0xED, 0xFE], 0) // 32-bit, little-endian
            || self.check(&[0xCF, 0xFA, 0xED, 0xFE], 0)
        // 64-bit, little-endian
        {
            return Ok(Some("application/x-mach-binary")); // macho
        }

        if self.check(&[0x04, 0x22, 0x4D, 0x18], 0) {
            return Ok(Some("application/x-lz4")); // lz4 (Informal, used by freedesktop.org shared-mime-info)
        }

        if self.check_string(b"regf", 0) {
            return Ok(Some("application/x-ft-windows-registry-hive")); // dat
        }

        // SPSS Statistical Data File
        if self.check_string(b"$FL2", 0) || self.check_string(b"$FL3", 0) {
            return Ok(Some("application/x-spss-sav")); // sav
        }

        // -- 5-byte signatures --

        if self.check(&[0x4F, 0x54, 0x54, 0x4F, 0x00], 0) {
            return Ok(Some("font/otf")); // otf
        }

        if self.check_string(b"#!AMR", 0) {
            return Ok(Some("audio/amr")); // amr
        }

        if self.check_string(b"{\\rtf", 0) {
            return Ok(Some("application/rtf")); // rtf
        }

        if self.check(&[0x46, 0x4C, 0x56, 0x01], 0) {
            return Ok(Some("video/x-flv")); // flv
        }

        if self.check_string(b"IMPM", 0) {
            return Ok(Some("audio/x-it")); // it
        }

        if self.check_string(b"-lh0-", 2)
            || self.check_string(b"-lh1-", 2)
            || self.check_string(b"-lh2-", 2)
            || self.check_string(b"-lh3-", 2)
            || self.check_string(b"-lh4-", 2)
            || self.check_string(b"-lh5-", 2)
            || self.check_string(b"-lh6-", 2)
            || self.check_string(b"-lh7-", 2)
            || self.check_string(b"-lzs-", 2)
            || self.check_string(b"-lz4-", 2)
            || self.check_string(b"-lz5-", 2)
            || self.check_string(b"-lhd-", 2)
        {
            return Ok(Some("application/x-lzh-compressed")); // lzh
        }

        // MPEG program stream (PS or MPEG-PS)
        if self.check(&[0x00, 0x00, 0x01, 0xBA], 0) {
            //  MPEG-PS, MPEG-1 Part 1
            if self.check_mask(&[0x21], 4, &[0xF1]) {
                return Ok(Some("video/MP1S")); // mpg (May also be .ps, .mpeg)
            }

            // MPEG-PS, MPEG-2 Part 1
            if self.check_mask(&[0x44], 4, &[0xC4]) {
                return Ok(Some("video/MP2P")); // mpg (May also be .mpg, .m2p, .vob or .sub)
            }
        }

        if self.check_string(b"ITSF", 0) {
            return Ok(Some("application/vnd.ms-htmlhelp")); // chm
        }

        if self.check(&[0xCA, 0xFE, 0xBA, 0xBE], 0) {
            // Java bytecode and Mach-O universal binaries have the same magic number.
            // We disambiguate based on the next 4 bytes, as done by `file`.
            // See https://github.com/file/file/blob/master/magic/Magdir/cafebabe
            let mach_o_architecture_count = tokens::uint32_be(&self.buffer, 4);
            if mach_o_architecture_count > 0 && mach_o_architecture_count <= 30 {
                return Ok(Some("application/x-mach-binary")); // macho
            }

            let java_class_file_major_version = tokens::uint16_be(&self.buffer, 6);
            if java_class_file_major_version > 30 {
                return Ok(Some("application/java-vm")); // class
            }
        }

        if self.check_string(b".RMF", 0) {
            return Ok(Some("application/vnd.rn-realmedia")); // rm
        }

        // -- 5-byte signatures --

        if self.check_string(b"DRACO", 0) {
            return Ok(Some("application/x-ft-draco")); // drc
        }

        // -- 6-byte signatures --

        if self.check(&[0xFD, 0x37, 0x7A, 0x58, 0x5A, 0x00], 0) {
            return Ok(Some("application/x-xz")); // xz
        }

        if self.check_string(b"<?xml ", 0) {
            return Ok(Some("application/xml")); // xml
        }

        if self.check(&[0x37, 0x7A, 0xBC, 0xAF, 0x27, 0x1C], 0) {
            return Ok(Some("application/x-7z-compressed")); // 7z
        }

        if self.check(&[0x52, 0x61, 0x72, 0x21, 0x1A, 0x7], 0)
            && (self.buffer[6] == 0x0 || self.buffer[6] == 0x1)
        {
            return Ok(Some("application/x-rar-compressed")); // rar
        }

        if self.check_string(b"solid ", 0) {
            return Ok(Some("model/stl")); // stl
        }

        if self.check_string(b"AC", 0) {
            let version = &self.buffer[2..6];
            if tokens::is_dwg_version(version) {
                return Ok(Some("image/vnd.dwg")); // dwg
            }
        }

        if self.check_string(b"070707", 0) {
            return Ok(Some("application/x-cpio")); // cpio
        }

        // -- 7-byte signatures --

        if self.check_string(b"BLENDER", 0) {
            return Ok(Some("application/x-blender")); // blend
        }

        if self.check_string(b"!<arch>", 0) {
            t.ignore(8);
            let string = tokens::ascii(&t.read_token(13)?);
            if string == b"debian-binary" {
                return Ok(Some("application/x-deb")); // deb
            }

            return Ok(Some("application/x-unix-archive")); // ar
        }

        if self.check_string(b"WEBVTT", 0)
            && (
                // One of LF, CR, tab, space, or end of file must follow "WEBVTT" per the spec (see `fixture/fixture-vtt-*.vtt` for examples). Note that `\0` is technically the null character (there is no such thing as an EOF character). However, checking for `\0` gives us the same result as checking for the end of the stream.
                [b"\n", b"\r", b"\t", b" ", b"\0"]
                    .iter()
                    .any(|char7| self.check_string(*char7, 6))
            )
        {
            return Ok(Some("text/vtt")); // vtt
        }

        // -- 8-byte signatures --

        if self.check(&[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A], 0) {
            return png::detect_png(t);
        }

        if self.check(&[0x41, 0x52, 0x52, 0x4F, 0x57, 0x31, 0x00, 0x00], 0) {
            return Ok(Some("application/vnd.apache.arrow.file")); // arrow
        }

        if self.check(&[0x67, 0x6C, 0x54, 0x46, 0x02, 0x00, 0x00, 0x00], 0) {
            return Ok(Some("model/gltf-binary")); // glb
        }

        // `mov` format variants
        if self.check(&[0x66, 0x72, 0x65, 0x65], 4) // `free`
            || self.check(&[0x6D, 0x64, 0x61, 0x74], 4) // `mdat` MJPEG
            || self.check(&[0x6D, 0x6F, 0x6F, 0x76], 4) // `moov`
            || self.check(&[0x77, 0x69, 0x64, 0x65], 4)
        // `wide`
        {
            return Ok(Some("video/quicktime")); // mov
        }

        // -- 9-byte signatures --

        if self.check(&[0x49, 0x49, 0x52, 0x4F, 0x08, 0x00, 0x00, 0x00, 0x18], 0) {
            return Ok(Some("image/x-olympus-orf")); // orf
        }

        if self.check_string(b"gimp xcf ", 0) {
            return Ok(Some("image/x-xcf")); // xcf
        }

        // File Type Box (https://en.wikipedia.org/wiki/ISO_base_media_file_format)
        // It's not required to be first, but it's recommended to be. Almost all ISO base media files start with `ftyp` box.
        // `ftyp` box must contain a brand major identifier, which must consist of ISO 8859-1 printable characters.
        // Here we check for 8859-1 printable characters (for simplicity, it's a mask which also catches one non-printable character).
        if self.check_string(b"ftyp", 4) && (self.buffer[8] & 0x60) != 0x00
        // Brand major, first character ASCII?
        {
            // They all can have MIME `video/mp4` except `application/mp4` special-case which is hard to detect.
            // For some cases, we're specific, everything else falls to `video/mp4` with `mp4` extension.
            let brand_major = tokens::brand_major(&self.buffer[8..12]);
            return Ok(Some(match brand_major.as_str() {
                "avif" | "avis" => "image/avif",          // avif
                "mif1" => "image/heif",                   // heic
                "msf1" => "image/heif-sequence",          // heic
                "heic" | "heix" => "image/heic",          // heic
                "hevc" | "hevx" => "image/heic-sequence", // heic
                "qt" => "video/quicktime",                // mov
                "M4V" | "M4VH" | "M4VP" => "video/x-m4v", // m4v
                "M4P" => "video/mp4",                     // m4p
                "M4B" => "audio/mp4",                     // m4b
                "M4A" => "audio/x-m4a",                   // m4a
                "F4V" => "video/mp4",                     // f4v
                "F4P" => "video/mp4",                     // f4p
                "F4A" => "audio/mp4",                     // f4a
                "F4B" => "audio/mp4",                     // f4b
                "crx" => "image/x-canon-cr3",             // cr3
                _ => {
                    if brand_major.starts_with("3g") {
                        if brand_major.starts_with("3g2") {
                            "video/3gpp2" // 3g2
                        } else {
                            "video/3gpp" // 3gp
                        }
                    } else {
                        "video/mp4" // mp4
                    }
                }
            }));
        }

        // -- 10-byte signatures --

        if self.check_string(b"REGEDIT4\r\n", 0) {
            return Ok(Some("application/x-ms-regedit")); // reg
        }

        // -- 12-byte signatures --

        // RIFF file format which might be AVI, WAV, QCP, etc
        if self.check(&[0x52, 0x49, 0x46, 0x46], 0) {
            if self.check_string(b"WEBP", 8) {
                return Ok(Some("image/webp")); // webp
            }

            if self.check(&[0x41, 0x56, 0x49], 8) {
                return Ok(Some("video/vnd.avi")); // avi
            }

            if self.check(&[0x57, 0x41, 0x56, 0x45], 8) {
                return Ok(Some("audio/wav")); // wav
            }

            // QLCM, QCP file
            if self.check(&[0x51, 0x4C, 0x43, 0x4D], 8) {
                return Ok(Some("audio/qcelp")); // qcp
            }
        }

        if self.check(
            &[
                0x49, 0x49, 0x55, 0x00, 0x18, 0x00, 0x00, 0x00, 0x88, 0xE7, 0x74, 0xD8,
            ],
            0,
        ) {
            return Ok(Some("image/x-panasonic-rw2")); // rw2
        }

        // ASF_Header_Object first 80 bytes
        if self.check(
            &[0x30, 0x26, 0xB2, 0x75, 0x8E, 0x66, 0xCF, 0x11, 0xA6, 0xD9],
            0,
        ) {
            return asf::detect_asf(t);
        }

        if self.check(
            &[
                0xAB, 0x4B, 0x54, 0x58, 0x20, 0x31, 0x31, 0xBB, 0x0D, 0x0A, 0x1A, 0x0A,
            ],
            0,
        ) {
            return Ok(Some("image/ktx")); // ktx
        }

        if (self.check(&[0x7E, 0x10, 0x04], 0) || self.check(&[0x7E, 0x18, 0x04], 0))
            && self.check(&[0x30, 0x4D, 0x49, 0x45], 4)
        {
            return Ok(Some("application/x-mie")); // mie
        }

        if self.check(
            &[
                0x27, 0x0A, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            ],
            2,
        ) {
            return Ok(Some("application/x-esri-shape")); // shp
        }

        if self.check(&[0xFF, 0x4F, 0xFF, 0x51], 0) {
            return Ok(Some("image/j2c")); // j2c
        }

        if self.check(
            &[
                0x00, 0x00, 0x00, 0x0C, 0x6A, 0x50, 0x20, 0x20, 0x0D, 0x0A, 0x87, 0x0A,
            ],
            0,
        ) {
            // JPEG-2000 family

            t.ignore(20);
            let kind = tokens::ascii(&t.read_token(4)?);
            return Ok(match &kind[..] {
                b"jp2 " => Some("image/jp2"), // jp2
                b"jpx " => Some("image/jpx"), // jpx
                b"jpm " => Some("image/jpm"), // jpm
                b"mjp2" => Some("image/mj2"), // mj2
                _ => None,
            });
        }

        if self.check(&[0xFF, 0x0A], 0)
            || self.check(
                &[
                    0x00, 0x00, 0x00, 0x0C, 0x4A, 0x58, 0x4C, 0x20, 0x0D, 0x0A, 0x87, 0x0A,
                ],
                0,
            )
        {
            return Ok(Some("image/jxl")); // jxl
        }

        if self.check(&[0xFE, 0xFF], 0) {
            // UTF-16-BOM-BE
            if self.check_utf16(b"<?xml ", 2, true) {
                return Ok(Some("application/xml")); // xml
            }

            return Ok(None); // Some unknown text based format
        }

        if self.check(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1], 0) {
            // Detected Microsoft Compound File Binary File (MS-CFB) Format.
            return Ok(Some("application/x-cfb")); // cfb
        }

        // Direct Stream Digital Interchange File Format (DSDIFF)
        if self.check_string(b"FRM8", 0) && self.check_string(b"DSD ", 12) {
            return Ok(Some("audio/x-dff")); // dff (Non-standard)
        }

        // Increase sample size from 32 to 256.
        self.peek_sample(t, 256.min(t.size()))?;

        if self.check(&[0x61, 0x63, 0x73, 0x70], 36) {
            return Ok(Some("application/vnd.iccprofile")); // icc
        }

        // ACE: requires 14 bytes in the buffer
        if self.check_string(b"**ACE", 7) && self.check_string(b"**", 12) {
            return Ok(Some("application/x-ace-compressed")); // ace
        }

        // -- 15-byte signatures --

        if self.check_string(b"BEGIN:", 0) {
            if self.check_string(b"VCARD", 6) {
                return Ok(Some("text/vcard")); // vcf
            }

            if self.check_string(b"VCALENDAR", 6) {
                return Ok(Some("text/calendar")); // ics
            }
        }

        // `raf` is here just to keep all the raw image detectors together.
        if self.check_string(b"FUJIFILMCCD-RAW", 0) {
            return Ok(Some("image/x-fujifilm-raf")); // raf
        }

        if self.check_string(b"Extended Module:", 0) {
            return Ok(Some("audio/x-xm")); // xm
        }

        if self.check_string(b"Creative Voice File", 0) {
            return Ok(Some("audio/x-voc")); // voc
        }

        if self.check(&[0x04, 0x00, 0x00, 0x00], 0) && self.buffer.len() >= 16 {
            // Rough & quick check Pickle/ASAR
            let json_size = tokens::uint32_le(&self.buffer, 12) as usize;

            // `this.buffer.length` is the sample's 4100, not the file size.
            if json_size > 12 && self.buffer.len() >= json_size + 16 {
                // `try { JSON.parse(new TextDecoder().decode(..)).files } catch {}`
                if tokens::asar_header_has_files(&self.buffer[16..json_size + 16]) {
                    // Final check, assuring Pickle/ASAR format
                    return Ok(Some("application/x-asar")); // asar
                }
            }
        }

        if self.check(
            &[
                0x06, 0x0E, 0x2B, 0x34, 0x02, 0x05, 0x01, 0x01, 0x0D, 0x01, 0x02, 0x01, 0x01, 0x02,
            ],
            0,
        ) {
            return Ok(Some("application/mxf")); // mxf
        }

        if self.check_string(b"SCRM", 44) {
            return Ok(Some("audio/x-s3m")); // s3m
        }

        // Raw MPEG-2 transport stream (188-byte packets)
        if self.check(&[0x47], 0) && self.check(&[0x47], 188) {
            return Ok(Some("video/mp2t")); // mts
        }

        // Blu-ray Disc Audio-Video (BDAV) MPEG-2 transport stream has 4-byte TP_extra_header before each 188-byte packet
        if self.check(&[0x47], 4) && self.check(&[0x47], 196) {
            return Ok(Some("video/mp2t")); // mts
        }

        if self.check(&[0x42, 0x4F, 0x4F, 0x4B, 0x4D, 0x4F, 0x42, 0x49], 60) {
            return Ok(Some("application/x-mobipocket-ebook")); // mobi
        }

        if self.check(&[0x44, 0x49, 0x43, 0x4D], 128) {
            return Ok(Some("application/dicom")); // dcm
        }

        if self.check(
            &[
                0x4C, 0x00, 0x00, 0x00, 0x01, 0x14, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0xC0, 0x00,
                0x00, 0x00, 0x00, 0x00, 0x00, 0x46,
            ],
            0,
        ) {
            return Ok(Some("application/x-ms-shortcut")); // lnk (Informal, used by freedesktop.org shared-mime-info)
        }

        if self.check(
            &[
                0x62, 0x6F, 0x6F, 0x6B, 0x00, 0x00, 0x00, 0x00, 0x6D, 0x61, 0x72, 0x6B, 0x00, 0x00,
                0x00, 0x00,
            ],
            0,
        ) {
            return Ok(Some("application/x-ft-apple.alias")); // alias
        }

        if self.check_string(b"Kaydara FBX Binary  \0", 0) {
            return Ok(Some("application/x-ft-fbx")); // fbx
        }

        if self.check(&[0x4C, 0x50], 34)
            && (self.check(&[0x00, 0x00, 0x01], 8)
                || self.check(&[0x01, 0x00, 0x02], 8)
                || self.check(&[0x02, 0x00, 0x02], 8))
        {
            return Ok(Some("application/vnd.ms-fontobject")); // eot
        }

        if self.check(
            &[
                0x06, 0x06, 0xED, 0xF5, 0xD8, 0x1D, 0x46, 0xE5, 0xBD, 0x31, 0xEF, 0xE7, 0xFE, 0x74,
                0xB7, 0x1D,
            ],
            0,
        ) {
            return Ok(Some("application/x-indesign")); // indd
        }

        // -- 16-byte signatures --

        // JMP files - check for both Little Endian and Big Endian signatures
        if self.check(
            &[
                0xFF, 0xFF, 0x00, 0x00, 0x07, 0x00, 0x00, 0x00, 0x04, 0x00, 0x00, 0x00, 0x01, 0x00,
                0x01, 0x00,
            ],
            0,
        ) || self.check(
            &[
                0x00, 0x00, 0xFF, 0xFF, 0x00, 0x00, 0x00, 0x07, 0x00, 0x00, 0x00, 0x04, 0x00, 0x01,
                0x00, 0x01,
            ],
            0,
        ) {
            return Ok(Some("application/x-jmp-data")); // jmp
        }

        // Increase sample size from 256 to 512
        self.peek_sample(t, 512.min(t.size()))?;

        // Requires a buffer size of 512 bytes
        if (self.check_string(b"ustar", 257)
            && (self.check_string(b"\0", 262) || self.check_string(b" ", 262)))
            || (self.check(&[0, 0, 0, 0, 0, 0], 257)
                && tokens::tar_header_checksum_matches(&self.buffer))
        {
            return Ok(Some("application/x-tar")); // tar
        }

        if self.check(&[0xFF, 0xFE], 0) {
            // UTF-16-BOM-LE
            if self.check_utf16(b"<?xml ", 2, false) {
                return Ok(Some("application/xml")); // xml
            }

            if self.check(&[0xFF, 0x0E], 2) && self.check_utf16(b"SketchUp Model", 4, false) {
                return Ok(Some("application/vnd.sketchup.skp")); // skp
            }

            if self.check_utf16(b"Windows Registry Editor Version 5.00\r\n", 2, false) {
                return Ok(Some("application/x-ms-regedit")); // reg
            }

            return Ok(None); // Some text based format
        }

        if self.check_string(b"-----BEGIN PGP MESSAGE-----", 0) {
            return Ok(Some("application/pgp-encrypted")); // pgp
        }

        // ISO 9660 optical disc image: the Volume Descriptor Set starts at sector 16 (2048-byte
        // sectors). Every descriptor in that set carries the 5-byte standard identifier `CD001`
        // at offset 1, regardless of descriptor type, so checking the first one is sufficient.
        // Only attempted for random-access inputs (buffer/file/blob, or a stream sampled with a
        // large enough `sampleSize`): on an unknown-size stream this offset is far past what's
        // reasonable to buffer just to rule out one format, so it's left undetected there.
        const ISO_STANDARD_IDENTIFIER_OFFSET: u64 = 32_769;
        const ISO_STANDARD_IDENTIFIER_LENGTH: usize = 5;
        // `tokenizer.supportsRandomAccess()` is true for a buffer.
        if t.size() >= ISO_STANDARD_IDENTIFIER_OFFSET + ISO_STANDARD_IDENTIFIER_LENGTH as u64 {
            let mut iso_standard_identifier = [0u8; ISO_STANDARD_IDENTIFIER_LENGTH];
            t.peek_buffer(
                &mut iso_standard_identifier,
                ISO_STANDARD_IDENTIFIER_LENGTH,
                Some(ISO_STANDARD_IDENTIFIER_OFFSET),
                true,
            )?;

            if check_bytes(&iso_standard_identifier, b"CD001") {
                return Ok(Some("application/x-iso9660-image")); // iso
            }
        }
        Ok(None)
    }

    // Detections with limited supporting data, resulting in a higher likelihood of false positives
    fn detect_imprecise(&mut self, t: &mut Tokenizer) -> Detected {
        self.buffer = vec![0; REASONABLE_DETECTION_SIZE_IN_BYTES];
        let file_size = t.size();

        // Read initial sample size of 8 bytes
        self.peek_sample(t, 8.min(file_size))?;

        if self.check(&[0x0, 0x0, 0x1, 0xBA], 0) || self.check(&[0x0, 0x0, 0x1, 0xB3], 0) {
            return Ok(Some("video/mpeg")); // mpg
        }

        if self.check(&[0x00, 0x01, 0x00, 0x00, 0x00], 0) {
            return Ok(Some("font/ttf")); // ttf
        }

        if self.check(&[0x00, 0x00, 0x01, 0x00], 0) {
            return Ok(Some("image/x-icon")); // ico
        }

        if self.check(&[0x00, 0x00, 0x02, 0x00], 0) {
            return Ok(Some("image/x-icon")); // cur
        }
        // Adjust buffer to `mpegOffsetTolerance`, plus the 4 bytes of the frame header itself
        // (Nest passes no options: `mpegOffsetTolerance` is 0, so only depth 0 is scanned).
        self.peek_sample(t, 4.min(file_size))?;

        // Check MPEG 1 or 2 Layer 3 header, or 'layer 0' for ADTS (MPEG sync-word 0xFFE)
        // (`this.buffer.length >= 4` always holds.)
        Ok(self.scan_mpeg(0))
    }

    /// `readTiffTag(isBigEndian)`.
    fn read_tiff_tag(&mut self, t: &mut Tokenizer, is_big_endian: bool) -> Detected {
        let tag_id = tokens::uint16(&t.read_token(2)?, 0, is_big_endian);
        t.ignore(10);
        Ok(match tag_id {
            50_341 => Some("image/x-sony-arw"),  // arw
            50_706 => Some("image/x-adobe-dng"), // dng
            _ => None,
        })
    }

    /// `readTiffIFD(isBigEndian)`.
    fn read_tiff_ifd(&mut self, t: &mut Tokenizer, is_big_endian: bool) -> Detected {
        let number_of_tags = tokens::uint16(&t.read_token(2)?, 0, is_big_endian);
        if number_of_tags > MAXIMUM_TIFF_TAG_COUNT {
            return Ok(None);
        }

        // (The tag-count bound for unknown-size streams does not apply to a buffer.)

        for _ in 0..number_of_tags {
            let file_type = self.read_tiff_tag(t, is_big_endian)?;
            if file_type.is_some() {
                return Ok(file_type);
            }
        }
        Ok(None)
    }

    /// `readTiffHeader(isBigEndian)`, reading the sample's header and following the
    /// IFD offset through the whole file.
    fn read_tiff_header(&mut self, t: &mut Tokenizer, is_big_endian: bool) -> Detected {
        let tiff_file_type = Some("image/tiff"); // tif

        let version = tokens::uint16(&self.buffer, 2, is_big_endian);
        let ifd_offset = tokens::uint32(&self.buffer, 4, is_big_endian);

        if version == 42 {
            // TIFF file header
            if ifd_offset >= 6 {
                if self.check_string(b"CR", 8) {
                    return Ok(Some("image/x-canon-cr2")); // cr2
                }

                if ifd_offset >= 8 {
                    let some_id1 = tokens::uint16(&self.buffer, 8, is_big_endian);
                    let some_id2 = tokens::uint16(&self.buffer, 10, is_big_endian);

                    if (some_id1 == 0x1C && some_id2 == 0xFE)
                        || (some_id1 == 0x1F && some_id2 == 0x0B)
                    {
                        return Ok(Some("image/x-nikon-nef")); // nef
                    }
                }
            }

            // (The stream-only IFD offset bound does not apply to a buffer.)
            let maximum_tiff_offset = t.size() as f64;

            match safe_ignore(t, f64::from(ifd_offset), maximum_tiff_offset) {
                Err(Error::EndOfStream) => return Ok(None),
                Err(error) => return Err(error),
                Ok(()) => {}
            }

            let file_type = match self.read_tiff_ifd(t, is_big_endian) {
                Err(Error::EndOfStream) => return Ok(None),
                Err(error) => return Err(error),
                Ok(file_type) => file_type,
            };

            return Ok(file_type.or(tiff_file_type));
        }

        if version == 43 {
            // Big TIFF file header
            return Ok(tiff_file_type);
        }
        Ok(None)
    }

    /// `scanMpeg(offset)`: MPEG 1 or 2 Layer 3 header, or 'layer 0' for ADTS (MPEG
    /// sync-word 0xFFE).
    fn scan_mpeg(&self, offset: usize) -> Option<&'static str> {
        if self.check_mask(&[0xFF, 0xE0], offset, &[0xFF, 0xE0]) {
            // Both (ADTS) MPEG-2 and MPEG-4 are AAC
            if self.check_mask(&[0x10], offset + 1, &[0x16]) {
                return Some("audio/aac"); // aac
            }

            // An MPEG-1 Layer I header with CRC protection enabled is byte-identical to a UTF-16 LE BOM, so text files cannot be told apart from audio. `file(1)` disables MPEG-1 Layer I detection completely for this reason; we only drop the colliding variant.
            if self.check(&[0xFF, 0xFE], offset) {
                return None;
            }

            // Reject the reserved MPEG version `01`
            if self.check_mask(&[0x08], offset + 1, &[0x18]) {
                return None;
            }

            // Reject the `bad` (`1111`) bitrate index
            if self.check_mask(&[0xF0], offset + 2, &[0xF0]) {
                return None;
            }

            // Reject the reserved sampling frequency `11`
            if self.check_mask(&[0x0C], offset + 2, &[0x0C]) {
                return None;
            }

            // MPEG 1 or 2 Layer 3 header
            // Check for MPEG layer 3
            if self.check_mask(&[0x02], offset + 1, &[0x06]) {
                return Some("audio/mpeg"); // mp3
            }

            // Check for MPEG layer 2
            if self.check_mask(&[0x04], offset + 1, &[0x06]) {
                return Some("audio/mpeg"); // mp2
            }

            // Check for MPEG layer 1
            if self.check_mask(&[0x06], offset + 1, &[0x06]) {
                return Some("audio/mpeg"); // mp1
            }
        }
        None
    }
}
