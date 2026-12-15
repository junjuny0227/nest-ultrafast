//! `Array.prototype` methods (M12 slice 4), as V8 runs them on the dense arrays a
//! handler builds: every method reads `length` once at its start and each element
//! again right before it uses it, so a callback that changes the array is seen where V8
//! sees it. An index past the current end is a hole: `forEach`, `every`, `reduce`,
//! `flatMap` skip it as V8's `HasProperty` check does, `findLast` reads it as
//! `undefined`. `sort` and `toSorted` are a port of V8's TimSort
//! (`third_party/v8/builtins/array-sort.tq`), so a comparator is called with the same
//! pairs in the same order, and an inconsistent one gives the same result.

use std::sync::Arc;

use super::collections::Callbacks;
use super::string_methods::to_integer;
use super::{JsString, Shared, Value};
use crate::exception::Thrown;

type Items = Arc<Shared<Vec<Value>>>;

fn arg(args: &[Value], index: usize) -> Value {
    args.get(index).cloned().unwrap_or(Value::Undefined)
}

/// `array[k]` if `k` is still an index of the array (`HasProperty`).
fn present(items: &Items, k: usize) -> Option<Value> {
    items.borrow().get(k).cloned()
}

/// `array[k]`: `undefined` past the end.
fn element(items: &Items, k: usize) -> Value {
    present(items, k).unwrap_or(Value::Undefined)
}

/// A relative position (`slice`, `splice`, `fill`): `ToIntegerOrInfinity`, negative
/// counts from `len`, clamped to `0..=len`; `undefined` is `default`.
fn relative(value: &Value, len: usize, default: usize) -> Result<usize, Thrown> {
    if matches!(value, Value::Undefined) {
        return Ok(default);
    }
    let n = to_integer(value)?;
    let len = len as f64;
    Ok(if n < 0.0 {
        (len + n).max(0.0) as usize
    } else {
        n.min(len) as usize
    })
}

/// `SameValueZero` (`includes`): `NaN` equals `NaN`, `-0` equals `+0`.
fn same_value_zero(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x == y || (x.is_nan() && y.is_nan()),
        _ => a.strict_equals(b),
    }
}

fn index(k: usize) -> Value {
    Value::Number(k as f64)
}

