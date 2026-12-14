//! Nest's logger, as far as the binary writes its lines.
//!
//! The binary does not print Nest's startup log (`[Nest] <pid>  - <date>     LOG
//! [NestFactory] ...`). The lines Nest's `Logger` writes about the running application
//! (an unknown error in the `ExceptionsHandler`, an event listener that threw, a reply
//! whose `Content-Type` is not JSON) are written to stderr as `nest-ultrafast: <LEVEL>
//! [<context>] <message>`, by [`nest`].
//!
//! **Lines written while a request runs.** A package may change those, as
//! `@nestjs/observe` patches `ConsoleLogger` so that every line written inside a
//! request ends with the request's trace id. It does so through one extension point:
//! a [`RequestHook`] (installed with [`set_request_hook`], once the package's module
//! starts) is asked for a [`RequestLog`] when each request arrives. The dispatcher
//! makes that the request's log while it runs the request ([`scope`]): from the body
//! parsers through the handler, its microtasks and the reply, and in every timer
//! callback the request's code schedules (Node's `AsyncLocalStorage` follows a
//! request into its timers the same way). [`nest`] appends the request's
//! [`RequestLog::suffix`]; outside a request (startup, shutdown) there is none. The
//! core names no package.

use std::{
    cell::RefCell,
    sync::{Arc, Mutex, PoisonError},
};

use crate::express::RequestHead;

/// A level of Nest's `LogLevel`, as its `ConsoleLogger` prints it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Log,
    Error,
    Warn,
}

impl Level {
    pub fn as_str(self) -> &'static str {
        match self {
            Level::Log => "LOG",
            Level::Error => "ERROR",
            Level::Warn => "WARN",
        }
    }
}

/// What a package adds to the lines Nest's logger writes while one request runs.
pub trait RequestLog: Send + Sync {
    /// The text appended to each line (`   Trace ID: <id>`).
    fn suffix(&self) -> &str;

    /// A route's handler took the request, and its reply has been made (after Nest's
    /// `ExceptionsHandler` logged an unknown error). `method` is the request's method,
    /// `path` the route's full path as mapped (`/items/:id`, global prefix included).
    fn routed(&self, _method: &str, _path: &str) {}
}

/// Gives each request its [`RequestLog`], when the request arrives.
pub trait RequestHook: Send + Sync {
    fn start(&self, request: &RequestHead) -> Arc<dyn RequestLog>;
}

static HOOK: Mutex<Option<Arc<dyn RequestHook>>> = Mutex::new(None);

thread_local! {
    /// The log of the request whose code this thread runs (with the realm held).
    static CURRENT: RefCell<Option<Arc<dyn RequestLog>>> = const { RefCell::new(None) };
}

/// Installs the hook every later request is given to (replacing an earlier one).
pub fn set_request_hook(hook: Arc<dyn RequestHook>) {
    *HOOK.lock().unwrap_or_else(PoisonError::into_inner) = Some(hook);
}

/// The [`RequestLog`] of a request that just arrived, if a hook is installed.
pub(crate) fn start(request: &RequestHead) -> Option<Arc<dyn RequestLog>> {
    let hook = HOOK.lock().unwrap_or_else(PoisonError::into_inner).clone();
    hook.map(|hook| hook.start(request))
}

/// The log of the request this thread is running, if any.
pub(crate) fn current() -> Option<Arc<dyn RequestLog>> {
    CURRENT.with(|current| current.borrow().clone())
}

/// Runs the code that follows as part of the request whose log is `log` (none: outside
/// any request), until the guard is dropped.
pub(crate) fn scope(log: Option<Arc<dyn RequestLog>>) -> Scope {
    let previous = CURRENT.with(|current| current.replace(log));
    Scope { previous }
}

/// Restores the log that was current before [`scope`].
pub(crate) struct Scope {
    previous: Option<Arc<dyn RequestLog>>,
}

impl Drop for Scope {
    fn drop(&mut self) {
        let previous = self.previous.take();
        CURRENT.with(|current| *current.borrow_mut() = previous);
    }
}

/// One line of Nest's logger (`Logger.error(message)` in context `context`), as the
/// binary writes it: on stderr, ending with the current request's suffix.
pub fn nest(level: Level, context: &str, message: &str) {
    eprintln!("{}", line(level, context, message));
}

/// `Logger.error(message, stack)`: the line, then `stack` on the lines after it.
pub fn nest_with_stack(level: Level, context: &str, message: &str, stack: &str) {
    eprintln!("{}\n{stack}", line(level, context, message));
}

fn line(level: Level, context: &str, message: &str) -> String {
    let suffix = current();
    format!(
        "nest-ultrafast: {} [{context}] {message}{}",
        level.as_str(),
        suffix.as_deref().map_or("", RequestLog::suffix)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Suffix(&'static str);

    impl RequestLog for Suffix {
        fn suffix(&self) -> &str {
            self.0
        }
    }

    #[test]
    fn lines_carry_the_suffix_of_the_current_request_only() {
        assert_eq!(
            line(Level::Error, "ExceptionsHandler", "Error: x"),
            "nest-ultrafast: ERROR [ExceptionsHandler] Error: x"
        );
        {
            let _outer = scope(Some(Arc::new(Suffix("   Trace ID: a"))));
            assert_eq!(
                line(Level::Warn, "C", "m"),
                "nest-ultrafast: WARN [C] m   Trace ID: a"
            );
            {
                let _inner = scope(None);
                assert_eq!(line(Level::Log, "C", "m"), "nest-ultrafast: LOG [C] m");
            }
            assert!(current().is_some());
        }
        assert!(current().is_none());
    }
}
