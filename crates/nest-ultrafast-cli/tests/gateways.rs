//! Gateways (M24): on `WsAdapter` (frontend/lib/gateways.mjs) here, on Socket.IO in
//! gateways/io.rs. On `WsAdapter`: the forms nest-ultrafast does
//! not reproduce are located diagnostics, with the whole message, line and column (the
//! negative controls of difftest/ws.mjs and its `ws-*` apps), and those it does pass.
//!
//! These need Node.js and `npm install` at the repository root (for TypeScript, the
//! `@nestjs/*` type declarations and `ws`).

use std::{
    path::{Path, PathBuf},
    process::Command,
};

#[path = "gateways/io.rs"]
mod io;

const TSCONFIG: &str = include_str!("fixtures/unsupported-create-options/tsconfig.json");
const ADAPTER: &str = "app.useWebSocketAdapter(new WsAdapter(app));";
/// Six lines: the code of a test begins at line 7.
const IMPORTS: &str = "import { Body, Catch, Controller, Get, Injectable, Module, Param, UseFilters, UseGuards, UseInterceptors, UsePipes, ValidationPipe } from '@nestjs/common';
import type { ArgumentsHost, CallHandler, ExecutionContext } from '@nestjs/common';
import { Ack, BaseWsExceptionFilter, ConnectedSocket, MessageBody, SubscribeMessage, WebSocketGateway, WebSocketServer, WsException } from '@nestjs/websockets';
import type { Server } from 'ws';
import { WebSocket } from 'ws';
import { delay, filter, from, map, of, Subject } from 'rxjs';
";

/// `src/main.ts`; the statement of the adapter is on line 8.
fn main_ts(adapter: &str, before: &str) -> String {
    format!(
        "import {{ NestFactory }} from '@nestjs/core';\nimport {{ WsAdapter }} from '@nestjs/platform-ws';\nimport {{ IoAdapter }} from '@nestjs/platform-socket.io';\nimport {{ AppModule }} from './app.module';\n{before}\nasync function bootstrap() {{\n  const app = await NestFactory.create(AppModule);\n  {adapter}\n  await app.listen(3000);\n}}\nvoid bootstrap();\n"
    )
}

/// `nest-ultrafast check` of an app with `body` below [`IMPORTS`]: success and stderr.
/// `versions`: packages copied from the repository's node_modules with another version, or
/// as they are (`""`).
fn check(name: &str, main: &str, body: &str, versions: &[(&str, &str)]) -> (bool, String) {
    check_module(name, main, &format!("{IMPORTS}{body}"), versions)
}

/// The same with `module` as the whole `src/app.module.ts`.
fn check_module(name: &str, main: &str, module: &str, versions: &[(&str, &str)]) -> (bool, String) {
    let app = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("gateways-{name}"));
    let _ = std::fs::remove_dir_all(&app);
    std::fs::create_dir_all(app.join("src")).unwrap();
    std::fs::write(app.join("tsconfig.json"), TSCONFIG).unwrap();
    std::fs::write(app.join("src/main.ts"), main).unwrap();
    std::fs::write(app.join("src/app.module.ts"), module).unwrap();
    for (package, version) in versions {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../node_modules");
        let to = app.join("node_modules").join(package);
        copy_dir(&root.join(package), &to);
        if version.is_empty() {
            continue;
        }
        let manifest = to.join("package.json");
        let text = std::fs::read_to_string(&manifest).unwrap();
        let start = text.find("\"version\": \"").unwrap() + "\"version\": \"".len();
        let end = start + text[start..].find('"').unwrap();
        let text = format!("{}{version}{}", &text[..start], &text[end..]);
        std::fs::write(&manifest, text).unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_nest-ultrafast"))
        .args(["check", "--app", app.to_str().unwrap()])
        .output()
        .expect("run nest-ultrafast");
    (
        output.status.success(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &to.join(entry.file_name()));
        } else {
            std::fs::copy(entry.path(), to.join(entry.file_name())).unwrap();
        }
    }
}

/// A gateway with these members (from line 9 on) in an application's only module.
fn gateway(members: &str) -> String {
    decorated("@WebSocketGateway()", members)
}

/// The same with `decorators` on line 7.
fn decorated(decorators: &str, members: &str) -> String {
    format!(
        "{decorators}\nexport class Events {{\n{members}\n}}\n@Module({{ providers: [Events] }})\nexport class AppModule {{}}\n"
    )
}

/// A message handler with these parameters (line 10) and this statement (line 11).
fn handler(params: &str, statement: &str) -> String {
    gateway(&format!(
        "  @SubscribeMessage('a')\n  a({params}) {{\n    {statement}\n  }}"
    ))
}

