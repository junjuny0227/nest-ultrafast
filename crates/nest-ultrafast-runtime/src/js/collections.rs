//! `Map`, `Set` and their iterators, as V8 runs them: keys compared with SameValueZero
//! (`NaN` equals `NaN`, `-0` is stored as `+0`, objects by identity), entries kept in
//! insertion order, and iteration that is *live*: an iterator reads the table as it is
//! at each step, so an entry added during a `for...of` is visited and one deleted before
//! the iterator reached it is not.
//!
//! The table follows the specification's model, a list of entries in which a deleted
//! entry becomes a hole: an iterator is a position in that list, and a position never
//! moves while an iterator can still read it. Holes are squeezed out (and the index
//! rebuilt) only when no iterator of the table is alive, which [`Table::guard`] counts;
//! `clear()` with live iterators turns every entry into a hole, so they continue with
//! the entries added afterwards, as in V8 (`clear during` in the difftest).

use std::collections::HashMap;
use std::sync::Arc;

use super::{JsString, Object, Shared, Value, value::Holder};
use crate::exception::Thrown;

/// A key as SameValueZero compares it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Key {
    Undefined,
    Null,
    Bool(bool),
    /// The bits of the number, with `-0` as `+0` and every `NaN` as one.
    Number(u64),
    String(JsString),
    /// An array or object, by identity (the table holds it, so the address stays its own).
    Ref(usize),
}

fn key_of(value: &Value) -> Key {
    match value {
        Value::Undefined => Key::Undefined,
        Value::Null => Key::Null,
        Value::Bool(b) => Key::Bool(*b),
        Value::Number(n) if n.is_nan() => Key::Number(f64::NAN.to_bits()),
        Value::Number(n) if *n == 0.0 => Key::Number(0f64.to_bits()),
        Value::Number(n) => Key::Number(n.to_bits()),
        Value::String(s) => Key::String(s.clone()),
        other => Key::Ref(other.address().unwrap_or(0)),
    }
}

/// `Map.prototype.set` and `Set.prototype.add` store `-0` as `+0`.
fn normalized(value: Value) -> Value {
    // `-0 === 0`
    if value.strict_equals(&Value::Number(0.0)) {
        Value::Number(0.0)
    } else {
        value
    }
}

/// The entries of a `Map` (a `Set` stores each value as its own key, with no value).
#[derive(Clone, Debug, Default)]
pub struct Table {
    entries: Vec<Option<(Value, Value)>>,
    index: HashMap<Key, usize>,
    live: usize,
    /// One clone per iterator that can still read `entries`.
    iterators: Arc<()>,
}

impl Table {
    /// `size`
    pub fn len(&self) -> usize {
        self.live
    }

    pub fn is_empty(&self) -> bool {
        self.live == 0
    }

    pub fn get(&self, key: &Value) -> Option<&Value> {
        let at = *self.index.get(&key_of(key))?;
        self.entries[at].as_ref().map(|(_, value)| value)
    }

    pub fn has(&self, key: &Value) -> bool {
        self.index.contains_key(&key_of(key))
    }

    /// `map.set(key, value)`: an existing key keeps its place.
    pub fn set(&mut self, key: Value, value: Value) {
        let k = key_of(&key);
        if let Some(&at) = self.index.get(&k) {
            if let Some(entry) = &mut self.entries[at] {
                entry.1 = value;
            }
            return;
        }
        self.index.insert(k, self.entries.len());
        self.entries.push(Some((normalized(key), value)));
        self.live += 1;
    }

    /// `delete(key)`: whether there was such an entry.
    pub fn delete(&mut self, key: &Value) -> bool {
        let Some(at) = self.index.remove(&key_of(key)) else {
            return false;
        };
        self.entries[at] = None;
        self.live -= 1;
        if self.entries.len() > 2 * self.live + 8 {
            self.compact();
        }
        true
    }

