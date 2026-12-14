#!/usr/bin/env node
// Observe check: the log lines @nestjs/observe adds, unconnected, compared with real
// Nest. Each scenario starts real Nest and the nest-ultrafast binary of a difftest app,
// sends the same requests one after another, and compares the lines Nest's logger
// writes in the contexts Observe touches: its startup notice (`ObserveAgentWorker`),
// the "produced no spans" error of each routed request without the `instrument` option
// (`OperationTraceRegistry`, with its help text the first time) and the
// `ExceptionsHandler` error of a 500, each ending in `   Trace ID: <id>`.
//
// Real Nest writes `[Nest] <pid>  - <date>   LEVEL [Context] message`, LOG and WARN on
// stdout and ERROR on stderr, with a stack under an exception; the binary writes
// `nest-ultrafast: LEVEL [Context] message` on stderr, without the stack. Both are
// reduced to `LEVEL [Context] message` (and the help lines), stdout's lines before
// stderr's (the notice is written at startup, before any request). A trace id that is
// a random UUIDv7 is masked as `<uuid N>`, numbered by first appearance, so the same id
// must appear in the same places; one taken from `x-request-id` is compared as is.
//
// The last scenarios run only the binary: with variables that would connect Observe,
// it must refuse to start, naming the variable (real Nest would connect).
//
//   node difftest/observe.mjs            # engine mode
//   node difftest/observe.mjs --native   # the apps built with `build --native`

import { spawn } from 'node:child_process';
import net from 'node:net';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { buildOracle, run } from './lib.mjs';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const apps = path.join(root, 'difftest', 'apps');

const NOTICE_REQUESTS = [
  ['GET', '/'],
  ['GET', '/', { 'x-request-id': 'req-1' }],
  ['GET', '/missing'],
];
const OBSERVE_REQUESTS = [
  ['GET', '/api'],
  ['GET', '/api', { 'x-request-id': 'r1' }],
  ['GET', '/api/boom'],
  ['GET', '/api/boom', { 'x-request-id': 'r2' }],
  ['GET', '/api/items/abc', { 'x-request-id': 'r3' }],
  ['GET', '/api/items/7'],
  ['GET', '/api/later', { 'x-request-id': 'r4' }],
  ['GET', '/api/guarded'],
  ['GET', '/api/missing'],
  ['HEAD', '/api'],
  ['POST', '/api/echo', { 'content-type': 'application/json' }, '{"a":1}'],
  ['GET', '/api/boom', { 'x-request-id': 'a'.repeat(128) }],
  ['GET', '/api/boom', { 'x-request-id': 'a'.repeat(129) }],
  ['GET', '/api/boom', { 'x-request-id': 'two words' }],
  ['GET', '/api/boom', { 'x-request-id': ['one', 'two'] }],
];

const SCENARIOS = [
  { name: 'nest new app: the notice', app: 'nest-new', requests: NOTICE_REQUESTS },
  { name: 'nest new app, NODE_ENV=production: the WARN notice', app: 'nest-new', env: { NODE_ENV: 'production' }, requests: NOTICE_REQUESTS },
  { name: 'without instrument: no spans, trace ids', app: 'observe', requests: OBSERVE_REQUESTS },
];
const REFUSALS = [
  { name: 'OBSERVE_APP_KEY and OBSERVE_APP_SECRET set', app: 'nest-new', env: { OBSERVE_APP_KEY: 'k', OBSERVE_APP_SECRET: 's' }, expect: 'appKey is taken from OBSERVE_APP_KEY' },
  { name: 'OBSERVE_ENDPOINT set', app: 'nest-new', env: { OBSERVE_ENDPOINT: 'http://127.0.0.1:9' }, expect: 'OBSERVE_ENDPOINT is set' },
  { name: '`||` reads OBSERVE_APP_KEY', app: 'observe', env: { OBSERVE_APP_KEY: 'k' }, expect: 'appKey is taken from OBSERVE_APP_KEY' },
];

const CONTEXTS = ['ObserveAgentWorker', 'OperationTraceRegistry', 'ExceptionsHandler'];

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

function canConnect(port) {
  return new Promise((resolve) => {
    const socket = net.connect(port, '127.0.0.1');
    socket.once('connect', () => {
      socket.destroy();
      resolve(true);
    });
    socket.once('error', () => resolve(false));
  });
}

/** One raw request on its own connection; resolves when the server closes it. */
function send(port, [method, target, headers = {}, body]) {
  const lines = [`${method} ${target} HTTP/1.1`, 'Host: localhost', 'Connection: close'];
  for (const [name, value] of Object.entries(headers)) {
    for (const one of [value].flat()) lines.push(`${name}: ${one}`);
  }
  if (body !== undefined) lines.push(`Content-Length: ${Buffer.byteLength(body)}`);
  return new Promise((resolve) => {
    const socket = net.connect(port, '127.0.0.1');
    socket.on('data', () => {});
    socket.on('close', resolve);
    socket.on('error', resolve);
    socket.write(`${lines.join('\r\n')}\r\n\r\n${body ?? ''}`);
  });
}

