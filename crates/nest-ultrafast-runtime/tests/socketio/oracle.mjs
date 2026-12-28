// The oracle of tests/socketio.rs: raw clients, and the real socket.io-client, that talk to the
// runtime's servers and to the same small application on the installed `IoAdapter`. Prints
// one JSON object: how many cases ran, and those in which the two differ.
//
//   node oracle.mjs <directory whose node_modules is read> <ours: three ports>
//
// Compared: every byte a client gets but for `Date`'s value and Node's `Connection: keep-alive`,
// when its connection ends, and what the application sees, in order (`/log/<id>`). Bodies
// are compared after decompression. Session ids are compared by length and alphabet, and
// numbered in the order they come.
//
// The application does what an event asks for (`handle` below).

import { createHash } from 'node:crypto';
import { subscribe } from 'node:diagnostics_channel';
import { readFileSync } from 'node:fs';
import http from 'node:http';
import { createRequire } from 'node:module';
import net from 'node:net';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
import zlib from 'node:zlib';

const root = createRequire(path.join(path.resolve(process.argv[2]), 'package.json'));
const load = (from, name) => import(pathToFileURL(from.resolve(name)));
await load(root, 'reflect-metadata');
const { Logger, Module } = await load(root, '@nestjs/common');
const { NestFactory } = await load(root, '@nestjs/core');
const { IoAdapter } = await load(root, '@nestjs/platform-socket.io');
const adapterRequire = createRequire(root.resolve('@nestjs/platform-socket.io'));
const ioRequire = createRequire(adapterRequire.resolve('socket.io'));
/** `version` of a package, whose `exports` may not have its package.json. */
const versionOf = (from, name) => {
  const file = from.resolve(name);
  const dir = file.slice(0, file.lastIndexOf(`node_modules/${name}/`) + `node_modules/${name}/`.length);
  return JSON.parse(readFileSync(`${dir}package.json`, 'utf8')).version;
};
const versions = {
  'socket.io': versionOf(adapterRequire, 'socket.io'),
  'socket.io-parser': versionOf(ioRequire, 'socket.io-parser'),
};
const ONLY = process.env.NEST_ULTRAFAST_IO_ONLY;
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

// mulberry32: the same inputs in every run.
let seed = +(process.env.NEST_ULTRAFAST_IO_SEED ?? 20261228);
const random = () => {
  seed = (seed + 0x6d2b79f5) | 0;
  let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
  t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
  return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
};
const below = (n) => Math.floor(random() * n);
const pick = (list) => list[below(list.length)];
const many = (max, make) => Array.from({ length: below(max + 1) }, make);

// ---- the application on socket.io ---------------------------------------------------------

const EVENTS = ['echo', 'ack', 'soon', 'sooner', 'join', 'leave', 'rooms', 'to', 'in', 'except', 'others', 'all', 'move', 'throw out', 'volatile', 'volatile all', 'ask', 'ask in time', 'ask all', 'kick', 'kick all', 'big', 'small', 'burst', 'bytes', 'send back', 'reserved', 'handshake', 'data', 'error', '5', '', 'null'];
const logOf = new Map();

