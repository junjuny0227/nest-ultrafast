#!/usr/bin/env node
// Startup check: what the bootstrap of an app does before and right after it listens,
// compared with real Nest. Each scenario starts real Nest (`node dist/main.js`) and the
// nest-ultrafast binary of a difftest app, one after the other on the same port, and
// compares whether it listens, its exit status when it does not (a failed start), what
// it wrote to stdout (the lifecycle hooks' and the bootstrap's `console.log` lines,
// including `await app.getUrl()`), what it wrote to stderr (`console.error`/`console.warn`
// lines, also those of the `.catch()` handler of a failed start), and the lines of
// Nest's `Logger` the application writes (`new Logger('Bootstrap').log(...)`,
// `Logger.warn(...)`), in the bootstrap and in its `.catch()` handler.
//
// Real Nest writes a logger line as `[Nest] <pid>  - <date>     LOG [Context] message`,
// VERBOSE, DEBUG, LOG and WARN on stdout, ERROR and FATAL on stderr (FATAL from
// @nestjs/common 12.1.1; before, on stdout like LOG: `stderrLevelsOf`); the binary writes
// `nest-ultrafast: LOG [Context] message`, all on stderr. Both are reduced to `LOG
// [Context] message` (pid and date dropped), the stdout levels' lines before the stderr
// levels', each in the order written. The lines of Nest's own startup (`NestFactory`,
// `InstanceLoader`, `RoutesResolver`, `RouterExplorer`, `NestApplication`,
// `ExceptionHandler`), which the binary does not print (docs/diagnostics.md#known-differences),
// are left out.
//
// The rest of stderr is compared line by line, with three things left out, all known
// differences: the binary's own `nest-ultrafast: ...` lines (where it listens, why a
// start failed), the report Node prints when nothing handles the rejection of
// `bootstrap()` (the throw site, the stack, `Node.js v<version>`), which the binary
// replaces with its own line, and V8's stack frames (`    at ...` lines).
//
//   node difftest/startup.mjs            # engine mode
//   node difftest/startup.mjs --native   # the apps built with `build --native`
//   node difftest/startup.mjs <app>...   # only those apps' scenarios
//   node difftest/startup.mjs --show     # also what each scenario printed
//
// `--engine` is accepted and changes nothing: engine mode is the default.

import { spawn } from 'node:child_process';
import net from 'node:net';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { installedBefore, resolvePackageDir } from '../frontend/lib/versions.mjs';
import { buildOracle, run } from './lib.mjs';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const apps = path.join(root, 'difftest', 'apps');

/**
 * `env` adds variables, `port` replaces the `PORT` the app gets (it then listens on
 * nothing the check can reach), `taken` occupies the port first (Node's
 * `EADDRINUSE`; a string: on that host only), `fails` says the start fails another way (the check then waits for
 * the exit), `exits` that the app listens to nothing and ends by itself (a standalone
 * application context: the check waits for the exit and compares its status).
 */
