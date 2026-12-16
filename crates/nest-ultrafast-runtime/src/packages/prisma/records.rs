//! The interpreter's record operations (Prisma 7.10.1 `client-engine-runtime`):
//! `attachChildrenToParents` of a `join` (`query-interpreter.ts`), `processRecords`
//! (`in-memory-processing.ts`: distinct, pagination with a cursor, per-parent
//! pagination, reverse) and `doKeysMatch` (`utils.ts`).
//!
//! Records are the rows `serializeSql` made (adapter-pg values: numbers, strings,
//! booleans, null, the `Date` and `Buffer` markers), so JavaScript's `typeof` of a
//! value is that of its JSON form.

use std::cmp::Ordering;
use std::collections::HashMap;

use serde_json::{Map, Value as J};

use super::plan::{BYTES, DATE, Failure};

fn other(message: impl Into<String>) -> Failure {
    Failure::Other(message.into())
}

/// `typeof value` of a record value.
pub fn type_of(value: &J) -> &'static str {
    match value {
        J::Null | J::Array(_) | J::Object(_) => "object",
        J::Bool(_) => "boolean",
        J::Number(_) => "number",
        J::String(_) => "string",
    }
}

/// `Number(value)` of a record value (`NaN` for what is no number).
fn to_number(value: &J) -> f64 {
    match value {
        J::Null => 0.0,
        J::Bool(b) => f64::from(u8::from(*b)),
        J::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        J::String(text) => {
            crate::js::number::from_js_string(&crate::js::JsString::from(text.as_str()))
        }
        J::Array(_) | J::Object(_) => f64::NAN,
    }
}

/// A JavaScript number as `JSON.stringify` keeps it (non-finite numbers are `null`).
fn number(x: f64) -> J {
    if x.is_finite() {
        super::js_number(x)
    } else {
        J::Null
    }
}

/// The bytes of a `Buffer` marker.
pub fn bytes_of(value: &J) -> Option<Vec<u8>> {
    value
        .get(BYTES)?
        .as_array()?
        .iter()
        .map(|b| b.as_u64().and_then(|b| u8::try_from(b).ok()))
        .collect()
}

/// The bytes of strict hex text (pairs of hex digits).
pub fn hex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok())
        .collect()
}

/// What `JSON.stringify` writes for a record value, as a key part (a `Buffer` writes its
/// `toJSON()`; the `Date` marker never is a record value).
fn key_part(value: &J) -> J {
    match bytes_of(value) {
        Some(bytes) => serde_json::json!({ "type": "Buffer", "data": bytes }),
        None => value.clone(),
    }
}

type Cast = fn(&J) -> J;

/// `getRecordKey(record, fields)`: the JSON text of the fields' values.
pub fn key_of(record: &J, fields: &[&str]) -> String {
    record_key(record, fields, None)
}

/// `getRecordKey(record, fields, mappers)`: the JSON text of the fields' values.
fn record_key(record: &J, fields: &[&str], casts: Option<&[Option<Cast>]>) -> String {
    let values = fields
        .iter()
        .enumerate()
        .map(|(i, field)| {
            // A missing field is `undefined`: `null` in a JSON array.
            let value = record.get(*field).cloned().unwrap_or(J::Null);
            match casts.and_then(|casts| casts[i]) {
                Some(cast) if !value.is_null() => cast(&value),
                _ => key_part(&value),
            }
        })
        .collect();
    super::js_json(&J::Array(values))
}

/// `inferKeyCasts(rows, keys)`: `Number`, `String` or `Boolean` by the `typeof` of the
/// first non-null value of each key among the parents.
fn infer_casts(parents: &[J], keys: &[&str]) -> Vec<Option<Cast>> {
    let mut casts: Vec<Option<Cast>> = vec![None; keys.len()];
    let mut found = 0;
    for parent in parents {
        for (i, key) in keys.iter().enumerate() {
            // `parentRecord[key] !== null` (an absent key is `undefined`: no cast).
            let value = parent.get(*key);
            if !value.is_some_and(J::is_null) && casts[i].is_none() {
                casts[i] = match value.map(type_of) {
                    Some("number") => Some(|v| number(to_number(v))),
                    Some("string") => Some(|v| match v {
                        J::String(_) => v.clone(),
                        J::Number(_) | J::Bool(_) => J::String(super::js_json(v)),
                        other => J::String(super::js_json(&key_part(other))),
                    }),
                    Some("boolean") => Some(|v| {
                        J::Bool(match v {
                            J::Null => false,
                            J::Bool(b) => *b,
                            J::Number(_) => {
                                let x = to_number(v);
                                !(x == 0.0 || x.is_nan())
                            }
                            J::String(s) => !s.is_empty(),
                            J::Array(_) | J::Object(_) => true,
                        })
                    }),
                    _ => None,
                };
                found += 1;
            }
        }
        if found == keys.len() {
            break;
        }
    }
    casts
}

