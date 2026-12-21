// The Node oracle of tests/cron.rs: cron 4.4.0's CronTime (and the luxon it loads) run on
// generated inputs. `node oracle.mjs <mode>`, JSON in on stdin (where the mode takes any),
// JSON out on stdout. Modes:
//   cases   generated (expression, zone, start) cases: the parse result or error, and the
//           next fire instants chained from the start (sendAt, then getNextDateFrom) with
//           luxon's clock (Settings.now) at the start; run in worker threads
//   zones   { names, instants }: cron's verdict on each `timeZone` name, and luxon's
//           IANAZone offsets of names at the given instants
//   system  { exprs, starts }: next fire instants with no zone (the process zone, TZ)
// cron is looked up in the repository's node_modules, else in the cached sample
// 27-scheduling; without cron 4.4.0 + luxon 3.7.x the output is { "skip": <why> }.
import fs from 'node:fs';
import path from 'node:path';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';
import os from 'node:os';
import { Worker, isMainThread, parentPort, workerData } from 'node:worker_threads';

const repo = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../../../..');
const candidates = [
  path.join(repo, 'node_modules/cron/package.json'),
  path.join(repo, 'corpus/.cache/nest/sample/27-scheduling/node_modules/cron/package.json'),
];
const found = candidates.find((p) => fs.existsSync(p));
const out = (value) => process.stdout.write(JSON.stringify(value));
if (!found) {
  out({ skip: `cron is not installed (looked in ${candidates.join(', ')})` });
  process.exit(0);
}
const cronPkg = JSON.parse(fs.readFileSync(found, 'utf8'));
const req = createRequire(found);
const luxonPkg = JSON.parse(fs.readFileSync(req.resolve('luxon/package.json'), 'utf8'));
if (cronPkg.version !== '4.4.0' || !luxonPkg.version.startsWith('3.7.')) {
  out({ skip: `cron ${cronPkg.version} with luxon ${luxonPkg.version} at ${found}, not cron 4.4.0 with luxon 3.7.x` });
  process.exit(0);
}
const { CronTime } = req('./dist/time.js');
const { Settings, IANAZone } = req('luxon');
const realNow = Settings.now;

const mode = isMainThread ? process.argv[2] : 'slice';
const input = mode === 'cases' || mode === 'slice' ? null : JSON.parse(fs.readFileSync(0, 'utf8'));

// mulberry32: the same cases on every run.
let seed = 0x5eed2026;
const rand = () => {
  seed |= 0;
  seed = (seed + 0x6d2b79f5) | 0;
  let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
  t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
  return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
};
const int = (n) => Math.floor(rand() * n);
const pick = (xs) => xs[int(xs.length)];

/** The keys of the six parsed fields as hex bit sets. */
const sets = (ct) =>
  ['second', 'minute', 'hour', 'dayOfMonth', 'month', 'dayOfWeek'].map((unit) =>
    Object.keys(ct[unit]).reduce((m, k) => m | (1n << BigInt(k)), 0n).toString(16),
  );

const CHAIN = 3;
/**
 * One case: [constructor error] | [null, sets, dates] | [null, sets, sendAt error]; a date
 * is null where cron throws (no date in 8 years, an invalid date).
 */
function run(expr, zone, now) {
  Settings.now = () => now;
  try {
    let ct;
    try {
      ct = zone.offset !== undefined ? new CronTime(expr, null, Number(zone.offset)) : new CronTime(expr, zone.name);
    } catch (e) {
      return [e.message];
    }
    const dates = [];
    let d;
    try {
      d = ct.sendAt();
    } catch (e) {
      if (e.message === 'ERROR: You specified an invalid UTC offset.') return [null, sets(ct), e.message];
      return [null, sets(ct), [null]];
    }
    dates.push(d.toMillis());
    for (let i = 1; i < CHAIN; i++) {
      try {
        d = ct.getNextDateFrom(d);
        dates.push(d.toMillis());
      } catch {
        dates.push(null);
        break;
      }
    }
    return [null, sets(ct), dates];
  } finally {
    Settings.now = realNow;
  }
}