const SCENARIOS = [
  { name: 'passport: strategies register at startup', app: 'passport', env: { JWT_SECRET: 'startup-secret' } },
  {
    name: 'passport: an empty secretOrKey is passport-jwt\'s TypeError, the start fails',
    app: 'passport',
    env: { JWT_SECRET: '' },
    fails: true,
    // The binary's own line (not compared with Node's) names the error as Nest's
    // `ExceptionHandler` line does.
    own: 'nest-ultrafast: creating JwtStrategy threw TypeError: JwtStrategy requires a secret or key',
  },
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
  // `bootstrap().catch((error) => { console.error(...); console.log(...); process.exit(1); })`, and the host
  // from `process.env.BIND_HOST ?? '0.0.0.0'`.
  { name: 'catch with exit(1): listens on 0.0.0.0, getUrl() is 127.0.0.1', app: 'cors-default' },
  { name: 'catch with exit(1): the host 127.0.0.1 from the environment', app: 'cors-default', env: { BIND_HOST: '127.0.0.1' } },
  { name: 'catch with exit(1): the host ::1 from the environment', app: 'cors-default', env: { BIND_HOST: '::1' } },
  { name: 'catch with exit(1): the host localhost, resolved', app: 'cors-default', env: { BIND_HOST: 'localhost' } },
  { name: 'catch with exit(1): a host that does not resolve fails the start', app: 'cors-default', env: { BIND_HOST: 'no-such-host.invalid' }, fails: true },
  { name: 'catch with exit(1): a hook throws', app: 'cors-default', env: { FAIL_INIT: '1' } },
  { name: 'catch with exit(1): the port is taken', app: 'cors-default', taken: true },
  { name: 'catch with exit(1): a throw after listen ends the process', app: 'cors-default', env: { FAIL_AFTER: '1' }, fails: true },
  { name: 'catch with exit(1): the handler line on stdout reads BIND_HOST', app: 'cors-default', env: { FAIL_INIT: '1', BIND_HOST: '127.0.0.1' } },
  // `.catch(() => { console.error(`...${STAGE}`); process.exitCode = 2; process.exit(); })`, host `'::'`.
  { name: 'catch with exitCode = 2: listens on ::, getUrl() is [::1]', app: 'cors-options' },
  { name: 'catch with exitCode = 2: a hook throws', app: 'cors-options', env: { FAIL_INIT: '1' } },
  { name: 'catch with exitCode = 2: Number(PORT) is NaN', app: 'cors-options', port: 'abc' },
  { name: 'catch with exitCode = 2: the port is taken', app: 'cors-options', taken: true },
  { name: 'catch with exitCode = 2: the handler line reads STAGE', app: 'cors-options', port: 'abc', env: { STAGE: 'prod' } },
  // `.catch(function (error) { console.warn('... %s', HOST); process.exit(3); })`
  { name: 'catch with exit(3): listens on the host const', app: 'cors-continue' },
  { name: 'catch with exit(3): an empty LISTEN_HOST falls back (||)', app: 'cors-continue', env: { LISTEN_HOST: '' } },
  { name: 'catch with exit(3): a hook throws', app: 'cors-continue', env: { FAIL_INIT: '1' } },
  { name: 'catch with exit(3): the port is taken on its host', app: 'cors-continue', taken: '127.0.0.1' },
  { name: 'catch with exit(3): a throw after listen ends the process', app: 'cors-continue', env: { FAIL_AFTER: '1' }, fails: true },
  // `void bootstrap()` without a handler: Node's unhandled rejection, status 1.
  { name: 'no handler: a fixed host', app: 'cors-fixed' },
  { name: 'no handler: a hook throws', app: 'cors-fixed', env: { FAIL_INIT: '1' } },
  // ConfigService in the bootstrap (port, host, name), a provider got with `app.get()`,
  // a `Logger` of the entry file with `bufferLogs: true`, and `Logger` lines in the
  // `.catch()` handler.
  { name: 'ConfigService: port, host and name; buffered Logger lines', app: 'bootstrap-config' },
  { name: 'ConfigService: STAGE and MODE from the environment', app: 'bootstrap-config', env: { STAGE: 'prod', MODE: 'from-process' } },
  { name: 'ConfigService: BIND_HOST ::1', app: 'bootstrap-config', env: { BIND_HOST: '::1' } },
  { name: 'ConfigService: NEST_LOG_LEVEL=warn hides log, debug and verbose', app: 'bootstrap-config', env: { NEST_LOG_LEVEL: 'warn' } },
  { name: 'ConfigService: NEST_LOG_LEVEL=>=debug', app: 'bootstrap-config', env: { NEST_LOG_LEVEL: '>=debug' } },
  { name: 'ConfigService: an invalid NEST_LOG_LEVEL warns once', app: 'bootstrap-config', env: { NEST_LOG_LEVEL: 'loud' } },
  { name: 'ConfigService: a hook throws, the buffer is flushed, then the handler', app: 'bootstrap-config', env: { FAIL_INIT: '1' } },
  { name: 'ConfigService: getOrThrow() throws before listen, the buffer is never flushed', app: 'bootstrap-config', env: { NO_NAME: '1' } },
  { name: 'ConfigService: PORT is not a number', app: 'bootstrap-config', port: 'abc' },
  { name: 'ConfigService: the port is taken', app: 'bootstrap-config', taken: '127.0.0.1' },
  // The `logger` option with levels, `new Logger()`, the static methods, `app.useLogger()`
  // with levels, a `Logger` and `false`.
  { name: 'Logger: levels, contexts, static lines and useLogger', app: 'bootstrap-logger' },
  { name: 'Logger: NEST_LOG_LEVEL changes nothing once levels are set', app: 'bootstrap-logger', env: { NEST_LOG_LEVEL: 'fatal' } },
  { name: 'Logger: the PORT string from ConfigService with a leading zero', app: 'bootstrap-logger', leadingZero: true },
  { name: 'Logger: the PORT string from ConfigService is out of range', app: 'bootstrap-logger', port: '70000' },
  // `logger: false` with `bufferLogs: true`, then `app.useLogger()`.
  { name: 'logger: false, useLogger(levels) then useLogger(logger), flushLogs()', app: 'bootstrap-quiet' },
  { name: 'logger: false: a hook throws, the handler writes through the named logger', app: 'bootstrap-quiet', env: { FAIL_INIT: '1' } },
  // The bootstrap as application code (M15): `createApp()`, a helper, a listen callback,
  // `require.main === module`, `.then()`.
  { name: 'app code: Logger before create, the listen callback, then the code after listen and .then()', app: 'bootstrap-code' },
  { name: 'app code: a call before bootstrap() writes first', app: 'bootstrap-code', env: { MODE: 'loud' } },
  { name: 'app code: createApp() throws, the catch writes and rethrows: status 1', app: 'bootstrap-code', env: { FAIL_CREATE: '1' }, fails: true },
  { name: 'app code: a hook throws inside listen(): status 1', app: 'bootstrap-code', env: { FAIL_INIT: '1' } },
  { name: 'app code: a throw after listen ends the process', app: 'bootstrap-code', env: { FAIL_AFTER: '1' }, fails: true },
  { name: 'app code: Number.parseInt(PORT) is NaN: listen() rejects, status 1', app: 'bootstrap-code', port: 'abc' },
  { name: 'app code: the port is taken: listen() rejects, status 1', app: 'bootstrap-code', taken: '127.0.0.1' },
  { name: "app logger: bufferLogs replays Nest's own lines and the buffered ones into the application's logger at init", app: 'bootstrap-app-logger' },
  { name: "app logger: levels set later go to the logger's setLogLevels()", app: 'bootstrap-app-logger', env: { LEVELS: '1' } },
  { name: "app logger: the logger throws for a replayed RouterExplorer line: listen() rejects with its error, status 1", app: 'bootstrap-app-logger', env: { THROW_ON: 'Mapped {/items/:id, GET} route' }, fails: true },
  { name: 'app logger: the logger throws for a line of the bootstrap after listen: status 1', app: 'bootstrap-app-logger', env: { THROW_ON: 'listening' }, fails: true },
  { name: "app logger: without bufferLogs, two modules: RoutesResolver/RouterExplorer lines with the prefix, then NestApplication's", app: 'bootstrap-app-logger-routes' },
  { name: 'middleware: app.use() of functions, helmet and cookie-parser mount while the bootstrap runs, with nothing written', app: 'middleware', env: { COOKIE_SECRET: 'keyboard cat' } },
  { name: 'express settings: settings, body parsers and static files mount quietly', app: 'express-settings', env: { TEXT_LIMIT: '40b' } },
  {
    name: "express settings: a `trust proxy` address proxy-addr refuses ends the start (ExceptionsZone), status 1",
    app: 'express-settings',
    env: { TRUSTED_PROXIES: 'loopback, 10.0.0.300' },
    fails: true,
    own: "nest-ultrafast: bootstrap() threw nest-ultrafast does not support a `trust proxy` address that proxy-addr refuses (`TypeError: invalid IP address: 10.0.0.300`, which fails Nest's start too) yet",
  },
  {
    name: "express settings: a `limit` body-parser refuses ends the start (ExceptionsZone), status 1",
    app: 'express-settings',
    env: { TEXT_LIMIT: 'lots' },
    fails: true,
    own: 'nest-ultrafast: bootstrap() threw nest-ultrafast does not support a body parser `limit` that body-parser refuses (`TypeError: option limit "lots" is invalid`, which fails Nest\'s start too) yet',
  },
  { name: 'express settings: on the Express instance, x-powered-by off by a branch', app: 'express-defaults', env: { HIDE_POWERED_BY: 'yes' } },
  // Nest's ExceptionsZone (M16): `NestFactory.create()` and the methods of the application
  // run in it. With `abortOnError` true (the default), a throw there ends the process with
  // status 1 after the lines `bufferLogs` kept, and neither the `catch` around
  // `NestFactory.create()` nor the `.catch()` handler (status 3) runs; with `abortOnError:
  // false` the error is rethrown to them. The Express instance's `set()` and `text(options)`
  // (called before `app.use()`) run outside the zone: the handler runs, nothing is flushed.
  { name: 'zone, abortOnError true, bufferLogs, .catch: the buffered lines at init', app: 'zone-abort' },
  {
    name: 'zone, abortOnError true, bufferLogs, .catch: a constructor throws in create(): status 1, the buffer flushed, no catch, no handler',
    app: 'zone-abort',
    env: { FAIL_CREATE: 'constructor' },
    fails: true,
    own: 'nest-ultrafast: creating ZoneService threw Error: the zone service failed',
  },
  { name: 'zone, abortOnError true, bufferLogs, .catch: a factory throws in create(): status 1', app: 'zone-abort', env: { FAIL_CREATE: 'factory' }, fails: true },
  { name: "zone, abortOnError true, bufferLogs, .catch: app.set('trust proxy') throws: status 1, the buffer flushed", app: 'zone-abort', env: { TRUSTED_PROXIES: 'loopback, 10.0.0.300' }, fails: true },
  { name: 'zone, abortOnError true, bufferLogs, .catch: app.useBodyParser() throws: status 1, the buffer flushed', app: 'zone-abort', env: { JSON_LIMIT: 'lots' }, fails: true },
  { name: "zone, abortOnError true, bufferLogs, .catch: the Express instance's set() throws outside the zone: the handler, status 3, nothing flushed", app: 'zone-abort', env: { INSTANCE_PROXY: '10.0.0.300' }, fails: true },
  { name: 'zone, abortOnError true, bufferLogs, .catch: text(options) throws before app.use(): the handler, status 3, nothing flushed', app: 'zone-abort', env: { TEXT_LIMIT: 'lots' }, fails: true },
  { name: 'zone, abortOnError false, bufferLogs, .catch: the buffered lines at init', app: 'zone-rethrow' },
  { name: 'zone, abortOnError false, bufferLogs, .catch: a constructor throws in create(): the buffer flushed, the catch, then the handler, status 3', app: 'zone-rethrow', env: { FAIL_CREATE: 'constructor' }, fails: true },
  { name: 'zone, abortOnError false, bufferLogs, .catch: a factory throws in create(): the catch, the handler', app: 'zone-rethrow', env: { FAIL_CREATE: 'factory' }, fails: true },
  { name: "zone, abortOnError false, bufferLogs, .catch: app.set('trust proxy') throws: the buffer flushed, the handler, status 3", app: 'zone-rethrow', env: { TRUSTED_PROXIES: 'loopback, 10.0.0.300' }, fails: true },
  { name: 'zone, abortOnError false, bufferLogs, .catch: app.useBodyParser() throws: the buffer flushed, the handler', app: 'zone-rethrow', env: { JSON_LIMIT: 'lots' }, fails: true },
  { name: "zone, abortOnError false, bufferLogs, .catch: the Express instance's set() throws: the handler, nothing flushed", app: 'zone-rethrow', env: { INSTANCE_PROXY: '10.0.0.300' }, fails: true },
  // M16 b4: a throw while the modules load, before `bootstrap()` attaches its handler.
  { name: 'load: listens', app: 'zone-load' },
  { name: "load: a module-level throw while the files load: Node's uncaught exception, status 1, not the handler's 3", app: 'zone-load', env: { LOAD_FAIL: 'x' }, fails: true },
  { name: 'load: create() rejects (abortOnError false): the handler, status 3', app: 'zone-load', env: { FAIL_CREATE: 'constructor' }, fails: true },
  { name: 'zone, abortOnError true, no handler: listens', app: 'zone-abort-plain' },
  { name: 'zone, abortOnError true, no handler: a constructor throws in create(): status 1, no catch', app: 'zone-abort-plain', env: { FAIL_CREATE: 'constructor' }, fails: true },
  // Node runs no JavaScript after the zone's `process.exit(1)`: neither the `finally`
  // around `app.set()` nor a function of the same `Promise.all()` waiting on a microtask.
  { name: "zone, abortOnError true, no handler: app.set('trust proxy') throws: status 1, no finally, no code waiting on a microtask", app: 'zone-abort-plain', env: { TRUSTED_PROXIES: 'loopback, 10.0.0.300' }, fails: true },
  { name: "zone, abortOnError true, no handler: the Express instance's set() throws: the unhandled rejection, status 1", app: 'zone-abort-plain', env: { INSTANCE_PROXY: '10.0.0.300' }, fails: true },
  { name: 'zone, abortOnError false, no handler: listens', app: 'zone-rethrow-plain' },
  { name: 'zone, abortOnError false, no handler: a constructor throws in create(): the catch rethrows, status 1', app: 'zone-rethrow-plain', env: { FAIL_CREATE: 'constructor' }, fails: true },
  { name: 'zone, abortOnError false, no handler: a factory throws in create(): the catch rethrows, status 1', app: 'zone-rethrow-plain', env: { FAIL_CREATE: 'factory' }, fails: true },
  { name: "zone, abortOnError false, no handler: app.set('trust proxy') throws: the unhandled rejection, status 1", app: 'zone-rethrow-plain', env: { TRUSTED_PROXIES: 'loopback, 10.0.0.300' }, fails: true },
  { name: 'zone, abortOnError false, no handler: app.useBodyParser() throws: status 1', app: 'zone-rethrow-plain', env: { JSON_LIMIT: 'lots' }, fails: true },
  // M23: `new FastifyAdapter()`, which listens on `localhost` without a host.
  { name: 'Fastify: sample 10, `await app.getUrl()` after listen', app: 'sample-10-fastify' },
  { name: 'Fastify: a leading zero in PORT', app: 'sample-10-fastify', leadingZero: true },
  { name: 'Fastify: PORT out of range: the start fails with status 1', app: 'sample-10-fastify', port: '70000' },
  { name: 'Fastify: PORT negative: the start fails with status 1', app: 'sample-10-fastify', port: '-1' },
  { name: 'Fastify: PORT with a fraction: the start fails with status 1', app: 'sample-10-fastify', port: '80.5' },
  // macOS lets a server listen on ::1 beside one on every interface; Linux does not, and
  // may have no ::1 for `localhost`.
  { name: 'Fastify: the port is taken on the first address of `localhost`: status 1', app: 'sample-10-fastify', taken: process.platform === 'darwin' ? '::1' : true },
  { name: 'Fastify: bufferLogs, a host, the callback of listen, getUrl', app: 'fastify-prefix' },
  { name: 'Fastify: the port is taken on 0.0.0.0: no callback, status 1', app: 'fastify-prefix', taken: '0.0.0.0' },
  // M19: standalone application contexts (`NestFactory.createApplicationContext()`), which
  // listen to nothing: the hooks of `init()` at the call, `get()`/`select()`, `close()`'s
  // hooks (signal `undefined`), then the process ends once its timers are done.
  { name: 'sample 18-context: get(), select() of a dynamic module, close(), status 0', app: 'sample-18-context', exits: true },
  { name: 'context: get, select, strict, init again, close, a timer after it, status 0', app: 'context', exits: true },
  { name: 'context: close() twice runs the shutdown hooks twice', app: 'context', env: { CLOSE_TWICE: '1' }, exits: true },
  { name: "context: get() of an unknown string token throws in the zone: Nest's error, status 1", app: 'context', env: { MISSING: 'token' }, exits: true },
  { name: 'context: get() of a class no module provides throws in the zone, status 1', app: 'context', env: { MISSING: 'class' }, exits: true },
  { name: 'context: select() of a module imported only as a dynamic module throws in the zone, status 1', app: 'context', env: { MISSING: 'select' }, exits: true },
  { name: "context: get(X, { strict: true }) on the root context throws (its module is Nest's InternalCoreModule), status 1", app: 'context', env: { MISSING: 'strict' }, exits: true },
  { name: "context: select(M).get(X, { strict: true }) of another module's provider throws outside the zone, status 1", app: 'context', env: { MISSING: 'strict-other' }, exits: true },
  { name: 'context: get() on a selected context throws outside the zone: the unhandled rejection, status 1', app: 'context', env: { MISSING: 'selected' }, exits: true },
  { name: 'context: onModuleInit throws: createApplicationContext() rejects, status 1', app: 'context', env: { FAIL_INIT: '1' }, exits: true },
  { name: "context: onModuleDestroy throws: Nest's Logger.error, the shutdown goes on", app: 'context', env: { FAIL_HOOK: 'destroy' }, exits: true },
  { name: "context: an async beforeApplicationShutdown rejects: Nest's Logger.error, the shutdown goes on", app: 'context', env: { FAIL_HOOK: 'before' }, exits: true },
  { name: "context: onApplicationShutdown throws a TypeError: Nest's Logger.error, close() resolves", app: 'context', env: { FAIL_HOOK: 'shutdown' }, exits: true },
  { name: "context, abortOnError false, bufferLogs: useLogger() flushes, Nest's errors caught with their text, close", app: 'context-rethrow', exits: true },
  { name: 'context, abortOnError false, bufferLogs: onModuleInit throws: the buffer flushed, the handler, status 3', app: 'context-rethrow', env: { FAIL_INIT: '1' }, exits: true },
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
async function observe(appDir, command, args, env, port, { watchPort, binary }) {
  const child = spawn(command, args, { cwd: appDir, env: { ...process.env, ...env, NO_COLOR: '1' } });
  const out = { stdout: '', stderr: '', last: Date.now() };
  child.stdout.on('data', (chunk) => {
    out.stdout += chunk;
    out.last = Date.now();
  });
  child.stderr.on('data', (chunk) => {
    out.stderr += chunk;
    out.last = Date.now();
  });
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
    // What the statements after `app.listen()` print, until stdout is quiet. (Fastify
    // calls back only once it listens on every address of `localhost`.)
    out.last = Date.now();
    const stop = Date.now() + 3_000;
    while (Date.now() - out.last < QUIET_MS && Date.now() < stop) {
      await new Promise((resolve) => setTimeout(resolve, 20));
    }
    child.kill('SIGKILL');
    await ended;
    return { listening: true, stdout: lines(out.stdout), stderr: stderrLines(out.stderr, binary), log: logLines(out), own: ownLines(out.stderr, binary) };
  }
  const exit = await ended;
  return { listening: false, exit: exit.code ?? exit.signal, stdout: lines(out.stdout), stderr: stderrLines(out.stderr, binary), log: logLines(out), own: ownLines(out.stderr, binary) };
}

