#!/usr/bin/env node
// Sends every request of a difftest cases file to two servers, the app built by
// nest-ultrafast and the same app on real NestJS (the oracle), and requires the same
// status, content type and body from both. Exits 1 on any difference.
//
//   node scripts/release/compare.mjs --cases difftest/cases/hello-world.json \
//     --app http://127.0.0.1:<port> --nest http://127.0.0.1:<port>

import { readFileSync } from 'node:fs';
import http from 'node:http';
import { parseArgs } from 'node:util';

const { values } = parseArgs({
  options: {
    cases: { type: 'string' },
    app: { type: 'string' },
    nest: { type: 'string' },
  },
});
if (!values.cases || !values.app || !values.nest) {
  console.error('usage: compare.mjs --cases <file> --app <url> --nest <url>');
  process.exit(2);
}

// node:http, not fetch: fetch adds headers of its own (Cache-Control: no-cache next to an
// If-None-Match), and the cases must reach both servers exactly as written. The path is
// sent as the raw request target (as difftest/lib.mjs does), so an absolute-form case
// such as `http://127.0.0.1?x=1` still goes to the server under test.
function send(base, { method, path, headers = {}, body }) {
  const payload = body === undefined ? undefined : typeof body === 'string' ? body : JSON.stringify(body);
  const { hostname, port } = new URL(base);
  return new Promise((done, failed) => {
    const request = http.request({ host: hostname, port, method, path, headers, agent: false }, (response) => {
      const chunks = [];
      response.on('data', (chunk) => chunks.push(chunk));
      response.on('end', () => done({ status: response.statusCode, type: response.headers['content-type'] ?? null, body: Buffer.concat(chunks).toString('utf8') }));
    });
    request.on('error', failed);
    request.end(payload);
  });
}

const cases = JSON.parse(readFileSync(values.cases, 'utf8'));
let failed = 0;
for (const request of cases) {
  const [app, nest] = await Promise.all([send(values.app, request), send(values.nest, request)]);
  const same = app.status === nest.status && app.type === nest.type && app.body === nest.body;
  console.log(`${same ? 'ok  ' : 'DIFF'} ${request.method} ${request.path} -> ${app.status} (${request.name})`);
  if (!same) {
    failed++;
    console.log(`  nest-ultrafast: ${JSON.stringify(app)}`);
    console.log(`  NestJS:         ${JSON.stringify(nest)}`);
  }
}
console.log(`compare: ${cases.length - failed}/${cases.length} cases matched`);
if (failed > 0) process.exit(1);
