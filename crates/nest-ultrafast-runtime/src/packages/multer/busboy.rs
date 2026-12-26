//! busboy 1.6.0's `multipart/form-data` parser (`lib/types/multipart.js`, `lib/utils.js`)
//! with streamsearch 1.1.0 (`lib/sbmh.js`), ported statement by statement: the request's
//! `Content-Type`, each part's header block, the boundary search and its look-behind,
//! the limits, the charsets of names and values. It reads the whole body as Node's
//! busboy reads a body that arrives in one chunk: busboy first writes `"\r\n"` itself
//! (for a body without a preamble), then the body, then ends. A few malformed bodies
//! parse differently when Node gets them in several chunks (a lone `-` or `\r` right
//! after a boundary that another boundary follows, parts after the closing delimiter);
//! docs/diagnostics.md lists them. `tests/multer.rs` compares it with Node's busboy on
//! generated bodies.
//!
//! The parse is a list of events in the order busboy emits them synchronously, the
//! bytes of each file stream, and how the stream ended ([`Finish`]).

use crate::js::{
    JsString,
    buffer::{self, Encoding},
};

/// The limits as busboy reads them (`typeof limits.x === 'number' ? limits.x : default`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limits {
    pub field_size: f64,
    pub file_size: f64,
    pub files: f64,
    pub fields: f64,
    pub parts: f64,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            field_size: 1024.0 * 1024.0,
            file_size: f64::INFINITY,
            files: f64::INFINITY,
            fields: f64::INFINITY,
            parts: f64::INFINITY,
        }
    }
}

/// What `Busboy(cfg)` reads besides the headers.
#[derive(Clone, Debug, Default)]
pub struct Config {
    pub limits: Limits,
    /// `defParamCharset` when it is a non-empty string (`None`: no decoder, the
    /// parameter's text as it is).
    pub def_param_charset: Option<JsString>,
    /// `defCharset` when it is truthy (`None`: `utf8`).
    pub def_charset: Option<JsString>,
    pub preserve_path: bool,
}

/// What busboy emits while it parses, in order.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// `'field'`: the part's name (`undefined` without one), its value (`undefined`
    /// when busboy's decoder for the part's charset gives none) and info.
    Field {
        name: Option<JsString>,
        value: Option<JsString>,
        value_truncated: bool,
        encoding: JsString,
        mime_type: JsString,
    },
    /// `'file'`: a file stream starts (file `index` of [`Parsed::files`]).
    File {
        index: usize,
        name: Option<JsString>,
        filename: Option<JsString>,
        encoding: JsString,
        mime_type: JsString,
    },
    /// The file stream's `'limit'`: the file reached `fileSize`.
    FileLimit {
        index: usize,
    },
    /// The file stream got all its data (`push(null)`): its `'end'` follows.
    FileEnd {
        index: usize,
    },
    FilesLimit,
    FieldsLimit,
    PartsLimit,
    /// `this.emit('error', ...)` while parsing (`Malformed part header`): the parse
    /// goes on.
    Error(&'static str),
}

/// How the stream ended once the body was written.
#[derive(Clone, Debug, PartialEq)]
pub enum Finish {
    /// `'finish'`, then `'close'`.
    Closed,
    /// Destroyed with this error (`'error'`, then `'close'`): a file stream still open
    /// is destroyed with it first.
    Failed(&'static str),
    /// Never: a file stream opened after the closing delimiter never ends, and busboy
    /// waits for it.
    Hangs,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Parsed {
    pub events: Vec<Event>,
    /// The bytes each file stream gave, by index.
    pub files: Vec<Vec<u8>>,
    pub finish: Finish,
}

/// Why `Busboy(cfg)` throws.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    /// `Malformed content type`
    Malformed,
    /// `Unsupported content type: <the header>`
    Unsupported,
    /// `Multipart: Boundary not found`
    NoBoundary,
}

impl Refused {
    /// The error's message, for the request's `Content-Type` header.
    pub fn message(&self, content_type: &JsString) -> JsString {
        match self {
            Refused::Malformed => JsString::from("Malformed content type"),
            Refused::NoBoundary => JsString::from("Multipart: Boundary not found"),
            Refused::Unsupported => {
                let mut units = JsString::from("Unsupported content type: ")
                    .units()
                    .to_vec();
                units.extend_from_slice(content_type.units());
                JsString::from_units(units)
            }
        }
    }
}

/// `parseContentType(str)`: the type and subtype lower-cased, and the parameters (the
/// first of each name, names lower-cased).
#[derive(Clone, Debug, PartialEq)]
pub struct ContentType {
    pub kind: Vec<u16>,
    pub subtype: Vec<u16>,
    pub params: Vec<(Vec<u16>, Vec<u16>)>,
}

impl ContentType {
    fn param(&self, name: &str) -> Option<&[u16]> {
        let name: Vec<u16> = name.encode_utf16().collect();
        self.params
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, v)| v.as_slice())
    }
}

/// Parses a body for `Busboy({ headers: { 'content-type': content_type }, ...cfg })`.
pub fn parse(content_type: &JsString, body: &[u8], config: &Config) -> Result<Parsed, Refused> {
    let (mut search, machine) = write(content_type, body, config)?;
    Ok(machine.end(&mut search))
}

