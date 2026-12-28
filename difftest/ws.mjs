#!/usr/bin/env node
// WebSocket gateways over TCP, real Nest against the nest-ultrafast binary: exact bytes go
// to the gateways of the `ws-*` apps and of sample 16 (ws-rows.mjs), and a transcript of
// what came back is compared, step by step:
//   - the heads of answers, byte for byte, and their bodies;
//   - every frame: FIN, the reserved bits, the opcode, a mask, the payload (a long one by its
//     length and hash), in the order in which one client got them;
//   - whether the server ended the connection with FIN or with RST;
//   - what the server printed in the meantime, its own lines and Nest's, in order.
// A close frame is a frame: its code and reason are compared.
//
//   node difftest/ws.mjs                    # every app, engine mode
//   node difftest/ws.mjs ws-paths           # one app
//   node difftest/ws.mjs --native           # the apps built with `build --native`
//   node difftest/ws.mjs --only=packet      # the rows whose name contains the text
//   node difftest/ws.mjs --show             # also print every transcript of Node's
//   node difftest/ws.mjs --save=<file>      # write them to a file (to compare two versions)
//   node difftest/ws.mjs --oracle-only      # real Nest against real Nest, builds no binary
//   node difftest/ws.mjs --repeat=10        # the second side ten times
//   node difftest/ws.mjs --controls         # the harness against itself, see below
//
// Normalized is only what differs between two runs of one server: the value of `Date` (that
// there is one is compared), pid, time and ` +<n>ms` of a log line, and V8's stack frames
// (docs/difftest.md, as in logs.mjs). What Express answers goes through the binary's HTTP
// server and is compared as in wire.mjs: header names without their case, no `Date`,
// `Connection: keep-alive` and `Keep-Alive`; of the 426 of a gateway's own port only the last
// two are taken out. Both sides listen on the same ports, one after
// the other.
//
// Waiting. A step is over when the server is quiet, and quiet is not a time: the machine may
// give a server none. After the bytes of a step another client is answered, so the server
// has read them and its timers run; then the row's longest timer and QUIET pass, and one
// more client is answered. Anything that arrives or is printed in between starts the wait
// again. Both streams of the server go to one file, which has a line once it was printed.
//
// `--controls` puts a proxy between the harness and real Nest that breaks one thing: frames
// swapped, another close code, a `Date`, a close frame at shutdown, messages handed over one
// at a time, ... Each must turn the rows it names red and leave the others it names green. A
// proxy that changes nothing must leave all of them green.

import { spawn } from 'node:child_process';
import { createHash } from 'node:crypto';
import fs from 'node:fs';
import net from 'node:net';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { buildOracle, run } from './lib.mjs';
import { CONTROLS, proxy } from './ws-controls.mjs';
import { ROWS } from './ws-rows.mjs';
import { splitFrames } from './ws-wire.mjs';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
/** `ports`: those written in the app's gateways. Such an app runs once at a time. */
const APPS = [
  { app: 'sample-16-gateways-ws', ports: [18080] },
  { app: 'ws-paths', ports: [18081, 18082] },
  { app: 'ws-pipeline', ports: [] },
  { app: 'ws-logger', ports: [] },
  { app: 'ws-shutdown', ports: [18083] },
  // Its log numbers the clients of a server, so which rows a server had before must not depend
  // on which of several is free first.
  { app: 'ws-forms', ports: [], servers: 1 },
];
const QUIET = 100;
/** Servers of one app at a time, where its ports allow it. The rows of one server run one by one. */
const SERVERS = 4;
/** Longer than any row may take to get where it waits for. */
const PATIENCE = 60_000;
const NODE = Number(process.versions.node.split('.')[0]);

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

function canConnect(port) {
  return new Promise((resolve) => {
    const socket = net.connect(port, '127.0.0.1');
    socket.once('connect', () => { socket.destroy(); resolve(true); });
    socket.once('error', () => resolve(false));
  });
}

function freePort() {
  return new Promise((resolve, reject) => {
    const server = net.createServer();
    server.once('error', reject);
    server.listen(0, '127.0.0.1', () => {
      const { port } = server.address();
      server.close(() => resolve(port));
    });
  });
}

