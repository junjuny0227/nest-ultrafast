#!/usr/bin/env node
// Benchmark: the same NestJS apps as real Nest on Node.js, as the native binary
// (`nest-ultrafast build --native`) and as the engine binary (`nest-ultrafast build`, the
// default). Measures build time, binary size, startup time to the first good response,
// idle RSS, RSS under load, throughput and latency. Method and results: bench/README.md.
//
//   cargo install oha --version 1.17.0 --locked    # the load generator, once
//   node bench/run.mjs                             # full run of the DB suite (Prisma, TypeORM on Postgres)
//   node bench/run.mjs --suite http                # the earlier suite without a database (about 15 minutes)
//   node bench/run.mjs --quick                     # 1 repeat, short loads: checks the harness
//   node bench/run.mjs --apps hello-world,params   # some apps of the suite in bench/config.json
//   node bench/run.mjs --repeats 5                 # more load repeats than config.json's 3
//
// Suites (bench/config.json `suites`): `db` (the default) runs difftest apps that read and
// write PostgreSQL through Prisma or TypeORM; `http` runs the apps without a database. A DB
// app (`"db": true`) takes its seed and environment from difftest/cases/<case>.db.json and
// <case>.env.json. One embedded PostgreSQL server (the root devDependency
// `embedded-postgres`, as difftest/db.mjs uses) runs in the work directory; every server
// launch gets a fresh copy of the app's seeded template database, so each build reads and
// writes the same rows. Its connection pool is the app's own (same code in all three builds).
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
import { readDbSpec } from '../difftest/db.mjs';
import { generatePrisma } from '../difftest/lib.mjs';

const OHA_VERSION = '1.17.0';
const MODES = ['node', 'native', 'engine'];
const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const benchDir = path.join(root, 'bench');
const casesDir = path.join(root, 'difftest', 'cases');
const requireRoot = createRequire(path.join(root, 'package.json'));
const PG_USER = 'postgres';
const PG_PASSWORD = 'password';
const PG_HOST = '127.0.0.1';
let postgres = null;
const children = new Set();

