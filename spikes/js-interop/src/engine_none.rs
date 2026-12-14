//! No engine: the control. The same binary and HTTP server with canned answers, to
//! separate what an engine adds (size, start, memory, time) from the host around it.

use crate::host;
use serde_json::{Value as Json, json};

/// What helmet() sets, so that the control answers with the same headers.
const HELMET: [(&str, &str); 12] = [
    (
        "Content-Security-Policy",
        "default-src 'self';base-uri 'self';font-src 'self' https: data:;form-action 'self';frame-ancestors 'self';img-src 'self' data:;object-src 'none';script-src 'self';script-src-attr 'none';style-src 'self' https: 'unsafe-inline';upgrade-insecure-requests",
    ),
    ("Cross-Origin-Opener-Policy", "same-origin"),
    ("Cross-Origin-Resource-Policy", "same-origin"),
    ("Origin-Agent-Cluster", "?1"),
    ("Referrer-Policy", "no-referrer"),
    (
        "Strict-Transport-Security",
        "max-age=31536000; includeSubDomains",
    ),
    ("X-Content-Type-Options", "nosniff"),
    ("X-DNS-Prefetch-Control", "off"),
    ("X-Download-Options", "noopen"),
    ("X-Frame-Options", "SAMEORIGIN"),
    ("X-Permitted-Cross-Domain-Policies", "none"),
    ("X-XSS-Protection", "0"),
];

pub const NAME: &str = "none";

pub struct Engine;

impl Engine {
    pub fn new(_prelude: &str, _bundle: &str) -> Result<Engine, String> {
        Ok(Engine)
    }

    pub fn call(&mut self, name: &str, _args: &[Json]) -> Result<Json, String> {
        Ok(match name {
            "helmet" => {
                for (k, v) in HELMET {
                    host::set_header(k.to_string(), v.to_string());
                }
                json!({ "nextCalled": 1, "nextError": null, "headers": null })
            }
            "createUser" => json!({ "status": 201, "body": {
                "id": "1bcf314b-926c-5c9d-941d-e4f9ce1bf610",
                "name": "Ada Lovelace", "email": "ada@example.com", "age": 36, "tags": []
            }}),
            "token" => json!({ "status": 200, "body": {
                "token": "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiJ1c2VyLTQyIiwic2NvcGUiOiJyZWFkIiwiaWF0IjoxNzY1MDAwMDAwLCJleHAiOjE3NjUwMDM2MDB9.canned-signature-canned-signature-cann"
            }}),
            _ => return Err(format!("no engine: {name}")),
        })
    }
}