fn as_record(value: &mut J) -> Result<&mut Map<String, J>, Failure> {
    let kind = type_of(value);
    value
        .as_object_mut()
        .ok_or_else(|| other(format!("Expected object, got {kind}")))
}

/// `attachChildrenToParents(parent, children, canAssumeStrictEquality)`. A child record
/// that belongs to several parents is copied into each, where Node shares one object:
/// no later step of a read changes a record in place (nested in-memory operations, the
/// one that would, are refused before the plan runs).
pub fn attach(mut parent: J, joins: &[&J], children: Vec<J>, strict: bool) -> Result<J, Failure> {
    for (join, child_records) in joins.iter().zip(children) {
        let on: Vec<(&str, &str)> = join["on"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|pair| Some((pair[0].as_str()?, pair[1].as_str()?)))
            .collect();
        let parent_keys: Vec<&str> = on.iter().map(|(p, _)| *p).collect();
        let child_keys: Vec<&str> = on.iter().map(|(_, c)| *c).collect();
        let field = join["parentField"].as_str().unwrap_or_default();
        let unique = join["isRelationUnique"].as_bool() == Some(true);
        let single = !parent.is_array();
        let parents: &mut Vec<J> = match &mut parent {
            J::Array(items) => items,
            other => {
                *other = J::Array(vec![std::mem::take(other)]);
                other.as_array_mut().expect("just made an array")
            }
        };
        let mut by_key: HashMap<String, Vec<usize>> = HashMap::new();
        for (index, record) in parents.iter_mut().enumerate() {
            let key = record_key(record, &parent_keys, None);
            by_key.entry(key).or_default().push(index);
            let empty = if unique {
                J::Null
            } else {
                J::Array(Vec::new())
            };
            as_record(record)?.insert(field.to_owned(), empty);
        }
        let casts = (!strict).then(|| infer_casts(parents, &parent_keys));
        let child_list = match child_records {
            J::Array(items) => items,
            other => vec![other],
        };
        for mut child in child_list {
            if child.is_null() {
                continue;
            }
            as_record(&mut child)?;
            let key = record_key(&child, &child_keys, casts.as_deref());
            for &index in by_key.get(&key).map(Vec::as_slice).unwrap_or_default() {
                let slot = as_record(&mut parents[index])?
                    .get_mut(field)
                    .expect("set above");
                match slot {
                    J::Array(items) if !unique => items.push(child.clone()),
                    _ => *slot = child.clone(),
                }
            }
        }
        if single {
            parent = parent
                .as_array_mut()
                .and_then(|items| items.pop())
                .unwrap_or(J::Null);
        }
    }
    Ok(parent)
}

/// `processRecords(value, ops)` with no nested operations (the plan check refuses
/// them).
pub fn process(value: J, ops: &J) -> Result<J, Failure> {
    match value {
        J::Null => Ok(J::Null),
        J::String(_) => Err(Failure::Unsupported(
            "records Prisma processes from JSON text".into(),
        )),
        J::Array(records) => process_many(records, ops).map(J::Array),
        record => process_one(record, ops),
    }
}

fn names(value: &J) -> Option<Vec<&str>> {
    value
        .as_array()
        .map(|names| names.iter().filter_map(J::as_str).collect())
}

/// A skip or take of the plan (`number | null`).
fn count(value: &J) -> Option<f64> {
    value.as_f64()
}

fn process_one(record: J, ops: &J) -> Result<J, Failure> {
    let pagination = &ops["pagination"];
    if pagination.is_object() {
        if count(&pagination["skip"]).is_some_and(|skip| skip > 0.0) {
            return Ok(J::Null);
        }
        if count(&pagination["take"]) == Some(0.0) {
            return Ok(J::Null);
        }
        if let Some(cursor) = pagination["cursor"].as_object()
            && !keys_match(&record, cursor)?
        {
            return Ok(J::Null);
        }
    }
    Ok(record)
}

fn process_many(mut records: Vec<J>, ops: &J) -> Result<Vec<J>, Failure> {
    let linking = names(&ops["linkingFields"]);
    if let Some(distinct) = names(&ops["distinct"]) {
        let mut fields = distinct;
        fields.extend(linking.iter().flatten());
        let mut seen = std::collections::HashSet::new();
        records.retain(|record| seen.insert(record_key(record, &fields, None)));
    }
    if ops["pagination"].is_object() {
        records = paginate(records, &ops["pagination"], linking.as_deref())?;
    }
    if ops["reverse"].as_bool() == Some(true) {
        records.reverse();
    }
    Ok(records)
}

