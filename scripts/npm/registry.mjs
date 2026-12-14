#!/usr/bin/env node
// A throwaway local npm registry (verdaccio) for testing the packed packages end to end,
// so that nothing is ever published to registry.npmjs.org by a test:
//
//   node scripts/npm/registry.mjs start --dir <scratch> [--port 4875]
//   node scripts/npm/registry.mjs publish --dir <scratch> [--manifest target/npm/manifest.json]
//   node scripts/npm/registry.mjs stop --dir <scratch>
//
// `start` writes <dir>/config.yaml and <dir>/npmrc, starts verdaccio in the background
// (pid in <dir>/verdaccio.pid, output in <dir>/verdaccio.log) and waits until it answers.
// `nest-ultrafast` and `@nest-ultrafast/*` exist only in this registry (no uplink: a
// package of that name on npmjs is never mixed in); every other package is proxied from
// npmjs. `publish` publishes the tarballs of pack.mjs's manifest in its order (platform
// packages first). Install from it with `npm i --registry http://127.0.0.1:<port>/`
// (or a `.npmrc` saying `registry=...`). `stop` kills it; delete <dir> afterwards.

import { execFileSync, spawn } from 'node:child_process';
import { closeSync, existsSync, mkdirSync, openSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { parseArgs } from 'node:util';

/** A stable release, pinned: `npx verdaccio` alone resolved a 9.0.0-next pre-release. */
export const VERDACCIO = 'verdaccio@6.11.4';

const { positionals, values } = parseArgs({
  allowPositionals: true,
  options: {
    dir: { type: 'string' },
    port: { type: 'string', default: '4875' },
    manifest: { type: 'string', default: 'target/npm/manifest.json' },
  },
});
const [command] = positionals;
if (!values.dir || !['start', 'publish', 'stop'].includes(command)) {
  console.error('usage: registry.mjs start|publish|stop --dir <scratch> [--port 4875] [--manifest <file>]');
  process.exit(2);
}
const dir = resolve(values.dir);
const pidFile = join(dir, 'verdaccio.pid');
const npmrc = join(dir, 'npmrc');

function registryUrl() {
  return readFileSync(npmrc, 'utf8').match(/^registry=(.*)$/m)[1];
}

async function start() {
  if (existsSync(pidFile)) throw new Error(`a registry already runs from ${dir} (pid ${readFileSync(pidFile, 'utf8').trim()})`);
  const url = `http://127.0.0.1:${values.port}/`;
  mkdirSync(join(dir, 'storage'), { recursive: true });
  const ours = '    access: $all\n    publish: $all\n    unpublish: $all\n';
  writeFileSync(
    join(dir, 'config.yaml'),
    'storage: ./storage\n' +
      // verdaccio's defaults (30 s timeout, offline after 2 failures for 5 min) turn one
      // slow tarball on a busy CI runner into "uplink is offline" for the whole install.
      'uplinks:\n  npmjs:\n    url: https://registry.npmjs.org/\n    timeout: 120s\n    max_fails: 20\n    fail_timeout: 10s\n' +
      `packages:\n  'nest-ultrafast':\n${ours}  '@nest-ultrafast/*':\n${ours}` +
      "  '**':\n    access: $all\n    publish: $none\n    proxy: npmjs\n" +
      'max_body_size: 200mb\n' +
      'log: { type: stdout, format: pretty, level: warn }\n',
  );
  // Any token: the packages above take anonymous publishes, but npm will not publish
  // without one.
  writeFileSync(npmrc, `registry=${url}\n//127.0.0.1:${values.port}/:_authToken=local-test-registry\n`);
  const log = openSync(join(dir, 'verdaccio.log'), 'a');
  const child = spawn('npx', ['--yes', VERDACCIO, '--config', join(dir, 'config.yaml'), '--listen', `127.0.0.1:${values.port}`], {
    cwd: dir,
    detached: true,
    stdio: ['ignore', log, log],
  });
  closeSync(log);
  writeFileSync(pidFile, `${child.pid}\n`);
  child.unref();
  for (let i = 0; i < 240; i++) {
    try {
      const response = await fetch(`${url}-/ping`);
      if (response.ok) {
        console.log(`registry: ${VERDACCIO} at ${url} (pid ${child.pid}); npmrc ${npmrc}`);
        return;
      }
    } catch {
      // not listening yet
    }
    if (child.exitCode !== null) break;
    await new Promise((done) => setTimeout(done, 500));
  }
  stop();
  throw new Error(`verdaccio did not start; see ${join(dir, 'verdaccio.log')}`);
}

function publish() {
  const manifestFile = resolve(values.manifest);
  const manifest = JSON.parse(readFileSync(manifestFile, 'utf8'));
  for (const { name, tarball } of manifest.packages) {
    execFileSync('npm', ['publish', join(dirname(manifestFile), tarball), '--userconfig', npmrc, '--registry', registryUrl(), '--access', 'public'], {
      stdio: ['ignore', 'ignore', 'inherit'],
    });
    console.log(`registry: published ${name}@${manifest.version}`);
  }
}

function stop() {
  if (!existsSync(pidFile)) return;
  const pid = Number(readFileSync(pidFile, 'utf8'));
  try {
    // The whole group: npx and the verdaccio it started.
    process.kill(-pid, 'SIGTERM');
  } catch (error) {
    if (error.code !== 'ESRCH') throw error;
  }
  rmSync(pidFile);
  console.log(`registry: stopped (pid ${pid})`);
}

if (command === 'start') await start();
else if (command === 'publish') publish();
else stop();
