#!/usr/bin/env node
// Differential test: build an unchanged NestJS app twice, as the real Node.js app
// (the oracle) and with `nest-ultrafast build`, send both the same requests and compare
// status, headers and body byte for byte. The comparison lives in difftest/lib.mjs,
// shared with corpus/run.mjs.
//
//   node difftest/run.mjs                    # every app with a cases file (native backend)
//   node difftest/run.mjs hello-world        # one app
//   node difftest/run.mjs --engine           # engine mode: the apps listed in engine.json
//   node difftest/run.mjs --engine params    # engine mode, one app
//
// Engine mode builds the engine once (`cargo build --release -p nest-ultrafast-engine`),
// then each app with `nest-ultrafast build --engine`, which runs no cargo.

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { buildOracle, run, runCases, stopAll, stopOnSignal } from './lib.mjs';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const casesDir = path.join(root, 'difftest', 'cases');

async function main() {
  const args = process.argv.slice(2);
  const engine = args.includes('--engine');
  const requested = args.filter((arg) => arg !== '--engine');
  const apps = requested.length > 0
    ? requested
    : engine
      ? JSON.parse(fs.readFileSync(path.join(root, 'difftest', 'engine.json'), 'utf8')).apps
      : fs.readdirSync(casesDir).filter((f) => f.endsWith('.json')).map((f) => f.slice(0, -5)).sort();
  if (engine) {
    console.log(`engine mode: ${apps.join(', ')}`);
    run('cargo', ['build', '-q', '--release', '-p', 'nest-ultrafast-engine'], root, 'engine build');
  }
  let failed = 0;
  for (const app of apps) {
    failed += await runApp(app, engine);
  }
  process.exitCode = failed > 0 ? 1 : 0;
}

async function runApp(app, engine) {
  const appDir = path.join(root, 'difftest', 'apps', app);
  const cases = JSON.parse(fs.readFileSync(path.join(casesDir, `${app}.json`), 'utf8'));
  console.log(`\n== ${app}: ${cases.length} cases${engine ? ' (engine)' : ''}`);

  buildOracle(appDir);
  const mode = engine ? ['--engine'] : [];
  run('cargo', ['run', '-q', '-p', 'nest-ultrafast-cli', '--', 'build', ...mode, '--app', appDir], root, 'nest-ultrafast build');
  return runCases(appDir, cases);
}

stopOnSignal();

main().catch((error) => {
  stopAll();
  console.error(error.message);
  process.exitCode = 2;
});
