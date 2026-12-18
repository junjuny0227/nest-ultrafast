#!/usr/bin/env node
// startup.mjs -- the demo's startup probe (scripts/demo/record.mjs copies it into the demo app).
//
//   PORT=4300 node startup.mjs node dist/main
//   PORT=4300 node startup.mjs ./dist/app
//
// Launches the given server command RUNS (3) times in a row. Each launch spawns the command directly
// (no shell, so the measured pid is the server itself), polls GET http://127.0.0.1:$PORT/ every
// millisecond until the first 200 response has been read, takes the server's resident set size with
// `ps -o rss=` right after that first 200, then stops the server (SIGTERM) and waits for it to exit.
// Prints the median time and the median RSS, plus every launch's time. Node and the binary are measured
// the same way.
import { spawn, execFileSync } from 'node:child_process';
import http from 'node:http';

const RUNS = 3;
const command = process.argv.slice(2);
const port = Number(process.env.PORT);
if (!command.length || !port) {
  console.error('usage: PORT=<port> node startup.mjs <server command...>');
  process.exit(2);
}

function launch() {
  return new Promise((resolve, reject) => {
    let result = null;
    const started = process.hrtime.bigint();
    const server = spawn(command[0], command.slice(1), { stdio: 'ignore' });
    const deadline = setTimeout(() => {
      server.kill('SIGKILL');
      reject(new Error(`no 200 from port ${port} after 20 s`));
    }, 20000);
    server.on('exit', (code, signal) => {
      if (result) resolve(result);
      else reject(new Error(`${command.join(' ')} exited (${signal ?? code}) before answering`));
    });
    const poll = () => {
      const req = http.get({ host: '127.0.0.1', port, path: '/', agent: false }, (res) => {
        res.resume();
        res.on('end', () => (res.statusCode === 200 ? ready() : setTimeout(poll, 1)));
      });
      req.on('error', () => setTimeout(poll, 1));
    };
    const ready = () => {
      const ms = Number(process.hrtime.bigint() - started) / 1e6;
      const rssKiB = Number(execFileSync('ps', ['-o', 'rss=', '-p', String(server.pid)]).toString().trim());
      clearTimeout(deadline);
      result = { ms, rssKiB };
      server.kill('SIGTERM');
    };
    poll();
  });
}

const median = (xs) => [...xs].sort((a, b) => a - b)[Math.floor(xs.length / 2)];
const runs = [];
for (let i = 0; i < RUNS; i++) runs.push(await launch());
const ms = median(runs.map((r) => r.ms));
const rss = median(runs.map((r) => r.rssKiB)) / 1024;
const each = runs.map((r) => r.ms.toFixed(0)).join(' ');
console.log(`${command.join(' ').padEnd(15)} ready in ${ms.toFixed(0).padStart(3)} ms   RSS ${rss.toFixed(1).padStart(4)} MiB   (median of ${RUNS}: ${each} ms)`);
