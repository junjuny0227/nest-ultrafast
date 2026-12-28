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
const NEST = '>=12.0.0 <13.0.0';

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
  // M18 (Nest core from 12.0.0): file uploads below 12.5.0 stay refused. multer 2.2.0,
  // 2.3.0 and 2.4.0 (pinned by @nestjs/platform-express 12.0.0, 12.0.2 and 12.0.3) and
  // Nest's wrapper of it (multer.utils.js, the interceptors) answer differently: other
  // messages (`Unexpected field`), other limits (a file of exactly `fileSize` is a 413).
  // packages/multer.mjs refuses `FileInterceptor` & co. and `MulterModule`.
  multerUploads: { specifier: '@nestjs/platform-express', version: '12.5.0' },
  // pipes/file/parse-file.pipe.js (12.0.2, 12.5.0) and its validators
  // (file-type.validator.js 12.1.3, 12.2.0, 12.3.0): parse-file-pipe.mjs refuses
  // `ParseFilePipe` and its validators below it.
  parseFilePipe: { specifier: '@nestjs/common', version: '12.5.0' },
  // `FileTypeValidator`'s byte detection: @nestjs/common pins file-type exactly, 22.3.0
  // from 12.3.3 on (22.0.2, 22.1.0, 22.1.1 and 22.2.0 before, each detecting other
  // types), which is the one the runtime ports (`FILE_TYPE_VALIDATOR`).
  fileTypeDetection: { specifier: '@nestjs/common', version: '12.3.3' },
  // pipes/parse-uuid.pipe.js: `version` 1, 2, 6 and 8 have a pattern, and `'all'` reads
  // `uuid is expected`; before, those versions have none (every value fails `uuid v 1
  // is expected`) and `'all'` reads `uuid v all is expected`. The older .d.ts types
  // `version` as `'3' | '4' | '5' | '7'`, so only a cast reaches it; collect.mjs refuses
  // those options.
  uuidVersions: { specifier: '@nestjs/common', version: '12.1.2' },
  // services/logger.service.js: a `Logger` follows levels set after its first use; before,
  // each `Logger` keeps the levels its own `ConsoleLogger` got at its first call (R7,
  // reproduced per context and `timestamp` option). Two `Logger`s with one context and
  // option, or one made anew on each call, cannot be told apart that way once the
  // application sets log levels: collect.mjs refuses them.
  loggerInstances: { specifier: '@nestjs/common', version: '12.1.1' },
  // M23: an application on `new FastifyAdapter()` needs these three (`PLATFORM_FASTIFY`
  // says what differs before); fastify.mjs refuses the adapter below any of them. Nest's
  // packages are measured together, at one release.
  fastifyAdapter: { specifier: '@nestjs/platform-fastify', version: '12.6.2' },
  fastifyCore: { specifier: '@nestjs/core', version: '12.6.2' },
  fastifyCommon: { specifier: '@nestjs/common', version: '12.6.2' },
  // adapters/ws-adapter.js and what it runs (M24): before, the adapter answers handshakes,
  // limits and closes clients in other ways. gateways.mjs refuses every gateway.
  gateways: { specifier: '@nestjs/websockets', version: '12.5.0' },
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
  // M18, Nest core below 12.5.0: the switches of the `releases` record (`RELEASES`,
  // `releasesOf`), each true when every package it names (`specifier`, and `also`) is
  // installed at the fixing release or later. The runtime reads them
  // (crates/nest-ultrafast-runtime/src/releases.rs) and never a version.
  //
  // R1 adapters/express-adapter.js `setNotFoundHandler()` mounts Nest's 404 handler under
  // the prefix normalized (`normalizePrefix()`: `/api`); before, as written, and
  // `app.use('api', ...)` never matches: an unmatched request under a prefix without a
  // leading slash gets Express's HTML 404.
  prefixNotFound: { specifier: '@nestjs/platform-express', version: '12.0.2' },
  // R2 router/routes-resolver.js `getExcludedRoutePaths()` hands the excluded paths to
  // the adapter, whose `setNotFoundHandler()` mounts the 404 handler on each: before
  // (in either package), an excluded path no route matches gets Express's HTML 404.
  excludedNotFound: { specifier: '@nestjs/core', also: ['@nestjs/platform-express'], version: '12.1.3' },
  // R3 exceptions/*.exception.js: the built-in subclasses of `HttpException` pass
  // `errorCode` of their options to `createBody()`; before, the body has none.
  builtinErrorCode: { specifier: '@nestjs/common', version: '12.0.2' },
  // R4 pipes/parse-uuid.pipe.js: `version: '3'` requires the RFC variant `[89AB]`.
  uuidV3Variant: { specifier: '@nestjs/common', version: '12.0.2' },
  // R4 pipes/parse-uuid.pipe.js: `'all'` (the default) is a v1-v8 UUID with the RFC
  // variant, or the nil or max UUID; before, any 8-4-4-4-12 hexadecimal string.
  uuidAll: { specifier: '@nestjs/common', version: '12.0.3' },
  // R5-R7 services/console-logger.service.js, logger.service.js: `fatal` goes to stderr
  // with its stack read (before: stdout, like `log`), `NEST_LOG_LEVEL` sets the default
  // levels (before: ignored), and a `Logger` follows levels set after its first use.
  consoleLogger1211: { specifier: '@nestjs/common', version: '12.1.1' },
  // R8 services/console-logger.service.js: how `error(message, x)` tells a stack from a
  // context (one argument first, an `undefined` second argument, the stack regex).
  loggerArgs: { specifier: '@nestjs/common', version: '12.2.0' },
  // R9 utils/strip-proto-keys.util.js: a `constructor` key with a falsy value is stripped
  // from a `ValidationPipe` body too (before, it survives).
  stripFalsyConstructor: { specifier: '@nestjs/common', version: '12.2.0' },
  // R10 express 5.3.0 (@nestjs/platform-express 12.2.0 and later pin it; read from express
  // itself, as overrides can mix): `res.redirect()`'s HTML document, `res.send()`'s
  // Content-Type through content-type 2 (1.0.5: `charset` first, and throws for types 2.x
  // takes), and no Content-Length beside a Transfer-Encoding.
  express53: { specifier: 'express', version: '5.3.0' },
  // R11 injector/injector.js: a provider's hierarchy level counts its property-injected
  // dependencies too (`Math.max(depth, propertiesDepth) + 1`), which orders the hooks.
  propertyHierarchy: { specifier: '@nestjs/core', version: '12.4.1' },
  // R12 nest-application(-context).js `init()`: a failed `init()` flushes the lines
  // `bufferLogs` kept (before, they are lost).
  flushOnInitFailure: { specifier: '@nestjs/core', version: '12.1.3' },
  // R13 nest-application.js `init()` flushes the buffered lines (before, only the
  // callback of the server's `listen()` did): an application logger that throws while
  // they are replayed makes `app.listen()` reject; before, the throw is uncaught in the
  // listen callback. Probed (M18 n0) with difftest/apps/bootstrap-app-logger and
  // `THROW_ON`: no `listen failed:` line at 12.0.2 and 12.1.0, one at 12.1.1-12.1.3.
  listenFlush: { specifier: '@nestjs/core', version: '12.1.1' },
  // R3 (core's part, found by b5) exceptions/base-exception-filter.js: the body of an
  // `HttpException` whose response is not an object (`new HttpException('plain', 409,
  // { errorCode })`) gets `errorCode` (`exception.errorCode`); before, only `statusCode`
  // and `message`. Keyed on @nestjs/core, not @nestjs/common (`builtinErrorCode`):
  // overrides can mix them.
  filterErrorCode: { specifier: '@nestjs/core', version: '12.0.2' },
  // U2 adapters/express-adapter.js `reply()`: a Content-Type set before Nest's reply is
  // JSON when its media type, lower-cased, starts with `application/json` or ends with
  // `+json` (`isJsonContentType`), and such a type is kept (`application/problem+json`);
  // before, only a header that starts with `application/json` as written is, and any
  // other is replaced by `application/json` with the warning `Content-Type doesn't match
  // Reply body, ...` (`Application/JSON`, `application/problem+json`).
  jsonContentType: { specifier: '@nestjs/platform-express', version: '12.1.2' },
  // U2 adapters/express-adapter.js `reply()`: the warning (and `application/json`) also
  // for an object body without a `statusCode` of its own when the reply's status is 400
  // or more (`new HttpException({ ... }, 404)`); before, only for a body whose
  // `statusCode` is 400 or more.
  objectBodyWarning: { specifier: '@nestjs/platform-express', version: '12.2.0' },
  // S1 (M20) router/sse-stream.js, router-response-controller.js `sse()`: the event
  // stream's header is `Expires: 0` (before, `Expire: 0`); `map()` serializes `data` that
  // is no string (before, the stream did, and `.split()` of a number or boolean threw
  // inside it, which stalls the response); `writeMessage()` puts a missing id on a copy
  // (before, on the event itself, so one object emitted twice keeps its first id); and a
  // producer that completes without an event still gets the headers (before, the
  // response ended as an empty 200).
  sseMessageCopy: { specifier: '@nestjs/core', version: '12.1.3' },
  // S2 (M20) router-response-controller.js `catchError()`: an error after the headers is
  // an `error` event with an HttpException's message (or `Internal server error`),
  // logged unless it is an `IntrinsicException`; before, `err.message` of any `Error`,
  // `err` itself otherwise, and no log line.
  sseErrorEvent: { specifier: '@nestjs/core', version: '12.2.0' },
  // V1 (M21) pipes/standard-schema-validation.pipe.js `formatIssueMessages()`: a path
  // segment that is an object (valibot's path items) is printed by its `key`; before,
  // `String(segment)`, `[object Object]`.
  schemaPathKeys: { specifier: '@nestjs/common', version: '12.1.0' },
  // V2 (M21) the same: the messages are cut at `maxErrorMessagesLength` characters (an
  // option since then, default 1,000,000) and end with `Further validation errors were
  // omitted`; before, every issue's message (and the option does not exist: Nest ignores it).
  schemaMessagesCut: { specifier: '@nestjs/common', version: '12.5.0' },
  // V3 (M21) serializer/standard-schema-serializer.interceptor.js `serialize()`: an
  // array's items are validated one at a time up to the first that fails, and the
  // error's messages are cut like the pipe's default; before, every item at once
  // (`Promise.all`, so every transform runs) and every message.
  schemaItemsInTurn: { specifier: '@nestjs/common', version: '12.7.0' },
  // W1 (M22) adapters/express-adapter.js `render()`: Express gets a copy of the object a
  // handler with `@Render()` returned; before, the object itself, on which
  // `res.render()` leaves `_locals` (seen when the application keeps the object).
  // 12.7.0's own callback (an error of `res.send()` goes to `next()`) needs no switch:
  // the headers that make `res.send()` throw are refused.
  renderCopies: { specifier: '@nestjs/platform-express', version: '12.5.0' },
  // W2 (M22) handlebars utils.js `escapeExpression()`: `{{value}}` of an object calls its
  // `toHTML` only when it is a function; before, any truthy `toHTML` (JSON data can have
  // one: `string.toHTML is not a function`).
  toHtmlChecked: { specifier: 'handlebars', version: '4.7.10' },
  // W3 (M22) hbs lib/hbs.js: a `settings` in the view's data without a views directory is
  // an error with a message of its own; before, the `TypeError` of using it.
  viewSettingsChecked: { specifier: 'hbs', version: '4.4.0' },
  // F1 (M23) fastify lib/content-type.js: a `Content-Type` whose parameters do not parse
  // (`application/json; a`) is not valid (415); before, what does not parse is skipped.
  // @nestjs/platform-fastify pins it from 12.7.2 on. Carried by the IR's `fastify`.
  fastifyMediaType: { specifier: 'fastify', version: '5.12.10' },
  // C1 (M23) adapters/express-adapter.js `markShuttingDown()`: every response whose head
  // Express writes once the application shuts down goes out with `Connection: close` and
  // ends its connection; before, connections stay open until the server closes. Core
  // calls the adapter's `beforeClose()` before the first shutdown hook in every 12.x.
  closesOnShutdown: { specifier: '@nestjs/platform-express', version: '12.7.0' },
  // M17b (D2): cron's `time.js`, the two DST changes after 4.4.0, carried per `CronTime`
  // (`cronReleaseOf`, crates/nest-ultrafast-runtime/src/packages/schedule/cron.rs
  // `CronRelease`) since an application's own cron and the one @nestjs/schedule loads
  // may differ. 4.4.1: a job scheduled after a repeated DST hour no longer also runs in
  // it (`_firstMatchBetween(hourTestDate, date) ?? date`); 4.4.2: the non-DST reference
  // offset is the lower of January's and July's, and the fall-back fix-ups need the
  // offset to drop (daily jobs no longer fire twice at southern spring-forward jumps).
  cronRepeatedHour: { specifier: 'cron', version: '4.4.1' },
  cronSouthernJump: { specifier: 'cron', version: '4.4.2' },
};

