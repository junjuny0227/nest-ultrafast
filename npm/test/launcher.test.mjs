// The launcher's choice of platform package, on machines it plays:
//   node --test npm/test/launcher.test.mjs
import assert from 'node:assert/strict';
import { test } from 'node:test';

import { LauncherError, PLATFORMS, binaryPath, detectLibc, detectPlatform } from '../nest-ultrafast/lib/platform.mjs';

const glibcLdd = () => '#! /bin/bash\n# ldd for GNU C Library\n';
const muslLdd = () => '#!/bin/sh\nexec /lib/ld-musl-x86_64.so.1 --list -- "$@"\n';
const noLdd = () => {
  throw new Error('ENOENT');
};

test('every package a machine can pick is in the table', () => {
  const machines = [
    ['darwin', 'arm64', null, 'darwin-arm64'],
    ['darwin', 'x64', null, 'darwin-x64'],
    ['linux', 'x64', 'glibc', 'linux-x64-gnu'],
    ['linux', 'arm64', 'glibc', 'linux-arm64-gnu'],
    ['linux', 'x64', 'musl', 'linux-x64-musl'],
    ['linux', 'arm64', 'musl', 'linux-arm64-musl'],
  ];
  for (const [platform, arch, libc, name] of machines) {
    assert.equal(detectPlatform({ platform, arch, libc: () => libc }), name);
    const entry = PLATFORMS[name];
    assert.deepEqual([entry.os, entry.cpu, entry.libc ?? null], [platform, arch, libc]);
  }
  assert.deepEqual(Object.keys(PLATFORMS).sort(), machines.map((m) => m[3]).sort());
});

test('glibc and musl are told apart the way npm does', () => {
  assert.equal(detectLibc({ readLdd: glibcLdd }), 'glibc');
  assert.equal(detectLibc({ readLdd: muslLdd }), 'musl');
  assert.equal(detectLibc({ readLdd: () => 'something else' }), null);
  // No /usr/bin/ldd (distroless, scratch): Node's report.
  assert.equal(detectLibc({ readLdd: noLdd, report: () => ({ header: { glibcVersionRuntime: '2.39' } }) }), 'glibc');
  assert.equal(detectLibc({ readLdd: noLdd, report: () => ({ header: {}, sharedObjects: ['/lib/ld-musl-aarch64.so.1'] }) }), 'musl');
  assert.equal(detectLibc({ readLdd: noLdd, report: () => ({ header: {}, sharedObjects: [] }) }), null);
});

test('Windows gets a clear message, not a binary', () => {
  assert.throws(
    () => detectPlatform({ platform: 'win32', arch: 'x64' }),
    (error) => error instanceof LauncherError && /^Windows is not supported yet: .* Use WSL2 \(the linux packages\) or Docker; native Windows is planned\.$/.test(error.message),
  );
});

test('a machine without a package is named, with the ones there are', () => {
  for (const [platform, arch, libc] of [
    ['freebsd', 'x64', null],
    ['linux', 'ia32', 'glibc'],
    ['darwin', 'ppc64', null],
  ]) {
    assert.throws(
      () => detectPlatform({ platform, arch, libc: () => libc }),
      (error) => error instanceof LauncherError && error.message.startsWith(`nest-ultrafast has no binaries for ${platform}-${arch}`) && error.message.includes('darwin-arm64, darwin-x64, linux-x64-gnu'),
    );
  }
  assert.throws(() => detectPlatform({ platform: 'linux', arch: 'x64', libc: () => null }), /cannot tell whether this Linux uses glibc or musl/);
});

test('the binary is bin/nest-ultrafast of the installed package, or a clear error', () => {
  const machine = { platform: 'linux', arch: 'arm64', libc: () => 'musl' };
  const resolve = (request) => {
    assert.equal(request, '@nest-ultrafast/linux-arm64-musl/package.json');
    return '/app/node_modules/@nest-ultrafast/linux-arm64-musl/package.json';
  };
  assert.equal(binaryPath({ ...machine, resolve, exists: () => true }), '/app/node_modules/@nest-ultrafast/linux-arm64-musl/bin/nest-ultrafast');
  assert.throws(() => binaryPath({ ...machine, resolve, exists: () => false }), /has no bin\/nest-ultrafast; install nest-ultrafast again/);
  const missing = () => {
    throw Object.assign(new Error('not found'), { code: 'MODULE_NOT_FOUND' });
  };
  assert.throws(
    () => binaryPath({ ...machine, resolve: missing }),
    (error) => error instanceof LauncherError && error.message.startsWith('the binaries for this machine are in @nest-ultrafast/linux-arm64-musl, which is not installed'),
  );
});