    /// `clear()`
    pub fn clear(&mut self) {
        self.index.clear();
        self.live = 0;
        if self.idle() {
            self.entries.clear();
        } else {
            self.entries.iter_mut().for_each(|entry| *entry = None);
        }
    }

    fn idle(&self) -> bool {
        Arc::strong_count(&self.iterators) == 1
    }

    /// Drops the holes when no iterator holds a position.
    fn compact(&mut self) {
        if !self.idle() {
            return;
        }
        self.entries.retain(Option::is_some);
        self.index.clear();
        for (at, entry) in self.entries.iter().enumerate() {
            if let Some((key, _)) = entry {
                self.index.insert(key_of(key), at);
            }
        }
    }

    /// Moves the arrays and objects in it to `into` (the table is being freed).
    pub(super) fn take_nested(&mut self, into: &mut Vec<Value>) {
        for (key, value) in self.entries.iter_mut().flatten() {
            key.take_nested(into);
            value.take_nested(into);
        }
    }

    /// The live entries in order (a snapshot: no JavaScript runs while it is used).
    pub fn entries(&self) -> impl Iterator<Item = &(Value, Value)> {
        self.entries.iter().flatten()
    }

    /// The first live entry at or after `position`, with its position.
    fn next_from(&self, position: usize) -> Option<(usize, &(Value, Value))> {
        self.entries
            .iter()
            .enumerate()
            .skip(position)
            .find_map(|(at, entry)| entry.as_ref().map(|entry| (at, entry)))
    }
}

/// What a `Map` or `Set` iterator yields.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Keys,
    Values,
    Entries,
}

/// A `Map` or `Set` iterator (`%MapIteratorPrototype%`, `%SetIteratorPrototype%`): the
/// collection and the position of its next entry; `None` once it reported `done`, after
/// which it stays done whatever is added to the collection.
#[derive(Clone, Debug)]
pub struct Cursor {
    target: Option<(Arc<Shared<Object>>, Arc<()>)>,
    position: usize,
    kind: Kind,
    set: bool,
}

impl Cursor {
    /// Whether it iterates a `Set`.
    pub fn of_set(&self) -> bool {
        self.set
    }

    /// Whether it yields `[key, value]` pairs (`entries()`).
    pub fn yields_entries(&self) -> bool {
        self.kind == Kind::Entries
    }

    /// The next value, advancing the iterator; `None` when it is done.
    pub fn step(&mut self) -> Option<Value> {
        let found = self.peek_entry();
        if let Some((at, value)) = found {
            self.position = at + 1;
            return Some(value);
        }
        None
    }

    /// Whether a next value exists (without taking it). Finding none ends the iterator.
    pub fn has_next(&mut self) -> bool {
        self.peek_entry().is_some()
    }

    fn peek_entry(&mut self) -> Option<(usize, Value)> {
        let (target, _) = self.target.as_ref()?;
        let found = {
            let object = target.borrow();
            let table = object.collection()?;
            table.next_from(self.position).map(|(at, (key, value))| {
                let value = match (self.kind, self.set) {
                    (Kind::Keys, _) | (Kind::Values, true) => key.clone(),
                    (Kind::Values, false) => value.clone(),
                    (Kind::Entries, true) => Value::array(vec![key.clone(), key.clone()]),
                    (Kind::Entries, false) => Value::array(vec![key.clone(), value.clone()]),
                };
                (at, value)
            })
        };
        match found {
            Some((at, value)) => {
                // Holes before `at` are behind the iterator now.
                self.position = at;
                Some((at, value))
            }
            None => {
                self.target = None;
                None
            }
        }
    }

