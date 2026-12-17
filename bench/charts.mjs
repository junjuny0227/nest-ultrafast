#!/usr/bin/env node
// Bar charts of one bench/run.mjs results file, as standalone SVG files (no dependencies).
//
//   node bench/charts.mjs bench/results/<date>-<revision>-db.json            # SVGs next to it
//   node bench/charts.mjs <results.json> --out <dir> --prefix <name>        # elsewhere
//
// One chart per metric: startup (spawn -> first good response), idle RSS, RSS under load
// (peak), artifact size, throughput, and p50/p99 latency (one grouped chart). Each group is
// an app (or an app's route), each bar one build: Node (real Nest), the engine binary (the
// default `nest-ultrafast build`) and the native binary (`--native`). Values are the
// medians of the results file, printed on the bars. The charts draw their own white
// background, so they read the same in light and dark page themes.

import fs from 'node:fs';
import path from 'node:path';

const BUILDS = [
  { mode: 'node', label: 'Node.js (real Nest)', color: '#5b8f3e' },
  { mode: 'engine', label: 'nest-ultrafast (engine, default)', color: '#d9622b' },
  { mode: 'native', label: 'nest-ultrafast --native', color: '#3a6ea5' },
];
const FONT = 'font-family="-apple-system, BlinkMacSystemFont, Segoe UI, Helvetica, Arial, sans-serif"';

function parseArgs(argv) {
  const options = { input: undefined, out: undefined, prefix: undefined };
  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i];
    const value = () => {
      if (i + 1 >= argv.length) throw new Error(`${arg} needs a value`);
      return argv[++i];
    };
    if (arg === '--out') options.out = path.resolve(value());
    else if (arg === '--prefix') options.prefix = value();
    else if (arg.startsWith('--')) throw new Error(`unknown option ${arg} (see the header of bench/charts.mjs)`);
    else if (options.input === undefined) options.input = path.resolve(arg);
    else throw new Error(`one results file, got ${arg} too`);
  }
  if (!options.input) throw new Error('usage: node bench/charts.mjs <results.json> [--out DIR] [--prefix NAME]');
  options.out ??= path.dirname(options.input);
  options.prefix ??= path.basename(options.input, '.json');
  return options;
}

function main() {
  const options = parseArgs(process.argv.slice(2));
  const doc = JSON.parse(fs.readFileSync(options.input, 'utf8'));
  const caption = `Revision ${doc.revision.slice(0, 7)}${doc.quick ? ' (QUICK RUN: harness check, not results)' : ''} · ${doc.cpu} · node ${doc.node}${doc.postgres ? ` · PostgreSQL ${doc.postgres.version}` : ''} · median of the runs`;
  const perApp = (pick) => doc.apps.map((app) => ({ label: app.name, values: Object.fromEntries(BUILDS.map(({ mode }) => [mode, pick(app, mode)])) }));
  const perRoute = (pick) => doc.apps.flatMap((app) => app.routes.map((route) => ({ label: `${app.name}: ${route.name}`, values: Object.fromEntries(BUILDS.map(({ mode }) => [mode, pick(route.modes[mode])])) })));
  const peakOver = (app, mode) => Math.max(...app.routes.map((route) => route.modes[mode].peakRssMiBMedian));
  const artifact = (app, mode) => {
    const s = app.sizes;
    if (mode === 'engine') return s.engineBytes / 2 ** 20;
    if (mode === 'native') return s.nativeBytes / 2 ** 20;
    return (s.nodeDistJsBytes + (s.nodeModulesBytes ?? 0)) / 2 ** 20;
  };
  const charts = [
    { file: 'startup', title: 'Startup: spawn to first good response (ms, lower is better)', groups: perApp((app, mode) => app.startup[mode].readyMsMedian), digits: 0 },
    { file: 'idle-rss', title: 'Idle memory: RSS 500 ms after ready (MiB, lower is better)', groups: perApp((app, mode) => app.startup[mode].idleRssMiBMedian), digits: 1 },
    { file: 'load-rss', title: 'Memory under load: peak RSS over the app\'s routes (MiB, lower is better)', groups: perApp(peakOver), digits: 1 },
    {
      file: 'size',
      title: 'Artifact size (MiB, lower is better)',
      note: 'Node.js: dist/ JS + the node_modules packages it loads, plus a Node.js installation (not counted). Binaries: the whole file.',
      groups: perApp(artifact),
      digits: 1,
    },
    { file: 'throughput', title: `Throughput (requests/s, higher is better; ${doc.settings.connections} connections)`, groups: perRoute((s) => s.rpsMedian), digits: 0 },
    {
      file: 'latency',
      title: `Latency p50 / p99 (ms, lower is better; ${doc.settings.connections} connections)`,
      groups: perRoute((s) => s.p50MsMedian),
      second: perRoute((s) => s.p99MsMedian),
      digits: 2,
    },
  ];
  fs.mkdirSync(options.out, { recursive: true });
  for (const chart of charts) {
    const file = path.join(options.out, `${options.prefix}-${chart.file}.svg`);
    fs.writeFileSync(file, render(chart, caption));
    console.log(`wrote ${file}`);
  }
}

