//! The `send` package (1.2.1), which `express.static` (serve-static 2.2.1) and
//! `res.sendFile` use to answer with a file: path checks, dotfiles, index files and
//! extensions, the validator headers, conditional requests, ranges and `HEAD`.
//!
//! `send` is a stream that emits events; serve-static and `res.sendFile` listen to
//! them differently. [`send`] returns what it would emit: the response it pipes, its
//! `'directory'` event, or its `'error'` event with the headers it had set by then.

use std::{fs, io, time::UNIX_EPOCH};

use super::{
    mime,
    swagger::{Missing, Stat, VirtualDir},
};
use crate::{
    express::{Headers, Outgoing, RequestHead},
    js::{self, JsString, date, path},
    middleware::{Error, HttpError},
};

/// `send`'s `dotfiles` option.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Dotfiles {
    Allow,
    Deny,
    #[default]
    Ignore,
}

/// The options `send` reads, as `express.static` passes them on.
#[derive(Clone, Debug)]
pub struct SendOptions {
    pub accept_ranges: bool,
    pub cache_control: bool,
    pub etag: bool,
    pub dotfiles: Dotfiles,
    pub extensions: Vec<String>,
    pub immutable: bool,
    pub index: Vec<String>,
    pub last_modified: bool,
    /// `maxAge` in milliseconds, already limited to 0 ..= one year.
    pub max_age: f64,
    /// `path.resolve(root)`.
    pub root: String,
    /// The files under `root` when they are packed into the binary (Swagger UI's), not
    /// read from the disk.
    pub files: Option<VirtualDir>,
}

impl SendOptions {
    /// `send`'s defaults, as `res.sendFile(file, { root })` uses them.
    pub fn defaults(root: String) -> Self {
        SendOptions {
            accept_ranges: true,
            cache_control: true,
            etag: true,
            dotfiles: Dotfiles::Ignore,
            extensions: Vec::new(),
            immutable: false,
            index: vec!["index.html".to_owned()],
            last_modified: true,
            max_age: 0.0,
            root,
            files: None,
        }
    }
}

/// What `fs.stat()` found.
pub(crate) enum Found {
    Dir,
    /// A file: its size, `mtime` in milliseconds, and where its bytes are in packed files.
    File {
        size: u64,
        mtime: f64,
        offset: u64,
    },
}

/// Why `fs.stat()` failed: Node's error, or a path the binary refuses to answer.
pub(crate) enum NotFound {
    Io(io::Error),
    Refused(String),
}

/// `fs.stat(full)`, on the disk or in the packed files.
pub(crate) fn stat(options: &SendOptions, full: &str) -> Result<Found, NotFound> {
    match &options.files {
        None => fs::metadata(full)
            .map(|meta| {
                if meta.is_dir() {
                    Found::Dir
                } else {
                    Found::File {
                        size: meta.len(),
                        mtime: modified_ms(&meta),
                        offset: 0,
                    }
                }
            })
            .map_err(NotFound::Io),
        Some(files) => match files.stat(full) {
            Ok(Stat::Dir) => Ok(Found::Dir),
            Ok(Stat::File {
                size,
                mtime,
                offset,
            }) => Ok(Found::File {
                size,
                mtime,
                offset,
            }),
            Err(Missing::NotFound) => Err(NotFound::Io(io::ErrorKind::NotFound.into())),
            Err(Missing::NotDirectory) => Err(NotFound::Io(io::ErrorKind::NotADirectory.into())),
            Err(Missing::Refused(what)) => Err(NotFound::Refused(what)),
        },
    }
}

fn refused(what: String) -> Sent {
    Sent::Error {
        error: Error::Thrown(crate::Thrown::unsupported(what)),
        headers: Vec::new(),
        file: false,
    }
}

