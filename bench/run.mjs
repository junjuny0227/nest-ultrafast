#!/usr/bin/env node
// Benchmark: the same NestJS apps as real Nest on Node.js, as the native binary
// (`nest-ultrafast build --native`) and as the engine binary (`nest-ultrafast build`, the
// default). Measures build time, binary size, startup time to the first good response,
// idle RSS, RSS under load, throughput and latency. Method and results: bench/README.md.
//
//   cargo install oha --version 1.17.0 --locked    # the load generator, once
//   node bench/run.mjs                             # full run (about 15 minutes)
//   node bench/run.mjs --quick                     # 1 repeat, short loads: checks the harness
//   node bench/run.mjs --apps hello-world,params   # some apps of bench/config.json
//   node bench/run.mjs --repeats 5                 # more load repeats than config.json's 3
//
// Isolation: the committed HEAD is exported with `git archive` into a work directory
// (default $TMPDIR/nest-ultrafast-bench, --work DIR) and the CLI and engine are built there
// in release mode with --locked, so builds of the checkout that run at the same time do not
// change what is measured. The work directory is deleted at the end (--keep-work keeps it).
// Writes bench/results/<date>-<revision>.json (raw) and .md (tables).

import { execFile, spawn, spawnSync } from 'node:child_process';
import fs from 'node:fs';
import http from 'node:http';
import { createRequire } from 'node:module';
import net from 'node:net';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const OHA_VERSION = '1.17.0';
const MODES = ['node', 'native', 'engine'];
const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const benchDir = path.join(root, 'bench');
const children = new Set();

function parseArgs(argv) {
  const options = { quick: false, keepWork: false, apps: undefined, repeats: undefined, work: path.join(os.tmpdir(), 'nest-ultrafast-bench'), out: undefined };
  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i];
    const value = () => {
      if (i + 1 >= argv.length) throw new Error(`${arg} needs a value`);
      return argv[++i];
    };
    if (arg === '--quick') options.quick = true;
    else if (arg === '--keep-work') options.keepWork = true;
    else if (arg === '--apps') options.apps = value().split(',').filter(Boolean);
    else if (arg === '--repeats') options.repeats = Number.parseInt(value(), 10);
    else if (arg === '--work') options.work = path.resolve(value());
    else if (arg === '--out') options.out = path.resolve(value());
    else throw new Error(`unknown option ${arg} (see the header of bench/run.mjs)`);
  }
  return options;
}

