//! The options of `@WebSocketGateway()` that `IoAdapter` hands to socket.io, and theirs to
//! engine.io, with the defaults of each.

use super::Releases;
use crate::{Thrown, Value, cors::Cors, js::JsString, ws};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransportName {
    Polling,
    WebSocket,
}

impl TransportName {
    pub fn name(self) -> &'static str {
        match self {
            TransportName::Polling => "polling",
            TransportName::WebSocket => "websocket",
        }
    }
}

/// The `cookie` option: what stands around the session's id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cookie {
    pub name: String,
    /// With their `; ` in front.
    pub attributes: String,
}

impl Cookie {
    pub(super) fn header(&self, id: &str) -> String {
        format!("{}={id}{}", self.name, self.attributes)
    }
}

/// Times are in milliseconds, as JavaScript has them: they are also sent to the client.
#[derive(Clone, Debug)]
pub struct Options {
    /// As written.
    pub path: String,
    pub add_trailing_slash: bool,
    pub serve_client: bool,
    pub connect_timeout: f64,
    pub ping_timeout: f64,
    pub ping_interval: f64,
    pub upgrade_timeout: f64,
    pub max_http_buffer_size: f64,
    pub transports: Vec<TransportName>,
    pub allow_upgrades: bool,
    /// `httpCompression.threshold`, `None` for `false`.
    pub http_compression: Option<f64>,
    pub cookie: Option<Cookie>,
    pub cors: Option<Cors>,
    pub max_buffered_chunks: usize,
    pub http_request_body_timeout: f64,
    pub releases: Releases,
    /// The installed ws.
    pub ws: ws::Releases,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            path: "/socket.io".to_owned(),
            add_trailing_slash: true,
            serve_client: true,
            connect_timeout: 45_000.0,
            ping_timeout: 20_000.0,
            ping_interval: 25_000.0,
            upgrade_timeout: 10_000.0,
            max_http_buffer_size: 1e6,
            transports: vec![TransportName::Polling, TransportName::WebSocket],
            allow_upgrades: true,
            http_compression: Some(1024.0),
            cookie: None,
            cors: None,
            max_buffered_chunks: 10_000,
            http_request_body_timeout: 30_000.0,
            releases: Releases::LATEST,
            ws: ws::Releases::LATEST,
        }
    }
}

fn unsupported<T>(name: &str) -> Result<T, Thrown> {
    Err(Thrown::unsupported(format!(
        "the Socket.IO option `{name}`"
    )))
}

/// The properties of an options object, in order.
fn properties(value: &Value, name: &str) -> Result<Vec<(String, Value)>, Thrown> {
    match value {
        Value::Object(object) if object.borrow().is_plain() => {
            let object = object.borrow();
            let entries = object.entries();
            let entries = entries.map(|(key, value)| (key.to_string_lossy(), value.clone()));
            Ok(entries.collect())
        }
        _ => unsupported(name),
    }
}

impl Options {
    /// The options as the application computed them. What this module does not do is
    /// refused by name; so is a value of a type socket.io does not document, whose
    /// conversions are not reproduced.
    pub fn from_value(
        options: &Value,
        releases: Releases,
        ws: ws::Releases,
    ) -> Result<Options, Thrown> {
        let mut read = Options {
            releases,
            ws,
            ..Options::default()
        };
        if options.is_nullish() {
            return Ok(read);
        }
        for (name, value) in properties(options, "options")? {
            // `Object.assign()` copies an `undefined` over engine.io's default; socket.io's
            // own take a falsy value for none.
            let falsy = !value.truthy();
            let number = |least: f64| match &value {
                Value::Number(n) if *n >= least && n.is_finite() => Ok(*n),
                _ => unsupported(&name),
            };
            let boolean = || match &value {
                Value::Bool(b) => Ok(*b),
                _ => unsupported(&name),
            };
            match &*name {
                // Nest's own.
                "namespace" | "server" => {}
                "path" if falsy => {}
                "path" => match &value {
                    Value::String(path) => read.path = path.to_string_lossy(),
                    _ => return unsupported(&name),
                },
                "connectTimeout" if falsy => {}
                "connectTimeout" => read.connect_timeout = number(0.0)?,
                "serveClient" => read.serve_client = !matches!(value, Value::Bool(false)),
                "addTrailingSlash" => {
                    read.add_trailing_slash = !matches!(value, Value::Bool(false));
                }
                "pingTimeout" => read.ping_timeout = number(1.0)?,
                "pingInterval" => read.ping_interval = number(1.0)?,
                "upgradeTimeout" => read.upgrade_timeout = number(1.0)?,
                "httpRequestBodyTimeout" => read.http_request_body_timeout = number(1.0)?,
                "maxHttpBufferSize" => {
                    read.max_http_buffer_size = number(1.0)?;
                    // ws takes it as a 32-bit integer.
                    if read.max_http_buffer_size > f64::from(i32::MAX) {
                        return unsupported(&name);
                    }
                }
                "maxBufferedChunks" => read.max_buffered_chunks = number(1.0)? as usize,
                "allowUpgrades" => read.allow_upgrades = boolean()?,
                "transports" => read.transports = transports(&value)?,
                "httpCompression" if falsy => read.http_compression = None,
                "httpCompression" => read.http_compression = Some(threshold(&value)?),
                "cookie" if falsy => read.cookie = None,
                "cookie" => read.cookie = Some(cookie(&value)?),
                "cors" if falsy => read.cors = None,
                "cors" => {
                    // `Object.assign({}, defaults, true)`
                    let given = matches!(value, Value::Object(_));
                    let given = if given {
                        value.clone()
                    } else {
                        Value::Undefined
                    };
                    read.cors = crate::cors::from_options(&given)?;
                }
                // Off is what they are here.
                "perMessageDeflate"
                | "allowEIO3"
                | "connectionStateRecovery"
                | "cleanupEmptyChildNamespaces"
                    if falsy => {}
                "allowRequest" if falsy => {}
                _ => return unsupported(&name),
            }
        }
        Ok(read)
    }

