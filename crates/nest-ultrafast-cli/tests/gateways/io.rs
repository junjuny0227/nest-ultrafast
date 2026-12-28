//! Gateways on `IoAdapter`, Nest's default adapter (frontend/lib/socketio.mjs): what is
//! refused, with the whole message, line and column (the negative controls of
//! difftest/io.mjs and its `io-*` apps), and forms that pass.

use super::{check_module, located, main_ts};

/// Four lines: the code of a test begins at line 5.
const IMPORTS: &str = "import { Injectable, Module } from '@nestjs/common';
import { Ack, ConnectedSocket, MessageBody, SubscribeMessage, WebSocketGateway, WebSocketServer } from '@nestjs/websockets';
import { Namespace, Server, Socket } from 'socket.io';

";
const BODY: &str = "@WebSocketGateway()\nexport class Events {}\n@Module({ providers: [Events] })\nexport class AppModule {}\n";

/// A gateway: its members begin on line 7, one that is on Socket.IO by default.
fn gateway(members: &str) -> String {
    BODY.replace(
        "{}\n@Module",
        &format!("{{\n  @WebSocketServer() server!: Server;\n{members}\n}}\n@Module"),
    )
}

/// The statement is on line 10, from column 5.
fn statement(client: &str, statement: &str) -> String {
    gateway(&format!(
        "  @SubscribeMessage('a')\n  a(@ConnectedSocket() {client}, @MessageBody() data: any) {{\n    {statement}\n  }}"
    ))
}

#[track_caller]
fn refused_with(
    name: &str,
    main: &str,
    body: &str,
    versions: &[(&str, &str)],
    all: &[(&str, &str)],
) {
    let (ok, stderr) = check_module(name, main, &format!("{IMPORTS}{body}"), versions);
    assert!(!ok, "{name} was accepted:\n{stderr}");
    let expected: Vec<(String, String)> = all
        .iter()
        .map(|(message, at)| ((*message).to_owned(), (*at).to_owned()))
        .collect();
    assert_eq!(located(&stderr), expected, "{name}:\n{stderr}");
}

#[track_caller]
fn refused(name: &str, body: &str, message: &str, at: &str) {
    let at = format!("app.module.ts:{at}");
    refused_with(name, &main_ts("", ""), body, &[], &[(message, &at)]);
}

#[track_caller]
fn accepted(name: &str, main: &str, body: &str) {
    let (ok, stderr) = check_module(name, main, &format!("{IMPORTS}{body}"), &[]);
    assert!(ok, "{name}:\n{stderr}");
}

#[test]
fn the_supported_forms_check() {
    let all = BODY.replace(
        "@WebSocketGateway()",
        "const options = { cors: { origin: process.env.ORIGIN?.split(',') ?? '*' }, transports: ['websocket', 'polling'] as const };\n@WebSocketGateway({ namespace: 'chat', path: '/io', ...options, pingInterval: 5, pingTimeout: 5, maxHttpBufferSize: 100, cookie: true, connectTimeout: 5, serveClient: false } as any)",
    );
    accepted("io-options", &main_ts("", ""), &all);
    let off = BODY.replace(
        "Gateway()",
        "Gateway({ perMessageDeflate: false, allowEIO3: false, transports: ['polling'] })",
    );
    accepted("io-options-off", &main_ts("", ""), &off);
    accepted(
        "io-adapter-options",
        &main_ts(
            "app.useWebSocketAdapter(new IoAdapter(app, { maxConcurrentMessages: 5, maxWaitingMessages: 5 }));",
            "",
        ),
        BODY,
    );
    // Socket.IO's adapter is chosen by nobody, and a class of the application's own that is
    // never used changes nothing (sample 02).
    accepted(
        "io-unused-adapter",
        &main_ts("", "export class RedisIoAdapter extends IoAdapter {}"),
        BODY,
    );
    accepted(
        "io-objects",
        &main_ts("", ""),
        &gateway(
            "  handleConnection(client: Socket, ...args: any[]) {
    client.join(['a', 'b']);
    client.data.user = client.handshake.auth.user ?? client.handshake.query.user;
    (client as any).seen = true;
  }
  @SubscribeMessage('a')
  async a(client: Socket, data: any, ack: (value: number) => void) {
    client.broadcast.to('a').except('b').emit('x', data, 1);
    client.volatile.emit('y');
    this.server.of('/x').to('a').emit('z', Array.from(client.rooms));
    this.server.in('a').socketsJoin('c');
    ack?.((await this.server.in('a').fetchSockets()).length);
    return this.server.sockets.adapter.rooms.get('a')?.size ?? 0;
  }
  @SubscribeMessage('b')
  b(@Ack() ack: any) {
    ack(1);
  }",
        ),
    );
}