/** The binary's own `nest-ultrafast: ...` lines that are no logger lines (not compared). */
function ownLines(text, binary) {
  return binary ? text.split('\n').filter((line) => line.startsWith('nest-ultrafast: ') && !BINARY_LINE.test(line)) : [];
}

function lines(text) {
  return text.split('\n').filter((line) => line !== '' && !line.startsWith('[Nest] '));
}

/**
 * The stderr lines that are not logger lines: for the binary, without its own
 * `nest-ultrafast: ...` lines; for Node, without the report of an unhandled rejection
 * (from the throw site, `<file>:<line>` or `node:net:<line>`, to `Node.js v<version>`).
 */
function stderrLines(text, binary) {
  let all = [];
  let entry = false;
  for (const line of text.split('\n')) {
    if (line === '') continue;
    if (NEST_LINE.test(line) || BINARY_LINE.test(line)) {
      entry = true;
      continue;
    }
    // V8's stack frames, which the binary has none of: those of an error a logger line
    // printed (Nest's `ExceptionHandler` entry of a failed start), and those of the stack
    // after it (`Logger.error(reason, reason.stack)` of a shutdown hook that threw).
    if (/^ {4}at /.test(line)) continue;
    entry = false;
    all.push(line);
  }
  if (binary) return all.filter((line) => !line.startsWith('nest-ultrafast: '));
  const end = all.findLastIndex((line) => /^Node\.js v\d/.test(line));
  if (end >= 0) {
    const start = all.slice(0, end).findLastIndex((line) => /^\S+:\d+$/.test(line));
    if (start < 0) throw new Error(`Node's report of an unhandled rejection has no throw site:\n${text}`);
    all = [...all.slice(0, start), ...all.slice(end + 1)];
  }
  return all;
}

