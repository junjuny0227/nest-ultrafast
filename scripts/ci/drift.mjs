#!/usr/bin/env node
// Drift inside the supported ranges (docs/architecture.md#version-policy): installs the
// NEWEST version inside every range nest-ultrafast accepts and runs the difftest against
// it, so a release that changes an answer shows up the day it is published.
//
//   1. The ranges are read from this checkout's registries, never listed here: `NEST_CORE`,
//      `VALIDATION_PIPE` and `CLASS_SERIALIZER` of frontend/lib/versions.mjs and every
//      package of frontend/lib/packages/index.mjs (`PACKAGES`): each one's `versions` and
//      the `runtime` dependencies it runs. An exact spec (mime-types, mime-db) is left to
//      npm's own resolution: today that is the pinned version, and a newer one fails the
//      build with NU0010, which is the alarm the policy promises.
//   2. A work tree: a copy of this checkout (default; target/, node_modules/, .git, site/,
//      corpus/.cache and the lockfile left out), or this checkout itself with `--in-place`
//      (a disposable CI checkout, so its Rust caches apply). There every range becomes an
//      npm `override` in the root package.json (the same spec on the difftest apps' direct
//      dependencies, as npm requires), so it wins over the exact versions packages pin
//      (@nestjs/config pins dotenv, @nestjs/platform-express pins express), and
//      `npm install --no-package-lock` installs with no lockfile.
//   3. The resolved versions, read where Node loads them (as the frontend's check does),
//      are printed next to the tested floor and the committed lockfile's version, with
//      Express's own dependencies (not checked one by one: the drift workflow watches
//      them), also into the GitHub job summary ($GITHUB_STEP_SUMMARY).
//   4. In the work tree, unchanged: `nest-ultrafast check` on every difftest app (no
//      NU0010 allowed), per mode difftest/run.mjs, wiring.mjs, shutdown.mjs and
//      observe.mjs, then `cargo test -p nest-ultrafast-runtime --test serve_static --test
//      config --test jwt` (the runtime's ports of send, mime-types, dotenv, es-toolkit,
//      jsonwebtoken and ms against the installed packages).
//
//   node scripts/ci/drift.mjs [--mode engine|native|both] [--dir <empty dir> | --in-place]
//                             [--pin <name>@<version>]... [--keep]
//
// `--pin` installs that exact version instead (re-measuring a floor, or a negative
// control). `--in-place` rewrites this checkout's package.json files and node_modules and
// refuses to run unless CI=true. Needs node, npm, cargo, registry.npmjs.org and `npm ci`
// in this checkout (the registries import TypeScript). Exits 1 on any out-of-range
// version, NU0010 or difference, 2 on bad arguments.

import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';
import { PACKAGES } from '../../frontend/lib/packages/index.mjs';
import { CLASS_SERIALIZER, NEST_CORE, VALIDATION_PIPE, readVersion, resolvePackageDir, versionMatches } from '../../frontend/lib/versions.mjs';
import { generatePrisma } from '../../difftest/lib.mjs';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const APPS = path.join('difftest', 'apps');
/** Left out of the copy, by path from the root. */
const SKIP_PATHS = new Set(['.git', 'target', 'site', 'dist-bin', path.join('corpus', '.cache'), 'package-lock.json']);
/** Left out of the copy wherever they are (build output and installs, see .gitignore). */
const SKIP_NAMES = new Set(['node_modules', '.nest-ultrafast', 'dist', '.DS_Store']);

class Usage extends Error {}

/** `[label, spec]` of every version spec the frontend checks, from its registries. */
function registries() {
  return [
    ['Nest core', NEST_CORE],
    ['ValidationPipe', VALIDATION_PIPE],
    ['ClassSerializerInterceptor', CLASS_SERIALIZER],
    ...PACKAGES.map((pkg) => [pkg.specifier, pkg]),
  ];
}

