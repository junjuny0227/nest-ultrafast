#!/usr/bin/env node
// Gateways on Socket.IO, Nest's default adapter, real Nest against the nest-ultrafast binary:
// clients of three kinds talk to the gateways of sample 02 and of the `io-*` apps
// (io-rows.mjs), and a transcript of what each of them got is compared, step by step, with
// what the server printed in the meantime:
//   - `ws`: a raw WebSocket. Every message of engine.io it gets is one line, in order; the
//     messages of one step are sent in one write, so the server reads them in one turn;
//   - `polling`: requests of a client that never upgrades, its packets one by one;
//   - `real`: socket.io-client itself, its events, acknowledgements and reasons;
//   - `http`: one request, the answer's head and body.
//
//   node difftest/io.mjs                    # every app, engine mode
//   node difftest/io.mjs io-chat            # one app
//   node difftest/io.mjs --native           # the apps built with `build --native`
//   node difftest/io.mjs --only=room        # the rows whose name contains the text
//   node difftest/io.mjs --show             # also print every transcript of Node's
//   node difftest/io.mjs --oracle-only      # real Nest against real Nest, builds no binary
//   node difftest/io.mjs --repeat=10        # the second side ten times
//   node difftest/io.mjs --shake            # a random pause in front of each row, so that the
//                                           # servers take other rows on each side
//   node difftest/io.mjs --controls         # the harness against itself, see below
//
// The protocol itself, byte for byte, is compared where the runtime is tested alone
// (crates/nest-ultrafast-runtime/tests/socketio.rs). Here it is Nest and the application.
// Normalized are the ids of sessions and sockets (each by the client it belongs to), the
// value of `Date`, and the log as in ws.mjs. Heartbeats are answered and not written down.
// How a step waits until the server is quiet: gateway-server.mjs.
//
// `--controls` runs real Nest against itself with one thing changed in a copy of the
// application's compiled code: an acknowledgement lost, a room not left, an exception that
// another client gets, two emits swapped, ... The rows named must turn red, the others stay
// green.

import { createHash } from 'node:crypto';
import fs from 'node:fs';
import http from 'node:http';
import net from 'node:net';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { io as connect } from 'socket.io-client';
import { NODE, PATIENCE, freePort, isStartupLine, launch, lines, listening, printed, printedSize, runs, settle, sleep, startupLines, stop, turn, until, visible } from './gateway-server.mjs';
import { CONTROLS, ROWS } from './io-rows.mjs';
import { buildOracle, run } from './lib.mjs';
import { frame } from './ws-rows.mjs';
import { splitFrames } from './ws-wire.mjs';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
/** `ports`: those written in the app's gateways. Such an app runs once at a time. */
const APPS = [
  { app: 'sample-02-gateways', ports: [] },
  // What the news gateway published last greets every later client of a server.
  { app: 'io-chat', ports: [], servers: 1 },
  { app: 'io-pipeline', ports: [] },
  { app: 'io-forms', ports: [] },
  { app: 'io-more', ports: [] },
  { app: 'io-paths', ports: [18084] },
  { app: 'io-shutdown', ports: [18085] },
  { app: 'io-shutdown-force', ports: [18086] },
];
const SERVERS = 4;

// ---- The ids of a row.

/** Writes `<name>` for each id a client was given, wherever it turns up. */
class Ids {
  known = new Map();

  learn(id, name) {
    if (!/^[\w-]{20}$/.test(id)) throw new Error(`\`${id}\` is no id of engine.io`);
    this.known.set(id, `<${name}>`);
  }

  hide(text) {
    for (const [id, name] of this.known) text = text.replaceAll(id, name);
    return text;
  }
}