    /// What `util.inspect` previews: the values still ahead, as `[key, value]` pairs
    /// for an entries iterator (a `Set`'s pairs repeat the value).
    pub fn remaining(&self) -> Vec<Value> {
        let Some((target, _)) = &self.target else {
            return Vec::new();
        };
        let object = target.borrow();
        let Some(table) = object.collection() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let mut at = self.position;
        while let Some((found, (key, value))) = table.next_from(at) {
            at = found + 1;
            match (self.kind, self.set) {
                (Kind::Keys, _) | (Kind::Values, true) => out.push(key.clone()),
                (Kind::Values, false) => out.push(value.clone()),
                (Kind::Entries, true) => out.extend([key.clone(), key.clone()]),
                (Kind::Entries, false) => out.extend([key.clone(), value.clone()]),
            }
        }
        out
    }
}

/// A new iterator object over the `Map` or `Set` `collection`.
pub fn iterator(collection: &Arc<Shared<Object>>, kind: Kind) -> Value {
    let (guard, set) = {
        let object = collection.borrow();
        (
            object
                .collection()
                .map(|table| Arc::clone(&table.iterators)),
            object.is_set(),
        )
    };
    let cursor = Cursor {
        target: guard.map(|guard| (Arc::clone(collection), guard)),
        position: 0,
        kind,
        set,
    };
    Value::from_object(Object::iterator(cursor))
}

/// The next value of an iterator object, or `None` when it is done (or no iterator).
pub fn step(iterator: &Value) -> Option<Value> {
    match iterator {
        Value::Object(object) => object.borrow().cursor_mut_step(),
        _ => None,
    }
}

/// Whether an iterator object has a next value (it stays where it is).
pub fn has_next(iterator: &Value) -> bool {
    match iterator {
        Value::Object(object) => object.borrow().cursor_has_next(),
        _ => false,
    }
}

/// The built-in prototype names a `Map`, `Set` or iterator has (Node 26.13.0), which a
/// read as a value (`map.get`, not called) would answer with a function.
const MAP_NAMES: &[&str] = &[
    "clear",
    "delete",
    "entries",
    "forEach",
    "get",
    "getOrInsert",
    "getOrInsertComputed",
    "has",
    "keys",
    "set",
    "values",
];
const SET_NAMES: &[&str] = &[
    "add",
    "clear",
    "delete",
    "difference",
    "entries",
    "forEach",
    "has",
    "intersection",
    "isDisjointFrom",
    "isSubsetOf",
    "isSupersetOf",
    "keys",
    "symmetricDifference",
    "union",
    "values",
];
const ITERATOR_NAMES: &[&str] = &[
    "next", "drop", "every", "filter", "find", "flatMap", "forEach", "map", "reduce", "some",
    "take", "toArray",
];

/// `object.key` of a `Map`, `Set` or iterator that has no own property `key`: `size`
/// (the getter), `undefined`, or a refusal for a name whose value would be a built-in
/// function. `None` for other objects.
pub fn property(object: &Object, key: &JsString) -> Option<Result<Value, Thrown>> {
    let (names, what): (&[&str], &str) = if let Some(table) = object.collection() {
        if key.eq_str("size") {
            return Some(Ok(Value::Number(table.len() as f64)));
        }
        if object.is_set() {
            (SET_NAMES, "a `Set`")
        } else {
            (MAP_NAMES, "a `Map`")
        }
    } else if object.cursor().is_some() {
        (ITERATOR_NAMES, "an iterator")
    } else if object.request().is_some() {
        return Some(crate::request::missing(object, key));
    } else {
        return super::node::property(object, key);
    };
    let name = key.to_string_lossy();
    Some(if names.contains(&name.as_str()) {
        Err(Thrown::unsupported(format!(
            "reading `{name}` of {what} as a value (V8 answers the built-in function)"
        )))
    } else {
        Ok(Value::Undefined)
    })
}

fn arg(args: &[Value], index: usize) -> Value {
    args.get(index).cloned().unwrap_or(Value::Undefined)
}

/// Calls `callback(index, args)`: a function argument of a built-in.
pub type Callbacks<'a> = dyn FnMut(usize, Vec<Value>) -> Result<Value, Thrown> + 'a;

