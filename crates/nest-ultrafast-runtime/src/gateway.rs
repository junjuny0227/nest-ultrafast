//! Nest's gateways (M24): `@nestjs/websockets`, and the message half of its adapters.
//! `WsAdapter` (`@nestjs/platform-ws`) is in this file, on the connections of
//! [`crate::ws`]; `IoAdapter` (`@nestjs/platform-socket.io`), Nest's default, in `io`, on
//! [`crate::socketio`]. What a message passes between the two ends of an adapter, from
//! [`run`] to [`deliver`], is the same code for both.
//!
//! [`register`] is `SocketModule.register()`: it makes a server for each port and path,
//! gives it to the gateways, and runs `afterInit()`. A message then goes through the same
//! functions as in Nest ([`run`]): `WsProxy`, `WsContextCreator`, the guards, interceptors
//! and pipes, the handler, and back through `pickResult()` and the adapter's `onMessage()`.
//!
//! Each `async` function of Nest is one [`js::async_fn`] here and each `await` one
//! [`js::await_value`], although most of them wait for nothing: a client may send several
//! messages in one packet, all of them start before any promise goes on, and so the number
//! of microtasks a message takes decides which of them is answered first. That number is
//! not written down anywhere. It follows from the chain, whatever the handler, its guards
//! and pipes do in it. Where the chain of an older release differs, a switch of [`Releases`]
//! takes the older way.

#[cfg(feature = "socketio")]
mod io;

use std::{
    collections::{HashMap, VecDeque},
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};

use crate::{
    Outcome,
    exception::{self, Thrown},
    express::RequestHead,
    js::{
        self, Function, JsString, Object, Value,
        buffer::Encoding,
        json,
        node::{self, Opaque},
        promise::{self, Promise},
        rx::{self, Observable, Sink, Subscription},
    },
    log::{self, Level},
    pipeline::{self, CallHandler, ExecutionContext, Handler, Message, lock},
    request::Request,
    ws::{
        self, Batched, Client, CloseError, Control, Data, Endpoint, Listener, On, OwnPort,
        ReadyState, Report, SendOptions, Setup,
    },
};

/// The installed Nest: one switch per difference, `true` when it has the change (the
/// release named, or later).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Releases {
    /// `@nestjs/websockets` 12.6.0: a parameter without a pipe is set at once, and nothing
    /// is awaited when no parameter has one; before, every parameter has a promise.
    pub plain_parameters: bool,
    /// `@nestjs/core` 12.6.0: an interceptor's `next.handle()` subscribes the next level
    /// directly; before, through a promise of its own.
    pub direct_interceptors: bool,
    /// `@nestjs/websockets` 12.6.3: gateways share a server when their paths are the same
    /// to the adapter (`events`, `/events/`); before, when they are written alike.
    pub normalized_paths: bool,
    /// `@nestjs/websockets` 12.7.0: the filters of an Observable that fails get no message
    /// data.
    pub streams_drop_data: bool,
    /// `@nestjs/websockets` 12.7.2: without interceptors nothing stands between the guards
    /// and the handler; with them, the filters get the message data until the handler
    /// returned an Observable of its own.
    pub skips_interceptors: bool,
    /// `@nestjs/platform-ws` 12.7.0: a message that waited for its turn is dropped when its
    /// client is not open any more.
    pub drops_waiting: bool,
    pub ws: ws::Releases,
    /// The application runs on `IoAdapter`; `None`: on `WsAdapter`.
    pub socket_io: Option<SocketIo>,
}

/// The same for what only Socket.IO's adapter runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SocketIo {
    /// socket.io-parser 4.2.8, see `strict_payloads` of [`crate::socketio::Releases`].
    pub strict_payloads: bool,
    /// `@nestjs/platform-socket.io` 12.7.0: gateways whose paths lie under each other on the
    /// application's port are an error at startup.
    pub refuses_nested_paths: bool,
    /// `@nestjs/websockets` 12.6.3: `handleDisconnect()` hears of a client once, also when a
    /// hook disconnects others in the meantime.
    pub remembers_disconnects: bool,
}

impl Releases {
    pub const LATEST: Releases = Releases {
        plain_parameters: true,
        direct_interceptors: true,
        normalized_paths: true,
        streams_drop_data: true,
        skips_interceptors: true,
        drops_waiting: true,
        ws: ws::Releases::LATEST,
        socket_io: None,
    };
}

/// A method of a gateway that the module calls itself, with the gateway's filters.
pub struct Hook {
    pub call: Box<dyn Fn(Vec<Value>) -> Outcome + Send + Sync>,
    /// Those of the class, then those of the method.
    pub filters: Vec<Filter>,
}

/// `catch(exception, host)`
type Catch = Box<dyn Fn(Value, &Arc<ExecutionContext>) -> Outcome + Send + Sync>;
type SetServer = Box<dyn Fn(&Value) -> Result<(), Thrown> + Send + Sync>;
/// The servers of one port, with their gateways' `path`.
type Paths = Vec<(String, Arc<ws::Server>)>;

/// An exception filter (`@UseFilters()`).
pub struct Filter {
    /// The names of the classes in `@Catch()`; empty for any error.
    pub catches: Vec<&'static str>,
    /// `filter.catch(exception, host)`
    pub call: Catch,
}

/// A method with `@SubscribeMessage()`.
pub struct MessageHandler {
    /// The argument of the decorator.
    pub message: Value,
    pub handler: Arc<Handler>,
    /// Those of the class, then those of the method.
    pub filters: Vec<Filter>,
    /// It has a parameter with `@Ack()`: what it returns acknowledges nothing.
    pub acknowledges: bool,
}

/// A class with `@WebSocketGateway(port, options)`.
pub struct Gateway {
    pub name: &'static str,
    /// The arguments of the decorator, as it got them.
    pub port: Value,
    pub options: Value,
    /// Sets the properties with `@WebSocketServer()`.
    pub set_server: SetServer,
    pub after_init: Option<Hook>,
    pub handle_connection: Option<Hook>,
    pub handle_disconnect: Option<Hook>,
    /// In the order of the methods.
    pub handlers: Vec<MessageHandler>,
}

/// `isAcceptingClients`: the application's lifecycle hooks are done.
static ACCEPTING: AtomicBool = AtomicBool::new(false);

/// `SocketModule.acceptClients()`
pub fn accept_clients() {
    ACCEPTING.store(true, Ordering::SeqCst);
}

const ADAPTER: &str = "WsAdapter";
const CONTROLLER: &str = "WebSocketsController";

/// `SocketModule.register()`: the servers of `gateways` (in Nest's order), `afterInit()`,
/// and the lines about the messages. `adapter`: the options of `new WsAdapter(app, options)`
/// or `new IoAdapter(app, options)`. The realm is held.
pub fn register(
    gateways: Vec<Gateway>,
    adapter: &Value,
    releases: Releases,
) -> Result<Setup, Thrown> {
    if let Some(switches) = releases.socket_io {
        #[cfg(feature = "socketio")]
        return io::register(gateways, adapter, releases, switches);
        #[cfg(not(feature = "socketio"))]
        return Err(Thrown::unsupported(format!(
            "Socket.IO in a binary built without it ({switches:?})"
        )));
    }
    let limits = Limits::read(adapter)?;
    let mut servers: Vec<Building> = Vec::new();
    for gateway in gateways {
        let (port, options) = arguments(&gateway);
        let port = port_of(&port, gateway.name)?;
        let written = option(&options, "path");
        let path = match &written {
            Value::String(text) if !text.is_empty() => {
                let text = text.to_string_lossy();
                Some(if releases.normalized_paths {
                    ws::normalize_path(&text)
                } else {
                    text
                })
            }
            _ => None,
        };
        let shared = servers
            .iter()
            .position(|server| server.port == port && server.path == path);
        let at = match shared {
            Some(at) => {
                let server = &servers[at];
                report_dropped(&gateway, &options, port, &written, &server.options);
                at
            }
            None => {
                servers.push(Building::new(port, path, options, limits)?);
                servers.len() - 1
            }
        };
        let server = &mut servers[at];
        connect(&gateway, &server.value)?;
        server.gateways.push(Arc::new(gateway));
    }
    setup(servers, releases)
}