/// Runs `Array.prototype[name]` on the array `this`; `None` for a method not ported.
/// `mapped` says whether the call passed its function argument (`callbacks(0, ..)`).
pub fn method(
    name: &str,
    this: &Value,
    items: &Items,
    args: &[Value],
    mapped: bool,
    callbacks: &mut Callbacks<'_>,
) -> Result<Option<Value>, Thrown> {
    let len = items.borrow().len();
    let callback =
        |callbacks: &mut Callbacks<'_>, value: Value, k: usize| -> Result<Value, Thrown> {
            callbacks(0, vec![value, index(k), this.clone()])
        };
    Ok(Some(match name {
        "at" => {
            let n = to_integer(&arg(args, 0))?;
            let k = if n >= 0.0 { n } else { len as f64 + n };
            if k < 0.0 || k >= len as f64 {
                Value::Undefined
            } else {
                element(items, k as usize)
            }
        }
        "concat" => {
            let mut out = items.borrow().clone();
            for item in args {
                match item {
                    Value::Array(other) => {
                        let other = other.borrow().clone();
                        out.extend(other);
                    }
                    other => out.push(other.clone()),
                }
            }
            Value::array(out)
        }
        "fill" => {
            let value = arg(args, 0);
            let start = relative(&arg(args, 1), len, 0)?;
            let end = relative(&arg(args, 2), len, len)?;
            let mut target = items.borrow();
            for k in start..end.min(target.len()) {
                target[k] = value.clone();
            }
            this.clone()
        }
        "flat" => {
            let depth = match arg(args, 0) {
                Value::Undefined => 1.0,
                depth => to_integer(&depth)?.max(0.0),
            };
            let mut out = Vec::new();
            flatten(items, depth, &mut out, 0)?;
            Value::array(out)
        }
        "includes" | "indexOf" => {
            let includes = name == "includes";
            let missing = if includes {
                Value::Bool(false)
            } else {
                Value::Number(-1.0)
            };
            if len == 0 {
                return Ok(Some(missing));
            }
            let n = to_integer(&arg(args, 1))?;
            if n == f64::INFINITY {
                return Ok(Some(missing));
            }
            let start = if n >= 0.0 {
                n as usize
            } else {
                (len as f64 + n).max(0.0) as usize
            };
            let search = arg(args, 0);
            for k in start..len {
                let item = element(items, k);
                if includes && same_value_zero(&item, &search) {
                    return Ok(Some(Value::Bool(true)));
                }
                if !includes && present(items, k).is_some() && item.strict_equals(&search) {
                    return Ok(Some(index(k)));
                }
            }
            missing
        }
        "lastIndexOf" => {
            if len == 0 {
                return Ok(Some(Value::Number(-1.0)));
            }
            let n = if args.len() > 1 {
                to_integer(&args[1])?
            } else {
                len as f64 - 1.0
            };
            let start = if n >= 0.0 {
                n.min(len as f64 - 1.0)
            } else {
                len as f64 + n
            };
            let search = arg(args, 0);
            let mut k = start;
            while k >= 0.0 {
                if present(items, k as usize).is_some_and(|item| item.strict_equals(&search)) {
                    return Ok(Some(Value::Number(k)));
                }
                k -= 1.0;
            }
            Value::Number(-1.0)
        }
        "join" => {
            let separator = match arg(args, 0) {
                Value::Undefined => JsString::from(","),
                separator => separator.to_js_string()?,
            };
            Value::String(super::value::join_array(items, &separator)?)
        }
        "pop" => items.borrow().pop().unwrap_or(Value::Undefined),
        "shift" => {
            let mut target = items.borrow();
            if target.is_empty() {
                Value::Undefined
            } else {
                target.remove(0)
            }
        }
        "unshift" => {
            let mut target = items.borrow();
            target.splice(0..0, args.iter().cloned());
            index(target.len())
        }
        "reverse" => {
            items.borrow().reverse();
            this.clone()
        }
        "toReversed" => {
            let mut out = items.borrow().clone();
            out.reverse();
            Value::array(out)
        }
        "slice" => {
            let start = relative(&arg(args, 0), len, 0)?;
            let end = relative(&arg(args, 1), len, len)?;
            let source = items.borrow();
            let end = end.min(source.len());
            Value::array(if start < end {
                source[start..end].to_vec()
            } else {
                Vec::new()
            })
        }
        "splice" => {
            let start = relative(&arg(args, 0), len, 0)?;
            let delete = match args.len() {
                0 => 0,
                1 => len - start,
                _ => to_integer(&args[1])?.max(0.0).min((len - start) as f64) as usize,
            };
            let inserted: Vec<Value> = args.iter().skip(2).cloned().collect();
            let mut target = items.borrow();
            let removed: Vec<Value> = target.splice(start..start + delete, inserted).collect();
            Value::array(removed)
        }
        "sort" => {
            if len < 2 {
                return Ok(Some(this.clone()));
            }
            let snapshot: Vec<Value> = items.borrow().clone();
            let sorted = sorted(snapshot, true, mapped, callbacks)?;
            // Written back in order: an array the comparator shortened grows again,
            // elements it appended past the old length stay (V8's generic store).
            let mut target = items.borrow();
            for (k, value) in sorted.into_iter().enumerate() {
                if k < target.len() {
                    target[k] = value;
                } else {
                    target.push(value);
                }
            }
            this.clone()
        }
        "toSorted" => {
            let snapshot: Vec<Value> = items.borrow().clone();
            Value::array(sorted(snapshot, false, mapped, callbacks)?)
        }
        "forEach" => {
            for k in 0..len {
                if let Some(value) = present(items, k) {
                    callback(callbacks, value, k)?;
                }
            }
            Value::Undefined
        }
        "every" => {
            for k in 0..len {
                if let Some(value) = present(items, k)
                    && !callback(callbacks, value, k)?.truthy()
                {
                    return Ok(Some(Value::Bool(false)));
                }
            }
            Value::Bool(true)
        }
        "reduce" | "reduceRight" => {
            let right = name == "reduceRight";
            let order: Vec<usize> = if right {
                (0..len).rev().collect()
            } else {
                (0..len).collect()
            };
            let mut order = order.into_iter();
            let mut accumulator = match args.first() {
                Some(initial) => initial.clone(),
                None => loop {
                    // The first element that is still there.
                    match order.next() {
                        Some(k) => {
                            if let Some(value) = present(items, k) {
                                break value;
                            }
                        }
                        None => {
                            return Err(Thrown::exact_error(
                                "TypeError: Reduce of empty array with no initial value",
                            ));
                        }
                    }
                },
            };
            for k in order {
                if let Some(value) = present(items, k) {
                    accumulator = callbacks(0, vec![accumulator, value, index(k), this.clone()])?;
                }
            }
            accumulator
        }
        "flatMap" => {
            let mut out = Vec::new();
            for k in 0..len {
                if let Some(value) = present(items, k) {
                    match callback(callbacks, value, k)? {
                        Value::Array(inner) => {
                            let inner = inner.borrow().clone();
                            out.extend(inner);
                        }
                        other => out.push(other),
                    }
                }
            }
            Value::array(out)
        }
        "findLast" | "findLastIndex" => {
            for k in (0..len).rev() {
                let value = element(items, k);
                if callback(callbacks, value.clone(), k)?.truthy() {
                    return Ok(Some(if name == "findLast" { value } else { index(k) }));
                }
            }
            if name == "findLast" {
                Value::Undefined
            } else {
                Value::Number(-1.0)
            }
        }
        _ => return Ok(None),
    }))
}

