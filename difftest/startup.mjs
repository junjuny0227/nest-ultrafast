#!/usr/bin/env node
// Startup check: what the bootstrap of an app does before and right after it listens,
// compared with real Nest. Each scenario starts real Nest (`node dist/main.js`) and the
// nest-ultrafast binary of a difftest app, one after the other on the same port, and
// compares whether it listens, its exit status when it does not (a failed start), and
// what it wrote to stdout: the lifecycle hooks' and the statements after
// `app.listen()`'s `console.log` lines, including `await app.getUrl()`. Nest's own
// logger lines (`[Nest] <pid>  - <date> LOG [...]`) are dropped: the binary writes them
// in its own form, on stderr (docs/diagnostics.md#known-differences), and stderr is
// not compared for the same reason (a failed start prints Node's stack there).
//
//   node difftest/startup.mjs            # engine mode
//   node difftest/startup.mjs --native   # the apps built with `build --native`
//
// `--engine` is accepted and changes nothing: engine mode is the default.

import { spawn } from 'node:child_process';
import net from 'node:net';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { buildOracle, run } from './lib.mjs';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const apps = path.join(root, 'difftest', 'apps');

/**
 * `env` adds variables, `port` replaces the `PORT` the app gets (it then listens on
 * nothing the check can reach), `taken` occupies the port first (Node's
 * `EADDRINUSE`; a string: on that host only), `fails` says the start fails another way (the check then waits for
 * the exit).
 */
const SCENARIOS = [
  { name: 'exported const arrow bootstrap: hooks, then the lines after listen', app: 'bootstrap-forms' },
  { name: 'consts of process.env in the entry file and the bootstrap', app: 'bootstrap-forms', env: { GREETING_SUFFIX: 'from-env', LOUD: 'yes' } },
  { name: 'LOUD set to another value', app: 'bootstrap-forms', env: { LOUD: 'no', GREETING_SUFFIX: '' } },
  { name: 'a hook throws: the start fails with status 1 after the hook lines', app: 'bootstrap-forms', env: { FAIL_INIT: '1' } },
  { name: 'PORT is not a number: the start fails with status 1', app: 'bootstrap-forms', port: 'abc' },
  { name: 'PORT out of range: the start fails with status 1', app: 'bootstrap-forms', port: '70000' },
  { name: 'the port is taken: the start fails with status 1', app: 'bootstrap-forms', taken: true },
  { name: 'imported bootstrap: the lines after listen', app: 'bootstrap-imported' },
  { name: 'imported bootstrap: an empty APP_NAME falls back', app: 'bootstrap-imported', env: { APP_NAME: '' } },
  { name: 'imported bootstrap: APP_NAME set', app: 'bootstrap-imported', env: { APP_NAME: 'custom' } },
  { name: 'imported bootstrap: PORT with a leading zero', app: 'bootstrap-imported', leadingZero: true },
  { name: 'imported bootstrap: the port is taken', app: 'bootstrap-imported', taken: true },
  // `bootstrap().catch((error) => { console.error(...); process.exit(1); })`, and the host
  // from `process.env.BIND_HOST ?? '0.0.0.0'`.
  { name: 'catch with exit(1): listens on 0.0.0.0, getUrl() is 127.0.0.1', app: 'cors-default' },
  { name: 'catch with exit(1): the host 127.0.0.1 from the environment', app: 'cors-default', env: { BIND_HOST: '127.0.0.1' } },
  { name: 'catch with exit(1): the host ::1 from the environment', app: 'cors-default', env: { BIND_HOST: '::1' } },
  { name: 'catch with exit(1): the host localhost, resolved', app: 'cors-default', env: { BIND_HOST: 'localhost' } },
  { name: 'catch with exit(1): a host that does not resolve fails the start', app: 'cors-default', env: { BIND_HOST: 'no-such-host.invalid' }, fails: true },
  { name: 'catch with exit(1): a hook throws', app: 'cors-default', env: { FAIL_INIT: '1' } },
  { name: 'catch with exit(1): the port is taken', app: 'cors-default', taken: true },
  { name: 'catch with exit(1): a throw after listen ends the process', app: 'cors-default', env: { FAIL_AFTER: '1' }, fails: true },
  // `.catch((err) => { ...; process.exitCode = 2; process.exit(); })`, host `'::'`.
  { name: 'catch with exitCode = 2: listens on ::, getUrl() is [::1]', app: 'cors-options' },
  { name: 'catch with exitCode = 2: a hook throws', app: 'cors-options', env: { FAIL_INIT: '1' } },
  { name: 'catch with exitCode = 2: Number(PORT) is NaN', app: 'cors-options', port: 'abc' },
  { name: 'catch with exitCode = 2: the port is taken', app: 'cors-options', taken: true },
  // `.catch(function (error) { console.warn(...); process.exit(3); })`
  { name: 'catch with exit(3): listens on the host const', app: 'cors-continue' },
  { name: 'catch with exit(3): an empty LISTEN_HOST falls back (||)', app: 'cors-continue', env: { LISTEN_HOST: '' } },
  { name: 'catch with exit(3): a hook throws', app: 'cors-continue', env: { FAIL_INIT: '1' } },
  { name: 'catch with exit(3): the port is taken on its host', app: 'cors-continue', taken: '127.0.0.1' },
  { name: 'catch with exit(3): a throw after listen ends the process', app: 'cors-continue', env: { FAIL_AFTER: '1' }, fails: true },
  // `void bootstrap()` without a handler: Node's unhandled rejection, status 1.
  { name: 'no handler: a fixed host', app: 'cors-fixed' },
  { name: 'no handler: a hook throws', app: 'cors-fixed', env: { FAIL_INIT: '1' } },
];