/// A method of `Map.prototype` or `Set.prototype` (`this` is the collection), or of a
/// collection iterator (`next`); `None` for a name not ported.
pub fn method(
    name: &str,
    this: &Value,
    args: &[Value],
    callbacks: &mut Callbacks<'_>,
) -> Result<Option<Value>, Thrown> {
    let Value::Object(object) = this else {
        return Ok(None);
    };
    if object.borrow().cursor().is_some() {
        return Ok(match name {
            "next" => {
                let next = step(this);
                let done = next.is_none();
                Some(Value::object(vec![
                    ("value", next.unwrap_or(Value::Undefined)),
                    ("done", Value::Bool(done)),
                ]))
            }
            _ => None,
        });
    }
    let set = object.borrow().is_set();
    let with_table = |f: &mut dyn FnMut(&mut Table) -> Value| -> Value {
        let mut guard = object.borrow();
        let table = guard.collection_mut().expect("a Map or a Set");
        f(table)
    };
    Ok(Some(match (name, set) {
        ("get", false) => {
            let key = arg(args, 0);
            with_table(&mut |table| table.get(&key).cloned().unwrap_or(Value::Undefined))
        }
        ("set", false) => {
            let (key, value) = (arg(args, 0), arg(args, 1));
            with_table(&mut |table| {
                table.set(key.clone(), value.clone());
                Value::Undefined
            });
            this.clone()
        }
        ("add", true) => {
            let key = arg(args, 0);
            with_table(&mut |table| {
                table.set(key.clone(), Value::Undefined);
                Value::Undefined
            });
            this.clone()
        }
        ("has", _) => {
            let key = arg(args, 0);
            with_table(&mut |table| Value::Bool(table.has(&key)))
        }
        ("delete", _) => {
            let key = arg(args, 0);
            with_table(&mut |table| Value::Bool(table.delete(&key)))
        }
        ("clear", _) => with_table(&mut |table| {
            table.clear();
            Value::Undefined
        }),
        ("keys", _) => iterator(object, Kind::Keys),
        ("values", _) => iterator(object, Kind::Values),
        ("entries", _) => iterator(object, Kind::Entries),
        ("forEach", _) => {
            // Live, like the iterators: `callback(value, key, collection)`.
            let cursor = iterator(object, Kind::Entries);
            while let Some(entry) = step(&cursor) {
                let (key, value) = match &entry {
                    Value::Array(pair) => {
                        let pair = pair.borrow();
                        (pair[0].clone(), pair[1].clone())
                    }
                    _ => unreachable!("entries are pairs"),
                };
                callbacks(0, vec![value, key, this.clone()])?;
            }
            Value::Undefined
        }
        _ => return Ok(None),
    }))
}

/// `new Map(iterable)` (`set: false`) or `new Set(iterable)`.
pub fn construct(set: bool, args: &[Value]) -> Result<Value, Thrown> {
    let collection = Value::from_object(Object::new_collection(set));
    let source = arg(args, 0);
    if source.is_nullish() {
        return Ok(collection);
    }
    let items = super::syntax::iterable(&source, None)?;
    let Value::Object(object) = &collection else {
        unreachable!("a new object")
    };
    let mut index = 0u32;
    while super::syntax::has_next(&items, &Value::Number(f64::from(index)))? {
        let item = super::syntax::element(&items, &Value::Number(f64::from(index)))?;
        index += 1;
        let (key, value) = if set {
            (item, Value::Undefined)
        } else {
            if item.address().is_none() {
                // V8's text exactly (tests/collections.rs): a caught one reads as in Node.
                return Err(Thrown::exact_error(format!(
                    "TypeError: Iterator value {} is not an entry object",
                    item.to_js_string()?
                )));
            }
            (super::get(&item, "0")?, super::get(&item, "1")?)
        };
        object
            .borrow()
            .collection_mut()
            .expect("a new collection")
            .set(key, value);
    }
    Ok(collection)
}