async function until(done, what) {
  const deadline = Date.now() + PATIENCE;
  while (!(await done())) {
    if (Date.now() > deadline) throw new Error(`waited ${PATIENCE / 1000} s for ${what}`);
    await sleep(5);
  }
}

// ---- One server.

const temporary = fs.mkdtempSync(path.join(os.tmpdir(), 'nest-ultrafast-ws-'));
let started = 0;
const running = new Set();

/**
 * Starts `side` in `appDir` on `port`. `at` maps a port of the application to the one the
 * harness connects to, which is the control's proxy if there is one.
 */
async function launch(side, appDir, port, ownPorts) {
  for (const own of ownPorts) await until(async () => !(await canConnect(own)), `port ${own}, which another program has`);
  const file = path.join(temporary, `${started++}.log`);
  // Appending, so that both streams write behind each other.
  const out = fs.openSync(file, 'a');
  const child = spawn(side.command, side.args, { cwd: appDir, env: { ...process.env, PORT: String(port), NO_COLOR: '1' }, stdio: ['ignore', out, out] });
  fs.closeSync(out);
  running.add(child);
  const server = { child, file, port, at: new Map(), proxies: [], ended: null };
  server.exit = new Promise((resolve) => child.once('exit', (code, signal) => {
    running.delete(child);
    server.ended = signal ?? `exit ${code}`;
    resolve();
  }));
  for (const real of [port, ...ownPorts]) {
    if (!side.control) continue;
    const between = await proxy(real, side.control);
    server.proxies.push(between);
    server.at.set(real, between.port);
  }
  return server;
}

async function listening(server) {
  await until(async () => server.ended !== null || (await canConnect(server.port)), `the application on port ${server.port}`);
  if (server.ended !== null) throw new Error(`the server ended (${server.ended}) before it listened:\n${printed(server)}`);
}

async function stop(server) {
  if (server.ended === null) server.child.kill('SIGKILL');
  await server.exit;
  for (const between of server.proxies) between.close();
  fs.rmSync(server.file, { force: true });
}

const printed = (server, from = 0) => fs.readFileSync(server.file).subarray(from).toString();
const printedSize = (server) => fs.statSync(server.file).size;

const LEVELS = 'VERBOSE|DEBUG|LOG|WARN|ERROR|FATAL';
const NEST_LINE = new RegExp(`^\\[Nest\\] \\d+  - .*?\\s(${LEVELS}) `);
const BINARY_LINE = new RegExp(`^nest-ultrafast: (${LEVELS}) (?=\\[)`);
/** What Nest prints while it starts and the binary does not (docs/diagnostics.md#known-differences). */
const STARTUP_LINE = /^LOG \[(NestFactory|InstanceLoader|RoutesResolver|RouterExplorer|WebSocketsController|NestApplication)\] /;

/** The lines of `text` as they are compared. */
function lines(text, side) {
  const all = text
    .split('\n')
    .map((line) => line.replace(NEST_LINE, '$1 ').replace(BINARY_LINE, '$1 ').replace(/ \+\d+ms$/, ' +<n>ms'))
    .join('\n')
    .replace(/(?:\n {4}at [^\n]*)+/g, (frames) => (frames.endsWith(' {') ? ' {' : ''));
  // Node 22 prints a property whose key is a symbol as `[Symbol(x)]: 1`, later ones and the
  // binary as `Symbol(x): 1`.
  const same = side.node && NODE < 24 ? all.replace(/^( +)\[(Symbol\([^\n]*?\))\]: /gm, '$1$2: ') : all;
  const kept = same.split('\n').filter((line) => line !== '');
  return side.control?.log ? side.control.log(kept) : kept;
}

/** What was printed before the first row; `binary`: the other side is one. */
function startupLines(server, side, binary) {
  return lines(printed(server), side).filter((line) => !binary || !(STARTUP_LINE.test(line) || line.startsWith('nest-ultrafast: ')));
}

// ---- One client.

