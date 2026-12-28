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
// A case with `"stdout": true` also compares what the server wrote to stdout while it
// was answered (`console.log` in a handler or an event listener), from the request
// until the output has been quiet for STDOUT_SETTLE_MS.
//
// A case with `"jwt": { "secret": "..." }` answers with JSON Web Tokens whose `iat` is
// the second each server signed them in. Instead of a mask, each token in the body is
// VERIFIED (HMAC with the case's secret, on both sides), its header compared as it is,
// its claims compared in order and value except `iat`, `exp` and `nbf`; `iat` must lie
// in the second range of that server's request, and `exp - iat` and `nbf - iat` must be
// equal on both sides. Then the tokens are replaced by `<jwt #n>` and the rest compared
// byte for byte; an `etag` header is checked to be Express's weak ETag of its own body
// and left out (it hashes the token). See `compareJwt`.
//
// A case with `"write": { "views/a.hbs": "text", "views/b.hbs": null }` changes files of the
// app before its request (null: removes the file), for both servers at once: views are read
// while the application runs. They are put back after the last case. A value may also be
// `{ "text": "...", "mtime": "2026-01-02T03:04:05.678Z", "mode": "000" }`, each optional, for
// a file (or, without `text`, a directory) that has to have that time or those permissions.
//
// A case with `"sse": { "ms": n, "closeAfterMs": m, "bucketMs": b }` reads an event stream
// (M20) over a raw socket for `ms` milliseconds (closing it after `closeAfterMs`, if set,
// as a client that goes away). Its body is compared as a transcript: the response head
// line by line in order (names lower-cased, the value of `Date` left out, and of an
// answer that is no event stream, `Connection` and `Keep-Alive` as above), then each chunk of the chunked
// body with the `b`-millisecond bucket (default 100) of the time it arrived, and `end`
// for the last chunk. Chunk sizes are compared as numbers: hyper writes their hexadecimal
// digits in upper case, Node in lower case (docs/diagnostics.md, Known differences).
// Chunk boundaries are compared only when the oracle's Node.js coalesces chunked writes as
// the binary does (SSE_CHUNKS: nodejs/node#64987, in 26.9.0 and 24.22.0): older releases
// send each write as a chunk of its own where those send what was written before the next
// tick as one. Under such a Node, consecutive chunks that arrived in the same bucket are
// joined on both sides, so the body's bytes, their order and the bucket each arrived in
// are still compared, only not where one chunk ends within a bucket (docs/diagnostics.md,
// Known differences).

import { spawn, spawnSync } from 'node:child_process';
import crypto from 'node:crypto';
import fs from 'node:fs';
import http from 'node:http';
import net from 'node:net';
import path from 'node:path';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';

const IGNORED_HEADERS = new Set(['date', 'connection', 'keep-alive']);
const STDOUT_SETTLE_MS = 100;
const children = new Set();
/**
 * Whether event-stream transcripts keep every chunk boundary. The oracle is this process's
 * Node.js: releases with nodejs/node#64987 ("http: coalesce chunked writes during
 * auto-corking": 26.9.0 and later, 24.22.0 and later 24.x) send what was written before the
 * next tick as one chunk, as the binary does; the others (every 22.x and 25.x, 24 before
 * 24.22.0, 26 before 26.9.0) send each write as a chunk of its own (measured on 22.24.0,
 * 24.21.0, 25.9.0, 26.0.0 and 26.8.0 against 24.22.0, 24.23.0, 24.24.0, 26.9.0 and 26.15.0).
 */
export const SSE_CHUNKS = coalescesChunks(process.versions.node);

function coalescesChunks(version) {
  const [major, minor] = version.split('.').map(Number);
  return major === 26 ? minor >= 9 : major > 26 || (major === 24 && minor >= 22);
}