/**
 * The cron releases nest-ultrafast reproduces (M17b, D2): exactly these, each by its
 * switches (`cronReleaseOf`). cron 4.2.0 rewrote `time.js`, and luxon floats under other
 * minors before 4.3.x: other releases are refused with the version message.
 */
export const CRON_VERSIONS = ['4.4.0', '4.4.1', '4.4.2'];

/**
 * The switches of the cron installed in `cronDir` (`MODELLED_IN.cronRepeatedHour`,
 * `cronSouthernJump`): `{ repeatedHourFix, southernJumpFix }`, each true at its release
 * or later. A copy that is not readable counts as 4.4.0, the release @nestjs/schedule 12
 * pins; the version policy reports it.
 */
export function cronReleaseOf(cronDir) {
  const at = (name) => Boolean(cronDir && readVersion(cronDir) && !installedBefore(cronDir, MODELLED_IN[name].version));
  return { repeatedHourFix: at('cronRepeatedHour'), southernJumpFix: at('cronSouthernJump') };
}

/** The switches of the `releases` record, in the order of the runtime's `Releases`. */
export const RELEASES = [
  'prefixNotFound',
  'excludedNotFound',
  'builtinErrorCode',
  'uuidV3Variant',
  'uuidAll',
  'consoleLogger1211',
  'loggerArgs',
  'stripFalsyConstructor',
  'express53',
  'propertyHierarchy',
  'flushOnInitFailure',
  'listenFlush',
  'filterErrorCode',
  'jsonContentType',
  'objectBodyWarning',
  'sseMessageCopy',
  'sseErrorEvent',
  'schemaPathKeys',
  'schemaMessagesCut',
  'schemaItemsInTurn',
  'renderCopies',
  'toHtmlChecked',
  'viewSettingsChecked',
  'closesOnShutdown',
];