/// `subscribeToServerEvents()`: gives the gateway its server, and prints its messages.
fn connect(gateway: &Gateway, server: &Value) -> Result<(), Thrown> {
    (gateway.set_server)(server)?;
    if let Some(hook) = &gateway.after_init {
        promise::dropped((hook.call)(vec![server.clone()])?);
    }
    for handler in &gateway.handlers {
        let message = name_of(&handler.message);
        let line = format!("{} subscribed to the \"{message}\" message", gateway.name);
        log::nest_own(CONTROLLER, line)?;
    }
    Ok(())
}

/// The message of a handler, as `${message}` writes it.
fn name_of(message: &Value) -> JsString {
    match js::template(&["", ""], std::slice::from_ref(message)) {
        Ok(Value::String(text)) => text,
        _ => JsString::from(""),
    }
}

/// What `WebSocketGateway()` makes of its arguments: `[port, options]`.
fn arguments(gateway: &Gateway) -> (Value, Value) {
    let (port, options) = if gateway.port.is_object() {
        (Value::Number(0.0), gateway.port.clone())
    } else if gateway.port.is_nullish() {
        (Value::Number(0.0), gateway.options.clone())
    } else {
        (gateway.port.clone(), gateway.options.clone())
    };
    if options.truthy() {
        (port, options)
    } else {
        (port, Value::from_object(Object::new()))
    }
}

fn option(options: &Value, name: &str) -> Value {
    js::get(options, name).unwrap_or(Value::Undefined)
}

/// The port as `connectGatewayToServer()` and Node check it.
fn port_of(port: &Value, gateway: &str) -> Result<u16, Thrown> {
    match port {
        Value::Number(n) if n.fract() == 0.0 && (0.0..=65535.0).contains(n) => Ok(*n as u16),
        Value::Number(n) if n.is_finite() && n.fract() == 0.0 => Err(Thrown::error(format!(
            "RangeError [ERR_SOCKET_BAD_PORT]: options.port should be >= 0 and < 65536. Received type number ({n})."
        ))),
        _ => Err(Thrown::error(format!(
            "Error: Invalid port ({}) in gateway {gateway}",
            js::inspect::inspect(port).to_string_lossy()
        ))),
    }
}

/// The limits of an adapter, `resolveLimit()` applied.
#[derive(Clone, Copy)]
struct Limits {
    max_payload: f64,
    max_send_buffer: f64,
    concurrent: f64,
}

impl Limits {
    fn read(options: &Value) -> Result<Limits, Thrown> {
        let limit = |name: &str, default: f64| -> Result<f64, Thrown> {
            if options.is_nullish() {
                return Ok(default);
            }
            resolve_limit(&js::get(options, name)?, default)
        };
        Ok(Limits {
            max_payload: limit("maxPayload", 1024.0 * 1024.0)?,
            max_send_buffer: limit("maxSendBufferSize", 128.0 * 1024.0 * 1024.0)?,
            concurrent: limit("maxConcurrentMessages", 1000.0)?,
        })
    }
}

/// A missing limit, or one that is not a number, is the default.
fn resolve_limit(value: &Value, default: f64) -> Result<f64, Thrown> {
    if value.is_nullish() {
        return Ok(default);
    }
    let number = value.to_number()?;
    Ok(if number.is_nan() { default } else { number })
}

/// The gateway shares a server that was made with the options of another: what
/// `ensureOptionsApply()` says about those of its own.
fn report_dropped(gateway: &Gateway, options: &Value, port: u16, path: &Value, applied: &Value) {
    let Value::Object(own) = options else { return };
    let own: Vec<(JsString, Value)> = own
        .borrow()
        .entries()
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect();
    let dropped: Vec<String> = own
        .iter()
        .filter(|(key, _)| {
            !["namespace", "path", "server"]
                .iter()
                .any(|k| key.eq_str(k))
        })
        .filter(|(key, value)| !same(value, &applied.get(key).unwrap_or(Value::Undefined)))
        .map(|(key, _)| format!("\"{key}\""))
        .collect();
    if dropped.is_empty() {
        return;
    }
    let path = match path {
        Value::String(path) if !path.is_empty() => format!(" and the path \"{path}\""),
        _ => String::new(),
    };
    log::nest(
        Level::Warn,
        "SocketServerProvider",
        &format!(
            "The gateway {} shares the server on port {port}{path} with a gateway declared before it, and the server was created with the options of that gateway, so these options of its own are not applied: {}.",
            gateway.name,
            dropped.join(", ")
        ),
    );
}

/// `isDeepStrictEqual()` for what options hold.
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => {
            a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan())
        }
        (Value::Array(x), Value::Array(y)) => {
            if Arc::ptr_eq(x, y) {
                return true;
            }
            let (x, y) = (x.borrow().clone(), y.borrow().clone());
            x.len() == y.len() && x.iter().zip(&y).all(|(a, b)| same(a, b))
        }
        (Value::Object(x), Value::Object(y)) => {
            if Arc::ptr_eq(x, y) {
                return true;
            }
            let entries = |object: &Object| -> Vec<(JsString, Value)> {
                let entries = object.entries();
                entries.map(|(k, v)| (k.clone(), v.clone())).collect()
            };
            if !x.borrow().is_plain() || !y.borrow().is_plain() {
                return false;
            }
            let (x, y) = (entries(&x.borrow()), entries(&y.borrow()));
            x.len() == y.len()
                && x.iter().all(|(key, value)| {
                    y.iter()
                        .any(|(other, found)| other == key && same(value, found))
                })
        }
        _ => a.strict_equals(b),
    }
}

/// A server while its gateways are collected.
struct Building {
    port: u16,
    path: Option<String>,
    host: Option<String>,
    options: Value,
    limits: Limits,
    /// The `WebSocketServer` that `@WebSocketServer()` gives.
    value: Value,
    clients: Value,
    gateways: Vec<Arc<Gateway>>,
}

impl Building {
    fn new(
        port: u16,
        path: Option<String>,
        options: Value,
        limits: Limits,
    ) -> Result<Building, Thrown> {
        if option(&options, "namespace").truthy() {
            let error = Thrown::exact_error(
                "Error: \"WsAdapter\" does not support namespaces. If you need namespaces in your project, consider using the \"@nestjs/platform-socket.io\" package instead.",
            );
            log::nest_caught(ADAPTER, &error);
            return Err(error);
        }
        let limits = Limits {
            max_payload: resolve_limit(&option(&options, "maxPayload"), limits.max_payload)?,
            ..limits
        };
        let host = match option(&options, "host") {
            Value::String(host) if !host.is_empty() => Some(host.to_string_lossy()),
            _ => None,
        };
        let clients = Value::from_object(Object::new_collection(true));
        let state = ServerState {
            clients: clients.clone(),
        };
        Ok(Building {
            port,
            path,
            host,
            options,
            limits,
            value: node::open_value("`WebSocketServer` of ws", Arc::new(state), server_property),
            clients,
            gateways: Vec::new(),
        })
    }

    fn server(&self, releases: Releases) -> Arc<ws::Server> {
        // ws keeps `maxPayload | 0`, and has no limit unless that is above 0.
        let max_payload = self.limits.max_payload;
        let max_payload = if max_payload.is_finite() {
            max_payload.trunc().rem_euclid(4_294_967_296.0) as u32 as i32
        } else {
            0
        };
        let max_payload = u64::try_from(max_payload).unwrap_or(0);
        let options = ws::Options {
            max_payload,
            max_send_buffer: self.limits.max_send_buffer.clamp(0.0, usize::MAX as f64) as usize,
            ..ws::Options::default()
        };
        let host = Arc::new(Host {
            gateways: self.gateways.clone(),
            clients: self.clients.clone(),
            connections: Mutex::new(HashMap::new()),
            concurrent: self.limits.concurrent,
            releases,
        });
        ws::Server::new(host, options, releases.ws)
    }
}

