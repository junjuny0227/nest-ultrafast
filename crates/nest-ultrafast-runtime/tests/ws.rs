//! The port of ws and `WsAdapter` ([`nest_ultrafast_runtime::ws`], M24) against the
//! installed packages: tests/ws/oracle.mjs drives raw clients, with generated handshakes and
//! frames cut at random places, against this process's server and against the same small
//! application on the real adapter.
//!
//! Needs `node` on PATH and `npm install` at the repository root. `NEST_ULTRAFAST_WS_DIR`
//! names another directory whose `node_modules` to compare with (another release of
//! `@nestjs/platform-ws`), `NEST_ULTRAFAST_WS_SEED` another seed.

use std::{
    net::TcpListener,
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, Mutex},
    time::Duration,
};

use nest_ultrafast_runtime::{
    App, Method, Port, Route, Value,
    express::RequestHead,
    js::{JsString, promise::Promise},
    ws::{
        Batched, Client, Data, Endpoint, Gateway, Message, Options, OwnPort, Releases, Report,
        Server, Setup,
    },
};
use serde_json::{Value as Json, json};
use sha1::{Digest, Sha1};

/// What the application saw: the client's id, and a line as the oracle writes it.
type Log = Arc<Mutex<Vec<(String, String)>>>;

#[derive(Default)]
struct Shared {
    log: Log,
    warnings: Mutex<Vec<String>>,
}

struct App1 {
    shared: Arc<Shared>,
    /// Which client is which id.
    ids: Mutex<Vec<(Arc<Client>, String)>>,
    /// Handlers behind the adapter: `{ event: 'big', data: n }` replies with n characters.
    flow: bool,
}

fn shown(data: &[u8]) -> String {
    if data.len() <= 60 {
        let text = data.iter().map(|&byte| byte as char).collect::<String>();
        return Json::String(text).to_string();
    }
    let digest = Sha1::digest(data);
    let digest = digest.iter().map(|byte| format!("{byte:02x}"));
    format!("{} {}", data.len(), digest.collect::<String>())
}

fn send_text(client: &Client, data: &[u8]) {
    client.send(Data::Text(&JsString::from_utf8_lossy(data)));
}

/// `Promise.resolve().then(...)`, `turns` times.
fn later(client: &Arc<Client>, turns: usize, data: Vec<u8>) {
    let client = Arc::clone(client);
    Promise::settled(Ok(Value::Undefined)).then(move |_| {
        if turns > 1 {
            later(&client, turns - 1, data);
        } else {
            send_text(&client, &data);
        }
    });
}

impl App1 {
    fn new(shared: &Arc<Shared>, flow: bool) -> Arc<App1> {
        Arc::new(App1 {
            shared: Arc::clone(shared),
            ids: Mutex::default(),
            flow,
        })
    }

    fn id(&self, client: &Arc<Client>) -> String {
        let ids = self.ids.lock().unwrap();
        let found = ids.iter().find(|(other, _)| Arc::ptr_eq(other, client));
        found.expect("the client connected").1.clone()
    }

    fn note(&self, client: &Arc<Client>, line: String) {
        let id = self.id(client);
        self.shared.log.lock().unwrap().push((id, line));
    }

