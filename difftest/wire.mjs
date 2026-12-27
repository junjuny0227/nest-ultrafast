#!/usr/bin/env node
// Raw HTTP over TCP, real Nest against the nest-ultrafast binary: what a client that
// sends slowly, stops in the middle, closes its side or breaks the protocol gets, and
// when. A row is a list of steps; after each one the script waits until the server is
// quiet and notes what arrived, so an answer that comes before the rest of a body is told
// from one that comes after it. Compared per row: the bytes of every step (without
// `Date`, `Connection: keep-alive` and `Keep-Alive`, header names without their case, as in
// run.mjs), when the server
// closed the connection, and which handlers ran with which body (not
// their order: Node starts pipelined requests together, the binary one after the other).
//
//   node difftest/wire.mjs                  # every app, engine mode
//   node difftest/wire.mjs wire-fastify     # one app
//   node difftest/wire.mjs --native         # the apps built with `build --native`
//   node difftest/wire.mjs --show           # also print what Node answered per row
//   node difftest/wire.mjs --only=chunk     # the rows whose name contains the text
//
// After each group of rows the binary must have given back every socket. Last, it reads
// bodies of 64 MiB nobody asked for, and its memory is measured: it may keep a parser's
// limit, not what a client sends.

import { spawn, spawnSync } from 'node:child_process';
import fs from 'node:fs';
import net from 'node:net';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { buildOracle, run } from './lib.mjs';
import { ROWS } from './wire-rows.mjs';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
// scripts/ci/drift.mjs reads the names from here.
const APPS = [{ app: 'wire-express' }, { app: 'wire-mounted' }, { app: 'wire-fastify' }];
/** How long a server must be silent after a step. */
const QUIET = 250;
const PARALLEL = 12;

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

function freePort() {
  return new Promise((resolve, reject) => {
    const server = net.createServer();
    server.once('error', reject);
    server.listen(0, '127.0.0.1', () => {
      const { port } = server.address();
      server.close(() => resolve(port));
    });
  });
}

function canConnect(port) {
  return new Promise((resolve) => {
    const socket = net.connect(port, '127.0.0.1');
    socket.once('connect', () => { socket.destroy(); resolve(true); });
    socket.once('error', () => resolve(false));
  });
}

async function start(command, args, cwd) {
  const port = await freePort();
  const child = spawn(command, args, { cwd, env: { ...process.env, PORT: String(port), NO_COLOR: '1' } });
  const server = { child, port, out: '', err: '' };
  child.stdout.on('data', (chunk) => { server.out += chunk; });
  child.stderr.on('data', (chunk) => { server.err += chunk; });
  const deadline = Date.now() + 30_000;
  while (!(await canConnect(port))) {
    if (Date.now() > deadline || child.exitCode !== null) {
      child.kill('SIGKILL');
      throw new Error(`${command} did not listen on ${port}:\n${server.err}`);
    }
    await sleep(10);
  }
  return server;
}

/** What the server sent after each step; `<closed>` where it ended the connection. */
function send(port, steps) {
  return new Promise((resolve) => {
    const socket = net.connect({ port, host: '127.0.0.1', allowHalfOpen: true });
    const seen = [];
    let now = '';
    let closed = false;
    let last = Date.now();
    socket.on('data', (chunk) => { now += chunk.toString('latin1'); last = Date.now(); });
    const close = () => { if (!closed) { closed = true; now += '<closed>'; last = Date.now(); } };
    socket.on('end', close);
    // A reset is how a close with unread bytes looks; which of the two is the kernel's choice.
    socket.on('error', close);
    socket.on('close', close);
    socket.once('connect', async () => {
      for (const step of steps) {
        now = '';
        last = Date.now();
        if (!closed) {
          const { send: bytes, then } = typeof step === 'object' ? step : step === 'FIN' || step === 'RST' ? { then: step } : { send: step };
          if (then === 'FIN') socket.end(Buffer.from(bytes ?? '', 'latin1'));
          else if (then === 'RST') socket.resetAndDestroy();
          else socket.write(Buffer.from(bytes, 'latin1'));
        }
        while (Date.now() - last < QUIET) await sleep(10);
        seen.push(now);
      }
      socket.destroy();
      resolve(seen);
    });
  });
}