const isRange = (spec) => /^>=\S+ <\S+$/.test(spec);
const floorOf = (spec) => (isRange(spec) ? spec.slice(2, spec.indexOf(' ')) : spec);

/**
 * One row per checked package: `{ group, name, specs, from }`, `from` being the package
 * it is loaded from (null: the application) as `checkVersions` resolves it.
 */
function rows() {
  const out = [];
  for (const [group, spec] of registries()) {
    if (spec.versions) out.push({ group, name: spec.specifier, specs: spec.versions, from: null });
    let previous = spec.specifier;
    for (const [name, wanted, from] of spec.runtime ?? []) {
      // A list of ranges (typeorm's two majors) is left to the lockfile, as two
      // ranges of `versions` are.
      out.push({ group, name, specs: Array.isArray(wanted) ? wanted : [wanted], from: from ?? previous });
      previous = name;
    }
  }
  return out;
}

/**
 * Optional peers no app installs, given the range their strictest dependant accepts. Without
 * a lockfile npm 11.19 (the drift job's Node 24) resolves `ioredis: "*"`, an optional peer of
 * @nestjs/microservices, to the newest major (6.x) and then fails with ERESOLVE against
 * typeorm's optional `ioredis: "^5.0.4"`; npm 11.20 does not. The override only settles that
 * resolution: ioredis is still not installed (measured, run 49651127234).
 */
const OPTIONAL_PEERS = { ioredis: '^5.0.4' };

/** The npm overrides: every name whose spec is one range, the optional peers, plus `--pin`s. */
function overridesOf(all, pins) {
  const overrides = { ...OPTIONAL_PEERS };
  for (const row of all) {
    if (row.specs.length !== 1 || !isRange(row.specs[0])) continue;
    if (overrides[row.name] !== undefined && overrides[row.name] !== row.specs[0]) {
      throw new Error(`${row.name} has two ranges in the registries: ${overrides[row.name]} and ${row.specs[0]}`);
    }
    overrides[row.name] = row.specs[0];
  }
  return { ...overrides, ...pins };
}

function parsePins(list) {
  const pins = {};
  for (const pin of list) {
    const at = pin.lastIndexOf('@');
    if (at <= 0) throw new Usage(`--pin is <name>@<version>, not ${pin}`);
    pins[pin.slice(0, at)] = pin.slice(at + 1);
  }
  return pins;
}

function readJson(file) {
  return JSON.parse(fs.readFileSync(file, 'utf8'));
}

function writeJson(file, value) {
  fs.writeFileSync(file, `${JSON.stringify(value, null, 2)}\n`);
}

function appNames(work) {
  return fs.readdirSync(path.join(work, APPS)).filter((name) => fs.existsSync(path.join(work, APPS, name, 'package.json'))).sort();
}

/** Root `overrides` plus the same spec on every app's direct dependency of that name. */
function rewrite(work, overrides) {
  const rootFile = path.join(work, 'package.json');
  writeJson(rootFile, { ...readJson(rootFile), overrides });
  for (const app of appNames(work)) {
    const file = path.join(work, APPS, app, 'package.json');
    const manifest = readJson(file);
    for (const field of ['dependencies', 'devDependencies']) {
      for (const name of Object.keys(manifest[field] ?? {})) {
        if (overrides[name] !== undefined) manifest[field][name] = overrides[name];
      }
    }
    writeJson(file, manifest);
  }
}

/** The lockfile key Node's lookup from `base` (a lockfile key, '' the root) finds for `name`. */
function lockResolve(lock, base, name) {
  for (let at = base; ; ) {
    const key = at ? `${at}/node_modules/${name}` : `node_modules/${name}`;
    if (lock.packages[key]) return lock.packages[key].link ? lock.packages[key].resolved : key;
    if (!at) return null;
    const up = at.lastIndexOf('/node_modules/');
    at = up >= 0 ? at.slice(0, up) : '';
  }
}

