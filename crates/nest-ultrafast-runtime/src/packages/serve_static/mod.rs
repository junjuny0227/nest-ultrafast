//! `@nestjs/serve-static` 12.1.1 on Express: what `ServeStaticModule.forRoot(...options)`
//! mounts when its module's `onModuleInit` runs (`ExpressLoader.register`). For each
//! options object, three Express layers, in this order:
//!
//! 1. `app.use([serveRoot,] express.static(rootPath, serveStaticOptions))`:
//!    serve-static 2.2.1 over `send` 1.2.1 ([`send`]);
//! 2. `app.get(renderPath, renderFn)`: the single-page-app fallback, which answers
//!    `index.html` of `rootPath` with `res.sendFile` unless the URL is `exclude`d;
//! 3. an error middleware that turns a missing file (`ENOENT`) into Nest's
//!    `NotFoundException('Cannot GET /path')`.
//!
//! What the build accepts is decided by the translator: `rootPath`, `serveRoot`,
//! `useGlobalPrefix`, `exclude` (paths), and the `serveStaticOptions` below. Functions
//! (`setHeaders`, `transformIndexHtml`), `renderPath` and regular expressions fail the
//! build.

mod mime;
mod mime_table;
pub mod send;
pub mod swagger;

pub use mime::content_type;
pub use send::Dotfiles;
use send::{SendOptions, Sent};

use super::FsPath;
use crate::{
    Thrown,
    express::{self, APPLICATION_JSON, Outgoing, Payload, RequestHead},
    js::{self, JsString, Value, path},
    middleware::{Error, Flow, Layer, Response},
    path_pattern::PathPattern,
};

/// One options object of `ServeStaticModule.forRoot(...)`.
#[derive(Clone, Debug)]
pub struct Options {
    /// `rootPath`, default `'client'`.
    pub root_path: FsPath,
    /// `serveRoot`
    pub serve_root: Option<String>,
    /// `useGlobalPrefix`: mount under `app.setGlobalPrefix()`'s prefix.
    pub use_global_prefix: bool,
    /// `exclude`: path-to-regexp paths that the fallback leaves to the next handler.
    pub exclude: Vec<String>,
    /// `serveStaticOptions.fallthrough` (default `true`): a missing file goes on to
    /// the next layer instead of an error, and other methods than `GET`/`HEAD` too
    /// instead of a 405.
    pub fallthrough: bool,
    /// `serveStaticOptions.redirect` (default `true`): a directory without its
    /// trailing slash redirects to it.
    pub redirect: bool,
    pub accept_ranges: bool,
    pub cache_control: bool,
    pub etag: bool,
    pub dotfiles: Dotfiles,
    pub extensions: Vec<String>,
    pub immutable: bool,
    /// `index`: `false` is empty.
    pub index: Vec<String>,
    pub last_modified: bool,
    /// `maxAge` in milliseconds, as given.
    pub max_age: f64,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            root_path: FsPath::cwd("client"),
            serve_root: None,
            use_global_prefix: false,
            exclude: Vec::new(),
            fallthrough: true,
            redirect: true,
            accept_ranges: true,
            cache_control: true,
            etag: true,
            dotfiles: Dotfiles::Ignore,
            extensions: Vec::new(),
            immutable: false,
            index: vec!["index.html".to_owned()],
            last_modified: true,
            max_age: 0.0,
        }
    }
}

impl Options {
    /// What `send` (and `@fastify/send`) reads of them, for the files under `root`.
    pub(crate) fn send_options(&self, root: String) -> SendOptions {
        SendOptions {
            accept_ranges: self.accept_ranges,
            cache_control: self.cache_control,
            etag: self.etag,
            dotfiles: self.dotfiles,
            extensions: self.extensions.clone(),
            immutable: self.immutable,
            index: self.index.clone(),
            last_modified: self.last_modified,
            max_age: if self.max_age.is_nan() {
                0.0
            } else {
                self.max_age.clamp(0.0, 60.0 * 60.0 * 24.0 * 365.0 * 1000.0)
            },
            root,
            files: None,
        }
    }
}

