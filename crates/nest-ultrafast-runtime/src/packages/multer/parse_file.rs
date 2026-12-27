//! `@nestjs/common`'s `ParseFilePipe` (12.5.0 to 12.7.x) with `MaxFileSizeValidator` and
//! `FileTypeValidator`, as `new ParseFilePipe({ ... })` or `ParseFilePipeBuilder`'s
//! `build()` makes it. `FileTypeValidator` matches the type the client sent with
//! `skipMagicNumbersValidation: true`, else the type file-type 22.3.0 detects from the
//! file's bytes ([`crate::packages::file_type`]), with `fallbackToMimetype` and
//! `overrideMimeType`. Functions as `errorMessage` or `message` and `exceptionFactory`
//! are refused by the frontend; so is a `fileType` that `String.prototype.match` would
//! read as more than literal characters, `.` and `|` (and for a regular expression
//! literal: `\/`, `\.` and `^`/`$` at the ends of an alternative, without flags).

use crate::{
    Thrown, Value,
    js::{self, JsString},
    pipeline,
};

/// `(await fileTypeFromBuffer(bytes))?.mime`. Without the `file-type` feature (a native
/// build whose program has no FileTypeValidator reading the bytes, see the translator's
/// `runtime_features`) this is never reached; reaching it anyway is a refusal, not a
/// silent "not detected".
#[cfg(feature = "file-type")]
fn detect(bytes: &[u8]) -> Result<Option<&'static str>, Thrown> {
    Ok(crate::packages::file_type::detect(bytes))
}

#[cfg(not(feature = "file-type"))]
fn detect(_bytes: &[u8]) -> Result<Option<&'static str>, Thrown> {
    Err(Thrown::unsupported(
        "FileTypeValidator in a build without the file-type detector".to_owned(),
    ))
}

/// One validator of the pipe.
#[derive(Clone, Debug, PartialEq)]
pub enum FileValidator {
    /// `new MaxFileSizeValidator({ maxSize, message, errorMessage })`
    MaxSize {
        max_size: f64,
        message: Option<&'static str>,
        error_message: Option<&'static str>,
    },
    /// `new FileTypeValidator({ fileType, skipMagicNumbersValidation, fallbackToMimetype,
    /// overrideMimeType, errorMessage })`
    FileType {
        /// The string, or a regular expression literal's text (`/source/`, what
        /// `${fileType}` gives in the messages) when `regexp`.
        file_type: &'static str,
        regexp: bool,
        error_message: Option<&'static str>,
        skip_magic_numbers_validation: bool,
        fallback_to_mimetype: bool,
        override_mime_type: bool,
    },
}

/// What `FileTypeValidator.isValid(file)` left in its `detectedMimeTypes` for the file,
/// which `buildErrorMessage(file)` reads right after it: nothing (`undefined`: the
/// file's bytes were not read), `null` (nothing detected), or the detected type.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Detected {
    Unset,
    Null,
    Mime(&'static str),
}

/// `new ParseFilePipe({ validators, fileIsRequired, errorHttpStatusCode })`.
#[derive(Clone, Debug, PartialEq)]
pub struct ParseFile {
    /// `errorHttpStatusCode` and the default description of `HttpErrorByCode`'s class.
    pub status: u16,
    pub error: &'static str,
    /// `fileIsRequired ?? true`
    pub file_is_required: bool,
    pub validators: Vec<FileValidator>,
    /// @nestjs/common 12.7.0 or later: the files grouped by field name that
    /// `FileFieldsInterceptor` sets are validated one by one (before, the object is
    /// given to each validator as one file), and an empty `fileType` matches nothing.
    pub from_12_7_0: bool,
}

/// The pipe: an async `transform`.
pub fn pipe(options: ParseFile) -> pipeline::Pipe {
    pipeline::parse_pipe(move |value| transform(&options, value))
}

fn key(name: &str) -> JsString {
    JsString::from(name)
}

fn number_text(n: f64) -> String {
    js::number::to_string(n)
}

/// multer's files, and what holds them, are plain objects. One the application set on the
/// request itself may be an instance of a class or a built-in object, whose keys and
/// inherited properties the checks below do not see.
fn plain(value: &Value) -> Result<(), Thrown> {
    let plain = match value {
        Value::Object(object) => object.borrow().is_plain(),
        Value::Promise(_) | Value::Observable(_) => false,
        _ => true,
    };
    if plain {
        return Ok(());
    }
    Err(Thrown::unsupported(
        "`ParseFilePipe` given an instance of a class or a built-in object that the application set on the request"
            .to_owned(),
    ))
}