async function main() {
  const options = parseArgs(process.argv.slice(2));
  const config = JSON.parse(fs.readFileSync(path.join(benchDir, 'config.json'), 'utf8'));
  const settings = options.quick
    ? { ...config.load, warmupSeconds: 1, durationSeconds: 2, repeats: 1, startups: 3 }
    : { ...config.load, repeats: config.repeats, startups: config.startups };
  if (options.repeats !== undefined) {
    if (!(options.repeats >= 1)) throw new Error('--repeats needs a number >= 1');
    settings.repeats = options.repeats;
  }
  const port = config.port;
  let apps = config.apps;
  if (options.apps) {
    const unknown = options.apps.filter((name) => !apps.some((app) => app.name === name));
    if (unknown.length > 0) throw new Error(`not in bench/config.json: ${unknown.join(', ')}`);
    apps = apps.filter((app) => options.apps.includes(app.name));
  }

  const oha = checkOha();
  if (await canConnect(port)) throw new Error(`port ${port} is already in use`);
  const environment = describeEnvironment(oha);
  log(`nest-ultrafast ${environment.revision}${environment.dirty ? ' (uncommitted changes are NOT measured: HEAD is)' : ''}, node ${process.version}, oha ${oha.version}`);
  log(`load: ${settings.connections} connections, ${settings.warmupSeconds} s warm-up + ${settings.durationSeconds} s measured, ${settings.repeats} repeats; ${settings.startups} startups per build`);

  // 1. The measured revision, exported and built on its own.
  const work = options.work;
  fs.rmSync(work, { recursive: true, force: true });
  const src = path.join(work, 'src');
  fs.mkdirSync(src, { recursive: true });
  const archive = path.join(work, 'src.tar');
  sh('git', ['archive', '--format=tar', '-o', archive, environment.revision, 'Cargo.toml', 'Cargo.lock', 'crates', 'frontend', 'difftest'], root);
  sh('tar', ['-xf', archive, '-C', src], root);
  fs.symlinkSync(path.join(root, 'node_modules'), path.join(src, 'node_modules'));
  log(`\nbuilding the CLI and the engine (release, --locked) in ${src}`);
  const toolchainMs = timed(() => sh('cargo', ['build', '-q', '--release', '--locked', '-p', 'nest-ultrafast-cli', '-p', 'nest-ultrafast-engine'], src, 'inherit'));
  const exe = process.platform === 'win32' ? '.exe' : '';
  const cli = path.join(src, 'target', 'release', `nest-ultrafast${exe}`);
  const engine = path.join(src, 'target', 'release', `nest-ultrafast-engine${exe}`);
  const toolchain = { buildMs: Math.round(toolchainMs), engineBytes: fs.statSync(engine).size, cliBytes: fs.statSync(cli).size };
  log(`   ${seconds(toolchainMs)}; engine without a program ${mib(toolchain.engineBytes)}`);

  // 2. Each app: three builds, sizes, a check that the routes answer the same.
  const results = [];
  for (const app of apps) {
    log(`\n== ${app.name}`);
    const dir = prepareApp(app, work, src);
    const bin = path.join(work, 'bin', app.name);
    fs.mkdirSync(bin, { recursive: true });
    const binaries = { native: path.join(bin, `native${exe}`), engine: path.join(bin, `engine${exe}`) };
    const env = { NEST_ULTRAFAST_ENGINE: engine };
    let engineProgramBytes;
    const build = {
      nodeTscMs: repeat(settings.repeats, () => timed(() => tsc(dir))),
      engineMs: repeat(settings.repeats, () => timed(() => {
        const said = sh(cli, ['build', '--app', dir, '--out', binaries.engine], dir, 'pipe', env, 'stderr');
        engineProgramBytes = Number(/(\d+) bytes of program/.exec(said)?.[1]);
      })),
      nativeColdMs: [timed(() => {
        fs.rmSync(path.join(dir, '.nest-ultrafast'), { recursive: true, force: true });
        sh(cli, ['build', '--native', '--app', dir, '--out', binaries.native], dir, 'pipe', env);
      })],
      // The app changed, its dependencies did not: cargo compiles the generated crate only.
      nativeRebuildMs: repeat(settings.repeats, () => timed(() => {
        fs.rmSync(path.join(dir, '.nest-ultrafast', 'src', 'main.rs'));
        sh(cli, ['build', '--native', '--app', dir, '--out', binaries.native], dir, 'pipe', env);
      })),
    };
    const sizes = {
      nodeDistJsBytes: jsBytes(path.join(dir, 'dist')),
      nativeBytes: fs.statSync(binaries.native).size,
      engineBytes: fs.statSync(binaries.engine).size,
      engineProgramBytes,
    };
    log(`   build: tsc ${seconds(median(build.nodeTscMs))}, engine ${seconds(median(build.engineMs))}, native cold ${seconds(build.nativeColdMs[0])}, native rebuild ${seconds(median(build.nativeRebuildMs))}`);
    log(`   size: native ${mib(sizes.nativeBytes)}, engine ${mib(sizes.engineBytes)} (program ${sizes.engineProgramBytes} B), node dist ${sizes.nodeDistJsBytes} B of JS`);
    const launchers = {
      node: () => [process.execPath, [path.join(dir, 'dist', 'main.js')]],
      native: () => [binaries.native, []],
      engine: () => [binaries.engine, []],
    };
    const ctx = { app, dir, port, launchers, settings };
    await checkRoutes(ctx);
    results.push({ app, ctx, build, sizes });
  }

  // 3. Startup and idle memory: one discarded launch per build (the first exec of a freshly
  // written binary is slower on macOS), then `startups` launches, the modes interleaved.
  for (const result of results) {
    log(`\n== ${result.app.name}: startup (${settings.startups} launches per build after one discarded)`);
    result.startup = await measureStartups(result.ctx);
    for (const mode of MODES) {
      const s = result.startup[mode];
      log(`   ${mode.padEnd(6)} ready ${fmt(median(s.readyMs))} ms (${fmt(Math.min(...s.readyMs))}-${fmt(Math.max(...s.readyMs))}), idle RSS ${fmt(median(s.idleRssMiB))} MiB`);
    }
  }

  // 4. Load: every route `repeats` times; each run starts a fresh server, warms it up, then
  // measures. The order of the modes rotates between repeats.
  for (const result of results) result.routes = result.app.routes.map((route) => ({ route, runs: { node: [], native: [], engine: [] } }));
  for (let r = 0; r < settings.repeats; r++) {
    const order = MODES.map((_, i) => MODES[(i + r) % MODES.length]);
    for (const result of results) {
      for (const entry of result.routes) {
        for (const mode of order) {
          const run = await measureLoad(result.ctx, entry.route, mode, oha.path);
          entry.runs[mode].push(run);
          log(`   [${r + 1}/${settings.repeats}] ${result.app.name} ${entry.route.name} ${mode}: ${fmt(run.rps)} req/s, p50 ${fmt(run.p50Ms, 3)} ms, p99 ${fmt(run.p99Ms, 3)} ms, peak RSS ${fmt(run.peakRssMiB)} MiB, ${fmt(run.serverCores, 2)} cores`);
        }
      }
    }
  }

  // 5. Results.
  const finished = new Date();
  const document = {
    comment: 'Generated by `node bench/run.mjs`; raw runs plus medians. See bench/README.md.',
    ...environment,
    loadAverageEnd: os.loadavg().map((v) => Number(v.toFixed(2))),
    finished: finished.toISOString(),
    quick: options.quick,
    settings: { ...settings, loadGenerator: `oha ${oha.version}`, port },
    toolchain,
    apps: results.map(({ app, build, sizes, startup, routes }) => ({
      name: app.name,
      source: app.source ?? `corpus ${app.corpus} (${environment.corpusSource})`,
      edits: app.edits,
      build: Object.fromEntries(Object.entries(build).map(([k, v]) => [k, { runs: v.map(Math.round), median: Math.round(median(v)) }])),
      sizes,
      startup: Object.fromEntries(MODES.map((mode) => [mode, { ...startup[mode], ...summary('readyMs', startup[mode].readyMs), ...summary('idleRssMiB', startup[mode].idleRssMiB) }])),
      routes: routes.map(({ route, runs }) => ({
        ...route,
        modes: Object.fromEntries(MODES.map((mode) => [mode, {
          runs: runs[mode],
          ...summary('rps', runs[mode].map((x) => x.rps)),
          ...summary('p50Ms', runs[mode].map((x) => x.p50Ms)),
          ...summary('p99Ms', runs[mode].map((x) => x.p99Ms)),
          ...summary('peakRssMiB', runs[mode].map((x) => x.peakRssMiB)),
          ...summary('serverCores', runs[mode].map((x) => x.serverCores)),
        }])),
      })),
    })),
  };
  const stamp = `${finished.toISOString().slice(0, 10)}-${environment.revision.slice(0, 7)}${options.quick ? '-quick' : ''}`;
  const out = options.out ?? path.join(benchDir, 'results', `${stamp}.json`);
  fs.mkdirSync(path.dirname(out), { recursive: true });
  fs.writeFileSync(out, `${JSON.stringify(document, null, 2)}\n`);
  const markdown = tables(document);
  fs.writeFileSync(out.replace(/\.json$/, '.md'), markdown);
  log(`\n${markdown}`);
  log(`wrote ${path.relative(root, out)} and ${path.relative(root, out.replace(/\.json$/, '.md'))}`);
  if (!options.keepWork) fs.rmSync(work, { recursive: true, force: true });
}

