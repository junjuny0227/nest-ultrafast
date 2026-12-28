// Gateways (M24): the decorators of @nestjs/websockets, and the objects of `ws` that a
// gateway's code holds on `WsAdapter`. Those of socket.io, Nest's default, are in
// socketio.mjs; which adapter an application runs on is known before its classes are read
// ([`runsOnWs`]).
//
// The class reader (collect.mjs) reads a gateway as the provider it is and asks this module
// about its decorators; the compiler (handler.mjs) asks it about calls and properties of a
// `WebSocket`, a `WebSocketServer` and the `IncomingMessage` of `handleConnection()`, or of
// a `Socket`, a `Server` and the like. What they do when the application runs is crates/nest-ultrafast-runtime/src/gateway.rs.
//
// A member of those objects that is not reproduced is refused by name where the code uses
// it, by its declared type. A client without a type (`client: any`, as in Nest's own
// sample) is known by its place in a message handler or hook; anywhere else a call of
// `send`, `close` or `terminate` on an untyped value is looked up when it runs.

import ts from 'typescript';

import { Code } from './diagnostics.mjs';
import { describeDecorator, packageExport, resolveSymbol } from './symbols.mjs';
import { IO, IO_ADAPTER_OPTIONS, IO_CALLS, IO_OFF, IO_OPTIONS, IO_REFUSED, SOCKET_IO_HELP, ioObjectNamed, ioOptionProblem } from './socketio.mjs';
import { FIXED_IN, PLATFORM_SOCKET_IO, PLATFORM_WS, WEBSOCKETS, checkVersions, gatewayReleasesOf, installedBefore, loadedPackageDir, packageDirOf, readVersion } from './versions.mjs';

const PACKAGE = [WEBSOCKETS.specifier];

const WS_HELP =
  'nest-ultrafast supports `@WebSocketGateway(port, { path, host, maxPayload })` in `providers` with `app.useWebSocketAdapter(new WsAdapter(app))` of @nestjs/platform-ws: `@SubscribeMessage()` methods with `@MessageBody()`, `@ConnectedSocket()` or `(client, data)`, guards, pipes, interceptors and `@UseFilters()`, `@WebSocketServer()` and the hooks `afterInit`, `handleConnection` and `handleDisconnect`';

let help = WS_HELP;
/** What is supported on the adapter of the application that is read. */
export const gatewayHelp = () => help;

const adapters = new WeakMap();

/**
 * Whether the application runs its gateways on `WsAdapter`: a file of it hands one to
 * `app.useWebSocketAdapter()`. Without one, or with an `IoAdapter`, it is Socket.IO.
 */
export function runsOnWs(program) {
  if (!adapters.has(program)) {
    let ws = false;
    let called = false;
    const visit = (node) => {
      if (ts.isCallExpression(node) && ts.isPropertyAccessExpression(node.expression) && node.expression.name.text === 'useWebSocketAdapter' && node.arguments[0]) {
        called = true;
        const type = program.getTypeChecker().getTypeAtLocation(node.arguments[0]);
        ws ||= classesOf(program.getTypeChecker(), type).some((t) => isExport(t, 'WsAdapter', PLATFORM_WS.specifier));
      }
      ts.forEachChild(node, visit);
    };
    for (const file of program.getSourceFiles()) {
      if (!file.isDeclarationFile && !file.fileName.includes('/node_modules/') && file.text.includes('useWebSocketAdapter')) visit(file);
    }
    adapters.set(program, { ws, called });
    help = ws ? WS_HELP : SOCKET_IO_HELP;
  }
  return adapters.get(program).ws;
}

/** Whether a file of the application calls `app.useWebSocketAdapter()`. */
function namesAdapter(program) {
  runsOnWs(program);
  return adapters.get(program).called;
}

/** A class type and those it extends. */
function classesOf(checker, type) {
  const chain = [];
  for (let t = type; t && !chain.includes(t); t = t.isClassOrInterface() ? checker.getBaseTypes(t)[0] : undefined) chain.push(t);
  return chain;
}

function isExport(type, name, specifier) {
  const symbol = type.getSymbol();
  return symbol?.name === name && Boolean(symbol.declarations?.some((d) => d.getSourceFile().fileName.split('\\').join('/').includes(`/node_modules/${specifier}/`)));
}

/** The hooks Nest calls with the gateway's exception filters. */
export const HOOKS = new Set(['handleConnection', 'handleDisconnect']);

/** The export of @nestjs/websockets a decorator is, or null. */
export function websocketsDecorator(checker, decorator) {
  return packageExport(checker, decorator.callee, PACKAGE)?.name ?? null;
}

export function gatewayDecorator(checker, decorators) {
  return decorators.find((decorator) => websocketsDecorator(checker, decorator) === 'WebSocketGateway') ?? null;
}

// Options of ws's `WebSocketServer`, which the adapter hands them to, and of Nest's
// adapter: what each is for, where it is refused.
const REFUSED_OPTIONS = {
  perMessageDeflate: 'compressed messages (`perMessageDeflate`) are not supported yet',
  verifyClient: 'a `verifyClient` function is not supported yet: check the client in `handleConnection()`',
  handleProtocols: 'a `handleProtocols` function is not supported yet',
  allowRequest: '`allowRequest` is an option of Socket.IO that `WsAdapter` refuses when the application starts',
  namespace: '`WsAdapter` does not support namespaces: Nest refuses the gateway when the application starts',
};

