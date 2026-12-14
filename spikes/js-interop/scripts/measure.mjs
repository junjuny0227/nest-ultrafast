// Measures the spike: the embedded engines (spike-<engine> binaries) against the same app
// on Node (plain `node dist/main.js` and a Node single executable application).
//
//   node scripts/measure.mjs [--quick]     writes results/measure.json and prints a summary
//
// Needs: target/bin/spike-{none,quickjs,boa,v8}, nest-app/dist and nest-app/sea/app, the
// official Node binary in target/node (scripts/reproduce.sh does all that), oha 1.17.0.
// Ports 3191.. only (never 3000). Every server it starts, it stops.
import { execFile, spawn, spawnSync } from 'node:child_process';
import { mkdirSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import http from 'node:http';
import net from 'node:net';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.join(path.dirname(fileURLToPath(import.meta.url)), '..');
const quick = process.argv.includes('--quick');
const NODE = path.join(root, 'target/node/node-v26.13.0-darwin-arm64/bin/node');
const PORT = 3191;
const ENGINES = ['quickjs', 'boa', 'v8'];
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const children = new Set();
process.on('exit', () => { for (const c of children) c.kill('SIGKILL'); });
const log = (...a) => console.error(...a);

const stats = (xs) => {
  const s = [...xs].sort((a, b) => a - b);
  const mid = s.length % 2 ? s[(s.length - 1) / 2] : (s[s.length / 2 - 1] + s[s.length / 2]) / 2;
  const r = (x) => Number(x.toFixed(2));
  return { median: r(mid), min: r(s[0]), max: r(s[s.length - 1]), n: s.length };
};

function run(cmd, args, opts = {}) {
  const r = spawnSync(cmd, args, { encoding: 'utf8', maxBuffer: 256 * 1024 * 1024, ...opts });
  if (r.status !== 0) throw new Error(`${cmd} ${args.join(' ')}: ${r.stderr}`);
  return r.stdout;
}

// --- servers ------------------------------------------------------------------------------
const servers = {
  'node': { cwd: path.join(root, 'nest-app'), cmd: NODE, args: ['dist/main.js'] },
  'node SEA': { cwd: path.join(root, 'nest-app'), cmd: path.join(root, 'nest-app/sea/app'), args: [] },
  'none': { cwd: root, cmd: path.join(root, 'target/bin/spike-none'), args: ['serve'] },
};
for (const e of ENGINES) {
  servers[e] = { cwd: root, cmd: path.join(root, `target/bin/spike-${e}`), args: ['serve'] };
  servers[`${e} 1w`] = { cwd: root, cmd: path.join(root, `target/bin/spike-${e}`), args: ['serve'], env: { SPIKE_WORKERS: '1' } };
}
servers['none 1w'] = { cwd: root, cmd: path.join(root, 'target/bin/spike-none'), args: ['serve'], env: { SPIKE_WORKERS: '1' } };

const routes = {
  token: { method: 'GET', path: '/token?sub=user-42', status: 200 },
  users: { method: 'POST', path: '/users', status: 201, headers: { 'content-type': 'application/json' }, body: '{"name":"Ada Lovelace","email":"ada@example.com","age":36}' },
  invalid: { method: 'POST', path: '/users', status: 400, headers: { 'content-type': 'application/json' }, body: '{"name":"A","email":"nope","tags":["a","b","c","d"]}' },
};

function send(port, { method, path: target, headers = {}, body }) {
  return new Promise((resolve, reject) => {
    const all = { ...headers };
    if (body !== undefined) all['content-length'] = Buffer.byteLength(body);
    const req = http.request({ host: '127.0.0.1', port, method, path: target, headers: all, agent: false }, (res) => {
      const chunks = [];
      res.on('data', (c) => chunks.push(c));
      res.on('end', () => resolve({ status: res.statusCode, headers: res.headers, body: Buffer.concat(chunks).toString('utf8') }));
      res.on('error', reject);
    });
    req.on('error', reject);
    req.end(body);
  });
}

function canConnect(port) {
  return new Promise((resolve) => {
    const s = net.connect(port, '127.0.0.1');
    s.once('connect', () => { s.destroy(); resolve(true); });
    s.once('error', () => resolve(false));
  });
}

async function launch(name) {
  const s = servers[name];
  if (await canConnect(PORT)) throw new Error(`port ${PORT} is already in use`);
  const started = performance.now();
  const child = spawn(s.cmd, s.args, { cwd: s.cwd, env: { ...process.env, ...s.env, PORT: String(PORT), NO_COLOR: '1' }, stdio: ['ignore', 'ignore', 'pipe'] });
  children.add(child);
  let stderr = '';
  child.stderr.setEncoding('utf8');
  child.stderr.on('data', (c) => { stderr += c; });
  for (;;) {
    if (child.exitCode !== null || child.signalCode !== null) throw new Error(`${name} exited: ${stderr}`);
    if (performance.now() - started > 30_000) { await stop(child); throw new Error(`${name} did not answer: ${stderr}`); }
    const r = await send(PORT, routes.token).catch(() => undefined);
    if (r?.status === 200) return { child, readyMs: performance.now() - started };
    await sleep(r === undefined ? 1 : 5);
  }
}

function stop(child) {
  children.delete(child);
  if (child.exitCode !== null || child.signalCode !== null) return Promise.resolve();
  return new Promise((resolve) => {
    const kill = setTimeout(() => child.kill('SIGKILL'), 5000);
    child.once('exit', () => { clearTimeout(kill); resolve(); });
    child.kill('SIGTERM');
  });
}

function usage(pid) {
  return new Promise((resolve, reject) => {
    execFile('ps', ['-o', 'rss=,time=', '-p', String(pid)], (error, stdout) => {
      const [rss, time] = stdout.trim().split(/\s+/);
      const kib = Number.parseInt(rss, 10);
      if (error || Number.isNaN(kib) || !time) return reject(new Error(`no ps line for ${pid}`));
      const [days, clock] = time.includes('-') ? time.split('-') : ['0', time];
      const cpuSeconds = clock.split(':').reduce((t, p) => t * 60 + Number(p), 0) + Number(days) * 86400;
      resolve({ rssMiB: kib / 1024, cpuSeconds });
    });
  });
}

function oha(route, secs) {
  const args = ['--no-tui', '--output-format', 'json', '-c', '50', '-z', `${secs}s`, '-w', '-m', route.method];
  for (const [k, v] of Object.entries(route.headers ?? {})) args.push('-H', `${k}: ${v}`);
  if (route.body !== undefined) args.push('-d', route.body);
  args.push(`http://127.0.0.1:${PORT}${route.path}`);
  return new Promise((resolve, reject) => {
    execFile('oha', args, { maxBuffer: 64 * 1024 * 1024 }, (error, stdout, stderr) => (error ? reject(new Error(stderr || error.message)) : resolve(JSON.parse(stdout))));
  });
}

// --- 1. sizes -----------------------------------------------------------------------------
function du(p) { return Number(run('du', ['-sk', p]).split(/\s+/)[0]) * 1024; }
// What a production deploy of the Nest app carries: the installed dependency closure
// without devDependencies (TypeScript, esbuild, @types).
function prodNodeModules(dir) {
  const paths = run('npm', ['ls', '--omit=dev', '--parseable', '--all'], { cwd: dir }).trim().split('\n').slice(1).sort();
  let total = 0;
  let last = null;
  for (const p of paths) {
    if (last && p.startsWith(`${last}/`)) continue; // nested inside one already counted
    total += du(p);
    last = p;
  }
  return total;
}
const sizes = {
  bundleBytes: statSync(path.join(root, 'js/dist/bundle.js')).size,
  binaries: Object.fromEntries(['none', ...ENGINES].map((e) => [e, statSync(path.join(root, `target/bin/spike-${e}`)).size])),
  seaBytes: statSync(path.join(root, 'nest-app/sea/app')).size,
  seaMainBytes: statSync(path.join(root, 'nest-app/sea/main.cjs')).size,
  nodeBinaryBytes: statSync(NODE).size,
  nestDistBytes: du(path.join(root, 'nest-app/dist')),
  nestNodeModulesBytes: du(path.join(root, 'nest-app/node_modules')),
  nestProdNodeModulesBytes: prodNodeModules(path.join(root, 'nest-app')),
};
if (process.argv.includes('--sizes')) {
  // Only the sizes: merged into an existing results/measure.json.
  const file = path.join(root, 'results/measure.json');
  const old = JSON.parse(readFileSync(file, 'utf8'));
  writeFileSync(file, `${JSON.stringify({ ...old, sizes }, null, 2)}\n`);
  log('updated the sizes in', file);
  process.exit(0);
}
log('sizes', sizes);

// --- 2. differential check ------------------------------------------------------------------
const norm = (x) => JSON.stringify(JSON.parse(JSON.stringify(x)));
const nodeCases = JSON.parse(run(process.execPath, ['js/node-run.mjs', 'cases'], { cwd: root }));
const differential = {};
const caseRuns = { 'node, bundle': JSON.parse(run(process.execPath, ['js/node-run.mjs', 'cases', '--bundle'], { cwd: root })) };
for (const e of ENGINES) caseRuns[e] = JSON.parse(run(path.join(root, `target/bin/spike-${e}`), ['cases', 'js/cases.json'], { cwd: root }));
for (const [name, out] of Object.entries(caseRuns)) {
  const diffs = [];
  nodeCases.forEach((c, i) => { if (norm(c) !== norm(out[i])) diffs.push({ fn: c.fn, args: c.args, node: c.result ?? c.error, engine: out[i].result ?? out[i].error }); });
  differential[name] = { cases: nodeCases.length, equal: nodeCases.length - diffs.length, diffs };
}
// What each engine provides by itself (before the prelude's shims).
writeFileSync(path.join(root, 'target/globals-case.json'), '[{"fn":"engineGlobals","args":[]}]');
const engineGlobals = { 'node vm context (bare V8 + nothing)': JSON.parse(run(process.execPath, ['-e', `
  const vm = require('node:vm'); const fs = require('node:fs'); const c = vm.createContext({});
  vm.runInContext(fs.readFileSync('js/prelude.js', 'utf8'), c); console.log(JSON.stringify(c.__engineGlobals));`], { cwd: root })) };
for (const e of ENGINES) engineGlobals[e] = JSON.parse(run(path.join(root, `target/bin/spike-${e}`), ['cases', 'target/globals-case.json'], { cwd: root }))[0].result;
log('differential', Object.fromEntries(Object.entries(differential).map(([k, v]) => [k, `${v.equal}/${v.cases}`])));

// --- 3. per-call timings --------------------------------------------------------------------
const calls = { node: JSON.parse(run(NODE, ['js/node-run.mjs', 'bench'], { cwd: root })) };
// Node running the engines' bundle (shims included): separates what the shims cost from
// what the engine costs.
calls['node, bundle'] = JSON.parse(run(NODE, ['js/node-run.mjs', 'bench', '--bundle'], { cwd: root }));
for (const e of ENGINES) {
  const bin = path.join(root, `target/bin/spike-${e}`);
  calls[e] = JSON.parse(run(bin, ['bench', 'js/bench.json'], { cwd: root }));
  // Variants: values as JSON text across the boundary; HMAC in Rust instead of sha.js.
  calls[`${e}, JSON boundary`] = JSON.parse(run(bin, ['bench', 'js/bench.json'], { cwd: root, env: { ...process.env, SPIKE_BOUNDARY: 'json' } }));
  calls[`${e}, host HMAC`] = JSON.parse(run(bin, ['bench', 'js/bench.json'], { cwd: root, env: { ...process.env, SPIKE_HOST_CRYPTO: '1' } }));
}
log('calls done');

// --- 4. engine init (in-process) ------------------------------------------------------------
const init = {};
for (const e of ENGINES) {
  const runs = [];
  for (let i = 0; i < (quick ? 3 : 11); i++) runs.push(JSON.parse(run(path.join(root, `target/bin/spike-${e}`), ['init'])));
  runs.shift(); // the first exec of a freshly signed binary is slow on macOS
  init[e] = { initMs: stats(runs.map((r) => r.init_ms)), firstCallMs: stats(runs.map((r) => r.first_call_ms)) };
}
log('init', init);

// --- 5. route equivalence with Nest, startup and idle memory --------------------------------
const pick = (r) => ({
  status: r.status,
  contentType: r.headers['content-type'],
  body: r.body,
  helmet: Object.fromEntries(Object.entries(r.headers).filter(([k]) => /^(content-security-policy|cross-origin-|origin-agent|referrer-policy|strict-transport|x-content-type|x-dns|x-download|x-frame|x-permitted|x-xss|x-powered-by)/.test(k)).sort()),
});
const equivalence = {};
const startup = {};
let reference;
for (const name of Object.keys(servers)) {
  const ready = [];
  const idle = [];
  const launches = quick ? 3 : 11;
  for (let i = 0; i < launches; i++) {
    const { child, readyMs } = await launch(name);
    try {
      if (i === 0) {
        const answers = {};
        for (const [rn, route] of Object.entries(routes)) answers[rn] = pick(await send(PORT, route));
        if (name === 'node') reference = answers;
        equivalence[name] = Object.fromEntries(Object.entries(answers).map(([rn, a]) => {
          const ref = reference[rn];
          const diff = ['status', 'contentType', 'body', 'helmet'].filter((k) => JSON.stringify(a[k]) !== JSON.stringify(ref[k]));
          return [rn, diff.length === 0 ? 'same' : { differs: diff, nest: Object.fromEntries(diff.map((k) => [k, ref[k]])), this: Object.fromEntries(diff.map((k) => [k, a[k]])) }];
        }));
        continue; // discarded launch
      }
      ready.push(readyMs);
      await sleep(500);
      idle.push((await usage(child.pid)).rssMiB);
    } finally {
      await stop(child);
    }
  }
  startup[name] = { readyMs: stats(ready), idleRssMiB: stats(idle) };
  log('startup', name, startup[name]);
}

// --- 6. load ----------------------------------------------------------------------------------
const load = {};
const repeats = quick ? 1 : 3;
const order = Object.keys(servers);
for (let rep = 0; rep < repeats; rep++) {
  const rotated = order.slice(rep % order.length).concat(order.slice(0, rep % order.length));
  for (const name of rotated) {
    for (const rn of ['token', 'users']) {
      const route = routes[rn];
      const { child } = await launch(name);
      try {
        await oha(route, quick ? 1 : 2);
        const before = await usage(child.pid);
        const samples = [];
        let sampling = true;
        const sampler = (async () => { while (sampling) { const u = await usage(child.pid).catch(() => undefined); if (u) samples.push(u.rssMiB); await sleep(100); } })();
        const loadAvg = os.loadavg()[0];
        const report = await oha(route, quick ? 2 : 5);
        sampling = false;
        await sampler;
        const after = await usage(child.pid);
        const statuses = report.statusCodeDistribution ?? {};
        const total = Object.values(statuses).reduce((a, b) => a + b, 0);
        if ((statuses[String(route.status)] ?? 0) !== total || total === 0) throw new Error(`${name} ${rn}: ${JSON.stringify(statuses)}`);
        const key = `${name} | ${rn}`;
        (load[key] ??= []).push({
          rps: report.summary.requestsPerSec,
          p50Ms: report.latencyPercentiles.p50 * 1000,
          p99Ms: report.latencyPercentiles.p99 * 1000,
          peakRssMiB: Math.max(before.rssMiB, after.rssMiB, ...samples),
          cores: (after.cpuSeconds - before.cpuSeconds) / report.summary.total,
          loadAvg1m: loadAvg,
        });
        log('load', key, Math.round(report.summary.requestsPerSec));
      } finally {
        await stop(child);
      }
    }
  }
}
const loadSummary = Object.fromEntries(Object.entries(load).map(([k, runs]) => [k, {
  rps: stats(runs.map((r) => r.rps)), p50Ms: stats(runs.map((r) => r.p50Ms)), p99Ms: stats(runs.map((r) => r.p99Ms)),
  peakRssMiB: stats(runs.map((r) => r.peakRssMiB)), cores: stats(runs.map((r) => r.cores)), loadAvg1m: stats(runs.map((r) => r.loadAvg1m)),
}]));

// --- write --------------------------------------------------------------------------------------
const machine = {
  cpu: run('sysctl', ['-n', 'machdep.cpu.brand_string']).trim(),
  cores: os.cpus().length,
  memoryGiB: Math.round(os.totalmem() / 2 ** 30),
  os: `${run('sw_vers', ['-productName']).trim()} ${run('sw_vers', ['-productVersion']).trim()} (${os.arch()})`,
  node: run(NODE, ['--version']).trim(),
  rustc: run('rustc', ['--version']).trim(),
  oha: run('oha', ['--version']).trim(),
  loadAverageAtEnd: os.loadavg().map((x) => Number(x.toFixed(2))),
  date: new Date().toISOString(),
  quick,
};
const result = { machine, sizes, engineGlobals, differential, calls, init, equivalence, startup, load: loadSummary, loadRaw: load };
mkdirSync(path.join(root, 'results'), { recursive: true });
const out = path.join(root, quick ? 'results/measure-quick.json' : 'results/measure.json');
writeFileSync(out, `${JSON.stringify(result, null, 2)}\n`);
log('wrote', out);
