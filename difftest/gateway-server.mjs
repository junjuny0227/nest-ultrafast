// What the harnesses of the gateways share (ws.mjs, io.mjs): servers that are started and
// stopped, what they print as it is compared, and waiting until one is quiet.

import { spawn } from 'node:child_process';
import fs from 'node:fs';
import net from 'node:net';
import os from 'node:os';
import path from 'node:path';

export const QUIET = 100;
/** Longer than any row may take to get where it waits for. */
export const PATIENCE = 60_000;
export const NODE = Number(process.versions.node.split('.')[0]);


export const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

export function canConnect(port) {
  return new Promise((resolve) => {
    const socket = net.connect(port, '127.0.0.1');
    socket.once('connect', () => { socket.destroy(); resolve(true); });
    socket.once('error', () => resolve(false));
  });
}

export function freePort() {
  return new Promise((resolve, reject) => {
    const server = net.createServer();
    server.once('error', reject);
    server.listen(0, '127.0.0.1', () => {
      const { port } = server.address();
      server.close(() => resolve(port));
    });
  });
}

export async function until(done, what) {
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
 * harness connects to, which is that of `side.proxy` if there is one (a control).
 */
export async function launch(side, appDir, port, ownPorts, env = {}) {
  for (const own of ownPorts) await until(async () => !(await canConnect(own)), `port ${own}, which another program has`);
  const file = path.join(temporary, `${started++}.log`);
  // Appending, so that both streams write behind each other.
  const out = fs.openSync(file, 'a');
  const child = spawn(side.command, side.args, { cwd: appDir, env: { ...process.env, ...env, PORT: String(port), NO_COLOR: '1' }, stdio: ['ignore', out, out] });
  fs.closeSync(out);
  running.add(child);
  const server = { child, file, port, at: new Map(), proxies: [], ended: null };
  server.exit = new Promise((resolve) => child.once('exit', (code, signal) => {
    running.delete(child);
    server.ended = signal ?? `exit ${code}`;
    resolve();
  }));
  for (const real of [port, ...ownPorts]) {
    if (!side.proxy) continue;
    const between = await side.proxy(real);
    server.proxies.push(between);
    server.at.set(real, between.port);
  }
  return server;
}

export async function listening(server) {
  await until(async () => server.ended !== null || (await canConnect(server.port)), `the application on port ${server.port}`);
  if (server.ended !== null) throw new Error(`the server ended (${server.ended}) before it listened:\n${printed(server)}`);
}

export async function stop(server) {
  if (server.ended === null) server.child.kill('SIGKILL');
  await server.exit;
  for (const between of server.proxies) between.close();
  fs.rmSync(server.file, { force: true });
}

export const printed = (server, from = 0) => fs.readFileSync(server.file).subarray(from).toString();
export const printedSize = (server) => fs.statSync(server.file).size;

const LEVELS = 'VERBOSE|DEBUG|LOG|WARN|ERROR|FATAL';
const NEST_LINE = new RegExp(`^\\[Nest\\] \\d+  - .*?\\s(${LEVELS}) `);
const BINARY_LINE = new RegExp(`^nest-ultrafast: (${LEVELS}) (?=\\[)`);
/** After V8's own texts, which are compared as they are. */
const WORDING = / \(nest-ultrafast's wording: Node's text may differ\)$/;
/** cron's warning about a timer that is late, by the machine's load (as in ./schedule.mjs). */
const MISSED = /^\[Cron\] Missed execution deadline /;
/** What Nest prints while it starts and the binary does not (docs/diagnostics.md#known-differences). */
const STARTUP_LINE = /^LOG \[(NestFactory|InstanceLoader|RoutesResolver|RouterExplorer|WebSocketsController|NestApplication)\] /;
/** A line of the start that the two sides write apart: Nest's own, or the binary's. */
export const isStartupLine = (line) => STARTUP_LINE.test(line) || line.startsWith('nest-ultrafast: ');

/** The lines of `text` as they are compared. */
export function lines(text, side) {
  const all = text
    .split('\n')
    .map((line) => line.replace(NEST_LINE, '$1 ').replace(BINARY_LINE, '$1 ').replace(WORDING, '').replace(/ \+\d+ms$/, ' +<n>ms'))
    .join('\n')
    .replace(/^\(node:\d+\) /gm, '(node:<pid>) ')
    // Where V8 says an error was thrown that ends the process, and what Node adds.
    .replace(/^\/[^\n]*:\d+\n[^\n]*\n *\^+\n/gm, '')
    .replace(/^Node\.js v[\d.]+$/gm, '')
    .replace(/(?:\n {4}at [^\n]*)+/g, (frames) => (frames.endsWith(' {') ? ' {' : ''));
  // Node 22 prints a property whose key is a symbol as `[Symbol(x)]: 1`, later ones and the
  // binary as `Symbol(x): 1`.
  const same = side.node && NODE < 24 ? all.replace(/^( +)\[(Symbol\([^\n]*?\))\]: /gm, '$1$2: ') : all;
  const kept = same.split('\n').filter((line) => line !== '' && !MISSED.test(line));
  return side.control?.log ? side.control.log(kept) : kept;
}

/** What was printed before the first row; `binary`: the other side is one. */
export function startupLines(server, side, binary) {
  return lines(printed(server), side).filter((line) => !binary || !isStartupLine(line));
}

/** The same event more than three times in a row is written once. */
export function runs(events) {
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

// ---- Waiting for the server.

/** Once the server has answered a client that came later, or does not take one. */
export function turn(server, on = server.port) {
  return new Promise((resolve) => {
    const socket = net.connect(server.at.get(on) ?? on, '127.0.0.1', () => socket.write('GET /turn HTTP/1.1\r\nHost: h\r\nConnection: close\r\n\r\n'));
    socket.setTimeout(PATIENCE, () => socket.destroy());
    socket.resume();
    socket.on('error', () => {});
    socket.on('close', resolve);
  });
}

/** See "Waiting" at the top. `wait`: the longest timer that runs. */
export async function settle(server, clients, wait = 0, on = server.port) {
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

export const visible = (transcript) => transcript.map((seen, i) => {
  const parts = Object.entries(seen).flatMap(([who, events]) => events.map((event) => `         ${who}: ${event}`));
  return [`       ${i === transcript.length - 1 ? 'left' : i + 1}`, ...parts].join('\n');
}).join('\n');

for (const signal of ['SIGINT', 'SIGTERM']) process.once(signal, () => process.exit(130));
process.on('exit', () => {
  for (const child of running) child.kill('SIGKILL');
  fs.rmSync(temporary, { recursive: true, force: true });
});