const normalize = (text) => text
  .replace(/(?<=\r\n)[A-Za-z-]+(?=: )/g, (name) => name.toLowerCase())
  .replace(/\r\ndate: [^\r]*/gi, '')
  .replace(/\r\nkeep-alive: [^\r]*/gi, '')
  .replace(/\r\nconnection: keep-alive/gi, '');

/** The TCP sockets `pid` has open. */
function sockets(pid) {
  if (process.platform === 'linux') {
    return fs.readdirSync(`/proc/${pid}/fd`).filter((fd) => {
      try {
        return fs.readlinkSync(`/proc/${pid}/fd/${fd}`).startsWith('socket:');
      } catch {
        return false;
      }
    }).length;
  }
  return spawnSync('lsof', ['-nP', '-a', '-iTCP', '-p', String(pid)], { encoding: 'utf8' }).stdout.split('\n').filter((line) => line.includes('TCP')).length;
}

/** How many sockets more than `before` the server keeps, once it had time to close them. */
async function left(server, before) {
  const deadline = Date.now() + 10_000;
  for (;;) {
    const now = sockets(server.child.pid) - before;
    if (now <= 0 || Date.now() > deadline) return now;
    await sleep(100);
  }
}

/** `groups` as [name, rows] one after another; `leaks` gets the ones that left sockets. */
async function observe(server, groups, leaks) {
  const results = [];
  await sleep(100);
  const before = sockets(server.child.pid);
  for (const [name, rows] of groups) {
    let next = 0;
    const first = results.length;
    results.length += rows.length;
    await Promise.all(Array.from({ length: PARALLEL }, async () => {
      while (next < rows.length) {
        const row = rows[next];
        const index = first + next++;
        const own = (text) => text.replaceAll('ROW', String(index));
        const steps = row.steps.map((step) => (typeof step === 'object' ? { ...step, send: own(step.send) } : own(step)));
        const seen = (await send(server.port, steps)).map(normalize).map((text) => (row.stream ? text.replace(/(^|\r\n)[0-9a-f]+(?=\r\n)/gi, '') : text));
        results[index] = row.joined ? [seen.join('')] : row.loose ? [String(seen.at(-1).endsWith('<closed>'))] : seen;
      }
    }));
    if (leaks) {
      const kept = await left(server, before);
      if (kept > 0) leaks.push(`${kept} sockets left after ${name}`);
    }
  }
  // Handlers whose client left run on.
  await sleep(1000);
  return results.map((steps, index) => ({
    steps,
    ran: server.out.split('\n').filter((line) => line.startsWith(`RAN ${index} `)).map((line) => line.slice(`RAN ${index} `.length)).sort(),
  }));
}

/** 64 MiB each: a declared body, a chunked one, one to a route that does not exist. */
async function memory(server) {
  const rss = () => Number(spawnSync('ps', ['-o', 'rss=', '-p', String(server.child.pid)], { encoding: 'utf8' }).stdout) / 1024;
  const before = rss();
  let peak = before;
  const block = Buffer.alloc(1 << 20, 97);
  const chunk = Buffer.concat([Buffer.from('100000\r\n'), block, Buffer.from('\r\n')]);
  for (const [target, type, chunked] of [['/body', 'application/json', false], ['/body', 'text/plain', true], ['/any', 'a/b', true], ['/nope', 'a/b', false]]) {
    await new Promise((resolve) => {
      const socket = net.connect(server.port, '127.0.0.1');
      socket.resume();
      const done = () => { socket.destroy(); resolve(); };
      socket.on('error', done);
      socket.on('end', done);
      socket.write(`POST ${target}?row=memory HTTP/1.1\r\nHost: a\r\nContent-Type: ${type}\r\n${chunked ? 'Transfer-Encoding: chunked' : `Content-Length: ${64 << 20}`}\r\n\r\n`);
      let sent = 0;
      const pump = () => {
        for (;;) {
          if (sent === 64) { setTimeout(done, 200); return; }
          sent += 1;
          if (sent % 16 === 0) peak = Math.max(peak, rss());
          if (!socket.write(chunked ? chunk : block)) { socket.once('drain', pump); return; }
        }
      };
      pump();
    });
    peak = Math.max(peak, rss());
  }
  return { before, peak };
}