function handle(note, nsp, socket, name, args, ack) {
  const soon = (job) => Promise.resolve().then(job);
  switch (name) {
    case 'echo': socket.emit('echo', ...args); break;
    case 'ack': ack?.(...args); ack?.('again'); break;
    case 'soon': soon(() => socket.emit('soon', ...args)); break;
    case 'sooner': soon(() => {}).then(() => socket.emit('sooner', ...args)); break;
    case 'join': socket.join(args[0]); break;
    case 'leave': socket.leave(args[0]); break;
    case 'rooms': socket.emit('rooms', [...socket.rooms]); break;
    case 'to': socket.to(args[0]).emit('said', args[1]); break;
    case 'in': nsp.in(args[0]).emit('said', args[1]); break;
    case 'except': nsp.to(args[0]).except(args[1]).emit('said', args[2]); break;
    case 'others': socket.broadcast.emit('said', args[0]); break;
    case 'all': nsp.emit('said', ...args); break;
    case 'move': nsp.in(args[0]).socketsJoin(args[1]); nsp.in(args[1]).socketsLeave(args[0]); break;
    case 'throw out': nsp.in(args[0]).disconnectSockets(args[1]); break;
    case 'volatile':
      socket.volatile.emit('v1');
      socket.volatile.emit('v2');
      soon(() => { socket.volatile.emit('v3'); });
      break;
    case 'volatile all': nsp.volatile.emit('v1'); nsp.volatile.emit('v2'); break;
    case 'ask': socket.emit('question', args[0], (...answer) => { note(`answer ${JSON.stringify(answer)}`); }); break;
    case 'ask in time': socket.timeout(60).emit('question', args[0], (error, ...answer) => { note(`answer ${error} ${JSON.stringify(answer)}`); }); break;
    case 'ask all': nsp.to(args[0]).timeout(args[1]).emit('question', (error, answers) => { note(`answers ${error} ${JSON.stringify(answers)}`); socket.emit('asked', answers.length); }); break;
    case 'kick': socket.emit('bye'); socket.disconnect(); socket.emit('late'); note(`state ${socket.connected} ${[...socket.rooms].length}`); break;
    case 'kick all': socket.emit('bye', 1); socket.emit('bye', 2); socket.disconnect(true); break;
    case 'big': socket.emit('big', 'é'.repeat(args[0])); break;
    case 'small': socket.compress(false).emit('big', 'x'.repeat(args[0])); break;
    case 'burst': for (let i = 0; i < args[0]; i++) socket.emit('n', i); break;
    case 'bytes': socket.emit('bytes', Buffer.from([1, 2, 255]), { deep: [Buffer.alloc(0), { d: new Date(0) }], no: undefined }); break;
    case 'send back': nsp.to(socket.id).emit('back', ...args); break;
    case 'reserved': for (const event of ['connect', 'disconnecting', 'newListener']) { try { socket.emit(event); } catch (error) { note(`threw ${error}`); } } try { nsp.emit('disconnect'); } catch (error) { note(`threw ${error}`); } break;
    case 'handshake': { const { time, issued, address, ...rest } = socket.handshake; socket.emit('handshake', typeof time, typeof issued, /127\.0\.0\.1$/.test(address), rest); break; }
    case 'data': socket.emit('data', socket.data); socket.data.n = (socket.data.n ?? 0) + 1; break;
    default:
  }
}

const shown = (value) => {
  const text = JSON.stringify(value);
  return text.length <= 400 ? text : `${text.length} ${createHash('sha1').update(text).digest('hex')}`;
};

function serve(server) {
  for (const name of ['/', '/chat']) {
    const nsp = server.of(name);
    nsp.on('connection', (socket) => {
      const id = socket.handshake.query.id ?? '';
      const note = (text) => { if (!logOf.has(id)) logOf.set(id, []); logOf.get(id).push(text); };
      note(`connect ${name} ${shown(socket.handshake.auth)}`);
      for (const event of EVENTS) {
        socket.on(event, (...args) => {
          const ack = typeof args.at(-1) === 'function' ? args.pop() : undefined;
          note(`event ${event} ${args[0] instanceof Error ? args[0].message : shown(args)} ${ack !== undefined}`);
          handle(note, nsp, socket, event, args, ack);
        });
      }
      socket.on('disconnecting', (reason) => note(`disconnecting ${reason} ${socket.rooms.size}`));
      socket.on('disconnect', (reason) => note(`disconnect ${name} ${reason} ${socket.connected} ${socket.rooms.size}`));
      const { hello, kick } = socket.handshake.auth;
      if (hello) socket.emit('hello', hello);
      if (kick !== undefined) socket.disconnect(kick);
    });
  }
}