#[test]
fn adapters_of_the_application_are_refused() {
    let adapters = [
        (
            "io-subclass",
            "new RedisIoAdapter(app)",
            "class RedisIoAdapter extends IoAdapter { createIOServer(port: number, options?: any): any { return super.createIOServer(port, options); } }",
            "NU0006 `RedisIoAdapter` extends `IoAdapter`: an adapter of the application's own is not supported yet: pass `new IoAdapter(app)`, and set the options in `@WebSocketGateway()`",
            "8:27",
        ),
        (
            "io-no-app",
            "new IoAdapter()",
            "",
            "NU0006 `new IoAdapter()` takes the application here (`new IoAdapter(app)`): without it, a gateway has no HTTP server to share",
            "8:27",
        ),
        (
            "io-http-server",
            "new IoAdapter(app.getHttpServer())",
            "",
            "NU0006 `new IoAdapter()` takes the application itself here: `new IoAdapter(app)`",
            "8:41",
        ),
        (
            "io-adapter-option",
            "new IoAdapter(app, { cors: true } as any)",
            "",
            "NU0006 the option `cors` of `new IoAdapter()` is not supported yet",
            "8:48",
        ),
    ];
    for (name, adapter, before, message, at) in adapters {
        let main = main_ts(&format!("app.useWebSocketAdapter({adapter});"), before);
        let at = format!("main.ts:{at}");
        refused_with(name, &main, BODY, &[], &[(message, &at)]);
    }
}

#[test]
fn options_are_refused_by_name() {
    let options = [
        (
            "deflate",
            "perMessageDeflate: true",
            "`perMessageDeflate` is not supported: the compressed bytes would differ from those of Node's zlib",
            21,
        ),
        (
            "eio3",
            "allowEIO3: true",
            "the Socket.IO option `allowEIO3` is not supported: clients of Socket.IO 2 speak another protocol",
            21,
        ),
        (
            "recovery",
            "connectionStateRecovery: {}",
            "the Socket.IO option `connectionStateRecovery` is not supported yet",
            21,
        ),
        (
            "cleanup",
            "cleanupEmptyChildNamespaces: true",
            "the Socket.IO option `cleanupEmptyChildNamespaces` is not supported: it belongs to dynamic namespaces",
            21,
        ),
        (
            "allow",
            "allowRequest: (req: any, callback: any) => callback(null, true)",
            "an `allowRequest` function is not supported yet: check the client in `handleConnection()`",
            21,
        ),
        (
            "adapter",
            "adapter: undefined",
            "the Socket.IO option `adapter` is not supported: nest-ultrafast runs Socket.IO's in-memory adapter only",
            21,
        ),
        (
            "parser",
            "parser: undefined",
            "the Socket.IO option `parser` is not supported: messages have Socket.IO's own format",
            21,
        ),
        (
            "engine",
            "wsEngine: undefined",
            "the Socket.IO option `wsEngine` is not supported: WebSockets are the runtime's own",
            21,
        ),
        (
            "host",
            "host: 'localhost'",
            "`host` is no option of Socket.IO: a gateway with a port of its own listens on every address, and Node ignores it",
            21,
        ),
        (
            "payload",
            "maxPayload: 5",
            "`maxPayload` is an option of `WsAdapter`: Socket.IO's is `maxHttpBufferSize`",
            21,
        ),
        (
            "unknown",
            "destroyUpgrade: false",
            "the option `destroyUpgrade` of `@WebSocketGateway()` is not supported yet",
            21,
        ),
        (
            "dynamic",
            "namespace: /^\\/room-/",
            "dynamic namespaces (a regular expression or a function as `namespace`) are not supported: write the name as a string",
            32,
        ),
        (
            "webtransport",
            "transports: ['polling', 'webtransport']",
            "the transport `webtransport` is not supported: nest-ultrafast supports `polling` and `websocket`",
            45,
        ),
        (
            "cors",
            "cors: (req: any, callback: any) => callback(null, {})",
            "a function as `cors` is not supported yet: write the options",
            27,
        ),
        (
            "origin",
            "cors: { origin: (origin: any, callback: any) => callback(null, true) }",
            "a function as `cors.origin` is not supported yet: write the origins as a string or an array of strings",
            29,
        ),
    ];
    for (name, option, message, column) in options {
        let body = BODY.replace("Gateway()", &format!("Gateway({{ {option} }} as any)"));
        let (name, message) = (format!("io-option-{name}"), format!("NU0001 {message}"));
        refused(&name, &body, &message, &format!("5:{column}"));
    }
}