/// JavaScript's `<` of two strings: UTF-16 code unit order.
fn compare_js(a: &str, b: &str) -> Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

fn paginate(records: Vec<J>, pagination: &J, linking: Option<&[&str]>) -> Result<Vec<J>, Failure> {
    let Some(linking) = linking else {
        return paginate_list(records, pagination);
    };
    let mut groups: Vec<(String, Vec<J>)> = Vec::new();
    for record in records {
        let key = record_key(&record, linking, None);
        match groups.iter_mut().find(|(k, _)| *k == key) {
            Some((_, group)) => group.push(record),
            None => groups.push((key, vec![record])),
        }
    }
    // `groupList.sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))`: stable.
    groups.sort_by(|(a, _), (b, _)| compare_js(a, b));
    let mut out = Vec::new();
    for (_, group) in groups {
        out.extend(paginate_list(group, pagination)?);
    }
    Ok(out)
}

/// `paginateSingleList(list, { cursor, skip, take })` with `Array.prototype.slice`.
fn paginate_list(list: Vec<J>, pagination: &J) -> Result<Vec<J>, Failure> {
    let cursor_index = match pagination["cursor"].as_object() {
        Some(cursor) => {
            let mut found = None;
            for (index, item) in list.iter().enumerate() {
                if keys_match(item, cursor)? {
                    found = Some(index);
                    break;
                }
            }
            match found {
                Some(index) => index as f64,
                None => return Ok(Vec::new()),
            }
        }
        None => 0.0,
    };
    let len = list.len() as f64;
    let start = cursor_index + count(&pagination["skip"]).unwrap_or(0.0);
    let end = count(&pagination["take"]).map_or(len, |take| start + take);
    // `slice(start, end)`: relative indices, truncated toward zero, clamped.
    let clamp = |x: f64| {
        let x = if x.is_nan() { 0.0 } else { x.trunc() };
        if x < 0.0 {
            (len + x).max(0.0)
        } else {
            x.min(len)
        }
    };
    let (start, end) = (clamp(start) as usize, clamp(end) as usize);
    Ok(if start < end {
        list.into_iter().skip(start).take(end - start).collect()
    } else {
        Vec::new()
    })
}

/// `new Date(value).getTime()` of a record value or a `Date` marker.
fn as_time(value: &J) -> Option<f64> {
    match value {
        J::Object(object) => object.get(DATE).and_then(J::as_f64),
        J::String(text) => Some(crate::js::date::parse_value(text).unwrap_or(f64::NAN)),
        J::Number(n) => n.as_f64(),
        _ => None,
    }
}

