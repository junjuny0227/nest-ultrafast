#!/usr/bin/env node
// Corpus runner: builds every pinned nestjs/nest sample app (corpus/apps.toml) with
// nest-ultrafast, in engine mode and in native mode, and records the outcome per mode
// in corpus/results.json. See corpus/README.md.
//
//   node corpus/run.mjs                    # all apps, both modes
//   node corpus/run.mjs --app 01-cats-app  # one app (repeatable); other results are kept
//   node corpus/run.mjs --mode engine      # one mode (engine|native|both, default both);
//                                          # the other mode's results are kept
//
// Steps per app:
//   1. The pinned nestjs/nest commit is fetched once into corpus/.cache/nest (sparse
//      checkout of sample/, gitignored). The sources are used unchanged.
//   2. Dependencies are installed with `npm ci` (lockfile) or `npm install`; if that
//      fails, again with --legacy-peer-deps, which is recorded.
//   3. Per mode: `nest-ultrafast build --app <dir>` (engine mode, the default; the
//      release engine is built once at the start) or `nest-ultrafast build --native
//      --app <dir>` (cargo). Exit 0 is `builds`; located NUxxxx diagnostics are
//      `unsupported`; any other failure is `build_error` (a bug).
//   4. If corpus/cases/<app>.json exists and the app built, the differential test of
//      difftest/lib.mjs runs that mode's binary against real Nest: `matches` or `mismatch`.
//      For an app that listens to nothing (`"exits": true`: a standalone application
//      context), each case is one run with its `env`, compared as difftest/startup.mjs
//      compares such runs (exit status, stdout, stderr, the application's logger lines).

import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { buildOracle, runCases, stopAll, stopOnSignal } from '../difftest/lib.mjs';
import { compareExits } from '../difftest/startup.mjs';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const corpusDir = path.join(root, 'corpus');
const cacheDir = path.join(corpusDir, '.cache', 'nest');
const resultsFile = path.join(corpusDir, 'results.json');
const casesDir = path.join(corpusDir, 'cases');
const INSTALL_MARKER = '.nest-ultrafast-corpus-install.json';
/** The build modes, in the order they run and are recorded; engine is the CLI's default. */
const MODES = ['engine', 'native'];
const MODE_FLAGS = { engine: [], native: ['--native'] };

async function main() {
  const { apps: requested, modes } = parseArgs(process.argv.slice(2));
  const { source, apps } = readAppsToml(path.join(corpusDir, 'apps.toml'));
  const unknown = requested.filter((name) => !apps.some((app) => app.name === name));
  if (unknown.length > 0) throw new Error(`not in corpus/apps.toml: ${unknown.join(', ')}`);
  const selected = requested.length > 0 ? apps.filter((app) => requested.includes(app.name)) : apps;

  fetchSources(source);
  const startRevision = revision();
  console.log(`corpus: building nest-ultrafast (modes: ${modes.join(', ')})`);
  check(spawnSync('cargo', ['build', '-q', '-p', 'nest-ultrafast-cli'], { cwd: root, stdio: 'inherit' }), 'cargo build -p nest-ultrafast-cli');
  // Engine mode attaches each app to this prebuilt engine, where the CLI looks by default.
  if (modes.includes('engine')) {
    check(spawnSync('cargo', ['build', '-q', '--release', '-p', 'nest-ultrafast-engine'], { cwd: root, stdio: 'inherit' }), 'cargo build --release -p nest-ultrafast-engine');
  }
  const cli = path.join(root, 'target', 'debug', process.platform === 'win32' ? 'nest-ultrafast.exe' : 'nest-ultrafast');

  const previous = fs.existsSync(resultsFile) ? JSON.parse(fs.readFileSync(resultsFile, 'utf8')) : { apps: [] };
  const results = new Map(previous.apps.map((result) => [result.name, result]));
  const fresh = [];
  for (const app of selected) {
    console.log(`\n== ${app.name}`);
    const result = await runApp(app, path.join(cacheDir, app.path), cli, modes);
    fresh.push(result);
    // A mode that did not run keeps its previous result.
    const kept = results.get(app.name) ?? {};
    const entry = { name: app.name, install: result.install };
    for (const mode of MODES) entry[mode] = result[mode] ?? kept[mode] ?? { status: 'not_run' };
    results.set(app.name, entry);
  }

  // Each mode's revision and Node.js version are those of its last full run. An app run
  // alone (--app) under a different one records its own in that mode's result.
  const thisRun = {
    nestUltrafast: changedSince(startRevision) ? `${startRevision}+changed-during-run` : startRevision,
    node: process.version,
  };
  const ordered = apps.map((app) => results.get(app.name)
    ?? { name: app.name, ...Object.fromEntries(MODES.map((mode) => [mode, { status: 'not_run' }])) });
  const recorded = {};
  for (const mode of MODES) {
    const before = previous.modes?.[mode];
    const top = (modes.includes(mode) && requested.length === 0) || before === undefined
      ? thisRun
      : { nestUltrafast: before.nestUltrafast, node: before.node };
    for (const result of fresh) {
      const own = result[mode];
      if (own && (thisRun.nestUltrafast !== top.nestUltrafast || thisRun.node !== top.node)) Object.assign(own, thisRun);
    }
    recorded[mode] = { ...top, summary: summarize(ordered.map((app) => app[mode])) };
  }

  const document = {
    comment: 'Generated by `node corpus/run.mjs`. Do not edit by hand; see corpus/README.md.',
    source: { repo: source.repo, commit: source.commit, directory: source.directory },
    modes: recorded,
    apps: ordered,
  };
  fs.writeFileSync(resultsFile, `${JSON.stringify(document, null, 2)}\n`);

  for (const mode of modes) {
    const { summary } = recorded[mode];
    console.log(`\n${mode} mode`);
    console.log(`statuses: ${Object.entries(summary.statuses).map(([status, count]) => `${status} ${count}`).join(', ')}`);
    console.log(`codes:    ${Object.entries(summary.codes).map(([code, count]) => `${code} ${count}`).join(', ') || '-'}`);
    console.log(`corpus (${mode}): ${summary.build}/${summary.total} build, ${summary.match} match`);
  }
  // Where the recorded results of the two backends disagree (status, diagnostics, cases).
  const differ = ordered.filter((app) => modeView(app.engine) !== modeView(app.native));
  console.log(`\nengine vs native: ${differ.length === 0 ? 'the same on every app' : `different on ${differ.map((app) => app.name).join(', ')}`}`);
}

