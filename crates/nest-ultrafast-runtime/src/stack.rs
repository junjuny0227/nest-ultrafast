//! The end of the native stack, as V8 watches it: code that recurses as deep as its input
//! nests ([`check`]) throws `RangeError: Maximum call stack size exceeded` there, where
//! Rust would end the process.
//!
//! What only walks a value (reading JSON, writing it, freeing it) does not recurse at all.
//! The check is for what does: application functions that call themselves, conversions of
//! nested arrays to strings, class-transformer's walk, ... The threads that run JavaScript
//! get [`SIZE`] bytes: in every recursion measured, more levels than V8's stack takes
//! once its code is compiled, so the binary throws where Node has already thrown.

use std::cell::Cell;

use crate::exception::Thrown;

/// The stack of the threads that run JavaScript. Memory a thread does not touch is only
/// reserved. (The engine takes 9 KiB for a method that calls itself in a `map()`
/// callback, which Node 26 was seen to take 13,300 levels of.)
pub const SIZE: usize = 160 << 20;

/// How deep the runtime's own recursive walks of a value go (`String()` of an array,
/// `flat()`, class-transformer, ...): more than V8's stack took in any of them with Node
/// 22, 24 and 26 (at most 8,800 levels), so what Node answers is answered here too.
pub const LEVELS: usize = 10_000;

/// What stays free below [`check`]: for the code of the runtime and of its dependencies
/// that runs without checking.
const RESERVE: usize = 1 << 20;

thread_local! {
    /// The lowest address code may recurse to; 0 until the thread asks.
    static LIMIT: Cell<usize> = const { Cell::new(0) };
}

/// Roughly the stack pointer. Stacks grow down on every supported platform.
fn here() -> usize {
    let marker = 0u8;
    std::hint::black_box(&raw const marker) as usize
}

/// Called first on a thread made with a stack of [`SIZE`].
pub fn sized() {
    LIMIT.set(here().saturating_sub(SIZE - RESERVE));
}

/// The limit of a thread the runtime did not make: the main thread has 8 MiB (Linux,
/// macOS), a thread of Rust's standard library 2 MiB.
fn unsized_limit() -> usize {
    let budget = if std::thread::current().name() == Some("main") {
        6 << 20
    } else {
        1 << 20
    };
    here().saturating_sub(budget).max(1)
}

/// V8's error when its stack is full.
pub fn overflow() -> Thrown {
    Thrown::exact_error("RangeError: Maximum call stack size exceeded")
}

/// Whether the thread's stack has no room for another level.
pub fn full() -> bool {
    LIMIT.with(|limit| {
        if limit.get() == 0 {
            limit.set(unsized_limit());
        }
        here() < limit.get()
    })
}

/// To be called at each level of a recursion whose depth the input decides.
pub fn check() -> Result<(), Thrown> {
    if full() { Err(overflow()) } else { Ok(()) }
}
