//! What the host gives the JavaScript side, the same for every engine: random bytes and
//! the headers of the current response (helmet writes them through `res.setHeader`).
//! One engine runs per thread, so the state is per thread too.

use std::cell::RefCell;

thread_local! {
    static HEADERS: RefCell<Vec<(String, String)>> = const { RefCell::new(Vec::new()) };
}

/// `SPIKE_HOST_CRYPTO=1`: the engines get `__host_hmac`, and the crypto shim computes HMACs
/// in Rust instead of in JavaScript (sha.js). How a product would supply Node's `crypto`.
pub fn host_crypto() -> bool {
    std::env::var_os("SPIKE_HOST_CRYPTO").is_some_and(|v| v == "1")
}

/// `SPIKE_BOUNDARY=json`: values cross as JSON text (the engine's own JSON.parse and
/// JSON.stringify) instead of being built and read value by value.
pub fn json_boundary() -> bool {
    std::env::var_os("SPIKE_BOUNDARY").is_some_and(|v| v == "json")
}

/// HMAC of hex-encoded key and data, hex-encoded; empty for an unknown algorithm.
pub fn hmac(algorithm: String, key_hex: String, data_hex: String) -> String {
    use hmac::{Hmac, Mac};
    let (Ok(key), Ok(data)) = (hex::decode(key_hex), hex::decode(data_hex)) else {
        return String::new();
    };
    fn run<M: Mac + hmac::digest::KeyInit>(key: &[u8], data: &[u8]) -> String {
        let mut mac = <M as Mac>::new_from_slice(key).expect("any key length");
        mac.update(data);
        hex::encode(mac.finalize().into_bytes())
    }
    match algorithm.as_str() {
        "sha256" => run::<Hmac<sha2::Sha256>>(&key, &data),
        "sha384" => run::<Hmac<sha2::Sha384>>(&key, &data),
        "sha512" => run::<Hmac<sha2::Sha512>>(&key, &data),
        _ => String::new(),
    }
}

pub fn random(n: usize) -> Vec<u8> {
    let mut bytes = vec![0u8; n];
    getrandom::fill(&mut bytes).expect("random bytes");
    bytes
}

/// `res.setHeader()`: replaces a header of the same name (any case) in place.
pub fn set_header(name: String, value: String) {
    HEADERS.with_borrow_mut(|headers| {
        match headers
            .iter_mut()
            .find(|(k, _)| k.eq_ignore_ascii_case(&name))
        {
            Some(slot) => *slot = (name, value),
            None => headers.push((name, value)),
        }
    });
}

pub fn get_header(name: &str) -> Option<String> {
    HEADERS.with_borrow(|headers| {
        headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.clone())
    })
}

pub fn remove_header(name: &str) {
    HEADERS.with_borrow_mut(|headers| headers.retain(|(k, _)| !k.eq_ignore_ascii_case(name)));
}

pub fn take_headers() -> Vec<(String, String)> {
    HEADERS.with_borrow_mut(std::mem::take)
}
