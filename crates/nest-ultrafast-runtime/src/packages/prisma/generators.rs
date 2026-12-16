//! `client-engine-runtime/src/interpreter/generators.ts` (Prisma 7.10.1): the values the
//! client makes for `@default(now())`, `@updatedAt`, `@default(uuid())` and
//! `@default(cuid())` (a plan's `generatorCall`s), with the formats of the npm packages
//! the client bundles: `uuid` 14 (v4 = `crypto.randomUUID()`, v7 with its monotonic
//! state), `@bugsnag/cuid` 3.2.1 (cuid v1) and the `product` helper of `createMany`.
//! `cuid(2)`, `ulid()` and `nanoid()` are refused.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};

use serde_json::Value as J;

use super::plan::Failure;

/// `GeneratorRegistry.snapshot()`: one per plan run, so `now` is the same instant for
/// every value of the run.
#[derive(Default)]
pub struct Generators {
    now: OnceLock<String>,
}

impl Generators {
    /// `generator.generate(...args)` of the generator `name`.
    pub fn generate(&self, name: &str, args: &[J]) -> Result<J, Failure> {
        match (name, args) {
            // `NowGenerator`: `new Date().toISOString()`, taken once per snapshot.
            ("now", _) => Ok(J::String(
                self.now
                    .get_or_init(|| crate::js::date::iso_string(crate::js::date::now()))
                    .clone(),
            )),
            ("uuid", [n]) if n.as_f64() == Some(4.0) => Ok(J::String(uuid_v4()?)),
            ("uuid", [n]) if n.as_f64() == Some(7.0) => Ok(J::String(uuid_v7()?)),
            ("uuid", _) => Err(Failure::Other("Invalid UUID generator arguments".into())),
            ("cuid", [n]) if n.as_f64() == Some(1.0) => Ok(J::String(cuid())),
            ("cuid", [n]) if n.as_f64() == Some(2.0) => Err(Failure::Unsupported(
                "the Prisma value generator `cuid(2)`".into(),
            )),
            ("cuid", _) => Err(Failure::Other("Invalid CUID generator arguments".into())),
            ("product", [lhs, rhs]) => Ok(product(lhs, rhs)),
            ("product", _) => Err(Failure::Other("Invalid Product generator arguments".into())),
            ("ulid" | "nanoid", _) => Err(Failure::Unsupported(format!(
                "the Prisma value generator `{name}()`"
            ))),
            _ => Err(Failure::Other(format!(
                "Encountered an unknown generator '{name}'"
            ))),
        }
    }
}

/// `ProductGenerator`: the pairs of two values or lists.
fn product(lhs: &J, rhs: &J) -> J {
    let pair = |l: &J, r: &J| J::Array(vec![l.clone(), r.clone()]);
    J::Array(match (lhs, rhs) {
        (J::Array(ls), J::Array(rs)) => ls
            .iter()
            .flat_map(|l| rs.iter().map(move |r| pair(l, r)))
            .collect(),
        (J::Array(ls), r) => ls.iter().map(|l| pair(l, r)).collect(),
        (l, J::Array(rs)) => rs.iter().map(|r| pair(l, r)).collect(),
        (l, r) => vec![pair(l, r)],
    })
}

fn random_bytes<const N: usize>() -> Result<[u8; N], Failure> {
    let mut bytes = [0u8; N];
    crate::js::crypto::fill_random(&mut bytes)
        .map_err(|_| Failure::Unsupported("Prisma value generators: no random source".into()))?;
    Ok(bytes)
}