    /// socket.io's `_path`.
    pub(super) fn path(&self) -> &str {
        self.path.strip_suffix('/').unwrap_or(&self.path)
    }

    /// engine.io's: what the target of a request starts with.
    pub(super) fn engine_path(&self) -> String {
        let slash = if self.add_trailing_slash { "/" } else { "" };
        format!("{}{slash}", self.path())
    }
}

fn transports(value: &Value) -> Result<Vec<TransportName>, Thrown> {
    let Value::Array(items) = value else {
        return unsupported("transports");
    };
    let items = items.borrow();
    let names = items.iter().map(|item| match item {
        Value::String(name) if name.eq_str("polling") => Ok(TransportName::Polling),
        Value::String(name) if name.eq_str("websocket") => Ok(TransportName::WebSocket),
        _ => unsupported("transports"),
    });
    names.collect()
}

fn threshold(value: &Value) -> Result<f64, Thrown> {
    if matches!(value, Value::Bool(true)) {
        // `len < undefined` is false: everything is compressed.
        return Ok(0.0);
    }
    let mut threshold = 0.0;
    for (name, value) in properties(value, "httpCompression")? {
        match (&*name, value) {
            ("threshold", Value::Number(n)) => threshold = n,
            _ => return unsupported(&format!("httpCompression.{name}")),
        }
    }
    Ok(threshold)
}

/// `cookie.serialize(name, id, { path: '/', httpOnly: true, sameSite: 'lax', ...value })`
fn cookie(value: &Value) -> Result<Cookie, Thrown> {
    let mut name = "io".to_owned();
    let mut path = Some("/".to_owned());
    let mut same_site = "; SameSite=Lax";
    let mut http_only = true;
    let (mut secure, mut partitioned) = (false, false);
    let (mut domain, mut max_age) = (None, None);
    let given = match value {
        Value::Bool(true) => Vec::new(),
        value => properties(value, "cookie")?,
    };
    for (key, value) in given {
        let option = format!("cookie.{key}");
        let refused = || unsupported(&option);
        let text = |value: &Value| match value {
            Value::String(text) => {
                let text = text.to_string_lossy();
                let plain = |byte: u8| (0x21..0x7f).contains(&byte) && !b";,\"\\=".contains(&byte);
                if text.bytes().all(plain) {
                    Ok(text)
                } else {
                    unsupported(&option)
                }
            }
            _ => unsupported(&option),
        };
        match &*key {
            "name" => name = text(&value)?,
            "path" if !value.truthy() => path = None,
            "path" => path = Some(text(&value)?),
            "domain" if !value.truthy() => domain = None,
            "domain" => domain = Some(text(&value)?),
            "httpOnly" => http_only = value.truthy(),
            "secure" => secure = value.truthy(),
            "partitioned" => partitioned = value.truthy(),
            "maxAge" => match value {
                Value::Number(age) if age.fract() == 0.0 => max_age = Some(age),
                _ => return refused(),
            },
            "sameSite" => {
                same_site = match &value {
                    value if !value.truthy() => "",
                    Value::Bool(true) => "; SameSite=Strict",
                    Value::String(site) => match &*site.to_string_lossy().to_lowercase() {
                        "lax" => "; SameSite=Lax",
                        "strict" => "; SameSite=Strict",
                        "none" => "; SameSite=None",
                        _ => return refused(),
                    },
                    _ => return refused(),
                };
            }
            _ => return refused(),
        }
    }
    let mut attributes = String::new();
    if let Some(age) = max_age {
        attributes.push_str(&format!("; Max-Age={}", crate::js::number::to_string(age)));
    }
    for (label, value) in [("Domain", domain), ("Path", path)] {
        if let Some(value) = value {
            attributes.push_str(&format!("; {label}={value}"));
        }
    }
    for (set, label) in [
        (http_only, "; HttpOnly"),
        (secure, "; Secure"),
        (partitioned, "; Partitioned"),
    ] {
        if set {
            attributes.push_str(label);
        }
    }
    attributes.push_str(same_site);
    Ok(Cookie { name, attributes })
}

/// `String(name)[0] !== '/'`: a namespace's name has its slash.
pub(super) fn namespace_name(name: &str) -> JsString {
    if name.starts_with('/') {
        JsString::from(name)
    } else {
        JsString::from(format!("/{name}"))
    }
}
