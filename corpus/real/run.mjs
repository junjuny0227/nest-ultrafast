#!/usr/bin/env node
// Real-app corpus runner: measures every pinned real NestJS application of
// corpus/real/apps.toml with `nest-ultrafast check` (and `build` where the check passes)
// and records the outcome in corpus/real/results.json. See corpus/real/README.md.
//
//   node corpus/real/run.mjs                 # every app
//   node corpus/real/run.mjs --app kan       # one app (repeatable); other results are kept
//   node corpus/real/run.mjs --no-build      # check only (no engine/native builds)
//
// Steps per app (the sources are never edited, only configuration in the cache):
//   1. Fetch repo@commit into corpus/.cache/real/<name> (gitignored, shallow, no submodules).
//      A rerun resets the tracked files to the commit.
//   2. Nest 11 apps: rewrite only dependency versions to Nest 12 (`@nestjs/*` in every
//      tracked package.json and pnpm catalog) and mark the app `upgraded`; the exact
//      rewrites are recorded.
//   3. Install with the app's package manager at install_root, without lifecycle scripts
//      (corepack for pnpm/yarn, bun if installed); the fallback used is recorded.
//   4. Prepare: `prisma generate` for tracked Prisma schemas, then the `prepare` commands of
//      apps.toml (workspace packages the app imports from their build output).
//   5. Pass `as-is`: `nest-ultrafast check --json` on the app as it is.
//      Pass `ts6-config`: the frontend type-checks with its own TypeScript 6, so a tsconfig
//      written for TypeScript 5 stops at NU0000 before anything else is looked at. This pass
//      restores the TypeScript 5 defaults the app relies on and makes the migrations TS 6
//      asks for, in the tsconfig the frontend reads, and checks again (recorded per app).
//      Where pass as-is has NU0000, the app's own `tsc --noEmit` (its installed TypeScript)
//      is run too.
//   6. Where a pass is supported: `nest-ultrafast build` (engine mode), then `--native`.

import { spawn, spawnSync } from 'node:child_process';
import crypto from 'node:crypto';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

import ts from 'typescript';

import { attribute, runtimeImports } from './attribute.mjs';
import { readToml } from './toml.mjs';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
const realDir = path.join(root, 'corpus', 'real');
const cacheDir = path.join(root, 'corpus', '.cache', 'real');
const resultsFile = path.join(realDir, 'results.json');
const INSTALL_MARKER = '.nu-real-install.json';
const HOUR = 60 * 60 * 1000;
/** The Nest 12 release the samples, the difftest and the repository install. */
const NEST_TARGET = JSON.parse(fs.readFileSync(path.join(root, 'node_modules/@nestjs/core/package.json'), 'utf8')).version;
/** Packages released together with @nestjs/core (one version for all). */
const NEST_MONOREPO = new Set(['common', 'core', 'microservices', 'websockets', 'testing', 'platform-express',
  'platform-fastify', 'platform-socket.io', 'platform-ws'].map((name) => `@nestjs/${name}`));
// Children (package managers through corepack, the frontend) run on the harness's Node.js.
const QUIET = { ...process.env, PATH: [path.dirname(process.execPath), process.env.PATH].join(path.delimiter), NO_COLOR: '1', CI: '1', COREPACK_ENABLE_DOWNLOAD_PROMPT: '0', COREPACK_ENABLE_STRICT: '0',
  GIT_LFS_SKIP_SMUDGE: '1', GIT_TERMINAL_PROMPT: '0', npm_config_update_notifier: 'false' };

async function main() {
  const { apps: requested, build } = parseArgs(process.argv.slice(2));
  const apps = readToml(path.join(realDir, 'apps.toml')).app;
  for (const app of apps) {
    if (!/^[0-9a-f]{40}$/.test(app.commit ?? '')) throw new Error(`${app.name}: commit must be a full SHA`);
  }
  const unknown = requested.filter((name) => !apps.some((app) => app.name === name));
  if (unknown.length > 0) throw new Error(`not in corpus/real/apps.toml: ${unknown.join(', ')}`);
  const selected = requested.length > 0 ? apps.filter((app) => requested.includes(app.name)) : apps;

  const startRevision = revision();
  console.log(`real corpus: ${selected.length} apps; building nest-ultrafast`);
  check(spawnSync('cargo', ['build', '-q', '-p', 'nest-ultrafast-cli'], { cwd: root, stdio: 'inherit' }), 'cargo build -p nest-ultrafast-cli');
  const cli = path.join(root, 'target', 'debug', 'nest-ultrafast');
  let engineBuilt = false;
  const ensureEngine = () => {
    if (engineBuilt) return;
    check(spawnSync('cargo', ['build', '-q', '--release', '-p', 'nest-ultrafast-engine'], { cwd: root, stdio: 'inherit' }), 'cargo build --release -p nest-ultrafast-engine');
    engineBuilt = true;
  };

  // Fetching is network-bound: four at a time, in the background; each app is measured as
  // soon as its own fetch is done.
  fs.mkdirSync(cacheDir, { recursive: true });
  const waiting = new Map(selected.map((app) => {
    let done;
    const promise = new Promise((resolve) => { done = resolve; });
    return [app.name, { promise, done }];
  }));
  const fetching = pool(selected, 4, async (app) => {
    const outcome = await fetchApp(app).catch((error) => ({ ok: false, error: error.message }));
    waiting.get(app.name).done(outcome);
  });

  const previous = fs.existsSync(resultsFile) ? JSON.parse(fs.readFileSync(resultsFile, 'utf8')) : { apps: [] };
  const results = new Map(previous.apps.map((result) => [result.name, result]));
  const versionCache = new Map();
  for (const app of selected) {
    console.log(`\n== ${app.name} (Nest ${app.nest_major})`);
    const result = await runApp(app, await waiting.get(app.name).promise, { cli, build, ensureEngine, versionCache });
    results.set(app.name, result);
    // Written after every app, so a long run that stops keeps what it measured.
    write(apps, results, previous, requested, startRevision);
  }
  await fetching;
  const document = write(apps, results, previous, requested, startRevision);
  const { summary } = document;
  console.log(`\nas-is:      ${Object.entries(summary.asIs).map(([s, n]) => `${s} ${n}`).join(', ')}`);
  console.log(`ts6-config: ${Object.entries(summary.ts6Config).map(([s, n]) => `${s} ${n}`).join(', ')}`);
  console.log(`real corpus: ${summary.builds.asIs}/${summary.total} build as-is, ${summary.builds.ts6Config}/${summary.total} with the TS 6 config`);
}