/// What `const options: GatewayMetadata` may have is not what it has.
#[test]
fn a_const_with_the_type_of_the_options_is_read_by_its_value() {
    let options = |value: &str| {
        BODY.replace(
            "@WebSocketGateway()",
            &format!("import type {{ GatewayMetadata }} from '@nestjs/websockets';\nconst options: GatewayMetadata = {value};\n@WebSocketGateway(options)"),
        )
    };
    accepted(
        "io-options-typed",
        &main_ts("", ""),
        &options("{ namespace: 'x', cors: { origin: '*' } }"),
    );
    refused(
        "io-options-typed-refused",
        &options("{ namespace: 'x', allowEIO3: true }"),
        "NU0001 the Socket.IO option `allowEIO3` is not supported: clients of Socket.IO 2 speak another protocol",
        "6:52",
    );
    refused(
        "io-options-returned",
        &options("{}").replace("(options)", "((() => options)())"),
        "NU0001 the options of `@WebSocketGateway()` need a type that names them here (an object literal, or a `const` of one)",
        "7:19",
    );
}

#[test]
fn the_server_goes_to_a_property_of_a_gateway() {
    let gateway = BODY.replace(
        "{}\n@Module",
        "{ @WebSocketServer() static io: Server; }\n@Module",
    );
    refused(
        "io-static-server",
        &gateway,
        "NU0001 `@WebSocketServer()` on a static property is not supported: Nest gives the server to a property of the instance and leaves `null` in this one",
        "6:23",
    );
    let service = format!(
        "@Injectable()\nexport class Service {{ @WebSocketServer() io!: Server; send() {{ this.io.emit('x'); }} }}\n{}",
        BODY.replace("[Events] })", "[Events, Service] })"),
    );
    refused(
        "io-server-in-a-service",
        &service,
        "NU0007 `@WebSocketServer()` in a class without `@WebSocketGateway()` is not supported: Nest leaves the property `null` or `undefined` there; inject the gateway and read its server",
        "6:24",
    );
}

#[test]
fn members_of_the_objects_of_socket_io_are_refused_by_name() {
    const LISTENER: &str = "not supported: listeners of its own are not supported: `@SubscribeMessage()` and the hooks of the gateway hear the clients";
    const THERE: &str = "takes a middleware that is written there: `(client, next) => { ... }`";
    const MEMORY: &str = "nest-ultrafast runs Socket.IO's in-memory adapter only";
    let typed = "client: Socket";
    let untyped = "client: any";
    let refusals = [
        (typed, "client.conn.close();", "NU0004 `close()` of `Socket` (engine.io) is not supported: use `client.disconnect(true)`".to_owned(), 17),
        (untyped, "return client.conn.transport.sid;", "NU0004 `sid` of `Transport` (engine.io) is not supported yet".to_owned(), 34),
        (typed, "return client.request.socket;", "NU0004 `socket` of `IncomingMessage` (node:http) is not supported: read `client.handshake.address`".to_owned(), 27),
        (untyped, "client.join('r').then(() => 1);", "NU0004 `then()` behind `join()` of `Socket` (socket.io) is not supported: with the in-memory adapter `join()` gives `undefined`, and Node throws a `TypeError`".to_owned(), 22),
        (untyped, "client.data[data] += 1;", "NU0004 only `=` is supported for `client.data[data]` here: write `client.data[data] = ...`".to_owned(), 5),
        (typed, "client.use((event, next) => next());", "NU0004 `use()` of `Socket` (socket.io) is not supported: middleware for the packets of a client is not supported yet: check them in a guard or a pipe".to_owned(), 12),
        (typed, "client.on(data, () => {});", "NU0004 `on()` of `Socket` (socket.io) needs the name of the event written here".to_owned(), 15),
        (typed, "client.on('x', console.log);", "NU0004 `on()` of `Socket` (socket.io) with a function that is not written in this application is not supported yet: how many arguments it gets is not known here".to_owned(), 20),
        (untyped, "client.onAny(() => {});", "NU0004 `onAny()` of `Socket` (socket.io) is not supported: only `on()`, `once()`, `off()`, `addListener()` and `removeListener()` are supported yet".to_owned(), 12),
        (typed, "const join = client.join;", "NU0004 reading `join` of `Socket` (socket.io) without calling it is not supported yet".to_owned(), 25),
        (untyped, "client.disconnect(true, 1);", "NU0004 `disconnect()` of `Socket` (socket.io) with more than 1 argument is not supported yet".to_owned(), 29),
        (
            typed,
            "const { id, client: own } = client;",
            "NU0004 `client` of `Socket` (socket.io) is not supported: it is socket.io's own object: `emit`, `join`, `disconnect` and the like are supported on a client".to_owned(),
            17,
        ),
        (
            typed,
            "const { time } = client.handshake;",
            "NU0004 `time` of a `Handshake` (socket.io) is supported as `client.handshake.time` here".to_owned(),
            13,
        ),
        (
            typed,
            "return { ...client };",
            "NU0004 copying a `Socket` (socket.io) is not supported: its internal fields are not reproduced".to_owned(),
            17,
        ),
        (
            untyped,
            "return Object.keys(client);",
            "NU0004 listing the properties of a `Socket` (socket.io) is not supported: its internal fields are not reproduced".to_owned(),
            24,
        ),
        (
            typed,
            "console.log(client);",
            "NU0004 printing a `Socket` (socket.io) is not supported: its internal fields are not reproduced".to_owned(),
            17,
        ),
        (typed, "const { handshake } = client; return handshake.time;", "NU0004 `time` of a `Handshake` (socket.io) is supported as `client.handshake.time` here".to_owned(), 52),
        (typed, "this.server.use(data);", format!("NU0004 `use()` of `Server` (socket.io) {THERE}"), 21),
        (typed, "this.server.on('connection', () => {});", format!("NU0004 `on()` of `Server` (socket.io) is {LISTENER}"), 17),
        (typed, "this.server.adapter(data);", format!("NU0004 `adapter()` of `Server` (socket.io) is not supported: an adapter of its own (`createAdapter()` of Redis and others) is not supported: {MEMORY}"), 17),
        (typed, "return (this.server.adapter as any).rooms;", "NU0004 `adapter` of `Server` (socket.io) is not supported: it is a method of the server; the adapter of a namespace is read as `server.sockets.adapter`, or as `server.adapter` of a property typed `Namespace` in a gateway with a `namespace`".to_owned(), 25),
        (typed, "this.server.serverSideEmit('x');", format!("NU0004 `serverSideEmit()` of `Server` (socket.io) is not supported: messages between the servers of a cluster need an adapter that connects them, and {MEMORY}"), 17),
        (typed, "return this.server.close();", "NU0004 `close()` of `Server` (socket.io) is not supported yet".to_owned(), 24),
        (typed, "this.server.of(/x/).emit('x');", "NU0004 `of()` of `Server` (socket.io) with a regular expression or a function (a dynamic namespace) is not supported: write the name as a string".to_owned(), 20),
        (typed, "this.server.of('/x', () => {});", "NU0004 `of()` of `Server` (socket.io) with a listener is not supported yet".to_owned(), 26),
        (typed, "client.nsp.use(data);", format!("NU0004 `use()` of `Namespace` (socket.io) {THERE}"), 20),
        (typed, "return client.nsp.adapter.serverCount();", "NU0004 `serverCount()` of `Adapter` (socket.io-adapter) is not supported yet".to_owned(), 31),
        (typed, "return this.server.engine.generateId;", "NU0004 `generateId` of `Server` (engine.io) is not supported yet".to_owned(), 31),
    ];
    for (index, (client, code, message, column)) in refusals.iter().enumerate() {
        refused(
            &format!("io-member-{index}"),
            &statement(client, code),
            message,
            &format!("10:{column}"),
        );
    }
}