/**
 * The `releases` record (IR `program.bootstrap.releases`) of the Nest core installed in
 * `coreDir` (where `NestFactory` is declared): each switch of `RELEASES` is true when
 * every package it names is installed at its fixing release or later, `@nestjs/common`
 * and `@nestjs/platform-express` resolved from `@nestjs/core`, express from
 * `@nestjs/platform-express`, hbs from express and handlebars from hbs, as Nest loads them,
 * or `handlebarsDir`, the application's own on Fastify. A package that is not readable counts
 * as fixed: the version policy reports it.
 */
export function releasesOf(coreDir, handlebarsDir = null) {
  const from = (start, name) => (start ? resolvePackageDir(realDir(start), name) : null);
  const platform = from(coreDir, '@nestjs/platform-express');
  const express = from(platform, 'express');
  const hbs = from(express, 'hbs');
  const dirs = new Map([
    ['@nestjs/core', coreDir],
    ['@nestjs/common', from(coreDir, '@nestjs/common')],
    ['@nestjs/platform-express', platform],
    ['express', express],
    ['hbs', hbs],
    ['handlebars', handlebarsDir ?? from(hbs, 'handlebars')],
  ]);
  return Object.fromEntries(
    RELEASES.map((name) => {
      const { specifier, also = [], version } = MODELLED_IN[name];
      return [name, [specifier, ...also].every((pkg) => !installedBefore(dirs.get(pkg) ?? null, version))];
    }),
  );
}