/// The endpoints of the servers: the application's port, the ports that gateways with a
/// path share, and those a gateway has for itself.
fn setup(servers: Vec<Building>, releases: Releases) -> Result<Setup, Thrown> {
    let mut shared = Vec::new();
    let mut own: Vec<(u16, Option<String>, Paths, bool)> = Vec::new();
    for server in servers {
        let made = server.server(releases);
        if server.port == 0 {
            shared.push((server.path.unwrap_or_default(), made));
            continue;
        }
        let Some(path) = server.path else {
            own.push((server.port, server.host, vec![(String::new(), made)], true));
            continue;
        };
        let open = own
            .iter_mut()
            .find(|(port, _, _, any)| *port == server.port && !any);
        let Some((port, host, servers, _)) = open else {
            own.push((server.port, server.host, vec![(path, made)], false));
            continue;
        };
        if server.host != *host {
            // `ensureSameHost()`
            let Some(other) = &server.host else {
                log::nest(
                    Level::Warn,
                    ADAPTER,
                    &format!(
                        "The gateway with the path \"{path}\" sets no \"host\", but shares port {port} with gateways that listen on the host \"{}\" only, so it does too.",
                        host.as_deref().unwrap_or_default()
                    ),
                );
                servers.push((path, made));
                continue;
            };
            let listening = host.as_ref().map_or_else(
                || "every address".to_owned(),
                |host| format!("the host \"{host}\""),
            );
            let error = Thrown::exact_error(format!(
                "Error: The gateway with the path \"{path}\" sets the host \"{other}\", but shares port {port} with gateways that listen on {listening}. Set the same \"host\" on every gateway of a port, or give the gateway a port of its own."
            ));
            log::nest_caught(ADAPTER, &error);
            return Err(error);
        }
        servers.push((path, made));
    }
    let own = own
        .into_iter()
        .map(|(port, host, mut servers, any)| OwnPort {
            port,
            host,
            endpoint: if any {
                Endpoint::Any(servers.remove(0).1)
            } else {
                Endpoint::paths(servers, releases.ws)
            },
        });
    Ok(Setup {
        own: own.collect(),
        shared: (!shared.is_empty()).then(|| Endpoint::paths(shared, releases.ws)),
    })
}

/// A server's gateways, and the clients they share.
struct Host {
    gateways: Vec<Arc<Gateway>>,
    /// The `Set` that is `server.clients`.
    clients: Value,
    /// By the address of the client.
    connections: Mutex<HashMap<usize, Arc<Connection>>>,
    concurrent: f64,
    releases: Releases,
}

/// A client with the messages each gateway handles for it.
struct Connection {
    client: Arc<Client>,
    value: Value,
    /// One for each gateway.
    queues: Vec<Mutex<Queue<Vec<u8>>>>,
    next: AtomicU64,
    concurrent: f64,
    releases: Releases,
}

/// `mergeMapBounded()`: so many messages of a client are handled at the same time, the rest
/// wait. `T`: a message.
struct Queue<T> {
    waiting: VecDeque<T>,
    active: usize,
    draining: bool,
    backlogged: bool,
    /// The client is gone (`takeUntil(close$)`).
    closed: bool,
    /// What the Observables of the handlers still emit.
    streams: HashMap<u64, Arc<Subscription>>,
}

impl<T> Default for Queue<T> {
    fn default() -> Self {
        Queue {
            waiting: VecDeque::new(),
            active: 0,
            draining: false,
            backlogged: false,
            closed: false,
            streams: HashMap::new(),
        }
    }
}

/// The next message of a queue that may start, with `concurrent` at a time.
fn next_of<T>(queue: &Mutex<Queue<T>>, concurrent: f64) -> Option<T> {
    let mut queue = lock(queue);
    if queue.closed || queue.active as f64 >= concurrent {
        return None;
    }
    let message = queue.waiting.pop_front();
    queue.active += usize::from(message.is_some());
    message
}

/// The client is gone: nothing starts any more, and the Observables end.
fn close_queue<T>(queue: &Mutex<Queue<T>>) {
    let streams = {
        let mut queue = lock(queue);
        queue.closed = true;
        queue.waiting.clear();
        std::mem::take(&mut queue.streams)
    };
    for stream in streams.into_values() {
        stream.unsubscribe();
    }
}

/// Keeps the subscription of an Observable that a handler returned, until it ends.
fn keep_stream<T>(queue: &Mutex<Queue<T>>, id: u64, stream: Arc<Subscription>) {
    let mut queue = lock(queue);
    if queue.closed {
        drop(queue);
        stream.unsubscribe();
    } else {
        queue.streams.insert(id, stream);
    }
}

fn address(client: &Arc<Client>) -> usize {
    Arc::as_ptr(client) as usize
}

impl Host {
    fn collection(&self, change: impl FnOnce(&mut js::collections::Table)) {
        if let Value::Object(set) = &self.clients
            && let Some(table) = set.borrow().collection_mut()
        {
            change(table);
        }
    }

    fn connection(&self, client: &Arc<Client>) -> Option<Arc<Connection>> {
        lock(&self.connections).get(&address(client)).cloned()
    }
}

impl ws::Gateway for Host {
    fn connected(&self, client: &Arc<Client>, request: &RequestHead) {
        if !ACCEPTING.load(Ordering::SeqCst) {
            client.terminate();
            return;
        }
        let value = node::open_value(
            "`WebSocket` of ws",
            Arc::clone(client) as _,
            client_property,
        );
        self.collection(|table| table.set(value.clone(), value.clone()));
        let connection = Arc::new(Connection {
            client: Arc::clone(client),
            value: value.clone(),
            queues: self.gateways.iter().map(|_| Mutex::default()).collect(),
            next: AtomicU64::new(0),
            concurrent: self.concurrent,
            releases: self.releases,
        });
        lock(&self.connections).insert(address(client), connection);
        let request = incoming(request);
        // The gateways of a server share the stream of its connections, so all of them hear
        // of one before the first of them takes messages.
        for gateway in &self.gateways {
            let hook = gateway.handle_connection.as_ref();
            run_hook(
                gateway,
                hook,
                "handleConnection",
                vec![value.clone(), request.clone()],
            );
        }
    }

    fn messages(&self, client: &Arc<Client>, messages: &mut Batched<'_>) {
        let Some(connection) = self.connection(client) else {
            return messages.for_each(drop);
        };
        for message in messages {
            let mut data = Some(message.data);
            for (at, gateway) in self.gateways.iter().enumerate() {
                let last = at + 1 == self.gateways.len();
                // A handler of the gateway before may have closed the client.
                if at > 0 && client.ready_state() != ReadyState::Open {
                    break;
                }
                let data = if last { data.take() } else { data.clone() };
                connection.arrived(gateway, at, data.unwrap_or_default());
            }
        }
    }

    fn disconnected(&self, client: &Arc<Client>, code: u16, _reason: &[u8]) {
        let Some(connection) = lock(&self.connections).remove(&address(client)) else {
            return;
        };
        self.collection(|table| {
            table.delete(&connection.value);
        });
        for gateway in &self.gateways {
            let args = vec![connection.value.clone(), Value::Number(f64::from(code))];
            let hook = gateway.handle_disconnect.as_ref();
            run_hook(gateway, hook, "handleDisconnect", args);
        }
        for queue in &connection.queues {
            close_queue(queue);
        }
    }

    fn count(&self) -> usize {
        self.gateways.len()
    }

    fn report(&self, _client: Option<&Arc<Client>>, report: Report) {
        match report {
            Report::Failed(error) => log::nest_caught(ADAPTER, &error.thrown()),
            Report::Overflow(message) => log::nest(Level::Warn, ADAPTER, &message),
            Report::Listen(error) => {
                log::nest(Level::Error, ADAPTER, &format!("Error: {error}"));
            }
        }
    }
}

