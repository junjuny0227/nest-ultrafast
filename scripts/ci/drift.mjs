#!/usr/bin/env node
// Drift inside the supported ranges (docs/architecture.md#version-policy): installs the
// NEWEST version inside every range nest-ultrafast accepts and runs the difftest against
// it, so a release that changes an answer shows up the day it is published.
//
//   1. The ranges are read from this checkout's registries, never listed here: `NEST_CORE`,
//      `VALIDATION_PIPE`, `CLASS_SERIALIZER`, `PLATFORM_FASTIFY` and `PLATFORM_WS` of frontend/lib/versions.mjs and every
//      package of frontend/lib/packages/index.mjs (`PACKAGES`): each one's `versions` and
//      the `runtime` dependencies it runs. An exact spec (mime-types, mime-db) is left to
//      npm's own resolution: today that is the pinned version, and a newer one fails the
//      build with NU0010, which is the alarm the policy promises. So is a list of exact
//      releases (cron 4.4.0, 4.4.1 or 4.4.2): the root's own dependency on such a package
//      becomes the release the newest pinning package depends on (`paired`).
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
//      NU0010 allowed; apps without a package.json of their own included), per mode difftest/run.mjs, wiring.mjs, shutdown.mjs,
//      observe.mjs, startup.mjs, logs.mjs, schedule.mjs, wire.mjs and ws.mjs, then `cargo test -p
//      nest-ultrafast-runtime --test serve_static --test config --test jwt --test file_type
//      --test file_type_inflate --test fastify --test fastify_static --test cron --test zod --test valibot --test hbs` (the runtime's
//      ports of send, mime-types, dotenv, es-toolkit, jsonwebtoken, ms, file-type with its
//      strtok3/token-types/@tokenizer/inflate, cron with luxon's zone arithmetic, and zod's
//      and valibot's schemas with Nest's StandardSchemaValidationPipe messages, and
//      Handlebars' templates as hbs renders them, against the installed packages).
//   5. Below a fixing release (versions.mjs `FIXED_IN`, e.g. `--pin`s at the floors), an
//      app that the check refuses only with that fix's diagnostics, which name the
//      installed release, is refused as the policy promises: its cases and the scripts
//      that need it are left out (listed in the summary), and any other refusal fails.
//      The rows of a registry refused there (a package's `refusedBefore`, and
//      `GROUP_FIXES`) may then be out of their ranges (listed, not failed), and the
//      runtime tests of its ports are left out.
//   6. Below a release named in `LEFT_OUT`, that difftest app is left out by name the same
//      way: it uses an API typed only from that release, so `nest build` itself fails there
//      and there is no oracle to compare with (not a refusal of nest-ultrafast's).
//   7. The apps in `NOT_YET` are left out by name: only real Nest runs them so far. They are
//      removed from the work tree before the install: their packages are in no registry yet,
//      so nothing pairs them with a pinned Nest (ERESOLVE at the floors).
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
import { CLASS_SERIALIZER, FASTIFY_STATIC, FASTIFY_VIEW, FILE_TYPE_VALIDATOR, FIXED_IN, HANDLEBARS, NEST_CORE, PLATFORM_FASTIFY, PLATFORM_WS, VALIDATION_PIPE, installedBefore, readVersion, resolvePackageDir, versionMatches } from '../../frontend/lib/versions.mjs';
import { generatePrisma } from '../../difftest/lib.mjs';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const APPS = path.join('difftest', 'apps');
/** Left out of the copy, by path from the root. */
const SKIP_PATHS = new Set(['.git', 'target', 'site', 'dist-bin', path.join('corpus', '.cache'), 'package-lock.json']);
/** Left out of the copy wherever they are (build output and installs, see .gitignore). */
const SKIP_NAMES = new Set(['node_modules', '.nest-ultrafast', 'dist', '.DS_Store']);

class Usage extends Error {}

/**
 * The `FIXED_IN` release below which the check refuses every form of a registry that has
 * no `refusedBefore` of its own (packages/*.mjs carry theirs): under an older release its
 * rows are expected outside their ranges (rule 5 above).
 */
const GROUP_FIXES = { FileTypeValidator: FIXED_IN.fileTypeDetection, FastifyAdapter: FIXED_IN.fastifyAdapter, WsAdapter: FIXED_IN.gateways };

