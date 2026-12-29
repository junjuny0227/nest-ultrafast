//! `IoAdapter` of `@nestjs/platform-socket.io`, and the servers, namespaces and sockets of
//! socket.io as the application sees them, on [`crate::socketio`].
//!
//! A gateway hears one namespace of one server. Gateways of the same namespace share its
//! `connection` and `disconnect` streams, so the hooks of all of them run when the first
//! hears of a client, and only then do its messages reach any of them. Unlike `ws`, where
//! one handler takes a message, every handler of an event is a listener of the socket:
//! two of them both run, each with its own bound on how many messages it handles at a time.

use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex, OnceLock, Weak,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};

use super::{
    ACCEPTING, Answers, Gateway, Queue, Releases, SocketIo, arguments, close_queue, connect,
    deliver, emitter, keep_stream, name_of, next_of, option, port_of, refused, report_dropped,
    resolve_limit, run, run_hook,
};
use crate::{
    Outcome,
    exception::{self, Thrown},
    js::{
        self, Function, JsString, Object, Value,
        node::{self, Opaque},
        promise::{self, Promise},
        rx::Subscription,
        timers,
    },
    log::{self, Level},
    pipeline::lock,
    socketio::{
        self, Ack, AckCallback, Admitted, Attached, Broadcast, BroadcastCallback, Conn, Event,
        Flags, Namespace, Refusal, Server, Socket,
    },
    ws::{self, Endpoint, OwnPort, Setup},
};

mod listeners;

use listeners::{Heard, Listeners, When};

const ADAPTER: &str = "IoAdapter";

/// The limits of the adapter, `resolveLimit()` applied.
#[derive(Clone, Copy)]
struct Limits {
    concurrent: f64,
    waiting: f64,
}

