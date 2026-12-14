// The Node reference for the differential check and the per-call timings.
//
//   node node-run.mjs cases [--bundle]   run cases.json, print [{fn, args, result|error}] as JSON
//   node node-run.mjs bench [--bundle]   time the calls of bench.json, print {name: ns/call}
//
// Without --bundle: entry.js imported as ESM, packages resolved by Node, real Node built-ins.
// With --bundle: dist/bundle.js (what the engines run, shims included) evaluated in a fresh
// V8 context with the same host functions as the Rust host: isolates what the bundling and
// the shims change from what an engine changes.
import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { randomBytes } from 'node:crypto';
import vm from 'node:vm';

const here = dirname(fileURLToPath(import.meta.url));
const [mode = 'cases', ...flags] = process.argv.slice(2);
const bundled = flags.includes('--bundle');

async function loadSpike() {
  if (!bundled) return (await import('./entry.js')).spike;
  const headers = [];
  const host = {
    __host_random: (n) => [...randomBytes(n)],
    __host_set_header(name, value) {
      const i = headers.findIndex(([k]) => k.toLowerCase() === name.toLowerCase());
      if (i >= 0) headers[i] = [name, value];
      else headers.push([name, value]);
    },
    __host_get_header: (name) => headers.find(([k]) => k.toLowerCase() === name.toLowerCase())?.[1],
    __host_remove_header(name) {
      const i = headers.findIndex(([k]) => k.toLowerCase() === name.toLowerCase());
      if (i >= 0) headers.splice(i, 1);
    },
  };
  const context = vm.createContext({ ...host });
  vm.runInContext(readFileSync(join(here, 'prelude.js'), 'utf8'), context);
  vm.runInContext(readFileSync(join(here, 'dist/bundle.js'), 'utf8'), context);
  const spike = context.spike;
  // The host keeps the response headers: return them as the engines' host does.
  const helmet = spike.helmet;
  return {
    ...spike,
    helmet(req) {
      headers.length = 0;
      const r = helmet(req);
      return { ...r, headers: headers.map((h) => [...h]) };
    },
  };
}

// Values go out as JSON text: the host's view of a result.
const plain = (value) => (value === undefined ? null : JSON.parse(JSON.stringify(value)));

const spike = await loadSpike();

if (mode === 'cases') {
  const cases = JSON.parse(readFileSync(join(here, 'cases.json'), 'utf8'));
  const out = [];
  for (const c of cases) {
    try {
      out.push({ fn: c.fn, args: c.args, result: plain(await spike[c.fn](...c.args)) });
    } catch (e) {
      out.push({ fn: c.fn, args: c.args, error: String(e) });
    }
  }
  console.log(JSON.stringify(out));
} else if (mode === 'bench') {
  const bench = JSON.parse(readFileSync(join(here, 'bench.json'), 'utf8'));
  const out = {};
  for (const b of bench) {
    // Same protocol as the Rust host: warm up, then 7 batches; median and range of ns/call.
    // The arguments cross as JSON here too (parse in, stringify out), as they do at a host boundary.
    const argText = JSON.stringify(b.args);
    const call = () => JSON.stringify(spike[b.fn](...JSON.parse(argText)) ?? null);
    for (let i = 0; i < b.iterations; i++) call();
    const samples = [];
    for (let k = 0; k < 7; k++) {
      const t0 = process.hrtime.bigint();
      for (let i = 0; i < b.iterations; i++) call();
      samples.push(Number(process.hrtime.bigint() - t0) / b.iterations);
    }
    samples.sort((a, b) => a - b);
    out[b.name] = { median: samples[3], min: samples[0], max: samples[6] };
  }
  console.log(JSON.stringify(out));
}