const LEVELS = 'VERBOSE|DEBUG|LOG|WARN|ERROR|FATAL';
const NEST_LINE = new RegExp(`^\\[Nest\\] \\d+  - .*?\\s(${LEVELS}) (.*)$`);
const BINARY_LINE = new RegExp(`^nest-ultrafast: (${LEVELS}) (.*)$`);
const NEST_CONTEXTS = ['NestFactory', 'InstanceLoader', 'RoutesResolver', 'RouterExplorer', 'NestApplication', 'ExceptionHandler'];

/**
 * The levels Nest's `ConsoleLogger` writes to stderr for the app in `appDir`: `error`,
 * and `fatal` from @nestjs/common 12.1.1 (before, `fatal` goes to stdout like `log`).
 */
function stderrLevelsOf(appDir) {
  return installedBefore(resolvePackageDir(appDir, '@nestjs/common'), '12.1.1') ? ['ERROR'] : ['ERROR', 'FATAL'];
}

/** `stderrLevelsOf()` of the scenario that runs. */
let stderrLevels = ['ERROR', 'FATAL'];

/** The application's logger lines, `LEVEL [Context] message`: stdout's levels, then stderr's. */
function logLines({ stdout, stderr }) {
  const found = [];
  for (const raw of `${stdout}\n${stderr}`.split('\n')) {
    const match = NEST_LINE.exec(raw) ?? BINARY_LINE.exec(raw);
    if (!match) continue;
    const [, level, rest] = match;
    const context = /^\[([^\]]*)\] /.exec(rest)?.[1];
    if (NEST_CONTEXTS.includes(context)) continue;
    found.push({ stream: stderrLevels.includes(level) ? 1 : 0, line: `${level} ${rest}` });
  }
  // Stable: each stream keeps the order it was written in.
  return found.sort((a, b) => a.stream - b.stream).map((entry) => entry.line);
}