/// What busboy emitted once `start` is written, when more of the body may come.
pub fn parse_start(
    content_type: &JsString,
    start: &[u8],
    config: &Config,
) -> Result<Vec<Event>, Refused> {
    write(content_type, start, config).map(|(_, machine)| machine.events)
}

fn write(
    content_type: &JsString,
    body: &[u8],
    config: &Config,
) -> Result<(Search, Machine), Refused> {
    let con_type = parse_content_type(content_type.units()).ok_or(Refused::Malformed)?;
    if !(con_type.kind == units("multipart") && con_type.subtype == units("form-data")) {
        // busboy's other type, `application/x-www-form-urlencoded`, never reaches here:
        // multer calls busboy for `multipart/*` only.
        return Err(Refused::Unsupported);
    }
    let boundary = con_type.param("boundary").ok_or(Refused::NoBoundary)?;
    let mut needle = b"\r\n--".to_vec();
    // The header is Latin-1 text, one byte per character (`Buffer.from(string)` is
    // UTF-8, which is the same for the token and quoted characters a boundary has
    // below 0x80; above, each character is two bytes).
    needle.extend(JsString::from_units(boundary.to_vec()).to_utf8());
    let mut search = Search::new(needle);
    let mut machine = Machine::new(config);
    // `this.write(BUF_CRLF)`: in case there is no preamble.
    search.push(b"\r\n", &mut machine);
    if !machine.ignore {
        search.push(body, &mut machine);
    }
    Ok((search, machine))
}

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

// ---------------------------------------------------------------------------------------
// streamsearch 1.1.0

struct Search {
    needle: Vec<u8>,
    occ: [usize; 256],
    lookbehind: Vec<u8>,
    lb_size: usize,
    buf_pos: usize,
}

impl Search {
    fn new(needle: Vec<u8>) -> Search {
        let len = needle.len();
        let mut occ = [len; 256];
        if len > 1 {
            for (i, &byte) in needle.iter().enumerate().take(len - 1) {
                occ[usize::from(byte)] = len - 1 - i;
            }
        }
        Search {
            lookbehind: vec![0; len],
            needle,
            occ,
            lb_size: 0,
            buf_pos: 0,
        }
    }

    fn push(&mut self, chunk: &[u8], machine: &mut Machine) {
        let len = chunk.len();
        self.buf_pos = 0;
        let mut result = None;
        while result != Some(len) {
            result = Some(self.feed(chunk, machine));
        }
    }

    /// `destroy()`: the look-behind's bytes are data.
    fn destroy(&mut self, machine: &mut Machine) {
        if self.lb_size > 0 {
            let data = self.lookbehind[..self.lb_size].to_vec();
            machine.callback(false, Some(&data), 0, data.len());
        }
        self.lb_size = 0;
        self.buf_pos = 0;
    }

    /// `lookbehind[lbSize + pos]` for a negative `pos`, else `data[pos]`; `None` past
    /// the end (`undefined` in JavaScript, equal to no byte).
    fn char_at(&self, data: &[u8], pos: isize) -> Option<u8> {
        if pos < 0 {
            let at = self.lb_size as isize + pos;
            (at >= 0).then(|| self.lookbehind[at as usize])
        } else {
            data.get(pos as usize).copied()
        }
    }

    fn match_needle(&self, data: &[u8], mut pos: isize, len: isize) -> bool {
        for i in 0..len.max(0) as usize {
            let ch = self.char_at(data, pos);
            if ch.is_none() || ch != self.needle.get(i).copied() {
                return false;
            }
            pos += 1;
        }
        true
    }

    fn feed(&mut self, data: &[u8], machine: &mut Machine) -> usize {
        let len = data.len() as isize;
        let needle_len = self.needle.len() as isize;
        let mut pos = -(self.lb_size as isize);
        let last_pos = needle_len - 1;
        let last_char = self.needle[last_pos as usize];
        let end = len - needle_len;
        if pos < 0 {
            while pos < 0 && pos <= end {
                let next = pos + last_pos;
                let ch = self
                    .char_at(data, next)
                    .expect("inside the look-behind or the data");
                if ch == last_char && self.match_needle(data, pos, last_pos) {
                    // streamsearch sets the size to 0 before it compares `pos` with it,
                    // so what the look-behind held before the match is dropped.
                    self.lb_size = 0;
                    machine.callback(true, None, 0, 0);
                    self.buf_pos = (pos + needle_len) as usize;
                    return self.buf_pos;
                }
                pos += self.occ[usize::from(ch)] as isize;
            }
            while pos < 0 && !self.match_needle(data, pos, len - pos) {
                pos += 1;
            }
            if pos < 0 {
                let cut = (self.lb_size as isize + pos) as usize;
                if cut > 0 {
                    let cut_data = self.lookbehind[..cut].to_vec();
                    machine.callback(false, Some(&cut_data), 0, cut);
                }
                self.lb_size -= cut;
                // `lookbehind.copy(lookbehind, 0, bytesToCutOff, lookbehindSize)` after the
                // size went down: as streamsearch copies.
                if cut < self.lb_size {
                    self.lookbehind.copy_within(cut..self.lb_size, 0);
                }
                self.lookbehind[self.lb_size..self.lb_size + data.len()].copy_from_slice(data);
                self.lb_size += data.len();
                self.buf_pos = data.len();
                return data.len();
            }
            let held = self.lookbehind[..self.lb_size].to_vec();
            machine.callback(false, Some(&held), 0, held.len());
            self.lb_size = 0;
        }
        pos += self.buf_pos as isize;
        let first = self.needle[0];
        while pos <= end {
            let ch = data[(pos + last_pos) as usize];
            if ch == last_char
                && data[pos as usize] == first
                && self.needle[..last_pos as usize] == data[pos as usize..(pos + last_pos) as usize]
            {
                if pos > 0 {
                    machine.callback(true, Some(data), self.buf_pos, pos as usize);
                } else {
                    machine.callback(true, None, 0, 0);
                }
                self.buf_pos = (pos + needle_len) as usize;
                return self.buf_pos;
            }
            pos += self.occ[usize::from(ch)] as isize;
        }
        while pos < len {
            let at = pos as usize;
            if data[at] != first || data[at..] != self.needle[..data.len() - at] {
                pos += 1;
                continue;
            }
            self.lookbehind[..data.len() - at].copy_from_slice(&data[at..]);
            self.lb_size = data.len() - at;
            break;
        }
        if pos > 0 {
            let upto = if pos < len { pos as usize } else { data.len() };
            machine.callback(false, Some(data), self.buf_pos, upto);
        }
        self.buf_pos = data.len();
        data.len()
    }
}