    fn message(&self, client: &Arc<Client>, message: Message) {
        let Message { data, binary } = message;
        if self.flow {
            let Ok(message) = serde_json::from_slice::<Json>(&data) else {
                return;
            };
            let n = message["data"].as_u64().unwrap();
            self.note(client, format!("big {n}"));
            let reply = format!("\"{}\"", "x".repeat(n as usize));
            client.reply(Data::Text(&JsString::from(reply)));
            return client.handled();
        }
        self.note(client, format!("message {binary} {}", shown(&data)));
        let state = |client: &Arc<Client>| {
            let state = client.ready_state() as u8;
            self.note(
                client,
                format!("state {state} {}", client.buffered_amount()),
            );
        };
        match data.as_slice() {
            [b'=', text @ ..] => send_text(client, text),
            [b'#', data @ ..] => client.send(Data::Binary(data)),
            [b'~', b'~', text @ ..] => later(client, 2, text.to_vec()),
            [b'~', text @ ..] => later(client, 1, text.to_vec()),
            b"!cut" => client.terminate(),
            b"!cut all" => client.server().clients().iter().for_each(Client::terminate),
            b"!state" => state(client),
            b"!queue" => {
                send_text(client, "한".repeat(4 * 1024 * 1024).as_bytes());
                send_text(client, "é".as_bytes());
                state(client);
            }
            b"!after close" => {
                client.close(None, b"").unwrap();
                send_text(client, "한a".as_bytes());
                send_text(client, b"");
                state(client);
            }
            _ => {}
        }
        let text = String::from_utf8_lossy(&data);
        if let Some(text) = text.strip_prefix("!all ") {
            for other in client.server().clients() {
                send_text(&other, text.as_bytes());
            }
        }
        if let Some(rest) = text.strip_prefix("!close") {
            let mut words = rest.trim_start().splitn(2, ' ');
            let code = words.next().and_then(|code| code.parse().ok());
            let reason = words.next().unwrap_or_default();
            if let Err(error) = client.close(code, reason.as_bytes()) {
                let name = match error {
                    nest_ultrafast_runtime::ws::CloseError::Code => "TypeError",
                    nest_ultrafast_runtime::ws::CloseError::Reason => "RangeError",
                };
                self.note(client, format!("threw {name}: {}", error.message()));
            }
        }
    }
}

impl Gateway for App1 {
    fn connected(&self, client: &Arc<Client>, request: &RequestHead) {
        let url = &request.original_url;
        let id = url.split_once("id=").map_or("", |(_, id)| id);
        let id = id.split('&').next().unwrap().to_owned();
        self.ids.lock().unwrap().push((Arc::clone(client), id));
        let line = format!("connect {} {url} \"{}\"", request.method, client.protocol());
        self.note(client, line);
        if url.contains("hello") {
            send_text(client, b"hello");
        }
        if url.contains("later") {
            later(client, 1, b"later".to_vec());
        }
        if url.contains("kick") {
            client.close(Some(4001), b"bye").unwrap();
        }
        if url.contains("cut") {
            client.terminate();
        }
    }

    fn messages(&self, client: &Arc<Client>, messages: &mut Batched<'_>) {
        for message in messages {
            self.message(client, message);
        }
    }

    fn disconnected(&self, client: &Arc<Client>, code: u16, reason: &[u8]) {
        let left = client.server().clients().len();
        self.note(client, format!("close {code} {} {left}", shown(reason)));
        self.ids
            .lock()
            .unwrap()
            .retain(|(other, _)| !Arc::ptr_eq(other, client));
    }

    fn report(&self, client: Option<&Arc<Client>>, report: Report) {
        match report {
            Report::Failed(error) => self.note(
                client.unwrap(),
                format!(
                    "error {}: {} {} {}",
                    error.name, error.message, error.code, error.status
                ),
            ),
            Report::Overflow(warning) => self.shared.warnings.lock().unwrap().push(warning),
            Report::Listen(error) => panic!("{error}"),
        }
    }
}

fn free_ports<const N: usize>() -> [u16; N] {
    let listeners = [(); N].map(|()| TcpListener::bind("[::]:0").unwrap());
    listeners.map(|listener| listener.local_addr().unwrap().port())
}

/// `version` of the installed package.
fn version(path: &Path) -> Option<Vec<u32>> {
    let text = std::fs::read(path.join("package.json")).ok()?;
    let package: Json = serde_json::from_slice(&text).unwrap();
    let version = package["version"].as_str().unwrap();
    Some(version.split('.').map(|n| n.parse().unwrap()).collect())
}

/// What the build computes from the installed packages.
fn releases(dir: &Path) -> Releases {
    let modules = dir.join("node_modules");
    let adapter = modules.join("@nestjs/platform-ws");
    let nest = version(&adapter).expect("@nestjs/platform-ws is installed");
    let nested = version(&adapter.join("node_modules/ws"));
    let ws = nested.or_else(|| version(&modules.join("ws"))).unwrap();
    Releases {
        answers_426: nest >= vec![12, 2, 0],
        clean_refusals: nest >= vec![12, 5, 0],
        refused_close_stays_open: ws >= vec![8, 22, 0],
        pong_limit: ws >= vec![8, 23, 0],
        exact_version: ws >= vec![8, 23, 2],
        upgrade_on_426: ws >= vec![8, 23, 3],
        allow_on_405: ws >= vec![8, 23, 4],
        probes_send_buffer: nest >= vec![12, 7, 0],
        cuts_own_ports: nest >= vec![12, 7, 0],
    }
}