/// What the send stream does.
#[derive(Debug)]
pub enum Sent {
    /// It piped a response.
    Response(Outgoing),
    /// `'directory'`: the path is a directory (`send` would redirect to it with a
    /// trailing slash, but both of its users listen for this event themselves).
    Directory,
    /// `'error'`, with the headers set on the response before it, and whether a file
    /// had been chosen (`'file'` was emitted).
    Error {
        error: Error,
        headers: Vec<(String, String)>,
        file: bool,
    },
}

impl Sent {
    fn error(status: u16) -> Sent {
        Sent::Error {
            error: Error::Http(HttpError::new(status)),
            headers: Vec::new(),
            file: false,
        }
    }
}

/// `send(req, path, options).pipe(res)`; `path` is the URL path, not yet decoded.
pub fn send(request: &RequestHead, url_path: &str, options: &SendOptions) -> Sent {
    let Some(decoded) = js::uri::decode_uri_component(&JsString::from(url_path)) else {
        return Sent::error(400);
    };
    let mut decoded = decoded.to_string_lossy();
    if decoded.contains('\0') {
        return Sent::error(400);
    }
    if !decoded.is_empty() {
        decoded = path::normalize(&format!("./{decoded}"));
    }
    if has_up_segment(&decoded) {
        return Sent::error(403);
    }
    let dotfile = decoded
        .split('/')
        .any(|part| part.len() > 1 && part.starts_with('.'));
    let full = path::normalize(&path::join(&[&options.root, &decoded]));
    if dotfile {
        match options.dotfiles {
            Dotfiles::Allow => {}
            Dotfiles::Deny => return Sent::error(403),
            Dotfiles::Ignore => return Sent::error(404),
        }
    }
    if !options.index.is_empty() && url_path.ends_with('/') {
        send_index(request, &full, options)
    } else {
        send_file(request, &full, options)
    }
}

/// `UP_PATH_REGEXP`: a `..` segment.
fn has_up_segment(path: &str) -> bool {
    path.split(['/', '\\']).any(|part| part == "..")
}

/// `SendStream.prototype.sendFile`: the path, else with each of `extensions`.
fn send_file(request: &RequestHead, full: &str, options: &SendOptions) -> Sent {
    let ends_with_sep = full.ends_with('/');
    match stat(options, full) {
        Err(NotFound::Io(error))
            if error.kind() == io::ErrorKind::NotFound
                && path::extname(full).is_empty()
                && !ends_with_sep =>
        {
            let mut last = Some(error);
            for ext in &options.extensions {
                let candidate = format!("{full}.{ext}");
                match stat(options, &candidate) {
                    Err(NotFound::Io(error)) => last = Some(error),
                    Err(NotFound::Refused(what)) => return refused(what),
                    Ok(Found::Dir) => last = None,
                    Ok(found) => return send_stat(request, &candidate, &found, options),
                }
            }
            match last {
                Some(error) => stat_error(&error, full),
                None => Sent::error(404),
            }
        }
        Err(NotFound::Io(error)) => stat_error(&error, full),
        Err(NotFound::Refused(what)) => refused(what),
        Ok(Found::Dir) => Sent::Directory,
        Ok(_) if ends_with_sep => Sent::error(404),
        Ok(found) => send_stat(request, full, &found, options),
    }
}

/// `SendStream.prototype.sendIndex`: the first index file that is a file.
fn send_index(request: &RequestHead, dir: &str, options: &SendOptions) -> Sent {
    let mut last: Option<(io::Error, String)> = None;
    for index in &options.index {
        let candidate = path::join(&[dir, index]);
        match stat(options, &candidate) {
            Err(NotFound::Io(error)) => last = Some((error, candidate)),
            Err(NotFound::Refused(what)) => return refused(what),
            Ok(Found::Dir) => last = None,
            Ok(found) => return send_stat(request, &candidate, &found, options),
        }
    }
    match last {
        Some((error, candidate)) => stat_error(&error, &candidate),
        None => Sent::error(404),
    }
}

