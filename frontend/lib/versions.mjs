// The version policy (docs/architecture.md#version-policy): what is installed must be a
// version nest-ultrafast was difftested against, or a newer one before the next major
// (for a 0.x package: before the next minor), which the daily drift workflow runs the
// difftest against. Nest core (`NEST_CORE`, checked where the application calls
// `NestFactory.create()`), every supported package (packages/index.mjs) and the npm
// packages either of them runs and the runtime reproduces by hand are read from the
// installed `package.json`, resolved as Node loads them.
//
// One spec syntax, read by the translator too
// (crates/nest-ultrafast-translate/src/packages/mod.rs, `version_matches`):
//
//   '1.54.0'            exactly this version
//   '>=12.1.1 <13.0.0'  a release from 12.1.1 up to, not including, 13.0.0
//
// A prerelease (`13.0.0-beta.1`, `12.7.0-rc.1`) is never in a range, and is an exact
// spec's version only when the spec names it. Build metadata (`+build.5`) is ignored,
// as semver orders versions.

import fs from 'node:fs';
import path from 'node:path';

/** NestJS itself. Nest loads `@nestjs/common` and `@nestjs/platform-express` from `@nestjs/core`. */
const NEST = '>=12.5.0 <13.0.0';

/**
 * Releases inside a supported range that changed what an application in the subset
 * does. The runtime reproduces the release that fixed it and later ones; under an older
 * installed release the frontend refuses each form that answers differently, naming
 * both versions (`installedBefore`). Measured by diffing the packages' `dist` between the
 * floor and the fixing release and probing each change against real Nest; the floor
 * drift job (.github/workflows/drift.yml) runs the difftest at the floors.
 *
 * Differences below a fixing release that the subset cannot reach (docs/diagnostics.md,
 * "Releases before a fix") are not listed: `@Res()` of an overriding method inheriting the
 * `passthrough` of the method it overrides (@nestjs/common 12.6.0; decorated methods of
 * a base class are NU0001/NU0007), the response a custom parameter decorator returns going
 * through its pipes (@nestjs/core 12.6.0; a decorator cannot read `request.res`), and
 * `normalizePath` of a path starting with `{/` (@nestjs/common 12.6.0; only `RouterModule`
 * calls it, and optional groups in routes are NU0002).
 */
export const FIXED_IN = {
  // middleware/utils.js `compileExcludedPath`: an excluded path of `app.setGlobalPrefix()`
  // is compiled as written, with its trailing slash (an empty one as `` rather than `/`),
  // so `'health/'` excludes no route, which Nest registers without one.
  excludeTrailingSlash: { specifier: '@nestjs/core', version: '12.6.1' },
  // utils/get-schema-path.util.js: `getSchemaPath(X)` reads `.name` of the last
  // `@ApiSchema()` options of X, and `refs(x)` reads `x.name`, without `?.`: a TypeError
  // when the class is defined for an `@ApiSchema()` without options, or a null `refs` model.
  schemaPathReads: { specifier: '@nestjs/swagger', version: '12.1.3' },
  // M17 (packages/schedule.mjs, packages/throttler.mjs): the forms each refuses below
  // the fixing release. Not read yet: both packages are still PENDING_PACKAGES
  // (packages/index.mjs), refused as unsupported at every version.
  //
  // scheduler.orchestrator.js: a cron job's `initialDelay` timer starts the job only
  // if it is still the job registered under its name (`getCronJob(key) === cronJob`).
  scheduleInitialDelay: { specifier: '@nestjs/schedule', version: '12.0.2' },
  // scheduler.orchestrator.js: `beforeApplicationShutdown` returns `closeCronJobs()`,
  // which awaits `stop()` of every job: shutdown waits for a running
  // `waitForCompletion` tick (before, the process exits without it).
  scheduleWaitForCompletion: { specifier: '@nestjs/schedule', version: '12.0.3' },
  // schedule.explorer.js: `wrapper.isAlias` is skipped, so a class also provided through
  // `useExisting` registers its jobs once (before, an unnamed job ran twice and a named
  // one failed the start with "already exists").
  scheduleAliasedJobs: { specifier: '@nestjs/schedule', version: '12.0.4' },
  // throttler.guard.js `canActivate`: `skipIf` is awaited (before, a promise was truthy).
  throttlerAsyncSkipIf: { specifier: '@nestjs/throttler', version: '6.8.0' },
  // throttler.guard.js `handleRequest`: `lastIndex` of an `ignoreUserAgents` regular
  // expression is reset before each test (a global or sticky one alternated before).
  throttlerUserAgentLastIndex: { specifier: '@nestjs/throttler', version: '6.8.0' },
  // throttler.guard.js: `limit`, `ttl` and `blockDuration` go through `toNumber` (a
  // string is converted, anything else not a number throws `Invalid "ttl" for the "x"
  // throttler`), and their fallbacks are `??` instead of `||`, so `0` counts.
  throttlerNumbers: { specifier: '@nestjs/throttler', version: '6.7.1' },
  // throttler.guard.js `onModuleInit`: an empty throttler list logs `WARN
  // [ThrottlerGuard] No throttlers are configured, so no request is limited. ...`.
  throttlerEmptyList: { specifier: '@nestjs/throttler', version: '6.7.1' },
};