/// Exactly these diagnostics: `code message`, and where (`file:line:column` in `src/`).
#[track_caller]
fn refused_with(
    name: &str,
    main: &str,
    body: &str,
    versions: &[(&str, &str)],
    all: &[(&str, &str)],
) {
    let (ok, stderr) = check(name, main, body, versions);
    assert!(!ok, "{name} was accepted:\n{stderr}");
    let expected: Vec<(String, String)> = all
        .iter()
        .map(|(message, at)| ((*message).to_owned(), (*at).to_owned()))
        .collect();
    assert_eq!(located(&stderr), expected, "{name}:\n{stderr}");
}

/// The diagnostics in `stderr`: `code message`, and where in `src/`.
fn located(stderr: &str) -> Vec<(String, String)> {
    let lines: Vec<&str> = stderr.lines().collect();
    lines
        .iter()
        .zip(lines.iter().skip(1))
        .filter_map(|(line, next)| {
            let (code, message) = line.strip_prefix("error[")?.split_once("]: ")?;
            let at = next.trim_start().strip_prefix("--> src/")?;
            Some((format!("{code} {message}"), at.to_owned()))
        })
        .collect()
}

#[track_caller]
fn refused(name: &str, body: &str, message: &str, at: &str) {
    let at = format!("app.module.ts:{at}");
    refused_with(name, &main_ts(ADAPTER, ""), body, &[], &[(message, &at)]);
}

#[track_caller]
fn refused_adapter(name: &str, adapter: &str, before: &str, message: &str, at: &str) {
    let body = handler("", "return 1;");
    let at = format!("main.ts:{at}");
    refused_with(
        name,
        &main_ts(adapter, before),
        &body,
        &[],
        &[(message, &at)],
    );
}

#[track_caller]
fn accepted(name: &str, main: &str, body: &str) {
    let (ok, stderr) = check(name, main, body, &[]);
    assert!(ok, "{name}:\n{stderr}");
}

#[test]
fn the_supported_forms_check() {
    let main = main_ts(ADAPTER, "");
    accepted(
        "forms",
        &main,
        "const OPTIONS = { path: '/x', cors: { origin: process.env.ORIGIN ?? '*' } };
@Catch()
class All extends BaseWsExceptionFilter {
  catch(exception: any, host: ArgumentsHost) {
    super.catch(exception instanceof WsException ? exception : exception, host);
  }
}
@Module({})
export class AppModule {}
"
        .replace(
            "exception instanceof WsException ? exception : exception",
            "exception",
        )
        .as_str(),
    );
    accepted(
        "untyped",
        &main,
        &decorated(
            "@WebSocketGateway(Number(process.env.WS_PORT ?? 81), { path: '/x', perMessageDeflate: false } as any)",
            "  @WebSocketServer() server: any;
  handleConnection(client: any) {
    client.id = 1;
  }
  @SubscribeMessage('a')
  a(client: any, data: any, ack: any) {
    this.server.clients.forEach((other: any) => {
      if (other !== client && other.readyState === WebSocket.OPEN) other.send(JSON.stringify(data));
    });
    return { event: 'a', data: client.id };
  }",
        ),
    );
    accepted(
        "service",
        &main,
        "@WebSocketGateway({ path: '/x' })
class Events {
  @WebSocketServer() server!: Server;
}
@Injectable()
class Pushes {
  constructor(private readonly events: Events) {}
  push(text: string) {
    for (const client of this.events.server.clients) client.send(text);
  }
}
@Module({ providers: [Events, Pushes] })
export class AppModule {}
",
    );
    // The adapter without a gateway, and in a function of its own.
    let empty = "@Module({})\nexport class AppModule {}\n";
    accepted("adapter-only", &main, empty);
    accepted(
        "adapter-options",
        &main_ts(
            "app.useWebSocketAdapter(new WsAdapter(app, { maxPayload: 10, maxSendBufferSize: 5, maxConcurrentMessages: 2, gracefulShutdown: false }));",
            "",
        ),
        &handler("", "return 1;"),
    );
}