/// `ExpressLoader.register(httpAdapter, config, optionsArr)`: the layers, with
/// `global_prefix` as `app.setGlobalPrefix()` set it (`""` for none).
pub fn register(options: Vec<Options>, global_prefix: &str) -> Vec<Box<dyn Layer>> {
    let mut layers: Vec<Box<dyn Layer>> = Vec::new();
    for options in options {
        let root = options.root_path.resolve();
        let mut serve_root = options.serve_root.clone().filter(|s| !s.is_empty());
        // `validateGlobalPrefix` and `normalizeGlobalPrefix`
        if options.use_global_prefix && !global_prefix.chars().all(|c| c == '/') {
            let trimmed = global_prefix.trim_matches('/');
            let prefix = if trimmed.is_empty() {
                String::new()
            } else {
                format!("/{trimmed}")
            };
            serve_root = Some(format!("{prefix}{}", serve_root.unwrap_or_default()));
        }
        let exclude = options
            .exclude
            .iter()
            .map(|path| {
                PathPattern::parse(path).unwrap_or_else(|error| {
                    panic!("the translator only emits valid paths ({path:?}: {error})")
                })
            })
            .collect();
        layers.push(Box::new(Static::new(
            &options,
            serve_root.clone(),
            root.clone(),
        )));
        // `getIndexFilePath(clientPath)` and `res.sendFile(basename, { root: dirname })`
        let index = path::join(&[&root, "index.html"]);
        layers.push(Box::new(Render {
            mount: serve_root,
            exclude,
            index_root: path::dirname(&index),
        }));
        layers.push(Box::new(MissingFile));
    }
    layers
}

/// `app.useStaticAssets(path, options)` of Nest's Express adapter:
/// `app.use([options.prefix, ]express.static(path, options))`, with `rootPath` as the
/// path and `serveRoot` as the prefix; from `@nestjs/platform-express` 12.7.0 on
/// (`serve_files`), `express.static` wrapped in `serveFiles()`.
pub fn express_static(options: &Options, serve_files: bool) -> Box<dyn Layer> {
    let mount = options.serve_root.clone().filter(|s| !s.is_empty());
    let mut layer = Static::new(options, mount, options.root_path.resolve());
    layer.plain_paths_only = serve_files;
    Box::new(layer)
}

/// `express.static(root, options)`, mounted with `app.use([mount, ]...)`.
struct Static {
    mount: Option<String>,
    /// `serveFiles(express.static(...))` of `@nestjs/platform-express` 12.7.0 and later:
    /// a request whose path is not in plain form ([`is_plain_file_path`]) goes on to the
    /// next handler before `express.static` sees it.
    plain_paths_only: bool,
    fallthrough: bool,
    redirect: bool,
    send: SendOptions,
}

impl Static {
    fn new(options: &Options, mount: Option<String>, root: String) -> Static {
        Static {
            mount,
            plain_paths_only: false,
            fallthrough: options.fallthrough,
            redirect: options.redirect,
            send: options.send_options(root),
        }
    }

    /// `express.static(root, options)` over the files the build packed into the binary.
    /// `serve_files`: through Nest's `useStaticAssets()` of `@nestjs/platform-express`
    /// 12.7.0 or later ([`Static::plain_paths_only`]).
    fn virtual_files(
        options: &Options,
        mount: Option<String>,
        root: String,
        files: swagger::VirtualDir,
        serve_files: bool,
    ) -> Static {
        let mut layer = Static::new(options, mount, root);
        layer.send.files = Some(files);
        layer.plain_paths_only = serve_files;
        layer
    }
}

