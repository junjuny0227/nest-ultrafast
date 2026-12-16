// The database of difftest apps that need one.
//
// An app declares it in `difftest/cases/<app>.db.json`:
//
//   {
//     "seed": "db/seed.sql",           // SQL run once into the app's template database
//                                      // (path relative to the app's directory)
//     "env": { "DATABASE_URL": "postgres://{user}:{password}@{host}:{port}/{database}" }
//                                      // variables each server starts with; {user},
//                                      // {password}, {host}, {port} and {database} name
//                                      // that server's own database behind its proxy
//     "masks": ["note.updatedAt"]      // optional: timestamp columns the cases set to the
//                                      // server's clock (`DEFAULT now()`, `CURRENT_TIMESTAMP`)
//                                      // or the client's; the table dump shows their values
//                                      // within a day of the dump as `<now>` (other values
//                                      // as they are)
//     "generated": { "post.id": "cuid" }  // optional: text columns holding identifiers the
//                                      // client generates at random (Prisma's
//                                      // `@default(cuid())` / `uuid()`): the dump shows a
//                                      // value of exactly that format as its mask (below),
//                                      // any other value as it is
//     "logMasks": ["cuid", "uuid", "now"] // optional: the same masks in the statement log
//                                      // (`now`: a `YYYY-MM-DD HH:MM:SS[.fff]` timestamp
//                                      // within a day of the check)
//   }
//
// Masks keep what is not random: a cuid (v1, 25 characters) reads `<cuid NNNN HH>` with
// its per-process counter and the host part of its fingerprint (its time, process id
// and random blocks masked); a version 4 UUID reads `<uuid4>`. A value of another
// format is not masked, so a wrong format shows as a difference.
//
// One PostgreSQL server (npm `embedded-postgres`, pinned exactly in the root
// package.json, the same binaries locally and in CI) runs per harness run, started on
// the first app that needs it, in `target/difftest-postgres` with the C locale and the
// server's `TimeZone` set to UTC. Each app gets a template database with its seed
// applied, and the oracle (Nest on Node) and the candidate (the binary) each get a
// fresh copy of it (`CREATE DATABASE ... TEMPLATE ...`). Each server reaches its copy
// through a recording proxy ([`startProxy`]) that writes down every message the client
// sends (startup parameters, simple queries, Parse/Bind/Describe/Execute/Sync, Close,
// Terminate; the password exchange only as `auth`, since SCRAM nonces are random).
// After the cases, both servers stopped, the harness compares
//
//   1. the statement log: each side's messages in the order the server received them,
//      per connection in the order the connections were opened;
//   2. a dump of every table of the `public` schema (its columns with their types,
//      and its rows in the text format, ordered by every column) and every sequence.
//
// Both count as cases of the app (`[db] statement log`, `[db] table dump`).

import fs from 'node:fs';
import net from 'node:net';
import path from 'node:path';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const require = createRequire(path.join(root, 'package.json'));
const USER = 'postgres';
const PASSWORD = 'password';
const HOST = '127.0.0.1';

let server = null;

/** The app's database declaration (`cases/<app>.db.json`), or null. */
export function readDbSpec(casesDir, app) {
  const file = path.join(casesDir, `${app}.db.json`);
  if (!fs.existsSync(file)) return null;
  const spec = JSON.parse(fs.readFileSync(file, 'utf8'));
  for (const key of Object.keys(spec)) {
    if (!['seed', 'env', 'masks', 'generated', 'logMasks'].includes(key)) throw new Error(`${file}: unknown key \`${key}\``);
  }
  for (const kind of Object.values(spec.generated ?? {})) if (!['cuid', 'uuid'].includes(kind)) throw new Error(`${file}: unknown generated format \`${kind}\``);
  for (const kind of spec.logMasks ?? []) if (!['cuid', 'uuid', 'now'].includes(kind)) throw new Error(`${file}: unknown log mask \`${kind}\``);
  return spec;
}

/** The generated identifiers' formats (`cuid`: @bugsnag/cuid v1, `uuid`: version 4). */
const GENERATED = {
  cuid: { regex: /\bc[0-9a-z]{8}([0-9a-z]{4})[0-9a-z]{2}([0-9a-z]{2})[0-9a-z]{8}\b/g, replace: '<cuid $1 $2>', sql: (c) => `CASE WHEN ${c} ~ '^c[0-9a-z]{24}$' THEN '<cuid ' || substr(${c}, 10, 4) || ' ' || substr(${c}, 16, 2) || '>' ELSE ${c} END` },
  uuid: { regex: /\b[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}\b/g, replace: '<uuid4>', sql: (c) => `CASE WHEN ${c} ~ '^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$' THEN '<uuid4>' ELSE ${c} END` },
};