/// `onStatError`: a missing file is a 404, anything else a 500, both wrapping the
/// Node error (`expose: false`).
fn stat_error(error: &io::Error, full: &str) -> Sent {
    let code = node_error_code(error);
    let status = if matches!(code.as_str(), "ENAMETOOLONG" | "ENOENT" | "ENOTDIR") {
        404
    } else {
        500
    };
    Sent::Error {
        error: Error::Http(HttpError {
            status,
            message: format!("{code}: {}, stat '{full}'", node_error_text(&code, error)),
            expose: false,
            code: Some(code),
        }),
        headers: Vec::new(),
        file: false,
    }
}

/// The `code` Node gives a file system error.
pub(crate) fn node_error_code(error: &io::Error) -> String {
    match error.kind() {
        io::ErrorKind::NotFound => "ENOENT".to_owned(),
        io::ErrorKind::NotADirectory => "ENOTDIR".to_owned(),
        io::ErrorKind::InvalidFilename => "ENAMETOOLONG".to_owned(),
        io::ErrorKind::PermissionDenied => "EACCES".to_owned(),
        io::ErrorKind::IsADirectory => "EISDIR".to_owned(),
        _ => "EIO".to_owned(),
    }
}

/// libuv's description of an error code.
pub(crate) fn node_error_text(code: &str, error: &io::Error) -> String {
    match code {
        "ENOENT" => "no such file or directory".to_owned(),
        "ENOTDIR" => "not a directory".to_owned(),
        "ENAMETOOLONG" => "name too long".to_owned(),
        "EACCES" => "permission denied".to_owned(),
        "EISDIR" => "illegal operation on a directory".to_owned(),
        _ => error.to_string(),
    }
}

/// Node's error of a file system call without a JavaScript stack, which `util.inspect` puts
/// in brackets; `file` is its `path` when it has one.
pub(crate) fn fs_error(error: &io::Error, call: &str, file: Option<&str>) -> crate::Thrown {
    let code = node_error_code(error);
    if code == "EIO" {
        return crate::Thrown::unsupported(format!(
            "the error `{error}` of a file system call (`{call}` of `{}`)",
            file.unwrap_or_default()
        ));
    }
    let quoted = |text: &str| js::inspect::inspect(&js::Value::str(text)).to_string_lossy();
    let place = file.map(|file| format!(" '{file}'")).unwrap_or_default();
    let shown = crate::Thrown::exact_error(format!(
        "[Error: {code}: {}, {call}{place}]",
        node_error_text(&code, error)
    ))
    .showing("errno", format!("-{}", error.raw_os_error().unwrap_or(0)))
    .showing("code", quoted(&code))
    .showing("syscall", quoted(call));
    match file {
        Some(file) => shown.showing("path", quoted(file)),
        None => shown,
    }
}