#[test]
fn other_adapters_and_their_options_are_refused() {
    refused_adapter(
        "own-adapter",
        "app.useWebSocketAdapter(new OwnAdapter(app));",
        "class OwnAdapter extends WsAdapter {}",
        "NU0006 `OwnAdapter` extends `WsAdapter`: an adapter of the application's own is not supported yet",
        "8:27",
    );
    refused_adapter(
        "no-app",
        "app.useWebSocketAdapter(new WsAdapter());",
        "",
        "NU0006 `new WsAdapter()` takes the application here (`new WsAdapter(app)`): without it, a gateway has no HTTP server to share",
        "8:27",
    );
    refused_adapter(
        "http-server",
        "app.useWebSocketAdapter(new WsAdapter(app.getHttpServer()));",
        "",
        "NU0006 `new WsAdapter()` takes the application itself here: `new WsAdapter(app)`",
        "8:41",
    );
    refused_adapter(
        "unknown-adapter",
        "app.useWebSocketAdapter({} as any);",
        "",
        "NU0006 only the adapters `new IoAdapter(app)` of @nestjs/platform-socket.io and `new WsAdapter(app)` of @nestjs/platform-ws are supported here",
        "8:27",
    );
    let options = [
        (
            "graceful",
            "gracefulShutdown: true",
            "NU0006 `gracefulShutdown` of `WsAdapter` is not supported yet: without it, the clients are closed when the application shuts down",
        ),
        (
            "grace-period",
            "gracePeriod: 5",
            "NU0006 `gracePeriod` of `WsAdapter` belongs to `gracefulShutdown`, which is not supported yet",
        ),
        (
            "parser",
            "messageParser: (data) => JSON.parse(data.toString())",
            "NU0006 a `messageParser` of `WsAdapter` is not supported yet: messages are JSON with `event` and `data`",
        ),
        (
            "unclaimed",
            "unclaimedUpgradeTimeout: 5",
            "NU0006 `unclaimedUpgradeTimeout` of `WsAdapter` is not supported yet: no other listener takes an upgrade here",
        ),
    ];
    for (name, option, message) in options {
        let adapter = format!("app.useWebSocketAdapter(new WsAdapter(app, {{ {option} }}));");
        refused_adapter(name, &adapter, "", message, "8:48");
    }
}

#[test]
fn a_gateway_on_fastify_is_refused() {
    let main = "import { NestFactory } from '@nestjs/core';\nimport { FastifyAdapter } from '@nestjs/platform-fastify';\nimport { WsAdapter } from '@nestjs/platform-ws';\nimport { AppModule } from './app.module';\n\nasync function bootstrap() {\n  const app = await NestFactory.create(AppModule, new FastifyAdapter());\n  app.useWebSocketAdapter(new WsAdapter(app));\n  await app.listen(3000);\n}\nvoid bootstrap();\n";
    refused_with(
        "fastify",
        main,
        &handler("", "return 1;"),
        &[],
        &[(
            "NU0001 a gateway in an application on Fastify is not supported yet",
            "app.module.ts:7:1",
        )],
    );
}

#[test]
fn options_of_a_gateway_are_refused_by_name() {
    let options = [
        (
            "deflate",
            "perMessageDeflate: true",
            "NU0001 compressed messages (`perMessageDeflate`) are not supported yet",
        ),
        (
            "verify",
            "verifyClient: () => true",
            "NU0001 a `verifyClient` function is not supported yet: check the client in `handleConnection()`",
        ),
        (
            "protocols",
            "handleProtocols: () => 'x'",
            "NU0001 a `handleProtocols` function is not supported yet",
        ),
        (
            "namespace",
            "namespace: '/x'",
            "NU0001 `WsAdapter` does not support namespaces: Nest refuses the gateway when the application starts",
        ),
        (
            "backlog",
            "backlog: 5",
            "NU0001 the option `backlog` of `@WebSocketGateway()` is not supported yet",
        ),
    ];
    for (name, option, message) in options {
        let body = decorated(&format!("@WebSocketGateway({{ {option} }} as any)"), "");
        refused(name, &body, message, "7:21");
    }
    refused(
        "untyped-options",
        &decorated("@WebSocketGateway(80, JSON.parse('{}'))", ""),
        "NU0001 the options of `@WebSocketGateway()` need a type that names them here (an object literal, or a `const` of one)",
        "7:23",
    );
    refused(
        "second-options",
        &decorated(
            "@WebSocketGateway({ path: '/a' } as any, { path: '/b' })",
            "",
        ),
        "NU0001 `@WebSocketGateway(options)` takes nothing after its options: Nest does not read it",
        "7:42",
    );
}

#[test]
fn decorators_of_a_gateway() {
    refused(
        "two-messages",
        &gateway("  @SubscribeMessage('a')\n  @SubscribeMessage('b')\n  a() {}"),
        "NU0001 a method may have only one `@SubscribeMessage()`: Nest keeps the message of the first",
        "10:3",
    );
    refused(
        "http-decorator",
        &gateway("  @Get()\n  a() {}"),
        "NU0001 `@Get` is not supported on a method of a gateway yet",
        "9:3",
    );
    refused(
        "server-value",
        &gateway("  @WebSocketServer() server: any = 1;"),
        "NU0001 a property with `@WebSocketServer()` may have no value here: Nest replaces it",
        "9:36",
    );
    refused(
        "body-of-http",
        &handler("@Body() body: any", "return body;"),
        "NU0003 `@Body()` reads an HTTP request: the parameters of a message handler take `@MessageBody()` and `@ConnectedSocket()`",
        "10:5",
    );
    refused(
        "ack",
        &handler("@Ack() ack: any", "return ack;"),
        "NU0003 `@Ack()` is not supported: an acknowledgement is part of Socket.IO, and with `WsAdapter` the parameter is `undefined`",
        "10:5",
    );
    // Exception filters stay refused around HTTP routes.
    refused(
        "http-filter",
        "@Catch() class All extends BaseWsExceptionFilter {}\n@UseFilters(All)\n@Controller()\nclass C { @Get() a() { return 1; } }\n@Module({ controllers: [C] })\nexport class AppModule {}\n",
        "NU0001 `@UseFilters` is not supported yet",
        "8:1",
    );
    refused(
        "filter-without-catch",
        "class Plain { catch(exception: any, host: ArgumentsHost) {} }\n@UseFilters(Plain)\n@WebSocketGateway()\nclass Events {}\n@Module({ providers: [Events] })\nexport class AppModule {}\n",
        "NU0001 `Plain` has no `@Catch()` decorator: Nest calls it for every exception, which must be written as `@Catch()` here",
        "8:13",
    );
}