/// How deep `flat(Infinity)` may recurse before the runtime gives up: V8 throws its
/// stack-overflow `RangeError` at a depth that depends on its stack.
const FLAT_DEPTH: usize = 1_000;

/// `FlattenIntoArray`
fn flatten(items: &Items, depth: f64, out: &mut Vec<Value>, level: usize) -> Result<(), Thrown> {
    if level > FLAT_DEPTH {
        return Err(Thrown::unsupported(format!(
            "`flat()` of arrays nested more than {FLAT_DEPTH} deep (V8 throws a stack overflow somewhere deeper)"
        )));
    }
    let snapshot: Vec<Value> = items.borrow().clone();
    for item in snapshot {
        match &item {
            Value::Array(inner) if depth > 0.0 => flatten(inner, depth - 1.0, out, level + 1)?,
            _ => out.push(item),
        }
    }
    Ok(())
}

/// The elements of `values` in `sort`'s order: `undefined`s last, the others by the
/// comparator (callback 0, `mapped`) or by their strings' UTF-16 units.
fn sorted(
    values: Vec<Value>,
    in_place: bool,
    mapped: bool,
    callbacks: &mut Callbacks<'_>,
) -> Result<Vec<Value>, Thrown> {
    let undefined = values
        .iter()
        .filter(|v| matches!(v, Value::Undefined))
        .count();
    let work: Vec<Value> = values
        .into_iter()
        .filter(|v| !matches!(v, Value::Undefined))
        .collect();
    let mut compare = |x: &Value, y: &Value| -> Result<f64, Thrown> {
        if mapped {
            // `ToNumber(comparefn(x, y))`, `NaN` as `+0`.
            let order = callbacks(0, vec![x.clone(), y.clone()])?.to_number()?;
            Ok(if order.is_nan() { 0.0 } else { order })
        } else {
            let (x, y) = (x.to_js_string()?, y.to_js_string()?);
            Ok(match x.units().cmp(y.units()) {
                std::cmp::Ordering::Less => -1.0,
                std::cmp::Ordering::Equal => 0.0,
                std::cmp::Ordering::Greater => 1.0,
            })
        }
    };
    // `toSorted` (`!in_place`) always runs TimSort; `sort` sorts fewer than 8 elements
    // by binary insertion alone (array-to-sorted.tq, array-sort.tq).
    let mut out = tim_sort(work, in_place, &mut compare)?;
    out.extend(std::iter::repeat_n(Value::Undefined, undefined));
    Ok(out)
}