/** What a mode's result says about the app, without the run's revision and Node.js version. */
function modeView({ nestUltrafast, node, ...result }) {
  return JSON.stringify(result);
}

function parseArgs(args) {
  const usage = 'usage: node corpus/run.mjs [--app <name>]... [--mode engine|native|both]';
  const apps = [];
  let mode = 'both';
  for (let i = 0; i < args.length; i++) {
    if (args[i] === '--app' && i + 1 < args.length) apps.push(args[++i]);
    else if (args[i].startsWith('--app=')) apps.push(args[i].slice('--app='.length));
    else if (args[i] === '--mode' && i + 1 < args.length) mode = args[++i];
    else if (args[i].startsWith('--mode=')) mode = args[i].slice('--mode='.length);
    else throw new Error(`${usage}  (unexpected ${JSON.stringify(args[i])})`);
  }
  if (mode !== 'both' && !MODES.includes(mode)) throw new Error(`${usage}  (unknown mode ${JSON.stringify(mode)})`);
  return { apps, modes: mode === 'both' ? MODES : [mode] };
}

/** The subset of TOML that apps.toml uses: one [source] table and [[app]] tables of strings. */
function readAppsToml(file) {
  const source = {};
  const apps = [];
  let table = null;
  for (const raw of fs.readFileSync(file, 'utf8').split('\n')) {
    const line = raw.replace(/^\s+|\s+$/g, '');
    if (line === '' || line.startsWith('#')) continue;
    if (line === '[source]') { table = source; continue; }
    if (line === '[[app]]') { table = {}; apps.push(table); continue; }
    const match = /^([A-Za-z_]+)\s*=\s*"([^"]*)"$/.exec(line);
    if (!match || table === null) throw new Error(`${file}: cannot read line ${JSON.stringify(raw)}`);
    table[match[1]] = match[2];
  }
  if (!/^[0-9a-f]{40}$/.test(source.commit ?? '')) throw new Error(`${file}: [source] commit must be a full SHA`);
  return { source, apps };
}

/** Sparse, shallow, blobless checkout of `<directory>/` at the pinned commit. */
function fetchSources({ repo, commit, directory }) {
  const git = (...args) => spawnSync('git', args, { cwd: cacheDir, encoding: 'utf8' });
  if (fs.existsSync(path.join(cacheDir, '.git')) && git('rev-parse', 'HEAD').stdout.trim() === commit
      && git('status', '--porcelain', '--untracked-files=no').stdout.trim() === '') {
    return;
  }
  console.log(`corpus: fetching ${repo}@${commit} (${directory}/) into ${path.relative(root, cacheDir)}`);
  fs.rmSync(cacheDir, { recursive: true, force: true });
  fs.mkdirSync(cacheDir, { recursive: true });
  for (const args of [
    ['init', '-q'],
    ['remote', 'add', 'origin', `https://github.com/${repo}.git`],
    ['sparse-checkout', 'set', '--cone', directory],
    ['fetch', '-q', '--depth', '1', '--filter=blob:none', 'origin', commit],
    ['-c', 'advice.detachedHead=false', 'checkout', '-q', commit],
  ]) {
    check(git(...args), `git ${args.join(' ')}`);
  }
}