/**
 * Each row's installed version where Node loads it in `work`, the committed lockfile's
 * version on the same path, and whether the installed one is inside the spec.
 */
function resolve(work, lock, all) {
  const apps = appNames(work);
  const result = [];
  let group = null;
  let dirs;
  let keys;
  for (const row of all) {
    if (row.group !== group) {
      group = row.group;
      dirs = new Map();
      keys = new Map();
    }
    let dir;
    let key;
    if (row.from === null || !dirs.has(row.from)) {
      // The application's own dependency: from the first difftest app that installs it.
      const owner = row.from ?? row.name;
      const app = apps.find((a) => {
        const manifest = readJson(path.join(work, APPS, a, 'package.json'));
        return owner in { ...manifest.dependencies, ...manifest.devDependencies };
      });
      if (!app) {
        result.push({ ...row, installed: null, locked: null, ok: false, note: `no difftest app installs ${owner}: add one, or the drift workflow cannot watch it` });
        continue;
      }
      const appDir = path.join(work, APPS, app);
      const appKey = path.posix.join('difftest', 'apps', app);
      if (row.from === null) {
        dir = resolvePackageDir(appDir, row.name);
        key = lock && lockResolve(lock, appKey, row.name);
      } else {
        const fromDir = resolvePackageDir(appDir, owner);
        const fromKey = lock && lockResolve(lock, appKey, owner);
        dir = fromDir && resolvePackageDir(fromDir, row.name);
        key = lock && fromKey && lockResolve(lock, fromKey, row.name);
      }
    } else {
      dir = resolvePackageDir(dirs.get(row.from), row.name);
      key = lock && keys.get(row.from) && lockResolve(lock, keys.get(row.from), row.name);
    }
    if (dir) dirs.set(row.name, dir);
    if (key) keys.set(row.name, key);
    const installed = dir ? readVersion(dir) : null;
    const locked = key ? lock.packages[key]?.version ?? null : null;
    const ok = installed !== null && row.specs.some((spec) => versionMatches(spec, installed));
    result.push({ ...row, installed, locked, ok, dir, key });
  }
  return result;
}

/** Express's own dependencies, resolved from the installed Express: reported, not checked. */
function expressDeps(work, lock, resolved) {
  const express = resolved.find((r) => r.name === 'express' && r.dir);
  if (!express) return [];
  return Object.keys(readJson(path.join(express.dir, 'package.json')).dependencies ?? {})
    .sort()
    .map((name) => {
      const dir = resolvePackageDir(express.dir, name);
      const key = express.key && lockResolve(lock, express.key, name);
      return { name, installed: dir ? readVersion(dir) : null, locked: key ? lock.packages[key].version : null };
    });
}

function versionsReport(resolved, deps, pins) {
  const lines = ['### Versions installed by the drift run', '', '| checked for | package | spec | tested floor | CI lockfile | installed | |', '| --- | --- | --- | --- | --- | --- | --- |'];
  for (const r of resolved) {
    const floor = r.specs.map(floorOf).join(', ');
    const status = !r.ok ? `**OUT OF RANGE**${r.note ? `: ${r.note}` : ''}` : r.installed === floor ? 'tested' : 'newer than tested';
    const pinned = pins[r.name] !== undefined ? ' (--pin)' : '';
    lines.push(`| ${r.group} | \`${r.name}\`${r.from ? ` (from \`${r.from}\`)` : ''} | \`${r.specs.join(' or ')}\` | ${floor} | ${r.locked ?? '-'} | ${r.installed ?? 'not installed'}${pinned} | ${status} |`);
  }
  if (deps.length > 0) {
    lines.push('', "Express's own dependencies (not checked one by one; the difftest exercises the core's ports of them):", '', '| package | CI lockfile | installed | |', '| --- | --- | --- | --- |');
    for (const d of deps) lines.push(`| \`${d.name}\` | ${d.locked ?? '-'} | ${d.installed ?? 'not installed'} | ${d.installed === d.locked ? '' : 'changed'} |`);
  }
  return lines;
}