function parseArgs(argv) {
  const options = { suite: 'db', quick: false, keepWork: false, apps: undefined, repeats: undefined, work: path.join(os.tmpdir(), 'nest-ultrafast-bench'), out: undefined };
  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i];
    const value = () => {
      if (i + 1 >= argv.length) throw new Error(`${arg} needs a value`);
      return argv[++i];
    };
    if (arg === '--quick') options.quick = true;
    else if (arg === '--keep-work') options.keepWork = true;
    else if (arg === '--suite') options.suite = value();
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
  const suite = config.suites[options.suite];
  if (!suite) throw new Error(`--suite: ${options.suite} is not one of ${Object.keys(config.suites).join(', ')}`);
  let apps = suite.apps;
  if (options.apps) {
    const unknown = options.apps.filter((name) => !apps.some((app) => app.name === name));
    if (unknown.length > 0) throw new Error(`not in suite ${options.suite} of bench/config.json: ${unknown.join(', ')}`);
    apps = apps.filter((app) => options.apps.includes(app.name));
  }
  // The generated Prisma client lives in the shared node_modules/.prisma/client, and Node
  // reads it at run time: one Prisma schema per run.
  const prismaApps = apps.filter((app) => app.source && fs.existsSync(path.join(root, app.source, 'prisma', 'schema.prisma')));
  if (prismaApps.length > 1) throw new Error(`one Prisma app per run (they share node_modules/.prisma/client): ${prismaApps.map((app) => app.name).join(', ')}`);

  const oha = checkOha();
  if (await canConnect(port)) throw new Error(`port ${port} is already in use`);
  const environment = describeEnvironment(oha);
  log(`suite ${options.suite}: ${apps.map((app) => app.name).join(', ')}`);
  log(`nest-ultrafast ${environment.revision}${environment.dirty ? ' (uncommitted changes are NOT measured: HEAD is)' : ''}, node ${process.version}, oha ${oha.version}`);
  log(`load: ${settings.connections} connections, ${settings.warmupSeconds} s warm-up + ${settings.durationSeconds} s measured, ${settings.repeats} repeats; ${settings.startups} startups per build`);

  // 1. The measured revision, exported and built on its own.
  const work = options.work;
  fs.rmSync(work, { recursive: true, force: true });
  const src = path.join(work, 'src');
  fs.mkdirSync(src, { recursive: true });
  const archive = path.join(work, 'src.tar');
  sh('git', ['archive', '--format=tar', '-o', archive, environment.revision, 'Cargo.toml', 'Cargo.lock', 'crates', 'frontend', 'difftest', 'npm/nest-ultrafast/lib/platforms.json'], root);
  sh('tar', ['-xf', archive, '-C', src], root);
  fs.symlinkSync(path.join(root, 'node_modules'), path.join(src, 'node_modules'));
  log(`\nbuilding the CLI and the engine (release, --locked) in ${src}`);
  const toolchainMs = timed(() => sh('cargo', ['build', '-q', '--release', '--locked', '-p', 'nest-ultrafast-cli', '-p', 'nest-ultrafast-engine'], src, 'inherit'));
  const exe = process.platform === 'win32' ? '.exe' : '';
  const cli = path.join(src, 'target', 'release', `nest-ultrafast${exe}`);
  const engine = path.join(src, 'target', 'release', `nest-ultrafast-engine${exe}`);
  const toolchain = { buildMs: Math.round(toolchainMs), engineBytes: fs.statSync(engine).size, cliBytes: fs.statSync(cli).size };
  log(`   ${seconds(toolchainMs)}; engine without a program ${mib(toolchain.engineBytes)}`);

  if (apps.some((app) => app.db)) {
    postgres = await startPostgres(path.join(work, 'postgres'));
    environment.postgres = postgres.describe;
    log(`postgres ${postgres.describe.version} on 127.0.0.1:${postgres.port} (${postgres.describe.flags.join(' ')})`);
  }

  // 2. Each app: three builds, sizes, a check that the routes answer the same.
  const results = [];
  for (const app of apps) {
    log(`\n== ${app.name}`);
    const dir = prepareApp(app, work, src);
    const database = app.db ? await prepareDatabase(app, dir) : undefined;
    if (database) generatePrisma(dir);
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
    const modules = nodeModules(dir);
    const sizes = {
      nodeDistJsBytes: jsBytes(path.join(dir, 'dist')),
      nodeModulesBytes: modules.bytes,
      nodeModulesPackages: modules.packages,
      nativeBytes: fs.statSync(binaries.native).size,
      engineBytes: fs.statSync(binaries.engine).size,
      engineProgramBytes,
    };
    log(`   build: tsc ${seconds(median(build.nodeTscMs))}, engine ${seconds(median(build.engineMs))}, native cold ${seconds(build.nativeColdMs[0])}, native rebuild ${seconds(median(build.nativeRebuildMs))}`);
    log(`   size: native ${mib(sizes.nativeBytes)}, engine ${mib(sizes.engineBytes)} (program ${sizes.engineProgramBytes} B), node dist ${sizes.nodeDistJsBytes} B of JS + node_modules ${mib(sizes.nodeModulesBytes)} (${sizes.nodeModulesPackages} packages)`);
    const launchers = {
      node: () => [process.execPath, [path.join(dir, 'dist', 'main.js')]],
      native: () => [binaries.native, []],
      engine: () => [binaries.engine, []],
    };
    const ctx = { app, dir, port, launchers, settings, database, env: appEnv(app) };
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
    suite: options.suite,
    settings: { ...settings, loadGenerator: `oha ${oha.version}`, port },
    toolchain,
    apps: results.map(({ app, build, sizes, startup, routes }) => ({
      name: app.name,
      source: app.source ?? `corpus ${app.corpus} (${environment.corpusSource})`,
      edits: app.edits,
      ...(app.db ? { database: { cases: app.cases ?? app.name, pool: app.pool } } : {}),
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
          ...summary('rssAfterMiB', runs[mode].map((x) => x.rssAfterMiB)),
          ...summary('serverCores', runs[mode].map((x) => x.serverCores)),
        }])),
      })),
    })),
  };
  const stamp = `${finished.toISOString().slice(0, 10)}-${environment.revision.slice(0, 7)}${options.suite === 'http' ? '' : `-${options.suite}`}${options.quick ? '-quick' : ''}`;
  const out = options.out ?? path.join(benchDir, 'results', `${stamp}.json`);
  fs.mkdirSync(path.dirname(out), { recursive: true });
  fs.writeFileSync(out, `${JSON.stringify(document, null, 2)}\n`);
  const markdown = tables(document);
  fs.writeFileSync(out.replace(/\.json$/, '.md'), markdown);
  log(`\n${markdown}`);
  log(`wrote ${path.relative(root, out)} and ${path.relative(root, out.replace(/\.json$/, '.md'))}`);
  await stopPostgres();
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