#[test]
fn members_of_the_objects_of_ws_are_refused_by_name() {
    let typed = "client: WebSocket, data: any";
    let untyped = "client: any, data: any";
    let refusals = [
        (
            "prepend",
            typed,
            "client.prependListener('message', () => {});",
            "NU0004 `prependListener()` of `WebSocket` (ws) is not supported yet",
            "11:12",
        ),
        (
            "listeners-untyped",
            untyped,
            "client.removeAllListeners();",
            "NU0004 `removeAllListeners()` of `WebSocket` (ws) is not supported yet",
            "11:12",
        ),
        (
            "pause",
            typed,
            "client.pause();",
            "NU0004 `pause()` of `WebSocket` (ws) is not supported yet",
            "11:12",
        ),
        (
            "join",
            untyped,
            "client.join('room');",
            "NU0004 `join()` of `WebSocket` (ws) is not supported",
            "11:12",
        ),
        (
            "onmessage",
            typed,
            "return client.onmessage;",
            "NU0004 `onmessage` of `WebSocket` (ws) is not supported yet",
            "11:19",
        ),
        (
            "set-binary-type",
            typed,
            "client.binaryType = 'arraybuffer';",
            "NU0004 assigning `binaryType` of `WebSocket` (ws) is not supported",
            "11:12",
        ),
        (
            "print",
            untyped,
            "console.log(client);",
            "NU0004 printing a `WebSocket` (ws) is not supported: its internal fields are not reproduced",
            "11:17",
        ),
        (
            "return-client",
            untyped,
            "return client;",
            "NU0004 returning a `WebSocket` (ws) is not supported: its internal fields are not reproduced",
            "11:12",
        ),
        (
            "stringify",
            typed,
            "return JSON.stringify(client);",
            "NU0004 `JSON.stringify()` of a `WebSocket` (ws) is not supported: its internal fields are not reproduced",
            "11:27",
        ),
    ];
    for (name, params, statement, message, at) in refusals {
        refused(name, &handler(params, statement), message, at);
    }
    refused(
        "request-untyped",
        &gateway(
            "  handleConnection(client: any, request: any) {\n    console.log(request.socket.remotePort);\n  }",
        ),
        "NU0004 `remotePort` of `Socket` (node:net) is not supported yet",
        "10:32",
    );
    for (name, call) in [("emit", "emit('a', 1)"), ("close", "close()")] {
        refused(
            &format!("server-{name}"),
            &gateway(&format!(
                "  @WebSocketServer() server!: Server;\n  @SubscribeMessage('a')\n  a() {{\n    this.server.{call};\n  }}"
            )),
            &format!("NU0004 `{name}()` of `WebSocketServer` (ws) is not supported yet"),
            "12:17",
        );
    }
}

#[test]
fn one_cause_has_one_diagnostic() {
    // The bootstrap is not read as far as the adapter: that says nothing about the gateway.
    let main = main_ts(ADAPTER, "").replace(
        "NestFactory.create(AppModule)",
        "NestFactory.create(AppModule, { httpsOptions: {} })",
    );
    let (_, stderr) = check("other-option", &main, &handler("", "return 1;"), &[]);
    let found = located(&stderr);
    assert!(
        found.len() == 1 && found[0].0.contains("httpsOptions"),
        "{stderr}"
    );
    // A base class that two gateways extend.
    refused(
        "base-class",
        "class Base { bad(client: WebSocket) { client.pause(); } }
@WebSocketGateway({ path: '/a' }) class A extends Base {}
@WebSocketGateway({ path: '/b' }) class B extends Base {}
@Module({ providers: [A, B] })
export class AppModule {}
",
        "NU0004 `pause()` of `WebSocket` (ws) is not supported yet",
        "7:46",
    );
    refused(
        "own-exception",
        &format!(
            "class Mine extends WsException {{ code = 1; }}\n{}",
            handler("", "throw new Mine('x');")
        ),
        "NU0004 `Mine` extends `WsException`: only a constructor that does nothing but call `super(...)` is supported in it yet",
        "7:34",
    );
    refused(
        "own-exception-test",
        &format!(
            "class Mine extends WsException {{}}\n{}",
            handler(
                "",
                "try { throw new Mine('x'); } catch (e) { return e instanceof Mine; }"
            )
        ),
        "NU0004 `instanceof Mine` is not supported yet: `Mine` extends `WsException`, and which class was thrown is not kept",
        "12:66",
    );
    refused(
        "decorated-parameter",
        &gateway("  @WebSocketServer() server!: Server;\n  tell(@MessageBody() text: string) {}"),
        "NU0001 parameter decorators are supported on route handlers and message handlers only",
        "10:8",
    );
}