/// `SendStream.prototype.send` for a file and its `stat`.
fn send_stat(request: &RequestHead, full: &str, found: &Found, options: &SendOptions) -> Sent {
    let &Found::File {
        size,
        mtime,
        offset: packed,
    } = found
    else {
        return Sent::Directory;
    };
    let mut headers = Headers(Vec::new());
    if options.accept_ranges {
        headers.set("Accept-Ranges", "bytes".to_owned());
    }
    if options.cache_control {
        let mut value = format!("public, max-age={}", (options.max_age / 1000.0).floor());
        if options.immutable {
            value.push_str(", immutable");
        }
        headers.set("Cache-Control", value);
    }
    if options.last_modified {
        headers.set("Last-Modified", date::utc_string(mtime));
    }
    if options.etag {
        headers.set("ETag", stat_etag(size, mtime));
    }
    headers.set(
        "Content-Type",
        mime::content_type(path::extname(full)).to_owned(),
    );
    let fail = |error: Error, headers: &Headers| Sent::Error {
        error,
        headers: headers.0.clone(),
        file: true,
    };
    let unsupported = |what: String, headers: &Headers| {
        fail(
            Error::Thrown(crate::Thrown::unsupported(format!(
                "{what} in a conditional request for a static file"
            ))),
            headers,
        )
    };

    let header = |name: &str| request.header(name).map(|v| v.to_string_lossy());
    let truthy = |name: &str| header(name).is_some_and(|v| !v.is_empty());
    if truthy("if-match")
        || truthy("if-unmodified-since")
        || truthy("if-none-match")
        || truthy("if-modified-since")
    {
        match precondition_failure(request, &headers) {
            Err(what) => return unsupported(what, &headers),
            Ok(true) => return fail(Error::Http(HttpError::new(412)), &headers),
            Ok(false) => {}
        }
        match crate::express::fresh(request, headers.get("ETag"), headers.get("Last-Modified")) {
            Err(what) => return unsupported(what, &headers),
            Ok(true) => {
                for name in [
                    "Content-Encoding",
                    "Content-Language",
                    "Content-Length",
                    "Content-Range",
                    "Content-Type",
                ] {
                    headers.remove(name);
                }
                return Sent::Response(outgoing(304, headers, Vec::new()));
            }
            Ok(false) => {}
        }
    }

    let mut status = 200;
    let mut offset = 0u64;
    let mut len = size;
    let range = header("range").filter(|r| r.trim_start_matches(' ').starts_with("bytes="));
    if options.accept_ranges
        && let Some(range) = range
    {
        let mut ranges = parse_range(size as f64, &range);
        match range_fresh(request, &headers) {
            Err(what) => return unsupported(what, &headers),
            Ok(false) => ranges = Ranges::Malformed,
            Ok(true) => {}
        }
        match ranges {
            Ranges::Unsatisfiable => {
                headers.set("Content-Range", format!("bytes */{size}"));
                return fail(Error::Http(HttpError::new(416)), &headers);
            }
            Ranges::Some(ranges) if ranges.len() == 1 => {
                let (start, end) = ranges[0];
                status = 206;
                headers.set("Content-Range", format!("bytes {start}-{end}/{size}"));
                offset = start;
                len = end - start + 1;
            }
            _ => {}
        }
    }
    headers.set("Content-Length", len.to_string());
    if request.method == "HEAD" {
        return Sent::Response(outgoing(status, headers, Vec::new()));
    }
    let body = match &options.files {
        Some(files) => files
            .read(packed, offset, len)
            .map_err(|what| fail(Error::Thrown(crate::Thrown::unsupported(what)), &headers)),
        None => read_slice(full, offset, len).map_err(|error| match stat_error(&error, full) {
            Sent::Error { error, .. } => fail(error, &headers),
            other => other,
        }),
    };
    match body {
        Ok(body) => Sent::Response(outgoing(status, headers, body)),
        Err(sent) => sent,
    }
}

/// The response as Express sends it: `X-Powered-By` first (`expressInit`).
fn outgoing(status: u16, headers: Headers, body: Vec<u8>) -> Outgoing {
    let mut all = crate::settings::init_headers();
    all.extend(headers.0);
    Outgoing {
        status,
        headers: all,
        body,
    }
}

pub(crate) fn read_slice(full: &str, offset: u64, len: u64) -> io::Result<Vec<u8>> {
    use std::io::{Read, Seek, SeekFrom};
    let mut file = fs::File::open(full)?;
    file.seek(SeekFrom::Start(offset))?;
    let mut body = Vec::with_capacity(len as usize);
    file.take(len).read_to_end(&mut body)?;
    Ok(body)
}

/// `stat.mtime.getTime()`: Node builds the `Date` from `mtimeMs` (seconds times 1000
/// plus nanoseconds over a million, in doubles) rounded with `Math.round`
/// (`dateFromMs` in `lib/internal/fs/utils.js`).
fn modified_ms(stat: &fs::Metadata) -> f64 {
    let Ok(modified) = stat.modified() else {
        return 0.0;
    };
    let ms = match modified.duration_since(UNIX_EPOCH) {
        Ok(after) => after.as_secs() as f64 * 1e3 + f64::from(after.subsec_nanos()) / 1e6,
        Err(before) => {
            let before = before.duration();
            -(before.as_secs() as f64 * 1e3 + f64::from(before.subsec_nanos()) / 1e6)
        }
    };
    // `Math.round`: halves go up.
    (ms + 0.5).floor()
}

