// Gateways on `WsAdapter` (M24): the decorators of @nestjs/websockets, and the objects of
// `ws` that a gateway's code holds.
//
// The class reader (collect.mjs) reads a gateway as the provider it is and asks this module
// about its decorators; the compiler (handler.mjs) asks it about calls and properties of a
// `WebSocket`, a `WebSocketServer` and the `IncomingMessage` of `handleConnection()`. What
// they do when the application runs is crates/nest-ultrafast-runtime/src/gateway.rs.
//
// A member of those objects that is not reproduced is refused by name where the code uses
// it, by its declared type. A client without a type (`client: any`, as in Nest's own
// sample) is known by its place in a message handler or hook; anywhere else a call of
// `send`, `close` or `terminate` on an untyped value is looked up when it runs.

import ts from 'typescript';

import { Code } from './diagnostics.mjs';
import { describeDecorator, packageExport } from './symbols.mjs';
import { FIXED_IN, PLATFORM_WS, WEBSOCKETS, checkVersions, gatewayReleasesOf, installedBefore, loadedPackageDir, packageDirOf, readVersion } from './versions.mjs';

const PACKAGE = [WEBSOCKETS.specifier];

export const GATEWAY_HELP =
  'nest-ultrafast supports `@WebSocketGateway(port, { path, host, maxPayload })` in `providers` with `app.useWebSocketAdapter(new WsAdapter(app))` of @nestjs/platform-ws: `@SubscribeMessage()` methods with `@MessageBody()`, `@ConnectedSocket()` or `(client, data)`, guards, pipes, interceptors and `@UseFilters()`, `@WebSocketServer()` and the hooks `afterInit`, `handleConnection` and `handleDisconnect`';

const SOCKET_IO =
  'a gateway without `app.useWebSocketAdapter(new WsAdapter(app))` runs on Socket.IO (`IoAdapter`, Nest\'s default), which is not supported yet';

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

function unwrap(node) {
  while (ts.isParenthesizedExpression(node) || ts.isAsExpression(node) || ts.isNonNullExpression(node) || ts.isSatisfiesExpression(node)) node = node.expression;
  return node;
}

/** `{ name, node, value }` of each option `node` may have: of the literal, or of its type. */
function optionsOf(checker, node) {
  const value = unwrap(node);
  if (ts.isObjectLiteralExpression(value) && value.properties.every((p) => p.name && !ts.isComputedPropertyName(p.name))) {
    return value.properties.map((p) => ({ name: p.name.text, node: p.name, value: ts.isPropertyAssignment(p) ? unwrap(p.initializer) : null }));
  }
  const type = checker.getTypeAtLocation(value);
  if (type.flags & (ts.TypeFlags.Any | ts.TypeFlags.Unknown)) return null;
  return type.getProperties().map((p) => ({ name: p.name, node, value: null }));
}

/** Reports the options that are not reproduced; whether there are none. */
function checkOptions(checker, node, supported, refused, what, report) {
  const options = optionsOf(checker, node);
  if (!options) {
    report(node, `the options of ${what} need a type that names them here (an object literal, or a \`const\` of one)`);
    return false;
  }
  let ok = true;
  for (const option of options) {
    if (supported.has(option.name)) continue;
    // `perMessageDeflate: false` is what ws does without it.
    if (['perMessageDeflate', 'gracefulShutdown'].includes(option.name) && option.value?.kind === ts.SyntaxKind.FalseKeyword) continue;
    report(option.node, refused[option.name] ?? `the option \`${option.name}\` of ${what} is not supported yet`);
    ok = false;
  }
  return ok;
}

/**
 * The arguments of `@WebSocketGateway(port?, options?)`, compiled with `value(node)`:
 * `{ port, options }` (IR expressions or null), or null after a diagnostic.
 */
