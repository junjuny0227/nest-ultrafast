//! The port of engine.io, socket.io and `IoAdapter` ([`nest_ultrafast_runtime::socketio`],
//! M24) against the installed packages: tests/socketio/oracle.mjs drives raw clients, with
//! written and generated packets and requests, and the real client, against this process's
//! servers and against the same small application on the real adapter.
//! tests/socketio/parsers.mjs gives the parsers alone what they read and write.
//!
//! Needs `node` on PATH and `npm install` at the repository root. `NEST_ULTRAFAST_IO_DIR`
//! names another directory whose `node_modules` to compare with, `NEST_ULTRAFAST_IO_SEED`
//! another seed, `NEST_ULTRAFAST_IO_ONLY` a part of the names of the cases to run.

#![cfg(feature = "socketio")]

use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, Mutex},
    time::Duration,
};

use nest_ultrafast_runtime::{
    App, Method, Port, Route, Value,
    js::{JsString, Object, json, node, promise::Promise},
    socketio::{
        Attached, Event, Flags, Gateway, Options, Releases, Server, Socket, TransportName, probe,
    },
    ws::{Endpoint, OwnPort, Setup},
};
use serde_json::{Value as Json, json};
use sha1::{Digest, Sha1};

/// What the application saw: the client's id, and a line as the oracle writes it.
type Log = Arc<Mutex<Vec<(String, String)>>>;

const EVENTS: [&str; 33] = [
    "echo",
    "ack",
    "soon",
    "sooner",
    "join",
    "leave",
    "rooms",
    "to",
    "in",
    "except",
    "others",
    "all",
    "move",
    "throw out",
    "volatile",
    "volatile all",
    "ask",
    "ask in time",
    "ask all",
    "kick",
    "kick all",
    "big",
    "small",
    "burst",
    "bytes",
    "send back",
    "reserved",
    "handshake",
    "data",
    "error",
    "5",
    "",
    "null",
];

struct Application {
    log: Log,
}

fn text(value: &Value) -> String {
    let text = json::stringify(value).unwrap();
    text.map_or_else(|| "undefined".to_owned(), |text| text.to_string_lossy())
}

fn shown(value: &Value) -> String {
    let Ok(Some(json)) = json::stringify(value) else {
        panic!("{value:?} is no JSON");
    };
    if json.len() <= 400 {
        return json.to_string_lossy();
    }
    let digest = Sha1::digest(json.to_utf8());
    let digest = digest.iter().map(|byte| format!("{byte:02x}"));
    format!("{} {}", json.len(), digest.collect::<String>())
}

fn property(value: &Value, name: &str) -> Value {
    value.get(&JsString::from(name)).unwrap()
}

fn number(value: Option<&Value>) -> f64 {
    match value {
        Some(Value::Number(n)) => *n,
        _ => 0.0,
    }
}

/// `Promise.resolve().then(...)`, `turns` times.
fn soon(turns: usize, job: impl FnOnce() + Send + 'static) {
    Promise::settled(Ok(Value::Undefined)).then(move |_| {
        if turns > 1 {
            soon(turns - 1, job);
        } else {
            job();
        }
    });
}

impl Application {
    fn note(log: &Log, socket: &Socket, line: String) {
        let id = match property(&property(socket.handshake(), "query"), "id") {
            Value::String(id) => id.to_string_lossy(),
            _ => String::new(),
        };
        log.lock().unwrap().push((id, line));
    }