// What Socket.IO reads and ws does not: the option changes nothing here, as in Node.
const SOCKET_IO_OPTIONS = new Set(['cors', 'transports', 'serveClient', 'pingInterval', 'pingTimeout', 'upgradeTimeout', 'maxHttpBufferSize', 'allowUpgrades', 'httpCompression', 'cookie', 'allowEIO3', 'connectTimeout', 'destroyUpgrade', 'destroyUpgradeTimeout']);

const GATEWAY_OPTIONS = new Set(['path', 'host', 'maxPayload']);

const ADAPTER_OPTIONS = new Set(['maxPayload', 'maxSendBufferSize', 'maxConcurrentMessages']);
const REFUSED_ADAPTER_OPTIONS = {
  gracefulShutdown: '`gracefulShutdown` of `WsAdapter` is not supported yet: without it, the clients are closed when the application shuts down',
  gracePeriod: '`gracePeriod` of `WsAdapter` belongs to `gracefulShutdown`, which is not supported yet',
  messageParser: 'a `messageParser` of `WsAdapter` is not supported yet: messages are JSON with `event` and `data`',
  unclaimedUpgradeTimeout: '`unclaimedUpgradeTimeout` of `WsAdapter` is not supported yet: no other listener takes an upgrade here',
};

const WS_OFF = new Set(['perMessageDeflate', 'gracefulShutdown']);

function unwrap(node) {
  while (ts.isParenthesizedExpression(node) || ts.isAsExpression(node) || ts.isNonNullExpression(node) || ts.isSatisfiesExpression(node)) node = node.expression;
  return node;
}

/** `{ name, node, value }` of each option `node` may have: of the literal, or of its type. */
function optionsOf(checker, node, supported) {
  let value = unwrap(node);
  // `const options: GatewayMetadata = { ... }`: what it is, not all that its type allows.
  if (ts.isIdentifier(value)) {
    const declaration = resolveSymbol(checker, value)?.valueDeclaration;
    if (declaration && ts.isVariableDeclaration(declaration) && declaration.parent.flags & ts.NodeFlags.Const && declaration.initializer) {
      const held = unwrap(declaration.initializer);
      if (ts.isObjectLiteralExpression(held)) value = held;
    }
  }
  if (ts.isObjectLiteralExpression(value) && value.properties.every((p) => p.name && !ts.isComputedPropertyName(p.name))) {
    return value.properties.map((p) => ({ name: p.name.text, node: p.name, value: ts.isPropertyAssignment(p) ? unwrap(p.initializer) : null }));
  }
  const type = checker.getTypeAtLocation(value);
  if (type.flags & (ts.TypeFlags.Any | ts.TypeFlags.Unknown)) return null;
  // An option that may be there: whether it is, only the value says.
  if (type.getProperties().some((p) => p.flags & ts.SymbolFlags.Optional && !supported.has(p.name))) return null;
  return type.getProperties().map((p) => ({ name: p.name, node, value: null }));
}

/**
 * Reports the options that are not reproduced; whether there are none. `off`: those that
 * may be written as `false`; `problem(name, value)`: what is wrong with a value.
 */
function checkOptions(checker, node, { supported, refused, off, problem = () => null }, what, report) {
  const options = optionsOf(checker, node, supported);
  if (!options) {
    report(node, `the options of ${what} need a type that names them here (an object literal, or a \`const\` of one)`);
    return false;
  }
  let ok = true;
  for (const option of options) {
    if (supported.has(option.name)) {
      const wrong = option.value && problem(option.name, option.value);
      if (wrong) {
        report(wrong.node, wrong.message);
        ok = false;
      }
      continue;
    }
    // `perMessageDeflate: false` is what ws does without it.
    if (off.has(option.name) && option.value?.kind === ts.SyntaxKind.FalseKeyword) continue;
    report(option.node, refused[option.name] ?? `the option \`${option.name}\` of ${what} is not supported yet`);
    ok = false;
  }
  return ok;
}

/**
 * The arguments of `@WebSocketGateway(port?, options?)`, compiled with `value(node)`:
 * `{ port, options }` (IR expressions or null), or null after a diagnostic.
 */
export function readGatewayArguments({ checker, program }, bag, decorator, value) {
  const ws = runsOnWs(program);
  const report = (node, message) => {
    bag.at(node, Code.DECORATOR, message, { help });
    return null;
  };
  if (decorator.args === null) return report(decorator.node, '`@WebSocketGateway` must be called: `@WebSocketGateway()`');
  const [first, second, ...more] = decorator.args;
  if (more.length > 0) return report(more[0], '`@WebSocketGateway()` takes a port and options');
  const isObject = (node) => {
    if (ts.isObjectLiteralExpression(unwrap(node))) return true;
    const type = checker.getNonNullableType(checker.getTypeAtLocation(node));
    return Boolean(type.flags & (ts.TypeFlags.Object | ts.TypeFlags.Intersection));
  };
  if (second && isObject(first)) return report(second, '`@WebSocketGateway(options)` takes nothing after its options: Nest does not read it');
  const options = second ?? (first && isObject(first) ? first : null);
  const known = ws
    ? { supported: new Set([...GATEWAY_OPTIONS, ...SOCKET_IO_OPTIONS]), refused: REFUSED_OPTIONS, off: WS_OFF }
    : { supported: IO_OPTIONS, refused: IO_REFUSED, off: IO_OFF, problem: (name, node) => ioOptionProblem(checker, name, node, unwrap) };
  if (options && !checkOptions(checker, options, known, '`@WebSocketGateway()`', report)) return null;
  const port = first && first !== options ? value(first) : null;
  const read = options ? value(options) : null;
  if ((first && first !== options && !port) || (options && !read)) return null;
  return { port, options: read };
}

