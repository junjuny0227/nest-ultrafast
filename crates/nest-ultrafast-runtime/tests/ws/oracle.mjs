// The oracle of tests/ws.rs: raw clients that talk to the runtime's server and to the same
// small application on the installed `WsAdapter` and ws. Prints one JSON object: how many
// cases ran, and those in which the two differ.
//
//   node oracle.mjs <directory whose node_modules is read> <ours: shared any own port>
//
// Compared: every byte a client gets (per step, where a case has several), when its
// connection ends, and what the application sees, in order: a line per connection, message,
// error and close, which both sides write alike and the client asks for (`/log/<id>`).
//
// A message tells the application what to do: `=text` sends the text, `#text` sends it as
// bytes, `~text` after one microtask, `~~text` after two, `!...` below. Any other is only
// logged.

import { createHash } from 'node:crypto';
import http from 'node:http';
import { createRequire } from 'node:module';
import net from 'node:net';
import path from 'node:path';
import { pathToFileURL } from 'node:url';

const root = createRequire(path.join(path.resolve(process.argv[2]), 'package.json'));
const load = (from, name) => import(pathToFileURL(from.resolve(name)));
await load(root, 'reflect-metadata');
const { Logger } = await load(root, '@nestjs/common');
const { WsAdapter } = await load(root, '@nestjs/platform-ws');
const adapterRequire = createRequire(root.resolve('@nestjs/platform-ws'));
const { version } = adapterRequire('ws/package.json');
const { from } = await load(adapterRequire, 'rxjs');

const BODY_IS_TAKEN = +process.versions.node.split('.')[0] >= 26;
const RESUMES_ONLY_OPEN = BODY_IS_TAKEN;
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

// mulberry32: the same inputs in every run.
let seed = +(process.env.NEST_ULTRAFAST_WS_SEED ?? 20261228);
const random = () => {
  seed = (seed + 0x6d2b79f5) | 0;
  let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
  t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
  return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
};
const below = (n) => Math.floor(random() * n);
const pick = (list) => list[below(list.length)];
const many = (max, make) => Array.from({ length: below(max + 1) }, make);

// ---- the application on ws --------------------------------------------------------------

const log = [];
const idOf = (url) => /[?&]id=(\w+)/.exec(url)?.[1] ?? '';
const shown = (data) => (data.length <= 60 ? JSON.stringify(data.toString('latin1')) : `${data.length} ${createHash('sha1').update(data).digest('hex')}`);