/** One message of engine.io as it is compared; learns the ids in it. */
function describe(ids, name, data) {
  if (Buffer.isBuffer(data)) return `bytes ${data.toString('hex')}`;
  const opened = /^0(\{"sid":"([^"]*)".*)$/.exec(data);
  if (opened) ids.learn(opened[2], `${name}: session`);
  const joined = /^40(?:(\/[^,]*),)?\{"sid":"([^"]*)"\}$/.exec(data);
  if (joined) ids.learn(joined[2], `${name}${joined[1] ?? ''}`);
  return data.length > 400 ? `${data.length} characters, sha256 ${createHash('sha256').update(data).digest('hex').slice(0, 16)}` : data;
}

const queryOf = (step, transport) => new URLSearchParams({ EIO: '4', transport, ...step.query }).toString();
const targetOf = (step) => `${step.path ?? '/socket.io'}/?`;
/** The packet that joins a namespace. */
const joinOf = ({ join, auth }) => `40${join === '/' ? '' : `${join},`}${auth === undefined ? '' : JSON.stringify(auth)}`;

// ---- The kinds of clients. `events`: what came since the last step; `size` grows with it.

class Events {
  events = [];
  size = 0;

  constructor(ids, name) {
    this.ids = ids;
    this.name = name;
  }

  note(text) {
    this.events.push(text);
    this.size += 1;
  }

  take() {
    // The answers to `POST`s come over another connection than the packets.
    const events = this.events.splice(0);
    const posts = events.filter((event) => event.startsWith('POST: '));
    return runs([...posts, ...events.filter((event) => !event.startsWith('POST: '))]).map((event) => this.ids.hide(event));
  }
}

/** What `ws` and `polling` have in common: the next id of an acknowledgement, the namespace. */
class Speaker extends Events {
  acks = 0;
  ready = Promise.withResolvers();

  /** The messages of a step: `emit: [event, ...args]`, with an id if it wants an answer. */
  messages(step) {
    const space = step.to ?? this.joined ?? '/';
    const prefix = space === '/' ? '' : `${space},`;
    const emit = (args) => {
      const ack = args.at(-1) === ACK;
      return `42${prefix}${ack ? this.acks++ : ''}${JSON.stringify(ack ? args.slice(0, -1) : args)}`;
    };
    if (step.emit) return [emit(step.emit)];
    if (step.emits) return step.emits.map(emit);
    if (step.send) return [step.send].flat();
    if (step.join) {
      this.joined = step.join;
      return [joinOf(step)];
    }
    return [];
  }

  packet(data) {
    if (data === '2') return this.write(['3']);
    this.note(describe(this.ids, this.name, data));
    if (typeof data === 'string' && data.startsWith('0{')) this.ready.resolve();
  }
}

/** The last argument of an `emit` that wants an acknowledgement. */
const ACK = 'ACK';

class Raw extends Speaker {
  constructor(ids, name, server, step, on) {
    super(ids, name);
    this.bytes = Buffer.alloc(0);
    this.socket = net.connect({ port: on, host: '127.0.0.1', allowHalfOpen: true });
    this.socket.setNoDelay();
    const headers = Object.entries(step.headers ?? {}).map(([key, value]) => `${key}: ${value}\r\n`);
    this.socket.write(`GET ${targetOf(step)}${queryOf(step, 'websocket')} HTTP/1.1\r\nHost: h\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n${headers.join('')}\r\n`);
    this.socket.on('data', (chunk) => this.read(chunk));
    this.socket.on('end', () => this.end('<FIN>'));
    this.socket.on('error', (error) => this.end(error.code === 'ECONNRESET' ? '<RST>' : `<${error.code}>`));
  }

  end(how) {
    if (this.over) return;
    this.over = true;
    this.note(how);
    this.ready.resolve();
    this.socket.end();
  }