export function readGatewayArguments(checker, bag, decorator, value) {
  const report = (node, message) => {
    bag.at(node, Code.DECORATOR, message, { help: GATEWAY_HELP });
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
  if (options && !checkOptions(checker, options, new Set([...GATEWAY_OPTIONS, ...SOCKET_IO_OPTIONS]), REFUSED_OPTIONS, '`@WebSocketGateway()`', report)) return null;
  const port = first && first !== options ? value(first) : null;
  const read = options ? value(options) : null;
  if ((first && first !== options && !port) || (options && !read)) return null;
  return { port, options: read };
}

/**
 * `app.useWebSocketAdapter(...)`: `{ dir, options }` of `new WsAdapter(app, options)`
 * (`dir`: the installed @nestjs/platform-ws), or throws what `refuse` makes.
 */
export function readAdapterCall(checker, node, refuse, isApplication) {
  const [adapter, ...more] = node.arguments;
  const fail = (at, message, code = Code.BOOTSTRAP) => {
    throw refuse(at, message, GATEWAY_HELP, code);
  };
  if (!adapter || more.length > 0) fail(more[0] ?? node, '`app.useWebSocketAdapter()` takes one adapter');
  const created = unwrap(adapter);
  const callee = ts.isNewExpression(created) ? unwrap(created.expression) : null;
  const type = checker.getTypeAtLocation(created);
  const chain = [];
  for (let t = type; t && !chain.includes(t); t = t.isClassOrInterface() ? checker.getBaseTypes(t)[0] : undefined) chain.push(t);
  const from = (name, pkg) => chain.findIndex((t) => t.getSymbol()?.name === name && t.getSymbol().declarations?.some((d) => d.getSourceFile().fileName.split('\\').join('/').includes(`/node_modules/${pkg}/`)));
  const io = from('IoAdapter', '@nestjs/platform-socket.io');
  if (io >= 0) fail(adapter, `${io > 0 ? `\`${type.getSymbol()?.name}\` extends \`IoAdapter\`, and` : '`IoAdapter`:'} Socket.IO is not supported yet`);
  const ws = from('WsAdapter', '@nestjs/platform-ws');
  if (ws > 0) fail(adapter, `\`${type.getSymbol()?.name}\` extends \`WsAdapter\`: an adapter of the application's own is not supported yet`);
  if (ws < 0) fail(adapter, 'only the adapter `new WsAdapter(app)` of @nestjs/platform-ws is supported here');
  if (!callee || packageExport(checker, callee, ['@nestjs/platform-ws'])?.name !== 'WsAdapter') fail(adapter, 'the adapter must be written here, as `app.useWebSocketAdapter(new WsAdapter(app))`');
  const [app, options, ...rest] = created.arguments ?? [];
  if (!app) fail(created, '`new WsAdapter()` takes the application here (`new WsAdapter(app)`): without it, a gateway has no HTTP server to share');
  if (!isApplication(app)) fail(app, '`new WsAdapter()` takes the application itself here: `new WsAdapter(app)`');
  if (rest.length > 0) fail(rest[0], '`new WsAdapter()` takes the application and options');
  if (options) checkOptions(checker, options, ADAPTER_OPTIONS, REFUSED_ADAPTER_OPTIONS, '`new WsAdapter()`', fail);
  return { dir: packageDirOf(type.getSymbol().declarations[0].getSourceFile().fileName, '@nestjs/platform-ws'), options: options ?? null };
}

/**
 * Checks what only the whole application shows: that its gateways have an adapter, on
 * Express, and that the packages are installed at the version of @nestjs/core. The IR's
 * `gatewayReleases`, or null without gateways. `gateways`: `{ node, dir }` of each
 * `@WebSocketGateway()`.
 */
export function checkGateways(gateways, { adapter, coreDir, fastify, usesAdapter }, bag) {
  if (gateways.length === 0) return null;
  const [{ node, dir }] = gateways;
  const fail = (at, message, code = Code.PACKAGE) => {
    bag.at(at, code, message, { help: GATEWAY_HELP });
    return null;
  };
  if (fastify) return fail(node, 'a gateway in an application on Fastify is not supported yet', Code.DECORATOR);
  if (!adapter) {
    // A refused `app.useWebSocketAdapter()` has its own diagnostic.
    return usesAdapter ? null : fail(node, SOCKET_IO, Code.DECORATOR);
  }
  const { specifier: fixed, version: since } = FIXED_IN.gateways;
  const older = installedBefore(dir, since);
  if (older) return fail(node, `a gateway is not supported with this release: ${fixed} ${older}, before ${since}, answers handshakes and closes clients in other ways, which nest-ultrafast does not reproduce: update Nest's packages to ${since} or later`);
  const problem = checkVersions(WEBSOCKETS, dir);
  if (problem) return fail(node, problem);
  const core = coreDir && readVersion(coreDir);
  for (const [specifier, at, where] of [[WEBSOCKETS.specifier, dir, node], [PLATFORM_WS.specifier, adapter.dir, adapter.node]]) {
    const version = at && readVersion(at);
    if (version !== core) return fail(where, `${specifier} ${version ?? 'without a readable version'} with @nestjs/core ${core}: the packages of Nest must have the same version here`);
  }
  // Nest creates its servers with the ws that @nestjs/platform-ws loads.
  const wsProblem = checkVersions(PLATFORM_WS, adapter.dir);
  if (wsProblem) return fail(adapter.node, wsProblem);
  return gatewayReleasesOf({ core: coreDir, websockets: dir, platform: adapter.dir, ws: loadedPackageDir(adapter.dir, 'ws') });
}

// ---- The objects of ws ----