/** Gateways (M24): Nest core's range; `FIXED_IN.gateways` refuses the releases below the floor. */
export const WEBSOCKETS = { specifier: '@nestjs/websockets', versions: [NEST] };
/** Its adapter, with the ws it creates its servers with. */
export const PLATFORM_WS = {
  specifier: '@nestjs/platform-ws',
  versions: [NEST],
  runtime: [['ws', '>=8.22.1 <9.0.0', '@nestjs/platform-ws']],
};

/**
 * Nest's default adapter (M24). It pins socket.io exactly, whose own dependencies float.
 * engine.io before 6.6.13 and socket.io-parser before 4.2.7 were not compared.
 */
export const PLATFORM_SOCKET_IO = {
  specifier: '@nestjs/platform-socket.io',
  versions: [NEST],
  runtime: [
    ['socket.io', '>=4.8.4 <4.9.0', '@nestjs/platform-socket.io'],
    ['engine.io', '>=6.6.13 <6.7.0', 'socket.io'],
    ['socket.io-parser', '>=4.2.7 <4.3.0', 'socket.io'],
    ['socket.io-adapter', '>=2.5.5 <2.6.0', 'socket.io'],
    ['ws', '>=8.22.1 <9.0.0', 'engine.io'],
  ],
};

/** The switches of the gateways' packages: `[package, the release that changed it]`. */
const GATEWAY_RELEASES = {
  // context/ws-context-creator.js: a parameter without a pipe has no promise.
  plainParameters: ['websockets', '12.6.0'],
  // interceptors/interceptors-consumer.js: the levels subscribe each other directly.
  directInterceptors: ['core', '12.6.0'],
  // socket-server-provider.js compares paths as the adapter normalizes them.
  normalizedPaths: ['websockets', '12.6.3'],
  // context/ws-proxy.js: the filters of a failing Observable get no message data.
  streamsDropData: ['websockets', '12.7.0'],
  // context/ws-context-creator.js: no `intercept()` without interceptors.
  skipsInterceptors: ['websockets', '12.7.2'],
  // adapters/ws-adapter.js, and what ws itself changed (runtime `ws::Releases`).
  dropsWaiting: ['platform', '12.7.0'],
  answers426: ['platform', '12.2.0'],
  cleanRefusals: ['platform', '12.5.0'],
  refusedCloseStaysOpen: ['ws', '8.22.0'],
  pongLimit: ['ws', '8.23.0'],
  exactVersion: ['ws', '8.23.2'],
  upgradeOn426: ['ws', '8.23.3'],
  allowOn405: ['ws', '8.23.4'],
  probesSendBuffer: ['platform', '12.7.0'],
  cutsOwnPorts: ['platform', '12.7.0'],
};

