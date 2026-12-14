//! The spike's host: loads the bundle (js/dist/bundle.js, built by js/build.mjs) into one
//! embedded engine, chosen by a cargo feature, and
//!
//!   cases <cases.json>   runs the differential cases, prints [{fn, args, result|error}]
//!   bench <bench.json>   times calls across the boundary, prints {name: {median,min,max}} ns/call
//!   init                 times creating the engine and evaluating prelude + bundle
//!   serve                HTTP server (PORT, SPIKE_WORKERS): helmet on every request,
//!                        POST /users (zod + uuid), GET /token?sub= (jsonwebtoken)

// The control (feature "none") uses only part of the host.
#[cfg_attr(feature = "none", allow(dead_code))]
mod host;

#[cfg(feature = "boa")]
mod engine_boa;
#[cfg(feature = "none")]
mod engine_none;
#[cfg(feature = "quickjs")]
mod engine_quickjs;
#[cfg(feature = "v8")]
mod engine_v8;

#[cfg(feature = "boa")]
use engine_boa as engine;
#[cfg(feature = "none")]
use engine_none as engine;
#[cfg(feature = "quickjs")]
use engine_quickjs as engine;
#[cfg(feature = "v8")]
use engine_v8 as engine;

use bytes::Bytes;
use engine::Engine;
use http_body_util::{BodyExt, Full};
use hyper::body::Incoming;
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Method, Request, Response};
use hyper_util::rt::TokioIo;
use serde_json::{Value as Json, json};
use std::cell::RefCell;
use std::convert::Infallible;
use std::time::Instant;

const PRELUDE: &str = include_str!("../js/prelude.js");
const BUNDLE: &str = include_str!("../js/dist/bundle.js");

/// A JavaScript number as JSON: integral values as integers, NaN and infinities as null.
pub fn number(f: f64) -> Json {
    if !f.is_finite() {
        Json::Null
    } else if f.fract() == 0.0 && f.abs() < 9_007_199_254_740_992.0 {
        Json::from(f as i64)
    } else {
        serde_json::Number::from_f64(f).map_or(Json::Null, Json::Number)
    }
}

/// One call into `globalThis.spike`. helmet's headers come back from the host, where
/// `res.setHeader` put them.
fn call(engine: &mut Engine, name: &str, args: &[Json]) -> Result<Json, String> {
    host::take_headers();
    let mut result = engine.call(name, args)?;
    if name == "helmet" {
        let headers = host::take_headers();
        result["headers"] = headers
            .into_iter()
            .map(|(k, v)| json!([k, v]))
            .collect::<Vec<_>>()
            .into();
    }
    Ok(result)
}

fn new_engine() -> Engine {
    Engine::new(PRELUDE, BUNDLE).unwrap_or_else(|e| panic!("{} failed to load: {e}", engine::NAME))
}

fn read_json(path: &str) -> Json {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{path}: {e}"))
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("cases") => cases(&read_json(&args[2])),
        Some("bench") => bench(&read_json(&args[2])),
        Some("init") => init(),
        Some("serve") => serve(),
        _ => {
            eprintln!(
                "usage: {} cases <file> | bench <file> | init | serve",
                args[0]
            );
            std::process::exit(2);
        }
    }
}

fn cases(cases: &Json) {
    let mut engine = new_engine();
    let mut out = Vec::new();
    for case in cases.as_array().expect("an array of cases") {
        let name = case["fn"].as_str().expect("fn");
        let args = case["args"].as_array().expect("args");
        out.push(match call(&mut engine, name, args) {
            Ok(result) => json!({ "fn": name, "args": args, "result": result }),
            Err(error) => json!({ "fn": name, "args": args, "error": error }),
        });
    }
    println!("{}", Json::Array(out));
}