    fn handle(&self, socket: &Arc<Socket>, event: Event) {
        let log = Arc::clone(&self.log);
        let Event { name, args, ack } = event;
        let plain = Flags::default();
        let say = |event: &str, args: Vec<Value>| {
            socket.emit(plain, &Value::str(event), args).unwrap();
        };
        let namespace = Arc::clone(socket.namespace());
        let everybody = || namespace.broadcast();
        let others = || socket.broadcast(plain);
        let first = args.first().cloned().unwrap_or(Value::Undefined);
        let second = args.get(1).cloned().unwrap_or(Value::Undefined);
        let said = Value::str("said");
        let volatile = Flags {
            volatile: true,
            ..plain
        };
        match &*name.to_string_lossy() {
            "echo" => say("echo", args),
            "ack" => {
                if let Some(ack) = ack {
                    ack.call(args).unwrap();
                    ack.call(vec![Value::str("again")]).unwrap();
                }
            }
            event @ ("soon" | "sooner") => {
                let turns = if event == "soon" { 1 } else { 2 };
                let (socket, event) = (Arc::clone(socket), Value::str(event));
                soon(turns, move || socket.emit(plain, &event, args).unwrap());
            }
            "join" => socket.join(&first),
            "leave" => socket.leave(&first),
            "rooms" => say("rooms", vec![Value::array(socket.rooms())]),
            "to" => others().to(&first).emit(&said, vec![second]).unwrap(),
            "in" => everybody().to(&first).emit(&said, vec![second]).unwrap(),
            "except" => {
                let third = args.get(2).cloned().unwrap_or(Value::Undefined);
                let chosen = everybody().to(&first).except(&second);
                chosen.emit(&said, vec![third]).unwrap();
            }
            "others" => others().emit(&said, vec![first]).unwrap(),
            "all" => namespace.emit(&said, args).unwrap(),
            "move" => {
                everybody().to(&first).sockets_join(&second);
                everybody().to(&second).sockets_leave(&first);
            }
            "throw out" => everybody().to(&first).disconnect_sockets(second.truthy()),
            "volatile" => {
                for event in ["v1", "v2"] {
                    socket.emit(volatile, &Value::str(event), vec![]).unwrap();
                }
                let socket = Arc::clone(socket);
                soon(1, move || {
                    socket.emit(volatile, &Value::str("v3"), vec![]).unwrap();
                });
            }
            "volatile all" => {
                for event in ["v1", "v2"] {
                    let to = everybody().with(|flags| flags.volatile = true);
                    to.emit(&Value::str(event), vec![]).unwrap();
                }
            }
            "ask" => {
                let asked = Arc::clone(socket);
                let callback = Box::new(move |answer: Result<Vec<Value>, _>| {
                    let answer = Value::array(answer.expect("there is no time limit"));
                    Self::note(&log, &asked, format!("answer {}", text(&answer)));
                });
                let question = Value::str("question");
                socket
                    .emit_with_ack(plain, &question, vec![first], callback)
                    .unwrap();
            }
            "ask in time" => {
                let asked = Arc::clone(socket);
                let callback = Box::new(move |answer: Result<Vec<Value>, _>| {
                    let line = match answer {
                        Ok(answer) => format!("answer null {}", text(&Value::array(answer))),
                        Err(thrown) => format!("answer {} []", error_text(&thrown)),
                    };
                    Self::note(&log, &asked, line);
                });
                let flags = Flags {
                    timeout: Some(60.0),
                    ..plain
                };
                let question = Value::str("question");
                socket
                    .emit_with_ack(flags, &question, vec![first], callback)
                    .unwrap();
            }
            "ask all" => {
                let asked = Arc::clone(socket);
                let timeout = Some(number(Some(&second)));
                let to = everybody().to(&first).with(|flags| flags.timeout = timeout);
                let callback = Box::new(move |error: Option<_>, answers: Value| {
                    let error = error.map_or("null".to_owned(), |error| error_text(&error));
                    Self::note(&log, &asked, format!("answers {error} {}", text(&answers)));
                    let count = property(&answers, "length");
                    asked
                        .emit(plain, &Value::str("asked"), vec![count])
                        .unwrap();
                });
                to.emit_with_ack(&Value::str("question"), vec![], callback)
                    .unwrap();
            }
            "kick" => {
                say("bye", vec![]);
                socket.disconnect(false);
                say("late", vec![]);
                let (connected, rooms) = (socket.is_connected(), socket.rooms().len());
                Self::note(&log, socket, format!("state {connected} {rooms}"));
            }
            "kick all" => {
                say("bye", vec![Value::Number(1.0)]);
                say("bye", vec![Value::Number(2.0)]);
                socket.disconnect(true);
            }
            "big" => say(
                "big",
                vec![Value::str(&"é".repeat(number(Some(&first)) as usize))],
            ),
            "small" => {
                let flags = Flags {
                    uncompressed: true,
                    ..plain
                };
                let big = Value::str(&"x".repeat(number(Some(&first)) as usize));
                socket.emit(flags, &Value::str("big"), vec![big]).unwrap();
            }
            "burst" => {
                for i in 0..number(Some(&first)) as usize {
                    say("n", vec![Value::Number(i as f64)]);
                }
            }
            "bytes" => {
                let deep = vec![
                    node::buffer(vec![]),
                    Value::object(vec![("d", Value::date(0.0))]),
                ];
                let deep =
                    Value::object(vec![("deep", Value::array(deep)), ("no", Value::Undefined)]);
                say("bytes", vec![node::buffer(vec![1, 2, 255]), deep]);
            }
            "send back" => {
                let to = everybody().to(&Value::str(socket.id()));
                to.emit(&Value::str("back"), args).unwrap();
            }
            "reserved" => {
                for event in ["connect", "disconnecting", "newListener"] {
                    let thrown = socket.emit(plain, &Value::str(event), vec![]).unwrap_err();
                    Self::note(&log, socket, format!("threw {}", error_text(&thrown)));
                }
                let thrown = namespace.emit(&Value::str("disconnect"), vec![]);
                let thrown = error_text(&thrown.unwrap_err());
                Self::note(&log, socket, format!("threw {thrown}"));
            }
            "handshake" => {
                let handshake = socket.handshake();
                let mut rest = Object::new();
                for name in ["headers", "xdomain", "secure", "url", "query", "auth"] {
                    rest.set(JsString::from(name), property(handshake, name));
                }
                let address = property(handshake, "address").to_js_string().unwrap();
                let local = address.to_string_lossy().ends_with("127.0.0.1");
                let kind = |name: &str| match property(handshake, name) {
                    Value::String(_) => Value::str("string"),
                    Value::Number(_) => Value::str("number"),
                    _ => Value::Undefined,
                };
                say(
                    "handshake",
                    vec![
                        socket.time().map_or(Value::str("string"), |_| kind("time")),
                        kind("issued"),
                        Value::Bool(local),
                        Value::from_object(rest),
                    ],
                );
            }
            "data" => {
                let data = socket.data();
                say("data", vec![data.clone()]);
                let n = number(Some(&property(&data, "n"))) + 1.0;
                let Value::Object(data) = data else {
                    unreachable!()
                };
                data.borrow().set(JsString::from("n"), Value::Number(n));
            }
            _ => {}
        }
    }
}

