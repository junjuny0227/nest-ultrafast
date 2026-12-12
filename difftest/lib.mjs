// Shared differential-test logic: start the oracle (real Nest on Node.js) and the
// candidate (the nest-ultrafast binary), send both the same requests and compare status,
// headers and body byte for byte. Used by difftest/run.mjs and corpus/run.mjs.
//
// Normalization (docs/difftest.md): header names are compared lower-cased and in any
// order; `date` (time-dependent) and the hop-by-hop `connection`/`keep-alive` are
// dropped. Nothing else is normalized.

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
 */
export async function runCases(appDir, cases, { entry = 'dist/main.js', log = console.log } = {}) {
  const [oraclePort, candidatePort] = [await freePort(), await freePort()];
  const oracle = await start('nest (node)', process.execPath, [entry], appDir, oraclePort);
  let candidate;
  try {
    candidate = await start('nest-ultrafast', path.join(appDir, 'dist', 'app'), [], appDir, candidatePort);
  } catch (error) {
    stop(oracle.child);
    throw error;
  }
  log(`   ready: nest ${oracle.readyMs} ms, nest-ultrafast ${candidate.readyMs} ms (spawn to first TCP accept)`);

  let mismatches = 0;
  try {
    for (const testCase of cases) {
      const [expected, actual] = await Promise.all([request(oraclePort, testCase), request(candidatePort, testCase)]);
      const differences = compare(expected, actual);
      if (differences.length === 0) {
        log(`   ok   ${testCase.name}`);
      } else {
        mismatches++;
        log(`   FAIL ${testCase.name}  (${testCase.method} ${testCase.path})`);
        for (const line of differences) log(`        ${line}`);
      }
    }
  } finally {
    stop(oracle.child);
    stop(candidate.child);
  }
  log(`   ${cases.length - mismatches}/${cases.length} matched`);
  return mismatches;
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
  const started = performance.now();
  const child = spawn(command, args, { cwd, env: { ...process.env, PORT: String(port), NO_COLOR: '1' }, stdio: ['ignore', 'ignore', 'pipe'] });
  children.add(child);
  let stderr = '';
  child.stderr.on('data', (chunk) => { stderr += chunk; });
  child.on('error', (error) => { stderr += String(error); });
  const deadline = started + 30_000;
  while (!(await canConnect(port))) {
    if (child.exitCode !== null || child.signalCode !== null || performance.now() > deadline) {
      stop(child);
      throw new Error(`${label} did not start on port ${port}:\n${stderr}`);
    }
    await new Promise((resolve) => setTimeout(resolve, 5));
  }
  return { child, readyMs: Math.round(performance.now() - started) };
}

function stop(child) {
  child.kill('SIGTERM');
  children.delete(child);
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

function request(port, { method, path: target, headers = {}, body }) {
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