const HTTP = Buffer.from('HTTP/');

/** Records what the server sends to one connection. */
class Client {
  constructor(server, on) {
    this.bytes = Buffer.alloc(0);
    this.size = 0;
    this.switched = false;
    this.events = [];
    this.over = false;
    this.socket = net.connect({ port: server.at.get(on) ?? on, host: '127.0.0.1', allowHalfOpen: true });
    this.socket.setNoDelay();
    this.socket.on('data', (chunk) => { this.bytes = this.bytes.length > 0 ? Buffer.concat([this.bytes, chunk]) : chunk; this.size += chunk.length; });
    this.socket.on('end', () => this.end('<FIN>'));
    this.socket.on('error', (error) => this.end(error.code === 'ECONNRESET' ? '<RST>' : `<${error.code}>`));
  }

  /** The server's end of the connection, once: what comes after it depends on who writes. */
  end(how) {
    if (this.over) return;
    this.over = true;
    this.decode();
    this.events.push(how);
    this.size += 1;
  }

  send(bytes) {
    if (typeof bytes === 'string') this.noBodies = bytes.startsWith('HEAD ');
    if (bytes !== undefined && this.socket.writable) this.socket.write(bytes);
  }

  /** Turns the bytes that are complete into events. */
  decode() {
    while (this.bytes.length > 0) {
      // An answer written into the frames: no frame of a server begins like that.
      if (this.switched && !this.bytes.subarray(0, 5).equals(HTTP)) {
        const { frames, rest } = splitFrames(this.bytes);
        const answer = frames.findIndex(({ bytes }) => bytes.subarray(0, 5).equals(HTTP));
        const complete = answer < 0 ? frames : frames.slice(0, answer);
        this.events.push(...complete.map(describe));
        this.bytes = answer < 0 ? rest : this.bytes.subarray(complete.reduce((sum, { bytes }) => sum + bytes.length, 0));
        if (answer < 0) return;
        continue;
      }
      const text = this.bytes.toString('latin1');
      const end = text.indexOf('\r\n\r\n');
      if (end < 0) return;
      const head = text.slice(0, end + 4);
      const length = this.noBodies ? 0 : Number(/\r\ncontent-length: (\d+)/i.exec(head)?.[1] ?? 0);
      if (head.startsWith('HTTP/1.1 101 ')) this.switched = true;
      if (this.bytes.length < head.length + length && !this.over) return;
      const body = this.bytes.subarray(head.length, head.length + length).toString();
      this.events.push(`${JSON.stringify(headOf(head))}${length > 0 ? ` ${JSON.stringify(body)}` : ''}`);
      this.bytes = this.bytes.subarray(head.length + length);
    }
  }

  /** What came since the last call. */
  take() {
    this.decode();
    return runs(this.events.splice(0));
  }

  /** What is left of a frame or a head that never ended: how much of it came is the kernel's choice. */
  rest() {
    if (this.bytes.length === 0) return [];
    if (!this.switched) return [`unfinished: ${JSON.stringify(this.bytes.toString('latin1'))}`];
    return [`unfinished: a frame that begins with ${this.bytes.subarray(0, 2).toString('hex')}`];
  }
}

/** The same event more than three times in a row is written once. */
function runs(events) {
  const out = [];
  for (let at = 0; at < events.length; ) {
    let end = at;
    while (events[end] === events[at]) end += 1;
    if (end - at > 3) out.push(`${events[at]} (${end - at} times)`);
    else out.push(...events.slice(at, end));
    at = end;
  }
  return out;
}

function headOf(head) {
  // What a port of the gateways' own answers goes through the binary's HTTP server, too.
  if (/^HTTP\/1\.1 426 /.test(head)) head = head.replace(/\r\n(?:Connection: keep-alive|Keep-Alive: [^\r]*)/g, '');
  if (!/\r\nx-powered-by: express\r\n/i.test(head)) return head.replace(/(?<=\r\nDate: )[^\r]*/, '<date>');
  return head
    .replace(/(?<=\r\n)[A-Za-z-]+(?=: )/g, (name) => name.toLowerCase())
    .replace(/\r\n(date|keep-alive): [^\r]*/g, '')
    .replace(/\r\nconnection: keep-alive/g, '');
}