fn error_text(thrown: &nest_ultrafast_runtime::Thrown) -> String {
    thrown.report()
}

impl Gateway for Application {
    fn connected(&self, socket: &Arc<Socket>) {
        let auth = property(socket.handshake(), "auth");
        let name = socket.namespace().name().to_string_lossy();
        let line = format!("connect {name} {}", shown(&auth));
        Self::note(&self.log, socket, line);
        let hello = property(&auth, "hello");
        if hello.truthy() {
            socket
                .emit(Flags::default(), &Value::str("hello"), vec![hello])
                .unwrap();
        }
        if let Value::Bool(close) = property(&auth, "kick") {
            socket.disconnect(close);
        }
    }

    fn event(&self, socket: &Arc<Socket>, event: Event) {
        let name = event.name.to_string_lossy();
        if !EVENTS.contains(&&*name) {
            return;
        }
        let args = shown(&Value::array(event.args.clone()));
        let line = format!("event {name} {args} {}", event.ack.is_some());
        Self::note(&self.log, socket, line);
        self.handle(socket, event);
    }

    fn failed(&self, socket: &Arc<Socket>, message: &str) {
        Self::note(&self.log, socket, format!("event error {message} false"));
    }

    fn disconnecting(&self, socket: &Arc<Socket>, reason: &'static str) {
        let line = format!("disconnecting {reason} {}", socket.rooms().len());
        Self::note(&self.log, socket, line);
    }

