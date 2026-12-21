//! `normalizeIp(ip, ipv6SubnetPrefix)` of `@nestjs/throttler` (ip.js, 6.7.0 and later):
//! the default tracker of `ThrottlerGuard`.
//!
//! An IPv4 address stays as it is, `::1` stays, an IPv6 address that embeds an IPv4 one
//! becomes that IPv4 address (IPv4-mapped `::ffff:a.b.c.d`, and from 6.8.0 also NAT64
//! `64:ff9b::a.b.c.d`), and any other IPv6 address is masked to its first `prefix` bits
//! and written as `<address>/<prefix>` (`2001:db8:1:2::/64`). A zone (`%eth0`) is
//! dropped first. Anything that is not an address, by Node's `net.isIP()`, stays as it
//! is.

/// What `normalizeIp` gives for the string `ip`, with `prefix` as the guard's
/// `ipv6SubnetPrefix` (a number; anything else is the default 64) and `nat64` for 6.8.0
/// and later. `ip` is a string here: `normalizeIp` returns any other value as it is.
pub fn normalize(ip: &str, prefix: Option<f64>, nat64: bool) -> String {
    if ip.is_empty() {
        return ip.to_owned();
    }
    let bare = match ip.find('%') {
        Some(zone) => &ip[..zone],
        None => ip,
    };
    if is_ipv4(bare) {
        return bare.to_owned();
    }
    if !is_ipv6(bare) {
        return ip.to_owned();
    }
    let Some(hextets) = to_hextets(&bare.to_ascii_lowercase()) else {
        return ip.to_owned();
    };
    if hextets[7] == 1 && hextets[..7].iter().all(|&h| h == 0) {
        return "::1".to_owned();
    }
    if embeds_ipv4(&hextets, nat64) {
        return format!(
            "{}.{}.{}.{}",
            hextets[6] >> 8,
            hextets[6] & 0xff,
            hextets[7] >> 8,
            hextets[7] & 0xff
        );
    }
    // `Number.isFinite(p) ? Math.min(Math.max(Math.trunc(p), 0), 128) : 64`
    let prefix = match prefix {
        Some(p) if p.is_finite() => p.trunc().clamp(0.0, 128.0) as u32,
        _ => 64,
    };
    format!("{}/{prefix}", format_ipv6(&mask(&hextets, prefix)))
}

/// Node's `isIPv4()`: four decimal parts of 0 to 255 without leading zeros.
fn is_ipv4(text: &str) -> bool {
    let parts: Vec<&str> = text.split('.').collect();
    parts.len() == 4 && parts.iter().all(|part| is_v4_segment(part))
}

/// `(?:25[0-5]|2[0-4][0-9]|1[0-9][0-9]|[1-9][0-9]|[0-9])`
fn is_v4_segment(part: &str) -> bool {
    let bytes = part.as_bytes();
    if bytes.is_empty() || bytes.len() > 3 || !bytes.iter().all(u8::is_ascii_digit) {
        return false;
    }
    if bytes.len() > 1 && bytes[0] == b'0' {
        return false;
    }
    part.parse::<u16>().is_ok_and(|n| n <= 255)
}