Logger.overrideLogger(false);
const listening = (server, port) => new Promise((resolve) => server.listen(port, resolve));
const freePort = async () => {
  const server = net.createServer();
  await listening(server, 0);
  const { port } = server.address();
  await new Promise((resolve) => server.close(resolve));
  return port;
};
// An application without routes: Express answers what is not Socket.IO's.
class Empty {}
Module({})(Empty);
const app = await NestFactory.create(Empty, { logger: false });
await app.init();
const shared = app.getHttpServer();
const adapter = new IoAdapter(shared);
const theirs = { name: 'node', ports: { own: await freePort(), silent: await freePort() } };
const FAST = { pingInterval: 200, pingTimeout: 150, upgradeTimeout: 250, connectTimeout: 300, httpRequestBodyTimeout: 300, maxHttpBufferSize: 1000 };
const servers = [];
for (const [port, options] of [
  [0, { cors: { origin: '*' } }],
  [0, { path: '/plain', serveClient: false }],
  [0, { path: '/fast/', ...FAST }],
  [0, { path: '/ws', transports: ['websocket', 'polling'], cors: { origin: true, credentials: true, exposedHeaders: ['x-a', 'x-b'] } }],
  [0, { path: '/ck', cookie: { name: 'sid', maxAge: 60 }, addTrailingSlash: false, allowUpgrades: false, httpCompression: { threshold: 200 }, cors: { origin: ['http://a', 'http://b'], methods: ['GET'], maxAge: 5, optionsSuccessStatus: 200 } }],
  [0, { path: '/raw', httpCompression: false, transports: ['polling'], cookie: true }],
  [theirs.ports.own, {}],
  [theirs.ports.silent, { transports: ['polling'] }],
]) {
  const server = adapter.create(port, options);
  servers.push(server);
  serve(server);
}
await listening(shared, 0);
theirs.ports.shared = shared.address().port;
theirs.log = async (id) => logOf.get(id) ?? [];
theirs.close = async () => { for (const server of servers) server.close(); };

const ours = { name: 'ours', ports: { shared: +process.argv[3], own: +process.argv[4], silent: +process.argv[5] } };
// A run takes thousands of connections, and macOS has 16,384 ports for them, each of which
// waits 15 to 60 s for its next use. A case that ran while a client got none, the real one
// included, says nothing about a server.
const noPort = (error) => error.code === 'EADDRNOTAVAIL';
let portless = 0;
subscribe('net.client.socket', ({ socket }) => socket.on('error', (error) => { portless += noPort(error); }));
const ask = (url) => new Promise((resolve, reject) => {
  http.get({ host: '127.0.0.1', port: ours.ports.shared, path: url, agent: false }, (response) => {
    const parts = [];
    response.on('data', (part) => parts.push(part));
    response.on('end', () => resolve(JSON.parse(Buffer.concat(parts).toString())));
  }).on('error', (error) => {
    if (!noPort(error)) reject(error);
    else sleep(5000).then(() => ask(url)).then(resolve, reject);
  });
});
ours.log = (id) => ask(`/log/${id}`);
ours.close = () => ask('/close');

// ---- the raw client -----------------------------------------------------------------------

const KEY = 'dGhlIHNhbXBsZSBub25jZQ==';
const SEP = '\x1e';
const bytes = (data) => (typeof data === 'string' ? Buffer.from(data) : data);
function frame(opcode, payload = '') {
  const data = bytes(payload);
  const width = data.length < 126 ? 0 : data.length < 65536 ? 2 : 8;
  const head = Buffer.alloc(6 + width);
  head[0] = 0x80 | opcode;
  head[1] = 0x80 | (width === 0 ? data.length : width === 2 ? 126 : 127);
  if (width === 2) head.writeUInt16BE(data.length, 2);
  if (width === 8) head.writeBigUInt64BE(BigInt(data.length), 2);
  return Buffer.concat([head, data]);
}
const message = (data) => (typeof data === 'string' ? frame(1, data) : frame(2, data));

/** A TCP connection whose bytes are read as HTTP answers, then as frames after a 101. */
class Wire {
  constructor(port) {
    this.buffer = Buffer.alloc(0);
    this.items = [];
    this.waiting = [];
    this.upgraded = false;
    this.ended = false;
    this.socket = net.connect({ port, host: '127.0.0.1', allowHalfOpen: true });
    this.socket.setNoDelay();
    this.socket.on('data', (data) => { this.buffer = Buffer.concat([this.buffer, data]); this.parse(); });
    this.socket.on('end', () => this.finish());
    // How a connection ends whose last bytes the server did not read is the system's choice.
    this.socket.on('error', () => this.finish());
    this.socket.on('close', () => this.finish());
  }

  finish() {
    if (this.ended) return;
    this.ended = true;
    this.parse();
    if (this.buffer.length) this.give(`rest ${JSON.stringify(this.buffer.toString('latin1'))}`);
    this.give('<end>');
  }

  give(item) {
    this.items.push(item);
    for (const wake of this.waiting.splice(0)) wake();
  }

