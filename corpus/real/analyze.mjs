#!/usr/bin/env node
// Blocker analysis of the real-app corpus: reads corpus/real/results.json and prints the
// tables of corpus/real/README.md (between the `analysis` markers); `--write` replaces them
// in the README. Every number in those tables comes from this script. The before -> after
// comparison reads the previous measurement, results.json as committed at BASELINE.
// Imported (corpus/real/test.mjs), it only exports `hasModules`.
//
//   node corpus/real/analyze.mjs           # print the tables
//   node corpus/real/analyze.mjs --write   # rewrite them in corpus/real/README.md
//
// A blocker is one reason an app does not build, counted once per app. Three groups:
//   (a) package: an npm package nest-ultrafast does not reproduce, that the app imports at
//       run time (static scan of its src, attribute.mjs runtimeImports) or that a
//       diagnostic is attributed to. Split into official `@nestjs/*` packages, third-party
//       Nest integrations (the name contains "nest") and other npm packages;
//   (b) feature: a diagnostic about Nest or the language itself (not a package), named
//       by FEATURES (code + message);
//   (c) version: install failures, TypeScript errors (NU0000), installed versions outside
//       the tested ranges (NU0010 version messages), crashes.
// Everything is measured on the app as it is (the drop-in check).

import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const realDir = path.dirname(fileURLToPath(import.meta.url));
const results = JSON.parse(fs.readFileSync(path.join(realDir, 'results.json'), 'utf8'));
const apps = results.apps;

/**
 * The previous measurement the comparison starts from: results.json as committed at this
 * revision (measured at nest-ultrafast 3f9733b, M18's last build commit: Nest core from
 * 12.0.0; the file the M17b round started from).
 */
const BASELINE = '40bf871';
/** results.json at BASELINE (read when the tables are made: CI's checkout has no history). */
function readBaseline() {
  const shown = spawnSync('git', ['show', `${BASELINE}:corpus/real/results.json`], { cwd: realDir, encoding: 'utf8', maxBuffer: 256 * 2 ** 20 });
  if (shown.status !== 0) throw new Error(`reading results.json at ${BASELINE} failed: ${shown.stderr}`);
  return JSON.parse(shown.stdout);
}

/** Diagnostics attributed to these are about Nest itself: core features, not packages. */
const CORE = new Set(['@nestjs/common', '@nestjs/core', '@nestjs/platform-express', 'express', 'rxjs', 'reflect-metadata']);
/**
 * What nest-ultrafast reproduces (frontend/lib/packages, versions.mjs): importing these at
 * run time is not a blocker by itself (their unsupported APIs still get diagnostics). `pg` is
 * not among them: the registry names it only as typeorm's driver (a `runtime` version check),
 * and application code that imports pg itself (dx-desk's `new Pool()`) is not reproduced.
 * Nor is `@prisma/adapter-pg`: it is no registry specifier, only the `new PrismaPg(options)`
 * that `super()` of a `PrismaClient` subclass takes (version-checked there); other code that
 * imports it is not reproduced. `@prisma/client` is (Prisma 7.10.1, the prisma-client-js
 * generator): apps on Prisma 5/6 or the `prisma-client` generator get diagnostics only once
 * the check reaches their modules. Since M15 the bootstrap reads `helmet` 8.x and
 * `cookie-parser` 1.4.x (`app.use(helmet(options))`, `app.use(cookieParser(secret))`) and
 * `body-parser`'s `json()`/`urlencoded()`; their runtime dependencies (`cookie`,
 * `cookie-signature`, `qs`, ...) are version-checked only and stay out. M16 ports `multer`
 * 2.x behind @nestjs/platform-express's file interceptors and `MulterModule` (a registry
 * `runtime` dependency, like busboy, append-field and type-is) and reads an interceptor's
 * `storage: memoryStorage()`, but `multer` stays out: of the 6 apps that import it, immich
 * calls `multer()` itself and swetrix and nestjs-boilerplate call `diskStorage()`, which are
 * refused, and none of the three has a diagnostic there (immich stops at NU0000, the other
 * two before those modules), so listing it would drop real blockers without a trace.
 * `@nestjs/swagger` was already listed; since M16 its `SwaggerModule.setup()` runs at build
 * time (no app imports swagger-ui-dist). M17 adds `@nestjs/schedule` 12.x (its declared jobs)
 * and `@nestjs/throttler` 6.6+ (in-memory storage). M17b adds `cron` 4.4.0-4.4.2, a registry
 * specifier now: an app's own `new CronJob(...)`, `CronJob.from({ ... })` and `new CronTime(...)`
 * (jobs made at run time); its other exports stay refused (immich imports
 * `validateCronExpression`, hidden behind its NU0000). `luxon` stays out although the registry
 * lists it: only the `DateTime`s cron hands out are reproduced, and the 5 apps that import luxon
 * call luxon's own functions (`DateTime.fromJSDate()`, `DateTime.now()`), which are refused. So
 * do the Redis throttler storages (`@nest-lab/throttler-storage-redis`), which are refused.
 */