/// `Array.from(items)` and `Array.from(items, mapFn)` (`mapped`: callback 0 is `mapFn`,
/// called with `(value, index)` between the steps of the iteration).
pub fn array_from(
    args: &[Value],
    mapped: bool,
    callbacks: &mut Callbacks<'_>,
) -> Result<Value, Thrown> {
    let items = arg(args, 0);
    let mut out = Vec::new();
    let mut map = |value: Value, index: usize| -> Result<Value, Thrown> {
        if mapped {
            callbacks(0, vec![value, Value::Number(index as f64)])
        } else {
            Ok(value)
        }
    };
    let iterable = matches!(items, Value::Array(_) | Value::String(_))
        || matches!(&items, Value::Object(object) if {
            let object = object.borrow();
            object.collection().is_some() || object.cursor().is_some()
        });
    if iterable || items.is_nullish() {
        let iterator = super::syntax::iterable(&items, None)?;
        let mut index = 0u32;
        while super::syntax::has_next(&iterator, &Value::Number(f64::from(index)))? {
            let value = super::syntax::element(&iterator, &Value::Number(f64::from(index)))?;
            out.push(map(value, index as usize)?);
            index += 1;
        }
        return Ok(Value::array(out));
    }
    // An array-like: `ToLength(items.length)`, then `items[k]`.
    let length = match &items {
        Value::Object(_) => super::get(&items, "length")?.to_number()?,
        _ => f64::NAN,
    };
    let length = if length.is_nan() || length <= 0.0 {
        0.0
    } else {
        length.trunc().min(9_007_199_254_740_991.0)
    };
    if length > 4_294_967_295.0 {
        return Err(Thrown::exact_error("RangeError: Invalid array length"));
    }
    if length > 10_000_000.0 {
        return Err(Thrown::unsupported(format!(
            "`Array.from()` of an array-like with a `length` of {length}"
        )));
    }
    for k in 0..length as usize {
        let value = super::get(&items, &k.to_string())?;
        out.push(map(value, k)?);
    }
    Ok(Value::array(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn numbers(values: &[Value]) -> Vec<f64> {
        values.iter().map(|v| v.to_number().unwrap()).collect()
    }

    #[test]
    fn same_value_zero_keys() {
        let mut table = Table::default();
        table.set(Value::Number(f64::NAN), Value::str("nan"));
        table.set(Value::Number(0.0), Value::str("zero"));
        table.set(Value::Number(-0.0), Value::str("again"));
        assert_eq!(table.len(), 2);
        assert!(table.has(&Value::Number(-f64::NAN)));
        let first: Vec<_> = table.entries().map(|(k, _)| k.clone()).collect();
        assert!(matches!(first[1], Value::Number(n) if n == 0.0 && n.is_sign_positive()));
        let a = Value::array(vec![]);
        table.set(a.clone(), Value::Null);
        assert!(table.has(&a));
        assert!(!table.has(&Value::array(vec![])));
        assert!(!table.has(&Value::str("0")));
    }

    #[test]
    fn holes_stay_while_an_iterator_lives() {
        let map = Arc::new(Shared::new(Object::new_collection(false)));
        for i in 0..20 {
            map.borrow()
                .collection_mut()
                .unwrap()
                .set(Value::Number(f64::from(i)), Value::Null);
        }
        let iterator = iterator(&map, Kind::Keys);
        assert_eq!(numbers(&[step(&iterator).unwrap()]), [0.0]);
        for i in 0..19 {
            map.borrow()
                .collection_mut()
                .unwrap()
                .delete(&Value::Number(f64::from(i)));
        }
        map.borrow()
            .collection_mut()
            .unwrap()
            .set(Value::str("late"), Value::Null);
        let rest: Vec<Value> = std::iter::from_fn(|| step(&iterator)).collect();
        assert_eq!(rest.len(), 2);
        assert!(step(&iterator).is_none());
        drop(iterator);
        map.borrow()
            .collection_mut()
            .unwrap()
            .delete(&Value::Number(19.0));
        assert_eq!(map.borrow().collection().unwrap().entries.len(), 1);
    }
}
