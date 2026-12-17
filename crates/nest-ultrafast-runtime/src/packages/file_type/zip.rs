//! file-type 22.3.0's `source/detectors/zip.js` (`detectZip`) and the part of
//! @tokenizer/inflate 0.6.1 it runs (`lib/ZipHandler.js` with `useCentralDirectory:
//! false`, `lib/ZipToken.js`, `lib/ZipLimitError.js`), ported statement by statement.
//!
//! The walk reads the local file headers in file order (at most 1024 entries), scans for
//! a data descriptor when an entry's compressed size is 0 (at most 1 MiB, also in total),
//! and inflates only the two text entries file-type reads, `mimetype` and
//! `[Content_Types].xml` (stored or deflate, at most 1 MiB in and out). The raw inflate
//! is `miniz_oxide`'s; `tests/file_type_inflate.rs` compares it with Node's
//! `DecompressionStream('deflate-raw')` (through `ZipHandler.decompressDeflateRaw`) on
//! mutated streams. The text is decoded and compared with the runtime's own JS
//! built-ins: `new TextDecoder('utf-8').decode()` (BOM dropped, invalid sequences
//! replaced), `String.prototype.trim` and the full Unicode `toLowerCase`.
//!
//! An error the walk throws is sorted by zip.js's `isRecoverableZipError` table
//! ([`Thrown::is_recoverable`]): a recoverable one ends the walk and the fallbacks run
//! (directory names, iWork entries, then `application/zip`); any other leaves
//! `detectZip`, and Nest reads the throw as "not detected".
//!
//! @tokenizer/inflate: MIT License, Copyright (c) 2024 Borewit; file-type: MIT License,
//! Copyright (c) Sindre Sorhus (the full notice is in `file_type/mod.rs`).

use crate::js::{JsString, Value, number, string_methods};

use super::tokenizer::{Error, Tokenizer};
use super::tokens::{text_decode_utf8, uint32_le};

const MAXIMUM_ZIP_ENTRY_SIZE_IN_BYTES: f64 = 1024.0 * 1024.0;
const MAXIMUM_ZIP_ENTRY_COUNT: f64 = 1024.0;
const MAXIMUM_ZIP_TEXT_ENTRY_SIZE_IN_BYTES: f64 = MAXIMUM_ZIP_ENTRY_SIZE_IN_BYTES;

/// ZipHandler's `syncBufferSize`.
const SYNC_BUFFER_SIZE: usize = 256 * 1024;

/// `Signature` (ZipToken.js).
const LOCAL_FILE_HEADER: u32 = 0x0403_4b50;
const DATA_DESCRIPTOR: u32 = 0x0807_4b50;
const CENTRAL_FILE_HEADER: u32 = 0x0201_4b50;
const END_OF_CENTRAL_DIRECTORY: u32 = 0x0605_4b50;
/// `LocalFileHeaderToken.len`, `DataDescriptor.len`.
const LOCAL_FILE_HEADER_LEN: usize = 30;
const DATA_DESCRIPTOR_LEN: usize = 16;

/// The options `detectZip` gives `new ZipHandler(tokenizer, {...})` for an input of
/// known size (`hasUnknownFileSize(tokenizer)` is false for a buffer); an option it
/// leaves out is `Number.POSITIVE_INFINITY`.
fn limit(name: &str) -> f64 {
    match name {
        "maxEntryCount" => MAXIMUM_ZIP_ENTRY_COUNT,
        "maxTotalScanBytes" => f64::INFINITY,
        "maxTotalDataDescriptorScanBytes" => MAXIMUM_ZIP_ENTRY_SIZE_IN_BYTES,
        "maxSkippedEntrySize" => f64::INFINITY,
        "maxDataDescriptorScanBytes" => MAXIMUM_ZIP_ENTRY_SIZE_IN_BYTES,
        "maxCompressedSize" => MAXIMUM_ZIP_TEXT_ENTRY_SIZE_IN_BYTES,
        "maxUncompressedSize" => MAXIMUM_ZIP_TEXT_ENTRY_SIZE_IN_BYTES,
        _ => unreachable!("no ZipHandler limit named {name}"),
    }
}