const CLIENT = {
  text: 'WebSocket',
  from: 'ws',
  methods: { send: 1, close: 2, terminate: 0 },
  properties: ['readyState', 'CONNECTING', 'OPEN', 'CLOSING', 'CLOSED', 'bufferedAmount', 'protocol', 'extensions', 'isPaused'],
  refused: ['ping', 'pong', 'pause', 'resume', 'binaryType', 'url', 'onopen', 'onmessage', 'onclose', 'onerror', 'addEventListener', 'removeEventListener', 'dispatchEvent', 'setSocket', 'emitClose'],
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
  properties: ['url', 'method', 'headers'],
  refused: ['httpVersion', 'httpVersionMajor', 'httpVersionMinor', 'socket', 'connection', 'rawHeaders', 'headersDistinct', 'trailers', 'trailersDistinct', 'rawTrailers', 'complete', 'aborted', 'statusCode', 'statusMessage', 'destroy', 'destroyed', 'setTimeout', 'read', 'pipe', 'unpipe', 'pause', 'resume', 'isPaused', 'setEncoding', 'readable', 'push', 'unshift'],
};
const EMITTER = ['on', 'once', 'off', 'emit', 'addListener', 'removeListener', 'removeAllListeners', 'prependListener', 'prependOnceListener', 'listeners', 'rawListeners', 'listenerCount', 'eventNames', 'setMaxListeners', 'getMaxListeners'];

/** Methods whose name alone makes a call on an untyped value a client's ([`member`]). */
const CLIENT_CALLS = new Set(['send', 'close', 'terminate']);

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
 * The object of ws behind `node`, by its type, or by its place for the untyped client of a
 * message handler or hook and the untyped request of `handleConnection()` (`clients`,
 * `requests`: the symbols of those parameters).
 */
function objectOf({ checker, clients, requests, symbolOf }, node) {
  const inner = unwrap(node);
  if (ts.isIdentifier(inner) && clients?.has(symbolOf(inner))) return CLIENT;
  if (ts.isIdentifier(inner) && requests?.has(symbolOf(inner))) return REQUEST;
  const type = checker.getNonNullableType(checker.getTypeAtLocation(node));
  const found = wsObjectOfType(checker, type);
  if (found || inner === node) return found;
  // `(client as any).userId`: what the value is, not what the code says of it.
  return wsObjectOfType(checker, checker.getNonNullableType(checker.getTypeAtLocation(inner)));
}

function listed(object) {
  const names = [...object.properties.map((p) => `\`${p}\``), ...Object.keys(object.methods).map((m) => `\`${m}()\``)];
  return `nest-ultrafast supports ${names.join(', ')} of \`${object.text}\` (${object.from})${object === CLIENT ? ' and properties the application sets on it' : ''}`;
}

/** A refusal of member `name` when the object has it and it is not reproduced. */
function refusal(object, name, node, call) {
  const known = object.refused.includes(name) || EMITTER.includes(name) || (!call && Object.hasOwn(object.methods, name)) || (call && object.properties.includes(name));
  if (!known) return null;
  const what = !call && Object.hasOwn(object.methods, name) ? `reading \`${name}\` of \`${object.text}\` (${object.from}) without calling it` : `\`${name}${call ? '()' : ''}\` of \`${object.text}\` (${object.from})`;
  return { problem: `${what} is not supported yet`, node, help: listed(object) };
}

/** `object.name(...)`: `{ ir }`, `{ problem, node, help }`, or undefined for another call. */
export function gatewayCall(context, call, callee) {
  if (!ts.isPropertyAccessExpression(callee) || !ts.isIdentifier(callee.name)) return undefined;
  const name = callee.name.text;
  const receiver = callee.expression;
  let object = objectOf(context, receiver);
  if (!object) {
    const untyped = context.checker.getTypeAtLocation(receiver).flags & ts.TypeFlags.Any;
    if (!context.gateways || !untyped || !CLIENT_CALLS.has(name)) return undefined;
    object = CLIENT;
  }
  if (!Object.hasOwn(object.methods, name)) {
    // Not a member of the object: a function the application set on it, or a mistake that
    // TypeScript reports when the object has a type.
    return refusal(object, name, callee.name, true) ?? { problem: `\`${name}()\` of \`${object.text}\` (${object.from}) is not supported`, node: callee.name, help: listed(object) };
  }
  const extra = call.arguments[object.methods[name]];
  if (extra) {
    const what = name === 'send' ? 'options or a callback' : `more than ${object.methods[name]} arguments`;
    return { problem: `\`${name}()\` of \`${object.text}\` (${object.from}) with ${what} is not supported yet`, node: extra, help: listed(object) };
  }
  return { ir: { kind: 'package', function: 'ws.client', args: [context.expression(receiver), { kind: 'string', value: name }, ...call.arguments.map((arg) => context.expression(arg))] } };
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
  if (!object || object.properties.includes(name)) return undefined;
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
  if (!own && object === CLIENT) return null;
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

/** The name of the object of ws `node` is, where its text is asked for, or null. */
export function gatewayObjectName(context, node) {
  const object = objectOf(context, node);
  return object && `a \`${object.text}\` (${object.from})`;
}
