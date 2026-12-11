//! Nest's built-in HTTP exceptions, as the default exception filter serializes them.

use crate::express::{APPLICATION_JSON, Payload};

/// The body of `new NotFoundException(message)` after `BaseExceptionFilter`:
/// `{"message":…,"error":"Not Found","statusCode":404}` (key order matters).
pub fn not_found(message: &str) -> Payload {
    http_exception(message, "Not Found", 404)
}

fn http_exception(message: &str, error: &str, status: u16) -> Payload {
    let body = format!(
        "{{\"message\":{},\"error\":{},\"statusCode\":{status}}}",
        json_string(message),
        json_string(error),
    );
    Payload {
        content_type: APPLICATION_JSON,
        body: body.into_bytes(),
    }
}

/// `JSON.stringify` of a string.
fn json_string(value: &str) -> String {
    serde_json::to_string(value).expect("a string always serializes")
}

#[cfg(test)]
mod tests {
    use super::not_found;

    #[test]
    fn not_found_body_has_nest_key_order() {
        let payload = not_found("Cannot GET /nope?a=\"1\"");
        assert_eq!(
            String::from_utf8(payload.body).unwrap(),
            r#"{"message":"Cannot GET /nope?a=\"1\"","error":"Not Found","statusCode":404}"#
        );
    }
}