impl Layer for Static {
    fn handle(&self, request: &RequestHead, response: &mut Response) -> Flow {
        let url = match &self.mount {
            None => request.original_url.clone(),
            Some(mount) => match strip_mount(mount, &request.original_url) {
                Some(url) => url,
                None => return Flow::Next,
            },
        };
        // `serveFiles()`: `if (!isCanonicalFilePath(getPathname(req.url))) return next();`
        if self.plain_paths_only && !is_plain_file_path(pathname(&url)) {
            return Flow::Next;
        }
        if request.method != "GET" && request.method != "HEAD" {
            if self.fallthrough {
                return Flow::Next;
            }
            return Flow::Done(Outgoing {
                status: 405,
                headers: crate::settings::init_headers()
                    .into_iter()
                    .chain([
                        ("Allow".to_owned(), "GET, HEAD".to_owned()),
                        ("Content-Length".to_owned(), "0".to_owned()),
                    ])
                    .collect(),
                body: Vec::new(),
            });
        }
        let original_path = pathname(&request.original_url);
        let mut path = pathname(&url).to_owned();
        // "make sure redirect occurs at mount"
        if path == "/" && !original_path.ends_with('/') {
            path.clear();
        }
        let (error, headers, file) = match send::send(request, &path, &self.send) {
            Sent::Response(outgoing) => return Flow::Done(outgoing),
            Sent::Directory if self.redirect && !path.ends_with('/') => {
                return Flow::Done(redirect_to_directory(request));
            }
            Sent::Directory => (
                Error::Http(crate::middleware::HttpError::new(404)),
                Vec::new(),
                false,
            ),
            Sent::Error {
                error,
                headers,
                file,
            } => (error, headers, file),
        };
        // Once a file was chosen, or without `fallthrough`, an error goes on as one;
        // otherwise only a server error does.
        let status = match &error {
            Error::Http(error) => error.status,
            _ => 500,
        };
        if !self.fallthrough || file || status >= 500 {
            response.headers = headers;
            Flow::Error(error)
        } else {
            Flow::Next
        }
    }
}

/// serve-static's redirect listener: 301 to the original URL with a trailing slash,
/// `encodeUrl(url.format(parseurl.original(req)))` with the path changed.
fn redirect_to_directory(request: &RequestHead) -> Outgoing {
    // parseurl parses an origin-form target itself; anything else goes through Node's
    // `url.parse()`, which keeps the scheme and host of an absolute-form target.
    let absolute = request
        .absolute
        .as_ref()
        .and_then(|(scheme, authority)| url_parse_origin(scheme, authority));
    let original = match &absolute {
        Some(_) => url_parse_rest(&request.original_url),
        None => request.original_url.clone(),
    };
    let (path, search) = match original.find('?') {
        Some(at) => (&original[..at], &original[at..]),
        None => (original.as_str(), ""),
    };
    let location = express::encode_url(&format!(
        "{}{}{search}",
        absolute.as_deref().unwrap_or(""),
        collapse_leading_slashes(&format!("{path}/"))
    ));
    let doc = html_document(
        "Redirecting",
        &format!("Redirecting to {}", express::escape_html(&location)),
    );
    Outgoing {
        status: 301,
        headers: crate::settings::init_headers()
            .into_iter()
            .chain([
                (
                    "Content-Type".to_owned(),
                    "text/html; charset=UTF-8".to_owned(),
                ),
                ("Content-Length".to_owned(), doc.len().to_string()),
                (
                    "Content-Security-Policy".to_owned(),
                    "default-src 'none'".to_owned(),
                ),
                ("X-Content-Type-Options".to_owned(), "nosniff".to_owned()),
                ("Location".to_owned(), location),
            ])
            .collect(),
        body: if request.method == "HEAD" {
            Vec::new()
        } else {
            doc.into_bytes()
        },
    }
}

/// `url.format()` of what Node's legacy `url.parse()` reads from an absolute-form target's
/// scheme and authority: the scheme and host in lower case, an empty port dropped, a host
/// longer than 255 characters emptied. `None` for an authority that `url.parse()` splits
/// differently (user info, or a host with `%`, `'` or `;`, which it moves into the path,
/// so Node routes another path too): the binary keeps the origin-form `Location` there, a
/// known difference.
fn url_parse_origin(scheme: &str, authority: &str) -> Option<String> {
    if authority.contains(['@', '%', '\'', ';']) {
        return None;
    }
    // `portPattern = /:[0-9]*$/`
    let digits = authority.trim_end_matches(|c: char| c.is_ascii_digit());
    let (hostname, port) = match digits.strip_suffix(':') {
        Some(hostname) => (hostname, &authority[digits.len()..]),
        None => (authority, ""),
    };
    let hostname = if hostname.len() > 255 {
        String::new()
    } else {
        hostname.to_ascii_lowercase()
    };
    let port = if port.is_empty() {
        String::new()
    } else {
        format!(":{port}")
    };
    Some(format!(
        "{}://{hostname}{port}",
        scheme.to_ascii_lowercase()
    ))
}