/// `doKeysMatch(lhs, rhs)` of a record and a cursor: the keys of the shorter one.
fn keys_match(record: &J, cursor: &Map<String, J>) -> Result<bool, Failure> {
    let record = record
        .as_object()
        .ok_or_else(|| other("Expected an object"))?;
    let keys: Vec<&String> = if record.len() < cursor.len() {
        record.keys().collect()
    } else {
        cursor.keys().collect()
    };
    for key in keys {
        // An absent key is `undefined`.
        let (l, r) = (record.get(key.as_str()), cursor.get(key.as_str()));
        let equal = match (l, r) {
            (None, None) => true,
            // `undefined` against a value: every comparison of `doKeysMatch` is false.
            (None, Some(_)) | (Some(_), None) => false,
            (Some(l), Some(r)) => {
                let date = |v: &J| v.get(DATE).is_some();
                let bytes = |v: &J| v.get(BYTES).is_some();
                if type_of(l) == type_of(r) && type_of(l) != "object" {
                    l == r || (l.is_number() && l.as_f64() == r.as_f64())
                } else if bytes(l) || bytes(r) {
                    let buffer = |v: &J| match v {
                        J::String(text) => {
                            use base64::Engine as _;
                            base64::engine::general_purpose::STANDARD.decode(text).ok()
                        }
                        other => bytes_of(other),
                    };
                    match (buffer(l), buffer(r)) {
                        (Some(a), Some(b)) => a == b,
                        _ => {
                            return Err(Failure::Unsupported(
                                "comparing a Prisma cursor with bytes of another kind".into(),
                            ));
                        }
                    }
                } else if date(l) || date(r) {
                    // `asDate(l)?.getTime() === asDate(r)?.getTime()`.
                    match (as_time(l), as_time(r)) {
                        (Some(a), Some(b)) => a == b,
                        (None, None) => true,
                        _ => false,
                    }
                } else if l.is_number() || r.is_number() {
                    // `asNumber`: `undefined` for what is neither a number nor a string.
                    let as_number = |v: &J| match v {
                        J::Number(_) | J::String(_) => Some(to_number(v)),
                        _ => None,
                    };
                    match (as_number(l), as_number(r)) {
                        (Some(a), Some(b)) => a == b,
                        (None, None) => true,
                        _ => false,
                    }
                } else {
                    l == r
                }
            }
        };
        if !equal {
            return Ok(false);
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn attaches_children_with_key_casts() {
        let parents = json!([{ "id": 1, "n": "a" }, { "id": 2, "n": "b" }]);
        let join =
            json!({ "on": [["id", "pid"]], "parentField": "kids", "isRelationUnique": false });
        // A child key of another type matches through the parent's `Number` cast.
        let kids =
            json!([{ "pid": "1", "x": 1 }, { "pid": 2, "x": 2 }, null, { "pid": 1, "x": 3 }]);
        let joined = attach(parents.clone(), &[&join], vec![kids.clone()], false).unwrap();
        assert_eq!(
            joined,
            json!([
                { "id": 1, "n": "a", "kids": [{ "pid": "1", "x": 1 }, { "pid": 1, "x": 3 }] },
                { "id": 2, "n": "b", "kids": [{ "pid": 2, "x": 2 }] }
            ])
        );
        // With strict equality `"1"` is no `1`.
        let strict = attach(parents, &[&join], vec![kids], true).unwrap();
        assert_eq!(strict[0]["kids"], json!([{ "pid": 1, "x": 3 }]));
        let one = json!({ "on": [["id", "pid"]], "parentField": "kid", "isRelationUnique": true });
        let single = attach(json!({ "id": 7 }), &[&one], vec![json!([])], false).unwrap();
        assert_eq!(single, json!({ "id": 7, "kid": null }));
    }

    #[test]
    fn processes_records_in_memory() {
        let rows = json!([
            { "id": "a", "g": 2, "r": "x" },
            { "id": "b", "g": 1, "r": "x" },
            { "id": "c", "g": 2, "r": "y" },
            { "id": "d", "g": 1, "r": "y" },
            { "id": "e", "g": 10, "r": "x" }
        ]);
        let ops = json!({ "distinct": ["r"], "linkingFields": ["g"], "pagination": null, "reverse": false, "nested": {} });
        let ids = |v: J| {
            v.as_array()
                .unwrap()
                .iter()
                .map(|r| r["id"].as_str().unwrap().to_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            ids(process(rows.clone(), &ops).unwrap()),
            ["a", "b", "c", "d", "e"]
        );
        // Groups sorted by their key text: `[10]` < `[1]` < `[2]` (`0` < `]`).
        let ops = json!({ "distinct": null, "linkingFields": ["g"], "pagination": { "cursor": null, "skip": null, "take": 1 }, "reverse": false, "nested": {} });
        assert_eq!(ids(process(rows.clone(), &ops).unwrap()), ["e", "b", "a"]);
        let ops = json!({ "distinct": null, "linkingFields": null, "pagination": { "cursor": { "id": "c" }, "skip": 1, "take": 2 }, "reverse": true, "nested": {} });
        assert_eq!(ids(process(rows.clone(), &ops).unwrap()), ["e", "d"]);
        let ops = json!({ "distinct": null, "linkingFields": null, "pagination": { "cursor": { "id": "z" }, "skip": null, "take": null }, "reverse": false, "nested": {} });
        assert_eq!(ids(process(rows, &ops).unwrap()), Vec::<String>::new());
        // One record: a cursor that does not match it, or any skip, leaves nothing.
        let one = json!({ "id": 5, "t": "2024-01-02T03:04:05.000+00:00" });
        let cursor = |c: J| json!({ "distinct": null, "linkingFields": null, "pagination": { "cursor": c, "skip": null, "take": null }, "reverse": false, "nested": {} });
        assert_eq!(
            process(one.clone(), &cursor(json!({ "id": "5" }))).unwrap(),
            one
        );
        let time = crate::js::date::parse_value("2024-01-02T03:04:05Z").unwrap();
        assert_eq!(
            process(one.clone(), &cursor(json!({ "t": { DATE: time } }))).unwrap(),
            one
        );
        assert_eq!(process(one, &cursor(json!({ "id": 6 }))).unwrap(), J::Null);
    }
}
