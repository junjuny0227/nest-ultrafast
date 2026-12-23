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
  console.log(`${signals.length + 1 - failed}/${signals.length + 1} matched`);
  process.exitCode = failed > 0 ? 1 : 0;
}

main().catch((error) => {
  console.error(error.message);
  process.exitCode = 2;
});