/** A horizontal grouped bar chart: one group per entry, one bar per build (two, p50 + p99, with `second`). */
function render({ title, note, groups, second, digits }, caption) {
  const width = 900;
  const left = 24;
  const right = 110;
  const barHeight = 18;
  const barGap = 4;
  const groupGap = 22;
  const top = 64 + (note ? 18 : 0);
  const max = Math.max(...groups.flatMap((g, i) => BUILDS.map(({ mode }) => Math.max(g.values[mode] ?? 0, second ? second[i].values[mode] ?? 0 : 0))));
  const plot = width - left - right;
  const scale = (v) => (max > 0 ? (v / max) * plot : 0);
  const out = [];
  let y = top;
  groups.forEach((group, i) => {
    out.push(`<text x="${left}" y="${y + 12}" font-size="13" font-weight="600" fill="#1f2328">${escape(group.label)}</text>`);
    y += 20;
    for (const build of BUILDS) {
      const value = group.values[build.mode];
      const x = left;
      if (second) {
        const p99 = second[i].values[build.mode];
        out.push(`<rect x="${x}" y="${y}" width="${scale(p99).toFixed(1)}" height="${barHeight}" fill="${build.color}" fill-opacity="0.35" rx="2"/>`);
        out.push(`<rect x="${x}" y="${y}" width="${scale(value).toFixed(1)}" height="${barHeight}" fill="${build.color}" rx="2"/>`);
        out.push(`<text x="${(x + scale(p99) + 6).toFixed(1)}" y="${y + 13}" font-size="12" fill="#1f2328">${number(value, digits)} / ${number(p99, digits)}</text>`);
      } else {
        out.push(`<rect x="${x}" y="${y}" width="${scale(value).toFixed(1)}" height="${barHeight}" fill="${build.color}" rx="2"/>`);
        out.push(`<text x="${(x + scale(value) + 6).toFixed(1)}" y="${y + 13}" font-size="12" fill="#1f2328">${number(value, digits)}</text>`);
      }
      y += barHeight + barGap;
    }
    y += groupGap - barGap;
  });
  // Legend
  let lx = left;
  const ly = y + 4;
  for (const build of BUILDS) {
    out.push(`<rect x="${lx}" y="${ly}" width="12" height="12" fill="${build.color}" rx="2"/>`);
    out.push(`<text x="${lx + 17}" y="${ly + 10.5}" font-size="12" fill="#1f2328">${escape(build.label)}</text>`);
    lx += 34 + build.label.length * 6.6;
  }
  if (second) {
    out.push(`<text x="${lx}" y="${ly + 10.5}" font-size="12" fill="#57606a">solid: p50, light: p99</text>`);
  }
  const height = ly + 40;
  return [
    `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}" viewBox="0 0 ${width} ${height}" ${FONT} role="img" aria-label="${escape(title)}">`,
    `<title>${escape(title)}</title>`,
    `<rect width="${width}" height="${height}" fill="#ffffff" rx="8"/>`,
    `<text x="${left}" y="28" font-size="17" font-weight="700" fill="#1f2328">${escape(title)}</text>`,
    `<text x="${left}" y="48" font-size="11.5" fill="#57606a">${escape(caption)}</text>`,
    note ? `<text x="${left}" y="66" font-size="11.5" fill="#57606a">${escape(note)}</text>` : '',
    ...out,
    '</svg>',
    '',
  ].filter((line) => line !== '').join('\n');
}

const number = (value, digits) => {
  if (value === undefined || Number.isNaN(value)) return '-';
  // Small values keep two significant decimals (a 0.03 MiB dist/ does not read 0.0).
  const shown = digits > 0 && value !== 0 && Math.abs(value) < 1 ? Math.max(digits, 2) : digits;
  return value.toLocaleString('en-US', { minimumFractionDigits: shown, maximumFractionDigits: shown });
};
const escape = (text) => String(text).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');

try {
  main();
} catch (error) {
  console.error(error.message);
  process.exitCode = 1;
}