/// What the ZIP walk can throw, by the tests `isRecoverableZipError` and
/// `isZipScanLimitError` make on it.
#[derive(Debug)]
enum Thrown {
    /// strtok3's `EndOfStreamError`.
    EndOfStream,
    /// file-type's `ParserHardLimitError`.
    HardLimit,
    /// `new ZipLimitError(limit, ...)`: `error.limit` is the option's name.
    Limit(&'static str),
    /// `new Error(message)` (ZipHandler's own errors).
    Error(String),
    /// `new TypeError('Failed to deflate ZIP entry: ...')` (`decompressDeflateRaw`).
    Deflate,
    /// Anything else (a tokenizer error no test here names).
    Other,
}

impl From<Error> for Thrown {
    fn from(error: Error) -> Thrown {
        match error {
            Error::EndOfStream => Thrown::EndOfStream,
            Error::HardLimit => Thrown::HardLimit,
            Error::Boundary | Error::Thrown => Thrown::Other,
        }
    }
}

const RECOVERABLE_ZIP_ERROR_MESSAGES: [&str; 3] = [
    "Unexpected signature",
    "Encrypted ZIP",
    "Expected Central-File-Header signature",
];
const RECOVERABLE_ZIP_ERROR_MESSAGE_PREFIXES: [&str; 2] = [
    "Unsupported ZIP compression method:",
    "Expected data-descriptor-signature at position ",
];

impl Thrown {
    /// `isRecoverableZipError(error)`. The `recoverableZipErrorCodes` (`Z_BUF_ERROR`,
    /// `Z_DATA_ERROR`, `ERR_INVALID_STATE`) never reach it: `decompressDeflateRaw`
    /// wraps every inflate error in a `TypeError` without a `code`.
    fn is_recoverable(&self) -> bool {
        match self {
            Thrown::EndOfStream | Thrown::HardLimit | Thrown::Limit(_) => true,
            // `error instanceof TypeError && error.message.startsWith('Failed to deflate ZIP entry:')`
            Thrown::Deflate => true,
            Thrown::Error(message) => {
                RECOVERABLE_ZIP_ERROR_MESSAGES.contains(&message.as_str())
                    || RECOVERABLE_ZIP_ERROR_MESSAGE_PREFIXES
                        .iter()
                        .any(|prefix| message.starts_with(prefix))
            }
            Thrown::Other => false,
        }
    }

    /// `isZipScanLimitError(error)`.
    fn is_scan_limit(&self) -> bool {
        matches!(
            self,
            Thrown::Limit(
                "maxTotalScanBytes"
                    | "maxTotalDataDescriptorScanBytes"
                    | "maxDataDescriptorScanBytes"
                    | "maxSkippedEntrySize"
            )
        )
    }
}

/// `LocalFileHeaderToken.get(array)` plus the `filename` ZipHandler reads after it.
struct LocalFileHeader {
    data_descriptor: bool,
    compressed_method: u16,
    compressed_size: u32,
    uncompressed_size: u32,
    extra_field_length: u16,
    filename: String,
}

/// The text entries `detectZip` hands a `handler` for.
#[derive(Clone, Copy)]
enum Handler {
    Mimetype,
    ContentTypes,
}

/// What the `unzip` callback returns: `{stop, handler}`.
struct Next {
    stop: bool,
    handler: Option<Handler>,
}

/// `checkLimit(limit, size)`.
fn check_limit(name: &'static str, size: f64) -> Result<(), Thrown> {
    if size > limit(name) {
        return Err(Thrown::Limit(name));
    }
    Ok(())
}

/// The failures of [`decompress_deflate_raw`].
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InflateError {
    /// `ZipLimitError('maxUncompressedSize')`: more than 1 MiB came out.
    Limit,
    /// `TypeError('Failed to deflate ZIP entry: ...')`: zlib refused the stream.
    Failed,
}

/// `decompressDeflateRaw(data)` with `maxUncompressedSize` 1 MiB: the stream through
/// `DecompressionStream('deflate-raw')`, whose end is the end of the final block (bytes
/// after it are `ERR_TRAILING_JUNK_AFTER_STREAM_END`, which ZipHandler accepts).
#[doc(hidden)]
pub fn decompress_deflate_raw(data: &[u8]) -> Result<Vec<u8>, InflateError> {
    let maximum = MAXIMUM_ZIP_TEXT_ENTRY_SIZE_IN_BYTES as usize;
    // One byte over the limit tells "exactly 1 MiB" from "more".
    match miniz_oxide::inflate::decompress_to_vec_with_limit(data, maximum + 1) {
        Ok(output) if output.len() > maximum => Err(InflateError::Limit),
        Ok(output) => Ok(output),
        Err(error) if error.status == miniz_oxide::inflate::TINFLStatus::HasMoreOutput => {
            Err(InflateError::Limit)
        }
        Err(_) => Err(InflateError::Failed),
    }
}

/// `new ZipHandler(tokenizer, options)` over the buffer.
struct ZipHandler<'t, 'a> {
    tokenizer: &'t mut Tokenizer<'a>,
    sync_buffer: Vec<u8>,
    scanned_bytes: f64,
    descriptor_scanned_bytes: f64,
}

impl ZipHandler<'_, '_> {
    fn reset_traversal(&mut self) {
        self.scanned_bytes = 0.0;
        self.descriptor_scanned_bytes = 0.0;
    }

