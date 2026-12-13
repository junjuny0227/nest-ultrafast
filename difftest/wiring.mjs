#!/usr/bin/env node
// Wiring check: for each app in crates/nest-ultrafast-cli/tests/fixtures/wiring, real Nest
// must refuse to start, `nest-ultrafast build` must refuse to build, and both must say
// the same thing.
//
//   node difftest/wiring.mjs              # every fixture (engine mode, the default)
//   node difftest/wiring.mjs module-cycle # one fixture
//   node difftest/wiring.mjs --native     # with `nest-ultrafast build --native`
//
// Both backends check the wiring before they lower anything, so both modes show that
// the build stops with the same diagnostics instead of attaching a program or compiling
// a binary whose container would refuse to start. `--engine` is accepted and changes
// nothing.
//
// Nest's side is the message of the exception it prints (`ERROR [ExceptionHandler]
// <Name> [Error]: <message>`) or Node's uncaught `ReferenceError`. nest-ultrafast's side is
// its NU0009 diagnostic: the message, a blank line and the help (Nest's own text,
// re-assembled from the rendering). A ReferenceError has nest-ultrafast's explanation as
// help, so only its message is compared.

import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const fixtures = path.join(root, 'crates', 'nest-ultrafast-cli', 'tests', 'fixtures', 'wiring');

function main() {
  const args = process.argv.slice(2);
  const native = args.includes('--native');
  if (native && args.includes('--engine')) throw new Error('--native and --engine are two modes: pick one');
  const requested = args.filter((arg) => arg !== '--native' && arg !== '--engine');
  const apps = requested.length > 0 ? requested : fs.readdirSync(fixtures).sort();
  console.log(native ? 'native mode' : 'engine mode');
  const build = spawnSync('cargo', ['build', '-q', '-p', 'nest-ultrafast-cli'], { cwd: root, stdio: 'inherit' });
  if (build.status !== 0) throw new Error('cargo build failed');
  const cli = path.join(root, 'target', 'debug', 'nest-ultrafast');
  let failed = 0;
  for (const app of apps) {
    const dir = path.join(fixtures, app);
    const nest = nestError(dir);
    const ours = nestUltrafastError(cli, dir, native);
    if (nest !== null && nest === ours) {
      console.log(`ok   ${app}: ${firstLine(nest)}`);
    } else {
      failed++;
      console.log(`FAIL ${app}`);
      console.log(`     nest:           ${JSON.stringify(nest)}`);
      console.log(`     nest-ultrafast: ${JSON.stringify(ours)}`);
    }
  }
  console.log(`${apps.length - failed}/${apps.length} matched`);
  process.exitCode = failed > 0 ? 1 : 0;
}

/** Compiles the fixture with tsc and starts it: the error Nest (or Node) stops with. */
function nestError(dir) {
  const out = path.join(dir, 'dist');
  const tsc = createRequire(path.join(root, 'package.json')).resolve('typescript/bin/tsc');
  try {
    const compiled = spawnSync(process.execPath, [tsc, '-p', path.join(dir, 'tsconfig.json'), '--outDir', out, '--incremental', 'false'], {
      encoding: 'utf8',
    });
    if (compiled.status !== 0) throw new Error(`tsc failed for ${dir}:\n${compiled.stdout}`);
    const run = spawnSync(process.execPath, [path.join(out, 'main.js')], {
      encoding: 'utf8',
      env: { ...process.env, PORT: '0', NO_COLOR: '1' },
      timeout: 15_000,
    });
    const text = `${run.stdout}${run.stderr}`.replace(/\x1b\[[0-9;]*m/g, '');
    const nest = /ERROR \[ExceptionHandler\] \w+ \[Error\]: ([\s\S]*?)\n {4}at /.exec(text);
    if (nest) return nest[1].trim();
    const node = /^(ReferenceError: .*)$/m.exec(text);
    return node ? node[1] : null;
  } finally {
    fs.rmSync(out, { recursive: true, force: true });
  }
}

/** Runs `nest-ultrafast build` and re-assembles its first NU0009 diagnostic. */
function nestUltrafastError(cli, dir, native) {
  const mode = native ? ['--native'] : [];
  const run = spawnSync(cli, ['build', ...mode, '--emit', '--app', dir], { encoding: 'utf8' });
  const lines = run.stderr.split('\n');
  const start = lines.findIndex((line) => line.startsWith('error[NU0009]: '));
  if (start < 0) return null;
  const message = [lines[start].slice('error[NU0009]: '.length)];
  let i = start + 1;
  for (; i < lines.length && !lines[i].startsWith('  --> '); i++) message.push(lines[i]);
  const help = [];
  if (lines[i + 1]?.startsWith('   = help: ')) {
    help.push(lines[i + 1].slice('   = help: '.length));
    for (i += 2; i < lines.length && !lines[i].startsWith('error'); i++) help.push(lines[i].replace(/^ {11}/, ''));
  }
  const text = message.join('\n');
  if (text.startsWith('ReferenceError: ') || help.length === 0) return text;
  return `${text}\n\n${help.join('\n')}`.trim();
}

function firstLine(text) {
  return text.split('\n')[0];
}

main();