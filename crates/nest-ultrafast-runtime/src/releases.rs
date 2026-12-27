//! The installed Nest's releases (M18): what changed below Nest core 12.5.0 in a form the
//! subset reaches, as one switch each, computed by the build from the installed
//! packages (`frontend/lib/versions.mjs` `MODELLED_IN`, `releasesOf`). The runtime never
//! reads a version: code that answers differently under an older release asks [`get`]
//! (`releases::get().uuid_all`) and answers as that release does.
//!
//! The engine sets the record at startup from the LIR (`Bootstrap::releases`), and the
//! native `main()` the translator writes sets the same record first thing. Unit tests do
//! not set it (it is process-wide); [`with`] scopes a record to the calling thread.

use std::{cell::Cell, sync::OnceLock};

/// One switch per difference, `true` when the installed package has the change (the
/// release named, or later). [`Default`] and [`Releases::LATEST`]: every switch `true`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Releases {
    /// R1, `@nestjs/platform-express` 12.0.2: Nest's 404 handler answers under a global
    /// prefix written without a leading slash (`'api'`); before, Express's HTML 404 does.
    pub prefix_not_found: bool,
    /// R2, `@nestjs/core` and `@nestjs/platform-express` 12.1.3: Nest's 404 handler answers
    /// on the excluded paths of the global prefix; before, Express's HTML 404 does.
    pub excluded_not_found: bool,
    /// R3, `@nestjs/common` 12.0.2: the built-in `HttpException` subclasses put `errorCode`
    /// of their options in the body; before, they leave it out.
    pub builtin_error_code: bool,
    /// R4, `@nestjs/common` 12.0.2: `ParseUUIDPipe` `version: '3'` requires the RFC variant
    /// `[89AB]`; before, any variant.
    pub uuid_v3_variant: bool,
    /// R4, `@nestjs/common` 12.0.3: `ParseUUIDPipe` `'all'` (the default) is a v1-v8 UUID
    /// with the RFC variant, or the nil or max UUID; before, any 8-4-4-4-12 hexadecimal
    /// string.
    pub uuid_all: bool,
    /// R5-R7, `@nestjs/common` 12.1.1: `ConsoleLogger` writes `fatal` to stderr with its
    /// stack read, `NEST_LOG_LEVEL` sets the default levels, and a `Logger` follows levels
    /// set after its first use; before, `fatal` goes to stdout like `log`, `NEST_LOG_LEVEL`
    /// is ignored, and a `Logger` keeps its first levels.
    pub console_logger_1211: bool,
    /// R8, `@nestjs/common` 12.2.0: how `ConsoleLogger.error(message, x)` tells a stack
    /// from a context (one argument first, an `undefined` second argument as a stack, and
    /// another stack pattern).
    pub logger_args: bool,
    /// R9, `@nestjs/common` 12.2.0: `ValidationPipe` strips a body key `constructor` with a
    /// falsy value too; before, it survives.
    ///
    /// U1 rides on it: the same release added `ValidationPipe`'s "Validation failed (object
    /// is expected)" 400 for an array or a primitive given to a DTO with rules
    /// (`hasValidationRules`; before, an all-optional DTO lets `[]` through), so both
    /// answer to one predicate, `@nestjs/common` >= 12.2.0. Give U1 its own switch if
    /// either release ever moves.
    pub strip_falsy_constructor: bool,
    /// R10, express 5.3.0 (`@nestjs/platform-express` 12.2.0 and later): `res.redirect()`
    /// sends an HTML document, `res.send()` formats the Content-Type through content-type
    /// 2, and no Content-Length goes beside a Transfer-Encoding; express 5.2.1 sends
    /// `<p>...</p>`, content-type 1.0.5 (`charset` first, throws for types 2.x takes), and
    /// always a Content-Length.
    pub express_53: bool,
    /// R11, `@nestjs/core` 12.4.1: a provider's hierarchy level, which orders the lifecycle
    /// hooks, counts its property-injected dependencies too; before, only its
    /// constructor's.
    pub property_hierarchy: bool,
    /// R12, `@nestjs/core` 12.1.3: a failed `init()` (a throwing hook, a bad or taken port)
    /// flushes the lines `bufferLogs` kept; before, they are lost.
    pub flush_on_init_failure: bool,
    /// R13, `@nestjs/core` 12.1.1: `init()` flushes the buffered lines, so an application
    /// logger that throws while they are replayed makes `app.listen()` reject; before, only
    /// the callback of the server's `listen()` flushed them, and the throw is uncaught
    /// there.
    pub listen_flush: bool,
    /// R3, `@nestjs/core` 12.0.2 (core's exception filter, apart from `@nestjs/common`'s
    /// [`Releases::builtin_error_code`]: overrides can mix them): the body of an
    /// `HttpException` whose response is not an object (`new HttpException('plain', 409,
    /// { errorCode })`) gets `errorCode`; before, only `statusCode` and `message`.
    pub filter_error_code: bool,
    /// U2, `@nestjs/platform-express` 12.1.2: `ExpressAdapter.reply()` takes a Content-Type
    /// set before it for JSON when its media type, lower-cased, starts with
    /// `application/json` or ends with `+json`, and keeps it; before, only when the header
    /// starts with `application/json` as written (any other is replaced, with a warning).
    pub json_content_type: bool,
    /// U2, `@nestjs/platform-express` 12.2.0: `reply()` also warns (and replaces a
    /// Content-Type that is not JSON) for an object body without its own `statusCode`
    /// when the status is 400 or more; before, only for a body whose `statusCode` is.
    pub object_body_warning: bool,
    /// S1, `@nestjs/core` 12.1.3: an event stream (`@Sse()`, M20) sends `Expires: 0`
    /// (before, `Expire: 0`), serializes `data` that is no string in Nest's `map()` (before,
    /// in the stream, where a number or boolean stops it), gives an event without `id` its
    /// id on a copy (before, on the event itself), and commits its headers when the
    /// producer completes without an event (before, the response ends as an empty 200).
    pub sse_message_copy: bool,
    /// S2, `@nestjs/core` 12.2.0: an error after an event stream's headers becomes an
    /// `error` event with an HttpException's message or `Internal server error`, logged by
    /// `RouterResponseController` unless it is an HttpException; before, the message of
    /// any `Error` (the value itself otherwise), and no log line.
    pub sse_error_event: bool,
    /// V1 (M21), `@nestjs/common` 12.1.0: `StandardSchemaValidationPipe` prints a path
    /// segment that is an object (valibot's path items) by its `key`; before, as
    /// `String(segment)` (`[object Object]`).
    pub schema_path_keys: bool,
    /// V2 (M21), `@nestjs/common` 12.5.0: `StandardSchemaValidationPipe` leaves out the
    /// issues past `maxErrorMessagesLength` characters of messages (default 1,000,000)
    /// and ends with `Further validation errors were omitted`; before, every issue.
    pub schema_messages_cut: bool,
    /// V3 (M21), `@nestjs/common` 12.7.0: `StandardSchemaSerializerInterceptor`
    /// serializes an array's items one at a time up to the first that fails, and cuts
    /// the messages of its error like the pipe's default; before, every item at once
    /// (`Promise.all`) and every message.
    pub schema_items_in_turn: bool,
    /// W1 (M22), `@nestjs/platform-express` 12.5.0: `@Render()` gives Express a copy of
    /// the object the handler returned; before, the object itself, on which
    /// `res.render()` leaves `_locals`.
    pub render_copies: bool,
    /// W2 (M22), handlebars 4.7.10: `{{value}}` of an object calls its `toHTML` only when
    /// it is a function; before, any truthy one (a `TypeError` for a string).
    pub to_html_checked: bool,
    /// W3 (M22), hbs 4.4.0: a message of its own for a view's data with a `settings` that
    /// has no views directory; before, the `TypeError` of using it.
    pub view_settings_checked: bool,
    /// C1 (M23), `@nestjs/platform-express` 12.7.0: a response whose head Express writes
    /// once the application shuts down (from before the first hook on) has `Connection:
    /// close` and ends its connection; before, connections stay open until the server
    /// closes.
    pub closes_on_shutdown: bool,
}