/** A statement log line with the app's `logMasks` applied. */
function maskLine(line, kinds, now) {
  let text = line;
  for (const kind of kinds) {
    if (kind === 'now') {
      text = text.replace(/\b\d{4}-\d{2}-\d{2} \d{2}:\d{2}:\d{2}(\.\d{1,3})?\b/g, (stamp) => (Math.abs(Date.parse(`${stamp.replace(' ', 'T')}Z`) - now) < 86_400_000 ? '<now>' : stamp));
    } else {
      text = text.replace(GENERATED[kind].regex, GENERATED[kind].replace);
    }
  }
  return text;
}

/** Starts the one PostgreSQL server of this run (once). */
async function postgres() {
  if (server) return server;
  const { default: EmbeddedPostgres } = await import(require.resolve('embedded-postgres'));
  const databaseDir = path.join(root, 'target', 'difftest-postgres');
  stopStale(databaseDir);
  fs.rmSync(databaseDir, { recursive: true, force: true });
  fs.mkdirSync(path.dirname(databaseDir), { recursive: true });
  const port = await freePort();
  const log = [];
  const pg = new EmbeddedPostgres({
    databaseDir,
    user: USER,
    password: PASSWORD,
    port,
    persistent: true,
    autoRehydrateSymlinks: true,
    initdbFlags: ['--locale=C', '--encoding=UTF8', '--lc-messages=C'],
    postgresFlags: ['-c', 'TimeZone=UTC', '-c', 'fsync=off', '-c', `listen_addresses=${HOST}`],
    onLog: (message) => log.push(String(message)),
    onError: (message) => log.push(String(message)),
  });
  try {
    await pg.initialise();
    await pg.start();
  } catch (error) {
    throw new Error(`embedded PostgreSQL did not start: ${error.message}\n${log.join('')}`);
  }
  server = { pg, port, databaseDir };
  return server;
}

/** `pg_ctl stop` of a server a crashed run left in `dir`. */
function stopStale(dir) {
  if (!fs.existsSync(path.join(dir, 'postmaster.pid'))) return;
  const pid = Number(fs.readFileSync(path.join(dir, 'postmaster.pid'), 'utf8').split('\n')[0]);
  try {
    process.kill(pid, 'SIGINT');
  } catch {
    return;
  }
  const deadline = Date.now() + 10_000;
  while (Date.now() < deadline) {
    try {
      process.kill(pid, 0);
    } catch {
      return;
    }
    Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 50);
  }
}

/** Stops the server, if this run started one. */
export async function stopPostgres() {
  if (!server) return;
  const { pg, databaseDir } = server;
  server = null;
  await pg.stop();
  fs.rmSync(databaseDir, { recursive: true, force: true });
}

async function admin(database = 'postgres') {
  const { Client } = require('pg');
  const client = new Client({ host: HOST, port: server.port, user: USER, password: PASSWORD, database });
  await client.connect();
  return client;
}

const ident = (name) => `"${name.replaceAll('"', '""')}"`;

/**
 * The databases of one app run: the template (seeded), a copy for each side, and a
 * recording proxy in front of each copy. `{ oracle, candidate, check, close }`, where a
 * side is `{ env, proxy }` and `check()` compares the two after the servers stopped.
 */
export async function prepare(app, appDir, spec) {
  const { port } = await postgres();
  const base = app.replace(/[^a-z0-9]/g, '_');
  const template = `${base}_template`;
  const sides = { oracle: `${base}_oracle`, candidate: `${base}_candidate` };
  const client = await admin();
  try {
    for (const name of [template, ...Object.values(sides)]) await client.query(`DROP DATABASE IF EXISTS ${ident(name)}`);
    await client.query(`CREATE DATABASE ${ident(template)}`);
  } finally {
    await client.end();
  }
  if (spec.seed) {
    const seeding = await admin(template);
    try {
      await seeding.query(fs.readFileSync(path.join(appDir, spec.seed), 'utf8'));
    } finally {
      await seeding.end();
    }
  }
  const copying = await admin();
  try {
    for (const name of Object.values(sides)) await copying.query(`CREATE DATABASE ${ident(name)} TEMPLATE ${ident(template)}`);
  } finally {
    await copying.end();
  }
  const side = async (database) => {
    const proxy = await startProxy(port);
    const values = { user: USER, password: PASSWORD, host: HOST, port: String(proxy.port), database };
    const env = Object.fromEntries(Object.entries(spec.env ?? {}).map(([k, v]) => [k, v.replace(/\{(\w+)\}/g, (all, key) => values[key] ?? all)]));
    return { env, proxy, database };
  };
  const oracle = await side(sides.oracle);
  const candidate = await side(sides.candidate);
  return {
    oracle,
    candidate,
    async check() {
      await Promise.all([oracle.proxy.close(), candidate.proxy.close()]);
      // Each side's own database name stands for `{database}` (the startup message names it).
      const now = Date.now();
      const named = (side) => side.proxy.log.map((line) => maskLine(line.replaceAll(JSON.stringify(side.database), '"{database}"'), spec.logMasks ?? [], now));
      const log = compareLines(named(oracle), named(candidate));
      const [e, a] = [await dump(oracle.database, spec.masks, spec.generated), await dump(candidate.database, spec.masks, spec.generated)];
      const tables = compareLines(e, a);
      return [
        { name: '[db] statement log', differences: log },
        { name: '[db] table dump', differences: tables },
      ];
    },
    async close() {
      await Promise.all([oracle.proxy.close(), candidate.proxy.close()]);
    },
  };
}