/** Starts `command` in the app's directory with `env`, and the process's output. */
async function start(appDir, command, args, env) {
  const port = await freePort();
  const clean = Object.fromEntries(Object.entries(process.env).filter(([key]) => !key.startsWith('OBSERVE_') && key !== 'NODE_ENV'));
  const child = spawn(command, args, { cwd: appDir, env: { ...clean, ...env, PORT: String(port), NO_COLOR: '1' } });
  const out = { stdout: '', stderr: '' };
  child.stdout.on('data', (chunk) => { out.stdout += chunk; });
  child.stderr.on('data', (chunk) => { out.stderr += chunk; });
  const ended = new Promise((resolve) => child.once('exit', (code, signal) => resolve({ code, signal })));
  const deadline = Date.now() + 10_000;
  for (;;) {
    if (await canConnect(port)) return { port, child, out, ended, listening: true };
    if (child.exitCode !== null || child.signalCode !== null) return { port, child, out, ended, listening: false };
    if (Date.now() > deadline) {
      child.kill('SIGKILL');
      throw new Error(`${command} did not listen on ${port}`);
    }
    await new Promise((resolve) => setTimeout(resolve, 10));
  }
}

async function logOf(appDir, command, args, env, requests) {
  const started = await start(appDir, command, args, env);
  if (!started.listening) return { exited: await started.ended, stderr: started.out.stderr };
  for (const request of requests) {
    await send(started.port, request);
    // Lets the lines a request writes after its reply (a timer's) arrive in order.
    await new Promise((resolve) => setTimeout(resolve, 40));
  }
  await new Promise((resolve) => setTimeout(resolve, 100));
  started.child.kill('SIGKILL');
  await started.ended;
  return normalize(started.out);
}

const NEST_PREFIX = /^\[Nest\] \d+ {2}- .*? (?=(LOG|WARN|ERROR) \[)/;
const BINARY_PREFIX = /^nest-ultrafast: (?=(LOG|WARN|ERROR) \[)/;

/** The lines of Observe's contexts (and the lines that continue them), in order. */
function normalize({ stdout, stderr }) {
  const lines = [];
  for (const text of [stdout, stderr]) {
    let keep = false;
    for (const raw of text.split('\n')) {
      const line = raw.replace(NEST_PREFIX, '').replace(BINARY_PREFIX, '');
      const head = /^(LOG|WARN|ERROR) \[([^\]]+)\]/.exec(line);
      if (head) keep = CONTEXTS.includes(head[2]);
      else if (raw.startsWith('nest-ultrafast: ') || raw.startsWith('[Nest] ')) keep = false;
      // The stack under an exception is Node's; the binary has none.
      if (keep && !/^ {4}at /.test(raw)) lines.push(line);
    }
    // The newline that ends the last line.
    if (lines.at(-1) === '') lines.pop();
  }
  const ids = new Map();
  return lines.map((line) =>
    line.replace(/[0-9a-f]{8}-[0-9a-f]{4}-7[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}/g, (id) => {
      if (!ids.has(id)) ids.set(id, `<uuid ${ids.size + 1}>`);
      return ids.get(id);
    }),
  );
}

async function main() {
  const args = process.argv.slice(2);
  const native = args.includes('--native');
  if (native && args.includes('--engine')) throw new Error('--native and --engine are two modes: pick one');
  const used = [...new Set([...SCENARIOS, ...REFUSALS].map((s) => s.app))];
  console.log(native ? 'native mode' : 'engine mode');
  if (!native) run('cargo', ['build', '-q', '--release', '-p', 'nest-ultrafast-engine'], root, 'engine build');
  for (const app of used) {
    const appDir = path.join(apps, app);
    buildOracle(appDir);
    run('cargo', ['run', '-q', '-p', 'nest-ultrafast-cli', '--', 'build', ...(native ? ['--native'] : []), '--app', appDir], root, 'nest-ultrafast build');
  }
  let failed = 0;
  for (const scenario of SCENARIOS) {
    const appDir = path.join(apps, scenario.app);
    const env = scenario.env ?? {};
    const nest = await logOf(appDir, process.execPath, ['dist/main.js'], env, scenario.requests);
    const ours = await logOf(appDir, path.join(appDir, 'dist', 'app'), [], env, scenario.requests);
    const same = JSON.stringify(nest) === JSON.stringify(ours);
    console.log(`${same ? 'ok  ' : 'FAIL'} ${scenario.name}: ${Array.isArray(nest) ? nest.length : '?'} lines`);
    if (!same) {
      failed += 1;
      console.log(`     nest:\n${JSON.stringify(nest, null, 1)}`);
      console.log(`     nest-ultrafast:\n${JSON.stringify(ours, null, 1)}`);
    }
  }
  for (const refusal of REFUSALS) {
    const appDir = path.join(apps, refusal.app);
    const ours = await logOf(appDir, path.join(appDir, 'dist', 'app'), [], refusal.env, []);
    const ok = ours.exited?.code === 1 && ours.stderr.includes(refusal.expect) && !/listening/.test(ours.stderr);
    console.log(`${ok ? 'ok  ' : 'FAIL'} refuses to start: ${refusal.name}`);
    if (!ok) {
      failed += 1;
      console.log(`     nest-ultrafast: ${JSON.stringify(ours)}`);
    }
  }
  const total = SCENARIOS.length + REFUSALS.length;
  console.log(`${total - failed}/${total} matched`);
  process.exitCode = failed > 0 ? 1 : 0;
}

main().catch((error) => {
  console.error(error.message);
  process.exitCode = 2;
});