/** Installs the app once, then builds and compares it in each of `modes`. */
async function runApp(app, dir, cli, modes) {
  const result = { name: app.name };
  if (fs.existsSync(path.join(dir, 'package.json'))) {
    const install = installDependencies(dir);
    result.install = { command: install.command };
    if (!install.ok) {
      result.install.error = tail(install.output);
      for (const mode of modes) {
        result[mode] = { status: 'install_failed' };
        console.log(`   ${mode}: install_failed`);
      }
      return result;
    }
    result.install.versions = installedVersions(dir);
  } else {
    // The federation samples hold several apps in subdirectories. Nothing to install at
    // the root; the build below reports what it finds there.
    result.install = { command: null, note: 'no package.json in the sample root' };
  }

  const casesFile = path.join(casesDir, `${app.name}.json`);
  let oracleBuilt = false;
  for (const mode of modes) {
    const outcome = await runMode(app, dir, cli, mode, casesFile, oracleBuilt);
    oracleBuilt ||= outcome.oracleBuilt;
    result[mode] = outcome.result;
    const { status, diagnostics, cases } = outcome.result;
    console.log(`   ${mode}: ${status}${diagnostics ? ` (${diagnostics.count} diagnostics: ${diagnostics.codes.join(', ') || '-'})` : ''}${cases ? `, ${cases.matched}/${cases.total} cases` : ''}`);
  }
  return result;
}

/** One mode of one app: build it, and if it has cases, compare its binary with real Nest. */
async function runMode(app, dir, cli, mode, casesFile, oracleBuilt) {
  const result = { status: '' };
  console.log(`   ${mode}: nest-ultrafast build ${[...MODE_FLAGS[mode], '--app'].join(' ')} ...`);
  const build = spawnSync(cli, ['build', ...MODE_FLAGS[mode], '--app', dir], { cwd: root, encoding: 'utf8', env: { ...process.env, NO_COLOR: '1' } });
  const diagnostics = parseDiagnostics(build.stderr, dir);
  result.diagnostics = { count: diagnostics.length, codes: [...new Set(diagnostics.map((d) => d.code))].sort(), items: diagnostics };
  if (build.status !== 0) {
    const translated = diagnostics.length > 0 && /^error: could not translate /m.test(build.stderr);
    result.status = translated ? 'unsupported' : 'build_error';
    if (!translated) result.error = tail(`${build.stderr ?? ''}${build.error ?? ''}`);
    return { result, oracleBuilt };
  }
  result.status = 'builds';

  if (!fs.existsSync(casesFile)) return { result, oracleBuilt };
  // An array of cases as in difftest/cases, or `{ "port": n, "cases": [...] }` for an
  // app that listens on a fixed port.
  const file = JSON.parse(fs.readFileSync(casesFile, 'utf8'));
  const { port, cases, exits } = Array.isArray(file) ? { cases: file } : file;
  try {
    // The oracle (tsc into dist/, next to dist/app) is the same for both modes.
    if (!oracleBuilt) buildOracle(dir);
    oracleBuilt = true;
    const mismatches = exits ? await runExits(dir, cases) : await runCases(dir, cases, { port });
    result.cases = { total: cases.length, matched: cases.length - mismatches };
    result.status = mismatches === 0 ? 'matches' : 'mismatch';
  } catch (error) {
    stopAll();
    result.status = 'mismatch';
    result.error = tail(`difftest did not run to the end: ${error.message}`);
  }
  return { result, oracleBuilt };
}

/** The runs of an app that ends by itself (`"exits": true`): how many differ from Nest's. */
async function runExits(dir, cases) {
  let mismatches = 0;
  for (const { name, env } of cases) {
    const { same, nest, ours } = await compareExits(dir, env);
    if (same) continue;
    mismatches += 1;
    console.log(`   FAIL ${name}\n     nest:           ${nest}\n     nest-ultrafast: ${ours}`);
  }
  return mismatches;
}