/** The `new WsAdapter(app)` of `const adapter = new WsAdapter(app)`, or null. */
function heldAdapter(checker, node) {
  const inner = unwrap(node);
  const declaration = ts.isIdentifier(inner) ? resolveSymbol(checker, inner)?.valueDeclaration : null;
  const value = declaration && ts.isVariableDeclaration(declaration) && declaration.parent.flags & ts.NodeFlags.Const && declaration.initializer ? unwrap(declaration.initializer) : null;
  return value && ts.isNewExpression(value) ? value : null;
}

/**
 * The options of a `new WsAdapter(app, options)` that a `const` holds, computed there: null
 * without options, undefined when `node` is something else. The `const` is only for
 * `app.useWebSocketAdapter()`: another use is refused.
 */
export function heldAdapterOptions(checker, node, refuse) {
  const made = classesOf(checker, checker.getTypeAtLocation(node)).some((t) => isExport(t, 'WsAdapter', PLATFORM_WS.specifier) || isExport(t, 'IoAdapter', PLATFORM_SOCKET_IO.specifier));
  const declaration = node.parent;
  if (!made || !ts.isVariableDeclaration(declaration) || !(declaration.parent.flags & ts.NodeFlags.Const)) return undefined;
  const symbol = resolveSymbol(checker, declaration.name);
  const visit = (n) => {
    if (ts.isIdentifier(n) && n !== declaration.name && n.text === symbol.name && resolveSymbol(checker, n) === symbol) {
      const call = n.parent;
      if (!ts.isCallExpression(call) || !ts.isPropertyAccessExpression(call.expression) || call.expression.name.text !== 'useWebSocketAdapter') throw refuse(n, 'the adapter of the gateways is supported as the argument of `app.useWebSocketAdapter()` only', WS_HELP);
    }
    ts.forEachChild(n, visit);
  };
  visit(node.getSourceFile());
  return node.arguments?.[1] ?? null;
}

/**
 * `app.useWebSocketAdapter(...)`: `{ io, dir, options }` of `new WsAdapter(app, options)` or
 * `new IoAdapter(app, options)` (`dir`: the installed package it is from), or throws what
 * `refuse` makes.
 */
export function readAdapterCall(checker, node, refuse, isApplication) {
  const [adapter, ...more] = node.arguments;
  let io = true;
  const fail = (at, message, code = Code.BOOTSTRAP) => {
    throw refuse(at, message, io ? SOCKET_IO_HELP : WS_HELP, code);
  };
  if (!adapter || more.length > 0) fail(more[0] ?? node, '`app.useWebSocketAdapter()` takes one adapter');
  const held = heldAdapter(checker, adapter);
  const created = held ?? unwrap(adapter);
  const callee = ts.isNewExpression(created) ? unwrap(created.expression) : null;
  const type = checker.getTypeAtLocation(created);
  const chain = classesOf(checker, type);
  const from = (name, pkg) => chain.findIndex((t) => isExport(t, name, pkg));
  io = from('WsAdapter', PLATFORM_WS.specifier) < 0;
  const [name, specifier] = io ? ['IoAdapter', PLATFORM_SOCKET_IO.specifier] : ['WsAdapter', PLATFORM_WS.specifier];
  const at = from(name, specifier);
  if (at > 0) fail(adapter, `\`${type.getSymbol()?.name}\` extends \`${name}\`: an adapter of the application's own is not supported yet${io ? ': pass `new IoAdapter(app)`, and set the options in `@WebSocketGateway()`' : ''}`);
  if (at < 0) fail(adapter, 'only the adapters `new IoAdapter(app)` of @nestjs/platform-socket.io and `new WsAdapter(app)` of @nestjs/platform-ws are supported here');
  if (!callee || packageExport(checker, callee, [specifier])?.name !== name) fail(adapter, `the adapter must be written here, as \`app.useWebSocketAdapter(new ${name}(app))\``);
  const [app, options, ...rest] = created.arguments ?? [];
  if (!app) fail(created, `\`new ${name}()\` takes the application here (\`new ${name}(app)\`): without it, a gateway has no HTTP server to share`);
  if (!isApplication(app)) fail(app, `\`new ${name}()\` takes the application itself here: \`new ${name}(app)\``);
  if (rest.length > 0) fail(rest[0], `\`new ${name}()\` takes the application and options`);
  const known = io ? { supported: IO_ADAPTER_OPTIONS, refused: {}, off: new Set() } : { supported: ADAPTER_OPTIONS, refused: REFUSED_ADAPTER_OPTIONS, off: WS_OFF };
  if (options) checkOptions(checker, options, known, `\`new ${name}()\``, fail);
  return { held: Boolean(held), io, dir: packageDirOf(type.getSymbol().declarations[0].getSourceFile().fileName, specifier), options: options ?? null };
}

/**
 * Checks what only the whole application shows: that its gateways have an adapter, on
 * Express, and that the packages are installed at the version of @nestjs/core. The IR's
 * `gatewayReleases`, or null without gateways. `gateways`: `{ node, dir }` of each
 * `@WebSocketGateway()`.
 */
