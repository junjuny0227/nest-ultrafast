//! `app.useStaticAssets({ root, prefix })` on Fastify: @fastify/static 10.1's wildcard
//! route `<prefix>*` for `GET` and `HEAD` over @fastify/send 4.2.
//!
//! Unlike `express.static` it is a route like any other, which the router chooses after
//! the more specific ones ([`super::router::Router::on_prefix`]). It serves only the plain
//! spelling of a path (403 otherwise), a directory's index without a redirect, and sends
//! its own error for a failed condition or range. The checks are in the package's order.

use std::{fs, io, path::Path};

use super::mime;
use crate::{
    exception::Thrown,
    express::{Outgoing, RequestHead, http_date},
    js::{JsString, Value, date, path, uri},
    log,
    packages::serve_static::{
        self, Dotfiles,
        send::{self, Found, NotFound, SendOptions, fs_error},
    },
};

/// One `app.useStaticAssets({ root, prefix, ...options })`.
pub(crate) struct Mount {
    /// With a slash on both ends, or `/`.
    prefix: String,
    send: SendOptions,
}

/// What the route does.
pub(super) enum Served {
    Reply(Outgoing),
    /// `reply.callNotFound()`: Nest's 404.
    NotFound,
    /// `reply.send(error)` with the headers that stay on the reply.
    Error(Thrown, Vec<(String, String)>),
    /// The same for an `http-errors` 500, which Nest's filter answers with its status text
    /// and logs as `logged`.
    ServerError(Thrown),
}

impl Served {
    /// An error of @fastify/static or @fastify/send with a status below 500, which
    /// `FastifyAdapter.mapException()` makes an `HttpException`.
    fn refused(status: u16) -> Served {
        let message = crate::middleware::status_text(status).unwrap_or_default();
        Served::Error(Thrown::http_error(status, message), Vec::new())
    }
}

/// `getPathSpellingStatus()`
#[derive(PartialEq)]
enum Spelling {
    Exact,
    Missing,
    /// Another spelling of a file's name (`A.TXT` on a file system that ignores case), or
    /// one that cannot be checked.
    Refused,
}