/** Those of Socket.IO's adapter alone (runtime `gateway::SocketIo`). */
const SOCKET_IO_RELEASES = {
  // build/cjs/index.js: packets without their payload, and how many elements one may have.
  strictPayloads: ['parser', '4.2.8'],
  // adapters/io-adapter.js `ensurePathDoesNotNest()`.
  refusesNestedPaths: ['socketIoPlatform', '12.7.0'],
  // web-sockets-controller.js `handledClients`.
  remembersDisconnects: ['websockets', '12.6.3'],
};

/**
 * The IR's `gatewayReleases` for the installed packages (`dirs`: `core`, `websockets`, `ws`,
 * and `platform`, or `socketIoPlatform` and `parser`): each switch is true at the release
 * that made the change, or later, and for a package that is not there.
 */
export function gatewayReleasesOf(dirs) {
  const read = (switches) => Object.fromEntries(Object.entries(switches).map(([name, [pkg, version]]) => [name, !dirs[pkg] || !installedBefore(dirs[pkg], version)]));
  return { ...read(GATEWAY_RELEASES), ...(dirs.socketIoPlatform ? { socketIo: read(SOCKET_IO_RELEASES) } : {}) };
}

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
    ['express', '>=5.2.1 <6.0.0', '@nestjs/platform-express'],
    // Observables in interceptors and handlers run on the runtime's own port (js/rx.rs).
    ['rxjs', '>=7.8.2 <8.0.0', '@nestjs/core'],
  ],
};

/** Nest core of an application on Fastify: nothing of Express. */
export const NEST_CORE_FASTIFY = { ...NEST_CORE, runtime: NEST_CORE.runtime.filter(([name]) => name !== '@nestjs/platform-express' && name !== 'express') };

/**
 * What `new FastifyAdapter()` runs (M23). @nestjs/platform-fastify pins fastify,
 * find-my-way and fast-querystring exactly. Its floor is measured: every release from
 * 12.0.0 to 12.7.6 was probed over raw sockets, and up to 12.6.1 the subset answers
 * differently in the not-found router (12.0.2), empty parameters (12.1.3), router errors
 * (12.2.0), `__proto__` in a form (12.5.0), absolute-form targets (12.6.0) and a 205
 * (12.6.2).
 */
