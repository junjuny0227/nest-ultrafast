//! The parts of `node:crypto` that translated code calls: `randomUUID()`.

use std::io::Read;

use super::Value;
use crate::exception::Thrown;

/// `randomUUID()`: a random version 4 UUID (RFC 9562), lower-case, from the operating
/// system's random source, as Node's (`36` characters, `xxxxxxxx-xxxx-4xxx-Nxxx-...`
/// with `N` one of `8`, `9`, `a`, `b`).
pub fn random_uuid() -> Result<Value, Thrown> {
    let mut bytes = [0u8; 16];
    random_bytes(&mut bytes)?;
    Ok(Value::str(&format_uuid(bytes)))
}

/// The UUID text of 16 random bytes, with the version and variant bits set.
fn format_uuid(mut bytes: [u8; 16]) -> String {
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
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

/// Fills `bytes` from `/dev/urandom` (Linux and macOS), the source Node's OpenSSL
/// seeds from. A machine without it gets a 500 rather than predictable identifiers.
pub fn fill_random(bytes: &mut [u8]) -> Result<(), Thrown> {
    random_bytes(bytes)
}

fn random_bytes(bytes: &mut [u8]) -> Result<(), Thrown> {
    std::fs::File::open("/dev/urandom")
        .and_then(|mut file| file.read_exact(bytes))
        .map_err(|error| Thrown::unsupported(format!("randomUUID(): no random source ({error})")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sets_version_and_variant() {
        assert_eq!(
            format_uuid([0xff; 16]),
            "ffffffff-ffff-4fff-bfff-ffffffffffff"
        );
        assert_eq!(format_uuid([0; 16]), "00000000-0000-4000-8000-000000000000");
    }

    #[test]
    fn random_uuids_are_v4_and_differ() {
        let text = |v: Value| match v {
            Value::String(s) => s.to_string(),
            other => panic!("{other:?}"),
        };
        let a = text(random_uuid().unwrap());
        let b = text(random_uuid().unwrap());
        assert_ne!(a, b);
        for uuid in [a, b] {
            assert_eq!(uuid.len(), 36);
            let parts: Vec<&str> = uuid.split('-').collect();
            assert_eq!(
                parts.iter().map(|p| p.len()).collect::<Vec<_>>(),
                [8, 4, 4, 4, 12]
            );
            assert!(parts[2].starts_with('4'), "{uuid}");
            assert!(matches!(&parts[3][..1], "8" | "9" | "a" | "b"), "{uuid}");
            assert!(
                uuid.chars()
                    .all(|c| c == '-' || c.is_ascii_digit() || ('a'..='f').contains(&c))
            );
        }
    }
}
