---
title: Packages
description: The official NestJS packages nest-ultrafast supports, their tested version ranges, what is translated, and how a package is added.
---

# Packages

Since M5, official packages are supported one by one, each by a module of its own. Nineteen are supported today: two of them since M9 (released in 0.2.0), `@nestjs/swagger`'s decorators since M10 (released in 0.4.0), `@nestjs/jwt` and `@nestjs/passport` since M11 (released in 0.5.0), `@nestjs/typeorm` with Postgres since M13 (released in 0.7.0), Prisma 7's `@prisma/client` since M14 (released in 0.8.0), and, since M15 (released in 0.9.0), the Express middleware packages helmet and cookie-parser, which the bootstrap mounts with `app.use()`, and, since M16 (released in 0.10.0), `SwaggerModule.setup()` of `@nestjs/swagger` and multer's file uploads through `@nestjs/platform-express`, and, since 0.12.0 (M17), `@nestjs/schedule` and `@nestjs/throttler`, and, since 0.14.0 (M17b), [`cron`](#cron) imported by the application itself, with the luxon `DateTime`s it returns, and, since 0.17.0, [`zod`](#zod-and-valibot) and [`valibot`](#zod-and-valibot) (M21) and [`hbs`](#hbs) (M22). Since 0.18.0 (M23), Nest also runs on Fastify through [`@nestjs/platform-fastify`](#nestjs-platform-fastify), an HTTP adapter rather than a twentieth package. On `main` (M24, not released), gateways of [`@nestjs/websockets`](#gateways) run too, on Socket.IO or ws. Node's built-in modules are not npm packages: what M12 reproduces of `node:crypto`, `Buffer`, `node:path` and `URL` is listed with the [JavaScript standard library](./compatibility#standard-library).

| Package | Versions | What runs with it (checked) |
| --- | --- | --- |
| `@nestjs/serve-static` | `>=12.1.1 <13.0.0` | `express` `>=5.2.1 <6.0.0` (as the core), `serve-static` `>=2.2.1 <3.0.0`, `send` `>=1.2.1 <2.0.0`, `mime-types` 3.0.2 and `mime-db` 1.54.0 exactly |
| `@nestjs/cache-manager` | `>=12.0.5 <13.0.0` | `cache-manager` `>=7.2.9 <8.0.0`, `keyv` `>=5.6.0 <6.0.0` |
| `@nestjs/event-emitter` | `>=12.0.3 <13.0.0` | `eventemitter2` `>=6.4.9 <7.0.0` |
| `@nestjs/config` | `>=12.1.1 <13.0.0` | `dotenv` `>=18.0.3 <19.0.0`, `es-toolkit` `>=1.53.1 <2.0.0` |
| `@nestjs/observe` | `>=0.3.30 <0.4.0` | nothing it sends: it is reproduced unconnected |
| `@nestjs/swagger` | `>=12.1.2 <13.0.0` (since M16; `>=12.1.3` before) | nothing at run time: its decorators only record metadata, and since M16 the build runs the installed package to compute what `SwaggerModule.setup()` serves, swagger-ui-dist's files included |
| `@nestjs/jwt` | `>=12.0.5 <13.0.0` | `jsonwebtoken` `>=9.0.2 <10.0.0`, `ms` `>=2.1.3 <3.0.0` (jws and jwa float under jsonwebtoken's own ranges) |
| `@nestjs/passport` | `>=12.0.2 <13.0.0` | `passport` `>=0.7.0 <0.8.0`; strategies `passport-jwt` `>=4.0.1 <5.0.0` (`jsonwebtoken` `>=9.0.2 <10.0.0`, `passport-strategy` `>=1.0.0 <2.0.0`) and `passport-local` `>=1.0.0 <2.0.0` (`passport-strategy` `>=1.0.0 <2.0.0`) |
| `@nestjs/typeorm` | `>=12.0.3 <13.0.0` | `typeorm` `>=0.3.31 <0.4.0` or `>=1.1.3 <2.0.0` (the binary follows the installed major where they differ), `pg` `>=8.21.0 <9.0.0` (the binary talks to Postgres itself, as node-pg 8.23.1 does) |
| `@prisma/client` | `7.10.1` exactly | `prisma` and the generated client 7.10.1 exactly (`clientVersion` 7.10.1, engine `d1b3f37`), `@prisma/adapter-pg` 7.10.1 exactly, `pg` `>=8.21.0 <9.0.0` (the binary runs Prisma's query compiler and talks to Postgres itself, as adapter-pg and node-pg do) |
| `helmet` | `>=8.0.0 <9.0.0` | nothing at run time: the build runs the installed helmet with the application's options and the binary replays the headers it sets (M15, since 0.9.0) |
| `cookie-parser` | `>=1.4.7 <2.0.0` | `cookie` `>=0.7.2 <0.8.0`, `cookie-signature` `>=1.0.6 <1.1.0` (ported; M15, since 0.9.0) |
| multer, through `@nestjs/platform-express` | `>=12.5.0 <13.0.0` (refused below, though Nest core starts at 12.0.0 since M18) | `multer` `>=2.5.0 <3.0.0`, `busboy` `>=1.6.0 <2.0.0`, `streamsearch` `>=1.1.0 <2.0.0`, `append-field` `>=1.0.0 <2.0.0`, `type-is` `>=1.6.18 <2.0.0`, `media-typer` `>=0.3.0 <0.4.0` (ported; M16, since 0.10.0); where `FileTypeValidator` reads the file's bytes (M16b), `file-type` 22.3.0 exactly with `strtok3` `>=10.8.0 <11.0.0`, `token-types` `>=6.2.0 <7.0.0`, `@borewit/text-codec` `>=0.2.3 <0.3.0`, `@tokenizer/inflate` `>=0.6.1 <0.7.0`, `uint8array-extras` `>=1.6.0 <2.0.0` (ported) |
| `@nestjs/schedule` | `>=12.0.0 <13.0.0` | `cron` 4.4.0 exactly (every 12.x release pins it; since 0.14.0 (M17b), also 4.4.1 and 4.4.2, which an application can force with an override), `luxon` `>=3.7.0 <4.0.0` (ported), and the IANA time zone database of the oracle Node's ICU, 2026e, bundled in the binary (M17, since 0.12.0) |
| [`cron`](#cron), imported by the application | `4.4.0`, `4.4.1` or `4.4.2` exactly | `luxon` `>=3.7.0 <4.0.0`, the copy cron loads; only the `DateTime`s cron returns (M17b, since 0.14.0) |
| `@nestjs/throttler` | `>=6.6.0 <7.0.0` | nothing else: its guard, in-memory storage and IP normalization are reproduced for the installed release (M17, since 0.12.0) |
| [`zod`](#zod-and-valibot) | `>=4.6.7 <5.0.0` | nothing else: its schemas are read at build time and validated by the runtime's port (M21, since 0.17.0) |
| [`valibot`](#zod-and-valibot) | `>=1.5.0 <2.0.0` | nothing else: as zod (M21, since 0.17.0) |
| [`hbs`](#hbs) | `>=4.1.1 <5.0.0` | `handlebars` `>=4.7.6 <5.0.0`, whose parser checks the views at build time; templates are rendered by the runtime's port (M22, since 0.17.0) |
| [`@nestjs/platform-fastify`](#nestjs-platform-fastify) | `>=12.6.2 <13.0.0`, with `@nestjs/core` and `@nestjs/common` `>=12.6.2` | `fastify` `>=5.12.8 <6.0.0`, `find-my-way` `>=9.10.2 <10.0.0`, `secure-json-parse` `>=4.1.1 <5.0.0`, `fast-querystring` `>=1.1.2 <2.0.0`; for static files `@fastify/static` `>=10.1.10 <11.0.0` with `@fastify/send` `>=4.2.1 <5.0.0` and `mime` 3.0.0; for views `@fastify/view` 10, 11 or 12 and `handlebars` `>=4.7.6 <5.0.0` (ported; M23, since 0.18.0) |
| [`@nestjs/websockets`](#gateways) | `>=12.5.0 <13.0.0`, at the version of `@nestjs/core` | `@nestjs/platform-socket.io` with `socket.io` `>=4.8.4 <4.9.0`, `engine.io` `>=6.6.13 <6.7.0`, `socket.io-parser` `>=4.2.7 <4.3.0`, `socket.io-adapter` `>=2.5.5 <2.6.0`, or `@nestjs/platform-ws` with `ws` `>=8.22.1 <9.0.0` (ported; M24, on `main`) |

Every other package fails the build with [`NU0005`](./diagnostics#nu0005) where it is used. Prisma 6.x and 5.x, which run another engine than Prisma 7, fail with [`NU0010`](./diagnostics#nu0010) naming the installed version.

## Version policy

**A tested range, up to the next major** (owner decision; since 0.2.1). A package's support is written against, and difftested with, one version. That version is the floor of its range, and the range runs up to, not including, the next major; for a 0.x package, up to the next minor, since semver lets a 0.x minor break. The packages a support runs and reproduces are checked the same way, each resolved where Node loads it, and so is [Nest core](./compatibility#what-the-behavior-is-compared-against) (`>=12.0.0 <13.0.0` since 0.13.0 (M18); `>=12.5.0` from 0.10.0 to 0.12.0; `>=12.6.2` in 0.9.0). A version below the floor was never compared, and a next major is where breaking changes are announced: both, and any prerelease (`13.0.0-beta.1`), fail the build with [`NU0010`](./diagnostics#nu0010) where the package is used, rather than produce a binary that may answer differently:

```txt
error[NU0010]: @nestjs/serve-static 12.0.0 is installed; nest-ultrafast supports >=12.1.1 <13.0.0
  --> src/app.module.ts:9:5
   = help: nest-ultrafast supports @nestjs/serve-static >=12.1.1 <13.0.0, @nestjs/cache-manager >=12.0.5 <13.0.0, @nestjs/event-emitter >=12.0.3 <13.0.0, @nestjs/observe >=0.3.30 <0.4.0, @nestjs/config >=12.1.1 <13.0.0, @nestjs/swagger >=12.1.2 <13.0.0, @nestjs/jwt >=12.0.5 <13.0.0, @nestjs/passport >=12.0.2 <13.0.0, @nestjs/typeorm >=12.0.3 <13.0.0, typeorm >=0.3.31 <0.4.0 or >=1.1.3 <2.0.0, @prisma/client 7.10.1, @nestjs/platform-express >=12.5.0 <13.0.0, @nestjs/throttler >=6.6.0 <7.0.0, @nestjs/schedule >=12.0.0 <13.0.0
```

(The test fixture `unsupported-packages` with the installed `@nestjs/serve-static` faked as 12.0.0, at `6ddc6c5`; the help line as the frontend of `8edcd0e` writes it.)

**Newer versions inside a range are difftested every day.** The [drift workflow](./verification#the-drift-workflow) installs the newest version inside every range, with no lockfile, and runs the difftest in both build modes; a release that answers differently turns it red the day it is published. The fix is then support for the new behavior, or a ceiling below that release.

**The floors of M16: Nest 12.5.0 and `@nestjs/swagger` 12.1.2**, the releases e-invoice-eu installs (Nest core's moved to 12.0.0 in M18, below). A release inside a range that changed what an application of the subset does is listed with its fixing version (`FIXED_IN` in `frontend/lib/versions.mjs`): the binary does what the fixing release does, and under an older installed release each form that answers differently is a located diagnostic naming both versions. Two are refused: an `exclude` entry of `app.setGlobalPrefix()` ending with `/` under `@nestjs/core` before 12.6.1, and `getSchemaPath()`/`refs()` arguments that throw under `@nestjs/swagger` before 12.1.3. multer's differences in `@nestjs/platform-express` 12.6.1 and 12.7.0 and `@nestjs/common` 12.7.0 are reproduced for the installed release, and the Swagger guard's method check is read from the installed release at build. The drift workflow's **`floor` job** runs the whole difftest in both modes at the floor releases every day; an app refused only for a release before a fix is left out and named, so any other difference turns it red (at M16's floors 4,327/4,327 in 53 apps per mode at `0c6aa64`, with `bootstrap` refused for its trailing-slash entry).

**Nest core from 12.0.0** (M18, since 0.13.0; the owner's wish of 2026-12-18 to cover the whole 12.x major below the tested release). `@nestjs/core`, `@nestjs/common` and `@nestjs/platform-express` are accepted from 12.0.0, and express from 5.2.1 (what `@nestjs/platform-express` pins below 12.2.0), under the same rule: the `dist` of the 17 releases before 12.5.0 (12.0.0 to 12.4.2) was diffed, and each change an application of the subset can meet was probed against real Nest on both sides of its fix. These are reproduced for the installed release by fifteen switches the build computes from the packages Nest loads (`MODELLED_IN`): Nest's 404 under a prefix without a leading slash (platform-express 12.0.2) and on excluded paths (core and platform-express 12.1.3), `errorCode` in exception bodies (common and core 12.0.2), `ParseUUIDPipe`'s patterns (common 12.0.2, 12.0.3), `Logger` (common 12.1.1, 12.2.0), `ValidationPipe`'s falsy `constructor` keys and array bodies (common 12.2.0), Express 5.2.1's `redirect()` and `send()` (express 5.3.0), the check of a `Content-Type` set before Nest's reply (platform-express 12.1.2, 12.2.0), the hooks' order with property injection (core 12.4.1) and the flush of buffered log lines (core 12.1.1, 12.1.3). Refused naming both releases (`FIXED_IN`): file uploads below platform-express and common 12.5.0 (multer 2.2 to 2.4 and older file pipes would be ports of their own), `ParseUUIDPipe` `version` 1, 2, 6, 8 and `'all'` below common 12.1.2, and `Logger`s the binary cannot tell apart below 12.1.1 where the application sets log levels ([the table](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/diagnostics.md#releases-before-a-fix)). The `floor` job pins `@nestjs/core` 12.0.1, `@nestjs/common` 12.0.0, `@nestjs/platform-express` 12.0.1 and express 5.2.1: core and the adapter at 12.0.0 install only with `--legacy-peer-deps` (they declare `@nestjs/*` ^11 peers), and 12.0.1 runs the same JavaScript. Besides the apps refused for a release before a fix, it leaves out by name `params-uuid` below common 12.1.2 (its options are not in the older types) and `caught-errors` below 12.2.0 (one request refused at run time); measured locally at `5a21bc4` in both modes, nothing else differed. What stays different is listed under [known differences](./compatibility#behavior-that-is-not-reproduced).

**What Express runs is checked too** (since M15), where the bootstrap uses it for the application's settings, parsers and static files: body-parser `>=2.4.0 <3.0.0` (bytes `>=3.1.2 <4.0.0`, raw-body `>=3.0.2 <4.0.0`, qs `>=6.17.2 <7.0.0`), proxy-addr `>=2.0.8 <3.0.0` (forwarded `>=0.2.0 <0.3.0`, ipaddr.js `>=1.9.1 <2.0.0`), and serve-static and send as for `@nestjs/serve-static`. So an application on Nest 12.0 to 12.4 with an old lockfile can pass the Nest check and still stop here with a located [`NU0006`](./diagnostics#nu0006) (`express runs body-parser 2.3.0, which nest-ultrafast does not reproduce: it supports body-parser >=2.4.0 <3.0.0`; four real-app corpus apps keep body-parser 2.3.0 or qs 6.16.1 or 6.17.1); `npm update` of those packages resolves it.

**Two exact pins: `mime-types` 3.0.2 and `mime-db` 1.54.0.** The runtime's Content-Type table is generated from them, and a newer `mime-db` changes the types of extensions no difftest requests, so any other version fails the build (and the drift workflow, the day it is published) instead of answering an old type. Updating means regenerating the table and moving the pin.

**Exact pins for Prisma: `@prisma/client`, `prisma` and `@prisma/adapter-pg` 7.10.1** (since M14). The binary links the query compiler of the one engine the 7.10.1 client ships (`d1b3f37`) and a port of that client's TypeScript, and every Prisma release ships its own engine, so the build checks the generated client's version and engine hash too. A newer 7.x means a new pin.

**An exact pin for file-type: 22.3.0** (M16b, since 0.11.0). Where `FileTypeValidator` reads the file's bytes, the file-type that `@nestjs/common` loads must be 22.3.0, as for mime-db and for the same reason: it is a table of signatures that grows, and each minor changes what is detected (22.2.0 added `caf` and `dff`). Under a range, a newer file-type would make the binary answer differently only for the formats it adds, which no difftest case uploads. The pin costs nothing today: every `@nestjs/common` whose `ParseFilePipe` is accepted, 12.5.0 to 12.7.2, pins file-type 22.3.0 exactly itself (below 12.5.0 the pipe is refused, since M18). A later one that moves it fails the build with [`NU0010`](./diagnostics#nu0010) at the validator, and the drift workflow turns red that day. What file-type runs (strtok3, token-types, @borewit/text-codec, @tokenizer/inflate, uint8array-extras) has the usual ranges: the port's oracle test passed with npm's newest strtok3 10.10.1 and token-types 6.2.1 too, and the drift workflow runs it against the newest in range every day.

**The floors of M17: `@nestjs/schedule` 12.0.0 and `@nestjs/throttler` 6.6.0** (owner decision: every 12.x release of schedule, and throttler from 6.6.0, its first release whose peers accept Nest 12). The same rule as for Nest's floors: what changed inside the range is reproduced for the installed release where that is one exact switch, the throttler's default tracker (IPv6 normalized from 6.7.0, NAT64 from 6.8.0) and the order in which an expired block is lifted (6.8.0); under an older release, each form that answers differently is refused naming both versions: `initialDelay` before schedule 12.0.2, `waitForCompletion` and a job named `__proto__` before 12.0.3, a class with jobs that is also provided through `useExisting` before 12.0.4, and a throttler `limit`, `ttl` or `blockDuration` that is not a positive number before 6.7.1 ([the table](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/diagnostics.md#releases-before-a-fix)). The `floor` job pins both; the four schedule apps and the three throttler apps were also run with each release swapped in (schedule 12.0.0, throttler 6.6.0, 6.7.0, 6.7.1) and matched in both modes, apart from the two schedule apps refused for `waitForCompletion` at 12.0.0.

**Exact releases for cron: 4.4.0, 4.4.1 and 4.4.2** (4.4.0 since 0.12.0, M17; the other two since 0.14.0, M17b). Every `@nestjs/schedule` 12.x declares `cron` 4.4.0 exactly, and the runtime ports cron's parser, its messages and its search for the next fire instant, which another release may change for expressions no test has. The three patch releases differ only around DST changes: over 350,400 generated cases (12 zones, 10 expressions, every 6 hours of 2026 and 2027) 4.4.0 and 4.4.1 disagree in 128, 4.4.1 and 4.4.2 in 32. The port has one switch for each fix (4.4.1: a job scheduled after a repeated hour no longer also runs in it; 4.4.2: daily jobs no longer fire twice at southern spring-forward jumps), which the build reads from the cron copy each job's code loads, so an application whose override puts 4.4.2 under `@nestjs/schedule` (as the real app bookorbit does) gets 4.4.2's answers. Any other release, older 4.x included, fails the build with [`NU0010`](./diagnostics#nu0010) naming the three (`cron 4.3.5 is installed; nest-ultrafast supports 4.4.0, 4.4.1, 4.4.2`), and a later `@nestjs/schedule` that moves its pin outside them fails at `ScheduleModule.forRoot()`, and the drift workflow that day. The tests compare the port with each of the three copies in Node. The time zone data is pinned the same way, outside npm: the binary bundles the IANA database release of the oracle Node's ICU (2026e; a test compares it with `process.versions.tz`), never the machine's zoneinfo, which can be another release.

::: warning Changed since 0.2.0
In 0.2.0 every package except `@nestjs/observe` was pinned to one exact version, and Nest itself was not checked. With the ranges, a newer patch or minor of a supported package or of a package it runs (for example a `keyv` 5.6.1 under `cache-manager`'s `^5.6.0`, which a lockless install would take) no longer fails the build. In turn, an app on NestJS 12.0 to 12.6.1, which 0.2.0 built, now fails with `NU0010` at `NestFactory.create()`: those versions were never tested. Updating `@nestjs/*` to 12.6.2 or later within 12.x is the fix (12.5.0 or later since M16; since M18 every 12.x from 12.0.0 is accepted).
:::

`@nestjs/observe` had its range first (0.2.0): `nest new` writes `^0.3.0`, and Observe had 35 releases in 90 days, so an exact pin failed every freshly scaffolded app within days of a release. Besides the drift workflow, what is reproduced is compared by `difftest/observe.mjs` on every run, and by a CI workflow that scaffolds a fresh app with the newest `@nestjs/cli` 12.x on every push and daily.

## @nestjs/serve-static

`ServeStaticModule.forRoot(...options)` with `rootPath` (also computed from `__dirname` or `import.meta.url`), `serveRoot`, `useGlobalPrefix`, `exclude` and the `serveStaticOptions` of `express.static` (`fallthrough`, `redirect`, `index`, `extensions`, `dotfiles`, `etag`, `lastModified`, `cacheControl`, `maxAge`, `immutable`, `acceptRanges`).

The runtime reproduces serve-static 2.2.1 and `send` 1.2.1 byte for byte: content types, `ETag`, `Last-Modified`, `Cache-Control`, conditional requests, ranges, `HEAD`, index files, extensions, dotfiles, directory redirects, path traversal, the `index.html` fallback with `exclude`, and how its errors reach Nest's exception filter or Express's 404. The middleware is mounted where Nest mounts it: after the routes, in `ServeStaticModule`'s `onModuleInit`.

**Not yet:** `forRootAsync()`, `renderPath`, `setHeaders`, `transformIndexHtml`, regular expressions in `exclude`.

`difftest/apps/serve-static` (60 cases) and the corpus app `24-serve-static` (23) check it in both modes.

## @nestjs/cache-manager

```ts [difftest/apps/cache-manager/src/app.module.ts]
@Module({
  // A global cache whose entries live a minute unless a handler says otherwise.
  imports: [CacheModule.register({ isGlobal: true, ttl: 60_000 }), ItemsModule, StoreModule, LocalModule],
})
export class AppModule {}
```

- `CacheModule.register()` with `ttl` (milliseconds) and `isGlobal`; each `register()` call is a cache of its own.
- The in-memory cache injected as `@Inject(CACHE_MANAGER)` or by the `Cache` class, with `get`, `set`, `del` and `clear`. TTLs and expiry are computed as Keyv computes them.
- `CacheInterceptor` on controllers, handlers or as `APP_INTERCEPTOR` (by class), and `@CacheTTL()` and `@CacheKey()`. Keys come from `request.originalUrl` of `GET` requests; the interceptor sets `X-Cache: HIT` or `MISS`.

**Not yet:** `registerAsync()`, cache stores (`stores`), other `register()` options (`max`, `namespace`, `refreshThreshold`, ...), a `@CacheKey()` factory.

`difftest/apps/cache-manager` (60 cases) and the corpus app `20-cache` (15) check it in both modes.

## @nestjs/event-emitter

- `EventEmitterModule.forRoot()` (global by default) with `global`.
- `emit` and `emitAsync` of the injected `EventEmitter2`.
- `@OnEvent()` listeners in providers and controllers with a string event, `priority` and `prependListener`, subscribed at bootstrap in the real loader's order. Each listener is wrapped so that its error is logged and stops nothing.

**Not yet:** wildcards and the other emitter options, `async`/`nextTick`/`promisify` listeners, `suppressErrors: false`, array or symbol events.

`difftest/apps/event-emitter` (42 cases, stdout compared) and the corpus app `30-event-emitter` (17) check it in both modes.

## @nestjs/config

```ts [difftest/apps/config/src/app.module.ts]
ConfigModule.forRoot({
  isGlobal: true,
  cache: true,
  envFilePath: ['.env.local', '.env'],
  load: [configuration, databaseConfig],
}),
```

- **Env files, when the binary starts.** `envFilePath` (a path or a list, relative to the working directory), else `.env` of the working directory; files that do not exist are skipped. Each is parsed as dotenv 18.0.3's `parse` does (its regular expression, matched with its backtracking, so the odd cases come out the same; `tests/config.rs` compares it with dotenv on 1,861 generated files). The first file that defines a variable wins, and a variable the process already has (even empty) is kept unless `override: true`. `ignoreEnvFile` skips the files. The files are read where the binary runs, not at build time: a binary deployed with another `.env` reads that one.
- **`process.env.NAME`** in the application's code reads the environment the binary started with plus what the files assigned. Writing it, `process.env` as a whole and a computed name are [`NU0004`](./diagnostics#nu0004).
- **Configuration factories**: `load`, `ConfigModule.forFeature()` and `registerAs(name, factory)` with a string name. A factory is application code, translated like a `useFactory` (the [NU0004 subset](./diagnostics#nu0004)); its value is merged into the one configuration of the process as Nest merges it.
- **`ConfigService`**: `get(path, default)` (the configuration, then `process.env` unless `skipProcessEnv`, then the default; property paths such as `database.port` and `a[0]`; own properties only; `{ infer: true }`) and `getOrThrow()` (Nest's `TypeError`, a 500 from a handler). `isGlobal`, `cache` (changes nothing observable) and `ConfigModule` imported by itself are supported too.
- **In `main.ts`** (since 0.3.0): `app.get(ConfigService)` with `get` and `getOrThrow`, so the port and host of `app.listen()` can come from the configuration (`config.get('PORT')`, `config.get<number>('PORT') || 3000`, `config.getOrThrow('app.port', { infer: true })`), read when the binary starts. A global prefix from the configuration is still a diagnostic: the prefix is part of every route's path, fixed at build time ([`NU0006`](./diagnostics#nu0006)).

**Not yet** ([`NU0010`](./diagnostics#nu0010) where it is written): `expandVariables`, `validate`, `validationSchema` and `validationOptions`, a custom `parser`, a second `forRoot()` with other env options, `set()`, `changes$` and the other `ConfigService` members, injecting a namespace by its `KEY` (`@Inject(databaseConfig.KEY)`: inject `ConfigService` and `get('database')` instead), a computed `envFilePath`. Two [known differences](./compatibility#behavior-that-is-not-reproduced) remain: the files are read before any of the application's code runs, and a `ConfigService` created during startup may not yet see another module's configuration. Since 0.10.0 (M16): several `forRoot()` with the same env options, and a class that extends `ConfigService`, overriding `get`/`getOrThrow` or not; `validate` stays refused.

`difftest/apps/config` (76 cases), `config-override` (10) and `config-ignore` (6), each with variables of the process from `difftest/cases/<app>.env.json`, check it in both modes.

## @nestjs/observe

```ts [src/app.module.ts (as nest new writes it)]
export const { ObserveModule, ObserveInstrument } = createObserveModule();

@Module({
  imports: [
    ObserveModule.forRoot({
      appKey: process.env.OBSERVE_APP_KEY ?? 'YOUR_APP_KEY',
      appSecret: process.env.OBSERVE_APP_SECRET ?? 'YOUR_APP_SECRET',
      serviceId: 'my-app',
    }),
  ],
  // ...
})
export class AppModule {}
```

The default app of `nest new` wires Nest's APM agent, and `main.ts` passes `instrument: ObserveInstrument` to `NestFactory.create()`. Until someone links a project, the keys are those placeholders and the agent sends nothing; measured with real Nest 12.6.3 and Observe 0.3.30, every response is byte for byte the one of the same app without Observe. What it adds is in the log, and the runtime writes the same lines:

- at startup, `ObserveAgentWorker`'s notice: `Observe is installed but not connected yet: ...` (`LOG`), worded for deployments (`WARN`) when `NODE_ENV` is `production`, or the disabled text with `enabled: false`;
- during a request, `   Trace ID: <id>` at the end of every line of Nest's logger: the request's `x-request-id` when it is 1 to 128 characters of `A-Z a-z 0-9 . _ : -`, else a random UUIDv7, kept across the request's timers;
- without the `instrument` option, an `OperationTraceRegistry` error that the operation "produced no spans" after each request a route handled.

**Never sends telemetry.** Observe's license (source-available since 0.3.21) forbids derivative works that change where telemetry goes, so its sending is neither ported nor faked, and whatever would make it send fails: keys that are not the placeholders, `appKey: process.env.X` with no placeholder fallback (what `npx @nestjs/observe link` writes), the export options (`endpoint`, `otlp`, `openTelemetry`, `forwardLogs`, `runtimeMetrics`, `serviceVersion`, ...), other options, `forRootAsync()`, `createObserveModule()` with options, `TracerService` and `@Objective()` are [`NU0010`](./diagnostics#nu0010) at build. At startup, unless `enabled: false`, the binary resolves the keys as the agent does and stops with exit status 1 if `OBSERVE_APP_KEY` or `OBSERVE_APP_SECRET` holds a key or `OBSERVE_ENDPOINT` is set, naming the variable and never its value.

`difftest/apps/nest-new` (18 cases), `difftest/apps/observe` (15), `difftest/observe.mjs` (6 log-line checks) and the `nest new` workflow check it.

## @nestjs/swagger

Since 0.4.0 (M10). Its decorators only record OpenAPI metadata (`Reflect.defineMetadata()` under `swagger/` keys, read in its `dist/decorators` source: they register no route, replace no class or method and write no key of Nest, class-validator or class-transformer), so the build accepts them where they are written and leaves them out:

- `@ApiTags`, `@ApiOperation`, `@ApiResponse` and its `@Api*Response` and `@ApiDefaultResponse` shortcuts, `@ApiProperty`, `@ApiPropertyOptional`, `@ApiResponseProperty`, `@ApiHideProperty`, `@ApiParam`, `@ApiQuery`, `@ApiBody`, `@ApiHeader`, `@ApiHeaders`, `@ApiBearerAuth`, `@ApiBasicAuth`, `@ApiCookieAuth`, `@ApiOAuth2`, `@ApiSecurity`, `@ApiExcludeEndpoint`, `@ApiIncludeEndpoint`, `@ApiExcludeController`, `@ApiExtraModels`, `@ApiConsumes`, `@ApiProduces`, `@ApiSchema`, `@ApiExtension`, `@ApiCallbacks`, `@ApiWebhook`, and `getSchemaPath()` and `refs()`;
- on controllers, route handlers, DTOs and classes created with `new` (entities); on a provider or a module they stay [`NU0001`](./diagnostics#nu0001).

Their **arguments** run when the class is defined, in every file Node loads, so the build checks them there: literals, object and array literals, templates of primitives, functions (not called), module-level values that exist by then, properties of enums, classes, namespace imports and object-literal `const`s, `getSchemaPath()`, `refs()`, `Object.values()`/`Object.keys()`. Anything else, a value declared later or behind a circular import, and the shapes `@nestjs/swagger` throws or warns for (`@ApiTags()` with an object, an `@ApiExtension()` key without `x-`, `@ApiResponse()` options that are not an object literal, a function `enum`) are [`NU0010`](./diagnostics#nu0010).

**The compiler plugin.** With the tsc or webpack builder, `@nestjs/swagger`'s plugin in `nest-cli.json` adds code that runs while classes are defined (each DTO field's initializer as `default`, `require()` of the files that declare enums and response types). Since M16 the build reproduces it under the tsc builder: it emits the application with the plugin as `nest build` does and reads the files in the order that emit loads them. Under webpack, with tsconfig `paths`, or written as `@nestjs/swagger/plugin`, it stays `NU0010` at the plugin entry. With the swc builder the plugin only generates `metadata.ts`, and the build accepts it. Every other plugin is `NU0010` under tsc and webpack too.

### Swagger setup {#swagger-setup}

Since 0.10.0 (M16). `SwaggerModule.setup()` serves what the application's code determines, not what a request does, so the build computes it: it emits the application as `nest build` does with the tsc builder, runs its modules in Node with `NestFactory.create(AppModule, { preview: true })` (no provider is created, no hook runs), and calls the application's own `DocumentBuilder` chain, `createDocument()` and `setup()`. It keeps what each route of `setup()` answers (the UI page, `swagger-ui-init.js`, the JSON and YAML documents), the guard that answers 404 for swagger-ui-dist's stock files, and swagger-ui-dist's files packed in one zstd frame. The run is made twice; when the two differ, the build refuses. The binary serves the answers with Nest's headers and the files through the same `send` port as `useStaticAssets()` (304, 206, 416, `HEAD`); a `setup()` under an `if` is served only when the code reaches it at startup.

```ts
const config = new DocumentBuilder().setTitle('Cats').addBearerAuth().build();
const document = SwaggerModule.createDocument(app, config, { extraModels: [Owner] });
SwaggerModule.setup('docs', app, document, { jsonDocumentUrl: 'docs/openapi.json' });
```

The files cost size: `hello-world` with one `setup()` built to 14,343,920 bytes instead of 12,587,680 in engine mode and 3,973,088 instead of 1,917,344 with `--native` (swagger-ui-dist 5.35.0, 32 files, 12,467,151 bytes packed into 1,699,148; at `8b6ce48`, Apple M5). `check` and `build` need Node.js 22.15 or later for the zstd compression. `difftest/apps/swagger-setup` (76 cases) and the official sample `sample-11-swagger` (22) match real Nest in both modes, and `swagger-setup` at the floors too. Why it is built this way, and what was rejected: [how it works](./how-it-works#swagger-setup).

**Not yet:** `DocumentBuilder` arguments computed at startup (`process.env`, a version read from `package.json` such as `npm_package_version`, a `+` of strings), a `DocumentBuilder` kept in a variable, the document read or changed by the application (`document.x = ...`, nestjs-zod's `cleanupOpenApiDoc()`) or returned by a helper, function options (`operationIdFactory`, `patchDocumentOnRequest`), `customSwaggerUiPath`, a path with parameters, the swc and webpack builders and tsconfig `paths` for setup ([`NU0006`](./diagnostics#nu0006), [`NU0010`](./diagnostics#nu0010)); mapped types (`PartialType`, ...), `@ApiLink`, `@ApiDefaultGetter`, and reading `swagger/` metadata with `Reflector`. The files' `ETag` and `Last-Modified` are those of the build machine's swagger-ui-dist ([known differences](./compatibility#behavior-that-is-not-reproduced)).

**Since 0.5.0 (M11)** the argument check follows literal values further, as Node evaluates them when the class is defined: a property read through an object literal's shorthand (`EXAMPLES = { INDUSTRY }`, also through imports and `export *` barrels) or through spreads of object literals, an array literal's element at a literal index, `source` and `flags` of a regular expression `const`, `+` of strings, numbers and booleans, and spreads of array-literal `const`s (`enum: [...ROLES]`). The spreads assume that the built-in array iterator is not replaced and that the `const` array is not changed after it is defined. Their neighbours stay [`NU0010`](./diagnostics#nu0010) with a precise message (an object or `bigint` operand of `+`, a spread of a `Set` or a string, other properties of a regular expression, an index after a spread or at a hole).

`difftest/apps/swagger` (35 cases, both modes, `@nestjs/swagger` 12.1.3) decorates controllers, handlers, an entity and DTOs, since M11 with every argument shape above. It also found a difference in `ValidationPipe`, fixed in both backends: `plainToInstance` creates the DTO with every declared field already defined (`useDefineForClassFields`), which a documented-only field makes visible.

## @nestjs/jwt

Since 0.5.0 (M11). `JwtService` is a thin layer over jsonwebtoken, so the runtime ports jsonwebtoken 9 with HMAC secrets (HS256, HS384, HS512) in its order of checks, with its error messages, its claim order and `ms` for `expiresIn` strings; `crates/nest-ultrafast-runtime/tests/jwt.rs` compares the port with jsonwebtoken in Node (68 sign cases, 8,568 verify combinations, decode, 710 `ms` strings). jsonwebtoken 9.0.2, which passport-jwt installs in some apps, is in the range and was difftested with `drift.mjs --pin jsonwebtoken@9.0.2`.

- `JwtModule.register(options)`, `JwtModule.registerAsync({ imports, inject, useFactory, global })`, with a factory that reads `process.env` or calls the methods of the class instances it injects (`inject: [ConfigService]`, `(config: ConfigService) => ({ secret: config.get('JWT_SECRET') })`), `JwtModule` imported by itself, and `exports: [JwtModule]`;
- `sign`, `signAsync`, `verify`, `verifyAsync` and `decode` of an injected `JwtService`, with the module's and the call's options (`expiresIn`, `notBefore`, `audience`, `issuer`, `subject`, `jwtid`, `keyid`, `algorithm`, `header`; `algorithms`, `maxAge`, `clockTolerance`, `ignoreExpiration`, `complete`, ...) and a secret per call;
- `instanceof JsonWebTokenError`, `TokenExpiredError` and `NotBeforeError` on a caught error, whose `message` and `name` read exactly.

**Not yet:** RSA, EC and PS keys: an asymmetric algorithm with a string secret gives jsonwebtoken's own error, but a PEM or `KeyObject` secret, `secretOrKeyProvider` and the deprecated `secretOrPrivateKey` are refused at run time with a logged 500 ([known differences](./compatibility#behavior-that-is-not-reproduced)), and `useClass`, `useExisting` and `extraProviders` in `registerAsync()` are [`NU0010`](./diagnostics#nu0010).

`difftest/apps/jwt` (65 cases, both modes) compares tokens by verifying them, not by masking them: see [Verification](./verification#json-web-tokens).

## @nestjs/passport

Since 0.5.0 (M11), with passport 0.7, passport-jwt 4 and passport-local 1. A strategy or a guard is a class of the application that extends a mixin of the package, and the build reads it as one: the constructor's code before `super(...)` runs as written, `super(options)` registers the strategy, and the guard gets passport's `authenticate` and the default `handleRequest` unless it overrides them.

- `PassportModule` imported by itself and `PassportModule.register({ defaultStrategy, session, property: 'user' })`;
- strategies `class X extends PassportStrategy(Strategy, name?)` of passport-jwt, with `jwtFromRequest` one of `ExtractJwt.fromAuthHeaderAsBearerToken()`, `fromAuthHeaderWithScheme()`, `fromHeader()`, `fromUrlQueryParameter()`, `fromBodyField()` or `fromExtractors([...])` of them, an HMAC `secretOrKey` (also from `ConfigService`), `ignoreExpiration`, `issuer`, `audience`, `algorithms` and `passReqToCallback`, and of passport-local, with `usernameField`, `passwordField` and `passReqToCallback`; their `validate()`, sync or async, returning a user, a falsy value or `[user, info]`, or throwing;
- `@UseGuards(AuthGuard('jwt'))`, and classes that extend `AuthGuard('jwt')`: empty, with `canActivate` (calling `super.canActivate(context)`, the `@Public()` pattern with `Reflector`) and with `handleRequest(err, user, info)` (testing and rethrowing `err`, `instanceof TokenExpiredError`, `super.handleRequest(...)`);
- `req.user` and `req.authInfo`, Nest's 401 bodies, passport-local's missing credentials as 401, an unknown strategy as Node's 500, and passport-jwt's constructor errors failing the start with status 1 as in Nest.

**Not yet:** other strategies (OAuth, API keys, passport-anonymous), `AuthGuard()` without a name, `AuthGuard([...])` with several strategies, `PassportModule.registerAsync()`, a `property` other than `'user'`, an application function as `jwtFromRequest`, replacing `getRequest()`, `getResponse()` or `getAuthenticateOptions()`, and reading `handleRequest`'s `context` ([`NU0010`](./diagnostics#nu0010), [`NU0007`](./diagnostics#nu0007), [`NU0004`](./diagnostics#nu0004)). passport's own `session` strategy is refused at run time.

`difftest/apps/passport` (121 cases, both modes; 86 when M11 added it) and two `difftest/startup.mjs` scenarios check it.

## @nestjs/typeorm

Since 0.7.0 (M13), with the postgres driver only. TypeORM runs on node-pg, so the runtime has a Postgres client that sends what node-pg 8 sends and reads values as its type parsers do, and builds TypeORM's statements as TypeORM 1.1.3 or 0.3.31 builds them, whichever the app installs. The difftest compares the responses, every statement each side sent to Postgres and the tables' contents afterwards ([how](./verification#a-database)).

```ts [difftest/apps/orm-typeorm-read/src/app.module.ts]
@Module({
  imports: [
    ConfigModule.forRoot(),
    TypeOrmModule.forRootAsync({
      imports: [ConfigModule],
      inject: [ConfigService],
      useFactory: (config: ConfigService) => ({
        type: 'postgres',
        url: config.getOrThrow<string>('DATABASE_URL'),
        entities: [Author, Book, BookTag],
        synchronize: false,
      }),
    }),
    TypeOrmModule.forFeature([Author, Book, BookTag]),
    LibraryModule,
  ],
  controllers: [AuthorsController, BooksController, EdgeController],
})
export class AppModule {}
```

- `TypeOrmModule.forRoot(options)` and `forRootAsync({ imports, inject, useFactory })`, once, with `type: 'postgres'`, `url` (no query parameters) or `host`, `port`, `username`, `password`, `database` (node-pg's defaults and `PG*` variables fill what is missing), `entities: [...]`, `migrationsRun` with `migrations` of migration classes or `join(__dirname, '<glob>')`, `synchronize`, `logging` and `autoLoadEntities` `false`, `retryAttempts`/`retryDelay`;
- `DataSource` injected by type or with `@InjectDataSource()`, and `dataSource.query(sql, parameters)`;
- entity classes: `@Entity`, `@Column` (integer, numeric, floating-point, text, uuid, boolean, date, timestamp and JSON types), `@PrimaryColumn`, `@PrimaryGeneratedColumn` (`increment`, `uuid`), `@CreateDateColumn`, `@UpdateDateColumn`, `@ManyToOne`/`@OneToMany`/`@OneToOne` with `@JoinColumn`, and `@Index`/`@Unique`/`@Check` as metadata;
- `TypeOrmModule.forFeature([...])` and `@InjectRepository(Entity)`, with `find`, `findBy`, `findOne`, `findOneBy`, `findOneOrFail`, `findOneByOrFail`, `count`, `countBy`, `exists`, `existsBy` (`select`, `where` with `In`, `Not`, `IsNull`, `LessThan`, `LessThanOrEqual`, `MoreThan`, `MoreThanOrEqual`, `Like`, `ILike`, `Between`, `Equal`, `And`, `Or`, `order`, `skip`, `take`), and `create`, `merge`, `save`, `insert`, `update`, `delete`;
- `createQueryBuilder(alias?)` with `select`/`addSelect`, `where`/`andWhere`/`orWhere` with strings and `:name`/`:...list` parameters, `setParameter(s)`, `innerJoin`/`leftJoin` of the main alias's relations, `orderBy`/`addOrderBy`, `skip`/`take`/`limit`/`offset`, `getMany`, `getOne`, `getCount`, `getManyAndCount`, `getRawMany`, `getRawOne`, and `insert().values().orIgnore()`, `update().set().where()`, `delete().where()` with `execute()`;
- `QueryFailedError`, `EntityNotFoundError` and TypeORM's other errors, read exactly (`message`, `name`), not printed.

**Not yet:** other drivers (MySQL, sql.js, ...), TLS (`ssl`), `synchronize` and `logging` other than `false`, named data sources, `relations` and `leftJoinAndSelect` (entities of joined relations), cascades, eager and lazy relations, `@ManyToMany`, `@DeleteDateColumn`, column `transformer`s, `upsert`, `softDelete`, `remove`, `transaction()`, `DataSource.getRepository()` ([`NU0010`](./diagnostics#nu0010) at build, or a logged 500 when called: [what is supported](./compatibility#typeorm)).

Six difftest apps check it in both modes: `orm-typeorm-basic` (27 checks), `-root` (7), `-read` (49), `-write` (39), `-migrate` (6) and `-qb` (50), each count with its statement log and table dump (25, 5, 47, 37, 4 and 48 cases without them); typeorm 0.3.31 and pg 8.21.0 were checked in pair runs outside the repository.

## @prisma/client {#prisma-client}

Since 0.8.0 (M14): Prisma 7.10.1 with the prisma-client-js generator, on Postgres through `@prisma/adapter-pg`. The binary compiles each query with Prisma's own query compiler, the Rust crate the generated client ships as WebAssembly, linked into the engine at the client's engine hash, and runs the plan as the client and adapter-pg run it, on the runtime's node-pg client. The difftest compares the responses, every statement each side sent and the tables afterwards ([how](./verification#a-database)). Building nest-ultrafast from source takes Rust 1.89 since then.

```ts [difftest/apps/orm-prisma-read/src/prisma.service.ts]
@Injectable()
export class PrismaService extends PrismaClient implements OnModuleInit, OnModuleDestroy {
  constructor(config: ConfigService) {
    const connectionString = config.getOrThrow<string>('DATABASE_URL');
    super({
      adapter: new PrismaPg({ connectionString, max: 4 }),
    });
  }

  async onModuleInit() {
    await this.$connect();
  }

  async onModuleDestroy() {
    await this.$disconnect();
  }
}
```

- a class of the application that extends `PrismaClient` with `super({ adapter: new PrismaPg(options) })` (a connection string, or `connectionString`, `host`, `port`, `user`, `password`, `database` and `max`), one instance, `$connect()` and `$disconnect()`;
- `await` of a model's action, or a query returned by an async function: `findUnique`, `findUniqueOrThrow`, `findFirst`, `findFirstOrThrow`, `findMany`, `count`, `aggregate`, `groupBy`, `create`, `createMany`, `createManyAndReturn`, `update`, `updateMany`, `updateManyAndReturn`, `upsert`, `delete`, `deleteMany`, with `where` (scalar and relation filters), `select`, `include`, `omit`, `orderBy`, `cursor`, `distinct`, `take`, `skip`, nested writes and `increment`/`decrement`/`multiply`/`divide`; the client's value generators `now()`, `@updatedAt`, `uuid()`, `cuid()`; Decimal and Bytes values;
- `e instanceof Prisma.PrismaClientKnownRequestError` with `e.code`, `e.meta`, `e.clientVersion` and `e.name`;
- raw SQL: `$queryRaw` and `$executeRaw` as tags or of a `Prisma.sql` value, `$queryRawUnsafe`, `$executeRawUnsafe`, `Prisma.sql`, `Prisma.join`, `Prisma.raw`;
- interactive transactions: `$transaction(async (tx) => ..., { isolationLevel, maxWait, timeout })`, the callback an arrow function written there, with `tx` passed on to other methods typed `Prisma.TransactionClient`.

**Not yet:** the `prisma-client` (TypeScript) generator, other `PrismaClient` options and adapters, a `PrismaClient` used directly, `$extends` and the other `$` methods, `$transaction([...])`, a nested `tx.$transaction()`, a query inside `Promise.all([...])` or not awaited, BigInt results, reading or printing a Prisma error's message, and Prisma 6 and older ([`NU0010`](./diagnostics#nu0010) at build, or a logged 500 when called: [what is supported](./compatibility#prisma)).

Four difftest apps check it in both modes: `orm-prisma-read` (36 checks), `-relations` (62), `-write` (56) and `-tx` (30), each count with its statement log and table dump (34, 60, 54 and 28 cases without them).

## helmet

Since 0.9.0 (M15), with helmet 8. `app.use(helmet(options))` and `app.use(path, helmet(options))`, where the options are known when the application is built (literals and `const`s of them). helmet's middleware is then a pure function of its options: it sets and removes the same headers on every request. So the build runs the helmet the application installed, with those options, against a stand-in response that records each `setHeader` and `removeHeader` call (and a request that flags any read, which would make the result depend on the request), and the binary makes the same changes on every request that reaches the mount, before the routes, Nest's 404 and error replies, static files and CORS preflights. This follows the installed release exactly, without a port to keep in step with it.

**Not yet:** options computed at startup, options with functions (a CSP directive computed per request), options that make helmet throw (its message is quoted in the diagnostic), helmet's single middlewares (`helmet.frameguard()`, ...), and helmet 9 ([`NU0006`](./diagnostics#nu0006), [`NU0010`](./diagnostics#nu0010)).

`difftest/apps/middleware` (part of its 38 cases) checks helmet's defaults and helmet with options, on a route and a 404, under a case-insensitive mount, in both modes.

## cookie-parser

Since 0.9.0 (M15), with cookie-parser 1.4 over cookie 0.7 and cookie-signature 1.0. `app.use(cookieParser(secret))`, also under a path, with a string, a list of strings or no secret, computed at startup too. The result depends on each request's `Cookie` header, so the runtime ports it: `req.cookies` (cookie's `parse`: spaces, quotes, percent-decoding, a bad escape kept, the first of duplicates, `__proto__` skipped), `req.signedCookies` (HMAC-SHA256 `s:` values with the secrets in order, `false` when tampered), JSON cookies (`j:`) and `req.secret`. `crates/nest-ultrafast-runtime/tests/cookie_parser.rs` compares the port with cookie-parser in Node on 4,000 generated headers with both secret forms.

**Not yet:** `cookieParser(secret, options)` (cookie's `decode`; [`NU0006`](./diagnostics#nu0006)) and signing a cookie with `res.cookie(name, value, { signed: true })`.

`difftest/apps/middleware` (part of its 38 cases) checks plain, quoted, badly escaped, duplicate, integer-key, `__proto__`, `j:`, signed, tampered, other-secret and non-ASCII cookies in both modes.

## multer {#multer}

Since 0.10.0 (M16). File uploads through `@nestjs/platform-express`, with multer 2.5.0, busboy 1.6.0 and append-field ported: the request's multipart body is parsed as busboy parses it (boundaries, header blocks, `filename*`, latin1 names, every limit and truncation), multer's limits and errors apply, `req.body` is built as append-field builds it, and Nest's error replies are its own (413 `File too large`, 400s, 415, busboy's 500). Files are kept in memory, as multer's memory storage keeps them.

- `@UseInterceptors()` of `FileInterceptor(name, options?)`, `FilesInterceptor(name, maxCount?, options?)`, `FileFieldsInterceptor([{ name, maxCount }], options?)`, `AnyFilesInterceptor(options?)` and `NoFilesInterceptor(options?)`, with literal options: `limits` (also `NaN`, `Infinity` and `const`s the build computes), `preservePath`, `defParamCharset`, `defCharset`, `storage: memoryStorage()`;
- `MulterModule.register(options)`, `MulterModule.registerAsync({ imports, inject, useFactory })` (e-invoice-eu's form, a factory over an injected service), `MulterModule` by itself;
- `@UploadedFile()` (`req.file`) and `@UploadedFiles()` (`req.files`), with pipes;
- `ParseFilePipe` by class, `new ParseFilePipe({ validators, fileIsRequired, errorHttpStatusCode })` or `new ParseFilePipeBuilder()...build()`, with `MaxFileSizeValidator` and `FileTypeValidator({ fileType, skipMagicNumbersValidation: true })`;
- since 0.11.0 (M16b), `FileTypeValidator` without `skipMagicNumbersValidation`: the type file-type 22.3.0 detects from the file's bytes ([how](./how-it-works#file-types-from-the-bytes)), with `fallbackToMimetype`, `overrideMimeType` (the handler and later validators see the detected type), `errorMessage` and Nest's messages for a detected type, nothing detected and the fallback, and a `fileType` that is a regular expression literal without flags, directly or through a `const`, made of letters, digits, `-`, `_`, space, `.`, `\/`, `\.` and `|`, with `^` or `$` at the ends of an alternative (`/^image\//`).

Below `@nestjs/platform-express` 12.5.0 (for `ParseFilePipe`, `@nestjs/common` 12.5.0) every form above but `@UploadedFile()` and `@UploadedFiles()` by themselves is refused naming both releases (M18, since 0.13.0): the older releases run multer 2.2 to 2.4 and other file pipes. Releases differ inside the range (`@nestjs/platform-express` 12.6.1 rejects `__proto__` field names and defaults `NaN` limits, 12.7.0 lowers the field nesting depth from 32 to 5; `@nestjs/common` 12.7.0 validates files field by field), and the binary follows the installed release. `crates/nest-ultrafast-runtime/tests/multer.rs` compares busboy's events and bytes with Node on 3,607 bodies and multer with Nest on 2,400 requests at 12.5.0, 12.6.0, 12.6.1, 12.6.3, 12.7.0 and 12.7.2; `difftest/apps/multer` (109 cases) and the official sample `sample-29-file-upload` (20; since M16b its sources unchanged but the port) match in both modes, and since M16b `tests/file_type.rs` compares the detector with file-type in Node on 92,543 inputs and `tests/file_type_inflate.rs` its inflater on 150,000 deflate streams, with no difference under Node 26 and 22.

**Not yet:** `dest` and storage engines (`diskStorage()`, multer-s3: they write files or call the application back), `fileFilter`, `limits` computed at startup, a regular expression `fileType` with flags, groups, character classes or other escapes, a file-type other than 22.3.0, and the interceptors outside `@UseInterceptors()` ([`NU0003`](./diagnostics#nu0003), [`NU0010`](./diagnostics#nu0010)). A few malformed bodies whose outcome in Node depends on how the socket's reads split them are a [known difference](./compatibility#behavior-that-is-not-reproduced).

## @nestjs/schedule {#nestjs-schedule}

Since 0.12.0 (M17). @nestjs/schedule runs jobs on cron 4.4.0 and luxon 3.7, both JavaScript over Node's timers and ICU's time zones; the runtime ports what they do: cron's parser and its search for the next fire instant with luxon's rules for the times a DST change skips or repeats, over the IANA time zone database of the oracle Node (2026e) bundled in the binary, cron's `CronJob` with its timer, and Nest's explorer, orchestrator and `SchedulerRegistry` ([how it works](./how-it-works#scheduled-jobs-and-time-zones)). The official sample `27-scheduling` builds unchanged:

```ts [sample/27-scheduling/src/tasks/tasks.service.ts]
@Injectable()
export class TasksService {
  private readonly logger = new Logger(TasksService.name);

  @Cron('45 * * * * *')
  handleCron() {
    this.logger.debug('Called when the second is 45');
  }

  @Interval(10000)
  handleInterval() {
    this.logger.debug('Called every 10 seconds');
  }

  @Timeout(5000)
  handleTimeout() {
    this.logger.debug('Called once after 5 seconds');
  }
}
```

- `ScheduleModule.forRoot()` and `ScheduleModule.forRoot({ cronJobs, intervals, timeouts })` with literal booleans;
- on methods of providers and controllers, `@Cron(expression, options)` with a constant expression (a string, `CronExpression.X`, a `const`, a template or arithmetic the build folds) and the constant options `name`, `timeZone` (an IANA name, `UTC±h[:mm]`, `local`), `utcOffset`, `waitForCompletion`, `disabled`, `threshold`, `initialDelay` and `unrefTimeout`; `@Interval([name,] ms)` and `@Timeout([name,] ms)`;
- registration in Nest's order (controllers, then providers, each method in declaration order; unnamed jobs get a random UUID), mounting in `onApplicationBootstrap` (timeouts, intervals, then cron jobs), and stopping in `beforeApplicationShutdown`, where a running `waitForCompletion` job is awaited;
- a job's error logged as Nest logs it (`ERROR [Scheduler]`, printed as `util.inspect` prints it, without V8's frames), which stops neither the job nor the others; cron's missed-deadline warning and `threshold`;
- an injected `SchedulerRegistry`: `doesExist()`, `getCronJob()` with the job's `start()`, `stop()`, `lastDate()` and `fireOnTick()`, `getCronJobs()` (the `Map`), `deleteCronJob()`, `getIntervals()`, `getTimeouts()`, `deleteInterval()` and `deleteTimeout()`, on the jobs the decorators declare, with Nest's errors for a missing name;
- Since 0.14.0 (M17b): `@Cron()`'s expression and `timeZone` as `process.env.NAME ?? 'text'` or `process.env.NAME || 'text'` (in place or through module-level `const`s), read when the job is mounted, except next to `@nestjs/config`; jobs, intervals and timeouts the application makes at run time and adds with `addCronJob()`, `addInterval()` and `addTimeout()` ([below](#cron)), with `getInterval()`/`getTimeout()` and the deletes on them, a duplicate name answered with Nest's 500, and these entries stopped at shutdown too.

What cron would reject when Nest mounts the job (an invalid expression, zone or offset, `timeZone` with `utcOffset`, a date that never comes) is a located [`NU0010`](./diagnostics#nu0010) quoting cron's message, and so are two jobs of one kind under one name.

**Not yet:** `ScheduleModule.forRootAsync()`, decorator arguments that are neither constants nor the environment forms above (and `name`, `@Interval()` and `@Timeout()` from the environment), and zones Node's ICU knows but the IANA database lacks (`PST`, `+09:00`, refused when the job is mounted). The lines of jobs that throw a V8 error, cron's warnings and an environment value cron rejects at mount are [known differences](./compatibility#behavior-that-is-not-reproduced).

`difftest/apps/schedule` (17 cases) checks the registry and what the jobs did over HTTP, and `difftest/schedule.mjs` compares the lines the jobs of `sample-27-scheduling` (the sample's sources unchanged but the port), `schedule-jobs` and `schedule-shutdown` write, both programs started at the same instant ([Verification](./verification#scheduled-jobs)), in both modes. M17b adds `schedule-dynamic` (18 cases: run-time jobs, the registry, `DateTime`s, the environment forms) and its two `schedule.mjs` scenarios (cron's `[Cron] error in callback` lines, the registry at `SIGTERM`).

### cron and luxon in the application {#cron}

Since 0.14.0 (M17b). An application that imports `cron` itself (`import { CronJob, CronTime } from 'cron'`) makes jobs at run time, often to add them to `SchedulerRegistry`:

```ts [difftest/apps/schedule-dynamic/src/jobs.controller.ts]
const job = new CronJob('* * * * * *', () => {
  this.ticks += 1;
}, null, true);
this.registry.addCronJob('a', job);
const next = job.nextDate();
```

- `new CronJob(cronTime, onTick, onComplete, start, timeZone, context, runOnInit, utcOffset, unrefTimeout, waitForCompletion, errorHandler, name, threshold)` and `CronJob.from({ ... })` with a cron expression as the time and an arrow function written there as `onTick` (`async` too); `onComplete`, `context` and `errorHandler` only as `null` or `undefined`;
- a job's `start()`, `stop()`, `lastDate()`, `fireOnTick()`, `nextDate()`, `nextDates(n)`, `setTime(new CronTime(...))`, `isActive` and `isCallbackRunning`, as cron 4.4 runs them: what `onTick` throws (or its promise rejects with) is printed by cron's own `console.error('[Cron] error in callback', error)`, never by Nest's logger, and the job goes on;
- `new CronTime(source, timeZone, utcOffset)` with its `sendAt()`, `getNextDateFrom(date, timeZone)` and `getTimeout()`, and cron's errors (`You can't specify both timeZone and utcOffset`, `Invalid timezone.`, `ERROR: You specified an invalid date.`, the eight-year message);
- the luxon `DateTime`s cron returns, with `toISO()`, `toJSDate()`, `toMillis()`, `valueOf()`, `toJSON()` and `toString()`, the ISO text in templates and JSON; luxon itself is not an application package: `DateTime.now()`, `DateTime.fromISO()` and luxon's other methods are refused with [`NU0010`](./diagnostics#nu0010).

**Not yet:** a command as `onTick` (cron spawns it), a `Date` or `DateTime` as the time (a job that runs once), function values passed through the application's data, `CronTime.validateCronExpression()`, a job's `cronTime`, a `CronJob` or `CronTime` used as a string, and printing a `DateTime` (luxon's `util.inspect` form names the host's locale; located where the types show it, also inside an object or an array). `difftest/apps/schedule-dynamic` (18 cases, cron 4.4.0) and `schedule-cron-442` (3 cases, its own `cron` 4.4.2 without `@nestjs/schedule`: DST instants in Sydney and New York, `CronJob.from()` with `start()`/`stop()`) match in both modes, also under Node.js 22.24.0; `crates/nest-ultrafast-runtime/tests/cron.rs` compares the port with cron 4.4.0, 4.4.1 and 4.4.2 in Node.

## @nestjs/throttler {#nestjs-throttler}

Since 0.12.0 (M17). `ThrottlerGuard` with the in-memory storage, as 6.6.0 to 6.8.x answer, for the release the application installs:

```ts [difftest/apps/throttler-named/src/app.module.ts]
@Module({
  imports: [
    ThrottlerModule.forRootAsync({
      imports: [],
      useFactory: async () => ({
        throttlers: [
          { name: 'long', ttl: 60_000, limit: 3 },
          { name: 'short', ttl: 20_000, limit: 2, blockDuration: 15_000 },
          { name: 'quiet', ttl: 60_000, limit: 1, setHeaders: false },
        ],
        errorMessage: 'Slow down',
      }),
    }),
    LimitsModule,
  ],
  controllers: [QuietController],
  providers: [{ provide: APP_GUARD, useClass: ThrottlerGuard }],
})
export class AppModule {}
```

- `ThrottlerModule.forRoot(throttlers)` and `forRoot({ throttlers, setHeaders, errorMessage, ipv6SubnetPrefix })` (a string `errorMessage`), `forRootAsync({ imports, inject, useFactory })`; each throttler's `name`, `ttl`, `limit`, `blockDuration` and `setHeaders`;
- `ThrottlerGuard` as `APP_GUARD` and in `@UseGuards()`, and classes that extend it and override `getTracker`, `generateKey`, `shouldSkip`, `throwThrottlingException`, `getErrorMessage` or `canActivate`, with `super.canActivate(context)`, `super.getTracker(req)` and `super.throwThrottlingException(...)`;
- `@Throttle({ name: { limit, ttl, blockDuration } })` and `@SkipThrottle()` (also `{ name: false }`) on controllers and handlers, with constants, `seconds()` to `weeks()` included;
- the 429 `ThrottlerException` with Nest's body and the `Retry-After`, `X-RateLimit-Limit`, `-Remaining` and `-Reset` headers (suffixed with the throttler's name except for `default`), which stay on the 429 reply; `ThrottlerException` thrown by the application and tested with `instanceof`;
- the default tracker of the installed release: `req.ip` before 6.7.0; from 6.7.0 IPv4-mapped IPv6 as IPv4 and other IPv6 masked to `ipv6SubnetPrefix` bits (/64), from 6.8.0 NAT64 as IPv4 too; under `trust proxy` as the application sets it.

**Not yet** ([`NU0010`](./diagnostics#nu0010) where it is written): `storage` (Redis and application storages: the binary keeps the in-memory one only), `@InjectThrottlerStorage()`, `@InjectThrottlerOptions()`, the options `skipIf`, `getTracker`, `generateKey`, `ignoreUserAgents` and a function `errorMessage` (override the guard's method instead), values that are not constants in `@Throttle()`, an empty throttler list, `useClass`/`useExisting`, a constructor in a class that extends the guard, and the guard's other members ([`NU0007`](./diagnostics#nu0007)). A hit's expiry differs from 6.6.0 and 6.7.0 only when their timers run late ([known differences](./compatibility#scheduled-jobs-and-rate-limiting)).

`difftest/apps/throttler` (46 cases), `throttler-named` (19) and `throttler-guard` (16) check it in both modes, at 6.8.0 and with 6.6.0, 6.7.0 and 6.7.1 swapped in.

## zod and valibot {#zod-and-valibot}

Since 0.17.0 (M21). The schemas of Nest's `StandardSchemaValidationPipe` and `StandardSchemaSerializerInterceptor` ([features](./features#standard-schema)), as the official samples `35-zod-validation` and `36-valibot-serializer` write them:

```ts [sample/36-valibot-serializer/src/schemas/user-response.schema.ts]
export const UserResponseSchema = v.pipe(
  v.object({
    id: v.number(),
    firstName: v.string(),
    lastName: v.string(),
    role: v.object({ id: v.number(), name: v.string() }),
  }),
  v.transform(input => ({
    id: input.id,
    firstName: input.firstName,
    lastName: input.lastName,
    fullName: `${input.firstName} ${input.lastName}`,
    role: input.role.name,
  })),
);
```

- A schema is read when the application is built, from the top-level `const` that `@Body({ schema })`, `@Query()`, `@Param()`, `@SerializeOptions({ schema })` or the interceptor's options name; a shape's value may name another schema `const`.
- **zod** (classic API, `import { z } from 'zod'`): `z.object()`, `z.string()`, `z.number()`, `z.boolean()`, `z.array()`, `z.enum([...])`, `z.literal()`, `.int()`, `.min(n)`, `.max(n)`, `.optional()`, `.nullable()`; zod's English messages, lengths in code points, unknown keys stripped.
- **valibot**: `v.object()`, `v.string()`, `v.number()`, `v.pipe(schema, v.transform(arrow))`; valibot's messages and its printing of the received value; an array taken as an object.

**Not yet** ([`NU0010`](./diagnostics#nu0010) where it is written): other builders (those of `z.coerce` and `z.iso` too), methods and actions, custom messages, `z.config()` and valibot's global settings, a schema built in code or held in a `let`, `?.`, `z['string']()` and spread arguments, keys every object inherits, an async transform, and zod or valibot called by handler code (`.parse()`, `.safeParse()`).

`crates/nest-ultrafast-runtime/tests/zod.rs` and `valibot.rs` compare the ports with the packages on 39,600 and 36,300 generated values (with Nest's messages); `difftest/apps/sample-35-zod-validation` (20 cases), `sample-36-valibot-serializer` (3), `standard-schema-zod` (54) and `standard-schema-valibot` (22) check them in both modes, at @nestjs/common 12.6.3 and at 12.0.0, 12.4.2 and 12.7.6.

## hbs {#hbs}

Since 0.17.0 (M22). The view engine of `app.setViewEngine('hbs')` ([features](./features#views)), as the official sample `15-mvc` uses it:

```ts [sample/15-mvc/src/main.ts]
app.useStaticAssets(join(__dirname, '..', 'public'));
app.setBaseViewsDir(join(__dirname, '..', 'views'));
app.setViewEngine('hbs');
```

- The application does not import hbs: Express loads it. The build finds the same copy, checks its version and handlebars', and parses the views the routes name, and `layout.hbs`, with that handlebars.
- 4.1.1 is the first release that renders with the prototype-access options the port reproduces.

**Not yet** ([`NU0010`](./diagnostics#nu0010) in the template): partials, helpers of the application, helper arguments, <code v-pre>{{#with}}</code>, <code v-pre>{{lookup}}</code>, <code v-pre>{{log}}</code>, block parameters, `@root`, literals and subexpressions, decorators and raw blocks. Calls of hbs itself (`registerPartials()`, `registerHelper()`) are refused where they are written, and so are other view engines ([`NU0006`](./diagnostics#nu0006)).

`crates/nest-ultrafast-runtime/tests/hbs.rs` compares the port with the package on 7,000 generated templates with six contexts each and 30,000 strings of random template tokens (38,490 renderings), and the build's check with the port's own refusals; `difftest/apps/sample-15-mvc` (9 cases), `views` (31), `views-production` (7) and `views-extension` (11) check it in both modes, with hbs 4.4.0 and with 4.1.1 and 4.3.1.

## `@nestjs/platform-fastify` {#nestjs-platform-fastify}

Since 0.18.0 (M23). An application on Nest's Fastify adapter, as the official samples `10-fastify` and `17-mvc-fastify` write it:

```ts [src/main.ts]
const app = await NestFactory.create<NestFastifyApplication>(
  AppModule,
  new FastifyAdapter(),
);
await app.listen(3000, '0.0.0.0');
```

- It answers as Nest on Fastify does, which is not as on Express: paths are case-sensitive and a trailing slash counts, a body may have 1 MiB before it is a `413` (100 KiB on Express), another content type than JSON, form or text a `415`, and replies have no `X-Powered-By` and no `ETag`.
- `app.listen(port)` listens on `localhost` only, as Fastify does. In a container write the host, `'0.0.0.0'`.
- Nest 12.6.2 is the floor: older releases answer malformed URLs, unmatched routes, forms and a `205` in other ways, and are refused with [`NU0010`](./diagnostics#nu0010) naming the installed one.
- **Static files**: `app.useStaticAssets({ root, prefix })` with `index`, `extensions`, `dotfiles`, `etag`, `lastModified`, `cacheControl`, `maxAge` in milliseconds, `immutable`, `acceptRanges` and `decorateReply`. A more specific route of the application wins, and a directory answers with its index without a redirect.
- **Views**: `app.setViewEngine({ engine: { handlebars }, templates })` with `@Render('name')`, for the templates [`hbs`](#hbs) supports. There is no default layout. A view is read on every request; under `NODE_ENV=production` its compiled template is kept.
- Of the packages above, `@nestjs/config`, `@nestjs/jwt`, `@nestjs/event-emitter`, `@nestjs/schedule`, `cron`, `@nestjs/typeorm`, `@prisma/client`, zod, valibot and the decorators of `@nestjs/swagger` are compared with Nest on Fastify.

**Not yet** (each a located diagnostic with its reason): `@Res()`, `@Sse()`, middleware, `app.enableCors()`, `app.register()`, `app.enableShutdownHooks()`, `app.getHttpAdapter()`, options of the adapter, uploads, `SwaggerModule`, and the packages reproduced as they answer on Express: `@nestjs/serve-static`, `@nestjs/throttler`, `@nestjs/passport`, `@nestjs/cache-manager`, `@nestjs/observe`, helmet, cookie-parser, multer and hbs. The whole list with its messages: [Applications on Fastify](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/diagnostics.md#applications-on-fastify).

The difftest apps `sample-10-fastify`, `sample-17-mvc-fastify` and ten `fastify-*` apps check it in both modes, and `difftest/wire.mjs` its connections ([verification](./verification#raw-connections)).

## Gateways: `@nestjs/websockets` {#gateways}

On `main` (M24), not released. A gateway on Express runs on Socket.IO, Nest's default, or on ws, as the official samples `02-gateways` and `16-gateways-ws` write it:

```ts [src/main.ts]
const app = await NestFactory.create(AppModule);
app.useWebSocketAdapter(new WsAdapter(app)); // left out: Socket.IO
await app.listen(3000);
```

- Nest 12.5.0 is the floor: older releases answer handshakes and close clients in other ways, and are refused with [`NU0010`](./diagnostics#nu0010) naming the installed one. `@nestjs/websockets` and the adapter's package must have the version of `@nestjs/core`.
- The application's sources stay as they are, and so do its clients: `socket.io-client`, browsers, any WebSocket client.
- `ws`, `engine.io` and `socket.io` are ported to the runtime, not run. In the range, what a release changed follows the installed one.
- `serveClient` is on, as in Nest: the browser's bundle is served from the binary under the path of Socket.IO.

**Not yet** (each a located diagnostic with its reason): gateways on Fastify, an adapter class of the application's own (a `RedisIoAdapter`) and every Redis adapter, `perMessageDeflate`, `forwardRef()` between a gateway and a service, `AuthGuard()` and a counting `ThrottlerGuard` around messages. What is supported and refused, by area: [compatibility](./compatibility#gateways).

`difftest/io.mjs` and `difftest/ws.mjs` compare fourteen apps with real Nest in both modes, the two samples among them ([verification](./verification#gateways)).

## One module per package, in each half

| Half | File | What it knows |
| --- | --- | --- |
| frontend | `frontend/lib/packages/<name>.mjs` | which exports it handles, which versions are supported, how the call's options are read and checked |
| translate | `crates/nest-ultrafast-translate/src/packages/<name>.rs` | what the package means to the program: whole-program checks, what its modules provide and export, the Rust code for what it mounts, creates and subscribes |
| runtime | `crates/nest-ultrafast-runtime/src/packages/<name>/` | what the package does while the app runs |

Each half has a **registry** (`PACKAGES` in `frontend/lib/packages/index.mjs` and in `crates/nest-ultrafast-translate/src/packages/mod.rs`). The core asks the registry and never names a package; the runtime core provides extension points (`middleware::Layer`, container factories, interceptors), not packages.

Options must be literals the build can read: a string, number, boolean, `null` or `undefined`, an array or object literal of them, a `const` holding one, or for a path, `join`/`resolve`/`dirname` over `__dirname`, `import.meta.url` or `process.cwd()`. Each unsupported option is a diagnostic of its own, naming it.

## Adding a package

1. `frontend/lib/packages/<name>.mjs`: export `{ specifier, versions, runtime, help, modules }`, with `versions` the difftested version up to the next major and a spec for each package in `runtime` ([version policy](#version-policy)); read each option and report every one you do not support, naming it. Add it to `PACKAGES`.
2. `crates/nest-ultrafast-translate/src/packages/<name>.rs`: implement `Package`, parse the options into a typed struct with `deny_unknown_fields`, and add it to `PACKAGES`.
3. `crates/nest-ultrafast-runtime/src/packages/<name>/`: the behavior, against the core's extension points; compare its helpers with Node in a `tests/` file where they are ports of npm code.
4. A difftest app that uses every supported option, the corpus app's cases, and the package's row in the diagnostics reference.