const OPCODES = { 0: 'continuation', 1: 'text', 2: 'binary', 8: 'close', 9: 'ping', 10: 'pong' };

function describe({ fin, rsv, opcode, masked, payload }) {
  const parts = [OPCODES[opcode] ?? `opcode ${opcode}`];
  if (!fin) parts.push('without FIN');
  if (rsv !== 0) parts.push(`RSV ${rsv.toString(2).padStart(3, '0')}`);
  if (masked) parts.push('masked');
  if (opcode === 8 && payload.length === 0) parts.push('without a code');
  else if (opcode === 8 && payload.length >= 2) parts.push(String(payload.readUInt16BE(0)), JSON.stringify(payload.toString('utf8', 2)));
  else if (payload.length > 300) parts.push(`${payload.length} bytes, sha256 ${createHash('sha256').update(payload).digest('hex').slice(0, 16)}`);
  else parts.push(opcode === 1 ? JSON.stringify(payload.toString()) : JSON.stringify(payload.toString('latin1')));
  return parts.join(' ');
}

// ---- Waiting for the server.

/** Once the server has answered a client that came later, or does not take one. */
function turn(server, on = server.port) {
  return new Promise((resolve) => {
    const socket = net.connect(server.at.get(on) ?? on, '127.0.0.1', () => socket.write('GET /turn HTTP/1.1\r\nHost: h\r\nConnection: close\r\n\r\n'));
    socket.setTimeout(PATIENCE, () => socket.destroy());
    socket.resume();
    socket.on('error', () => {});
    socket.on('close', resolve);
  });
}

/** See "Waiting" at the top. `wait`: the longest timer that runs. */
async function settle(server, clients, wait = 0, on = server.port) {
  const activity = () => [...clients.values()].reduce((sum, client) => sum + client.size, printedSize(server));
  await turn(server, on);
  await sleep(wait);
  for (let before = -1; before !== activity(); ) {
    before = activity();
    await sleep(QUIET);
    await turn(server, on);
    // What this process has received and not yet handled.
    for (let i = 0; i < 3; i++) await new Promise((resolve) => setImmediate(resolve));
  }
}

/** Node's own WebSocket: another reader of the same frames. */
async function browse(server, on, { websocket: texts, path: target = '/' }) {
  const seen = [];
  const socket = new WebSocket(`ws://127.0.0.1:${server.at.get(on) ?? on}${target}`);
  const size = { size: 0 };
  const note = (text) => { seen.push(text); size.size += 1; };
  const closed = new Promise((resolve) => {
    socket.onopen = () => note('open');
    socket.onmessage = ({ data }) => note(`message ${JSON.stringify(data)}`);
    socket.onerror = () => note('error');
    socket.onclose = ({ code, reason, wasClean }) => { note(`close ${code} ${JSON.stringify(reason)} ${wasClean ? 'clean' : 'not clean'}`); resolve(); };
  });
  const clients = new Map([['websocket', size]]);
  await settle(server, clients);
  for (const text of texts) {
    socket.send(text);
    await settle(server, clients);
  }
  socket.close(1000, 'done');
  await closed;
  await settle(server, clients);
  return seen;
}

// ---- One row.

const asStep = (step) => (typeof step === 'string' || Buffer.isBuffer(step) ? { from: 'a', send: step } : (step.send !== undefined || step.end !== undefined) ? { from: 'a', ...step } : step);