    fn consume_bytes(&mut self, length: usize) -> Result<(), Thrown> {
        check_limit("maxTotalScanBytes", self.scanned_bytes + length as f64)?;
        self.scanned_bytes += length as f64;
        Ok(())
    }

    fn read_token(&mut self, len: usize) -> Result<Vec<u8>, Thrown> {
        self.consume_bytes(len)?;
        Ok(self.tokenizer.read_token(len)?)
    }

    fn ignore(&mut self, length: usize) -> Result<(), Thrown> {
        self.consume_bytes(length)?;
        self.tokenizer.ignore(length as u64);
        Ok(())
    }

    /// `readData(length)`: `tokenizer.readBuffer(new Uint8Array(length))`, which throws
    /// `EndOfStreamError` when fewer bytes are left.
    fn read_data(&mut self, length: usize) -> Result<Vec<u8>, Thrown> {
        self.consume_bytes(length)?;
        if (length as u64)
            > self
                .tokenizer
                .size()
                .saturating_sub(self.tokenizer.position)
        {
            return Err(Thrown::EndOfStream);
        }
        let mut data = vec![0; length];
        self.tokenizer.read_buffer(&mut data, length, None, false)?;
        Ok(data)
    }

    fn check_entry_size(&self, header: &LocalFileHeader) -> Result<(), Thrown> {
        check_limit("maxCompressedSize", f64::from(header.compressed_size))?;
        check_limit("maxUncompressedSize", f64::from(header.uncompressed_size))?;
        if header.compressed_method == 0 {
            check_limit("maxUncompressedSize", f64::from(header.compressed_size))?;
        }
        Ok(())
    }