/// The path and query of an absolute-form target as `url.parse()` leaves them: a
/// backslash before the query turned into `/`, and its auto-escaped characters escaped.
fn url_parse_rest(rest: &str) -> String {
    let query = rest.find('?').unwrap_or(rest.len());
    let mut out = String::with_capacity(rest.len());
    for (i, c) in rest.char_indices() {
        match c {
            '\\' if i < query => out.push('/'),
            '\t' | '\n' | '\r' | ' ' | '"' | '\'' | '<' | '>' | '\\' | '^' | '`' | '{' | '|'
            | '}' => {
                out.push_str(&format!("%{:02X}", c as u32));
            }
            _ => out.push(c),
        }
    }
    out
}

fn collapse_leading_slashes(path: &str) -> String {
    let trimmed = path.trim_start_matches('/');
    if path.len() - trimmed.len() > 1 {
        format!("/{trimmed}")
    } else {
        path.to_owned()
    }
}

fn html_document(title: &str, body: &str) -> String {
    format!(
        "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<title>{title}</title>\n</head>\n<body>\n<pre>{body}</pre>\n</body>\n</html>\n"
    )
}

/// `isCanonicalFilePath(path)` of `@nestjs/platform-express` 12.7.0 and later, for the
/// path of `req.url` as the mount left it (not decoded): false with a backslash; with a
/// `%XX` escape (two hex digits, either case) of `/`, `\`, an ASCII letter or digit, `-`,
/// `.`, `_` or `~`; or with a segment after the leading `/` that is `.`, `..` or empty
/// (an empty last segment, a directory's trailing slash, is plain).
pub fn is_plain_file_path(path: &str) -> bool {
    if path.contains('\\') {
        return false;
    }
    let bytes = path.as_bytes();
    for (at, _) in path.match_indices('%') {
        // Only ASCII bytes are hex digits, so bytes decide as JavaScript's UTF-16 units do.
        let (Some(&high), Some(&low)) = (bytes.get(at + 1), bytes.get(at + 2)) else {
            continue;
        };
        let (Some(high), Some(low)) = ((high as char).to_digit(16), (low as char).to_digit(16))
        else {
            continue;
        };
        let code = (high * 16 + low) as u8;
        if code == b'/'
            || code == b'\\'
            || code.is_ascii_alphanumeric()
            || matches!(code, b'-' | b'.' | b'_' | b'~')
        {
            return false;
        }
    }
    let segments: Vec<&str> = path.split('/').collect();
    segments.iter().enumerate().skip(1).all(|(index, segment)| {
        !((segment.is_empty() && index < segments.len() - 1) || *segment == "." || *segment == "..")
    })
}

/// The path of a request target (`parseurl(req).pathname`).
fn pathname(url: &str) -> &str {
    url.split_once('?').map_or(url, |(path, _)| path)
}

/// `app.use(mount, fn)`: Express's router matches `mount` (without trailing slashes)
/// case-insensitively at the start of the path, up to a `/` or the end, and strips
/// it (with a final slash) from `req.url`. `None` when it does not match.
fn strip_mount(mount: &str, url: &str) -> Option<String> {
    let mount = mount.trim_end_matches('/');
    let path = pathname(url);
    let head = path.get(..mount.len())?;
    if !head.eq_ignore_ascii_case(mount) {
        return None;
    }
    let rest = &path[mount.len()..];
    if !rest.is_empty() && !rest.starts_with('/') {
        return None;
    }
    let removed = if rest == "/" {
        mount.len() + 1
    } else {
        mount.len()
    };
    let stripped = &url[removed..];
    Some(if stripped.starts_with('/') {
        stripped.to_owned()
    } else {
        format!("/{stripped}")
    })
}

/// `app.get(renderPath, renderFn)` with the default `renderPath`, `{*any}` (behind
/// `serveRoot + '/'` when there is one).
struct Render {
    mount: Option<String>,
    exclude: Vec<PathPattern>,
    index_root: String,
}