/** `npm ci` with a lockfile, else `npm install`; retried once with --legacy-peer-deps. */
function installDependencies(dir) {
  const marker = path.join(dir, 'node_modules', INSTALL_MARKER);
  if (fs.existsSync(marker)) return { ok: true, ...JSON.parse(fs.readFileSync(marker, 'utf8')) };
  // Only a lockfile from the pinned commit counts, not one an earlier `npm install` wrote.
  const tracked = spawnSync('git', ['ls-files', '--error-unmatch', 'package-lock.json'], { cwd: dir, stdio: 'ignore' }).status === 0;
  const base = tracked ? ['ci'] : ['install'];
  let output = '';
  for (const extra of [[], ['--legacy-peer-deps']]) {
    const args = [...base, ...extra, '--no-audit', '--no-fund'];
    const command = `npm ${args.slice(0, base.length + extra.length).join(' ')}`;
    console.log(`   ${command}`);
    const run = spawnSync('npm', args, { cwd: dir, encoding: 'utf8', env: { ...process.env, NO_COLOR: '1' } });
    if (run.status === 0) {
      fs.writeFileSync(marker, JSON.stringify({ command }));
      return { ok: true, command };
    }
    output = `${run.stdout ?? ''}${run.stderr ?? ''}`;
  }
  return { ok: false, command: `npm ${base.join(' ')} (also with --legacy-peer-deps)`, output };
}

/** Versions actually installed (a lockless `npm install` resolves them at run time). */
function installedVersions(dir) {
  const versions = {};
  for (const name of ['@nestjs/core', 'typescript']) {
    const file = path.join(dir, 'node_modules', ...name.split('/'), 'package.json');
    if (fs.existsSync(file)) versions[name] = JSON.parse(fs.readFileSync(file, 'utf8')).version;
  }
  return versions;
}

/** `error[NUxxxx]: message` followed by `  --> file:line:column` (diagnostics.rs). */
function parseDiagnostics(stderr = '', dir) {
  const found = [];
  const lines = stderr.split('\n');
  for (let i = 0; i < lines.length; i++) {
    const head = /^error\[(NU\d{4})\]: (.*)$/.exec(lines[i]);
    if (!head) continue;
    let location = null;
    for (let j = i + 1; j < lines.length && !location; j++) {
      if (/^error[[:]/.test(lines[j])) break;
      location = /^ {2}--> (.*):(\d+):(\d+)$/.exec(lines[j]);
    }
    const file = location ? path.relative(dir, path.resolve(dir, location[1])).split(path.sep).join('/') : null;
    found.push({
      code: head[1],
      file,
      line: location ? Number(location[2]) : null,
      column: location ? Number(location[3]) : null,
      message: head[2],
    });
  }
  return found;
}

function summarize(apps) {
  const statuses = {};
  const codes = {};
  for (const app of apps) {
    statuses[app.status] = (statuses[app.status] ?? 0) + 1;
    for (const code of app.diagnostics?.codes ?? []) codes[code] = (codes[code] ?? 0) + 1;
  }
  const sortedCodes = Object.fromEntries(Object.entries(codes).sort(([a, x], [b, y]) => y - x || a.localeCompare(b)));
  return {
    total: apps.length,
    build: apps.filter((app) => ['builds', 'matches', 'mismatch'].includes(app.status)).length,
    match: apps.filter((app) => app.status === 'matches').length,
    statuses: Object.fromEntries(Object.entries(statuses).sort(([a], [b]) => a.localeCompare(b))),
    codes: sortedCodes,
  };
}

/** The nest-ultrafast commit the results came from, `+dirty` if crates/ or frontend/ had changes. */
function revision() {
  const head = spawnSync('git', ['rev-parse', 'HEAD'], { cwd: root, encoding: 'utf8' }).stdout.trim();
  const dirty = spawnSync('git', ['status', '--porcelain', '--', 'crates', 'frontend'], { cwd: root, encoding: 'utf8' }).stdout.trim();
  return dirty ? `${head}+dirty` : head;
}

/** Whether crates/ or frontend/ changed after `start` (a commit or an edit mid-run). */
function changedSince(start) {
  const now = revision();
  if (now === start) return false;
  const base = start.replace(/\+dirty$/, '');
  const diff = spawnSync('git', ['diff', '--quiet', base, '--', 'crates', 'frontend'], { cwd: root });
  return diff.status !== 0;
}

function check(result, label) {
  if (result.status !== 0) throw new Error(`${label} failed (exit ${result.status ?? result.signal}):\n${result.stderr ?? ''}`);
}

/** The last lines of an error, without machine-specific paths. */
function tail(text, lines = 20) {
  const scrubbed = text.split(cacheDir).join('<cache>').split(root).join('<repo>').split(os.homedir()).join('~');
  return scrubbed.trim().split('\n').slice(-lines).join('\n');
}

stopOnSignal();

main().catch((error) => {
  stopAll();
  console.error(`corpus: ${error.message}`);
  process.exitCode = 2;
});