function write(apps, results, previous, requested, startRevision) {
  const ordered = apps.map((app) => results.get(app.name) ?? { name: app.name, status: 'not_run' });
  const thisRun = {
    nestUltrafast: changedSince(startRevision) ? `${startRevision}+changed-during-run` : startRevision,
    node: process.version,
    date: new Date().toISOString().slice(0, 10),
    machine: `${os.platform()} ${os.arch()}, ${os.cpus()[0]?.model ?? '?'}, ${Math.round(os.totalmem() / 2 ** 30)} GB`,
  };
  const document = {
    comment: 'Generated by `node corpus/real/run.mjs`. Do not edit by hand; see corpus/real/README.md.',
    run: requested.length === 0 || !previous.run ? thisRun : previous.run,
    nestTarget: NEST_TARGET,
    summary: summarize(ordered),
    apps: ordered,
  };
  fs.writeFileSync(resultsFile, `${JSON.stringify(document, null, 2)}\n`);
  return document;
}

function summarize(apps) {
  const count = (key) => {
    const out = {};
    for (const app of apps) {
      const status = key(app) ?? 'not_run';
      out[status] = (out[status] ?? 0) + 1;
    }
    return Object.fromEntries(Object.entries(out).sort(([a], [b]) => a.localeCompare(b)));
  };
  return {
    total: apps.length,
    nest12: apps.filter((app) => !app.upgraded).length,
    upgraded: apps.filter((app) => app.upgraded).length,
    asIs: count((app) => app.status),
    ts6Config: count((app) => app.statusTs6Config),
    builds: {
      asIs: apps.filter((app) => app.status === 'builds').length,
      ts6Config: apps.filter((app) => app.statusTs6Config === 'builds').length,
    },
  };
}

function parseArgs(args) {
  const usage = 'usage: node corpus/real/run.mjs [--app <name>]... [--no-build]';
  const apps = [];
  let build = true;
  for (let i = 0; i < args.length; i++) {
    if (args[i] === '--app' && i + 1 < args.length) apps.push(args[++i]);
    else if (args[i].startsWith('--app=')) apps.push(args[i].slice('--app='.length));
    else if (args[i] === '--no-build') build = false;
    else throw new Error(`${usage}  (unexpected ${JSON.stringify(args[i])})`);
  }
  return { apps, build };
}

// ---------------------------------------------------------------- fetch

/** Shallow checkout of the pinned commit; a rerun only resets the tracked files. */
async function fetchApp(app) {
  const dir = path.join(cacheDir, app.name);
  const started = Date.now();
  const git = (...args) => run('git', args, { cwd: dir, timeout: HOUR });
  if (fs.existsSync(path.join(dir, '.git')) && (await git('rev-parse', 'HEAD')).stdout.trim() === app.commit) {
    const reset = await git('reset', '-q', '--hard', app.commit);
    return reset.status === 0 ? { ok: true, dir, reused: true } : { ok: false, dir, error: tail(reset.output) };
  }
  console.log(`fetching ${app.repo}@${app.commit.slice(0, 12)}`);
  fs.rmSync(dir, { recursive: true, force: true });
  fs.mkdirSync(dir, { recursive: true });
  for (const args of [
    ['init', '-q'],
    ['remote', 'add', 'origin', app.repo.endsWith('.git') ? app.repo : `${app.repo}.git`],
    ['fetch', '-q', '--depth', '1', 'origin', app.commit],
    ['-c', 'advice.detachedHead=false', 'checkout', '-q', app.commit],
  ]) {
    const step = await git(...args);
    if (step.status !== 0) return { ok: false, dir, error: tail(`git ${args.join(' ')}\n${step.output}`) };
  }
  return { ok: true, dir, seconds: secondsSince(started) };
}

// ---------------------------------------------------------------- one app

async function runApp(app, fetched, context) {
  const upgraded = Number(app.nest_major) < 12;
  const result = {
    name: app.name,
    repo: app.repo,
    commit: app.commit,
    license: app.license,
    nestMajor: Number(app.nest_major),
    nestRange: app.nest_range,
    upgraded,
    adapter: app.adapter,
    size: app.size,
    packageManager: app.package_manager,
    needs: app.needs ?? [],
    status: 'not_run',
    statusTs6Config: 'not_run',
  };
  if (!fetched?.ok) {
    result.status = result.statusTs6Config = 'install_error';
    result.install = { ok: false, error: `fetch failed: ${fetched?.error ?? 'not fetched'}` };
    console.log('   install_error (fetch)');
    return result;
  }
  const repoDir = fetched.dir;
  const installRoot = path.join(repoDir, app.install_root ?? '.');
  const appDir = path.join(repoDir, app.app_dir ?? appDirOf(app));
  result.appDir = rel(repoDir, appDir);
  // How the app's own `nest build` compiles it (SWC without a type check needs no tsc pass).
  const nestCliFile = path.join(appDir, 'nest-cli.json');
  if (fs.existsSync(nestCliFile)) {
    try {
      const nestCli = parseJsonc(fs.readFileSync(nestCliFile, 'utf8'));
      const options = nestCli.compilerOptions ?? {};
      result.nestCli = { builder: typeof options.builder === 'object' ? options.builder.type : options.builder ?? 'tsc',
        ...(options.typeCheck !== undefined ? { typeCheck: options.typeCheck } : {}),
        ...(options.tsConfigPath ? { tsConfigPath: options.tsConfigPath } : {}),
        ...(nestCli.monorepo ? { monorepo: true } : {}) };
    } catch (error) {
      result.nestCli = { error: error.message };
    }
  }

  if (upgraded) {
    result.bump = await bumpToNest12(repoDir, installRoot, context.versionCache);
    console.log(`   bumped ${Object.values(result.bump.files).reduce((n, f) => n + Object.keys(f).length, 0)} dependency versions in ${Object.keys(result.bump.files).length} files`);
  }

  result.install = await install(app, repoDir, installRoot, upgraded);
  // A lockfile or override can link a dependency to a directory next to the author's
  // checkout (`link:../other-repo`): it does not exist here, so the install is incomplete.
  const outside = result.install.ok ? linksOutside(repoDir, [installRoot, appDir]) : [];
  if (outside.length > 0) {
    result.install.ok = false;
    result.install.error = `dependencies linked to directories outside the checkout: ${outside.join(', ')}`;
  }
  console.log(`   install: ${result.install.ok ? 'ok' : 'FAILED'} (${result.install.command}, ${result.install.seconds}s)`);
  if (!result.install.ok) {
    result.status = result.statusTs6Config = 'install_error';
    return result;
  }
  result.versions = installedVersions(appDir, installRoot);
  result.peerMismatches = peerMismatches(appDir, installRoot);
  if (result.peerMismatches.length > 0) console.log(`   peer ranges that exclude the installed Nest: ${result.peerMismatches.map((m) => m.package).join(', ')}`);

  result.prepare = await prepare(app, repoDir, installRoot);
  for (const step of result.prepare) console.log(`   prepare: ${step.ok ? 'ok' : 'FAILED'} ${step.command}`);
  // What the source imports at run time, whatever the check gets to see.
  const sourceRoot = result.nestCli && !result.nestCli.monorepo ? readSourceRoot(appDir) : 'src';
  result.imports = { sourceRoot, ...runtimeImports(path.join(appDir, sourceRoot), repoDir) };

  // Pass as-is.
  const asIs = await checkApp(context.cli, appDir, repoDir);
  result.asIs = asIs;
  console.log(`   as-is: ${asIs.status}${asIs.diagnostics ? ` (${asIs.diagnostics.length} diagnostics: ${codes(asIs)})` : ''}`);
  if (asIs.diagnostics?.some((d) => d.code === 'NU0000')) {
    result.ownTypeScript = await ownTypeScript(appDir, installRoot);
    console.log(`   own tsc ${result.ownTypeScript.version ?? '?'}: ${result.ownTypeScript.ok ? 'passes' : `fails (${result.ownTypeScript.errors ?? '?'} errors)`}`);
  }

  // Pass ts6-config: only where the configuration can matter (NU0000 in pass as-is).
  if (asIs.diagnostics?.some((d) => d.code === 'NU0000')) {
    const migrated = await ts6ConfigPass(context.cli, appDir, repoDir);
    result.ts6Config = migrated;
    console.log(`   ts6-config: ${migrated.status}${migrated.diagnostics ? ` (${migrated.diagnostics.length} diagnostics: ${codes(migrated)})` : ''}; ${migrated.changes.map((c) => c.option).join(', ') || 'no change'}`);
  } else {
    result.ts6Config = { sameAsAsIs: true, reason: 'pass as-is had no NU0000' };
  }

  // Build where a pass is supported, with that pass's configuration.
  for (const [name, pass] of [['asIs', asIs], ['ts6Config', result.ts6Config]]) {
    if (pass.status !== 'supported' || !context.build) continue;
    if (name === 'ts6Config') applyConfig(appDir, pass.configFile, pass.changes);
    context.ensureEngine();
    pass.build = await buildApp(context.cli, appDir);
    if (name === 'ts6Config') restoreConfig(appDir, pass.configFile);
    console.log(`   build (${name}): engine ${pass.build.engine.status}, native ${pass.build.native?.status ?? 'not_run'}`);
  }

  result.status = overall(asIs);
  result.statusTs6Config = result.ts6Config.sameAsAsIs ? result.status : overall(result.ts6Config);
  return result;
}