/// `[0-9a-fA-F]{1,4}`
fn is_v6_segment(part: &str) -> bool {
    (1..=4).contains(&part.len()) && part.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Node's `isIPv6()` (its regular expression, without a zone: the caller dropped it).
/// Eight groups, or six and an IPv4 address; or `::` standing for at least one group,
/// with `k` groups before it and `n` after (`k + n <= 7`, an IPv4 address after it
/// counting as two groups).
fn is_ipv6(text: &str) -> bool {
    match text.find("::") {
        None => {
            let parts: Vec<&str> = text.split(':').collect();
            match parts.split_last() {
                Some((last, groups)) if last.contains('.') => {
                    groups.len() == 6 && groups.iter().all(|g| is_v6_segment(g)) && is_ipv4(last)
                }
                _ => parts.len() == 8 && parts.iter().all(|g| is_v6_segment(g)),
            }
        }
        Some(at) => {
            let (left, right) = (&text[..at], &text[at + 2..]);
            let before: Vec<&str> = if left.is_empty() {
                Vec::new()
            } else {
                left.split(':').collect()
            };
            if before.len() > 7 || !before.iter().all(|g| is_v6_segment(g)) {
                return false;
            }
            if right.is_empty() {
                return true;
            }
            let after: Vec<&str> = right.split(':').collect();
            match after.split_last() {
                Some((last, groups)) if last.contains('.') => {
                    before.len() + groups.len() + 2 <= 7
                        && groups.iter().all(|g| is_v6_segment(g))
                        && is_ipv4(last)
                }
                _ => before.len() + after.len() <= 7 && after.iter().all(|g| is_v6_segment(g)),
            }
        }
    }
}

/// `toHextets(address)` of a valid, lower-cased IPv6 address.
fn to_hextets(address: &str) -> Option<[u32; 8]> {
    let mut head = address.to_owned();
    let last_colon = head.rfind(':')?;
    let tail = head[last_colon + 1..].to_owned();
    if tail.contains('.') {
        let octets: Vec<u32> = tail
            .split('.')
            .map(|o| o.parse::<u32>().ok().filter(|&n| n <= 255))
            .collect::<Option<_>>()?;
        if octets.len() != 4 {
            return None;
        }
        let high = (octets[0] << 8) | octets[1];
        let low = (octets[2] << 8) | octets[3];
        head = format!("{}{high:x}:{low:x}", &head[..=last_colon]);
    }
    let sides: Vec<&str> = head.split("::").collect();
    if sides.len() > 2 {
        return None;
    }
    let left: Vec<&str> = if sides[0].is_empty() {
        Vec::new()
    } else {
        sides[0].split(':').collect()
    };
    let right: Vec<&str> = if sides.len() == 2 && !sides[1].is_empty() {
        sides[1].split(':').collect()
    } else {
        Vec::new()
    };
    let fill = if sides.len() == 2 {
        8usize.checked_sub(left.len() + right.len())?
    } else {
        0
    };
    if left.len() + fill + right.len() != 8 {
        return None;
    }
    let mut hextets = [0u32; 8];
    let groups = left
        .iter()
        .copied()
        .chain(std::iter::repeat_n("0", fill))
        .chain(right.iter().copied());
    for (slot, group) in hextets.iter_mut().zip(groups) {
        *slot = u32::from_str_radix(group, 16)
            .ok()
            .filter(|&h| h <= 0xffff)?;
    }
    Some(hextets)
}

/// `embedsIpv4(hextets)` (6.8.0: IPv4-mapped or NAT64), or before 6.8.0 IPv4-mapped only.
fn embeds_ipv4(h: &[u32; 8], nat64: bool) -> bool {
    if !nat64 {
        return h[..5].iter().all(|&x| x == 0) && h[5] == 0xffff;
    }
    if h[2] != 0 || h[3] != 0 || h[4] != 0 {
        return false;
    }
    if h[0] == 0x64 && h[1] == 0xff9b {
        return h[5] == 0;
    }
    h[0] == 0 && h[1] == 0 && h[5] == 0xffff
}

/// `maskHextets(hextets, prefix)`
fn mask(hextets: &[u32; 8], prefix: u32) -> [u32; 8] {
    let mut out = [0u32; 8];
    for (index, (slot, &hextet)) in out.iter_mut().zip(hextets).enumerate() {
        let bits_before = index as u32 * 16;
        *slot = if prefix >= bits_before + 16 {
            hextet
        } else if prefix <= bits_before {
            0
        } else {
            let keep = prefix - bits_before;
            hextet & ((0xffff << (16 - keep)) & 0xffff)
        };
    }
    out
}

/// `formatIpv6(hextets)`: the first longest run of two or more zero groups is `::`.
fn format_ipv6(hextets: &[u32; 8]) -> String {
    let (mut best_start, mut best_length) = (0usize, 0usize);
    let (mut run_start, mut run_length) = (None, 0usize);
    for (index, &hextet) in hextets.iter().enumerate() {
        if hextet != 0 {
            run_start = None;
            run_length = 0;
            continue;
        }
        let start = *run_start.get_or_insert(index);
        run_length += 1;
        if run_length > best_length {
            best_start = start;
            best_length = run_length;
        }
    }
    let groups: Vec<String> = hextets.iter().map(|h| format!("{h:x}")).collect();
    if best_length < 2 {
        return groups.join(":");
    }
    format!(
        "{}::{}",
        groups[..best_start].join(":"),
        groups[best_start + best_length..].join(":")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `[ip, 6.7.x with prefix 64, 6.8.0 with prefix 64, 6.8.0 with prefix 48]`, as the
    /// published ip.js of @nestjs/throttler 6.7.1 and 6.8.0 give them on Node 26.15.0
    /// (generated with a script over both packages' `normalizeIp`; see the M17 b2 notes).
    const CASES: &[[&str; 4]] = include!("ip_cases.in");

    #[test]
    fn normalize_ip_follows_the_package() {
        for [ip, v67, v68, v68_48] in CASES {
            assert_eq!(normalize(ip, None, false), *v67, "6.7 {ip:?}");
            assert_eq!(normalize(ip, Some(64.0), true), *v68, "6.8 {ip:?}");
            assert_eq!(normalize(ip, Some(48.0), true), *v68_48, "6.8 /48 {ip:?}");
        }
    }

    #[test]
    fn the_prefix_is_clamped_and_truncated() {
        let ip = "2001:db8:aaaa:bbbb:cccc:dddd:eeee:ffff";
        assert_eq!(normalize(ip, Some(-5.0), true), "::/0");
        assert_eq!(normalize(ip, Some(200.0), true), format!("{ip}/128"));
        assert_eq!(normalize(ip, Some(56.9), true), "2001:db8:aaaa:bb00::/56");
        assert_eq!(
            normalize(ip, Some(f64::NAN), true),
            "2001:db8:aaaa:bbbb::/64"
        );
    }
}
