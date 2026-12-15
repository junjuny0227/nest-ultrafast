#!/usr/bin/env node
// The app a NestJS developer gets today from `nest new`, through this checkout's
// nest-ultrafast, against real NestJS. Nothing is pinned on purpose: the newest
// @nestjs/cli 12.x scaffolds it and npm resolves its dependencies (@nestjs/observe
// within the scaffold's range), so a scaffold or package release that nest-ultrafast
// does not cover fails here, also on the scheduled CI run with no push.
//
//   1. `npx -y @nestjs/cli@<cli> new nest-new-app --package-manager npm --skip-git
//      --no-interactive` outside the repository: the default wiring, @nestjs/observe
//      with `createObserveModule()`, `ObserveModule.forRoot()` and the `instrument`
//      option of `NestFactory.create()`; the installed versions are printed;
//   2. `nest-ultrafast check` must say supported (exit 0);
//   3. real NestJS is built the scaffold's way, `npm run build` (`nest build`), and
//      started as `node dist/main.js`;
//   4. per mode (engine, the default, then native, `build --native`): the app is
//      built to dist/app, both servers answer every case of difftest/cases/nest-new.json
//      (difftest/lib.mjs: status, headers, body), and both print the same
//      `ObserveAgentWorker` startup notice, plain and with NODE_ENV=production.
//
//   node scripts/ci/nest-new.mjs [--cli 12] [--mode engine|native|both] [--dir <empty dir>] [--keep]
//
// Needs node, npm, cargo, network access to registry.npmjs.org and `npm ci` in the
// repository (the frontend's TypeScript). Exits 1 on any difference or failed step, 2 on
// bad arguments.

import { spawn, spawnSync } from 'node:child_process';
import fs from 'node:fs';
import net from 'node:net';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';
import { runCases, stopAll, stopOnSignal } from '../../difftest/lib.mjs';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const cli = path.join(root, 'target', 'debug', process.platform === 'win32' ? 'nest-ultrafast.exe' : 'nest-ultrafast');
const casesFile = path.join(root, 'difftest', 'cases', 'nest-new.json');
const APP = 'nest-new-app';
const VERSIONS = ['@nestjs/cli', '@nestjs/core', '@nestjs/common', '@nestjs/platform-express', '@nestjs/observe', 'typescript'];

class Usage extends Error {}

function sh(command, args, cwd, label, { allowFail = false } = {}) {
  console.log(`$ ${[command, ...args].join(' ')}`);
  const result = spawnSync(command, args, { cwd, stdio: 'inherit' });
  if (result.error) throw new Error(`${label}: ${result.error.message}`);
  if (result.status !== 0 && !allowFail) throw new Error(`${label} failed (exit ${result.status ?? result.signal})`);
  return result.status;
}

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
    socket.once('connect', () => {
      socket.destroy();
      resolve(true);
    });
    socket.once('error', () => resolve(false));
  });
}

/**
 * Starts a server, waits until it accepts a connection, stops it and returns the
 * `ObserveAgentWorker` lines it wrote, reduced to `LEVEL [Context] message`: real Nest
 * writes `[Nest] <pid>  - <date>   LOG [...]` (LOG and WARN on stdout), the binary
 * `nest-ultrafast: LOG [...]` on stderr.
 */
