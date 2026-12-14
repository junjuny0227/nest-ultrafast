//! `@nestjs/observe` 0.3.x as the default `nest new` app runs it: installed, not
//! connected, sending nothing.
//!
//! This is not a port of the package (its code is source-available, not MIT, since
//! 0.3.21). It reproduces what real Nest with the package does in that configuration,
//! as measured against it (docs/architecture.md#nestjsobserve):
//!
//! - **At startup**, `ObserveAgentWorker` logs one notice: that the app keys are still
//!   the placeholders from `nest new` (a `LOG`, or a `WARN` worded for deployments
//!   when `NODE_ENV` is `production`), or that Observe is disabled (`enabled: false`).
//!   No socket, no worker thread, no timer anyone could see.
//! - **While a request runs**, every line Nest's logger writes ends with `   Trace ID:
//!   <id>`, also with `enabled: false`. The id is the request's `x-request-id` header
//!   when it is 1 to 128 characters of `A-Z a-z 0-9 . _ : -`, else a new random
//!   UUIDv7 ([`trace_id`]).
//! - **Without the `instrument` option** (and not disabled), each request a route
//!   handled logs `ERROR [OperationTraceRegistry] Operation "<METHOD> <route path>"
//!   produced no spans ...`, the first one with a paragraph of help.
//!
//! Responses, headers and routes are what they are without the package.
//!
//! What sends telemetry is not reproduced, and must not be silently missing: when the
//! environment would connect the agent (`OBSERVE_APP_KEY`, `OBSERVE_APP_SECRET` or the
//! variable an option reads replace a placeholder; `OBSERVE_ENDPOINT` names a
//! collector), the binary stops at startup with an error that names the variable
//! ([`start`]). Options that configure exporting are build errors (`NU0010`).

use std::{
    io::Read,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};

use crate::{
    di::{Factory, Injected, Instance},
    exception::Thrown,
    express::RequestHead,
    js::Value,
    log::{self, Level, RequestHook, RequestLog},
};

/// The `appKey` placeholder `nest new` writes.
pub const APP_KEY_PLACEHOLDER: &str = "YOUR_APP_KEY";
/// The `appSecret` placeholder `nest new` writes.
pub const APP_SECRET_PLACEHOLDER: &str = "YOUR_APP_SECRET";

const NOT_CONNECTED: &str = "Observe is installed but not connected yet: appKey and appSecret are still the placeholders from nest new, so no telemetry is sent. Run npx @nestjs/observe link in this project to connect it, or see what this app will look like first: https://www.observe-demo.nestjs.com/dashboard";
const NOT_CONNECTED_PRODUCTION: &str = "Observe is installed but sends nothing: appKey and appSecret are still the placeholders from nest new. Set OBSERVE_APP_KEY and OBSERVE_APP_SECRET in this environment, then restart the process - npx @nestjs/observe link keeps the pair in .env, which is not deployed. The pair is on your project's API Keys page at https://observe.nestjs.com.";
const DISABLED: &str = "Observe is disabled (enabled: false): nothing is recorded or sent.";
const NO_SPANS_HELP: &str = "The handler ran, but none of its providers were instrumented - which happens when the \"instrument\" option never reaches NestFactory.

Pass the instrument that createObserveModule() returns next to the module it belongs to:

  // app.module.ts
  export const { ObserveModule, ObserveInstrument } = createObserveModule();

  // main.ts
  const app = await NestFactory.create(AppModule, {
    instrument: ObserveInstrument,
  });

NestFactory.createMicroservice() accepts the same option. Later occurrences of this error are logged on a single line.";

/// `appKey` or `appSecret` of `ObserveModule.forRoot()`: a string literal, or
/// `process.env.NAME ?? 'literal'` (`||`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Credential {
    pub env: Option<EnvRead>,
    /// The literal (the placeholder from `nest new`; the build allows no other).
    pub value: String,
}