/**
 * Registries whose package no application installs itself, by the package that loads it:
 * the copy checked is that package's (luxon: only the `DateTime`s cron hands out are
 * supported, luxon's own functions are refused, and the check reads the luxon beside the
 * `@types/luxon` cron depends on). Their rows read it from there, as the dependant
 * registry's `runtime` rows do.
 */
const LOADED_BY = { luxon: 'cron' };

/** `[label, spec]` of every version spec the frontend checks, from its registries. */
function registries() {
  return [
    ['Nest core', NEST_CORE],
    ['ValidationPipe', VALIDATION_PIPE],
    ['ClassSerializerInterceptor', CLASS_SERIALIZER],
    ['FileTypeValidator', FILE_TYPE_VALIDATOR],
    ['FastifyAdapter', PLATFORM_FASTIFY],
    ['Fastify static files', FASTIFY_STATIC],
    ['Fastify views', FASTIFY_VIEW],
    ["Fastify views' engine", HANDLEBARS],
    ['WsAdapter', PLATFORM_WS],
    ...PACKAGES.map((pkg) => [pkg.specifier, pkg]),
  ];
}

const isRange = (spec) => /^>=\S+ <\S+$/.test(spec);
const floorOf = (spec) => (isRange(spec) ? spec.slice(2, spec.indexOf(' ')) : spec);
const ceilingOf = (spec) => spec.slice(spec.indexOf(' <') + 2);
/** Orders two `a.b.c` releases (the registries' bounds have no prerelease). */
const compareReleases = (a, b) => {
  const [x, y] = [a, b].map((v) => v.split('.').map(Number));
  return x[0] - y[0] || x[1] - y[1] || x[2] - y[2];
};

/**
 * One row per checked package: `{ group, name, specs, from }`, `from` being the package
 * it is loaded from (null: the application) as `checkVersions` resolves it.
 */