/**
 * One run of an app that listens to nothing and ends by itself (a scenario with
 * `exits`), in `appDir` with its oracle (`dist/main.js`) and binary (`dist/app`) built:
 * whether real Nest and the binary did the same, and what each did, compared as the
 * scenarios here are. corpus/run.mjs runs the samples' `corpus/cases/<app>.json` with
 * `"exits": true` through it.
 */
export async function compareExits(appDir, env = {}) {
  stderrLevels = stderrLevelsOf(appDir);
  const options = { watchPort: false, binary: false };
  const nest = await observe(appDir, process.execPath, ['dist/main.js'], env, 0, options);
  const ours = await observe(appDir, path.join(appDir, 'dist', 'app'), [], env, 0, { ...options, binary: true });
  const shown = ({ own, ...result }) => JSON.stringify(result);
  return { same: shown(nest) === shown(ours), nest: shown(nest), ours: shown(ours) };
}

async function main() {
  const args = process.argv.slice(2);
  const native = args.includes('--native');
  if (native && args.includes('--engine')) throw new Error('--native and --engine are two modes: pick one');
  // `node difftest/startup.mjs bootstrap-config`: only that app's scenarios.
  const only = args.filter((arg) => !arg.startsWith('--'));
  const scenarios = only.length > 0 ? SCENARIOS.filter((s) => only.includes(s.app)) : SCENARIOS;
  console.log(native ? 'native mode' : 'engine mode');
  if (!native) run('cargo', ['build', '-q', '--release', '-p', 'nest-ultrafast-engine'], root, 'engine build');
  for (const app of [...new Set(scenarios.map((s) => s.app))]) {
    const appDir = path.join(apps, app);
    buildOracle(appDir);
    run('cargo', ['run', '-q', '-p', 'nest-ultrafast-cli', '--', 'build', ...(native ? ['--native'] : []), '--app', appDir], root, 'nest-ultrafast build');
  }
  let failed = 0;
  for (const scenario of scenarios) {
    const appDir = path.join(apps, scenario.app);
    stderrLevels = stderrLevelsOf(appDir);
    const port = await freePort();
    const portValue = scenario.port ?? (scenario.leadingZero ? `0${port}` : String(port));
    const env = { ...(scenario.env ?? {}), PORT: portValue };
    const watchPort = scenario.port === undefined && !scenario.taken && !scenario.fails && !scenario.exits;
    const blocker = scenario.taken ? await occupy(port, typeof scenario.taken === 'string' ? scenario.taken : undefined) : null;
    let nest;
    let ours;
    try {
      nest = await observe(appDir, process.execPath, ['dist/main.js'], env, port, { watchPort, binary: false });
      ours = await observe(appDir, path.join(appDir, 'dist', 'app'), [], env, port, { watchPort, binary: true });
    } finally {
      if (blocker) await new Promise((resolve) => blocker.close(resolve));
    }
    // `getUrl()` and the lines naming the port show the one this run got.
    const masked = ({ own, ...result }) => JSON.stringify(result).replaceAll(String(port), '<port>');
    const ownMissing = scenario.own !== undefined && !ours.own.includes(scenario.own);
    const same = masked(nest) === masked(ours) && !ownMissing;
    const how = nest.listening ? `listens, ${nest.stdout.length} lines` : `exits ${nest.exit}, ${nest.stdout.length} lines`;
    console.log(`${same ? 'ok  ' : 'FAIL'} ${scenario.name}: ${how}, ${nest.stderr.length} on stderr, ${nest.log.length} logger lines`);
    if (args.includes('--show')) console.log(`     ${masked(nest)}`);
    if (!same) {
      failed += 1;
      console.log(`     nest:           ${masked(nest)}`);
      console.log(`     nest-ultrafast: ${masked(ours)}`);
      if (ownMissing) console.log(`     the binary's line ${JSON.stringify(scenario.own)} is missing: ${JSON.stringify(ours.own)}`);
    }
  }
  console.log(`${scenarios.length - failed}/${scenarios.length} matched`);
  process.exitCode = failed > 0 ? 1 : 0;
}

// Run as a script, not when corpus/run.mjs imports `compareExits`.
if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  main().catch((error) => {
    console.error(error.message);
    process.exitCode = 2;
  });
}