/// Sorts `work` as V8's `ArrayTimSort` does (array-sort.tq): with `small` (`sort`),
/// binary insertion sort below 8 elements, else TimSort with galloping.
/// `compare(x, y) < 0` means `x` goes first.
pub fn tim_sort(
    work: Vec<Value>,
    small: bool,
    compare: &mut dyn FnMut(&Value, &Value) -> Result<f64, Thrown>,
) -> Result<Vec<Value>, Thrown> {
    let n = work.len() as isize;
    let mut state = TimSort {
        work,
        temp: Vec::new(),
        runs: Vec::new(),
        min_gallop: MIN_GALLOP_WINS,
        compare,
    };
    if small && n < 8 {
        state.binary_insertion_sort(0, 0, n)?;
    } else {
        state.sort(n)?;
    }
    Ok(state.work)
}

const MIN_GALLOP_WINS: isize = 7;
const TEMP_SIZE: isize = 32;

#[derive(Clone, Copy)]
enum Buffer {
    Work,
    Temp,
}

enum End {
    Succeed,
    Copy,
}

struct TimSort<'a> {
    work: Vec<Value>,
    /// `sortState.tempArray`: reused between merges, at least 32 long, zero-filled
    /// when V8 allocates it.
    temp: Vec<Value>,
    /// Pending runs: (base, length).
    runs: Vec<(isize, isize)>,
    min_gallop: isize,
    compare: &'a mut dyn FnMut(&Value, &Value) -> Result<f64, Thrown>,
}

fn out_of_range() -> Thrown {
    Thrown::unsupported("a `sort` step outside the array (an inconsistent comparator)".to_owned())
}