export const PLATFORM_FASTIFY = {
  specifier: '@nestjs/platform-fastify',
  // Nest core's range; `FIXED_IN.fastifyAdapter` refuses the releases below the floor.
  versions: [NEST],
  runtime: [
    ['fastify', '>=5.12.8 <6.0.0', '@nestjs/platform-fastify'],
    ['find-my-way', '>=9.10.2 <10.0.0', 'fastify'],
    ['secure-json-parse', '>=4.1.1 <5.0.0', 'fastify'],
    ['fast-querystring', '>=1.1.2 <2.0.0', '@nestjs/platform-fastify'],
  ],
};

/**
 * What `app.useStaticAssets()` loads on Fastify (M23). Before 10.1.10 a refused path is a
 * plain `Error`, which Nest from 12.0.2 on answers with a 500 instead of the 403; what
 * changed later is in options that are refused (`wildcard: false`, `list`). @fastify/send
 * 4.2.0 still compares `If-Modified-Since` without `lastModified`. mime stays exact: the
 * runtime's table is generated from it (docs/architecture.md#version-policy).
 */
export const FASTIFY_STATIC = {
  specifier: '@fastify/static',
  versions: ['>=10.1.10 <11.0.0'],
  runtime: [
    ['@fastify/send', '>=4.2.1 <5.0.0'],
    ['mime', '3.0.0'],
  ],
};

/** What `app.setViewEngine()` loads on Fastify (M23): the majors its peer range takes. */
export const FASTIFY_VIEW = {
  specifier: '@fastify/view',
  versions: ['>=10.0.0 <11.0.0', '>=11.0.0 <12.0.0', '>=12.0.0 <13.0.0'],
};

/** The application's own handlebars, which it hands to @fastify/view: hbs's range. */
export const HANDLEBARS = { specifier: 'handlebars', versions: ['>=4.7.6 <5.0.0'] };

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
 * the runtime (packages/file_type). @nestjs/common pins file-type exactly (22.3.0 from
 * 12.3.3 on, `FIXED_IN.fileTypeDetection`), and each of its minors changes what it
 * detects, so it is supported at that one version (docs/architecture.md#version-policy); the packages it reads the bytes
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
  "nest-ultrafast's `FileTypeValidator` detects a file's type as file-type 22.3.0 does (the version @nestjs/common 12.3.3 and later pin), read with strtok3 >=10.8.0 <11.0.0, token-types >=6.2.0 <7.0.0, @borewit/text-codec >=0.2.3 <0.3.0, @tokenizer/inflate >=0.6.1 <0.7.0 and uint8array-extras >=1.6.0 <2.0.0: the versions it was tested against";

/** What `ClassSerializerInterceptor` loads: class-transformer's `classToPlain`. */
export const CLASS_SERIALIZER = {
  specifier: '@nestjs/common',
  runtime: [['class-transformer', '>=0.5.1 <0.6.0', '@nestjs/common']],
};

export const NEST_HELP = `nest-ultrafast supports NestJS (@nestjs/common, @nestjs/core, @nestjs/platform-express) ${NEST} on express >=5.2.1 <6.0.0 and rxjs >=7.8.2 <8.0.0, class-validator >=0.15.1 <0.16.0 and class-transformer >=0.5.1 <0.6.0: the versions it was difftested against, up to the next major (0.x: the next minor)`;

export const NEST_FASTIFY_HELP = `on Fastify, nest-ultrafast supports NestJS (@nestjs/common, @nestjs/core, @nestjs/platform-fastify) >=12.6.2 <13.0.0 on fastify >=5.12.8 <6.0.0, find-my-way >=9.10.2 <10.0.0, secure-json-parse >=4.1.1 <5.0.0 and fast-querystring >=1.1.2 <2.0.0, and rxjs >=7.8.2 <8.0.0: the versions it was difftested against, up to the next major`;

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
 * The real directory of the package `name` as Node loads it from code in the directory
 * `from`, or null: a `node_modules` walk, never `require.resolve('<name>/package.json')`,
 * which goes through the package's `exports` (@nestjs/* list `./package.json` there only
 * from 12.2.0; before, `./*` maps it to a `package.json.js` that does not exist).
 */
export function loadedPackageDir(from, name) {
  const found = resolvePackageDir(realDir(from), name);
  return found && realDir(found);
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
