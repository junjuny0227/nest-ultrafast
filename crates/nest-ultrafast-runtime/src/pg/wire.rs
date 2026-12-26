//! The frontend side of the PostgreSQL wire protocol 3.0, as node-pg speaks it
//! (pg-protocol's serializer, `client.js`, `query.js`, `sasl.js`).

use std::fmt;

use base64::Engine as _;
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};

use super::Config;

/// A value of a `Bind` message: what node-pg's `prepareValue` made of an argument.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Param {
    Null,
    /// Format 0: the value's text.
    Text(String),
    /// Format 1: a `Buffer`'s bytes.
    Binary(Vec<u8>),
}

/// One result of a query: node-pg's `Result` before its rows are parsed.
#[derive(Clone, Debug, Default)]
pub struct Results {
    /// `(name, dataTypeID)` per column.
    pub fields: Vec<(String, u32)>,
    /// Each row's values in text format; `None` for NULL.
    pub rows: Vec<Vec<Option<Vec<u8>>>>,
    /// `command` and `rowCount` read from `CommandComplete`'s tag with node-pg's
    /// `/^([A-Za-z]+)(?: (\d+))?(?: (\d+))?/`; `None` when there was no tag (an empty
    /// query) or it does not match.
    pub command: Option<String>,
    pub row_count: Option<f64>,
}

/// An `ErrorResponse`: node-pg's `DatabaseError`, its fields by code letter in the
/// order the server sent them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DbError {
    pub fields: Vec<(u8, String)>,
}

impl DbError {
    pub fn field(&self, code: u8) -> Option<&str> {
        self.fields
            .iter()
            .find(|(c, _)| *c == code)
            .map(|(_, v)| v.as_str())
    }

    /// `message` (`M`).
    pub fn message(&self) -> &str {
        self.field(b'M').unwrap_or("")
    }
}

/// Why a query failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QueryError {
    /// The server answered with an error; the connection is still usable.
    Db(DbError),
    /// The connection failed (or what it read made no sense); it is not reused.
    Io(String),
    /// Something node-pg would do that is not reproduced (`~/.pgpass`, an
    /// authentication method it supports but this client does not).
    Unsupported(String),
}

impl fmt::Display for QueryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            QueryError::Db(error) => f.write_str(error.message()),
            QueryError::Io(message) | QueryError::Unsupported(message) => f.write_str(message),
        }
    }
}

impl From<std::io::Error> for QueryError {
    fn from(error: std::io::Error) -> Self {
        QueryError::Io(error.to_string())
    }
}

/// One open connection.
pub struct Connection {
    stream: TcpStream,
    buffer: Vec<u8>,
}

/// A message the server sent: its type byte and body.
struct Message {
    kind: u8,
    body: Vec<u8>,
}

struct Writer(Vec<u8>);

impl Writer {
    fn new() -> Self {
        Writer(Vec::new())
    }
    fn i16(&mut self, v: i16) -> &mut Self {
        self.0.extend_from_slice(&v.to_be_bytes());
        self
    }
    fn i32(&mut self, v: i32) -> &mut Self {
        self.0.extend_from_slice(&v.to_be_bytes());
        self
    }
    fn cstr(&mut self, s: &str) -> &mut Self {
        self.0.extend_from_slice(s.as_bytes());
        self.0.push(0);
        self
    }
    fn bytes(&mut self, b: &[u8]) -> &mut Self {
        self.0.extend_from_slice(b);
        self
    }
    /// The message with its type byte and length.
    fn message(&self, kind: u8) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.0.len() + 5);
        out.push(kind);
        out.extend_from_slice(&((self.0.len() + 4) as i32).to_be_bytes());
        out.extend_from_slice(&self.0);
        out
    }
}

fn cstring(body: &[u8], at: &mut usize) -> String {
    let end = body[*at..]
        .iter()
        .position(|&b| b == 0)
        .map_or(body.len(), |p| *at + p);
    let text = String::from_utf8_lossy(&body[*at..end]).into_owned();
    *at = (end + 1).min(body.len());
    text
}

fn read_i32(body: &[u8], at: usize) -> Result<i32, QueryError> {
    body.get(at..at + 4)
        .map(|b| i32::from_be_bytes([b[0], b[1], b[2], b[3]]))
        .ok_or_else(|| QueryError::Io("a message from the server is too short".to_owned()))
}

fn read_i16(body: &[u8], at: usize) -> Result<i16, QueryError> {
    body.get(at..at + 2)
        .map(|b| i16::from_be_bytes([b[0], b[1]]))
        .ok_or_else(|| QueryError::Io("a message from the server is too short".to_owned()))
}