impl Render {
    /// The route's path match: `None` when it does not match, else the wildcard's
    /// text, whose segments Express decodes.
    fn wildcard<'a>(&self, path: &'a str) -> Option<&'a str> {
        let Some(mount) = &self.mount else {
            return Some(path);
        };
        let head = format!("{mount}/");
        let start = path.get(..head.len())?;
        start
            .eq_ignore_ascii_case(&head)
            .then(|| &path[head.len()..])
    }
}

impl Layer for Render {
    fn handle(&self, request: &RequestHead, response: &mut Response) -> Flow {
        let path = pathname(&request.original_url);
        let Some(wildcard) = self.wildcard(path) else {
            return Flow::Next;
        };
        // The router decodes the parameter before it looks at the method.
        for segment in wildcard.split('/') {
            if js::uri::decode_uri_component(&JsString::from(segment)).is_none() {
                return Flow::Error(Error::bad_param(segment));
            }
        }
        if request.method != "GET" && request.method != "HEAD" {
            return Flow::Next;
        }
        // `isRouteExcluded(req, options.exclude)`
        let tested = format!("{path}/");
        if self.exclude.iter().any(|pattern| pattern.matches(&tested)) {
            return Flow::Next;
        }
        let options = SendOptions::defaults(self.index_root.clone());
        let headers = match send::send(request, "index.html", &options) {
            Sent::Response(outgoing) => return Flow::Done(outgoing),
            Sent::Directory => Vec::new(),
            Sent::Error {
                error: Error::Thrown(thrown @ Thrown::Unsupported(_)),
                headers,
                ..
            } => {
                response.headers = headers;
                return Flow::Error(Error::Thrown(thrown));
            }
            Sent::Error { headers, .. } => headers,
        };
        // The `sendFile` callback: `res.status(404).send(new NotFoundException(...)
        // .getResponse())`, which `res.json` serializes, keeping a Content-Type that
        // `send` had set.
        let message = format!("Cannot {} {}", request.method, request.original_url);
        let body = Value::object(vec![
            ("message", Value::str(&message)),
            ("error", Value::str("Not Found")),
            ("statusCode", Value::Number(404.0)),
        ]);
        let content_type = headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("content-type"))
            .map_or(APPLICATION_JSON.to_owned(), |(_, value)| {
                express::with_utf8_charset(value)
            });
        let json = js::json::stringify(&body)
            .ok()
            .flatten()
            .expect("a plain object serializes")
            .to_utf8();
        Flow::Done(express::send(
            request,
            404,
            &headers,
            Some(Payload {
                content_type: content_type.into(),
                body: json,
            }),
        ))
    }
}

/// The error middleware: `ENOENT` (in the code or the message) becomes Nest's
/// `NotFoundException`; an `HttpException` and any other error go on.
struct MissingFile;