/// `process.env.NAME` with `??` (`empty_falls_back: false`) or `||`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnvRead {
    pub name: String,
    pub empty_falls_back: bool,
}

/// One `ObserveModule.forRoot()` as the build read it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    pub app_key: Credential,
    pub app_secret: Credential,
    /// `enabled` (`true` without it).
    pub enabled: bool,
    /// Whether `NestFactory.create()` got the `instrument` that `createObserveModule()`
    /// returned.
    pub instrument: bool,
}

/// What the agent does when its module initializes.
#[derive(Debug, PartialEq, Eq)]
pub enum Start {
    /// Log this notice, and trace requests.
    Notice(Level, &'static str),
    /// Observe would connect: the binary must not run.
    Refuse(String),
}

/// The `ObserveAgentWorker` of `ObserveModule.forRoot(options)`: in `onModuleInit` it
/// logs its notice and starts tracing requests ([`log::set_request_hook`]), or stops
/// the process when the environment would connect it.
pub fn agent(options: Options) -> Factory {
    Factory::new(construct).on_module_init(move |_| {
        match start(&options, &|name| std::env::var(name).ok()) {
            Start::Notice(level, notice) => log::nest(level, "ObserveAgentWorker", notice),
            Start::Refuse(message) => {
                eprintln!("nest-ultrafast: {message}");
                std::process::exit(1);
            }
        }
        log::set_request_hook(Arc::new(Hook {
            no_spans: options.enabled && !options.instrument,
        }));
        Ok(Value::Undefined)
    })
}

fn construct(_: &[Injected]) -> Result<Instance, Thrown> {
    Ok(Arc::new(()))
}

/// What the agent does at startup in the environment `env`.
pub fn start(options: &Options, env: &dyn Fn(&str) -> Option<String>) -> Start {
    if !options.enabled {
        return Start::Notice(Level::Log, DISABLED);
    }
    // The values are not repeated: a key pair is a secret.
    let refuse = |why: String| {
        Start::Refuse(format!(
            "the environment configures @nestjs/observe to connect and send telemetry ({why}), which nest-ultrafast does not reproduce: it runs Observe only unconnected, with appKey and appSecret the placeholders from nest new. Unset it to run this binary, or run the application with Node to use Observe"
        ))
    };
    if env("OBSERVE_ENDPOINT").is_some() {
        return refuse("OBSERVE_ENDPOINT is set and names a collector".to_owned());
    }
    let key = resolve(&options.app_key, "OBSERVE_APP_KEY", env);
    let secret = resolve(&options.app_secret, "OBSERVE_APP_SECRET", env);
    let mut taken = Vec::new();
    for ((value, from), (option, placeholder)) in [
        (key, ("appKey", APP_KEY_PLACEHOLDER)),
        (secret, ("appSecret", APP_SECRET_PLACEHOLDER)),
    ] {
        if value != placeholder {
            // The literal is always the placeholder: a variable replaced it.
            let from = from.unwrap_or_default();
            let what = if value.is_empty() { "empty" } else { "a key" };
            taken.push(format!("{option} is taken from {from}, which is {what}"));
        }
    }
    if !taken.is_empty() {
        return refuse(taken.join(", "));
    }
    if env("NODE_ENV").as_deref() == Some("production") {
        Start::Notice(Level::Warn, NOT_CONNECTED_PRODUCTION)
    } else {
        Start::Notice(Level::Log, NOT_CONNECTED)
    }
}

/// A credential's value in `env`, and the variable it came from: the option's own
/// expression, then (when that is empty or the placeholder) `fallback` if it is set
/// and not empty, as the package does with `OBSERVE_APP_KEY`/`OBSERVE_APP_SECRET`.
fn resolve(
    credential: &Credential,
    fallback: &str,
    env: &dyn Fn(&str) -> Option<String>,
) -> (String, Option<String>) {
    let mut resolved = (credential.value.clone(), None);
    if let Some(read) = &credential.env
        && let Some(value) = env(&read.name)
        && !(value.is_empty() && read.empty_falls_back)
    {
        resolved = (value, Some(read.name.clone()));
    }
    let placeholder = if fallback == "OBSERVE_APP_KEY" {
        APP_KEY_PLACEHOLDER
    } else {
        APP_SECRET_PLACEHOLDER
    };
    if (resolved.0.is_empty() || resolved.0 == placeholder)
        && let Some(value) = env(fallback).filter(|value| !value.is_empty())
    {
        resolved = (value, Some(fallback.to_owned()));
    }
    resolved
}

/// Gives each request its trace id.
struct Hook {
    /// Log that no spans were recorded, for each routed request.
    no_spans: bool,
}

impl RequestHook for Hook {
    fn start(&self, request: &RequestHead) -> Arc<dyn RequestLog> {
        let id = trace_id(request);
        Arc::new(Trace {
            suffix: format!("   Trace ID: {id}"),
            id,
            no_spans: self.no_spans,
        })
    }
}

struct Trace {
    id: String,
    suffix: String,
    no_spans: bool,
}

/// Whether the help of the first "produced no spans" error has been logged.
static NO_SPANS_LOGGED: AtomicBool = AtomicBool::new(false);

impl RequestLog for Trace {
    fn suffix(&self) -> &str {
        &self.suffix
    }