/** install_error / unsupported / builds / build_error, from one check pass. */
function overall(pass) {
  if (pass.status === 'unsupported') return 'unsupported';
  if (pass.status === 'error' || pass.status === 'timeout') return 'build_error';
  if (pass.status === 'supported') {
    if (!pass.build) return 'supported';
    return pass.build.engine.status === 'builds' ? 'builds' : 'build_error';
  }
  return pass.status;
}

function readSourceRoot(appDir) {
  try {
    return parseJsonc(fs.readFileSync(path.join(appDir, 'nest-cli.json'), 'utf8')).sourceRoot ?? 'src';
  } catch {
    return 'src';
  }
}

function appDirOf(app) {
  const at = app.entry.indexOf('/src/');
  return at > 0 ? app.entry.slice(0, at) : app.entry.startsWith('src/') ? '.' : app.path;
}

function codes(pass) {
  return [...new Set(pass.diagnostics.map((d) => d.code))].sort().join(', ');
}

// ---------------------------------------------------------------- Nest 11 -> 12

/**
 * Rewrites the version of every `@nestjs/*` dependency in the tracked package.json files
 * under install_root
 * (dependencies, devDependencies, peerDependencies, optionalDependencies, overrides,
 * resolutions, pnpm.overrides) and pnpm-workspace.yaml catalogs to its Nest 12 release:
 * the packages released with @nestjs/core get `^<NEST_TARGET>`, the others their newest
 * release whose peer @nestjs/common (or core) range admits NEST_TARGET. A package without
 * such a release keeps its version (recorded). Nothing else changes.
 */
