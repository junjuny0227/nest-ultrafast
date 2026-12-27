#!/usr/bin/env node
// Shutdown check: `app.enableShutdownHooks()` in the bootstrap app. For each signal, real
// Nest and the nest-ultrafast binary are started, asked for /api/v1/log (the init hooks),
// sent the signal, and must print the same hook lines in the same order (Nest's own
// `[Nest]` logger lines dropped) and end the same way: killed by the signal, which Nest
// re-raises after `onApplicationShutdown` (`process.kill(process.pid, signal)`).
//
//   node difftest/shutdown.mjs                  # SIGTERM, SIGINT, SIGHUP (engine mode)
//   node difftest/shutdown.mjs SIGINT           # one signal
//   node difftest/shutdown.mjs --native         # the app built with `build --native`
//
// `--engine` is accepted and changes nothing: engine mode is the default.
//
// One more scenario (M20) runs with every signal list: sample 28-sse
// (`forceCloseConnections: true`) is sent SIGTERM while a client reads its event stream.
// ExpressAdapter destroys the open connection before `server.close()`, so the process
// ends instead of waiting for the client: compared are how it ended and what the client
// got (the events before the signal, then the connection closed without the chunked
// body's end).
//
// And one (M23) for what an application answers while it shuts down: `shutdown-answers`
// has two slow hooks, and raw clients (`CLIENTS`) send requests of each kind before the
// signal and during either hook. From @nestjs/platform-express 12.7.0 on, answers have
// `Connection: close` from the signal on and end their connection; before, connections
// live on. Compared are each client's bytes (without `Date`, `Connection: keep-alive` and
// `Keep-Alive`), whether its connection closed while the hooks still ran, which handlers
// ran, the hook lines and the end of the process.

import { createHash } from 'node:crypto';
import { spawn } from 'node:child_process';
import http from 'node:http';
import net from 'node:net';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { buildOracle, run } from './lib.mjs';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const appDir = path.join(root, 'difftest', 'apps', 'bootstrap');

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

async function observe(command, args, signal) {
  const port = await freePort();
  const child = spawn(command, args, { cwd: appDir, env: { ...process.env, PORT: String(port), NO_COLOR: '1' } });
  let stdout = '';
  child.stdout.on('data', (chunk) => { stdout += chunk; });
  child.stderr.resume();
  const ended = new Promise((resolve) => child.once('exit', (code, sig) => resolve({ code, signal: sig })));
  const deadline = Date.now() + 10_000;
  while (!(await canConnect(port))) {
    if (Date.now() > deadline) {
      child.kill('SIGKILL');
      throw new Error(`${command} did not listen on ${port}`);
    }
    await new Promise((resolve) => setTimeout(resolve, 10));
  }
  const body = await new Promise((resolve, reject) => {
    http.get({ host: '127.0.0.1', port, path: '/api/v1/log', agent: false }, (res) => {
      let text = '';
      res.on('data', (chunk) => { text += chunk; });
      res.on('end', () => resolve(text));
    }).on('error', reject);
  });
  child.kill(signal);
  const exit = await ended;
  const lines = stdout.split('\n').filter((line) => line && !line.startsWith('[Nest]') && !line.startsWith('Application is running'));
  return { body, exit, lines };
}

