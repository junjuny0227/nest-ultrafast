//! `SwaggerModule.setup()` of @nestjs/swagger on Express, as the build computed it (M16).
//!
//! The build ran the application's own `setup()` in Node and recorded what it registered
//! on Express, in order ([`Setup::layers`]): routes whose handler answers a fixed text
//! (`res.type(...)` + `res.send(...)`: the OpenAPI document as JSON and YAML, the two
//! HTML pages of Swagger UI, `swagger-ui-init.js`) or throws `NotFoundException`
//! (`{path}/LICENSE`); the guard middleware that hides swagger-ui-dist's own
//! `index.html` and `LICENSE`; and `app.useStaticAssets(swagger-ui-dist, { prefix, index:
//! false })`, served by the `send` port from the files the build packed into the binary
//! ([`Assets`]: one zstd frame, decompressed on the first request that needs a file).
//! What depends on the request is done here, as Express and @nestjs/swagger do it.

use std::sync::{Arc, OnceLock};

use super::{Options, Static};
use crate::{
    Thrown,
    express::{self, Outgoing, Payload, RequestHead},
    js::{self, JsString},
    middleware::{Error, Flow, Layer, Response},
    router::{Match, Pattern},
};

/// A `SwaggerModule.createDocument()` call: the `app.setGlobalPrefix()` sites
/// (`prefix_sites`) the build computed its document after.
#[derive(Clone, Debug)]
pub struct Document {
    pub prefix_sites: Vec<u32>,
    pub at: String,
}

/// A `SwaggerModule.setup()` call.
#[derive(Clone, Debug)]
pub struct Setup {
    /// As [`Document::prefix_sites`]: `setup()` reads the prefix too.
    pub prefix_sites: Vec<u32>,
    /// `file:line:column` of the call, for messages.
    pub at: String,
    pub layers: Vec<SetupLayer>,
}

/// One registration of `setup()`, in its order.
#[derive(Clone, Debug)]
pub enum SetupLayer {
    /// `httpAdapter.get(path, handler)` (a plain path).
    Route { path: String, answer: Answer },
    /// `app.use(mount, guard)`; `every_method`: @nestjs/swagger 12.1.2's guard, which
    /// checks every method (12.1.3 checks `GET` and `HEAD` only).
    Guard { mount: String, every_method: bool },
    /// `app.useStaticAssets(root, { prefix: mount, index: false })`, `root` an index of
    /// [`Assets::roots`].
    Static { mount: String, root: usize },
}

/// What a route's handler does.
#[derive(Clone, Debug)]
pub enum Answer {
    /// `res.type(...)` (`content_type` is what Express made of it) and `res.send(text)`:
    /// `folder` when the request's pathname (`req.originalUrl` before `?`) ends with `/`
    /// or `/index.html`, else `plain`.
    Send {
        content_type: String,
        plain: Arc<str>,
        folder: Arc<str>,
    },
    /// `throw new NotFoundException()`.
    NotFound,
}

/// A static directory of the build machine ([`File`]s by their path under it).
#[derive(Clone, Debug)]
pub struct Root {
    /// The directory's absolute path, `send`'s `root`.
    pub root: String,
    pub files: Vec<File>,
}

/// A file of a [`Root`]: where its bytes are in the decompressed frame, and its
/// modification time in milliseconds (`stat.mtime.getTime()` on the build machine).
#[derive(Clone, Debug)]
pub struct File {
    pub name: String,
    pub offset: u64,
    pub size: u64,
    pub mtime: f64,
}

/// The files the setups serve: one zstd frame of all of them, one after another.
pub struct Assets {
    pub roots: Vec<Root>,
    zstd: std::borrow::Cow<'static, [u8]>,
    size: u64,
    decoded: OnceLock<Result<Vec<u8>, String>>,
}

impl std::fmt::Debug for Assets {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Assets")
            .field("roots", &self.roots.len())
            .field("compressed", &self.zstd.len())
            .field("size", &self.size)
            .finish()
    }
}

impl Assets {
    /// `zstd` holds `size` bytes once decompressed.
    pub fn new(
        roots: Vec<Root>,
        zstd: impl Into<std::borrow::Cow<'static, [u8]>>,
        size: u64,
    ) -> Arc<Assets> {
        Arc::new(Assets {
            roots,
            zstd: zstd.into(),
            size,
            decoded: OnceLock::new(),
        })
    }

    /// The decompressed files, decompressed on the first call.
    fn bytes(&self) -> Result<&[u8], String> {
        self.decoded
            .get_or_init(|| {
                use std::io::Read;
                let mut out = Vec::with_capacity(usize::try_from(self.size).unwrap_or(0));
                ruzstd::decoding::StreamingDecoder::new(&self.zstd[..])
                    .map_err(|error| error.to_string())?
                    .read_to_end(&mut out)
                    .map_err(|error| error.to_string())?;
                if out.len() as u64 != self.size {
                    return Err(format!(
                        "{} bytes where the build packed {}",
                        out.len(),
                        self.size
                    ));
                }
                Ok(out)
            })
            .as_deref()
            .map_err(|error| {
                format!("the Swagger UI files the build packed into the binary, which cannot be decompressed ({error})")
            })
    }
}

