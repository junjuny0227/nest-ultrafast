// Static scan: what the 40 npm packages that block the most real apps (corpus/real/README.md,
// table (a3)) need from Node, i.e. what an embedded engine would have to supply.
//
//   node scripts/scan.mjs      writes results/scan.json
//
// For each package it takes an installed copy from the real-app cache
// (<cache>/<app>, the directory corpus/real/run.mjs fills: `defaultCacheDir()`, outside the
// repository; see corpus/real/README.md) and bundles `import * as m from
// '<pkg>'` with esbuild twice, reading the module graph from the metafile:
//   node:    Node's resolution (conditions node/require/import): what runs on Node today;
//   browser: the "browser" conditions and fields a bundler for an engine would pick.
// Node built-ins stay external and are recorded per build; `.node` files and the known
// native-addon loaders mark a native addon. Static only: a require() behind a runtime
// condition counts as needed, a computed require() is counted as dynamic.
//
// Then the same scan (browser build, node build where that does not bundle) for every
// package of table (a3) of every app, as corpus/real/analyze.mjs defines it: imported at run
// time by the app's source, not reproduced by nest-ultrafast, not `@nestjs/*` and no "nest"
// in the name. Per app: would an engine with shims, but no Node I/O, cover all of them?
import { builtinModules } from 'node:module';
import { existsSync, readFileSync, mkdirSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';

import { defaultCacheDir } from '../../../corpus/real/run.mjs';

const root = path.join(path.dirname(fileURLToPath(import.meta.url)), '..');
const repo = path.join(root, '../..');
const require = createRequire(path.join(root, 'js/package.json'));
const { build } = require('esbuild');

const readme = readFileSync(path.join(repo, 'corpus/real/README.md'), 'utf8');
const section = readme.split('#### (a3)')[1].split('\n#### ')[0];
const packages = [...section.matchAll(/^\| ([^ |]+) \| (\d+) \|/gm)].map((m) => ({ name: m[1], apps: Number(m[2]) }));
if (packages.length !== 40) throw new Error(`expected 40 packages in table (a3), found ${packages.length}`);

const results = JSON.parse(readFileSync(path.join(repo, 'corpus/real/results.json'), 'utf8'));
const cache = defaultCacheDir();
const appDirs = results.apps.flatMap((a) => [path.join(cache, a.name, a.appDir ?? '.'), path.join(cache, a.name)]);

const builtins = new Set(builtinModules.filter((m) => !m.startsWith('_')));
const external = [...builtins, ...[...builtins].map((m) => `node:${m}`), '*.node'];
const NATIVE_LOADERS = ['bindings', 'node-gyp-build', 'prebuild-install', '@mapbox/node-pre-gyp', 'node-addon-api', 'nan', '@napi-rs/'];

// What a Node built-in takes, for an engine that has none of them.
const SHIMMABLE = new Set(['buffer', 'events', 'util', 'util/types', 'stream', 'string_decoder', 'path', 'url', 'querystring', 'assert', 'punycode', 'zlib', 'os', 'timers', 'constants', 'process', 'stream/web', 'timers/promises', 'stream/promises']);
const classify = (mods) => {
  const host = mods.filter((m) => !SHIMMABLE.has(m) && m !== 'crypto');
  if (host.length) return 'host';
  if (mods.includes('crypto')) return 'crypto';
  return mods.length ? 'shims' : 'pure';
};

async function scan(name, dir, platform) {
  const out = { builtins: [], native: false, nativeWhy: [], dynamicRequires: 0, errors: [], bytes: 0, modules: 0, packages: 0, webApis: [] };
  let result;
  try {
    result = await build({
      stdin: { contents: `import * as m from ${JSON.stringify(name)}; globalThis.__m = m;`, resolveDir: dir, loader: 'js' },
      bundle: true, write: false, metafile: true, platform, format: 'iife', logLevel: 'silent', external,
      define: platform === 'browser' ? { global: 'globalThis' } : undefined,
    });
  } catch (e) {
    result = { errors: e.errors ?? [{ text: String(e) }], warnings: e.warnings ?? [] };
  }
  out.errors = (result.errors ?? []).map((e) => e.text).slice(0, 5);
  out.dynamicRequires = (result.warnings ?? []).filter((w) => /not a string literal|will not be bundled/.test(w.text)).length;
  if (!result.metafile) return out;
  const pkgs = new Set();
  for (const [file, info] of Object.entries(result.metafile.inputs)) {
    const m = file.match(/node_modules\/(?:\.pnpm\/[^/]+\/node_modules\/)?((?:@[^/]+\/)?[^/]+)/);
    if (m) pkgs.add(m[1]);
    for (const imp of info.imports) {
      if (!imp.external) continue;
      if (imp.path.endsWith('.node')) { out.native = true; out.nativeWhy.push(imp.path); continue; }
      const mod = imp.path.replace(/^node:/, '');
      if (builtins.has(mod)) out.builtins.push(mod);
    }
  }
  for (const p of pkgs) if (NATIVE_LOADERS.some((n) => (n.endsWith('/') ? p.startsWith(n) : p === n))) { out.native = true; out.nativeWhy.push(p); }
  out.builtins = [...new Set(out.builtins)].sort();
  out.modules = Object.keys(result.metafile.inputs).length;
  out.packages = pkgs.size;
  const text = result.outputFiles?.[0]?.text ?? '';
  out.bytes = text.length;
  const apis = { fetch: /\bfetch\(/, 'crypto.subtle': /crypto\.subtle|\.subtle\./, structuredClone: /\bstructuredClone\(/, URL: /new URL\(/, TextEncoder: /\bTextEncoder\b/, AbortController: /\bAbortController\b/, setTimeout: /\bsetTimeout\(/, setImmediate: /\bsetImmediate\(/, WebAssembly: /\bWebAssembly\./, 'process.env': /process\.env\b/ };
  out.webApis = Object.entries(apis).filter(([, re]) => re.test(text)).map(([k]) => k);
  out.class = out.native ? 'native' : classify(out.builtins);
  return out;
}

// As corpus/real/analyze.mjs (SUPPORTED, packageKind).
const SUPPORTED = new Set(['@nestjs/common', '@nestjs/core', '@nestjs/platform-express', 'express', 'rxjs', 'reflect-metadata',
  '@nestjs/config', '@nestjs/serve-static', '@nestjs/cache-manager', '@nestjs/event-emitter', '@nestjs/observe', 'class-validator', 'class-transformer']);
const isA3 = (name) => !SUPPORTED.has(name) && !name.startsWith('@nestjs/') && !/nest/i.test(name);

const report = [];
for (const pkg of packages) {
  const dir = appDirs.find((d) => existsSync(path.join(d, 'node_modules', pkg.name, 'package.json')));
  if (!dir) { report.push({ ...pkg, found: false }); continue; }
  const version = JSON.parse(readFileSync(path.join(dir, 'node_modules', pkg.name, 'package.json'), 'utf8')).version;
  const node = await scan(pkg.name, dir, 'node');
  const browser = await scan(pkg.name, dir, 'browser');
  report.push({ ...pkg, found: true, version, from: path.relative(cache, dir), node, browser });
  console.error(pkg.name, version, 'node:', node.class, node.builtins.join(','), '| browser:', browser.class, browser.builtins.join(','), browser.errors.length ? `(${browser.errors.length} errors)` : '');
}
// --- every (a3) package of every app ---------------------------------------------------------
const measured = results.apps.filter((a) => a.status !== 'install_error' && a.status !== 'not_run');
const appPackages = new Map(measured.map((a) => [a.name, Object.keys(a.imports?.packages ?? {}).filter(isA3)]));
const allNames = [...new Set([...appPackages.values()].flat())].sort();
const known = new Map(report.filter((r) => r.found).map((r) => [r.name, r]));
const classOf = new Map();
const queue = [...allNames];
async function worker() {
  for (let name = queue.shift(); name !== undefined; name = queue.shift()) {
    const top = known.get(name);
    let entry;
    if (top) {
      entry = { browser: top.browser, node: top.node };
    } else {
      const owner = measured.find((a) => appPackages.get(a.name).includes(name));
      const dirs = [path.join(cache, owner.name, owner.appDir ?? '.'), path.join(cache, owner.name), ...appDirs];
      const dir = dirs.find((d) => existsSync(path.join(d, 'node_modules', name, 'package.json')));
      entry = dir ? { browser: await scan(name, dir, 'browser'), node: await scan(name, dir, 'node') } : null;
    }
    const cls = !entry ? 'not installed' : entry.browser.modules ? entry.browser.class : entry.node.modules ? entry.node.class : 'does not bundle';
    classOf.set(name, cls);
  }
}
await Promise.all([1, 2, 3, 4].map(worker));
const all = { packages: allNames.length, classes: {} };
for (const c of classOf.values()) all.classes[c] = (all.classes[c] ?? 0) + 1;
const covers = (allowed) => measured.filter((a) => appPackages.get(a.name).every((n) => allowed.includes(classOf.get(n)))).map((a) => a.name);
const perApp = measured.map((a) => {
  const counts = {};
  for (const n of appPackages.get(a.name)) counts[classOf.get(n)] = (counts[classOf.get(n)] ?? 0) + 1;
  return { app: a.name, a3: appPackages.get(a.name).length, ...counts, needsHostOrNative: appPackages.get(a.name).filter((n) => ['host', 'native'].includes(classOf.get(n))) };
});
const reach = {
  apps: measured.length,
  allPureOrShims: covers(['pure', 'shims']),
  allPureShimsOrCrypto: covers(['pure', 'shims', 'crypto']),
  medianHostOrNative: (() => { const xs = perApp.map((p) => p.needsHostOrNative.length).sort((x, y) => x - y); return xs[Math.floor(xs.length / 2)]; })(),
};
console.error('all (a3) packages:', all, 'reach:', { ...reach, allPureOrShims: reach.allPureOrShims.length, allPureShimsOrCrypto: reach.allPureShimsOrCrypto.length });

const count = (key) => report.filter((r) => r.found).reduce((acc, r) => { const c = r[key].errors.length && !r[key].modules ? 'does not bundle' : r[key].class; acc[c] = (acc[c] ?? 0) + 1; return acc; }, {});
const builtinUse = {};
for (const r of report.filter((x) => x.found)) for (const m of r.node.builtins) builtinUse[m] = (builtinUse[m] ?? 0) + 1;
const summary = {
  packages: report.length,
  found: report.filter((r) => r.found).length,
  classesNode: count('node'),
  classesBrowser: count('browser'),
  builtinsByPackages: Object.fromEntries(Object.entries(builtinUse).sort((a, b) => b[1] - a[1])),
  allA3: all,
  reach,
};
mkdirSync(path.join(root, 'results'), { recursive: true });
writeFileSync(path.join(root, 'results/scan.json'), `${JSON.stringify({ summary, packages: report, classOf: Object.fromEntries(classOf), perApp }, null, 2)}\n`);
console.log(JSON.stringify(summary, null, 2));