/** Transition instants of a zone between two years (luxon's offsets, to the second). */
function transitions(name, fromYear, toYear) {
  const zone = IANAZone.create(name);
  const result = [];
  const step = 3 * 3600 * 1000;
  const end = Date.UTC(toYear + 1, 0, 1);
  let t = Date.UTC(fromYear, 0, 1);
  let o = zone.offset(t);
  for (; t < end; t += step) {
    const o2 = zone.offset(t + step);
    if (o2 !== o) {
      let lo = t;
      let hi = t + step;
      while (hi - lo > 1000) {
        const mid = lo + Math.floor((hi - lo) / 2000) * 1000;
        if (zone.offset(mid) === o) lo = mid;
        else hi = mid;
      }
      result.push(hi);
      o = o2;
    }
  }
  return result;
}

// @nestjs/schedule 12.0.4's CronExpression values.
const CRON_EXPRESSION = ['* * * * * *', '*/1 * * * *', '*/10 * * * * *', '*/30 * * * * *', '*/5 * * * * *', '0 */10 * * * *', '0 */2 * * *', '0 */30 * * * *', '0 */30 10-19 * * *', '0 */30 9-17 * * *', '0 */30 9-18 * * *', '0 */5 * * * *', '0 0 * * *', '0 0 * * 0', '0 0 * * 1-5', '0 0 * * 6,0', '0 0 01 * * 1-5', '0 0 02 * * 1-5', '0 0 03 * * 1-5', '0 0 04 * * 1-5', '0 0 05 * * 1-5', '0 0 06 * * 1-5', '0 0 07 * * 1-5', '0 0 08 * * 1-5', '0 0 09 * * 1-5', '0 0 1 * *', '0 0 1 */2 *', '0 0 1 */3 *', '0 0 1 */6 *', '0 0 1 1 *', '0 0 10 * * 1-5', '0 0 11 * * 1-5', '0 0 12 * * 1-5', '0 0 13 * * 1-5', '0 0 14 * * 1-5', '0 0 15 * * 1-5', '0 0 16 * * 1-5', '0 0 17 * * 1-5', '0 0 18 * * 1-5', '0 0 19 * * 1-5', '0 0 20 * * 1-5', '0 0 21 * * 1-5', '0 0 22 * * 1-5', '0 0 23 * * 1-5', '0 0-23/1 * * *', '0 0-23/10 * * *', '0 0-23/11 * * *', '0 0-23/12 * * *', '0 0-23/2 * * *', '0 0-23/3 * * *', '0 0-23/4 * * *', '0 0-23/5 * * *', '0 0-23/6 * * *', '0 0-23/7 * * *', '0 0-23/8 * * *', '0 0-23/9 * * *', '0 01 * * *', '0 02 * * *', '0 03 * * *', '0 04 * * *', '0 05 * * *', '0 06 * * *', '0 07 * * *', '0 08 * * *', '0 09 * * *', '0 1-23/2 * * *', '0 10 * * *', '0 11 * * *', '0 12 * * *', '0 12 1 * *', '0 13 * * *', '0 14 * * *', '0 15 * * *', '0 16 * * *', '0 17 * * *', '0 18 * * *', '0 19 * * *', '0 20 * * *', '0 21 * * *', '0 22 * * *', '0 23 * * *', '0 30 09 * * 1-5', '0 30 11 * * 1-5'];
// @Cron literals of the real-app corpus and sample 27 (static scan), plus cron's presets.
const CORPUS = ['45 * * * * *', '0 */15 * * * *', '0 4 * * *', '* * * * *', '17 * * * *', '*/5 * * * *', '*/30 * * * *', '*/10 * * * *', '41 * * * *', '30 3 * * *', '25 3 * * *', '0 3 * * *', '50 4 * * *', '47 3 * * *', '47 * * * *', '40 6 * * *', '40 4 * * *', '40 3 * * *', '35 5 * * *', '35 * * * *', '30 4 * * *', '30 2 * * *', '30 10 * * *', '30 02 * * 0', '30 * * * *', '27 * * * *', '20 6 * * *', '20 * * * *', '15 3 * * *', '15 * * * *', '10 5 * * *', '10 0 * * *', '0 9 1,2 * *', '0 8-20 1 * *', '0 8 * * *', '0 6 * * *', '0 2 * * *', '0 16,18 * * 5', '0 10 * * *', '0 03 1 * *', '0 03 * * 0', '0 02 1 * *', '0 02 * * 0', '0 * * * * *', '0 * * * *', '0 0 0 * * *', '@daily', '@hourly', '@weekly', '@monthly', '@yearly', '@weekdays', '@weekends', '@minutely', '@secondly'];
// Wall-clock times DST changes skip or repeat, in whole, half and quarter hours.
const DST = ['0 * * * * *', '0 */15 * * * *', '0 0,30 * * * *', '0 30 * * * *', '0 15,45 * * * *', '0 45 * * * *', '0 45 2 * * *', '0 30 1 * * *', '0 30 2 * * *', '0 0 2 * * *', '0 0 3 * * *', '0 0 1 * * *', '0 0 0 * * *', '30 59 1 * * *', '0 59 23 * * *', '0 0 1 * * 0', '0 30 2 * * 0', '0 0 0 1 * *', '0 0 * * * *', '0 0 0-23/2 * * *', '0 15 0,1,2,3 * * *', '0 0 23 * * *', '0 30 0 * * *', '15 15 2 * * *'];

