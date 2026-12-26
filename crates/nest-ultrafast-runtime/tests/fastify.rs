//! The Fastify adapter's ported parts (M23) checked against the installed packages in a
//! Node.js process on generated input (tests/fastify/oracle.mjs): the content type
//! parsers and their errors against a Nest application on `@nestjs/platform-fastify`,
//! the router against find-my-way, the query string against fast-querystring.
//!
//! Needs `node` on PATH and `npm install` at the repository root.
//! `NEST_ULTRAFAST_FASTIFY_DIR` names another directory whose `node_modules` to compare
//! with (another release of `@nestjs/platform-fastify`).

use std::{path::PathBuf, process::Command};

use base64::{Engine, engine::general_purpose::STANDARD};
use nest_ultrafast_runtime::{
    express::RequestHead,
    fastify::{
        Options, body, query,
        router::{Found, Router},
    },
    js::{JsString, Value, json},
};
use serde_json::{Value as Json, json};

fn oracle() -> Json {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = std::env::var_os("NEST_ULTRAFAST_FASTIFY_DIR").map_or(root, PathBuf::from);
    let output = Command::new("node")
        .arg(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fastify/oracle.mjs"))
        .arg(dir)
        .output()
        .expect("run node");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

/// `JSON.stringify(value)`, read by serde_json.
fn read(value: &Value) -> Json {
    match json::stringify(value).unwrap() {
        Some(text) => serde_json::from_str(&text.to_string_lossy()).unwrap(),
        None => Json::Null,
    }
}

#[test]
fn the_ported_parts_answer_as_the_installed_packages() {
    let oracle = oracle();
    let mut wrong = Vec::new();
    let mut check = |what: String, ours: Json, node: &Json| {
        if ours != *node {
            wrong.push(format!("{what}\n  node: {node}\n  ours: {ours}"));
        }
    };

    let queries = oracle["queries"].as_array().unwrap();
    for row in queries {
        let input = row[0].as_str().unwrap();
        let parsed = query::parse(&JsString::from(input));
        let entries = parsed
            .entries()
            .map(|(key, value)| json!([key.to_string_lossy(), read(value)]))
            .collect::<Vec<_>>();
        check(format!("query {input:?}"), json!(entries), &row[1]);
    }

    let mut finds = 0;
    for case in oracle["routers"].as_array().unwrap() {
        let mut router = Router::default();
        for route in case["routes"].as_array().unwrap() {
            let index = route[0].as_u64().unwrap() as usize;
            let path = route[1].as_str().unwrap();
            match path.strip_suffix('*') {
                Some(prefix) => router.on_prefix("GET", prefix, index),
                None => router.on("GET", path, index),
            }
        }
        for find in case["finds"].as_array().unwrap() {
            finds += 1;
            let url = find[0].as_str().unwrap();
            let ours = match router.find("GET", url) {
                Found::None => json!({ "none": true }),
                Found::BadUrl => json!({ "badUrl": true }),
                Found::ParamTooLong(path) => json!({ "tooLong": path }),
                Found::Route(found) => {
                    let params = found
                        .params
                        .iter()
                        .map(|(name, value)| json!([name, value.to_string_lossy()]))
                        .collect::<Vec<_>>();
                    json!({ "index": found.index, "params": params })
                }
            };
            check(format!("{url:?} in {}", case["routes"]), ours, &find[1]);
        }
    }

    let version: Vec<u32> = oracle["version"]
        .as_str()
        .unwrap()
        .split('.')
        .map(|part| part.parse().unwrap())
        .collect();
    let options = Options {
        strict_media_type: version >= vec![5, 12, 10],
    };
    let bodies = oracle["bodies"].as_array().unwrap();
    for case in bodies {
        let payload = STANDARD.decode(case["payload"].as_str().unwrap()).unwrap();
        let mut headers = vec![(
            "content-length".to_owned(),
            JsString::from(payload.len().to_string().as_str()),
        )];
        if let Some(header) = case["header"].as_str() {
            headers.push(("content-type".to_owned(), JsString::from(header)));
        }
        let request = RequestHead {
            method: "POST".to_owned(),
            original_url: "/body".to_owned(),
            headers,
            ..RequestHead::default()
        };
        let found = case["found"].as_bool().unwrap();
        let (status, answer) = match body::read(&request, &payload, !found, options) {
            Ok(body) if found => {
                let kind = match &body {
                    Value::Undefined => "undefined",
                    Value::String(_) => "string",
                    Value::Number(_) => "number",
                    Value::Bool(_) => "boolean",
                    _ => "object",
                };
                (
                    200,
                    Value::object(vec![("type", Value::str(kind)), ("body", body)]),
                )
            }
            Ok(_) => (
                404,
                Value::object(vec![
                    ("message", Value::str("Cannot POST /nope")),
                    ("error", Value::str("Not Found")),
                    ("statusCode", Value::Number(404.0)),
                ]),
            ),
            Err(refused) => refused.thrown.reply(),
        };
        // Texts, not parsed values: key order and `-0` count.
        let text = json::stringify(&answer).unwrap().unwrap().to_utf8();
        check(
            format!(
                "content-type {}, body {:?}, route {found}",
                case["header"],
                String::from_utf8_lossy(&payload)
            ),
            json!([status, String::from_utf8_lossy(&text)]),
            &json!([case["status"], case["answer"]]),
        );
    }

    assert_eq!((queries.len(), finds, bodies.len()), (4000, 18000, 5000));
    assert!(
        wrong.is_empty(),
        "{} differences:\n{}",
        wrong.len(),
        wrong[..wrong.len().min(12)].join("\n")
    );
}