/** Sample 28-sse sent SIGTERM while a client reads `/sse` (see the top). */
async function observeStream(command, args) {
  const dir = path.join(root, 'difftest', 'apps', 'sample-28-sse');
  const port = await freePort();
  const child = spawn(command, args, { cwd: dir, env: { ...process.env, PORT: String(port), NO_COLOR: '1' } });
  child.stdout.resume();
  child.stderr.resume();
  const ended = new Promise((resolve) => child.once('exit', (code, sig) => resolve({ code, signal: sig })));
  const deadline = Date.now() + 10_000;
  while (!(await canConnect(port))) {
    if (Date.now() > deadline) {
      child.kill('SIGKILL');
      throw new Error(`${command} did not listen on ${port}`);
    }
    await new Promise((resolve) => setTimeout(resolve, 10));
  }
  let received = '';
  let closed = false;
  const socket = net.connect(port, '127.0.0.1', () => socket.write('GET /sse HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n'));
  socket.on('data', (data) => { received += data.toString('latin1'); });
  socket.on('error', () => {});
  socket.on('close', () => { closed = true; });
  await new Promise((resolve) => setTimeout(resolve, 1500));
  child.kill('SIGTERM');
  const exit = await Promise.race([ended, new Promise((resolve) => setTimeout(() => resolve(null), 5000))]);
  if (!exit) child.kill('SIGKILL');
  await new Promise((resolve) => setTimeout(resolve, 100));
  socket.destroy();
  const body = received.slice(received.indexOf('\r\n\r\n') + 4);
  return {
    exit: exit ?? 'still running 5 s after SIGTERM',
    events: (body.match(/\nid: /g) ?? []).length,
    closedByServer: closed,
    endedChunked: body.endsWith('0\r\n\r\n'),
  };
}

const request = (method, target, ...headers) => [`${method} ${target} HTTP/1.1`, 'Host: localhost', ...headers, '', ''].join('\r\n');
const get = (target, ...headers) => request('GET', target, ...headers);
const post = (target, type, length, ...headers) => request('POST', target, `Content-Type: ${type}`, `Content-Length: ${length}`, ...headers);
const FIRST = ['before', 0, get('/now/first')];
/** The ETag of `GET /now/:row`. */
const NOW = `W/"3-${createHash('sha1').update('now').digest('base64').slice(0, 27)}"`;
/** A connection that was used before the signal, and `bytes` in the first hook. */
const idle = (bytes) => [FIRST, ['onModuleDestroy', 200, bytes]];

/**
 * What each client sends: `[when, ms, bytes]`, so many milliseconds after `when` began (a
 * hook, or `before` the signal, which follows 300 ms later).
 */
const CLIENTS = {
  'a handler that ends in onModuleDestroy': [['before', 0, get('/after/900/a')]],
  'a handler that ends in beforeApplicationShutdown': [['before', 0, get('/after/2500/b')]],
  'a handler that ends after the server closed': [['before', 0, get('/after/4300/c')]],
  'a request behind a slow one': [['before', 0, get('/after/900/d1') + get('/now/d2')]],
  'a request behind a slow one that outlives the hooks': [['before', 0, get('/after/4300/e1') + get('/now/e2')]],
  'an idle connection': [FIRST],
  'a request in onModuleDestroy': idle(get('/now/f')),
  'a request in beforeApplicationShutdown': [FIRST, ['beforeApplicationShutdown', 200, get('/now/g')]],
  'the first request of a connection': [['before', 0, ''], ['onModuleDestroy', 200, get('/now/h')]],
  'a new connection in onModuleDestroy': [['onModuleDestroy', 200, get('/now/i')]],
  'a new connection in beforeApplicationShutdown': [['beforeApplicationShutdown', 200, get('/now/j')]],
  'three requests in one piece': idle(get('/now/k1') + get('/nothing') + get('/now/k3')),
  HEAD: idle(request('HEAD', '/now/l')),
  204: idle(get('/nothing')),
  304: idle(get('/now/m', `If-None-Match: ${NOW}`)),
  404: idle(get('/nope')),
  'a CORS preflight': idle(request('OPTIONS', '/now/n', 'Origin: http://a', 'Access-Control-Request-Method: GET')),
  'an answer of middleware': idle(get('/early')),
  'a body': idle(`${post('/body', 'application/json', 7)}{"a":1}`),
  'a body no parser takes': idle(`${post('/body', 'application/json', 2)}{"`),
  'a body that began before the signal': [['before', 0, `${post('/body', 'application/json', 7)}{"a"`], ['onModuleDestroy', 200, ':1}']],
  'Expect: 100-continue': [FIRST, ['onModuleDestroy', 200, post('/body', 'application/json', 7, 'Expect: 100-continue')], ['onModuleDestroy', 500, '{"a":1}']],
  "Node's own 417": idle(get('/now/o', 'Expect: a')),
  "Node's own 400": idle('GET /now/p HTTP/1.1\r\n\r\n'),
  'HTTP/1.0 with keep-alive': idle('GET /now/q HTTP/1.0\r\nConnection: keep-alive\r\n\r\n'),
  'Connection: close': idle(get('/now/r', 'Connection: close')),
  'an event stream that ends in onModuleDestroy, a request later': [['before', 0, get('/events/5')], ['onModuleDestroy', 700, get('/now/s')]],
  'an event stream that ends after the server closed': [['before', 0, get('/events/40')]],
  'an event stream of onModuleDestroy, a request later': [FIRST, ['onModuleDestroy', 200, get('/events/3')], ['onModuleDestroy', 1000, get('/now/t')]],
  'a request behind an event stream': idle(get('/events/3') + get('/now/u')),
  'HEAD of an event stream': idle(request('HEAD', '/events/3')),
};