export async function bumpToNest12(repoDir, installRoot, cache) {
  // The files of the install: install_root and below (a workspace root installs them all).
  const tracked = spawnSync('git', ['ls-files', '-z', '--full-name', '--', '*package.json', '*pnpm-workspace.yaml'], { cwd: installRoot, encoding: 'utf8' })
    .stdout.split('\0').filter((file) => /(^|\/)(package\.json|pnpm-workspace\.yaml)$/.test(file));
  const files = {};
  const kept = {};
  for (const file of tracked) {
    const full = path.join(repoDir, file);
    const text = fs.readFileSync(full, 'utf8');
    if (!text.includes('@nestjs/')) continue;
    const changes = {};
    let next = text;
    if (file.endsWith('package.json')) {
      // Edit the text in place (keeps the file's formatting): `"@nestjs/x": "<spec>"`.
      const json = JSON.parse(text);
      const sections = ['dependencies', 'devDependencies', 'peerDependencies', 'optionalDependencies', 'overrides', 'resolutions'];
      const specs = [];
      for (const section of sections) for (const [name, spec] of Object.entries(json[section] ?? {})) specs.push([name, spec]);
      for (const [name, spec] of Object.entries(json.pnpm?.overrides ?? {})) specs.push([name, spec]);
      for (const [name, spec] of specs) {
        // A package name, not a nested override path (`@nestjs/swagger/js-yaml`, `a>b`).
        if (!/^@nestjs\/[\w.-]+$/.test(name) || typeof spec !== 'string' || !isBumpable(spec)) continue;
        const target = await nest12Spec(name, cache);
        if (!target) { kept[name] = spec; continue; }
        if (target === spec) continue;
        const pattern = new RegExp(`("${escape(name)}"\\s*:\\s*)"${escape(spec)}"`, 'g');
        next = next.replace(pattern, `$1"${target}"`);
        changes[name] = [spec, target];
      }
    } else {
      // pnpm catalogs: `  '@nestjs/x': ^11.0.0` / `"@nestjs/x": "^11.0.0"` lines.
      const lines = next.split('\n');
      for (let i = 0; i < lines.length; i++) {
        const match = /^(\s+)(['"]?)(@nestjs\/[\w.-]+)\2(\s*:\s*)(['"]?)([^'"\s#]+)\5(.*)$/.exec(lines[i]);
        if (!match || !isBumpable(match[6])) continue;
        const target = await nest12Spec(match[3], cache);
        if (!target) { kept[match[3]] = match[6]; continue; }
        if (target === match[6]) continue;
        lines[i] = `${match[1]}${match[2]}${match[3]}${match[2]}${match[4]}${match[5]}${target}${match[5]}${match[7]}`;
        changes[match[3]] = [match[6], target];
      }
      next = lines.join('\n');
    }
    if (Object.keys(changes).length > 0) {
      fs.writeFileSync(full, next);
      files[file] = changes;
    }
  }
  return { target: NEST_TARGET, files, kept };
}

/** A version spec (not `workspace:`, `catalog:`, a path or a URL). */
function isBumpable(spec) {
  return /^[\^~>=<\d* xX.|-]+$/.test(spec) && /\d/.test(spec);
}

async function nest12Spec(name, cache) {
  if (NEST_MONOREPO.has(name)) return `^${NEST_TARGET}`;
  if (cache.has(name)) return cache.get(name);
  const view = await run('npm', ['view', name, 'versions', 'dist-tags', '--json'], { cwd: root, timeout: 120_000 });
  let found = null;
  if (view.status === 0) {
    const info = JSON.parse(view.stdout);
    const versions = [...(info.versions ?? [])].filter((v) => !v.includes('-')).reverse();
    const latest = info['dist-tags']?.latest;
    const ordered = latest ? [latest, ...versions.filter((v) => v !== latest)] : versions;
    for (const version of ordered.slice(0, 40)) {
      const peers = await run('npm', ['view', `${name}@${version}`, 'peerDependencies', '--json'], { cwd: root, timeout: 120_000 });
      const deps = peers.status === 0 && peers.stdout.trim() ? JSON.parse(peers.stdout) : {};
      const nestPeer = deps['@nestjs/common'] ?? deps['@nestjs/core'];
      // No peer on Nest (e.g. @nestjs/cli, @nestjs/schematics): the newest release.
      if (nestPeer === undefined ? version === ordered[0] : satisfies(NEST_TARGET, nestPeer)) {
        found = `^${version}`;
        break;
      }
    }
  }
  cache.set(name, found);
  return found;
}

/** Whether `version` satisfies an npm range (||, spaces, ^, ~, >=, <=, >, <, =, x-ranges). */
export function satisfies(version, range) {
  const v = version.split('.').map(Number);
  const cmp = (a, b) => a.map((n, i) => n - b[i]).find((d) => d !== 0) ?? 0;
  const parse = (text) => {
    const parts = text.replace(/^v/, '').split('.');
    const nums = parts.map((p) => (/^[xX*]$/.test(p) ? null : Number.parseInt(p, 10)));
    while (nums.length < 3) nums.push(null);
    return nums.slice(0, 3);
  };
  const lower = (n) => n.map((x) => x ?? 0);
  const comparator = (text) => {
    const match = /^(\^|~|>=|<=|>|<|=)?\s*(.+)$/.exec(text.trim());
    if (!match) return false;
    const [, op = '', body] = match;
    if (/^[xX*]$/.test(body)) return true;
    const n = parse(body.split('-')[0]);
    const low = lower(n);
    if (op === '>=') return cmp(v, low) >= 0;
    if (op === '>') return cmp(v, low) > 0;
    if (op === '<') return cmp(v, low) < 0;
    if (op === '<=') return cmp(v, low) <= 0;
    let high;
    if (op === '^') {
      high = n[0] > 0 || n[1] === null ? [n[0] + 1, 0, 0] : n[1] > 0 || n[2] === null ? [0, n[1] + 1, 0] : [0, 0, n[2] + 1];
    } else if (op === '~') {
      high = n[1] === null ? [n[0] + 1, 0, 0] : [n[0], n[1] + 1, 0];
    } else if (n[0] === null) return true;
    else if (n[1] === null) high = [n[0] + 1, 0, 0];
    else if (n[2] === null) high = [n[0], n[1] + 1, 0];
    else return cmp(v, low) === 0;
    return cmp(v, low) >= 0 && cmp(v, high) < 0;
  };
  return range.split('||').some((alternative) => {
    const hyphen = /^\s*(\S+)\s+-\s+(\S+)\s*$/.exec(alternative);
    if (hyphen) return comparator(`>=${hyphen[1]}`) && comparator(`<=${hyphen[2]}`);
    const set = alternative.trim().replace(/(>=|<=|>|<|=|\^|~)\s+/g, '$1').split(/\s+/).filter(Boolean);
    return set.length > 0 && set.every(comparator);
  });
}

// ---------------------------------------------------------------- install

/** Install at install_root without lifecycle scripts; fallbacks are recorded. */
async function install(app, repoDir, installRoot, upgraded) {
  const started = Date.now();
  const manager = app.package_manager;
  const key = hashInputs(repoDir, installRoot);
  const marker = path.join(installRoot, 'node_modules', INSTALL_MARKER);
  if (fs.existsSync(marker)) {
    const recorded = JSON.parse(fs.readFileSync(marker, 'utf8'));
    if (recorded.key === key) return { ok: true, command: recorded.command, attempts: recorded.attempts, seconds: recorded.seconds, cached: true };
  }
  const lockfile = app.lockfile && fs.existsSync(path.join(installRoot, app.lockfile));
  const berry = manager === 'yarn' && fs.existsSync(path.join(installRoot, '.yarnrc.yml'));
  const attempts = [];
  const plans = [];
  if (manager === 'npm') {
    if (lockfile && !upgraded) plans.push(['npm', ['ci', '--ignore-scripts', '--no-audit', '--no-fund']]);
    plans.push(['npm', ['install', '--ignore-scripts', '--no-audit', '--no-fund']]);
    plans.push(['npm', ['install', '--ignore-scripts', '--no-audit', '--no-fund', '--legacy-peer-deps']]);
  } else if (manager === 'pnpm') {
    if (lockfile && !upgraded) plans.push(['corepack', ['pnpm', 'install', '--frozen-lockfile', '--ignore-scripts']]);
    plans.push(['corepack', ['pnpm', 'install', '--no-frozen-lockfile', '--ignore-scripts']]);
  } else if (manager === 'yarn' && berry) {
    if (lockfile && !upgraded) plans.push(['corepack', ['yarn', 'install', '--immutable', '--mode=skip-build']]);
    plans.push(['corepack', ['yarn', 'install', '--no-immutable', '--mode=skip-build']]);
  } else if (manager === 'yarn') {
    if (lockfile && !upgraded) plans.push(['corepack', ['yarn', 'install', '--frozen-lockfile', '--ignore-scripts', '--non-interactive']]);
    plans.push(['corepack', ['yarn', 'install', '--ignore-scripts', '--non-interactive']]);
  } else if (manager === 'bun') {
    if (spawnSync('bun', ['--version']).status !== 0) {
      return { ok: false, command: 'bun install', error: 'bun is not installed on this machine', seconds: 0 };
    }
    if (lockfile && !upgraded) plans.push(['bun', ['install', '--frozen-lockfile', '--ignore-scripts']]);
    plans.push(['bun', ['install', '--ignore-scripts']]);
  } else {
    return { ok: false, command: null, error: `unknown package manager ${manager}`, seconds: 0 };
  }
  // An attempt that fails on the app's `engines.node` (a newer or older Node.js than this
  // machine's) is repeated at once with the engine check off; that is recorded too.
  const lenient = { npm: '--engine-strict=false', pnpm: '--config.engine-strict=false', yarn: berry ? null : '--ignore-engines' }[manager];
  let last = '';
  for (let i = 0; i < plans.length; i++) {
    const [command, args] = plans[i];
    const text = `${command} ${args.join(' ')}`;
    console.log(`   ${text}`);
    const env = { ...QUIET, ...(berry ? { YARN_ENABLE_IMMUTABLE_INSTALLS: args.includes('--immutable') ? 'true' : 'false' } : {}) };
    const done = await run(command, args, { cwd: installRoot, timeout: HOUR, env });
    attempts.push({ command: text, ok: done.status === 0, ...(done.status === 0 ? {} : { error: tail(done.output, 12) }) });
    if (done.status === 0) {
      const seconds = secondsSince(started);
      fs.mkdirSync(path.dirname(marker), { recursive: true });
      fs.writeFileSync(marker, JSON.stringify({ key, command: text, attempts, seconds }));
      return { ok: true, command: text, attempts, seconds, lockfile: Boolean(lockfile), lockfileUpdated: !args.some((a) => ['ci', '--frozen-lockfile', '--immutable'].includes(a)) };
    }
    last = done.output;
    if (lenient && !args.includes(lenient) && /EBADENGINE|UNSUPPORTED_ENGINE|engine "node" is incompatible/.test(done.output)) {
      plans.splice(i + 1, 0, [command, [...args, lenient]]);
    }
  }
  return { ok: false, command: attempts.map((a) => a.command).join(' | '), attempts, error: tail(last), seconds: secondsSince(started) };
}

/** `name -> target` of the top-level node_modules links that leave the checkout. */
function linksOutside(repoDir, dirs) {
  const found = new Set();
  for (const dir of new Set(dirs)) {
    const modules = path.join(dir, 'node_modules');
    if (!fs.existsSync(modules)) continue;
    const entries = fs.readdirSync(modules).flatMap((name) => (name.startsWith('@')
      ? fs.readdirSync(path.join(modules, name)).map((inner) => `${name}/${inner}`) : [name]));
    for (const name of entries) {
      const link = path.join(modules, name);
      if (!fs.lstatSync(link).isSymbolicLink()) continue;
      const target = path.resolve(path.dirname(link), fs.readlinkSync(link));
      if (!target.startsWith(repoDir + path.sep)) found.add(`${name} -> ${path.relative(repoDir, target)}`);
    }
  }
  return [...found].sort();
}

/** What an install depends on: every tracked package.json, the lockfile, the manager. */
function hashInputs(repoDir, installRoot) {
  const hash = crypto.createHash('sha256');
  const files = spawnSync('git', ['ls-files', '-z', '--', '*package.json', '*pnpm-workspace.yaml', '*pnpm-lock.yaml', '*yarn.lock', '*package-lock.json', '*bun.lock'], { cwd: repoDir, encoding: 'utf8' })
    .stdout.split('\0').filter(Boolean).sort();
  for (const file of files) hash.update(file).update(fs.readFileSync(path.join(repoDir, file)));
  hash.update(path.relative(repoDir, installRoot));
  return hash.digest('hex');
}

/** Installed versions of every @nestjs/* package and TypeScript, as the app resolves them. */
function installedVersions(appDir, installRoot) {
  const versions = {};
  const names = new Set(['typescript', 'express', 'rxjs', 'fastify']);
  for (const dir of [appDir, installRoot]) {
    const nest = path.join(dir, 'node_modules', '@nestjs');
    if (fs.existsSync(nest)) for (const name of fs.readdirSync(nest)) names.add(`@nestjs/${name}`);
  }
  for (const name of [...names].sort()) {
    const file = resolvePackageJson(appDir, name);
    if (file) versions[name] = JSON.parse(fs.readFileSync(file, 'utf8')).version;
  }
  return versions;
}

/** Peers besides `@nestjs/*` that the Nest 12 bump can put out of range. */
const NEST_PEERS = new Set(['typescript', 'rxjs', 'reflect-metadata', 'class-validator', 'class-transformer', 'express', 'fastify']);

/**
 * The app's direct dependencies whose peer range on a `@nestjs/*` package (or TypeScript,
 * rxjs, ...) excludes the installed version: what `--legacy-peer-deps` (or pnpm's peer
 * warnings) let through.
 */
function peerMismatches(appDir, installRoot) {
  const found = [];
  const manifests = [path.join(appDir, 'package.json'), path.join(installRoot, 'package.json')].filter((f) => fs.existsSync(f));
  const names = new Set();
  for (const file of manifests) {
    const manifest = JSON.parse(fs.readFileSync(file, 'utf8'));
    for (const name of Object.keys({ ...manifest.dependencies, ...manifest.devDependencies })) names.add(name);
  }
  for (const name of [...names].sort()) {
    const file = resolvePackageJson(appDir, name) ?? resolvePackageJson(installRoot, name);
    if (!file) continue;
    const manifest = JSON.parse(fs.readFileSync(file, 'utf8'));
    for (const [peer, range] of Object.entries(manifest.peerDependencies ?? {})) {
      if (!(peer.startsWith('@nestjs/') || NEST_PEERS.has(peer)) || typeof range !== 'string') continue;
      if (manifest.peerDependenciesMeta?.[peer]?.optional && !resolvePackageJson(appDir, peer)) continue;
      const installed = resolvePackageJson(path.dirname(file), peer) ?? resolvePackageJson(appDir, peer);
      const version = installed && JSON.parse(fs.readFileSync(installed, 'utf8')).version;
      if (version && !satisfies(version.split('-')[0], range)) found.push({ package: `${name}@${manifest.version}`, peer, range, installed: version });
    }
  }
  return found;
}

function resolvePackageJson(fromDir, name) {
  for (let dir = fromDir; ; dir = path.dirname(dir)) {
    const file = path.join(dir, 'node_modules', ...name.split('/'), 'package.json');
    if (fs.existsSync(file)) return file;
    if (dir === path.dirname(dir) || dir === path.dirname(cacheDir)) return null;
  }
}

// ---------------------------------------------------------------- prepare

/** `prisma generate` for every tracked Prisma schema under install_root, then the app's `prepare` commands. */
async function prepare(app, repoDir, installRoot) {
  const steps = [];
  const schemas = spawnSync('git', ['ls-files', '-z', '--full-name', '--', '*.prisma'], { cwd: installRoot, encoding: 'utf8' }).stdout.split('\0')
    .filter((file) => file && !/(^|\/)(test|tests|examples?|fixtures?|__tests__|e2e)\//.test(file));
  const roots = new Map();
  for (const schema of schemas) {
    // The package that owns the schema: the nearest directory with a package.json.
    let dir = path.dirname(path.join(repoDir, schema));
    while (dir.startsWith(repoDir) && !fs.existsSync(path.join(dir, 'package.json'))) dir = path.dirname(dir);
    if (!dir.startsWith(repoDir)) continue;
    // A multi-file schema (prisma/schema/*.prisma) is one schema: its directory.
    const target = path.basename(path.dirname(schema)) === 'schema' ? path.dirname(schema) : schema;
    if (!roots.has(dir)) roots.set(dir, new Set());
    roots.get(dir).add(target);
  }
  for (const [dir, targets] of roots) {
    const prisma = binary(dir, 'prisma');
    if (!prisma) {
      steps.push({ command: `${rel(repoDir, dir)}: prisma generate`, ok: false, error: 'prisma is not installed for this package' });
      continue;
    }
    const config = ['prisma.config.ts', 'prisma.config.mjs', 'prisma.config.js'].some((f) => fs.existsSync(path.join(dir, f)));
    const defaults = ['prisma/schema.prisma', 'schema.prisma', 'prisma/schema'];
    const list = config ? [null] : [...targets].filter((t) => !defaults.includes(path.relative(dir, path.join(repoDir, t))))
      .map((t) => path.relative(dir, path.join(repoDir, t)));
    const runs = config || list.length === 0 ? [null] : list;
    for (const schema of runs) {
      const args = ['generate', ...(schema ? ['--schema', schema] : [])];
      const command = `${rel(repoDir, dir)}: prisma ${args.join(' ')}`;
      // generate reads no database; some configs read DATABASE_URL to exist.
      const done = await run(prisma, args, { cwd: dir, timeout: 15 * 60_000,
        env: { ...QUIET, DATABASE_URL: process.env.DATABASE_URL ?? 'postgresql://user:password@localhost:5432/none' } });
      steps.push({ command, ok: done.status === 0, ...(done.status === 0 ? {} : { error: tail(done.output, 12) }) });
    }
  }
  // Workspace packages the app depends on, built in dependency order (pnpm), where the
  // package manager can do that: their exports often point at build output.
  const appPackage = path.join(repoDir, app.path ?? '.', 'package.json');
  const manifest = fs.existsSync(appPackage) ? JSON.parse(fs.readFileSync(appPackage, 'utf8')) : {};
  const deps = { ...manifest.dependencies, ...manifest.devDependencies };
  const workspaceDeps = Object.entries(deps).filter(([, spec]) => String(spec).startsWith('workspace:')).map(([name]) => name);
  if (app.package_manager === 'pnpm' && manifest.name && workspaceDeps.length > 0) {
    // A native addon (napi/cargo/node-gyp) is not built: the corpus measures TypeScript.
    const native = workspaceDeps.filter((name) => {
      const dir = path.join(path.dirname(appPackage), 'node_modules', ...name.split('/'));
      const build = fs.existsSync(path.join(dir, 'package.json')) ? JSON.parse(fs.readFileSync(path.join(dir, 'package.json'), 'utf8')).scripts?.build ?? '' : '';
      return /\b(napi|cargo|node-gyp)\b/.test(build);
    });
    // verify-deps-before-run: pnpm 11 refuses to run scripts after an install that
    // updated the lockfile (an upgraded app) or skipped scripts.
    const args = ['pnpm', '--filter', `${manifest.name}^...`, ...native.flatMap((name) => ['--filter', `!${name}`]),
      '--config.verify-deps-before-run=false', '--no-bail', 'run', '--if-present', 'build'];
    const done = await run('corepack', args, { cwd: installRoot, timeout: 20 * 60_000, env: QUIET });
    steps.push({ command: `${rel(repoDir, installRoot)}: corepack ${args.join(' ')}`, workspaceDeps, ...(native.length > 0 ? { notBuilt: native } : {}),
      ok: done.status === 0, ...(done.status === 0 ? {} : { error: tail(done.output, 15) }) });
  }
  for (const line of app.prepare ?? []) {
    const at = line.indexOf(': ');
    const dir = path.join(repoDir, line.slice(0, at));
    const command = line.slice(at + 2);
    const done = await run('sh', ['-c', command], { cwd: dir, timeout: HOUR, env: QUIET });
    steps.push({ command: line, ok: done.status === 0, ...(done.status === 0 ? {} : { error: tail(done.output, 12) }) });
  }
  return steps;
}

function binary(dir, name) {
  for (let at = dir; ; at = path.dirname(at)) {
    const file = path.join(at, 'node_modules', '.bin', name);
    if (fs.existsSync(file)) return file;
    if (at === path.dirname(at) || at === cacheDir) return null;
  }
}

// ---------------------------------------------------------------- check

/** `nest-ultrafast check --json`, with every diagnostic attributed to a package if it can be. */
export async function checkApp(cli, appDir, repoDir, label = 'as-is') {
  const started = Date.now();
  const done = await run(cli, ['check', '--json', '--app', appDir], { cwd: root, timeout: HOUR, env: { ...QUIET, NODE_OPTIONS: '--max-old-space-size=16384' } });
  const seconds = secondsSince(started);
  if (done.timedOut) return { status: 'timeout', seconds };
  let document;
  try {
    document = JSON.parse(done.stdout);
  } catch {
    return { status: 'error', exit: done.status, error: tail(done.output), seconds };
  }
  if (document.status === 'error') return { status: 'error', exit: done.status, error: scrub(document.error), seconds };
  if (document.status === 'supported') {
    const { status, ...summary } = document;
    return { status, summary, seconds };
  }
  const diagnostics = document.diagnostics.map((d) => {
    const file = path.resolve(appDir, d.file);
    return {
      code: d.code,
      message: scrub(d.message),
      file: rel(appDir, file),
      line: d.line,
      column: d.column,
      ...(d.help ? { help: scrub(d.help) } : {}),
      attribution: attribute(file, d, { appDir, repoDir }),
    };
  });
  // Every diagnostic is kept, except TypeScript's own errors past the first NU0000_KEPT:
  // an app that does not type-check can have tens of thousands (one cause, repeated). Those
  // are counted per TS code here, and all of them are written to the gitignored cache.
  const typescript = diagnostics.filter((d) => d.code === 'NU0000');
  if (typescript.length <= NU0000_KEPT) return { status: 'unsupported', stage: document.stage, diagnostics, seconds };
  const byCode = {};
  for (const d of typescript) {
    const code = /^TS\d+/.exec(d.message)?.[0] ?? '?';
    byCode[code] = (byCode[code] ?? 0) + 1;
  }
  const full = path.join(cacheDir, `${path.basename(repoDir)}.${label}.diagnostics.json`);
  fs.writeFileSync(full, JSON.stringify(diagnostics));
  const kept = new Set(typescript.slice(0, NU0000_KEPT));
  return {
    status: 'unsupported',
    stage: document.stage,
    diagnostics: diagnostics.filter((d) => d.code !== 'NU0000' || kept.has(d)),
    typescriptErrors: { total: typescript.length, kept: NU0000_KEPT, byCode: Object.fromEntries(Object.entries(byCode).sort(([, a], [, b]) => b - a)), all: rel(root, full) },
    seconds,
  };
}

/** TypeScript errors (NU0000) kept per pass in results.json; the rest are counted. */
const NU0000_KEPT = 200;

// ---------------------------------------------------------------- pass ts6-config

/** TypeScript errors that name a compiler option TypeScript 6 wants changed. */
const CONFIG_ERRORS = new Set([5011, 5101, 5102, 5107, 5108, 5110, 2591, 2580, 2582, 2593, 2882]);

/**
 * Restores the TypeScript 5 defaults the app relies on, and makes the migrations TS 6 asks
 * for, in the tsconfig the frontend reads (tsconfig.build.json, else tsconfig.json), then
 * checks again; repeated while TypeScript names another option (at most 5 rounds).
 *   strict unset           -> strict: false            (TS 5 default; TS 6 defaults to true)
 *   esModuleInterop unset  -> esModuleInterop: false   (TS 5 default; TS 6 always interops)
 *   types unset            -> types: the @types packages TS 5 included automatically
 *   TS5011 rootDir         -> rootDir: the common source directory TS names
 *   TS5101/5107 deprecated -> ignoreDeprecations: "6.0"
 *   TS2591/2580 (node)     -> types += node;  TS2582/2593 (test runner) -> types += jest
 *   TS2882 side effects    -> noUncheckedSideEffectImports: false
 */
export async function ts6ConfigPass(cli, appDir, repoDir) {
  const configFile = ['tsconfig.build.json', 'tsconfig.json'].map((n) => path.join(appDir, n)).find((f) => fs.existsSync(f));
  const pass = { configFile: configFile ? rel(appDir, configFile) : null, changes: [] };
  if (!configFile) return { ...pass, status: 'not_run', reason: 'no tsconfig' };
  const options = effectiveOptions(configFile);
  if (options && options.strict === undefined) pass.changes.push({ option: 'strict', value: false, why: 'unset: TS 5 default false, TS 6 default true' });
  // TS 6 always interops: `import * as x` of a CommonJS function is no longer callable.
  if (options && options.esModuleInterop === undefined) pass.changes.push({ option: 'esModuleInterop', value: false, why: 'unset: TS 5 default false, TS 6 default true' });
  if (options && options.types === undefined) {
    const types = automaticTypes(appDir);
    pass.changes.push({ option: 'types', value: types, why: 'unset: TS 5 included every node_modules/@types package, TS 6 none' });
  }
  let outcome;
  for (let round = 0; round < 5; round++) {
    applyConfig(appDir, pass.configFile, pass.changes);
    outcome = await checkApp(cli, appDir, repoDir, 'ts6-config');
    const asked = (outcome.diagnostics ?? []).filter((d) => d.code === 'NU0000')
      .map((d) => ({ ts: Number(/^TS(\d+):/.exec(d.message)?.[1]), message: d.message }))
      .filter((d) => CONFIG_ERRORS.has(d.ts));
    const before = JSON.stringify(pass.changes);
    for (const { ts: code, message } of asked) {
      if (code === 5011) {
        const dir = /common source directory of '[^']*' is '([^']+)'/.exec(message)?.[1] ?? /is '([^']+)'/.exec(message)?.[1];
        if (dir) setChange(pass, 'rootDir', dir, firstLine(message));
      } else if ([5101, 5102, 5107, 5108, 5110].includes(code)) {
        setChange(pass, 'ignoreDeprecations', '6.0', firstLine(message));
      } else if (code === 2591 || code === 2580) {
        addType(pass, 'node', firstLine(message));
      } else if (code === 2582 || code === 2593) {
        addType(pass, 'jest', firstLine(message));
      } else if (code === 2882) {
        setChange(pass, 'noUncheckedSideEffectImports', false, firstLine(message));
      }
    }
    if (JSON.stringify(pass.changes) === before) break;
  }
  restoreConfig(appDir, pass.configFile);
  return { ...pass, ...outcome };
}

function setChange(pass, option, value, why) {
  const existing = pass.changes.find((c) => c.option === option);
  if (existing) { existing.value = value; return; }
  pass.changes.push({ option, value, why });
}

function addType(pass, type, why) {
  const existing = pass.changes.find((c) => c.option === 'types');
  if (existing) {
    if (!existing.value.includes(type)) { existing.value = [...existing.value, type]; existing.why += `; ${why}`; }
  } else {
    pass.changes.push({ option: 'types', value: [type], why, mode: 'append' });
  }
}

/** Writes `changes` into compilerOptions of the config (JSON with comments is rewritten as JSON). */
function applyConfig(appDir, configName, changes) {
  const file = path.join(appDir, configName);
  const original = `${file}.nu-original`;
  if (!fs.existsSync(original)) fs.copyFileSync(file, original);
  const text = fs.readFileSync(original, 'utf8');
  const config = parseJsonc(text);
  config.compilerOptions ??= {};
  for (const change of changes) {
    if (change.mode === 'append') {
      const own = config.compilerOptions.types ?? inheritedTypes(file) ?? [];
      config.compilerOptions.types = [...new Set([...own, ...change.value])];
    } else {
      config.compilerOptions[change.option] = change.value;
    }
  }
  fs.writeFileSync(file, `${JSON.stringify(config, null, 2)}\n`);
}

/** Puts back the configuration file `applyConfig` changed. */
function restoreConfig(appDir, configName) {
  const file = path.join(appDir, configName);
  if (fs.existsSync(`${file}.nu-original`)) fs.renameSync(`${file}.nu-original`, file);
}

function parseJsonc(text) {
  const parsed = ts.parseConfigFileTextToJson('tsconfig.json', text);
  if (parsed.error) throw new Error(ts.flattenDiagnosticMessageText(parsed.error.messageText, '\n'));
  return parsed.config;
}

function inheritedTypes(file) {
  return effectiveOptions(`${file}.nu-original`, path.dirname(file))?.types;
}

/** The compiler options of a config with its `extends` chain, as TypeScript reads them. */
function effectiveOptions(configFile, base = path.dirname(configFile)) {
  const read = ts.readConfigFile(configFile, ts.sys.readFile);
  if (read.error) return null;
  return ts.parseJsonConfigFileContent(read.config, ts.sys, base, undefined, configFile).options;
}

/** The @types packages TypeScript 5 included without `types`: node_modules/@types/* upwards. */
function automaticTypes(appDir) {
  const names = new Set();
  for (let dir = appDir; ; dir = path.dirname(dir)) {
    const types = path.join(dir, 'node_modules', '@types');
    if (fs.existsSync(types)) {
      for (const name of fs.readdirSync(types)) {
        if (!name.startsWith('.') && fs.existsSync(path.join(types, name, 'package.json'))) names.add(name);
      }
    }
    if (dir === path.dirname(dir) || dir === cacheDir) break;
  }
  return [...names].sort();
}

/** The app's own TypeScript on the config the frontend reads: does the app type-check at all? */
async function ownTypeScript(appDir, installRoot) {
  const pkg = resolvePackageJson(appDir, 'typescript') ?? resolvePackageJson(installRoot, 'typescript');
  if (!pkg) return { ok: false, error: 'typescript is not installed' };
  const manifest = JSON.parse(fs.readFileSync(pkg, 'utf8'));
  const version = manifest.version;
  // `bin.tsc`, or the renamed one of an aliased TypeScript (`@typescript/typescript6`: tsc6).
  const bins = typeof manifest.bin === 'object' ? manifest.bin : {};
  const name = Object.keys(bins).find((b) => /^tsc\d*$/.test(b));
  if (!name) return { version, ok: false, error: 'the installed typescript has no tsc' };
  const tsc = path.join(path.dirname(pkg), bins[name]);
  const config = ['tsconfig.build.json', 'tsconfig.json'].find((n) => fs.existsSync(path.join(appDir, n)));
  const started = Date.now();
  const done = await run(process.execPath, ['--max-old-space-size=16384', tsc, '-p', config, '--noEmit'], { cwd: appDir, timeout: HOUR, env: QUIET });
  const errors = (done.stdout.match(/error TS\d+/g) ?? []).length;
  return {
    version,
    config,
    ok: done.status === 0,
    errors,
    ...(done.status === 0 ? {} : { first: scrub(done.stdout.split('\n').filter((l) => /error TS\d+/.test(l)).slice(0, 5).join('\n') || tail(done.output, 5)) }),
    seconds: secondsSince(started),
  };
}

// ---------------------------------------------------------------- build

async function buildApp(cli, appDir) {
  const build = {};
  for (const [mode, flags] of [['engine', []], ['native', ['--native']]]) {
    const started = Date.now();
    const done = await run(cli, ['build', ...flags, '--app', appDir], { cwd: root, timeout: HOUR, env: { ...QUIET, NODE_OPTIONS: '--max-old-space-size=16384' } });
    build[mode] = { status: done.status === 0 ? 'builds' : 'build_error', seconds: secondsSince(started), ...(done.status === 0 ? {} : { error: tail(done.output) }) };
    if (done.status !== 0) break;
  }
  return build;
}

// ---------------------------------------------------------------- helpers

/** spawn as a promise: { status, stdout, output, timedOut }. */
function run(command, args, { cwd, timeout, env = QUIET }) {
  return new Promise((resolve) => {
    const child = spawn(command, args, { cwd, env, stdio: ['ignore', 'pipe', 'pipe'], detached: process.platform !== 'win32' });
    let stdout = '';
    let output = '';
    let timedOut = false;
    child.stdout.on('data', (chunk) => { stdout += chunk; output += chunk; });
    child.stderr.on('data', (chunk) => { output += chunk; });
    const timer = setTimeout(() => {
      timedOut = true;
      try { process.kill(-child.pid, 'SIGKILL'); } catch { child.kill('SIGKILL'); }
    }, timeout);
    child.on('error', (error) => { clearTimeout(timer); resolve({ status: null, stdout, output: `${output}${error.message}`, timedOut }); });
    child.on('close', (status) => { clearTimeout(timer); resolve({ status: timedOut ? null : status, stdout, output: timedOut ? `${output}\n(timed out after ${timeout / 1000}s)` : output, timedOut }); });
  });
}

async function pool(items, size, worker) {
  const queue = [...items];
  await Promise.all(Array.from({ length: Math.min(size, queue.length) }, async () => {
    while (queue.length > 0) await worker(queue.shift());
  }));
}

function revision() {
  const head = spawnSync('git', ['rev-parse', 'HEAD'], { cwd: root, encoding: 'utf8' }).stdout.trim();
  const dirty = spawnSync('git', ['status', '--porcelain', '--', 'crates', 'frontend'], { cwd: root, encoding: 'utf8' }).stdout.trim();
  return dirty ? `${head}+dirty` : head;
}

function changedSince(start) {
  const now = revision();
  if (now === start) return false;
  const diff = spawnSync('git', ['diff', '--quiet', start.replace(/\+dirty$/, ''), '--', 'crates', 'frontend'], { cwd: root });
  return diff.status !== 0;
}

function check(result, label) {
  if (result.status !== 0) throw new Error(`${label} failed (exit ${result.status ?? result.signal}):\n${result.stderr ?? ''}`);
}

const rel = (from, to) => path.relative(from, to).split(path.sep).join('/') || '.';
const escape = (text) => text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
const secondsSince = (start) => Math.round((Date.now() - start) / 100) / 10;
const firstLine = (text) => text.split('\n')[0];

function scrub(text) {
  return String(text).split(cacheDir).join('<cache>').split(root).join('<repo>').split(os.homedir()).join('~');
}

function tail(text, lines = 20) {
  return scrub(text ?? '').trim().split('\n').slice(-lines).join('\n');
}

const isMain = process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url);
if (isMain) {
  main().catch((error) => {
    console.error(`real corpus: ${error.stack ?? error.message}`);
    process.exitCode = 2;
  });
}
