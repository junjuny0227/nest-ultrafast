#!/usr/bin/env node
// Logger check: the lines an application's own `Logger`s write while it starts and
// while it answers requests, compared with real Nest. Each scenario starts real Nest
// and the nest-ultrafast binary of a difftest app, sends both the requests of
// `difftest/cases/<app>.json` one after another (the requests difftest/run.mjs
// compares the answers of), and compares, request by request, what each wrote: the
// lines of `new Logger(context)` fields of providers and controllers, of the static
// `Logger`, and of Nest's own `ExceptionsHandler`, with the stacks and the lines that
// continue a message.
//
// Real Nest writes `[Nest] <pid>  - <date>     LOG [Context] message`, VERBOSE, DEBUG,
// LOG and WARN on stdout and ERROR and FATAL (with what continues them, such as a
// stack) on stderr (FATAL from @nestjs/common 12.1.1; before, on stdout like LOG:
// `stderrLevelsOf`); the binary writes `nest-ultrafast: LOG [Context] message`, all on
// stderr. Both are reduced to `LOG [Context] message` (pid and date dropped, nothing
// else), a record per line written, with the lines that continue it; stdout's
// levels before stderr's within a request, each in the order written. A `Logger`
// made with `{ timestamp: true }` ends its lines with ` +<ms>ms`: the number is masked
// (` +<n>ms`), whether it is there is compared. The lines of Nest's own startup
// (`NestFactory`, `InstanceLoader`, `RoutesResolver`, `RouterExplorer`,
// `NestApplication`), which the binary does not print
// (docs/diagnostics.md#known-differences), are left out, as are the binary's own
// lines (where it listens).
//
// One thing is masked, explicitly: V8's stack frames (`    at ...` lines) in what a
// record prints of an error: after Nest's `ERROR [ExceptionsHandler] <error>` line for
// an error that is no HttpException, and (M11) in the application's own `Logger` and
// `console` lines that print a caught error (`logger.error('failed', e)`,
// `logger.error(msg, e.stack)`, `console.error(e)`). They are V8's (file paths and line
// numbers of the compiled JavaScript), which a binary has none of; the first line
// (`Error: message`, `TypeError: ...`), any line of a message that continues it, and the
// properties `util.inspect` lists after the frames are compared. `util.inspect` opens
// that list with ` {` at the end of the last frame: the mask keeps the ` {` at the end
// of the line before the frames, where the binary writes it
// (docs/diagnostics.md#known-differences).
//
// One more record is masked, explicitly, and counted: the `ERROR [Event]` line (with
// its stack) that `@nestjs/event-emitter` writes for an `@OnEvent` listener that threw
// an error whose text nest-ultrafast does not reproduce (a `TypeError` V8 raises, such as
// `Cannot read properties of undefined (reading 'id')`). The binary writes no such line
// but one of its own that says the text is not reproduced; that line stands for the
// record, and Node's `ERROR [Event]` record at the same place is compared as
// `ERROR [Event] <text not reproduced>`: that it is there, where, and at which level and
// context, not its text (docs/diagnostics.md#known-differences). Listener errors whose
// text is reproduced (an HttpException, an error the application makes) are compared
// in full.
//
//   node difftest/logs.mjs            # engine mode
//   node difftest/logs.mjs --native   # the apps built with `build --native`
//   node difftest/logs.mjs --show     # also what each scenario printed

import { spawn } from 'node:child_process';
import fs from 'node:fs';
import http from 'node:http';
import net from 'node:net';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { installedBefore, resolvePackageDir } from '../frontend/lib/versions.mjs';
import { buildOracle, requestBody, run } from './lib.mjs';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const apps = path.join(root, 'difftest', 'apps');
const casesDir = path.join(root, 'difftest', 'cases');