    /// `unzip(fileCb)` without a central directory: local headers in file order.
    fn unzip(&mut self, detection: &mut ZipDetection) -> Result<(), Thrown> {
        self.reset_traversal();
        // `useCentralDirectory: false`: no `centralDirectoryEntries()`.

        // Scan Zip files for local-file-header
        let mut entry_count = 0.0;
        while let Some(zip_header) = self.read_local_file_header()? {
            entry_count += 1.0;
            check_limit("maxEntryCount", entry_count)?;
            let next = detection.file_cb(&zip_header);
            let stop = next.stop;
            self.ignore(usize::from(zip_header.extra_field_length))?;
            if next.handler.is_some() {
                self.check_entry_size(&zip_header)?;
            } else {
                check_limit("maxSkippedEntrySize", f64::from(zip_header.compressed_size))?;
            }
            if zip_header.data_descriptor && zip_header.compressed_size == 0 {
                let mut chunks: Vec<u8> = Vec::new();
                let mut total_size = 0.0;
                let handler = next.handler.is_some();
                let scan_limit = [
                    limit("maxDataDescriptorScanBytes"),
                    limit("maxTotalDataDescriptorScanBytes") - self.descriptor_scanned_bytes,
                    limit("maxTotalScanBytes") - self.scanned_bytes,
                    if handler {
                        f64::INFINITY
                    } else {
                        limit("maxSkippedEntrySize")
                    },
                    if handler {
                        limit("maxCompressedSize")
                    } else {
                        f64::INFINITY
                    },
                    if handler && zip_header.compressed_method == 0 {
                        limit("maxUncompressedSize")
                    } else {
                        f64::INFINITY
                    },
                ]
                .into_iter()
                .fold(f64::INFINITY, f64::min);
                // Compressed-file-size unknown, scanning for next data-descriptor-signature....
                loop {
                    // Retain a full descriptor overlap so its compressed-size field can be validated.
                    let peek_length = (SYNC_BUFFER_SIZE as f64)
                        .min(scan_limit - total_size + DATA_DESCRIPTOR_LEN as f64);
                    if peek_length < 0.0 {
                        // `subarray(0, negative)` + `peekBuffer`: a RangeError, never reached
                        // (every part of `scanLimit` is checked before `totalSize` grows).
                        return Err(Thrown::Other);
                    }
                    let peek_length = peek_length as usize;
                    let len = self.tokenizer.peek_buffer(
                        &mut self.sync_buffer[..peek_length],
                        peek_length,
                        None,
                        true,
                    )?;
                    let allow_truncated = len < peek_length; // allowTruncatedDataDescriptor: true
                    let next_header_index =
                        find_descriptor(&self.sync_buffer[..len], total_size, allow_truncated);
                    if next_header_index.is_none() && len < DATA_DESCRIPTOR_LEN && !allow_truncated
                    {
                        return Err(Thrown::Error(
                            "Expected data-descriptor-signature before end of input".to_string(),
                        ));
                    }
                    let size = match next_header_index {
                        Some(index) => index,
                        None if allow_truncated => len,
                        None => len - DATA_DESCRIPTOR_LEN + 1,
                    };
                    if size == 0 {
                        break;
                    }
                    check_limit("maxDataDescriptorScanBytes", total_size + size as f64)?;
                    check_limit(
                        "maxTotalDataDescriptorScanBytes",
                        self.descriptor_scanned_bytes + size as f64,
                    )?;
                    if !handler {
                        check_limit("maxSkippedEntrySize", total_size + size as f64)?;
                    }
                    if handler {
                        check_limit("maxCompressedSize", total_size + size as f64)?;
                        if zip_header.compressed_method == 0 {
                            check_limit("maxUncompressedSize", total_size + size as f64)?;
                        }
                        let data = self.read_data(size)?;
                        chunks.extend_from_slice(&data);
                    } else {
                        self.ignore(size)?;
                    }
                    total_size += size as f64;
                    self.descriptor_scanned_bytes += size as f64;
                    if next_header_index.is_some() {
                        break;
                    }
                }
                if let Some(handler) = next.handler {
                    check_limit("maxCompressedSize", total_size)?;
                    self.inflate(&zip_header, chunks, handler, detection)?;
                }
            } else if let Some(handler) = next.handler {
                let file_data = self.read_data(zip_header.compressed_size as usize)?;
                self.inflate(&zip_header, file_data, handler, detection)?;
            } else {
                self.ignore(zip_header.compressed_size as usize)?;
            }
            if zip_header.data_descriptor {
                let data_descriptor = self.read_token(DATA_DESCRIPTOR_LEN)?;
                if uint32_le(&data_descriptor, 0) != DATA_DESCRIPTOR {
                    return Err(Thrown::Error(format!(
                        "Expected data-descriptor-signature at position {}",
                        self.tokenizer.position - DATA_DESCRIPTOR_LEN as u64
                    )));
                }
            }
            if stop {
                break;
            }
        }
        Ok(())
    }

    fn inflate(
        &mut self,
        zip_header: &LocalFileHeader,
        file_data: Vec<u8>,
        handler: Handler,
        detection: &mut ZipDetection,
    ) -> Result<(), Thrown> {
        if zip_header.compressed_method == 0 {
            // Stored (uncompressed)
            check_limit("maxUncompressedSize", file_data.len() as f64)?;
            detection.handle(handler, &file_data);
            return Ok(());
        }
        if zip_header.compressed_method != 8 {
            return Err(Thrown::Error(format!(
                "Unsupported ZIP compression method: {}",
                zip_header.compressed_method
            )));
        }
        let uncompressed_data = match decompress_deflate_raw(&file_data) {
            Ok(data) => data,
            Err(InflateError::Limit) => return Err(Thrown::Limit("maxUncompressedSize")),
            Err(InflateError::Failed) => return Err(Thrown::Deflate),
        };
        detection.handle(handler, &uncompressed_data);
        Ok(())
    }

