// A/B check of plain Node against the Node SEA, interleaved (the load test in measure.mjs
// runs them minutes apart, on a shared machine): 4 rounds, GET /token, 2 s warm-up + 5 s.
//
//   node scripts/ab-sea.mjs      prints {node: [req/s@load average], sea: [...]}
import { spawn, execFileSync } from 'node:child_process';
import os from 'node:os';
const root = new URL("..", import.meta.url).pathname.replace(/\/$/, "");
const NODE = `${root}/target/node/node-v26.13.0-darwin-arm64/bin/node`;
const variants = { node: [NODE, ['dist/main.js']], sea: [`${root}/nest-app/sea/app`, []] };
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const oha = (secs) => JSON.parse(execFileSync('oha', ['--no-tui', '--output-format', 'json', '-c', '50', '-z', `${secs}s`, 'http://127.0.0.1:3191/token?sub=user-42'], { maxBuffer: 1 << 26 }));
const out = { node: [], sea: [] };
for (let round = 0; round < 4; round++) {
  for (const name of round % 2 ? ['sea', 'node'] : ['node', 'sea']) {
    const [cmd, args] = variants[name];
    const child = spawn(cmd, args, { cwd: `${root}/nest-app`, env: { ...process.env, PORT: '3191' }, stdio: 'ignore' });
    await sleep(1500);
    oha(2);
    const load = os.loadavg()[0];
    const r = oha(5);
    out[name].push(`${Math.round(r.summary.requestsPerSec)}@${load.toFixed(1)}`);
    child.kill('SIGTERM');
    await new Promise((res) => child.once('exit', res));
  }
}
console.log(JSON.stringify(out));
