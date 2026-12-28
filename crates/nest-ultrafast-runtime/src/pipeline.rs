//! Nest's request pipeline around a route handler: guards, interceptors, pipes.
//!
//! [`run`] follows `RouterExecutionContext.create` of `@nestjs/core` 12, written as the
//! same chain of async functions so that the microtask queue runs it in Node's order:
//!
//! 1. the guards (global, then the controller's, then the handler's), one after the
//!    other with the same `ExecutionContext`; a guard's result that is not a boolean
//!    is awaited; a falsy result is `ForbiddenException('Forbidden resource')`;
//! 2. only then the status and the `@Header()` headers (an exception from a guard is
//!    answered without them);
//! 3. the interceptors (global, controller, handler), each subscribed when the one
//!    before it calls `next.handle()` and subscribes ([`js::rx`]);
//! 4. inside the innermost `handle()`: every parameter's value (a custom decorator's
//!    factory runs here), then its pipes (global, controller, handler, then the
//!    parameter's own), all parameters together in one `Promise.all`, in the order
//!    Nest keeps them (the last parameter first);
//! 5. the handler, whose result travels back out through the interceptors' operators.

use std::sync::{Arc, Mutex, PoisonError};

use crate::{
    Outcome,
    exception::Thrown,
    js::{
        self, JsString, Object, Value,
        promise::{self, Promise},
        rx::{self, Observable},
    },
    request::Request,
    validation::Dto,
};

