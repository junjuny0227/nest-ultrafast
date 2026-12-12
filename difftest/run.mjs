#!/usr/bin/env node
// Differential test: build an unchanged NestJS app twice, as the real Node.js app
// (the oracle) and with `nest-ultrafast build`, send both the same requests and compare
// status, headers and body byte for byte. The comparison lives in difftest/lib.mjs,
// shared with corpus/run.mjs.
//
//   node difftest/run.mjs                # every app with a cases file
//   node difftest/run.mjs hello-world    # one app

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { buildOracle, run, runCases, stopAll, stopOnSignal } from './lib.mjs';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const casesDir = path.join(root, 'difftest', 'cases');

async function main() {
  const requested = process.argv.slice(2);
  const apps = requested.length > 0
    ? requested
    : fs.readdirSync(casesDir).filter((f) => f.endsWith('.json')).map((f) => f.slice(0, -5)).sort();
  let failed = 0;
  for (const app of apps) {
    failed += await runApp(app);
  }
  process.exitCode = failed > 0 ? 1 : 0;
}

async function runApp(app) {
  const appDir = path.join(root, 'difftest', 'apps', app);
  const cases = JSON.parse(fs.readFileSync(path.join(casesDir, `${app}.json`), 'utf8'));
  console.log(`\n== ${app}: ${cases.length} cases`);

  buildOracle(appDir);
  run('cargo', ['run', '-q', '-p', 'nest-ultrafast-cli', '--', 'build', '--app', appDir], root, 'nest-ultrafast build');
  return runCases(appDir, cases);
}

stopOnSignal();

main().catch((error) => {
  stopAll();
  console.error(error.message);
  process.exitCode = 2;
});