export function checkGateways(gateways, { program, adapter, coreDir, fastify, usesAdapter }, bag) {
  if (gateways.length === 0) return null;
  const [{ node, dir }] = gateways;
  const fail = (at, message, code = Code.PACKAGE) => {
    bag.at(at, code, message, { help });
    return null;
  };
  if (fastify) return fail(node, 'a gateway in an application on Fastify is not supported yet', Code.DECORATOR);
  // A refused `app.useWebSocketAdapter()` has its own diagnostic, and so has what kept the
  // bootstrap from being read as far as that call.
  if (!adapter && (usesAdapter || (bag.hasErrors() && namesAdapter(program)))) return null;
  // Without that call, @nestjs/websockets loads Socket.IO's adapter.
  const io = adapter?.io ?? true;
  const spec = io ? PLATFORM_SOCKET_IO : PLATFORM_WS;
  const used = adapter ?? { node, dir: loadedPackageDir(dir, spec.specifier) };
  if (!used.dir) return fail(node, `a gateway runs on ${spec.specifier} unless \`app.useWebSocketAdapter()\` sets another adapter, and that package is not installed: Nest ends the process when the application starts`);
  const { specifier: fixed, version: since } = FIXED_IN.gateways;
  const older = installedBefore(dir, since);
  if (older) return fail(node, `a gateway is not supported with this release: ${fixed} ${older}, before ${since}, answers handshakes and closes clients in other ways, which nest-ultrafast does not reproduce: update Nest's packages to ${since} or later`);
  const problem = checkVersions(WEBSOCKETS, dir);
  if (problem) return fail(node, problem);
  const core = coreDir && readVersion(coreDir);
  for (const [specifier, at, where] of [[WEBSOCKETS.specifier, dir, node], [spec.specifier, used.dir, used.node]]) {
    const version = at && readVersion(at);
    if (version !== core) return fail(where, `${specifier} ${version ?? 'without a readable version'} with @nestjs/core ${core}: the packages of Nest must have the same version here`);
  }
  // Nest creates its servers with the ws, or the socket.io, that the adapter's package loads.
  const loaded = checkVersions(spec, used.dir);
  if (loaded) return fail(used.node, loaded);
  if (!io) return gatewayReleasesOf({ core: coreDir, websockets: dir, platform: used.dir, ws: loadedPackageDir(used.dir, 'ws') });
  const socketIo = loadedPackageDir(used.dir, 'socket.io');
  return gatewayReleasesOf({
    core: coreDir,
    websockets: dir,
    socketIoPlatform: used.dir,
    parser: loadedPackageDir(socketIo, 'socket.io-parser'),
    ws: loadedPackageDir(loadedPackageDir(socketIo, 'engine.io'), 'ws'),
  });
}

// ---- The objects of ws ----

const CLIENT = {
  text: 'WebSocket',
  from: 'ws',
  free: true,
  call: 'ws.client',
  methods: { send: 3, close: 2, terminate: 0, ping: 3, pong: 3, on: 2, once: 2, addListener: 2, off: 2, removeListener: 2 },
  properties: ['readyState', 'CONNECTING', 'OPEN', 'CLOSING', 'CLOSED', 'bufferedAmount', 'protocol', 'extensions', 'isPaused', 'url', 'binaryType'],
  refused: ['pause', 'resume', 'onopen', 'onmessage', 'onclose', 'onerror', 'addEventListener', 'removeEventListener', 'dispatchEvent', 'setSocket', 'emitClose'],
};
const SERVER = {
  text: 'WebSocketServer',
  from: 'ws',
  methods: {},
  properties: ['clients'],
  refused: ['options', 'path', 'address', 'close', 'handleUpgrade', 'shouldHandle', 'completeUpgrade'],
};
const REQUEST = {
  text: 'IncomingMessage',
  from: 'node:http',
  methods: {},
  properties: ['url', 'method', 'headers', 'socket', 'connection'],
  refused: ['httpVersion', 'httpVersionMajor', 'httpVersionMinor', 'rawHeaders', 'headersDistinct', 'trailers', 'trailersDistinct', 'rawTrailers', 'complete', 'aborted', 'statusCode', 'statusMessage', 'destroy', 'destroyed', 'setTimeout', 'read', 'pipe', 'unpipe', 'pause', 'resume', 'isPaused', 'setEncoding', 'readable', 'push', 'unshift'],
};
/** `request.socket`, known by its place: other code reads the `Socket` of a request too. */
const SOCKET = {
  text: 'Socket',
  from: 'node:net',
  methods: {},
  properties: ['remoteAddress'],
  refused: ['remotePort', 'remoteFamily', 'localAddress', 'localPort', 'localFamily', 'address', 'encrypted', 'authorized', 'getPeerCertificate', 'bytesRead', 'bytesWritten', 'destroy', 'destroyed', 'end', 'write', 'setTimeout', 'setNoDelay', 'setKeepAlive', 'readyState', 'server', 'pause', 'resume'],
};
const EMITTER = ['on', 'once', 'off', 'emit', 'addListener', 'removeListener', 'removeAllListeners', 'prependListener', 'prependOnceListener', 'listeners', 'rawListeners', 'listenerCount', 'eventNames', 'setMaxListeners', 'getMaxListeners'];

/** Methods whose name alone makes a call on an untyped value a client's ([`member`]). */
const CLIENT_CALLS = new Set(Object.keys(CLIENT.methods));

/** What the listeners of a client get: `caught` for an error. */
const LISTENERS = { message: ['value', 'value'], close: ['value', 'value'], error: ['caught'], ping: ['value'], pong: ['value'], open: [], redirect: [], upgrade: [], 'unexpected-response': [] };
const CALLBACK_HELP = 'write the function there (`client.on(\'message\', (data) => { ... })`), or name a `const` or a function of this file';

const STATES = { CONNECTING: 0, OPEN: 1, CLOSING: 2, CLOSED: 3 };