const SUPPORTED = new Set([...CORE, '@nestjs/config', '@nestjs/serve-static', '@nestjs/cache-manager', '@nestjs/event-emitter',
  '@nestjs/observe', '@nestjs/swagger', '@nestjs/jwt', '@nestjs/passport', 'passport', 'passport-jwt', 'passport-local',
  'jsonwebtoken', 'class-validator', 'class-transformer', '@nestjs/typeorm', 'typeorm', '@prisma/client',
  'helmet', 'cookie-parser', 'body-parser', '@nestjs/schedule', '@nestjs/throttler', 'cron']);
const VERSION_MESSAGE = /^(@[a-z0-9][\w.-]*\/[\w.-]+|[a-z0-9][\w.-]*) (?:\S+ is installed;|runs |needs `)/;
/** TypeScript errors that are tsconfig problems under TypeScript 6 (options it rejects or changed). */
const TS_CONFIG = new Set([5011, 5101, 5102, 5107, 5108, 5110, 2591, 2580, 2582, 2593, 2882]);

/** [code, message pattern, feature]; the first match wins. */
const FEATURES = [
  ['NU0006', /cannot find the invoked bootstrap function/, 'entry file: `bootstrap()` called in another form (`.catch()`, `.then()`, imported, top-level await)'],
  ['NU0006', /unsupported statement in the entry file/, 'entry file: statements besides `bootstrap()` (imports for side effects aside)'],
  ['NU0006', /port must be|`const (port|PORT)\b|takes exactly a port|`const \{ port/, 'bootstrap: listen port (or host) from configuration or a variable'],
  ['NU0006', /HTTP adapter|RequestDraining\w*Adapter/, 'bootstrap: another HTTP adapter (Fastify, a custom adapter)'],
  ['NU0006', /app\.get[<(]|= app\.get\b/, 'bootstrap: `app.get()` of a provider (ConfigService, Logger)'],
  ['NU0006', /\bapp\.use\(|expressApp\.use|getHttpAdapter|app\.set\(|app\.disable\(|configureJsonBodyParsers/, 'bootstrap: Express middleware and settings (`app.use()`, `app.set()`, the adapter instance)'],
  ['NU0006', /enableCors|`cors` of/, 'bootstrap: CORS with options'],
  ['NU0006', /rawBody|bufferLogs|`logger` option|options of `NestFactory\.create\(\)`|takes the root module/, 'bootstrap: `NestFactory.create()` options (rawBody, bufferLogs, logger)'],
  ['NU0006', /useLogger/, 'bootstrap: `app.useLogger()`'],
  ['NU0006', /connectMicroservice|startAllMicroservices/, 'bootstrap: microservices'],
  ['NU0006', /enableVersioning/, 'bootstrap: `app.enableVersioning()`'],
  ['NU0006', /global prefix/, 'bootstrap: global prefix from a variable'],
  ['NU0006', /useStaticAssets/, 'bootstrap: `app.useStaticAssets()`'],
  ['NU0006', /useGlobal(Filters|Pipes|Guards|Interceptors)/, 'bootstrap: global enhancers with constructor arguments'],
  ['NU0006', /useContainer/, 'bootstrap: class-validator `useContainer()`'],
  ['NU0006', /process\.on\(|enableShutdownHooks|shutdown/i, 'bootstrap: own signal and shutdown handling'],
  ['NU0006', /.*/, 'bootstrap: other code in `bootstrap()` (variables, conditions, helper calls)'],
  ['NU0008', /entry file/, 'project layout: the entry file is not where nest-cli.json and tsconfig put it (Nx, monorepo, entryFile)'],
  ['NU0008', /no tsconfig/, 'project layout: no tsconfig.json in the app directory'],
  ['NU0008', /.*/, 'project layout: other'],
  ['NU0009', /.*/, 'dependency injection that Nest rejects at startup'],
];

function normalize(message) {
  return message.split('\n')[0].replace(/`[^`]*`/g, '`…`').replace(/'[^']*'/g, "'…'");
}