/** What the clients of `shutdown-answers` get from a server that is sent SIGTERM. */
async function observeAnswers(command, args, cwd) {
  const port = await freePort();
  const child = spawn(command, args, { cwd, env: { ...process.env, PORT: String(port), NO_COLOR: '1' } });
  let stdout = '';
  child.stdout.on('data', (chunk) => { stdout += chunk; });
  child.stderr.resume();
  const ended = new Promise((resolve) => child.once('exit', (code, sig) => resolve({ code, signal: sig })));
  const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
  const until = async (done, what) => {
    const deadline = Date.now() + 30_000;
    while (!(await done())) {
      if (Date.now() > deadline) {
        child.kill('SIGKILL');
        throw new Error(`${command}: no ${what}`);
      }
      await sleep(5);
    }
  };
  await until(() => canConnect(port), `server on ${port}`);
  const printed = (text) => until(() => stdout.includes(text), `line \`${text}\``);
  const when = {
    before: Promise.resolve(),
    onModuleDestroy: printed('onModuleDestroy begins'),
    beforeApplicationShutdown: printed('beforeApplicationShutdown SIGTERM begins'),
  };
  let hooksEnded = Infinity;
  const hooks = printed('beforeApplicationShutdown ends').then(() => { hooksEnded = Date.now(); });
  const clients = Object.entries(CLIENTS).map(async ([name, steps]) => {
    let text = '';
    let closed = null;
    let socket = null;
    for (const [phase, ms, bytes] of steps) {
      await when[phase];
      await sleep(ms);
      socket ??= net.connect({ port, host: '127.0.0.1', allowHalfOpen: true })
        .on('data', (data) => { text += data.toString('latin1'); })
        .on('error', () => { closed ??= Date.now(); })
        .on('end', () => { closed ??= Date.now(); });
      if (bytes && closed === null) socket.write(bytes);
    }
    await until(() => closed !== null, `end of the connection of \`${name}\``);
    socket.destroy();
    await hooks;
    const answer = text
      .replace(/(?<=\r\n)[A-Za-z-]+(?=: )/g, (header) => header.toLowerCase())
      .replace(/\r\n(date|keep-alive): [^\r]*/g, '')
      .replace(/\r\nconnection: keep-alive/g, '')
      .replace(/(?<=\r\n)[0-9A-F]+(?=\r\n)/g, (size) => size.toLowerCase());
    // The connections nobody closed before go with the server, right after the hooks.
    return [name, { answer, closed: closed < hooksEnded - 200 ? 'during the hooks' : 'with the server' }];
  });
  await sleep(300);
  child.kill('SIGTERM');
  const answers = Object.fromEntries(await Promise.all(clients));
  const exit = await ended;
  const lines = stdout.split('\n').filter((line) => line && !line.startsWith('[Nest]'));
  return { answers, ran: lines.filter((line) => line.startsWith('RAN ')).sort(), hooks: lines.filter((line) => !line.startsWith('RAN ')), exit };
}

