#!/usr/bin/env node
// Assembles the npm packages of one release and packs them (docs/architecture.md,
// Distribution):
//
//   node scripts/npm/pack.mjs [--bin-dir dist-bin] [--out target/npm] [--platforms all|a,b]
//
// Input: <bin-dir>/<platform>/{nest-ultrafast,nest-ultrafast-engine}, release builds of
// the CLI and the engine for each platform (names in npm/nest-ultrafast/lib/platforms.json).
// By default every platform directory present is packed; `--platforms all` requires all of
// them (the release does this).
// Output: <out>/packages/<package>/ (the assembled package), <out>/<name>-<version>.tgz
// (`npm pack`), and <out>/manifest.json listing the tarballs in publish order: the
// platform packages, then `nest-ultrafast`, which pins them.
//
// The version is the Cargo workspace version, the one source: it is stamped into every
// package.json here. Each binary is checked to be an executable for its platform (Mach-O
// or ELF, cpu, and on Linux glibc vs musl), and the CLI that can run here must print that
// version.

import { execFileSync } from 'node:child_process';
import { chmodSync, cpSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join, relative, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';

import { PLATFORMS, SCOPE, detectPlatform } from '../../npm/nest-ultrafast/lib/platform.mjs';

const repo = resolve(dirname(fileURLToPath(import.meta.url)), '../..');
const MAIN = 'nest-ultrafast';
const BINARIES = ['nest-ultrafast', 'nest-ultrafast-engine'];

function fail(message) {
  console.error(`pack: ${message}`);
  process.exit(1);
}

/** `version` of `[workspace.package]` in the root Cargo.toml. */
export function workspaceVersion(toml) {
  const section = toml.split(/^\[/m).find((part) => part.startsWith('workspace.package]'));
  const version = section?.match(/^version\s*=\s*"([^"]+)"/m)?.[1];
  if (!version) throw new Error('no version in [workspace.package] of Cargo.toml');
  return version;
}

/**
 * What the executable `bytes` is built for, as far as the package fields go:
 * { os, cpu, libc? }, or a string saying why it is none of ours.
 */
export function binaryKind(bytes) {
  const u16 = (at) => bytes.readUInt16LE(at);
  const u32 = (at) => bytes.readUInt32LE(at);
  const u64 = (at) => Number(bytes.readBigUInt64LE(at));
  if (bytes.length < 64) return 'too short for an executable';
  if (bytes.readUInt32BE(0) === 0xcafebabe) return 'a universal (fat) Mach-O; ship one thin binary per cpu';
  if (u32(0) === 0xfeedfacf) {
    const cpu = { 0x0100000c: 'arm64', 0x01000007: 'x64' }[u32(4)];
    return cpu ? { os: 'darwin', cpu } : `a Mach-O for cpu type 0x${u32(4).toString(16)}`;
  }
  if (bytes.readUInt32BE(0) === 0x7f454c46) {
    if (bytes[4] !== 2 || bytes[5] !== 1) return 'an ELF that is not 64-bit little-endian';
    const cpu = { 62: 'x64', 183: 'arm64' }[u16(18)];
    if (!cpu) return `an ELF for machine ${u16(18)}`;
    // PT_INTERP names the dynamic loader: glibc's ld-linux, or none for a static musl build.
    let interpreter = null;
    const [phoff, phentsize, phnum] = [u64(32), u16(54), u16(56)];
    for (let i = 0; i < phnum; i++) {
      const header = phoff + i * phentsize;
      if (u32(header) === 3) {
        const [offset, size] = [u64(header + 8), u64(header + 32)];
        interpreter = bytes.subarray(offset, offset + size).toString('latin1').replace(/\0+$/, '');
      }
    }
    if (interpreter === null || interpreter.includes('ld-musl')) return { os: 'linux', cpu, libc: 'musl' };
    if (interpreter.includes('ld-linux')) return { os: 'linux', cpu, libc: 'glibc' };
    return `an ELF with the loader ${interpreter}`;
  }
  if (bytes.toString('latin1', 0, 2) === 'MZ') return 'a Windows executable; win32 is not a supported platform';
  return 'not an executable';
}

function checkBinary(file, platform) {
  const want = PLATFORMS[platform];
  const kind = binaryKind(readFileSync(file));
  const ok = typeof kind === 'object' && kind.os === want.os && kind.cpu === want.cpu && kind.libc === want.libc;
  if (!ok) {
    const found = typeof kind === 'object' ? `${kind.os} ${kind.cpu}${kind.libc ? ` ${kind.libc}` : ''}` : kind;
    fail(`${relative(repo, file)} is ${found}, not a ${platform} binary (${want.rust})`);
  }
}

function writeJson(file, value) {
  writeFileSync(file, `${JSON.stringify(value, null, 2)}\n`);
}

function readJson(file) {
  return JSON.parse(readFileSync(file, 'utf8'));
}

function npmPack(dir, out) {
  const [result] = JSON.parse(execFileSync('npm', ['pack', '--json', '--pack-destination', out], { cwd: dir, encoding: 'utf8' }));
  return { file: join(out, result.filename), size: result.size, unpackedSize: result.unpackedSize, entries: result.entryCount };
}

function main() {
  const { values } = parseArgs({
    options: {
      'bin-dir': { type: 'string', default: 'dist-bin' },
      out: { type: 'string', default: 'target/npm' },
      platforms: { type: 'string' },
    },
  });
  const binDir = resolve(values['bin-dir']);
  const out = resolve(values.out);
  const version = workspaceVersion(readFileSync(join(repo, 'Cargo.toml'), 'utf8'));
  const typescript = readJson(join(repo, 'frontend/package.json')).dependencies.typescript;
  if (!/^\d+\.\d+\.\d+$/.test(typescript)) fail(`frontend/package.json must pin typescript exactly, not ${typescript}`);

  const present = existsSync(binDir) ? readdirSync(binDir, { withFileTypes: true }).filter((e) => e.isDirectory()).map((e) => e.name) : [];
  for (const name of present) {
    if (!Object.hasOwn(PLATFORMS, name)) fail(`${relative(repo, join(binDir, name))}: no platform is called ${name} (${Object.keys(PLATFORMS).join(', ')})`);
  }
  let platforms;
  if (values.platforms === 'all') platforms = Object.keys(PLATFORMS);
  else if (values.platforms) platforms = values.platforms.split(',');
  else platforms = Object.keys(PLATFORMS).filter((name) => present.includes(name));
  if (platforms.length === 0) fail(`no binaries in ${relative(repo, binDir) || binDir}/<platform>/`);
  for (const name of platforms) {
    if (!Object.hasOwn(PLATFORMS, name)) fail(`no platform is called ${name} (${Object.keys(PLATFORMS).join(', ')})`);
  }

  let host = null;
  try {
    host = detectPlatform();
  } catch {
    // Packing on a machine without a package of its own is fine; nothing runs here.
  }

  rmSync(out, { recursive: true, force: true });
  mkdirSync(join(out, 'packages'), { recursive: true });
  const license = join(repo, 'LICENSE');
  const packed = [];

  const template = readJson(join(repo, 'npm/platform/package.json'));
  const readme = readFileSync(join(repo, 'npm/platform/README.md'), 'utf8');
  for (const platform of platforms) {
    const { os, cpu, libc } = PLATFORMS[platform];
    const name = `${SCOPE}/${platform}`;
    const dir = join(out, 'packages', name);
    mkdirSync(join(dir, 'bin'), { recursive: true });
    for (const binary of BINARIES) {
      const from = join(binDir, platform, binary);
      if (!existsSync(from)) fail(`missing ${relative(repo, from)}`);
      checkBinary(from, platform);
      cpSync(from, join(dir, 'bin', binary));
      chmodSync(join(dir, 'bin', binary), 0o755);
    }
    if (platform === host) {
      const printed = execFileSync(join(dir, 'bin/nest-ultrafast'), ['--version'], { encoding: 'utf8' }).trim();
      if (printed !== `nest-ultrafast ${version}`) fail(`${platform}'s CLI prints "${printed}", but the workspace version is ${version}`);
    }
    const fill = (text) => text.replaceAll('{platform}', platform);
    writeJson(join(dir, 'package.json'), {
      name,
      version,
      ...template,
      description: fill(template.description),
      os: [os],
      cpu: [cpu],
      ...(libc ? { libc: [libc] } : {}),
    });
    writeFileSync(join(dir, 'README.md'), fill(readme));
    cpSync(license, join(dir, 'LICENSE'));
    packed.push({ name, platform, ...npmPack(dir, out) });
  }

  // The main package: launcher, platform table, frontend (only what runs), README, LICENSE.
  const dir = join(out, 'packages', MAIN);
  const source = join(repo, 'npm', MAIN);
  for (const part of ['bin', 'lib']) cpSync(join(source, part), join(dir, part), { recursive: true });
  cpSync(join(repo, 'frontend/index.mjs'), join(dir, 'frontend/index.mjs'));
  cpSync(join(repo, 'frontend/lib'), join(dir, 'frontend/lib'), { recursive: true });
  chmodSync(join(dir, 'bin/nest-ultrafast.mjs'), 0o755);
  const main = readJson(join(source, 'package.json'));
  writeJson(join(dir, 'package.json'), {
    name: main.name,
    version,
    ...main,
    dependencies: { typescript },
    // Every platform, pinned exactly, whether or not this run packed it: npm installs the
    // one whose os/cpu/libc match.
    optionalDependencies: Object.fromEntries(Object.keys(PLATFORMS).map((platform) => [`${SCOPE}/${platform}`, version])),
  });
  cpSync(join(repo, 'README.md'), join(dir, 'README.md'));
  cpSync(license, join(dir, 'LICENSE'));
  packed.push({ name: MAIN, ...npmPack(dir, out) });

  const manifest = {
    version,
    packages: packed.map(({ name, platform, file }) => ({ name, ...(platform ? { platform } : {}), tarball: relative(out, file) })),
  };
  writeJson(join(out, 'manifest.json'), manifest);
  for (const { name, file, size, unpackedSize, entries } of packed) {
    console.log(`${name}@${version}: ${relative(process.cwd(), file)} (${size} bytes, ${unpackedSize} unpacked, ${entries} files)`);
  }
  console.log(`manifest: ${relative(process.cwd(), join(out, 'manifest.json'))}`);
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) main();