/// `SocketModule.register()` with an `IoAdapter`.
pub(super) fn register(
    gateways: Vec<Gateway>,
    adapter: &Value,
    releases: Releases,
    switches: SocketIo,
) -> Result<Setup, Thrown> {
    let limit = |name: &str, default: f64| resolve_limit(&option(adapter, name), default);
    let limits = Limits {
        concurrent: limit("maxConcurrentMessages", 1000.0)?,
        waiting: limit("maxWaitingMessages", 10_000.0)?,
    };
    let mut servers: Vec<Building> = Vec::new();
    for gateway in gateways {
        let (port, options) = arguments(&gateway);
        let port = port_of(&port, gateway.name)?;
        let written = option(&options, "path");
        let path = match &written {
            Value::String(text) => {
                let text = text.to_string_lossy();
                Some(if releases.normalized_paths && !text.is_empty() {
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
                report_dropped(&gateway, &options, port, &written, &servers[at].options);
                at
            }
            None => {
                let server = Building::new(port, path, &options, releases, switches, limits)?;
                ensure_reachable(&server, &servers, switches)?;
                servers.push(server);
                servers.len() - 1
            }
        };
        let server = &servers[at].server;
        let namespace = option(&options, "namespace");
        let (host, value) = if namespace.truthy() {
            let Value::String(name) = &namespace else {
                return Err(Thrown::unsupported(
                    "a `namespace` of `@WebSocketGateway()` that is not a string".to_owned(),
                ));
            };
            let host = server.of(&name.to_string_lossy());
            let value = host.value();
            (host, value)
        } else {
            (server.of("/"), server.value())
        };
        connect(&gateway, &value)?;
        lock(&host.gateways).push(Arc::new(gateway));
    }
    let mut shared = Vec::new();
    let mut own = Vec::new();
    for Building { port, server, .. } in servers {
        if port == 0 {
            shared.push(Arc::clone(&server.server));
        } else {
            let endpoint = Endpoint::SocketIo(Attached::new(vec![Arc::clone(&server.server)]));
            own.push(OwnPort {
                port,
                host: None,
                endpoint,
            });
        }
    }
    Ok(Setup {
        shared: (!shared.is_empty()).then(|| Endpoint::SocketIo(Attached::new(shared))),
        own,
    })
}

/// A server while the gateways are collected.
struct Building {
    port: u16,
    path: Option<String>,
    /// Of the gateway it was made for.
    options: Value,
    /// What engine.io compares the target of a request with.
    prefix: String,
    server: Arc<IoServer>,
}

impl Building {
    fn new(
        port: u16,
        path: Option<String>,
        options: &Value,
        releases: Releases,
        switches: SocketIo,
        limits: Limits,
    ) -> Result<Building, Thrown> {
        let mut given = match options {
            Value::Object(object) => object.borrow().clone(),
            _ => Object::new(),
        };
        if let Some(path) = &path {
            given.set(JsString::from("path"), Value::str(path));
        }
        let parsed = socketio::Options::from_value(
            &Value::from_object(given),
            socketio::Releases {
                strict_payloads: switches.strict_payloads,
            },
            releases.ws,
        )?;
        let start = path.as_deref().unwrap_or("/socket.io");
        let slash = if parsed.add_trailing_slash { "/" } else { "" };
        let prefix = format!("{}{slash}", start.strip_suffix('/').unwrap_or(start));
        Ok(Building {
            port,
            path,
            options: options.clone(),
            prefix,
            server: Arc::new(IoServer {
                server: Server::new(parsed),
                hosts: Mutex::default(),
                value: OnceLock::new(),
                engine: OnceLock::new(),
                limits,
                releases,
                remembers: switches.remembers_disconnects,
            }),
        })
    }
}

/// `ensurePathDoesNotNest()`, and what becomes of such servers without it.
fn ensure_reachable(
    server: &Building,
    others: &[Building],
    switches: SocketIo,
) -> Result<(), Thrown> {
    let Building { port, prefix, .. } = server;
    if *port != 0 {
        return match others.iter().find(|other| other.port == *port) {
            // The second `new Server(port)` cannot listen: an uncaught exception.
            Some(_) => Err(Thrown::error(format!(
                "Error: listen EADDRINUSE: address already in use :::{port} (gateways with a port of their own and different paths each have a server that listens on it)"
            ))),
            None => Ok(()),
        };
    }
    let nested = others.iter().find(|other| {
        other.port == 0
            && (other.prefix.starts_with(&**prefix) || prefix.starts_with(&*other.prefix))
    });
    let Some(Building { prefix: nested, .. }) = nested else {
        return Ok(());
    };
    if !switches.refuses_nested_paths {
        return Err(Thrown::unsupported(format!(
            "gateways on the application's port whose paths lie under each other (\"{prefix}\" and \"{nested}\"), which @nestjs/platform-socket.io refuses from 12.7.0 on,"
        )));
    }
    Err(Thrown::exact_error(format!(
        "Error: A gateway on path \"{prefix}\" cannot share the HTTP server with a gateway on path \"{nested}\", as one path lies under the other. Use namespaces, or paths that do not nest (e.g. \"/ws\" and \"/ws-admin\")."
    )))
}

/// `Server` of socket.io, with its namespaces as the application sees them.
struct IoServer {
    server: Arc<Server>,
    hosts: Mutex<Vec<Arc<Host>>>,
    value: OnceLock<Value>,
    engine: OnceLock<Value>,
    limits: Limits,
    releases: Releases,
    remembers: bool,
}

impl IoServer {
    /// `server.of(name)`: a client may connect to it from now on.
    fn of(self: &Arc<Self>, name: &str) -> Arc<Host> {
        let namespace = self.server.of(name);
        let mut hosts = lock(&self.hosts);
        let known = hosts
            .iter()
            .find(|host| Arc::ptr_eq(&host.namespace, &namespace));
        if let Some(host) = known {
            return Arc::clone(host);
        }
        let host = Arc::new(Host {
            namespace,
            server: Arc::clone(self),
            gateways: Mutex::default(),
            value: OnceLock::new(),
            adapter: OnceLock::new(),
            sockets: Value::from_object(Object::new_collection(false)),
            connections: Mutex::default(),
            middleware: Mutex::default(),
            admitted: Mutex::default(),
            last: Mutex::default(),
        });
        host.namespace.listen(Arc::new(Listener(Arc::clone(&host))));
        hosts.push(Arc::clone(&host));
        host
    }

    fn value(self: &Arc<Self>) -> Value {
        let state = || Arc::clone(self) as Arc<dyn std::any::Any + Send + Sync>;
        let value = || node::open_value("`Server` of socket.io", state(), server_property);
        self.value.get_or_init(value).clone()
    }
}

/// A namespace, its gateways and its clients.
struct Host {
    namespace: Arc<Namespace>,
    server: Arc<IoServer>,
    gateways: Mutex<Vec<Arc<Gateway>>>,
    value: OnceLock<Value>,
    adapter: OnceLock<Value>,
    /// The `Map` that is `namespace.sockets`.
    sockets: Value,
    connections: Mutex<HashMap<String, Arc<Connection>>>,
    /// `namespace.use()`
    middleware: Mutex<Vec<Function>>,
    /// Clients that a middleware saw and that are not connected yet, by their ids.
    admitted: Mutex<HashMap<String, Client>>,
    /// The client each gateway last heard the end of (before 12.6.3).
    last: Mutex<Vec<Option<String>>>,
}

/// A client as the application has it, and its listeners.
type Client = (Value, Arc<Listeners>);

/// [`Host`] as the runtime's module calls it.
struct Listener(Arc<Host>);

/// A client with the messages each handler works on for it.
struct Connection {
    socket: Arc<Socket>,
    value: Value,
    /// The application's own.
    listeners: Arc<Listeners>,
    gateways: Vec<Arc<Gateway>>,
    /// One for each handler of each gateway.
    queues: Vec<Vec<Mutex<Queue<Payload>>>>,
    next: AtomicU64,
    limits: Limits,
    releases: Releases,
    /// The hooks are done, and the handlers listen.
    bound: AtomicBool,
    /// The client left while the hooks ran.
    held: Mutex<Option<&'static str>>,
    /// The gateways that heard of its end.
    told: Mutex<Vec<bool>>,
}

/// What `mapPayload()` makes of an event.
#[derive(Clone)]
struct Payload {
    data: Value,
    /// The function that acknowledges it, or `undefined`.
    ack: Value,
}

impl Host {
    fn value(self: &Arc<Self>) -> Value {
        let state = || Arc::clone(self) as Arc<dyn std::any::Any + Send + Sync>;
        let value = || node::open_value("`Namespace` of socket.io", state(), namespace_property);
        self.value.get_or_init(value).clone()
    }

    fn collection(&self, change: impl FnOnce(&mut js::collections::Table)) {
        if let Value::Object(map) = &self.sockets
            && let Some(table) = map.borrow().collection_mut()
        {
            change(table);
        }
    }

    fn client(self: &Arc<Self>, socket: &Arc<Socket>) -> Client {
        let listeners = Arc::new(Listeners::default());
        let state = SocketState {
            socket: Arc::clone(socket),
            host: Arc::clone(self),
            flags: Mutex::default(),
            listeners: Arc::clone(&listeners),
        };
        let value = node::open_value_with(
            "`Socket` of socket.io",
            Arc::new(state),
            socket_property,
            set_socket_property,
        );
        (value, listeners)
    }

    fn connection(&self, socket: &Socket) -> Option<Arc<Connection>> {
        lock(&self.connections).get(socket.id()).cloned()
    }

    /// `disconnect.next({ client, reason })`: every gateway of the namespace hears of it.
    fn report(&self, connection: &Connection, reason: &'static str) {
        for (at, gateway) in connection.gateways.iter().enumerate() {
            let repeated = if self.server.remembers {
                std::mem::replace(&mut lock(&connection.told)[at], true)
            } else {
                let mut last = lock(&self.last);
                if last.len() <= at {
                    last.resize(at + 1, None);
                }
                let id = connection.socket.id();
                let repeated = last[at].as_deref() == Some(id);
                last[at] = Some(id.to_owned());
                repeated
            };
            if !repeated {
                let args = vec![connection.value.clone(), Value::str(reason)];
                let hook = gateway.handle_disconnect.as_ref();
                run_hook(gateway, hook, "handleDisconnect", args);
            }
        }
    }
}

impl socketio::Gateway for Listener {
    fn admit(&self, socket: &Arc<Socket>, done: Admitted) {
        let functions = lock(&self.0.middleware).clone();
        if functions.is_empty() {
            return done(None);
        }
        let admission = Admission {
            host: Arc::clone(&self.0),
            id: socket.id().to_owned(),
            client: self.0.client(socket),
            functions,
            done: Mutex::new(Some(done)),
        };
        Arc::new(admission).start();
    }

    fn turned_away(&self, socket: &Arc<Socket>) {
        lock(&self.0.admitted).remove(socket.id());
    }

    fn connected(&self, socket: &Arc<Socket>) {
        let host = &self.0;
        let admitted = lock(&host.admitted).remove(socket.id());
        let (value, listeners) = admitted.unwrap_or_else(|| host.client(socket));
        let gateways = lock(&host.gateways).clone();
        let queues = gateways.iter().map(|gateway| {
            let queues = gateway.handlers.iter().map(|_| Mutex::default());
            queues.collect()
        });
        let connection = Arc::new(Connection {
            socket: Arc::clone(socket),
            value: value.clone(),
            listeners,
            queues: queues.collect(),
            next: AtomicU64::new(0),
            limits: host.server.limits,
            releases: host.server.releases,
            bound: AtomicBool::new(false),
            held: Mutex::new(None),
            told: Mutex::new(vec![false; gateways.len()]),
            gateways,
        });
        host.collection(|table| table.set(Value::str(socket.id()), value.clone()));
        lock(&host.connections).insert(socket.id().to_owned(), Arc::clone(&connection));
        if connection.gateways.is_empty() {
            return;
        }
        if !ACCEPTING.load(Ordering::SeqCst) {
            return socket.close_connection();
        }
        let nest_listens = |when| {
            let count = |event: &JsString| nests_own(Some(&connection), event, when);
            connection.listeners.joined(count);
        };
        nest_listens(When::Connection);
        for gateway in &connection.gateways {
            let hook = gateway.handle_connection.as_ref();
            run_hook(gateway, hook, "handleConnection", vec![value.clone()]);
        }
        connection.bound.store(true, Ordering::SeqCst);
        nest_listens(When::Later);
        let held = lock(&connection.held).take();
        if let Some(reason) = held {
            host.report(&connection, reason);
        }
    }

    fn event(&self, socket: &Arc<Socket>, event: Event) {
        let Some(connection) = self.0.connection(socket) else {
            return;
        };
        let ack = OnceLock::new();
        let ack = || {
            let ack = ack.get_or_init(|| event.ack.clone().map(acknowledgement));
            ack.clone()
        };
        let mut own = connection.listeners.hear(&event.name, || {
            event.args.iter().cloned().chain(ack()).collect()
        });
        own.iter_mut().for_each(Heard::early);
        if ending() {
            return;
        }
        connection.hear(&event.name, || {
            let repeats = event.repeats_binary();
            let ack = ack().unwrap_or(Value::Undefined);
            let data = event.data();
            (Payload { data, ack }, repeats)
        });
        if let Some(own) = own {
            own.late();
        }
    }

    fn failed(&self, socket: &Arc<Socket>, message: &str) {
        let Some(connection) = self.0.connection(socket) else {
            return;
        };
        let name = JsString::from("error");
        let error = exception::caught(Thrown::exact_error(format!("Error: {message}")));
        let mut own = connection.listeners.hear(&name, || vec![error.clone()]);
        own.iter_mut().for_each(Heard::early);
        if ending() {
            return;
        }
        connection.hear(&name, || (Payload::of(error), false));
        if let Some(own) = own {
            own.late();
        }
    }

    fn disconnecting(&self, socket: &Arc<Socket>, reason: &'static str) {
        if let Some(connection) = self.0.connection(socket) {
            // `emitReserved("disconnecting", reason, description)`
            let name = JsString::from("disconnecting");
            let args = || end_of(socket, reason);
            let mut own = connection.listeners.hear(&name, args);
            own.iter_mut().for_each(Heard::early);
            if ending() {
                return;
            }
            connection.hear(&name, || (Payload::of(Value::array(args())), false));
            if let Some(own) = own {
                own.late();
            }
        }
    }

    fn disconnected(&self, socket: &Arc<Socket>, reason: &'static str) {
        let host = &self.0;
        let Some(connection) = lock(&host.connections).remove(socket.id()) else {
            return;
        };
        host.collection(|table| {
            table.delete(&Value::str(socket.id()));
        });
        let name = JsString::from("disconnect");
        let mut own = connection.listeners.hear(&name, || end_of(socket, reason));
        if !connection.bound.load(Ordering::SeqCst) {
            if let Some(own) = own {
                own.late();
            }
            // `heldDisconnect`: until every gateway had the connection.
            *lock(&connection.held) = Some(reason);
            return;
        }
        // Each gateway tells the stream they share.
        own.iter_mut().for_each(Heard::first);
        for queues in &connection.queues {
            if ending() {
                return;
            }
            host.report(&connection, reason);
            // The first gateway's listener is older than `handleConnection()`.
            own.iter_mut().for_each(Heard::early);
            for queue in queues {
                close_queue(queue);
            }
        }
        if let Some(own) = own {
            own.late();
        }
    }
}

impl Payload {
    fn of(data: Value) -> Payload {
        Payload {
            data,
            ack: Value::Undefined,
        }
    }
}

const MIDDLEWARE: &str = "a middleware of Socket.IO";

/// A listener threw, which ends the process: in Node nobody behind it hears the event.
fn ending() -> bool {
    crate::boot::exiting().is_some()
}

/// `Namespace.run()`: a client on its way through the middleware.
struct Admission {
    host: Arc<Host>,
    id: String,
    client: Client,
    functions: Vec<Function>,
    done: Mutex<Option<Admitted>>,
}

impl Admission {
    /// It runs in an async function that nobody waits for.
    fn start(self: Arc<Self>) {
        if let Err(thrown) = Arc::clone(&self).run(0) {
            self.stopped(&thrown);
            match thrown {
                Thrown::Unsupported(_) => timers::uncaught_in(MIDDLEWARE, thrown, true),
                // What it did before is done first: `next(); throw ...`.
                thrown => promise::unhandled(thrown),
            }
        }
    }

    /// What a middleware throws goes to who called `next()`.
    fn run(self: Arc<Self>, at: usize) -> Result<(), Thrown> {
        let Some(function) = self.functions.get(at).cloned() else {
            lock(&self.host.admitted).insert(self.id.clone(), self.client.clone());
            self.finish(None);
            return Ok(());
        };
        let client = self.client.0.clone();
        let admission = Arc::clone(&self);
        let called = AtomicBool::new(false);
        let next = Function::new(move |args: Vec<Value>| {
            if called.swap(true, Ordering::SeqCst) {
                return Err(Thrown::unsupported(
                    "calling `next()` of a middleware (socket.io) twice".to_owned(),
                ));
            }
            let error = first(&args);
            if error.truthy() {
                let thrown = matches!(&error, Value::Object(object) if {
                    object.borrow().thrown().is_some_and(|thrown| thrown.has_no_data())
                });
                let data = if thrown {
                    Value::Undefined
                } else {
                    js::get(&error, "data")?
                };
                self.finish(Some((js::get(&error, "message")?, data)));
            } else {
                Arc::clone(&self).run(at + 1)?;
            }
            Ok(Value::Undefined)
        });
        let result = function.call(vec![client, Value::function(next)])?;
        if let Value::Promise(promise) = &result {
            promise.then(move |settled| {
                if let Err(thrown) = settled {
                    admission.stopped(&thrown);
                }
            });
        }
        promise::dropped(result);
        Ok(())
    }

    /// A refusal of nest-ultrafast stopped the middleware, so nothing calls `next()` any
    /// more: the client hears of it. An exception of the application ends the process.
    fn stopped(&self, thrown: &Thrown) {
        if matches!(thrown, Thrown::Unsupported(_)) {
            let message = Value::str("Internal server error");
            self.finish(Some((message, Value::Undefined)));
        }
    }

    fn finish(&self, refusal: Option<Refusal>) {
        if let Some(done) = lock(&self.done).take() {
            done(refusal);
        }
    }
}

/// What `disconnecting` and `disconnect` come with.
fn end_of(socket: &Socket, reason: &'static str) -> Vec<Value> {
    let error = socket.error().map(|message| {
        let error = Thrown::exact_error(format!("Error: {message}"));
        exception::caught(error.unprintable("engine.io's own error, with its fields"))
    });
    vec![Value::str(reason), error.unwrap_or(Value::Undefined)]
}

/// The function a client's event ends with.
fn acknowledgement(ack: Ack) -> Value {
    Value::function(Function::anonymous(move |args| {
        ack.call(args)?;
        Ok(Value::Undefined)
    }))
}

impl Connection {
    /// `fromEvent(socket, message)` of every handler of `name`. `payload`: and whether it
    /// refers to the same bytes twice.
    fn hear(self: &Arc<Self>, name: &JsString, payload: impl FnOnce() -> (Payload, bool)) {
        if !self.bound.load(Ordering::SeqCst) {
            return;
        }
        let mut make = Some(payload);
        let mut made = None;
        for (at, gateway) in self.gateways.iter().enumerate() {
            for (index, handler) in gateway.handlers.iter().enumerate() {
                if name_of(&handler.message) != *name || lock(&self.queues[at][index]).closed {
                    continue;
                }
                if let Some(make) = make.take() {
                    made = Some(make());
                }
                let Some((payload, repeats)) = &made else {
                    return;
                };
                if *repeats {
                    self.cut(&format!(
                        "Disconnecting a client whose \"{name}\" message refers to the same binary data more than once"
                    ));
                } else {
                    self.arrived(at, index, payload.clone());
                }
            }
        }
    }

    /// `disconnectClient()`
    fn cut(&self, warning: &str) {
        if self.socket.is_connected() {
            log::nest(Level::Warn, ADAPTER, warning);
            self.socket.disconnect(true);
        }
    }

    fn arrived(self: &Arc<Self>, at: usize, index: usize, payload: Payload) {
        {
            let mut queue = lock(&self.queues[at][index]);
            let Limits {
                concurrent,
                waiting,
            } = self.limits;
            if queue.active as f64 >= concurrent && queue.waiting.len() as f64 >= waiting {
                drop(queue);
                let message = name_of(&self.gateways[at].handlers[index].message);
                return self.cut(&format!(
                    "Disconnecting a client with more than \"maxWaitingMessages\" ({}) \"{message}\" messages waiting to be handled",
                    js::number::to_string(waiting)
                ));
            }
            queue.waiting.push_back(payload);
        }
        self.drain(at, index);
    }

    fn drain(self: &Arc<Self>, at: usize, index: usize) {
        let queue = &self.queues[at][index];
        if std::mem::replace(&mut lock(queue).draining, true) {
            return;
        }
        while let Some(payload) = next_of(queue, self.limits.concurrent) {
            self.start(at, index, payload);
        }
        lock(queue).draining = false;
    }

    fn start(self: &Arc<Self>, at: usize, index: usize, payload: Payload) {
        let Payload { data, ack } = payload;
        let result = run(
            &self.gateways[at],
            index,
            self.value.clone(),
            data,
            ack.clone(),
            self.releases,
        );
        let answers = Answered {
            connection: Arc::downgrade(self),
            at,
            index,
            id: self.next.fetch_add(1, Ordering::Relaxed),
            ack,
        };
        deliver(result, Arc::new(answers));
    }

    /// The subscriber of `bindMessageHandlers()`.
    fn reply(&self, at: usize, index: usize, ack: &Value, response: Value) -> Result<(), Thrown> {
        let event = js::get(&response, "event")?;
        if event.truthy() {
            let data = js::get(&response, "data")?;
            if let Some(client) = client_of(&self.value) {
                client.emit(&event, vec![data])?;
            }
        } else if !self.gateways[at].handlers[index].acknowledges
            && let Some(ack) = ack.as_function()
        {
            ack.call(vec![response])?;
        }
        Ok(())
    }
}

/// A message of a client on its way back.
struct Answered {
    connection: Weak<Connection>,
    at: usize,
    index: usize,
    id: u64,
    ack: Value,
}

impl Answers for Answered {
    fn adapter(&self) -> &'static str {
        ADAPTER
    }

    fn over(&self) -> bool {
        let connection = self.connection.upgrade();
        connection.is_none_or(|connection| lock(&connection.queues[self.at][self.index]).closed)
    }

    fn answer(&self, value: Value) {
        if let Some(connection) = self.connection.upgrade()
            && let Err(thrown) = connection.reply(self.at, self.index, &self.ack, value)
        {
            log::nest_caught(ADAPTER, &thrown);
        }
    }

    fn keep(&self, stream: Arc<Subscription>) {
        match self.connection.upgrade() {
            Some(connection) => {
                keep_stream(&connection.queues[self.at][self.index], self.id, stream);
            }
            None => stream.unsubscribe(),
        }
    }

    fn done(&self) {
        if let Some(connection) = self.connection.upgrade() {
            {
                let mut queue = lock(&connection.queues[self.at][self.index]);
                queue.streams.remove(&self.id);
                queue.active -= 1;
            }
            connection.drain(self.at, self.index);
        }
    }
}

/// `Socket` of socket.io, as the application has it.
pub(super) struct SocketState {
    socket: Arc<Socket>,
    host: Arc<Host>,
    /// Of `client.volatile` and the like: they hold for what is sent next.
    flags: Mutex<Flags>,
    listeners: Arc<Listeners>,
}

/// `BroadcastOperator` of socket.io.
struct BroadcastState {
    broadcast: Broadcast,
    host: Arc<Host>,
}

/// `namespace.adapter`
struct AdapterState(Arc<Host>);

/// `server.engine`
struct EngineState(Arc<Server>);

/// The client, if it is one of Socket.IO.
pub(super) fn client_of(value: &Value) -> Option<Arc<SocketState>> {
    node::opaque_of::<SocketState>(value)
}

impl SocketState {
    fn take_flags(&self) -> Flags {
        std::mem::take(&mut lock(&self.flags))
    }

    pub(super) fn emit(&self, event: &Value, args: Vec<Value>) -> Result<(), Thrown> {
        self.socket.emit(self.take_flags(), event, args)
    }

    /// `newBroadcastOperator()`
    fn broadcast(&self) -> Value {
        self.wrap(self.socket.broadcast(self.take_flags()))
    }

    fn wrap(&self, broadcast: Broadcast) -> Value {
        operator(broadcast, &self.host)
    }
}

fn operator(broadcast: Broadcast, host: &Arc<Host>) -> Value {
    let state = BroadcastState {
        broadcast,
        host: Arc::clone(host),
    };
    node::open_value(
        "`BroadcastOperator` of socket.io",
        Arc::new(state),
        operator_property,
    )
}

const PACKAGE: &str = "socket.io";

fn socket_property(object: &Opaque, name: &str) -> Option<Outcome> {
    let state = object.state::<SocketState>()?;
    let socket = &state.socket;
    match name {
        "id" => Some(Ok(Value::str(socket.id()))),
        "connected" => Some(Ok(Value::Bool(socket.is_connected()))),
        "disconnected" => Some(Ok(Value::Bool(!socket.is_connected()))),
        "recovered" => Some(Ok(Value::Bool(false))),
        "data" => Some(Ok(socket.data())),
        "handshake" => Some(Ok(socket.handshake().clone())),
        "rooms" => Some(Ok(socket.rooms_set())),
        "nsp" => Some(Ok(state.host.value())),
        "server" => Some(Ok(state.host.server.value())),
        "adapter" => Some(Ok(adapter(&state.host))),
        "broadcast" | "local" => Some(Ok(state.broadcast())),
        "conn" => Some(Ok(conn(socket))),
        "request" => Some(Ok(request(socket))),
        // `volatile` gives the socket itself, which a property does not know: `io.call`.
        "volatile"
        | "client"
        | "pid"
        | "fns"
        | "flags"
        | "acks"
        | "emit"
        | "emitWithAck"
        | "to"
        | "in"
        | "except"
        | "send"
        | "write"
        | "packet"
        | "join"
        | "leave"
        | "leaveAll"
        | "onevent"
        | "ack"
        | "onack"
        | "ondisconnect"
        | "disconnect"
        | "compress"
        | "timeout"
        | "dispatch"
        | "use"
        | "run"
        | "onAny"
        | "prependAny"
        | "offAny"
        | "listenersAny"
        | "onAnyOutgoing"
        | "prependAnyOutgoing"
        | "offAnyOutgoing"
        | "listenersAnyOutgoing"
        | "notifyOutgoingListeners"
        | "newBroadcastOperator"
        | "buildHandshake"
        | "registerAckCallback"
        | "emitReserved"
        | "emitUntyped" => Some(refused(name, "Socket", PACKAGE)),
        _ => emitter(name, "Socket", PACKAGE),
    }
}

/// `Socket` of engine.io.
struct ConnState {
    conn: Conn,
    id: String,
    address: Value,
    /// The transport it had when somebody asked: an upgrade puts another in its place.
    transport: Mutex<Option<(&'static str, Value)>>,
}

/// `conn.transport`: its name.
struct TransportState(&'static str);

/// `client.conn`
fn conn(socket: &Socket) -> Value {
    let address = socket.handshake().get(&JsString::from("address"));
    socket.conn(|conn, id| {
        let state = ConnState {
            conn,
            id: id.to_owned(),
            address: address.unwrap_or(Value::Undefined),
            transport: Mutex::default(),
        };
        node::open_value("`Socket` of engine.io", Arc::new(state), conn_property)
    })
}

fn conn_property(object: &Opaque, name: &str) -> Option<Outcome> {
    let state = object.state::<ConnState>()?;
    match name {
        "id" => Some(Ok(Value::str(&state.id))),
        "protocol" => Some(Ok(Value::Number(4.0))),
        "readyState" => Some(Ok(Value::str(state.conn.ready()))),
        "remoteAddress" => Some(Ok(state.address.clone())),
        "transport" => {
            let mut known = lock(&state.transport);
            let now = state.conn.transport();
            if let Some(name) = now
                && known.as_ref().is_none_or(|(known, _)| *known != name)
            {
                let made = node::open_value(
                    "`Transport` of engine.io",
                    Arc::new(TransportState(name)),
                    transport_property,
                );
                *known = Some((name, made));
            }
            Some(match &*known {
                Some((_, transport)) => Ok(transport.clone()),
                None => refused(
                    "transport` of a connection that is gone: `transport",
                    "Socket",
                    "engine.io",
                ),
            })
        }
        "server"
        | "request"
        | "upgrading"
        | "upgraded"
        | "writeBuffer"
        | "packetsFn"
        | "sentCallbackFn"
        | "cleanupFn"
        | "upgradeTimeoutTimer"
        | "pingTimeoutTimer"
        | "pingIntervalTimer"
        | "_readyState"
        | "onOpen"
        | "onPacket"
        | "onError"
        | "schedulePing"
        | "resetPingTimeout"
        | "setTransport"
        | "onDrain"
        | "_maybeUpgrade"
        | "clearTransport"
        | "onClose"
        | "send"
        | "write"
        | "sendPacket"
        | "flush"
        | "getAvailableUpgrades"
        | "close"
        | "closeTransport" => Some(refused(name, "Socket", "engine.io")),
        _ => emitter(name, "Socket", "engine.io"),
    }
}

fn transport_property(object: &Opaque, name: &str) -> Option<Outcome> {
    let TransportState(transport) = &*object.state::<TransportState>()?;
    match name {
        "name" => Some(Ok(Value::str(transport))),
        "sid" | "protocol" | "writable" | "readyState" | "_readyState" | "discarded" | "parser"
        | "supportsBinary" | "maxHttpBufferSize" | "httpCompression" | "perMessageDeflate"
        | "socket" | "req" | "res" | "dataReq" | "dataRes" | "closeTimeout" | "discard"
        | "onRequest" | "close" | "onError" | "onPacket" | "onData" | "onClose" | "send"
        | "doClose" | "handlesUpgrades" => Some(refused(name, "Transport", "engine.io")),
        _ => emitter(name, "Transport", "engine.io"),
    }
}

/// `client.request`: the request that the connection began with.
fn request(socket: &Socket) -> Value {
    socket.request(|method| {
        let state = super::HandshakeRequest {
            method: Value::str(method),
            handshake: socket.handshake().clone(),
        };
        node::open_value(
            "`IncomingMessage` of node:http",
            Arc::new(state),
            super::handshake_request_property,
        )
    })
}

/// `client.data = value`
fn set_socket_property(object: &Opaque, name: &str, value: &Value) -> bool {
    let state = object.state::<SocketState>();
    let sets = name == "data" && state.is_some();
    if sets && let Some(state) = state {
        state.socket.set_data(value.clone());
    }
    sets
}

fn adapter(host: &Arc<Host>) -> Value {
    let state = || Arc::new(AdapterState(Arc::clone(host)));
    let value = || node::open_value("`Adapter` of socket.io", state(), adapter_property);
    host.adapter.get_or_init(value).clone()
}

fn adapter_property(object: &Opaque, name: &str) -> Option<Outcome> {
    let AdapterState(host) = &*object.state::<AdapterState>()?;
    match name {
        "rooms" => Some(Ok(host.namespace.rooms_map())),
        "sids" => Some(Ok(host.namespace.sids_map())),
        "nsp" => Some(Ok(host.value())),
        "encoder" | "init" | "close" | "serverCount" | "addAll" | "del" | "delAll"
        | "broadcast" | "broadcastWithAck" | "sockets" | "socketRooms" | "fetchSockets"
        | "addSockets" | "delSockets" | "disconnectSockets" | "apply" | "computeExceptSids"
        | "serverSideEmit" | "persistSession" | "restoreSession" => {
            Some(refused(name, "Adapter", PACKAGE))
        }
        _ => emitter(name, "Adapter", PACKAGE),
    }
}

fn engine_property(object: &Opaque, name: &str) -> Option<Outcome> {
    let EngineState(server) = &*object.state::<EngineState>()?;
    match name {
        "clientsCount" => Some(Ok(Value::Number(server.clients_count() as f64))),
        "clients" | "opts" | "middlewares" | "corsMiddleware" | "ws" | "use" | "attach"
        | "close" | "handleRequest" | "handleUpgrade" | "generateId" | "verify" | "init"
        | "cleanup" | "upgrades" | "handshake" | "createTransport" => {
            Some(refused(name, "Server", "engine.io"))
        }
        _ => emitter(name, "Server", "engine.io"),
    }
}

/// The methods that a server and a namespace share.
fn sends(name: &str) -> bool {
    matches!(
        name,
        "to" | "in"
            | "except"
            | "send"
            | "write"
            | "emitWithAck"
            | "serverSideEmit"
            | "serverSideEmitWithAck"
            | "allSockets"
            | "compress"
            | "timeout"
            | "fetchSockets"
            | "socketsJoin"
            | "socketsLeave"
            | "disconnectSockets"
            | "use"
    )
}

fn server_property(object: &Opaque, name: &str) -> Option<Outcome> {
    let server = object.state::<IoServer>()?;
    match name {
        "sockets" => Some(Ok(server.of("/").value())),
        "engine" => {
            let state = || Arc::new(EngineState(Arc::clone(&server.server)));
            let value = || node::open_value("`Server` of engine.io", state(), engine_property);
            Some(Ok(server.engine.get_or_init(value).clone()))
        }
        "volatile" | "local" => namespace_member(&server.of("/"), name),
        "parentNsps"
        | "parentNamespacesFromRegExp"
        | "encoder"
        | "opts"
        | "eio"
        | "httpServer"
        | "of"
        | "serveClient"
        | "path"
        | "connectTimeout"
        | "adapter"
        | "listen"
        | "attach"
        | "attachApp"
        | "initEngine"
        | "attachServe"
        | "serve"
        | "bind"
        | "onconnection"
        | "close" => Some(refused(name, "Server", PACKAGE)),
        _ if sends(name) => Some(refused(name, "Server", PACKAGE)),
        _ => emitter(name, "Server", PACKAGE),
    }
}

fn namespace_property(object: &Opaque, name: &str) -> Option<Outcome> {
    let host = object.state::<Host>()?;
    namespace_member(&host, name)
}

fn namespace_member(host: &Arc<Host>, name: &str) -> Option<Outcome> {
    match name {
        "name" => Some(Ok(Value::String(host.namespace.name().clone()))),
        "sockets" => Some(Ok(host.sockets.clone())),
        "server" => Some(Ok(host.server.value())),
        "adapter" => Some(Ok(adapter(host))),
        "volatile" => {
            let broadcast = host.namespace.broadcast();
            let broadcast = broadcast.with(|flags| flags.volatile = true);
            Some(Ok(operator(broadcast, host)))
        }
        "local" => Some(Ok(operator(host.namespace.broadcast(), host))),
        "run" | "emitReserved" | "emitUntyped" => Some(refused(name, "Namespace", PACKAGE)),
        _ if sends(name) => Some(refused(name, "Namespace", PACKAGE)),
        _ => emitter(name, "Namespace", PACKAGE),
    }
}

fn operator_property(object: &Opaque, name: &str) -> Option<Outcome> {
    let state = object.state::<BroadcastState>()?;
    let broadcast = || state.broadcast.clone();
    match name {
        "volatile" => {
            let broadcast = broadcast().with(|flags| flags.volatile = true);
            Some(Ok(operator(broadcast, &state.host)))
        }
        // There is one process.
        "local" => Some(Ok(operator(broadcast(), &state.host))),
        "adapter"
        | "rooms"
        | "exceptRooms"
        | "flags"
        | "to"
        | "in"
        | "except"
        | "compress"
        | "timeout"
        | "emit"
        | "emitWithAck"
        | "allSockets"
        | "fetchSockets"
        | "socketsJoin"
        | "socketsLeave"
        | "disconnectSockets"
        | "constructor"
        | "toString"
        | "valueOf"
        | "hasOwnProperty"
        | "isPrototypeOf"
        | "propertyIsEnumerable"
        | "toLocaleString" => Some(refused(name, "BroadcastOperator", PACKAGE)),
        _ => None,
    }
}

/// `object.name(...args)`, and `client.volatile`.
pub(super) fn call(args: Vec<Value>) -> Outcome {
    let mut args = args.into_iter();
    let object = args.next().unwrap_or(Value::Undefined);
    let Some(Value::String(name)) = args.next() else {
        return Err(Thrown::unsupported("`io.call` without a name".to_owned()));
    };
    let name = &*name.to_string_lossy();
    let args = args.collect::<Vec<_>>();
    if let Some(client) = client_of(&object) {
        return socket_call(&client, &object, name, args);
    }
    if let Some(state) = node::opaque_of::<BroadcastState>(&object) {
        return broadcast_call(&state.broadcast, &state.host, &object, name, args);
    }
    let host = if let Some(server) = node::opaque_of::<IoServer>(&object) {
        if name == "of" {
            return match &*args {
                [Value::String(name)] => Ok(server.of(&name.to_string_lossy()).value()),
                _ => Err(Thrown::unsupported(
                    "`of()` of a `Server` (socket.io) with a function, a regular expression or a listener"
                        .to_owned(),
                )),
            };
        }
        server.of("/")
    } else if let Some(host) = node::opaque_of::<Host>(&object) {
        host
    } else {
        js::get(&object, name)?;
        return Err(Thrown::unsupported(format!(
            "calling `{name}()` of a value without a type that is no `Socket`, `Server` or `Namespace` (socket.io)"
        )));
    };
    match name {
        "use" => {
            let Some(function) = args.first().and_then(Value::as_function) else {
                return Err(Thrown::unsupported(
                    "`use()` (socket.io) without a function".to_owned(),
                ));
            };
            lock(&host.middleware).push(function);
            Ok(object)
        }
        "send" | "write" => {
            let mut all = vec![Value::str("message")];
            all.extend(args);
            broadcast_call(&host.namespace.broadcast(), &host, &object, "emit", all)?;
            Ok(object)
        }
        "emit" | "emitWithAck" | "to" | "in" | "except" | "compress" | "timeout" | "allSockets"
        | "fetchSockets" | "socketsJoin" | "socketsLeave" | "disconnectSockets" => {
            broadcast_call(&host.namespace.broadcast(), &host, &object, name, args)
        }
        _ => not_called(&object, name),
    }
}

/// `object.name(...args)` with an array in place of the arguments (`emit(event, ...list)`).
pub(super) fn apply(args: Vec<Value>) -> Outcome {
    let mut args = args;
    let Some(Value::Array(list)) = args.pop() else {
        return Err(Thrown::unsupported("`io.apply` without a list".to_owned()));
    };
    args.extend(list.borrow().iter().cloned());
    call(args)
}

/// A method that is not reproduced, or none at all.
fn not_called(object: &Value, name: &str) -> Outcome {
    js::get(object, name)?;
    Err(js::TypeError(format!("{name} is not a function")).into())
}

fn first(args: &[Value]) -> Value {
    args.first().cloned().unwrap_or(Value::Undefined)
}

fn timeout_of(args: &[Value]) -> Result<Option<f64>, Thrown> {
    match first(args) {
        Value::Undefined => Ok(None),
        Value::Number(timeout) => Ok(Some(timeout)),
        _ => Err(Thrown::unsupported(
            "`timeout()` (socket.io) with a value that is not a number".to_owned(),
        )),
    }
}

/// `compress !== false`
fn uncompressed(args: &[Value]) -> bool {
    matches!(args.first(), Some(Value::Bool(false)))
}

fn socket_call(client: &SocketState, object: &Value, name: &str, args: Vec<Value>) -> Outcome {
    let socket = &client.socket;
    let first = || first(&args);
    match name {
        "emit" => {
            emit(client, args)?;
            Ok(Value::Bool(true))
        }
        "send" | "write" => {
            let mut all = vec![Value::str("message")];
            all.extend(args);
            emit(client, all)?;
            Ok(object.clone())
        }
        "emitWithAck" => {
            let answer = Promise::pending();
            let with_error = lock(&client.flags).timeout.is_some();
            let settled = Arc::clone(&answer);
            let callback = Function::new(move |args: Vec<Value>| {
                let mut args = args.into_iter();
                let first = args.next().unwrap_or(Value::Undefined);
                if with_error && first.truthy() {
                    settled.settle(Err(exception::rethrown(&first)));
                } else if with_error {
                    promise::resolve(&settled, args.next().unwrap_or(Value::Undefined));
                } else {
                    promise::resolve(&settled, first);
                }
                Ok(Value::Undefined)
            });
            let mut args = args;
            args.push(Value::function(callback));
            if let Err(thrown) = emit(client, args) {
                answer.settle(Err(thrown));
            }
            Ok(Value::Promise(answer))
        }
        "to" | "in" => {
            let broadcast = socket.broadcast(client.take_flags());
            Ok(client.wrap(broadcast.to(&first())))
        }
        "except" => {
            let broadcast = socket.broadcast(client.take_flags());
            Ok(client.wrap(broadcast.except(&first())))
        }
        "join" => {
            socket.join(&first());
            Ok(Value::Undefined)
        }
        "leave" => {
            socket.leave(&first());
            Ok(Value::Undefined)
        }
        "disconnect" => {
            socket.disconnect(first().truthy());
            Ok(object.clone())
        }
        "volatile" => {
            lock(&client.flags).volatile = true;
            Ok(object.clone())
        }
        "compress" => {
            lock(&client.flags).uncompressed = uncompressed(&args);
            Ok(object.clone())
        }
        "timeout" => {
            lock(&client.flags).timeout = timeout_of(&args)?;
            Ok(object.clone())
        }
        "on" | "addListener" | "once" | "off" | "removeListener" => {
            listener(client, name, &args)?;
            Ok(object.clone())
        }
        // `client.handshake.time`
        "time" => socket.time(),
        _ => not_called(object, name),
    }
}

/// `client.on(event, function)` and the like. `args[2]` tells the function from others:
/// translated code makes a new one wherever it names it.
fn listener(client: &SocketState, method: &str, args: &[Value]) -> Result<(), Thrown> {
    let (Some(Value::String(event)), Some(function)) =
        (args.first(), args.get(1).and_then(Value::as_function))
    else {
        return Err(Thrown::unsupported(format!(
            "`{method}()` of a `Socket` (socket.io) with these arguments"
        )));
    };
    let key = args.get(2).cloned().unwrap_or(Value::Undefined);
    if matches!(method, "off" | "removeListener") {
        client.listeners.remove(event, &key);
        return Ok(());
    }
    let connection = client.host.connection(&client.socket);
    let when = match &connection {
        Some(connection) if !connection.bound.load(Ordering::SeqCst) => When::Connection,
        None if !client.socket.has_left() => When::Admission,
        _ => When::Later,
    };
    let others = nests_own(connection.as_deref(), event, when);
    let once = method == "once";
    client
        .listeners
        .add(event.clone(), function, key, once, when, others);
    Ok(())
}

/// How many listeners of `event` Nest and socket.io have at a client by then.
fn nests_own(connection: Option<&Connection>, event: &JsString, when: When) -> usize {
    let late = when == When::Later;
    let handlers = |name: Option<&JsString>| {
        let gateways = connection
            .into_iter()
            .flat_map(|connection| &connection.gateways);
        gateways
            .flat_map(|gateway| &gateway.handlers)
            .filter(|handler| name.is_none_or(|name| name_of(&handler.message) == *name))
            .count()
    };
    match event.to_string_lossy().as_str() {
        // One of each gateway, and what the streams of its messages end with.
        "disconnect" if late => {
            let gateways = connection.map_or(0, |c| c.gateways.len());
            gateways + usize::from(handlers(None) > 0)
        }
        "disconnect" => usize::from(when == When::Connection),
        "error" => 1 + if late { handlers(Some(event)) } else { 0 },
        _ if late => handlers(Some(event)),
        _ => 0,
    }
}

/// The callback behind the arguments of an `emit()`, if there is one.
fn split(mut args: Vec<Value>) -> (Value, Vec<Value>, Option<Function>) {
    let callback = args.last().and_then(Value::as_function);
    if callback.is_some() {
        args.pop();
    }
    if args.is_empty() {
        return (Value::Undefined, args, callback);
    }
    (args.remove(0), args, callback)
}

/// `socket.emit(event, ...args)`, the last of them perhaps a function.
fn emit(client: &SocketState, args: Vec<Value>) -> Result<(), Thrown> {
    let (event, args, callback) = split(args);
    let Some(callback) = callback else {
        return client.emit(&event, args);
    };
    let flags = client.take_flags();
    let with_error = flags.timeout.is_some();
    let answered: AckCallback = Box::new(move |answer| {
        call_back(
            &callback,
            match answer {
                Ok(args) if with_error => std::iter::once(Value::Null).chain(args).collect(),
                Ok(args) => args,
                Err(thrown) => vec![exception::caught(thrown)],
            },
        );
    });
    let socket = &client.socket;
    socket.emit_with_ack(flags, &event, args, answered)
}

fn broadcast_call(
    broadcast: &Broadcast,
    host: &Arc<Host>,
    object: &Value,
    name: &str,
    args: Vec<Value>,
) -> Outcome {
    let first = || first(&args);
    let next = |broadcast: Broadcast| Ok(operator(broadcast, host));
    match name {
        "to" | "in" => next(broadcast.clone().to(&first())),
        "except" => next(broadcast.clone().except(&first())),
        "compress" => {
            let off = uncompressed(&args);
            next(broadcast.clone().with(|flags| flags.uncompressed = off))
        }
        "timeout" => {
            let timeout = timeout_of(&args)?;
            next(broadcast.clone().with(|flags| flags.timeout = timeout))
        }
        "emit" => {
            let (event, args, callback) = split(args);
            match callback {
                None => broadcast.emit(&event, args)?,
                Some(callback) => {
                    let answered: BroadcastCallback = Box::new(move |error, responses| {
                        let error = error.map_or(Value::Null, exception::caught);
                        call_back(&callback, vec![error, responses]);
                    });
                    broadcast.emit_with_ack(&event, args, answered)?;
                }
            }
            Ok(Value::Bool(true))
        }
        "emitWithAck" => {
            let answer = Promise::pending();
            let settled = Arc::clone(&answer);
            let answered: BroadcastCallback = Box::new(move |error, responses| match error {
                // `err.responses = responses`
                Some(error) => {
                    settled.settle(Err(error.showing_value("responses", responses)));
                }
                None => promise::resolve(&settled, responses),
            });
            let mut args = args.into_iter();
            let event = args.next().unwrap_or(Value::Undefined);
            let sent = broadcast.emit_with_ack(&event, args.collect(), answered);
            if let Err(thrown) = sent {
                answer.settle(Err(thrown));
            }
            Ok(Value::Promise(answer))
        }
        // `Promise.resolve(sids)`
        "allSockets" => {
            let mut sids = Object::new_collection(true);
            if let Some(table) = sids.collection_mut() {
                for socket in broadcast.in_rooms() {
                    table.set(Value::str(socket.id()), Value::Undefined);
                }
            }
            let sids = Value::from_object(sids);
            Ok(Value::Promise(Promise::settled(Ok(sids))))
        }
        "fetchSockets" => {
            let found = broadcast.selected();
            let found = found.iter().filter_map(|socket| host.connection(socket));
            let found = Value::array(found.map(|client| client.value.clone()).collect());
            // `adapter.fetchSockets(...).then(...)`
            Ok(js::async_fn(async move {
                js::await_value(Value::Promise(Promise::settled(Ok(found)))).await
            }))
        }
        "socketsJoin" => {
            broadcast.sockets_join(&first());
            Ok(Value::Undefined)
        }
        "socketsLeave" => {
            broadcast.sockets_leave(&first());
            Ok(Value::Undefined)
        }
        "disconnectSockets" => {
            broadcast.disconnect_sockets(first().truthy());
            Ok(Value::Undefined)
        }
        _ => not_called(object, name),
    }
}

/// Calls the function that an `emit()` ended with. Nothing in socket.io catches what it
/// throws.
fn call_back(callback: &Function, args: Vec<Value>) {
    const WHAT: &str = "a callback of `emit()`";
    match callback.call(args) {
        Ok(result) => promise::dropped(result),
        Err(thrown) => timers::uncaught_in(WHAT, thrown, false),
    }
}

/// `ack(...args)`: calls the function that `@Ack()` gave.
pub(super) fn acknowledge(args: Vec<Value>) -> Outcome {
    let mut args = args.into_iter();
    let ack = args.next().unwrap_or(Value::Undefined);
    let Some(Value::String(name)) = args.next() else {
        return Err(Thrown::unsupported(
            "`io.acknowledge` without a name".to_owned(),
        ));
    };
    match ack.as_function() {
        Some(ack) => ack.call(args.collect()),
        // The name is that of the parameter, so this is V8's text.
        None => Err(Thrown::exact_error(format!(
            "TypeError: {name} is not a function"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a client hears when `middleware` is all there is.
    fn admitted(middleware: Function) -> Option<Option<Refusal>> {
        let switches = SocketIo {
            strict_payloads: true,
            refuses_nested_paths: true,
            remembers_disconnects: true,
        };
        let limits = Limits {
            concurrent: 100.0,
            waiting: 1000.0,
        };
        let options = Value::Undefined;
        let building = Building::new(0, None, &options, Releases::LATEST, switches, limits);
        let heard = Arc::new(Mutex::new(None));
        let hears = Arc::clone(&heard);
        let admission = Admission {
            host: building.unwrap().server.of("/"),
            id: "id".to_owned(),
            client: (Value::Undefined, Arc::default()),
            functions: vec![middleware],
            done: Mutex::new(Some(Box::new(move |refusal| {
                *lock(&hears) = Some(refusal);
            }))),
        };
        Arc::new(admission).start();
        promise::run_microtasks();
        lock(&heard).take()
    }

    #[test]
    fn a_client_whose_middleware_is_stopped_by_a_refusal_hears_an_error() {
        let refused = || Err(Thrown::unsupported("this".to_owned()));
        let told = |heard: Option<Option<Refusal>>| {
            let (message, data) = heard.unwrap().unwrap();
            assert!(matches!(message, Value::String(m) if m.eq_str("Internal server error")));
            assert!(matches!(data, Value::Undefined));
        };
        told(admitted(Function::new(move |_| refused())));
        told(admitted(Function::new(move |_| {
            Ok(js::async_fn(async move { refused() }))
        })));
        // `next()`, then a refusal: it is connected already.
        let next = admitted(Function::new(move |args| {
            args[1].as_function().unwrap().call(Vec::new())?;
            refused()
        }));
        assert!(matches!(next, Some(None)));
        // A middleware that never calls it.
        assert!(admitted(Function::new(|_| Ok(Value::Undefined))).is_none());
    }
}
