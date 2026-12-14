#!/usr/bin/env node
// Publishes the packages of one release to registry.npmjs.org, in the order of
// scripts/npm/pack.mjs's manifest: the @nest-ultrafast/<platform> packages first, then
// `nest-ultrafast`, which pins them, so nobody can install a main package whose platform
// packages are not there yet.
//
//   node scripts/release/publish.mjs [--manifest target/npm/manifest.json] [--tag v0.1.0]
//     a dry run (the default): `npm publish --dry-run` for every tarball, nothing is sent
//   node scripts/release/publish.mjs --publish --tag v0.1.0
//     really publishes, with provenance; only in GitHub Actions (.github/workflows/release.yml)
//
// Authentication is npm's: an `_authToken` line in the npmrc (the workflow writes one
// from the NPM_TOKEN secret), or npm's trusted publishing (OIDC, npm 11.5.1 or newer).
// A package version already on the registry is skipped, so a release that failed half
// way can be run again. A pre-release version (1.0.0-rc.1) gets the dist-tag `next`,
// every other one `latest`.

import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { parseArgs } from 'node:util';

const REGISTRY = 'https://registry.npmjs.org/';
const MAIN = 'nest-ultrafast';

const { values } = parseArgs({
  options: {
    manifest: { type: 'string', default: 'target/npm/manifest.json' },
    tag: { type: 'string' },
    publish: { type: 'boolean', default: false },
  },
});

function fail(message) {
  console.error(`publish: ${message}`);
  process.exit(1);
}

function npm(args, options = {}) {
  return execFileSync('npm', args, { encoding: 'utf8', ...options });
}

/** Whether `name@version` is on the registry already. */
function published(name, version) {
  try {
    return npm(['view', `${name}@${version}`, 'version', '--registry', REGISTRY], { stdio: ['ignore', 'pipe', 'ignore'] }).trim() === version;
  } catch {
    // E404: neither the package nor the version exists.
    return false;
  }
}

const manifestFile = resolve(values.manifest);
const manifest = JSON.parse(readFileSync(manifestFile, 'utf8'));
const { version, packages } = manifest;
if (values.tag !== undefined && values.tag !== `v${version}`) fail(`the tag ${values.tag} does not match the packed version ${version}`);
if (packages.at(-1)?.name !== MAIN || packages.slice(0, -1).some(({ name }) => !name.startsWith('@nest-ultrafast/'))) {
  fail(`${manifestFile} must list the @nest-ultrafast/* packages first and ${MAIN} last`);
}
for (const { tarball } of packages) {
  if (!existsSync(join(dirname(manifestFile), tarball))) fail(`missing ${tarball} next to ${manifestFile}`);
}
const distTag = version.includes('-') ? 'next' : 'latest';

if (values.publish) {
  if (process.env.GITHUB_ACTIONS !== 'true') fail('--publish runs only in GitHub Actions (the release workflow); run without it for a dry run');
  const [major, minor, patch] = npm(['--version']).trim().split('.').map(Number);
  if (major < 11 || (major === 11 && (minor < 5 || (minor === 5 && patch < 1)))) {
    fail(`npm ${npm(['--version']).trim()} cannot publish with trusted publishing; use npm 11.5.1 or newer`);
  }
}

const mode = values.publish ? 'publishing' : 'dry run of publishing';
console.log(`publish: ${mode} ${packages.length} packages of version ${version} (dist-tag ${distTag}) to ${REGISTRY}`);
for (const { name, tarball } of packages) {
  const file = join(dirname(manifestFile), tarball);
  if (published(name, version)) {
    console.log(`publish: ${name}@${version} is on the registry already; skipped`);
    continue;
  }
  const args = ['publish', file, '--access', 'public', '--tag', distTag, '--registry', REGISTRY];
  if (values.publish) args.push('--provenance');
  else args.push('--dry-run');
  console.log(`publish: npm ${args.join(' ')}`);
  npm(args, { stdio: 'inherit' });
}
console.log(`publish: ${values.publish ? 'published' : 'dry run passed for'} ${packages.map(({ name }) => name).join(', ')}`);