    /// `readLocalFileHeader()`: the header, `false` (`None`) at a central directory, or
    /// a throw at any other signature.
    fn read_local_file_header(&mut self) -> Result<Option<LocalFileHeader>, Thrown> {
        // `peekToken(UINT32_LE)`: `validateTokenRead` throws when 4 bytes are not left.
        let mut bytes = [0u8; 4];
        self.tokenizer.peek_buffer(&mut bytes, 4, None, false)?;
        let signature = u32::from_le_bytes(bytes);
        if signature == LOCAL_FILE_HEADER {
            let array = self.read_token(LOCAL_FILE_HEADER_LEN)?;
            let u16_le = |offset: usize| u16::from_le_bytes([array[offset], array[offset + 1]]);
            let flags = u16_le(6);
            let filename_length = u16_le(26);
            let mut header = LocalFileHeader {
                data_descriptor: flags & 0x0008 != 0,
                compressed_method: u16_le(8),
                compressed_size: uint32_le(&array, 18),
                uncompressed_size: uint32_le(&array, 22),
                extra_field_length: u16_le(28),
                filename: String::new(),
            };
            // `new StringType(header.filenameLength, 'utf-8')`
            let name = self.read_token(usize::from(filename_length))?;
            header.filename = text_decode_utf8(&name);
            return Ok(Some(header));
        }
        if signature == CENTRAL_FILE_HEADER || signature == END_OF_CENTRAL_DIRECTORY {
            return Ok(None);
        }
        if signature == 0xe011_cfd0 {
            return Err(Thrown::Error("Encrypted ZIP".to_string()));
        }
        Err(Thrown::Error("Unexpected signature".to_string()))
    }
}

/// `findDescriptor(buffer, consumed, allowTruncated)`.
fn find_descriptor(buffer: &[u8], consumed: f64, allow_truncated: bool) -> Option<usize> {
    let last = buffer.len() as i64
        - if allow_truncated {
            4
        } else {
            DATA_DESCRIPTOR_LEN as i64
        };
    (0..=last).map(|i| i as usize).find(|&i| {
        uint32_le(buffer, i) == DATA_DESCRIPTOR
            && (buffer.len() - i < 12 || f64::from(uint32_le(buffer, i + 8)) == consumed + i as f64)
    })
}

/// `createIWorkZipDetectionState()`.
#[derive(Default)]
struct IWorkState {
    has_document_entry: bool,
    has_master_slide_entry: bool,
    has_tables_entry: bool,
    has_calculation_engine_entry: bool,
}

/// `createOpenXmlZipDetectionState()`.
#[derive(Default)]
struct OpenXmlState {
    has_content_types_entry: bool,
    has_parsed_content_types_entry: bool,
    is_parsing_content_types: bool,
    has_unparseable_content_types: bool,
    has_word_directory: bool,
    has_presentation_directory: bool,
    has_spreadsheet_directory: bool,
    has_three_dimensional_model_entry: bool,
}

/// `updateIWorkZipDetectionStateFromFilename(iWorkState, filename)`.
fn update_iwork_state(state: &mut IWorkState, filename: &str) {
    if filename == "Index/Document.iwa" {
        state.has_document_entry = true;
    }
    if filename.starts_with("Index/MasterSlide") {
        state.has_master_slide_entry = true;
    }
    if filename.starts_with("Index/Tables/") {
        state.has_tables_entry = true;
    }
    if filename == "Index/CalculationEngine.iwa" {
        state.has_calculation_engine_entry = true;
    }
}

/// `getIWorkFileTypeFromZipEntries(iWorkState)`.
fn iwork_file_type(state: &IWorkState) -> Option<&'static str> {
    if !state.has_document_entry {
        return None;
    }
    if state.has_master_slide_entry {
        return Some("application/vnd.apple.keynote"); // key
    }
    if state.has_tables_entry {
        return Some("application/vnd.apple.numbers"); // numbers
    }
    Some("application/vnd.apple.pages") // pages
}