/** `env` adds variables to both processes. */
export const SCENARIOS = [
  { name: 'every level enabled', app: 'logger-providers' },
  { name: 'NEST_LOG_LEVEL=warn: no startup line, so the first timed line has no time', app: 'logger-providers', env: { NEST_LOG_LEVEL: 'warn' } },
  { name: 'NEST_LOG_LEVEL=>=debug: verbose is filtered out', app: 'logger-providers', env: { NEST_LOG_LEVEL: '>=debug' } },
  { name: 'NEST_LOG_LEVEL=error,log: a list', app: 'logger-providers', env: { NEST_LOG_LEVEL: 'error,log' } },
  { name: 'caught exceptions logged, and ExceptionsHandler lines of errors that are no HttpException', app: 'exceptions' },
  { name: 'caught errors printed by Logger and console, without V8\'s stack frames', app: 'caught-errors' },
  { name: "errors of event streams once their headers are out (M20): RouterResponseController's lines, none for an HttpException", app: 'sse-values' },
  { name: "errors of `@Render()` (M22): a missing view with the `View` Express puts on the error, a missing layout, data that is no object", app: 'views' },
  { name: "a missing view of a views directory given as an array of one, without a default engine; objects with no text of their own", app: 'views-extension' },
  { name: '@OnEvent listener errors logged by the event-emitter loader (ERROR [Event] message, then the stack)', app: 'event-emitter' },
  { name: "the application's own logger (bufferLogs): Nest's lines and every Logger line go to its methods", app: 'bootstrap-app-logger' },
  {
    name: "application middleware (M15 B4): a Logger line inside one, Nest's ExceptionsHandler for next(new Error()), ExpressAdapter's Content-Type warning",
    app: 'middleware',
    env: JSON.parse(fs.readFileSync(path.join(casesDir, 'middleware.env.json'), 'utf8')),
  },
  {
    name: 'ExceptionsHandler lines of errors thrown out of a passport strategy (jsonwebtoken, passport-local) and of an unknown strategy',
    app: 'passport',
    env: JSON.parse(fs.readFileSync(path.join(casesDir, 'passport.env.json'), 'utf8')),
  },
  {
    name: "e-invoice-eu's Nest layer (M16 b4): its LoggingInterceptor (the request destructured, response.statusCode), injected Loggers' error lines, Logger fields",
    app: 'einvoice-nest',
    env: JSON.parse(fs.readFileSync(path.join(casesDir, 'einvoice-nest.env.json'), 'utf8')),
    // The interceptor writes `Date.now() - start`, a duration; the startup line has the
    // port each side got: both masked (and counted).
    masks: [
      [/ - \d+ms$/gm, ' - <n>ms'],
      [/^(LOG \[Bootstrap\] Application is running on: http:\/\/\[::1\]):\d+$/gm, '$1:<port>'],
    ],
  },
  { name: "Fastify (M23): what `console.log` prints of its query and parameters, Nest's ExceptionsHandler line", app: 'fastify-prefix' },
];