/// `createStaticEventHandler()`: a hook whose errors go to the gateway's filters.
fn run_hook(gateway: &Arc<Gateway>, hook: Option<&Hook>, name: &'static str, args: Vec<Value>) {
    let Some(hook) = hook else { return };
    let message = Message {
        client: args[0].clone(),
        data: match name {
            "handleDisconnect" => args[1].clone(),
            _ => Value::Undefined,
        },
        extra: None,
        pattern: Value::str(name),
    };
    match (hook.call)(args) {
        Err(thrown) => hook_failed(hook, name, gateway.name, message, thrown),
        Ok(Value::Promise(promise)) => {
            let gateway = Arc::clone(gateway);
            promise.then(move |settled| {
                let Err(thrown) = settled else { return };
                let hook = match name {
                    "handleDisconnect" => &gateway.handle_disconnect,
                    _ => &gateway.handle_connection,
                };
                if let Some(hook) = hook {
                    hook_failed(hook, name, gateway.name, message, thrown);
                }
            });
        }
        Ok(_) => {}
    }
}

/// `handleLifecycleHookError()`: what a filter throws is logged.
fn hook_failed(
    hook: &Hook,
    name: &'static str,
    class: &'static str,
    message: Message,
    thrown: Thrown,
) {
    let route = Arc::new(pipeline::RouteInfo {
        class_name: class,
        handler_name: name,
        class_metadata: pipeline::Metadata::default(),
        handler_metadata: pipeline::Metadata::default(),
    });
    let host = Arc::new(ExecutionContext::ws(message, route));
    match handle(&hook.filters, thrown, &host) {
        Ok(None) => {}
        Ok(Some(pending)) => pending.then(|settled| {
            if let Err(thrown) = settled {
                log::nest_caught(CONTROLLER, &thrown);
            }
        }),
        Err(thrown) => log::nest_caught(CONTROLLER, &thrown),
    }
}

impl Connection {
    /// A message for the gateway at `at`.
    fn arrived(self: &Arc<Self>, gateway: &Arc<Gateway>, at: usize, data: Vec<u8>) {
        lock(&self.queues[at]).waiting.push_back(data);
        self.drain(gateway, at);
    }

    /// `drain()`: starts what may run.
    fn drain(self: &Arc<Self>, gateway: &Arc<Gateway>, at: usize) {
        {
            let mut queue = lock(&self.queues[at]);
            if queue.draining || queue.closed {
                return;
            }
            queue.draining = true;
        }
        while let Some(message) = next_of(&self.queues[at], self.concurrent) {
            self.start(gateway, at, &message);
        }
        let changed = {
            let mut queue = lock(&self.queues[at]);
            queue.draining = false;
            let waits = !queue.waiting.is_empty();
            let changed = !queue.closed && queue.backlogged != waits;
            queue.backlogged = waits;
            changed.then_some(waits)
        };
        if let Some(waits) = changed {
            self.client.backlogged(waits);
        }
    }

    /// `bindMessageHandler()`, subscribed.
    fn start(self: &Arc<Self>, gateway: &Arc<Gateway>, at: usize, data: &[u8]) {
        if self.releases.drops_waiting && self.client.ready_state() != ReadyState::Open {
            return self.done(gateway, at, false);
        }
        let Some((index, data)) = find(gateway, data) else {
            return self.done(gateway, at, true);
        };
        // (The adapter passes the event behind the data.)
        let event = gateway.handlers[index].message.clone();
        let result = run(
            gateway,
            index,
            self.value.clone(),
            data,
            event,
            self.releases,
        );
        let answers = Answered {
            connection: Arc::downgrade(self),
            gateway: Arc::clone(gateway),
            at,
            id: self.next.fetch_add(1, Ordering::Relaxed),
        };
        deliver(result, Arc::new(answers));
    }

    /// The adapter's `onMessage()`.
    fn reply(&self, value: &Value) {
        if self.client.ready_state() != ReadyState::Open {
            return;
        }
        match json::stringify(value) {
            Ok(Some(text)) => self.client.reply(Data::Text(&text)),
            // No value of the application has no JSON text.
            Ok(None) => {}
            Err(error) => log::nest_caught(ADAPTER, &error.into()),
        }
    }

    /// The message is handled. `started`: a handler was looked for.
    fn done(self: &Arc<Self>, gateway: &Arc<Gateway>, at: usize, started: bool) {
        lock(&self.queues[at]).active -= 1;
        self.drain(gateway, at);
        if started {
            self.client.handled();
        }
    }
}

/// A message of a client on its way back.
struct Answered {
    connection: Weak<Connection>,
    gateway: Arc<Gateway>,
    at: usize,
    id: u64,
}

impl Answers for Answered {
    fn adapter(&self) -> &'static str {
        ADAPTER
    }

    fn over(&self) -> bool {
        let connection = self.connection.upgrade();
        connection.is_none_or(|connection| lock(&connection.queues[self.at]).closed)
    }

    fn answer(&self, value: Value) {
        if let Some(connection) = self.connection.upgrade() {
            connection.reply(&value);
        }
    }

    fn keep(&self, stream: Arc<Subscription>) {
        match self.connection.upgrade() {
            Some(connection) => keep_stream(&connection.queues[self.at], self.id, stream),
            None => stream.unsubscribe(),
        }
    }

    fn done(&self) {
        if let Some(connection) = self.connection.upgrade() {
            lock(&connection.queues[self.at]).streams.remove(&self.id);
            connection.done(&self.gateway, self.at, true);
        }
    }
}

/// The adapter's end of a message that a handler got: what becomes of its answers.
trait Answers: Send + Sync {
    /// The context of the adapter's `Logger`.
    fn adapter(&self) -> &'static str;
    /// The client is gone, and nothing is answered any more.
    fn over(&self) -> bool;
    /// An answer; `undefined` and `null` are none.
    fn answer(&self, value: Value);
    /// Keeps the subscription of the Observable that the handler returned.
    fn keep(&self, stream: Arc<Subscription>);
    /// The message is handled.
    fn done(&self);
}

/// `defer(() => transform(callback(...))).pipe(filter(notNil), catchError(log))` of both
/// adapters, subscribed: answers with what the handler returned (`result`), or with each
/// value of its Observable.
fn deliver(result: Value, answers: Arc<dyn Answers>) {
    // `from(this.pickResult(result)).pipe(mergeAll())`
    let picked = js::async_fn(async move { js::await_value(result).await });
    promise::to_promise(picked).then(move |settled| {
        if answers.over() {
            return;
        }
        let replies = Replies(Arc::clone(&answers));
        match settled {
            Ok(Value::Observable(observable)) => {
                let Some(stream) = observable.stream() else {
                    // Every Observable around a message handler is a stream (`next.handle()`,
                    // too).
                    let what = "an Observable of an HTTP route in a gateway".to_owned();
                    return replies.error(Thrown::unsupported(what));
                };
                let subscription = stream.subscribe(Arc::new(replies));
                if !subscription.closed() {
                    answers.keep(subscription);
                }
            }
            Ok(value) => {
                replies.next(value);
                replies.complete();
            }
            Err(thrown) => replies.error(thrown),
        }
    });
}

struct Replies(Arc<dyn Answers>);

impl Sink for Replies {
    fn next(&self, value: Value) {
        if !value.is_nullish() {
            self.0.answer(value);
        }
    }

    fn error(&self, thrown: Thrown) {
        log::nest_caught(self.0.adapter(), &thrown);
        self.0.done();
    }

    fn complete(&self) {
        self.0.done();
    }
}

/// The handler of a message, and its data: `JSON.parse()`, then the last handler with the
/// message's `event`. What is no such message is dropped without a word.
fn find(gateway: &Gateway, data: &[u8]) -> Option<(usize, Value)> {
    let text = JsString::from(String::from_utf8_lossy(data).as_ref());
    let message = json::parse(&text).ok()?;
    if !message.truthy() {
        return None;
    }
    let event = js::get(&message, "event").ok()?;
    let index = gateway
        .handlers
        .iter()
        .rposition(|handler| handler.message.strict_equals(&event))?;
    Some((index, js::get(&message, "data").unwrap_or(Value::Undefined)))
}