/**
 * Releases inside a supported range that changed what an application in the subset
 * does, where the runtime reproduces the installed release instead of refusing the
 * older one (docs/diagnostics.md, "Releases before a fix"): the build reads the installed
 * version and the runtime answers as that release does. (multer's limits and file names,
 * @nestjs/platform-express 12.6.1 and 12.7.0, and `ParseFilePipe`, @nestjs/common 12.7.0,
 * are modelled the same way in packages/multer.mjs and parse-file-pipe.mjs.)
 */
export const MODELLED_IN = {
  // adapters/express-adapter.js: `useStaticAssets()`, which `SwaggerModule.setup()` calls
  // for swagger-ui-dist too, wraps `express.static` in `serveFiles()`, which passes a path
  // that is not in plain form (`isCanonicalFilePath`: a backslash, an empty, `.` or `..`
  // segment, an escaped `/`, `\`, letter, digit or `-._~`) on to the next handler.
  // `ServeStaticModule` mounts `express.static` itself and is not affected.
  serveFiles: { specifier: '@nestjs/platform-express', version: '12.7.0' },
  // M17, not read yet (see FIXED_IN). ip.js: the default tracker is
  // `normalizeIp(req.ip, ipv6SubnetPrefix)` (IPv4-mapped IPv6 as IPv4, other IPv6 masked
  // to /64); before, it was `req.ip` as it is.
  throttlerTracker: { specifier: '@nestjs/throttler', version: '6.7.0' },
  // throttler.service.js `increment`: an expired block is reset before the hit is
  // recorded (after it before, which differs for `limit: 0`).
  throttlerBlockOrder: { specifier: '@nestjs/throttler', version: '6.8.0' },
};

/**
 * Nest core as a spec like a package's (packages/index.mjs): `@nestjs/core` where
 * `NestFactory` is declared, and what it runs. Express's own dependencies (qs,
 * body-parser, router, path-to-regexp, ...) float under Express's caret ranges and are
 * left to the drift workflow (docs/architecture.md#version-policy).
 */
export const NEST_CORE = {
  specifier: '@nestjs/core',
  versions: [NEST],
  runtime: [
    ['@nestjs/common', NEST, '@nestjs/core'],
    ['@nestjs/platform-express', NEST, '@nestjs/core'],
    ['express', '>=5.3.0 <6.0.0', '@nestjs/platform-express'],
    // Observables in interceptors and handlers run on the runtime's own port (js/rx.rs).
    ['rxjs', '>=7.8.2 <8.0.0', '@nestjs/core'],
  ],
};

/**
 * What Nest's `ValidationPipe` loads from `@nestjs/common` (`loadPackage`): the runtime
 * reproduces class-validator's rules and class-transformer's `plainToInstance`.
 * `@nestjs/common`'s own version is `NEST_CORE`'s check.
 */
export const VALIDATION_PIPE = {
  specifier: '@nestjs/common',
  runtime: [
    ['class-validator', '>=0.15.1 <0.16.0', '@nestjs/common'],
    ['class-transformer', '>=0.5.1 <0.6.0', '@nestjs/common'],
  ],
};