function declaredIn(symbol, test) {
  return (symbol?.declarations ?? []).some((d) => test(d.getSourceFile().fileName.split('\\').join('/')));
}

/** Which of those objects a type is, or extends: its description, or null. */
export function wsObjectOfType(checker, type, seen = new Set()) {
  if (!type || seen.has(type)) return null;
  seen.add(type);
  if (type.isUnionOrIntersection()) {
    for (const part of type.types) {
      const found = wsObjectOfType(checker, part, seen);
      if (found) return found;
    }
    return null;
  }
  const symbol = type.getSymbol();
  for (const declaration of symbol?.declarations ?? []) {
    const found = ioObjectNamed(symbol.name, declaration.getSourceFile().fileName.split('\\').join('/'));
    if (found) return found;
  }
  const inWs = (file) => /\/node_modules\/(@types\/)?ws\//.test(file);
  if (symbol?.name === 'WebSocket' && declaredIn(symbol, (file) => inWs(file) || /\/lib\.dom\.d\.ts$/.test(file) || file.includes('/node_modules/@types/node/'))) return CLIENT;
  if (['Server', 'WebSocketServer'].includes(symbol?.name) && declaredIn(symbol, inWs)) return SERVER;
  if (symbol?.name === 'IncomingMessage' && declaredIn(symbol, (file) => file.includes('/node_modules/@types/node/'))) return REQUEST;
  const bases = type.isClassOrInterface() ? checker.getBaseTypes(type) : type.target?.isClassOrInterface?.() ? checker.getBaseTypes(type.target) : [];
  for (const base of bases) {
    const found = wsObjectOfType(checker, base, seen);
    // `Request` of Express extends `IncomingMessage`: another object, read elsewhere.
    if (found && !(found === REQUEST && symbol?.name !== 'IncomingMessage')) return found;
  }
  return null;
}

/**
 * The object behind `node`, by its type, or by its place for the untyped client of a
 * message handler or hook, the untyped request of `handleConnection()` (`clients`,
 * `servers`, `requests`: the symbols of those parameters), an untyped `@WebSocketServer()`
 * field, and what socket.io's objects give (`client.broadcast.to(room)`).
 */
function objectOf(context, node) {
  const { checker, clients, servers, requests, symbolOf, io } = context;
  const inner = unwrap(node);
  if (ts.isIdentifier(inner) && clients?.has(symbolOf(inner))) return io ? IO.CLIENT : CLIENT;
  if (ts.isIdentifier(inner) && servers?.has(symbolOf(inner))) return io ? IO.SERVER : SERVER;
  if (ts.isIdentifier(inner) && requests?.has(symbolOf(inner))) return REQUEST;
  // `args[0]` of `handleConnection(client, ...args)`
  if (ts.isElementAccessExpression(inner) && ts.isIdentifier(unwrap(inner.expression)) && context.restRequests?.has(symbolOf(unwrap(inner.expression))) && inner.argumentExpression.getText() === '0') return REQUEST;
  if (ts.isPropertyAccessExpression(inner) && ['socket', 'connection'].includes(inner.name.text) && objectOf(context, inner.expression) === REQUEST) return SOCKET;
  const type = checker.getNonNullableType(checker.getTypeAtLocation(node));
  let found = wsObjectOfType(checker, type);
  // `(client as any).userId`: what the value is, not what the code says of it.
  if (!found && inner !== node) found = wsObjectOfType(checker, checker.getNonNullableType(checker.getTypeAtLocation(inner)));
  if (found === REQUEST && io) found = IO.REQUEST;
  if (found || !context.gateways || !(checker.getTypeAtLocation(inner).flags & ts.TypeFlags.Any)) return found;
  const member = ts.isCallExpression(inner) ? unwrap(inner.expression) : inner;
  if (!ts.isPropertyAccessExpression(member) || !ts.isIdentifier(member.name)) return null;
  if (member === inner && readsServerField(checker, member)) return io ? IO.SERVER : SERVER;
  const given = io && objectOf(context, member.expression)?.gives?.[member.name.text];
  return given ? IO[given] : null;
}

const HANDSHAKE_TIME = '`time` of a `Handshake` (socket.io) is supported as `client.handshake.time` here';
const HANDSHAKE_HELP = 'read `issued` (milliseconds) for the same moment';

function listed(object) {
  const names = [...object.properties.map((p) => `\`${p}\``), ...(object.getters ?? []).map((p) => `\`${p}\``), ...Object.keys(object.methods).map((m) => `\`${m}()\``)];
  return `nest-ultrafast supports ${names.join(', ')} of \`${object.text}\` (${object.from})${object.free ? ' and properties the application sets on it' : ''}`;
}

/** A refusal of member `name` when the object has it and it is not reproduced. */
function refusal(object, name, node, call) {
  const known = object.refused.includes(name) || EMITTER.includes(name) || Object.hasOwn(object.why ?? {}, name) || (!call && Object.hasOwn(object.methods, name)) || (call && object.properties.includes(name));
  if (!known || object.plain) return null;
  const what = !call && Object.hasOwn(object.methods, name) ? `reading \`${name}\` of \`${object.text}\` (${object.from}) without calling it` : `\`${name}${call ? '()' : ''}\` of \`${object.text}\` (${object.from})`;
  const why = Object.hasOwn(object.why ?? {}, name) ? ((!call && object.whyRead?.[name]) || object.why[name]) : null;
  return { problem: why ? `${what} is not supported: ${why}` : `${what} is not supported yet`, node, help: listed(object) };
}