/// `getFileTypeFromMimeType(mimeType)`: `mimeType.toLowerCase()`, then the switch.
fn file_type_from_mime_type(mime_type: &JsString) -> Option<&'static str> {
    let Value::String(lower) = string_methods::change_case(mime_type, false) else {
        unreachable!("toLowerCase returns a string");
    };
    let lower = lower.units();
    let is = |text: &str| lower.iter().copied().eq(text.encode_utf16());
    const SAME: [&str; 15] = [
        "application/epub+zip",                                     // epub
        "application/vnd.oasis.opendocument.text",                  // odt
        "application/vnd.oasis.opendocument.text-template",         // ott
        "application/vnd.oasis.opendocument.spreadsheet",           // ods
        "application/vnd.oasis.opendocument.spreadsheet-template",  // ots
        "application/vnd.oasis.opendocument.presentation",          // odp
        "application/vnd.oasis.opendocument.presentation-template", // otp
        "application/vnd.oasis.opendocument.graphics",              // odg
        "application/vnd.oasis.opendocument.graphics-template",     // otg
        "application/vnd.openxmlformats-officedocument.presentationml.slideshow", // ppsx
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet", // xlsx
        "application/vnd.openxmlformats-officedocument.spreadsheetml.template", // xltx
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document", // docx
        "application/vnd.openxmlformats-officedocument.wordprocessingml.template", // dotx
        "application/vnd.openxmlformats-officedocument.presentationml.template", // potx
    ];
    if let Some(mime) = SAME.iter().find(|mime| is(mime)) {
        return Some(mime);
    }
    const RENAMED: [(&str, &str); 10] = [
        (
            "application/vnd.ms-excel.sheet.macroenabled",
            "application/vnd.ms-excel.sheet.macroenabled.12", // xlsm
        ),
        (
            "application/vnd.ms-excel.template.macroenabled",
            "application/vnd.ms-excel.template.macroenabled.12", // xltm
        ),
        (
            "application/vnd.ms-powerpoint.slideshow.macroenabled",
            "application/vnd.ms-powerpoint.slideshow.macroenabled.12", // ppsm
        ),
        (
            "application/vnd.ms-word.document.macroenabled",
            "application/vnd.ms-word.document.macroenabled.12", // docm
        ),
        (
            "application/vnd.ms-word.template.macroenabledtemplate",
            "application/vnd.ms-word.template.macroenabled.12", // dotm
        ),
        (
            "application/vnd.ms-powerpoint.template.macroenabled",
            "application/vnd.ms-powerpoint.template.macroenabled.12", // potm
        ),
        (
            "application/vnd.openxmlformats-officedocument.presentationml.presentation",
            "application/vnd.openxmlformats-officedocument.presentationml.presentation", // pptx
        ),
        (
            "application/vnd.ms-powerpoint.presentation.macroenabled",
            "application/vnd.ms-powerpoint.presentation.macroenabled.12", // pptm
        ),
        ("application/vnd.ms-visio.drawing", "application/vnd.visio"), // vsdx
        (
            "application/vnd.ms-package.3dmanufacturing-3dmodel+xml",
            "model/3mf", // 3mf
        ),
    ];
    RENAMED
        .iter()
        .find(|(case, _)| is(case))
        .map(|(_, mime)| *mime)
}

/// `updateOpenXmlZipDetectionStateFromFilename(openXmlState, filename)`.
fn update_open_xml_state(state: &mut OpenXmlState, filename: &str) {
    if filename.starts_with("word/") {
        state.has_word_directory = true;
    }
    if filename.starts_with("ppt/") {
        state.has_presentation_directory = true;
    }
    if filename.starts_with("xl/") {
        state.has_spreadsheet_directory = true;
    }
    if filename.starts_with("3D/") && filename.ends_with(".model") {
        state.has_three_dimensional_model_entry = true;
    }
}