/// What a path of a [`Root`] is.
pub(super) enum Stat {
    Dir,
    File { size: u64, mtime: f64, offset: u64 },
}

/// Why a path of a [`Root`] is no file or directory: `ENOENT`/`ENOTDIR` (`send` answers
/// both with a 404), or a path whose answer the binary refuses.
pub(super) enum Missing {
    NotFound,
    NotDirectory,
    Refused(String),
}

/// A [`Root`] as `send` reads it: the file system of the build machine's directory.
#[derive(Clone, Debug)]
pub struct VirtualDir {
    assets: Arc<Assets>,
    root: usize,
}

impl VirtualDir {
    pub fn new(assets: Arc<Assets>, root: usize) -> VirtualDir {
        VirtualDir { assets, root }
    }

    pub(super) fn root_path(&self) -> &str {
        &self.assets.roots[self.root].root
    }

    /// `fs.stat(full)` of a normalized absolute path. On macOS the default file system
    /// (APFS) compares names without ASCII case (Node finds `SWAGGER-UI.CSS`); a name
    /// with other characters (Unicode case and normalization rules) is refused there.
    /// Elsewhere names compare byte for byte.
    pub(super) fn stat(&self, full: &str) -> Result<Stat, Missing> {
        let root = self.root_path().trim_end_matches('/');
        let Some(rest) = full.strip_prefix(root) else {
            return Err(Missing::NotFound);
        };
        if !rest.is_empty() && !rest.starts_with('/') {
            return Err(Missing::NotFound);
        }
        let trailing = rest.len() > 1 && rest.ends_with('/');
        let name = rest.trim_matches('/');
        if name.is_empty() {
            return Ok(Stat::Dir);
        }
        let insensitive = cfg!(target_os = "macos");
        if insensitive && !name.is_ascii() {
            return Err(Missing::Refused(format!(
                "the static file `{name}`, whose name is not ASCII (macOS's file system matches such names by Unicode rules the binary does not reproduce)"
            )));
        }
        let same = |a: &str, b: &str| {
            if insensitive {
                a.eq_ignore_ascii_case(b)
            } else {
                a == b
            }
        };
        let files = &self.assets.roots[self.root].files;
        if let Some(file) = files.iter().find(|f| same(&f.name, name)) {
            if trailing {
                return Err(Missing::NotDirectory);
            }
            return Ok(Stat::File {
                size: file.size,
                mtime: file.mtime,
                offset: file.offset,
            });
        }
        let is_dir = files.iter().any(|f| {
            f.name.len() > name.len()
                && f.name.as_bytes()[name.len()] == b'/'
                && same(&f.name[..name.len()], name)
        });
        if is_dir {
            return Ok(Stat::Dir);
        }
        // A file named as a directory on the way (`swagger-ui.css/x`): `ENOTDIR`.
        let mut prefix = name;
        while let Some(at) = prefix.rfind('/') {
            prefix = &prefix[..at];
            if files.iter().any(|f| same(&f.name, prefix)) {
                return Err(Missing::NotDirectory);
            }
        }
        Err(Missing::NotFound)
    }

    /// `len` bytes of the file at `offset` (from [`VirtualDir::stat`]), from `start`.
    pub(super) fn read(&self, offset: u64, start: u64, len: u64) -> Result<Vec<u8>, String> {
        let bytes = self.assets.bytes()?;
        let from = usize::try_from(offset + start).map_err(|e| e.to_string())?;
        let to = usize::try_from(offset + start + len).map_err(|e| e.to_string())?;
        bytes
            .get(from..to)
            .map(<[u8]>::to_vec)
            .ok_or_else(|| "a static file outside the packed files".to_owned())
    }
}

/// The Express layers of a setup, in its order; `serve_files`: the installed
/// `@nestjs/platform-express` wraps the static mount in `serveFiles()` (12.7.0 and later).
pub fn layers(
    setup: &Setup,
    assets: Option<&Arc<Assets>>,
    serve_files: bool,
) -> Result<Vec<Box<dyn Layer>>, String> {
    let mut out: Vec<Box<dyn Layer>> = Vec::new();
    for layer in &setup.layers {
        match layer {
            SetupLayer::Route { path, answer } => out.push(Box::new(Route {
                pattern: Pattern::parse(path),
                answer: answer.clone(),
            })),
            SetupLayer::Guard {
                mount,
                every_method,
            } => out.push(Box::new(Guard {
                mount: mount.clone(),
                every_method: *every_method,
            })),
            SetupLayer::Static { mount, root } => {
                let assets = assets.ok_or("the Swagger UI files are missing from the binary")?;
                let files = VirtualDir::new(Arc::clone(assets), *root);
                let options = Options {
                    index: Vec::new(),
                    ..Options::default()
                };
                let root = files.root_path().to_owned();
                out.push(Box::new(Static::virtual_files(
                    &options,
                    Some(mount.clone()),
                    root,
                    files,
                    serve_files,
                )));
            }
        }
    }
    Ok(out)
}