/** Compiles the app with its own TypeScript into `dist/` (the oracle build). */
export function buildOracle(appDir) {
  generatePrisma(appDir);
  const cli = path.join(appDir, 'nest-cli.json');
  const { plugins, builder } = (fs.existsSync(cli) && JSON.parse(fs.readFileSync(cli, 'utf8')).compilerOptions) || {};
  if (plugins?.length > 0 || builder) {
    // `nest build` with the compiler plugins (@nestjs/swagger's) or another builder, as
    // ./nest-build.mjs does it.
    run(process.execPath, [path.join(import.meta.dirname, 'nest-build.mjs'), appDir], appDir, `oracle build (nest build, ${builder ?? 'tsc'} builder)`);
    return;
  }
  const tsc = createRequire(path.join(appDir, 'package.json')).resolve('typescript/bin/tsc');
  // `--incremental false`: a stale .tsbuildinfo would otherwise make tsc skip emitting
  // when dist/ was deleted, and the oracle would fail to start.
  run(process.execPath, [tsc, '-p', 'tsconfig.build.json', '--incremental', 'false'], appDir, 'oracle build (tsc)');
  copyAssets(appDir);
}

/**
 * The `assets` of nest-cli.json that `nest build` copies next to the compiled code
 * (sample 28-sse's `**\/*.html`): files under `sourceRoot` (default `src`) whose name
 * ends with the pattern's extension, to the same place under `dist/`. Only patterns
 * `**\/*.<ext>` are read; any other throws.
 */
function copyAssets(appDir) {
  const cli = path.join(appDir, 'nest-cli.json');
  if (!fs.existsSync(cli)) return;
  const config = JSON.parse(fs.readFileSync(cli, 'utf8'));
  const sourceRoot = path.join(appDir, config.sourceRoot ?? 'src');
  for (const pattern of config.compilerOptions?.assets ?? []) {
    const match = typeof pattern === 'string' ? /^\*\*\/\*(\.[A-Za-z0-9]+)$/.exec(pattern) : null;
    if (!match) throw new Error(`${cli}: the asset ${JSON.stringify(pattern)} is not a \`**/*.<ext>\` pattern, which is all difftest copies`);
    for (const file of fs.readdirSync(sourceRoot, { recursive: true })) {
      if (!file.endsWith(match[1])) continue;
      const target = path.join(appDir, 'dist', file);
      fs.mkdirSync(path.dirname(target), { recursive: true });
      fs.copyFileSync(path.join(sourceRoot, file), target);
    }
  }
}

/**
 * `prisma generate` for an app with a Prisma schema (`prisma/schema.prisma`): the
 * prisma-client-js generator writes the client both the oracle and nest-ultrafast read
 * (`node_modules/.prisma/client` next to the installed `@prisma/client`). It reads the
 * schema only: no database, no network (update checks are off).
 */
export function generatePrisma(appDir) {
  const schema = path.join(appDir, 'prisma', 'schema.prisma');
  if (!fs.existsSync(schema)) return;
  const cli = createRequire(path.join(appDir, 'package.json')).resolve('prisma/build/index.js');
  const result = spawnSync(process.execPath, [cli, 'generate', '--schema', schema], {
    cwd: appDir,
    env: { ...process.env, CHECKPOINT_DISABLE: '1', PRISMA_HIDE_UPDATE_MESSAGE: '1' },
    stdio: ['ignore', 'pipe', 'inherit'],
  });
  if (result.status !== 0) throw new Error(`prisma generate failed (exit ${result.status ?? result.signal})`);
}

/**
 * Starts both servers from `appDir` (`node <entry>` and `dist/app`), sends every case to
 * both in file order and prints `ok`/`FAIL` lines. Returns the number of mismatches.
 *
 * Without `port`, both servers run at once on free ports passed as `PORT`. An app that
 * listens on a fixed port (most nestjs/nest samples: `app.listen(3000)`) gets `port`:
 * then the oracle runs alone and answers every case, then the candidate does. `env`
 * adds variables to the environment both start with, `sides` (`{ oracle, candidate }`)
 * variables of one side only (each side's own database, difftest/db.mjs). `after()`,
 * called once both servers have stopped, returns more checks (`[{ name, differences }]`)
 * that count as cases.
 */