const RANGES = { second: [0, 59], minute: [0, 59], hour: [0, 23], dom: [1, 31], month: [1, 12], dow: [0, 7] };
function randomField(unit) {
  const [lo, hi] = RANGES[unit];
  const n = () => lo + int(hi - lo + 1);
  const part = () => {
    switch (int(7)) {
      case 0: return '*';
      case 1: return `*/${1 + int(hi)}`;
      case 2: { const a = n(); const b = n(); return `${Math.min(a, b)}-${Math.max(a, b)}`; }
      case 3: { const a = n(); const b = n(); return `${Math.min(a, b)}-${Math.max(a, b)}/${1 + int(hi)}`; }
      case 4: return `${n()}/${1 + int(hi)}`;
      default: return String(n());
    }
  };
  const parts = 1 + (rand() < 0.3 ? int(3) : 0);
  return Array.from({ length: parts }, part).join(',');
}
function randomValid() {
  const f = ['second', 'minute', 'hour', 'dom', 'month', 'dow'].map((u) => (rand() < 0.4 ? '*' : randomField(u)));
  if (rand() < 0.15) f[4] = pick(['jan', 'feb-apr', 'JUN,dec', 'mar/2']);
  if (rand() < 0.15) f[5] = pick(['mon-fri', 'SUN', 'sat,sun', 'tue/2']);
  return rand() < 0.3 ? f.slice(1).join(' ') : f.join(' ');
}
const FUZZ_TOKENS = ['*', '*/', '/', '-', ',', '0', '1', '5', '7', '07', '12', '23', '24', '29', '30', '31', '32', '59', '60', '61', '99', '00', '1000', '99999999999999999999', '1e3', 'jan', 'JAN', 'Jan', 'mon', 'sun', 'fri', 'sat', 'dec', 'monday', 'xyz', 'j', 'ab', 'L', '#', '?', '.', '@', '@daily', '\u0130', '\u212a', '\u017f', '\u00e9', '\u0663', '+', '**', '1-', '-1', '5/0', '0/0', '2-1', '3-3', '1-7', '0-7', '7', '6-7'];
const SPACES = [' ', ' ', ' ', '  ', '\t', '\n', '\u00a0', '\u3000', '\u2028', '\ufeff', '\u180e', '\u200b', '\u2003', '\v'];
/** A token spliced into a valid field: out of range, a bad step or range, junk. */
function mutate(field) {
  const token = pick(FUZZ_TOKENS);
  switch (int(5)) {
    case 0: return token;
    case 1: return `${field},${token}`;
    case 2: { const at = int(field.length + 1); return field.slice(0, at) + token + field.slice(at); }
    case 3: return field.replace(/\d+/, pick(['60', '61', '24', '32', '13', '8', '0', '99999999999999999999', '00']));
    default: return `${field}/${pick(['0', '00', '1', '7', '60', '99999999999999999999'])}`;
  }
}
function randomFuzz() {
  if (rand() < 0.05) return pick(['@daily', '@DAILY', ' @daily', '@annually', '@weekdays ', '', ' ', '\t', '@Hourly', '@secondly', '@yearly', 'MON', 'Jan * * * *']);
  if (rand() < 0.6) {
    const f = randomValid().split(' ');
    for (let k = 1 + int(2); k > 0; k--) {
      const j = int(f.length);
      f[j] = mutate(f[j]);
    }
    return f.map((x, i) => (i ? pick(SPACES) : '') + x).join('');
  }
  const fields = int(9);
  const parts = [];
  for (let i = 0; i < fields; i++) {
    let field = '';
    const len = 1 + int(4);
    for (let j = 0; j < len; j++) field += rand() < 0.5 ? randomField(pick(['second', 'hour', 'dom', 'month', 'dow'])) : pick(FUZZ_TOKENS);
    parts.push(field);
  }
  let s = parts.map((f, i) => (i ? pick(SPACES) : '') + f).join('');
  if (rand() < 0.1) s = pick(SPACES) + s + pick(SPACES);
  return s;
}

