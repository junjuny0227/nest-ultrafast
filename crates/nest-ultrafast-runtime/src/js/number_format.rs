//! Number formatting and parsing of `Number.prototype` and `parseFloat`, as V8 does it:
//! `toFixed` and `toPrecision` round the double's exact decimal value half up (Rust's
//! `format!` rounds half to even), `toString(radix)` is V8's `DoubleToRadixCString`.

use super::JsString;
use super::number::trim_start;

/// A non-negative integer of any size, little-endian base 2^32: enough arithmetic for
/// the exact decimal value of a double.
struct Big(Vec<u32>);

impl Big {
    fn from_u64(n: u64) -> Big {
        Big(vec![n as u32, (n >> 32) as u32])
    }

    fn mul_small(&mut self, factor: u32) {
        let mut carry = 0u64;
        for limb in &mut self.0 {
            let product = u64::from(*limb) * u64::from(factor) + carry;
            *limb = product as u32;
            carry = product >> 32;
        }
        if carry > 0 {
            self.0.push(carry as u32);
        }
    }

    fn shl(&mut self, bits: u32) {
        let (limbs, bits) = ((bits / 32) as usize, bits % 32);
        if bits > 0 {
            let mut carry = 0u32;
            for limb in &mut self.0 {
                let next = *limb >> (32 - bits);
                *limb = (*limb << bits) | carry;
                carry = next;
            }
            if carry > 0 {
                self.0.push(carry);
            }
        }
        self.0.splice(0..0, std::iter::repeat_n(0, limbs));
    }

    /// The decimal digits, most significant first, without leading zeros.
    fn digits(mut self) -> Vec<u8> {
        let mut chunks = Vec::new();
        while self.0.iter().any(|&limb| limb != 0) {
            let mut remainder = 0u64;
            for limb in self.0.iter_mut().rev() {
                let current = (remainder << 32) | u64::from(*limb);
                *limb = (current / 1_000_000_000) as u32;
                remainder = current % 1_000_000_000;
            }
            chunks.push(remainder as u32);
            while self.0.last() == Some(&0) {
                self.0.pop();
            }
        }
        let mut out = Vec::new();
        for (i, chunk) in chunks.iter().rev().enumerate() {
            let text = if i == 0 {
                chunk.to_string()
            } else {
                format!("{chunk:09}")
            };
            out.extend(text.bytes().map(|b| b - b'0'));
        }
        out
    }
}

/// The exact decimal value of a finite `x > 0`: digits `d` (no trailing zeros) and
/// `point` with `x = 0.d × 10^point`.
fn exact_decimal(x: f64) -> (Vec<u8>, i32) {
    let bits = x.to_bits();
    let biased = ((bits >> 52) & 0x7FF) as i32;
    let fraction = bits & ((1 << 52) - 1);
    let (mantissa, exponent) = if biased == 0 {
        (fraction, -1074)
    } else {
        (fraction | (1 << 52), biased - 1075)
    };
    let mut big = Big::from_u64(mantissa);
    let scale = if exponent >= 0 {
        big.shl(exponent as u32);
        0
    } else {
        // mantissa × 2^-k = mantissa × 5^k / 10^k
        for _ in 0..-exponent {
            big.mul_small(5);
        }
        -exponent
    };
    let mut digits = big.digits();
    let point = digits.len() as i32 - scale;
    while digits.len() > 1 && digits.last() == Some(&0) {
        digits.pop();
    }
    (digits, point)
}

/// `digits` (with `point`) rounded half up to `keep` significant digits: the digits
/// (`keep` of them at most, none for zero) and the new point.
fn round_half_up(mut digits: Vec<u8>, mut point: i32, keep: i32) -> (Vec<u8>, i32) {
    if keep < 0 {
        return (Vec::new(), point);
    }
    let keep = keep as usize;
    if keep >= digits.len() {
        return (digits, point);
    }
    let up = digits[keep] >= 5;
    digits.truncate(keep);
    if up {
        let mut i = keep;
        loop {
            if i == 0 {
                // 99.9 -> 100: one more integer digit, the last zero dropped (0.9 -> 1).
                digits.insert(0, 1);
                if digits.len() > keep.max(1) {
                    digits.pop();
                }
                point += 1;
                break;
            }
            i -= 1;
            if digits[i] == 9 {
                digits[i] = 0;
            } else {
                digits[i] += 1;
                break;
            }
        }
    }
    (digits, point)
}

fn text(digits: &[u8]) -> String {
    digits.iter().map(|d| char::from(b'0' + d)).collect()
}

/// `x.toFixed(f)` for a finite `x` and `0 <= f <= 100` (the caller checks both).
pub fn to_fixed(x: f64, f: u32) -> String {
    let mut out = String::new();
    if x < 0.0 {
        out.push('-');
    }
    let x = x.abs();
    if x >= 1e21 {
        out.push_str(&super::number::to_string(x));
        return out;
    }
    // n: the integer closest to x × 10^f, the larger of two.
    let f = f as i32;
    let n = if x == 0.0 {
        "0".to_owned()
    } else {
        let (digits, point) = exact_decimal(x);
        let (digits, point) = round_half_up(digits, point, point + f);
        let width = point + f;
        if digits.is_empty() || width <= 0 {
            "0".to_owned()
        } else {
            let mut n = text(&digits);
            n.extend(std::iter::repeat_n('0', width as usize - digits.len()));
            n
        }
    };
    if f == 0 {
        out.push_str(&n);
        return out;
    }
    let f = f as usize;
    let m = if n.len() <= f {
        format!("{}{n}", "0".repeat(f + 1 - n.len()))
    } else {
        n
    };
    let (a, b) = m.split_at(m.len() - f);
    out.push_str(a);
    out.push('.');
    out.push_str(b);
    out
}