/** The first difference of two line lists, with some context, or none. */
function compareLines(expected, actual) {
  const n = Math.max(expected.length, actual.length);
  for (let i = 0; i < n; i++) {
    if (expected[i] !== actual[i]) {
      const show = (line) => (line === undefined ? '(end)' : JSON.stringify(line));
      return [`line ${i + 1}: nest ${show(expected[i])}`, `${' '.repeat(String(i + 1).length + 5)} nest-ultrafast ${show(actual[i])}`, `(${expected.length} lines from nest, ${actual.length} from nest-ultrafast)`];
    }
  }
  return [];
}

/**
 * Every table of `public` (columns, then rows as text ordered by every column) and every
 * sequence; `masks` (`table.column`) name timestamp columns whose values set from the
 * server's clock read `<now>`.
 */
export async function dump(database, masks = [], generated = {}) {
  const client = await admin(database);
  try {
    const lines = [];
    const tables = await client.query("SELECT table_name FROM information_schema.tables WHERE table_schema = 'public' AND table_type = 'BASE TABLE' ORDER BY table_name");
    for (const { table_name: table } of tables.rows) {
      const columns = await client.query(
        "SELECT column_name, data_type, is_nullable, column_default FROM information_schema.columns WHERE table_schema = 'public' AND table_name = $1 ORDER BY ordinal_position",
        [table],
      );
      lines.push(`table ${table} (${columns.rows.map((c) => `${c.column_name} ${c.data_type}${c.is_nullable === 'NO' ? ' not null' : ''}${c.column_default === null ? '' : ` default ${c.column_default}`}`).join(', ')})`);
      const order = columns.rows.map((_, i) => i + 1).join(', ');
      const text = columns.rows
        .map((c) => {
          const name = `${table}.${c.column_name}`;
          if (masks.includes(name)) return `CASE WHEN abs(extract(epoch FROM now() - ${ident(c.column_name)})) < 86400 THEN '<now>' ELSE ${ident(c.column_name)}::text END`;
          if (generated[name]) return GENERATED[generated[name]].sql(`${ident(c.column_name)}::text`);
          return `${ident(c.column_name)}::text`;
        })
        .join(', ');
      const rows = await client.query({ text: `SELECT ${text} FROM ${ident(table)} ORDER BY ${order}`, rowMode: 'array' });
      for (const row of rows.rows) lines.push(`  ${JSON.stringify(row)}`);
    }
    const sequences = await client.query("SELECT sequencename, last_value FROM pg_sequences WHERE schemaname = 'public' ORDER BY sequencename");
    for (const { sequencename, last_value } of sequences.rows) lines.push(`sequence ${sequencename} ${last_value}`);
    return lines;
  } finally {
    await client.end();
  }
}

/**
 * A TCP proxy to the server on `upstreamPort` that records what clients send:
 * `{ port, log, close() }`. Each line of `log` starts with `#n`, the connection's number
 * in the order connections were opened; a connection's lines are in the order the
 * server received them, and connections are listed one after the other by number.
 */
