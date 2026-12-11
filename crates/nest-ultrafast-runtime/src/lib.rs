//! Runtime for NestJS applications translated by nest-ultrafast.
//!
//! Generated code builds an [`App`] from [`Route`]s and calls [`App::run`]. Everything
//! observable over HTTP follows what a NestJS 12 application on `@nestjs/platform-express`
//! (Express 5) sends, so the two can be compared response by response:
//!
//! - [`js`]: JavaScript values and operators with V8's semantics.
//! - [`router`]: Express route matching for literal paths.
//! - [`express`]: `res.send` semantics (headers, weak ETag, freshness/304, HEAD).
//! - [`exception`]: Nest's built-in exception bodies.
//! - [`server`]: the hyper HTTP/1.1 listener.

mod app;
mod dispatch;
pub mod exception;
pub mod express;
pub mod js;
pub mod router;
mod server;

pub use app::{App, Method, Port, Reply, Route};

/// Everything generated code needs, in one import.
pub mod prelude {
    pub use crate::{App, Method, Port, Reply, Route};
}