  read(chunk) {
    this.bytes = Buffer.concat([this.bytes, chunk]);
    if (!this.switched) {
      const end = this.bytes.indexOf('\r\n\r\n');
      if (end < 0) return;
      const head = this.bytes.subarray(0, end + 4).toString('latin1');
      if (!head.startsWith('HTTP/1.1 101 ')) {
        this.note(JSON.stringify(this.bytes.toString().replace(/(?<=\r\nDate: )[^\r]*/, '<date>')));
        this.bytes = Buffer.alloc(0);
        this.ready.resolve();
        return;
      }
      this.switched = true;
      this.bytes = this.bytes.subarray(end + 4);
    }
    const { frames, rest } = splitFrames(this.bytes);
    this.bytes = rest;
    for (const { opcode, payload } of frames) {
      if (opcode === 1) this.packet(payload.toString());
      else if (opcode === 2) this.packet(payload);
      else if (opcode === 8) this.note(`close ${payload.length >= 2 ? payload.readUInt16BE(0) : 'without a code'}`);
      else this.note(`opcode ${opcode}`);
    }
  }

  write(messages) {
    if (this.socket.writable && !this.mute) this.socket.write(Buffer.concat(messages.map((message) => frame(Buffer.isBuffer(message) ? 2 : 1, message))));
  }

  leave() {
    this.over = true;
    this.socket.destroy();
  }
}

class Polling extends Speaker {
  agent = new http.Agent({ keepAlive: true, maxSockets: 2 });

  constructor(ids, name, server, step, on) {
    super(ids, name);
    this.on = on;
    this.target = `${targetOf(step)}${queryOf(step, 'polling')}`;
    this.headers = step.headers ?? {};
    this.poll();
  }

  request(method, body) {
    return new Promise((resolve) => {
      const request = http.request({ host: '127.0.0.1', port: this.on, agent: this.agent, method, path: this.target, headers: { ...this.headers, ...(body ? { 'content-type': 'text/plain;charset=UTF-8' } : {}) } }, (response) => {
        const chunks = [];
        response.on('data', (chunk) => chunks.push(chunk));
        response.on('error', () => resolve(null));
        response.on('end', () => resolve({ status: response.statusCode, body: Buffer.concat(chunks).toString() }));
      });
      request.on('error', () => resolve(null));
      request.end(body);
    });
  }

  async poll() {
    for (let first = true; !this.over; first = false) {
      const answer = await this.request('GET');
      if (this.over) return;
      if (answer?.status !== 200) {
        this.over = true;
        this.note(answer ? `${answer.status} ${answer.body}` : '<no answer>');
        this.ready.resolve();
        return;
      }
      for (const packet of answer.body.split('\x1e')) this.packet(packet.startsWith('b') ? Buffer.from(packet.slice(1), 'base64') : packet);
      const sid = first && /"sid":"([^"]*)"/.exec(answer.body)?.[1];
      if (sid) this.target += `&sid=${sid}`;
      if (answer.body === '1') this.over = true;
    }
  }

  async write(messages) {
    const body = messages.map((message) => (Buffer.isBuffer(message) ? `b${message.toString('base64')}` : message)).join('\x1e');
    const answer = await this.request('POST', body);
    if (body !== '3') this.note(answer ? `POST: ${answer.status} ${answer.body}` : 'POST: <no answer>');
  }

  leave() {
    this.over = true;
    this.agent.destroy();
  }
}

class Real extends Events {
  constructor(ids, name, server, step, on) {
    super(ids, name);
    const { join = '/', auth, query, path: at = '/socket.io', transports } = step;
    this.socket = connect(`http://127.0.0.1:${on}${join}`, { auth, query, path: at, forceNew: true, reconnection: false, ...(transports ? { transports } : {}) });
    this.ready = Promise.withResolvers();
    this.socket.on('connect', () => {
      ids.learn(this.socket.id, `${name}${join}`);
      this.note('connect');
      this.ready.resolve();
    });
    this.socket.on('connect_error', (error) => { this.note(`connect_error ${error.message}`); this.ready.resolve(); });
    this.socket.on('disconnect', (reason) => this.note(`disconnect ${reason}`));
    this.socket.onAny((event, ...args) => {
      const answer = typeof args.at(-1) === 'function' ? args.pop() : null;
      this.note(`${event} ${JSON.stringify(args)}${answer ? ' (wants an answer)' : ''}`);
      if (answer && this.answers !== undefined) answer(this.answers);
    });
  }