impl TimSort<'_> {
    fn buffer(&self, buffer: Buffer) -> &Vec<Value> {
        match buffer {
            Buffer::Work => &self.work,
            Buffer::Temp => &self.temp,
        }
    }

    fn at(&self, buffer: Buffer, i: isize) -> Result<Value, Thrown> {
        usize::try_from(i)
            .ok()
            .and_then(|i| self.buffer(buffer).get(i).cloned())
            .ok_or_else(out_of_range)
    }

    fn put(&mut self, buffer: Buffer, i: isize, value: Value) -> Result<(), Thrown> {
        let target = match buffer {
            Buffer::Work => &mut self.work,
            Buffer::Temp => &mut self.temp,
        };
        let slot = usize::try_from(i)
            .ok()
            .and_then(|i| target.get_mut(i))
            .ok_or_else(out_of_range)?;
        *slot = value;
        Ok(())
    }

    /// `Copy(source, srcPos, target, dstPos, length)`: as `memmove`.
    fn copy(
        &mut self,
        source: Buffer,
        from: isize,
        target: Buffer,
        to: isize,
        length: isize,
    ) -> Result<(), Thrown> {
        let mut values = Vec::with_capacity(length.max(0) as usize);
        for i in 0..length {
            values.push(self.at(source, from + i)?);
        }
        for (i, value) in values.into_iter().enumerate() {
            self.put(target, to + i as isize, value)?;
        }
        Ok(())
    }

    fn compare(&mut self, x: &Value, y: &Value) -> Result<f64, Thrown> {
        (self.compare)(x, y)
    }

    fn compare_at(&mut self, x: &Value, buffer: Buffer, i: isize) -> Result<f64, Thrown> {
        let y = self.at(buffer, i)?;
        self.compare(x, &y)
    }

    fn compare_with(&mut self, buffer: Buffer, i: isize, y: &Value) -> Result<f64, Thrown> {
        let x = self.at(buffer, i)?;
        self.compare(&x, y)
    }

    /// `GetTempArray`
    fn temp_for(&mut self, requested: isize) {
        let size = TEMP_SIZE.max(requested);
        if (self.temp.len() as isize) < size {
            self.temp = vec![Value::Number(0.0); size as usize];
        }
    }

    fn binary_insertion_sort(
        &mut self,
        low: isize,
        start: isize,
        high: isize,
    ) -> Result<(), Thrown> {
        let mut start = if low == start { start + 1 } else { start };
        while start < high {
            let mut left = low;
            let mut right = start;
            let pivot = self.at(Buffer::Work, right)?;
            while left < right {
                let mid = left + ((right - left) >> 1);
                let order = self.compare_at(&pivot, Buffer::Work, mid)?;
                if order < 0.0 {
                    right = mid;
                } else {
                    left = mid + 1;
                }
            }
            let mut p = start;
            while p > left {
                let previous = self.at(Buffer::Work, p - 1)?;
                self.put(Buffer::Work, p, previous)?;
                p -= 1;
            }
            self.put(Buffer::Work, left, pivot)?;
            start += 1;
        }
        Ok(())
    }

    fn count_and_make_run(&mut self, low_arg: isize, high: isize) -> Result<isize, Thrown> {
        let low = low_arg + 1;
        if low == high {
            return Ok(1);
        }
        let mut run = 2;
        let element_low = self.at(Buffer::Work, low)?;
        let order = self.compare_at(&element_low, Buffer::Work, low - 1)?;
        let descending = order < 0.0;
        let mut previous = element_low;
        let mut idx = low + 1;
        while idx < high {
            let current = self.at(Buffer::Work, idx)?;
            let order = self.compare(&current, &previous)?;
            if descending {
                if order >= 0.0 {
                    break;
                }
            } else if order < 0.0 {
                break;
            }
            previous = current;
            run += 1;
            idx += 1;
        }
        if descending {
            let (from, to) = (low_arg as usize, (low_arg + run) as usize);
            self.work
                .get_mut(from..to)
                .ok_or_else(out_of_range)?
                .reverse();
        }
        Ok(run)
    }

    fn gallop_left(
        &mut self,
        buffer: Buffer,
        key: &Value,
        base: isize,
        length: isize,
        hint: isize,
    ) -> Result<isize, Thrown> {
        let mut last = 0;
        let mut offset = 1;
        let order = self.compare_with(buffer, base + hint, key)?;
        if order < 0.0 {
            let max = length - hint;
            while offset < max {
                if self.compare_with(buffer, base + hint + offset, key)? >= 0.0 {
                    break;
                }
                last = offset;
                offset = (offset << 1) + 1;
            }
            offset = offset.min(max);
            last += hint;
            offset += hint;
        } else {
            let max = hint + 1;
            while offset < max {
                if self.compare_with(buffer, base + hint - offset, key)? < 0.0 {
                    break;
                }
                last = offset;
                offset = (offset << 1) + 1;
            }
            offset = offset.min(max);
            let tmp = last;
            last = hint - offset;
            offset = hint - tmp;
        }
        last += 1;
        while last < offset {
            let m = last + ((offset - last) >> 1);
            if self.compare_with(buffer, base + m, key)? < 0.0 {
                last = m + 1;
            } else {
                offset = m;
            }
        }
        Ok(offset)
    }

    fn gallop_right(
        &mut self,
        buffer: Buffer,
        key: &Value,
        base: isize,
        length: isize,
        hint: isize,
    ) -> Result<isize, Thrown> {
        let mut last = 0;
        let mut offset = 1;
        let order = self.compare_at(key, buffer, base + hint)?;
        if order < 0.0 {
            let max = hint + 1;
            while offset < max {
                if self.compare_at(key, buffer, base + hint - offset)? >= 0.0 {
                    break;
                }
                last = offset;
                offset = (offset << 1) + 1;
            }
            offset = offset.min(max);
            let tmp = last;
            last = hint - offset;
            offset = hint - tmp;
        } else {
            let max = length - hint;
            while offset < max {
                if self.compare_at(key, buffer, base + hint + offset)? < 0.0 {
                    break;
                }
                last = offset;
                offset = (offset << 1) + 1;
            }
            offset = offset.min(max);
            last += hint;
            offset += hint;
        }
        last += 1;
        while last < offset {
            let m = last + ((offset - last) >> 1);
            if self.compare_at(key, buffer, base + m)? < 0.0 {
                offset = m;
            } else {
                last = m + 1;
            }
        }
        Ok(offset)
    }

    fn merge_at(&mut self, i: usize) -> Result<(), Thrown> {
        let (mut base_a, mut length_a) = self.runs[i];
        let (base_b, mut length_b) = self.runs[i + 1];
        self.runs[i].1 = length_a + length_b;
        self.runs.remove(i + 1);
        let key_right = self.at(Buffer::Work, base_b)?;
        let k = self.gallop_right(Buffer::Work, &key_right, base_a, length_a, 0)?;
        base_a += k;
        length_a -= k;
        if length_a == 0 {
            return Ok(());
        }
        let key_left = self.at(Buffer::Work, base_a + length_a - 1)?;
        length_b = self.gallop_left(Buffer::Work, &key_left, base_b, length_b, length_b - 1)?;
        if length_b == 0 {
            return Ok(());
        }
        if length_a <= length_b {
            self.merge_low(base_a, length_a, base_b, length_b)
        } else {
            self.merge_high(base_a, length_a, base_b, length_b)
        }
    }

    fn merge_low(
        &mut self,
        base_a: isize,
        mut length_a: isize,
        base_b: isize,
        mut length_b: isize,
    ) -> Result<(), Thrown> {
        use Buffer::{Temp, Work};
        self.temp_for(length_a);
        self.copy(Work, base_a, Temp, 0, length_a)?;
        let mut dest = base_a;
        let mut cursor_temp = 0;
        let mut cursor_b = base_b;
        let first = self.at(Work, cursor_b)?;
        self.put(Work, dest, first)?;
        dest += 1;
        cursor_b += 1;
        let end = 'merge: {
            length_b -= 1;
            if length_b == 0 {
                break 'merge End::Succeed;
            }
            if length_a == 1 {
                break 'merge End::Copy;
            }
            let mut min_gallop = self.min_gallop;
            loop {
                let mut wins_a = 0;
                let mut wins_b = 0;
                loop {
                    let b = self.at(Work, cursor_b)?;
                    if self.compare_at(&b, Temp, cursor_temp)? < 0.0 {
                        self.put(Work, dest, b)?;
                        dest += 1;
                        cursor_b += 1;
                        wins_b += 1;
                        length_b -= 1;
                        wins_a = 0;
                        if length_b == 0 {
                            break 'merge End::Succeed;
                        }
                        if wins_b >= min_gallop {
                            break;
                        }
                    } else {
                        let a = self.at(Temp, cursor_temp)?;
                        self.put(Work, dest, a)?;
                        dest += 1;
                        cursor_temp += 1;
                        wins_a += 1;
                        length_a -= 1;
                        wins_b = 0;
                        if length_a == 1 {
                            break 'merge End::Copy;
                        }
                        if wins_a >= min_gallop {
                            break;
                        }
                    }
                }
                min_gallop += 1;
                let mut first = true;
                while wins_a >= MIN_GALLOP_WINS || wins_b >= MIN_GALLOP_WINS || first {
                    first = false;
                    min_gallop = (min_gallop - 1).max(1);
                    self.min_gallop = min_gallop;
                    let key = self.at(Work, cursor_b)?;
                    wins_a = self.gallop_right(Temp, &key, cursor_temp, length_a, 0)?;
                    if wins_a > 0 {
                        self.copy(Temp, cursor_temp, Work, dest, wins_a)?;
                        dest += wins_a;
                        cursor_temp += wins_a;
                        length_a -= wins_a;
                        if length_a == 1 {
                            break 'merge End::Copy;
                        }
                        if length_a == 0 {
                            break 'merge End::Succeed;
                        }
                    }
                    let b = self.at(Work, cursor_b)?;
                    self.put(Work, dest, b)?;
                    dest += 1;
                    cursor_b += 1;
                    length_b -= 1;
                    if length_b == 0 {
                        break 'merge End::Succeed;
                    }
                    let key = self.at(Temp, cursor_temp)?;
                    wins_b = self.gallop_left(Work, &key, cursor_b, length_b, 0)?;
                    if wins_b > 0 {
                        self.copy(Work, cursor_b, Work, dest, wins_b)?;
                        dest += wins_b;
                        cursor_b += wins_b;
                        length_b -= wins_b;
                        if length_b == 0 {
                            break 'merge End::Succeed;
                        }
                    }
                    let a = self.at(Temp, cursor_temp)?;
                    self.put(Work, dest, a)?;
                    dest += 1;
                    cursor_temp += 1;
                    length_a -= 1;
                    if length_a == 1 {
                        break 'merge End::Copy;
                    }
                }
                min_gallop += 1;
                self.min_gallop = min_gallop;
            }
        };
        match end {
            End::Succeed => {
                if length_a > 0 {
                    self.copy(Temp, cursor_temp, Work, dest, length_a)?;
                }
            }
            End::Copy => {
                self.copy(Work, cursor_b, Work, dest, length_b)?;
                let a = self.at(Temp, cursor_temp)?;
                self.put(Work, dest + length_b, a)?;
            }
        }
        Ok(())
    }

    fn merge_high(
        &mut self,
        base_a: isize,
        mut length_a: isize,
        base_b: isize,
        mut length_b: isize,
    ) -> Result<(), Thrown> {
        use Buffer::{Temp, Work};
        self.temp_for(length_b);
        self.copy(Work, base_b, Temp, 0, length_b)?;
        let mut dest = base_b + length_b - 1;
        let mut cursor_temp = length_b - 1;
        let mut cursor_a = base_a + length_a - 1;
        let last = self.at(Work, cursor_a)?;
        self.put(Work, dest, last)?;
        dest -= 1;
        cursor_a -= 1;
        let end = 'merge: {
            length_a -= 1;
            if length_a == 0 {
                break 'merge End::Succeed;
            }
            if length_b == 1 {
                break 'merge End::Copy;
            }
            let mut min_gallop = self.min_gallop;
            loop {
                let mut wins_a = 0;
                let mut wins_b = 0;
                loop {
                    let b = self.at(Temp, cursor_temp)?;
                    if self.compare_at(&b, Work, cursor_a)? < 0.0 {
                        let a = self.at(Work, cursor_a)?;
                        self.put(Work, dest, a)?;
                        dest -= 1;
                        cursor_a -= 1;
                        wins_a += 1;
                        length_a -= 1;
                        wins_b = 0;
                        if length_a == 0 {
                            break 'merge End::Succeed;
                        }
                        if wins_a >= min_gallop {
                            break;
                        }
                    } else {
                        self.put(Work, dest, b)?;
                        dest -= 1;
                        cursor_temp -= 1;
                        wins_b += 1;
                        length_b -= 1;
                        wins_a = 0;
                        if length_b == 1 {
                            break 'merge End::Copy;
                        }
                        if wins_b >= min_gallop {
                            break;
                        }
                    }
                }
                min_gallop += 1;
                let mut first = true;
                while wins_a >= MIN_GALLOP_WINS || wins_b >= MIN_GALLOP_WINS || first {
                    first = false;
                    min_gallop = (min_gallop - 1).max(1);
                    self.min_gallop = min_gallop;
                    let key = self.at(Temp, cursor_temp)?;
                    let k = self.gallop_right(Work, &key, base_a, length_a, length_a - 1)?;
                    wins_a = length_a - k;
                    if wins_a > 0 {
                        dest -= wins_a;
                        cursor_a -= wins_a;
                        self.copy(Work, cursor_a + 1, Work, dest + 1, wins_a)?;
                        length_a -= wins_a;
                        if length_a == 0 {
                            break 'merge End::Succeed;
                        }
                    }
                    let b = self.at(Temp, cursor_temp)?;
                    self.put(Work, dest, b)?;
                    dest -= 1;
                    cursor_temp -= 1;
                    length_b -= 1;
                    if length_b == 1 {
                        break 'merge End::Copy;
                    }
                    let key = self.at(Work, cursor_a)?;
                    let k = self.gallop_left(Temp, &key, 0, length_b, length_b - 1)?;
                    wins_b = length_b - k;
                    if wins_b > 0 {
                        dest -= wins_b;
                        cursor_temp -= wins_b;
                        self.copy(Temp, cursor_temp + 1, Work, dest + 1, wins_b)?;
                        length_b -= wins_b;
                        if length_b == 1 {
                            break 'merge End::Copy;
                        }
                        if length_b == 0 {
                            break 'merge End::Succeed;
                        }
                    }
                    let a = self.at(Work, cursor_a)?;
                    self.put(Work, dest, a)?;
                    dest -= 1;
                    cursor_a -= 1;
                    length_a -= 1;
                    if length_a == 0 {
                        break 'merge End::Succeed;
                    }
                }
                min_gallop += 1;
                self.min_gallop = min_gallop;
            }
        };
        match end {
            End::Succeed => {
                if length_b > 0 {
                    self.copy(Temp, 0, Work, dest - (length_b - 1), length_b)?;
                }
            }
            End::Copy => {
                dest -= length_a;
                cursor_a -= length_a;
                self.copy(Work, cursor_a + 1, Work, dest + 1, length_a)?;
                let b = self.at(Temp, cursor_temp)?;
                self.put(Work, dest, b)?;
            }
        }
        Ok(())
    }

    fn run_length(&self, n: isize) -> isize {
        self.runs[n as usize].1
    }

    /// `RunInvariantEstablished`
    fn invariant(&self, n: isize) -> bool {
        n < 2 || self.run_length(n - 2) > self.run_length(n - 1) + self.run_length(n)
    }

    fn merge_collapse(&mut self) -> Result<(), Thrown> {
        while self.runs.len() > 1 {
            let mut n = self.runs.len() as isize - 2;
            if !self.invariant(n + 1) || !self.invariant(n) {
                if self.run_length(n - 1) < self.run_length(n + 1) {
                    n -= 1;
                }
                self.merge_at(n as usize)?;
            } else if self.run_length(n) <= self.run_length(n + 1) {
                self.merge_at(n as usize)?;
            } else {
                break;
            }
        }
        Ok(())
    }

    fn merge_force_collapse(&mut self) -> Result<(), Thrown> {
        while self.runs.len() > 1 {
            let mut n = self.runs.len() as isize - 2;
            if n > 0 && self.run_length(n - 1) < self.run_length(n + 1) {
                n -= 1;
            }
            self.merge_at(n as usize)?;
        }
        Ok(())
    }

    /// `ArrayTimSortImpl`
    fn sort(&mut self, length: isize) -> Result<(), Thrown> {
        if length < 2 {
            return Ok(());
        }
        let mut remaining = length;
        let mut low = 0;
        let min_run = {
            let (mut n, mut r) = (remaining, 0);
            while n >= 64 {
                r |= n & 1;
                n >>= 1;
            }
            n + r
        };
        while remaining != 0 {
            let mut run = self.count_and_make_run(low, low + remaining)?;
            if run < min_run {
                let forced = min_run.min(remaining);
                self.binary_insertion_sort(low, low + run, low + forced)?;
                run = forced;
            }
            self.runs.push((low, run));
            self.merge_collapse()?;
            low += run;
            remaining -= run;
        }
        self.merge_force_collapse()
    }
}
