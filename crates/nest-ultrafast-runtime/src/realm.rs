//! The realm lock: JavaScript code runs on one thread at a time, as on Node's event loop.
//!
//! Node runs every request's handler on one thread, and a handler whose code is
//! synchronous (everything nest-ultrafast translates, `await` included: it only waits for
//! values that are already there) runs from its first line to the reply without any
//! other request's code in between. Services are shared and stateful, so that is
//! observable: `this.count++` in two concurrent requests never loses an update.
//!
//! nest-ultrafast keeps HTTP parsing, body parsing and routing parallel, and takes this
//! one lock for what Node would run as one uninterrupted piece of JavaScript: the
//! handler, from the pipes to the serialization of its result (`res.json`), and the
//! lifecycle hooks at startup.

use std::sync::{Mutex, MutexGuard, PoisonError};

static REALM: Mutex<()> = Mutex::new(());

/// Holds the realm until the guard is dropped. A panic while holding it (a bug in
/// nest-ultrafast, never a JavaScript exception) does not poison it for later requests.
pub fn enter() -> MutexGuard<'static, ()> {
    REALM.lock().unwrap_or_else(PoisonError::into_inner)
}