  parse() {
    for (;;) {
      if (this.upgraded) {
        if (this.buffer.length < 2) return;
        // engine.io answers over HTTP once more, behind ws's 101.
        if (this.buffer.subarray(0, 4).toString() === 'HTTP') return;
        let length = this.buffer[1] & 127;
        let at = 2;
        if (length === 126) { if (this.buffer.length < 4) return; length = this.buffer.readUInt16BE(2); at = 4; }
        else if (length === 127) { if (this.buffer.length < 10) return; length = Number(this.buffer.readBigUInt64BE(2)); at = 10; }
        if (this.buffer.length < at + length) return;
        const data = this.buffer.subarray(at, at + length);
        const first = this.buffer[0];
        this.buffer = this.buffer.subarray(at + length);
        this.give(first === 0x81 ? `text ${data.toString()}` : `frame ${first.toString(16)} ${data.toString('hex')}`);
        continue;
      }
      const end = this.buffer.indexOf('\r\n\r\n');
      if (end < 0) return;
      let lines = this.buffer.subarray(0, end).toString('latin1').split('\r\n');
      // Not this port's: Express's name for it, which every application here has as `Etag`.
      if (lines.includes('X-Powered-By: Express')) lines = lines.map((line) => line.replace(/^ETag:/, 'Etag:'));
      const status = +lines[0].split(' ')[1];
      const header = (name) => lines.find((line) => line.toLowerCase().startsWith(`${name}:`))?.slice(name.length + 1).trim();
      let body;
      let next = end + 4;
      if (status === 101) this.upgraded = true;
      else if (status !== 204 && status !== 304 && !this.head) {
        if (header('transfer-encoding') === 'chunked') {
          const parts = [];
          for (;;) {
            const line = this.buffer.indexOf('\r\n', next);
            if (line < 0) return;
            const size = parseInt(this.buffer.subarray(next, line).toString(), 16);
            if (this.buffer.length < line + 2 + size + 2) return;
            parts.push(this.buffer.subarray(line + 2, line + 2 + size));
            next = line + 2 + size + 2;
            if (size === 0) break;
          }
          body = Buffer.concat(parts);
        } else if (header('content-length') !== undefined) {
          const length = +header('content-length');
          if (this.buffer.length < next + length) return;
          body = this.buffer.subarray(next, next + length);
          next += length;
        } else {
          if (!this.ended) return;
          body = this.buffer.subarray(next);
          next = this.buffer.length;
        }
      }
      this.buffer = this.buffer.subarray(next);
      const encoding = header('content-encoding');
      if (body && encoding) body = { gzip: zlib.gunzipSync, deflate: zlib.inflateSync, br: zlib.brotliDecompressSync }[encoding](body);
      // Node writes them where hyper does not, or elsewhere.
      const kept = lines.filter((line) => !/^(keep-alive|connection: keep-alive|transfer-encoding)/i.test(line)).map((line) => line.replace(/^date: .*/i, 'Date'));
      const chunked = header('transfer-encoding') ? ['chunked'] : [];
      const text = body?.toString() ?? '';
      this.give([...kept, ...chunked, '', text.length > 6000 ? `${text.length} ${createHash('sha1').update(text).digest('hex')}` : text].join('\n'));
    }
  }

  send(data) {
    if (!this.ended && this.socket.writable) this.socket.write(bytes(data));
  }

  /** The next item, `<nothing>` when none comes. */
  async next(ms = 5000) {
    const until = Date.now() + ms;
    while (!this.items.length) {
      if (this.ended) return '<end>';
      const left = until - Date.now();
      if (left <= 0) return '<nothing>';
      let wake;
      const woken = new Promise((resolve) => { wake = resolve; this.waiting.push(resolve); });
      const timer = setTimeout(wake, left);
      await woken;
      clearTimeout(timer);
    }
    return this.items.shift();
  }

  /** Items up to the first that `last` takes, or the end. */
  async until(last, ms) {
    const seen = [];
    for (;;) {
      const item = await this.next(ms);
      seen.push(item);
      if (item === '<end>' || item === '<nothing>' || last(item)) return seen;
    }
  }

  close() { this.socket.destroy(); }

