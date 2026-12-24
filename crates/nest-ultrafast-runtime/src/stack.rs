//! The end of the native stack, as V8 watches it: code that recurses as deep as its input
//! nests ([`check`]) throws `RangeError: Maximum call stack size exceeded` there, where
//! Rust would end the process.
//!
//! What only walks a value (reading JSON, writing it, freeing it) does not recurse at all.
//! This is for what does: application functions that call themselves, conversions of
//! nested arrays to strings, class-transformer's walk, ... Near the end of the thread's
//! stack [`room`] continues on a segment of [`SEGMENT`] bytes: with it, every recursion
//! measured has more levels than V8's stack takes once its code is compiled, so the
//! binary throws where Node has already thrown. The segment is given back afterwards;
//! as a part of every thread's stack, its memory would stay in use on each.

use std::cell::Cell;

use crate::exception::Thrown;

/// The stack of the threads that run JavaScript: what a recursion touches of it stays in
/// use on each.
pub const SIZE: usize = 4 << 20;

/// What a deep recursion continues on. (The engine takes 9 KiB for a method that calls
/// itself in a `map()` callback, which Node 26 was seen to take 13,300 levels of.)
const SEGMENT: usize = 128 << 20;

/// How deep the runtime's own recursive walks of a value go (`String()` of an array,
/// `flat()`, class-transformer, ...): more than V8's stack took in any of them with Node
/// 22, 24 and 26 (at most 8,800 levels), so what Node answers is answered here too.
pub const LEVELS: usize = 10_000;

/// What stays free below [`check`]: for the code of the runtime and of its dependencies
/// that runs without checking.
const RESERVE: usize = 1 << 20;

/// How much more than [`RESERVE`] is free where [`room`] goes on to a segment.
const MARGIN: usize = 512 << 10;

thread_local! {
    /// The lowest address code may recurse to; 0 until the thread asks.
    static LIMIT: Cell<usize> = const { Cell::new(0) };
    /// Whether the thread runs on a segment.
    static ON_SEGMENT: Cell<bool> = const { Cell::new(false) };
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

fn limit() -> usize {
    LIMIT.with(|limit| {
        if limit.get() == 0 {
            limit.set(unsized_limit());
        }
        limit.get()
    })
}

/// Whether the thread's stack has no room for another level.
pub fn full() -> bool {
    here() < limit()
}

/// Runs `f`, a level of a recursion that looks at the stack itself ([`check`]), on a
/// segment when the thread's own stack ends soon.
pub fn room<T>(f: impl FnOnce() -> T) -> T {
    if here() >= limit() + MARGIN || ON_SEGMENT.get() {
        return f();
    }
    segment(f)
}

/// Runs `f` on a segment of its own: for code that recurses without a [`check`], as deep
/// as [`LEVELS`] at most.
pub fn segment<T>(f: impl FnOnce() -> T) -> T {
    /// Puts back what was, after a panic too.
    struct Back(usize, bool);
    impl Drop for Back {
        fn drop(&mut self) {
            LIMIT.set(self.0);
            ON_SEGMENT.set(self.1);
        }
    }
    let _back = Back(limit(), ON_SEGMENT.get());
    ON_SEGMENT.set(true);
    stacker::grow(SEGMENT, || {
        LIMIT.set(here().saturating_sub(SEGMENT - RESERVE));
        f()
    })
}

/// To be called at each level of a recursion whose depth the input decides, in [`room`].
pub fn check() -> Result<(), Thrown> {
    if full() { Err(overflow()) } else { Ok(()) }
}