// ---------------------------------------------------------------------------------------
// busboy 1.6.0: `HeaderParser`

const MAX_HEADER_PAIRS: u32 = 2000;
const MAX_HEADER_SIZE: u32 = 16 * 1024;

#[derive(Clone, Copy, PartialEq, Eq)]
enum HState {
    Name,
    PreOws,
    Value,
}

/// One part's header block: names lower-cased, every value of a name in order.
type Header = Vec<(Vec<u16>, Vec<Vec<u16>>)>;

struct HeaderParser {
    header: Header,
    pair_count: u32,
    byte_count: u32,
    state: HState,
    name: Vec<u16>,
    value: Vec<u16>,
    crlf: u8,
}

enum Pushed {
    Malformed,
    /// Where the data goes on (`pos`, which may be past `end`), and the header block
    /// when it is complete.
    At(usize, Option<Header>),
}

impl HeaderParser {
    fn new() -> HeaderParser {
        HeaderParser {
            header: Vec::new(),
            pair_count: 0,
            byte_count: 0,
            state: HState::Name,
            name: Vec::new(),
            value: Vec::new(),
            crlf: 0,
        }
    }

    fn reset(&mut self) {
        *self = HeaderParser::new();
    }

    fn push(&mut self, chunk: &[u8], mut pos: usize, end: usize) -> Pushed {
        let latin1 = |from: usize, to: usize| -> Vec<u16> {
            chunk[from..to.min(chunk.len())]
                .iter()
                .map(|&b| u16::from(b))
                .collect()
        };
        let mut start = pos;
        while pos < end {
            if self.state == HState::Name {
                let mut done = false;
                while pos < end {
                    if self.byte_count == MAX_HEADER_SIZE {
                        return Pushed::Malformed;
                    }
                    self.byte_count += 1;
                    let code = chunk[pos];
                    if TOKEN[usize::from(code)] != 1 {
                        if code != b':' {
                            return Pushed::Malformed;
                        }
                        self.name.extend(latin1(start, pos));
                        if self.name.is_empty() {
                            return Pushed::Malformed;
                        }
                        pos += 1;
                        done = true;
                        self.state = HState::PreOws;
                        break;
                    }
                    pos += 1;
                }
                if !done {
                    self.name.extend(latin1(start, pos));
                    break;
                }
            }
            if self.state == HState::PreOws {
                let mut done = false;
                while pos < end {
                    if self.byte_count == MAX_HEADER_SIZE {
                        return Pushed::Malformed;
                    }
                    self.byte_count += 1;
                    let code = chunk[pos];
                    if code != b' ' && code != b'\t' {
                        start = pos;
                        done = true;
                        self.state = HState::Value;
                        break;
                    }
                    pos += 1;
                }
                if !done {
                    break;
                }
            }
            // HPARSER_VALUE
            match self.crlf {
                0 => {
                    while pos < end {
                        if self.byte_count == MAX_HEADER_SIZE {
                            return Pushed::Malformed;
                        }
                        self.byte_count += 1;
                        let code = chunk[pos];
                        if FIELD_VCHAR[usize::from(code)] != 1 {
                            if code != b'\r' {
                                return Pushed::Malformed;
                            }
                            self.crlf += 1;
                            break;
                        }
                        pos += 1;
                    }
                    // `this.value += chunk.latin1Slice(start, pos++)`
                    self.value.extend(latin1(start, pos));
                    pos += 1;
                }
                1 => {
                    if self.byte_count == MAX_HEADER_SIZE {
                        return Pushed::Malformed;
                    }
                    self.byte_count += 1;
                    let code = chunk[pos];
                    pos += 1;
                    if code != b'\n' {
                        return Pushed::Malformed;
                    }
                    self.crlf += 1;
                }
                2 => {
                    if self.byte_count == MAX_HEADER_SIZE {
                        return Pushed::Malformed;
                    }
                    self.byte_count += 1;
                    let code = chunk[pos];
                    if code == b' ' || code == b'\t' {
                        // A folded value.
                        start = pos;
                        self.crlf = 0;
                    } else {
                        self.pair_count += 1;
                        if self.pair_count < MAX_HEADER_PAIRS {
                            let name: Vec<u16> =
                                self.name.iter().map(|&u| ascii_lower(u)).collect();
                            let value = std::mem::take(&mut self.value);
                            match self.header.iter_mut().find(|(n, _)| *n == name) {
                                Some((_, values)) => values.push(value),
                                None => self.header.push((name, vec![value])),
                            }
                        }
                        if code == b'\r' {
                            self.crlf += 1;
                            pos += 1;
                        } else {
                            start = pos;
                            self.crlf = 0;
                            self.state = HState::Name;
                            self.name.clear();
                            self.value.clear();
                        }
                    }
                }
                _ => {
                    if self.byte_count == MAX_HEADER_SIZE {
                        return Pushed::Malformed;
                    }
                    self.byte_count += 1;
                    let code = chunk[pos];
                    pos += 1;
                    if code != b'\n' {
                        return Pushed::Malformed;
                    }
                    let header = std::mem::take(&mut self.header);
                    self.reset();
                    return Pushed::At(pos, Some(header));
                }
            }
        }
        Pushed::At(pos, None)
    }
}

