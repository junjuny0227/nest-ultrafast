#!/usr/bin/env node
// `npx nest-ultrafast ...`: runs the CLI binary of the @nest-ultrafast/<platform> package
// npm installed for this machine, with the same arguments. The CLI finds the engine and
// the frontend itself, so it needs nothing from here but the arguments.

import { spawnSync } from 'node:child_process';

import { LauncherError, binaryPath } from '../lib/platform.mjs';

let binary;
try {
  binary = binaryPath();
} catch (error) {
  if (!(error instanceof LauncherError)) throw error;
  console.error(`nest-ultrafast: ${error.message}`);
  // 2: the environment, not the application (1 is an unsupported application).
  process.exit(2);
}

const result = spawnSync(binary, process.argv.slice(2), { stdio: 'inherit' });
if (result.error) {
  console.error(`nest-ultrafast: cannot run ${binary}: ${result.error.message}`);
  process.exit(2);
}
if (result.signal) {
  process.kill(process.pid, result.signal);
}
process.exit(result.status ?? 1);