#[test]
fn printing_a_collection_of_clients_is_refused() {
    let message = "NU0004 printing a collection that holds a `WebSocket` (ws) is not supported: its internal fields are not reproduced";
    for (name, field, value) in [
        (
            "print-clients",
            "@WebSocketServer() server!: Server;",
            "this.server.clients",
        ),
        (
            "print-clients-untyped",
            "@WebSocketServer() server: any;",
            "this.server.clients",
        ),
        (
            "print-map",
            "names = new Map<WebSocket, string>();",
            "this.names",
        ),
        ("print-array", "all: WebSocket[] = [];", "this.all"),
    ] {
        refused(
            name,
            &gateway(&format!(
                "  {field}\n  @SubscribeMessage('a')\n  a() {{\n    console.log({value});\n  }}"
            )),
            message,
            "12:17",
        );
    }
}

#[test]
fn listeners_of_a_client() {
    accepted(
        "listeners",
        &main_ts(ADAPTER, ""),
        &format!(
            "function listen(data: any) {{ console.log(String(data)); }}\n{}",
            handler(
                "client: WebSocket",
                "const local = (code: number, reason: Buffer) => console.log(code, reason.toString());
    client.on('close', local).off('close', local);
    client.once('message', function (data, isBinary) { console.log(data.toString(), isBinary); });
    client.on('ping', listen);
    client.on('error', console.error);
    client.addListener('pong', async () => {});
    client.ping('x', false, (error) => console.log(error?.message));
    client.send('x', (error) => { if (error) console.log(error.message); });"
            )
        ),
    );
    let typed = "client: WebSocket, name: string";
    for (name, statement, message, at) in [
        (
            "listener-event",
            "client.on(name, () => {});",
            "NU0004 `on()` of `WebSocket` (ws) needs the name of the event written here",
            "11:15",
        ),
        (
            "listener-this",
            "client.on('pong', function () { this.close(); });",
            "NU0004 `this` of a listener (Node sets it to the client) is not supported: use the variable that holds the client",
            "11:37",
        ),
        (
            "listener-value",
            "client.on('pong', (client as any).answer);",
            "NU0004 a listener must be a function written here, a `const` of this function that holds one, or a function of the module",
            "11:23",
        ),
        (
            "listener-assigns",
            "let n = 0; client.on('pong', () => { n += 1; });",
            "NU0004 `n` is a variable of the enclosing function: a listener cannot assign it yet (the value it returns can carry it out)",
            "11:42",
        ),
    ] {
        refused(name, &handler(typed, statement), message, at);
    }
}

#[test]
fn methods_of_a_gateway_that_packages_call() {
    accepted(
        "packages",
        &main_ts(ADAPTER, ""),
        "import { OnEvent } from '@nestjs/event-emitter';
import { Cron, Interval, Timeout } from '@nestjs/schedule';
@WebSocketGateway()
class G {
  @OnEvent('a') a(value: any) {}
  @Cron('* * * * * *') b() {}
  @Interval(1000) c() {}
  @Timeout(1000) @SubscribeMessage('d') d() {}
}
@Module({ providers: [G] })
export class AppModule {}
",
    );
}

#[test]
fn a_const_that_holds_the_adapter() {
    let held = |statements: &str| main_ts(ADAPTER, "").replace(ADAPTER, statements);
    let app = handler("", "return 1;");
    accepted(
        "held-adapter",
        &held(
            "const adapter = new WsAdapter(app, { maxPayload: 5 });\n  app.useWebSocketAdapter(adapter);",
        ),
        &app,
    );
    let (_, stderr) = check(
        "held-adapter-used",
        &held(
            "const adapter = new WsAdapter(app);\n  app.useWebSocketAdapter(adapter);\n  adapter.setMessageParser((data: any) => data);",
        ),
        &app,
        &[],
    );
    let found = located(&stderr);
    assert!(
        found[0].0.contains("the adapter of the gateways is supported as the argument of `app.useWebSocketAdapter()` only"),
        "{stderr}"
    );
}