/** `@nestjs/*`, a third-party Nest integration, or another npm package. */
function packageKind(name) {
  if (name.startsWith('@nestjs/')) return 'nestjs';
  if (/nest/i.test(name)) return 'integration';
  return 'npm';
}

/** One blocker for one diagnostic: { group, key }. */
function classify(d, app) {
  const attribution = d.attribution ?? {};
  if (d.code === 'NU0000') {
    const ts = Number(/^TS(\d+)/.exec(d.message)?.[1]);
    if (TS_CONFIG.has(ts)) return { group: 'version', key: `TypeScript 6 rejects the tsconfig (TS${ts})` };
    if (ts === 5069) return { group: 'version', key: 'TS5069: the frontend sets `composite: false` but keeps `declarationMap` (a nest-ultrafast bug)' };
    if (app.ownTypeScript && !app.ownTypeScript.ok) {
      return { group: 'version', key: app.upgraded
        ? "TypeScript errors that the app's own TypeScript reports too, after the Nest 12 bump"
        : "TypeScript errors that the app's own TypeScript reports too (setup incomplete here, or the app is built without a type check)" };
    }
    return { group: 'version', key: "TypeScript errors only under nest-ultrafast's TypeScript 6 (the app's own TypeScript passes)" };
  }
  if (d.code === 'NU0010' && VERSION_MESSAGE.test(d.message)) {
    const runs = / runs (\S+) /.exec(d.message);
    const name = VERSION_MESSAGE.exec(d.message)[1];
    return { group: 'version', key: runs ? `${runs[1]} (as ${name} loads it): installed version outside the tested range` : `${name}: installed version outside the tested range` };
  }
  const pkg = attribution.package;
  if (pkg && !SUPPORTED.has(pkg) && !attribution.workspace && !pkg.startsWith('node:')) return { group: 'package', key: pkg };
  for (const [code, pattern, name] of FEATURES) {
    if (d.code === code && pattern.test(d.message)) return { group: 'feature', key: name };
  }
  if (d.code === 'NU0001' && (attribution.via === 'local' || attribution.workspace)) return { group: 'feature', key: 'custom decorators of the application' };
  if (pkg && SUPPORTED.has(pkg) && !CORE.has(pkg)) return { group: 'feature', key: `${pkg}: ${normalize(d.message)}` };
  if (attribution.symbol && CORE.has(pkg)) return { group: 'feature', key: `\`${attribution.symbol}\` (${pkg}): ${normalize(d.message)}` };
  return { group: 'feature', key: `${d.code} ${normalize(d.message)}` };
}

/** The blockers of one app (see the top of the file), from `pass` (default: as-is). */
function blockersOf(app, pass = app.asIs) {
  const out = [];
  if (app.status === 'install_error') {
    out.push({ group: 'version', key: `install failed: ${/outside the checkout/.test(app.install?.error ?? '') ? 'dependencies linked to repositories next to the author\'s checkout' : app.packageManager}` });
    return out;
  }
  if (!pass) return out;
  if (pass.status === 'error') out.push({ group: 'version', key: 'check failed (frontend crash: a nest-ultrafast bug)' });
  if (pass.status === 'timeout') out.push({ group: 'version', key: 'check timed out' });
  for (const d of pass.diagnostics ?? []) out.push({ ...classify(d, app), diagnostic: d });
  // Packages the source imports at run time that nest-ultrafast does not reproduce: blockers
  // whether or not the frontend got far enough to report them.
  for (const name of Object.keys(app.imports?.packages ?? {})) {
    if (!SUPPORTED.has(name)) out.push({ group: 'package', key: name, imported: true });
  }
  for (const mode of ['engine', 'native']) {
    if (pass.build?.[mode]?.status === 'build_error') out.push({ group: 'version', key: `${mode} build failed after a passing check (a nest-ultrafast bug)` });
  }
  return out;
}