    fn routed(&self, method: &str, path: &str) {
        if !self.no_spans {
            return;
        }
        let id = &self.id;
        if NO_SPANS_LOGGED.swap(true, Ordering::Relaxed) {
            log::nest(
                Level::Error,
                "OperationTraceRegistry",
                &format!(
                    "Operation \"{method} {path}\" produced no spans - the \"instrument\" option is still missing from NestFactory (traceId: \"{id}\")."
                ),
            );
        } else {
            log::nest_with_stack(
                Level::Error,
                "OperationTraceRegistry",
                &format!(
                    "Operation \"{method} {path}\" produced no spans, so this request is missing from your traces (traceId: \"{id}\")."
                ),
                NO_SPANS_HELP,
            );
        }
    }
}

/// The request's trace id: its `x-request-id` if that is 1 to 128 of `[A-Za-z0-9._:-]`
/// (Node joins a repeated header with `, `, which is not), else a random UUIDv7.
pub fn trace_id(request: &RequestHead) -> String {
    request
        .header("x-request-id")
        .map(|value| value.to_string_lossy())
        .filter(|id| is_request_id(id))
        .unwrap_or_else(|| uuid_v7(now_ms(), random_bytes()))
}

fn is_request_id(id: &str) -> bool {
    (1..=128).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b':' | b'-'))
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64)
}

/// 10 random bytes from the operating system (zeros if it has no random source: the
/// id then still has the time and the version, and the request is unaffected).
fn random_bytes() -> [u8; 10] {
    let mut bytes = [0u8; 10];
    let _ = std::fs::File::open("/dev/urandom").and_then(|mut file| file.read_exact(&mut bytes));
    bytes
}

