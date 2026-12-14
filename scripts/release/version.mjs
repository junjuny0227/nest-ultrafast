#!/usr/bin/env node
// Prints the release version: the Cargo workspace version, the one source of every
// package version (scripts/npm/pack.mjs stamps it). With `--tag <ref name>`, also
// requires the tag to be exactly `v<version>`, so a tag can never publish packages that
// say another version.
//
//   node scripts/release/version.mjs [--tag v0.1.0]

import { readFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';

import { workspaceVersion } from '../npm/pack.mjs';

const repo = resolve(dirname(fileURLToPath(import.meta.url)), '../..');
const { values } = parseArgs({ options: { tag: { type: 'string' } } });
const version = workspaceVersion(readFileSync(join(repo, 'Cargo.toml'), 'utf8'));
if (values.tag !== undefined && values.tag !== `v${version}`) {
  console.error(`version: the tag ${values.tag} does not match the workspace version ${version} (Cargo.toml); tag v${version}, or bump the version first`);
  process.exit(1);
}
console.log(version);