/// Metadata set on a controller class or a handler by `SetMetadata()` or a decorator
/// made with `Reflector.createDecorator()`. Keys are strings for `SetMetadata` and
/// `decorator:<name>` for a created decorator (whose real key is random); the first
/// entry of a key wins, as the topmost decorator does in Nest (decorators apply bottom
/// up and later ones overwrite).
#[derive(Debug, Default)]
pub struct Metadata(Vec<(&'static str, Value)>);

impl Metadata {
    pub fn new(entries: Vec<(&'static str, Value)>) -> Self {
        Metadata(entries)
    }

    /// `Reflect.getMetadata(key, target)`
    pub fn get(&self, key: &str) -> Value {
        self.0
            .iter()
            .find(|(k, _)| *k == key)
            .map_or(Value::Undefined, |(_, v)| v.clone())
    }
}

/// The handler a route runs and the class it belongs to: what
/// `context.getClass()` and `context.getHandler()` stand for.
#[derive(Debug)]
pub struct RouteInfo {
    pub class_name: &'static str,
    pub handler_name: &'static str,
    pub class_metadata: Metadata,
    pub handler_metadata: Metadata,
}

/// `context.getHandler()` or `context.getClass()`, as a `Reflector` target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Handler,
    Class,
}

/// Which `Reflector` method.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reflect {
    Get,
    GetAllAndOverride,
    GetAllAndMerge,
}

/// The `ExecutionContext` guards and interceptors get, and the `ArgumentsHost` of a
/// gateway's exception filters.
pub struct ExecutionContext {
    host: Host,
    route: Arc<RouteInfo>,
}

/// The response of `context.getArgs()`, of which only its status can be read.
fn response_property(object: &js::node::Opaque, name: &str) -> Option<Outcome> {
    Some(match object.state::<Request>() {
        Some(request) if name == "statusCode" => {
            Ok(Value::Number(f64::from(request.status_code())))
        }
        _ => Err(Thrown::unsupported(format!(
            "`{name}` of the response of `context.getArgs()`"
        ))),
    })
}

/// The arguments of what runs (`context.getArgs()`).
enum Host {
    Http(Arc<Request>),
    Ws(Message),
}

/// The arguments of a gateway's message handler or hook ([`crate::gateway`]): what
/// `context.switchToWs()` reads.
#[derive(Clone)]
pub struct Message {
    pub client: Value,
    pub data: Value,
    /// What the adapter passes behind them: Socket.IO's acknowledgement (a function, or
    /// `undefined`), or with `ws` the event. Nothing around a hook.
    pub extra: Option<Value>,
    /// What `@SubscribeMessage()` was given, or the hook's name.
    pub pattern: Value,
}

impl ExecutionContext {
    pub fn new(request: Arc<Request>, route: Arc<RouteInfo>) -> Self {
        ExecutionContext {
            host: Host::Http(request),
            route,
        }
    }

    /// The context of a message (`context.getType()` is `'ws'`).
    pub fn ws(message: Message, route: Arc<RouteInfo>) -> Self {
        ExecutionContext {
            host: Host::Ws(message),
            route,
        }
    }

    /// `context.getType()`
    pub fn kind(&self) -> Value {
        Value::str(match self.host {
            Host::Http(_) => "http",
            Host::Ws(_) => "ws",
        })
    }

    /// `context.switchToWs()`: the message. On a route, `getClient()` is `req`, `getData()`
    /// `res`, and `getPattern()`, the last argument, `next`, which is not reproduced.
    pub fn message(&self) -> Result<Message, Thrown> {
        match &self.host {
            Host::Ws(message) => Ok(message.clone()),
            Host::Http(_) => Err(Thrown::unsupported(
                "`context.switchToWs()` around an HTTP route".to_owned(),
            )),
        }
    }

    /// `context.getArgs()`: the request, the response and `next`, or the client, the
    /// data, what the adapter passes behind them, and the pattern.
    pub fn args(&self) -> Value {
        Value::array(match &self.host {
            Host::Http(request) => vec![
                self.request(),
                js::node::open_value(
                    "response (`context.getArgs()`)",
                    Arc::clone(request) as Arc<dyn std::any::Any + Send + Sync>,
                    response_property,
                ),
                Value::function(js::Function::new(|_| {
                    Err(Thrown::unsupported(
                        "calling the `next` of `context.getArgs()`".to_owned(),
                    ))
                })),
            ],
            Host::Ws(message) => {
                let Message {
                    client,
                    data,
                    extra,
                    pattern,
                } = message.clone();
                let args = [Some(client), Some(data), extra, Some(pattern)];
                args.into_iter().flatten().collect()
            }
        })
    }

    /// `context.switchToHttp().getRequest()`
    pub fn request(&self) -> Value {
        match &self.host {
            Host::Http(request) => request.js_object(),
            // The first argument, whatever it is.
            Host::Ws(message) => message.client.clone(),
        }
    }

    /// `context.switchToHttp().getResponse()`: the object of `@Res()`.
    pub fn response(&self) -> Value {
        match &self.host {
            Host::Http(request) => crate::response::object(Arc::clone(request)),
            Host::Ws(message) => message.data.clone(),
        }
    }

    /// `context.switchToHttp().getResponse().statusCode`
    pub fn status_code(&self) -> Outcome {
        match &self.host {
            Host::Http(request) => Ok(Value::Number(f64::from(request.status_code()))),
            Host::Ws(message) => js::get(&message.data, "statusCode"),
        }
    }

    /// The request, as the route params factory reads it. A package's enhancer that needs
    /// one is refused on gateways by the build.
    pub fn http_request(&self) -> &Request {
        match &self.host {
            Host::Http(request) => request,
            Host::Ws(_) => unreachable!("the build refuses what needs a request on a gateway"),
        }
    }

    /// `httpAdapter.setHeader(context.switchToHttp().getResponse(), name, value)`
    pub fn set_response_header(&self, name: &str, value: &str) {
        self.http_request().set_response_header(name, value);
    }

    /// `context.getClass().name` or `context.getHandler().name`
    pub fn name(&self, target: Target) -> Value {
        Value::str(match target {
            Target::Class => self.route.class_name,
            Target::Handler => self.route.handler_name,
        })
    }

    fn metadata(&self, target: Target) -> &Metadata {
        match target {
            Target::Class => &self.route.class_metadata,
            Target::Handler => &self.route.handler_metadata,
        }
    }

    /// `reflector.get(key, target)`, `reflector.getAllAndOverride(key, targets)` or
    /// `reflector.getAllAndMerge(key, targets)` (`Reflector` of `@nestjs/core` 12).
    pub fn reflect(&self, method: Reflect, key: &str, targets: &[Target]) -> Result<Value, Thrown> {
        let values = targets.iter().map(|&t| self.metadata(t).get(key));
        match method {
            Reflect::Get | Reflect::GetAllAndOverride => Ok(values
                .into_iter()
                .find(|v| !matches!(v, Value::Undefined))
                .unwrap_or(Value::Undefined)),
            Reflect::GetAllAndMerge => {
                let collection: Vec<Value> =
                    values.filter(|v| !matches!(v, Value::Undefined)).collect();
                if collection.len() == 1 && collection[0].is_object() {
                    return Ok(collection[0].clone());
                }
                if collection.len() <= 1 {
                    return Ok(Value::array(collection));
                }
                let mut items = collection.into_iter();
                let mut merged = items.next().expect("two or more");
                for b in items {
                    merged = match &merged {
                        // `a.concat(b)`
                        Value::Array(a) => concat(a.borrow().clone(), &b),
                        // `{ ...a, ...b }`
                        Value::Object(_) if matches!(b, Value::Object(_)) => {
                            let mut object = Object::new();
                            js::spread_into(&mut object, &merged);
                            js::spread_into(&mut object, &b);
                            Value::from_object(object)
                        }
                        Value::Promise(_) | Value::Observable(_) => {
                            return Err(Thrown::unsupported("merging this metadata".to_owned()));
                        }
                        // `[a].concat(b)`
                        _ => concat(vec![merged.clone()], &b),
                    };
                }
                Ok(merged)
            }
        }
    }
}

/// `array.concat(b)`: an array is spread, anything else appended.
fn concat(mut items: Vec<Value>, b: &Value) -> Value {
    match b {
        Value::Array(more) => items.extend(more.borrow().iter().cloned()),
        other => items.push(other.clone()),
    }
    Value::array(items)
}

/// `guard.canActivate(context)`
pub type Guard = Arc<dyn Fn(&Arc<ExecutionContext>) -> Outcome + Send + Sync>;
/// `interceptor.intercept(context, next)`
pub type Interceptor = Arc<dyn Fn(&Arc<ExecutionContext>, CallHandler) -> Outcome + Send + Sync>;
/// `pipe.transform(value, metadata)`
pub type Pipe = Arc<dyn Fn(Value, &ArgumentMetadata) -> Outcome + Send + Sync>;

pub fn guard(f: impl Fn(&Arc<ExecutionContext>) -> Outcome + Send + Sync + 'static) -> Guard {
    Arc::new(f)
}

pub fn interceptor(
    f: impl Fn(&Arc<ExecutionContext>, CallHandler) -> Outcome + Send + Sync + 'static,
) -> Interceptor {
    Arc::new(f)
}

pub fn pipe(f: impl Fn(Value, &ArgumentMetadata) -> Outcome + Send + Sync + 'static) -> Pipe {
    Arc::new(f)
}

/// One of Nest's parse pipes (`ParseIntPipe`, ...) with its options: an async
/// `transform`.
pub fn parse_pipe(parse: impl Fn(Value) -> Outcome + Send + Sync + 'static) -> Pipe {
    let parse = Arc::new(parse);
    Arc::new(move |value, _| {
        let parse = Arc::clone(&parse);
        Ok(js::async_fn(async move { parse(value) }))
    })
}

/// The `next` of an interceptor.
#[derive(Clone)]
pub struct CallHandler(Arc<dyn Fn() -> Value + Send + Sync>);

impl CallHandler {
    pub(crate) fn new(handle: impl Fn() -> Value + Send + Sync + 'static) -> Self {
        CallHandler(Arc::new(handle))
    }

    /// `next.handle()`: an Observable of the rest of the chain.
    pub fn handle(&self) -> Value {
        (self.0)()
    }
}

/// `RouteParamtypes`: what a parameter decorator reads, or `Custom` for a decorator
/// made with `createParamDecorator()`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParamType {
    Body,
    Query,
    Param,
    Headers,
    Custom,
    /// `WsParamtype` of a gateway's message handler.
    Socket,
    Payload,
    Acknowledgement,
}