fn error_fields(body: &[u8]) -> DbError {
    let mut fields = Vec::new();
    let mut at = 0;
    while at < body.len() && body[at] != 0 {
        let code = body[at];
        at += 1;
        fields.push((code, cstring(body, &mut at)));
    }
    DbError { fields }
}

type HmacSha256 = Hmac<Sha256>;

fn hmac(key: &[u8], data: &[u8]) -> Vec<u8> {
    let mut mac = HmacSha256::new_from_slice(key).expect("HMAC takes any key");
    mac.update(data);
    mac.finalize().into_bytes().to_vec()
}

/// PBKDF2-HMAC-SHA256 with one 32-byte block (SCRAM's `Hi()`).
fn hi(password: &[u8], salt: &[u8], iterations: u32) -> Vec<u8> {
    let mut first = salt.to_vec();
    first.extend_from_slice(&1u32.to_be_bytes());
    let mut u = hmac(password, &first);
    let mut out = u.clone();
    for _ in 1..iterations {
        u = hmac(password, &u);
        for (o, x) in out.iter_mut().zip(&u) {
            *o ^= x;
        }
    }
    out
}

/// The attributes of a SCRAM message (`r=...,s=...,i=...`).
fn attributes(text: &str) -> Vec<(char, &str)> {
    text.split(',')
        .filter_map(|part| {
            let mut chars = part.chars();
            let key = chars.next()?;
            part.get(1..)?.strip_prefix('=').map(|value| (key, value))
        })
        .collect()
}

impl Connection {
    /// Connects and authenticates (node-pg's `client.connect()`), then waits for
    /// `ReadyForQuery`.
    pub async fn open(config: &Config) -> Result<Connection, QueryError> {
        let stream = TcpStream::connect((config.host.as_str(), config.port))
            .await
            .map_err(|error| QueryError::Io(error.to_string()))?;
        stream.set_nodelay(true)?;
        let mut connection = Connection {
            stream,
            buffer: Vec::new(),
        };
        // pg-protocol's `startup`: protocol 3.0, the parameters, `client_encoding`.
        let mut w = Writer::new();
        w.i16(3).i16(0);
        w.cstr("user").cstr(&config.user);
        w.cstr("database").cstr(&config.database);
        w.cstr("client_encoding").cstr("UTF8");
        w.bytes(&[0]);
        let mut startup = ((w.0.len() + 4) as i32).to_be_bytes().to_vec();
        startup.extend_from_slice(&w.0);
        connection.stream.write_all(&startup).await?;
        connection.authenticate(config).await?;
        loop {
            let message = connection.read().await?;
            match message.kind {
                b'Z' => return Ok(connection),
                b'E' => return Err(QueryError::Db(error_fields(&message.body))),
                // ParameterStatus, BackendKeyData, NoticeResponse.
                _ => {}
            }
        }
    }