/** The app's directory under the work dir: a difftest app of the exported tree, or a copy of a corpus app. */
function prepareApp(app, work, src) {
  let dir;
  if (app.source) {
    dir = path.join(src, app.source);
  } else {
    const cached = path.join(root, 'corpus', '.cache', 'nest', 'sample', app.corpus);
    if (!fs.existsSync(path.join(cached, 'node_modules'))) {
      throw new Error(`${app.name}: ${cached} has no node_modules; fetch and install it with \`node corpus/run.mjs --app ${app.corpus}\` first`);
    }
    dir = path.join(work, 'apps', app.name);
    const skip = new Set(['node_modules', 'dist', '.nest-ultrafast']);
    fs.cpSync(cached, dir, { recursive: true, filter: (from) => !skip.has(path.basename(from)) && !from.endsWith('.tsbuildinfo') });
    fs.symlinkSync(path.join(cached, 'node_modules'), path.join(dir, 'node_modules'));
  }
  for (const edit of app.edits ?? []) {
    const file = path.join(dir, edit.file);
    const text = fs.readFileSync(file, 'utf8');
    if (!text.includes(edit.from)) throw new Error(`${app.name}: ${edit.file} no longer contains ${JSON.stringify(edit.from)}`);
    fs.writeFileSync(file, text.replace(edit.from, edit.to));
    log(`   edited ${edit.file}: ${edit.from} -> ${edit.to} (${edit.why})`);
  }
  return dir;
}