impl ParamType {
    /// `metadata.type`, as `ParamsTokenFactory` names it.
    pub fn token(self) -> &'static str {
        match self {
            // `@MessageBody()` is `RouteParamtypes.BODY`, too.
            ParamType::Body | ParamType::Payload => "body",
            ParamType::Query => "query",
            ParamType::Param => "param",
            ParamType::Headers => "headers",
            ParamType::Custom | ParamType::Socket | ParamType::Acknowledgement => "custom",
        }
    }
}

/// `design:paramtypes` of a handler parameter: what `metadata.metatype` is.
#[derive(Clone, Debug)]
pub enum Metatype {
    Undefined,
    /// A global constructor: `String`, `Number`, `Object` (an interface), ...
    Global(&'static str),
    /// A class of the application, with its class-validator rules.
    Class(Arc<Dto>),
}

/// `ArgumentMetadata`
#[derive(Clone, Debug)]
pub struct ArgumentMetadata {
    pub param_type: ParamType,
    pub data: Option<&'static str>,
    pub metatype: Metatype,
    /// The `schema` option of the decorator (`@Body({ schema })`, M21), which
    /// `StandardSchemaValidationPipe` validates with.
    pub schema: Option<Arc<crate::standard_schema::Schema>>,
}

impl ArgumentMetadata {
    /// The object a user pipe's `transform(value, metadata)` gets: a new one for each
    /// pipe, with these keys whether they have a value or not.
    pub fn to_js(&self) -> Value {
        let data = self.data.map_or(Value::Undefined, Value::str);
        let metatype = match &self.metatype {
            Metatype::Undefined => Value::Undefined,
            Metatype::Global(name) => js::node::class_value(name, None),
            Metatype::Class(dto) => js::node::class_value(dto.name, Some(dto.printed)),
        };
        let schema = self.schema.as_ref().map_or(Value::Undefined, |schema| {
            js::node::opaque_value("schema of a parameter decorator", Arc::clone(schema) as _)
        });
        Value::object(vec![
            ("metatype", metatype),
            ("type", Value::str(self.param_type.token())),
            ("data", data),
            ("schema", schema),
        ])
    }
}

/// The route params factory: a read of the request.
pub type RequestRead = Box<dyn Fn(&Request) -> Value + Send + Sync>;

/// `factory(data, ctx)` of a decorator made with `createParamDecorator()`, with the
/// `ExecutionContext` of the request (`data` is part of the function). It may throw.
pub type ParamFactory = Box<dyn Fn(&Arc<ExecutionContext>) -> Outcome + Send + Sync>;

/// How Nest reads a parameter's value.
pub enum Extract {
    Request(RequestRead),
    Custom(ParamFactory),
    /// `@Res()`: the response object ([`crate::response`]).
    Response,
    /// `@ConnectedSocket()`
    Socket,
    /// `@MessageBody()`, or a property of it.
    Payload(Option<&'static str>),
    /// `@Ack()` (Socket.IO), or the third argument of a message handler without parameter
    /// decorators ([`Message::extra`]).
    Acknowledgement,
}

impl Extract {
    /// The parameter's value; an error is what its factory threw.
    pub(crate) fn read(&self, context: &Arc<ExecutionContext>) -> Outcome {
        Ok(match self {
            Extract::Request(read) => read(context.http_request()),
            // `(...args) => factory(data, contextFactory(args))`: a context of the same
            // arguments, class and handler.
            Extract::Custom(factory) => return factory(context),
            Extract::Response => context.response(),
            Extract::Socket => context.message()?.client,
            Extract::Payload(None) => context.message()?.data,
            Extract::Payload(Some(key)) => payload_property(&context.message()?.data, key),
            // `args.find((arg) => isFunction(arg))`
            Extract::Acknowledgement => match context.message()?.extra {
                Some(extra) if extra.as_function().is_some() => extra,
                _ => Value::Undefined,
            },
        })
    }
}

/// `getPayloadProperty()` of `@nestjs/websockets`: of an array or a primitive only an own
/// property.
fn payload_property(payload: &Value, key: &str) -> Value {
    let own = match payload {
        Value::Object(_) => true,
        Value::Array(items) => {
            key == "length"
                || JsString::from(key)
                    .array_index()
                    .is_some_and(|index| (index as usize) < items.borrow().len())
        }
        Value::String(text) => {
            key == "length"
                || JsString::from(key)
                    .array_index()
                    .is_some_and(|index| (index as usize) < text.units().len())
        }
        _ => false,
    };
    if !own {
        return Value::Undefined;
    }
    js::get(payload, key).unwrap_or(Value::Undefined)
}

/// A handler parameter: how to read it, and its pipes.
pub struct ParamSpec {
    /// The position in the handler's argument list.
    pub index: usize,
    pub extract: Extract,
    pub metadata: ArgumentMetadata,
    /// Global, controller and handler pipes, then the parameter's own. Empty for a
    /// parameter that is not pipeable (`@Headers()`).
    pub pipes: Vec<Pipe>,
}

/// A route handler with everything Nest runs around it.
pub struct Handler {
    pub route: Arc<RouteInfo>,
    pub guards: Vec<Guard>,
    pub interceptors: Vec<Interceptor>,
    /// In the order of Nest's `ROUTE_ARGS_METADATA` keys: the last parameter first.
    pub params: Vec<ParamSpec>,
    /// The number of handler arguments.
    pub arity: usize,
    /// `callback.apply(instance, args)`
    pub call: Box<dyn Fn(Vec<Value>) -> Outcome + Send + Sync>,
}

fn forbidden() -> Thrown {
    Thrown::builtin(403, "Forbidden", &[Value::str("Forbidden resource")])
}

/// The route handler Nest registers with Express, called for one request: a promise
/// of the value to send.
pub fn run(handler: &Arc<Handler>, request: &Arc<Request>) -> Outcome {
    let (handler, request) = (Arc::clone(handler), Arc::clone(request));
    if !handler.guards.is_empty() {
        request.hold_route_headers();
    }
    Ok(js::async_fn(async move {
        let context = Arc::new(ExecutionContext::new(
            Arc::clone(&request),
            Arc::clone(&handler.route),
        ));
        if !handler.guards.is_empty() {
            // `fnCanActivate && (await fnCanActivate([req, res, next]))`
            js::await_value(can_activate(&handler, &context)).await?;
            request.release_route_headers();
        }
        let next = {
            let (handler, context) = (Arc::clone(&handler), Arc::clone(&context));
            Arc::new(move || call_handler(&handler, &context))
        };
        // `await this.interceptorsConsumer.intercept(...)`
        let result = js::await_value(intercept(&handler, &context, next)).await?;
        // `transformToResult`: `lastValueFrom` of an Observable; an `@Sse()` handler's
        // Observable (the only place the frontend lets a stream be returned) goes to
        // the event stream as it is.
        match result {
            Value::Observable(observable) if observable.stream().is_none() => {
                js::await_value(Value::Promise(observable.subscribe())).await
            }
            value => Ok(value),
        }
    }))
}

/// `canActivateFn`: an async function around `GuardsConsumer.tryActivate`.
fn can_activate(handler: &Arc<Handler>, context: &Arc<ExecutionContext>) -> Value {
    let (handler, context) = (Arc::clone(handler), Arc::clone(context));
    js::async_fn(async move {
        let allowed = js::await_value(try_activate(&handler, &context)).await?;
        if !allowed.truthy() {
            return Err(forbidden());
        }
        Ok(Value::Undefined)
    })
}

/// `GuardsConsumer.tryActivate`
pub(crate) fn try_activate(handler: &Arc<Handler>, context: &Arc<ExecutionContext>) -> Value {
    let (handler, context) = (Arc::clone(handler), Arc::clone(context));
    js::async_fn(async move {
        for guard in &handler.guards {
            let result = guard(&context)?;
            if let Value::Bool(allowed) = result {
                if !allowed {
                    return Ok(Value::Bool(false));
                }
                continue;
            }
            // `await this.pickResult(result)`: an async function that awaits it.
            let picked = js::async_fn(async move { js::await_value(result).await });
            if !js::await_value(picked).await?.truthy() {
                return Ok(Value::Bool(false));
            }
        }
        Ok(Value::Bool(true))
    })
}

type Next = Arc<dyn Fn() -> Value + Send + Sync>;

/// `InterceptorsConsumer.intercept`: an async function that returns `next()` without
/// interceptors, else an Observable of the chain.
fn intercept(handler: &Arc<Handler>, context: &Arc<ExecutionContext>, next: Next) -> Value {
    let (handler, context) = (Arc::clone(handler), Arc::clone(context));
    js::async_fn(async move {
        if handler.interceptors.is_empty() {
            return Ok(next());
        }
        Ok(Observable::value(move || {
            subscribe_level(&handler, &context, &next, 0)
        }))
    })
}

/// Subscribes one level of the chain: interceptor `i`, or the handler behind the last
/// one. Returns a promise of the value the level emits.
fn subscribe_level(
    handler: &Arc<Handler>,
    context: &Arc<ExecutionContext>,
    next: &Next,
    i: usize,
) -> Value {
    if i >= handler.interceptors.len() {
        return transform_deferred(next);
    }
    let call_handler = {
        let (handler, context, next) = (Arc::clone(handler), Arc::clone(context), Arc::clone(next));
        CallHandler(Arc::new(move || {
            let (handler, context, next) = (
                Arc::clone(&handler),
                Arc::clone(&context),
                Arc::clone(&next),
            );
            Observable::value(move || subscribe_level(&handler, &context, &next, i + 1))
        }))
    };
    match (handler.interceptors[i])(context, call_handler) {
        Err(thrown) => Value::Promise(Promise::settled(Err(thrown))),
        Ok(Value::Observable(observable)) => Value::Promise(observable.subscribe()),
        // `from(Promise.resolve(result)).pipe(mergeAll())`
        Ok(other) => {
            let resolved = promise::to_promise(other);
            let flattened = Promise::pending();
            let settle = Arc::clone(&flattened);
            resolved.then(move |settled| match settled {
                Ok(Value::Observable(observable)) => {
                    observable
                        .subscribe()
                        .then(move |inner| settle.settle(inner));
                }
                Ok(value) => settle.settle(Err(rx::invalid_stream(&value))),
                Err(thrown) => settle.settle(Err(thrown)),
            });
            Value::Promise(flattened)
        }
    }
}

/// `transformDeferred(next)`: calls `next()` at once and emits what its promise
/// resolves to (subscribing to an Observable the handler returned).
fn transform_deferred(next: &Next) -> Value {
    let next_promise = promise::to_promise(next());
    let result = Promise::pending();
    let settle = Arc::clone(&result);
    next_promise.then(move |settled| match settled {
        Ok(Value::Observable(observable)) => {
            observable
                .subscribe()
                .then(move |inner| settle.settle(inner));
        }
        other => settle.settle(other),
    });
    Value::Promise(result)
}

/// `handler(args, req, res, next)`: an async function that applies the pipes and calls
/// the route handler.
fn call_handler(handler: &Arc<Handler>, context: &Arc<ExecutionContext>) -> Value {
    let (handler, context) = (Arc::clone(handler), Arc::clone(context));
    js::async_fn(async move {
        let args = Arc::new(Mutex::new(vec![Value::Undefined; handler.arity]));
        // `fnApplyPipes(args, req, res, next)`: a value no pipe runs on is set at once;
        // the others, and an extractor that throws (`Promise.reject(err)`), go through
        // one `Promise.all()`.
        let mut pending = Vec::new();
        for (position, param) in handler.params.iter().enumerate() {
            let value = match param.extract.read(&context) {
                Ok(value) => value,
                Err(thrown) => {
                    pending.push(Value::Promise(Promise::settled(Err(thrown))));
                    continue;
                }
            };
            if param.pipes.is_empty() {
                lock(&args)[param.index] = value;
            } else {
                pending.push(apply_param(&handler, position, value, &args));
            }
        }
        if !pending.is_empty() {
            js::await_value(js::promise_all(&Value::array(pending))).await?;
        }
        let args = std::mem::take(&mut *lock(&args));
        (handler.call)(args)
    })
}

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `applyPipes(args, param, value)`: `args[index] = await getParamValue(...)`.
pub(crate) fn apply_param(
    handler: &Arc<Handler>,
    position: usize,
    value: Value,
    args: &Arc<Mutex<Vec<Value>>>,
) -> Value {
    let (handler, args) = (Arc::clone(handler), Arc::clone(args));
    js::async_fn(async move {
        // `getParamValue` (async) returns `pipesConsumer.apply(...)` (async), which
        // returns `applyPipes(...)` (async).
        let applied = {
            let handler = Arc::clone(&handler);
            js::async_fn(async move {
                let inner = js::async_fn(async move { Ok(apply_pipes(&handler, position, value)) });
                Ok(inner)
            })
        };
        let value = js::await_value(applied).await?;
        lock(&args)[handler.params[position].index] = value;
        Ok(Value::Undefined)
    })
}

/// `PipesConsumer.applyPipes`: `result = await pipe.transform(result, metadata)` for
/// each pipe.
fn apply_pipes(handler: &Arc<Handler>, position: usize, value: Value) -> Value {
    let handler = Arc::clone(handler);
    js::async_fn(async move {
        let param = &handler.params[position];
        let mut result = value;
        for pipe in &param.pipes {
            let transformed = pipe(result, &param.metadata)?;
            result = js::await_value(transformed).await?;
        }
        Ok(result)
    })
}

/// `request.user`, `request.headers`, ... are plain property reads; `request.query`
/// is Express's getter.
pub use crate::request::{request_path, request_query};

/// `Date.now()`
pub fn date_now() -> Value {
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |d| d.as_millis() as f64);
    Value::Number(millis)
}

/// Builds `rx::map`/`rx::tap`/`rx::filter`/`rx::take` and `pipe` for generated code.
pub use rx::{filter, map, take, tap};

/// `interval(ms)`, `timer(ms)`, `of(...values)`, `from(value)` or `EMPTY` of RxJS
/// (`kind` is the function's name).
pub fn rx_source(kind: &str, args: Vec<Value>) -> Result<Value, Thrown> {
    if kind == "of" {
        return Ok(rx::source(rx::Source::Of(args)));
    }
    let first = args.into_iter().next().unwrap_or(Value::Undefined);
    match kind {
        "interval" => rx::interval(first),
        "timer" => Ok(rx::timer(first)),
        "from" => rx::from(first),
        _ => Ok(rx::source(rx::Source::Empty)),
    }
}

/// `observable.pipe(...)`
pub fn rx_pipe(
    source: &Value,
    callee: &str,
    operators: Vec<rx::Operator>,
) -> Result<Value, Thrown> {
    rx::pipe(source, callee, operators)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Method, Route,
        dispatch::{NotFound, dispatch},
        express::RequestHead,
        js::{JsString, json, push},
        pipes,
    };