/** Compares the two; how many clients got the same, of how many. */
function compareAnswers(nest, ours) {
  let same = 0;
  for (const name of Object.keys(CLIENTS)) {
    if (JSON.stringify(nest.answers[name]) === JSON.stringify(ours.answers[name])) {
      same += 1;
      continue;
    }
    console.log(`     ${name}`);
    console.log(`       nest:           ${JSON.stringify(nest.answers[name])}`);
    console.log(`       nest-ultrafast: ${JSON.stringify(ours.answers[name])}`);
  }
  const rest = ({ ran, hooks, exit }) => JSON.stringify({ ran, hooks, exit });
  if (rest(nest) !== rest(ours)) {
    console.log(`     nest:           ${rest(nest)}\n     nest-ultrafast: ${rest(ours)}`);
    return { ok: false, same };
  }
  return { ok: same === Object.keys(CLIENTS).length, same };
}

async function main() {
  const args = process.argv.slice(2);
  const native = args.includes('--native');
  if (native && args.includes('--engine')) throw new Error('--native and --engine are two modes: pick one');
  const requested = args.filter((arg) => arg !== '--native' && arg !== '--engine');
  const signals = requested.length > 0 ? requested : ['SIGTERM', 'SIGINT', 'SIGHUP'];
  buildOracle(appDir);
  console.log(native ? 'native mode' : 'engine mode');
  if (!native) run('cargo', ['build', '-q', '--release', '-p', 'nest-ultrafast-engine'], root, 'engine build');
  const mode = native ? ['--native'] : [];
  run('cargo', ['run', '-q', '-p', 'nest-ultrafast-cli', '--', 'build', ...mode, '--app', appDir], root, 'nest-ultrafast build');
  let failed = 0;
  for (const signal of signals) {
    const nest = await observe(process.execPath, ['dist/main.js'], signal);
    const ours = await observe(path.join(appDir, 'dist', 'app'), [], signal);
    const same = JSON.stringify(nest) === JSON.stringify(ours);
    console.log(`${same ? 'ok  ' : 'FAIL'} ${signal}: ${nest.lines.length} hook lines, ended by ${nest.exit.signal ?? `exit ${nest.exit.code}`}`);
    if (!same) {
      failed += 1;
      console.log(`     nest:           ${JSON.stringify(nest)}`);
      console.log(`     nest-ultrafast: ${JSON.stringify(ours)}`);
    }
  }
  const streamDir = path.join(root, 'difftest', 'apps', 'sample-28-sse');
  buildOracle(streamDir);
  run('cargo', ['run', '-q', '-p', 'nest-ultrafast-cli', '--', 'build', ...mode, '--app', streamDir], root, 'nest-ultrafast build');
  const nest = await observeStream(process.execPath, ['dist/main.js']);
  const ours = await observeStream(path.join(streamDir, 'dist', 'app'), []);
  const same = JSON.stringify(nest) === JSON.stringify(ours);
  console.log(`${same ? 'ok  ' : 'FAIL'} SIGTERM with an event stream open (sample 28-sse, forceCloseConnections): ${JSON.stringify(nest)}`);
  if (!same) {
    failed += 1;
    console.log(`     nest-ultrafast: ${JSON.stringify(ours)}`);
  }
  const answersDir = path.join(root, 'difftest', 'apps', 'shutdown-answers');
  buildOracle(answersDir);
  run('cargo', ['run', '-q', '-p', 'nest-ultrafast-cli', '--', 'build', ...mode, '--app', answersDir], root, 'nest-ultrafast build');
  const [theirs, own] = [await observeAnswers(process.execPath, ['dist/main.js'], answersDir), await observeAnswers(path.join(answersDir, 'dist', 'app'), [], answersDir)];
  const { ok, same: equal } = compareAnswers(theirs, own);
  if (!ok) failed += 1;
  const early = Object.values(theirs.answers).filter(({ closed }) => closed === 'during the hooks').length;
  console.log(`${ok ? 'ok  ' : 'FAIL'} SIGTERM with clients in every phase (shutdown-answers): ${equal}/${Object.keys(CLIENTS).length} clients, ${early} connections closed during the hooks`);
  console.log(`${signals.length + 2 - failed}/${signals.length + 2} matched`);
  process.exitCode = failed > 0 ? 1 : 0;
}

main().catch((error) => {
  console.error(error.message);
  process.exitCode = 2;
});