const perApp = new Map(apps.map((app) => [app.name, blockersOf(app)]));
const measured = apps.filter((app) => app.status !== 'install_error' && app.status !== 'not_run');
const keysOf = (name, filter = () => true) => new Set(perApp.get(name).filter(filter).map((b) => b.key));

function ranking(filter) {
  const table = new Map();
  for (const app of apps) {
    for (const blocker of perApp.get(app.name).filter(filter)) {
      const row = table.get(blocker.key) ?? { key: blocker.key, group: blocker.group, apps: new Set(), diagnostics: 0, upgraded: new Set(), observed: new Set(), imported: new Set() };
      row.apps.add(app.name);
      if (app.upgraded) row.upgraded.add(app.name);
      if (blocker.diagnostic) { row.diagnostics += 1; row.observed.add(app.name); }
      if (blocker.imported) row.imported.add(app.name);
      table.set(blocker.key, row);
    }
  }
  return [...table.values()].sort((a, b) => b.apps.size - a.apps.size || b.diagnostics - a.diagnostics || a.key.localeCompare(b.key));
}

/** Measured apps left with 0, at most 1 and at most 3 known blockers once `fixed` are fixed. */
function remaining(fixed, filter = () => true) {
  const left = measured.map((app) => [...keysOf(app.name, filter)].filter((k) => !fixed.has(k)).length);
  return { zero: left.filter((n) => n === 0).length, one: left.filter((n) => n <= 1).length, three: left.filter((n) => n <= 3).length };
}

const median = (list) => {
  const sorted = [...list].sort((a, b) => a - b);
  if (sorted.length === 0) return 0;
  return sorted.length % 2 ? sorted[(sorted.length - 1) / 2] : (sorted[sorted.length / 2 - 1] + sorted[sorted.length / 2]) / 2;
};
const cell = (text) => String(text).replace(/\|/g, '\\|');

/** NU0010 of library code that application code calls, reads or creates (handler.mjs `libraryOf`, M16). */
const LIBRARY_REFUSAL = /^`[^]*` is (?:code|a value|a class) of (?:the package \S+|a declaration file)[:,]/;

/**
 * Diagnostics from reading the modules: the codes only the module reader reports (NU0001
 * decorators, NU0002 routes, NU0003 parameters, NU0005 module wiring, NU0007 classes),
 * outside the files the bootstrap is read from (those with an NU0006). NU0004 does not
 * count: since M15 the bootstrap and every function it calls are compiled as application
 * code, so an app whose bootstrap never reaches `NestFactory.create(RootModule)` has
 * NU0004 in helper files without its modules having been read.
 *
 * Since M16 an NU0010 refusal of library code (a call, value, class or `instanceof` of a
 * package; ~780 former NU0004) counts too, but only in an app without any NU0006: those
 * are reported in bootstrap helpers as well (bookorbit's and goat-it-api's
 * `fastify.addHook()`, apps that never reach their root module). Without an NU0006 the
 * bootstrap was read to `NestFactory.create(RootModule)`, since each way the bootstrap
 * reader stops before the root module is known reports one (frontend/lib/bootstrap.mjs:
 * a refused create, or "never calls `NestFactory.create()`"); then the modules were
 * read. e-invoice-eu is such an app: its 12 remaining diagnostics are library refusals.
 */
export function hasModules(pass) {
  const diagnostics = pass.diagnostics ?? [];
  const bootstrapFiles = new Set(diagnostics.filter((d) => d.code === 'NU0006').map((d) => d.file));
  return diagnostics.some((d) => !bootstrapFiles.has(d.file)
    && (['NU0001', 'NU0002', 'NU0003', 'NU0005', 'NU0007'].includes(d.code)
      || (bootstrapFiles.size === 0 && d.code === 'NU0010' && LIBRARY_REFUSAL.test(d.message))));
}

/**
 * Where a check stops, by the first kind of diagnostic (`pass`: default as-is), with a
 * sort prefix. The frontend reads the modules whenever the bootstrap reaches
 * `NestFactory.create(RootModule)`, so "bootstrap diagnostics only" includes apps whose
 * modules were read without a module-reader diagnostic.
 */
