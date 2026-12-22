#!/usr/bin/env node
// Scheduler check (M17): the lines @nestjs/schedule's jobs write, compared with real
// Nest's. Each scenario starts real Nest and the nest-ultrafast binary of a difftest app
// at the same moment (aligned to `.100` of a wall-clock second, or of a given second of
// the minute), lets both run, ends both at the same moment, and compares what each
// wrote. Cron jobs fire on the wall clock, so both sides' ticks fall in the same
// seconds; timeouts and intervals count from each side's own bootstrap.
//
// The window ends where no job event can fall near its edge on either side: at least
// 120 ms away from every `cronMarks` offset within a second (the instants cron-driven
// lines are written, `0` for a tick), and outside `[spawn + d - 100, ready + d + 150]`
// for every timer offset `d` of `timers` (each side's bootstrap lies between its spawn
// and its first TCP accept). A scenario with `signal` sends it to both at the first
// `signalAt` milliseconds of a second after `seconds`, waits for both to exit, and also
// compares how each ended.
//
// Records are normalized as difftest/logs.mjs does (`LEVEL [Context] message`; pid,
// date and ` +<n>ms` dropped; V8's stack frames masked; Nest's own startup contexts and
// the binary's own lines left out) and compared in two sequences: what Nest writes on
// stdout (LOG, DEBUG, VERBOSE, WARN, `console.log` lines) and what it writes on stderr
// (ERROR, FATAL, with the lines that continue them). With `byContext`, each sequence is
// compared per logger context, so jobs of different contexts that write in the same
// instant need no order between them. The port in `Application is running on:` is
// masked. cron's `[Cron] error in callback <error>` lines (a job made at run time whose
// `onTick` throws, M17b) are records of the stderr sequence, their frames masked. Two
// things are left out, counted: cron's `[Cron] Missed execution deadline`
// warnings (`console.warn` when a timer fires late: machine load, not behaviour,
// docs/diagnostics.md#known-differences), and, as in logs.mjs, the text of an
// `ERROR [Scheduler]` record where the binary wrote its own line saying the error's text
// is not reproduced (a TypeError V8 raises).
//
// A scenario with `ends` lets both processes end on their own (an uncaught exception in a
// timer callback, M17b) and compares how each ended. Node writes the source line and a
// caret above such an error, V8's stack frames below it and `Node.js v<version>` last:
// those lines are left out of Node's stderr (docs/diagnostics.md#known-differences), a
// ` {` at the end of the last frame staying on the error's line. The pid in Node's
// process warnings (`(node:<pid>) TimeoutOverflowWarning: ...`) is masked on both sides.
//
//   node difftest/schedule.mjs                        # every scenario (engine mode)
//   node difftest/schedule.mjs sample-27-scheduling   # the scenarios of one app
//   node difftest/schedule.mjs --native               # the apps built with `build --native`
//   node difftest/schedule.mjs --runs 3               # each scenario three times
//   node difftest/schedule.mjs --show                 # also what each side wrote

import { spawn } from 'node:child_process';
import net from 'node:net';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { buildOracle, run } from './lib.mjs';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const apps = path.join(root, 'difftest', 'apps');

/**
 * `seconds`: the least the window lasts (or when the signal goes); `startSecond`: start
 * at this second of the minute; `timers`: every instant (ms after bootstrap) a timeout
 * or interval writes a line; `cronMarks`: the offsets within a second (ms) at which
 * cron-driven lines are written; `expect`: the least number of compared records, so an
 * empty comparison cannot pass.
 */