function rows() {
  const out = [];
  for (const [group, spec] of registries()) {
    const refusedBefore = spec.refusedBefore ?? GROUP_FIXES[group] ?? null;
    if (spec.versions) out.push({ group, name: spec.specifier, specs: spec.versions, from: LOADED_BY[spec.specifier] ?? null, refusedBefore });
    let previous = spec.specifier;
    for (const [name, wanted, from] of spec.runtime ?? []) {
      // A list of ranges (typeorm's two majors) is left to the lockfile, as two
      // ranges of `versions` are.
      out.push({ group, name, specs: Array.isArray(wanted) ? wanted : [wanted], from: from ?? previous, refusedBefore });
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

/**
 * Difftest apps left out by name while `specifier` is installed in a release before
 * `version` (rule 6 above): each uses an API that the package's types gain only in that
 * release, so the app does not compile against older ones. The ranges reach below it
 * because the rest of each package is supported there, tested by every other app.
 */
const LEFT_OUT = [
  // ParseUUIDPipe's `version` is `'3' | '4' | '5' | '7'` before 12.1.2 (TS2322 on
  // `version: 7` and `'all'`); params-custom keeps every option the older types have.
  { app: 'params-uuid', specifier: '@nestjs/common', version: '12.1.2', reason: 'its options are not in @nestjs/common <12.1.2 types' },
  // Below 12.2.0, Logger.error(msg, e.stack) of a multi-line message prints V8's stack
  // frames as the context (GET /log/lines); the binary refuses that request at run time
  // (500 + a nest-ultrafast line), which a build-time check cannot leave out. The app's
  // other requests are checked at the floor by hand in each milestone's verify node.
  { app: 'caught-errors', specifier: '@nestjs/common', version: '12.2.0', reason: 'GET /log/lines is refused at run time below @nestjs/common 12.2.0 (V8 stack frames printed as the context)' },
  // Below 12.1.3, a number or boolean as an event's data throws inside Nest's SseStream
  // and stalls the response (GET /values/of); the binary ends the stream at run time
  // with a nest-ultrafast line instead. difftest/apps/sse, which has no such values, runs
  // at the floor; this app's other requests are checked at the floor by hand.
  { app: 'sse-values', specifier: '@nestjs/core', version: '12.1.3', reason: "GET /values/of is refused at run time below @nestjs/core 12.1.3 (a number or boolean as an event's data stalls Nest's stream)" },
  // Gateways are refused below @nestjs/websockets 12.5.0 (FIXED_IN), and these two use more that
  // the floor lacks: the adapter options `maxPayload` and `maxConcurrentMessages` are not in its
  // types (TS2559), and `exceptionFactory` of ValidationPipe is refused below @nestjs/common 12.2.0.
  { app: 'ws-forms', specifier: '@nestjs/websockets', version: '12.5.0', reason: 'gateways are refused there, and its WsAdapter options are not in the older types' },
  { app: 'ws-pipeline', specifier: '@nestjs/websockets', version: '12.5.0', reason: 'gateways are refused there, and so is its ValidationPipe `exceptionFactory` below @nestjs/common 12.2.0' },
];

/**
 * Difftest apps of a feature that is still being built (M24: gateways on Socket.IO), which
 * the check refuses.
 */
const NOT_YET = ['sample-02-gateways'];

/**
 * The npm overrides: every name whose spec is one range, the optional peers, plus `--pin`s.
 * A name two registries range differently (@nestjs/platform-express: Nest core's range
 * and multer's, which starts at 12.5.0) gets the range both accept, so that the newest
 * release inside it is in range for each; a `--pin` replaces it anyway.
 */
function overridesOf(all, pins) {
  const overrides = { ...OPTIONAL_PEERS };
  for (const row of all) {
    if (row.specs.length !== 1 || !isRange(row.specs[0])) continue;
    const spec = row.specs[0];
    const before = overrides[row.name];
    if (before === undefined || before === spec) {
      overrides[row.name] = spec;
      continue;
    }
    const floor = compareReleases(floorOf(before), floorOf(spec)) >= 0 ? floorOf(before) : floorOf(spec);
    const ceiling = compareReleases(ceilingOf(before), ceilingOf(spec)) <= 0 ? ceilingOf(before) : ceilingOf(spec);
    if (compareReleases(floor, ceiling) >= 0) throw new Error(`${row.name} has two ranges in the registries that no release satisfies: ${before} and ${spec}`);
    overrides[row.name] = `>=${floor} <${ceiling}`;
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

/**
 * Every difftest app, with or without a package.json of its own (most use the root's
 * dependencies): what the check runs on, so that an app refused for a release before a fix
 * is found whichever way it installs (einvoice-nest's multer forms at the floor).
 */
function allApps(work) {
  return fs.readdirSync(path.join(work, APPS)).filter((name) => fs.existsSync(path.join(work, APPS, name, 'src'))).sort();
}

/**
 * The root's own dependencies on a package that a checked package pins to one release of
 * a list (`cron` of @nestjs/schedule, `4.4.0 or 4.4.1 or 4.4.2`): such a spec is no
 * override (a list has no newest-inside-a-range), and the root depends on it only so that
 * the difftest apps without a package.json load the same copy as the pinning package (a
 * difftest app with its own release, schedule-cron-442's cron 4.4.2, would else be hoisted
 * to the root by an install without a lockfile, and `CronJob`s of two copies do not
 * type-check against each other). Each becomes the release the newest version of the
 * pinning package inside its override depends on, as npm pairs them for an application.
 */
function paired(all, overrides, manifest) {
  const pairs = {};
  for (const row of all) {
    const own = manifest.dependencies?.[row.name] ?? manifest.devDependencies?.[row.name];
    // An override of its own (a `--pin`) is set on the root's dependency by `rewrite`.
    if (row.from === null || own === undefined || row.specs.some(isRange) || overrides[row.from] === undefined || overrides[row.name] !== undefined) continue;
    const view = (what) => {
      const result = sh('npm', ['view', '--json', what[0], ...what.slice(1)], root, { capture: true });
      if (result.status !== 0) throw new Error(`npm view ${what.join(' ')} failed: ${result.stderr}`);
      return JSON.parse(result.stdout);
    };
    const versions = [view([`${row.from}@${overrides[row.from]}`, 'version'])].flat();
    const newest = versions.sort(compareReleases).at(-1);
    const pin = view([`${row.from}@${newest}`, `dependencies.${row.name}`]);
    if (typeof pin !== 'string') throw new Error(`${row.from}@${newest} does not depend on ${row.name}`);
    pairs[row.name] = pin;
  }
  return pairs;
}

/**
 * Root `overrides` plus the same spec on every direct dependency of that name (the root's
 * and the apps'), and the root's dependencies paired with the release a checked package
 * pins (`paired`).
 */
function rewrite(work, overrides, pairs) {
  const rootFile = path.join(work, 'package.json');
  const rootManifest = { ...readJson(rootFile), overrides };
  // npm refuses (EOVERRIDE) an override that differs from the root's own dependency.
  const specs = { ...pairs, ...overrides };
  for (const field of ['dependencies', 'devDependencies']) {
    for (const name of Object.keys(rootManifest[field] ?? {})) {
      if (specs[name] !== undefined) rootManifest[field][name] = specs[name];
    }
  }
  writeJson(rootFile, rootManifest);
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
    const status = r.refused && !r.ok ? `out of range, refused below ${r.refused}` : !r.ok ? `**OUT OF RANGE**${r.note ? `: ${r.note}` : ''}` : r.specs.map(floorOf).includes(r.installed) ? 'tested' : 'newer than tested';
    const pinned = pins[r.name] !== undefined ? ' (--pin)' : '';
    lines.push(`| ${r.group} | \`${r.name}\`${r.from ? ` (from \`${r.from}\`)` : ''} | \`${r.specs.join(' or ')}\` | ${floor} | ${r.locked ?? '-'} | ${r.installed ?? 'not installed'}${pinned} | ${status} |`);
  }
  if (deps.length > 0) {
    lines.push('', "Express's own dependencies (not checked one by one; the difftest exercises the core's ports of them):", '', '| package | CI lockfile | installed | |', '| --- | --- | --- | --- |');
    for (const d of deps) lines.push(`| \`${d.name}\` | ${d.locked ?? '-'} | ${d.installed ?? 'not installed'} | ${d.installed === d.locked ? '' : 'changed'} |`);
  }
  return lines;
}

/**
 * Where `name` is installed as the frontend's check reads it: the application's own
 * dependency, else the copy a checked package loads (@nestjs/common and
 * @nestjs/platform-express from @nestjs/core), or null.
 */
function installedDir(resolved, name) {
  return (resolved.find((r) => r.name === name && r.from === null && r.dir) ?? resolved.find((r) => r.name === name && r.dir))?.dir ?? null;
}

/**
 * `FIXED_IN` entries whose package is installed in a release before the fix, with the
 * text their diagnostics carry (`<specifier> <installed>, before <version>,`).
 */
function olderThanFixes(resolved) {
  const out = [];
  for (const fix of Object.values(FIXED_IN)) {
    const installed = installedBefore(installedDir(resolved, fix.specifier), fix.version);
    if (installed) out.push({ ...fix, installed, marker: `${fix.specifier} ${installed}, before ${fix.version},` });
  }
  return out;
}

/** `LEFT_OUT` apps whose package is installed before the release: name -> why. */
function leftOutBelow(resolved) {
  const out = new Map();
  for (const entry of LEFT_OUT) {
    const installed = installedBefore(installedDir(resolved, entry.specifier), entry.version);
    if (installed) out.set(entry.app, `${entry.reason} (${entry.specifier} ${installed} is installed)`);
  }
  return out;
}

/** The difftest apps a difftest script runs, read from its source. */
function needed(work, script) {
  const source = fs.readFileSync(path.join(work, 'difftest', `${script}.mjs`), 'utf8');
  // run.mjs: every app with cases, as it lists them.
  if (script === 'run') {
    return fs.readdirSync(path.join(work, 'difftest', 'cases')).filter((f) => f.endsWith('.json') && !f.endsWith('.env.json') && !f.endsWith('.db.json')).map((f) => f.slice(0, -5)).sort();
  }
  const apps = new Set();
  for (const match of source.matchAll(/\bapp: '([^']+)'|'apps', '([^']+)'/g)) apps.add(match[1] ?? match[2]);
  return [...apps];
}

/**
 * The app names to pass `script` so that it leaves out the apps refused for a release
 * before a fix: [] (all of them) when it needs none of those, null when it cannot run
 * without one (it takes no app names, or needs only refused ones).
 */
function appsLeft(work, script, refusedApps) {
  const apps = needed(work, script);
  if (!apps.some((app) => refusedApps.has(app))) return [];
  // run.mjs, startup.mjs, logs.mjs, schedule.mjs, wire.mjs and ws.mjs take app names; the others run
  // fixed apps.
  if (!['run', 'startup', 'logs', 'schedule', 'wire', 'ws'].includes(script)) return null;
  const left = apps.filter((app) => !refusedApps.has(app));
  return left.length > 0 ? left : null;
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
  // Apps the check refuses only for a release before a fix (see 5. above).
  const refusedForFix = new Map();
  let resolved = [];
  let deps = [];
  try {
    console.log(`== work tree: ${inPlace ? `${work} (in place)` : `a copy of ${root} in ${work}`}`);
    if (!inPlace) copyCheckout(work);
    for (const app of NOT_YET) fs.rmSync(path.join(work, APPS, app), { recursive: true, force: true });
    const pairs = paired(all, overrides, readJson(path.join(work, 'package.json')));
    rewrite(work, overrides, pairs);
    fs.rmSync(path.join(work, 'package-lock.json'), { force: true });
    fs.rmSync(path.join(work, 'node_modules'), { recursive: true, force: true });
    for (const app of appNames(work)) fs.rmSync(path.join(work, APPS, app, 'node_modules'), { recursive: true, force: true });
    console.log('\n== npm overrides (newest inside each range)');
    for (const [name, spec] of Object.entries(overrides)) console.log(`   ${name} ${spec}`);
    console.log('== root dependencies paired with the release a checked package pins');
    for (const [name, version] of Object.entries(pairs)) console.log(`   ${name} ${version}`);
    if (sh('npm', ['install', '--no-package-lock', '--no-audit', '--no-fund'], work).status !== 0) throw new Error('npm install failed');

    resolved = resolve(work, lock, all);
    // A registry the check refuses for the installed release (rule 5): its rows may be
    // outside their ranges (@nestjs/common 12.0.x pins file-type 22.0.2).
    for (const r of resolved) {
      const fix = r.refusedBefore;
      const installed = fix && installedBefore(installedDir(resolved, fix.specifier), fix.version);
      if (installed) r.refused = `${fix.specifier} ${fix.version} (${installed} is installed)`;
    }
    deps = expressDeps(work, lock, resolved);
    const report = versionsReport(resolved, deps, pins);
    console.log(`\n${report.join('\n')}`);
    const outside = resolved.filter((r) => !r.ok && r.refused).map((r) => r.name);
    steps.push({ label: `installed versions inside the ranges${outside.length > 0 ? ` (outside, in registries refused for the installed release: ${outside.join(', ')})` : ''}`, ok: resolved.every((r) => r.ok || r.refused) });

    console.log('\n== nest-ultrafast check on every difftest app (no NU0010)');
    if (sh('cargo', ['build', '-q', '--locked', '-p', 'nest-ultrafast-cli'], work).status !== 0) throw new Error('cargo build -p nest-ultrafast-cli failed');
    const cli = path.join(work, 'target', 'debug', process.platform === 'win32' ? 'nest-ultrafast.exe' : 'nest-ultrafast');
    const fixes = olderThanFixes(resolved);
    for (const fix of fixes) console.log(`   ${fix.specifier} ${fix.installed} is before ${fix.version}: its refusals are expected`);
    const leftOut = leftOutBelow(resolved);
    for (const app of NOT_YET) leftOut.set(app, 'Socket.IO is not supported yet');
    for (const [app, why] of leftOut) console.log(`   ${app} is left out by name: ${why}`);
    let refused = 0;
    let nu0010 = 0;
    for (const app of allApps(work)) {
      if (leftOut.has(app)) continue;
      // An app with a Prisma schema reads the client `prisma generate` writes (run.mjs
      // generates it before its oracle build; check comes first here).
      generatePrisma(path.join(work, APPS, app));
      const result = sh(cli, ['check', '--json', '--app', path.join(work, APPS, app)], work, { capture: true });
      let report = null;
      try {
        report = JSON.parse(result.stdout);
      } catch {
        // Not a report: counted as a refusal below.
      }
      const diagnostics = report?.diagnostics ?? [];
      if (result.status === 0 && report?.status === 'supported') continue;
      if (diagnostics.length > 0 && diagnostics.every((d) => fixes.some((fix) => d.message.includes(fix.marker)))) {
        refusedForFix.set(app, diagnostics);
        console.log(`   ${app}: refused for a release before a fix, as expected:\n${diagnostics.map((d) => `     ${d.code} ${d.file}:${d.line}:${d.column} ${d.message}`).join('\n')}`);
        continue;
      }
      refused += 1;
      nu0010 += diagnostics.filter((d) => d.code === 'NU0010').length;
      console.log(`${result.stdout}${result.stderr}`);
    }
    const expected = refusedForFix.size > 0 ? `, ${refusedForFix.size} refused for a release before a fix (${[...refusedForFix.keys()].join(', ')})` : '';
    steps.push({ label: `nest-ultrafast check: ${refused} apps refused, ${nu0010} NU0010${expected}`, ok: refused === 0 && nu0010 === 0 });
    if (leftOut.size > 0) steps.push({ label: `left out by name: ${[...leftOut].map(([app, why]) => `${app} (${why})`).join(', ')}`, ok: true });
    // Every app a difftest script leaves out: refused for a release before a fix, or by name.
    const without = new Map([...refusedForFix, ...leftOut]);

    for (const mode of modes) {
      const flag = mode === 'native' ? ['--native'] : [];
      for (const script of ['run', 'wiring', 'shutdown', 'observe', 'startup', 'logs', 'schedule', 'wire', 'ws']) {
        console.log(`\n== ${mode} mode: difftest/${script}.mjs`);
        const label = `node difftest/${script}.mjs${flag.length ? ' --native' : ''}`;
        const only = appsLeft(work, script, without);
        if (only === null) {
          steps.push({ label: `${label}: skipped, it needs ${needed(work, script).filter((a) => without.has(a)).join(', ')}, left out below a release`, ok: true });
          continue;
        }
        const args = [path.join('difftest', `${script}.mjs`), ...flag, ...only];
        steps.push({ label: only.length > 0 ? `${label} (without ${[...without.keys()].join(', ')})` : label, ok: sh(process.execPath, args, work).status === 0 });
      }
    }
    console.log('\n== the runtime\'s ports of npm code against the installed packages');
    // file-type's port is compared only where FileTypeValidator's detection is not
    // refused: older @nestjs/common releases pin other file-type releases (rule 5).
    const detection = FIXED_IN.fileTypeDetection;
    const olderDetection = installedBefore(installedDir(resolved, detection.specifier), detection.version);
    const fileType = olderDetection ? [] : ['--test', 'file_type', '--test', 'file_type_inflate'];
    // Fastify's likewise: below the fixing releases the adapter is refused.
    const olderFastify = fixes.find((fix) => [FIXED_IN.fastifyAdapter, FIXED_IN.fastifyCore, FIXED_IN.fastifyCommon].some((f) => f.specifier === fix.specifier && f.version === fix.version));
    const fastify = olderFastify ? [] : ['--test', 'fastify'];
    const test = ['test', '--locked', '-p', 'nest-ultrafast-runtime', '--test', 'serve_static', '--test', 'config', '--test', 'jwt', ...fileType, ...fastify, '--test', 'fastify_static', '--test', 'cron', '--test', 'zod', '--test', 'valibot', '--test', 'hbs'];
    const testsLeftOut = [
      olderDetection && ` (file_type and file_type_inflate left out: ${detection.specifier} ${olderDetection}, before ${detection.version})`,
      olderFastify && ` (fastify left out: ${olderFastify.specifier} ${olderFastify.installed}, before ${olderFastify.version})`,
    ].filter(Boolean).join('');
    steps.push({ label: `cargo ${test.join(' ')}${testsLeftOut}`, ok: sh('cargo', test, work).status === 0 });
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
    `## Drift: ${failed.length === 0 && steps.length > 0 ? (Object.keys(pins).length > 0 ? 'the pinned versions answer like the tested ones, or are refused where they differ' : 'the newest in-range versions answer like the tested ones') : 'RED'}`,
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
      'An OUT OF RANGE row with an exact spec (mime-types, mime-db, mime) means a new release: regenerate the table and bump the pin (docs/architecture.md#version-policy).',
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
