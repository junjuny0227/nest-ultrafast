#!/usr/bin/env node
// render.mjs -- turns the recorded demo (scripts/demo/record.mjs) into docs/assets/demo.{gif,mp4}.
//
// Re-run (from the repo root, after record.mjs):
//   node scripts/demo/render.mjs --work ~/tmp/nu-demo [--out docs/assets]
// Needs ffmpeg (with libx264) and rsvg-convert on PATH; nothing else.
//
// It replays <work>/demo.cast through a small terminal emulator (cursor moves, line wrap, scrolling,
// SGR colours: what the recorded bytes use), samples the screen at FPS frames per second, writes one SVG
// per distinct screen (dark theme, Menlo), rasterises them with rsvg-convert at 2x and hands the frames
// as a constant-rate sequence (real timing) to ffmpeg: a palette GIF scaled to GIF_WIDTH px and an H.264 yuv420p MP4 at
// full 2x size. It also copies the cast and the session facts next to them (demo.cast, demo.json; plus
// demo.raw.cast when record.mjs compressed the npm install, so the uncut capture stays reviewable).
// The emulator only draws what the cast contains; it never adds or changes text.
import { spawn, spawnSync } from 'node:child_process';
import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const opts = {};
for (let i = 2; i < process.argv.length; i += 2) opts[process.argv[i].replace(/^--/, '')] = process.argv[i + 1];
const here = path.dirname(fileURLToPath(import.meta.url));
const WORK = path.resolve(opts.work ?? '.');
const OUT = path.resolve(opts.out ?? path.join(here, '..', '..', 'docs', 'assets'));
const FPS = 25;
const GIF_WIDTH = 960;
const SCALE = 2;

const lines = fs.readFileSync(path.join(WORK, 'demo.cast'), 'utf8').trim().split('\n');
const header = JSON.parse(lines[0]);
const events = lines.slice(1).map((l) => JSON.parse(l)).filter((e) => e[1] === 'o');
const COLS = header.width;
const ROWS = header.height;
const duration = events.at(-1)[0];

// ---- theme / geometry (1x units) --------------------------------------------------------------------
const FONT = 18;
const CW = FONT * 0.6021; // Menlo advance width
const LH = 23;
const BAR = 34;
const PAD_X = Math.round((GIF_WIDTH - COLS * CW) / 2);
const PAD_TOP = 12;
const W = GIF_WIDTH;
const H = BAR + PAD_TOP + ROWS * LH + 14;
const BG = '#0d1117';
const FG = '#c9d1d9';
const PALETTE = ['#484f58', '#ff7b72', '#3fb950', '#d29922', '#58a6ff', '#bc8cff', '#39c5cf', '#b1bac4',
  '#6e7681', '#ffa198', '#56d364', '#e3b341', '#79c0ff', '#d2a8ff', '#56d4dd', '#ffffff'];

function color256(n) {
  if (n < 16) return PALETTE[n];
  if (n < 232) {
    const v = [0, 95, 135, 175, 215, 255];
    const i = n - 16;
    return `rgb(${v[Math.floor(i / 36)]},${v[Math.floor(i / 6) % 6]},${v[i % 6]})`;
  }
  const g = 8 + (n - 232) * 10;
  return `rgb(${g},${g},${g})`;
}