  speak(step) {
    for (const args of step.emits ?? (step.emit ? [step.emit] : [])) {
      if (args.at(-1) === ACK) this.socket.emit(...args.slice(0, -1), (...values) => this.note(`${args[0]} acknowledged ${JSON.stringify(values)}`));
      else this.socket.emit(...args);
    }
    if (step.disconnect) this.socket.disconnect();
  }

  leave() {
    this.socket.disconnect();
  }
}

const KINDS = { ws: Raw, polling: Polling, real: Real };

function joinChunks(body) {
  const chunks = [];
  for (let at = 0; ;) {
    const line = body.indexOf('\r\n', at);
    const size = Number.parseInt(body.subarray(at, line).toString(), 16);
    if (!size) return Buffer.concat(chunks);
    chunks.push(body.subarray(line + 2, line + 2 + size));
    at = line + size + 4;
  }
}

/** One request on a connection of its own: the head and the body of the answer. */
function requestOnce(on, text) {
  return new Promise((resolve) => {
    const chunks = [];
    const socket = net.connect(on, '127.0.0.1', () => socket.write(text));
    socket.on('data', (chunk) => chunks.push(chunk));
    socket.on('error', () => {});
    socket.on('close', () => {
      const bytes = Buffer.concat(chunks);
      const end = bytes.indexOf('\r\n\r\n') + 4;
      const head = bytes.subarray(0, end).toString('latin1').replace(/(?<=\r\n(?:Date|date): )[^\r]*/, '<date>');
      let body = bytes.subarray(end);
      // Where a long file is cut into chunks is how it was read, not what was sent.
      if (body.length > 65_536 && /\r\nTransfer-Encoding: chunked\r\n/i.test(head)) body = joinChunks(body);
      // What Express answers goes through the binary's own HTTP server, which writes `date` at the end.
      const express = /\r\nx-powered-by: express\r\n/i.test(head);
      const shown = express ? head.replace(/(?<=\r\n)[A-Za-z-]+(?=: )/g, (name) => name.toLowerCase()).replace('\r\ndate: <date>', '') : head;
      resolve([JSON.stringify(shown), body.length > 300 ? `${body.length} bytes, sha256 ${createHash('sha256').update(body).digest('hex').slice(0, 16)}` : JSON.stringify(body.toString())]);
    });
  });
}

// ---- One row.

async function transcribe(server, row, side) {
  const clients = new Map();
  const ids = new Ids();
  const steps = [];
  let from = row.fresh ? 0 : printedSize(server);
  const log = () => {
    const to = printedSize(server);
    const text = printed(server, from);
    from = to;
    return lines(ids.hide(text), side);
  };
  let on = server.port;
  if (row.fresh) on = row.steps.find((step) => typeof step.on === 'number')?.on ?? on;
  for (const step of row.steps) {
    const seen = {};
    if (step.line) {
      await until(() => server.ended !== null || printed(server).includes(`${step.line}\n`), `the line \`${step.line}\` of the server`);
    } else if (step.listening) {
      await listening(server);
      on = server.port;
    } else if (step.signal) {
      server.child.kill(step.signal);
    } else if (step.exit) {
      await Promise.race([server.exit, sleep(PATIENCE)]);
      seen.server = [server.ended ?? 'still runs'];
      await sleep(100);
    } else if (step.http) {
      const [method, target, headers = {}, body = ''] = step.http;
      const more = { Host: 'h', Connection: 'close', ...headers, ...(body ? { 'Content-Length': Buffer.byteLength(body) } : {}) };
      const answer = await requestOnce(step.on ?? server.port, `${method} ${target} HTTP/1.1\r\n${Object.entries(more).map(([key, value]) => `${key}: ${value}\r\n`).join('')}\r\n${body}`);
      const sid = /\\"sid\\":\\"([^"\\]*)/.exec(answer[1])?.[1];
      if (sid) ids.learn(sid, 'a session');
      seen.http = answer.map((text) => ids.hide(text));
      await settle(server, clients, step.wait ?? 0, on);
    } else {
      const name = step.from;
      let client = clients.get(name);
      if (!client) {
        client = new KINDS[step.kind ?? 'ws'](ids, name, server, step, step.on ?? server.port);
        clients.set(name, client);
        await Promise.race([client.ready.promise, sleep(PATIENCE)]);
      }
      if ('answers' in step) client.answers = step.answers;
      if (step.mute) client.mute = true;
      if (client instanceof Real) client.speak(step);
      else if (!client.over) {
        const messages = client.messages(step);
        if (messages.length > 0) client.write(messages);
      }
      if (step.leave) client.leave();
      if (step.hasty) await turn(server, on);
      else await settle(server, clients, step.wait ?? 0, on);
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
    client.leave();
    // One by one, so that the server sees them leave in this order.
    if (server.ended === null) await settle(server, new Map(), 0, on);
    const events = client.take();
    if (events.length > 0) end[name] = events;
  }
  if (server.ended !== null && !row.fresh) end.server = [`the server ended: ${server.ended}`];
  const text = log();
  if (text.length > 0) end.log = text;
  return [...steps, end];
}