/** A DB app's variables from difftest/cases/<case>.env.json (e.g. TZ), or none. */
function appEnv(app) {
  if (!app.db) return {};
  const file = path.join(casesDir, `${app.cases ?? app.name}.env.json`);
  return fs.existsSync(file) ? JSON.parse(fs.readFileSync(file, 'utf8')) : {};
}

/** The run's one PostgreSQL server (embedded-postgres, C locale, UTC, as difftest/db.mjs). */
async function startPostgres(databaseDir) {
  const { default: EmbeddedPostgres } = await import(requireRoot.resolve('embedded-postgres'));
  fs.rmSync(databaseDir, { recursive: true, force: true });
  const port = await freePort();
  const flags = ['-c', 'TimeZone=UTC', '-c', 'fsync=off', '-c', `listen_addresses=${PG_HOST}`];
  const said = [];
  const pg = new EmbeddedPostgres({
    databaseDir,
    user: PG_USER,
    password: PG_PASSWORD,
    port,
    persistent: false,
    autoRehydrateSymlinks: true,
    initdbFlags: ['--locale=C', '--encoding=UTF8', '--lc-messages=C'],
    postgresFlags: flags,
    onLog: (message) => said.push(String(message)),
    onError: (message) => said.push(String(message)),
  });
  try {
    await pg.initialise();
    await pg.start();
  } catch (error) {
    throw new Error(`embedded PostgreSQL did not start: ${error.message}\n${said.join('')}`);
  }
  const server = { pg, port, databaseDir };
  const client = await pgClient(server);
  try {
    const { rows } = await client.query("SELECT current_setting('server_version') AS version, current_setting('max_connections') AS max");
    server.describe = { version: rows[0].version, maxConnections: Number(rows[0].max), flags: flags.filter((f) => f !== '-c'), package: `embedded-postgres ${packageVersion('embedded-postgres')}` };
  } finally {
    await client.end();
  }
  return server;
}

async function stopPostgres() {
  if (!postgres) return;
  const { pg } = postgres;
  postgres = null;
  await pg.stop();
}

async function pgClient(server, database = 'postgres') {
  const { Client } = requireRoot('pg');
  const client = new Client({ host: PG_HOST, port: server.port, user: PG_USER, password: PG_PASSWORD, database });
  await client.connect();
  return client;
}

const ident = (name) => `"${name.replaceAll('"', '""')}"`;

/**
 * The app's template database, seeded as difftest/cases/<case>.db.json says; `fresh()`
 * copies it for one server launch and returns `{ env, drop() }`. The server reaches
 * PostgreSQL directly (no recording proxy as in difftest).
 */