const SETTLE_MS = 150;
const LEVELS = 'VERBOSE|DEBUG|LOG|WARN|ERROR|FATAL';
const NEST_LINE = new RegExp(`^\\[Nest\\] \\d+  - .*?\\s(${LEVELS}) (.*)$`);
const BINARY_LINE = new RegExp(`^nest-ultrafast: (${LEVELS}) (.*)$`);
const NEST_CONTEXTS = ['NestFactory', 'InstanceLoader', 'RoutesResolver', 'RouterExplorer', 'NestApplication'];
/** V8's stack frames in a record's lines, the ` {` that may end the last one kept (see the top). */
const STACK_FRAMES = /(?:\n {4}at [^\n]*)+/g;
/** The binary's own line for an `@OnEvent` listener error whose text it does not reproduce (see the top). */
const LISTENER_NOT_REPRODUCED = /^nest-ultrafast: the @OnEvent listener `[^`]*` threw an error whose text nest-ultrafast does not reproduce/;
const NOT_REPRODUCED = 'ERROR [Event] <text not reproduced>';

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

function send(port, testCase) {
  const { method, path: target } = testCase;
  const body = requestBody(testCase);
  const headers = { ...(testCase.headers ?? {}) };
  if (testCase.multipart && !Object.keys(headers).some((h) => h.toLowerCase() === 'content-type')) {
    headers['content-type'] = `multipart/form-data; boundary=${testCase.multipart.boundary}`;
  }
  return new Promise((resolve, reject) => {
    const req = http.request({ host: '127.0.0.1', port, method, path: target, headers, agent: false }, (res) => {
      res.on('data', () => {});
      res.on('end', resolve);
    });
    req.on('error', reject);
    req.end(body);
  });
}

/**
 * The levels Nest's `ConsoleLogger` writes to stderr for the app in `appDir`: `error`,
 * and `fatal` from @nestjs/common 12.1.1 (before, `fatal` goes to stdout like `log`).
 */
function stderrLevelsOf(appDir) {
  return installedBefore(resolvePackageDir(appDir, '@nestjs/common'), '12.1.1') ? ['ERROR'] : ['ERROR', 'FATAL'];
}

/** `stderrLevelsOf()` of the scenario that runs. */
let stderrLevels = ['ERROR', 'FATAL'];

/**
 * The output split into records: a logger line and the lines after it that continue
 * it (a message over several lines, a stack). `binary` says whose output it is.
 */
function records(text, stream, binary) {
  const out = [];
  for (const raw of text.split('\n').slice(0, -1)) {
    const match = binary ? BINARY_LINE.exec(raw) : NEST_LINE.exec(raw);
    if (binary && LISTENER_NOT_REPRODUCED.test(raw)) {
      // Stands for Nest's `ERROR [Event]` record of that error (stderr).
      out.push({ stream: 1, skip: false, lines: [NOT_REPRODUCED] });
    } else if (match) {
      const [, level, rest] = match;
      const context = /^\[([^\]]*)\] /.exec(rest)?.[1];
      out.push({ stream: binary ? (stderrLevels.includes(level) ? 1 : 0) : stream, skip: NEST_CONTEXTS.includes(context), lines: [`${level} ${rest}`] });
    } else if (binary && raw.startsWith('nest-ultrafast: ')) {
      // The binary's own line (where it listens): no logger line.
      out.push({ stream, skip: true, lines: [raw] });
    } else if (out.length > 0) {
      out.at(-1).lines.push(raw);
    } else {
      out.push({ stream, skip: false, lines: [raw] });
    }
  }
  return out;
}

/** What was written since `from`, as compared: stdout's records, then stderr's. */
function normalize(out, from, binary) {
  const all = [
    ...records(out.stdout.slice(from.stdout), 0, binary),
    ...records(out.stderr.slice(from.stderr), 1, binary),
  ];
  return all
    .filter((record) => !record.skip)
    .sort((a, b) => a.stream - b.stream)
    .map((record) =>
      record.lines
        .join('\n')
        .replace(STACK_FRAMES, (frames) => (frames.endsWith(' {') ? ' {' : ''))
        .replace(/ \+\d+ms$/gm, ' +<n>ms'),
    );
}

/** Starts `command`, sends the requests and returns the lines of startup, then of each request. */
async function logsOf(appDir, command, args, env, requests) {
  const port = await freePort();
  const child = spawn(command, args, { cwd: appDir, env: { ...process.env, ...env, PORT: String(port), NO_COLOR: '1' } });
  const out = { stdout: '', stderr: '', last: Date.now() };
  child.stdout.on('data', (chunk) => {
    out.stdout += chunk;
    out.last = Date.now();
  });
  child.stderr.on('data', (chunk) => {
    out.stderr += chunk;
    out.last = Date.now();
  });
  const ended = new Promise((resolve) => child.once('exit', resolve));
  const settle = async () => {
    await new Promise((resolve) => setTimeout(resolve, 20));
    while (Date.now() - out.last < SETTLE_MS) await new Promise((resolve) => setTimeout(resolve, 20));
    return { stdout: out.stdout.length, stderr: out.stderr.length };
  };
  try {
    const deadline = Date.now() + 15_000;
    while (!(await canConnect(port))) {
      if (child.exitCode !== null || child.signalCode !== null || Date.now() > deadline) {
        throw new Error(`${command} did not listen on ${port}:\n${out.stderr}`);
      }
      await new Promise((resolve) => setTimeout(resolve, 10));
    }
    const groups = [];
    let from = { stdout: 0, stderr: 0 };
    let to = await settle();
    groups.push({ at: 'startup', lines: normalize({ stdout: out.stdout.slice(0, to.stdout), stderr: out.stderr.slice(0, to.stderr) }, from, command !== process.execPath) });
    for (const request of requests) {
      from = to;
      await send(port, request);
      to = await settle();
      const slice = { stdout: out.stdout.slice(0, to.stdout), stderr: out.stderr.slice(0, to.stderr) };
      groups.push({ at: `${request.method} ${request.path}`, lines: normalize(slice, from, command !== process.execPath) });
    }
    return groups;
  } finally {
    child.kill('SIGKILL');
    await ended;
  }
}

/**
 * Where the binary wrote its own line for a listener error whose text it does not
 * reproduce, Node's record at the same place, if it is an `ERROR [Event]` one, is
 * compared without its text (see the top). Returns how many were masked.
 */
function maskNotReproduced(nest, ours) {
  let masked = 0;
  nest.forEach((group, i) => {
    const theirs = ours[i];
    if (theirs?.at !== group.at) return;
    theirs.lines.forEach((line, j) => {
      if (line === NOT_REPRODUCED && group.lines[j]?.startsWith('ERROR [Event] ')) {
        group.lines[j] = NOT_REPRODUCED;
        masked += 1;
      }
    });
  });
  return masked;
}

async function main() {
  const args = process.argv.slice(2);
  const native = args.includes('--native');
  if (native && args.includes('--engine')) throw new Error('--native and --engine are two modes: pick one');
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
    const requests = JSON.parse(fs.readFileSync(path.join(casesDir, `${scenario.app}.json`), 'utf8'));
    const env = scenario.env ?? {};
    const nest = await logsOf(appDir, process.execPath, ['dist/main.js'], env, requests);
    const ours = await logsOf(appDir, path.join(appDir, 'dist', 'app'), [], env, requests);
    // A scenario's explicit masks (values that differ from run to run), on both sides.
    let maskedValues = 0;
    for (const [pattern, replacement] of scenario.masks ?? []) {
      for (const group of [...nest, ...ours]) {
        group.lines = group.lines.map((line) => line.replace(pattern, (...match) => {
          maskedValues += 1;
          return replacement.replace(/\$(\d)/g, (_, n) => match[Number(n)]);
        }));
      }
    }
    const lines = nest.reduce((n, group) => n + group.lines.length, 0);
    if (args.includes('--show')) console.log(JSON.stringify(nest, null, 1));
    const masked = maskNotReproduced(nest, ours);
    const different = nest.filter((group, i) => JSON.stringify(group) !== JSON.stringify(ours[i]));
    let note = masked > 0 ? ` (${masked} \`ERROR [Event]\` records whose text is not reproduced: masked)` : '';
    if (maskedValues > 0) note += ` (${maskedValues} values masked)`;
    console.log(`${different.length === 0 ? 'ok  ' : 'FAIL'} ${scenario.name}: ${lines} lines in ${nest.length} groups${note}`);
    if (different.length > 0) {
      failed += 1;
      for (const group of different) {
        const theirs = ours[nest.indexOf(group)];
        console.log(`     ${group.at}`);
        console.log(`       nest:           ${JSON.stringify(group.lines)}`);
        console.log(`       nest-ultrafast: ${JSON.stringify(theirs?.lines)}`);
      }
    }
  }
  console.log(`${scenarios.length - failed}/${scenarios.length} matched`);
  process.exitCode = failed > 0 ? 1 : 0;
}

main().catch((error) => {
  console.error(error.message);
  process.exitCode = 2;
});