impl Mount {
    /// `options` as the build read them: `rootPath` and `serveRoot` are `root` and
    /// `prefix`. An error is a root with which the plugin fails the start.
    pub(crate) fn new(options: &serve_static::Options) -> Result<Mount, Thrown> {
        let root = options.root_path.resolve();
        // `checkPath()`: only a root that does not exist is let through.
        let problem = match fs::metadata(&root) {
            Ok(found) if found.is_dir() => None,
            Ok(_) => Some("is no directory".to_owned()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => Some(format!("cannot be read ({error})")),
        };
        if let Some(problem) = problem {
            return Err(Thrown::unsupported(format!(
                "`app.useStaticAssets()` whose root `{root}` {problem} (@fastify/static fails the start)"
            )));
        }
        let mut prefix = options.serve_root.clone().unwrap_or_default();
        if !prefix.ends_with('/') {
            prefix.push('/');
        }
        Ok(Mount {
            prefix,
            send: options.send_options(root),
        })
    }

    pub(crate) fn prefix(&self) -> &str {
        &self.prefix
    }

    /// The route's handler.
    pub(super) fn answer(&self, request: &RequestHead) -> Served {
        // `getPathnameForSend()`: the prefix as it was sent, not as the router decoded it.
        let url = request.path();
        let Some(rest) = url.strip_prefix(self.prefix.as_str()) else {
            return Served::NotFound;
        };
        let pathname = if rest.starts_with('/') {
            rest.to_owned()
        } else {
            format!("/{rest}")
        };
        let (Some(whole), Some(pathname)) = (decode(url), decode(&pathname)) else {
            return Served::NotFound;
        };
        if !canonical(&whole) || !canonical(&pathname) {
            return Served::refused(403);
        }
        self.pump(request, &pathname)
    }

    /// `pumpSendToReply()`
    fn pump(&self, request: &RequestHead, pathname: &str) -> Served {
        match self.spelling(pathname) {
            Spelling::Exact => {}
            Spelling::Refused => return Served::refused(403),
            Spelling::Missing => {
                if self.extension_spelling(pathname) == Spelling::Refused {
                    return Served::refused(403);
                }
            }
        }
        // @fastify/send refuses it before it looks at the file.
        if pathname.contains('\0') {
            return Served::refused(400);
        }
        let full = path::normalize(&path::join(&[&self.send.root, pathname]));
        if pathname
            .split('/')
            .any(|part| part.len() > 1 && part.starts_with('.'))
        {
            match self.send.dotfiles {
                Dotfiles::Allow => {}
                Dotfiles::Deny => return Served::refused(403),
                Dotfiles::Ignore => return Served::NotFound,
            }
        }
        if !self.send.index.is_empty() && pathname.ends_with('/') {
            self.index(request, &full)
        } else {
            self.file(request, pathname, &full)
        }
    }

    fn spelling(&self, pathname: &str) -> Spelling {
        let segments: Vec<&str> = pathname.split('/').filter(|s| !s.is_empty()).collect();
        let checked = |result: io::Result<()>| match result {
            Ok(()) => Spelling::Refused,
            Err(error) if missing(&error) => Spelling::Missing,
            Err(_) => Spelling::Refused,
        };
        let mut parent = Path::new(&self.send.root).to_path_buf();
        for segment in &segments {
            let entries = match fs::read_dir(&parent) {
                Ok(entries) => entries,
                Err(error) => return checked(Err(error)),
            };
            let mut found = false;
            for entry in entries {
                match entry {
                    Ok(entry) if entry.file_name().to_string_lossy() == *segment => {
                        found = true;
                        break;
                    }
                    Ok(_) => {}
                    Err(error) => return checked(Err(error)),
                }
            }
            if !found {
                let candidate = path::join(&[&self.send.root, &segments.join("/")]);
                return checked(fs::metadata(candidate).map(|_| ()));
            }
            parent.push(segment);
        }
        Spelling::Exact
    }

    /// `getSendPathSpellingStatus()` of a path that is missing: the first of the
    /// `extensions` that is there.
    fn extension_spelling(&self, pathname: &str) -> Spelling {
        if pathname.ends_with('/') || !path::extname(pathname).is_empty() {
            return Spelling::Missing;
        }
        for extension in &self.send.extensions {
            let candidate = format!("{pathname}.{extension}");
            match self.spelling(&candidate) {
                Spelling::Missing => continue,
                Spelling::Refused => return Spelling::Refused,
                Spelling::Exact => {}
            }
            match fs::metadata(path::join(&[&self.send.root, &candidate])) {
                Ok(found) if found.is_dir() => continue,
                Err(error) if missing(&error) => continue,
                Ok(_) => return Spelling::Exact,
                Err(_) => return Spelling::Refused,
            }
        }
        Spelling::Missing
    }

    /// `sendIndex()`
    fn index(&self, request: &RequestHead, dir: &str) -> Served {
        let mut last = None;
        for index in &self.send.index {
            let candidate = path::join(&[dir, index]);
            match send::stat(&self.send, &candidate) {
                Err(error) => last = Some((error, candidate)),
                Ok(Found::Dir) => {}
                Ok(Found::File { size, mtime, .. }) => {
                    return self.send_file(request, &candidate, size, mtime);
                }
            }
        }
        match last {
            Some((error, candidate)) => stat_error(error, &candidate),
            None => Served::NotFound,
        }
    }

    /// `sendFile()`, and what @fastify/static does with a directory.
    fn file(&self, request: &RequestHead, pathname: &str, full: &str) -> Served {
        let error = match send::stat(&self.send, full) {
            Ok(Found::File { size, mtime, .. }) => {
                return self.send_file(request, full, size, mtime);
            }
            // `sendRedirect()` of a path with its slash: only without index files.
            Ok(Found::Dir) if pathname.ends_with('/') => return Served::refused(403),
            Ok(Found::Dir) => {
                let has_index = self.send.index.iter().any(|index| {
                    fs::metadata(path::join(&[&self.send.root, pathname, index]))
                        .is_ok_and(|found| !found.is_dir())
                });
                return if has_index {
                    self.pump(request, &format!("{pathname}/"))
                } else {
                    Served::NotFound
                };
            }
            Err(error) => error,
        };
        let mut last = Some((error, full.to_owned()));
        if matches!(&last, Some((NotFound::Io(error), _)) if error.kind() == io::ErrorKind::NotFound)
            && path::extname(full).is_empty()
            && !full.ends_with('/')
        {
            for extension in &self.send.extensions {
                let candidate = format!("{full}.{extension}");
                match send::stat(&self.send, &candidate) {
                    Err(error) => last = Some((error, candidate)),
                    Ok(Found::Dir) => last = None,
                    Ok(Found::File { size, mtime, .. }) => {
                        return self.send_file(request, &candidate, size, mtime);
                    }
                }
            }
        }
        match last {
            Some((error, file)) => stat_error(error, &file),
            None => Served::NotFound,
        }
    }

    /// `sendFileDirectly()` and `reply.headers(headers).send(stream)`.
    fn send_file(&self, request: &RequestHead, full: &str, size: u64, mtime: f64) -> Served {
        let options = &self.send;
        let mut headers: Vec<(String, String)> = Vec::new();
        let mut set = |name: &str, value: String| headers.push((name.to_owned(), value));
        if options.accept_ranges {
            set("accept-ranges", "bytes".to_owned());
        }
        if options.cache_control {
            let immutable = if options.immutable { ", immutable" } else { "" };
            let seconds = (options.max_age / 1000.0).floor();
            set(
                "cache-control",
                format!("public, max-age={seconds}{immutable}"),
            );
        }
        let modified = options.last_modified.then(|| date::utc_string(mtime));
        if let Some(modified) = &modified {
            set("last-modified", modified.clone());
        }
        let etag = options.etag.then(|| send::stat_etag(size, mtime));
        if let Some(etag) = &etag {
            set("etag", etag.clone());
        }
        let validators = Validators {
            etag: etag.as_deref(),
            modified: modified.as_deref(),
        };
        let unsupported = |what: String| {
            Served::Error(
                Thrown::unsupported(format!("{what} in a conditional request for a static file")),
                Vec::new(),
            )
        };
        let conditions = Conditions::of(request);
        match conditions.precondition_failed(&validators) {
            Err(what) => return unsupported(what),
            Ok(true) => return Served::refused(412),
            Ok(false) => {}
        }
        match conditions.not_modified(&validators) {
            Err(what) => return unsupported(what),
            Ok(true) => {
                return Served::Reply(Outgoing {
                    status: 304,
                    headers,
                    body: Vec::new(),
                });
            }
            Ok(false) => {}
        }
        let content_type = mime::content_type(full);
        let (mut status, mut offset, mut length) = (200, 0, size);
        let mut content_range = None;
        let range = conditions
            .get("range")
            .filter(|range| range.trim_start_matches(' ').starts_with("bytes="));
        if options.accept_ranges
            && let Some(range) = range
        {
            match conditions.range_fresh(&validators) {
                Err(what) => return unsupported(what),
                Ok(false) => {}
                Ok(true) => match parse_bytes_range(size, range)[..] {
                    [] => return Served::refused(416),
                    [(start, end)] => {
                        status = 206;
                        (offset, length) = (start, end - start + 1);
                        content_range = Some(format!("bytes {start}-{end}/{size}"));
                    }
                    // Several ranges: the whole file.
                    _ => {}
                },
            }
        }
        let body = if request.method == "HEAD" {
            Vec::new()
        } else {
            match send::read_slice(full, offset, length) {
                Ok(body) => body,
                // The stream fails before its first byte: the headers it was sent with
                // stay on Nest's reply, but for the length and the type, now the error's.
                Err(error) => {
                    if !content_type.starts_with("application/json") {
                        log::nest(
                            log::Level::Warn,
                            "FastifyAdapter",
                            "Content-Type doesn't match Reply body, you might need a custom ExceptionFilter for non-JSON responses",
                        );
                    }
                    let json = "application/json; charset=utf-8".to_owned();
                    headers.push(("content-type".to_owned(), json));
                    headers.extend(content_range.map(|range| ("content-range".to_owned(), range)));
                    return Served::Error(fs_error(&error, "open", Some(full)), headers);
                }
            }
        };
        headers.push(("content-type".to_owned(), content_type.to_owned()));
        headers.extend(content_range.map(|range| ("content-range".to_owned(), range)));
        headers.push(("content-length".to_owned(), length.to_string()));
        Served::Reply(Outgoing {
            status,
            headers,
            body,
        })
    }
}

/// `isMissingPathError(error)`
fn missing(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
    )
}