fn uuid_text(bytes: &[u8; 16]) -> String {
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

/// `v4()` = `crypto.randomUUID()`.
fn uuid_v4() -> Result<String, Failure> {
    let mut bytes = random_bytes::<16>()?;
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    Ok(uuid_text(&bytes))
}

/// `v7()` with the module's `_state` (`updateV7State`): a 32-bit sequence seeded from
/// random bytes when the millisecond changes, incremented within one millisecond.
fn uuid_v7() -> Result<String, Failure> {
    static STATE: Mutex<Option<(f64, i32)>> = Mutex::new(None);
    let rnds = random_bytes::<16>()?;
    let now = crate::js::date::now();
    let (msecs, seq) = {
        let mut state = STATE.lock().unwrap_or_else(PoisonError::into_inner);
        let (mut msecs, mut seq) = state.unwrap_or((f64::NEG_INFINITY, 0));
        if now > msecs {
            seq = ((rnds[6] as i32) << 23)
                | ((rnds[7] as i32) << 16)
                | ((rnds[8] as i32) << 8)
                | rnds[9] as i32;
            msecs = now;
        } else {
            seq = seq.wrapping_add(1);
            if seq == 0 {
                msecs += 1.0;
            }
        }
        *state = Some((msecs, seq));
        (msecs, seq)
    };
    let seq = seq as u32;
    let byte = |x: f64| (x.trunc() as i64 & 0xff) as u8;
    let bytes = [
        byte(msecs / 1_099_511_627_776.0),
        byte(msecs / 4_294_967_296.0),
        byte(msecs / 16_777_216.0),
        byte(msecs / 65_536.0),
        byte(msecs / 256.0),
        byte(msecs),
        0x70 | ((seq >> 28) & 0x0f) as u8,
        ((seq >> 20) & 0xff) as u8,
        0x80 | ((seq >> 14) & 0x3f) as u8,
        ((seq >> 6) & 0xff) as u8,
        (((seq << 2) & 0xff) as u8) | (rnds[10] & 0x03),
        rnds[11],
        rnds[12],
        rnds[13],
        rnds[14],
        rnds[15],
    ];
    Ok(uuid_text(&bytes))
}

/// `n.toString(36)` of a non-negative integer.
fn base36(mut n: u64) -> String {
    const DIGITS: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let mut out = Vec::new();
    loop {
        out.push(DIGITS[(n % 36) as usize]);
        n /= 36;
        if n == 0 {
            break;
        }
    }
    out.reverse();
    String::from_utf8(out).unwrap_or_default()
}

/// `pad(num, size)`: the last `size` characters of `'000000000' + num`.
fn pad(text: &str, size: usize) -> String {
    let padded = format!("000000000{text}");
    padded[padded.len() - size..].to_owned()
}

/// `os.hostname()` (`gethostname(2)`).
fn hostname() -> String {
    let mut buffer = [0u8; 256];
    // SAFETY: the buffer is writable for its whole length, and `gethostname` writes at
    // most that many bytes.
    let status = unsafe { libc::gethostname(buffer.as_mut_ptr().cast(), buffer.len()) };
    if status != 0 {
        return "hostname".into();
    }
    let end = buffer.iter().position(|&b| b == 0).unwrap_or(buffer.len());
    String::from_utf8_lossy(&buffer[..end]).into_owned()
}

/// `fingerprint()`: the process id and a sum of the host name's UTF-16 code units, two
/// base-36 digits each.
fn fingerprint() -> &'static str {
    static PRINT: OnceLock<String> = OnceLock::new();
    PRINT.get_or_init(|| {
        let name = hostname();
        let units: Vec<u16> = name.encode_utf16().collect();
        let sum = units
            .iter()
            .fold(units.len() as u64 + 36, |sum, &unit| sum + unit as u64);
        format!(
            "{}{}",
            pad(&base36(std::process::id() as u64), 2),
            pad(&base36(sum), 2)
        )
    })
}

/// `cuid()` of `@bugsnag/cuid`: `c`, the time in milliseconds, a per-process counter,
/// the fingerprint and two `Math.random()` blocks, in base 36.
fn cuid() -> String {
    const BLOCK: u32 = 36 * 36 * 36 * 36;
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    // `safeCounter()`: `c = c < discreteValues ? c : 0; c++; return c - 1`. A plain
    // compare-exchange loop: `fetch_update` is deprecated on current stable and its
    // replacement `try_update` is newer than the MSRV.
    let mut current = COUNTER.load(Ordering::Relaxed);
    let count = loop {
        let (value, next) = if current < BLOCK {
            (current, current + 1)
        } else {
            (0, 1)
        };
        match COUNTER.compare_exchange_weak(current, next, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(_) => break value,
            Err(actual) => current = actual,
        }
    };
    let block = || {
        let value = (crate::js::builtins::random() * BLOCK as f64) as u64;
        pad(&base36(value), 4)
    };
    let time = crate::js::date::now().max(0.0) as u64;
    format!(
        "c{}{}{}{}{}",
        base36(time),
        pad(&base36(count as u64), 4),
        fingerprint(),
        block(),
        block()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn makes_values_in_the_formats_of_the_bundled_packages() {
        let gens = Generators::default();
        let now = gens.generate("now", &[]).unwrap();
        assert_eq!(now, gens.generate("now", &[]).unwrap());
        assert_eq!(now.as_str().unwrap().len(), 24);
        let v4 = gens.generate("uuid", &[J::from(4)]).unwrap();
        let v4 = v4.as_str().unwrap();
        assert_eq!((v4.len(), &v4[14..15]), (36, "4"));
        assert!("89ab".contains(&v4[19..20]));
        let v7 = gens.generate("uuid", &[J::from(7)]).unwrap();
        assert_eq!(&v7.as_str().unwrap()[14..15], "7");
        let first = cuid();
        let second = cuid();
        assert_eq!((first.len(), &first[..1]), (25, "c"));
        assert!(
            first
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        );
        let count = |id: &str| u64::from_str_radix(&id[9..13], 36).unwrap();
        assert_eq!(count(&second), count(&first) + 1);
        assert_eq!(
            product(&serde_json::json!([1, 2]), &serde_json::json!("a")),
            serde_json::json!([[1, "a"], [2, "a"]])
        );
        assert_eq!(base36(35), "z");
        assert_eq!(pad("7", 4), "0007");
        assert_eq!(pad("12345", 2), "45");
    }
}