/// One message on its way through a handler.
#[derive(Clone)]
struct Call {
    gateway: Arc<Gateway>,
    index: usize,
    context: Arc<ExecutionContext>,
    message: Message,
    releases: Releases,
    /// `keptArgs`: the filters of a failing Observable still get the message data.
    kept: Arc<AtomicBool>,
}

impl Call {
    fn entry(&self) -> &MessageHandler {
        &self.gateway.handlers[self.index]
    }

    fn handler(&self) -> &Arc<Handler> {
        &self.entry().handler
    }
}

/// `WsProxy.create()`: the promise of what the handler returned, its errors handled.
/// `extra`: what the adapter passes behind the client and the data.
fn run(
    gateway: &Arc<Gateway>,
    index: usize,
    client: Value,
    data: Value,
    extra: Value,
    releases: Releases,
) -> Value {
    let entry = &gateway.handlers[index];
    let message = Message {
        client,
        data,
        extra: Some(extra),
        pattern: entry.message.clone(),
    };
    let route = Arc::clone(&entry.handler.route);
    let call = Call {
        gateway: Arc::clone(gateway),
        index,
        context: Arc::new(ExecutionContext::ws(message.clone(), route)),
        message,
        releases,
        kept: Arc::new(AtomicBool::new(false)),
    };
    js::async_fn(async move {
        match js::await_value(target(call.clone())).await {
            Ok(Value::Observable(result)) => Ok(catch_error(call, result)),
            Ok(value) => Ok(value),
            Err(thrown) => {
                if let Some(pending) = handle(&call.entry().filters, thrown, &call.context)? {
                    js::await_value(Value::Promise(pending)).await?;
                }
                Ok(Value::Undefined)
            }
        }
    })
}

/// `result.pipe(catchError(...))` of `WsProxy`.
fn catch_error(call: Call, result: Arc<Observable>) -> Value {
    rx::chain(move |subscription| {
        let sink = Arc::new(CatchError {
            call: call.clone(),
            subscription: Arc::clone(subscription),
        });
        let guarded = Arc::clone(&result);
        // The source in between has a subscription of its own, which ends with an error
        // while this one waits for the filter.
        let Value::Observable(source) = rx::chain(move |inner| inner.follow(&guarded)) else {
            unreachable!("an Observable");
        };
        if let Some(stream) = source.stream() {
            subscription.adopt(stream.subscribe(sink));
        }
    })
}

struct CatchError {
    call: Call,
    subscription: Arc<Subscription>,
}

impl Sink for CatchError {
    fn next(&self, value: Value) {
        self.subscription.emit(value);
    }

    fn complete(&self) {
        self.subscription.complete();
    }

    fn error(&self, thrown: Thrown) {
        let call = &self.call;
        let drops = call.releases.streams_drop_data && !call.kept.load(Ordering::Relaxed);
        let context = if drops {
            let message = Message {
                data: Value::Undefined,
                ..call.message.clone()
            };
            let route = Arc::clone(&call.handler().route);
            Arc::new(ExecutionContext::ws(message, route))
        } else {
            Arc::clone(&call.context)
        };
        match handle(&call.entry().filters, thrown, &context) {
            Ok(None) => self.subscription.complete(),
            // `from(pending).pipe(ignoreElements())`
            Ok(Some(pending)) => {
                let subscription = Arc::clone(&self.subscription);
                pending.then(move |settled| match settled {
                    Ok(_) => subscription.complete(),
                    Err(thrown) => subscription.fail(thrown),
                });
            }
            Err(thrown) => self.subscription.fail(thrown),
        }
    }
}

/// The function `WsContextCreator.create()` gives to `WsProxy`.
fn target(call: Call) -> Value {
    js::async_fn(async move {
        if !call.handler().guards.is_empty() {
            js::await_value(can_activate(&call)).await?;
        }
        if !call.releases.skips_interceptors {
            let next = call.clone();
            return Ok(intercept(&call, Arc::new(move || handler(next.clone()))));
        }
        if call.handler().interceptors.is_empty() {
            return Ok(handler(call));
        }
        let next = call.clone();
        // `keepArgs(result$, args)`, until the handler returned an Observable.
        call.kept.store(true, Ordering::Relaxed);
        let next = Arc::new(move || {
            let call = next.clone();
            js::async_fn(async move {
                let result = js::await_value(handler(call.clone())).await?;
                if matches!(result, Value::Observable(_)) {
                    call.kept.store(false, Ordering::Relaxed);
                }
                Ok(result)
            })
        });
        js::await_value(intercept(&call, next)).await
    })
}

/// `canActivateFn`
fn can_activate(call: &Call) -> Value {
    let call = call.clone();
    js::async_fn(async move {
        let allowed = pipeline::try_activate(call.handler(), &call.context);
        if !js::await_value(allowed).await?.truthy() {
            return Err(Thrown::ws_exception(Value::str("Forbidden resource")));
        }
        Ok(Value::Undefined)
    })
}

type Next = Arc<dyn Fn() -> Value + Send + Sync>;

/// `InterceptorsConsumer.intercept()`
fn intercept(call: &Call, next: Next) -> Value {
    let call = call.clone();
    js::async_fn(async move {
        if call.handler().interceptors.is_empty() {
            return Ok(next());
        }
        Ok(level(call, next, 0))
    })
}

/// The Observable of a level of the interceptors: the one at `at`, or the handler behind
/// the last one.
fn level(call: Call, next: Next, at: usize) -> Value {
    if call.releases.direct_interceptors {
        return rx::chain(move |subscription| subscribe_level(&call, &next, at, subscription));
    }
    // `defer(() => nextFn(at)).pipe(mergeAll())`
    rx::chain(move |subscription| {
        let (inner, next) = (call.clone(), Arc::clone(&next));
        let result = js::async_fn(async move {
            let Some(interceptor) = inner.handler().interceptors.get(at) else {
                return Ok(rx::chain(move |subscription| {
                    transform_deferred(&next, false, subscription);
                }));
            };
            let (behind, next) = (inner.clone(), Arc::clone(&next));
            let handle = CallHandler::new(move || level(behind.clone(), Arc::clone(&next), at + 1));
            interceptor(&inner.context, handle)
        });
        merge(result, subscription);
    })
}

/// `subscribeLevel()`
fn subscribe_level(call: &Call, next: &Next, at: usize, subscription: &Arc<Subscription>) {
    let Some(interceptor) = call.handler().interceptors.get(at) else {
        return transform_deferred(next, true, subscription);
    };
    let (behind, next) = (call.clone(), Arc::clone(next));
    let handle = CallHandler::new(move || level(behind.clone(), Arc::clone(&next), at + 1));
    match interceptor(&call.context, handle) {
        Ok(Value::Observable(observable)) => subscription.follow(&observable),
        Ok(other) => merge(other, subscription),
        Err(thrown) => subscription.fail(thrown),
    }
}

/// `from(Promise.resolve(result)).pipe(mergeAll())`
fn merge(result: Value, subscription: &Arc<Subscription>) {
    let subscription = Arc::clone(subscription);
    promise::to_promise(result).then(move |settled| match settled {
        Ok(value) if !subscription.closed() => match rx::from(value) {
            Ok(Value::Observable(observable)) => subscription.follow(&observable),
            Ok(_) => {}
            Err(thrown) => subscription.fail(thrown),
        },
        Ok(_) => {}
        Err(thrown) => subscription.fail(thrown),
    });
}

/// `transformDeferred(next)`, subscribed: what the handler returned, or the values of the
/// Observable it returned. `direct`: a value is emitted at once.
fn transform_deferred(next: &Next, direct: bool, subscription: &Arc<Subscription>) {
    let subscription = Arc::clone(subscription);
    promise::to_promise(next()).then(move |settled| {
        if subscription.closed() {
            return;
        }
        match settled {
            Ok(Value::Observable(observable)) => subscription.follow(&observable),
            Ok(value) if direct => {
                subscription.emit(value);
                subscription.complete();
            }
            Ok(value) => Promise::settled(Ok(value)).then(move |settled| {
                if let Ok(value) = settled {
                    subscription.emit(value);
                    subscription.complete();
                }
            }),
            // `.catch()` behind `.then()`: one job more.
            Err(thrown) => Promise::settled(Err(thrown)).then(move |settled| {
                if let Err(thrown) = settled {
                    subscription.fail(thrown);
                }
            }),
        }
    });
}