/// `sendStatError(error)`: a missing file is Nest's 404.
fn stat_error(error: NotFound, file: &str) -> Served {
    match error {
        NotFound::Io(error)
            if missing(&error) || error.kind() == io::ErrorKind::InvalidFilename =>
        {
            Served::NotFound
        }
        NotFound::Io(error) => Served::ServerError(
            fs_error(&error, "stat", Some(file))
                .showing("expose", "false".to_owned())
                .showing("statusCode", "500".to_owned())
                .showing("status", "500".to_owned()),
        ),
        NotFound::Refused(what) => Served::Error(Thrown::unsupported(what), Vec::new()),
    }
}

/// The reply of Nest's filter to a [`Served::ServerError`], and its log line.
pub(super) fn server_error(logged: &Thrown, request: &RequestHead) -> Thrown {
    crate::dispatch::log_thrown(request, logged);
    let body = Value::object(vec![
        ("statusCode", Value::Number(500.0)),
        ("message", Value::str("Internal Server Error")),
    ]);
    Thrown::Http {
        status: 500,
        response: body.clone(),
        body,
        class: "HttpException",
        options: Value::Undefined,
    }
}

/// `decodePathname()`: `decodeURI()`, which also decodes `%23` and `%3F` here.
fn decode(pathname: &str) -> Option<String> {
    let pathname = pathname
        .replace("%23", "#")
        .replace("%3F", "?")
        .replace("%3f", "?");
    uri::decode_uri(&JsString::from(pathname.as_str())).map(|decoded| decoded.to_string_lossy())
}