fn bench(bench: &Json) {
    let mut engine = new_engine();
    let mut out = serde_json::Map::new();
    for b in bench.as_array().expect("an array") {
        let name = b["name"].as_str().expect("name");
        let f = b["fn"].as_str().expect("fn");
        let args = b["args"].as_array().expect("args");
        let iterations = b["iterations"].as_u64().expect("iterations");
        let mut run = || {
            let t0 = Instant::now();
            for _ in 0..iterations {
                call(&mut engine, f, args)?;
            }
            Ok::<f64, String>(t0.elapsed().as_nanos() as f64 / iterations as f64)
        };
        // Same protocol as node-run.mjs: one warm-up batch, then 7 batches.
        let entry = match run() {
            Err(e) => json!({ "error": e }),
            Ok(_) => {
                let mut samples: Vec<f64> = (0..7).map(|_| run().unwrap()).collect();
                samples.sort_by(f64::total_cmp);
                json!({ "median": samples[3], "min": samples[0], "max": samples[6] })
            }
        };
        out.insert(name.to_string(), entry);
    }
    println!("{}", Json::Object(out));
}

fn init() {
    let t0 = Instant::now();
    let mut engine = new_engine();
    let init_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let t1 = Instant::now();
    let r = call(
        &mut engine,
        "createUser",
        &[json!({"name": "Ada Lovelace", "email": "ada@example.com", "age": 36})],
    );
    let first_call_ms = t1.elapsed().as_secs_f64() * 1000.0;
    assert!(r.is_ok(), "{r:?}");
    println!(
        "{}",
        json!({ "engine": engine::NAME, "init_ms": init_ms, "first_call_ms": first_call_ms })
    );
}

thread_local! {
    static ENGINE: RefCell<Option<Engine>> = const { RefCell::new(None) };
}

fn serve() {
    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(3100);
    let mut builder = tokio::runtime::Builder::new_multi_thread();
    if let Some(n) = std::env::var("SPIKE_WORKERS")
        .ok()
        .and_then(|n| n.parse().ok())
    {
        builder.worker_threads(n);
    }
    // One engine per worker thread, created when the thread starts: an engine is
    // single-threaded, as Node's main thread is.
    let runtime = builder
        .enable_all()
        .on_thread_start(|| ENGINE.with_borrow_mut(|e| *e = Some(new_engine())))
        .build()
        .expect("tokio");
    runtime.block_on(async move {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", port))
            .await
            .expect("bind");
        eprintln!("{} listening on {port}", engine::NAME);
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                continue;
            };
            tokio::spawn(async move {
                let _ = http1::Builder::new()
                    .serve_connection(TokioIo::new(stream), service_fn(handle))
                    .await;
            });
        }
    });
}

type Reply = Result<(Json, Vec<(String, String)>), String>;

fn route(engine: &mut Engine, method: &Method, path: &str, query: &str, body: &[u8]) -> Reply {
    host::take_headers();
    engine.call(
        "helmet",
        &[json!({ "method": method.as_str(), "url": path })],
    )?;
    let result = match (method, path) {
        (&Method::POST, "/users") => {
            let input: Json = serde_json::from_slice(body).unwrap_or(Json::Null);
            engine.call("createUser", &[input])?
        }
        (&Method::GET, "/token") => {
            let sub = query
                .split('&')
                .find_map(|kv| kv.strip_prefix("sub="))
                .unwrap_or("")
                .to_string();
            engine.call("token", &[Json::String(sub)])?
        }
        _ => json!({ "status": 404, "body": {
            "message": format!("Cannot {method} {path}"),
            "error": "Not Found",
            "statusCode": 404
        }}),
    };
    Ok((result, host::take_headers()))
}

async fn handle(req: Request<Incoming>) -> Result<Response<Full<Bytes>>, Infallible> {
    let method = req.method().clone();
    let path = req.uri().path().to_string();
    let query = req.uri().query().unwrap_or("").to_string();
    let body = match req.into_body().collect().await {
        Ok(b) => b.to_bytes(),
        Err(_) => Bytes::new(),
    };
    let reply = ENGINE.with_borrow_mut(|engine| {
        let engine = engine.as_mut().expect("engine of this thread");
        route(engine, &method, &path, &query, &body)
    });
    let response = match reply {
        Ok((result, headers)) => {
            let mut builder = Response::builder()
                .status(result["status"].as_u64().unwrap_or(500) as u16)
                .header("content-type", "application/json; charset=utf-8");
            for (k, v) in headers {
                builder = builder.header(k, v);
            }
            builder.body(Full::new(Bytes::from(result["body"].to_string())))
        }
        Err(e) => Response::builder()
            .status(500)
            .body(Full::new(Bytes::from(e))),
    };
    Ok(response.expect("response"))
}