/** The transcript of a row: per step what each client got and what was printed. */
async function transcribe(server, row, side) {
  const clients = new Map();
  const steps = [];
  let from = row.fresh ? 0 : printedSize(server);
  const log = () => {
    const to = printedSize(server);
    const text = printed(server, from).slice(0);
    from = to;
    return lines(text, side);
  };
  const waitsFor = (what) => until(() => server.ended !== null || printed(server).includes(`${what}\n`), `the line \`${what}\` of the server`);
  // Until the application listens, its gateway on a port of its own is asked.
  let on = server.port;
  const main = row.on === undefined || row.on === 'app' ? server.port : row.on;
  if (row.fresh) on = row.steps.find((step) => typeof step.on === 'number')?.on ?? on;
  for (const step of row.steps.map(asStep)) {
    const seen = {};
    if (step.websocket) {
      seen.websocket = await browse(server, main, step);
    } else if (step.line) {
      await waitsFor(step.line);
    } else if (step.listening) {
      await listening(server);
      on = server.port;
    } else if (step.signal) {
      server.child.kill(step.signal);
    } else if (step.exit) {
      await Promise.race([server.exit, sleep(step.within ?? PATIENCE)]);
      seen.server = [server.ended ?? 'still runs'];
      if (server.ended !== null) await until(() => [...clients.values()].every((client) => client.over || client.socket.isPaused()), 'the ends of the connections');
    } else {
      if (step.from && !clients.has(step.from)) {
        const client = new Client(server, step.on === undefined ? main : step.on);
        clients.set(step.from, client);
      }
      const client = clients.get(step.from ?? step.stop ?? step.read ?? step.leave);
      if (step.from) {
        client.send(step.send);
        if (step.end === 'FIN') client.socket.end();
        if (step.end === 'RST') {
          client.over = true;
          client.socket.resetAndDestroy();
        }
      }
      if (step.stop) client.socket.pause();
      if (step.read) client.socket.resume();
      if (step.leave) {
        client.over = true;
        client.socket.destroy();
      }
      if (step.hasty) await turn(server, on);
      else await settle(server, clients, step.wait ?? row.wait, on);
    }
    for (const [name, client] of clients) {
      const events = client.take();
      if (events.length > 0) seen[name] = events;
    }
    // Between the lines of slow hooks, when a line comes is the machine's choice.
    if (!row.fresh) {
      const text = log();
      if (text.length > 0) seen.log = text;
    }
    steps.push(seen);
  }
  const end = {};
  for (const [name, client] of clients) {
    const rest = client.rest();
    if (rest.length > 0) end[name] = rest;
    client.socket.destroy();
    // One by one: which of two that leave at once the server sees first is the kernel's choice.
    if (server.ended === null) await settle(server, new Map(), 0, on);
  }
  if (server.ended !== null && !row.fresh) end.server = [`the server ended: ${server.ended}`];
  const text = log();
  if (text.length > 0) end.log = text;
  return [...steps, end];
}

// ---- One side of one app.

/** `{ startup, rows }` of `side`: transcripts by row name. */
async function observe(side, { app, ports }, rows, listen, binary) {
  const appDir = path.join(root, 'difftest', 'apps', app);
  let noPort = 0;
  const queue = [...rows].sort((a, b) => Number(b.slow ?? false) - Number(a.slow ?? false));
  const result = { startup: null, rows: new Map() };
  const work = async (port) => {
    let server = null;
    const fresh = async () => {
      server = await launch(side, appDir, port, ports);
      await listening(server);
      await settle(server, new Map());
      return startupLines(server, side, binary);
    };
    try {
      if (rows.some((row) => !row.fresh) || result.startup === null) {
        result.startup ??= [];
        result.startup = await fresh();
      }
      while (queue.length > 0) {
        const row = queue.shift();
        if (row.fresh || server === null || server.ended !== null) {
          if (server) await stop(server);
          server = null;
          if (row.fresh) server = await launch(side, appDir, port, ports);
          else await fresh();
        }
        let transcript;
        try {
          transcript = await transcribe(server, row, side);
        } catch (error) {
          transcript = [{ harness: [error.message] }];
        }
        if (row.fresh) {
          await stop(server);
          server = null;
          const last = transcript.at(-1);
          if (binary && last.log) last.log = last.log.filter((line) => !STARTUP_LINE.test(line) && !line.startsWith('nest-ultrafast: '));
        }
        // The machine had no port left for a client (another program's connections in
        // TIME_WAIT, 15 to 60 s): that says nothing about the server.
        if (JSON.stringify(transcript).includes('<EADDRNOTAVAIL>') && (noPort += 1) <= 20) {
          if (server) await stop(server);
          server = null;
          await sleep(15_000);
          queue.unshift(row);
          continue;
        }
        result.rows.set(row.name, transcript);
      }
    } finally {
      if (server) await stop(server);
    }
  };
  await Promise.all(listen.map(work));
  return result;
}