/** The oracle build: the app's own TypeScript compiles src/ into dist/. */
function tsc(dir) {
  fs.rmSync(path.join(dir, 'dist'), { recursive: true, force: true });
  const compiler = createRequire(path.join(dir, 'package.json')).resolve('typescript/bin/tsc');
  sh(process.execPath, [compiler, '-p', 'tsconfig.build.json', '--incremental', 'false'], dir);
}

/** Every route once to each build: status, content-type and body must equal Node's. */
async function checkRoutes({ app, dir, port, launchers }) {
  const answers = {};
  for (const mode of MODES) {
    const server = await launch(launchers[mode], dir, port, app.routes[0]);
    try {
      answers[mode] = [];
      for (const route of app.routes) answers[mode].push(await send(port, route));
    } finally {
      await stop(server.child);
    }
  }
  app.routes.forEach((route, i) => {
    const expected = answers.node[i];
    if (expected.status !== route.status) throw new Error(`${app.name} ${route.name}: Nest answers ${expected.status}, bench/config.json expects ${route.status}`);
    for (const mode of ['native', 'engine']) {
      const actual = answers[mode][i];
      const same = actual.status === expected.status && actual.contentType === expected.contentType && actual.body.equals(expected.body);
      if (!same) throw new Error(`${app.name} ${route.name}: ${mode} answers ${actual.status} ${JSON.stringify(actual.body.toString())}, Nest ${expected.status} ${JSON.stringify(expected.body.toString())}`);
    }
  });
  log(`   ${app.routes.length} routes answer the same in the three builds (status, content-type, body)`);
}

async function measureStartups({ app, dir, port, launchers, settings }) {
  const route = app.routes[0];
  const startup = Object.fromEntries(MODES.map((mode) => [mode, { readyMs: [], idleRssMiB: [] }]));
  for (const mode of MODES) {
    const server = await launch(launchers[mode], dir, port, route);
    await stop(server.child);
  }
  for (let i = 0; i < settings.startups; i++) {
    for (const mode of MODES) {
      const server = await launch(launchers[mode], dir, port, route);
      try {
        await sleep(500);
        startup[mode].readyMs.push(Number(server.readyMs.toFixed(1)));
        startup[mode].idleRssMiB.push((await usage(server.child.pid)).rssMiB);
      } finally {
        await stop(server.child);
      }
    }
  }
  return startup;
}

async function measureLoad({ dir, port, launchers, settings }, route, mode, ohaPath) {
  const server = await launch(launchers[mode], dir, port, route);
  try {
    await oha(ohaPath, port, route, settings.connections, settings.warmupSeconds);
    const before = await usage(server.child.pid);
    const samples = [];
    let sampling = true;
    const sampler = (async () => {
      while (sampling) {
        const value = await usage(server.child.pid).catch(() => undefined);
        if (value !== undefined) samples.push(value.rssMiB);
        await sleep(100);
      }
    })();
    const loadAverage = os.loadavg()[0];
    const report = await oha(ohaPath, port, route, settings.connections, settings.durationSeconds);
    sampling = false;
    await sampler;
    const after = await usage(server.child.pid);
    if (server.child.exitCode !== null || server.child.signalCode !== null) throw new Error(`${mode} server exited during the load: ${server.stderr()}`);
    const statuses = report.statusCodeDistribution ?? {};
    const errors = report.errorDistribution ?? {};
    const good = statuses[String(route.status)] ?? 0;
    const total = Object.values(statuses).reduce((a, b) => a + b, 0);
    if (good === 0 || good !== total || Object.keys(errors).length > 0) {
      throw new Error(`${mode} ${route.method} ${route.path}: statuses ${JSON.stringify(statuses)}, errors ${JSON.stringify(errors)} (expected only ${route.status})`);
    }
    return {
      rps: Math.round(report.summary.requestsPerSec),
      requests: total,
      meanMs: Number((report.summary.average * 1000).toFixed(3)),
      p50Ms: Number((report.latencyPercentiles.p50 * 1000).toFixed(3)),
      p99Ms: Number((report.latencyPercentiles.p99 * 1000).toFixed(3)),
      maxMs: Number((report.summary.slowest * 1000).toFixed(3)),
      rssBeforeMiB: before.rssMiB,
      peakRssMiB: Math.max(before.rssMiB, after.rssMiB, ...samples),
      // CPU time the server used while measured, over the wall time: 1.0 is one core busy.
      serverCores: Number(((after.cpuSeconds - before.cpuSeconds) / report.summary.total).toFixed(2)),
      loadAverage1m: Number(loadAverage.toFixed(2)),
    };
  } finally {
    await stop(server.child);
  }
}