/// `transform(value)`
pub fn transform(options: &ParseFile, value: Value) -> Result<Value, Thrown> {
    plain(&value)?;
    let fail =
        |message: &str| Thrown::builtin(options.status, options.error, &[Value::str(message)]);
    let no_files = there_are_no_files_in(&value);
    if no_files && options.file_is_required {
        return Err(fail("File is required"));
    }
    if !no_files && !options.validators.is_empty() {
        // `validateFilesOrFile(value)`
        if let Value::Array(items) = &value {
            let items: Vec<Value> = items.borrow().iter().cloned().collect();
            for file in &items {
                validate(options, file)?;
            }
        } else if options.from_12_7_0 && is_files_by_field(&value) {
            let Value::Object(object) = &value else {
                unreachable!("checked")
            };
            let groups: Vec<Value> = object.borrow().entries().map(|(_, v)| v.clone()).collect();
            for group in groups {
                let Value::Array(items) = group else {
                    unreachable!("checked")
                };
                let items: Vec<Value> = items.borrow().iter().cloned().collect();
                for file in &items {
                    validate(options, file)?;
                }
            }
        } else {
            validate(options, &value)?;
        }
    }
    Ok(value)
}

/// `isNil(value) || isEmptyArray(value) || isObject(value) && Object.keys(value).length === 0`
fn there_are_no_files_in(value: &Value) -> bool {
    match value {
        Value::Undefined | Value::Null => true,
        Value::Array(items) => items.borrow().is_empty(),
        Value::Object(object) => object.borrow().entries().next().is_none(),
        _ => false,
    }
}

/// `isObject(value) && Object.values(value).every(Array.isArray)` (12.7.0)
fn is_files_by_field(value: &Value) -> bool {
    match value {
        Value::Object(object) => object
            .borrow()
            .entries()
            .all(|(_, v)| matches!(v, Value::Array(_))),
        _ => false,
    }
}

/// `validate(file)`: each validator in order, the first that fails throws.
fn validate(options: &ParseFile, file: &Value) -> Result<(), Thrown> {
    plain(file)?;
    for validator in &options.validators {
        let (valid, detected) = is_valid(options, validator, file)?;
        if !valid {
            let message = build_error_message(validator, file, detected);
            return Err(Thrown::builtin(
                options.status,
                options.error,
                &[Value::String(message)],
            ));
        }
    }
    Ok(())
}

/// `'name' in file` of a file (an object).
fn has(file: &Value, name: &str) -> Result<bool, Thrown> {
    match file {
        Value::Object(_) => Ok(file.has_own(&key(name))),
        _ => Err(Thrown::unsupported(format!(
            "a file validator given a value that is no object (`'{name}' in file` throws in Node)"
        ))),
    }
}

fn get(file: &Value, name: &str) -> Value {
    file.get(&key(name)).unwrap_or(Value::Undefined)
}

/// `isValid(file)`, with what it left in `detectedMimeTypes` for the file.
fn is_valid(
    options: &ParseFile,
    validator: &FileValidator,
    file: &Value,
) -> Result<(bool, Detected), Thrown> {
    match validator {
        // `if (!file) return true; return 'size' in file && file.size < maxSize`
        FileValidator::MaxSize { max_size, .. } => {
            if !file.truthy() {
                return Ok((true, Detected::Unset));
            }
            if !has(file, "size")? {
                return Ok((false, Detected::Unset));
            }
            match get(file, "size") {
                Value::Number(size) => Ok((size < *max_size, Detected::Unset)),
                _ => Err(Thrown::unsupported(
                    "a file whose `size` is no number".to_owned(),
                )),
            }
        }
        FileValidator::FileType {
            file_type,
            regexp,
            skip_magic_numbers_validation,
            fallback_to_mimetype,
            override_mime_type,
            ..
        } => {
            let matches = |mimetype: &str| {
                if *regexp {
                    matches_regexp(&file_type[1..file_type.len() - 1], mimetype)
                } else {
                    matches_file_type(file_type, mimetype, options.from_12_7_0)
                }
            };
            // `this.matchesFileType(file.mimetype)`
            let matches_mimetype = || match get(file, "mimetype") {
                Value::String(mimetype) => Ok(matches(&mimetype.to_string_lossy())),
                _ => Err(Thrown::unsupported(
                    "a file whose `mimetype` is no string".to_owned(),
                )),
            };
            // `const isFileValid = !!file && 'mimetype' in file;`
            let is_file_valid = file.truthy() && has(file, "mimetype")?;
            if *skip_magic_numbers_validation {
                return Ok((is_file_valid && matches_mimetype()?, Detected::Unset));
            }
            if !is_file_valid {
                return Ok((false, Detected::Unset));
            }
            // `if (!file.buffer) return fallbackToMimetype ? this.matchesFileType(file.mimetype) : false`
            let buffer = get(file, "buffer");
            if !buffer.truthy() {
                return Ok((
                    *fallback_to_mimetype && matches_mimetype()?,
                    Detected::Unset,
                ));
            }
            // `(await fileTypeFromBuffer(file.buffer))?.mime`: a value that is not a Buffer
            // makes it throw, which is read as nothing detected.
            let detected = match js::node::bytes_of(&buffer) {
                Some(bytes) => detect(&bytes)?,
                None => None,
            };
            match detected {
                Some(mime) => {
                    if *override_mime_type {
                        js::set(file, "mimetype", Value::str(mime))?;
                    }
                    Ok((matches(mime), Detected::Mime(mime)))
                }
                None => Ok((*fallback_to_mimetype && matches_mimetype()?, Detected::Null)),
            }
        }
    }
}