/// The function `handler(initialArgs, args)` of `WsContextCreator`: the parameters, then
/// the method.
fn handler(call: Call) -> Value {
    js::async_fn(async move {
        let handler = call.handler();
        let args = Arc::new(Mutex::new(vec![Value::Undefined; handler.arity]));
        if !handler.params.is_empty() {
            if call.releases.plain_parameters {
                if let Some(pending) = parameters(&call, &args) {
                    js::await_value(settle(pending)).await?;
                }
            } else {
                js::await_value(every_parameter(call.clone(), Arc::clone(&args))).await?;
            }
        }
        let args = std::mem::take(&mut *lock(&args));
        (handler.call)(args)
    })
}

/// The promises of the parameters with a pipe; the others are set.
fn parameters(call: &Call, args: &Arc<Mutex<Vec<Value>>>) -> Option<Vec<Value>> {
    let handler = call.handler();
    let mut pending = Vec::new();
    for (position, param) in handler.params.iter().enumerate() {
        match param.extract.read(&call.context) {
            Ok(value) if param.pipes.is_empty() => lock(args)[param.index] = value,
            Ok(value) => pending.push(pipeline::apply_param(handler, position, value, args)),
            Err(thrown) => pending.push(Value::Promise(Promise::settled(Err(thrown)))),
        }
    }
    (!pending.is_empty()).then_some(pending)
}

/// `pipesFn` before `@nestjs/websockets` 12.6.0.
fn every_parameter(call: Call, args: Arc<Mutex<Vec<Value>>>) -> Value {
    js::async_fn(async move {
        let handler = call.handler();
        let pending = handler.params.iter().enumerate().map(|(position, param)| {
            let value = match param.extract.read(&call.context) {
                Ok(value) => value,
                Err(thrown) => return Value::Promise(Promise::settled(Err(thrown))),
            };
            if !param.pipes.is_empty() {
                return pipeline::apply_param(handler, position, value, &args);
            }
            let (args, index) = (Arc::clone(&args), param.index);
            js::async_fn(async move {
                let value = js::await_value(js::async_fn(async move { Ok(value) })).await?;
                lock(&args)[index] = value;
                Ok(Value::Undefined)
            })
        });
        let pending = pending.collect::<Vec<_>>();
        wait_for(pending).await
    })
}

/// `settle(pending)`
fn settle(pending: Vec<Value>) -> Value {
    js::async_fn(wait_for(pending))
}

/// Waits for all of `pending`, also when one of them fails.
async fn wait_for(pending: Vec<Value>) -> Outcome {
    let pending = Value::array(pending);
    if let Err(thrown) = js::await_value(js::promise_all(&pending)).await {
        let _ = js::await_value(promise::promise_all_settled(&pending)).await;
        return Err(thrown);
    }
    Ok(Value::Undefined)
}

/// `WsExceptionsHandler.handle()`: the promise of an asynchronous filter, if it is one. An
/// error is what the filter threw.
fn handle(
    filters: &[Filter],
    thrown: Thrown,
    host: &Arc<ExecutionContext>,
) -> Result<Option<Arc<Promise>>, Thrown> {
    if let Thrown::Exit(_) = thrown {
        return Ok(None);
    }
    // The last filter comes first.
    let filter = filters.iter().rev().find(|filter| {
        filter.catches.is_empty()
            || filter
                .catches
                .iter()
                .any(|name| thrown.is_instance_of(name))
    });
    match filter {
        // A refusal is no error of the application: it reaches the log as one.
        Some(filter) if thrown.catchable() => {
            match (filter.call)(exception::caught(thrown), host)? {
                Value::Promise(pending) => Ok(Some(pending)),
                _ => Ok(None),
            }
        }
        _ => answer(&thrown, host).map(|()| None),
    }
}

/// `super.catch(exception, host)` of a filter that extends `BaseWsExceptionFilter`.
pub fn base_filter(exception: &Value, host: &Arc<ExecutionContext>) -> Outcome {
    let thrown = match exception::caught_error(exception) {
        Some(thrown) => (*thrown).clone(),
        None => {
            return Err(Thrown::unsupported(
                "`super.catch()` of an exception filter with a value that is not the exception it got"
                    .to_owned(),
            ));
        }
    };
    answer(&thrown, host)?;
    Ok(Value::Undefined)
}

/// `BaseWsExceptionFilter.handleError()`: tells the client.
fn answer(thrown: &Thrown, host: &Arc<ExecutionContext>) -> Result<(), Thrown> {
    let message = host.message()?;
    #[cfg(feature = "socketio")]
    let socket = io::client_of(&message.client);
    let client = node::opaque_of::<Client>(&message.client);
    let send = |payload: Value| -> Result<(), Thrown> {
        #[cfg(feature = "socketio")]
        if let Some(socket) = &socket {
            return socket.emit(&Value::str("exception"), vec![payload]);
        }
        let Some(client) = &client else { return Ok(()) };
        let message = Value::object(vec![("event", Value::str("exception")), ("data", payload)]);
        if let Some(text) = json::stringify(&message)? {
            client.send(Data::Text(&text));
        }
        Ok(())
    };
    let error = thrown.ws_error();
    let wrapped = error.as_ref().and_then(exception::caught_error);
    let text = match error {
        // `new WsException(err)`
        Some(_) if wrapped.is_some() => None,
        Some(object) if object.is_object() => return send(object),
        other => other,
    };
    let text = text.unwrap_or_else(|| {
        // Not an answer of HTTP's, which Nest does not log either.
        let unknown = wrapped.as_deref().unwrap_or(thrown);
        if !matches!(unknown, Thrown::Http { .. }) {
            log::nest_caught("WsExceptionsHandler", unknown);
        }
        Value::str("Internal server error")
    });
    let payload = |cause: Option<Value>| {
        let mut fields = vec![("status", Value::str("error")), ("message", text.clone())];
        fields.extend(cause.map(|cause| ("cause", cause)));
        Value::object(fields)
    };
    let mut cause = vec![("pattern", message.pattern)];
    // The client's binary data is not sent back to it.
    if !holds_binary(&message.data) {
        cause.push(("data", message.data));
    }
    let cause = Value::object(cause);
    // The data may nest too deep to be written.
    send(payload(Some(cause))).or_else(|_| send(payload(None)))
}

/// `holdsBinary()`: a `Buffer` or the like anywhere in the value. A message in JSON has none.
fn holds_binary(value: &Value) -> bool {
    let mut waiting = vec![value.clone()];
    let mut seen = std::collections::HashSet::new();
    while let Some(value) = waiting.pop() {
        let Some(address) = value.address() else {
            continue;
        };
        if !seen.insert(address) {
            continue;
        }
        match &value {
            Value::Array(items) => waiting.extend(items.borrow().iter().cloned()),
            _ if node::bytes_of(&value).is_some() => return true,
            Value::Object(object) => {
                waiting.extend(object.borrow().entries().map(|(_, item)| item.clone()));
            }
            _ => {}
        }
    }
    false
}

/// The `IncomingMessage` that `handleConnection()` gets.
fn incoming(head: &RequestHead) -> Value {
    let request = Request::new(head.clone(), Vec::new(), Value::Undefined);
    let state = IncomingState {
        method: Value::str(&head.method),
        url: Value::str(&head.original_url),
        headers: request.headers(),
        socket: node::open_value(
            "`Socket` of node:net",
            Arc::new(PeerState(
                head.remote_address
                    .as_deref()
                    .map_or(Value::Undefined, Value::str),
            )),
            peer_property,
        ),
    };
    node::open_value(
        "`IncomingMessage` of node:http",
        Arc::new(state),
        incoming_property,
    )
}