    async fn authenticate(&mut self, config: &Config) -> Result<(), QueryError> {
        let password = || {
            config.password.clone().ok_or_else(|| {
                QueryError::Unsupported(
                    "a server that asks for a password when none is configured (node-pg would read PGPASSWORD or ~/.pgpass)".to_owned(),
                )
            })
        };
        let mut scram: Option<(String, String)> = None;
        let mut server_signature: Option<Vec<u8>> = None;
        loop {
            let message = self.read().await?;
            match message.kind {
                b'E' => return Err(QueryError::Db(error_fields(&message.body))),
                b'R' => {}
                _ => {
                    return Err(QueryError::Io(
                        "the server sent an unexpected message while authenticating".to_owned(),
                    ));
                }
            }
            let body = &message.body;
            match read_i32(body, 0)? {
                0 => return Ok(()),
                3 => {
                    let password = password()?;
                    self.send(Writer::new().cstr(&password).message(b'p'))
                        .await?;
                }
                5 => {
                    let password = password()?;
                    let salt = body
                        .get(4..8)
                        .ok_or_else(|| QueryError::Io("an MD5 request without salt".to_owned()))?;
                    let inner = format!(
                        "{:x}",
                        md5::Md5::digest(format!("{password}{}", config.user).as_bytes())
                    );
                    let mut outer = inner.into_bytes();
                    outer.extend_from_slice(salt);
                    let hashed = format!("md5{:x}", md5::Md5::digest(&outer));
                    self.send(Writer::new().cstr(&hashed).message(b'p')).await?;
                }
                10 => {
                    let mut at = 4;
                    let mut mechanisms = Vec::new();
                    while at < body.len() && body[at] != 0 {
                        mechanisms.push(cstring(body, &mut at));
                    }
                    if !mechanisms.iter().any(|m| m == "SCRAM-SHA-256") {
                        return Err(QueryError::Unsupported(format!(
                            "SASL mechanisms {mechanisms:?} without SCRAM-SHA-256"
                        )));
                    }
                    password()?;
                    let mut nonce = [0u8; 18];
                    crate::js::crypto::fill_random(&mut nonce)
                        .map_err(|_| QueryError::Io("no random source".to_owned()))?;
                    let nonce = base64::engine::general_purpose::STANDARD.encode(nonce);
                    let first = format!("n,,n=*,r={nonce}");
                    let mut w = Writer::new();
                    w.cstr("SCRAM-SHA-256")
                        .i32(first.len() as i32)
                        .bytes(first.as_bytes());
                    self.send(w.message(b'p')).await?;
                    scram = Some((nonce, first[3..].to_owned()));
                }
                11 => {
                    let (client_nonce, client_first_bare) = scram.clone().ok_or_else(|| {
                        QueryError::Io("SASLContinue before SASL started".to_owned())
                    })?;
                    let server_first = String::from_utf8_lossy(&body[4..]).into_owned();
                    let attrs = attributes(&server_first);
                    let get = |key| attrs.iter().find(|(k, _)| *k == key).map(|(_, v)| *v);
                    let (Some(server_nonce), Some(salt), Some(iterations)) =
                        (get('r'), get('s'), get('i'))
                    else {
                        return Err(QueryError::Io(
                            "SASL: SCRAM-SERVER-FIRST-MESSAGE: a field is missing".to_owned(),
                        ));
                    };
                    if !server_nonce.starts_with(&client_nonce) {
                        return Err(QueryError::Io(
                            "SASL: SCRAM-SERVER-FIRST-MESSAGE: server nonce does not start with client nonce".to_owned(),
                        ));
                    }
                    let salt = base64::engine::general_purpose::STANDARD
                        .decode(salt)
                        .map_err(|_| QueryError::Io("SASL: bad salt".to_owned()))?;
                    let iterations: u32 = iterations
                        .parse()
                        .map_err(|_| QueryError::Io("SASL: bad iteration count".to_owned()))?;
                    let salted = hi(password()?.as_bytes(), &salt, iterations);
                    let client_key = hmac(&salted, b"Client Key");
                    let stored_key = Sha256::digest(&client_key);
                    let without_proof = format!("c=biws,r={server_nonce}");
                    let auth_message =
                        format!("{client_first_bare},{server_first},{without_proof}");
                    let client_signature = hmac(&stored_key, auth_message.as_bytes());
                    let proof: Vec<u8> = client_key
                        .iter()
                        .zip(&client_signature)
                        .map(|(a, b)| a ^ b)
                        .collect();
                    let server_key = hmac(&salted, b"Server Key");
                    server_signature = Some(hmac(&server_key, auth_message.as_bytes()));
                    let last = format!(
                        "{without_proof},p={}",
                        base64::engine::general_purpose::STANDARD.encode(proof)
                    );
                    self.send(Writer::new().bytes(last.as_bytes()).message(b'p'))
                        .await?;
                }
                12 => {
                    let text = String::from_utf8_lossy(&body[4..]).into_owned();
                    let verifier = attributes(&text)
                        .into_iter()
                        .find(|(k, _)| *k == 'v')
                        .map(|(_, v)| v.to_owned());
                    let expected = server_signature
                        .take()
                        .map(|s| base64::engine::general_purpose::STANDARD.encode(s));
                    if verifier.is_none() || verifier != expected {
                        return Err(QueryError::Io(
                            "SASL: SCRAM-SERVER-FINAL-MESSAGE: server signature does not match"
                                .to_owned(),
                        ));
                    }
                }
                other => {
                    return Err(QueryError::Unsupported(format!(
                        "the authentication method {other} the server asks for"
                    )));
                }
            }
        }
    }

    async fn send(&mut self, bytes: Vec<u8>) -> Result<(), QueryError> {
        crate::io::started().await;
        self.stream.write_all(&bytes).await?;
        Ok(())
    }

