#!/usr/bin/env node
// record.mjs -- records the launch demo (docs/assets/demo.*) from a REAL run, as asciicast v2.
//
// Re-run after a release (from the repo root; needs node, npm and the network, no Rust):
//   node scripts/demo/record.mjs --version 0.11.0 --work ~/tmp/nu-demo
//   node scripts/demo/render.mjs --work ~/tmp/nu-demo      # writes docs/assets/demo.{gif,mp4,cast,json}
// Options: --port 4300 (never 3000), --path <PATH for the demo shell> (must not contain cargo or rustc),
//          --cols/--rows (terminal size), --reuse (keep <work>/template from an earlier run).
//
// Off-camera it scaffolds `npx @nestjs/cli@12 new hello` in <work>/template and runs the scaffold's own
// `npm run build` (dist/main.js, the Node side of the comparison), copies the app to <work>/hello and puts
// startup.mjs (the startup probe, see its header) into it. The binary is run once (`./dist/app &` + curl)
// before startup.mjs measures it, so macOS's first-launch check of a new executable is not in its numbers;
// startup.mjs launches each side 3 times and prints the median, with every launch's time.
// On camera it drives ONE persistent bash through the steps below: each command is typed into the cast at
// a human pace (real time passes while it is "typed"), then sent to bash; every byte bash and its children
// print is appended to the cast with its wall-clock time. No output is typed or edited by hand.
//
// Writes <work>/raw.cast (everything, real timing), <work>/session.json (per-command windows, exit codes,
// the startup lines, machine facts) and <work>/demo.cast = raw.cast with ONE edit: the output window of the
// `npm i` step is compressed to SPED_UP seconds behind a "# (npm install, N s, sped up)" label line, when that
// install took longer than CUT_OVER seconds (otherwise demo.cast equals raw.cast).
import { spawn, spawnSync, execFileSync } from 'node:child_process';
import { StringDecoder } from 'node:string_decoder';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const opts = {};
for (let i = 2; i < process.argv.length; i++) {
  const a = process.argv[i];
  if (!a.startsWith('--')) throw new Error(`unexpected argument ${a}`);
  const key = a.slice(2);
  opts[key] = key === 'reuse' ? true : process.argv[++i];
}
const VERSION = opts.version ?? '0.11.0';
const PORT = opts.port ?? '4300';
const WORK = path.resolve(opts.work ?? path.join(os.tmpdir(), 'nest-ultrafast-demo'));
const COLS = Number(opts.cols ?? 84);
const ROWS = Number(opts.rows ?? 22);
const SHELL_PATH = opts.path ?? '/opt/homebrew/bin:/usr/bin:/bin';
const SPED_UP = 1.2; // seconds the compressed npm install window lasts in demo.cast
const CUT_OVER = 4; // only an npm install longer than this many seconds is compressed
if (PORT === '3000') throw new Error('use a port other than 3000');

const here = path.dirname(fileURLToPath(import.meta.url));
const env = {
  PATH: SHELL_PATH,
  HOME: os.homedir(),
  TERM: 'xterm-256color',
  LANG: 'en_US.UTF-8',
  npm_config_update_notifier: 'false',
};

function run(cmd, args, cwd) {
  const r = spawnSync(cmd, args, { cwd, env, stdio: 'inherit' });
  if (r.status !== 0) throw new Error(`${cmd} ${args.join(' ')} failed (${r.status})`);
}

// The demo shell must not see a Rust toolchain.
const which = spawnSync('/bin/bash', ['-c', 'command -v cargo rustc rustup'], { env, encoding: 'utf8' });
if (which.stdout.trim()) throw new Error(`Rust toolchain on the demo PATH: ${which.stdout.trim()}`);

// ---- off-camera setup -------------------------------------------------------------------------------
fs.mkdirSync(WORK, { recursive: true });
const template = path.join(WORK, 'template');
const scaffoldStart = Date.now();
if (!(opts.reuse && fs.existsSync(path.join(template, 'hello', 'dist', 'main.js')))) {
  fs.rmSync(template, { recursive: true, force: true });
  fs.mkdirSync(template);
  run('npx', ['-y', '@nestjs/cli@12', 'new', 'hello', '--skip-git', '--package-manager', 'npm'], template);
  run('npm', ['run', 'build'], path.join(template, 'hello'));
}
const scaffoldSeconds = (Date.now() - scaffoldStart) / 1000;
const app = path.join(WORK, 'hello');
fs.rmSync(app, { recursive: true, force: true });
run('cp', ['-R', path.join(template, 'hello'), app]);
fs.copyFileSync(path.join(here, 'startup.mjs'), path.join(app, 'startup.mjs'));
const nestCore = JSON.parse(fs.readFileSync(path.join(app, 'node_modules/@nestjs/core/package.json'), 'utf8')).version;

// ---- the visible session ----------------------------------------------------------------------------
const STEPS = [
  { text: '# a fresh `nest new` app; `nest build` already ran (dist/main.js) off-camera', comment: true },
  { text: 'command -v cargo rustc || echo "no Rust toolchain on PATH"' },
  { text: `export PORT=${PORT}` },
  { text: `npm i -D nest-ultrafast@${VERSION} --no-audit --no-fund --loglevel=error`, speedUp: true },
  { text: 'npx nest-ultrafast check' },
  { text: 'npx nest-ultrafast build' },
  { text: './dist/app &', pause: 900 },
  { text: `curl -s localhost:${PORT}/; echo` },
  { text: 'ls -lh dist/app' },
  { text: 'kill %1; wait', pause: 300 },
  { text: '# startup.mjs: spawn, poll GET / until the first 200, then ps -o rss=', comment: true },
  { text: 'node startup.mjs node dist/main' },
  { text: 'node startup.mjs ./dist/app' },
];