/// The `etag` package for a `Stats`: `W/"<size hex>-<mtime hex>"`.
pub(crate) fn stat_etag(size: u64, mtime: f64) -> String {
    let mtime = if mtime < 0.0 {
        format!("-{:x}", (-mtime) as u64)
    } else {
        format!("{:x}", mtime as u64)
    };
    format!("W/\"{size:x}-{mtime}\"")
}

/// `isPreconditionFailure`: `If-Match` against the ETag, else `If-Unmodified-Since`
/// against `Last-Modified`.
fn precondition_failure(request: &RequestHead, headers: &Headers) -> Result<bool, String> {
    if let Some(matches) = request
        .header("if-match")
        .map(|v| v.to_string_lossy())
        .filter(|v| !v.is_empty())
    {
        let Some(etag) = headers.get("ETag") else {
            return Ok(true);
        };
        return Ok(matches != "*"
            && send_token_list(&matches)
                .iter()
                .all(|m| m != etag && *m != format!("W/{etag}") && format!("W/{m}") != etag));
    }
    let since = match request.header("if-unmodified-since") {
        Some(value) if !value.is_empty() => crate::express::http_date(&value.to_string_lossy())?,
        _ => f64::NAN,
    };
    if !since.is_nan() {
        let modified = match headers.get("Last-Modified") {
            Some(value) => crate::express::http_date(value)?,
            None => f64::NAN,
        };
        return Ok(modified.is_nan() || modified > since);
    }
    Ok(false)
}

/// `isRangeFresh`: `If-Range` as an ETag (it has a `"`) or as a date.
fn range_fresh(request: &RequestHead, headers: &Headers) -> Result<bool, String> {
    let Some(if_range) = request
        .header("if-range")
        .map(|v| v.to_string_lossy())
        .filter(|v| !v.is_empty())
    else {
        return Ok(true);
    };
    if if_range.contains('"') {
        return Ok(headers
            .get("ETag")
            .is_some_and(|etag| if_range.contains(etag)));
    }
    let modified = match headers.get("Last-Modified") {
        Some(value) => crate::express::http_date(value)?,
        None => f64::NAN,
    };
    Ok(modified <= crate::express::http_date(&if_range)?)
}

/// `parseTokenList` of `send`: split at commas, leading spaces skipped, no empty
/// tokens.
pub(crate) fn send_token_list(value: &str) -> Vec<String> {
    let chars: Vec<char> = value.chars().collect();
    let (mut start, mut end) = (0, 0);
    let mut list = Vec::new();
    for (i, c) in chars.iter().enumerate() {
        match c {
            ' ' => {
                if start == end {
                    start = i + 1;
                    end = i + 1;
                }
            }
            ',' => {
                if start != end {
                    list.push(chars[start..end].iter().collect());
                }
                start = i + 1;
                end = i + 1;
            }
            _ => end = i + 1,
        }
    }
    if start != end {
        list.push(chars[start..end].iter().collect());
    }
    list
}

/// What `range-parser` (1.3.0, `combine: true`) returns.
#[derive(Debug, PartialEq)]
pub enum Ranges {
    /// `-2`
    Malformed,
    /// `-1`
    Unsatisfiable,
    /// Inclusive byte ranges, combined, in the order they were asked for.
    Some(Vec<(u64, u64)>),
}