    async fn read(&mut self) -> Result<Message, QueryError> {
        loop {
            if self.buffer.len() >= 5 {
                let length = read_i32(&self.buffer, 1)? as usize;
                if length < 4 {
                    return Err(QueryError::Io("a message with a bad length".to_owned()));
                }
                if self.buffer.len() > length {
                    let kind = self.buffer[0];
                    let body = self.buffer[5..1 + length].to_vec();
                    self.buffer.drain(..1 + length);
                    return Ok(Message { kind, body });
                }
            }
            let mut chunk = [0u8; 16 * 1024];
            let n = self.stream.read(&mut chunk).await?;
            if n == 0 {
                return Err(QueryError::Io(
                    "Connection terminated unexpectedly".to_owned(),
                ));
            }
            self.buffer.extend_from_slice(&chunk[..n]);
        }
    }

    /// Reads the replies to one query until `ReadyForQuery`: every result (a simple
    /// query of several statements has several), or the first error.
    ///
    /// Even a reply that is already there is read in a later turn, as Node's event loop
    /// does: what else was started with this query (a Prisma join's other children) waits
    /// for its connection before anything that follows this query can ask for one.
    async fn results(&mut self) -> Result<Vec<Results>, QueryError> {
        tokio::task::yield_now().await;
        let mut out: Vec<Results> = Vec::new();
        let mut current: Option<Results> = None;
        let mut error: Option<DbError> = None;
        loop {
            let message = self.read().await?;
            let body = &message.body;
            match message.kind {
                b'T' => {
                    let count = read_i16(body, 0)? as usize;
                    let mut at = 2;
                    let mut fields = Vec::with_capacity(count);
                    for _ in 0..count {
                        let name = cstring(body, &mut at);
                        let oid = read_i32(body, at + 6)? as u32;
                        at += 18;
                        fields.push((name, oid));
                    }
                    // node-pg's `_checkForMultirow`: a finished result starts a new one.
                    if let Some(done) = current.take() {
                        out.push(done);
                    }
                    current = Some(Results {
                        fields,
                        ..Results::default()
                    });
                }
                b'D' => {
                    let count = read_i16(body, 0)? as usize;
                    let mut at = 2;
                    let mut row = Vec::with_capacity(count);
                    for _ in 0..count {
                        let length = read_i32(body, at)?;
                        at += 4;
                        if length < 0 {
                            row.push(None);
                        } else {
                            let end = at + length as usize;
                            let bytes = body.get(at..end).ok_or_else(|| {
                                QueryError::Io("a data row is too short".to_owned())
                            })?;
                            row.push(Some(bytes.to_vec()));
                            at = end;
                        }
                    }
                    current.get_or_insert_with(Results::default).rows.push(row);
                }
                b'C' => {
                    let mut at = 0;
                    let tag = cstring(body, &mut at);
                    let result = current.get_or_insert_with(Results::default);
                    command_complete(result, &tag);
                    out.push(current.take().expect("a result"));
                }
                b'I' => {
                    out.push(current.take().unwrap_or_default());
                }
                b'E' => {
                    error.get_or_insert_with(|| error_fields(body));
                }
                b'Z' => break,
                // ParseComplete, BindComplete, NoData, NoticeResponse, ParameterStatus,
                // NotificationResponse.
                _ => {}
            }
        }
        if let Some(error) = error {
            return Err(QueryError::Db(error));
        }
        if let Some(rest) = current {
            out.push(rest);
        }
        Ok(out)
    }

    /// `Query`: a simple query, every statement's result.
    pub async fn simple(&mut self, text: &str) -> Result<Vec<Results>, QueryError> {
        self.send(Writer::new().cstr(text).message(b'Q')).await?;
        self.results().await
    }

    /// Parse, Bind, Describe, Execute, Sync: node-pg's extended query with an unnamed
    /// statement and portal.
    pub async fn extended(
        &mut self,
        text: &str,
        params: &[Param],
    ) -> Result<Vec<Results>, QueryError> {
        let mut bytes = Writer::new().cstr("").cstr(text).i16(0).message(b'P');
        let mut bind = Writer::new();
        bind.cstr("").cstr("").i16(params.len() as i16);
        for param in params {
            bind.i16(if matches!(param, Param::Binary(_)) {
                1
            } else {
                0
            });
        }
        bind.i16(params.len() as i16);
        for param in params {
            match param {
                Param::Null => {
                    bind.i32(-1);
                }
                Param::Text(text) => {
                    bind.i32(text.len() as i32).bytes(text.as_bytes());
                }
                Param::Binary(data) => {
                    bind.i32(data.len() as i32).bytes(data);
                }
            }
        }
        bind.i16(1).i16(0);
        bytes.extend(bind.message(b'B'));
        bytes.extend(Writer::new().bytes(b"P").cstr("").message(b'D'));
        bytes.extend(Writer::new().cstr("").i32(0).message(b'E'));
        bytes.extend(Writer::new().message(b'S'));
        self.send(bytes).await?;
        self.results().await
    }