    fn request(method: &str, url: &str) -> RequestHead {
        RequestHead {
            method: method.into(),
            original_url: url.into(),
            headers: vec![("x-role".into(), JsString::from("admin"))],
            remote_address: None,
            absolute: None,
        }
    }

    fn body(out: &crate::express::Outgoing) -> &str {
        std::str::from_utf8(&out.body).unwrap()
    }

    fn info() -> Arc<RouteInfo> {
        Arc::new(RouteInfo {
            class_name: "CatsController",
            handler_name: "find",
            class_metadata: Metadata::new(vec![("roles", Value::array(vec![Value::str("user")]))]),
            handler_metadata: Metadata::new(vec![(
                "roles",
                Value::array(vec![Value::str("admin")]),
            )]),
        })
    }

    fn note(log: &Value, text: &str) {
        push(log, "log.push", vec![Value::str(text)]).unwrap();
    }

    /// guard -> interceptor before -> pipe -> handler -> interceptor after, and a
    /// guard that says no is a 403 without the route's headers.
    #[test]
    fn guards_then_interceptors_then_pipes_then_the_handler() {
        let log = Value::array(vec![]);
        let (l1, l2, l3, l4, l5) = (
            log.clone(),
            log.clone(),
            log.clone(),
            log.clone(),
            log.clone(),
        );
        let handler = Handler {
            route: info(),
            guards: vec![guard(move |ctx| {
                note(&l1, "guard");
                let role = js::get(&js::get(&ctx.request(), "headers")?, "x-role")?;
                Ok(Value::Bool(role.strict_equals(&Value::str("admin"))))
            })],
            interceptors: vec![interceptor(move |_, next| {
                note(&l2, "before");
                let l = l3.clone();
                rx_pipe(
                    &next.handle(),
                    "next.handle().pipe",
                    vec![map(move |v, _| {
                        note(&l, "after");
                        Ok(Value::object(vec![("data", v)]))
                    })],
                )
            })],
            params: vec![ParamSpec {
                index: 0,
                extract: Extract::Request(Box::new(|req: &Request| req.param("id"))),
                metadata: ArgumentMetadata {
                    param_type: ParamType::Param,
                    data: Some("id"),
                    metatype: Metatype::Global("Number"),
                    schema: None,
                },
                pipes: vec![
                    parse_pipe(|v| pipes::parse_int(v, pipes::Options::DEFAULT)),
                    {
                        let l = l4.clone();
                        pipe(move |v, m| {
                            note(&l, "pipe");
                            assert_eq!(
                                json::stringify(&m.to_js())
                                    .unwrap()
                                    .unwrap()
                                    .to_string_lossy(),
                                r#"{"type":"param","data":"id"}"#
                            );
                            Ok(v)
                        })
                    },
                ],
            }],
            arity: 1,
            call: Box::new(move |args| {
                note(&l5, "handler");
                Ok(args[0].clone())
            }),
        };
        let routes =
            vec![Route::pipeline(Method::Get, "/cats/:id", 200, handler).header("X-Trace", "on")];
        let out = dispatch(
            &routes,
            &[],
            &NotFound::Nest,
            &request("GET", "/cats/7"),
            b"",
        );
        assert_eq!((out.status, body(&out)), (200, r#"{"data":7}"#));
        assert_eq!(
            json::stringify(&log).unwrap().unwrap().to_string_lossy(),
            r#"["guard","before","pipe","handler","after"]"#
        );
        let out = dispatch(
            &routes,
            &[],
            &NotFound::Nest,
            &request("GET", "/cats/x"),
            b"",
        );
        assert_eq!(out.status, 400);
        assert_eq!(out.header("x-trace"), Some("on"));

        let mut denied = request("GET", "/cats/7");
        denied.headers.clear();
        let out = dispatch(&routes, &[], &NotFound::Nest, &denied, b"");
        assert_eq!(
            (out.status, body(&out)),
            (
                403,
                r#"{"message":"Forbidden resource","error":"Forbidden","statusCode":403}"#
            )
        );
        assert_eq!(out.header("x-trace"), None);
    }

    #[test]
    fn reflector_methods_follow_nest() {
        let route = info();
        let req = Arc::new(Request::new(request("GET", "/"), vec![], Value::Undefined));
        let ctx = ExecutionContext::new(req, route);
        let out = |v: Value| json::stringify(&v).unwrap().map(|s| s.to_string_lossy());
        let both = [Target::Handler, Target::Class];
        assert_eq!(
            out(ctx
                .reflect(Reflect::Get, "roles", &[Target::Class])
                .unwrap()),
            Some(r#"["user"]"#.into())
        );
        assert_eq!(
            out(ctx
                .reflect(Reflect::GetAllAndOverride, "roles", &both)
                .unwrap()),
            Some(r#"["admin"]"#.into())
        );
        assert_eq!(
            out(ctx
                .reflect(Reflect::GetAllAndMerge, "roles", &both)
                .unwrap()),
            Some(r#"["admin","user"]"#.into())
        );
        assert_eq!(
            out(ctx.reflect(Reflect::GetAllAndMerge, "none", &both).unwrap()),
            Some("[]".into())
        );
        assert!(matches!(
            ctx.reflect(Reflect::Get, "none", &both).unwrap(),
            Value::Undefined
        ));
        assert_eq!(
            out(ctx.name(Target::Class)),
            Some(r#""CatsController""#.into())
        );
    }
}
