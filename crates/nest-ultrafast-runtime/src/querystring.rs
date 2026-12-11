//! `req.query` on Express 5: Node's `querystring.parse` (Express's `"simple"` parser).

use crate::js::{JsString, Object, Value, uri};

/// `querystring.parse(qs)`: an object without a prototype whose values are strings, or
/// arrays of strings for repeated keys.
pub fn parse(qs: &JsString) -> Object {
    let mut obj = Object::with_null_prototype();
    let units = qs.units();
    if units.is_empty() {
        return obj;
    }

    let mut pairs = 1000;
    let mut last_pos = 0;
    let mut eq_pos: Option<usize> = None;
    let mut key: Vec<u16> = Vec::new();
    let mut value: Vec<u16> = Vec::new();
    let mut key_encoded = false;
    let mut val_encoded = false;
    let mut encode_check = 0;
    let len = units.len();

    let amp = u16::from(b'&');
    let eq = u16::from(b'=');
    let plus = u16::from(b'+');
    let pct = u16::from(b'%');

    let mut i = 0;
    while i < len {
        let code = units[i];
        if code == amp {
            let end = i;
            if eq_pos.is_none() {
                if last_pos < end {
                    key.extend_from_slice(&units[last_pos..end]);
                } else if key.is_empty() {
                    pairs -= 1;
                    if pairs == 0 {
                        return obj;
                    }
                    last_pos = i + 1;
                    encode_check = 0;
                    i += 1;
                    continue;
                }
            } else if last_pos < end {
                value.extend_from_slice(&units[last_pos..end]);
            }
            add_key_val(&mut obj, &key, &value, key_encoded, val_encoded);
            pairs -= 1;
            if pairs == 0 {
                return obj;
            }
            key_encoded = false;
            val_encoded = false;
            key.clear();
            value.clear();
            encode_check = 0;
            last_pos = i + 1;
            eq_pos = None;
            i += 1;
            continue;
        }

        if eq_pos.is_none() {
            if code == eq {
                if last_pos < i {
                    key.extend_from_slice(&units[last_pos..i]);
                }
                encode_check = 0;
                last_pos = i + 1;
                eq_pos = Some(i);
                i += 1;
                continue;
            }
            if !key_encoded {
                if code == pct {
                    encode_check = 1;
                } else if encode_check > 0 {
                    if uri::hex_digit(code).is_some() {
                        encode_check += 1;
                        if encode_check == 3 {
                            key_encoded = true;
                        }
                    } else {
                        encode_check = 0;
                    }
                }
            }
            if code == plus {
                if last_pos < i {
                    key.extend_from_slice(&units[last_pos..i]);
                }
                key.push(u16::from(b' '));
                last_pos = i + 1;
            }
            i += 1;
            continue;
        }

        if code == plus {
            if last_pos < i {
                value.extend_from_slice(&units[last_pos..i]);
            }
            value.push(u16::from(b' '));
            last_pos = i + 1;
        } else if !val_encoded {
            if code == pct {
                encode_check = 1;
            } else if encode_check > 0 {
                if uri::hex_digit(code).is_some() {
                    encode_check += 1;
                    if encode_check == 3 {
                        val_encoded = true;
                    }
                } else {
                    encode_check = 0;
                }
            }
        }
        i += 1;
    }

    if last_pos < len {
        if eq_pos.is_none() {
            key.extend_from_slice(&units[last_pos..]);
        } else {
            value.extend_from_slice(&units[last_pos..]);
        }
    } else if eq_pos.is_none() && key.is_empty() {
        return obj;
    }
    add_key_val(&mut obj, &key, &value, key_encoded, val_encoded);
    obj
}

fn add_key_val(obj: &mut Object, key: &[u16], value: &[u16], key_encoded: bool, val_encoded: bool) {
    let mut key = JsString::from_units(key.to_vec());
    let mut value = JsString::from_units(value.to_vec());
    if !key.is_empty() && key_encoded {
        key = unescape(&key);
    }
    if !value.is_empty() && val_encoded {
        value = unescape(&value);
    }
    match obj.get_mut(&key) {
        None => obj.set(key, Value::String(value)),
        Some(Value::Array(items)) => std::sync::Arc::make_mut(items).push(Value::String(value)),
        Some(current) => {
            let first = std::mem::replace(current, Value::Undefined);
            *current = Value::array(vec![first, Value::String(value)]);
        }
    }
}

/// `querystring.unescape`: `decodeURIComponent`, else the lenient byte decoder.
pub fn unescape(s: &JsString) -> JsString {
    uri::decode_uri_component(s).unwrap_or_else(|| uri::unescape_buffer(s))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::js::json;

    fn query(qs: &str) -> String {
        let object = Value::from_object(parse(&JsString::from(qs)));
        json::stringify(&object).unwrap().to_string_lossy()
    }

    #[test]
    fn repeated_keys_become_arrays() {
        assert_eq!(query("a=1&b=2&a=3&a=4"), r#"{"a":["1","3","4"],"b":"2"}"#);
    }

    #[test]
    fn node_edge_cases() {
        assert_eq!(
            query("z=1&10=ten&2=two&y"),
            r#"{"2":"two","10":"ten","z":"1","y":""}"#
        );
        assert_eq!(
            query("q=hello+world&=x&empty=&flag&&"),
            r#"{"q":"hello world","":"x","empty":"","flag":""}"#
        );
        assert_eq!(
            query("bad=%E0%A4%A&pct=100%&ok=%41%42&mix=%zz%41"),
            "{\"bad\":\"\u{FFFD}%A\",\"pct\":\"100%\",\"ok\":\"AB\",\"mix\":\"%zzA\"}"
        );
        assert_eq!(query("a=b=c&%6Bey=v"), r#"{"a":"b=c","key":"v"}"#);
    }
}