#[test]
fn a_base_class_and_the_fields_of_a_service() {
    let app = |base: &str, body: &str| {
        format!(
            "import {{ Logger }} from '@nestjs/common';
@Injectable() class S {{ server: any; count = 0; got = new Logger('S'); }}
abstract class Base {{ {base} }}
@WebSocketGateway() class G extends Base {{
  constructor(private readonly s: S) {{ super(); }}
  {body}
}}
@Module({{ providers: [G, S] }})
export class AppModule {{}}
"
        )
    };
    accepted(
        "base-handlers",
        &main_ts(ADAPTER, ""),
        &app(
            "@SubscribeMessage('a') a(@MessageBody() v: any) { return v; }",
            "afterInit(server: Server) { this.s.server = server; }
  @SubscribeMessage('a') a(@MessageBody() v: any) { return super.a(this.s.count); }",
        ),
    );
    for (name, base, body, message) in [
        (
            "base-parameters",
            "@SubscribeMessage('a') a(@MessageBody() v: any) { return v; }",
            "@SubscribeMessage('a') a(v: any) { return 1; }",
            "NU0001 `a()` overrides a method whose parameters have decorators, which Nest reads here too: write the same ones",
        ),
        (
            "field-op",
            "",
            "b() { this.s.count += 1; }",
            "NU0004 `this.s.count` is a field of an injected provider: only `=` is supported for it here",
        ),
        (
            "field-logger",
            "",
            "b() { return this.s.got; }",
            "NU0004 `this.s` is an injected provider: only its methods can be called (`this.s.method()`)",
        ),
    ] {
        let (_, stderr) = check(name, &main_ts(ADAPTER, ""), &app(base, body), &[]);
        let found = located(&stderr);
        assert!(
            found.len() == 1 && found[0].0 == message,
            "{name}: {found:?}\n{stderr}"
        );
    }
}

#[test]
fn hooks_as_nest_declares_them() {
    accepted(
        "hooks",
        &main_ts(ADAPTER, ""),
        &gateway(
            "  handleConnection(@ConnectedSocket() client: WebSocket, ...args: any[]) {
    const [request] = args;
    client.send(args[0].url + request.method + args.length);
  }
  handleDisconnect(client: WebSocket, ...args: any[]) {}",
        ),
    );
    refused(
        "hook-request",
        &gateway(
            "  handleConnection(client: WebSocket, ...args: any[]) {\n    args[0].destroy();\n  }",
        ),
        "NU0004 `destroy()` of `IncomingMessage` (node:http) is not supported yet",
        "10:13",
    );
}

#[test]
fn observables_of_message_handlers() {
    let refusals = [
        (
            "operator",
            "return of(1).pipe(delay(1));",
            "NU0004 only the RxJS operators `map(callback)`, `filter(callback)`, `take(count)` and `tap(callback)` are supported here yet",
            "11:23",
        ),
        (
            "from-scheduler",
            "return from([1], null as any);",
            "NU0004 `from()` takes one value here",
            "11:22",
        ),
        (
            "kept",
            "const values = of(1); return values;",
            "NU0004 an Observable is supported here only as the value a message handler, `intercept()` or a method of that type returns",
            "11:20",
        ),
    ];
    for (name, statement, message, at) in refusals {
        refused(name, &handler("", statement), message, at);
    }
    // An interceptor that makes one runs around a gateway, not around a route.
    let class = "@Injectable()\nclass Cached { intercept(context: ExecutionContext, next: CallHandler) { return of(1); } }\n";
    accepted(
        "cached-gateway",
        &main_ts(ADAPTER, ""),
        &format!(
            "{class}@UseInterceptors(Cached)\n@WebSocketGateway()\nclass Events {{ @SubscribeMessage('a') a() {{}} }}\n@Module({{ providers: [Events] }})\nexport class AppModule {{}}\n"
        ),
    );
    refused(
        "cached-route",
        &format!(
            "{class}@UseInterceptors(Cached)\n@Controller()\nclass C {{ @Get() a() {{ return 1; }} }}\n@Module({{ controllers: [C] }})\nexport class AppModule {{}}\n"
        ),
        "NU0001 `Cached` is not supported on an HTTP route: it makes an Observable of its own (`of()`, `from()`, ...) or uses `filter()` or `take()`, which is supported around the message handlers of a gateway only",
        "9:18",
    );
}

#[test]
fn exception_factories() {
    let pipe = |factory: &str| {
        gateway(&format!(
            "  @UsePipes(new ValidationPipe({{ exceptionFactory: {factory} }}))\n  @SubscribeMessage('a')\n  a() {{}}"
        ))
    };
    accepted(
        "factory",
        &main_ts(ADAPTER, ""),
        &pipe("(errors) => new WsException(errors)"),
    );
    refused(
        "factory-async",
        &pipe("async (errors) => new WsException(errors)"),
        "NU0004 `exceptionFactory` takes a function written here, not `async`: `(errors) => new WsException(...)`",
        "9:52",
    );
}