#[test]
fn releases_that_were_not_compared_are_refused() {
    let main = main_ts("", "");
    let websockets = ("@nestjs/websockets", "");
    let platform = ("@nestjs/platform-socket.io", "");
    let refusals = [
        (
            "io-old-nest",
            vec![
                ("@nestjs/websockets", "12.4.0"),
                ("@nestjs/platform-socket.io", "12.4.0"),
            ],
            "NU0010 a gateway is not supported with this release: @nestjs/websockets 12.4.0, before 12.5.0, answers handshakes and closes clients in other ways, which nest-ultrafast does not reproduce: update Nest's packages to 12.5.0 or later",
        ),
        (
            "io-mixed",
            vec![websockets, ("@nestjs/platform-socket.io", "12.5.0")],
            "NU0010 @nestjs/platform-socket.io 12.5.0 with @nestjs/core 12.6.3: the packages of Nest must have the same version here",
        ),
        (
            "io-old-socket",
            vec![websockets, platform, ("socket.io", "4.7.5")],
            "NU0010 @nestjs/platform-socket.io runs socket.io 4.7.5, which nest-ultrafast does not reproduce: it supports socket.io >=4.8.4 <4.9.0",
        ),
        (
            "io-old-engine",
            vec![
                websockets,
                platform,
                ("socket.io", ""),
                ("engine.io", "6.6.12"),
            ],
            "NU0010 @nestjs/platform-socket.io runs engine.io 6.6.12, which nest-ultrafast does not reproduce: it supports engine.io >=6.6.13 <6.7.0",
        ),
        (
            "io-old-parser",
            vec![
                websockets,
                platform,
                ("socket.io", ""),
                ("socket.io-parser", "4.2.6"),
            ],
            "NU0010 @nestjs/platform-socket.io runs socket.io-parser 4.2.6, which nest-ultrafast does not reproduce: it supports socket.io-parser >=4.2.7 <4.3.0",
        ),
    ];
    for (name, versions, message) in refusals {
        refused_with(
            name,
            &main,
            BODY,
            &versions,
            &[(message, "app.module.ts:5:1")],
        );
    }
}
