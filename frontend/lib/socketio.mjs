// Gateways on `IoAdapter` (M24), Nest's default adapter: the options of
// `@WebSocketGateway()` that socket.io reads, and the objects of socket.io that a gateway's
// code holds. gateways.mjs asks this module when the application runs on Socket.IO; what the
// objects do when it runs is crates/nest-ultrafast-runtime/src/gateway/io.rs.

import ts from 'typescript';

export const SOCKET_IO_HELP =
  'nest-ultrafast supports `@WebSocketGateway(port, { namespace, path, cors, transports, ... })` in `providers` on Nest\'s default adapter or `new IoAdapter(app)` of @nestjs/platform-socket.io: `@SubscribeMessage()` methods with `@MessageBody()`, `@ConnectedSocket()`, `@Ack()` or `(client, data)`, guards, pipes, interceptors and `@UseFilters()`, `@WebSocketServer()` and the hooks `afterInit`, `handleConnection` and `handleDisconnect`';

/** What the runtime's `Options::from_value` reads (its values are checked there). */
export const IO_OPTIONS = new Set([
  'namespace', 'path', 'cors', 'transports', 'serveClient', 'addTrailingSlash', 'connectTimeout', 'pingInterval', 'pingTimeout',
  'upgradeTimeout', 'maxHttpBufferSize', 'maxBufferedChunks', 'httpRequestBodyTimeout', 'allowUpgrades', 'httpCompression', 'cookie',
]);

/** Options that are off by default, so `false` says nothing. */
export const IO_OFF = new Set(['perMessageDeflate', 'allowEIO3', 'connectionStateRecovery', 'cleanupEmptyChildNamespaces']);

export const IO_REFUSED = {
  perMessageDeflate: '`perMessageDeflate` is not supported: the compressed bytes would differ from those of Node\'s zlib',
  allowEIO3: 'the Socket.IO option `allowEIO3` is not supported: clients of Socket.IO 2 speak another protocol',
  connectionStateRecovery: 'the Socket.IO option `connectionStateRecovery` is not supported yet',
  cleanupEmptyChildNamespaces: 'the Socket.IO option `cleanupEmptyChildNamespaces` is not supported: it belongs to dynamic namespaces',
  allowRequest: 'an `allowRequest` function is not supported yet: check the client in `handleConnection()`',
  adapter: 'the Socket.IO option `adapter` is not supported: nest-ultrafast runs Socket.IO\'s in-memory adapter only',
  parser: 'the Socket.IO option `parser` is not supported: messages have Socket.IO\'s own format',
  wsEngine: 'the Socket.IO option `wsEngine` is not supported: WebSockets are the runtime\'s own',
  host: '`host` is no option of Socket.IO: a gateway with a port of its own listens on every address, and Node ignores it',
  maxPayload: '`maxPayload` is an option of `WsAdapter`: Socket.IO\'s is `maxHttpBufferSize`',
};

export const IO_ADAPTER_OPTIONS = new Set(['maxConcurrentMessages', 'maxWaitingMessages']);

const isFunction = (node) => ts.isArrowFunction(node) || ts.isFunctionExpression(node) || ts.isMethodDeclaration(node);

/** Why the value of option `name` is refused where it is written, or null: `{ node, message }`. */
export function ioOptionProblem(checker, name, node, unwrap) {
  if (name === 'namespace') {
    const type = checker.getTypeAtLocation(node);
    const parts = type.isUnion() ? type.types : [type];
    const text = parts.every((t) => t.flags & (ts.TypeFlags.StringLike | ts.TypeFlags.Undefined | ts.TypeFlags.Null | ts.TypeFlags.Any));
    return text ? null : { node, message: 'dynamic namespaces (a regular expression or a function as `namespace`) are not supported: write the name as a string' };
  }
  if (name === 'transports' && ts.isArrayLiteralExpression(node)) {
    const bad = node.elements.find((e) => ts.isStringLiteralLike(e) && !['polling', 'websocket'].includes(e.text));
    return bad ? { node: bad, message: `the transport \`${bad.text}\` is not supported: nest-ultrafast supports \`polling\` and \`websocket\`` } : null;
  }
  if (name === 'cors') {
    if (isFunction(node)) return { node, message: 'a function as `cors` is not supported yet: write the options' };
    const origin = ts.isObjectLiteralExpression(node) && node.properties.find((p) => p.name && ts.isIdentifier(p.name) && p.name.text === 'origin');
    const value = origin && (ts.isPropertyAssignment(origin) ? unwrap(origin.initializer) : origin);
    return value && isFunction(value) ? { node: origin, message: 'a function as `cors.origin` is not supported yet: write the origins as a string or an array of strings' } : null;
  }
  return null;
}

// ---- The objects of socket.io ----