/// `mimetype.match(new RegExp(fileType))` for a regular expression `source` (no flags)
/// of literal characters, `.`, `\/`, `\.` and `|`, with `^` or `$` at the ends of an
/// alternative (the frontend refuses others).
fn matches_regexp(source: &str, mimetype: &str) -> bool {
    let units: Vec<u16> = mimetype.encode_utf16().collect();
    source.split('|').any(|branch| {
        let (at_start, branch) = match branch.strip_prefix('^') {
            Some(rest) => (true, rest),
            None => (false, branch),
        };
        let (at_end, branch) = match branch.strip_suffix('$') {
            Some(rest) => (true, rest),
            None => (false, branch),
        };
        // `None` is `.`: any unit but a line terminator.
        let mut pattern: Vec<Option<u16>> = Vec::new();
        let mut chars = branch.chars();
        while let Some(c) = chars.next() {
            pattern.push(match c {
                '\\' => chars.next().map(|escaped| escaped as u16),
                '.' => None,
                c => Some(c as u16),
            });
        }
        let last = if at_start { 0 } else { units.len() };
        (0..=last).any(|start| {
            let end = start + pattern.len();
            end <= units.len()
                && (!at_end || end == units.len())
                && pattern
                    .iter()
                    .zip(&units[start..end])
                    .all(|(p, &u)| p.map_or(!line_terminator(u), |p| p == u))
        })
    })
}

fn line_terminator(u: u16) -> bool {
    matches!(u, 0x0a | 0x0d | 0x2028 | 0x2029)
}

/// `matchesFileType(mimetype)` for a string `fileType` of literal characters, `.` and
/// `|` (the frontend refuses others): `mimetype === fileType`, else
/// `mimetype.match(/[a-z\d]$/i.test(fileType) ? `(?:${fileType})(?![\w-])` : fileType)`.
pub fn matches_file_type(file_type: &str, mimetype: &str, from_12_7_0: bool) -> bool {
    if from_12_7_0 && file_type.is_empty() {
        return false;
    }
    if mimetype == file_type {
        return true;
    }
    let units: Vec<u16> = mimetype.encode_utf16().collect();
    let guarded = file_type
        .chars()
        .last()
        .is_some_and(|c| c.is_ascii_alphanumeric());
    let branches: Vec<Vec<u16>> = file_type
        .split('|')
        .map(|b| b.encode_utf16().collect())
        .collect();
    let word = |u: u16| {
        u < 128 && {
            let c = u as u8 as char;
            c.is_ascii_alphanumeric() || c == '_' || c == '-'
        }
    };
    for start in 0..=units.len() {
        for branch in &branches {
            let end = start + branch.len();
            if end > units.len() {
                continue;
            }
            let matched = branch.iter().zip(&units[start..end]).all(|(&p, &u)| {
                if p == u16::from(b'.') {
                    !line_terminator(u)
                } else {
                    p == u
                }
            });
            if !matched {
                continue;
            }
            if !guarded || units.get(end).is_none_or(|&u| !word(u)) {
                return true;
            }
        }
    }
    false
}