export async function runCases(appDir, cases, { entry = 'dist/main.js', port, log = console.log, env = {}, sides = {}, after } = {}) {
  const startOracle = (p) => start('nest (node)', process.execPath, [entry], appDir, p, { ...env, ...sides.oracle });
  const startCandidate = (p) => start('nest-ultrafast', path.join(appDir, 'dist', 'app'), [], appDir, p, { ...env, ...sides.candidate });
  if (port !== undefined && cases.some((testCase) => testCase.write)) throw new Error('a case with `write` needs both servers at once (no fixed port)');
  const files = appFiles(appDir);
  let expected;
  let actual;
  if (port === undefined) {
    const [oraclePort, candidatePort] = await freePorts(2);
    const oracle = await startOracle(oraclePort);
    let candidate;
    try {
      candidate = await startCandidate(candidatePort);
      log(`   ready: nest ${oracle.readyMs} ms, nest-ultrafast ${candidate.readyMs} ms (spawn to first TCP accept)`);
      [expected, actual] = [[], []];
      for (const testCase of cases) {
        files.write(testCase.write);
        const pair = await Promise.all([request(oracle, oraclePort, testCase), request(candidate, candidatePort, testCase)]);
        expected.push(pair[0]);
        actual.push(pair[1]);
      }
    } finally {
      await stop(oracle.child);
      if (candidate) await stop(candidate.child);
      files.restore();
    }
  } else {
    const oracle = await startOracle(port);
    try { expected = await requestAll(oracle, port, cases); } finally { await stop(oracle.child); }
    const candidate = await startCandidate(port);
    try { actual = await requestAll(candidate, port, cases); } finally { await stop(candidate.child); }
    log(`   ready: nest ${oracle.readyMs} ms, nest-ultrafast ${candidate.readyMs} ms (spawn to first TCP accept, one after the other on port ${port})`);
  }

  if (cases.some((testCase) => testCase.sse)) {
    log(SSE_CHUNKS
      ? `   event streams: chunk boundaries compared (Node.js ${process.versions.node})`
      : `   event streams: chunk boundaries not compared under Node.js ${process.versions.node}, chunks of one time bucket joined (Node.js 24.22.0 and 26.9.0 and later frame them as the binary does)`);
  }
  let mismatches = 0;
  cases.forEach((testCase, i) => {
    const jwt = compareJwt(testCase, mask(testCase, expected[i]), mask(testCase, actual[i]));
    const differences = [...jwt.differences, ...compare(jwt.expected, jwt.actual)];
    if (differences.length === 0) {
      log(`   ok   ${testCase.name}`);
    } else {
      mismatches++;
      log(`   FAIL ${testCase.name}  (${testCase.method} ${testCase.path})`);
      for (const line of differences) log(`        ${line}`);
    }
  });
  const checks = after ? await after() : [];
  for (const check of checks) {
    if (check.differences.length === 0) {
      log(`   ok   ${check.name}`);
    } else {
      mismatches++;
      log(`   FAIL ${check.name}`);
      for (const line of check.differences) log(`        ${line}`);
    }
  }
  const total = cases.length + checks.length;
  log(`   ${total - mismatches}/${total} matched`);
  return mismatches;
}

/** The files of `write` cases: `write()` changes them, `restore()` puts them back. */
function appFiles(appDir) {
  const before = new Map();
  const modes = new Map();
  const put = (file, text) => {
    if (text === null) return fs.rmSync(file, { force: true });
    fs.mkdirSync(path.dirname(file), { recursive: true });
    fs.writeFileSync(file, text);
  };
  return {
    write(changes = {}) {
      for (const [name, text] of Object.entries(changes)) {
        const file = path.join(appDir, name);
        const change = typeof text === 'object' && text !== null ? text : { text };
        if (change.text !== undefined) {
          if (!before.has(file)) before.set(file, fs.existsSync(file) ? fs.readFileSync(file) : null);
          put(file, change.text);
        }
        if (change.mtime) fs.utimesSync(file, new Date(change.mtime), new Date(change.mtime));
        if (change.mode) {
          if (!modes.has(file)) modes.set(file, fs.statSync(file).mode);
          fs.chmodSync(file, parseInt(change.mode, 8));
        }
      }
    },
    restore() {
      for (const [file, mode] of modes) if (fs.existsSync(file)) fs.chmodSync(file, mode);
      for (const [file, content] of before) {
        put(file, content);
        // A directory only a case made.
        const dir = path.dirname(file);
        if (content === null && dir !== appDir && fs.existsSync(dir) && fs.readdirSync(dir).length === 0) fs.rmdirSync(dir);
      }
      before.clear();
    },
  };
}