async function prepareDatabase(app, dir) {
  const spec = readDbSpec(casesDir, app.cases ?? app.name);
  if (!spec) throw new Error(`${app.name}: difftest/cases/${app.cases ?? app.name}.db.json is missing`);
  const template = `${app.name.replace(/[^a-z0-9]/g, '_')}_template`;
  const admin = await pgClient(postgres);
  try {
    await admin.query(`DROP DATABASE IF EXISTS ${ident(template)}`);
    await admin.query(`CREATE DATABASE ${ident(template)}`);
  } finally {
    await admin.end();
  }
  if (spec.seed) {
    const seeding = await pgClient(postgres, template);
    try {
      await seeding.query(fs.readFileSync(path.join(dir, spec.seed), 'utf8'));
    } finally {
      await seeding.end();
    }
  }
  let copies = 0;
  return {
    async fresh() {
      const database = `${template.replace(/_template$/, '')}_${++copies}`;
      const client = await pgClient(postgres);
      try {
        await client.query(`CREATE DATABASE ${ident(database)} TEMPLATE ${ident(template)}`);
      } finally {
        await client.end();
      }
      const values = { user: PG_USER, password: PG_PASSWORD, host: PG_HOST, port: String(postgres.port), database };
      const env = Object.fromEntries(Object.entries(spec.env ?? {}).map(([k, v]) => [k, v.replace(/\{(\w+)\}/g, (all, key) => values[key] ?? all)]));
      return {
        env,
        async drop() {
          if (!postgres) return;
          const dropping = await pgClient(postgres);
          try {
            await dropping.query(`DROP DATABASE IF EXISTS ${ident(database)} WITH (FORCE)`);
          } finally {
            await dropping.end();
          }
        },
      };
    },
  };
}

/**
 * What the Node build needs besides dist/: the installed packages its `dependencies` reach
 * (each package's dependencies, non-optional peers and installed optional dependencies,
 * resolved as Node does from the requiring package), plus the generated Prisma client.
 * Bytes on disk of each package directory without its nested node_modules (those are
 * packages of their own, counted when reached). Node.js itself is not counted.
 */
function nodeModules(dir) {
  const seen = new Map();
  const resolveFrom = (from, name) => {
    for (let at = from; ; at = path.dirname(at)) {
      const candidate = path.join(at, 'node_modules', name);
      if (fs.existsSync(path.join(candidate, 'package.json'))) return fs.realpathSync(candidate);
      if (path.dirname(at) === at) return undefined;
    }
  };
  const visit = (pkgDir) => {
    if (seen.has(pkgDir)) return;
    const manifest = JSON.parse(fs.readFileSync(path.join(pkgDir, 'package.json'), 'utf8'));
    seen.set(pkgDir, manifest.name);
    const optionalPeers = new Set(Object.entries(manifest.peerDependenciesMeta ?? {}).filter(([, meta]) => meta.optional).map(([name]) => name));
    const wanted = [
      ...Object.keys(manifest.dependencies ?? {}),
      ...Object.keys(manifest.optionalDependencies ?? {}),
      ...Object.keys(manifest.peerDependencies ?? {}).filter((name) => !optionalPeers.has(name)),
    ];
    for (const name of wanted) {
      const found = resolveFrom(pkgDir, name);
      if (found) visit(found);
      else if (!manifest.optionalDependencies?.[name]) throw new Error(`${manifest.name}: dependency ${name} is not installed`);
    }
    if (manifest.name === '@prisma/client') {
      const generated = resolveFrom(pkgDir, '.prisma/client');
      if (generated) visit(generated);
    }
  };
  const app = JSON.parse(fs.readFileSync(path.join(dir, 'package.json'), 'utf8'));
  for (const name of Object.keys(app.dependencies ?? {})) {
    const found = resolveFrom(fs.realpathSync(dir), name) ?? resolveFrom(dir, name);
    if (!found) throw new Error(`${app.name}: dependency ${name} is not installed`);
    visit(found);
  }
  let bytes = 0;
  for (const pkgDir of seen.keys()) bytes += treeBytes(pkgDir);
  return { bytes, packages: seen.size };
}