/// A UUIDv7 (RFC 9562): 48 bits of Unix time in milliseconds, the version, 12 random
/// bits, the variant and 62 random bits, lower-case.
fn uuid_v7(ms: u64, random: [u8; 10]) -> String {
    let mut bytes = [0u8; 16];
    bytes[..6].copy_from_slice(&ms.to_be_bytes()[2..]);
    bytes[6..].copy_from_slice(&random);
    bytes[6] = (bytes[6] & 0x0f) | 0x70;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scaffold() -> Options {
        let credential = |name: &str, value: &str| Credential {
            env: Some(EnvRead {
                name: name.to_owned(),
                empty_falls_back: false,
            }),
            value: value.to_owned(),
        };
        Options {
            app_key: credential("OBSERVE_APP_KEY", APP_KEY_PLACEHOLDER),
            app_secret: credential("OBSERVE_APP_SECRET", APP_SECRET_PLACEHOLDER),
            enabled: true,
            instrument: true,
        }
    }

    fn with(vars: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
        move |name| {
            vars.iter()
                .find(|(n, _)| *n == name)
                .map(|(_, v)| (*v).to_owned())
        }
    }

    #[test]
    fn the_scaffold_logs_its_notice_by_node_env() {
        assert_eq!(
            start(&scaffold(), &with(&[])),
            Start::Notice(Level::Log, NOT_CONNECTED)
        );
        assert_eq!(
            start(&scaffold(), &with(&[("NODE_ENV", "production")])),
            Start::Notice(Level::Warn, NOT_CONNECTED_PRODUCTION)
        );
        // Set to the placeholders themselves, the keys still connect nothing.
        assert_eq!(
            start(&scaffold(), &with(&[("OBSERVE_APP_KEY", "YOUR_APP_KEY")])),
            Start::Notice(Level::Log, NOT_CONNECTED)
        );
    }

    #[test]
    fn variables_that_would_connect_refuse_to_start() {
        let Start::Refuse(message) = start(&scaffold(), &with(&[("OBSERVE_APP_KEY", "k")])) else {
            panic!()
        };
        assert!(
            message.contains("(appKey is taken from OBSERVE_APP_KEY, which is a key)"),
            "{message}"
        );
        // A key is a secret: never in the message.
        assert!(!message.contains("\"k\""), "{message}");
        let Start::Refuse(message) = start(
            &scaffold(),
            &with(&[("OBSERVE_ENDPOINT", "http://127.0.0.1:1")]),
        ) else {
            panic!()
        };
        assert!(message.contains("OBSERVE_ENDPOINT is set"), "{message}");
        // `??` keeps an empty string, which is no placeholder (the package warns that a
        // key is missing); the binary refuses rather than guess.
        assert!(matches!(
            start(&scaffold(), &with(&[("OBSERVE_APP_SECRET", "")])),
            Start::Refuse(_)
        ));
        // A literal placeholder is replaced by OBSERVE_APP_KEY too.
        let mut literal = scaffold();
        literal.app_key.env = None;
        assert!(matches!(
            start(&literal, &with(&[("OBSERVE_APP_KEY", "k")])),
            Start::Refuse(_)
        ));
        // `||` falls back on an empty variable.
        let mut or = scaffold();
        or.app_key.env = Some(EnvRead {
            name: "MY_KEY".to_owned(),
            empty_falls_back: true,
        });
        assert_eq!(
            start(&or, &with(&[("MY_KEY", "")])),
            Start::Notice(Level::Log, NOT_CONNECTED)
        );
    }

    #[test]
    fn disabled_ignores_the_environment() {
        let mut disabled = scaffold();
        disabled.enabled = false;
        assert_eq!(
            start(
                &disabled,
                &with(&[("OBSERVE_APP_KEY", "k"), ("OBSERVE_ENDPOINT", "x")])
            ),
            Start::Notice(Level::Log, DISABLED)
        );
    }

    #[test]
    fn request_ids_and_uuid_v7() {
        assert!(is_request_id("abc-123"));
        assert!(is_request_id(&"a".repeat(128)));
        assert!(!is_request_id(&"a".repeat(129)));
        assert!(!is_request_id(""));
        assert!(!is_request_id("a b"));
        assert!(!is_request_id("a, b"));
        assert!(!is_request_id("a/b"));
        assert_eq!(
            uuid_v7(0x01a2_728e_cd7f, [0xff; 10]),
            "01a2728e-cd7f-7fff-bfff-ffffffffffff"
        );
        assert_eq!(
            uuid_v7(0x01a2_728e_cd7f, [0; 10]),
            "01a2728e-cd7f-7000-8000-000000000000"
        );
    }
}