export const SCENARIOS = [
  {
    name: 'sample 27-scheduling unchanged: @Cron(45 * * * * *), @Timeout(5000), @Interval(10000) debug lines',
    app: 'sample-27-scheduling',
    startSecond: 41,
    seconds: 11.3,
    timers: [5000, 10000],
    cronMarks: [0],
    expect: 4,
  },
  {
    name: 'job errors (an Error, an HttpException after an await, an interval tick; a V8 TypeError not reproduced), overlapping and skipped (waitForCompletion) cron ticks, a disabled job',
    app: 'schedule-jobs',
    seconds: 3.4,
    timers: [100, 200, 300, 400, 500, 600, 700],
    cronMarks: [0, 300, 500],
    byContext: true,
    expect: 16,
  },
  {
    name: 'SIGTERM in the middle of a waitForCompletion tick: the job ends before onApplicationShutdown; intervals: false mounts no interval',
    app: 'schedule-shutdown',
    seconds: 2.2,
    signal: 'SIGTERM',
    signalAt: 300,
    timers: [50],
    cronMarks: [0, 600],
    expect: 6,
  },
  {
    name: "jobs made at run time whose onTick throws (sync, an HttpException after an await, after a waitForCompletion wait): cron's own `[Cron] error in callback` lines, never Nest's logger",
    app: 'schedule-dynamic',
    env: { DYNAMIC_MODE: 'errors' },
    seconds: 3.4,
    timers: [],
    cronMarks: [0, 50],
    expect: 7,
  },
  {
    name: 'SIGTERM: run-time jobs, intervals and timeouts in the registry are stopped before onApplicationShutdown; a job not added keeps running',
    app: 'schedule-dynamic',
    env: { DYNAMIC_MODE: 'shutdown' },
    seconds: 2.2,
    signal: 'SIGTERM',
    signalAt: 600,
    timers: [],
    cronMarks: [0],
    byContext: true,
    expect: 6,
  },
  {
    name: 'a timer callback throws an Error: Node prints it and exits 1 at once (no other timer runs)',
    app: 'timers',
    env: { TIMERS_CRASH: 'sync' },
    seconds: 2,
    ends: true,
    expect: 3,
  },
  {
    name: 'an async timer callback rejects after an await: exit 1 once its microtasks ran',
    app: 'timers',
    env: { TIMERS_CRASH: 'async' },
    seconds: 2,
    ends: true,
    expect: 4,
  },
  {
    name: 'an interval callback throws an HttpException: its properties are printed, exit 1',
    app: 'timers',
    env: { TIMERS_CRASH: 'http' },
    seconds: 2,
    ends: true,
    expect: 8,
  },
  {
    name: "a delay above 2^31 - 1: Node's TimeoutOverflowWarning, then a throw ends the process",
    app: 'timers',
    env: { TIMERS_CRASH: 'overflow' },
    seconds: 2,
    ends: true,
    expect: 6,
  },
];