// Zones with DST, odd offsets or odd transitions (30/45-minute DST, midnight changes, a
// skipped day, negative DST, two-hour DST), then other spellings, then invalid names.
const NAMED = ['Europe/London', 'America/New_York', 'America/Sao_Paulo', 'Australia/Lord_Howe', 'Pacific/Chatham', 'Asia/Kolkata', 'Asia/Seoul', 'UTC', 'Europe/Paris', 'Antarctica/Troll', 'America/Havana', 'America/Santiago', 'Africa/Casablanca', 'Europe/Dublin', 'America/St_Johns', 'Asia/Tehran', 'Australia/Adelaide', 'Pacific/Apia', 'Asia/Kathmandu', 'Pacific/Kiritimati', 'America/Scoresbysund', 'Asia/Gaza', 'Etc/GMT+12'];
const VARIANTS = ['europe/london', 'AMERICA/NEW_YORK', 'US/Eastern', 'Asia/Calcutta', 'utc', 'GMT', 'UTC+5', 'utc-03:30', 'UTC+14', 'Etc/UTC', 'UTC-0:30', 'utc+9'];
const INVALID = ['Mars/Olympus', 'Factory', '', 'Asia/Seoul ', 'Etc/Unknown', 'PST', '+09:00', 'utc+100', 'UTC+5:3'];
const OFFSETS = ['0', '-0', '30', '-30', '330', '-210', '345', '840', '-720', '1440', '5999', '-5999', '90.5', '6000', '-6000', 'NaN', 'Infinity', '0.5'];