/**
 * Whether `call` is `client.join()` or `client.leave()`: typed as a promise for adapters
 * that ask other servers, while the one in memory is done, and gives `undefined`.
 */
export function joinsAtOnce(context, call) {
  const callee = unwrap(call.expression);
  return ts.isPropertyAccessExpression(callee) && ['join', 'leave'].includes(callee.name.text) && objectOf(context, callee.expression) === IO.CLIENT;
}

/**
 * `client.join(room)?.then(...)`: the call of `join()`, which gives `undefined` here as in
 * Node, so that nothing behind it runs. `{ problem, node, help }` without `?.`, where Node
 * throws; else null.
 */
export function joinedThen(context, call) {
  const callee = unwrap(call.expression);
  if (!ts.isPropertyAccessExpression(callee) || !['then', 'catch', 'finally'].includes(callee.name.text)) return null;
  const joined = unwrap(callee.expression);
  if (!ts.isCallExpression(joined) || !joinsAtOnce(context, joined)) return null;
  if (callee.questionDotToken) return { call: joined };
  const name = unwrap(joined.expression).name.text;
  return { problem: `\`${callee.name.text}()\` behind \`${name}()\` of \`Socket\` (socket.io) is not supported: with the in-memory adapter \`${name}()\` gives \`undefined\`, and Node throws a \`TypeError\``, node: callee.name, help: `write \`await client.${name}(room)\`, or go on in the next statement` };
}

/**
 * The collection `node` is, of an object without a type (`client.nsp.adapter.rooms`, and
 * the `Set` of `rooms.get(room)`): `'Map'`, `'Set'` or null.
 */
export function gatewayCollection(context, node) {
  const inner = unwrap(node);
  if (ts.isPropertyAccessExpression(inner)) return objectOf(context, inner.expression)?.collections?.[inner.name.text] ?? null;
  const callee = ts.isCallExpression(inner) ? unwrap(inner.expression) : null;
  if (!callee || !ts.isPropertyAccessExpression(callee) || callee.name.text !== 'get') return null;
  const from = unwrap(callee.expression);
  return ts.isPropertyAccessExpression(from) && objectOf(context, from.expression) === IO.ADAPTER ? 'Set' : null;
}

/** Whether `node` is `client.data` of socket.io, or a property of it. */
export function isClientData(context, node) {
  for (let at = unwrap(node); ts.isPropertyAccessExpression(at) || ts.isElementAccessExpression(at); at = unwrap(at.expression)) {
    if (ts.isPropertyAccessExpression(at) && at.name.text === 'data' && objectOf(context, at.expression) === IO.CLIENT) return true;
  }
  return false;
}

/** Whether `call` may have `...list` among its arguments: `client.emit(event, ...list)`. */
export function takesSpread(context, call) {
  const callee = unwrap(call.expression);
  if (!ts.isPropertyAccessExpression(callee)) return false;
  const object = objectOf(context, callee.expression);
  return object?.call === 'io.call' && object.methods[callee.name.text] === Infinity;
}

/**
 * What is wrong with taking `element` out of the object of ws or socket.io that `pattern`
 * destructures (`const { id, conn } = client`), or null.
 */
export function gatewayPatternProblem(context, pattern, element) {
  let object = wsObjectOfType(context.checker, context.checker.getNonNullableType(context.checker.getTypeAtLocation(pattern)));
  if (!object) return null;
  if (object === REQUEST && context.io) object = IO.REQUEST;
  if (element.dotDotDotToken) return object.plain ? null : { problem: `copying a \`${object.text}\` (${object.from}) is not supported: its internal fields are not reproduced`, node: element, help: listed(object) };
  const key = element.propertyName ?? element.name;
  if (!ts.isIdentifier(key)) return null;
  if (object.plain && key.text === 'time') return { problem: HANDSHAKE_TIME, node: key, help: HANDSHAKE_HELP };
  if (object.properties.includes(key.text)) return null;
  if (object.getters?.includes(key.text)) return { problem: `\`${key.text}\` of \`${object.text}\` (${object.from}) in a pattern is not supported yet`, node: key, help: listed(object) };
  return refusal(object, key.text, key, false);
}

const LISTEN = new Set(['on', 'once', 'addListener', 'off', 'removeListener']);

const isFunction = (checker, node) => ts.isArrowFunction(unwrap(node)) || ts.isFunctionExpression(unwrap(node)) || checker.getTypeAtLocation(node).getCallSignatures().length > 0;

/** What the listeners of a client of Socket.IO get; of an event of the client's own, what it sent. */
const IO_LISTENERS = { disconnect: ['value', 'value'], disconnecting: ['value', 'value'], error: ['caught'] };
const SENT = Array(8).fill('value');