/** oha with a fixed number of connections for `secs` seconds; its JSON report. */
function oha(ohaPath, port, route, connections, secs) {
  const args = ['--no-tui', '--output-format', 'json', '-c', String(connections), '-z', `${secs}s`, '-w', '-m', route.method];
  for (const [name, value] of Object.entries(route.headers ?? {})) args.push('-H', `${name}: ${value}`);
  if (route.body !== undefined) args.push('-d', route.body);
  args.push(`http://127.0.0.1:${port}${route.path}`);
  return new Promise((resolve, reject) => {
    execFile(ohaPath, args, { maxBuffer: 64 * 1024 * 1024 }, (error, stdout, stderr) => {
      if (error) reject(new Error(`oha failed: ${stderr || error.message}`));
      else resolve(JSON.parse(stdout));
    });
  });
}

/** Starts a server and waits for the first response with the route's status; ready time from spawn. */
async function launch(launcher, cwd, port, route) {
  if (await canConnect(port)) throw new Error(`port ${port} is already in use`);
  const [command, args] = launcher();
  const started = performance.now();
  const child = spawn(command, args, { cwd, env: { ...process.env, PORT: String(port), NO_COLOR: '1' }, stdio: ['ignore', 'ignore', 'pipe'] });
  children.add(child);
  let stderr = '';
  child.stderr.setEncoding('utf8');
  child.stderr.on('data', (chunk) => { stderr += chunk; });
  child.on('error', (error) => { stderr += String(error); });
  for (;;) {
    if (child.exitCode !== null || child.signalCode !== null) throw new Error(`${command} exited before answering:\n${stderr}`);
    if (performance.now() - started > 30_000) {
      await stop(child);
      throw new Error(`${command} did not answer within 30 s:\n${stderr}`);
    }
    const response = await send(port, route).catch(() => undefined);
    if (response?.status === route.status) return { child, readyMs: performance.now() - started, stderr: () => stderr };
    if (response === undefined) await sleep(1);
    else await sleep(5);
  }
}

function send(port, { method, path: target, headers = {}, body }) {
  return new Promise((resolve, reject) => {
    const all = { ...headers };
    if (body !== undefined) all['content-length'] = Buffer.byteLength(body);
    const req = http.request({ host: '127.0.0.1', port, method, path: target, headers: all, agent: false }, (res) => {
      const chunks = [];
      res.on('data', (chunk) => chunks.push(chunk));
      res.on('end', () => resolve({ status: res.statusCode, contentType: res.headers['content-type'], body: Buffer.concat(chunks) }));
      res.on('error', reject);
    });
    req.on('error', reject);
    req.end(body);
  });
}

function stop(child) {
  children.delete(child);
  if (child.exitCode !== null || child.signalCode !== null) return Promise.resolve();
  return new Promise((resolve) => {
    const kill = setTimeout(() => child.kill('SIGKILL'), 5_000);
    child.once('exit', () => { clearTimeout(kill); resolve(); });
    child.kill('SIGTERM');
  });
}