const visible = (transcript) => transcript.map((seen, i) => {
  const parts = Object.entries(seen).flatMap(([who, events]) => events.map((event) => `         ${who}: ${event}`));
  return [`       ${i === transcript.length - 1 ? 'left' : i + 1}`, ...parts].join('\n');
}).join('\n');

/** The rows of `app` that `keep` takes. */
const rowsOf = (app, keep = () => true) => Object.values(ROWS[app]).flat().filter((row) => (row.node ?? 0) <= NODE && keep(row));

for (const [app, groups] of Object.entries(ROWS)) {
  const names = Object.values(groups).flat().map(({ name }) => name);
  const twice = names.find((name, i) => names.indexOf(name) !== i);
  if (twice) throw new Error(`${app} has two rows \`${twice}\``);
}

/**
 * A row with requests in front of the upgrade (`pipelined`) against the binary: Node gives
 * the socket to ws while it still owes their answers, which then come behind the 101 or, if
 * the connection ends, never. The binary answers in order (docs/diagnostics.md, known
 * differences). Everything but those answers is compared, in the order in which it came.
 */
function withoutOwed(transcript) {
  const all = {};
  for (const [who, event] of transcript.flatMap((seen) => Object.entries(seen).flatMap(([name, events]) => events.map((e) => [name, e])))) {
    if (!event.startsWith('"HTTP/1.1 200 ')) (all[who] ??= []).push(event);
  }
  return [all];
}

const listenOn = ({ ports, servers = ports.length > 0 ? 1 : SERVERS }, rows) => Promise.all(Array.from({ length: Math.min(servers, rows.length) }, freePort));

const oracle = { name: 'nest', node: true, command: process.execPath, args: ['dist/main.js'] };