    fn disconnected(&self, socket: &Arc<Socket>, reason: &'static str) {
        let name = socket.namespace().name().to_string_lossy();
        let (connected, rooms) = (socket.is_connected(), socket.rooms().len());
        let line = format!("disconnect {name} {reason} {connected} {rooms}");
        Self::note(&self.log, socket, line);
    }
}

fn free_ports<const N: usize>() -> [u16; N] {
    let listeners = [(); N].map(|()| TcpListener::bind("[::]:0").unwrap());
    listeners.map(|listener| listener.local_addr().unwrap().port())
}

/// `version` of a package that `modules`, or the package in front of it, has.
fn version(path: &Path) -> Option<Vec<u32>> {
    let text = std::fs::read(path.join("package.json")).ok()?;
    let package: Json = serde_json::from_slice(&text).unwrap();
    let version = package["version"].as_str().unwrap();
    Some(version.split('.').map(|n| n.parse().unwrap()).collect())
}

/// What the build computes from the installed packages.
fn releases(dir: &Path) -> (Releases, nest_ultrafast_runtime::ws::Releases) {
    let modules = dir.join("node_modules");
    let find = |name: &str, of: &str| {
        let nested = modules.join(of).join("node_modules").join(name);
        version(&nested).or_else(|| version(&modules.join(name)))
    };
    let parser = find("socket.io-parser", "socket.io").expect("socket.io is installed");
    let ws = find("ws", "engine.io").expect("ws is installed");
    let ours = Releases {
        strict_payloads: parser >= vec![4, 2, 8],
    };
    let ws = nest_ultrafast_runtime::ws::Releases {
        refused_close_stays_open: ws >= vec![8, 22, 0],
        pong_limit: ws >= vec![8, 23, 0],
        exact_version: ws >= vec![8, 23, 2],
        upgrade_on_426: ws >= vec![8, 23, 3],
        allow_on_405: ws >= vec![8, 23, 4],
        ..nest_ultrafast_runtime::ws::Releases::LATEST
    };
    (ours, ws)
}

/// The options objects of the oracle's servers.
fn options() -> Vec<Json> {
    let fast = json!({
        "path": "/fast/", "pingInterval": 200, "pingTimeout": 150, "upgradeTimeout": 250,
        "connectTimeout": 300, "httpRequestBodyTimeout": 300, "maxHttpBufferSize": 1000,
    });
    let ws = json!({
        "path": "/ws", "transports": ["websocket", "polling"],
        "cors": { "origin": true, "credentials": true, "exposedHeaders": ["x-a", "x-b"] },
    });
    let ck = json!({
        "path": "/ck", "cookie": { "name": "sid", "maxAge": 60 }, "addTrailingSlash": false,
        "allowUpgrades": false, "httpCompression": { "threshold": 200 },
        "cors": {
            "origin": ["http://a", "http://b"], "methods": ["GET"], "maxAge": 5,
            "optionsSuccessStatus": 200,
        },
    });
    let raw = json!({
        "path": "/raw", "httpCompression": false, "transports": ["polling"], "cookie": true,
    });
    vec![
        json!({ "cors": { "origin": "*" } }),
        json!({ "path": "/plain", "serveClient": false }),
        fast,
        ws,
        ck,
        raw,
    ]
}

fn parsed(json: &Json) -> Value {
    json::parse(&JsString::from(json.to_string())).unwrap()
}