/** Bytes of the files under `dir`, leaving out nested node_modules. */
function treeBytes(dir) {
  let total = 0;
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      if (entry.name !== 'node_modules') total += treeBytes(full);
    } else if (entry.isFile()) {
      total += fs.statSync(full).size;
    }
  }
  return total;
}

function packageVersion(name) {
  for (let at = root; ; at = path.dirname(at)) {
    const file = path.join(at, 'node_modules', name, 'package.json');
    if (fs.existsSync(file)) return JSON.parse(fs.readFileSync(file, 'utf8')).version;
    if (path.dirname(at) === at) return undefined;
  }
}

function freePort() {
  return new Promise((resolve, reject) => {
    const probe = net.createServer();
    probe.once('error', reject);
    probe.listen(0, PG_HOST, () => {
      const { port } = probe.address();
      probe.close(() => resolve(port));
    });
  });
}

/** The oracle build: the app's own TypeScript compiles src/ into dist/. */
function tsc(dir) {
  fs.rmSync(path.join(dir, 'dist'), { recursive: true, force: true });
  const compiler = createRequire(path.join(dir, 'package.json')).resolve('typescript/bin/tsc');
  sh(process.execPath, [compiler, '-p', 'tsconfig.build.json', '--incremental', 'false'], dir);
}