  /** Ends the connection so that the server sees a FIN, whatever it still sends. */
  async leave() {
    if (this.ended || !this.upgraded) { this.close(); return; }
    this.socket.end();
    const until = Date.now() + 1000;
    while (!this.ended && Date.now() < until) await this.next(until - Date.now());
    this.close();
  }
}

/** One side of a case: what its clients got, in the order the case looks at it. */
class Side {
  constructor(side, id, base, port) {
    Object.assign(this, { side, id, base, port, seen: [], wires: [], syncs: 0 });
  }

  note(...items) { this.seen.push(...items.flat()); }

  wire() {
    const wire = new Wire(this.side.ports[this.port]);
    this.wires.push(wire);
    return wire;
  }

  url(query = '', transport = 'polling') { return `${this.base}?EIO=4&transport=${transport}&id=${this.id}${query}`; }

  request(method, url, { headers = {}, body, version = '1.1' } = {}) {
    const all = { Host: 'h', ...(body === undefined ? {} : { 'Content-Length': bytes(body).length }), ...headers };
    const lines = Object.entries(all).filter(([, value]) => value !== null).map(([name, value]) => `${name}: ${value}\r\n`).join('');
    return Buffer.concat([Buffer.from(`${method} ${url} HTTP/${version}\r\n${lines}\r\n`, 'latin1'), bytes(body ?? '')]);
  }

  /** A request on a connection of its own, or on `wire`; notes and returns the answer. */
  async http(method, url, options = {}) {
    options = { ms: 2000, ...options };
    const wire = options.wire ?? this.wire();
    wire.head = method === 'HEAD';
    wire.send(this.request(method, url, options));
    const answer = await wire.next(options.ms);
    if (!options.quiet) this.note(answer);
    if (!options.wire && !options.open) {
      wire.close();
      // That the client left is news to the server, too.
      if (answer === '<nothing>') await this.arrived();
    }
    return answer;
  }

  upgradeHead(url, headers = {}) {
    return this.request('GET', url, { headers: { Upgrade: 'websocket', Connection: 'Upgrade', 'Sec-WebSocket-Key': KEY, 'Sec-WebSocket-Version': '13', ...headers } });
  }

  /** A session over WebSocket, connected to `/` unless `connect` is null. */
  async ws({ query = '', connect = '40', headers } = {}) {
    const wire = this.wire();
    wire.send(this.upgradeHead(this.url(query, 'websocket'), headers));
    this.note(await wire.next(), await wire.next());
    if (connect !== null) {
      wire.send(message(connect));
      this.note(await wire.next());
    }
    return wire;
  }

  /** Sends `messages` in one packet, then waits for the answer to a last one. */
  async say(wire, ...messages) {
    const n = 9000 + this.syncs++;
    wire.send(Buffer.concat([...messages, `42${n}["ack"]`].map((data) => message(data))));
    // Nothing comes from a session that is over.
    this.note(await wire.until((item) => item === `text 43${n}[]`, 700));
  }

  /** A session over polling, connected unless `connect` is null. */
  async poll({ query = '', connect = '40', headers } = {}) {
    const open = await this.http('GET', this.url(query), { headers });
    const sid = /"sid\\?":\\?"([^"\\]*)/.exec(open)?.[1];
    this.query = `${query}&sid=${sid}`;
    if (connect !== null) {
      await this.post(connect);
      await this.get();
    }
    return sid;
  }

  /** The log, once every socket that connected is gone: that is a log's last line. */
  async allLeft() {
    for (let i = 0; ; i++) {
      const lines = await this.side.log(this.id);
      const count = (what) => lines.filter((line) => line.startsWith(what)).length;
      if (count('connect ') === count('disconnect ') || i === 600) return lines;
      await sleep(5);
    }
  }

  /** What was sent so far is with the server: it left the client, and the server has answered another request since. */
  async arrived() {
    const busy = ({ ended, socket }) => !ended && (socket.connecting || socket.writableLength > 0);
    while (this.wires.some(busy)) await sleep(1);
    await sleep(20);
    const wire = this.wire();
    wire.send(this.request('GET', '/arrived'));
    await wire.next();
    wire.close();
  }

  post(body, options = {}) { return this.http('POST', this.url(this.query), { body, ...options }); }

  get(options = {}) { return this.http('GET', this.url(this.query), options); }
}