impl Layer for MissingFile {
    fn handle_error(&self, error: Error, request: &RequestHead, _response: &mut Response) -> Flow {
        if error.is_http_exception() {
            return Flow::Error(error);
        }
        let missing = matches!(&error, Error::Http(e) if e.code.as_deref() == Some("ENOENT"))
            || error.message().is_some_and(|m| m.contains("ENOENT"));
        if !missing {
            return Flow::Error(error);
        }
        let message = format!("Cannot {} {}", request.method, request.original_url);
        Flow::Error(Error::Thrown(Thrown::builtin(
            404,
            "Not Found",
            &[Value::str(&message)],
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mounts_like_express_router() {
        assert_eq!(
            strip_mount("/assets", "/assets/a.txt?x=1").as_deref(),
            Some("/a.txt?x=1")
        );
        assert_eq!(
            strip_mount("/assets", "/ASSETS/a.txt").as_deref(),
            Some("/a.txt")
        );
        assert_eq!(strip_mount("/assets", "/assets").as_deref(), Some("/"));
        assert_eq!(strip_mount("/assets", "/assets/").as_deref(), Some("/"));
        assert_eq!(strip_mount("/assets", "/assets?x").as_deref(), Some("/?x"));
        assert_eq!(strip_mount("/assets", "/assetsx"), None);
        assert_eq!(strip_mount("/assets", "/as"), None);
    }

    /// The cases of `isCanonicalFilePath` (@nestjs/platform-express 12.7.2), each as
    /// Node answers it.
    #[test]
    fn plain_file_paths_like_serve_files() {
        for path in [
            "/",
            "/a.txt",
            "/dir/",
            "/a%20b.txt",
            "/%E2%82%AC.txt",
            "/a%2",
            "/a%zz",
            "/a%",
            "/%25",
            "/%2G%",
            "/...",
            "/.a",
            "/a..b",
            "*",
        ] {
            assert!(is_plain_file_path(path), "{path}");
        }
        for path in [
            "//a.txt", "/a//b", "/./a", "/a/.", "/a/..", "/../a", "/a\\b", "/%2f", "/%2F", "/%5c",
            "/%61.txt", "/a%2etxt", "/%2D", "/%5F", "/%7e", "/%30", "/%5A", "/%7A",
        ] {
            assert!(!is_plain_file_path(path), "{path}");
        }
    }

    #[test]
    fn redirect_keeps_the_query_and_collapses_slashes() {
        let request = RequestHead {
            method: "GET".into(),
            original_url: "//docs?x=<1>".into(),
            headers: Vec::new(),
            remote_address: None,
            absolute: None,
        };
        let out = redirect_to_directory(&request);
        assert_eq!(out.status, 301);
        assert_eq!(out.header("location"), Some("/docs/?x=%3C1%3E"));
    }

    /// Expected values are Node 26.15.0's (and 22.24.0's)
    /// `encodeUrl(url.format(...))` of `url.parse(target)` with the pathname changed as
    /// serve-static does.
    #[test]
    fn redirect_keeps_an_absolute_form_scheme_and_host() {
        for (scheme, authority, rest, expected) in [
            (
                "http",
                "127.0.0.1",
                "/static/docs",
                "http://127.0.0.1/static/docs/",
            ),
            (
                "HTTP",
                "Example.COM",
                "/static/docs",
                "http://example.com/static/docs/",
            ),
            (
                "https",
                "h:8080",
                "/static/docs?a=1",
                "https://h:8080/static/docs/?a=1",
            ),
            ("http", "h:", "/static/docs", "http://h/static/docs/"),
            ("http", "h:080", "/s/d", "http://h:080/s/d/"),
            (
                "http",
                "[::FFFF:1.2.3.4]:81",
                "/static/docs",
                "http://[::ffff:1.2.3.4]:81/static/docs/",
            ),
            ("http", "[::1]:", "/s/d", "http://[::1]/s/d/"),
            ("http", "a_b+c", "/static/docs", "http://a_b+c/static/docs/"),
            ("http", "a!b", "/static/docs", "http://a!b/static/docs/"),
            ("foo", "h", "/static/docs", "foo://h/static/docs/"),
            ("http", "h", "//static/docs", "http://h/static/docs/"),
            (
                "http",
                "h",
                "/static/it's?q='|^{}`",
                "http://h/static/it%27s/?q=%27%7C%5E%7B%7D%60",
            ),
            (
                "http",
                "h",
                "/static/d|^{}",
                "http://h/static/d%7C%5E%7B%7D/",
            ),
            (
                "http",
                "h",
                "/static\\docs?a=\\",
                "http://h/static/docs/?a=%5C",
            ),
        ] {
            let request = RequestHead {
                method: "GET".into(),
                original_url: rest.into(),
                headers: Vec::new(),
                remote_address: None,
                absolute: Some((scheme.into(), authority.into())),
            };
            let out = redirect_to_directory(&request);
            assert_eq!(
                out.header("location"),
                Some(expected),
                "{scheme}://{authority}{rest}"
            );
        }
        let long = "a".repeat(256);
        assert_eq!(
            url_parse_origin("http", &format!("{long}:81")).as_deref(),
            Some("http://:81")
        );
        assert_eq!(
            url_parse_origin("http", &"a".repeat(255)).map(|o| o.len()),
            Some(262)
        );
        for authority in ["u:p@h", "a%41b", "a'b", "a;b"] {
            assert_eq!(url_parse_origin("http", authority), None, "{authority}");
        }
    }
}