/** `{ startup, rows }` of `side`: transcripts by row name. */
async function observe(side, { app, ports }, rows, listen, binary, shake) {
  const appDir = path.join(root, 'difftest', 'apps', app);
  const queue = [...rows];
  const result = { startup: null, rows: new Map() };
  let noPort = 0;
  const work = async (port) => {
    let server = null;
    const fresh = async () => {
      server = await launch(side, appDir, port, ports);
      await listening(server);
      await settle(server, new Map());
      return startupLines(server, side, binary).filter((line) => !line.startsWith('Application is running on: '));
    };
    try {
      if (result.startup === null) {
        result.startup = [];
        result.startup = await fresh();
      }
      while (queue.length > 0) {
        if (shake) await sleep(Math.random() * 300);
        const row = queue.shift();
        if (!row) break;
        if (row.fresh || server === null || server.ended !== null) {
          if (server) await stop(server);
          server = null;
          if (row.fresh) server = await launch(side, appDir, port, ports, row.env);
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
          if (binary && last.log) last.log = last.log.filter((line) => !isStartupLine(line));
        }
        // No port left on this machine: it says nothing about the server (ws.mjs).
        if (JSON.stringify(transcript).includes('EADDRNOTAVAIL') && (noPort += 1) <= 20) {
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

const oracle = { name: 'nest', node: true, command: process.execPath, args: ['dist/main.js'] };

/** Runs both sides; the names of the rows that differ. */
async function compare(entry, rows, other, { report = true, show = false, repeat = 1, shake = false } = {}) {
  const ports = await Promise.all(Array.from({ length: Math.min(entry.servers ?? (entry.ports.length > 0 ? 1 : SERVERS), rows.length) }, freePort));
  const binary = !other.node;
  const nest = await observe(oracle, entry, rows, ports, binary, shake);
  const red = new Set();
  for (let i = 0; i < repeat; i++) {
    const ours = await observe(other, entry, rows, ports, binary, shake);
    const differ = [];
    if (JSON.stringify(nest.startup) !== JSON.stringify(ours.startup)) differ.push(['startup', nest.startup.join('\n'), ours.startup.join('\n')]);
    else if (show) console.log(`ok   startup\n${nest.startup.join('\n')}`);
    for (const { name } of rows) {
      const [theirs, own] = [nest.rows.get(name), ours.rows.get(name)];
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

/** Real Nest with a copy of the application's compiled code, `edits` made in it. */
function changed(app, { name, edits }) {
  const dir = path.join(root, 'difftest', 'apps', app);
  const copy = path.join(dir, 'dist-control');
  fs.rmSync(copy, { recursive: true, force: true });
  fs.cpSync(path.join(dir, 'dist'), copy, { recursive: true, filter: (file) => path.basename(file) !== 'app' });
  for (const [file, text, instead] of edits) {
    const target = path.join(copy, file);
    const source = fs.readFileSync(target, 'utf8');
    if (source.split(text).length !== 2) throw new Error(`the control \`${name}\`: \`${text}\` is not once in ${file}`);
    fs.writeFileSync(target, source.replace(text, () => instead));
  }
  return { ...oracle, name, args: ['dist-control/main.js'] };
}

async function controls(entries) {
  let failed = 0;
  for (const control of CONTROLS) {
    const entry = entries.find(({ app }) => app === control.app);
    if (!entry) continue;
    const all = ROWS[entry.app];
    const names = [...control.red, ...(control.green ?? [])];
    const missing = names.filter((name) => name !== 'startup' && !all.some((row) => row.name === name));
    if (missing.length > 0) throw new Error(`the control \`${control.name}\` names rows that are not there: ${missing.join('; ')}`);
    const rows = control.green ? all.filter((row) => names.includes(row.name)) : all;
    const red = await compare(entry, rows, changed(entry.app, control), { report: false });
    fs.rmSync(path.join(root, 'difftest', 'apps', entry.app, 'dist-control'), { recursive: true, force: true });
    const wrong = [...control.red.filter((name) => !red.has(name)).map((name) => `not red: ${name}`), ...[...red].filter((name) => !control.red.includes(name)).map((name) => `red: ${name}`)];
    if (wrong.length > 0) failed += 1;
    console.log(`${wrong.length === 0 ? 'ok  ' : 'FAIL'} control, ${control.name}: ${red.size} of ${rows.length} rows red${wrong.length > 0 ? ` (${wrong.join('; ')})` : ''}`);
  }
  return failed;
}

async function main() {
  const args = process.argv.slice(2);
  const value = (name) => args.find((arg) => arg.startsWith(`--${name}=`))?.slice(name.length + 3);
  const unknown = args.find((arg) => arg.startsWith('--') && !['--native', '--oracle-only', '--show', '--shake', '--controls'].includes(arg) && !/^--(only|repeat)=/.test(arg));
  if (unknown) throw new Error(`${unknown} is no option of io.mjs`);
  const named = args.filter((arg) => !arg.startsWith('--'));
  const wrong = named.find((name) => !APPS.some(({ app }) => app === name));
  if (wrong) throw new Error(`${wrong} is no app of io.mjs`);
  const entries = APPS.filter(({ app }) => named.length === 0 || named.includes(app));
  const native = args.includes('--native');
  const oracleOnly = args.includes('--oracle-only') || args.includes('--controls');
  for (const { app } of entries) buildOracle(path.join(root, 'difftest', 'apps', app));
  if (args.includes('--controls')) {
    process.exitCode = (await controls(entries)) > 0 ? 1 : 0;
    return;
  }
  if (!native && !oracleOnly) run('cargo', ['build', '-q', '--release', '-p', 'nest-ultrafast-engine'], root, 'engine build');
  let failed = 0;
  for (const entry of entries) {
    const only = value('only');
    const rows = ROWS[entry.app].filter((row) => (row.node ?? 0) <= NODE && (!only || row.name.includes(only)));
    if (rows.length === 0) continue;
    const appDir = path.join(root, 'difftest', 'apps', entry.app);
    if (!oracleOnly) run('cargo', ['run', '-q', '-p', 'nest-ultrafast-cli', '--', 'build', ...(native ? ['--native'] : []), '--app', appDir], root, 'nest-ultrafast build');
    const other = oracleOnly ? { ...oracle, name: 'nest again' } : { name: `nest-ultrafast, ${native ? 'native' : 'engine'}`, command: path.join(appDir, 'dist', 'app'), args: [] };
    failed += (await compare(entry, rows, other, { show: args.includes('--show'), shake: args.includes('--shake'), repeat: Number(value('repeat') ?? 1) })).size;
  }
  process.exitCode = failed > 0 ? 1 : 0;
}

main().catch((error) => {
  console.error(error.stack);
  process.exitCode = 2;
}).finally(() => process.exit());