async function notice(appDir, command, args, env) {
  const port = await freePort();
  const clean = Object.fromEntries(Object.entries(process.env).filter(([key]) => !key.startsWith('OBSERVE_') && key !== 'NODE_ENV'));
  const child = spawn(command, args, { cwd: appDir, env: { ...clean, ...env, PORT: String(port), NO_COLOR: '1' } });
  let output = '';
  child.stdout.on('data', (chunk) => { output += chunk; });
  child.stderr.on('data', (chunk) => { output += chunk; });
  const ended = new Promise((resolve) => child.once('exit', resolve));
  const deadline = Date.now() + 15_000;
  while (!(await canConnect(port))) {
    if (child.exitCode !== null || child.signalCode !== null || Date.now() > deadline) {
      child.kill('SIGKILL');
      await ended;
      throw new Error(`${command} did not listen on ${port}:\n${output}`);
    }
    await new Promise((resolve) => setTimeout(resolve, 20));
  }
  await new Promise((resolve) => setTimeout(resolve, 200));
  child.kill('SIGKILL');
  await ended;
  return output
    .split('\n')
    .map((line) => line.replace(/^\[Nest\] \d+ {2}- .*? (?=(LOG|WARN|ERROR) \[)/, '').replace(/^nest-ultrafast: (?=(LOG|WARN|ERROR) \[)/, ''))
    .filter((line) => /^(LOG|WARN|ERROR) \[ObserveAgentWorker\]/.test(line));
}

function versions(appDir) {
  const found = {};
  for (const name of VERSIONS) {
    const file = path.join(appDir, 'node_modules', ...name.split('/'), 'package.json');
    found[name] = fs.existsSync(file) ? JSON.parse(fs.readFileSync(file, 'utf8')).version : null;
  }
  return found;
}

async function main() {
  const { values } = parseArgs({
    options: {
      cli: { type: 'string', default: '12' },
      mode: { type: 'string', default: 'both' },
      dir: { type: 'string' },
      keep: { type: 'boolean', default: false },
    },
  });
  const modes = { engine: ['engine'], native: ['native'], both: ['engine', 'native'] }[values.mode];
  if (!modes) throw new Usage(`--mode is engine, native or both, not ${values.mode}`);
  const work = values.dir
    ? path.resolve(values.dir)
    : fs.mkdtempSync(path.join(process.env.RUNNER_TEMP ?? os.tmpdir(), 'nest-ultrafast-nest-new-'));
  fs.mkdirSync(work, { recursive: true });
  if (fs.readdirSync(work).length > 0) throw new Usage(`${work} is not empty`);
  const appDir = path.join(work, APP);
  let failed = 0;
  try {
    console.log(`== this checkout's nest-ultrafast (modes: ${modes.join(', ')})`);
    sh('cargo', ['build', '-q', '--locked', '-p', 'nest-ultrafast-cli'], root, 'cargo build -p nest-ultrafast-cli');
    if (modes.includes('engine')) sh('cargo', ['build', '-q', '--locked', '--release', '-p', 'nest-ultrafast-engine'], root, 'cargo build --release -p nest-ultrafast-engine');

    console.log(`\n== nest new with @nestjs/cli@${values.cli}, in ${work}`);
    sh('npx', ['-y', `@nestjs/cli@${values.cli}`, 'new', APP, '--package-manager', 'npm', '--skip-git', '--no-interactive'], work, 'nest new');
    const installed = versions(appDir);
    for (const [name, version] of Object.entries(installed)) console.log(`   ${name} ${version ?? '(not installed)'}`);
    // nest new reports its own failed `npm install` and still exits 0: say that, not "no wiring".
    if (Object.values(installed).every((version) => version === null)) {
      throw new Error(`nest new installed none of ${Object.keys(installed).join(', ')}: its npm install failed (see its output above)`);
    }
    // The job claims the default wiring; a scaffold without it would pass for the wrong reason.
    const main = fs.readFileSync(path.join(appDir, 'src', 'main.ts'), 'utf8');
    const module = fs.readFileSync(path.join(appDir, 'src', 'app.module.ts'), 'utf8');
    if (!installed['@nestjs/observe'] || !/\binstrument\b/.test(main) || !/createObserveModule\(\)/.test(module) || !/ObserveModule\.forRoot\(/.test(module)) {
      console.log(`src/main.ts:\n${main}\nsrc/app.module.ts:\n${module}`);
      throw new Error('the scaffold no longer has the default @nestjs/observe wiring (instrument, createObserveModule(), ObserveModule.forRoot()): update this script and difftest/apps/nest-new');
    }

    console.log('\n== nest-ultrafast check');
    if (sh(cli, ['check', '--app', appDir], root, 'nest-ultrafast check', { allowFail: true }) !== 0) {
      throw new Error('nest-ultrafast check does not accept the fresh scaffold');
    }

    console.log('\n== real NestJS: npm run build (nest build)');
    sh('npm', ['run', 'build'], appDir, 'npm run build');
    if (!fs.existsSync(path.join(appDir, 'dist', 'main.js'))) throw new Error('nest build wrote no dist/main.js');

    const cases = JSON.parse(fs.readFileSync(casesFile, 'utf8'));
    for (const mode of modes) {
      console.log(`\n== ${mode} mode: nest-ultrafast build${mode === 'native' ? ' --native' : ''}`);
      fs.rmSync(path.join(appDir, 'dist', 'app'), { force: true });
      sh(cli, ['build', ...(mode === 'native' ? ['--native'] : []), '--app', appDir], root, `nest-ultrafast build (${mode})`);
      console.log(`== ${mode} mode: difftest/cases/nest-new.json`);
      const mismatches = await runCases(appDir, cases);
      console.log(`   ${cases.length - mismatches}/${cases.length} cases matched (${mode})`);
      failed += mismatches;
      for (const env of [{}, { NODE_ENV: 'production' }]) {
        const label = Object.keys(env).length ? 'NODE_ENV=production' : 'no NODE_ENV';
        const nest = await notice(appDir, process.execPath, ['dist/main.js'], env);
        const ours = await notice(appDir, path.join(appDir, 'dist', 'app'), [], env);
        const same = nest.length > 0 && JSON.stringify(nest) === JSON.stringify(ours);
        console.log(`   ${same ? 'ok  ' : 'FAIL'} the ObserveAgentWorker notice, ${label} (${mode})`);
        if (!same) {
          failed += 1;
          console.log(`        nest:           ${JSON.stringify(nest)}`);
          console.log(`        nest-ultrafast: ${JSON.stringify(ours)}`);
        }
      }
    }
    const summary = Object.entries(installed).map(([name, version]) => `${name} ${version}`).join(', ');
    console.log(`\nnest new: ${failed === 0 ? 'ok' : `${failed} differences`} (${modes.join(' + ')}; ${summary})`);
  } finally {
    if (values.keep) console.log(`kept ${work}`);
    else fs.rmSync(work, { recursive: true, force: true });
  }
  return failed;
}

stopOnSignal();
main().then(
  (failed) => { process.exitCode = failed > 0 ? 1 : 0; },
  (error) => {
    stopAll();
    console.error(`nest-new: ${error.message}`);
    process.exitCode = error instanceof Usage ? 2 : 1;
  },
);