/// The packages run at one version, from 12.5.0 on.
#[test]
fn versions_outside_the_range_are_refused() {
    let body = handler("", "return 1;");
    let main = main_ts(ADAPTER, "");
    refused_with(
        "old",
        &main,
        &body,
        &[("@nestjs/websockets", "12.4.2")],
        &[(
            "NU0010 a gateway is not supported with this release: @nestjs/websockets 12.4.2, before 12.5.0, answers handshakes and closes clients in other ways, which nest-ultrafast does not reproduce: update Nest's packages to 12.5.0 or later",
            "app.module.ts:7:1",
        )],
    );
    refused_with(
        "mixed",
        &main,
        &body,
        &[("@nestjs/platform-ws", "12.5.1")],
        &[(
            "NU0010 @nestjs/platform-ws 12.5.1 with @nestjs/core 12.6.3: the packages of Nest must have the same version here",
            "main.ts:8:3",
        )],
    );
}

/// `ThrottlerGuard` counts by `req.ip`, `AuthGuard()` reads a request's headers: around a
/// message Nest runs them too, on what is no request. On both adapters.
#[test]
fn guards_that_read_a_request_are_refused_around_messages() {
    const IMPORTS: &str = "import { Injectable, Module, UseGuards } from '@nestjs/common';
import { APP_GUARD } from '@nestjs/core';
import { AuthGuard } from '@nestjs/passport';
import { SkipThrottle, ThrottlerGuard, ThrottlerModule } from '@nestjs/throttler';
import { SubscribeMessage, WebSocketGateway } from '@nestjs/websockets';
@Injectable() class OwnGuard extends ThrottlerGuard {}
";
    const COUNTS: &str = "counts by `req.ip`, which a socket does not have, so all clients together get one limit in Nest, and what is over it is answered with `Internal server error`; put `@SkipThrottle()` on `Events` to leave its messages out";
    // Lines 7 to 13; `guards` is on line 7, the message handlers are on 9 and 10.
    let app = |guards: &str, global: &str, first: &str, second: &str| {
        let global = if global.is_empty() {
            String::new()
        } else {
            format!(", {{ provide: APP_GUARD, useClass: {global} }}")
        };
        format!(
            "{IMPORTS}{guards} @WebSocketGateway()\nexport class Events {{\n  {first} @SubscribeMessage('a') a() {{}}\n  {second} @SubscribeMessage('b') b() {{}}\n}}\n@Module({{ imports: [ThrottlerModule.forRoot([{{ ttl: 1000, limit: 1 }}])], providers: [Events{global}] }})\nexport class AppModule {{}}\n"
        )
    };
    let skip = "@SkipThrottle()";
    let own = format!("it extends `ThrottlerGuard`, which {COUNTS}");
    let counts = format!("it {COUNTS}");
    let http = "it reads an HTTP request".to_owned();
    let refused = [
        (
            "",
            "ThrottlerGuard",
            "",
            "",
            "ThrottlerGuard",
            &counts,
            "12:126",
        ),
        (
            "",
            "ThrottlerGuard",
            skip,
            "",
            "ThrottlerGuard",
            &counts,
            "12:126",
        ),
        (
            "@SkipThrottle({ default: false })",
            "ThrottlerGuard",
            "",
            "",
            "ThrottlerGuard",
            &counts,
            "12:126",
        ),
        ("", "OwnGuard", "", "", "OwnGuard", &own, "12:126"),
        (
            "@UseGuards(ThrottlerGuard)",
            "",
            "",
            "",
            "ThrottlerGuard",
            &counts,
            "7:12",
        ),
        (
            "",
            "",
            "",
            "@UseGuards(ThrottlerGuard)",
            "ThrottlerGuard",
            &counts,
            "10:14",
        ),
        (
            "@UseGuards(AuthGuard('jwt'))",
            "",
            "",
            "",
            "AuthGuard('jwt')",
            &http,
            "7:12",
        ),
    ];
    let accepted = [
        (skip, "ThrottlerGuard", "", ""),
        (skip, "OwnGuard", "", ""),
        ("", "ThrottlerGuard", skip, skip),
        ("@UseGuards(ThrottlerGuard) @SkipThrottle()", "", "", ""),
    ];
    for (adapter, main) in [("ws", main_ts(ADAPTER, "")), ("io", main_ts("", ""))] {
        for (index, (guards, global, first, second, name, why, at)) in refused.iter().enumerate() {
            let module = app(guards, global, first, second);
            let (ok, stderr) =
                check_module(&format!("guard-{adapter}-{index}"), &main, &module, &[]);
            let message = format!("NU0001 `{name}` is not supported on a gateway: {why}");
            assert!(!ok);
            assert_eq!(
                located(&stderr),
                [(message, format!("app.module.ts:{at}"))],
                "{stderr}"
            );
        }
        for (index, (guards, global, first, second)) in accepted.iter().enumerate() {
            let module = app(guards, global, first, second);
            let (ok, stderr) =
                check_module(&format!("guard-{adapter}-ok-{index}"), &main, &module, &[]);
            assert!(ok, "{stderr}");
        }
    }
}