/** Resident memory (MiB) and CPU time used so far (s, user + system) of a process, from ps. */
function usage(pid) {
  return new Promise((resolve, reject) => {
    execFile('ps', ['-o', 'rss=,time=', '-p', String(pid)], (error, stdout) => {
      const [rss, time] = stdout.trim().split(/\s+/);
      const kib = Number.parseInt(rss, 10);
      if (error || Number.isNaN(kib) || !time) {
        reject(new Error(`no ps line for ${pid}`));
        return;
      }
      // [[dd-]hh:]mm:ss.cc
      const [days, clock] = time.includes('-') ? time.split('-') : ['0', time];
      const cpuSeconds = clock.split(':').reduce((total, part) => total * 60 + Number(part), 0) + Number(days) * 86400;
      resolve({ rssMiB: Number((kib / 1024).toFixed(1)), cpuSeconds });
    });
  });
}

function canConnect(port) {
  return new Promise((resolve) => {
    const socket = net.connect(port, '127.0.0.1');
    socket.once('connect', () => { socket.destroy(); resolve(true); });
    socket.once('error', () => resolve(false));
  });
}

function checkOha() {
  const which = spawnSync('oha', ['--version'], { encoding: 'utf8' });
  const fallback = path.join(os.homedir(), '.cargo', 'bin', 'oha');
  const found = which.status === 0 ? { path: 'oha', out: which.stdout } : (() => {
    const r = spawnSync(fallback, ['--version'], { encoding: 'utf8' });
    return r.status === 0 ? { path: fallback, out: r.stdout } : undefined;
  })();
  const version = found?.out.trim().split(/\s+/)[1];
  if (version !== OHA_VERSION) {
    throw new Error(`the load generator is oha ${OHA_VERSION} (found ${version ?? 'none'}): cargo install oha --version ${OHA_VERSION} --locked`);
  }
  return { path: found.path, version };
}

function describeEnvironment(oha) {
  const git = (...args) => sh('git', args, root).trim();
  const appsToml = fs.readFileSync(path.join(root, 'corpus', 'apps.toml'), 'utf8');
  const corpusCommit = /^commit = "([0-9a-f]+)"/m.exec(appsToml)?.[1];
  const macos = process.platform === 'darwin' ? sh('sw_vers', ['-productVersion'], root).trim() : undefined;
  return {
    revision: git('rev-parse', 'HEAD'),
    dirty: git('status', '--porcelain', '--', 'crates', 'frontend', 'difftest', 'Cargo.toml', 'Cargo.lock') !== '',
    started: new Date().toISOString(),
    node: process.version,
    rustc: sh('rustc', ['--version'], root).trim(),
    cargo: sh('cargo', ['--version'], root).trim(),
    loadGenerator: `oha ${oha.version}`,
    os: `${os.type()} ${os.release()}${macos ? ` (macOS ${macos})` : ''} ${os.arch()}`,
    cpu: `${os.cpus()[0]?.model ?? 'unknown'}, ${os.cpus().length} logical cores`,
    memoryGiB: Math.round(os.totalmem() / 2 ** 30),
    loadAverageStart: os.loadavg().map((v) => Number(v.toFixed(2))),
    corpusSource: `nestjs/nest@${corpusCommit}`,
  };
}