/** `client.on(event, function)` and the like of a client of ws or socket.io. */
function listenerCall(context, call, callee, name, object) {
  const [event, listener, extra] = call.arguments;
  const what = `\`${name}()\` of \`${object.text}\` (${object.from})`;
  const io = object === IO.CLIENT;
  if (extra || !listener) return { problem: `${what} takes an event and a function`, node: extra ?? callee.name, help: CALLBACK_HELP };
  const type = context.checker.getTypeAtLocation(event);
  if (!type.isStringLiteral()) return { problem: `${what} needs the name of the event written here`, node: event, help: CALLBACK_HELP };
  if (io && ['newListener', 'removeListener'].includes(type.value)) return { problem: `${what} with \`${type.value}\` is not supported yet`, node: event, help: CALLBACK_HELP };
  const known = io ? IO_LISTENERS : LISTENERS;
  const kinds = Object.hasOwn(known, type.value) ? known[type.value] : io ? SENT : [];
  if (kinds === SENT) {
    // How many arguments there are is the client's choice, and the last may be a function.
    const fn = unwrap(listener);
    const declared = ts.isIdentifier(fn) ? context.symbolOf(fn)?.declarations?.map((d) => (ts.isVariableDeclaration(d) && d.initializer ? unwrap(d.initializer) : d)).find(ts.isFunctionLike) : fn;
    if (!declared || !ts.isFunctionLike(declared)) return { problem: `${what} with a function that is not written in this application is not supported yet: how many arguments it gets is not known here`, node: listener, help: CALLBACK_HELP };
    for (const parameter of declared.parameters) {
      if (parameter.dotDotDotToken) return { problem: `${what} with a function that has a rest parameter is not supported yet: how many arguments it gets is not known here`, node: listener, help: CALLBACK_HELP };
      if (ts.isIdentifier(parameter.name)) context.acks?.add(context.symbolOf(parameter.name));
    }
  }
  const { value, key } = context.listener(listener, kinds, 'a listener');
  return { ir: { kind: 'package', function: object.call, args: [context.expression(callee.expression), { kind: 'string', value: name }, { kind: 'string', value: type.value }, value, key ?? { kind: 'undefined' }] } };
}

/** `server.use((client, next) => { ... })`: `next` is called like an acknowledgement. */
function middlewareCall(context, call, callee, object) {
  const [middleware, extra] = call.arguments;
  const fn = middleware && unwrap(middleware);
  const what = `\`use()\` of \`${object.text}\` (${object.from})`;
  if (extra || !fn || (!ts.isArrowFunction(fn) && !ts.isFunctionExpression(fn))) {
    return { problem: `${what} takes a middleware that is written there: \`(client, next) => { ... }\``, node: extra ?? middleware ?? callee.name, help: 'call the function you have from there, and `next()` behind it' };
  }
  const [client, next] = fn.parameters.map((parameter) => (ts.isIdentifier(parameter.name) ? context.symbolOf(parameter.name) : null));
  if (client) context.clients.add(client);
  if (next) {
    context.acks.add(next);
    context.admits.add(next);
  }
  const { value } = context.listener(middleware, ['value', 'value'], 'a middleware');
  return { ir: { kind: 'package', function: object.call, args: [context.expression(callee.expression), { kind: 'string', value: 'use' }, value] } };
}

/** `object.name(...)`: `{ ir }`, `{ problem, node, help }`, or undefined for another call. */
export function gatewayCall(context, call, callee) {
  if (ts.isIdentifier(callee) && context.acks?.has(context.symbolOf(callee))) {
    // `ack(value)`: the function `@Ack()` gave.
    return { ir: { kind: 'package', function: 'io.acknowledge', args: [context.expression(callee), { kind: 'string', value: callee.text }, ...call.arguments.map((arg) => context.expression(arg))] } };
  }
  if (!ts.isPropertyAccessExpression(callee) || !ts.isIdentifier(callee.name)) return undefined;
  const name = callee.name.text;
  const receiver = callee.expression;
  let object = objectOf(context, receiver);
  if (object?.plain) return undefined;
  if (!object) {
    const untyped = context.checker.getTypeAtLocation(receiver).flags & ts.TypeFlags.Any;
    if (!context.gateways || !untyped || !(context.io ? IO_CALLS : CLIENT_CALLS).has(name)) return undefined;
    object = context.io ? (name in IO.CLIENT.methods ? IO.CLIENT : IO.SERVER) : CLIENT;
  }
  if (!Object.hasOwn(object.methods, name)) {
    // Not a member of the object: a function the application set on it, or a mistake that
    // TypeScript reports when the object has a type.
    return refusal(object, name, callee.name, true) ?? { problem: `\`${name}()\` of \`${object.text}\` (${object.from}) is not supported`, node: callee.name, help: listed(object) };
  }
  if (name === 'of' && object === IO.SERVER) {
    const [space, listener] = call.arguments;
    const type = space && context.checker.getTypeAtLocation(space);
    if (listener || !type || !(type.flags & (ts.TypeFlags.StringLike | ts.TypeFlags.Any)) && !(type.isUnion() && type.types.every((t) => t.flags & ts.TypeFlags.StringLike))) {
      return { problem: `\`of()\` of \`Server\` (socket.io) with ${listener ? 'a listener is not supported yet' : 'a regular expression or a function (a dynamic namespace) is not supported: write the name as a string'}`, node: listener ?? space ?? callee.name, help: listed(object) };
    }
  }
  if ((object === CLIENT || object === IO.CLIENT) && LISTEN.has(name)) return listenerCall(context, call, callee, name, object);
  if (name === 'use' && object.call === 'io.call') return middlewareCall(context, call, callee, object);
  const extra = call.arguments[object.methods[name]];
  if (extra) {
    const what = object.methods[name] === 0 ? 'arguments' : `more than ${object.methods[name]} argument${object.methods[name] === 1 ? '' : 's'}`;
    return { problem: `\`${name}()\` of \`${object.text}\` (${object.from}) with ${what} is not supported yet`, node: extra, help: listed(object) };
  }
  const args = [];
  const value = (arg, index) => {
    // `client.send(data, options, (error) => { ... })`
    if (object === CLIENT && ['send', 'ping', 'pong'].includes(name) && (index > 0 || name !== 'send') && isFunction(context.checker, arg)) return context.listener(arg, [{ kind: 'caught', optional: true }], `the callback of \`${name}()\``).value;
    const last = index === call.arguments.length - 1 && index > 0;
    // `client.emit(event, data, (answer) => { ... })`
    if (name === 'emit' && object.callbacks && last && (ts.isArrowFunction(unwrap(arg)) || ts.isFunctionExpression(unwrap(arg)))) return context.functionValue(arg, { maxParams: 8, what: 'the callback of `emit()`' });
    return context.expression(arg);
  };
  if (call.arguments.some(ts.isSpreadElement)) {
    const list = { kind: 'spreadArray', items: call.arguments.map((arg, index) => (ts.isSpreadElement(arg) ? context.spread(arg, call) : { kind: 'item', value: value(arg, index) })) };
    return { ir: { kind: 'package', function: 'io.apply', args: [context.expression(receiver), { kind: 'string', value: name }, list] } };
  }
  args.push(...call.arguments.map(value));
  return { ir: { kind: 'package', function: object.call, args: [context.expression(receiver), { kind: 'string', value: name }, ...args] } };
}