/// `getOpenXmlFileTypeFromDirectoryNames(openXmlState)`.
fn open_xml_file_type_from_directory_names(state: &OpenXmlState) -> Option<&'static str> {
    if state.has_word_directory {
        return Some("application/vnd.openxmlformats-officedocument.wordprocessingml.document"); // docx
    }
    if state.has_presentation_directory {
        return Some("application/vnd.openxmlformats-officedocument.presentationml.presentation"); // pptx
    }
    if state.has_spreadsheet_directory {
        return Some("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"); // xlsx
    }
    if state.has_three_dimensional_model_entry {
        return Some("model/3mf"); // 3mf
    }
    None
}

/// `getOpenXmlFileTypeFromZipEntries(openXmlState)`.
fn open_xml_file_type_from_zip_entries(state: &OpenXmlState) -> Option<&'static str> {
    // Only use directory-name heuristic when [Content_Types].xml was present in the archive
    // but its handler was skipped (not invoked, not currently running, and not already resolved).
    if !state.has_content_types_entry
        || state.has_unparseable_content_types
        || state.is_parsing_content_types
        || state.has_parsed_content_types_entry
    {
        return None;
    }
    open_xml_file_type_from_directory_names(state)
}

/// `getOpenXmlMimeTypeFromContentTypesXml(xmlContent)` on the decoded UTF-16 text.
fn open_xml_mime_type_from_content_types_xml(xml_content: &JsString) -> Option<JsString> {
    let units = xml_content.units();
    let utf16 = |text: &str| text.encode_utf16().collect::<Vec<u16>>();
    // We only need the `ContentType="...main+xml"` value, so a small string scan is enough.
    let Some(end_position) = string_methods::index_of(units, &utf16(".main+xml\""), 0) else {
        let mime_type = "application/vnd.ms-package.3dmanufacturing-3dmodel+xml";
        let needle = utf16(&format!("ContentType=\"{mime_type}\""));
        if string_methods::index_of(units, &needle, 0).is_some() {
            return Some(JsString::from(mime_type));
        }
        return None;
    };
    let truncated_content = &units[..end_position];
    // If no quote is found, `lastIndexOf` returns -1 and this falls back to the full prefix.
    let first_quote_position = truncated_content
        .iter()
        .rposition(|&unit| unit == u16::from(b'"'));
    let start = first_quote_position.map_or(0, |position| position + 1);
    Some(JsString::from_units(truncated_content[start..].to_vec()))
}

/// `new TextDecoder('utf-8').decode(fileData)` as a JS string: the runtime's
/// `buffer.toString()` decoding after the BOM TextDecoder drops.
fn text_decoder_decode(file_data: &[u8]) -> JsString {
    let bytes = file_data
        .strip_prefix(&[0xEF, 0xBB, 0xBF])
        .unwrap_or(file_data);
    JsString::from_utf8_lossy(bytes)
}

/// The state `detectZip`'s callbacks share.
#[derive(Default)]
struct ZipDetection {
    file_type: Option<&'static str>,
    open_xml: OpenXmlState,
    iwork: IWorkState,
}

impl ZipDetection {
    /// The `unzip(zipHeader => {...})` callback.
    fn file_cb(&mut self, zip_header: &LocalFileHeader) -> Next {
        let filename = zip_header.filename.as_str();
        update_open_xml_state(&mut self.open_xml, filename);
        update_iwork_state(&mut self.iwork, filename);

        // Early exit for Keynote or Numbers when markers are definitive
        if self.iwork.has_document_entry
            && (self.iwork.has_master_slide_entry || self.iwork.has_tables_entry)
        {
            self.file_type = iwork_file_type(&self.iwork);
            return Next {
                stop: true,
                handler: None,
            };
        }

        let is_open_xml_content_types_entry = filename == "[Content_Types].xml";
        let open_xml_file_type_from_entries = open_xml_file_type_from_zip_entries(&self.open_xml);
        if !is_open_xml_content_types_entry && open_xml_file_type_from_entries.is_some() {
            self.file_type = open_xml_file_type_from_entries;
            return Next {
                stop: true,
                handler: None,
            };
        }

        let skip = Next {
            stop: false,
            handler: None,
        };
        match filename {
            "META-INF/mozilla.rsa" => {
                self.file_type = Some("application/x-xpinstall"); // xpi
                Next {
                    stop: true,
                    handler: None,
                }
            }
            "META-INF/MANIFEST.MF" => {
                self.file_type = Some("application/java-archive"); // jar
                Next {
                    stop: true,
                    handler: None,
                }
            }
            "mimetype" => {
                if !can_read_zip_entry_for_detection(zip_header) {
                    return skip;
                }
                Next {
                    stop: true,
                    handler: Some(Handler::Mimetype),
                }
            }
            "[Content_Types].xml" => {
                self.open_xml.has_content_types_entry = true;
                if !can_read_zip_entry_for_detection(zip_header) {
                    self.open_xml.has_unparseable_content_types = true;
                    return skip;
                }
                self.open_xml.is_parsing_content_types = true;
                Next {
                    stop: true,
                    handler: Some(Handler::ContentTypes),
                }
            }
            _ => {
                if is_classes_dex(filename) {
                    self.file_type = Some("application/vnd.android.package-archive"); // apk
                    return Next {
                        stop: true,
                        handler: None,
                    };
                }
                skip
            }
        }
    }