const MANY = Infinity;
/** What a server, a namespace and a `BroadcastOperator` have in common. */
const REACHES = { emit: MANY, emitWithAck: MANY, to: 1, in: 1, except: 1, compress: 1, timeout: 1, fetchSockets: 0, socketsJoin: 1, socketsLeave: 1, disconnectSockets: 1, allSockets: 0 };
const NARROWS = { to: 'BROADCAST', in: 'BROADCAST', except: 'BROADCAST', compress: 'BROADCAST', timeout: 'BROADCAST', volatile: 'BROADCAST', local: 'BROADCAST' };

const MIDDLEWARE = 'middleware for the packets of a client is not supported yet: check them in a guard or a pipe';
const LISTENER = 'listeners of its own are not supported: `@SubscribeMessage()` and the hooks of the gateway hear the clients';
const MEMORY = 'nest-ultrafast runs Socket.IO\'s in-memory adapter only';
const CLUSTER = 'messages between the servers of a cluster need an adapter that connects them, and ' + MEMORY;

const listeners = Object.fromEntries(['on', 'once', 'off', 'addListener', 'removeListener', 'removeAllListeners', 'prependListener', 'prependOnceListener', 'onAny', 'prependAny', 'offAny', 'onAnyOutgoing', 'prependAnyOutgoing', 'offAnyOutgoing'].map((name) => [name, LISTENER]));

/** A client has the rest: `on()`, `once()`, `off()`. */
const anyListeners = Object.fromEntries(Object.keys(listeners).filter((name) => /[aA]ny|^prepend|^removeAll/.test(name)).map((name) => [name, `only \`on()\`, \`once()\`, \`off()\`, \`addListener()\` and \`removeListener()\` are supported yet`]));