function sh(command, args, cwd, { capture = false } = {}) {
  console.log(`$ ${[command, ...args].join(' ')}`);
  const result = spawnSync(command, args, { cwd, stdio: capture ? 'pipe' : 'inherit', encoding: 'utf8', maxBuffer: 64 * 1024 * 1024 });
  if (result.error) throw new Error(`${command}: ${result.error.message}`);
  return result;
}

/** A copy of this checkout in `work`, without build output, installs or the lockfile. */
function copyCheckout(work) {
  fs.cpSync(root, work, {
    recursive: true,
    filter: (source) => {
      const relative = path.relative(root, source);
      return !SKIP_PATHS.has(relative) && !SKIP_NAMES.has(path.basename(source)) && !source.endsWith('.tsbuildinfo');
    },
  });
}

async function main() {
  const { values } = parseArgs({
    options: {
      mode: { type: 'string', default: 'both' },
      dir: { type: 'string' },
      'in-place': { type: 'boolean', default: false },
      pin: { type: 'string', multiple: true, default: [] },
      keep: { type: 'boolean', default: false },
    },
  });
  const modes = { engine: ['engine'], native: ['native'], both: ['engine', 'native'] }[values.mode];
  if (!modes) throw new Usage(`--mode is engine, native or both, not ${values.mode}`);
  const pins = parsePins(values.pin);
  const inPlace = values['in-place'];
  if (inPlace && values.dir) throw new Usage('--in-place and --dir are two work trees: pick one');
  if (inPlace && process.env.CI !== 'true') throw new Usage('--in-place rewrites this checkout\'s package.json files and node_modules: only in a disposable CI checkout (CI=true)');

  const all = rows();
  const overrides = overridesOf(all, pins);
  const lockFile = path.join(root, 'package-lock.json');
  const lock = fs.existsSync(lockFile) ? readJson(lockFile) : null;

  let work = root;
  if (!inPlace) {
    work = values.dir ? path.resolve(values.dir) : fs.mkdtempSync(path.join(process.env.RUNNER_TEMP ?? os.tmpdir(), 'nest-ultrafast-drift-'));
    if (!path.relative(root, work).startsWith('..')) throw new Usage(`${work} is inside the checkout`);
    fs.mkdirSync(work, { recursive: true });
    if (fs.readdirSync(work).length > 0) throw new Usage(`${work} is not empty`);
  }
  const steps = [];
  let resolved = [];
  let deps = [];
  try {
    console.log(`== work tree: ${inPlace ? `${work} (in place)` : `a copy of ${root} in ${work}`}`);
    if (!inPlace) copyCheckout(work);
    rewrite(work, overrides);
    fs.rmSync(path.join(work, 'package-lock.json'), { force: true });
    fs.rmSync(path.join(work, 'node_modules'), { recursive: true, force: true });
    for (const app of appNames(work)) fs.rmSync(path.join(work, APPS, app, 'node_modules'), { recursive: true, force: true });
    console.log('\n== npm overrides (newest inside each range)');
    for (const [name, spec] of Object.entries(overrides)) console.log(`   ${name} ${spec}`);
    if (sh('npm', ['install', '--no-package-lock', '--no-audit', '--no-fund'], work).status !== 0) throw new Error('npm install failed');

    resolved = resolve(work, lock, all);
    deps = expressDeps(work, lock, resolved);
    const report = versionsReport(resolved, deps, pins);
    console.log(`\n${report.join('\n')}`);
    steps.push({ label: 'installed versions inside the ranges', ok: resolved.every((r) => r.ok) });

    console.log('\n== nest-ultrafast check on every difftest app (no NU0010)');
    if (sh('cargo', ['build', '-q', '--locked', '-p', 'nest-ultrafast-cli'], work).status !== 0) throw new Error('cargo build -p nest-ultrafast-cli failed');
    const cli = path.join(work, 'target', 'debug', process.platform === 'win32' ? 'nest-ultrafast.exe' : 'nest-ultrafast');
    let refused = 0;
    let nu0010 = 0;
    for (const app of appNames(work)) {
      // An app with a Prisma schema reads the client `prisma generate` writes (run.mjs
      // generates it before its oracle build; check comes first here).
      generatePrisma(path.join(work, APPS, app));
      const result = sh(cli, ['check', '--app', path.join(work, APPS, app)], work, { capture: true });
      const output = `${result.stdout}${result.stderr}`;
      const count = (output.match(/NU0010/g) ?? []).length;
      nu0010 += count;
      if (result.status !== 0) {
        refused += 1;
        console.log(output);
      }
    }
    steps.push({ label: `nest-ultrafast check: ${refused} apps refused, ${nu0010} NU0010`, ok: refused === 0 && nu0010 === 0 });

    for (const mode of modes) {
      const flag = mode === 'native' ? ['--native'] : [];
      for (const script of ['run', 'wiring', 'shutdown', 'observe']) {
        console.log(`\n== ${mode} mode: difftest/${script}.mjs`);
        const label = `node difftest/${script}.mjs${flag.length ? ' --native' : ''}`;
        steps.push({ label, ok: sh(process.execPath, [path.join('difftest', `${script}.mjs`), ...flag], work).status === 0 });
      }
    }
    console.log('\n== the runtime\'s ports of npm code against the installed packages');
    const test = ['test', '--locked', '-p', 'nest-ultrafast-runtime', '--test', 'serve_static', '--test', 'config', '--test', 'jwt'];
    steps.push({ label: `cargo ${test.join(' ')}`, ok: sh('cargo', test, work).status === 0 });
  } catch (error) {
    steps.push({ label: `stopped: ${error.message}`, ok: false });
    throw error;
  } finally {
    summarize(resolved, deps, pins, steps);
    if (!inPlace) {
      if (values.keep) console.log(`kept ${work}`);
      else fs.rmSync(work, { recursive: true, force: true });
    }
  }
  return steps.filter((s) => !s.ok).length;
}

