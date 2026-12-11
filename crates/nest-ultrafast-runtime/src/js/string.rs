//! JavaScript strings: sequences of UTF-16 code units, lone surrogates included.

use std::fmt;

#[derive(Clone, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct JsString(Vec<u16>);

impl JsString {
    pub fn new() -> Self {
        JsString(Vec::new())
    }

    pub fn from_units(units: Vec<u16>) -> Self {
        JsString(units)
    }

    /// Bytes read as Latin-1, one character per byte, the way Node decodes request
    /// targets and header values.
    pub fn from_latin1(bytes: &[u8]) -> Self {
        JsString(bytes.iter().map(|&b| u16::from(b)).collect())
    }

    /// `buffer.toString()`: UTF-8 with each invalid sequence replaced by U+FFFD.
    pub fn from_utf8_lossy(bytes: &[u8]) -> Self {
        JsString::from(String::from_utf8_lossy(bytes).as_ref())
    }

    pub fn units(&self) -> &[u16] {
        &self.0
    }

    /// `string.length`: UTF-16 code units, not characters.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn push_js(&mut self, other: &JsString) {
        self.0.extend_from_slice(&other.0);
    }

    pub fn push_str(&mut self, text: &str) {
        self.0.extend(text.encode_utf16());
    }

    pub fn push_unit(&mut self, unit: u16) {
        self.0.push(unit);
    }

    /// The UTF-8 bytes Node writes for this string: a lone surrogate becomes U+FFFD.
    pub fn to_utf8(&self) -> Vec<u8> {
        self.to_string_lossy().into_bytes()
    }

    pub fn to_string_lossy(&self) -> String {
        String::from_utf16_lossy(&self.0)
    }

    /// `str === "literal"`
    pub fn eq_str(&self, text: &str) -> bool {
        self.0.iter().copied().eq(text.encode_utf16())
    }

    /// The array index this string denotes (`"0"`, `"42"`, not `"01"` or `"4294967295"`).
    pub fn array_index(&self) -> Option<u32> {
        let units = &self.0;
        if units.is_empty() || units.len() > 10 || (units.len() > 1 && units[0] == u16::from(b'0'))
        {
            return None;
        }
        let mut value: u64 = 0;
        for &unit in units {
            let digit = unit.checked_sub(u16::from(b'0')).filter(|d| *d <= 9)?;
            value = value * 10 + u64::from(digit);
        }
        u32::try_from(value).ok().filter(|v| *v != u32::MAX)
    }
}

impl From<&str> for JsString {
    fn from(text: &str) -> Self {
        JsString(text.encode_utf16().collect())
    }
}

impl From<String> for JsString {
    fn from(text: String) -> Self {
        JsString::from(text.as_str())
    }
}

impl fmt::Debug for JsString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}", self.to_string_lossy())
    }
}

impl fmt::Display for JsString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_string_lossy())
    }
}

#[cfg(test)]
mod tests {
    use super::JsString;

    #[test]
    fn length_counts_code_units() {
        assert_eq!(JsString::from("🦀x").len(), 3);
        assert_eq!(JsString::from("é").len(), 1);
    }

    #[test]
    fn lone_surrogates_become_replacement_characters_in_utf8() {
        let lone = JsString::from_units(vec![0x61, 0xD800, 0x62]);
        assert_eq!(lone.to_utf8(), "a\u{FFFD}b".as_bytes());
    }

    #[test]
    fn array_indices() {
        let index = |s: &str| JsString::from(s).array_index();
        assert_eq!(index("0"), Some(0));
        assert_eq!(index("10"), Some(10));
        assert_eq!(index("4294967294"), Some(4_294_967_294));
        assert_eq!(index("4294967295"), None);
        assert_eq!(index("01"), None);
        assert_eq!(index("-1"), None);
        assert_eq!(index("1.5"), None);
        assert_eq!(index(""), None);
    }
}