// ---------------------------------------------------------------------------------------
// busboy 1.6.0: `Multipart`

/// The part busboy is reading now.
enum Part {
    None,
    Field(Vec<u8>),
    File,
}

struct Machine {
    limits: Limits,
    param_decoder: Option<Decoder>,
    def_charset: JsString,
    preserve_path: bool,

    parts: f64,
    fields: f64,
    files: f64,
    skip_part: bool,
    part: Part,
    file_size: f64,
    field_size: f64,
    part_charset: JsString,
    part_encoding: JsString,
    part_type: JsString,
    part_name: Option<JsString>,
    part_truncated: bool,
    hit_files_limit: bool,
    hit_fields_limit: bool,

    hparser: HeaderParser,
    /// `this._hparser !== null`
    reading_header: bool,
    match_post_boundary: u8,
    complete: bool,
    /// `this._bparser = ignoreData`: later writes and `destroy()` do nothing.
    ignore: bool,
    /// File streams that have not ended (`_fileEndsLeft` counts down on `'end'`).
    open_file: Option<usize>,

    events: Vec<Event>,
    file_data: Vec<Vec<u8>>,
}

impl Machine {
    fn new(config: &Config) -> Machine {
        Machine {
            limits: config.limits,
            param_decoder: config
                .def_param_charset
                .as_ref()
                .filter(|c| !c.is_empty())
                .map(get_decoder),
            def_charset: config
                .def_charset
                .clone()
                .filter(|c| !c.is_empty())
                .unwrap_or_else(|| JsString::from("utf8")),
            preserve_path: config.preserve_path,
            parts: -1.0,
            fields: 0.0,
            files: 0.0,
            skip_part: false,
            part: Part::None,
            file_size: 0.0,
            field_size: 0.0,
            part_charset: JsString::from("utf8"),
            part_encoding: JsString::from("7bit"),
            part_type: JsString::from("text/plain"),
            part_name: None,
            part_truncated: false,
            hit_files_limit: false,
            hit_fields_limit: false,
            hparser: HeaderParser::new(),
            reading_header: false,
            match_post_boundary: 0,
            complete: false,
            ignore: false,
            open_file: None,
            events: Vec::new(),
            file_data: Vec::new(),
        }
    }