    /// The `async handler(fileData)` of the two text entries.
    fn handle(&mut self, handler: Handler, file_data: &[u8]) {
        // Use TextDecoder to decode the UTF-8 encoded data
        let text = text_decoder_decode(file_data);
        match handler {
            Handler::Mimetype => {
                let mime_type = JsString::from_units(number::trim(text.units()).to_vec());
                self.file_type = file_type_from_mime_type(&mime_type);
            }
            Handler::ContentTypes => {
                if let Some(mime_type) = open_xml_mime_type_from_content_types_xml(&text)
                    && !mime_type.units().is_empty()
                {
                    self.file_type = file_type_from_mime_type(&mime_type);
                }
                self.open_xml.has_parsed_content_types_entry = true;
                self.open_xml.is_parsing_content_types = false;
            }
        }
    }
}

/// `canReadZipEntryForDetection(zipHeader, maximumZipTextEntrySizeInBytes)`: both sizes
/// are uint32 reads, so only the maximum can fail.
fn can_read_zip_entry_for_detection(zip_header: &LocalFileHeader) -> bool {
    [zip_header.compressed_size, zip_header.uncompressed_size]
        .into_iter()
        .all(|size| f64::from(size) <= MAXIMUM_ZIP_TEXT_ENTRY_SIZE_IN_BYTES)
}

/// `/classes\d*\.dex/v.test(filename)`: unanchored, `\d` is an ASCII digit.
fn is_classes_dex(filename: &str) -> bool {
    filename.match_indices("classes").any(|(at, _)| {
        let rest =
            filename[at + "classes".len()..].trim_start_matches(|c: char| c.is_ascii_digit());
        rest.starts_with(".dex")
    })
}

/// `detectZip(tokenizer)`: always a type, or an unrecoverable throw ([`Error::Thrown`]).
pub(super) fn detect_zip(tokenizer: &mut Tokenizer) -> Result<&'static str, Error> {
    let mut detection = ZipDetection::default();
    let mut handler = ZipHandler {
        tokenizer,
        sync_buffer: vec![0; SYNC_BUFFER_SIZE],
        scanned_bytes: 0.0,
        descriptor_scanned_bytes: 0.0,
    };

    if let Err(error) = handler.unzip(&mut detection) {
        if !error.is_recoverable() {
            return Err(Error::Thrown);
        }

        if detection.open_xml.is_parsing_content_types {
            detection.open_xml.is_parsing_content_types = false;
            detection.open_xml.has_unparseable_content_types = true;
        }

        // Producers are free to put [Content_Types].xml after the content entries, so running out of
        // input or budget before reaching it says nothing about whether this is an OOXML file.
        // Guess from the directory names instead.
        if detection.file_type.is_none()
            && (matches!(error, Thrown::EndOfStream | Thrown::HardLimit) || error.is_scan_limit())
            && !detection.open_xml.has_content_types_entry
        {
            detection.file_type = open_xml_file_type_from_directory_names(&detection.open_xml);
        }
    }

    // `hasUnknownFileSize(tokenizer)` is false for a buffer.
    let iwork_file_type = iwork_file_type(&detection.iwork);

    Ok(detection
        .file_type
        .or_else(|| open_xml_file_type_from_zip_entries(&detection.open_xml))
        .or(iwork_file_type)
        .unwrap_or("application/zip")) // zip
}