/**
 * `object.name`: undefined where the ordinary read is right (a member that is reproduced,
 * or a property of the application's own), else `{ ir }` or `{ problem, node, help }`.
 */
export function gatewayMember(context, member) {
  const name = member.name.text;
  // `WebSocket.OPEN` of the class.
  const target = unwrap(member.expression);
  if (Object.hasOwn(STATES, name) && ts.isIdentifier(target)) {
    const symbol = context.symbolOf(target);
    if (symbol?.name === 'WebSocket' && symbol.valueDeclaration && declaredIn(symbol, (file) => /\/node_modules\/(@types\/)?ws\//.test(file))) return { ir: { kind: 'number', value: String(STATES[name]) } };
  }
  const object = objectOf(context, member.expression);
  if (object?.plain && name === 'time') {
    // The runtime has no text of a local time outside UTC, and says so only here.
    const client = ts.isPropertyAccessExpression(target) && target.name.text === 'handshake' && objectOf(context, target.expression) === IO.CLIENT;
    if (client) return { ir: { kind: 'package', function: 'io.call', args: [context.expression(target.expression), { kind: 'string', value: 'time' }] } };
    return { problem: HANDSHAKE_TIME, node: member.name, help: HANDSHAKE_HELP };
  }
  if (!object || object.properties.includes(name)) return undefined;
  if (object.getters?.includes(name)) return { ir: { kind: 'package', function: object.call, args: [context.expression(member.expression), { kind: 'string', value: name }] } };
  return refusal(object, name, member.name, false) ?? undefined;
}

/** The method of a gateway that other providers read its `@WebSocketServer()` field `name` with. */
export const serverReader = (name) => `#gateway.server_of_${name}`;

/** Whether `member` reads a `@WebSocketServer()` field: `this.gateway.server` of a service. */
export function readsServerField(checker, member) {
  const symbol = checker.getTypeAtLocation(member.expression).getProperty(member.name.text);
  const declaration = symbol?.declarations?.find(ts.isPropertyDeclaration);
  return Boolean(declaration) && (ts.getDecorators(declaration) ?? []).some((node) => websocketsDecorator(checker, describeDecorator(checker, node)) === 'WebSocketServer');
}

/** Why `object.name = value` is refused, or null: a property of the application's own is free. */
export function gatewaySetter(context, member) {
  const object = objectOf(context, member.expression);
  const name = member.name.text;
  if (!object) return null;
  const own = object.properties.includes(name) || Object.hasOwn(object.methods, name) || object.refused.includes(name) || EMITTER.includes(name);
  if (object.plain || (!own && object.free) || object.settable?.includes(name)) return null;
  return { problem: `assigning \`${name}\` of \`${object.text}\` (${object.from}) is not supported`, node: member.name, help: listed(object) };
}

const gatewayPrograms = new WeakMap();

/** Whether a file of the application imports @nestjs/websockets. */
export function usesGateways(program) {
  if (!gatewayPrograms.has(program)) {
    const imports = (s) => ts.isImportDeclaration(s) && ts.isStringLiteral(s.moduleSpecifier) && s.moduleSpecifier.text === WEBSOCKETS.specifier;
    gatewayPrograms.set(program, program.getSourceFiles().some((file) => !file.isDeclarationFile && !file.fileName.includes('/node_modules/') && file.statements.some(imports)));
  }
  return gatewayPrograms.get(program);
}

/**
 * The name of the object of ws or socket.io `node` is, where its text is asked for, or null.
 * `held`: also of a collection that holds some, all of whose elements the text shows.
 */
export function gatewayObjectName(context, node, { held = false } = {}) {
  const object = objectOf(context, node);
  if (object) return object.plain ? null : `a \`${object.text}\` (${object.from})`;
  if (!held) return null;
  const inner = unwrap(node);
  // `this.server.clients` of a server without a type.
  if (ts.isPropertyAccessExpression(inner) && inner.name.text === 'clients' && objectOf(context, inner.expression) === SERVER) return `a collection that holds a \`${CLIENT.text}\` (${CLIENT.from})`;
  const type = context.checker.getNonNullableType(context.checker.getTypeAtLocation(inner));
  const holds = context.checker.isArrayType(type) || context.checker.isTupleType(type) || ['Map', 'Set', 'ReadonlyMap', 'ReadonlySet'].includes(type.getSymbol()?.name);
  const element = holds && context.checker.getTypeArguments(type).map((t) => wsObjectOfType(context.checker, t)).find((t) => t && !t.plain);
  return element ? `a collection that holds a \`${element.text}\` (${element.from})` : null;
}