/// `request` of a client of Socket.IO, whose `handshake` was made from it.
#[cfg(feature = "socketio")]
struct HandshakeRequest {
    method: Value,
    handshake: Value,
}

#[cfg(feature = "socketio")]
fn handshake_request_property(object: &Opaque, name: &str) -> Option<Outcome> {
    let state = object.state::<HandshakeRequest>()?;
    let of_handshake = |name: &str| Some(js::get(&state.handshake, name));
    match name {
        "method" => Some(Ok(state.method.clone())),
        "url" => of_handshake("url"),
        "headers" => of_handshake("headers"),
        "_query" => of_handshake("query"),
        "socket" | "connection" => Some(refused(name, "IncomingMessage", "node:http")),
        _ => unread_of_a_request(name),
    }
}

struct IncomingState {
    method: Value,
    url: Value,
    headers: Value,
    socket: Value,
}

/// The `Socket` of a request: its `remoteAddress`.
struct PeerState(Value);

fn peer_property(object: &Opaque, name: &str) -> Option<Outcome> {
    let address = object.state::<PeerState>()?;
    match name {
        "remoteAddress" => Some(Ok(address.0.clone())),
        _ => Some(refused(name, "Socket", "node:net")),
    }
}

fn incoming_property(object: &Opaque, name: &str) -> Option<Outcome> {
    let state = object.state::<IncomingState>()?;
    match name {
        "method" => Some(Ok(state.method.clone())),
        "url" => Some(Ok(state.url.clone())),
        "headers" => Some(Ok(state.headers.clone())),
        "socket" | "connection" => Some(Ok(state.socket.clone())),
        _ => unread_of_a_request(name),
    }
}

/// Members of an `IncomingMessage` that are not reproduced, or `None` for the
/// application's own.
fn unread_of_a_request(name: &str) -> Option<Outcome> {
    match name {
        "httpVersion"
        | "httpVersionMajor"
        | "httpVersionMinor"
        | "client"
        | "rawHeaders"
        | "headersDistinct"
        | "trailers"
        | "trailersDistinct"
        | "rawTrailers"
        | "complete"
        | "aborted"
        | "upgrade"
        | "statusCode"
        | "statusMessage"
        | "joinDuplicateHeaders"
        | "parser"
        | "signal"
        | "read"
        | "destroy"
        | "destroyed"
        | "setTimeout"
        | "closed"
        | "errored"
        | "push"
        | "pipe"
        | "unpipe"
        | "unshift"
        | "wrap"
        | "pause"
        | "resume"
        | "isPaused"
        | "setEncoding"
        | "compose"
        | "iterator"
        | "map"
        | "filter"
        | "forEach"
        | "toArray"
        | "some"
        | "find"
        | "every"
        | "flatMap"
        | "drop"
        | "take"
        | "reduce" => Some(refused(name, "IncomingMessage", "node:http")),
        _ if name.starts_with("readable") => Some(refused(name, "IncomingMessage", "node:http")),
        _ => emitter(name, "IncomingMessage", "node:http"),
    }
}

fn refused(name: &str, class: &str, package: &str) -> Outcome {
    Err(Thrown::unsupported(format!(
        "`{name}` of `{class}` ({package})"
    )))
}

/// The members every `EventEmitter` has, and what begins with `_`: refused; `None` for a
/// name that nothing has.
fn emitter(name: &str, class: &str, package: &str) -> Option<Outcome> {
    let member = name.starts_with('_')
        || matches!(
            name,
            "on" | "once"
                | "off"
                | "emit"
                | "addListener"
                | "removeListener"
                | "removeAllListeners"
                | "prependListener"
                | "prependOnceListener"
                | "listeners"
                | "rawListeners"
                | "listenerCount"
                | "eventNames"
                | "setMaxListeners"
                | "getMaxListeners"
                | "constructor"
                | "toString"
                | "valueOf"
                | "hasOwnProperty"
                | "isPrototypeOf"
                | "propertyIsEnumerable"
                | "toLocaleString"
        );
    member.then(|| refused(name, class, package))
}

struct ServerState {
    clients: Value,
}

fn server_property(object: &Opaque, name: &str) -> Option<Outcome> {
    let state = object.state::<ServerState>()?;
    match name {
        "clients" => Some(Ok(state.clients.clone())),
        "options" | "address" | "close" | "handleUpgrade" | "shouldHandle" | "completeUpgrade"
        | "path" => Some(refused(name, "WebSocketServer", "ws")),
        _ => emitter(name, "WebSocketServer", "ws"),
    }
}

fn client_property(object: &Opaque, name: &str) -> Option<Outcome> {
    let client = object.state::<Client>()?;
    let number = |n: f64| Some(Ok(Value::Number(n)));
    match name {
        "readyState" => number(f64::from(client.ready_state() as u8)),
        "CONNECTING" => number(0.0),
        "OPEN" => number(1.0),
        "CLOSING" => number(2.0),
        "CLOSED" => number(3.0),
        "bufferedAmount" => number(client.buffered_amount() as f64),
        "protocol" => Some(Ok(Value::str(client.protocol()))),
        "extensions" => Some(Ok(Value::str(""))),
        // Only a client that connects somewhere has one.
        "url" => Some(Ok(Value::Undefined)),
        "binaryType" => Some(Ok(Value::str("nodebuffer"))),
        "isPaused" => Some(Ok(Value::Bool(client.is_paused()))),
        "send"
        | "close"
        | "terminate"
        | "ping"
        | "pong"
        | "pause"
        | "resume"
        | "setSocket"
        | "emitClose"
        | "onopen"
        | "onmessage"
        | "onclose"
        | "onerror"
        | "addEventListener"
        | "removeEventListener" => Some(refused(name, "WebSocket", "ws")),
        _ => emitter(name, "WebSocket", "ws"),
    }
}

/// `client.data[key]` with a key that only the running application knows.
fn data_property(args: Vec<Value>) -> Outcome {
    let [object, key] = &args[..] else {
        return Err(Thrown::unsupported("`gateway.data`".to_owned()));
    };
    let name = key.to_js_string()?;
    match object {
        Value::Undefined | Value::Null => js::get(object, &name.to_string_lossy()),
        Value::Array(_) if matches!(key, Value::Number(_)) => Ok(js::syntax::element(object, key)?),
        _ => {
            own_name(object, &name)?;
            js::get(object, &name.to_string_lossy())
        }
    }
}

/// `client.data[key] = value`
fn set_data_property(args: Vec<Value>) -> Outcome {
    let [object, key, value] = &args[..] else {
        return Err(Thrown::unsupported("`gateway.set_data`".to_owned()));
    };
    match object {
        Value::Array(_) if matches!(key, Value::Number(_)) => {
            js::set_index(object, key, value.clone())?;
        }
        _ => {
            let name = key.to_js_string()?;
            if !object.is_nullish() {
                own_name(object, &name)?;
            }
            js::set(object, &name.to_string_lossy(), value.clone())?;
        }
    }
    Ok(value.clone())
}

/// Refuses `object[name]` unless `object` is a plain object and `name` its own or no
/// property that every object inherits.
fn own_name(object: &Value, name: &JsString) -> Result<(), Thrown> {
    const INHERITED: [&str; 12] = [
        "__defineGetter__",
        "__defineSetter__",
        "__lookupGetter__",
        "__lookupSetter__",
        "__proto__",
        "constructor",
        "hasOwnProperty",
        "isPrototypeOf",
        "propertyIsEnumerable",
        "toLocaleString",
        "toString",
        "valueOf",
    ];
    let plain = matches!(object, Value::Object(object) if {
        let object = object.borrow();
        object.is_plain()
            && (object.get(name).is_some() || !INHERITED.iter().any(|key| name.eq_str(key)))
    });
    if plain {
        return Ok(());
    }
    Err(Thrown::unsupported(format!(
        "`client.data[key]` with the key `{name}` of a value that is no plain object, or that every object inherits"
    )))
}