export const IO = {
  CLIENT: {
    text: 'Socket',
    from: 'socket.io',
    free: true,
    call: 'io.call',
    callbacks: true,
    methods: { emit: MANY, emitWithAck: MANY, send: MANY, write: MANY, to: 1, in: 1, except: 1, join: 1, leave: 1, disconnect: 1, compress: 1, timeout: 1, on: 2, once: 2, addListener: 2, off: 2, removeListener: 2 },
    properties: ['id', 'connected', 'disconnected', 'data', 'handshake', 'request', 'conn', 'nsp', 'rooms', 'recovered', 'server', 'adapter', 'broadcast', 'local'],
    /** Getters that change the object, so the runtime calls them. */
    getters: ['volatile'],
    settable: ['data'],
    refused: ['client', 'use', 'packet', 'leaveAll', 'listenersAny', 'listenersAnyOutgoing', 'run', 'dispatch', 'pid'],
    gives: { ...NARROWS, compress: 'CLIENT', timeout: 'CLIENT', volatile: 'CLIENT', disconnect: 'CLIENT', on: 'CLIENT', once: 'CLIENT', addListener: 'CLIENT', off: 'CLIENT', removeListener: 'CLIENT', send: 'CLIENT', write: 'CLIENT', broadcast: 'BROADCAST', nsp: 'NAMESPACE', server: 'SERVER', adapter: 'ADAPTER', handshake: 'HANDSHAKE', request: 'REQUEST', conn: 'CONN' },
    /** What code without types calls the methods of. */
    collections: { rooms: 'Set' },
    why: {
      ...anyListeners,
      use: MIDDLEWARE,
      client: 'it is socket.io\'s own object: `emit`, `join`, `disconnect` and the like are supported on a client',
    },
  },
  SERVER: {
    text: 'Server',
    from: 'socket.io',
    call: 'io.call',
    callbacks: true,
    methods: { ...REACHES, send: MANY, write: MANY, of: 1, use: 1 },
    properties: ['sockets', 'engine', 'volatile', 'local'],
    refused: ['adapter', 'close', 'listen', 'attach', 'attachApp', 'bind', 'onconnection', 'serveClient', 'path', 'connectTimeout', 'httpServer', 'encoder', 'serverSideEmit', 'serverSideEmitWithAck', 'opts', 'eio', 'parentNsps'],
    gives: { ...NARROWS, of: 'NAMESPACE', sockets: 'NAMESPACE', engine: 'ENGINE', use: 'SERVER', send: 'SERVER', write: 'SERVER' },
    why: { ...listeners, adapter: `an adapter of its own (\`createAdapter()\` of Redis and others) is not supported: ${MEMORY}`, serverSideEmit: CLUSTER, serverSideEmitWithAck: CLUSTER },
    // The type is `Server` in a gateway with a `namespace` too, where Nest gives the namespace.
    whyRead: { adapter: 'it is a method of the server; the adapter of a namespace is read as `server.sockets.adapter`, or as `server.adapter` of a property typed `Namespace` in a gateway with a `namespace`' },
  },
  NAMESPACE: {
    text: 'Namespace',
    from: 'socket.io',
    call: 'io.call',
    callbacks: true,
    methods: { ...REACHES, send: MANY, write: MANY, use: 1 },
    properties: ['name', 'sockets', 'server', 'adapter', 'volatile', 'local'],
    refused: ['run', 'serverSideEmit', 'serverSideEmitWithAck'],
    collections: { sockets: 'Map' },
    gives: { ...NARROWS, server: 'SERVER', adapter: 'ADAPTER', use: 'NAMESPACE', send: 'NAMESPACE', write: 'NAMESPACE' },
    why: { ...listeners, serverSideEmit: CLUSTER, serverSideEmitWithAck: CLUSTER },
  },
  BROADCAST: {
    text: 'BroadcastOperator',
    from: 'socket.io',
    call: 'io.call',
    callbacks: true,
    methods: REACHES,
    properties: ['volatile', 'local'],
    refused: [],
    gives: NARROWS,
    why: {},
  },
  ADAPTER: {
    text: 'Adapter',
    from: 'socket.io-adapter',
    methods: {},
    properties: ['rooms', 'sids', 'nsp'],
    refused: ['init', 'close', 'serverCount', 'addAll', 'del', 'delAll', 'broadcast', 'broadcastWithAck', 'sockets', 'socketRooms', 'fetchSockets', 'addSockets', 'delSockets', 'disconnectSockets', 'serverSideEmit', 'persistSession', 'restoreSession'],
    gives: { nsp: 'NAMESPACE' },
    collections: { rooms: 'Map', sids: 'Map' },
    why: {},
  },
  /** `client.conn` */
  CONN: {
    text: 'Socket',
    from: 'engine.io',
    methods: {},
    properties: ['transport', 'remoteAddress', 'readyState', 'protocol', 'id'],
    refused: ['request', 'server', 'upgraded', 'upgrading', 'close', 'send', 'write', 'sendPacket', 'flush'],
    gives: { transport: 'TRANSPORT' },
    why: { close: 'use `client.disconnect(true)`', send: 'use `client.emit()`', write: 'use `client.emit()`', request: 'read `client.request`' },
  },
  TRANSPORT: {
    text: 'Transport',
    from: 'engine.io',
    methods: {},
    properties: ['name'],
    refused: ['sid', 'readyState', 'protocol', 'writable', 'discarded', 'supportsBinary', 'close', 'send', 'discard', 'maxHttpBufferSize'],
    gives: {},
    why: {},
  },
  /** `client.request` */
  REQUEST: {
    text: 'IncomingMessage',
    from: 'node:http',
    free: true,
    methods: {},
    properties: ['headers', 'url', 'method', '_query'],
    refused: ['socket', 'connection', 'httpVersion', 'httpVersionMajor', 'httpVersionMinor', 'rawHeaders', 'headersDistinct', 'trailers', 'trailersDistinct', 'rawTrailers', 'complete', 'aborted', 'statusCode', 'statusMessage', 'destroy', 'destroyed', 'setTimeout', 'read', 'pipe', 'unpipe', 'pause', 'resume', 'isPaused', 'setEncoding', 'readable', 'push', 'unshift'],
    gives: {},
    why: { socket: 'read `client.handshake.address`', connection: 'read `client.handshake.address`' },
  },
  ENGINE: {
    text: 'Server',
    from: 'engine.io',
    methods: {},
    properties: ['clientsCount'],
    refused: ['clients', 'opts', 'use', 'close', 'handleRequest', 'handleUpgrade', 'generateId', 'attach', 'ws'],
    gives: {},
    why: { ...listeners, use: 'middleware of engine.io is not supported' },
  },
  /** A plain object; only its `time` is read in a way of its own ([`Socket::time`]). */
  HANDSHAKE: { text: 'Handshake', from: 'socket.io', plain: true, methods: {}, properties: ['headers', 'time', 'address', 'xdomain', 'secure', 'issued', 'url', 'query', 'auth'], refused: [], gives: {}, why: {} },
};

const TYPES = { Socket: 'CLIENT', RemoteSocket: 'CLIENT', Server: 'SERVER', Namespace: 'NAMESPACE', ParentNamespace: 'NAMESPACE', BroadcastOperator: 'BROADCAST', Handshake: 'HANDSHAKE' };

/** The object a class of socket.io (or of what it runs) is: `file`, where it is declared. */
export function ioObjectNamed(name, file) {
  if (/\/node_modules\/socket\.io\//.test(file)) return IO[TYPES[name]] ?? null;
  if (/\/node_modules\/socket\.io-adapter\//.test(file) && name === 'Adapter') return IO.ADAPTER;
  if (/\/node_modules\/engine\.io\//.test(file)) return IO[{ BaseServer: 'ENGINE', Server: 'ENGINE', Socket: 'CONN', Transport: 'TRANSPORT' }[name]] ?? null;
  return null;
}

/** Methods whose name alone makes a call on an untyped value one of socket.io's. */
export const IO_CALLS = new Set(['emit', 'emitWithAck', 'to', 'in', 'except', 'leave', 'disconnect', 'of', 'allSockets', 'fetchSockets', 'socketsJoin', 'socketsLeave', 'disconnectSockets']);