/**
 * What `FileTypeValidator` loads from `@nestjs/common` when it reads a file's bytes
 * (without `skipMagicNumbersValidation`): file-type's `fileTypeFromBuffer()`, ported to
 * the runtime (packages/file_type). Every supported @nestjs/common pins file-type
 * exactly, and each of its minors changes what it detects, so it is supported at that
 * one version (docs/architecture.md#version-policy); the packages it reads the bytes
 * with float under its carets and take the usual ranges.
 */
export const FILE_TYPE_VALIDATOR = {
  specifier: '@nestjs/common',
  runtime: [
    ['file-type', '22.3.0', '@nestjs/common'],
    ['strtok3', '>=10.8.0 <11.0.0', 'file-type'],
    ['token-types', '>=6.2.0 <7.0.0', 'file-type'],
    ['@borewit/text-codec', '>=0.2.3 <0.3.0', 'token-types'],
    ['@tokenizer/inflate', '>=0.6.1 <0.7.0', 'file-type'],
    ['uint8array-extras', '>=1.6.0 <2.0.0', 'file-type'],
  ],
};

export const FILE_TYPE_HELP =
  "nest-ultrafast's `FileTypeValidator` detects a file's type as file-type 22.3.0 does (the version every supported @nestjs/common pins), read with strtok3 >=10.8.0 <11.0.0, token-types >=6.2.0 <7.0.0, @borewit/text-codec >=0.2.3 <0.3.0, @tokenizer/inflate >=0.6.1 <0.7.0 and uint8array-extras >=1.6.0 <2.0.0: the versions it was tested against";

/** What `ClassSerializerInterceptor` loads: class-transformer's `classToPlain`. */
export const CLASS_SERIALIZER = {
  specifier: '@nestjs/common',
  runtime: [['class-transformer', '>=0.5.1 <0.6.0', '@nestjs/common']],
};

export const NEST_HELP = `nest-ultrafast supports NestJS (@nestjs/common, @nestjs/core, @nestjs/platform-express) ${NEST} on express >=5.3.0 <6.0.0 and rxjs >=7.8.2 <8.0.0, class-validator >=0.15.1 <0.16.0 and class-transformer >=0.5.1 <0.6.0: the versions it was difftested against, up to the next major (0.x: the next minor)`;

