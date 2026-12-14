#!/usr/bin/env node
// Blocker analysis of the real-app corpus: reads corpus/real/results.json and prints the
// tables of corpus/real/README.md (between the `analysis` markers); `--write` replaces them
// in the README. Every number in those tables comes from this script.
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
//   (c) version: install failures, TypeScript errors (NU0000) left after pass ts6-config,
//       installed versions outside the tested ranges (NU0010 version messages), crashes.
// Packages and features come from pass ts6-config where it ran (else as-is). The drop-in
// headline is pass as-is.

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const realDir = path.dirname(fileURLToPath(import.meta.url));
const results = JSON.parse(fs.readFileSync(path.join(realDir, 'results.json'), 'utf8'));
const apps = results.apps;

/** Diagnostics attributed to these are about Nest itself: core features, not packages. */
const CORE = new Set(['@nestjs/common', '@nestjs/core', '@nestjs/platform-express', 'express', 'rxjs', 'reflect-metadata']);
/**
 * What nest-ultrafast reproduces (frontend/lib/packages, versions.mjs): importing these at
 * run time is not a blocker by itself (their unsupported APIs still get diagnostics).
 */
const SUPPORTED = new Set([...CORE, '@nestjs/config', '@nestjs/serve-static', '@nestjs/cache-manager', '@nestjs/event-emitter',
  '@nestjs/observe', 'class-validator', 'class-transformer']);
const VERSION_MESSAGE = /^(@[a-z0-9][\w.-]*\/[\w.-]+|[a-z0-9][\w.-]*) (?:\S+ is installed;|runs |needs `)/;
/** TypeScript errors that are tsconfig problems under TypeScript 6 (pass ts6-config's targets). */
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
    if (TS_CONFIG.has(ts)) return { group: 'version', key: `TypeScript 6 rejects the tsconfig (TS${ts}) even after pass ts6-config` };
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

function passOf(app) {
  return app.ts6Config && !app.ts6Config.sameAsAsIs && app.ts6Config.status ? app.ts6Config : app.asIs;
}

/** The blockers of one app (see the top of the file). */
function blockersOf(app) {
  const out = [];
  if (app.status === 'install_error') {
    out.push({ group: 'version', key: `install failed: ${/outside the checkout/.test(app.install?.error ?? '') ? 'dependencies linked to repositories next to the author\'s checkout' : app.packageManager}` });
    return out;
  }
  const pass = passOf(app);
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

function hasModules(pass) {
  return (pass.diagnostics ?? []).some((d) => !['NU0006', 'NU0008', 'NU0010'].includes(d.code));
}

/** Where pass as-is stops, by the first kind of diagnostic. */
function stopOf(app) {
  if (app.status === 'install_error') return 'install failed';
  const diagnostics = app.asIs?.diagnostics ?? [];
  if (diagnostics.some((d) => d.code === 'NU0000')) {
    const config = diagnostics.filter((d) => d.code === 'NU0000').every((d) => TS_CONFIG.has(Number(/^TS(\d+)/.exec(d.message)?.[1])));
    return config ? 'NU0000: tsconfig only (TS 6 rejects a TS 5 tsconfig)' : 'NU0000: TypeScript errors in the program';
  }
  if (diagnostics.some((d) => d.code === 'NU0008')) return 'NU0008: project layout';
  if (app.asIs?.stage === 'frontend' && !hasModules(app.asIs)) return 'main.ts only (modules not read)';
  return 'modules read';
}

function tables() {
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
  push('| | apps | pass as-is (drop-in) | pass ts6-config |', '| --- | --- | --- | --- |');
  push(`| Nest 12, as-is | ${n12.length} | ${count(n12, (a) => a.status)} | ${count(n12, (a) => a.statusTs6Config)} |`);
  push(`| Nest 11, upgraded | ${n11.length} | ${count(n11, (a) => a.status)} | ${count(n11, (a) => a.statusTs6Config)} |`);
  push(`| all | ${apps.length} | ${count(apps, (a) => a.status)} | ${count(apps, (a) => a.statusTs6Config)} |`, '');

  push('#### Where the drop-in check (pass as-is) stops', '');
  push('| first stop | Nest 12 apps | upgraded apps |', '| --- | --- | --- |');
  for (const s of [...new Set(apps.map(stopOf))].sort()) push(`| ${s} | ${n12.filter((a) => stopOf(a) === s).length} | ${n11.filter((a) => stopOf(a) === s).length} |`);
  push('');
  const nu0000 = apps.filter((a) => a.asIs?.diagnostics?.some((d) => d.code === 'NU0000'));
  const ownOk = nu0000.filter((a) => a.ownTypeScript?.ok);
  push(`Pass as-is stops at NU0000 on ${nu0000.length} apps (${nu0000.filter((a) => !a.upgraded).length} Nest 12, ${nu0000.filter((a) => a.upgraded).length} upgraded). `
    + `The app's own TypeScript (\`tsc --noEmit\`, same tsconfig, after the bump for upgraded apps) passes on ${ownOk.length} of them `
    + `(${ownOk.filter((a) => !a.upgraded).length} Nest 12, ${ownOk.filter((a) => a.upgraded).length} upgraded) and fails on ${nu0000.length - ownOk.length}. `
    + `Their own TypeScript versions: ${count(nu0000, (a) => a.ownTypeScript?.version ?? '?')}.`, '');
  const ts6 = apps.filter((a) => a.ts6Config && !a.ts6Config.sameAsAsIs);
  const moved = ts6.filter((a) => !(a.ts6Config.diagnostics ?? []).some((d) => d.code === 'NU0000'));
  push(`Pass ts6-config ran on those ${ts6.length} apps and got ${moved.length} of them past NU0000 `
    + `(${moved.filter((a) => !a.upgraded).length} Nest 12, ${moved.filter((a) => a.upgraded).length} upgraded): ${moved.map((a) => a.name).join(', ') || '-'}. `
    + `Options it set (apps per option): ${count(ts6.flatMap((a) => a.ts6Config.changes), (c) => `\`${c.option}\``)}.`, '');

  push('#### Apps', '');
  push('| App | Nest | upgraded | adapter | size | own TS | nest build | as-is | ts6-config | where as-is stops | known blockers: packages / features / version |', '| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |');
  for (const app of apps) {
    const own = app.ownTypeScript ? `${app.ownTypeScript.version ?? '?'} ${app.ownTypeScript.ok ? 'ok' : 'fails'}` : (app.versions?.typescript ?? '-');
    const blockers = perApp.get(app.name);
    const by = (group) => new Set(blockers.filter((b) => b.group === group).map((b) => b.key)).size;
    const builder = app.nestCli ? `${app.nestCli.builder ?? 'tsc'}${app.nestCli.typeCheck === false ? ', no type check' : ''}` : '-';
    push(`| [${app.name}](${app.repo}/tree/${app.commit}) | ${app.nestMajor} | ${app.upgraded ? 'yes' : ''} | ${app.adapter} | ${app.size} | ${own} | ${builder} | ${app.status} | ${app.statusTs6Config} | ${stopOf(app)} | ${by('package')} / ${by('feature')} / ${by('version')} |`);
  }
  push('');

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

const text = tables();
if (process.argv.includes('--write')) {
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