const LEVELS = 'VERBOSE|DEBUG|LOG|WARN|ERROR|FATAL';
const NEST_LINE = new RegExp(`^\\[Nest\\] \\d+  - .*?\\s(${LEVELS}) (.*)$`);
const BINARY_LINE = new RegExp(`^nest-ultrafast: (${LEVELS}) (.*)$`);
const NEST_CONTEXTS = ['NestFactory', 'InstanceLoader', 'RoutesResolver', 'RouterExplorer', 'NestApplication'];
const STACK_FRAMES = /(?:\n {4}at [^\n]*)+/g;
const MISSED = /^\[Cron\] Missed execution deadline /;
/** cron's `console.error('[Cron] error in callback', error)` of a job made at run time (M17b). */
const CRON_ERROR = /^\[Cron\] error in callback /;
const NOT_REPRODUCED_LINE = /^nest-ultrafast: the @(Cron|Interval|Timeout) job `[^`]*` threw an error whose text nest-ultrafast does not reproduce/;
const NOT_REPRODUCED = 'ERROR [Scheduler] <text not reproduced>';
const FATAL_SOURCE = /^(?:\/.*|node:internal\/.*):\d+$/;
const CARET = /^ *\^+$/;
const FRAME = /^ {4}at /;
const NODE_VERSION = /^Node\.js v\d+\.\d+\.\d+$/;

/**
 * Node's stderr without what a binary has no counterpart of when an uncaught exception
 * ends the process: the source line and caret above the error (with the blank lines
 * around them), V8's stack frames (a ` {` ending the last one goes to the line before)
 * and the `Node.js v<version>` line (with the blank line before it).
 */
function withoutFatalSource(stderr) {
  const lines = stderr.split('\n');
  const out = [];
  for (let i = 0; i < lines.length; i++) {
    const line = lines[i];
    if (FATAL_SOURCE.test(line) && CARET.test(lines[i + 2] ?? '')) {
      if (out.at(-1) === '') out.pop();
      i += 2;
      if (lines[i + 1] === '') i += 1;
      continue;
    }
    if (FRAME.test(line)) {
      if (line.endsWith(' {') && out.length > 0) out[out.length - 1] += ' {';
      continue;
    }
    if (NODE_VERSION.test(line)) {
      if (out.at(-1) === '') out.pop();
      continue;
    }
    out.push(line);
  }
  return out.join('\n');
}

function freePorts(n) {
  return new Promise((resolve, reject) => {
    const servers = [];
    const next = () => {
      if (servers.length === n) {
        const ports = servers.map((s) => s.address().port);
        let closed = 0;
        for (const s of servers) s.close(() => (++closed === n ? resolve(ports) : null));
        return;
      }
      const server = net.createServer();
      server.once('error', reject);
      server.listen(0, '127.0.0.1', () => {
        servers.push(server);
        next();
      });
    };
    next();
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

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

/** Sleeps until the wall clock reads `at` (ms since the epoch). */
async function until(at) {
  for (let left = at - Date.now(); left > 0; left = at - Date.now()) await sleep(Math.min(left, 200));
}

/** The next `.100` of a second (of second `second` of a minute, if given), at least 300 ms away. */
function alignedStart(second) {
  const earliest = Date.now() + 300;
  let at = Math.ceil((earliest - 100) / 1000) * 1000 + 100;
  if (second !== undefined) {
    while (new Date(at).getSeconds() !== second) at += 1000;
  }
  return at;
}

/** Starts one side and resolves once it accepts connections: `{ child, out, spawnedAt, readyAt, ended }`. */
async function start(command, args, appDir, port, env) {
  const spawnedAt = Date.now();
  const child = spawn(command, args, { cwd: appDir, env: { ...process.env, ...env, PORT: String(port), NO_COLOR: '1' } });
  const out = { stdout: '', stderr: '' };
  child.stdout.on('data', (chunk) => (out.stdout += chunk));
  child.stderr.on('data', (chunk) => (out.stderr += chunk));
  const ended = new Promise((resolve) => child.once('exit', (code, signal) => resolve({ code, signal })));
  const deadline = Date.now() + 15_000;
  while (!(await canConnect(port))) {
    if (child.exitCode !== null || child.signalCode !== null || Date.now() > deadline) {
      child.kill('SIGKILL');
      throw new Error(`${command} did not listen on ${port}:\n${out.stderr}`);
    }
    await sleep(10);
  }
  return { child, out, spawnedAt, readyAt: Date.now(), ended };
}

/** The first moment at or after `from` that no job event of either side can be near. */
function windowEnd(scenario, sides, from) {
  const near = (at) => {
    const within = ((at % 1000) + 1000) % 1000;
    if (scenario.cronMarks.some((mark) => Math.min(Math.abs(within - mark), 1000 - Math.abs(within - mark)) < 120)) return true;
    return sides.some((side) => scenario.timers.some((d) => at >= side.spawnedAt + d - 100 && at <= side.readyAt + d + 150));
  };
  let at = Math.ceil(from / 10) * 10;
  while (near(at)) at += 10;
  return at;
}

/** The output split into records, each `{ channel, context, text }` (see the top). */
function records(out, binary, counts, ends) {
  const list = [];
  const stderr = (ends && !binary ? withoutFatalSource(out.stderr) : out.stderr).replace(/^\(node:\d+\) /gm, '(node:<pid>) ');
  const push = (channel, level, rest) => {
    const context = /^\[([^\]]*)\] /.exec(rest)?.[1] ?? '';
    list.push({ channel, context, skip: NEST_CONTEXTS.includes(context), lines: [`${level} ${rest}`] });
  };
  for (const [stream, text] of [['stdout', out.stdout], ['stderr', stderr]]) {
    for (const raw of text.split('\n').slice(0, -1)) {
      if (MISSED.test(raw)) {
        counts.missed += 1;
        continue;
      }
      const match = binary ? BINARY_LINE.exec(raw) : NEST_LINE.exec(raw);
      if (binary && NOT_REPRODUCED_LINE.test(raw)) {
        list.push({ channel: 'err', context: 'Scheduler', skip: false, lines: [NOT_REPRODUCED] });
      } else if (match) {
        const [, level, rest] = match;
        push(['ERROR', 'FATAL'].includes(level) ? 'err' : 'out', level, rest);
      } else if (CRON_ERROR.test(raw)) {
        // A record of its own, which the error's frames and property block continue.
        list.push({ channel: 'err', context: '', skip: false, cron: true, lines: [raw] });
      } else if (binary && raw.startsWith('nest-ultrafast: ')) {
        // The binary's own line (where it listens): no logger line.
        list.push({ channel: 'err', context: '', skip: true, lines: [raw] });
      } else if (list.length > 0 && list.at(-1).stream === stream && (!list.at(-1).plain || list.at(-1).cron) && !list.at(-1).skip) {
        // A line that continues a record (a stack, a message over several lines); one
        // after a left-out record (Nest's startup) is a line of its own.
        list.at(-1).lines.push(raw);
      } else {
        list.push({ channel: stream === 'stdout' ? 'out' : 'err', context: '', skip: false, plain: true, lines: [raw] });
      }
      list.at(-1).stream ??= stream;
    }
  }
  return list
    .filter((r) => !r.skip)
    .map((r) => ({
      channel: r.channel,
      context: r.context,
      text: r.lines
        .join('\n')
        .replace(STACK_FRAMES, (frames) => (frames.endsWith(' {') ? ' {' : ''))
        .replace(/ \+\d+ms$/gm, ' +<n>ms')
        .replace(/^(Application is running on: http:\/\/\[::1\]):\d+$/gm, '$1:<port>'),
    }));
}

/** Records grouped as compared: per channel, and per context with `byContext`. */
function groups(list, byContext) {
  const out = new Map();
  for (const r of list) {
    const key = byContext ? `${r.channel} [${r.context}]` : r.channel;
    if (!out.has(key)) out.set(key, []);
    out.get(key).push(r.text);
  }
  return out;
}

async function scenarioOnce(scenario, binary) {
  const appDir = path.join(apps, scenario.app);
  const [nestPort, ourPort] = await freePorts(2);
  await until(alignedStart(scenario.startSecond));
  const env = scenario.env ?? {};
  const [nest, ours] = await Promise.all([
    start(process.execPath, ['dist/main.js'], appDir, nestPort, env),
    start(binary, [], appDir, ourPort, env),
  ]).catch((error) => {
    throw new Error(`${scenario.app}: ${error.message}`);
  });
  const sides = [nest, ours];
  const begin = Math.min(nest.spawnedAt, ours.spawnedAt);
  let exits = null;
  try {
    if (scenario.signal) {
      let at = Math.max(begin + scenario.seconds * 1000, nest.readyAt + 1500, ours.readyAt + 1500);
      at = Math.ceil((at - scenario.signalAt) / 1000) * 1000 + scenario.signalAt;
      await until(at);
      for (const side of sides) side.child.kill(scenario.signal);
      const timeout = sleep(8000).then(() => null);
      exits = await Promise.all(sides.map((side) => Promise.race([side.ended, timeout])));
    } else if (scenario.ends) {
      const timeout = sleep(scenario.seconds * 1000 + 8000).then(() => null);
      exits = await Promise.all(sides.map((side) => Promise.race([side.ended, timeout])));
    } else {
      await until(windowEnd(scenario, sides, begin + scenario.seconds * 1000));
    }
  } finally {
    for (const side of sides) if (side.child.exitCode === null && side.child.signalCode === null) side.child.kill('SIGKILL');
    await Promise.all(sides.map((side) => side.ended));
  }
  const counts = { missed: 0, masked: 0 };
  const theirs = groups(records(nest.out, false, counts, scenario.ends), scenario.byContext);
  const mine = groups(records(ours.out, true, counts, scenario.ends), scenario.byContext);
  // Where the binary wrote that it does not reproduce an error's text, Node's record at
  // the same place is compared without its text.
  for (const [key, lines] of mine) {
    const node = theirs.get(key) ?? [];
    lines.forEach((line, i) => {
      if (line === NOT_REPRODUCED && node[i]?.startsWith('ERROR [Scheduler] ')) {
        node[i] = NOT_REPRODUCED;
        counts.masked += 1;
      }
    });
  }
  const differences = [];
  for (const key of new Set([...theirs.keys(), ...mine.keys()])) {
    const a = theirs.get(key) ?? [];
    const b = mine.get(key) ?? [];
    if (JSON.stringify(a) !== JSON.stringify(b)) differences.push({ key, nest: a, ours: b });
  }
  const compared = [...theirs.values()].reduce((n, lines) => n + lines.length, 0);
  if (compared < scenario.expect) differences.push({ key: 'records', nest: [`${compared} records`], ours: [`at least ${scenario.expect} expected`] });
  if (exits && JSON.stringify(exits[0]) !== JSON.stringify(exits[1])) differences.push({ key: 'exit', nest: [JSON.stringify(exits[0])], ours: [JSON.stringify(exits[1])] });
  return { differences, compared, counts, exits, nest: theirs, ours: mine };
}

async function main() {
  const args = process.argv.slice(2);
  const native = args.includes('--native');
  if (native && args.includes('--engine')) throw new Error('--native and --engine are two modes: pick one');
  const runsAt = args.indexOf('--runs');
  const runs = runsAt === -1 ? 1 : Number(args[runsAt + 1]);
  const only = args.filter((arg, i) => !arg.startsWith('--') && args[i - 1] !== '--runs');
  const scenarios = only.length > 0 ? SCENARIOS.filter((s) => only.includes(s.app)) : SCENARIOS;
  console.log(native ? 'native mode' : 'engine mode');
  if (!native) run('cargo', ['build', '-q', '--release', '-p', 'nest-ultrafast-engine'], root, 'engine build');
  for (const app of [...new Set(scenarios.map((s) => s.app))]) {
    const appDir = path.join(apps, app);
    buildOracle(appDir);
    run('cargo', ['run', '-q', '-p', 'nest-ultrafast-cli', '--', 'build', ...(native ? ['--native'] : []), '--app', appDir], root, 'nest-ultrafast build');
  }
  let failed = 0;
  let total = 0;
  for (const scenario of scenarios) {
    for (let i = 0; i < runs; i++) {
      total += 1;
      const result = await scenarioOnce(scenario, path.join(apps, scenario.app, 'dist', 'app'));
      const notes = [];
      if (result.counts.missed > 0) notes.push(`${result.counts.missed} missed-deadline warnings left out`);
      if (result.counts.masked > 0) notes.push(`${result.counts.masked} \`ERROR [Scheduler]\` records whose text is not reproduced: masked`);
      if (result.exits) notes.push(`ended by ${result.exits[0]?.signal ?? `exit ${result.exits[0]?.code}`}`);
      const ok = result.differences.length === 0;
      if (!ok) failed += 1;
      console.log(`${ok ? 'ok  ' : 'FAIL'} ${scenario.name}${runs > 1 ? ` (run ${i + 1})` : ''}: ${result.compared} records${notes.length ? ` (${notes.join('; ')})` : ''}`);
      if (args.includes('--show')) {
        console.log(`     nest:           ${JSON.stringify(Object.fromEntries(result.nest))}`);
        console.log(`     nest-ultrafast: ${JSON.stringify(Object.fromEntries(result.ours))}`);
      }
      for (const d of result.differences) {
        console.log(`     ${d.key}`);
        console.log(`       nest:           ${JSON.stringify(d.nest)}`);
        console.log(`       nest-ultrafast: ${JSON.stringify(d.ours)}`);
      }
    }
  }
  console.log(`${total - failed}/${total} matched`);
  process.exitCode = failed > 0 ? 1 : 0;
}

main().catch((error) => {
  console.error(error.message);
  process.exitCode = 2;
});