const VERSION = /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-([0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*))?(?:\+[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?$/;

/** `{ release: [major, minor, patch], prerelease }` (prerelease null for a release), or null. */
function parseVersion(text) {
  const match = typeof text === 'string' ? VERSION.exec(text) : null;
  return match ? { release: match.slice(1, 4).map(Number), prerelease: match[4] ?? null } : null;
}

/** A release `a.b.c` (no prerelease, no build metadata) as `[a, b, c]`, or null. */
function parseRelease(text) {
  const parsed = parseVersion(text);
  return parsed && parsed.prerelease === null && !text.includes('+') ? parsed.release : null;
}

const compare = (a, b) => a.map((n, i) => n - b[i]).find((d) => d !== 0) ?? 0;

/** `{ low, high }` of a range spec `>=a.b.c <x.y.z`, or null. */
function parseRange(spec) {
  const match = /^>=(\S+) <(\S+)$/.exec(spec);
  const low = match && parseRelease(match[1]);
  const high = match && parseRelease(match[2]);
  return low && high && compare(low, high) < 0 ? { low, high } : null;
}

/** Whether `spec` is a spec at all: an exact version or a range of releases. */
export function isVersionSpec(spec) {
  return typeof spec === 'string' && (parseRange(spec) !== null || (!spec.startsWith('>=') && parseVersion(spec) !== null));
}

/**
 * Whether `spec` is the policy's range: from a tested release up to the next major, or
 * for 0.x up to the next minor (`>=12.1.1 <13.0.0`, `>=0.3.30 <0.4.0`).
 */
export function isTestedRange(spec) {
  const range = parseRange(spec);
  if (!range) return false;
  const [major, minor] = range.low;
  const ceiling = major === 0 ? [0, minor + 1, 0] : [major + 1, 0, 0];
  return compare(range.high, ceiling) === 0;
}

/** Whether the installed `version` is `spec` (see the top of this file). */
export function versionMatches(spec, version) {
  const at = parseVersion(version);
  if (!at) return false;
  const range = parseRange(spec);
  if (range) return at.prerelease === null && compare(range.low, at.release) <= 0 && compare(at.release, range.high) < 0;
  if (spec.startsWith('>=')) return false;
  const exact = parseVersion(spec);
  return exact !== null && compare(exact.release, at.release) === 0 && exact.prerelease === at.prerelease;
}

/**
 * The version installed in `dir` when it is a release (or a prerelease) before the
 * release `fixed` (`FIXED_IN`), else null: also when nothing readable is installed, which
 * the version policy reports itself.
 */
export function installedBefore(dir, fixed) {
  const version = dir ? readVersion(dir) : null;
  const at = parseVersion(version);
  const release = parseRelease(fixed);
  if (!at || !release) return null;
  const order = compare(at.release, release);
  return order < 0 || (order === 0 && at.prerelease !== null) ? version : null;
}

/** The `version` of the package installed in `dir`, or null. */
export function readVersion(dir) {
  try {
    return JSON.parse(fs.readFileSync(path.join(dir, 'package.json'), 'utf8')).version ?? null;
  } catch {
    return null;
  }
}

/** Node's lookup of a bare specifier from `dir`: `node_modules/<name>` upwards. */
export function resolvePackageDir(dir, name) {
  for (let current = dir; ; current = path.dirname(current)) {
    if (path.basename(current) !== 'node_modules') {
      const candidate = path.join(current, 'node_modules', name);
      if (fs.existsSync(path.join(candidate, 'package.json'))) return candidate;
    }
    if (path.dirname(current) === current) return null;
  }
}

/**
 * Where Node resolves the dependencies of the package installed in `dir` from: its real
 * path. pnpm links `node_modules/<name>` to `node_modules/.pnpm/<name>@<version>/node_modules/<name>`,
 * whose siblings are that package's own dependencies; a walk from the link would miss them
 * and find whatever an ancestor `node_modules` holds instead. (Node's `--preserve-symlinks`
 * belongs to the command that starts the application, which the build does not see.)
 */
function realDir(dir) {
  try {
    return fs.realpathSync(dir);
  } catch {
    return dir;
  }
}

/**
 * The installed directory of the package `name` whose declaration file is `fileName`
 * (`.../node_modules/<name>/...`), or null.
 */
export function packageDirOf(fileName, name) {
  const file = fileName.split(path.sep).join('/');
  const marker = `/node_modules/${name}/`;
  const at = file.lastIndexOf(marker);
  return at === -1 ? null : file.slice(0, at + marker.length - 1);
}

/**
 * The version policy for `spec` (`{ specifier, versions, runtime }`) installed in
 * `dir`: the package must be installed in one of `versions` (when given), and each of `runtime`'s
 * `[name, version spec (or a list of them, any of which), from]` too, resolved as Node loads it from the package named
 * `from` (the spec's own package or an earlier entry; default: the entry before). A
 * message, or null.
 */
export function checkVersions(spec, dir) {
  const version = readVersion(dir);
  if (spec.versions && !spec.versions.some((s) => versionMatches(s, version))) {
    return `${spec.specifier} ${version ?? '(unknown version)'} is installed; nest-ultrafast supports ${spec.versions.join(', ')}`;
  }
  const dirs = new Map([[spec.specifier, dir]]);
  let previous = dir;
  for (const [name, wanted, from] of spec.runtime ?? []) {
    const start = from === undefined ? previous : dirs.get(from);
    if (start === undefined) throw new Error(`${spec.specifier}: \`${name}\` is loaded from \`${from}\`, which comes later`);
    const found = resolvePackageDir(realDir(start), name);
    if (!found) return `${spec.specifier} needs \`${name}\`, which is not installed where Node would load it from`;
    const installed = readVersion(found);
    const specs = Array.isArray(wanted) ? wanted : [wanted];
    if (!specs.some((s) => versionMatches(s, installed))) {
      return `${spec.specifier} runs ${name} ${installed ?? '(unknown version)'}, which nest-ultrafast does not reproduce: it supports ${name} ${specs.join(' or ')}`;
    }
    dirs.set(name, found);
    previous = found;
  }
  return null;
}