function stopOf(app, pass = app.asIs) {
  if (app.status === 'install_error') return '0 install failed';
  if (!pass) return '9 not run';
  if (pass.status === 'error' || pass.status === 'timeout') return '1 check crashed or timed out (a nest-ultrafast bug)';
  const diagnostics = pass.diagnostics ?? [];
  if (diagnostics.some((d) => d.code === 'NU0000')) {
    return app.ownTypeScript?.ok ? "2 NU0000, the app's own tsc passes" : "2 NU0000, the app's own tsc fails too";
  }
  if (diagnostics.some((d) => d.code === 'NU0008')) return '3 NU0008: project layout';
  if (pass.status === 'supported') return pass.build?.engine?.status === 'build_error' ? '7 check passes, build fails' : pass.build ? '8 builds' : '7 check passes';
  if (pass.stage === 'wiring') return '5 wiring check (NU0009)';
  if (pass.stage === 'lowering') return '6 lowering (NU0011)';
  if (!hasModules(pass)) return '4 bootstrap diagnostics only (main.ts and the functions it calls)';
  return '4 module diagnostics';
}
const stopName = (stop) => stop.replace(/^\S+ /, '');

function tables() {
  const baseline = readBaseline();
  const lines = [];
  const push = (...more) => lines.push(...more);
  const n12 = apps.filter((a) => !a.upgraded);
  const n11 = apps.filter((a) => a.upgraded);
  const count = (list, key) => {
    const out = {};
    for (const app of list) out[key(app)] = (out[key(app)] ?? 0) + 1;
    return Object.entries(out).sort(([a], [b]) => a.localeCompare(b)).map(([k, v]) => `${k} ${v}`).join(', ');
  };
  push(`Measured ${results.run.date} on ${results.run.machine}, Node.js ${results.run.node}, nest-ultrafast \`${results.run.nestUltrafast.slice(0, 12)}\`; Nest 12 bump target \`${results.nestTarget}\`.`, '');
  push('#### Status', '');
  push('| | apps | drop-in check |', '| --- | --- | --- |');
  push(`| Nest 12, as-is | ${n12.length} | ${count(n12, (a) => a.status)} |`);
  push(`| Nest 11, upgraded | ${n11.length} | ${count(n11, (a) => a.status)} |`);
  push(`| all | ${apps.length} | ${count(apps, (a) => a.status)} |`, '');

  // Before -> after: the previous measurement against this one, the drop-in check of both.
  const before = baseline.apps;
  const beforeByName = new Map(before.map((a) => [a.name, a]));
  const columns = [[before, (a) => a.asIs], [apps, (a) => a.asIs]];
  push(`#### Before → after`, '');
  push(`Before: \`results.json\` at ${BASELINE} (measured ${baseline.run.date} at nest-ultrafast \`${baseline.run.nestUltrafast.slice(0, 7)}\`). `
    + `After: this measurement (\`${results.run.nestUltrafast.slice(0, 7)}\`). Both the drop-in check. Apps counted; NU0006 diagnostics counted.`, '');
  push(`| | before | after |`, '| --- | --- | --- |');
  const stops = [...new Set(columns.flatMap(([list, pass]) => list.map((a) => stopOf(a, pass(a)))))].sort();
  for (const stop of stops) push(`| where it stops: ${stopName(stop)} | ${columns.map(([list, pass]) => list.filter((a) => stopOf(a, pass(a)) === stop).length).join(' | ')} |`);
  const has = (pass, code) => (pass?.diagnostics ?? []).some((d) => d.code === code);
  const row = (label, measure) => push(`| ${label} | ${columns.map(([list, pass]) => measure(list, pass)).join(' | ')} |`);
  row('apps with NU0000', (list, pass) => list.filter((a) => has(pass(a), 'NU0000')).length);
  row("of them the app's own tsc passes", (list, pass) => list.filter((a) => has(pass(a), 'NU0000') && a.ownTypeScript?.ok).length);
  row('apps with main.ts diagnostics (NU0006)', (list, pass) => list.filter((a) => has(pass(a), 'NU0006')).length);
  row('NU0006 diagnostics', (list, pass) => list.reduce((n, a) => n + (pass(a)?.diagnostics ?? []).filter((d) => d.code === 'NU0006').length, 0));
  row('apps with module diagnostics (the modules were read)', (list, pass) => list.filter((a) => hasModules(pass(a) ?? {})).length);
  row('apps past the frontend (wiring, lowering, check passes)', (list, pass) => list.filter((a) => ['wiring', 'lowering'].includes(pass(a)?.stage) || pass(a)?.status === 'supported').length);
  row('builds', (list, pass) => list.filter((a) => pass(a)?.build?.engine?.status === 'builds').length);
  push('');

  const observed = (app, pass) => new Set(blockersOf(app, pass).filter((b) => b.diagnostic).map((b) => b.key));
  /** Blockers the drop-in check diagnosed on one side and not on the other, per app. */
  const changed = (side) => {
    const table = new Map();
    for (const app of apps) {
      const old = beforeByName.get(app.name);
      const [was, now] = [observed(old, old.asIs), observed(app, app.asIs)];
      const [these, those] = side === 'after' ? [now, was] : [was, now];
      for (const key of these) if (!those.has(key)) table.set(key, (table.get(key) ?? new Set()).add(app.name));
    }
    return [...table].sort((x, y) => y[1].size - x[1].size || x[0].localeCompare(y[0]));
  };
  const revealed = changed('after');
  push(`#### Blockers diagnosed now that the drop-in check did not report before: ${revealed.length}${revealed.length > 40 ? ', the 40 in the most apps' : ''}`, '');
  push('What the fixes uncovered (behind diagnostics that hid the rest of a method, route or file), and new or more precise messages for the same code.', '');
  push('| Blocker | apps | which |', '| --- | --- | --- |');
  for (const [key, names] of revealed.slice(0, 40)) push(`| ${cell(key)} | ${names.size} | ${[...names].join(', ')} |`);
  push('');
  const gone = changed('before');
  push(`#### Blockers the drop-in check reported before and no longer reports: ${gone.length}`, '');
  push('| Blocker | apps | which |', '| --- | --- | --- |');
  for (const [key, names] of gone) push(`| ${cell(key)} | ${names.size} | ${[...names].join(', ')} |`);
  push('');

  push('#### Where the drop-in check stops', '');
  push('| first stop | Nest 12 apps | upgraded apps |', '| --- | --- | --- |');
  for (const s of [...new Set(apps.map((a) => stopOf(a)))].sort()) push(`| ${stopName(s)} | ${n12.filter((a) => stopOf(a) === s).length} | ${n11.filter((a) => stopOf(a) === s).length} |`);
  push('');
  const nu0000 = apps.filter((a) => a.asIs?.diagnostics?.some((d) => d.code === 'NU0000'));
  const ownOk = nu0000.filter((a) => a.ownTypeScript?.ok);
  push(`The check stops at NU0000 on ${nu0000.length} apps (${nu0000.filter((a) => !a.upgraded).length} Nest 12, ${nu0000.filter((a) => a.upgraded).length} upgraded). `
    + `The app's own TypeScript (\`tsc --noEmit\` on the tsconfig \`nest build\` uses, after the bump for upgraded apps) passes on ${ownOk.length} of them`
    + `${ownOk.length > 0 ? ` (${ownOk.map((a) => a.name).join(', ')})` : ''} and fails on ${nu0000.length - ownOk.length}. `
    + `Their own TypeScript versions: ${count(nu0000, (a) => a.ownTypeScript?.version ?? '?')}. `
    + `TypeScript installed by all measured apps: ${count(measured, (a) => (a.versions?.typescript ?? 'none').replace(/^(\d+)\..*/, '$1.x'))}.`, '');

  push('#### Apps', '');
  push('| App | Nest | upgraded | adapter | size | own TS | nest build | status | where it stopped before (drop-in) | where it stops now | known blockers: packages / features / version |', '| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |');
  for (const app of apps) {
    const own = app.ownTypeScript ? `${app.ownTypeScript.version ?? '?'} ${app.ownTypeScript.ok ? 'ok' : 'fails'}` : (app.versions?.typescript ?? '-');
    const blockers = perApp.get(app.name);
    const by = (group) => new Set(blockers.filter((b) => b.group === group).map((b) => b.key)).size;
    const builder = app.nestCli ? `${app.nestCli.builder ?? 'tsc'}${app.nestCli.typeCheck === false ? ', no type check' : ''}` : '-';
    const old = beforeByName.get(app.name);
    push(`| [${app.name}](${app.repo}/tree/${app.commit}) | ${app.nestMajor} | ${app.upgraded ? 'yes' : ''} | ${app.adapter} | ${app.size} | ${own} | ${builder} | ${app.status} | ${old ? stopName(stopOf(old)) : '-'} | ${stopName(stopOf(app))} | ${by('package')} / ${by('feature')} / ${by('version')} |`);
  }
  push('');

  const others = measured.flatMap((a) => (a.asIs?.diagnostics ?? []).filter((d) => d.code !== 'NU0000'));
  const via = (name) => others.filter((d) => d.attribution?.package && d.attribution.via === name).length;
  push(`Attribution: ${others.length} diagnostics other than NU0000; ${others.filter((d) => d.attribution?.package).length} name a package `
    + `(${via('import')} by the import of the symbol at the location, ${via('message')} by the message, ${via('node_modules')} by the file), `
    + `${others.filter((d) => !d.attribution?.package && d.attribution?.via === 'local').length} point at the application's own code and `
    + `${others.filter((d) => !d.attribution?.package && d.attribution?.via !== 'local').length} at nothing resolvable.`, '');

  const unsupported = measured.map((a) => Object.keys(a.imports?.packages ?? {}).filter((n) => !SUPPORTED.has(n)));
  push(`Unsupported packages each measured app imports at run time: median ${median(unsupported.map((l) => l.length))}, `
    + `min ${Math.min(...unsupported.map((l) => l.length))}, max ${Math.max(...unsupported.map((l) => l.length))}; `
    + `of them \`@nestjs/*\`: median ${median(unsupported.map((l) => l.filter((n) => packageKind(n) === 'nestjs').length))}; `
    + `other npm packages (not Nest integrations): median ${median(unsupported.map((l) => l.filter((n) => packageKind(n) === 'npm').length))}.`, '');

  const packageTable = (title, kind, limit) => {
    const rows = ranking((b) => b.group === 'package' && packageKind(b.key) === kind);
    push(`#### ${title}: ${rows.length} packages${limit && rows.length > limit ? `, the ${limit} that block the most apps` : ''}`, '');
    push('| Package | apps blocked | imported at run time | named by a diagnostic | of them upgraded | diagnostics |', '| --- | --- | --- | --- | --- | --- |');
    for (const row of rows.slice(0, limit ?? rows.length)) {
      push(`| ${cell(row.key)} | ${row.apps.size} | ${row.imported.size} | ${row.observed.size} | ${row.upgraded.size} | ${row.diagnostics} |`);
    }
    push('');
    return rows;
  };
  packageTable('(a1) Official `@nestjs/*` packages', 'nestjs');
  packageTable('(a2) Third-party Nest integrations', 'integration', 25);
  const npmRows = packageTable('(a3) Other npm packages called from application code', 'npm', 40);
  const anyNpm = measured.filter((a) => perApp.get(a.name).some((b) => b.group === 'package' && packageKind(b.key) === 'npm'));
  push(`${anyNpm.length} of ${measured.length} measured apps import at least one such npm package at run time; ${npmRows.length} different ones in total.`, '');

  for (const [group, title] of [['feature', '(b) Core features'], ['version', '(c) Version, TypeScript and install']]) {
    const rows = ranking((b) => b.group === group);
    push(`#### ${title}: ${rows.length} blockers`, '');
    push('| Blocker | apps blocked | of them upgraded | diagnostics | apps |', '| --- | --- | --- | --- | --- |');
    for (const row of rows) push(`| ${cell(row.key)} | ${row.apps.size} | ${row.upgraded.size} | ${row.diagnostics} | ${[...row.apps].join(', ')} |`);
    push('');
  }

  const estimate = (title, filter) => {
    const rows = ranking(filter);
    push(`#### ${title}`, '');
    const none = remaining(new Set(), filter);
    push(`Before any fix: ${none.zero} apps at 0 known blockers, ${none.one} at most 1, ${none.three} at most 3 (of ${measured.length} measured).`, '');
    push('| fixed (in order of apps blocked) | last one added | apps at 0 | at most 1 | at most 3 |', '| --- | --- | --- | --- | --- |');
    const fixed = new Set();
    for (const [i, row] of rows.entries()) {
      fixed.add(row.key);
      const now = remaining(fixed, filter);
      if (i < 15 || [20, 30, 50, 75, 100, 150, 200, 300, 400].includes(i + 1) || i === rows.length - 1) push(`| ${i + 1} | ${cell(row.key)} | ${now.zero} | ${now.one} | ${now.three} |`);
    }
    push('');
  };
  estimate('If we fixed blockers in that order: every known blocker', () => true);
  estimate('The same, if application code could call any npm package (the (a3) packages gone)', (b) => !(b.group === 'package' && packageKind(b.key) === 'npm'));

  const closest = [...measured].map((a) => ({ app: a, keys: [...keysOf(a.name)] })).sort((x, y) => x.keys.length - y.keys.length).slice(0, 8);
  push('#### The closest apps', '');
  push('| App | known blockers | which |', '| --- | --- | --- |');
  for (const { app, keys } of closest) push(`| ${app.name} | ${keys.length} | ${cell(keys.join('; '))} |`);
  push('');

  push('#### The Nest 11 → 12 bump', '');
  const bumped = n11.filter((a) => a.bump);
  const rewrites = bumped.reduce((n, a) => n + Object.values(a.bump.files).reduce((m, f) => m + Object.keys(f).length, 0), 0);
  const kept = bumped.filter((a) => Object.keys(a.bump.kept ?? {}).length > 0);
  push(`${bumped.length} upgraded apps, ${rewrites} version rewrites in ${bumped.reduce((n, a) => n + Object.keys(a.bump.files).length, 0)} files; `
    + `packages without a Nest 12 release (kept at their version): ${kept.length === 0 ? 'none' : kept.map((a) => `${a.name}: ${Object.keys(a.bump.kept).join(', ')}`).join('; ')}.`, '');
  push('| | upgraded apps | Nest 12 apps |', '| --- | --- | --- |');
  const fallback = (list) => list.filter((a) => (a.install?.attempts?.length ?? 1) > 1 && a.install?.ok).length;
  const legacy = (list) => list.filter((a) => /legacy-peer-deps/.test(a.install?.command ?? '')).length;
  const engines = (list) => list.filter((a) => /engine-strict=false|ignore-engines/.test(a.install?.command ?? '')).length;
  const peers = (list) => list.filter((a) => (a.peerMismatches ?? []).length > 0).length;
  const ownFails = (list) => list.filter((a) => a.ownTypeScript && !a.ownTypeScript.ok).length;
  push(`| installed | ${n11.filter((a) => a.install?.ok).length} / ${n11.length} | ${n12.filter((a) => a.install?.ok).length} / ${n12.length} |`);
  push(`| needed an install fallback | ${fallback(n11)} | ${fallback(n12)} |`);
  push(`| of them npm \`--legacy-peer-deps\` | ${legacy(n11)} | ${legacy(n12)} |`);
  push(`| of them the engines.node check off | ${engines(n11)} | ${engines(n12)} |`);
  push(`| a direct dependency's peer range excludes the installed Nest or TypeScript | ${peers(n11)} | ${peers(n12)} |`);
  push(`| own TypeScript fails (after the bump for upgraded apps) | ${ownFails(n11)} | ${ownFails(n12)} |`);
  push('');
  const peerRows = new Map();
  for (const app of apps) {
    for (const m of app.peerMismatches ?? []) {
      const key = `${m.package.replace(/@[^@]+$/, '')} → ${m.peer} ${m.range}`;
      peerRows.set(key, (peerRows.get(key) ?? new Set()).add(app.name));
    }
  }
  if (peerRows.size > 0) {
    push('| Peer range that excludes the installed version | apps |', '| --- | --- |');
    for (const [key, names] of [...peerRows].sort((a, b) => b[1].size - a[1].size || a[0].localeCompare(b[0]))) push(`| ${cell(key)} | ${names.size}: ${[...names].join(', ')} |`);
    push('');
  }
  return lines.join('\n');
}

const main = Boolean(process.argv[1]) && import.meta.url === pathToFileURL(path.resolve(process.argv[1])).href;
const text = main ? tables() : null;
if (!main) {
  // Imported (corpus/real/test.mjs): nothing to print or write.
} else if (process.argv.includes('--write')) {
  const readme = path.join(realDir, 'README.md');
  const current = fs.readFileSync(readme, 'utf8');
  const start = '<!-- analysis:start (generated by node corpus/real/analyze.mjs --write) -->';
  const end = '<!-- analysis:end -->';
  const at = current.indexOf(start);
  const until = current.indexOf(end);
  if (at < 0 || until < at) throw new Error('README.md has no analysis markers');
  fs.writeFileSync(readme, `${current.slice(0, at + start.length)}\n${text}\n${current.slice(until)}`);
} else {
  process.stdout.write(`${text}\n`);
}