async function requestAll(server, port, cases) {
  const responses = [];
  for (const testCase of cases) responses.push(await request(server, port, testCase));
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

async function start(label, command, args, cwd, port, env = {}) {
  if (await canConnect(port)) throw new Error(`${label}: port ${port} is already in use`);
  const started = performance.now();
  const child = spawn(command, args, { cwd, env: { ...process.env, ...env, PORT: String(port), NO_COLOR: '1' }, stdio: ['ignore', 'pipe', 'pipe'] });
  children.add(child);
  const output = { stdout: '', last: performance.now() };
  child.stdout.setEncoding('utf8');
  child.stdout.on('data', (chunk) => { output.stdout += chunk; output.last = performance.now(); });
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
  return { child, output, readyMs: Math.round(performance.now() - started) };
}

/** What the server writes to stdout from now until it has been quiet for a while. */
function captureStdout(server) {
  const from = server.output.stdout.length;
  return async () => {
    for (;;) {
      const quiet = performance.now() - server.output.last;
      if (quiet >= STDOUT_SETTLE_MS) break;
      await new Promise((resolve) => setTimeout(resolve, STDOUT_SETTLE_MS - quiet));
    }
    return server.output.stdout.slice(from);
  };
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

/**
 * `count` distinct free ports. Every probe stays open until all are picked: closing one
 * before the next `listen(0)` lets the kernel hand the same port out twice, and then the
 * candidate found the oracle on its port (drift run 49656557365, "port … is already in use").
 */
async function freePorts(count) {
  const servers = [];
  try {
    for (let i = 0; i < count; i++) {
      servers.push(await new Promise((resolve, reject) => {
        const server = net.createServer();
        server.once('error', reject);
        server.listen(0, '127.0.0.1', () => resolve(server));
      }));
    }
    return servers.map((server) => server.address().port);
  } finally {
    await Promise.all(servers.map((server) => new Promise((resolve) => server.close(resolve))));
  }
}

async function request(server, port, testCase) {
  const stdout = testCase.stdout ? captureStdout(server) : undefined;
  const one = testCase.sse ? requestEvents : requestOne;
  const response = testCase.concurrent
    ? combine(await Promise.all(Array.from({ length: testCase.concurrent }, () => one(port, testCase))))
    : await one(port, testCase);
  if (stdout) {
    server.output.last = Math.max(server.output.last, performance.now());
    response.stdout = await stdout();
  }
  return response;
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

/**
 * A case's request body: `body` (a string), `bodyBase64`, or `multipart`, a
 * `multipart/form-data` body built from `{ boundary, parts: [{ name, filename,
 * type, content | contentBase64 | contentFile | fill: [byte, length], headers }],
 * preamble, epilogue, close }`: each part `--boundary\r\n`, its headers (`headers`
 * as written, else `Content-Disposition` from `name` and `filename` and `Content-Type`
 * from `type`), a blank line and its content; then `--boundary--\r\n` unless `close`
 * is false. `contentFile` is relative to difftest/.
 *
 * Or `nested`, a value that nests deeply: `[open, levels, leaf, close]` between `before`
 * and `after` (strings, optional).
 */
export function requestBody(testCase) {
  if (testCase.bodyBase64 !== undefined) return Buffer.from(testCase.bodyBase64, 'base64');
  if (testCase.nested !== undefined) {
    const [open, levels, leaf, close] = testCase.nested;
    return `${testCase.before ?? ''}${open.repeat(levels)}${leaf}${close.repeat(levels)}${testCase.after ?? ''}`;
  }
  const form = testCase.multipart;
  if (!form) return testCase.body;
  const chunks = [Buffer.from(form.preamble ?? '', 'latin1')];
  for (const part of form.parts) {
    chunks.push(Buffer.from(`--${form.boundary}\r\n`, 'latin1'));
    if (part.headers !== undefined) {
      chunks.push(Buffer.from(part.headers, 'utf8'));
    } else {
      const filename = part.filename === undefined ? '' : `; filename="${part.filename}"`;
      chunks.push(Buffer.from(`Content-Disposition: form-data; name="${part.name}"${filename}\r\n`, 'utf8'));
      if (part.type !== undefined) chunks.push(Buffer.from(`Content-Type: ${part.type}\r\n`, 'utf8'));
    }
    chunks.push(Buffer.from('\r\n', 'latin1'));
    if (part.contentBase64 !== undefined) chunks.push(Buffer.from(part.contentBase64, 'base64'));
    else if (part.contentFile !== undefined) chunks.push(fs.readFileSync(path.join(path.dirname(fileURLToPath(import.meta.url)), part.contentFile)));
    else if (part.fill !== undefined) chunks.push(Buffer.alloc(part.fill[1], part.fill[0]));
    else chunks.push(Buffer.from(part.content ?? '', 'utf8'));
    chunks.push(Buffer.from('\r\n', 'latin1'));
  }
  if (form.close !== false) chunks.push(Buffer.from(`--${form.boundary}--\r\n`, 'latin1'));
  chunks.push(Buffer.from(form.epilogue ?? '', 'latin1'));
  return Buffer.concat(chunks);
}

function requestOne(port, testCase) {
  const { method, path: target } = testCase;
  const body = requestBody(testCase);
  const headers = { ...(testCase.headers ?? {}) };
  if (testCase.multipart && !Object.keys(headers).some((h) => h.toLowerCase() === 'content-type')) {
    headers['content-type'] = `multipart/form-data; boundary=${testCase.multipart.boundary}`;
  }
  return new Promise((resolve, reject) => {
    const sentAt = Date.now();
    const req = http.request({ host: '127.0.0.1', port, method, path: target, headers, agent: false }, (res) => {
      const chunks = [];
      res.on('data', (chunk) => chunks.push(chunk));
      res.on('end', () => resolve({ status: res.statusCode, headers: normalizeHeaders(res.rawHeaders), body: Buffer.concat(chunks), window: [sentAt, Date.now()] }));
    });
    req.on('error', reject);
    // A server that hangs is a failure, not a run that never ends.
    req.setTimeout(60_000, () => req.destroy(new Error(`no answer to ${method ?? 'GET'} ${target} in 60 s`)));
    req.end(body);
  });
}

/**
 * An event stream's request (`testCase.sse`, see the top of this file): what arrived on
 * a raw socket, as `{ status, headers, body }` with the transcript as the body.
 */
function requestEvents(port, testCase) {
  const { ms, closeAfterMs, bucketMs = 100 } = testCase.sse;
  const extra = Object.entries(testCase.headers ?? {}).map(([name, value]) => `${name}: ${value}\r\n`).join('');
  return new Promise((resolve) => {
    const started = performance.now();
    const arrivals = [];
    const socket = net.connect(port, '127.0.0.1', () => {
      socket.write(`${testCase.method} ${testCase.path} HTTP/1.1\r\nHost: 127.0.0.1\r\n${extra}\r\n`);
    });
    socket.on('data', (data) => arrivals.push([performance.now() - started, data]));
    socket.on('error', () => {});
    if (closeAfterMs !== undefined) setTimeout(() => socket.destroy(), closeAfterMs);
    setTimeout(() => {
      socket.destroy();
      resolve(transcript(arrivals, bucketMs, testCase.method === 'HEAD'));
    }, ms);
  });
}

/** The transcript of the bytes of an answer (`[ms, Buffer]` as they arrived). */
function transcript(arrivals, bucketMs, head) {
  const all = Buffer.concat(arrivals.map(([, data]) => data));
  // The time the byte at `offset` arrived.
  const timeAt = (offset) => {
    let end = 0;
    for (const [ms, data] of arrivals) {
      end += data.length;
      if (offset < end) return ms;
    }
    return Infinity;
  };
  const bucket = (offset) => `[${Math.round(timeAt(offset) / bucketMs)}]`;
  const headEnd = all.indexOf('\r\n\r\n');
  if (headEnd < 0) return { status: 0, headers: new Map(), body: Buffer.from(`no complete head: ${JSON.stringify(all.toString('latin1'))}`) };
  const [statusLine, ...lines] = all.subarray(0, headEnd).toString('latin1').split('\r\n');
  const fields = lines.map((line) => [line.slice(0, line.indexOf(':')), line.slice(line.indexOf(':') + 1).trim()]);
  const stream = fields.some(([name, value]) => name.toLowerCase() === 'content-type' && value === 'text/event-stream');
  const ignored = stream ? new Set(['date']) : IGNORED_HEADERS;
  const out = [statusLine, ...fields.map(([name, value]) => `${name.toLowerCase()}: ${ignored.has(name.toLowerCase()) ? '(ignored)' : value}`).filter((line, i) => stream || !ignored.has(fields[i][0].toLowerCase()))];
  let offset = headEnd + 4;
  const chunked = fields.some(([name, value]) => name.toLowerCase() === 'transfer-encoding' && value === 'chunked');
  if (!chunked || head) {
    const length = Number(fields.find(([name]) => name.toLowerCase() === 'content-length')?.[1] ?? all.length - offset);
    out.push(`${bucket(offset)} body ${JSON.stringify(all.subarray(offset, offset + (head ? 0 : length)).toString('latin1'))}`);
  } else {
    for (;;) {
      const lineEnd = all.indexOf('\r\n', offset);
      if (lineEnd < 0) {
        if (offset < all.length) out.push(`${bucket(offset)} partial ${JSON.stringify(all.subarray(offset).toString('latin1'))}`);
        break;
      }
      const size = parseInt(all.subarray(offset, lineEnd).toString('latin1'), 16);
      const dataEnd = lineEnd + 2 + size;
      if (dataEnd + 2 > all.length) {
        out.push(`${bucket(offset)} partial ${JSON.stringify(all.subarray(offset).toString('latin1'))}`);
        break;
      }
      if (size === 0) {
        out.push(`${bucket(dataEnd + 1)} end`);
        offset = dataEnd + 2;
        if (offset < all.length) out.push(`after the end: ${JSON.stringify(all.subarray(offset).toString('latin1'))}`);
        break;
      }
      const chunk = { at: bucket(dataEnd + 1), data: all.subarray(lineEnd + 2, dataEnd) };
      const last = out.at(-1);
      if (!SSE_CHUNKS && typeof last === 'object' && last.at === chunk.at) last.data = Buffer.concat([last.data, chunk.data]);
      else out.push(chunk);
      offset = dataEnd + 2;
    }
  }
  const status = Number(statusLine.split(' ')[1]);
  const rendered = out.map((line) => (typeof line === 'string' ? line : `${line.at} ${JSON.stringify(line.data.toString('utf8'))}`));
  return { status, headers: normalizeHeaders(fields.flat()), body: Buffer.from(rendered.join('\n')) };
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
  if (expected.stdout !== actual.stdout) {
    differences.push(`stdout: nest ${show(expected.stdout)}, nest-ultrafast ${show(actual.stdout)}`);
  }
  return differences;
}

function show(value) {
  return value === undefined ? '(absent)' : JSON.stringify(value);
}

/** A JWS in compact form whose header is a JSON object (`eyJ` is `{"`). */
const JWT_PATTERN = /eyJ[A-Za-z0-9_-]*\.[A-Za-z0-9_-]+\.[A-Za-z0-9_-]*/g;
const JWT_HMAC = { HS256: 'sha256', HS384: 'sha384', HS512: 'sha512' };
/** Claims that are seconds counted from the clock of the server that signed. */
const JWT_TIME_CLAIMS = ['iat', 'exp', 'nbf'];

/**
 * The comparison of a case with `jwt: { secret }` (see the top of this file):
 * `{ expected, actual, differences }`, the responses with their tokens replaced by
 * `<jwt #n>` (and the checked `etag` left out) for `compare`, and what differs in the
 * tokens themselves. Responses of other cases are returned as they are.
 */
export function compareJwt(testCase, expected, actual) {
  if (!testCase.jwt) return { expected, actual, differences: [] };
  const { secret } = testCase.jwt;
  if (typeof secret !== 'string' || secret === '') throw new Error(`case ${testCase.name}: \`jwt.secret\` must be a non-empty string`);
  const differences = [];
  const sides = [['nest', expected], ['nest-ultrafast', actual]].map(([label, response]) => {
    const text = response.body.toString();
    const tokens = text.match(JWT_PATTERN) ?? [];
    return { label, response, text, tokens: tokens.map((token) => readJwt(token, secret, label, response.window, differences)) };
  });
  const [e, a] = sides;
  if (e.tokens.length !== a.tokens.length) {
    differences.push(`jwt: nest answered ${e.tokens.length} token(s), nest-ultrafast ${a.tokens.length}`);
  } else if (e.tokens.length === 0) {
    differences.push('jwt: the case expects tokens, but neither answer has one');
  }
  e.tokens.forEach((x, n) => {
    const y = a.tokens[n];
    if (!x?.ok || !y?.ok) return;
    if (x.header !== y.header) differences.push(`jwt #${n}: header: nest ${x.headerText}, nest-ultrafast ${y.headerText}`);
    const [kx, ky] = [Object.keys(x.claims), Object.keys(y.claims)];
    if (kx.join(',') !== ky.join(',')) differences.push(`jwt #${n}: claims in order: nest ${kx.join(',')}, nest-ultrafast ${ky.join(',')}`);
    for (const key of kx) {
      if (JWT_TIME_CLAIMS.includes(key) || !Object.hasOwn(y.claims, key)) continue;
      const [vx, vy] = [JSON.stringify(x.claims[key]), JSON.stringify(y.claims[key])];
      if (vx !== vy) differences.push(`jwt #${n}: claim ${key}: nest ${vx}, nest-ultrafast ${vy}`);
    }
    for (const key of ['exp', 'nbf']) {
      if (!Object.hasOwn(x.claims, key) || !Object.hasOwn(y.claims, key)) continue;
      // Relative to `iat` when there is one, else as they are.
      const base = (claims) => (typeof claims.iat === 'number' ? claims.iat : 0);
      const [dx, dy] = [x.claims[key] - base(x.claims), y.claims[key] - base(y.claims)];
      if (dx !== dy) differences.push(`jwt #${n}: ${key} - iat: nest ${dx}, nest-ultrafast ${dy}`);
    }
  });
  const replaced = ({ response, text, tokens }) => {
    let n = 0;
    const body = Buffer.from(text.replace(JWT_PATTERN, () => `<jwt #${n++}>`));
    const headers = new Map(response.headers);
    // Express's weak ETag hashes the body, token included: check it, then leave it out.
    if (headers.has('etag')) {
      const etag = `W/"${response.body.length.toString(16)}-${crypto.createHash('sha1').update(response.body).digest('base64').substring(0, 27)}"`;
      if (headers.get('etag') === etag) headers.delete('etag');
    }
    return { ...response, headers, body, tokens };
  };
  return { expected: replaced(e), actual: replaced(a), differences };
}

/** A token of one side: verified with the case's secret, its claims within the request's seconds. */
function readJwt(token, secret, label, window, differences) {
  const [header, payload, signature] = token.split('.');
  const fail = (why) => {
    differences.push(`jwt: ${label}'s ${token.slice(0, 24)}...: ${why}`);
    return { ok: false };
  };
  let parsedHeader;
  let claims;
  try {
    parsedHeader = JSON.parse(Buffer.from(header, 'base64url').toString('latin1'));
    claims = JSON.parse(Buffer.from(payload, 'base64url').toString('utf8'));
  } catch (error) {
    return fail(`not JSON (${error.message})`);
  }
  const hash = JWT_HMAC[parsedHeader?.alg];
  if (!hash) return fail(`algorithm ${JSON.stringify(parsedHeader?.alg)} is not one the comparison verifies (HS256, HS384, HS512)`);
  const expected = crypto.createHmac(hash, secret).update(`${header}.${payload}`).digest('base64url');
  if (signature !== expected) return fail("its signature does not verify with the case's secret");
  if (claims === null || typeof claims !== 'object' || Array.isArray(claims)) return fail('its payload is no JSON object');
  if (Object.hasOwn(claims, 'iat')) {
    const [from, to] = window ?? [0, 0];
    if (typeof claims.iat !== 'number' || claims.iat < Math.floor(from / 1000) || claims.iat > Math.floor(to / 1000)) {
      return fail(`iat ${claims.iat} is not a second between the request (${Math.floor(from / 1000)}) and the answer (${Math.floor(to / 1000)})`);
    }
  }
  for (const key of ['exp', 'nbf']) {
    if (Object.hasOwn(claims, key) && typeof claims[key] !== 'number') return fail(`${key} is no number`);
  }
  return { ok: true, header, headerText: JSON.stringify(parsedHeader), claims };
}