/** Every route once to each build: status, content-type and body must equal Node's. */
async function checkRoutes(ctx) {
  const { app, port } = ctx;
  const answers = {};
  for (const mode of MODES) {
    const server = await start(ctx, mode, app.routes[0]);
    try {
      answers[mode] = [];
      for (const route of app.routes) answers[mode].push(masked(route, await send(port, route)));
    } finally {
      await finish(server);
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
  log(`   ${app.routes.length} routes answer the same in the three builds (status, content-type, body${app.routes.some((route) => route.mask) ? ', masked as bench/config.json says' : ''})`);
}

/** The response with the route's `mask` ([regex, replacement] pairs, for clock values) applied to its body. */
function masked(route, response) {
  if (!route.mask) return response;
  let text = response.body.toString('utf8');
  for (const [pattern, replacement] of route.mask) text = text.replace(new RegExp(pattern, 'g'), replacement);
  return { ...response, body: Buffer.from(text) };
}

/** Launches one build: a fresh copy of the app's database first, if it has one. */
async function start(ctx, mode, route) {
  const database = ctx.database ? await ctx.database.fresh() : undefined;
  try {
    const server = await launch(ctx.launchers[mode], ctx.dir, ctx.port, route, { ...ctx.env, ...database?.env });
    return { ...server, database };
  } catch (error) {
    await database?.drop();
    throw error;
  }
}

async function finish(server) {
  await stop(server.child);
  await server.database?.drop();
}

async function measureStartups(ctx) {
  const { app, settings } = ctx;
  const route = app.routes[0];
  const startup = Object.fromEntries(MODES.map((mode) => [mode, { readyMs: [], idleRssMiB: [] }]));
  for (const mode of MODES) await finish(await start(ctx, mode, route));
  for (let i = 0; i < settings.startups; i++) {
    for (const mode of MODES) {
      const server = await start(ctx, mode, route);
      try {
        await sleep(500);
        startup[mode].readyMs.push(Number(server.readyMs.toFixed(1)));
        startup[mode].idleRssMiB.push((await usage(server.child.pid)).rssMiB);
      } finally {
        await finish(server);
      }
    }
  }
  return startup;
}

async function measureLoad(ctx, route, mode, ohaPath) {
  const { port, settings } = ctx;
  const server = await start(ctx, mode, route);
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
      rssAfterMiB: after.rssMiB,
      // CPU time the server used while measured, over the wall time: 1.0 is one core busy.
      serverCores: Number(((after.cpuSeconds - before.cpuSeconds) / report.summary.total).toFixed(2)),
      loadAverage1m: Number(loadAverage.toFixed(2)),
    };
  } finally {
    await finish(server);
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
async function launch(launcher, cwd, port, route, env = {}) {
  if (await canConnect(port)) throw new Error(`port ${port} is already in use`);
  const [command, args] = launcher();
  const started = performance.now();
  const child = spawn(command, args, { cwd, env: { ...process.env, ...env, PORT: String(port), NO_COLOR: '1' }, stdio: ['ignore', 'ignore', 'pipe'] });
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
  if (doc.postgres) lines.push(`PostgreSQL ${doc.postgres.version} (${doc.postgres.package}, ${doc.postgres.flags.join(' ')}), a fresh copy of the seeded database per server launch; pools: ${doc.apps.filter((a) => a.database).map((a) => `${a.name} ${a.database.pool}`).join(', ')}.`);
  lines.push(`Load: ${doc.settings.connections} connections, ${doc.settings.warmupSeconds} s warm-up, ${doc.settings.durationSeconds} s measured, ${doc.settings.repeats} repeats (fresh server each); median (min-max). Startup: ${doc.settings.startups} launches per build after one discarded.`);
  lines.push('', '### Throughput and latency', '');
  md(['App', 'Route', 'Build', 'req/s', 'p50 ms', 'p99 ms', 'peak RSS MiB', 'RSS after MiB', 'server CPU cores']);
  md(['---', '---', '---', '---:', '---:', '---:', '---:', '---:', '---:']);
  for (const app of doc.apps) {
    for (const route of app.routes) {
      for (const mode of MODES) {
        const s = route.modes[mode];
        md([app.name, route.name, mode, spread(s, 'rps'), spread(s, 'p50Ms', 3), spread(s, 'p99Ms', 3), spread(s, 'peakRssMiB', 1), s.rssAfterMiBMedian === undefined ? '-' : spread(s, 'rssAfterMiB', 1), fmt(s.serverCoresMedian, 2)]);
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
  md(['App', 'tsc (Node) s', 'engine build s', 'native cold s', 'native rebuild s', 'engine binary MiB (program B)', 'native binary MiB', 'Node dist JS KiB', 'Node node_modules MiB (packages)']);
  md(['---', '---:', '---:', '---:', '---:', '---:', '---:', '---:', '---:']);
  for (const app of doc.apps) {
    const b = app.build;
    md([app.name, fmt(b.nodeTscMs.median / 1000, 2), fmt(b.engineMs.median / 1000, 2), fmt(b.nativeColdMs.median / 1000, 1), fmt(b.nativeRebuildMs.median / 1000, 1),
      `${fmt(app.sizes.engineBytes / 2 ** 20, 2)} (${app.sizes.engineProgramBytes})`, fmt(app.sizes.nativeBytes / 2 ** 20, 2), fmt(app.sizes.nodeDistJsBytes / 1024, 1),
      app.sizes.nodeModulesBytes === undefined ? '-' : `${fmt(app.sizes.nodeModulesBytes / 2 ** 20, 1)} (${app.sizes.nodeModulesPackages})`]);
  }
  lines.push('', `One-time: CLI + engine release build ${fmt(doc.toolchain.buildMs / 1000, 1)} s; the engine without a program is ${fmt(doc.toolchain.engineBytes / 2 ** 20, 2)} MiB. Node needs a Node.js installation besides dist/ and node_modules (not counted).`, '');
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
    stopPostgres().finally(() => process.exit(130));
  });
}

main().catch(async (error) => {
  for (const child of children) child.kill('SIGKILL');
  console.error(error.message);
  process.exitCode = 1;
  await stopPostgres().catch((stopping) => console.error(`stopping PostgreSQL: ${stopping.message}`));
});
