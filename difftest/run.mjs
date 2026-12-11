#!/usr/bin/env node
// Differential test: build an unchanged NestJS app twice, as the real Node.js app
// (the oracle) and with `nest-ultrafast build`, send both the same requests and compare
// status, headers and body byte for byte.
//
//   node difftest/run.mjs                # every app with a cases file
//   node difftest/run.mjs hello-world    # one app
//
// Normalization (docs/difftest.md): header names are compared lower-cased and in any
// order; `date` (time-dependent) and the hop-by-hop `connection`/`keep-alive` are
// dropped. Nothing else is normalized.

import { spawn, spawnSync } from 'node:child_process';
import fs from 'node:fs';
import http from 'node:http';
import net from 'node:net';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const casesDir = path.join(root, 'difftest', 'cases');
const IGNORED_HEADERS = new Set(['date', 'connection', 'keep-alive']);
const children = new Set();

async function main() {
  const requested = process.argv.slice(2);
  const apps = requested.length > 0
    ? requested
    : fs.readdirSync(casesDir).filter((f) => f.endsWith('.json')).map((f) => f.slice(0, -5)).sort();
  let failed = 0;
  for (const app of apps) {
    failed += await runApp(app);
  }
  process.exitCode = failed > 0 ? 1 : 0;
}

async function runApp(app) {
  const appDir = path.join(root, 'difftest', 'apps', app);
  const cases = JSON.parse(fs.readFileSync(path.join(casesDir, `${app}.json`), 'utf8'));
  console.log(`\n== ${app}: ${cases.length} cases`);

  const tsc = createRequire(path.join(appDir, 'package.json')).resolve('typescript/bin/tsc');
  // `--incremental false`: a stale .tsbuildinfo would otherwise make tsc skip emitting
  // when dist/ was deleted, and the oracle would fail to start.
  run(process.execPath, [tsc, '-p', 'tsconfig.build.json', '--incremental', 'false'], appDir, 'oracle build (tsc)');
  run('cargo', ['run', '-q', '-p', 'nest-ultrafast-cli', '--', 'build', '--app', appDir], root, 'nest-ultrafast build');

  const [oraclePort, candidatePort] = [await freePort(), await freePort()];
  const oracle = await start('nest (node)', process.execPath, ['dist/main.js'], appDir, oraclePort);
  const candidate = await start('nest-ultrafast', path.join(appDir, 'dist', 'app'), [], appDir, candidatePort);
  console.log(`   ready: nest ${oracle.readyMs} ms, nest-ultrafast ${candidate.readyMs} ms (spawn to first TCP accept)`);

  let mismatches = 0;
  for (const testCase of cases) {
    const [expected, actual] = await Promise.all([request(oraclePort, testCase), request(candidatePort, testCase)]);
    const differences = compare(expected, actual);
    if (differences.length === 0) {
      console.log(`   ok   ${testCase.name}`);
    } else {
      mismatches++;
      console.log(`   FAIL ${testCase.name}  (${testCase.method} ${testCase.path})`);
      for (const line of differences) console.log(`        ${line}`);
    }
  }
  stop(oracle.child);
  stop(candidate.child);
  console.log(`   ${cases.length - mismatches}/${cases.length} matched`);
  return mismatches;
}

function run(command, args, cwd, label) {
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
  const deadline = started + 30_000;
  while (!(await canConnect(port))) {
    if (child.exitCode !== null || performance.now() > deadline) {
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

function compare(expected, actual) {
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

for (const signal of ['SIGINT', 'SIGTERM']) {
  process.on(signal, () => {
    for (const child of children) child.kill('SIGTERM');
    process.exit(130);
  });
}

main().catch((error) => {
  for (const child of children) child.kill('SIGTERM');
  console.error(error.message);
  process.exitCode = 2;
});
