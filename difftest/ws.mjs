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
//   node difftest/ws.mjs --shake            # a random order of the rows and a random pause in
//                                           # front of each: what depends on neither stays equal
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

import { createHash } from 'node:crypto';
import fs from 'node:fs';
import net from 'node:net';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { NODE, PATIENCE, freePort, isStartupLine, launch, lines, listening, printed, printedSize, runs, settle, sleep, startupLines, stop, turn, until, visible } from './gateway-server.mjs';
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
/** Servers of one app at a time, where its ports allow it. The rows of one server run one by one. */
const SERVERS = 4;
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
async function observe(side, { app, ports }, rows, listen, binary, shake) {
  const appDir = path.join(root, 'difftest', 'apps', app);
  let noPort = 0;
  const queue = shake ? [...rows] : [...rows].sort((a, b) => Number(b.slow ?? false) - Number(a.slow ?? false));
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
          if (row.fresh) server = await launch(side, appDir, port, ports, row.env);
          else await fresh();
        }
        if (shake) await sleep(Math.random() * 300);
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
async function compare(entry, rows, other, { report = true, show = false, save, repeat = 1, shake = false } = {}) {
  const ports = await listenOn(entry, rows);
  // Both sides in the same order: the log of an app may count the clients of its server.
  if (shake) {
    const order = new Map(rows.map((row) => [row, Math.random()]));
    rows.sort((a, b) => order.get(a) - order.get(b));
  }
  const binary = !other.node;
  const nest = await observe(oracle, entry, rows, ports, binary, shake);
  if (save) fs.appendFileSync(save, `## ${entry.app}\n### startup\n${nest.startup.join('\n')}\n${rows.map((row) => `### ${row.name}\n${visible(nest.rows.get(row.name))}`).join('\n')}\n`);
  const red = new Set();
  for (let i = 0; i < repeat; i++) {
    const ours = await observe(other, entry, rows, ports, binary, shake);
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
    const red = await compare(entry, rows, { ...oracle, name: control.name, control, proxy: (port) => proxy(port, control) }, { report: false });
    const wrong = [...control.red.filter((name) => !red.has(name)).map((name) => `not red: ${name}`), ...[...red].filter((name) => !control.red.includes(name)).map((name) => `red: ${name}`)];
    if (wrong.length > 0) failed += 1;
    console.log(`${wrong.length === 0 ? 'ok  ' : 'FAIL'} control, ${control.name}: ${red.size} of ${rows.length} rows red${wrong.length > 0 ? ` (${wrong.join('; ')})` : ''}`);
  }
  return failed;
}

async function main() {
  const args = process.argv.slice(2);
  const value = (name) => args.find((arg) => arg.startsWith(`--${name}=`))?.slice(name.length + 3);
  const flags = ['--native', '--oracle-only', '--show', '--shake', '--controls'];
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
    failed += (await compare(entry, rows, other, { show: args.includes('--show'), shake: args.includes('--shake'), save, repeat: Number(value('repeat') ?? 1) })).size;
    const left = rowsOf(entry.app).length === Object.values(ROWS[entry.app]).flat().length ? [] : Object.values(ROWS[entry.app]).flat().filter((row) => (row.node ?? 0) > NODE);
    for (const row of left) console.log(`left out under Node.js ${NODE}: ${row.name} (a known difference, compared from ${row.node})`);
  }
  process.exitCode = failed > 0 ? 1 : 0;
}

main().catch((error) => {
  console.error(error.stack);
  process.exitCode = 2;
}).finally(() => process.exit());