export function startProxy(upstreamPort) {
  const connections = [];
  const sockets = new Set();
  const proxy = net.createServer((client) => {
    const number = connections.length + 1;
    const lines = [];
    connections.push(lines);
    const upstream = net.connect(upstreamPort, HOST);
    sockets.add(client);
    sockets.add(upstream);
    const reader = frontendReader((line) => lines.push(`#${number} ${line}`));
    client.on('data', (chunk) => {
      reader(chunk);
      upstream.write(chunk);
    });
    upstream.on('data', (chunk) => client.write(chunk));
    const end = () => {
      client.destroy();
      upstream.destroy();
      sockets.delete(client);
      sockets.delete(upstream);
    };
    client.on('close', end);
    upstream.on('close', end);
    client.on('error', end);
    upstream.on('error', end);
  });
  return new Promise((resolve, reject) => {
    proxy.once('error', reject);
    proxy.listen(0, HOST, () => {
      let closed = null;
      resolve({
        port: proxy.address().port,
        get log() {
          return connections.flat();
        },
        close() {
          closed ??= new Promise((done) => {
            for (const socket of sockets) socket.destroy();
            proxy.close(() => done());
          });
          return closed;
        },
      });
    });
  });
}

/** A parser of the frontend side of the PostgreSQL protocol, calling `record(line)` per message. */
function frontendReader(record) {
  let buffer = Buffer.alloc(0);
  let started = false;
  return (chunk) => {
    buffer = Buffer.concat([buffer, chunk]);
    for (;;) {
      if (!started) {
        if (buffer.length < 4) return;
        const length = buffer.readInt32BE(0);
        if (buffer.length < length) return;
        const message = buffer.subarray(4, length);
        buffer = buffer.subarray(length);
        const code = message.readInt32BE(0);
        if (code === 80877103) {
          record('SSLRequest');
          continue;
        }
        if (code === 80877102) {
          record('CancelRequest');
          continue;
        }
        const parts = message.subarray(4).toString('utf8').split('\0').slice(0, -2);
        const params = [];
        for (let i = 0; i + 1 < parts.length; i += 2) params.push(`${parts[i]}=${JSON.stringify(parts[i + 1])}`);
        record(`startup ${code >> 16}.${code & 0xffff} ${params.join(' ')}`);
        started = true;
        continue;
      }
      if (buffer.length < 5) return;
      const length = buffer.readInt32BE(1);
      if (buffer.length < 1 + length) return;
      const type = String.fromCharCode(buffer[0]);
      const body = buffer.subarray(5, 1 + length);
      buffer = buffer.subarray(1 + length);
      record(describe(type, body));
    }
  };
}

/** One frontend message as a line: everything it carries except authentication secrets. */
function describe(type, body) {
  let at = 0;
  const cstring = () => {
    const end = body.indexOf(0, at);
    const text = body.subarray(at, end).toString('utf8');
    at = end + 1;
    return text;
  };
  const int16 = () => {
    const v = body.readInt16BE(at);
    at += 2;
    return v;
  };
  const int32 = () => {
    const v = body.readInt32BE(at);
    at += 4;
    return v;
  };
  switch (type) {
    case 'Q':
      return `Query ${JSON.stringify(cstring())}`;
    case 'P': {
      const name = cstring();
      const text = cstring();
      const types = Array.from({ length: int16() }, int32);
      return `Parse ${JSON.stringify(name)} ${JSON.stringify(text)} types=[${types}]`;
    }
    case 'B': {
      const portal = cstring();
      const statement = cstring();
      const formats = Array.from({ length: int16() }, int16);
      const values = Array.from({ length: int16() }, (_, i) => {
        const length = int32();
        if (length === -1) return 'NULL';
        const bytes = body.subarray(at, at + length);
        at += length;
        const binary = (formats.length === 1 ? formats[0] : formats[i] ?? 0) === 1;
        return binary ? `x'${bytes.toString('hex')}'` : JSON.stringify(bytes.toString('utf8'));
      });
      const results = Array.from({ length: int16() }, int16);
      return `Bind ${JSON.stringify(portal)} ${JSON.stringify(statement)} formats=[${formats}] values=[${values.join(', ')}] results=[${results}]`;
    }
    case 'D':
      return `Describe ${String.fromCharCode(body[0])} ${JSON.stringify(body.subarray(1, body.length - 1).toString('utf8'))}`;
    case 'E': {
      const portal = cstring();
      return `Execute ${JSON.stringify(portal)} ${int32()}`;
    }
    case 'C':
      return `Close ${String.fromCharCode(body[0])} ${JSON.stringify(body.subarray(1, body.length - 1).toString('utf8'))}`;
    case 'S':
      return 'Sync';
    case 'H':
      return 'Flush';
    case 'X':
      return 'Terminate';
    case 'p':
      return 'auth';
    default:
      return `message ${JSON.stringify(type)} ${body.toString('hex')}`;
  }
}

function freePort() {
  return new Promise((resolve, reject) => {
    const probe = net.createServer();
    probe.once('error', reject);
    probe.listen(0, HOST, () => {
      const { port } = probe.address();
      probe.close(() => resolve(port));
    });
  });
}