    /// The header block of a part is complete.
    fn on_header(&mut self, header: Header) {
        self.reading_header = false;
        self.skip_part = false;
        self.part_type = JsString::from("text/plain");
        self.part_charset = self.def_charset.clone();
        self.part_encoding = JsString::from("7bit");
        self.part_name = None;
        self.part_truncated = false;
        let first = |name: &str| {
            let name = units(name);
            header
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(_, values)| values[0].clone())
        };
        let mut filename: Option<JsString> = None;
        let Some(disposition) = first("content-disposition") else {
            self.skip_part = true;
            return;
        };
        let decoder = self.param_decoder;
        let Some(disp) = parse_disposition(&disposition, decoder) else {
            self.skip_part = true;
            return;
        };
        if disp.0 != units("form-data") {
            self.skip_part = true;
            return;
        }
        let param = |name: &str| {
            let name = units(name);
            disp.1
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(_, v)| v.clone())
        };
        // `if (disp.params.name)`: an empty name is none.
        if let Some(name) = param("name").filter(|n| !n.is_empty()) {
            self.part_name = Some(JsString::from_units(name));
        }
        if let Some(name) = param("filename*").filter(|n| !n.is_empty()) {
            filename = Some(JsString::from_units(name));
        } else if let Some(name) = param("filename").filter(|n| !n.is_empty()) {
            filename = Some(JsString::from_units(name));
        }
        if let Some(name) = &filename
            && !self.preserve_path
        {
            filename = Some(basename(name));
        }
        if let Some(content_type) = first("content-type")
            && let Some(con_type) = parse_content_type(&content_type)
        {
            let mut part_type = con_type.kind.clone();
            part_type.push(u16::from(b'/'));
            part_type.extend(&con_type.subtype);
            self.part_type = JsString::from_units(part_type);
            if let Some(charset) = con_type.param("charset") {
                self.part_charset =
                    JsString::from_units(charset.iter().map(|&u| latin1_lower(u)).collect());
            }
        }
        if let Some(encoding) = first("content-transfer-encoding") {
            self.part_encoding =
                JsString::from_units(encoding.iter().map(|&u| latin1_lower(u)).collect());
        }
        if self.part_type == JsString::from("application/octet-stream") || filename.is_some() {
            if self.files == self.limits.files {
                if !self.hit_files_limit {
                    self.hit_files_limit = true;
                    self.events.push(Event::FilesLimit);
                }
                self.skip_part = true;
                return;
            }
            self.files += 1.0;
            self.file_size = 0.0;
            let index = self.file_data.len();
            self.file_data.push(Vec::new());
            self.open_file = Some(index);
            self.part = Part::File;
            self.events.push(Event::File {
                index,
                name: self.part_name.clone(),
                filename,
                encoding: self.part_encoding.clone(),
                mime_type: self.part_type.clone(),
            });
        } else {
            if self.fields == self.limits.fields {
                if !self.hit_fields_limit {
                    self.hit_fields_limit = true;
                    self.events.push(Event::FieldsLimit);
                }
                self.skip_part = true;
                return;
            }
            self.fields += 1.0;
            self.part = Part::Field(Vec::new());
            self.field_size = 0.0;
        }
    }

    /// `ssCb(isMatch, data, start, end, isDataSafe)`
    fn callback(&mut self, is_match: bool, data: Option<&[u8]>, mut start: usize, end: usize) {
        if let Some(data) = data {
            'retry: loop {
                if self.reading_header {
                    match self.hparser.push(data, start, end) {
                        Pushed::Malformed => {
                            self.reading_header = false;
                            self.hparser.reset();
                            self.events.push(Event::Error("Malformed part header"));
                            break 'retry;
                        }
                        Pushed::At(at, header) => {
                            start = at;
                            if let Some(header) = header {
                                self.on_header(header);
                            }
                        }
                    }
                }
                if start == end {
                    break;
                }
                if self.match_post_boundary != 0 {
                    if self.match_post_boundary == 1 {
                        match data.get(start) {
                            Some(b'-') => {
                                self.match_post_boundary = 2;
                                start += 1;
                            }
                            Some(b'\r') => {
                                self.match_post_boundary = 3;
                                start += 1;
                            }
                            _ => self.match_post_boundary = 0,
                        }
                        if start == end {
                            return;
                        }
                    }
                    if self.match_post_boundary == 2 {
                        self.match_post_boundary = 0;
                        if data.get(start) == Some(&b'-') {
                            // The closing delimiter.
                            self.complete = true;
                            self.ignore = true;
                            return;
                        }
                        // Not `--`: the dash read is data.
                        self.callback(false, Some(b"-"), 0, 1);
                    } else if self.match_post_boundary == 3 {
                        self.match_post_boundary = 0;
                        if data.get(start) == Some(&b'\n') {
                            start += 1;
                            if self.parts >= self.limits.parts {
                                break;
                            }
                            self.reading_header = true;
                            if start == end {
                                break;
                            }
                            continue 'retry;
                        }
                        // Not CR LF: the CR read is data.
                        self.callback(false, Some(b"\r"), 0, 1);
                    }
                }
                if !self.skip_part {
                    let available = end.saturating_sub(start) as f64;
                    match &mut self.part {
                        Part::File => {
                            let take = available.min(self.limits.file_size - self.file_size);
                            let take = take.max(0.0) as usize;
                            let chunk = &data[start..start + take];
                            self.file_size += take as f64;
                            let index = self.open_file.expect("a file part has a stream");
                            self.file_data[index].extend_from_slice(chunk);
                            if self.file_size == self.limits.file_size {
                                self.events.push(Event::FileLimit { index });
                                self.skip_part = true;
                            }
                        }
                        Part::Field(value) => {
                            let take = available.min(self.limits.field_size - self.field_size);
                            let take = take.max(0.0) as usize;
                            value.extend_from_slice(&data[start..start + take]);
                            self.field_size += take as f64;
                            if self.field_size == self.limits.field_size {
                                self.skip_part = true;
                                self.part_truncated = true;
                            }
                        }
                        Part::None => {}
                    }
                }
                break;
            }
        }
        if is_match {
            self.match_post_boundary = 1;
            match std::mem::replace(&mut self.part, Part::None) {
                Part::File => {
                    let index = self.open_file.take().expect("a file part has a stream");
                    self.events.push(Event::FileEnd { index });
                }
                Part::Field(value) => {
                    let value = if value.is_empty() {
                        Some(JsString::new())
                    } else {
                        get_decoder(&self.part_charset).bytes(&value)
                    };
                    self.field_size = 0.0;
                    self.events.push(Event::Field {
                        name: self.part_name.clone(),
                        value,
                        value_truncated: self.part_truncated,
                        encoding: self.part_encoding.clone(),
                        mime_type: self.part_type.clone(),
                    });
                }
                Part::None => {}
            }
            self.parts += 1.0;
            if self.parts == self.limits.parts {
                self.events.push(Event::PartsLimit);
            }
        }
    }

    /// `end()`: `_final`, then the end state busboy checks.
    fn end(mut self, search: &mut Search) -> Parsed {
        if !self.ignore {
            search.destroy(&mut self);
        }
        let finish = if !self.complete {
            Finish::Failed("Unexpected end of form")
        } else if self.open_file.is_some() {
            // `_fileEndsLeft` never reaches 0.
            Finish::Hangs
        } else if self.reading_header {
            Finish::Failed("Malformed part header")
        } else {
            Finish::Closed
        };
        Parsed {
            events: self.events,
            files: self.file_data,
            finish,
        }
    }
}