impl Releases {
    /// Every switch `true`: the newest releases' behaviour.
    pub const LATEST: Releases = Releases {
        prefix_not_found: true,
        excluded_not_found: true,
        builtin_error_code: true,
        uuid_v3_variant: true,
        uuid_all: true,
        console_logger_1211: true,
        logger_args: true,
        strip_falsy_constructor: true,
        express_53: true,
        property_hierarchy: true,
        flush_on_init_failure: true,
        listen_flush: true,
        filter_error_code: true,
        json_content_type: true,
        object_body_warning: true,
        sse_message_copy: true,
        sse_error_event: true,
        schema_path_keys: true,
        schema_messages_cut: true,
        schema_items_in_turn: true,
        render_copies: true,
        to_html_checked: true,
        view_settings_checked: true,
        closes_on_shutdown: true,
    };
}

impl Default for Releases {
    fn default() -> Self {
        Self::LATEST
    }
}

static RELEASES: OnceLock<Releases> = OnceLock::new();

thread_local! {
    static SCOPED: Cell<Option<Releases>> = const { Cell::new(None) };
}

/// Sets the process's record, before the application starts. Setting it again with
/// another record is a bug: the application would answer as two installs.
pub fn set(releases: Releases) {
    let current = RELEASES.get_or_init(|| releases);
    assert_eq!(
        *current, releases,
        "the releases record is set once per process"
    );
}

/// The installed Nest's releases: a record [`with`] scoped to this thread, else the one
/// set at startup ([`set`]), else [`Releases::LATEST`].
pub fn get() -> Releases {
    SCOPED
        .with(Cell::get)
        .or_else(|| RELEASES.get().copied())
        .unwrap_or(Releases::LATEST)
}

/// Runs `f` with `releases` as [`get`]'s answer on this thread (tests of one release's
/// behaviour; the process-wide record stays as it is).
pub fn with<T>(releases: Releases, f: impl FnOnce() -> T) -> T {
    struct Restore(Option<Releases>);
    impl Drop for Restore {
        fn drop(&mut self) {
            SCOPED.with(|scoped| scoped.set(self.0));
        }
    }
    let _restore = Restore(SCOPED.with(|scoped| scoped.replace(Some(releases))));
    f()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_switch_is_true_unless_set() {
        assert_eq!(get(), Releases::LATEST);
        assert_eq!(Releases::default(), Releases::LATEST);
    }

    #[test]
    fn with_scopes_a_record_to_the_thread() {
        let old = Releases {
            uuid_all: false,
            ..Releases::LATEST
        };
        let inner = with(old, || {
            let nested = with(Releases::LATEST, get);
            assert_eq!(nested, Releases::LATEST);
            // Another thread still sees the process's record.
            let other = std::thread::spawn(get).join().unwrap();
            assert_eq!(other, Releases::LATEST);
            get()
        });
        assert!(!inner.uuid_all);
        assert_eq!(get(), Releases::LATEST);
    }
}
