// Shared differential-test logic: start the oracle (real Nest on Node.js) and the
// candidate (the nest-ultrafast binary), send both the same requests and compare status,
// headers and body byte for byte. Used by difftest/run.mjs and corpus/run.mjs.
//
// Normalization (docs/difftest.md): header names are compared lower-cased and in any
// order; `date` (time-dependent) and the hop-by-hop `connection`/`keep-alive` are
// dropped. Nothing else is normalized by default. A case with `"concurrent": n` sends n
// copies at once, each on its own connection, and compares the n responses as a multiset
// (sorted by body), since the order in which concurrent requests finish is not a
// behavior. A case may opt in to a `"mask"` for values that differ on every run (a
// random UUID): regular expressions replaced in both responses before they are compared.

import { spawn, spawnSync } from 'node:child_process';
import http from 'node:http';
import net from 'node:net';
import path from 'node:path';
import { createRequire } from 'node:module';

const IGNORED_HEADERS = new Set(['date', 'connection', 'keep-alive']);
const children = new Set();

/** Compiles the app with its own TypeScript into `dist/` (the oracle build). */
export function buildOracle(appDir) {
  const tsc = createRequire(path.join(appDir, 'package.json')).resolve('typescript/bin/tsc');
  // `--incremental false`: a stale .tsbuildinfo would otherwise make tsc skip emitting
  // when dist/ was deleted, and the oracle would fail to start.
  run(process.execPath, [tsc, '-p', 'tsconfig.build.json', '--incremental', 'false'], appDir, 'oracle build (tsc)');
}

/**
 * Starts both servers from `appDir` (`node <entry>` and `dist/app`), sends every case to
 * both in file order and prints `ok`/`FAIL` lines. Returns the number of mismatches.
 *
 * Without `port`, both servers run at once on free ports passed as `PORT`. An app that
 * listens on a fixed port (most nestjs/nest samples: `app.listen(3000)`) gets `port`:
 * then the oracle runs alone and answers every case, then the candidate does.
 */
export async function runCases(appDir, cases, { entry = 'dist/main.js', port, log = console.log } = {}) {
  const startOracle = (p) => start('nest (node)', process.execPath, [entry], appDir, p);
  const startCandidate = (p) => start('nest-ultrafast', path.join(appDir, 'dist', 'app'), [], appDir, p);
  let expected;
  let actual;
  if (port === undefined) {
    const [oraclePort, candidatePort] = [await freePort(), await freePort()];
    const oracle = await startOracle(oraclePort);
    let candidate;
    try {
      candidate = await startCandidate(candidatePort);
      log(`   ready: nest ${oracle.readyMs} ms, nest-ultrafast ${candidate.readyMs} ms (spawn to first TCP accept)`);
      [expected, actual] = [[], []];
      for (const testCase of cases) {
        const pair = await Promise.all([request(oraclePort, testCase), request(candidatePort, testCase)]);
        expected.push(pair[0]);
        actual.push(pair[1]);
      }
    } finally {
      await stop(oracle.child);
      if (candidate) await stop(candidate.child);
    }
  } else {
    const oracle = await startOracle(port);
    try { expected = await requestAll(port, cases); } finally { await stop(oracle.child); }
    const candidate = await startCandidate(port);
    try { actual = await requestAll(port, cases); } finally { await stop(candidate.child); }
    log(`   ready: nest ${oracle.readyMs} ms, nest-ultrafast ${candidate.readyMs} ms (spawn to first TCP accept, one after the other on port ${port})`);
  }

  let mismatches = 0;
  cases.forEach((testCase, i) => {
    const differences = compare(mask(testCase, expected[i]), mask(testCase, actual[i]));
    if (differences.length === 0) {
      log(`   ok   ${testCase.name}`);
    } else {
      mismatches++;
      log(`   FAIL ${testCase.name}  (${testCase.method} ${testCase.path})`);
      for (const line of differences) log(`        ${line}`);
    }
  });
  log(`   ${cases.length - mismatches}/${cases.length} matched`);
  return mismatches;
}

async function requestAll(port, cases) {
  const responses = [];
  for (const testCase of cases) responses.push(await request(port, testCase));
  return responses;
}

/** Kills every server still running. */
export function stopAll() {
  for (const child of children) child.kill('SIGTERM');
  children.clear();
}

/** Stops the servers on SIGINT/SIGTERM. */
export function stopOnSignal() {
  for (const signal of ['SIGINT', 'SIGTERM']) {
    process.on(signal, () => {
      stopAll();
      process.exit(130);
    });
  }
}

export function run(command, args, cwd, label) {
  const result = spawnSync(command, args, { cwd, stdio: ['ignore', 'inherit', 'inherit'] });
  if (result.status !== 0) {
    throw new Error(`${label} failed (exit ${result.status ?? result.signal})`);
  }
}