/// Starts the application; its port, and that of a gateway of its own.
fn serve(dir: &Path) -> [u16; 3] {
    let ports @ [shared_port, own, silent] = free_ports();
    let log = Log::default();
    let (releases, ws) = releases(dir);
    let server = |json: &Json| {
        let options = Options::from_value(&parsed(json), releases, ws).unwrap();
        let server = Server::new(options);
        for name in ["/", "chat"] {
            let log = Arc::clone(&log);
            server.of(name).listen(Arc::new(Application { log }));
        }
        server
    };
    let shared = Attached::new(options().iter().map(server).collect());
    let own = [
        (own, json!({})),
        (silent, json!({ "transports": ["polling"] })),
    ];
    let own = own.map(|(port, options)| OwnPort {
        port,
        host: None,
        endpoint: Endpoint::SocketIo(Attached::new(vec![server(&options)])),
    });
    let closes = Setup {
        shared: Some(Endpoint::SocketIo(shared.clone())),
        own: vec![],
    };
    let reply = |json: Json| Ok(Value::str(&json.to_string()));
    let app = App::new(Port::fixed(shared_port))
        .websockets(Setup {
            shared: Some(Endpoint::SocketIo(shared)),
            own: own.into(),
        })
        .route(Route::new(Method::Get, "/log/:id", 200, {
            let log = Arc::clone(&log);
            move |request| {
                let Value::String(id) = request.param("id") else {
                    unreachable!()
                };
                let id = id.to_string_lossy();
                let log = log.lock().unwrap();
                let lines = log.iter().filter(|(of, _)| *of == id);
                reply(json!(lines.map(|(_, line)| line).collect::<Vec<_>>()))
            }
        }))
        .route(Route::new(Method::Get, "/close", 200, move |_| {
            nest_ultrafast_runtime::realm::released(|| {
                nest_ultrafast_runtime::io::block_on(closes.close(|_| {}));
            });
            reply(json!([]))
        }));
    std::thread::spawn(move || app.run());
    for port in ports {
        let connected = (0..1000).any(|_| {
            std::thread::sleep(Duration::from_millis(5));
            TcpStream::connect(("127.0.0.1", port)).is_ok()
        });
        assert!(connected, "nobody listens on {port}");
    }
    ports
}

fn directory() -> PathBuf {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    std::env::var_os("NEST_ULTRAFAST_IO_DIR").map_or(root, PathBuf::from)
}