function summarize(resolved, deps, pins, steps) {
  const failed = steps.filter((s) => !s.ok);
  const lines = [
    `## Drift: ${failed.length === 0 && steps.length > 0 ? 'the newest in-range versions answer like the tested ones' : 'RED'}`,
    '',
    '| step | |',
    '| --- | --- |',
    ...steps.map((s) => `| ${s.label} | ${s.ok ? 'ok' : '**FAIL**'} |`),
    '',
  ];
  if (resolved.length > 0) lines.push(...versionsReport(resolved, deps, pins), '');
  if (failed.length > 0 || steps.length === 0) {
    lines.push(
      'What to do: find the package above whose installed version differs from the tested floor and made a step fail, then',
      '- the new release answers differently and the difference is wanted: reproduce it (runtime/translator), re-run the difftest and raise the floor in the registry to the re-measured version;',
      '- the reproduction was wrong all along: fix it;',
      '- not supportable now: lower the ceiling of that range below the release (`>=a.b.c <x.y.z`).',
      'An OUT OF RANGE row with an exact spec (mime-types, mime-db) means a new release: regenerate the table and bump the pin (docs/architecture.md#version-policy).',
    );
  }
  const text = lines.join('\n');
  console.log(`\n${text}`);
  if (process.env.GITHUB_STEP_SUMMARY) fs.appendFileSync(process.env.GITHUB_STEP_SUMMARY, `${text}\n`);
}

main().then(
  (failed) => { process.exitCode = failed > 0 ? 1 : 0; },
  (error) => {
    console.error(`drift: ${error.message}`);
    process.exitCode = error instanceof Usage ? 2 : 1;
  },
);