function stop(server) {
  if (server.child.exitCode !== null || server.child.signalCode !== null) return undefined;
  return new Promise((resolve) => {
    server.child.once('exit', resolve);
    server.child.kill('SIGKILL');
  });
}

const visible = (steps) => steps.map((step, i) => `       ${i + 1}: ${JSON.stringify(step)}`).join('\n');

async function main() {
  const args = process.argv.slice(2);
  const native = args.includes('--native');
  const show = args.includes('--show');
  const oracleOnly = args.includes('--oracle');
  const only = args.find((arg) => arg.startsWith('--only='))?.slice('--only='.length);
  const named = args.filter((arg) => !arg.startsWith('--'));
  const mode = native ? ['--native'] : [];
  if (!native && !oracleOnly) run('cargo', ['build', '-q', '--release', '-p', 'nest-ultrafast-engine'], root, 'engine build');
  let failed = 0;
  for (const app of named.length > 0 ? named : APPS.map(({ app }) => app)) {
    const groups = Object.entries(ROWS[app]).map(([name, rows]) => [name, rows.filter((row) => !only || row.name.includes(only))]).filter(([, rows]) => rows.length > 0);
    const rows = groups.flatMap(([, rows]) => rows);
    const appDir = path.join(root, 'difftest', 'apps', app);
    buildOracle(appDir);
    if (!oracleOnly) run('cargo', ['run', '-q', '-p', 'nest-ultrafast-cli', '--', 'build', ...mode, '--app', appDir], root, 'nest-ultrafast build');
    const oracle = await start(process.execPath, ['dist/main.js'], appDir);
    let nest;
    try {
      nest = await observe(oracle, groups);
    } finally {
      await stop(oracle);
    }
    if (oracleOnly) {
      rows.forEach((row, i) => console.log(`${row.name}${nest[i].ran.length ? ` RAN ${nest[i].ran}` : ''}\n${visible(nest[i].steps)}`));
      continue;
    }
    const binary = await start(path.join(appDir, 'dist', 'app'), [], appDir);
    let ours;
    let used;
    const leaks = [];
    try {
      ours = await observe(binary, groups, leaks);
      used = await memory(binary);
    } finally {
      await stop(binary);
    }
    let same = 0;
    rows.forEach((row, i) => {
      const equal = JSON.stringify(nest[i]) === JSON.stringify(ours[i]);
      // A known difference holds as long as the binary refuses what Node answers.
      const refused = ours[i].ran.length === 0 && /^HTTP\/1\.1 (400 Bad Request|431 Request Header Fields Too Large)\r\n/.test(ours[i].steps[0]) && ours[i].steps[0].endsWith('<closed>');
      if (row.known ? !equal && refused : equal) {
        same += 1;
        if (show) console.log(`ok   ${row.name}${nest[i].ran.length ? ` RAN ${nest[i].ran}` : ''}\n${visible(nest[i].steps)}`);
        return;
      }
      failed += 1;
      console.log(`FAIL ${row.name}\n     nest: ran ${JSON.stringify(nest[i].ran)}\n${visible(nest[i].steps)}\n     nest-ultrafast: ran ${JSON.stringify(ours[i].ran)}\n${visible(ours[i].steps)}`);
    });
    const known = rows.filter((row) => row.known).length;
    console.log(`${app}: ${same}/${rows.length} rows matched (${native ? 'native' : 'engine'}${known > 0 ? `, ${known} of them known differences` : ''})`);
    if (leaks.length > 0) failed += 1;
    console.log(leaks.length > 0 ? `FAIL ${app}: ${leaks.join('; ')}` : `ok   ${app}: every socket closed after each of ${groups.length} groups`);
    const grown = Math.round(used.peak - used.before);
    const fine = grown < 32;
    if (!fine) failed += 1;
    console.log(`${fine ? 'ok  ' : 'FAIL'} ${app}: 4 bodies of 64 MiB grew the process by ${grown} MiB (at most 32)`);
  }
  process.exitCode = failed > 0 ? 1 : 0;
}

main().catch((error) => {
  console.error(error.message);
  process.exitCode = 2;
});
