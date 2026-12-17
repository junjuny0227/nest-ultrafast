//! `@nestjs/common`'s `ParseFilePipe` (12.5.0 to 12.7.x) with `MaxFileSizeValidator` and
//! `FileTypeValidator` (with `skipMagicNumbersValidation: true`: it matches the type the
//! client sent; detecting it from the content needs file-type, which is not ported),
//! as `new ParseFilePipe({ ... })` or `ParseFilePipeBuilder`'s `build()` makes it.
//! Functions as `errorMessage` or `message` and `exceptionFactory` are refused by the
//! frontend; so is a regular expression as `fileType`, and a string `fileType` that
//! `String.prototype.match` would read as more than literal characters, `.` and `|`.

use crate::{
    Thrown, Value,
    js::{self, JsString},
    pipeline,
};

/// One validator of the pipe.
#[derive(Clone, Debug, PartialEq)]
pub enum FileValidator {
    /// `new MaxFileSizeValidator({ maxSize, message, errorMessage })`
    MaxSize {
        max_size: f64,
        message: Option<&'static str>,
        error_message: Option<&'static str>,
    },
    /// `new FileTypeValidator({ fileType, skipMagicNumbersValidation: true, errorMessage })`
    FileType {
        file_type: &'static str,
        error_message: Option<&'static str>,
    },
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

/// `transform(value)`
pub fn transform(options: &ParseFile, value: Value) -> Result<Value, Thrown> {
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
    for validator in &options.validators {
        if !is_valid(options, validator, file)? {
            let message = build_error_message(validator, file);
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

fn is_valid(options: &ParseFile, validator: &FileValidator, file: &Value) -> Result<bool, Thrown> {
    match validator {
        // `if (!file) return true; return 'size' in file && file.size < maxSize`
        FileValidator::MaxSize { max_size, .. } => {
            if !file.truthy() {
                return Ok(true);
            }
            if !has(file, "size")? {
                return Ok(false);
            }
            match get(file, "size") {
                Value::Number(size) => Ok(size < *max_size),
                _ => Err(Thrown::unsupported(
                    "a file whose `size` is no number".to_owned(),
                )),
            }
        }
        // `skipMagicNumbersValidation`: `!!file && 'mimetype' in file &&
        // this.matchesFileType(file.mimetype)`
        FileValidator::FileType { file_type, .. } => {
            if !file.truthy() || !has(file, "mimetype")? {
                return Ok(false);
            }
            match get(file, "mimetype") {
                Value::String(mimetype) => Ok(matches_file_type(
                    file_type,
                    &mimetype.to_string_lossy(),
                    options.from_12_7_0,
                )),
                _ => Err(Thrown::unsupported(
                    "a file whose `mimetype` is no string".to_owned(),
                )),
            }
        }
    }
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
    let line_terminator = |u: u16| matches!(u, 0x0a | 0x0d | 0x2028 | 0x2029);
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

fn build_error_message(validator: &FileValidator, file: &Value) -> JsString {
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
        } => {
            if let Some(text) = error_message.filter(|t| !t.is_empty()) {
                return JsString::from(text);
            }
            let mimetype = if file.is_nullish() {
                Value::Undefined
            } else {
                get(file, "mimetype")
            };
            if let Value::String(mimetype) = &mimetype
                && !mimetype.is_empty()
            {
                let mut text: Vec<u16> = "Validation failed (current file type is "
                    .encode_utf16()
                    .collect();
                text.extend_from_slice(mimetype.units());
                text.extend(format!(", expected type is {file_type})").encode_utf16());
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
}