fn node(script: &str, args: &[String]) -> Json {
    let script = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(script);
    let output = Command::new("node")
        .arg(script)
        .arg(directory())
        .args(args)
        .output()
        .expect("run node");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    if std::env::var_os("NEST_ULTRAFAST_IO_TIMES").is_some() {
        eprintln!("{stderr}");
    }
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn clients_get_what_socket_io_gives_them() {
    let ports = serve(&directory());
    let oracle = node(
        "tests/socketio/oracle.mjs",
        &ports.map(|port| port.to_string()),
    );
    let wrong = oracle["wrong"].as_array().unwrap();
    let shown = wrong.iter().take(12).map(|text| text.as_str().unwrap());
    let shown = shown.collect::<Vec<_>>().join("\n");
    println!(
        "{} cases ({} twice), node {}, {}",
        oracle["ran"], oracle["repeated"], oracle["node"], oracle["versions"]
    );
    assert!(wrong.is_empty(), "{} differences:\n{shown}", wrong.len());
    let only = std::env::var_os("NEST_ULTRAFAST_IO_ONLY").is_some();
    assert!(only || oracle["ran"].as_u64().unwrap() > 1900);
}

fn units(json: &Json) -> JsString {
    let units = json.as_array().unwrap().iter();
    JsString::from_units(units.map(|unit| unit.as_u64().unwrap() as u16).collect())
}

#[test]
fn parsers_read_and_write_as_the_installed_ones() {
    let (releases, _) = releases(&directory());
    let oracle = node("tests/socketio/parsers.mjs", &[]);
    let mut wrong = Vec::new();
    let mut ran = 0;
    let mut compare = |name: &str, given: &Json, node: &Json, ours: Json| {
        ran += 1;
        if *node != ours {
            wrong.push(format!("{name} {given}\n  node: {node}\n  ours: {ours}"));
        }
    };
    let cases = |name: &str| oracle[name].as_array().unwrap().clone();
    for case in cases("decode") {
        let messages = case["given"].as_array().unwrap().iter();
        let messages = messages.map(|message| match message.get("bytes") {
            Some(bytes) => Err(units(bytes)
                .units()
                .iter()
                .map(|&unit| unit as u8)
                .collect()),
            None => Ok(units(&message["text"])),
        });
        let ours = probe::decode_all(messages.collect(), releases);
        compare("decode", &case["shown"], &case["gives"], json!(ours));
    }
    for case in cases("payload") {
        let (packets, back) = probe::payload(&units(&case["given"]));
        let ours = json!([packets, back.to_string_lossy()]);
        compare("payload", &case["shown"], &case["gives"], ours);
    }
    for case in cases("encode") {
        let data = revive(&json::parse(&units(&case["given"])).unwrap());
        let id = case["id"].as_f64();
        let namespace = case["nsp"].as_str().unwrap();
        let ours = probe::encode_event(namespace, id, data).unwrap();
        compare("encode", &case["shown"], &case["gives"], json!(ours));
    }
    let shown = wrong
        .iter()
        .take(12)
        .cloned()
        .collect::<Vec<_>>()
        .join("\n");
    println!("{ran} cases, {}", oracle["versions"]);
    assert!(wrong.is_empty(), "{} differences:\n{shown}", wrong.len());
    assert!(ran > 20_000);
}

/// `{ $bytes: [...] }` is a `Buffer`, `{ $date: ms }` a `Date`.
fn revive(value: &Value) -> Value {
    match value {
        Value::Array(items) => Value::array(items.borrow().iter().map(revive).collect()),
        Value::Object(object) => {
            let entries = object.borrow();
            let entries = entries
                .entries()
                .map(|(key, item)| (key.clone(), item.clone()));
            let entries = entries.collect::<Vec<_>>();
            if let [(key, inner)] = entries.as_slice() {
                if key.eq_str("$bytes") {
                    let Value::Array(bytes) = inner else {
                        unreachable!()
                    };
                    let bytes = bytes.borrow();
                    let bytes = bytes.iter().map(|byte| number(Some(byte)) as u8);
                    return node::buffer(bytes.collect());
                }
                if key.eq_str("$date") {
                    return Value::date(number(Some(inner)));
                }
            }
            let mut copy = Object::new();
            for (key, item) in entries {
                copy.set(key, revive(&item));
            }
            Value::from_object(copy)
        }
        other => other.clone(),
    }
}

/// What this module does not do is refused, by name.
#[test]
fn options_that_are_not_supported_are_refused() {
    let read = |json: Json| {
        let ws = nest_ultrafast_runtime::ws::Releases::LATEST;
        Options::from_value(&parsed(&json), Releases::LATEST, ws)
    };
    for (options, name) in [
        (json!({ "allowEIO3": true }), "allowEIO3"),
        (json!({ "perMessageDeflate": true }), "perMessageDeflate"),
        (
            json!({ "perMessageDeflate": { "threshold": 1 } }),
            "perMessageDeflate",
        ),
        (
            json!({ "connectionStateRecovery": {} }),
            "connectionStateRecovery",
        ),
        (json!({ "transports": ["webtransport"] }), "transports"),
        (json!({ "transports": "polling" }), "transports"),
        (json!({ "pingInterval": "1" }), "pingInterval"),
        (json!({ "maxHttpBufferSize": 1e10 }), "maxHttpBufferSize"),
        (json!({ "adapter": 1 }), "adapter"),
        (
            json!({ "httpCompression": { "level": 1 } }),
            "httpCompression.level",
        ),
        (json!({ "cookie": { "expires": 1 } }), "cookie.expires"),
        (json!({ "wat": 1 }), "wat"),
    ] {
        let refused = read(options).unwrap_err();
        let expected = format!("the Socket.IO option `{name}`");
        assert!(
            matches!(&refused, nest_ultrafast_runtime::Thrown::Unsupported(what) if *what == expected),
            "{refused:?}"
        );
    }
    let read = read(json!({
        "namespace": "a", "allowEIO3": false, "path": "", "connectTimeout": 0,
        "transports": ["websocket"], "cors": true,
    }));
    let read = read.unwrap();
    assert_eq!(read.path, "/socket.io");
    assert_eq!(read.connect_timeout, 45_000.0);
    assert_eq!(read.transports, [TransportName::WebSocket]);
    assert!(read.cors.is_some());
}

/// Any thread may use the handles, in no turn: nothing is lost, waits for ever, or comes in
/// another order than its thread sent it.
#[test]
fn handles_work_from_any_thread() {
    const THREADS: usize = 8;
    const EVENTS: usize = 200;
    let [port] = free_ports();
    let server = Server::new(Options::default());
    let namespace = server.of("/");
    let log = Log::default();
    namespace.listen(Arc::new(Application {
        log: Arc::clone(&log),
    }));
    let setup = Setup {
        shared: Some(Endpoint::SocketIo(Attached::new(vec![server]))),
        own: vec![],
    };
    std::thread::spawn(move || App::new(Port::fixed(port)).websockets(setup).run());
    let connect = || {
        std::thread::sleep(Duration::from_millis(5));
        TcpStream::connect(("127.0.0.1", port)).ok()
    };
    let mut writer = (0..1000).find_map(|_| connect()).expect("it listens");
    let wait = Some(Duration::from_secs(20));
    writer.set_read_timeout(wait).unwrap();
    let mut reader = BufReader::new(writer.try_clone().unwrap());
    let head = "GET /socket.io/?EIO=4&transport=websocket HTTP/1.1\r\nHost: h\r\n\
        Upgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\n\
        Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n";
    writer.write_all(head.as_bytes()).unwrap();
    let mut line = String::new();
    while line != "\r\n" {
        line.clear();
        reader.read_line(&mut line).unwrap();
    }
    let mut frame = || {
        let mut head = [0; 2];
        reader.read_exact(&mut head).unwrap();
        // Every frame here is short.
        let mut data = vec![0; usize::from(head[1])];
        reader.read_exact(&mut data).unwrap();
        String::from_utf8(data).unwrap()
    };
    assert!(frame().starts_with("0{"));
    writer.write_all(b"\x81\x82\0\0\0\x0040").unwrap();
    assert!(frame().starts_with("40{"));
    let threads = (0..THREADS).map(|thread| {
        let namespace = Arc::clone(&namespace);
        std::thread::spawn(move || {
            let socket = namespace.sockets().remove(0);
            let room = Value::str("room");
            for n in 0..EVENTS {
                let args = vec![Value::Number(thread as f64), Value::Number(n as f64)];
                match n % 3 {
                    0 => namespace.emit(&Value::str("n"), args).unwrap(),
                    1 => socket
                        .emit(Flags::default(), &Value::str("n"), args)
                        .unwrap(),
                    _ => {
                        socket.join(&room);
                        let to = namespace.broadcast().to(&Value::str(socket.id()));
                        to.emit(&Value::str("n"), args).unwrap();
                    }
                }
            }
        })
    });
    let threads = threads.collect::<Vec<_>>();
    let mut came = [0; THREADS];
    for _ in 0..THREADS * EVENTS {
        let event = frame();
        let args = event.strip_prefix(r#"42["n","#).unwrap();
        let (thread, n) = args.trim_end_matches(']').split_once(',').unwrap();
        let thread = thread.parse::<usize>().unwrap();
        assert_eq!(n.parse::<usize>().unwrap(), came[thread]);
        came[thread] += 1;
    }
    for thread in threads {
        thread.join().unwrap();
    }
    namespace.sockets()[0].disconnect(true);
    // Nothing is left to a later turn: `disconnect()` has told the gateway.
    let log = log.lock().unwrap();
    assert_eq!(
        log.last().unwrap().1,
        "disconnect / server namespace disconnect false 0"
    );
    assert_eq!(frame(), "41");
}