/// `ThrottlerGuard` asks for each throttler of the module whether it is skipped.
#[test]
fn a_named_throttler_that_is_not_skipped_is_refused_around_messages() {
    let module = |throttlers: &str, skip: &str| {
        format!(
            "import {{ Module }} from '@nestjs/common';
import {{ APP_GUARD }} from '@nestjs/core';
import {{ SkipThrottle, ThrottlerGuard, ThrottlerModule }} from '@nestjs/throttler';
import {{ SubscribeMessage, WebSocketGateway }} from '@nestjs/websockets';
const LONG = 'long';
@{skip} @WebSocketGateway()
export class Events {{ @SubscribeMessage('a') a() {{}} }}
@Module({{ imports: [{throttlers}], providers: [Events, {{ provide: APP_GUARD, useClass: ThrottlerGuard }}] }})
export class AppModule {{}}
"
        )
    };
    let two = "ThrottlerModule.forRoot([{ name: 'short', ttl: 1000, limit: 1 }, { name: LONG, ttl: 9000, limit: 5 }])";
    let later = "ThrottlerModule.forRootAsync({ useFactory: () => ({ throttlers: [{ name: 'short', ttl: 1000, limit: 1 }] }) })";
    let mixed =
        "ThrottlerModule.forRoot([{ ttl: 1000, limit: 1 }, { name: 'a-b', ttl: 9000, limit: 5 }])";
    let main = main_ts("", "");
    for (index, (throttlers, skip, wanted, column)) in [
        (two, "SkipThrottle()", Some("short: true, long: true"), 178),
        (
            two,
            "SkipThrottle({ short: true })",
            Some("short: true, long: true"),
            178,
        ),
        (two, "SkipThrottle({ short: true, long: true })", None, 0),
        (later, "SkipThrottle()", Some("short: true"), 186),
        (later, "SkipThrottle({ short: true })", None, 0),
        (
            mixed,
            "SkipThrottle()",
            Some("default: true, \"a-b\": true"),
            164,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let name = format!("named-throttler-{index}");
        let (ok, stderr) = check_module(&name, &main, &module(throttlers, skip), &[]);
        let expected = wanted.map(|names| {
            (
                format!("NU0001 `ThrottlerGuard` is not supported on a gateway: it counts by `req.ip`, which a socket does not have, so all clients together get one limit in Nest, and what is over it is answered with `Internal server error`; put `@SkipThrottle({{ {names} }})` on `Events` to leave its messages out"),
                format!("app.module.ts:8:{column}"),
            )
        });
        assert_eq!(ok, expected.is_none(), "{stderr}");
        assert_eq!(located(&stderr), Vec::from_iter(expected), "{stderr}");
    }
}

/// Nest names the client `custom` for the pipes, so a global `ValidationPipe` lets it pass.
#[test]
fn a_global_validation_pipe_lets_the_client_pass() {
    let main = |options: &str| {
        main_ts("", "").replace(
            "  await app.listen",
            &format!(
                "  app.useGlobalPipes(new ValidationPipe({{ {options} }}));\n  await app.listen"
            ),
        )
    };
    let imports = "import { ValidationPipe } from '@nestjs/common';\n";
    let module = "import { Module } from '@nestjs/common';
import { ConnectedSocket, MessageBody, SubscribeMessage, WebSocketGateway } from '@nestjs/websockets';
import { Socket } from 'socket.io';
@WebSocketGateway()
export class Events {
  @SubscribeMessage('a') a(@ConnectedSocket() client: Socket, @MessageBody() data: string) { return client.id + data; }
  @SubscribeMessage('b') b(client: Socket, data: string) { return client.id + data; }
}
@Module({ providers: [Events] })
export class AppModule {}
";
    for (index, (options, places)) in [
        ("transform: true, whitelist: true", &[][..]),
        (
            "transform: true, validateCustomDecorators: true",
            &["app.module.ts:6:55", "app.module.ts:7:36"][..],
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let main = format!("{imports}{}", main(options));
        assert!(main.contains("useGlobalPipes"), "{main}");
        let (ok, stderr) = check_module(&format!("piped-client-{index}"), &main, module, &[]);
        let expected = places.iter().map(|at| {
            let message = "NU0003 `ValidationPipe` cannot validate `Socket` yet: it makes a `new Socket()` for the value, which is not reproduced";
            (message.to_owned(), (*at).to_owned())
        });
        assert_eq!(ok, places.is_empty(), "{stderr}");
        assert_eq!(located(&stderr), Vec::from_iter(expected), "{stderr}");
    }
}