// ---------------------------------------------------------------------------------------
// busboy 1.6.0: `lib/utils.js`

/// `getDecoder(charset)`: the decoders busboy has. `other` is meant to decode with
/// `TextDecoder`, but it is an arrow function that busboy `bind()`s to the charset, so
/// `this` is not the charset: `new TextDecoder(this)` always throws, and it gives
/// `undefined` for anything but empty data.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decoder {
    Utf8,
    Latin1,
    Utf16le,
    Base64,
    Other,
}

pub fn get_decoder(charset: &JsString) -> Decoder {
    let name = |units: &[u16]| String::from_utf16(units).ok();
    let known = |text: &str| match text {
        "utf-8" | "utf8" => Some(Decoder::Utf8),
        "latin1" | "ascii" | "us-ascii" | "iso-8859-1" | "iso8859-1" | "iso88591"
        | "iso_8859-1" | "windows-1252" | "iso_8859-1:1987" | "cp1252" | "x-cp1252" => {
            Some(Decoder::Latin1)
        }
        "utf16le" | "utf-16le" | "ucs2" | "ucs-2" => Some(Decoder::Utf16le),
        "base64" => Some(Decoder::Base64),
        _ => None,
    };
    if let Some(found) = name(charset.units()).as_deref().and_then(known) {
        return found;
    }
    // `charset.toLowerCase()`: none of the names has a character outside ASCII, so only
    // ASCII letters can make a name match.
    let lower: Vec<u16> = charset.units().iter().map(|&u| ascii_lower(u)).collect();
    name(&lower)
        .as_deref()
        .and_then(known)
        .unwrap_or(Decoder::Other)
}

impl Decoder {
    /// The decoder on bytes (a field's value). `None` is `undefined`.
    pub fn bytes(self, data: &[u8]) -> Option<JsString> {
        if data.is_empty() {
            return Some(JsString::new());
        }
        Some(match self {
            Decoder::Utf8 => buffer::slice(data, Encoding::Utf8),
            Decoder::Latin1 => buffer::slice(data, Encoding::Latin1),
            Decoder::Utf16le => buffer::slice(data, Encoding::Utf16le),
            Decoder::Base64 => buffer::slice(data, Encoding::Base64),
            Decoder::Other => return None,
        })
    }

    /// The decoder on a parameter's text (Latin-1, one character per byte), with the
    /// hint: `2` when it had a percent-encoded byte above 0x7F or is not extended.
    fn text(self, data: &[u16], hint: u8) -> Option<Vec<u16>> {
        if data.is_empty() {
            return Some(Vec::new());
        }
        // `Buffer.from(data, 'latin1')`
        let bytes = || data.iter().map(|&u| u as u8).collect::<Vec<u8>>();
        Some(match self {
            Decoder::Utf8 if hint < 2 => data.to_vec(),
            Decoder::Utf8 => buffer::slice(&bytes(), Encoding::Utf8).units().to_vec(),
            Decoder::Latin1 => data.to_vec(),
            Decoder::Utf16le => buffer::slice(&bytes(), Encoding::Utf16le).units().to_vec(),
            Decoder::Base64 => buffer::slice(&bytes(), Encoding::Base64).units().to_vec(),
            Decoder::Other => return None,
        })
    }
}

fn table(table: &[u8; 256], code: u16) -> bool {
    usize::from(code) < 256 && table[usize::from(code)] == 1
}

fn ascii_lower(unit: u16) -> u16 {
    if (u16::from(b'A')..=u16::from(b'Z')).contains(&unit) {
        unit + 32
    } else {
        unit
    }
}

/// `toLowerCase()` of a Latin-1 character (what header values hold).
fn latin1_lower(unit: u16) -> u16 {
    match unit {
        0x41..=0x5A | 0xC0..=0xD6 | 0xD8..=0xDE => unit + 32,
        _ => unit,
    }
}

const WS: [u16; 2] = [b' ' as u16, b'\t' as u16];

/// `parseContentType(str)`
pub fn parse_content_type(text: &[u16]) -> Option<ContentType> {
    if text.is_empty() {
        return None;
    }
    let mut params = Vec::new();
    let mut i = 0;
    while i < text.len() {
        let code = text[i];
        if !table(&TOKEN, code) {
            if code != u16::from(b'/') || i == 0 {
                return None;
            }
            break;
        }
        i += 1;
    }
    if i == text.len() {
        return None;
    }
    let kind: Vec<u16> = text[..i].iter().map(|&u| ascii_lower(u)).collect();
    i += 1;
    let subtype_start = i;
    while i < text.len() {
        if !table(&TOKEN, text[i]) {
            if i == subtype_start {
                return None;
            }
            parse_content_type_params(text, i, &mut params)?;
            break;
        }
        i += 1;
    }
    if i == subtype_start {
        return None;
    }
    let subtype: Vec<u16> = text[subtype_start..i]
        .iter()
        .map(|&u| ascii_lower(u))
        .collect();
    Some(ContentType {
        kind,
        subtype,
        params,
    })
}

