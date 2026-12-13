// Which @nest-ultrafast/<platform> package holds the binaries for this machine, and where
// its CLI is. The launcher (bin/nest-ultrafast.mjs) runs that CLI; the CLI finds the
// engine next to itself and the frontend in this package (docs/architecture.md,
// Distribution). Everything is a parameter so that tests can play another machine.

import { existsSync, readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, join } from 'node:path';

/** Platform name -> { os, cpu, libc?, rust }: the packages this release has. */
export const PLATFORMS = JSON.parse(readFileSync(new URL('./platforms.json', import.meta.url), 'utf8'));

export const SCOPE = '@nest-ultrafast';

/** An environment the launcher cannot serve; the message says what to do. */
export class LauncherError extends Error {}

/**
 * The C library of this Linux, decided the way npm decides which `libc` packages to
 * install (npm-install-checks): /usr/bin/ldd first, then Node's diagnostic report. The
 * launcher must pick the package npm installed.
 */
export function detectLibc({ readLdd = () => readFileSync('/usr/bin/ldd', 'utf8'), report = nodeReport } = {}) {
  let ldd;
  try {
    ldd = readLdd();
  } catch {
    ldd = undefined;
  }
  if (ldd !== undefined) {
    if (ldd.includes('musl')) return 'musl';
    if (ldd.includes('GNU C Library')) return 'glibc';
    return null;
  }
  const { header, sharedObjects } = report();
  if (header?.glibcVersionRuntime) return 'glibc';
  if (Array.isArray(sharedObjects) && sharedObjects.some((file) => file.includes('libc.musl-') || file.includes('ld-musl-'))) {
    return 'musl';
  }
  return null;
}

function nodeReport() {
  const excluded = process.report.excludeNetwork;
  process.report.excludeNetwork = true;
  try {
    return process.report.getReport();
  } finally {
    process.report.excludeNetwork = excluded;
  }
}

/** The platform name of this machine, or a LauncherError when there is no package for it. */
export function detectPlatform({ platform = process.platform, arch = process.arch, libc = detectLibc } = {}) {
  if (platform === 'win32') {
    throw new LauncherError(
      'Windows is not supported yet: the runtime does not handle shutdown signals there, so ' +
        "enableShutdownHooks() would silently never run the application's hooks. Use WSL2 " +
        '(the linux packages) or Docker; native Windows is planned.',
    );
  }
  let name = `${platform}-${arch}`;
  if (platform === 'linux') {
    const family = libc();
    if (family !== 'glibc' && family !== 'musl') {
      throw new LauncherError(
        'cannot tell whether this Linux uses glibc or musl (neither /usr/bin/ldd nor ' +
          "Node's report says), so nest-ultrafast cannot pick its binaries.",
      );
    }
    name += family === 'glibc' ? '-gnu' : '-musl';
  }
  if (!Object.hasOwn(PLATFORMS, name)) {
    throw new LauncherError(
      `nest-ultrafast has no binaries for ${name}; it ships for ${Object.keys(PLATFORMS).join(', ')}. ` +
        'Build it from a checkout of https://github.com/junjuny0227/nest-ultrafast instead.',
    );
  }
  return name;
}

const require = createRequire(import.meta.url);

/** The CLI binary in the installed package for this machine. */
export function binaryPath({ resolve = require.resolve, exists = existsSync, ...machine } = {}) {
  const name = detectPlatform(machine);
  const pkg = `${SCOPE}/${name}`;
  let root;
  try {
    root = dirname(resolve(`${pkg}/package.json`));
  } catch {
    throw new LauncherError(
      `the binaries for this machine are in ${pkg}, which is not installed. npm installs it ` +
        'with nest-ultrafast, as the optional dependency that matches this os, cpu and libc: ' +
        'install again without --omit=optional (or --no-optional), and do not reuse a ' +
        'node_modules copied from another platform.',
    );
  }
  const binary = join(root, 'bin', 'nest-ultrafast');
  if (!exists(binary)) {
    throw new LauncherError(`${pkg} at ${root} has no bin/nest-ultrafast; install nest-ultrafast again.`);
  }
  return binary;
}