function tables(doc) {
  const lines = [];
  const md = (cells) => lines.push(`| ${cells.join(' | ')} |`);
  const spread = (s, key, digits = 0) => `${fmt(s[`${key}Median`], digits)} (${fmt(s[`${key}Min`], digits)}-${fmt(s[`${key}Max`], digits)})`;
  lines.push(`Revision ${doc.revision.slice(0, 7)}, node ${doc.node}, ${doc.rustc.split(' (')[0]}, ${doc.loadGenerator}; ${doc.cpu}, ${doc.memoryGiB} GiB, ${doc.os}.`);
  lines.push(`Load: ${doc.settings.connections} connections, ${doc.settings.warmupSeconds} s warm-up, ${doc.settings.durationSeconds} s measured, ${doc.settings.repeats} repeats (fresh server each); median (min-max). Startup: ${doc.settings.startups} launches per build after one discarded.`);
  lines.push('', '### Throughput and latency', '');
  md(['App', 'Route', 'Build', 'req/s', 'p50 ms', 'p99 ms', 'peak RSS MiB', 'server CPU cores']);
  md(['---', '---', '---', '---:', '---:', '---:', '---:', '---:']);
  for (const app of doc.apps) {
    for (const route of app.routes) {
      for (const mode of MODES) {
        const s = route.modes[mode];
        md([app.name, route.name, mode, spread(s, 'rps'), spread(s, 'p50Ms', 3), spread(s, 'p99Ms', 3), spread(s, 'peakRssMiB', 1), fmt(s.serverCoresMedian, 2)]);
      }
    }
  }
  lines.push('', '### Startup and idle memory', '');
  md(['App', 'Build', 'ready ms', 'idle RSS MiB']);
  md(['---', '---', '---:', '---:']);
  for (const app of doc.apps) {
    for (const mode of MODES) md([app.name, mode, spread(app.startup[mode], 'readyMs', 1), spread(app.startup[mode], 'idleRssMiB', 1)]);
  }
  lines.push('', '### Build time and size', '');
  md(['App', 'tsc (Node) s', 'engine build s', 'native cold s', 'native rebuild s', 'engine binary MiB (program B)', 'native binary MiB', 'Node dist JS KiB']);
  md(['---', '---:', '---:', '---:', '---:', '---:', '---:', '---:']);
  for (const app of doc.apps) {
    const b = app.build;
    md([app.name, fmt(b.nodeTscMs.median / 1000, 2), fmt(b.engineMs.median / 1000, 2), fmt(b.nativeColdMs.median / 1000, 1), fmt(b.nativeRebuildMs.median / 1000, 1),
      `${fmt(app.sizes.engineBytes / 2 ** 20, 2)} (${app.sizes.engineProgramBytes})`, fmt(app.sizes.nativeBytes / 2 ** 20, 2), fmt(app.sizes.nodeDistJsBytes / 1024, 1)]);
  }
  lines.push('', `One-time: CLI + engine release build ${fmt(doc.toolchain.buildMs / 1000, 1)} s; the engine without a program is ${fmt(doc.toolchain.engineBytes / 2 ** 20, 2)} MiB. Node needs a Node.js installation and node_modules besides dist/ (not counted).`, '');
  return lines.join('\n');
}

function summary(key, values) {
  return { [`${key}Median`]: median(values), [`${key}Min`]: Math.min(...values), [`${key}Max`]: Math.max(...values) };
}

function median(values) {
  const sorted = [...values].sort((a, b) => a - b);
  const mid = sorted.length >> 1;
  return sorted.length % 2 ? sorted[mid] : (sorted[mid - 1] + sorted[mid]) / 2;
}

function repeat(n, fn) {
  return Array.from({ length: n }, fn);
}

function jsBytes(dir) {
  let total = 0;
  for (const entry of fs.readdirSync(dir, { withFileTypes: true, recursive: true })) {
    if (entry.isFile() && entry.name.endsWith('.js')) total += fs.statSync(path.join(entry.parentPath, entry.name)).size;
  }
  return total;
}

function timed(fn) {
  const started = performance.now();
  fn();
  return performance.now() - started;
}

function sh(command, args, cwd, stdio = 'pipe', env = {}, output = 'stdout') {
  const result = spawnSync(command, args, { cwd, env: { ...process.env, ...env }, encoding: 'utf8', maxBuffer: 64 * 1024 * 1024, stdio: ['ignore', stdio, stdio] });
  if (result.status !== 0) {
    throw new Error(`${command} ${args.join(' ')} failed (exit ${result.status ?? result.signal ?? result.error})\n${result.stdout ?? ''}${result.stderr ?? ''}`);
  }
  return result[output] ?? '';
}

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const fmt = (value, digits = 0) => (value === undefined || Number.isNaN(value) ? '-' : value.toLocaleString('en-US', { minimumFractionDigits: digits, maximumFractionDigits: digits }));
const seconds = (ms) => `${(ms / 1000).toFixed(2)} s`;
const mib = (bytes) => `${(bytes / 2 ** 20).toFixed(2)} MiB`;
const log = (line) => console.log(line);

for (const signal of ['SIGINT', 'SIGTERM']) {
  process.on(signal, () => {
    for (const child of children) child.kill('SIGKILL');
    process.exit(130);
  });
}

main().catch((error) => {
  for (const child of children) child.kill('SIGKILL');
  console.error(error.message);
  process.exitCode = 1;
});
