#!/usr/bin/env node
// Differential test: build an unchanged NestJS app twice, as the real Node.js app
// (the oracle) and with `nest-ultrafast build`, send both the same requests and compare
// status, headers and body byte for byte. The comparison lives in difftest/lib.mjs,
// shared with corpus/run.mjs.
//
//   node difftest/run.mjs                    # every app with a cases file (engine mode)
//   node difftest/run.mjs hello-world        # one app
//   node difftest/run.mjs --native           # every app, built with `build --native`
//   node difftest/run.mjs --native params    # native, one app
//
// Engine mode, the default, builds the engine once (`cargo build --release -p
// nest-ultrafast-engine`), then each app with `nest-ultrafast build`, which runs no
// cargo. `--native` builds each app with `nest-ultrafast build --native` (Rust printed
// from the same program, compiled by cargo). `--engine` is accepted and changes nothing.
//
// Every app runs in both modes. An app that works in one mode only is listed in
// `excluded` below with the reason, so a full run says what it skips.
//
// Both servers start in the app's directory (where `@nestjs/config` finds `.env`),
// with this process's environment plus `PORT`. `cases/<app>.env.json`, if there is
// one, adds variables to both (`{ "NAME": "value" }`): what the environment of a
// deployment sets besides the app's env files.
//
// An app with `cases/<app>.db.json` needs a database: difftest/db.mjs starts one
// embedded PostgreSQL server for the run, gives each server a fresh copy of the app's
// seeded database behind a recording proxy, and after the cases compares the statement
// log and a dump of the tables, as two more cases of the app.

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { prepare, readDbSpec, stopPostgres } from './db.mjs';
import { buildOracle, run, runCases, stopAll, stopOnSignal } from './lib.mjs';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const casesDir = path.join(root, 'difftest', 'cases');

/** Apps a full run leaves out per mode, each with why: `{ engine: { app: reason } }`. */
const excluded = { engine: {}, native: {} };

async function main() {
  const args = process.argv.slice(2);
  const native = args.includes('--native');
  if (native && args.includes('--engine')) throw new Error('--native and --engine are two modes: pick one');
  const mode = native ? 'native' : 'engine';
  const requested = args.filter((arg) => arg !== '--native' && arg !== '--engine');
  let apps = requested;
  if (apps.length === 0) {
    const all = fs.readdirSync(casesDir).filter((f) => f.endsWith('.json') && !f.endsWith('.env.json') && !f.endsWith('.db.json')).map((f) => f.slice(0, -5)).sort();
    apps = all.filter((app) => !(app in excluded[mode]));
    for (const [app, reason] of Object.entries(excluded[mode])) console.log(`skipped in ${mode} mode: ${app} (${reason})`);
  }
  console.log(`${mode} mode: ${apps.join(', ')}`);
  if (!native) run('cargo', ['build', '-q', '--release', '-p', 'nest-ultrafast-engine'], root, 'engine build');
  let failed = 0;
  try {
    for (const app of apps) {
      failed += await runApp(app, native);
    }
  } finally {
    await stopPostgres();
  }
  process.exitCode = failed > 0 ? 1 : 0;
}

async function runApp(app, native) {
  const appDir = path.join(root, 'difftest', 'apps', app);
  const cases = JSON.parse(fs.readFileSync(path.join(casesDir, `${app}.json`), 'utf8'));
  const envFile = path.join(casesDir, `${app}.env.json`);
  const env = fs.existsSync(envFile) ? JSON.parse(fs.readFileSync(envFile, 'utf8')) : {};
  console.log(`\n== ${app}: ${cases.length} cases (${native ? 'native' : 'engine'})`);

  buildOracle(appDir);
  const mode = native ? ['--native'] : [];
  run('cargo', ['run', '-q', '-p', 'nest-ultrafast-cli', '--', 'build', ...mode, '--app', appDir], root, 'nest-ultrafast build');
  const dbSpec = readDbSpec(casesDir, app);
  if (!dbSpec) return runCases(appDir, cases, { env });
  const db = await prepare(app, appDir, dbSpec);
  try {
    return await runCases(appDir, cases, { env, sides: { oracle: db.oracle.env, candidate: db.candidate.env }, after: () => db.check() });
  } finally {
    await db.close();
  }
}

stopOnSignal();

main().catch(async (error) => {
  stopAll();
  await stopPostgres().catch(() => {});
  console.error(error.message);
  process.exitCode = 2;
});