const wrong = [];
let ran = 0;
const print = (value) => { const text = JSON.stringify(value) ?? 'nothing'; return text.length > 700 ? `${text.slice(0, 700)}...` : text; };
/** Where two transcripts begin to differ: in what a client got, and in the log. */
const difference = (name, a, b) => [name, ...[0, 1].flatMap((part) => {
  const at = Array.from({ length: Math.max(a[part].length, b[part].length) }, (_, i) => i).find((i) => JSON.stringify(a[part][i]) !== JSON.stringify(b[part][i]));
  if (at === undefined) return [];
  return [`${part ? 'log' : 'client'} ${at}, behind ${print(a[part].slice(Math.max(0, at - 2), at))}`, `node: ${print(a[part].slice(at, at + 3))}`, `ours: ${print(b[part].slice(at, at + 3))}`];
})].join('\n    ');

/** Ids have 20 characters of the URL's alphabet; each gets a number. */
function normalized(seen) {
  const ids = new Map();
  const text = JSON.stringify(seen);
  for (const [, sid] of text.matchAll(/\\+"sid\\+":\\+"([^"\\]*)\\+"/g)) {
    if (!ids.has(sid)) ids.set(sid, /^[\w-]{20}$/.test(sid) ? `SID${ids.size}` : `BAD ID ${sid}`);
  }
  let out = text;
  for (const [sid, name] of ids) out = out.replaceAll(sid, name);
  // `/#<id>` and the like of a socket the client was not told about.
  return JSON.parse(out);
}

const cases = [];
/** `run(side)` drives one side; both run at the same time. */
const add = (name, run, { base = '/socket.io/', port = 'shared', alone = false } = {}) => cases.push({ name, run, base, port, alone });

let ids = 0;
async function both({ name, run, base, port }) {
  const id = `c${ids++}`;
  const sides = [new Side(theirs, id, base, port), new Side(ours, id, base, port)];
  const [a, b] = await Promise.all(sides.map(async (side) => {
    const [before, until] = [portless, Date.now() + 30_000];
    let over = false;
    const limit = async () => {
      while (!over && portless === before && Date.now() < until) await sleep(100);
      throw new Error('the case hangs');
    };
    try { await Promise.race([run(side), limit()]); } catch (error) { side.note(`failed on ${side.side.name}: ${error.message}`); }
    over = true;
    if (side.query && !side.ends) {
      // A session that polls ends when it says so; its last answer is not looked at.
      const wire = side.wire();
      wire.send(side.request('POST', side.url(side.query), { body: '1' }));
      await wire.next(1000);
    }
    for (const wire of side.wires) await wire.leave();
    const lines = await side.allLeft();
    return normalized([side.seen, lines]);
  }));
  return [a, b];
}
async function runAll(list, parallel) {
  const left = [...list];
  const again = [];
  await Promise.all(Array.from({ length: parallel }, async () => {
    // A broken port fails everywhere: some of its differences are enough.
    for (let next = left.shift(); next && wrong.length < 15; next = left.shift()) {
      const from = performance.now();
      let before = portless;
      let [a, b] = await both(next);
      for (let tries = 0; portless !== before && tries < 8; tries++) {
        await sleep(10_000);
        before = portless;
        [a, b] = await both(next);
      }
      if (process.env.NEST_ULTRAFAST_IO_TIMES) console.error(`${Math.round(performance.now() - from)} ms ${next.name}`);
      if (JSON.stringify(a) === JSON.stringify(b)) { ran++; continue; }
      // On a busy machine short timers can come in another order: such a case runs once
      // more, alone, and that counts.
      if (parallel > 1) again.push(next);
      else { ran++; wrong.push(difference(next.name, a, b)); }
    }
  }));
  if (again.length) await runAll(again, 1);
  return again.length;
}
const kit = { SEP, add, adapterRequire, below, ioRequire, frame, many, message, normalized, ours, pick, random, root, sleep, theirs };
(await import('./rows.mjs')).default(kit);
(await import('./generated.mjs')).default(kit);
const repeated = await runAll(cases.filter(({ name, alone }) => !alone && (!ONLY || name.includes(ONLY))), 16);
await runAll(cases.filter(({ name, alone }) => alone && (!ONLY || name.includes(ONLY))), 1);
console.log(JSON.stringify({ ran, repeated, wrong, node: process.versions.node, versions }));
process.exit(0);