const QUIET_MS = 300;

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

/** Whether something listens on `port` of the IPv4 or the IPv6 loopback address. */
async function canConnect(port) {
  for (const host of ['127.0.0.1', '::1']) {
    const connected = await new Promise((resolve) => {
      const socket = net.connect(port, host);
      socket.once('connect', () => {
        socket.destroy();
        resolve(true);
      });
      socket.once('error', () => resolve(false));
    });
    if (connected) return true;
  }
  return false;
}

/** Holds `port` on `host` (every interface by default), as another server would. */
function occupy(port, host = '::') {
  return new Promise((resolve, reject) => {
    const server = net.createServer((socket) => socket.destroy());
    server.once('error', reject);
    server.listen(port, host, () => resolve(server));
  });
}

/** Starts `command` in the app's directory and reports what it did. */
async function observe(appDir, command, args, env, port, { watchPort }) {
  const child = spawn(command, args, { cwd: appDir, env: { ...process.env, ...env, NO_COLOR: '1' } });
  const out = { stdout: '', last: Date.now() };
  child.stdout.on('data', (chunk) => {
    out.stdout += chunk;
    out.last = Date.now();
  });
  child.stderr.resume();
  const ended = new Promise((resolve) => child.once('exit', (code, signal) => resolve({ code, signal })));
  const deadline = Date.now() + 15_000;
  let listening = false;
  for (;;) {
    if (child.exitCode !== null || child.signalCode !== null) break;
    if (watchPort && (await canConnect(port))) {
      listening = true;
      break;
    }
    if (Date.now() > deadline) {
      child.kill('SIGKILL');
      throw new Error(`${command} neither listened on ${port} nor exited`);
    }
    await new Promise((resolve) => setTimeout(resolve, 10));
  }
  if (listening) {
    // What the statements after `app.listen()` print, until stdout is quiet.
    const stop = Date.now() + 3_000;
    while (Date.now() - out.last < QUIET_MS && Date.now() < stop) {
      await new Promise((resolve) => setTimeout(resolve, 20));
    }
    child.kill('SIGKILL');
    await ended;
    return { listening: true, stdout: lines(out.stdout) };
  }
  const exit = await ended;
  return { listening: false, exit: exit.code ?? exit.signal, stdout: lines(out.stdout) };
}

function lines(text) {
  return text.split('\n').filter((line) => line !== '' && !line.startsWith('[Nest] '));
}

async function main() {
  const args = process.argv.slice(2);
  const native = args.includes('--native');
  if (native && args.includes('--engine')) throw new Error('--native and --engine are two modes: pick one');
  console.log(native ? 'native mode' : 'engine mode');
  if (!native) run('cargo', ['build', '-q', '--release', '-p', 'nest-ultrafast-engine'], root, 'engine build');
  for (const app of [...new Set(SCENARIOS.map((s) => s.app))]) {
    const appDir = path.join(apps, app);
    buildOracle(appDir);
    run('cargo', ['run', '-q', '-p', 'nest-ultrafast-cli', '--', 'build', ...(native ? ['--native'] : []), '--app', appDir], root, 'nest-ultrafast build');
  }
  let failed = 0;
  for (const scenario of SCENARIOS) {
    const appDir = path.join(apps, scenario.app);
    const port = await freePort();
    const portValue = scenario.port ?? (scenario.leadingZero ? `0${port}` : String(port));
    const env = { ...(scenario.env ?? {}), PORT: portValue };
    const watchPort = scenario.port === undefined && !scenario.taken && !scenario.fails;
    const blocker = scenario.taken ? await occupy(port, typeof scenario.taken === 'string' ? scenario.taken : undefined) : null;
    let nest;
    let ours;
    try {
      nest = await observe(appDir, process.execPath, ['dist/main.js'], env, port, { watchPort });
      ours = await observe(appDir, path.join(appDir, 'dist', 'app'), [], env, port, { watchPort });
    } finally {
      if (blocker) await new Promise((resolve) => blocker.close(resolve));
    }
    // `getUrl()` and the lines naming the port show the one this run got.
    const masked = (result) => JSON.stringify(result).replaceAll(String(port), '<port>');
    const same = masked(nest) === masked(ours);
    const how = nest.listening ? `listens, ${nest.stdout.length} lines` : `exits ${nest.exit}, ${nest.stdout.length} lines`;
    console.log(`${same ? 'ok  ' : 'FAIL'} ${scenario.name}: ${how}`);
    if (!same) {
      failed += 1;
      console.log(`     nest:           ${masked(nest)}`);
      console.log(`     nest-ultrafast: ${masked(ours)}`);
    }
  }
  console.log(`${SCENARIOS.length - failed}/${SCENARIOS.length} matched`);
  process.exitCode = failed > 0 ? 1 : 0;
}

main().catch((error) => {
  console.error(error.message);
  process.exitCode = 2;
});