function serve(adapter, server, flow) {
  adapter.bindClientConnect(server, (client, request) => {
    const id = idOf(request.url);
    const note = (text) => log.push([id, text]);
    const closes = (code, reason) => {
      try { client.close(code, reason); } catch (error) { note(`threw ${error.name}: ${error.message}`); }
    };
    note(`connect ${request.method} ${request.url} "${client.protocol}"`);
    client.on('error', (error) => {
      const status = error[Object.getOwnPropertySymbols(error).find((symbol) => symbol.description === 'status-code')];
      note(`error ${error.name}: ${error.message} ${error.code} ${status}`);
    });
    adapter.bindClientDisconnect(client, (code, reason) => note(`close ${code} ${shown(reason)} ${server.clients.size}`));
    if (request.url.includes('hello')) client.send('hello');
    if (request.url.includes('later')) Promise.resolve().then(() => client.send('later'));
    if (request.url.includes('kick')) client.close(4001, 'bye');
    if (request.url.includes('cut')) client.terminate();
    if (flow) {
      adapter.bindMessageHandlers(client, [{ message: 'big', callback: (n) => { note(`big ${n}`); return 'x'.repeat(n); } }], from);
      const transform = (value) => from([value]);
      client.removeAllListeners('message');
      adapter.bindMessageHandlers(client, [{ message: 'big', callback: (n) => { note(`big ${n}`); return 'x'.repeat(n); } }], transform);
      return;
    }
    client.on('message', (data, binary) => {
      // The adapter's filter.
      if (client.readyState !== 1) return;
      note(`message ${binary} ${shown(data)}`);
      const text = data.toString('latin1');
      if (text[0] === '=') client.send(data.subarray(1).toString());
      else if (text[0] === '#') client.send(data.subarray(1));
      else if (text.startsWith('~~')) Promise.resolve().then(() => {}).then(() => client.send(data.subarray(2).toString()));
      else if (text[0] === '~') Promise.resolve().then(() => client.send(data.subarray(1).toString()));
      else if (text.startsWith('!close')) {
        const [, code, ...reason] = text.split(' ');
        closes(code === undefined ? undefined : +code, reason.length ? reason.join(' ') : undefined);
      } else if (text === '!cut') client.terminate();
      else if (text === '!cut all') server.clients.forEach((other) => other.terminate());
      else if (text.startsWith('!all ')) server.clients.forEach((other) => other.send(text.slice(5)));
      else if (text === '!state') note(`state ${client.readyState} ${client.bufferedAmount}`);
      else if (text === '!queue') { client.send('한'.repeat(4 * 2 ** 20)); client.send('é'); note(`state ${client.readyState} ${client.bufferedAmount}`); }
      else if (text === '!after close') { client.close(); client.send('한a'); client.send(''); note(`state ${client.readyState} ${client.bufferedAmount}`); }
    });
  });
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
const BIG = 'x'.repeat(8 * 1024 * 1024);
const shared = http.createServer((request, response) => response.end(request.url === '/big' ? BIG : 'plain'));
const adapter = new WsAdapter(shared);
const warnings = [];
adapter.logger = { error() {}, warn: (text) => warnings.push(text) };
const theirs = { name: 'node', ports: { any: await freePort(), own: await freePort() } };
const servers = [];
for (const [port, options, flow] of [
  [0, { path: '/ws' }],
  [0, { path: 'small/', maxPayload: 1000 }],
  [0, { path: '//quick//er', closeTimeout: 300 }],
  [0, { path: '/flow' }, true],
  [0, { path: '/' }],
  [theirs.ports.any, {}],
  [theirs.ports.own, { path: '/own' }],
]) {
  const server = adapter.create(port, options);
  servers.push(server);
  serve(adapter, server, flow);
}
await listening(shared, 0);
theirs.ports.shared = shared.address().port;
theirs.log = async (id) => (id === 'all' ? log.map(([of, text]) => `${of} ${text}`) : log.filter(([of]) => of === id).map(([, text]) => text));
theirs.warnings = async () => warnings;
theirs.close = () => Promise.all(servers.map((server) => adapter.close(server)));

const ours = { name: 'ours', ports: { shared: +process.argv[3], any: +process.argv[4], own: +process.argv[5] } };
// A run takes thousands of connections, and macOS has 16,384 ports for them, each of which
// waits 30 s for its next use: where none is left, the next one is waited for.
const noPort = (error) => error?.code === 'EADDRNOTAVAIL';
/** How a connection ends whose last bytes the server did not read is the system's choice: its errors are dropped. */
async function dial(port, options) {
  for (;; await sleep(100)) {
    const socket = net.connect({ port, host: '127.0.0.1', ...options });
    const error = await new Promise((resolve) => { socket.once('connect', () => resolve()).on('error', resolve); });
    if (!error) return socket;
    if (!noPort(error)) throw error;
  }
}
const ask = (url) => new Promise((resolve, reject) => {
  http.get({ port: ours.ports.shared, path: url, agent: false }, (response) => {
    const parts = [];
    response.on('data', (part) => parts.push(part));
    response.on('end', () => resolve(JSON.parse(Buffer.concat(parts).toString())));
  }).on('error', (error) => (noPort(error) ? sleep(100).then(() => ask(url)).then(resolve, reject) : reject(error)));
});
ours.log = (id) => ask(`/log/${id}`);
ours.warnings = () => ask('/warnings');
ours.close = () => ask('/close');

// ---- the client ---------------------------------------------------------------------------

const KEY = 'dGhlIHNhbXBsZSBub25jZQ==';
const bytes = (data) => (typeof data === 'string' ? Buffer.from(data) : data);
function frame(opcode, payload = '', { fin = true, masked = true, rsv = 0, form, length } = {}) {
  const data = Buffer.from(bytes(payload));
  const n = length ?? data.length;
  const width = form ?? (n < 126 ? 0 : n < 65536 ? 2 : 8);
  const head = Buffer.alloc(2 + width);
  head[0] = (fin ? 0x80 : 0) | rsv | opcode;
  head[1] = (masked ? 0x80 : 0) | (width === 0 ? n : width === 2 ? 126 : 127);
  if (width === 2) head.writeUInt16BE(n, 2);
  if (width === 8) head.writeBigUInt64BE(BigInt(n), 2);
  if (!masked) return Buffer.concat([head, data]);
  const mask = random() < 0.1 ? Buffer.alloc(4) : Buffer.from([below(256), below(256), below(256), below(256)]);
  return Buffer.concat([head, mask, data.map((byte, i) => byte ^ mask[i & 3])]);
}
const text = (data) => frame(1, data);
const close = (code, reason = '') => frame(8, Buffer.concat([Buffer.from([code >> 8, code & 255]), bytes(reason)]));
const head = (url, extra = {}, line = `GET ${url} HTTP/1.1`) => {
  const headers = { Host: 'h', Upgrade: 'websocket', Connection: 'Upgrade', 'Sec-WebSocket-Key': KEY, 'Sec-WebSocket-Version': '13', ...extra };
  return `${line}\r\n${Object.entries(headers).flatMap(([name, value]) => [value].flat().filter((v) => v !== null).map((v) => `${name}: ${v}\r\n`)).join('')}\r\n`;
};
const all = (...parts) => Buffer.concat(parts.map(bytes));

/** What may differ between the two servers' plain HTTP: this test is about what follows it. */
const normalized = (got) => got
  .replace(/HTTP\/1\.1 200 OK\r\n[^]*?\r\n\r\n/g, '<200>')
  .replace(/(HTTP\/1\.1 426 [^]*?\r\n\r\n)/g, (head) => head.replace(/(Date|Connection: keep-alive|Keep-Alive)[^\r]*\r\n/gi, ''))
  .replaceAll('x'.repeat(1000), '<1000 x>')
  .replace(/(?:<1000 x>){1,1000}/g, (run) => `<${run.length / 8}000 x>`);

/** One connection. A step is bytes to send, or a function of the socket. */
async function talk(side, port, id, steps, quiet) {
  const socket = await dial(side.ports[port], { allowHalfOpen: true });
  socket.setNoDelay();
  let got = [];
  let last = Date.now();
  let open = true;
  const seen = [];
  const closed = new Promise((resolve) => socket.once('close', resolve));
  socket.on('data', (data) => { got.push(data); last = Date.now(); });
  socket.on('end', () => { got.push(Buffer.from('<FIN>')); last = Date.now(); });
  socket.on('close', () => { open = false; last = Date.now(); });
  const take = () => { const some = Buffer.concat(got).toString('latin1'); got = []; return some; };
  for (const step of steps) {
    if (typeof step === 'function') await step(socket);
    else if (open && socket.writable) socket.write(step);
    if (!quiet) { await new Promise(setImmediate); continue; }
    last = Date.now();
    do { await sleep(5); await side.log('none'); } while (Date.now() - last < quiet);
    seen.push(normalized(take()), id ? await side.log(id) : '');
  }
  if (!quiet) {
    socket.end();
    const late = setTimeout(() => { got.push(Buffer.from('<still open>')); socket.destroy(); }, 10_000);
    await closed;
    clearTimeout(late);
    let lines = await side.log(id);
    for (let i = 0; i < 400 && lines[0]?.startsWith('connect') && !lines.some((line) => line.startsWith('close')); i++) {
      await sleep(5);
      lines = await side.log(id);
    }
    seen.push(normalized(take()), lines);
  }
  socket.destroy();
  return seen;
}

const wrong = [];
let ran = 0;
const print = (value) => { const text = JSON.stringify(value); return text.length > 3000 ? `${text.slice(0, 3000)}...` : text; };
function compare(name, a, b) {
  ran++;
  if (JSON.stringify(a) !== JSON.stringify(b)) wrong.push(`${name}\n  node: ${print(a)}\n  ours: ${print(b)}`);
}
async function run(cases, parallel) {
  const left = [...cases];
  const again = [];
  await Promise.all(Array.from({ length: parallel }, async () => {
    for (let next = left.shift(); next; next = left.shift()) {
      const { name, port = 'shared', id, steps, quiet, known = (seen) => seen, accepts } = next;
      const [a, b] = await Promise.all([talk(theirs, port, id, steps, quiet), talk(ours, port, id, steps, quiet)]);
      // How many clients are left depends on the cases beside this one; the last ones, which
      // run alone, compare it.
      const alone = (seen) => seen.map((part) => (Array.isArray(part) ? part.map((line) => line.replace(/^(close .*) \d+$/, '$1')) : part));
      // Where Node itself gives one of several outcomes: each side one of its own list.
      const accepted = (seen, side) => {
        if (!accepts) return seen;
        const fits = accepts[side].some((lines) => JSON.stringify(lines) === JSON.stringify(seen.at(-1).slice(1)));
        return fits ? seen.with(-1, 'accepted') : [...seen, `not accepted of ${side}`];
      };
      const [node, mine] = [accepted(known(alone(a)), 'node'), accepted(alone(b), 'ours')];
      // On a busy machine an answer can come after a step's silence: such a case runs once
      // more, alone and with more time, and that counts.
      if (next.slowly && JSON.stringify(node) !== JSON.stringify(mine)) again.push(next.slowly());
      else compare(name, node, mine);
    }
  }));
  if (again.length) await run(again, 1);
}
let ids = 0;
const newId = () => `c${ids++}`;

// ---- generated handshakes -------------------------------------------------------------------

const handshakes = Array.from({ length: 1200 }, () => {
  const id = newId();
  const port = pick(['shared', 'shared', 'shared', 'any', 'own']);
  const rare = (value, others) => (random() < 0.12 ? pick(others) : value);
  const url = rare(port === 'own' ? '/own' : '/ws', ['/ws/', '/x/../ws', '/./own', '//ws', '/small', '/small/', '/%77s', '/ws%2F', '/quick/er', '\\ws', 'http://other/ws', 'http://other/own?', 'x://h/ws', '*', '/WS', '/', '/ws;a', '/ws#a', 'http://[/ws', 'http:///ws', '/..//ws']) + `?id=${id}`;
  const names = () => many(3, () => pick(['a', 'b', 'chat', 'a b', '', 'é', '"q"', 'x-1', '~!', 'a;b'])).join(pick([',', ', ', ' , ', ',\t', ',,']));
  const extra = {
    Host: rare('h:1', ['a b', '', null, 'h/p', 'h:99999', '[::1]:3', '[::1', 'h?', 'u:p@h', '%', 'a%41', '1.2.3.4.5', '0x7f.1', 'h\t', ['a', 'b c'], ['b c', 'a']]),
    Upgrade: rare('websocket', ['WebSocket', 'foo', 'websocket, x', ['websocket', 'websocket'], 'websocket/13', 'websocket ']),
    Connection: rare('Upgrade', ['keep-alive, Upgrade', 'upgrade , close', ['close', 'upgrade']]),
    'Sec-WebSocket-Key': rare(KEY, [null, 'x', KEY.slice(1), `${KEY}=`, KEY.replace('=', 'A'), KEY.replace('d', '-'), ` ${KEY} `, [KEY, KEY], '++++++++++//////////99==']),
    'Sec-WebSocket-Version': rare('13', [null, '8', '12', '13.0', '0xd', '1.3e1', '+13', ' 13', '013', '13, 8', ['13', '13'], '', '8.0', '-8', '0b1101', '13n', '1_3']),
    'Sec-WebSocket-Protocol': rare(null, [names(), names(), names(), [names(), names()]]),
    'Sec-WebSocket-Extensions': rare(null, ['permessage-deflate', 'bogus; ;', '']),
  };
  const line = `${rare('GET', ['POST', 'HEAD', 'OPTIONS', 'PUT'])} ${url} ${rare('HTTP/1.1', ['HTTP/1.0', 'HTTP/2.0', 'HTTP/0.9'])}`.replace(/ HTTP\/1\.1$/, random() < 0.03 ? pick(['', ' ', '  HTTP/1.1']) : '$&');
  const text = head(url, extra, line);
  return { name: `handshake on ${port}: ${JSON.stringify(text)}`, port, id, steps: [Buffer.from(text, 'latin1')] };
});

// ---- generated frames, cut anywhere ------------------------------------------------------------

const TEXTS = ['', 'a', '=echo', '=é한🦊', '#bytes', '=', '한', '🦊🦊', 'plain text', '!state', '='.repeat(130), `=${'long '.repeat(300)}`, '!close 4000 app', '!close', '!close 1005', '!close 999 x', `!close 3000 ${'r'.repeat(124)}`];
const BAD = [[0x80], [0xc0, 0x80], [0xe0, 0x80, 0x80], [0xed, 0xa0, 0x80], [0xf4, 0x90, 0x80, 0x80], [0xf5, 0x80, 0x80, 0x80], [0xe2, 0x82], [0xff]].map((b) => Buffer.from(b));
const somewhere = (data) => { const at = below(data.length + 1); return [data.subarray(0, at), data.subarray(at)]; };
const PINGS = 50; // Fewer than the limit, which counts what one turn writes.
function frames() {
  const list = [];
  let pings = 0;
  const control = () => (pings++ < PINGS && random() < 0.6 ? frame(9, 'p'.repeat(pick([0, 1, 5, 125]))) : frame(10, 'q'));
  const wrongs = [
    () => frame(pick([3, 4, 5, 6, 7, 11, 12, 15]), 'x'),
    () => frame(pick([0, 1, 2, 8, 9, 10]), 'ab', { rsv: pick([0x10, 0x20, 0x30, 0x40, 0x70]) }),
    () => frame(pick([1, 2, 8, 9]), 'ab', { masked: false }),
    () => frame(0, 'x', { fin: random() < 0.5 }),
    () => frame(pick([8, 9, 10]), 'abc', { fin: false }),
    () => frame(pick([8, 9, 10]), 'x'.repeat(126)),
    () => frame(8, 'x'),
    () => all(frame(1, 'a', { fin: false }), frame(pick([1, 2]), 'b')),
    () => text(pick(BAD)),
    () => all(frame(1, Buffer.concat([Buffer.from('=a'), pick(BAD)]), { fin: false }), frame(0, 'b')),
    () => frame(pick([1, 2, 0]), '', { form: 8, length: pick([2 ** 20 + 1, 1001, 2 ** 40, Number.MAX_SAFE_INTEGER]) }),
    () => { const f = frame(1, '', { form: 8, length: 0 }); f[2 + below(2)] = 0x20 + below(0xe0); return f; },
    () => close(pick([0, 999, 1004, 1005, 1006, 1015, 1016, 2999, 5000, 65535]), pick(['', 'r'])),
    () => close(1000, pick(BAD)),
    () => { const f = Buffer.from(text('=flip')); f[below(6)] ^= 1 << below(8); return f; },
    () => Buffer.from(Array.from({ length: 1 + below(30) }, () => below(256))),
  ];
  for (let i = 0; i < 1 + below(8); i++) {
    const roll = random();
    if (roll < 0.35) list.push(frame(random() < 0.8 ? 1 : 2, pick(TEXTS), { form: pick([undefined, undefined, undefined, 2, 8]) }));
    else if (roll < 0.6) {
      // A message in fragments, cut inside characters too, with control frames between.
      let rest = Buffer.from(pick(TEXTS));
      const opcode = random() < 0.8 ? 1 : 2;
      const count = 1 + below(4);
      for (let part = 0; part <= count; part++) {
        const [now, later] = part === count ? [rest, null] : somewhere(rest);
        list.push(frame(part === 0 ? opcode : 0, now, { fin: part === count }));
        rest = later;
        if (random() < 0.3) list.push(control());
      }
    } else if (roll < 0.75) list.push(control());
    else if (roll < 0.8) list.push(frame(2, pick(BAD)));
    else if (roll < 0.86) list.push(close(pick([1000, 1001, 1003, 1007, 1011, 1012, 1013, 1014, 3000, 4999]), pick(['', 'why', '한', 'r'.repeat(123)])));
    else if (roll < 0.88) list.push(frame(8));
    else if (roll < 0.95) list.push(pick(wrongs)());
    else list.push(text(`=${'x'.repeat(pick([998, 999, 1000, 65534, 70000]))}`));
  }
  return list;
}
const streams = Array.from({ length: 3000 }, () => {
  const id = newId();
  const list = frames();
  const start = all(head(`${pick(['/ws', '/ws', '/small'])}?id=${id}${pick(['', '', '', '&hello', '&kick'])}`));
  let left = all(start, ...list);
  const steps = [];
  const cuts = [...new Set(many(6, () => below(left.length)))].sort((a, b) => b - a);
  for (const cut of cuts) { steps.unshift(left.subarray(cut)); left = left.subarray(0, cut); }
  steps.unshift(left);
  return { name: `frames of ${id}: ${list.map((f) => f.toString('hex').slice(0, 60)).join(' ')}, cut at ${cuts}`, id, steps };
});

// ---- rows whose steps, turns and timers count ------------------------------------------------------

const rows = [];
const row = (name, make, { quiet = 40, port, url = port === 'own' ? '/own' : '/ws', extra, known, accepts } = {}) => {
  const build = (quiet) => {
    const id = newId();
    return { name, id, port, quiet, known, accepts, steps: make(head(`${url}${url.includes('?') ? '&' : '?'}id=${id}`, extra), id) };
  };
  rows.push({ ...build(quiet), slowly: () => build(quiet * 5) });
};
const Q = 'GET /q HTTP/1.1\r\nHost: h\r\n\r\n';
const GET_BIG = 'GET /big HTTP/1.1\r\nHost: h\r\n\r\n';
const FIN = (socket) => socket.end();
const RST = (socket) => socket.resetAndDestroy();
const pause = (socket) => socket.pause();
const resume = (socket) => socket.resume();
const pings = (n, from = 0) => all(...Array.from({ length: n }, (_, i) => frame(9, `${from + i}`)));

row('upgrade alone', (up) => [up, text('=a'), close(1000, 'r')]);
row('a request before the upgrade', (up) => [Q, up, text('=a')]);
// Node does not wait for the answers it owes: its 101 comes in front of the second one, and
// the gateway hears of the client while an answer is still on its way. Ours come in order.
row('two requests, the upgrade and a frame in one packet', (up) => [all(Q, Q, up, text('=a')), text('=b')], {
  known: ([first, ...rest]) => [first.replace(/(HTTP\/1\.1 101 [^]*\r\n\r\n)(<200>plain)/, '$2$1'), ...rest],
});
row('8 MiB of an answer in front of the upgrade, read late', (up) => [pause, all(GET_BIG, up, text('=a')), resume, text('=b')], {
  quiet: 200,
  known: (seen) => seen.with(3, []),
});
row('an upload in front of the upgrade', (up) => [all('POST /q HTTP/1.1\r\nHost: h\r\nContent-Length: 3\r\n\r\nabc', up, text('=a'))]);
row('frames in the packet of the head', (up) => [all(up, text('=a'), text('~b'), text('=c'))]);
row('a frame that reads like a request', (up) => [all(up, 'GET / HTTP/1.1\r\n\r\n')]);
row('byte by byte', (up) => [...all(up, text('=a')).toString('latin1')].map((byte) => Buffer.from(byte, 'latin1')), { quiet: 1 });
row('FIN with the upgrade', (up) => [(socket) => socket.end(all(up, text('=a')))]);
row('FIN later', (up) => [up, FIN]);
row('FIN inside a frame', (up) => [all(up, text('=abc').subarray(0, 7)), FIN]);
row('RST later', (up) => [up, RST]);
row('an ordinary request with Upgrade alone', () => [`GET /q HTTP/1.1\r\nHost: h\r\nUpgrade: websocket\r\n\r\n`]);
if (BODY_IS_TAKEN) {
  row('a body with the upgrade', (up) => [all(up, 'abc', text('=a')), text('=b')], { extra: { 'Content-Length': '3' } });
  row('a body behind the upgrade', (up) => [up, 'a', all('bc', text('=a').subarray(0, 3)), text('=b')], { extra: { 'Content-Length': '3' } });
  row('a chunked body', (up) => [all(up, '3\r\nab'), all('c\r\n0\r\n'), all('\r\n', text('=a'))], { extra: { 'Transfer-Encoding': 'chunked' } });
}

row('six messages are one turn', (up) => [up, all(text('~~a'), text('~b'), text('=c'), text('#d'), text('~e'), text('=f'))]);
row('two packets are two turns', (up) => [up, text('~~a'), text('=b')]);
row('messages of the connecting turn', (up) => [all(up, text('=a'), text('~b'))], { url: '/ws?later&hello' });
row('an error comes before the microtasks', (up) => [up, all(text('~a'), text('=b'), frame(3, 'x'), text('=c')), FIN]);
row('a close frame comes before the microtasks', (up) => [up, all(text('~a'), text('=b'), close(1000), text('=c'))]);
row('handleConnection closes, with messages', (up) => [all(up, text('=a')), text('=b'), close(4001)], { url: '/ws?kick' });
row('handleConnection terminates, with messages', (up) => [all(up, text('=a'))], { url: '/ws?cut' });
row('a handler closes, messages behind it', (up) => [up, all(text('!close 4000 app'), text('=a'), frame(9, 'p')), text('=b'), close(4002, 'mine')]);
row('a handler closes, a close frame behind it', (up) => [up, all(text('!close 4000 app'), close(1001))]);
row('a handler closes twice', (up) => [up, all(text('!close 4000'), text('!close 4001'))]);
row('a handler terminates, frames behind it', (up) => [up, all(text('!cut'), text('=a'), frame(9), close(3001, 'x'))]);
row('sending to a closing client', (up) => [up, text('!after close'), close(1000)]);
row('what waits for a client counts as UTF-16', (up) => [up, pause, text('!queue'), text('!state'), RST], { quiet: 150 });
row('close() without a code, no answer', (up) => [up, text('!close'), FIN]);
row('the client never answers a close frame', (up) => [up, text('!close 4000')], { url: '/quick/er', quiet: 450 });
row('the client keeps its side open after its close frame', (up) => [up, close(1000)], { url: '/quick/er', quiet: 450 });
row('the client keeps its side open after an error', (up) => [up, frame(3)], { url: '/quick/er', quiet: 450 });
for (const code of [1000, 1002, 1003, 1004, 1005, 1006, 1007, 1010, 1011, 1012, 1014, 1015, 1016, 2999, 3000, 4999, 5000])
  row(`close ${code}`, (up) => [up, close(code, code % 2 ? 'r' : '')]);
row('an empty close frame', (up) => [up, frame(8)]);
row('60 pings', (up) => [up, pings(60), pings(60)]);
row('61 pings', (up) => [up, pings(61)]);
row('100 pings', (up) => [up, all(pings(100), text('=a'), close(3000, 'z'))]);
row('pings and messages', (up) => [up, all(pings(30), text('=a'), pings(30), text('~b'))]);
row('1 MiB', (up) => [up, text('x'.repeat(2 ** 20)), text('=a')], { quiet: 100 });
row('1 MiB and one byte in two frames', (up) => [up, all(frame(1, 'x'.repeat(2 ** 20), { fin: false }), frame(0, 'x'))], { quiet: 100 });
row('16,384 fragments', (up) => [up, all(frame(2, 'x', { fin: false }), ...Array.from({ length: 16382 }, () => frame(0, 'x', { fin: false })), frame(0, 'x'))], { quiet: 100 });
row('16,385 fragments', (up) => [up, all(frame(2, 'x', { fin: false }), ...Array.from({ length: 16384 }, () => frame(0, 'x', { fin: false })))], { quiet: 100 });

const PLAIN = (method, more = '') => `${method} /x HTTP/1.1\r\nHost: h\r\n${more}\r\n`;
for (const port of ['any', 'own']) {
  row(`${port} port: no upgrade`, () => [PLAIN('GET'), PLAIN('GET'), PLAIN('HEAD'), all(PLAIN('POST', 'Content-Length: 3\r\n'), 'abc', PLAIN('GET'))], { port });
  row(`${port} port: a request, then an upgrade`, (up) => [PLAIN('GET'), all(up, text('=a'))], { port });
  row(`${port} port: bytes that are no HTTP`, () => ['nonsense\r\n\r\n'], { port });
}

const big = (n) => text(JSON.stringify({ event: 'big', data: n }));
row('replies nobody reads stop the reading', (up) => [up, pause, big(8 * 2 ** 20), big(1), all(big(2), big(3)), resume, big(4)], { url: '/flow', quiet: 150 });
row('replies nobody reads, all in one packet', (up) => [up, pause, all(big(8 * 2 ** 20), big(1), big(2)), big(3), resume], { url: '/flow', quiet: 150 });
row('a paused client that closes', (up) => [up, pause, all(big(8 * 2 ** 20)), all(big(1), close(3003, 'bye')), resume], { url: '/flow', quiet: 150 });
// A reset fails both the read and the write that wait for the client, and what is handled of
// the messages behind depends on which one libuv sees first. Where the write fails, its
// callback lets the reading go on, so what was read is handled; where the read fails, the
// socket is destroyed first, and nothing is.
//   Linux: the read (epoll tells both at once, and libuv reads first). Node 22.24.0, 24.24.0
//   and 26.15.0, 200 times each row, idle and under load: 2,400 of 2,400.
//   macOS: a race in Node (kqueue tells them one by one). The same three, 200 times each row
//   on a busy machine: the write 1,155 times, the read 45 times, all of them on Node 22; on a
//   calm one, a plain socket in the same state: the read once in 3,600.
// Ours goes by the order in which the system reports them, too. A server that gets no time
// until the reset is there reads the messages with it, and then fails to write, on Linux as
// well; the row's second, slower run is for that.
// The code of a close frame that was read but not handled: up to Node 24 `resume()` empties a
// destroyed socket, and it is lost; Node 26 leaves it to ws, and so do we.
const RESET = { url: '/flow', quiet: 150 };
const resets = (writeFails, readFails, readFailsUpTo24 = readFails) => {
  const writes = process.platform === 'linux' ? [] : [writeFails];
  return { ...RESET, accepts: { node: [...writes, RESUMES_ONLY_OPEN ? readFails : readFailsUpTo24], ours: [...writes, readFails] } };
};
const FIRST = 'big 8388608';
row('a paused client that resets', (up) => [up, pause, big(8 * 2 ** 20), all(big(1), close(3003, 'bye')), RST],
  resets([FIRST, 'big 1', 'close 3003 "bye"'], [FIRST, 'close 3003 "bye"'], [FIRST, 'close 1006 ""']));
row('a paused client that resets, two messages', (up) => [up, pause, big(8 * 2 ** 20), all(big(1), big(2)), RST],
  resets([FIRST, 'big 1', 'big 2', 'close 1006 ""'], [FIRST, 'close 1006 ""']));
// Nobody waits to read once 64 KiB are read ahead: the write fails, on every system.
row('a paused client that resets, more than is read ahead', (up) => [up, pause, big(8 * 2 ** 20), all(big(1), text('x'.repeat(100_000))), RST], RESET);

// ---- all of it ------------------------------------------------------------------------------------

await run(handshakes, 32);
await run(streams, 32);
await run(rows, 8);

// More than `maxSendBufferSize` for a client that does not read: the bytes the system took
// of the first reply do not count less, but how much it takes differs by a few MiB.
{
  const id = newId();
  const steps = [head(`/flow?id=${id}`), pause, all(...Array.from({ length: 160 }, () => big(2 ** 20 - 100)))];
  const seen = [];
  for (const side of [theirs, ours]) {
    await talk(side, 'shared', id, steps, 300);
    const [warning = ''] = await side.warnings();
    const queued = +/with (\d+) bytes/.exec(warning)?.[1];
    const lines = await side.log(id);
    const handled = lines.filter((line) => line.startsWith('big ')).length;
    const near = [queued / 2 ** 20, handled].map((n) => Math.abs(n - 128) < 8);
    seen.push([lines.filter((line) => !line.startsWith('big ')), warning.replace(/\d+ bytes/, 'N bytes'), near]);
  }
  compare('more than 128 MiB for a client that does not read', ...seen);
}

/** Connects clients, one after the other, and gives their sockets. */
async function connect(side, list) {
  const sockets = [];
  for (const [url, id] of list) {
    const socket = await dial(side.ports.shared);
    socket.got = '';
    socket.on('data', (data) => { socket.got += data.toString('latin1'); });
    socket.on('end', () => { socket.got += '<FIN>'; });
    socket.write(head(`${url}?id=${id}`));
    while (!socket.got) await sleep(2);
    sockets.push(socket);
  }
  return sockets;
}
const lines = async (side, list) => (await side.log('all')).filter((line) => list.some(([, id]) => line.startsWith(`${id} `)));
{
  // Several clients: a broadcast, then all of them cut off in one turn.
  const list = Array.from({ length: 5 }, () => ['/ws', newId()]);
  const seen = [];
  for (const side of [theirs, ours]) {
    const sockets = await connect(side, list);
    sockets[2].write(text('!all to everyone'));
    await sleep(100);
    sockets[1].write(all(text('!cut all'), text('=a')));
    await sleep(150);
    seen.push([sockets.map((socket) => socket.got), await lines(side, list)]);
  }
  compare('several clients cut off in one turn', ...seen);
}
{
  // The connections are reset while the server takes them: it lives on, and keeps none.
  for (const pieces of [(up) => [up], (up) => [all(up, text('=a'))], (up) => [all(GET_BIG, up)], (up) => [up.slice(0, -2), up.slice(-2)]]) {
    await Promise.all(Array.from({ length: 40 }, async (_, i) => {
      const socket = await dial(ours.ports.shared);
      for (const piece of pieces(head('/?id=reset'))) { socket.write(piece); if (i % 2) await new Promise(setImmediate); }
      if (i % 3) await sleep(i % 3);
      socket.resetAndDestroy();
    }));
  }
  let left;
  for (let i = 0; i < 400; i++) {
    const reset = (await ours.log('all')).filter((line) => line.startsWith('reset '));
    left = reset.filter((line) => line.includes(' connect ')).length - reset.filter((line) => line.includes(' close 1006 ')).length;
    if (left === 0) break;
    await sleep(5);
  }
  compare('connections reset during the upgrade', 0, left);
}
{
  // The application closes: every client is cut off, the last one first; who comes then
  // gets 503. A request on its way and an idle connection do not keep the ports open.
  const list = ['/ws', '/', '/ws', '/small'].map((url) => [url, newId()]);
  const seen = [];
  for (const side of [theirs, ours]) {
    const sockets = await connect(side, list);
    await side.close();
    await sleep(100);
    const late = await talk(side, 'shared', '', [head('/ws'), all(Q, head('/ws', { Upgrade: 'x' }))], 40);
    const pipelined = await talk(side, 'shared', '', [all(Q, head('/ws'), text('=a'))], 40);
    seen.push([sockets.map((socket) => socket.got), await lines(side, list), late, pipelined]);
  }
  compare('the application closes', ...seen);
}

process.stdout.write(JSON.stringify({ node: process.version, ws: version, ran, wrong }), () => process.exit(0));