/// `buildErrorMessage(file)`, given what `isValid(file)` detected.
fn build_error_message(validator: &FileValidator, file: &Value, detected: Detected) -> JsString {
    match validator {
        FileValidator::MaxSize {
            max_size,
            message,
            error_message,
        } => {
            if let Some(text) = error_message.filter(|t| !t.is_empty()) {
                return JsString::from(text);
            }
            if let Some(text) = message.filter(|t| !t.is_empty()) {
                return JsString::from(text);
            }
            let size = if file.is_nullish() {
                Value::Undefined
            } else {
                get(file, "size")
            };
            if size.truthy() {
                let size = match size {
                    Value::Number(n) => number_text(n),
                    _ => unreachable!("a file passes `size < maxSize` only with a number"),
                };
                return JsString::from(
                    format!(
                        "Validation failed (current file size is {size}, expected size is less than {})",
                        number_text(*max_size)
                    )
                    .as_str(),
                );
            }
            JsString::from(
                format!(
                    "Validation failed (expected size is less than {})",
                    number_text(*max_size)
                )
                .as_str(),
            )
        }
        FileValidator::FileType {
            file_type,
            error_message,
            skip_magic_numbers_validation,
            fallback_to_mimetype,
            ..
        } => {
            if let Some(text) = error_message.filter(|t| !t.is_empty()) {
                return JsString::from(text);
            }
            let (mimetype, buffer) = if file.is_nullish() {
                (Value::Undefined, Value::Undefined)
            } else {
                (get(file, "mimetype"), get(file, "buffer"))
            };
            if mimetype.truthy()
                && !buffer.truthy()
                && !fallback_to_mimetype
                && !skip_magic_numbers_validation
            {
                return JsString::from(
                    format!("Validation failed (file buffer is not available; file type validation could not be performed; expected type is {file_type})")
                        .as_str(),
                );
            }
            match detected {
                Detected::Mime(mime) => {
                    return JsString::from(
                        format!("Validation failed (current file type is {mime}, expected type is {file_type})")
                            .as_str(),
                    );
                }
                Detected::Null if !fallback_to_mimetype => {
                    return JsString::from(
                        format!("Validation failed (file type could not be detected from its content; expected type is {file_type})")
                            .as_str(),
                    );
                }
                _ => {}
            }
            // A truthy `mimetype` that is no string is refused by `isValid` before this.
            if let Value::String(mimetype) = &mimetype
                && !mimetype.is_empty()
            {
                let mut text: Vec<u16> = "Validation failed (current file type is "
                    .encode_utf16()
                    .collect();
                text.extend_from_slice(mimetype.units());
                text.extend(format!(", expected type is {file_type})").encode_utf16());
                if *fallback_to_mimetype && !skip_magic_numbers_validation {
                    text.extend(
                        " - magic number detection failed, used mimetype fallback".encode_utf16(),
                    );
                }
                return JsString::from_units(text);
            }
            JsString::from(format!("Validation failed (expected type is {file_type})").as_str())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_that_is_no_plain_object_is_refused() {
        let options = ParseFile {
            status: 400,
            error: "Bad Request",
            file_is_required: true,
            validators: vec![FileValidator::MaxSize {
                max_size: 10.0,
                message: None,
                error_message: None,
            }],
            from_12_7_0: false,
        };
        let sized = Value::object(vec![("size", Value::Number(3.0))]);
        assert!(transform(&options, sized.clone()).is_ok());
        assert!(transform(&options, Value::array(vec![sized.clone()])).is_ok());
        for value in [
            Value::date(0.0),
            js::node::buffer(vec![1]),
            Value::array(vec![sized, Value::date(0.0)]),
        ] {
            assert!(matches!(
                transform(&options, value),
                Err(Thrown::Unsupported(_))
            ));
        }
    }

    #[test]
    fn file_types_match_as_string_match_reads_them() {
        assert!(matches_file_type("jpeg", "image/jpeg", false));
        assert!(matches_file_type("image/jpeg", "image/jpeg", false));
        assert!(!matches_file_type("jpg", "image/jpeg", false));
        assert!(!matches_file_type("audio/wav", "audio/wavpack", false));
        assert!(matches_file_type("png|jpeg", "image/jpeg", false));
        assert!(matches_file_type("image/", "image/png", false));
        assert!(matches_file_type("image/.", "image/png", false));
        assert!(matches_file_type("", "image/png", false));
        assert!(!matches_file_type("", "image/png", true));
        assert!(!matches_file_type("text", "text-x/plain", false));
    }

    #[test]
    fn regular_expressions_match_as_new_reg_exp_reads_them() {
        assert!(matches_regexp("^image\\/", "image/png"));
        assert!(!matches_regexp("^image\\/", "x-image/png"));
        assert!(matches_regexp("jpeg", "image/jpeg2"));
        assert!(matches_regexp("png$|^text", "text/plain"));
        assert!(!matches_regexp("png$", "image/pngx"));
        assert!(matches_regexp("svg\\.x", "image/svg.x"));
        assert!(!matches_regexp("svg\\.x", "image/svg+x"));
        assert!(matches_regexp("svg.x", "image/svg+x"));
        assert!(!matches_regexp("a.b", "a\nb"));
        assert!(matches_regexp("", "x"));
        assert!(matches_regexp("^$", ""));
    }
}