if (mode === 'cases') {
  const exprs = [];
  const exprIndex = new Map();
  const ix = (e) => {
    if (!exprIndex.has(e)) {
      exprIndex.set(e, exprs.length);
      exprs.push(e);
    }
    return exprIndex.get(e);
  };
  const zones = [...NAMED.map((name) => ({ name })), ...VARIANTS.map((name) => ({ name })), ...INVALID.map((name) => ({ name })), ...OFFSETS.map((offset) => ({ offset }))];
  const pool = [...CRON_EXPRESSION, ...CORPUS, ...DST];
  for (let i = 0; i < 300; i++) pool.push(randomValid());
  const inputs = [];
  const kinds = {};
  const add = (kind, expr, zi, now) => {
    kinds[kind] = (kinds[kind] ?? 0) + 1;
    inputs.push([ix(expr), zi, now]);
  };
  // DST windows, 2015-2036, of every named zone with transitions.
  NAMED.forEach((name, zi) => {
    for (const t of transitions(name, 2015, 2036)) {
      const starts = [t - 1000, t, t + 999, t + int(6 * 3600e3) - 3 * 3600e3, t - int(40) * 86400e3 - int(86400e3)];
      for (const now of starts) {
        for (const e of DST) add('dst', e, zi, now);
        for (let k = 0; k < 2; k++) add('dst', pick(pool), zi, now);
      }
    }
  });
  // Random starts 2000-2090 in every zone and offset.
  zones.forEach((_, zi) => {
    for (let k = 0; k < 60; k++) {
      const now = Date.UTC(2000, 0, 1) + Math.floor(rand() * 90 * 365.25 * 86400e3);
      for (let j = 0; j < 8; j++) add('random', pick(pool), zi, now);
    }
  });
  // Every corpus and CronExpression expression in every named zone and spelling.
  for (const e of [...CRON_EXPRESSION, ...CORPUS]) {
    for (let zi = 0; zi < NAMED.length + VARIANTS.length; zi++) {
      add('corpus', e, zi, Date.UTC(2026, 11, 21) + int(400 * 86400e3));
    }
  }
  // The 8-year bound: Feb 29 around 2096-2104 (2100 is not a leap year).
  for (let k = 0; k < 400; k++) {
    const now = Date.UTC(2096, 1, 27) + int(4 * 86400e3);
    add('bound', pick(['0 0 0 29 2 *', '0 30 12 29 2 *', '* * * 29 2 *', '59 59 23 29 2 *']), int(NAMED.length), now);
  }
  // Parse fuzz: valid and invalid expressions.
  for (let k = 0; k < 40000; k++) {
    add('fuzz', randomFuzz(), int(NAMED.length + VARIANTS.length), Date.UTC(2020, 0, 1) + int(15 * 365 * 86400e3));
  }
  // Run them in worker threads (each loads its own cron and luxon), in order.
  const workers = Math.max(1, Math.min(8, os.availableParallelism() - 1));
  const size = Math.ceil(inputs.length / workers);
  const slices = await Promise.all(
    Array.from({ length: workers }, (_, i) =>
      new Promise((resolve, reject) => {
        const worker = new Worker(new URL(import.meta.url), { workerData: { exprs, zones, inputs: inputs.slice(i * size, (i + 1) * size) } });
        worker.once('message', resolve);
        worker.once('error', reject);
      }),
    ),
  );
  const cases = slices.flat();
  out({ node: process.version, tz: process.versions.tz, cron: cronPkg.version, luxon: luxonPkg.version, chain: CHAIN, kinds, exprs, zones, cases });
} else if (mode === 'slice') {
  const { exprs, zones, inputs } = workerData;
  parentPort.postMessage(inputs.map(([e, zi, now]) => [e, zi, now, ...run(exprs[e], zones[zi], now)]));
} else if (mode === 'zones') {
  const verdicts = input.names.map((name) => {
    try {
      new CronTime('* * * * * *', name);
      return null;
    } catch (e) {
      return e.message;
    }
  });
  const offsets = Object.fromEntries(
    Object.entries(input.instants).map(([name, instants]) => {
      const zone = IANAZone.create(name);
      return [name, instants.map((t) => zone.offset(t))];
    }),
  );
  out({ node: process.version, tz: process.versions.tz, verdicts, offsets });
} else if (mode === 'system') {
  const results = [];
  for (const expr of input.exprs) {
    for (const now of input.starts) {
      Settings.now = () => now;
      try {
        results.push(new CronTime(expr).sendAt().toMillis());
      } catch (e) {
        results.push(e.message);
      } finally {
        Settings.now = realNow;
      }
    }
  }
  out({ node: process.version, zone: Intl.DateTimeFormat().resolvedOptions().timeZone, results });
} else {
  throw new Error(`unknown mode ${mode}`);
}