/// `x.toPrecision(p)` for a finite `x` and `1 <= p <= 100` (the caller checks both).
pub fn to_precision(x: f64, p: u32) -> String {
    let mut out = String::new();
    if x < 0.0 {
        out.push('-');
    }
    let x = x.abs();
    let p = p as i32;
    let (m, e) = if x == 0.0 {
        ("0".repeat(p as usize), 0)
    } else {
        let (digits, point) = exact_decimal(x);
        let (digits, point) = round_half_up(digits, point, p);
        let mut m = text(&digits);
        m.extend(std::iter::repeat_n('0', p as usize - digits.len()));
        (m, point - 1)
    };
    if e < -6 || e >= p {
        let (a, b) = m.split_at(1);
        out.push_str(a);
        if p != 1 {
            out.push('.');
            out.push_str(b);
        }
        out.push('e');
        out.push(if e >= 0 { '+' } else { '-' });
        out.push_str(&e.abs().to_string());
    } else if e == p - 1 {
        out.push_str(&m);
    } else if e >= 0 {
        let (a, b) = m.split_at(e as usize + 1);
        out.push_str(a);
        out.push('.');
        out.push_str(b);
    } else {
        out.push_str("0.");
        out.push_str(&"0".repeat((-(e + 1)) as usize));
        out.push_str(&m);
    }
    out
}

fn next_up(x: f64) -> f64 {
    f64::from_bits(x.to_bits() + 1)
}

/// V8's `Double::Exponent()`: `x = significand × 2^exponent` with a 53-bit significand.
fn exponent(x: f64) -> i32 {
    let biased = ((x.to_bits() >> 52) & 0x7FF) as i32;
    if biased == 0 { -1074 } else { biased - 1075 }
}

/// `x.toString(radix)` for a finite `x` and a radix in `2..=36` other than 10: V8's
/// `DoubleToRadixCString` (src/numbers/conversions.cc), digit for digit.
pub fn to_radix_string(x: f64, radix: u32) -> String {
    const CHARS: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let r = f64::from(radix);
    let negative = x < 0.0;
    let value = x.abs();
    let mut integer = value.floor();
    let mut fraction = value - integer;
    // Fraction digits only up to the precision of the input.
    let mut delta = (0.5 * (next_up(value) - value)).max(next_up(0.0));
    let mut fraction_digits: Vec<u32> = Vec::new();
    if fraction >= delta {
        loop {
            fraction *= r;
            delta *= r;
            let digit = fraction as u32;
            fraction_digits.push(digit);
            fraction -= f64::from(digit);
            // Round to even.
            if (fraction > 0.5 || (fraction == 0.5 && digit & 1 == 1)) && fraction + delta > 1.0 {
                // Carry over through the digits already written.
                loop {
                    match fraction_digits.pop() {
                        None => {
                            integer += 1.0;
                            break;
                        }
                        Some(digit) if digit + 1 < radix => {
                            fraction_digits.push(digit + 1);
                            break;
                        }
                        Some(_) => {}
                    }
                }
                break;
            }
            if fraction < delta {
                break;
            }
        }
    }
    // Integer digits; the ones below the double's precision are zeros.
    let mut integer_digits: Vec<u32> = Vec::new();
    while exponent(integer / r) > 0 {
        integer /= r;
        integer_digits.push(0);
    }
    loop {
        let remainder = integer % r;
        integer_digits.push(remainder as u32);
        integer = (integer - remainder) / r;
        if integer <= 0.0 {
            break;
        }
    }
    let mut out = String::new();
    if negative {
        out.push('-');
    }
    out.extend(
        integer_digits
            .iter()
            .rev()
            .map(|&d| char::from(CHARS[d as usize])),
    );
    if !fraction_digits.is_empty() {
        out.push('.');
        out.extend(
            fraction_digits
                .iter()
                .map(|&d| char::from(CHARS[d as usize])),
        );
    }
    out
}

/// `parseFloat(string)`: the longest prefix (after white space) that is a decimal
/// literal or `Infinity`, else `NaN`.
pub fn parse_float(text: &JsString) -> f64 {
    let units = trim_start(text.units());
    let ascii: Vec<u8> = units
        .iter()
        .map_while(|&u| u8::try_from(u).ok().filter(u8::is_ascii))
        .collect();
    let mut i = 0;
    if matches!(ascii.first(), Some(b'+' | b'-')) {
        i = 1;
    }
    if ascii[i..].starts_with(b"Infinity") {
        return if ascii[0] == b'-' {
            f64::NEG_INFINITY
        } else {
            f64::INFINITY
        };
    }
    let digits = |from: usize| {
        ascii[from..]
            .iter()
            .take_while(|b| b.is_ascii_digit())
            .count()
    };
    let whole = digits(i);
    let mut end = i + whole;
    let mut fraction = 0;
    if ascii.get(end) == Some(&b'.') {
        fraction = digits(end + 1);
        if whole + fraction > 0 {
            end += 1 + fraction;
        }
    }
    if whole + fraction == 0 {
        return f64::NAN;
    }
    if matches!(ascii.get(end), Some(b'e' | b'E')) {
        let sign = usize::from(matches!(ascii.get(end + 1), Some(b'+' | b'-')));
        let exponent = digits(end + 1 + sign);
        if exponent > 0 {
            end += 1 + sign + exponent;
        }
    }
    let literal = std::str::from_utf8(&ascii[..end]).expect("ASCII");
    // Rust reads decimal literals correctly rounded, as V8's strtod does.
    literal.parse().unwrap_or(f64::NAN)
}