/// `rangeParser(size, header, { combine: true })`.
pub fn parse_range(size: f64, header: &str) -> Ranges {
    let Some(eq) = header.find('=') else {
        return Ranges::Malformed;
    };
    let mut ranges: Vec<(f64, f64)> = Vec::new();
    for part in header[eq + 1..].split(',') {
        let Some(dash) = part.find('-') else {
            return Ranges::Malformed;
        };
        let start_text = js_trim(&part[..dash]);
        let end_text = js_trim(&part[dash + 1..]);
        let mut start = position(start_text);
        let mut end = position(end_text);
        if start_text.is_empty() {
            start = size - end;
            end = size - 1.0;
        } else if end_text.is_empty() {
            end = size - 1.0;
        }
        if end > size - 1.0 {
            end = size - 1.0;
        }
        if start.is_nan() || end.is_nan() {
            return Ranges::Malformed;
        }
        if start > end || start < 0.0 {
            continue;
        }
        ranges.push((start, end));
    }
    if ranges.is_empty() {
        return Ranges::Unsatisfiable;
    }
    // `combineRanges`: sort by start (a stable sort), merge overlapping and adjacent
    // ones, then restore the order of each merged range's first request.
    let mut ordered: Vec<(f64, f64, usize)> = ranges
        .iter()
        .enumerate()
        .map(|(i, &(s, e))| (s, e, i))
        .collect();
    ordered.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut merged: Vec<(f64, f64, usize)> = vec![ordered[0]];
    for &range in &ordered[1..] {
        let current = merged.last_mut().expect("starts with one");
        if range.0 > current.1 + 1.0 {
            merged.push(range);
        } else if range.1 > current.1 {
            current.1 = range.1;
            current.2 = current.2.min(range.2);
        }
    }
    merged.sort_by_key(|r| r.2);
    Ranges::Some(
        merged
            .into_iter()
            .map(|(s, e, _)| (s as u64, e as u64))
            .collect(),
    )
}

/// `parsePos`: digits only, else `NaN`.
fn position(text: &str) -> f64 {
    if !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()) {
        text.parse().unwrap_or(f64::NAN)
    } else {
        f64::NAN
    }
}

/// `String.prototype.trim` for the Latin-1 text of a header.
pub(crate) fn js_trim(text: &str) -> &str {
    text.trim_matches(|c: char| {
        matches!(
            c,
            '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{feff}'
        ) || c.is_whitespace()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_like_range_parser() {
        assert_eq!(parse_range(100.0, "bytes=0-9"), Ranges::Some(vec![(0, 9)]));
        assert_eq!(
            parse_range(100.0, "bytes=-10"),
            Ranges::Some(vec![(90, 99)])
        );
        assert_eq!(
            parse_range(100.0, "bytes=90-"),
            Ranges::Some(vec![(90, 99)])
        );
        assert_eq!(
            parse_range(100.0, "bytes=0-500"),
            Ranges::Some(vec![(0, 99)])
        );
        assert_eq!(parse_range(100.0, "bytes=200-"), Ranges::Unsatisfiable);
        assert_eq!(parse_range(100.0, "bytes=x-1"), Ranges::Malformed);
        assert_eq!(parse_range(100.0, "bytes"), Ranges::Malformed);
        assert_eq!(parse_range(100.0, "bytes=-"), Ranges::Malformed);
        assert_eq!(
            parse_range(100.0, "bytes=50-60, 0-4,5-9"),
            Ranges::Some(vec![(50, 60), (0, 9)])
        );
        assert_eq!(
            parse_range(100.0, "bytes=0-4,3-9"),
            Ranges::Some(vec![(0, 9)])
        );
        assert_eq!(parse_range(0.0, "bytes=0-"), Ranges::Unsatisfiable);
    }

    #[test]
    fn up_segments_and_tokens() {
        assert!(has_up_segment(".."));
        assert!(has_up_segment("../x"));
        assert!(has_up_segment("a\\..\\b"));
        assert!(!has_up_segment("a..b/..c"));
        assert_eq!(
            send_token_list(" \"a\", W/\"b\",,c d"),
            ["\"a\"", "W/\"b\"", "c d"]
        );
        assert_eq!(stat_etag(191, 1_796_953_744_369.0), "W/\"bf-1a262ca23f1\"");
    }
}