/// A quoted value from just after its opening quote: the value and where the closing
/// quote is, or `None` when it is malformed.
fn quoted(text: &[u16], mut i: usize) -> Option<(Vec<u16>, usize)> {
    let mut value = Vec::new();
    let mut value_start = i;
    let mut escaping = false;
    while i < text.len() {
        let code = text[i];
        if code == u16::from(b'\\') {
            if escaping {
                value_start = i;
                escaping = false;
            } else {
                value.extend_from_slice(&text[value_start..i]);
                escaping = true;
            }
            i += 1;
            continue;
        }
        if code == u16::from(b'"') {
            if escaping {
                value_start = i;
                escaping = false;
                i += 1;
                continue;
            }
            value.extend_from_slice(&text[value_start..i]);
            break;
        }
        if escaping {
            value_start = i - 1;
            escaping = false;
        }
        if !table(&QDTEXT, code) {
            return None;
        }
        i += 1;
    }
    if i == text.len() {
        return None;
    }
    Some((value, i))
}

fn skip_ws(text: &[u16], mut i: usize) -> usize {
    while i < text.len() && WS.contains(&text[i]) {
        i += 1;
    }
    i
}

fn parse_content_type_params(
    text: &[u16],
    mut i: usize,
    params: &mut Vec<(Vec<u16>, Vec<u16>)>,
) -> Option<()> {
    while i < text.len() {
        i = skip_ws(text, i);
        if i == text.len() {
            break;
        }
        if text[i] != u16::from(b';') {
            return None;
        }
        i += 1;
        i = skip_ws(text, i);
        if i == text.len() {
            return None;
        }
        let name_start = i;
        while i < text.len() {
            if !table(&TOKEN, text[i]) {
                if text[i] != u16::from(b'=') {
                    return None;
                }
                break;
            }
            i += 1;
        }
        if i == text.len() {
            return None;
        }
        let name = text[name_start..i].to_vec();
        i += 1;
        if i == text.len() {
            return None;
        }
        let value;
        if text[i] == u16::from(b'"') {
            let (found, at) = quoted(text, i + 1)?;
            value = found;
            i = at + 1;
        } else {
            let value_start = i;
            while i < text.len() {
                if !table(&TOKEN, text[i]) {
                    if i == value_start {
                        return None;
                    }
                    break;
                }
                i += 1;
            }
            value = text[value_start..i].to_vec();
        }
        let name: Vec<u16> = name.iter().map(|&u| ascii_lower(u)).collect();
        if !params.iter().any(|(n, _)| *n == name) {
            params.push((name, value));
        }
    }
    Some(())
}

/// `parseDisposition(str, defDecoder)`: the type lower-cased and the parameters, or
/// `None` when it is malformed.
type Disposition = (Vec<u16>, Vec<(Vec<u16>, Vec<u16>)>);

fn parse_disposition(text: &[u16], decoder: Option<Decoder>) -> Option<Disposition> {
    if text.is_empty() {
        return None;
    }
    let mut params = Vec::new();
    let mut i = 0;
    while i < text.len() {
        if !table(&TOKEN, text[i]) {
            parse_disposition_params(text, i, &mut params, decoder)?;
            break;
        }
        i += 1;
    }
    let kind: Vec<u16> = text[..i].iter().map(|&u| ascii_lower(u)).collect();
    Some((kind, params))
}

fn parse_disposition_params(
    text: &[u16],
    mut i: usize,
    params: &mut Vec<(Vec<u16>, Vec<u16>)>,
    decoder: Option<Decoder>,
) -> Option<()> {
    while i < text.len() {
        i = skip_ws(text, i);
        if i == text.len() {
            break;
        }
        if text[i] != u16::from(b';') {
            return None;
        }
        i += 1;
        i = skip_ws(text, i);
        if i == text.len() {
            return None;
        }
        let name_start = i;
        while i < text.len() {
            if !table(&TOKEN, text[i]) {
                if text[i] == u16::from(b'=') {
                    break;
                }
                return None;
            }
            i += 1;
        }
        if i == text.len() {
            return None;
        }
        let name = text[name_start..i].to_vec();
        let mut value: Vec<u16>;
        if name.last() == Some(&u16::from(b'*')) {
            // An extended value: charset'language'percent-encoded.
            i += 1;
            let charset_start = i;
            while i < text.len() {
                if !table(&CHARSET, text[i]) {
                    if text[i] != u16::from(b'\'') {
                        return None;
                    }
                    break;
                }
                i += 1;
            }
            if i == text.len() {
                return None;
            }
            let charset = JsString::from_units(text[charset_start..i].to_vec());
            i += 1;
            while i < text.len() {
                if text[i] == u16::from(b'\'') {
                    break;
                }
                i += 1;
            }
            if i == text.len() {
                return None;
            }
            i += 1;
            if i == text.len() {
                return None;
            }
            let mut value_start = i;
            value = Vec::new();
            let mut encode = 0u8;
            while i < text.len() {
                let code = text[i];
                if !table(&EXTENDED_VALUE, code) {
                    if code == u16::from(b'%') {
                        let hex = |at: usize| {
                            text.get(at)
                                .and_then(|&u| u8::try_from(u).ok())
                                .and_then(|b| (b as char).to_digit(16))
                        };
                        if i + 2 < text.len()
                            && let (Some(upper), Some(lower)) = (hex(i + 1), hex(i + 2))
                        {
                            let byte = (upper << 4) + lower;
                            value.extend_from_slice(&text[value_start..i]);
                            value.push(byte as u16);
                            i += 2;
                            value_start = i + 1;
                            if byte >= 128 {
                                encode = 2;
                            } else if encode == 0 {
                                encode = 1;
                            }
                            i += 1;
                            continue;
                        }
                        return None;
                    }
                    break;
                }
                i += 1;
            }
            value.extend_from_slice(&text[value_start..i]);
            value = get_decoder(&charset).text(&value, encode)?;
        } else {
            i += 1;
            if i == text.len() {
                return None;
            }
            if text[i] == u16::from(b'"') {
                let (found, at) = quoted(text, i + 1)?;
                value = found;
                i = at + 1;
            } else {
                let value_start = i;
                while i < text.len() {
                    if !table(&TOKEN, text[i]) {
                        if i == value_start {
                            return None;
                        }
                        break;
                    }
                    i += 1;
                }
                value = text[value_start..i].to_vec();
            }
            value = match decoder {
                Some(decoder) => decoder.text(&value, 2)?,
                None => value,
            };
        }
        let name: Vec<u16> = name.iter().map(|&u| ascii_lower(u)).collect();
        if !params.iter().any(|(n, _)| *n == name) {
            params.push((name, value));
        }
    }
    Some(())
}

