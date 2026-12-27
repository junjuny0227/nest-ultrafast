//! Runtime for NestJS applications translated by nest-ultrafast.
//!
//! Generated code builds an [`App`] from [`Route`]s and calls [`App::run`]. Everything
//! observable over HTTP follows what a NestJS 12 application on `@nestjs/platform-express`
//! (Express 5) sends, so the two can be compared response by response:
//!
//! - [`di`]: Nest's dependency injection container: modules, providers, visibility,
//!   lifecycle hooks.
//! - [`js`]: JavaScript values and operators, which translated handler bodies run on.
//! - [`realm`]: one thread of JavaScript at a time, as on Node's event loop.
//! - [`env`]: `process.env`, the environment the process started with and what the
//!   application assigned to it since.
//! - [`router`]: Express route matching, literal segments and `:name` parameters;
//!   [`path_pattern`]: the rest of path-to-regexp's syntax, for global prefix exclusions.
//! - [`querystring`], [`body`]: `req.query` and Nest's default JSON/urlencoded parsers.
//! - [`request`]: what `@Param`, `@Query`, `@Body` and `@Headers` read.
//! - [`pipes`]: `ParseIntPipe`, `ParseFloatPipe`, `ParseBoolPipe`, `ParseUUIDPipe`.
//! - [`pipeline`]: guards, interceptors and pipes around a handler, in Nest's order.
//! - [`validation`]: `ValidationPipe` with class-validator's decorators.
//! - [`serializer`]: `ClassSerializerInterceptor` with class-transformer's `instanceToPlain`.
//! - [`standard_schema`]: `StandardSchemaValidationPipe` and
//!   `StandardSchemaSerializerInterceptor` with zod and valibot schemas.
//! - [`exception`]: Nest's `HttpException` bodies and the built-in exception filter.
//! - [`express`]: `res.send` semantics (headers, weak ETag, freshness/304, HEAD).
//! - [`fastify`]: the same for `@nestjs/platform-fastify`: its router, body parsers,
//!   query string, replies and listen addresses.
//! - [`middleware`]: Express layers that modules mount after the routes;
//!   [`packages`]: what official Nest packages do at run time, one module each.
//! - [`ws`]: WebSockets, as `ws` and `@nestjs/platform-ws` run them; [`gateway`]: Nest's
//!   gateways on them.
//! - [`socketio`]: Socket.IO, as `socket.io` and `@nestjs/platform-socket.io` run it.
//! - `server`: the hyper HTTP/1.1 listener; `signal`: `enableShutdownHooks()` signals.

mod app;
pub mod body;
pub mod boot;
pub mod content_type_105;
pub mod cors;
pub mod di;
mod dispatch;
pub mod env;
pub mod exception;
pub mod express;
pub mod fastify;
pub mod gateway;
pub mod io;
pub mod js;
pub mod log;
pub mod middleware;
pub mod packages;
pub mod path_pattern;
mod payload;
pub mod pg;
pub mod pipeline;
pub mod pipes;
pub mod querystring;
pub mod realm;
pub mod releases;
pub mod request;
pub mod response;
pub mod router;
pub mod scope;
pub mod serializer;
mod server;
pub mod settings;
mod signal;
#[cfg(feature = "socketio")]
pub mod socketio;
mod sse;
pub mod stack;
pub mod standard_schema;
pub mod validation;
pub mod views;
mod wire;
pub mod ws;

pub use app::{
    App, Host, Method, Outcome, Port, Route, failed_start, listen_arg, listen_port, on_failed_start,
};
pub use exception::Thrown;
pub use js::Value;
pub use request::Request;
pub use server::force_close_connections;

/// Everything generated code needs, in one import.
pub mod prelude {
    pub use crate::{
        App, Method, Outcome, Port, Request, Route, Thrown, Value,
        di::Role,
        di::{
            self, ClassDef, Code, Container, Dep, Entry, Export, Factory, Field, Graph, Injected,
            Instance, ModuleDef, Provide, ProviderDef, Token,
        },
        exception::{self, Completion},
        gateway,
        js::{self, Object},
        packages::{self, FsPath},
        pipeline::{
            self, ArgumentMetadata, CallHandler, ExecutionContext, Extract, Handler, Metadata,
            Metatype, ParamSpec, ParamType, Reflect, RouteInfo, Target,
        },
        pipes, scope, serializer,
        standard_schema::{self, Schema},
        validation::{self, Dto, Rule},
    };
}