/// A route of `setup()`: Express runs a `GET` route for `HEAD` too.
struct Route {
    pattern: Pattern,
    answer: Answer,
}

impl Layer for Route {
    fn handle(&self, request: &RequestHead, _response: &mut Response) -> Flow {
        if request.method != "GET" && request.method != "HEAD" {
            return Flow::Next;
        }
        if !matches!(self.pattern.matches(request.path()), Match::Yes(_)) {
            return Flow::Next;
        }
        match &self.answer {
            Answer::NotFound => Flow::Error(Error::Thrown(Thrown::builtin(404, "Not Found", &[]))),
            Answer::Send {
                content_type,
                plain,
                folder,
            } => {
                // `httpAdapter.getRequestUrl(req).split('?')`: `req.originalUrl`.
                let pathname = request.original_url.split('?').next().unwrap_or_default();
                let text = if pathname.ends_with('/') || pathname.ends_with("/index.html") {
                    folder
                } else {
                    plain
                };
                Flow::Done(express::send(
                    request,
                    200,
                    &[],
                    Some(Payload {
                        content_type: content_type.clone().into(),
                        body: text.as_bytes().to_vec(),
                    }),
                ))
            }
        }
    }

    fn allows(&self, request: &RequestHead) -> &'static [&'static str] {
        if matches!(self.pattern.matches(request.path()), Match::Yes(_)) {
            &["GET", "HEAD"]
        } else {
            &[]
        }
    }
}

/// `app.use(mount, (req, res, next) => ... isStockSwaggerUiFile(req.path) ?
/// next(new NotFoundException()) : next())`.
struct Guard {
    mount: String,
    every_method: bool,
}

impl Layer for Guard {
    fn handle(&self, request: &RequestHead, _response: &mut Response) -> Flow {
        if !self.every_method && request.method != "GET" && request.method != "HEAD" {
            return Flow::Next;
        }
        let Some(url) = super::strip_mount(&self.mount, &request.original_url) else {
            return Flow::Next;
        };
        if is_stock_file(super::pathname(&url)) {
            Flow::Error(Error::Thrown(Thrown::builtin(404, "Not Found", &[])))
        } else {
            Flow::Next
        }
    }
}

/// `isStockSwaggerUiFile(pathname)`: `decodeURIComponent` (a malformed one is no stock
/// file), `posix.normalize('/' + decoded).toLowerCase()`, then `/index.html` or
/// `/license`. Only ASCII letters lower-case to the letters of those two names, so ASCII
/// lower-casing decides alike.
fn is_stock_file(pathname: &str) -> bool {
    let Some(decoded) = js::uri::decode_uri_component(&JsString::from(pathname)) else {
        return false;
    };
    let normalized = js::path::normalize(&format!("/{}", decoded.to_string_lossy()));
    normalized.eq_ignore_ascii_case("/index.html") || normalized.eq_ignore_ascii_case("/license")
}

/// Router 2's automatic `OPTIONS` answer (`sendOptionsResponse`), for a request the
/// router's stack ended without an answer: the methods of the routes whose path matched,
/// sorted and without repeats.
pub fn options_response(methods: &[&str]) -> Outgoing {
    let mut unique: Vec<&str> = Vec::new();
    for method in methods {
        if !unique.contains(method) {
            unique.push(method);
        }
    }
    unique.sort_unstable();
    let allow = unique.join(", ");
    let mut headers = crate::settings::init_headers();
    headers.extend([
        ("Allow".to_owned(), allow.clone()),
        ("Content-Length".to_owned(), allow.len().to_string()),
        ("Content-Type".to_owned(), "text/plain".to_owned()),
        ("X-Content-Type-Options".to_owned(), "nosniff".to_owned()),
    ]);
    Outgoing {
        status: 200,
        headers,
        body: allow.into_bytes(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stock_files_like_swagger() {
        for path in [
            "/index.html",
            "/INDEX.HTML",
            "/LICENSE",
            "/license",
            "/index%2ehtml",
            "/./index.html",
            "/x/../LICENSE",
            "//index.html",
        ] {
            assert!(is_stock_file(path), "{path}");
        }
        for path in [
            "/",
            "/index.htm",
            "/swagger-ui.css",
            "/%E0%A4%A",
            "/index.html/x",
            "/licence",
        ] {
            assert!(!is_stock_file(path), "{path}");
        }
    }

    #[test]
    fn options_are_sorted_and_unique() {
        let out = options_response(&["GET", "HEAD", "GET"]);
        assert_eq!(out.body, b"GET, HEAD");
        assert_eq!(out.header("allow"), Some("GET, HEAD"));
    }
}
