//! What a client accepts (`accepts` 1.3, `negotiator` 0.6), and bodies in it. Compressed
//! bytes are not those of Node's zlib; what comes out of them is.

/// A content coding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoding {
    Brotli,
    Gzip,
    Deflate,
}

impl Encoding {
    pub fn name(self) -> &'static str {
        match self {
            Encoding::Brotli => "br",
            Encoding::Gzip => "gzip",
            Encoding::Deflate => "deflate",
        }
    }

    pub fn encode(self, body: &[u8]) -> Vec<u8> {
        match self {
            Encoding::Brotli => stored(body),
            _ => self.wrap(&miniz_oxide::deflate::compress_to_vec(body, 6), body),
        }
    }

    /// `body`, which `deflated` is as a raw deflate stream.
    pub fn wrap(self, deflated: &[u8], body: &[u8]) -> Vec<u8> {
        let mut out;
        match self {
            Encoding::Brotli => return stored(body),
            Encoding::Gzip => {
                // No name, no time, and the system Node writes on Unix.
                out = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 3];
                out.extend_from_slice(deflated);
                out.extend_from_slice(&crc32(body).to_le_bytes());
                out.extend_from_slice(&(body.len() as u32).to_le_bytes());
            }
            Encoding::Deflate => {
                out = vec![0x78, 0x9c];
                out.extend_from_slice(deflated);
                out.extend_from_slice(&adler32(body).to_be_bytes());
            }
        }
        out
    }
}

/// A brotli stream that stores `body` as it is: only a client that wants brotli more than
/// gzip gets it, which no browser does.
fn stored(body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(body.len() + body.len() / 65_536 * 3 + 8);
    for (index, block) in body.chunks(65_536).enumerate() {
        // Not the last, four nibbles of length, uncompressed. In front of the first: a
        // window of 16 bits.
        let header = ((block.len() as u32 - 1) << 3) | 1 << 19;
        let header = if index == 0 { header << 1 } else { header };
        out.extend_from_slice(&header.to_le_bytes()[..3]);
        out.extend_from_slice(block);
    }
    // The last block, which is empty; the window again if there was none before.
    out.push(if body.is_empty() { 0b110 } else { 0b11 });
    out
}

fn crc32(bytes: &[u8]) -> u32 {
    const TABLE: [u32; 256] = {
        let mut table = [0; 256];
        let mut index = 0;
        while index < 256 {
            let mut value = index as u32;
            let mut bit = 0;
            while bit < 8 {
                value = (value >> 1) ^ (0xedb8_8320 & (value & 1).wrapping_neg());
                bit += 1;
            }
            table[index] = value;
            index += 1;
        }
        table
    };
    !bytes.iter().fold(!0, |crc, &byte| {
        (crc >> 8) ^ TABLE[((crc ^ u32::from(byte)) & 0xff) as usize]
    })
}

fn adler32(bytes: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    // So many sums fit in 32 bits.
    for chunk in bytes.chunks(5552) {
        for &byte in chunk {
            a += u32::from(byte);
            b += a;
        }
        a %= 65_521;
        b %= 65_521;
    }
    b << 16 | a
}

/// One of `Accept-Encoding`.
struct Accepted {
    encoding: String,
    quality: f64,
    order: usize,
}

/// `accepts(request).encodings(provided)`: the best of `provided`, if any will do.
pub fn preferred(header: &str, provided: &[Encoding]) -> Option<Encoding> {
    let mut accepted = Vec::new();
    let mut identity = false;
    let mut lowest = 1.0f64;
    let parts = header.split(',').collect::<Vec<_>>();
    for (order, part) in parts.iter().enumerate() {
        let Some((encoding, quality)) = parse(part) else {
            continue;
        };
        identity |= encoding == "*" || encoding.eq_ignore_ascii_case("identity");
        if quality != 0.0 && !quality.is_nan() {
            lowest = lowest.min(quality);
        }
        accepted.push(Accepted {
            encoding,
            quality,
            order,
        });
    }
    if !identity {
        accepted.push(Accepted {
            encoding: "identity".to_owned(),
            quality: lowest,
            order: parts.len(),
        });
    }
    // `getEncodingPriority()`: how exact, which quality, which place in the header. The
    // first difference decides that is neither 0 nor `NaN`.
    let differs = |pairs: [f64; 3]| {
        let first = pairs.into_iter().find(|n| *n != 0.0 && !n.is_nan());
        first.unwrap_or(pairs[2])
    };
    let mut best: Option<(Encoding, [f64; 3])> = None;
    for &encoding in provided {
        let mut priority = [0.0, 0.0, -1.0];
        for spec in &accepted {
            let exact = spec.encoding.eq_ignore_ascii_case(encoding.name());
            if !exact && spec.encoding != "*" {
                continue;
            }
            let found = [f64::from(exact), spec.quality, spec.order as f64];
            if differs([0, 1, 2].map(|i| priority[i] - found[i])) < 0.0 {
                priority = found;
            }
        }
        let [exact, quality, order] = priority;
        // `compareSpecs()`: quality, exactness, the header's order, ours.
        let better =
            best.is_none_or(|(_, [e, q, o])| differs([q - quality, e - exact, order - o]) < 0.0);
        if quality > 0.0 && better {
            best = Some((encoding, priority));
        }
    }
    best.map(|(encoding, _)| encoding)
}

/// `/^\s*([^\s;]+)\s*(?:;(.*))?$/`, and `q` of the parameters.
fn parse(part: &str) -> Option<(String, f64)> {
    let (name, parameters) = match part.split_once(';') {
        Some((name, parameters)) => (name, Some(parameters)),
        None => (part, None),
    };
    let name = name.trim();
    if name.is_empty() || name.contains(char::is_whitespace) {
        return None;
    }
    let mut quality = 1.0;
    for parameter in parameters.unwrap_or_default().split(';') {
        let mut parts = parameter.trim().split('=');
        if parts.next() == Some("q") {
            quality = parse_float(parts.next().unwrap_or_default());
            break;
        }
    }
    Some((name.to_owned(), quality))
}

/// `parseFloat(text)`, but for `Infinity`.
fn parse_float(text: &str) -> f64 {
    let text = text.trim_start();
    let number = |byte: char| byte.is_ascii_digit() || matches!(byte, '.' | '+' | '-' | 'e' | 'E');
    let end = text.find(|c| !number(c)).unwrap_or(text.len());
    let longest = (1..=end).rev().find_map(|end| {
        let text = &text[..end];
        // Rust takes what JavaScript does, and nothing else of these characters.
        text.parse::<f64>().ok()
    });
    longest.unwrap_or(f64::NAN)
}