    /// `client.end()`: `Terminate`, then the socket closes.
    pub async fn terminate(mut self) {
        let _ = self.stream.write_all(&Writer::new().message(b'X')).await;
        let _ = self.stream.shutdown().await;
    }
}

/// node-pg's `Result.addCommandComplete` with `/^([A-Za-z]+)(?: (\d+))?(?: (\d+))?/`.
fn command_complete(result: &mut Results, tag: &str) {
    let letters = tag
        .find(|c: char| !c.is_ascii_alphabetic())
        .unwrap_or(tag.len());
    if letters == 0 {
        return;
    }
    result.command = Some(tag[..letters].to_owned());
    let mut rest = &tag[letters..];
    let mut numbers = Vec::new();
    while numbers.len() < 2 {
        let Some(after) = rest.strip_prefix(' ') else {
            break;
        };
        let digits = after
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(after.len());
        if digits == 0 {
            break;
        }
        numbers.push(&after[..digits]);
        rest = &after[digits..];
    }
    // `parseInt` of the digits.
    let number =
        |digits: &str| crate::js::number::from_js_string(&crate::js::JsString::from(digits));
    match numbers.as_slice() {
        [_, rows] => result.row_count = Some(number(rows)),
        [rows] => result.row_count = Some(number(rows)),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_tags_are_read_like_node_pg() {
        let read = |tag: &str| {
            let mut r = Results::default();
            command_complete(&mut r, tag);
            (r.command, r.row_count)
        };
        assert_eq!(read("INSERT 0 3"), (Some("INSERT".to_owned()), Some(3.0)));
        assert_eq!(read("UPDATE 2"), (Some("UPDATE".to_owned()), Some(2.0)));
        assert_eq!(read("SELECT 0"), (Some("SELECT".to_owned()), Some(0.0)));
        assert_eq!(read("CREATE TABLE"), (Some("CREATE".to_owned()), None));
        assert_eq!(read("SET"), (Some("SET".to_owned()), None));
        assert_eq!(read(""), (None, None));
    }

    #[test]
    fn scram_matches_rfc_7677() {
        // RFC 7677's example: user "user", password "pencil".
        let salt = base64::engine::general_purpose::STANDARD
            .decode("W22ZaJ0SNY7soEsUEjb6gQ==")
            .unwrap();
        let salted = hi(b"pencil", &salt, 4096);
        let client_key = hmac(&salted, b"Client Key");
        let stored_key = Sha256::digest(&client_key);
        let auth = "n=user,r=rOprNGfwEbeRWgbNEkqO,r=rOprNGfwEbeRWgbNEkqO%hvYDpWUa2RaTCAfuxFIlj)hNlF$k0,s=W22ZaJ0SNY7soEsUEjb6gQ==,i=4096,c=biws,r=rOprNGfwEbeRWgbNEkqO%hvYDpWUa2RaTCAfuxFIlj)hNlF$k0";
        let signature = hmac(&stored_key, auth.as_bytes());
        let proof: Vec<u8> = client_key
            .iter()
            .zip(&signature)
            .map(|(a, b)| a ^ b)
            .collect();
        assert_eq!(
            base64::engine::general_purpose::STANDARD.encode(proof),
            "dHzbZapWIk4jUhN+Ute9ytag9zjfMHgsqmmiz7AndVQ="
        );
        let server = hmac(&hmac(&salted, b"Server Key"), auth.as_bytes());
        assert_eq!(
            base64::engine::general_purpose::STANDARD.encode(server),
            "6rriTRBi23WpRR/wtup+mMhUZUn/dB5nLTJRsjl95G4="
        );
    }

    /// A reply that arrived before it is looked for is still read in a later turn.
    #[tokio::test]
    async fn a_reply_already_there_waits_for_the_next_turn() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let stream = TcpStream::connect(listener.local_addr().unwrap())
            .await
            .unwrap();
        let mut buffer = Writer::new().cstr("SELECT 0").message(b'C');
        buffer.extend(Writer::new().bytes(b"I").message(b'Z'));
        let mut connection = Connection { stream, buffer };
        let mut query = std::pin::pin!(connection.simple("SELECT"));
        let first =
            std::future::poll_fn(|cx| std::task::Poll::Ready(query.as_mut().poll(cx))).await;
        assert!(first.is_pending(), "answered in the turn it was sent in");
        assert_eq!(query.await.unwrap().len(), 1);
    }
}