async function start(label, command, args, cwd, port) {
  if (await canConnect(port)) throw new Error(`${label}: port ${port} is already in use`);
  const started = performance.now();
  const child = spawn(command, args, { cwd, env: { ...process.env, PORT: String(port), NO_COLOR: '1' }, stdio: ['ignore', 'ignore', 'pipe'] });
  children.add(child);
  let stderr = '';
  child.stderr.on('data', (chunk) => { stderr += chunk; });
  child.on('error', (error) => { stderr += String(error); });
  const deadline = started + 30_000;
  while (!(await canConnect(port))) {
    if (child.exitCode !== null || child.signalCode !== null || performance.now() > deadline) {
      await stop(child);
      throw new Error(`${label} did not start on port ${port}:\n${stderr}`);
    }
    await new Promise((resolve) => setTimeout(resolve, 5));
  }
  return { child, readyMs: Math.round(performance.now() - started) };
}

/** Sends SIGTERM and waits for the exit, so that a fixed port is free again. */
function stop(child) {
  children.delete(child);
  if (child.exitCode !== null || child.signalCode !== null) return Promise.resolve();
  return new Promise((resolve) => {
    const kill = setTimeout(() => child.kill('SIGKILL'), 5_000);
    child.once('exit', () => { clearTimeout(kill); resolve(); });
    child.kill('SIGTERM');
  });
}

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

function request(port, testCase) {
  if (!testCase.concurrent) return requestOne(port, testCase);
  return Promise.all(Array.from({ length: testCase.concurrent }, () => requestOne(port, testCase))).then(combine);
}

/** n responses as one: sorted by body, statuses, header values and bodies joined. */
function combine(responses) {
  const sorted = [...responses].sort((a, b) => Buffer.compare(a.body, b.body) || a.status - b.status);
  const headers = new Map();
  for (const name of new Set(sorted.flatMap((r) => [...r.headers.keys()]))) {
    headers.set(name, sorted.map((r) => r.headers.get(name) ?? '(absent)').join(' | '));
  }
  return {
    status: sorted.map((r) => r.status).join(','),
    headers,
    body: Buffer.concat(sorted.flatMap((r, i) => (i ? [Buffer.from('\n'), r.body] : [r.body]))),
  };
}

function requestOne(port, { method, path: target, headers = {}, body }) {
  return new Promise((resolve, reject) => {
    const req = http.request({ host: '127.0.0.1', port, method, path: target, headers, agent: false }, (res) => {
      const chunks = [];
      res.on('data', (chunk) => chunks.push(chunk));
      res.on('end', () => resolve({ status: res.statusCode, headers: normalizeHeaders(res.rawHeaders), body: Buffer.concat(chunks) }));
    });
    req.on('error', reject);
    req.end(body);
  });
}

function normalizeHeaders(rawHeaders) {
  const headers = new Map();
  for (let i = 0; i < rawHeaders.length; i += 2) {
    const name = rawHeaders[i].toLowerCase();
    if (IGNORED_HEADERS.has(name)) continue;
    headers.set(name, headers.has(name) ? `${headers.get(name)}, ${rawHeaders[i + 1]}` : rawHeaders[i + 1]);
  }
  return headers;
}

/**
 * The response with the case's `mask` applied: `{ "body": [[regex, replacement], ...],
 * "headers": { "<lower-case name>": [[regex, replacement], ...] } }`, each regex
 * replaced globally (`String.prototype.replace` with the `g` flag). Without a mask the
 * response is compared as it is.
 */
export function mask(testCase, response) {
  const { mask: rules } = testCase;
  if (!rules) return response;
  const apply = (text, pairs = []) =>
    pairs.reduce((value, [pattern, replacement]) => value.replace(new RegExp(pattern, 'g'), replacement), text);
  const headers = new Map(response.headers);
  for (const [name, pairs] of Object.entries(rules.headers ?? {})) {
    if (headers.has(name)) headers.set(name, apply(headers.get(name), pairs));
  }
  const body = rules.body ? Buffer.from(apply(response.body.toString(), rules.body)) : response.body;
  return { ...response, headers, body };
}

export function compare(expected, actual) {
  const differences = [];
  if (expected.status !== actual.status) {
    differences.push(`status: nest ${expected.status}, nest-ultrafast ${actual.status}`);
  }
  for (const name of new Set([...expected.headers.keys(), ...actual.headers.keys()])) {
    const [e, a] = [expected.headers.get(name), actual.headers.get(name)];
    if (e !== a) differences.push(`header ${name}: nest ${show(e)}, nest-ultrafast ${show(a)}`);
  }
  if (!expected.body.equals(actual.body)) {
    differences.push(`body: nest ${show(expected.body.toString())}, nest-ultrafast ${show(actual.body.toString())}`);
  }
  return differences;
}

function show(value) {
  return value === undefined ? '(absent)' : JSON.stringify(value);
}