// ---- terminal emulator ------------------------------------------------------------------------------
class Term {
  constructor() {
    this.grid = Array.from({ length: ROWS }, () => this.blank());
    this.x = 0; this.y = 0; this.wrap = false;
    this.style = { fg: null, bold: false, dim: false, italic: false };
    this.pending = '';
  }
  blank() { return Array.from({ length: COLS }, () => ({ ch: ' ', st: null })); }
  newline() {
    this.y++;
    if (this.y >= ROWS) { this.grid.shift(); this.grid.push(this.blank()); this.y = ROWS - 1; }
  }
  sgr(params) {
    const p = params.length ? params.split(';').map(Number) : [0];
    for (let i = 0; i < p.length; i++) {
      const c = p[i];
      if (c === 0) this.style = { fg: null, bold: false, dim: false, italic: false };
      else if (c === 1) this.style = { ...this.style, bold: true };
      else if (c === 2) this.style = { ...this.style, dim: true };
      else if (c === 3) this.style = { ...this.style, italic: true };
      else if (c === 22) this.style = { ...this.style, bold: false, dim: false };
      else if (c === 23) this.style = { ...this.style, italic: false };
      else if (c >= 30 && c <= 37) this.style = { ...this.style, fg: PALETTE[c - 30] };
      else if (c >= 90 && c <= 97) this.style = { ...this.style, fg: PALETTE[c - 82] };
      else if (c === 39) this.style = { ...this.style, fg: null };
      else if (c === 38 && p[i + 1] === 5) { this.style = { ...this.style, fg: color256(p[i + 2]) }; i += 2; }
      else if (c === 38 && p[i + 1] === 2) { this.style = { ...this.style, fg: `rgb(${p[i + 2]},${p[i + 3]},${p[i + 4]})` }; i += 4; }
    }
  }
  write(s) {
    s = this.pending + s;
    this.pending = '';
    for (let i = 0; i < s.length; i++) {
      const ch = s[i];
      if (ch === '\x1b') {
        const m = /^\x1b\[([0-9;?]*)([@-~])/.exec(s.slice(i));
        if (!m) {
          if (s.length - i < 16) { this.pending = s.slice(i); return; }
          i += 1; continue; // other two-byte escapes
        }
        i += m[0].length - 1;
        const [, params, fin] = m;
        const n = Number(params) || 1;
        if (fin === 'm') this.sgr(params);
        else if (fin === 'K') {
          const row = this.grid[this.y];
          const [a, b] = params === '1' ? [0, this.x + 1] : params === '2' ? [0, COLS] : [this.x, COLS];
          for (let c = a; c < b; c++) row[c] = { ch: ' ', st: null };
        } else if (fin === 'G') { this.x = Math.min(COLS - 1, n - 1); this.wrap = false; }
        else if (fin === 'C') { this.x = Math.min(COLS - 1, this.x + n); this.wrap = false; }
        else if (fin === 'D') { this.x = Math.max(0, this.x - n); this.wrap = false; }
        else if (fin === 'A') this.y = Math.max(0, this.y - n);
        continue;
      }
      if (ch === '\r') { this.x = 0; this.wrap = false; continue; }
      if (ch === '\n') { this.newline(); this.wrap = false; continue; }
      if (ch === '\b') { this.x = Math.max(0, this.x - 1); this.wrap = false; continue; }
      if (ch === '\t') { this.x = Math.min(COLS - 1, (Math.floor(this.x / 8) + 1) * 8); continue; }
      if (ch < ' ') continue;
      if (this.wrap) { this.x = 0; this.newline(); this.wrap = false; }
      this.grid[this.y][this.x] = { ch, st: this.style };
      if (this.x === COLS - 1) this.wrap = true;
      else this.x++;
    }
  }
}

// ---- SVG --------------------------------------------------------------------------------------------
const esc = (s) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
function svg(term) {
  const out = [];
  out.push(`<svg xmlns="http://www.w3.org/2000/svg" width="${W * SCALE}" height="${H * SCALE}" viewBox="0 0 ${W} ${H}">`);
  out.push(`<rect width="${W}" height="${H}" fill="${BG}"/>`);
  out.push(`<rect width="${W}" height="${BAR}" fill="#161b22"/><rect y="${BAR - 1}" width="${W}" height="1" fill="#30363d"/>`);
  ['#ff5f57', '#febc2e', '#28c840'].forEach((c, i) => out.push(`<circle cx="${20 + i * 20}" cy="${BAR / 2}" r="6" fill="${c}"/>`));
  out.push(`<text x="${W / 2}" y="${BAR / 2 + 5}" text-anchor="middle" font-family="Menlo" font-size="13" fill="#8b949e">bash — nest-ultrafast demo</text>`);
  out.push(`<g font-family="Menlo" font-size="${FONT}" xml:space="preserve">`);
  term.grid.forEach((row, r) => {
    const baseline = BAR + PAD_TOP + r * LH + 17;
    let c = 0;
    while (c < COLS) {
      const st = row[c].st;
      let text = '';
      const start = c;
      while (c < COLS && row[c].st === st) { text += row[c].ch; c++; }
      if (!text.trim()) continue;
      const lead = text.length - text.trimStart().length;
      const fill = st?.fg ?? FG;
      const attrs = [
        `x="${(PAD_X + (start + lead) * CW).toFixed(2)}"`, `y="${baseline}"`, `fill="${fill}"`,
        st?.bold ? 'font-weight="bold"' : '', st?.italic ? 'font-style="italic"' : '', st?.dim ? 'opacity="0.6"' : '',
      ].filter(Boolean).join(' ');
      out.push(`<text ${attrs}>${esc(text.trimStart().trimEnd())}</text>`);
    }
  });
  out.push('</g>');
  const cx = PAD_X + Math.min(term.x, COLS - 1) * CW;
  const cy = BAR + PAD_TOP + term.y * LH + 2;
  out.push(`<rect x="${cx.toFixed(2)}" y="${cy}" width="${CW.toFixed(2)}" height="${LH - 3}" fill="${FG}" opacity="0.75"/>`);
  out.push('</svg>');
  return out.join('\n');
}

// ---- frames -----------------------------------------------------------------------------------------
const frameDir = path.join(WORK, 'frames');
fs.rmSync(frameDir, { recursive: true, force: true });
fs.mkdirSync(frameDir, { recursive: true });
const term = new Term();
const frames = []; // { file, start }
const sequence = []; // one entry per FPS tick: the distinct frame shown then
let next = 0;
let last = null;
for (let k = 0; k <= Math.ceil(duration * FPS); k++) {
  const t = k / FPS;
  while (next < events.length && events[next][0] <= t) term.write(events[next++][2]);
  const s = svg(term);
  const hash = crypto.createHash('sha1').update(s).digest('hex');
  if (hash !== last) {
    last = hash;
    const file = path.join(frameDir, `f${String(frames.length).padStart(4, '0')}`);
    fs.writeFileSync(`${file}.svg`, s);
    frames.push({ file, start: t });
  }
  sequence.push(frames.at(-1).file);
}
for (let k = 0; k < FPS / 2; k++) sequence.push(frames.at(-1).file); // hold the last screen 0.5 s more

async function pool(items, n, fn) {
  let i = 0;
  await Promise.all(Array.from({ length: n }, async () => { while (i < items.length) await fn(items[i++]); }));
}
await pool(frames, 8, (f) => new Promise((resolve, reject) => {
  const p = spawn('rsvg-convert', ['-o', `${f.file}.png`, `${f.file}.svg`], { stdio: 'inherit' });
  p.on('exit', (code) => (code === 0 ? resolve() : reject(new Error(`rsvg-convert ${f.file}: ${code}`))));
}));

// A constant-rate image sequence (hard links to the distinct PNGs), so every frame lasts exactly 1/FPS s.
const seqDir = path.join(frameDir, 'seq');
fs.mkdirSync(seqDir);
sequence.forEach((file, k) => fs.linkSync(`${file}.png`, path.join(seqDir, `${String(k).padStart(5, '0')}.png`)));

function ffmpeg(args) {
  const input = ['-framerate', String(FPS), '-i', path.join(seqDir, '%05d.png')];
  const r = spawnSync('ffmpeg', ['-hide_banner', '-loglevel', 'error', '-y', ...input, ...args], { stdio: 'inherit' });
  if (r.status !== 0) throw new Error(`ffmpeg failed (${r.status})`);
}
fs.mkdirSync(OUT, { recursive: true });
const gif = path.join(OUT, 'demo.gif');
const mp4 = path.join(OUT, 'demo.mp4');
ffmpeg(['-vf', `fps=${FPS},scale=${GIF_WIDTH}:-1:flags=lanczos,split[a][b];[a]palettegen=max_colors=96:stats_mode=full[p];[b][p]paletteuse=dither=none:diff_mode=rectangle`,
  '-loop', '0', gif]);
ffmpeg(['-vf', 'format=yuv420p', '-r', '30', '-c:v', 'libx264', '-preset', 'slow', '-crf', '20', '-movflags', '+faststart', mp4]);

fs.copyFileSync(path.join(WORK, 'demo.cast'), path.join(OUT, 'demo.cast'));
fs.copyFileSync(path.join(WORK, 'session.json'), path.join(OUT, 'demo.json'));
const raw = fs.readFileSync(path.join(WORK, 'raw.cast'), 'utf8');
if (raw !== fs.readFileSync(path.join(WORK, 'demo.cast'), 'utf8')) fs.writeFileSync(path.join(OUT, 'demo.raw.cast'), raw);

const size = (f) => `${(fs.statSync(f).size / 1048576).toFixed(2)} MiB`;
console.log(`frames: ${frames.length} distinct (${frameDir})`);
console.log(`duration: ${(sequence.length / FPS).toFixed(1)} s (${sequence.length} ticks at ${FPS} fps)`);
console.log(`${gif}: ${size(gif)}`);
console.log(`${mp4}: ${size(mp4)}`);