fn reply(json: Json) -> Result<Value, nest_ultrafast_runtime::Thrown> {
    Ok(Value::str(&json.to_string()))
}

/// Starts the application; the ports of its gateways.
fn serve(releases: Releases) -> [u16; 3] {
    let ports @ [shared_port, any, own] = free_ports();
    let shared = Arc::new(Shared::default());
    let server = |options: Options, flow: bool| {
        let gateway: Arc<dyn Gateway> = App1::new(&shared, flow);
        Server::new(gateway, options, releases)
    };
    // The adapter's default since 12.5.0; ws's own before.
    let defaults = Options {
        max_payload: if releases.clean_refusals {
            1024 * 1024
        } else {
            100 * 1024 * 1024
        },
        ..Options::default()
    };
    let plain = || server(defaults, false);
    let small = Options {
        max_payload: 1000,
        ..defaults
    };
    let quick = Options {
        close_timeout: Duration::from_millis(300),
        ..defaults
    };
    let paths = [
        ("/ws", plain()),
        ("small/", server(small, false)),
        ("//quick//er", server(quick, false)),
        ("/flow", server(defaults, true)),
        ("/", plain()),
    ];
    let paths = paths.map(|(path, server)| (path.to_owned(), server));
    let own_port = |port, endpoint| OwnPort {
        port,
        host: None,
        endpoint,
    };
    let own_paths = Endpoint::paths(vec![("/own".to_owned(), plain())], releases);
    let setup = || Setup {
        shared: Some(Endpoint::paths(paths.to_vec(), releases)),
        own: vec![],
    };
    let closes = setup();
    let app = App::new(Port::fixed(shared_port))
        .websockets(Setup {
            own: vec![
                own_port(any, Endpoint::Any(plain())),
                own_port(own, own_paths),
            ],
            ..setup()
        })
        .route(Route::new(Method::Get, "/q", 200, |_| {
            Ok(Value::str("plain"))
        }))
        .route(Route::new(Method::Post, "/q", 200, |_| {
            Ok(Value::str("plain"))
        }))
        .route(Route::new(Method::Get, "/big", 200, |_| {
            Ok(Value::str(&"x".repeat(8 * 1024 * 1024)))
        }))
        .route(Route::new(Method::Get, "/log/:id", 200, {
            let shared = Arc::clone(&shared);
            move |request| {
                let Value::String(id) = request.param("id") else {
                    unreachable!()
                };
                let id = id.to_string_lossy();
                let log = shared.log.lock().unwrap();
                let all = id == "all";
                let lines = log.iter().filter(|(of, _)| all || *of == id);
                let lines = lines.map(|(of, line)| {
                    if all {
                        format!("{of} {line}")
                    } else {
                        line.clone()
                    }
                });
                reply(json!(lines.collect::<Vec<_>>()))
            }
        }))
        .route(Route::new(Method::Get, "/warnings", 200, {
            let shared = Arc::clone(&shared);
            move |_| reply(json!(*shared.warnings.lock().unwrap()))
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
            std::net::TcpStream::connect(("127.0.0.1", port)).is_ok()
        });
        assert!(connected, "nobody listens on {port}");
    }
    ports
}

#[test]
fn clients_get_what_ws_gives_them() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = std::env::var_os("NEST_ULTRAFAST_WS_DIR").map_or(root, PathBuf::from);
    let ports = serve(releases(&dir));
    let output = Command::new("node")
        .arg(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/ws/oracle.mjs"))
        .arg(&dir)
        .args(ports.map(|port| port.to_string()))
        .output()
        .expect("run node");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    let oracle: Json = serde_json::from_slice(&output.stdout).unwrap();
    let wrong = oracle["wrong"].as_array().unwrap();
    let shown = wrong.iter().take(12).map(|text| text.as_str().unwrap());
    let shown = shown.collect::<Vec<_>>().join("\n");
    println!(
        "{} cases, node {}, ws {}",
        oracle["ran"], oracle["node"], oracle["ws"]
    );
    assert!(wrong.is_empty(), "{} differences:\n{shown}", wrong.len());
    assert!(oracle["ran"].as_u64().unwrap() > 4200);
}