/// The opposite of `isNonCanonicalPathname()`; a `..` segment is never canonical.
fn canonical(pathname: &str) -> bool {
    !pathname.contains('\\') && path::normalize(pathname) == pathname
}

struct Validators<'a> {
    etag: Option<&'a str>,
    modified: Option<&'a str>,
}

impl Validators<'_> {
    /// `Date.parse(headers['Last-Modified'])`
    fn modified(&self) -> Result<f64, String> {
        self.modified.map_or(Ok(f64::NAN), http_date)
    }
}

/// The request headers @fastify/send reads, as `request.headers` has them.
struct Conditions(Vec<(&'static str, String)>);

impl Conditions {
    fn of(request: &RequestHead) -> Conditions {
        const NAMES: [&str; 7] = [
            "if-match",
            "if-unmodified-since",
            "if-none-match",
            "if-modified-since",
            "cache-control",
            "if-range",
            "range",
        ];
        Conditions(
            NAMES
                .into_iter()
                .filter(|name| request.headers.iter().any(|(n, _)| n == name))
                .filter_map(|name| Some((name, request.header(name)?.to_string_lossy())))
                .collect(),
        )
    }

    fn get(&self, name: &str) -> Option<&str> {
        self.0
            .iter()
            .find_map(|(n, value)| (*n == name).then_some(value.as_str()))
    }

    /// `isConditionalGET()`: one of the first four headers that is not empty.
    fn conditional(&self) -> bool {
        self.0.iter().any(|(name, value)| {
            !matches!(*name, "cache-control" | "if-range" | "range") && !value.is_empty()
        })
    }

    /// `isPreconditionFailure()`: both headers count, where Express's `send` takes
    /// `If-Unmodified-Since` only without `If-Match`.
    fn precondition_failed(&self, file: &Validators) -> Result<bool, String> {
        if !self.conditional() {
            return Ok(false);
        }
        if let Some(matches) = self.get("if-match").filter(|v| !v.is_empty() && *v != "*") {
            let same = |token: &str| {
                file.etag
                    .is_some_and(|etag| token == etag || etag.strip_prefix("W/") == Some(token))
            };
            if !send::send_token_list(matches).iter().any(|t| same(t)) {
                return Ok(true);
            }
        }
        let Some(since) = self.get("if-unmodified-since") else {
            return Ok(false);
        };
        let since = http_date(since)?;
        if since.is_nan() {
            return Ok(false);
        }
        let modified = file.modified()?;
        Ok(modified.is_nan() || modified > since)
    }

    /// `isNotModifiedFailure()`
    fn not_modified(&self, file: &Validators) -> Result<bool, String> {
        if !self.conditional()
            || self
                .get("cache-control")
                .is_some_and(|v| v.contains("no-cache"))
        {
            return Ok(false);
        }
        if let Some(none_match) = self.get("if-none-match") {
            if none_match == "*" {
                return Ok(true);
            }
            let Some(etag) = file.etag else {
                return Ok(false);
            };
            return Ok(send::send_token_list(none_match)
                .iter()
                .any(|token| token == etag || etag.strip_prefix("W/") == Some(token)));
        }
        match self.get("if-modified-since") {
            Some(since) if file.modified.is_some() => Ok(file.modified()? <= http_date(since)?),
            _ => Ok(false),
        }
    }

    /// `isRangeFresh()`
    fn range_fresh(&self, file: &Validators) -> Result<bool, String> {
        let Some(if_range) = self.get("if-range") else {
            return Ok(true);
        };
        if if_range.contains('"') {
            return Ok(file.etag.is_some_and(|etag| if_range.contains(etag)));
        }
        let since = http_date(if_range)?;
        if since.is_nan() {
            return Ok(false);
        }
        let modified = file.modified()?;
        Ok(modified.is_nan() || modified <= since)
    }
}

/// `parseBytesRange(size, header)`: the satisfiable ranges, overlapping and adjacent ones
/// combined, in the order they were asked for. Its numbers are `parseInt()`'s, and a part
/// without a dash is read as if its last character were one (`5` is `5-9` of ten bytes).
pub fn parse_bytes_range(size: u64, header: &str) -> Vec<(u64, u64)> {
    let size = size as f64;
    let values: Vec<char> = header
        .split_once('=')
        .map_or(header, |(_, values)| values)
        .chars()
        .collect();
    let len = values.len() as isize;
    // `indexOf(c, from)`, and `slice(from, to)` whose negative end counts from the end.
    let index_of = |c: char, from: isize| {
        (from.max(0)..len)
            .find(|&i| values[i as usize] == c)
            .unwrap_or(-1)
    };
    let int = |from: isize, to: isize| {
        let to = if to < 0 {
            (len + to).max(0)
        } else {
            to.min(len)
        };
        parse_int(values.get(from as usize..to as usize).unwrap_or_default())
    };
    let mut ranges: Vec<(f64, f64, usize)> = Vec::new();
    let (mut comma, mut dash, mut previous) = (index_of(',', 0), index_of('-', 0), -1);
    loop {
        if comma == -1 {
            comma = len;
        }
        let mut start = int(previous + 1, dash);
        let mut end = int(dash + 1, comma);
        if start.is_nan() {
            start = size - end;
            end = size - 1.0;
        } else if end.is_nan() || end > size - 1.0 {
            end = size - 1.0;
        }
        if start > -1.0 && start <= end {
            ranges.push((start, end, ranges.len()));
        }
        if comma == len {
            break;
        }
        previous = comma;
        comma += 1;
        dash = index_of('-', comma);
        comma = index_of(',', comma);
    }
    ranges.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut merged: Vec<(f64, f64, usize)> = Vec::new();
    for range in ranges {
        match merged.last_mut() {
            Some(current) if range.0 <= current.1 + 1.0 => {
                if range.1 > current.1 {
                    current.1 = range.1;
                    current.2 = current.2.min(range.2);
                }
            }
            _ => merged.push(range),
        }
    }
    merged.sort_by_key(|range| range.2);
    merged
        .into_iter()
        .map(|(start, end, _)| (start as u64, end as u64))
        .collect()
}

/// `parseInt(text, 10)`
fn parse_int(text: &[char]) -> f64 {
    let text: String = text.iter().collect();
    let text = send::js_trim(&text);
    let (sign, digits) = match text.strip_prefix(['-', '+']) {
        Some(rest) if text.starts_with('-') => (-1.0, rest),
        Some(rest) => (1.0, rest),
        None => (1.0, text),
    };
    let end = digits
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(digits.len());
    digits[..end].parse::<f64>().map_or(f64::NAN, |n| sign * n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_paths_only() {
        for path in ["/", "/a", "/a/", "/...a/b..", "/.a"] {
            assert!(canonical(path), "{path}");
        }
        for path in ["//", "/a//b", "/./a", "/a/.", "/a/..", "/../a", "/a\\b"] {
            assert!(!canonical(path), "{path}");
        }
        assert_eq!(decode("/a%2Bb%23%3f%25%20").as_deref(), Some("/a%2Bb#?% "));
        assert_eq!(decode("/%E2%82"), None);
    }
}