/// `basename(path)`: after the last `/` or `\`; `.` and `..` are empty.
fn basename(path: &JsString) -> JsString {
    let all = path.units();
    let tail = match all
        .iter()
        .rposition(|&u| u == u16::from(b'/') || u == u16::from(b'\\'))
    {
        Some(at) => &all[at + 1..],
        None => all,
    };
    if tail == units(".").as_slice() || tail == units("..").as_slice() {
        JsString::new()
    } else {
        JsString::from_units(tail.to_vec())
    }
}

const fn byte_table(ranges: &[(u8, u8)], except: &[u8]) -> [u8; 256] {
    let mut table = [0u8; 256];
    let mut r = 0;
    while r < ranges.len() {
        let (from, to) = ranges[r];
        let mut b = from as usize;
        while b <= to as usize {
            table[b] = 1;
            b += 1;
        }
        r += 1;
    }
    let mut e = 0;
    while e < except.len() {
        table[except[e] as usize] = 0;
        e += 1;
    }
    table
}

/// busboy's character tables, for `tests/multer.rs` to compare with its source:
/// `TOKEN`, `QDTEXT`, `FIELD_VCHAR`, `CHARSET`, `EXTENDED_VALUE`.
pub fn tables() -> [(&'static str, &'static [u8; 256]); 5] {
    [
        ("TOKEN", &TOKEN),
        ("QDTEXT", &QDTEXT),
        ("FIELD_VCHAR", &FIELD_VCHAR),
        ("CHARSET", &CHARSET),
        ("EXTENDED_VALUE", &EXTENDED_VALUE),
    ]
}

/// RFC 7230 `tchar`
const TOKEN: [u8; 256] = byte_table(&[(b'!', b'~')], b"\"(),/:;<=>?@[\\]{}");
/// `qdtext` and `obs-text`: HTAB, SP, `!`, `#`-`[`, `]`-`~`, 0x80-0xFF.
const QDTEXT: [u8; 256] = byte_table(&[(b'\t', b'\t'), (b' ', b'~'), (0x80, 0xFF)], b"\"\\");
/// A header field's value characters: HTAB, SP-`~`, 0x80-0xFF.
const FIELD_VCHAR: [u8; 256] = byte_table(&[(b'\t', b'\t'), (b' ', b'~'), (0x80, 0xFF)], b"");
/// RFC 5987 `mime-charsetc`
const CHARSET: [u8; 256] = byte_table(&[(b'!', b'~')], b"\"'()*,./:;<=>?@[\\]|");
/// RFC 5987 `attr-char`
const EXTENDED_VALUE: [u8; 256] = byte_table(&[(b'!', b'~')], b"\"%'()*,/:;<=>?@[\\]{}");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_simple_form_parses() {
        let body = b"--x\r\nContent-Disposition: form-data; name=\"a\"\r\n\r\nhi\r\n--x\r\n\
            Content-Disposition: form-data; name=\"f\"; filename=\"d/e.txt\"\r\n\r\nDATA\r\n--x--\r\n";
        let parsed = parse(
            &JsString::from("multipart/form-data; boundary=x"),
            body,
            &Config::default(),
        )
        .unwrap();
        assert_eq!(parsed.finish, Finish::Closed);
        assert_eq!(parsed.files, vec![b"DATA".to_vec()]);
        assert!(
            matches!(&parsed.events[0], Event::Field { value: Some(v), .. } if *v == JsString::from("hi"))
        );
        assert!(
            matches!(&parsed.events[1], Event::File { filename: Some(f), .. } if *f == JsString::from("e.txt"))
        );
        assert_eq!(
            parse(
                &JsString::from("multipart/form-data"),
                b"",
                &Config::default()
            ),
            Err(Refused::NoBoundary)
        );
    }
}
