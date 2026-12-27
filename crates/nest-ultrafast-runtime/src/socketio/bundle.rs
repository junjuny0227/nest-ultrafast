//! The browser's client that socket.io 4.8.4 serves (`client-dist/`, MIT), as raw deflate
//! streams: a client that takes gzip, as every browser does, gets them as they are.
//! `tests/socketio/bundle.mjs` makes and checks them.

use std::sync::OnceLock;

use super::{
    encoding::{self, Encoding},
    engine::Request,
    http::Answer,
};

pub(super) const VERSION: &str = "4.8.4";

pub(super) struct File {
    name: &'static str,
    deflated: &'static [u8],
}

macro_rules! files {
    ($($name:literal),* $(,)?) => {
        [$(File {
            name: $name,
            deflated: include_bytes!(concat!("client/", $name, ".deflate")),
        }),*]
    };
}

static FILES: [File; 8] = files![
    "socket.io.esm.min.js",
    "socket.io.esm.min.js.map",
    "socket.io.js",
    "socket.io.js.map",
    "socket.io.min.js",
    "socket.io.min.js.map",
    "socket.io.msgpack.min.js",
    "socket.io.msgpack.min.js.map",
];

pub(super) fn file(name: &str) -> Option<&'static File> {
    FILES.iter().find(|file| file.name == name)
}

impl File {
    fn body(&self) -> Vec<u8> {
        miniz_oxide::inflate::decompress_to_vec(self.deflated).expect("the build made the stream")
    }

    /// `serve()`, behind the headers of the `cors` middleware.
    pub(super) fn answer(&self, request: &Request, mut headers: Vec<(String, String)>) -> Answer {
        let etag = format!("\"{VERSION}\"");
        let known = request.header_or_empty("if-none-match");
        if known == etag || known == format!("W/{etag}") {
            return Answer::whole(304, headers, Vec::new().into());
        }
        let kind = if self.name.ends_with(".map") {
            "json"
        } else {
            "javascript"
        };
        let mut set = |name: &str, value: String| headers.push((name.to_owned(), value));
        set("Cache-Control", "public, max-age=0".to_owned());
        set("Content-Type", format!("application/{kind}; charset=utf-8"));
        set("ETag", etag);
        let accepted = request.header_or_empty("accept-encoding");
        let ours = [Encoding::Brotli, Encoding::Gzip, Encoding::Deflate];
        let encoding = encoding::preferred(&accepted, &ours);
        let body = match encoding {
            None => self.body(),
            Some(encoding) => {
                set("content-encoding", encoding.name().to_owned());
                self.encoded(encoding)
            }
        };
        Answer::chunked(200, headers, body.into())
    }

    fn encoded(&self, encoding: Encoding) -> Vec<u8> {
        static GZIPPED: [OnceLock<Vec<u8>>; 8] = [const { OnceLock::new() }; 8];
        let make = || encoding.wrap(self.deflated, &self.body());
        let index = FILES.iter().position(|file| file.name == self.name);
        match (encoding, index) {
            (Encoding::Gzip, Some(index)) => GZIPPED[index].get_or_init(make).clone(),
            _ => make(),
        }
    }
}