/// What translated code calls of `ws`, socket.io and `@nestjs/websockets`
/// ([`crate::packages::call`]).
pub fn call(function: &str, args: Vec<Value>) -> Outcome {
    match function {
        #[cfg(feature = "socketio")]
        "io.call" => io::call(args),
        #[cfg(feature = "socketio")]
        "io.acknowledge" => io::acknowledge(args),
        #[cfg(feature = "socketio")]
        "io.apply" => io::apply(args),
        "gateway.data" => data_property(args),
        "gateway.set_data" => set_data_property(args),
        "ws.exception" => {
            let mut args = args.into_iter();
            let error = args.next().unwrap_or(Value::Undefined);
            Ok(exception::caught(match args.next() {
                Some(Value::String(words)) => {
                    Thrown::ws_exception_of(error, &words.to_string_lossy())
                }
                _ => Thrown::ws_exception(error),
            }))
        }
        // `exception.getError()`
        "ws.error" => {
            let thrown = exception::rethrown(args.first().unwrap_or(&Value::Undefined));
            thrown.ws_error().ok_or_else(|| {
                Thrown::unsupported("`getError()` of an error that is no `WsException`".to_owned())
            })
        }
        "ws.client" => {
            let mut args = args.into_iter();
            let object = args.next().unwrap_or(Value::Undefined);
            let Some(Value::String(name)) = args.next() else {
                return Err(Thrown::unsupported(format!("`{function}` without a name")));
            };
            member(&object, &name.to_string_lossy(), args.collect())
        }
        _ => Err(Thrown::unsupported(format!("the function `{function}`"))),
    }
}

/// `client.name(...args)`
fn member(object: &Value, name: &str, args: Vec<Value>) -> Outcome {
    let Some(client) = node::opaque_of::<Client>(object) else {
        js::get(object, name)?;
        return Err(Thrown::unsupported(format!(
            "calling `{name}()` of a value without a type that is no `WebSocket` (ws)"
        )));
    };
    let first = args.first().cloned().unwrap_or(Value::Undefined);
    match name {
        "send" => {
            let options = args.get(1).unwrap_or(&Value::Undefined);
            send(
                &client,
                &first,
                options,
                callback_of(args.get(1..).unwrap_or_default()),
            )?;
        }
        "ping" => control(&client, Control::Ping, &args)?,
        "pong" => control(&client, Control::Pong, &args)?,
        "on" | "addListener" | "once" | "off" | "removeListener" => {
            listener(&client, name, &args)?;
            return Ok(object.clone());
        }
        "terminate" => client.terminate(),
        "close" => {
            let second = args.get(1).cloned().unwrap_or(Value::Undefined);
            close(&client, &first, &second)?;
        }
        _ => return js::get(object, name),
    }
    Ok(Value::Undefined)
}

/// The callback among the arguments of `client.send()`, `ping()` or `pong()`.
fn callback_of(args: &[Value]) -> Option<Function> {
    args.iter().find_map(Value::as_function)
}

/// What `ws` calls when a frame is written, or not.
fn when_written(client: &Client, callback: Function) -> impl FnOnce(bool) + Send + 'static {
    let closed = match client.ready_state() {
        ReadyState::Open => None,
        ReadyState::Closing => Some("2 (CLOSING)"),
        ReadyState::Closed => Some("3 (CLOSED)"),
    };
    move |written| {
        let error = match closed {
            _ if written => Value::Null,
            Some(state) => exception::caught(Thrown::exact_error(format!(
                "Error: WebSocket is not open: readyState {state}"
            ))),
            None => exception::caught(Thrown::error(
                "Error: the client was gone before this was written".to_owned(),
            )),
        };
        ws::call(&callback, vec![error]);
    }
}

/// `client.on(event, function)` and the like. `args[2]` tells the function from others:
/// translated code makes a new one wherever it names it.
fn listener(client: &Client, method: &str, args: &[Value]) -> Result<(), Thrown> {
    let (Some(Value::String(event)), Some(function)) =
        (args.first(), args.get(1).and_then(Value::as_function))
    else {
        return Err(Thrown::unsupported(format!(
            "`{method}()` of a `WebSocket` (ws) with these arguments"
        )));
    };
    // The others are events of a client that connects to a server.
    let Some(event) = On::named(&event.to_string_lossy()) else {
        return Ok(());
    };
    let key = args.get(2).cloned().unwrap_or(Value::Undefined);
    match method {
        "off" | "removeListener" => client.unlisten(event, &key),
        _ => client.listen(Listener::new(event, function, key, method == "once")),
    }
    Ok(())
}

/// `client.ping(data, mask, callback)` and `client.pong()`
fn control(client: &Arc<Client>, control: Control, args: &[Value]) -> Result<(), Thrown> {
    let data = args.first().filter(|data| data.as_function().is_none());
    let bytes = match data {
        Some(data @ Value::Number(_)) => data.to_js_string()?.to_utf8(),
        Some(data) if data.truthy() => node::to_bytes(data, Encoding::Utf8)?,
        _ => Vec::new(),
    };
    if data.is_some()
        && args
            .get(1)
            .is_some_and(|mask| mask.truthy() && mask.as_function().is_none())
    {
        return Err(Thrown::unsupported(
            "`ping()` or `pong()` of a `WebSocket` with `mask`: a server's frames have none"
                .to_owned(),
        ));
    }
    if bytes.len() > 125 && client.ready_state() == ReadyState::Open {
        return Err(Thrown::exact_error(
            "RangeError: The data size must not be greater than 125 bytes".to_owned(),
        ));
    }
    match callback_of(args) {
        Some(callback) => {
            client.control_then(control, &bytes, when_written(client, callback));
        }
        None => client.control(control, &bytes),
    }
    Ok(())
}

/// `client.send(data, options, callback)`
fn send(
    client: &Arc<Client>,
    data: &Value,
    options: &Value,
    callback: Option<Function>,
) -> Result<(), Thrown> {
    let mut chosen = SendOptions::default();
    if matches!(options, Value::Object(_)) && options.as_function().is_none() {
        if js::get(options, "mask")?.truthy() {
            return Err(Thrown::unsupported(
                "`send()` of a `WebSocket` with `mask`: a server's frames have none".to_owned(),
            ));
        }
        // `{ binary: typeof data !== 'string', fin: true, ...options }`
        let own = |name: &str| -> Result<Option<Value>, Thrown> {
            let has = options.has_own(&JsString::from(name));
            has.then(|| js::get(options, name)).transpose()
        };
        chosen.binary = own("binary")?.map(|binary| binary.truthy());
        chosen.fin = own("fin")?.is_none_or(|fin| fin.truthy());
    }
    let (text, bytes);
    let data = match data {
        Value::String(text) => Data::Text(text),
        Value::Number(_) => {
            text = data.to_js_string()?;
            Data::Text(&text)
        }
        // `data || EMPTY_BUFFER`
        _ if !data.truthy() => Data::Binary(&[]),
        _ => {
            bytes = node::to_bytes(data, Encoding::Utf8)?;
            Data::Binary(&bytes)
        }
    };
    match callback {
        Some(callback) => {
            client.send_then(data, chosen, when_written(client, callback));
        }
        None => client.send_with(data, chosen),
    }
    Ok(())
}

/// `client.close(code, reason)`
fn close(client: &Client, code: &Value, reason: &Value) -> Result<(), Thrown> {
    let code = match code {
        Value::Undefined => None,
        // Not a code that ws takes.
        Value::Number(n) if n.fract() != 0.0 || !(0.0..=65535.0).contains(n) => Some(0),
        Value::Number(n) => Some(*n as u16),
        _ => Some(0),
    };
    let reason = match reason {
        Value::Undefined => Vec::new(),
        Value::String(text) => text.to_string_lossy().into_bytes(),
        other => node::bytes_of(other).ok_or_else(|| {
            Thrown::unsupported("`close()` with a reason that is no string".to_owned())
        })?,
    };
    client.close(code, &reason).map_err(|error| {
        let class = match error {
            CloseError::Code => "TypeError",
            CloseError::Reason => "RangeError",
        };
        Thrown::exact_error(format!("{class}: {}", error.message()))
    })
}