/** Runs both sides; the names of the rows that differ. */
async function compare(entry, rows, other, { report = true, show = false, save, repeat = 1 } = {}) {
  const ports = await listenOn(entry, rows);
  const binary = !other.node;
  const nest = await observe(oracle, entry, rows, ports, binary);
  if (save) fs.appendFileSync(save, `## ${entry.app}\n### startup\n${nest.startup.join('\n')}\n${rows.map((row) => `### ${row.name}\n${visible(nest.rows.get(row.name))}`).join('\n')}\n`);
  const red = new Set();
  for (let i = 0; i < repeat; i++) {
    const ours = await observe(other, entry, rows, ports, binary);
    const differ = [];
    if (JSON.stringify(nest.startup) !== JSON.stringify(ours.startup)) differ.push(['startup', nest.startup.join('\n'), ours.startup.join('\n')]);
    else if (show) console.log(`ok   startup\n${nest.startup.join('\n')}`);
    for (const { name, pipelined } of rows) {
      const [theirs, own] = [nest, ours].map((side) => (binary && pipelined ? withoutOwed(side.rows.get(name)) : side.rows.get(name)));
      // A row that did not get where it waits for is red, also when neither side did.
      if ([theirs, own].some((seen) => seen[0].harness) || JSON.stringify(theirs) !== JSON.stringify(own)) differ.push([name, visible(theirs), visible(own)]);
      else if (show) console.log(`ok   ${name}\n${visible(theirs)}`);
    }
    for (const [name, theirs, own] of differ) {
      red.add(name);
      if (report) console.log(`FAIL ${name}\n     nest:\n${theirs}\n     ${other.name}:\n${own}`);
    }
    if (report) console.log(`${entry.app}: ${rows.length + 1 - differ.length}/${rows.length + 1} matched (${other.name}${repeat > 1 ? `, run ${i + 1}` : ''})`);
  }
  return red;
}

/** Every control against the rows it names. */
async function controls(entries) {
  let failed = 0;
  for (const control of CONTROLS) {
    const entry = entries.find(({ app }) => app === control.app);
    if (!entry) continue;
    const names = [...control.red, ...(typeof control.green === 'function' ? [] : control.green)];
    const rows = rowsOf(entry.app, (row) => names.includes(row.name) || (typeof control.green === 'function' && control.green(row)));
    const missing = names.filter((name) => !rows.some((row) => row.name === name));
    if (missing.length > 0) throw new Error(`the control \`${control.name}\` names rows that are not there: ${missing.join('; ')}`);
    const red = await compare(entry, rows, { ...oracle, name: control.name, control }, { report: false });
    const wrong = [...control.red.filter((name) => !red.has(name)).map((name) => `not red: ${name}`), ...[...red].filter((name) => !control.red.includes(name)).map((name) => `red: ${name}`)];
    if (wrong.length > 0) failed += 1;
    console.log(`${wrong.length === 0 ? 'ok  ' : 'FAIL'} control, ${control.name}: ${red.size} of ${rows.length} rows red${wrong.length > 0 ? ` (${wrong.join('; ')})` : ''}`);
  }
  return failed;
}

async function main() {
  const args = process.argv.slice(2);
  const value = (name) => args.find((arg) => arg.startsWith(`--${name}=`))?.slice(name.length + 3);
  const flags = ['--native', '--oracle-only', '--show', '--controls'];
  const unknown = args.find((arg) => arg.startsWith('--') && !flags.includes(arg) && !/^--(only|save|repeat)=/.test(arg));
  if (unknown) throw new Error(`${unknown} is no option of ws.mjs`);
  const named = args.filter((arg) => !arg.startsWith('--'));
  const wrong = named.find((name) => !APPS.some(({ app }) => app === name));
  if (wrong) throw new Error(`${wrong} is no app of ws.mjs`);
  const entries = APPS.filter(({ app }) => named.length === 0 || named.includes(app));
  const only = value('only');
  const native = args.includes('--native');
  const oracleOnly = args.includes('--oracle-only') || args.includes('--controls');
  const save = value('save');
  if (save) fs.writeFileSync(save, '');
  for (const { app } of entries) buildOracle(path.join(root, 'difftest', 'apps', app));
  if (args.includes('--controls')) {
    process.exitCode = (await controls(entries)) > 0 ? 1 : 0;
    return;
  }
  if (!native && !oracleOnly) run('cargo', ['build', '-q', '--release', '-p', 'nest-ultrafast-engine'], root, 'engine build');
  let failed = 0;
  for (const entry of entries) {
    const rows = rowsOf(entry.app, (row) => !only || row.name.includes(only));
    if (rows.length === 0) continue;
    const appDir = path.join(root, 'difftest', 'apps', entry.app);
    if (!oracleOnly) run('cargo', ['run', '-q', '-p', 'nest-ultrafast-cli', '--', 'build', ...(native ? ['--native'] : []), '--app', appDir], root, 'nest-ultrafast build');
    const other = oracleOnly ? { ...oracle, name: 'nest again' } : { name: `nest-ultrafast, ${native ? 'native' : 'engine'}`, command: path.join(appDir, 'dist', 'app'), args: [] };
    failed += (await compare(entry, rows, other, { show: args.includes('--show'), save, repeat: Number(value('repeat') ?? 1) })).size;
    const left = rowsOf(entry.app).length === Object.values(ROWS[entry.app]).flat().length ? [] : Object.values(ROWS[entry.app]).flat().filter((row) => (row.node ?? 0) > NODE);
    for (const row of left) console.log(`left out under Node.js ${NODE}: ${row.name} (a known difference, compared from ${row.node})`);
  }
  process.exitCode = failed > 0 ? 1 : 0;
}

for (const signal of ['SIGINT', 'SIGTERM']) process.once(signal, () => process.exit(130));
process.on('exit', () => {
  for (const child of running) child.kill('SIGKILL');
  fs.rmSync(temporary, { recursive: true, force: true });
});

main().catch((error) => {
  console.error(error.stack);
  process.exitCode = 2;
}).finally(() => process.exit());