const MARK = '\x1e';
const sh = spawn('/bin/bash', ['--noprofile', '--norc'], { cwd: app, env, stdio: ['pipe', 'pipe', 'pipe'] });
const events = [];
const t0 = process.hrtime.bigint();
const now = () => Number(process.hrtime.bigint() - t0) / 1e9;
const emit = (s) => { if (s) events.push([now(), 'o', s]); };
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const decoder = new StringDecoder('utf8');
let buf = '';
let showing = true;
let waiter = null;
let cwd = app;

function pump() {
  for (;;) {
    const start = buf.indexOf(MARK);
    if (start < 0) {
      if (showing) emit(buf.replace(/\n/g, '\r\n'));
      buf = '';
      return;
    }
    if (showing) emit(buf.slice(0, start).replace(/\n/g, '\r\n'));
    const end = buf.indexOf(MARK, start + 1);
    if (end < 0) { buf = buf.slice(start); return; }
    const [, exit, dir] = buf.slice(start + 1, end).split(':');
    buf = buf.slice(end + 1);
    const w = waiter; waiter = null;
    w({ exit: Number(exit), dir });
  }
}
sh.stdout.on('data', (d) => { buf += decoder.write(d); pump(); });
sh.stderr.on('data', (d) => { process.stderr.write(d); });

function send(text) {
  return new Promise((resolve) => {
    waiter = resolve;
    sh.stdin.write(`${text}\nprintf '${MARK}NUDONE:%s:%s${MARK}' "$?" "$PWD"\n`);
  });
}

const prompt = () => `\x1b[1;32m${path.basename(cwd)}\x1b[0m \x1b[1;34m$\x1b[0m `;
const session = [];

await send('exec 2>&1');
for (const step of STEPS) {
  const start = now();
  emit(prompt());
  await sleep(250);
  const perChar = step.comment ? 10 : 30;
  if (step.comment) emit('\x1b[90m'); // comments typed in grey, as a highlighting shell shows them
  for (const ch of step.text) {
    emit(ch);
    await sleep(perChar + Math.round(Math.random() * 20));
  }
  if (step.comment) emit('\x1b[0m');
  await sleep(250);
  emit('\r\n');
  const sent = now();
  const r = await send(step.text);
  const end = now();
  cwd = r.dir;
  session.push({ text: step.text, start, sent, end, exit: r.exit, speedUp: !!step.speedUp });
  await sleep(step.pause ?? 500);
}
// Closing frame: an idle prompt (no command), held for 3 s.
emit(prompt());
await sleep(3000);
events.push([now(), 'o', '']);
sh.stdin.end();
await new Promise((r) => sh.on('exit', r));

// ---- files ------------------------------------------------------------------------------------------
const header = {
  version: 2, width: COLS, height: ROWS, timestamp: Math.floor(Date.now() / 1000),
  env: { SHELL: '/bin/bash', TERM: 'xterm-256color' }, title: 'nest-ultrafast demo',
};
const castText = (evs) => [JSON.stringify(header), ...evs.map(([t, k, d]) => JSON.stringify([Number(t.toFixed(6)), k, d]))].join('\n') + '\n';
fs.writeFileSync(path.join(WORK, 'raw.cast'), castText(events));

// demo.cast: compress the npm install output window, label it.
let edited = events.map((e) => [...e]);
const install = session.find((x) => x.speedUp);
const installSeconds = Number((install.end - install.sent).toFixed(1));
for (const s of session.filter((x) => x.speedUp && x.end - x.sent > CUT_OVER)) {
  const span = s.end - s.sent;
  const label = `\x1b[3;33m# (npm install, ${Math.round(span)} s, sped up)\x1b[0m\r\n`;
  edited = edited.map(([t, k, d]) => {
    if (t <= s.sent) return [t, k, d];
    if (t <= s.end) return [s.sent + 0.3 + ((t - s.sent) / span) * SPED_UP, k, d];
    return [t - span + 0.3 + SPED_UP, k, d];
  });
  edited.push([s.sent + 0.05, 'o', label]);
  edited.sort((a, b) => a[0] - b[0]);
}
fs.writeFileSync(path.join(WORK, 'demo.cast'), castText(edited));

const plain = events.map((e) => e[2]).join('').replace(/\x1b\[[0-9;]*m/g, '');
const startupLines = plain.split(/\r\n/).filter((l) => / ready in .* RSS /.test(l)).map((l) => l.replace(/^.*?\$ /, ''));
const sysctl = (k) => execFileSync('sysctl', ['-n', k]).toString().trim();
const facts = {
  recordedAt: new Date().toISOString(),
  version: VERSION, port: PORT, shellPath: SHELL_PATH, nestCore, node: execFileSync('node', ['-v'], { env }).toString().trim(),
  chip: sysctl('machdep.cpu.brand_string'), memBytes: Number(sysctl('hw.memsize')), macos: execFileSync('sw_vers', ['-productVersion']).toString().trim(),
  offCameraSetupSeconds: scaffoldSeconds, npmInstallSeconds: installSeconds, rawDuration: events.at(-1)[0], demoDuration: edited.at(-1)[0],
  startupLines, session,
};
fs.writeFileSync(path.join(WORK, 'session.json'), JSON.stringify(facts, null, 2) + '\n');
console.log(JSON.stringify({ ...facts, session: session.map((s) => `${s.exit} ${s.text}`) }, null, 2));
