---
title: Verification
description: How nest-ultrafast checks that a translated app answers like real NestJS - the differential test, the wiring, shutdown and startup checks, raw connections, the corpus of nestjs/nest samples, the real-app corpus, CI and the daily drift workflow.
---

# Verification

"Matches real NestJS" has one definition here: the **differential test**. It builds an unchanged Nest app twice, once as the real Node.js application (the **oracle**) and once with `nest-ultrafast build` (the **candidate**), sends both the same requests and compares the responses.

```bash
npm run difftest                     # every app that has a cases file, engine mode (the default build)
node difftest/run.mjs hello-world    # one app
node difftest/run.mjs --native       # the same, with the native build
```

## What the difftest does

For each app in `difftest/apps/` with a `difftest/cases/<app>.json`:

1. **Oracle build** with the app's own `tsc -p tsconfig.build.json`, writing `dist/main.js`.
2. **Candidate build** with `cargo run -q -p nest-ultrafast-cli -- build --app difftest/apps/<app>`, writing `dist/app`: an engine-mode build, after the runner has built the release engine once. With `--native`, `build --native` (a release cargo build).
3. **Start both** on free ports, in the app's directory (where `@nestjs/config` finds `.env`), with `PORT=<port>`, `NO_COLOR=1` and the app's [variables of the process](#variables-of-the-process).
4. **Send** each case to both with `node:http`, each request on a new connection. A case with `"concurrent": n` is sent n times at once and the n responses are compared as a multiset.
5. **Compare** status, headers and body, and print `ok` or `FAIL` with every difference.

A case does not state the expected response: the oracle produces it on every run.

### Variables of the process

Since M9, an app may come with `difftest/cases/<app>.env.json`: one object of strings that the runner adds to both servers' environment, oracle and candidate alike, for what a deployment sets besides the app's env files (`config.env.json` sets, among others, a variable the `.env` file also has, to show that the process wins, and an empty one). The app's `.env` files stay in its directory, as in a real project. A file ending in `.env.json` is never taken for a cases file.

### A database {#a-database}

Since M13, an app may declare a Postgres database in `difftest/cases/<app>.db.json`: the SQL that seeds it and the variables each server starts with (`DATABASE_URL` with that side's own address and database). The six `orm-typeorm-*` apps and, since M14, the four `orm-prisma-*` apps do. On the first such app, the runner starts one **PostgreSQL 18.7** from npm `embedded-postgres` (pinned exactly in the root `package.json`, so local runs and CI use the same binaries; C locale, the server's time zone UTC, `127.0.0.1` on a free port) and stops it at the end of the run. Each app gets a seeded template database, and the oracle and the candidate each get a fresh copy of it, so both start from the same rows and neither sees the other's writes. Each side reaches its copy through a **recording proxy** that writes down every message its client sends, per connection: startup parameters, queries, `Parse`/`Bind` with their values, `Describe`, `Execute`, `Sync`, `Close`, `Terminate` (the password exchange only as `auth`, SCRAM's nonces being random).

After the cases, with both servers stopped, two more checks count as cases of the app: **`[db] statement log`**, the two sides' messages, and **`[db] table dump`**, every table of the `public` schema with its columns, types, defaults and rows, and every sequence. A response can match while the database got something else (another statement, a missing transaction, an extra column written): several negative controls failed only the statement log. Timestamps the server's clock writes (`DEFAULT now()`, TypeORM's create and update dates) are masked by name (`masks` in the file), in the dump and per case; since M14, identifiers Prisma's client generates at random (`cuid()`, `uuid()`) and its `now()` are masked only in their exact format (`generated` and `logMasks`), so a wrong format is still a difference; nothing else is relaxed. For an app with a Prisma schema, the runner first runs `prisma generate`, which writes the client both the oracle and the candidate build read. Database cases run one after another, never `concurrent`, so each connection's log is deterministic.

### Normalization

Only these normalizations are applied:

- header names are lower-cased and header order is ignored; a repeated header is joined with `", "`;
- `date`, `connection` and `keep-alive` are dropped on both sides;
- status codes must be equal, header values must be equal as strings (`x-powered-by`, `content-type`, `content-length` and `etag` included), and bodies must be equal **byte for byte**;
- with `"stdout": true`, what each server printed to stdout while the case ran must be equal too.

A case whose response holds a value that differs on every run (the UUID of `randomUUID()`) may carry a `mask` of regular expressions, replaced in both responses before they are compared. Everything the mask does not replace is still compared exactly.

### JSON Web Tokens

A token `JwtService.sign()` makes holds `iat`, the second it was signed in, so the two servers sign different text unless they answer in the same second. Since M11 such a case names its secret (`"jwt": { "secret": "..." }`) and the token is **verified, not masked**: on each side, its signature must be the HMAC (HS256, HS384 or HS512) of its first two parts with that secret and its `iat` a second between the request and the answer; between the sides, the headers must be equal byte for byte, the claims equal in order and value except `iat`, `exp` and `nbf`, and `exp - iat` and `nbf - iat` equal. The rest of the response is compared byte for byte with each token replaced by `<jwt #n>` (an `etag` is checked to be Express's weak ETag of its own body, then left out). `node --test difftest/jwt.test.mjs` (9/9 at `7720ce8`) checks that a changed claim, another lifetime, a reordered claim, a wrong secret, an `iat` outside the request and another header are each reported. The tokens the cases send are fixed text, regenerated by `difftest/apps/{jwt,passport}/scripts/tokens.mjs --write`.

## Current result

Against NestJS 12.6.3 / `@nestjs/platform-express` on Express 5.3.0 / Node 26 (the apps on Fastify: `@nestjs/platform-fastify` 12.6.3 on Fastify 5.12.8):

| App | Milestone | Cases matched |
| --- | --- | --- |
| `hello-world` | M0 | 29/29 |
| `params` | M1 (M18 added the `ParseUUIDPipe` cases of `/uuid/*`) | 122/122 |
| `di` | M2 | 45/45 |
| `async` | M3a | 46/46 |
| `pipeline` | M3b (M18 added falsy `constructor` keys, 0.17.0 more bodies) | 117/117 |
| `providers` | M4 (M18 added the hook order with property injection) | 44/44 |
| `bootstrap` | quick wins | 56/56 |
| `serve-static` | M5 | 60/60 |
| `cache-manager` | M5 | 60/60 |
| `event-emitter` | M5 | 42/42 (stdout compared) |
| `nest-new` (the `nest new` scaffold, unchanged) | M9 | 18/18 |
| `observe` (`@nestjs/observe` without `instrument`) | M9 | 15/15 |
| `config` (two env files, every dotenv case found, factories, paths) | M9 | 76/76 |
| `config-override` (`override`, `skipProcessEnv`, `ConfigModule` by itself) | M9 | 10/10 |
| `config-ignore` (`ignoreEnvFile`) | M9 | 6/6 |
| `bootstrap-forms` (`const` arrow bootstrap, `const`s, `Number(PORT)`, computed prefix) | M9, 0.3.0 | 12/12 |
| `bootstrap-imported` (the bootstrap imported from another file) | M9, 0.3.0 | 6/6 |
| `cors-default` (`app.enableCors()`, host from the environment, `.catch()`) | M9, 0.3.0 | 16/16 |
| `cors-options` (the `cors` option: origins, methods, headers, credentials, max age) | M9, 0.3.0 | 19/19 |
| `cors-continue` (`origin: true`, `preflightContinue`) | M9, 0.3.0 | 16/16 |
| `cors-fixed` (one fixed origin, `optionsSuccessStatus`) | M9, 0.3.0 | 16/16 |
| `bootstrap-config` (port and host from `ConfigService`, `app.get()` of a provider, `Logger`) | M9, 0.3.0 | 7/7 |
| `bootstrap-logger` (`logger` levels, `useLogger()`, the static `Logger`) | M9, 0.3.0 | 4/4 |
| `params-custom` (`createParamDecorator()`, `ParseUUIDPipe`, parse-pipe options) | M10, 0.4.0 | 88/88 |
| `logger-providers` (`Logger` fields of providers and controllers) | M10, 0.4.0 | 10/10 |
| `syntax` (`?.`, destructuring, defaults, spreads, loops, `switch`, `typeof`, `instanceof`) | M10, 0.4.0 | 68/68 |
| `module-scope` (module `const`s, enums, functions, constructor bodies, getters, statics, inheritance) | M10, 0.4.0 | 31/31 |
| `exceptions` (`try`/`catch`/`finally`, `throw new Error()`, caught errors; since M18 `errorCode` bodies) | M10, 0.4.0 | 71/71 |
| `req-res` (`@Req()`, `@Res()` with and without `passthrough`) | M10, 0.4.0 | 72/72 |
| `swagger` (`@nestjs/swagger`'s decorators, DTOs under `ValidationPipe`; since 0.5.0 the M11 argument forms) | M10, 0.4.0 | 35/35 |
| `jwt` (`JwtModule`, `JwtService`, factories with `ConfigService`, `payload.sub`) | M11, 0.5.0 | 65/65 |
| `passport` (passport-jwt and passport-local strategies, `AuthGuard` and its subclasses, a JWT login) | M11, 0.5.0 | 121/121 |
| `caught-errors` (caught errors read and printed by `Logger` and `console`) | M11, 0.5.0 | 71/71 |
| `stdlib-strings` (string, number and `Math` methods, `Number.*`, the URI functions) | M12, 0.6.0 | 252/252 |
| `stdlib-date` (`Date`, under `TZ=UTC`) | M12, 0.6.0 | 317/317 |
| `stdlib-collections` (`Map`, `Set`, live iteration, `Array.from`) | M12, 0.6.0 | 387/387 |
| `stdlib-arrays` (array methods with callbacks, V8's sort, `Object.*`, `JSON`) | M12, 0.6.0 | 670/670 |
| `stdlib-node` (`node:crypto`, `Buffer`, `node:path`, `URL`, `Promise.allSettled`/`race`; since 0.16.0 (M20), `fs.readFileSync()` and `__dirname`) | M12, 0.6.0; M20, 0.16.0 | 909/909 |
| `orm-typeorm-basic` (`forRootAsync()` with `ConfigService` and a URL, `DataSource.query()`, node-pg's value types) | M13, 0.7.0 | 27/27 |
| `orm-typeorm-root` (`forRoot()` from `process.env`, `@InjectDataSource()`, queries in lifecycle hooks, the pool closed at shutdown) | M13, 0.7.0 | 7/7 |
| `orm-typeorm-read` (entities, `forFeature()`, `@InjectRepository()`, the find methods and operators) | M13, 0.7.0 | 49/49 |
| `orm-typeorm-write` (`create`, `merge`, `save`, `insert`, `update`, `delete`) | M13, 0.7.0 | 39/39 |
| `orm-typeorm-migrate` (`migrationsRun` with migration classes and a `__dirname` glob) | M13, 0.7.0 | 6/6 |
| `orm-typeorm-qb` (query builders: selects, joins, paging, counts, raw results, builder writes) | M13, 0.7.0 | 50/50 |
| `orm-prisma-read` (a `PrismaClient` subclass with adapter-pg, `$connect`/`$disconnect`, model reads, filters, DateTime, Json, enums) | M14, 0.8.0 | 43/43 |
| `orm-prisma-relations` (`include`, nested `select`, relation filters, `_count`, `aggregate`, `groupBy`, Decimal, Bytes) | M14, 0.8.0 | 62/62 |
| `orm-prisma-write` (writes, nested writes, value generators, `PrismaClientKnownRequestError`, raw SQL) | M14, 0.8.0 | 56/56 |
| `orm-prisma-tx` (interactive transactions: isolation levels, `maxWait`, `timeout`, rollbacks) | M14, 0.8.0 | 30/30 |
| `bootstrap-code` (the bootstrap as code: `setupApp(app)`, `createApp()`, a global interceptor in a branch, CORS computed at startup) | M15, 0.9.0 | 14/14 |
| `express-settings` (`trust proxy`, `x-powered-by`, `etag`, `rawBody`, `useBodyParser()`, parsers under paths, `useStaticAssets()`) | M15, 0.9.0 | 67/67 |
| `express-defaults` (settings on the Express instance, `query parser` off, the application's own JSON parser replacing Nest's) | M15, 0.9.0 | 16/16 |
| `bootstrap-app-logger` (the application's own logger with `bufferLogs`, `app.resolve()`) | M15, 0.9.0 | 4/4 |
| `bootstrap-app-logger-routes` (the application's own logger in two modules, Nest's route lines with a prefix) | M15, 0.9.0 | 5/5 |
| `middleware` (`app.use()` of functions, path mounts, `next(err)`, error middleware, helmet, cookie-parser) | M15, 0.9.0 | 38/38 |
| `zone-abort` (create throws with the default `abortOnError`, `bufferLogs`, a `.catch()` handler) | M16, 0.10.0 | 5/5 |
| `zone-rethrow` (`abortOnError: false`: the application's `catch` gets the error) | M16, 0.10.0 | 5/5 |
| `zone-abort-plain`, `zone-rethrow-plain` (the same without `bufferLogs` or a handler) | M16, 0.10.0 | 5/5 each |
| `zone-load` (a throw while the files load) | M16, 0.10.0 | 5/5 |
| `swagger-setup` (every artifact of `setup()`, swagger-ui-dist's files with 304/206/416/`HEAD`, the stock-file guard, the compiler plugin) | M16, 0.10.0 | 76/76 |
| `sample-11-swagger` (nestjs/nest's `11-swagger`, unchanged but the port) | M16, 0.10.0 | 22/22 |
| `multer` (the interceptors, module options, limits and errors, `ParseFilePipe`; since M16b `FileTypeValidator` reading the bytes) | M16, 0.10.0; M16b, 0.11.0 | 109/109 |
| `sample-29-file-upload` (nestjs/nest's `29-file-upload`; since M16b its sources unchanged but the port) | M16, 0.10.0; M16b, 0.11.0 | 20/20 |
| `einvoice-nest` (e-invoice-eu's Nest layer, its library calls replaced by application code) | M16, 0.10.0 | 28/28 |
| `sample-19-auth-jwt` (nestjs/nest's `19-auth-jwt`, unchanged but the port) | M16, 0.10.0 | 24/24 |
| `throttler` (`forRoot()`, limits and blocks with their headers, `@Throttle()`/`@SkipThrottle()`, the IPv4, IPv6, mapped and NAT64 trackers, `ThrottlerException`) | M17, 0.12.0 | 46/46 |
| `throttler-named` (`forRootAsync()`, three named throttlers, `errorMessage`, `setHeaders: false`, the guard twice) | M17, 0.12.0 | 19/19 |
| `throttler-guard` (classes that extend `ThrottlerGuard` and override its methods, `super.` calls, a concurrent case) | M17, 0.12.0 | 16/16 |
| `schedule` (timeouts, intervals and cron jobs in zones and offsets, what they did, `SchedulerRegistry` and its errors) | M17, 0.12.0 | 17/17 |
| `params-uuid` (`ParseUUIDPipe` with `version: 7` and `'all'`, moved from `params-custom` so that it compiles at the floor) | M18, 0.13.0 | 9/9 |
| `timers` (`setTimeout()`/`setInterval()` with closures: coercion and order, fractional delays in whole milliseconds, a timer made in an interval's tick, consts, loop constants, fields, async callbacks, nested timers, self-clearing intervals, `ref`/`unref`/`hasRef`, `refresh()`) | M17b, 0.14.0 | 11/11 |
| `schedule-dynamic` (jobs made at run time with `new CronJob()`/`CronJob.from()`, `addCronJob()`/`addInterval()`/`addTimeout()`, duplicate names, `setTime()`, `nextDate()` and `DateTime`s, deletes that freeze ticks; `@Cron()` arguments from the environment, unawaited `stop()`/`fireOnTick()`) | M17b, 0.14.0 | 18/18 |
| `schedule-cron-442` (its own cron 4.4.2 without `@nestjs/schedule`: DST instants as 4.4.2 answers them, `CronJob.from()` with `start()`/`stop()`) | M17b, 0.14.0 | 3/3 |
| `sse` (`@Sse()` with `interval`, `timer`, `of`, `from` and `EMPTY` through `map`, `filter`, `take` and `tap`: every `MessageEvent` field, errors before and after the headers, `@Header()`/`@HttpCode()`, a client that leaves, three at once, HEAD) | M20, 0.16.0 | 21/21 |
| `sse-values` (values and `data` that are no string, errors after the headers with `RouterResponseController`'s lines) | M20, 0.16.0 | 10/10 |
| `sample-28-sse` (nestjs/nest's `28-sse`, unchanged but the port and `node` in tsconfig's `types`) | M20, 0.16.0 | 6/6 |
| `sample-35-zod-validation` (nestjs/nest's `35-zod-validation`, unchanged but the port and `node` in tsconfig's `types`: `StandardSchemaValidationPipe` with a zod schema) | M21, 0.17.0 | 20/20 |
| `sample-36-valibot-serializer` (nestjs/nest's `36-valibot-serializer`, unchanged but the port and `node` in tsconfig's `types`: `StandardSchemaSerializerInterceptor` with a valibot `v.transform()`) | M21, 0.17.0 | 3/3 |
| `standard-schema-zod` (the pipe at controller, handler and parameter level with its options, `@Body`/`@Query`/`@Param` schemas, every zod builder of the subset, cut messages, the serializer with arrays and failures) | M21, 0.17.0 | 54/54 |
| `standard-schema-valibot` (the global pipe and interceptor, `@SerializeOptions()` of handlers, transforms, valibot's messages and path keys, arrays taken as objects) | M21, 0.17.0 | 22/22 |
| `sample-15-mvc` (nestjs/nest's `15-mvc`, unchanged but the port: `useStaticAssets()`, `setBaseViewsDir()`, `setViewEngine('hbs')`, `@Render()`) | M22, 0.17.0 | 9/9 |
| `views` (two views directories, layouts, every kind of value, blocks and whitespace, async handlers, errors, a missing view, HEAD, 304, a view that changes and goes away while the application runs) | M22, 0.17.0 | 31/31 |
| `views-production` (`NODE_ENV=production`: views and layouts kept as first rendered) | M22, 0.17.0 | 7/7 |
| `views-extension` (views named with their extension, without `setViewEngine()`; request data with a `toString` or `toHTML`) | M22, 0.17.0 | 11/11 |
| `sample-10-fastify` (nestjs/nest's `10-fastify`, unchanged but the port) | M23, 0.18.0 | 20/20 |
| `sample-17-mvc-fastify` (nestjs/nest's `17-mvc-fastify`, unchanged but the port: static files and a Handlebars view) | M23, 0.18.0 | 15/15 |
| `fastify-edge` (where Fastify and Express differ: every kind of reply, routing, body parsers and their errors, the query, the request in guards and interceptors) | M23, 0.18.0 | 299/299 |
| `fastify-prefix` (a global prefix with excluded routes, a host and a callback of `app.listen()`, raw UTF-8 in a target) | M23, 0.18.0 | 29/29 |
| `fastify-static` (`useStaticAssets()` with six mounts: paths and their spellings, conditions, ranges, content types, files that come and go) | M23, 0.18.0 | 445/445 |
| `fastify-views` (`setViewEngine()` and `@Render()`: how a name finds its file, every kind of data, views that change while the application runs) | M23, 0.18.0 | 66/66 |
| `fastify-views-production` (`NODE_ENV=production`: compiled templates kept, and the one that is pushed out of the cache) | M23, 0.18.0 | 111/111 |
| `fastify-packages` (the packages accepted on Fastify: `@nestjs/jwt`, `@nestjs/event-emitter`, `@nestjs/schedule` with `cron`, the decorators of `@nestjs/swagger`, zod and valibot) | M23, 0.18.0 | 59/59 |
| `fastify-typeorm` (TypeORM on Fastify, its query, parameter and form objects handed to the repository) | M23, 0.18.0 | 31/31 |
| `fastify-prisma` (the same with Prisma) | M23, 0.18.0 | 30/30 |
| `fastify-top-level` (`const app = await NestFactory.create()` at the top level of `main.ts`, on Fastify) | M23, 0.18.0 | 6/6 |
| `bootstrap-top-level` (the same on Express; `app.get(X).m()` in place) | M23, 0.18.0 | 6/6 |
| `uploaded-file` (`@UploadedFile()` and `@UploadedFiles()` of what a guard, a middleware or a decorator put on the request, and `ParseFilePipe` over it) | M23, 0.18.0 | 63/63 |
| `fastify-uploaded-file` (the same without uploads, on Fastify) | M23, 0.18.0 | 44/44 |
| `sse-middleware` (`@Sse()` streams behind helmet, cookie-parser, a body parser and functions of the application) | M23, 0.18.0 | 66/66 |
| `sse-cors` (the same with `app.enableCors()`) | M23, 0.18.0 | 73/73 |
| `pipe-metadata` (what a pipe reads of its `metadata`: `metatype`, `type`, `data`) | M24, `main` | 51/51 |
| `builder-swc`, `builder-webpack` (the parameter types that `"builder": "swc"` and `"webpack"` write, `ValidationPipe`, the fields of a class) | M24, `main` | 26/26, 26/26 |
| **total** | | **6625/6625** |

The apps marked 0.3.0 are new in 0.3.0, those marked 0.4.0 in 0.4.0, those marked 0.5.0 in 0.5.0, those marked 0.6.0 in 0.6.0, those marked 0.7.0 in 0.7.0, those marked 0.8.0 in 0.8.0, those marked 0.9.0 in 0.9.0, those marked 0.10.0 in 0.10.0; M16b's changes are in 0.11.0, and the apps marked 0.12.0 are M17's, released in 0.12.0; M18's app and cases are released in 0.13.0; the apps marked 0.14.0 are M17b's, released in 0.14.0; the apps marked 0.16.0 are M20's, released in 0.16.0; the apps marked 0.17.0 are M21's and M22's, released in 0.17.0; the apps marked 0.18.0 are M23's, released in 0.18.0; the app marked `main` is M24's, not released. Each `orm-typeorm-*`, `orm-prisma-*`, `fastify-typeorm` and `fastify-prisma` count includes its [statement log and table dump](#a-database). The numbers are at `20e0c32`, M17b's last build commit, in both modes (macOS arm64, Apple M5, Node.js 26.15.0; ten of M16's eleven apps, M16b's `sample-29-file-upload` and `multer` cases, M17's four apps, the six apps M18 changed and M17b's three also under Node.js 22.24.0, CI's Node); `ffb3f35`, which changed only how the frontend finds the timer globals under `@types/node` 25 and 26, matched 4879/4879 again in engine mode. `cargo test --workspace` runs 582 tests at `af8ffbf` (542 passed at `20e0c32`, 544 at `ffb3f35`; the dotenv and top-level-code refusals and their repairs, released in 0.15.0, added the rest; macOS arm64, Node.js 26.15.0), and 595 at `82e1cab` (M19, 0.16.0: the 13 of `standalone_context.rs`) and 607 at `47e89fe` (M20, 0.16.0: `node_files.rs` and `sse.rs`), and 624 at `949683e` (M21: `standard_schema.rs`, `zod.rs` and `valibot.rs`), 630 at `222cbb7` (M22: `views.rs` and `hbs.rs`), 639 at `f512cf2`, 642 at `9beb14e`, 645 at `10da02e` (the repairs of M21 and M22) 647 at `4f8280a` (the order of queries started together) and 648 at `3937c19` (0.17.2), 682 at `795de70` (M23) and 731 at `1c5f27a` (M24). M20's three apps and 14 `stdlib-node` cases (4924/4924 in 76 apps) were run at `47e89fe` in both modes; M21's four apps (5006/5006 in 80 apps) at `949683e` in both modes, and also under Node.js 22.24.0 and 24.24.0 and at @nestjs/common 12.0.0 (core and platform-express 12.0.1, express 5.2.1), 12.4.2 and 12.7.6; M22's three apps (5053/5053 in 83 apps) at `222cbb7` in both modes, and also under Node.js 22.24.0 and 24.24.0 and at platform-express 12.0.1 (express 5.2.1), 12.4.2, 12.5.0 and 12.7.6; the repairs and `views-extension` (5079/5079 in 84 apps) at `f512cf2`, the repair of `ValidationPipe` (5101/5101) at `9beb14e`, the last repair of 0.17.0 ([GHSA-36jw-g5qj-89v3](https://github.com/junjuny0227/nest-ultrafast/security/advisories/GHSA-36jw-g5qj-89v3), 5138/5138) at `10da02e`, and that of the order of queries started together (5141/5141) at `4f8280a`, in both modes. M23's sixteen apps (6504/6504 in 100 apps) were run at `795de70` in both modes; its seven apps of routing, bodies, prefix, static files and views also under Node.js 22.24.0 and 24.24.0 and at Nest 12.6.2 and 12.7.6 while they were built. `pipe-metadata` and the cases M24 added (6625/6625 in 103 apps) were run at `1c5f27a` in both modes. Nine more checks run against real Nest:

- `node difftest/wiring.mjs`: for each wiring fixture, real Nest refuses to start and `nest-ultrafast build` refuses to build, **with the same message**. 16/16 match.
- `node difftest/shutdown.mjs`: `app.enableShutdownHooks()` on `SIGTERM`, `SIGINT` and `SIGHUP`, comparing the hook lines each process prints and how it ended; since 0.16.0 (M20) also `SIGTERM` to the sample `28-sse` (`forceCloseConnections: true`) while a client reads its event stream; and, since 0.18.0 (M23), what an application whose two hooks wait 1.5 seconds each answers from the signal on, to 31 raw clients: their bytes, whether their connection closed while the hooks ran, which handlers ran. 5/5 match at `01c6a6b` (4/4 before).
- `node difftest/observe.mjs` (M9): the log lines `@nestjs/observe` adds, which `run.mjs` does not compare: its startup notice (`LOG`, and `WARN` with `NODE_ENV=production`) on the `nest-new` app, 35 lines of the `observe` app (the "produced no spans" errors, a 500's error, and the `   Trace ID:` each ends with, from `x-request-id` or a random UUIDv7, masked by first appearance), and three variables that must stop the binary at startup because they would connect Observe. Nest's `[Nest] <pid> - <date>` prefix and the binary's `nest-ultrafast: ` are stripped first. 6/6 match.
- `node difftest/startup.mjs` (since 0.3.0): what `main.ts` does before and right after it listens, in 116 scenarios over 26 apps (M15 added 17: the bootstrap as code, Express's layer, the application's own logger, middleware; M16 25: Nest's ExceptionsZone for both `abortOnError` values, with and without `bufferLogs` and a handler, and a throw while the files load; M19, 0.16.0, 15: standalone application contexts, which listen to nothing and end by themselves, the official sample `18-context` unchanged, `context` and `context-rethrow`, compared on their exit status, stdout, stderr and logger lines: `get()`, `select()`, `{ strict: true }`, `resolve()`, `init()` again, the five lifecycle hooks in Nest's order, `close()` twice, a timer after it, tokens and modules that are not there in and outside Nest's ExceptionsZone, `onModuleInit` and each shutdown hook throwing, `abortOnError: false` with `bufferLogs`; 8 since 0.18.0 (M23): the listening address of an application on Fastify, bad and taken ports, a host and the callback of `listen()`). Each starts real Nest and the binary on the same port and compares whether it listens and on which host (`0.0.0.0`, `127.0.0.1`, `::1`, `localhost`, `::`), the exit status of a failed start (a hook throws, `PORT` not a number or out of range, the port taken, a host that does not resolve, a throw after `listen()`, with and without a `.catch()` handler), the stdout lines (`await app.getUrl()` included), the stderr lines (the `.catch()` handler's `console.error` lines included; the binary's own `nest-ultrafast:` lines and Node's report of an unhandled rejection left out) and the application's `Logger` lines, reduced to `LEVEL [Context] message` on both sides (Nest's own startup lines left out, and since M11 the V8 frames after Nest's `ExceptionHandler` entry of a failed start, and since M19 every V8 frame on Node's stderr, which a binary has none of; with the application's own logger, since M15, what it prints is the application's output and is compared as written). 116/116 match at `795de70` (108/108 before M23, 93/93 before M19).
- `node difftest/logs.mjs` (M10): the lines of the application's `Logger` fields, of the static `Logger` and of Nest's `ExceptionsHandler`, at startup and per request, reduced to `LEVEL [Context] message` on both sides. A `{ timestamp: true }` logger's ` +<ms>ms` is masked to ` +<n>ms` (whether it is there is compared), and so are V8's stack frames (`    at ` lines), which a binary has none of: at M10 after an `ExceptionsHandler` line, since M11 in every record, because the application's own lines may print a caught error (the ` {` that opens the error's properties is kept). Fifteen runs: `logger-providers` with every level, `NEST_LOG_LEVEL=warn`, `>=debug` and `error,log`, `exceptions`, `caught-errors`, and `event-emitter` (the `ERROR [Event]` lines of `@OnEvent` listeners that throw; where the listener's error text is V8's, the binary writes its own line instead, and only that the record is there is compared), and `passport` (the `ERROR [ExceptionsHandler]` lines of errors jsonwebtoken and passport-local throw past their callbacks), and since M15 `bootstrap-app-logger` (the application's own logger with `bufferLogs`) and `middleware` (a `Logger` line in a middleware, the `ExceptionsHandler` line of `next(new Error())`), and since M16 `einvoice-nest` (e-invoice-eu's `LoggingInterceptor` lines over multipart and JSON requests; its timing and the startup URL's port masked, each mask counted), and since 0.16.0 (M20) `sse-values` (`RouterResponseController`'s `ERROR` lines of errors after an event stream's headers), and since 0.17.0 (M22) `views` (a missing view with the `View` Express puts on the error, a missing layout, data that is no object) and `views-extension` (a view missing in one directory given as an array), and since 0.18.0 (M23) `fastify-prefix` (Fastify's query and parameters printed by `console.log`, an `ExceptionsHandler` line). 15/15 match.
- <span id="scheduled-jobs"></span>`node difftest/schedule.mjs` (M17): the lines `@nestjs/schedule`'s jobs write, which `run.mjs` cannot see. Each scenario starts real Nest and the binary at the same wall-clock instant (aligned to `.100` of a second), lets both run and ends both at the same instant, away from any moment a job writes on either side, and compares what each wrote, reduced as in `logs.mjs` (per logger context where jobs write at the same instant). Cron jobs fire on the wall clock, so both sides' ticks fall in the same seconds. Left out, and counted: cron's missed-deadline warnings (a late timer is the machine's load) and the text of a job's error that the binary does not reproduce (it writes its own line there). Three scenarios: the official sample `27-scheduling`, unchanged but the port and started at second 41 so its `@Cron('45 * * * * *')` fires in the window, with its `@Timeout(5000)` and `@Interval(10000)` lines (the sample has no routes: this is how it matches, an owner decision); `schedule-jobs` (job errors, overlapping and skipped `waitForCompletion` ticks, a disabled job); `schedule-shutdown` (`SIGTERM` during a `waitForCompletion` tick: the job ends before `onApplicationShutdown`, and how each process ended). M17b added six: two of `schedule-dynamic` (jobs made at run time whose `onTick` throws, compared with cron's own `[Cron] error in callback` lines, frames masked; `SIGTERM`, where the registry's run-time jobs, intervals and timeouts stop before `onApplicationShutdown` and a job never added keeps running) and four of `timers` that compare how a process ends when a timer callback's error escapes (a synchronous `Error`, an async rejection after an `await`, an interval's `HttpException` with its properties, a `TimeoutOverflowWarning` and then a throw): both exit with status 1, and Node's source line, caret, frames and `Node.js v<version>` line are left out ([known differences](./compatibility#behavior-that-is-not-reproduced)). 9/9 match.
- <span id="raw-connections"></span>`node difftest/wire.mjs` (M23, since 0.18.0): the bytes of a connection, which `run.mjs` cannot see because it sends whole requests through an HTTP client. Each of 1,229 rows is sent over TCP step by step to real Nest and to the binary, in three apps: `wire-express` 556, `wire-mounted` 226 (one JSON parser under a path) and `wire-fastify` 447. Compared are the bytes that answer every step, when the connection closes, and which handlers ran with which body: heads and bodies cut anywhere, sent slowly, broken off or malformed, `Expect: 100-continue`, chunked bodies with trailers, pipelined requests, clients that close their side or reset the connection. 16 rows are pinned [known differences](./compatibility#behavior-that-is-not-reproduced), checked to differ as described. Afterwards every socket must have been closed, both servers must still answer after many connections at once, and four bodies of 64 MiB that no parser may keep may grow the process by 32 MiB at most. 1,229/1,229 as expected at `01c6a6b` in both modes, under Node.js 22.24.0 and 26.15.0.
- <span id="gateways"></span>`node difftest/ws.mjs` and `node difftest/io.mjs` (M24, on `main`): WebSocket gateways. `ws.mjs` sends raw bytes to six apps on `WsAdapter`, the official sample `16-gateways-ws` unchanged among them, and compares every byte each client gets, when its connection ends and what the application prints. Several messages go in one packet, so the order of the replies shows how many microtasks each handler takes. `io.mjs` drives eight apps on Socket.IO, the sample `02-gateways` unchanged but the port among them, with a raw WebSocket client, one that only polls and the real `socket.io-client`, and compares every packet in order. At `1c5f27a` in both modes: `ws.mjs` 429/429 under Node.js 26.15.0, 427/427 under 24.24.0 and 426/426 under 22.24.0 (rows about what only a newer Node does run from that version on), `io.mjs` 182/182 under each; and at Nest 12.5.1 and 12.7.6 with ws 8.23.4 under 26.15.0, 429/429 and 182/182. The cause of the row that was red once before `976d5ea` (1,100 messages that wait) is found and repaired: the messages of a client that is read again could come behind timers that were due.

**Both build modes.** Each run checks one mode: [engine mode](./how-it-works#engine-mode), the default, or the native build with `--native`. Every app runs in both and matches in both (6625/6625 each at `1c5f27a`); `node difftest/wiring.mjs`, `node difftest/shutdown.mjs`, `node difftest/observe.mjs`, `node difftest/startup.mjs`, `node difftest/logs.mjs`, `node difftest/schedule.mjs`, `node difftest/wire.mjs`, `node difftest/ws.mjs` and `node difftest/io.mjs` take the same flag and match 16/16, 5/5 (4/4 before M23), 6/6, 116/116 (108/108 before M23), 15/15 (14/14 before M23), 9/9, 1,229/1,229, 429/429 and 182/182 in both modes. `--engine` is still accepted and changes nothing. An app that worked in one mode only would be listed, with the reason, in the `excluded` table of `difftest/run.mjs`, and a full run would say that it skipped it; the table is empty. Everything but the candidate build, the cases and the comparison included, is the same in both modes.

::: tip Negative controls
To check that the runner can actually fail, behavior in the runtime was temporarily broken and the difftest run again: route matching made case-sensitive, the `ParseIntPipe` message changed (params: 95/104), the lifecycle hook order reversed (di: 43/45), the interceptor chain nested in reverse (pipeline: 54/59), the cache key taken from `request.path` (cache-manager: 19/60), an env file winning over the process (config: 72/76), `get` not splitting property paths (config: 64/76), the runtime ignoring `x-request-id` (observe.mjs: 5/6), the global prefix's conditional inverted (bootstrap-imported: 1/6), `Vary` dropped for a fixed CORS origin (cors-fixed: 1/16), and more. Each M10 app came with its own: `finally` skipped after a `return` and `instanceof` ignoring the class itself (exceptions: 48/62), `res.send` never answering `304` (req-res: 67/72), `plainToInstance` defining no DTO fields (swagger: 24/29), defaults applied to `null` with `switch` not falling through (syntax: 54/68), the custom decorators' order and `data` changed (params-custom: 70/80), the logger dropping a message's last line (logs.mjs: 0/4). Each M11 app too: the bearer scheme compared case-sensitively and the default `handleRequest` without `!user` (passport: 23/86), an error's name and message split at the last `": "` (caught-errors: 70/71), `TokenExpiredError` named `JsonWebTokenError` with minutes read as seconds (jwt: 49/53 at the time), a rejected string answering `instanceof Error` true (event-emitter: 33/38). Each M12 app too: the `toFixed` tie rule changed, the final sigma off and `Math.round` as Rust's (stdlib-strings: 228/252), local fields shifted by an hour with two other breaks (stdlib-date: 190/313 at the time), iteration over a snapshot with three other breaks (stdlib-collections: 338/387), TimSort's gallop threshold changed with four other breaks (stdlib-arrays: 637/670), HMAC-SHA256 computed with SHA-224 with other breaks (stdlib-node: 869/895). Each M13 app too: `Date` parameters written with a `+01:00` offset (orm-typeorm-basic: 22/27), `Describe` of the statement instead of the portal (orm-typeorm-basic: 26/27, the statement log only), a `WHERE` without TypeORM's outer parentheses (orm-typeorm-read: 48/49, the statement log), no default columns in `RETURNING` (orm-typeorm-write: 32/39), `BEGIN` for `START TRANSACTION` (orm-typeorm-migrate: 5/6), no primary key in the order of paginated joins (orm-typeorm-qb: 49/50). Each M14 app too: the SQL placeholders numbered from 2 (orm-prisma-read: 8/36), the literal query compiled instead of the parameterized one (orm-prisma-read: 35/36, the statement log on `ILIKE`), `groupBy`'s keys before the aggregates (orm-prisma-relations: 59/62), no internal transaction around writes (orm-prisma-write: 52/56), `COMMIT` instead of `ROLLBACK` after a throw (orm-prisma-tx: 21/27), a function value that ignores its arguments (orm-prisma-tx: at least 13 failures in each mode). Each M15 app too: `enableCors()` not mounted, and `credentials` off (bootstrap-code: 0/14 each), `x-powered-by` ignored (express-settings: 0/47), the `trust proxy` hop count off by one (express-defaults: 12/13 at the time), Nest's JSON parser not skipped by name (express-defaults: 15/16), `InstanceLoader`'s text changed and a controller's line without the prefix (startup.mjs: 0/5 for the application's logger), falsy `j:` cookies parsed, helmet's removals ignored and the mount path not stripped (middleware: 26/36 at the time). M16's too: the ExceptionsZone's exit replaced by a rethrow (startup.mjs: zone-abort 3/7), the flush left out (zone-abort and zone-rethrow 5/13), `abortOnError: false` dropped (zone-rethrow 2/6), microtasks run after the zone ended the process (zone-abort-plain 3/4), `array[i] = v` a no-op (einvoice-nest: 22/28), `res.send(buffer)` sent as JSON (einvoice-nest: 27/28), `response.statusCode` always 200 (logs.mjs einvoice-nest: 0/1). M16b's too: the detected type's message changed (sample-29-file-upload: 16/20), and with `overrideMimeType` ignored as well (multer: 101/109). M17's too: `Retry-After` renamed (throttler-named: 9/19, throttler-guard: 10/16), NAT64 moved to 6.9.0 (throttler: 45/46), providers walked before controllers (schedule: 14/17), empty job names turned into UUIDs (schedule: 12/17), and in `schedule.mjs` a `waitForCompletion` tick no longer skipped or the logger context renamed (schedule-jobs) and a shutdown that does not wait for the running job (schedule-shutdown). M17b's too: an interval not re-armed, `clearTimeout()` and `refresh()` doing nothing, `hasRef()` always true and no delay coercion (timers: 3/9), no exit when a timer callback throws (`schedule.mjs` timers: 0/4), cron's release switches ignored (schedule-cron-442 fails `/cron/times`), an interval not cleared when it is deleted (schedule-dynamic fails `/jobs/delete`), an empty variable not falling back under `||` (schedule-dynamic: 17/18), and cron's `[Cron] error` text changed (`schedule.mjs` schedule-dynamic: 1/2). Every change was reverted afterwards.
:::

`crates/nest-ultrafast-runtime/tests/js_semantics.rs` compares the runtime's JavaScript semantics (number formatting, `JSON.parse` errors, property order, `+`, query and body parsing, `console.log` formatting) with a real Node.js process on thousands of generated inputs. Since M12, `builtins.rs`, `dates.rs`, `collections.rs`, `arrays.rs` and `node.rs` do the same for the standard library calls with Node 26 (`builtins.rs`, `arrays.rs` and `node.rs` also with Node 22, CI's Node). Since M16b, `file_type.rs` compares the port of file-type 22.3.0 with `fileTypeFromBuffer()` on 92,543 inputs and `file_type_inflate.rs` its inflater with Node's `DecompressionStream('deflate-raw')` on 150,000 streams, with no difference under Node 26.15.0 and 22.24.0. Since M17, `cron.rs` compares the port of cron 4.4.0 and luxon 3.7 with the packages in Node: 158,060 generated cases of an expression, a zone and a start (every DST change of 2015 to 2036 in 23 zones with 30-minute, 45-minute, two-hour, negative and midnight changes among them), each with cron's error or three chained fire instants, every bundled zone's offsets at each transition of 1970 to 2100, the process zone under 8 `TZ` values, and the bundled tz release against `process.versions.tz`, with no difference under Node 26.15.0 and 22.24.0; breaking the DST gap, the ambiguous-time guess, the fall-back fix-up or step parsing made 3,138 to 12,480 cases differ. Since 0.18.0 (M23), `fastify.rs` compares the ports of Fastify's parts with the installed packages (4,000 query strings, 18,000 URLs, 5,000 bodies), `fastify_static.rs` those of @fastify/send (20,000 `Range` headers, every known extension), and `hbs.rs` renders its templates also as @fastify/view calls Handlebars.

## The corpus

The corpus measures progress against real-world code: the **39 sample apps** of the nestjs/nest repository (`sample/01-cats-app` to `sample/39-file-storage`), pinned to commit `41d2d064e13c48999ef71f60cbefd6e549b88012` (`41d2d06`) and built unchanged.

```bash
npm run corpus                                       # node corpus/run.mjs: all 39 apps, both modes
node corpus/run.mjs --app 01-cats-app                # one app
node corpus/run.mjs --app 01-cats-app --mode native  # one mode: engine, native or both (the default)
```

For each app the runner installs the dependencies, builds it in engine mode (`nest-ultrafast build`) and then in native mode (`nest-ultrafast build --native`), and, if a build succeeded and `corpus/cases/<app>.json` exists, compares that build with real Nest using the difftest's code before the next one replaces it. The result is `corpus/results.json`, with one result per app and mode, deterministic so that a diff shows only real changes. The runner ends by saying whether the two modes' results differ anywhere.

**Current state: 21/39 build, 7 match, in both modes** (`corpus/results.json`; 33 of the apps measured at `976d5ea`, M24, on `main`, with Node.js 26.15.0). The six matching samples on port 3000 (`01-cats-app`, `20-cache`, `21-serializer`, `24-serve-static`, `25-dynamic-modules`, `30-event-emitter`) keep the entries of the last full run, before M16; copies of them on another port match at `976d5ea`, 102/102 cases in both modes. The two modes agree on every app, down to every located diagnostic of the 18 that do not build. (It was 19/39 building at M23 and 13/39 at M22; from M5 to M17b 8/39, with 6 matching; before M5, 5/39 and 3; at M4 and M3b, 1/39.) The M9 rerun changed no status: `@nestjs/config` now translates in `39-file-storage`, which still needs `@nestjs/storage`, multer and more, and six apps report other diagnostics than before (for example `NestFactory.create()` options are now reported at the option). The `nest new` app is not a nestjs/nest sample; the difftest and the `nest new` workflow cover it.

M16 (0.10.0), M16b, M17, M18 and M17b did not run the sample corpus again (it binds port 3000). `nest-ultrafast check --json` on all 39 at `d20265c` (M17b) passes for 12, as at `3f9733b` (M18) and `8edcd0e` (M17; every sample installs Nest 12.6.2, so M18's lower floor changes none, and no sample makes jobs at run time or calls the timer globals): the 8 below, `11-swagger` and `19-auth-jwt` (since M16), whose sources run as the difftest apps `sample-11-swagger` (22/22) and `sample-19-auth-jwt` (24/24) and match in both modes, `29-file-upload` (M16b, since 0.11.0), whose sources unchanged but the port run as `sample-29-file-upload` (20/20), and `27-scheduling` (M17, since 0.12.0), which has no routes and matches by the [scheduler comparison](#scheduled-jobs) in both modes (as `sample-27-scheduling`, its sources unchanged but the port). Before M17 it stopped at `@nestjs/schedule`; at 0.11.1, 11 passed (`7394b20`). With M19 (0.16.0), **13 pass at `82e1cab`**: `18-context` too, a standalone application context that listens to nothing, which the sample runner now compares by whole runs (`"exits": true` in `corpus/cases/18-context.json`: exit status, stdout, stderr and logger lines, as `difftest/startup.mjs` compares them); `node corpus/run.mjs --app 18-context` (at `3ba3037`, binding no port) records it `matches`, 1/1, in both modes, so `results.json` read 9/39 build, 7 match. With M20 (0.16.0), **14 pass at `f81c1ab`**: `28-sse` too. It listens on the fixed port 3000, so it has no corpus cases; `node corpus/run.mjs --app 28-sse` records it `builds` in both modes (10/39 build, 7 match), and its sources, unchanged but the port, run as the difftest app `sample-28-sse` (6/6 in both modes, the event stream compared byte for byte with its timing). With M21 (0.17.0), **16 pass at `949683e`**: `35-zod-validation` and `36-valibot-serializer` too. Both listen on the fixed port 3000, so they have no corpus cases; `node corpus/run.mjs --app` of each records it `builds` in both modes (12/39 build, 7 match), and their sources, unchanged but the port, run as the difftest apps `sample-35-zod-validation` (20/20) and `sample-36-valibot-serializer` (3/3) in both modes. With M22 (0.17.0), **17 pass at `222cbb7`**: `15-mvc` too, on the fixed port 3000 as well: `builds` in both modes (13/39 build, 7 match), its sources, unchanged but the port, run as the difftest app `sample-15-mvc` (9/9 in both modes). With M23 (0.18.0), **19 pass at `795de70`**: `10-fastify` and `17-mvc-fastify` too, on the fixed port 3000 as well. `builds` in both modes; this run also recorded `11-swagger`, `19-auth-jwt`, `27-scheduling` and `29-file-upload`, supported since M16 to M17, as `builds` (19/39 build, 7 match). The two new ones, unchanged but the port, run as the difftest apps `sample-10-fastify` (20/20) and `sample-17-mvc-fastify` (15/15) in both modes. With M24 (on `main`, not released), **21 pass at `976d5ea`**: `02-gateways` and `16-gateways-ws` too, on the fixed port 3000 as well: `builds` in both modes (21/39 build, 7 match). As the difftest apps `sample-02-gateways` and `sample-16-gateways-ws` they match in the [gateway checks](#gateways) in both modes.

| App | Status (engine and native) | Cases |
| --- | --- | --- |
| `01-cats-app` | matches | 20/20 |
| `20-cache` | matches | 15/15 |
| `21-serializer` | matches | 12/12 |
| `24-serve-static` | matches | 23/23 |
| `25-dynamic-modules` | matches | 15/15 (random ids masked) |
| `30-event-emitter` | matches | 17/17 (stdout compared) |
| `08-webpack`, `34-hmr-esm` | builds | none: the real apps exit right after listening (`module.hot` in an ES module), so there is nothing to compare |
| `28-sse` (M20, 0.16.0) | builds | none: it listens on the fixed port 3000; its copy `sample-28-sse` matches (6/6) |
| `35-zod-validation`, `36-valibot-serializer` (M21, 0.17.0) | builds | none: they listen on the fixed port 3000; their copies match (20/20, 3/3) |
| `15-mvc` (M22, 0.17.0) | builds | none: it listens on the fixed port 3000; its copy `sample-15-mvc` matches (9/9) |
| `10-fastify`, `17-mvc-fastify` (M23, since 0.18.0) | builds | none: they listen on the fixed port 3000; their copies match (20/20, 15/15) |
| `02-gateways`, `16-gateways-ws` (M24, on `main`) | builds | none: they listen on the fixed port 3000; as difftest apps they match in the [gateway checks](#gateways) |
| `11-swagger`, `19-auth-jwt`, `29-file-upload` (M16, M16b) | builds | none: they listen on the fixed port 3000; their copies match (22/22, 24/24, 20/20) |
| `27-scheduling` (M17, 0.12.0) | builds | none: it has no routes; its copy matches by the [lines its jobs write](#scheduled-jobs) |

At `976d5ea` (M24), **18 apps stop with located diagnostics** (`unsupported`); none installed or built wrongly. 17 of them need the runtime of a package (another database than Postgres under TypeORM, Mongoose, Sequelize, GraphQL, microservices, Bull, drizzle, `@nestjs/storage`, ...) and `09-babel-example` a Babel build. Diagnostic codes by the number of apps that hit them: `NU0005` 12, `NU0010` 11, `NU0004` 7, `NU0007` 6, `NU0001` 5, `NU0008` 3, `NU0006` 2, `NU0000` 1, `NU0003` 1. At the last full run (before M16) 31 apps stopped: 28 of them needed the runtime of a package (TypeORM, Mongoose, Sequelize, GraphQL, microservices, websockets, Fastify, Swagger, `@nestjs/jwt`, Bull, `@nestjs/schedule`, multer, ...), and 3 needed larger core features: a Babel build (`09-babel-example`), server-sent events (`28-sse`, which builds since M20, released in 0.16.0) and a standalone application context (`18-context`, which matches since M19, released in 0.16.0). Diagnostic codes by the number of apps that hit them: `NU0005` 16, `NU0004` 13, `NU0006` 11, `NU0001` 10, `NU0007` 8, `NU0003` 4, `NU0000` 3, `NU0008` 3; app by app in [corpus/README.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/corpus/README.md#what-blocks-the-31-unsupported-apps).

| Status | Meaning |
| --- | --- |
| `unsupported` | the build stops with located `NUxxxx` diagnostics: the correct failure mode for missing features |
| `build_error` | the build fails any other way: a bug |
| `builds` | the build succeeds; there is no cases file, so nothing was compared |
| `mismatch` | builds, but a case differs from real Nest |
| `matches` | builds, and every case matches real Nest |

## The real-app corpus

The samples are small apps that each show one feature. The real-app corpus ([`corpus/real/`](https://github.com/junjuny0227/nest-ultrafast/blob/main/corpus/real/README.md), since 0.3.0) measures nest-ultrafast against **42 real NestJS applications** from GitHub, products and services people run, to find which packages and core features block the most real apps. Each is pinned by commit in `corpus/real/apps.toml` with its license (MIT 18, AGPL-3.0 14, Apache-2.0 7, GPL-3.0 1, NOASSERTION 2), its Nest major and the packages it uses, and fetched into a cache outside the repository (since M15 `~/.cache/nest-ultrafast/corpus-real`; `NEST_ULTRAFAST_REAL_CACHE` or `run.mjs --cache <dir>` move it, and a guard refuses a cache under a `node_modules` that holds types or packages the apps import; before M15 it was `corpus/.cache/real`, inside the repository); no source of theirs is committed here. The **20 Nest 12 apps** are measured as they are. The **22 Nest 11 apps** get only their `@nestjs/*` versions bumped to Nest 12 (no source or tsconfig change) and are marked `upgraded`.

```bash
node corpus/real/run.mjs              # every app (about an hour cold, 4.6 min with cached installs; ~47 GB of disk)
node corpus/real/run.mjs --app kan    # one app; the other results are kept
node corpus/real/analyze.mjs --write  # the blocker tables of corpus/real/README.md, from results.json
node --test corpus/real/test.mjs      # the harness's own tests, no network (also in CI)
```

For each app the runner fetches the pinned commit, applies the Nest 11 bump, installs with the app's package manager without lifecycle scripts, and runs [`nest-ultrafast check --json`](./diagnostics#machine-readable-output) on the app as it is, the drop-in number. Where that stops at a TypeScript error, it also runs the app's own `tsc --noEmit` on the tsconfig `nest build` uses, to tell an app that does not type-check from one that type-checks with its own TypeScript but not with nest-ultrafast's. Where the check passes it builds in engine and native mode. (The earlier second pass, ts6-config, which edited compiler options, is retired: the frontend now reads a TypeScript 5 tsconfig with TypeScript 5's rules itself.) Everything is written to `corpus/real/results.json`, with every diagnostic except TypeScript's own errors past the first 200 per app, which are counted per TS code (the full list stays in the cache). Measured again at `795de70` (M23; [below](#m23-fastify)) on 2026-12-27 with Node.js 26.15.0; among the measurements before it, `82e1cab` (M19; [below](#m19-standalone-application-contexts)) with Node.js 26.15.0 and the same installs; before that at `31fb6a2` (the load-time check made default-deny, released in 0.15.0) on 2026-12-23 on macOS arm64 (Apple M5, 32 GB, Node.js 26.13.0), 8 minutes, with the installs of the measurements before it ([below](#default-deny)), like the ones at `193ec39` (built-in calls, tagged templates, the application's decorators and class definitions the binary does not run refused, [below](#decorators-and-class-definitions)), `cd47d1d` (static field initializers and `static { }` blocks refused, [below](#static-fields-and-blocks)) and `22a6fca` (top-level code of files other than the entry file refused, [below](#top-level-code)); the one before, at `cd85c83` (dotenv refused), took 11 minutes because the 21 upgraded apps whose Nest 12 bump now resolves `@nestjs/*` 12.7.x were reinstalled ([below](#dotenv-outside-configmodule)).

**Current state: 0 of 42 build, as before.** 40 were measured, and every one stops at `check` with located diagnostics from the frontend; none reached the wiring check or the lowering, so none was built or compared with real Nest. 24 of them reach their modules. Two apps cannot be installed (`install_error`): one from its repository, as before, and since `@nestjs/*` 12.7.x ghostfolio ([below](#dotenv-outside-configmodule)).

### Default-deny load-time check {#default-deny}

Released in 0.15.0: the check of what runs when a file loads or a class is defined is a best-effort default-deny, so such code is meant to pass only when every part of it is in an explicit list of forms without an effect, the function a call or a decorator reaches found through TypeScript's symbols (its known limits: [compatibility](./compatibility#behavior-that-is-not-reproduced)); the candidate's second verification had walked compound and logical assignments, destructured built-ins, callback parameters and aliased decorators through the earlier list of effects. From `results.json` measured at `193ec39` (committed at `014c2f1`) to `31fb6a2`, Node.js 26.13.0, 8 minutes, the same installs in every app ([corpus/real/README.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/corpus/real/README.md#results)): the 42 apps went from **11,444** to **11,478** diagnostics, 21 still reach their modules, and still 0 of 42 build (re-measured at `51807df`, which closed the seven forms the candidate's third verification found the grammar taking as pure, at `61d7f90`, which refuses the application's decorators whose result replaces what they decorate and the defaults of unread values' binding patterns, and at `af8ffbf`, which follows `applyDecorators` held in the application's values and passes decorators that return `null`, with Node.js 26.15.0: every diagnostic the same each time, 11,478). The +34 are new refusals in 3 apps, each checked against the source: nest-admin's `@ApiResult()` on 31 routes, an `applyDecorators()` whose last decorator queues Swagger metadata from `queueMicrotask()`; two invoicerr `@Processor()`s whose `concurrency` argument records a bad environment value; and a uhq-panel-os `@Module()` whose `JwtModule.register({ secret: ensureJwtSecret() })` writes a file. Every other diagnostic is the same. The 39 samples: still 12 pass `check`; the frontend's output for the samples and the difftest apps is byte for byte the same as before.

### Built-in calls, decorators and class definitions {#decorators-and-class-definitions}

Released in 0.15.0: what runs when a file loads or a class is defined and the binary does not run is a located [`NU0004`](./diagnostics#nu0004) in more forms: a built-in call that changes a value it did not make (`list.push(4)`, `Object.assign(defaults, ...)`), a tagged template of the application's function, the application's decorators, `extends` expressions, computed names and `enum` members with an effect, and class expressions inside a class's static parts; an object literal's methods no longer count as run. From `results.json` measured at `cd47d1d` (committed at `b615ed5`) to `193ec39`, Node.js 26.13.0, 8 minutes, the same installs in every app ([corpus/real/README.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/corpus/real/README.md#results)): the 42 apps went from **11,340** to **11,444** diagnostics, 21 still reach their modules, and still 0 of 42 build. The +104 are new refusals in 3 apps: kan's `@McpResponse()`, which replaces 81 tool methods with ones that parse their result (`assigns descriptor.value`), scrape-dojo's registry decorator `@Action()` on 22 classes, and a siftgate value whose `map()` calls the application's function; every other diagnostic is the same. The 39 samples: still 12 pass `check`; the frontend's output for the samples and the difftest apps is byte for byte the same as before.

### Static fields and `static { }` blocks {#static-fields-and-blocks}

Released in 0.15.0: a static field initializer or `static { }` block with an effect that the binary does not run (Node runs it when the class is defined) is a located [`NU0004`](./diagnostics#nu0004) instead of being silently skipped. From `results.json` measured at `22a6fca` (committed at `2faf50e`) to `cd47d1d`, Node.js 26.13.0, 7 minutes, the same installs in every app ([corpus/real/README.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/corpus/real/README.md#results)): the 42 apps went from **11,339** to **11,340** diagnostics, 21 still reach their modules, and still 0 of 42 build. The one new refusal is uhq-panel-os's static block of `RingBufferLogger`, which calls `setMaxListeners(0)` on its emitter; every other diagnostic is the same. The 39 samples: still 12 pass `check`; the frontend's output for the samples and the difftest apps is byte for byte the same as before.

### Top-level code of files other than the entry file {#top-level-code}

Released in 0.15.0: the top-level code of files other than the entry file, which the binary does not run, is a located [`NU0004`](./diagnostics#nu0004) instead of being silently skipped. From `results.json` measured at `cd85c83` (committed at `93734bf`) to `22a6fca`, Node.js 26.13.0, 7 minutes, the same installs in every app ([corpus/real/README.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/corpus/real/README.md#results)): the 42 apps went from **11,233** to **11,339** diagnostics, 21 still reach their modules, and still 0 of 42 build. +88 are the new refusals, in 14 apps: 87 statements (23 `dayjs.extend()`, 17 handlebars `registerHelper()`, 13 Mongoose `Schema.index()`/`add()`, `for...of`/`if`/`try` blocks, tracing and other setup calls, and 6 assignments in two apps' generated `prisma-client` code) and one unread value computed by the application's `getEnv()`; swetrix (12 → 40) and scrape-dojo (209 → 225) gain the most. Unread values that a refused method names wait until that method compiles, so the message never claims "not read" for a value a refused method reads (a first run without that rule counted 143 of them). +18 come from a fixed misreport: `return { list }` of a module-level `const` was refused as "not a parameter or a local"; in mdm-api the methods behind two of them now compile far enough to show 20 regular-expression literals. `module: preserve` is now read as ES modules, so kan's load order holds 121 files and goat-it-api's 255 (1 each before; goat-it-api gains 6 Mongoose refusals, kan none). The 39 samples: still 12 pass `check`, and the other 27 report exactly what they did (none has such code).

### dotenv outside `ConfigModule.forRoot()` {#dotenv-outside-configmodule}

Released in 0.15.0: env files loaded outside `ConfigModule.forRoot()` are a located [`NU0006`](./diagnostics#nu0006). From `results.json` measured at `ffb3f35` (committed at `5216f6b`) to `cd85c83`, Node.js 26.13.0, 11 minutes ([corpus/real/README.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/corpus/real/README.md#results)): the 42 apps went from **11,237** to **11,233** diagnostics, 21 still reach their modules, and still 0 of 42 build. The installs did not stay the same: `@nestjs/*` 12.7.x had been published, so the 21 upgraded apps whose bump resolves it were reinstalled, and two no longer install (ghostfolio, an npm peer conflict and a release-date limit in its npm configuration; hoppscotch, pnpm's `minimumReleaseAge` against `@nestjs/jwt` 12.0.6), which takes their 16 diagnostics out. Every other diagnostic is the same, code, place and message. The new refusals are 12 in 7 apps: mdm-api 3 (`dotenv.config()` at the top level of three config files), swetrix 2 and invoicerr 2 (`import 'dotenv/config'`), bloom-backend 2, ever-traduora 1, uhq-panel-os 1 (in `app.module.ts`) and nestjs-boilerplate 1 (`import 'dotenv/config'` in `main.ts`); drive-server-wip's `dotenv.config()` in `main.ts` was refused before and is re-worded. The 39 samples: still 12 pass `check` (none uses dotenv).

### M23: Nest on Fastify {#m23-fastify}

M23 (released in 0.18.0) recognizes an application on `new FastifyAdapter()`, however the adapter is made, and reads its modules. From `results.json` measured at `8168d03` to `795de70`, Node.js 26.15.0 ([corpus/real/README.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/corpus/real/README.md#results)): 11,471 to **18,611** diagnostics, 24 apps reach their modules (21 before), and still 0 of 42 build. The rise is not lost support: before, the check of these apps stopped at `main.ts`.

| App | Before | After | What changed |
| --- | ---: | ---: | --- |
| bookorbit | 17 | 6,566 | on Fastify; its modules are read for the first time |
| report-daily | 5 | 576 | on Fastify; its modules are read for the first time |
| goat-it-api | 16 | 21 | on Fastify; its modules are read for the first time, and packages reproduced only on Express are named |
| multiwa | 20 | 38 | on Fastify; still stops in the bootstrap, whose packages reproduced only on Express are named |
| hoppscotch | - | 7 | installs again; TypeScript errors its own `tsc` reports too |
| shipkeep | 1,011 | 1,002 | |
| invoicerr | 39 | 38 | a message about a missing `NestFactory.create()` that was not true is gone |

The other 35 apps have as many diagnostics as before. The 39 samples: **19 pass `check`** at `795de70` (17 before): `10-fastify` and `17-mvc-fastify` too.

### M22: server-side views {#m22-views}

M22 (released in 0.17.0) supports `app.setBaseViewsDir()`, `app.setViewEngine('hbs')` and `@Render()` with a closed subset of Handlebars. From `results.json` measured at `949683e` to `222cbb7`, Node.js 26.15.0, the same installs ([corpus/real/README.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/corpus/real/README.md#results)): 11,473 to **11,471** diagnostics, 21 apps still reach their modules, and still 0 of 42 build. Two apps changed: `app.setBaseViewsDir()` passes in idenplane and ever-traduora, whose `app.engine()` stays refused with a more precise message, and idenplane's `app.setViewEngine('hbs')` names the missing hbs package (it registers an engine of its own); checked against the sources. The 39 samples: **17 pass `check`** at `222cbb7` (16 before): `15-mvc` too.

### M21: Standard Schema with zod and valibot {#m21-standard-schema}

M21 (released in 0.17.0) supports Nest's `StandardSchemaValidationPipe` and `StandardSchemaSerializerInterceptor` with a closed subset of zod 4 and valibot 1. From `results.json` measured at `47e89fe` to `949683e`, Node.js 26.15.0, the same installs, 8 min 41 s ([corpus/real/README.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/corpus/real/README.md#results)): the 42 apps stay at **11,473** diagnostics, 21 still reach their modules, and still 0 of 42 build. One app changed: nestjs-boilerplate's 11 `@SerializeOptions({ groups })` sites, class-transformer's options for its `ClassSerializerInterceptor`, are now reported at the argument with the reason (`` `@SerializeOptions()` takes `{ schema }` here (the options of class-transformer and `validateOptions` are not supported yet) ``) instead of at the decorator; checked against the source. The 39 samples: **16 pass `check`** at `949683e` (14 before): `35-zod-validation` and `36-valibot-serializer` too.

### M20: server-sent events {#m20-server-sent-events}

M20 (released in 0.16.0) supports `@Sse()` with a closed subset of RxJS, `forceCloseConnections: true`, `fs.readFileSync()`, the module's own path and the `node:path` functions of `@types/node` 25 and 26. From `results.json` measured at `82e1cab` to `47e89fe`, Node.js 26.15.0, the same installs ([corpus/real/README.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/corpus/real/README.md#results)): the 42 apps went from **11,486** to **11,473** diagnostics, 21 still reach their modules, and still 0 of 42 build. Twelve apps changed; the other 30 are equal app by app, code, place and message. 30 calls pass now (19 `node:path` calls under `@types/node` 26, 16 of them in idenplane, and 11 `readFileSync()`), `__dirname` passes at 7 sites, 72 calls of `fs` functions are named in their message (`` `fs.existsSync()` is not supported yet ``), and the code behind them now reports what the subset does not reproduce (`Handlebars.compile()`, comment-json, a package class under `new`, `filter()` without an arrow function, ...), each checked against the source. The three `@Sse` sites the corpus reaches (canvhq, siftgate, scrape-dojo) are refused in their handlers instead of at the decorator: they return a service's Observable or one kept in a variable, which the subset leaves out, as the scope report expected. The 39 samples: **14 pass `check`** at `47e89fe` (13 before): `28-sse` too.

### M19: standalone application contexts {#m19-standalone-application-contexts}

M19 (released in 0.16.0) supports `NestFactory.createApplicationContext()`. From `results.json` measured at `af8ffbf` to `82e1cab`, Node.js 26.15.0, the same installs ([corpus/real/README.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/corpus/real/README.md#results)): the 42 apps went from **11,478** to **11,486** diagnostics, 21 still reach their modules, and still 0 of 42 build. One app changed; the other 41 are equal app by app, code, place and message. shipkeep went from 1,003 to 1,011: the `createApplicationContext()` of its operator CLI branch in `main.ts` is no longer refused, and the code it hid now reports 9 forms the subset does not reproduce (a second `NestFactory.create()`, `app.get()` of a `Symbol` token, two `.catch()`, a `new Promise()` of another shape, two throws of a class that is no `HttpException`, two calls), each checked against the source. As the scope report found, the other files that call `createApplicationContext()` are scripts, workers and migrations outside the entries the corpus measures. The 39 samples: **13 pass `check`** at `82e1cab` (12 before): `18-context` too.

### M17b: jobs made at run time and Node's timers {#m17b-run-time-jobs-and-timers}

M17b (released in 0.14.0) supports `@nestjs/schedule`'s jobs made at run time and Node's timer globals. From `results.json` measured at `3f9733b` (committed at `40bf871`) to `ffb3f35`, a clean tree with the same installed versions, Node.js 26.13.0, 4.7 minutes cached ([corpus/real/README.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/corpus/real/README.md#results)): the 42 apps went from **11,282** to **11,237** diagnostics, 21 still reach their modules, and still 0 of 42 build. Eleven apps changed, the other 31 are equal app by app:

| App | Before | After | What changed |
| --- | ---: | ---: | --- |
| siftgate | 2,135 | 2,122 | 43 timer sites cleared; 30 others surfaced behind them (17 other calls, 9 `void p`, 4 unawaited promises) |
| uhq-panel-os | 545 | 534 | 13 timer sites, its `cron` import, an unawaited `job.stop()` and an `@Cron()` read through a `const` cleared; `void p` and a Prisma 5.22.0 refusal surfaced |
| scrape-dojo | 217 | 209 | 8 timer sites cleared |
| idenplane | 1,863 | 1,860 | 10 timer sites cleared, 2 `setImmediate()` now refused precisely; 4 unawaited promises and 3 `void p` surfaced |
| bookorbit | 19 | 17 | its 2 `cron` imports (cron 4.4.2) cleared |
| shipkeep | 999 | 997 | 4 timer sites cleared, 2 other refusals surfaced |
| ever-traduora | 609 | 607 | 2 timer sites cleared, 2 now refused at their `void` |
| mdm-api | 183 | 182 | 3 timer sites in `main.ts` cleared, 2 static `Logger` methods surfaced |
| orderrestro, drive-server-wip, dx-desk | 1,701, 1,222, 128 | 1,700, 1,221, 127 | 2, 3 and 2 timer sites cleared; 1, 2 and 1 other refusals surfaced |

pwa-rss-reader stays at 14: its `addInterval()` is supported now, and its diagnostic moves into the callback, `void this.refresh()`, a fire-and-forget promise. bloom-backend stays at 348: one timer site cleared and an unawaited promise surfaced, and its 5 `@Cron()` zones read from the environment are now refused with the precise `@nestjs/config` message, since it imports `@nestjs/config`. All 98 timer-global sites of the scope report are cleared or refused precisely; four apps on `@types/node` 26 (idenplane, ever-traduora, mdm-api, bloom-backend) cleared only after `ffb3f35`, which finds the timer globals where `@types/node` 25 and 26 declare them. The samples stay at 12 of 39, as the scope report predicted.

### M18: Nest core from 12.0.0 {#m18-nest-core-from-12-0-0}

M18 (released in 0.13.0) accepts Nest core from 12.0.0 instead of 12.5.0. From `results.json` measured at `8edcd0e` (committed at `21d7d53`) to `3f9733b`, a clean tree with the same installed versions (every app's `versions` and cache state equal), Node.js 26.13.0, 4.1 minutes cached ([corpus/real/README.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/corpus/real/README.md#results)): the 42 apps went from **11,285** to **11,282** diagnostics, 21 still reach their modules, and still 0 of 42 build. Four apps changed, the other 38 are equal app by app:

| App | Installed `@nestjs/core` | Before | After | What changed |
| --- | --- | ---: | ---: | --- |
| shipkeep | 12.3.1 | 1,000 | 999 | the version refusal is gone |
| canvhq | 12.4.0 | 85 | 84 | the version refusal is gone |
| currencyinfo | 12.0.1 | 70 | 69 | the version refusal is gone; its lockfile's body-parser 2.3.0 is now refused where the bootstrap uses Express's parsers |
| report-daily | 12.3.2 | 5 | 5 | the version refusal became the refusal of its Fastify adapter |

The scope report had predicted exactly these four version refusals (twenty, on 12.3.0, stops at TypeScript errors before the check). orderrestro (Nest 12.6.3) now reads `express runs qs 6.16.1, which nest-ultrafast does not reproduce: it supports qs >=6.17.2 <7.0.0` instead of an express 5.2.1 refusal. M18 unblocks no app: its value is for applications on 12.0 to 12.4, five of the 42 corpus apps.

### M17: schedule and throttler {#m17-schedule-and-throttler}

M17 (0.12.0) supported `@nestjs/schedule` and `@nestjs/throttler`. From `results.json` measured at `a68bfa5` (committed at `56d7118`) to `8edcd0e`, a clean tree with the same installed versions, counted by code, message and location ([corpus/real/README.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/corpus/real/README.md#results)):

| App | before | after | schedule and throttler sites |
| --- | ---: | ---: | --- |
| orderrestro | 1,756 | 1,701 | 55 → 0 |
| idenplane | 1,902 | 1,863 | 41 → 1 |
| canvhq | 94 | 85 | 10 → 1 |
| bloom-backend | 355 | 348 | 12 → 5 |
| uhq-panel-os | 552 | 545 | 10 → 2 |
| currencyinfo | 72 | 70 | 2 → 0 |
| pwa-rss-reader | 16 | 14 | 3 → 1 |
| wikidocs | 109 | 107 | 2 → 0 |
| ever-traduora | 609 | 609 | 17 → 15 |
| bookorbit | 17 | 19 | 0 → 2 |
| swetrix | 9 | 10 | 0 → 1 |
| **42 apps** | **11,405** | **11,285** | **155 → 31** |

- **What went.** 150 of the 155 sites that name the packages (by attribution, or a message naming their decorators, modules or classes); 12 of them are reported again on the same line with a precise message, so 138 were cleared, against the scope report's estimate of about 140.
- **What is left, and new.** 26 precise refusals: ever-traduora's 10 `@Throttle()` values read through `getNumberOrDefault(...)` from the environment and 3 `@InjectThrottlerStorage()`, bloom-backend's 5 `timeZone`s from a variable, `cron` imported by bookorbit (2) and uhq-panel-os (1, which also reads its expression from a variable), pwa-rss-reader's `addInterval()`, canvhq's `skipIf`, idenplane's function value in `@Throttle()` and swetrix's `ScheduleModule.forRoot()` at a file's top level. ghostfolio's 2 are TypeScript errors of its own guard subclass against throttler 6.8.0's types, scrape-dojo's 1 is cron-parser's.
- **Still 21 reach their modules, 0 of 42 build.** The smallest module-reaching apps are now pwa-rss-reader (14), currencyinfo (70) and canvhq (85). Each app imports a median of 17 packages nest-ultrafast does not reproduce; the official ones blocking the most apps are now `@nestjs/websockets` (13), `@nestjs/terminus` (11) and `@nestjs/bullmq` (10).

### M16: e-invoice-eu {#m16-e-invoice-eu}

M16 (0.10.0) built e-invoice-eu's Nest layer: the floors, Nest's ExceptionsZone, Swagger setup at build time, multer, and its config, logger and request forms, with library code now named in its diagnostic. From `results.json` measured at `920252b` (committed at `4582fe2`) to `a68bfa5`, a clean tree with the same installed versions, counted by code, message and location ([corpus/real/README.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/corpus/real/README.md#m16-e-invoice-eus-nest-layer-before--after)):

- **40 apps (twenty aside): 11,300 → 11,205 diagnostics; still 21 reach their modules**, the same 21, and no app's first stop changed. Bootstrap-stage diagnostics went from 296 to 262 (`NU0006` 146 → 114).
- **e-invoice-eu: 32 → 12, every one a located refusal of its library**, none in its Nest layer and none in its `main.ts`: `@e-invoice-eu/core` 8 (three `new` of its classes, three calls of its format service, two schema constants), ajv 2 (`instanceof ValidationError`), valibot 1 (in `validate`), js-yaml 1.
- **What went.** 307 sites, 47 of them reported again on the same line, so 260 cleared: the floors 4, Swagger setup and `array[index]` reads 90 (setup fully cleared in 6 apps: bloom-backend, drive-server-wip, e-invoice-eu, openclockwork, orderrestro, pwa-rss-reader; 11 were estimated), multer 33 in 7 apps, e-invoice-eu's Nest forms 127 (133 request reads went corpus-wide), bodies that compile further 6.
- **Reclassified, not moved.** 782 sites changed code: an `NU0004` whose callee a library declares is now an `NU0010` naming the package (73 packages in 24 apps: sequelize 331, @shipkeep/domain 78, nestjs-pino 59, uuid 38, ...).
- **What surfaced.** 212 sites, most behind code that compiles further now: 87 `` `x` can only be used for calling its methods as a statement `` (a response passed to an application method), 23 request property reads, 8 `DocumentBuilder` arguments that are not literals, 7 multer `fileFilter` and 6 `storage`.
- **Swagger left in 15 apps** (27 diagnostics, 60 in 21 before), for forms refused on purpose: canvhq passes the document to nestjs-zod's `cleanupOpenApiDoc()`, ever-traduora's and wikidocs' `DocumentBuilder` arguments are not literals, siftgate's `operationIdFactory` is a function, idenplane serves a document its helper returns.
- **Next blockers**: "this call is not supported yet" 1,564 in 24 apps, library refusals 804 in 24, package decorators (`NU0001`) 837 in 17, Prisma clients other than 7.10.1 957, and for M17 `@nestjs/schedule` (24 apps) and `@nestjs/throttler` (18).

### M15: the bootstrap {#m15-the-bootstrap}

M15 (0.9.0) read the bootstrap as application code, then Express's settings and parsers, the application's own logger and its middleware. From `results.json` at `969caaf` (the cache moved outside the repository) to `920252b`, with the same installed versions, counted by code, message and location; a "bootstrap-stage" diagnostic is an `NU0006` or any diagnostic in `main.ts`:

| App | first stop | diagnostics | bootstrap-stage |
| --- | --- | ---: | ---: |
| bloom-backend | `main.ts` → modules | 14 → 359 | 8 → 6 |
| currencyinfo | `main.ts` → modules | 11 → 72 | 11 → 8 |
| drive-server-wip | `main.ts` → modules | 18 → 1,227 | 15 → 12 |
| dx-desk | `main.ts` → modules | 3 → 128 | 3 → 2 |
| ever-traduora | `main.ts` → modules | 7 → 612 | 5 → 13 |
| idenplane | `main.ts` → modules | 53 → 1,914 | 51 → 32 |
| kan | `main.ts` → modules | 11 → 210 | 11 → 5 |
| mdm-api | `main.ts` → modules | 9 → 183 | 3 → 6 |
| orderrestro | `main.ts` → modules | 14 → 1,763 | 12 → 8 |
| shipkeep | `main.ts` → modules | 5 → 999 | 2 → 24 |
| siftgate | `main.ts` → modules | 27 → 2,147 | 27 → 21 |
| swetrix | `main.ts` → modules | 9 → 11 | 8 → 6 |
| uhq-panel-os | `main.ts` → modules | 34 → 554 | 33 → 31 |
| wikidocs | `main.ts` → modules | 9 → 114 | 7 → 16 |
| the 7 that reached them before | modules | 766 → 770 | 53 → 50 |
| the 7 still in `main.ts` | `main.ts` | 81 → 97 | 69 → 52 |
| the 12 at `NU0000` (twenty aside) | `NU0000` | 140 → 140 | 4 → 4 |
| **40 apps (twenty aside)** | modules **7 → 21** | **1,211 → 11,300** | **322 → 296** |

- **What went.** 290 bootstrap-stage sites; 109 of them are reported again on the same line with a precise message, so 181 were cleared against the scope report's estimate of about 185 to 195: the bootstrap as code 138 (estimated about 110 to 120: one generic message had covered most statements), Express's layer 22 (about 40: computed static paths, qs's `'extended'` and old qs and express versions stay refused), the application's logger 1 (12: 7 came back as precise refusals of forms where Nest's injector decides the order), middleware 20 (22).
- **What surfaced.** 264 sites, 153 of them in code the old reader never reached. The 14 newly reaching apps' module diagnostics, 10,103, are counted for the first time; twenty keeps its 70,717 `NU0000` (82,017 with it).
- **How "reaches its modules" is counted** changed with M15 (a call accepted for this run): since the bootstrap and every function it calls are compiled as application code, an `NU0004` in a helper file no longer proves the modules were read, so `analyze.mjs` counts only the codes the module reader alone reports (`NU0001`, `NU0002`, `NU0003`, `NU0005`, `NU0007`) outside files with an `NU0006`. The earlier rule would say 25 (the slices' own recounts said 26 under it); the before side is 7 under both.
- **Still in `main.ts` (7 apps).** Another HTTP adapter (bookorbit, multiwa and report-daily on Fastify, lemuria and nest-admin on `@nestjs/platform-node`), or a bootstrap that never calls `NestFactory.create()` with a module the build knows (invoicerr, goat-it-api).
- **The next wall in the bootstrap**, by apps: Swagger setup 61 in 22 apps (18 of the 21 module-reaching ones; [M16](./roadmap#m16)), version floors in `main.ts` 23 in 17, other bootstrap code (Node I/O, timers, package calls) 127 in 24, logger forms 15 in 11, `process.on()`/`process.exit()` 17 in 10, provider calls from the bootstrap 14 in 7, exception filters and versioning 9 in 8, other adapters, views and WebSockets 17 in 7, handlers that read the error 7 in 6, middleware packages 6 in 3. In the new apps' modules, "this call is not supported yet" leads (2,122 in 14 apps), then package decorators (`NU0001`, 813), methods of package-created objects (`NU0007`, 614) and orderrestro's 612 Prisma 6.19.3 refusals.
- **Package by package against interop, re-estimated.** With 14 more apps' blockers known, fixing every known blocker in the order of apps blocked reaches no app by the 200th fix and 1 by the 300th; if application code could call any npm package, 1 after 20 fixes, 3 after 75, 4 after 100 and 5 after 150.

### M14: the 7 apps, after Prisma {#m14-the-7-apps}

M14 supported Prisma 7.10.1 through Prisma's own query compiler; Prisma 6.x and 5.x are refused by version. The 7 apps' diagnostics, from `results.json` at `4119e9d` (M13's measurement, the same file as 0.7.0's) to `57473f4`, counted by code, message and location:

| App | before | after |
| --- | ---: | ---: |
| e-invoice-eu | 29 | 29 |
| pwa-rss-reader | 20 | 20 |
| veganify-api | 64 | 64 |
| nestjs-boilerplate | 69 | 69 |
| canvhq | 149 | 82 |
| scrape-dojo | 226 | 226 |
| openclockwork | 279 | 272 |
| **total** | **836** | **762** |

- **What went.** canvhq (Prisma 7.10.1): 88 sites, all Prisma (74 model calls on `this.prisma` and `tx`, 10 `$transaction` callbacks, 3 tagged `$queryRaw` templates, `extends PrismaClient`); 4 of them are the same expression reported again on the same line, precisely (a query inside `Promise.all([...])` or returned by a method that is not async), so 84 were cleared against the scope report's estimate of 67. openclockwork (Prisma 6.19.3): 177 sites went and 170 appeared, 96 on the same line, now precise version refusals; nothing of it runs.
- **What surfaced.** canvhq: 21 sites (24%, within the estimated 22-27%), 14 of them core (5 `throw` without `new`, `in`, `**`, computed keys, a variable a `$transaction` callback reads that its method reassigns, ...) and 3 uses of the Prisma client as a value. So canvhq's net is −67 and the total −74. No app reaches 0.
- **The next wall.** By what each diagnostic is about (M13's heuristic, rewritten; on the `4119e9d` file it gives M13's Prisma, `main.ts`, regular expression and function-value rows exactly, the others within 14): core language, Nest and app code 265, Prisma 191 (openclockwork's Prisma 6.19.3 183, canvhq 8), other packages 83, TypeORM leftovers 46, `main.ts` 46, regular expressions 34, Node I/O 34, other built-ins and async forms 26, function values passed to app methods 24, timers 8, `Intl` (refused) 5. "This call is not supported yet" is 138 of the 762 (18%).
- **The other 34 apps.** 633 → 640: 3 `@prisma/client` values at a file's top level are now refused precisely, and 4 TypeScript errors (`NU0000`, in dyrectorio, tooljet and hoppscotch) came from where the cache lived: `corpus/.cache/real` was inside the repository, TypeScript prefers a typed package in a parent `node_modules` over an untyped one next to the app, and the M14 difftest apps added `prisma`, `@types/pg` and lodash's types to the repository's `node_modules`. M15 moved the cache outside the repository, and they went away.

### M13: the 7 apps, after TypeORM {#m13-the-7-apps}

M13 supported Postgres through TypeORM; Prisma was not built then (it waited for the owner's decision; see M14). The 7 apps' diagnostics, from `results.json` at `74bf5e1` (M12's measurement, the same file as 0.6.0's) to `4119e9d`, counted by code, message and location:

| App | before | after |
| --- | ---: | ---: |
| e-invoice-eu | 29 | 29 |
| pwa-rss-reader | 44 | 20 |
| veganify-api | 64 | 64 |
| nestjs-boilerplate | 68 | 69 |
| canvhq | 149 | 149 |
| scrape-dojo | 272 | 226 |
| openclockwork | 279 | 279 |
| **total** | **905** | **836** |

- **What went.** The 120 TypeORM sites the scope report found (pwa-rss-reader 25, scrape-dojo 95), and nothing else: 95 "this call is not supported yet", 17 injections, 8 dynamic modules. 7 of them are the same expression reported again on the same line, precisely (6 `DataSource.getRepository()`), so 113 were cleared against the estimate's 120. scrape-dojo counts only because the pg floor went down to 8.21.0, the version it installs.
- **What surfaced.** 51 sites (43%), 46 of them TypeORM forms refused precisely: 26 module options (scrape-dojo's factory picks sql.js, MySQL or Postgres options from `DB_TYPE`; only the postgres driver is reproduced), 12 column `transformer`s, 6 `getRepository()`, 2 non-literal column defaults; the other 5 are `uuidv4()`, `new Logger()` and a caught error used beyond the subset. So the net is −69, where the scope report expected about −88 to −94. No app reaches 0.
- **The next wall.** By what each diagnostic is about (a heuristic: attributed package, message and source line): Prisma 285 (canvhq 89, openclockwork 196; then pending the owner's decision), core language, Nest and app code 238, other packages 97, TypeORM leftovers 51, `main.ts` 46, regular expressions 34, Node I/O 30, function values passed to app methods 24, other built-ins and async forms 18, timers 10, `Intl` (refused) 3. "This call is not supported yet" is 305 of the 836 (36%), 168 of them Prisma calls.
- **The other 34 apps.** 629 → 633: 4 TypeORM values at a file's top level are now refused precisely; the same first stops.

### M12: the 7 apps, after the standard library {#m12-the-7-apps}

M12 supported JavaScript standard library calls and Node's built-ins. The 7 apps' diagnostics, from `results.json` at `db01ad0` (M11's measurement, the same file as 0.5.0's) to `74bf5e1`, counted by code, message and location:

| App | before | after |
| --- | ---: | ---: |
| e-invoice-eu | 29 | 29 |
| pwa-rss-reader | 44 | 44 |
| veganify-api | 67 | 64 |
| nestjs-boilerplate | 69 | 68 |
| canvhq | 159 | 149 |
| scrape-dojo | 349 | 272 |
| openclockwork | 325 | 279 |
| **total** | **1,042** | **905** |

- **What went.** 289 sites; 24 of them are the same expression reported again on the same line with a precise message (18 regular expressions), so 265 were cleared against the scope report's estimate of 266 for the five slices built, app for app within one. Every change is `NU0004` (846 → 709).
- **What surfaced.** 152 sites the removed ones hid (53%; M11: 22%, M10: 27%): a standard library call was mostly the first stop of a body that goes on to use Prisma (54), regular expressions (32) and Node I/O (13). So the net is −137, where the scope report expected about −210 to −225 for all six slices. No app reaches 0, as estimated.
- **The next wall.** By what each diagnostic is about (a heuristic: attributed package, message and source line): Prisma 285, core language, Nest and app code 232, TypeORM 125, other packages 94, `main.ts` 46, regular expressions 34, Node I/O 29, function values passed to app methods 24, other built-ins and async forms 23, timers 8, `Intl` (refused) 5. "This call is not supported yet" is 397 of the 905 (44%), 270 of them Prisma and TypeORM calls.
- **The other 34 apps.** No site went, appeared or changed its message (629 → 629).

### M11: the 7 apps, after auth {#m11-the-7-apps}

M11 supported `@nestjs/jwt` and `@nestjs/passport`, factories that call methods of injected class instances, `payload.sub` on values typed `any`, reading and printing caught errors, and the `@nestjs/swagger` arguments that only read literal values. The 7 apps' diagnostics, from `results.json` at `544d7df` (M10's measurement, released in 0.4.0) to `db01ad0`, counted by code, message and location:

| App | before | after |
| --- | ---: | ---: |
| e-invoice-eu | 29 | 29 |
| pwa-rss-reader | 44 | 44 |
| veganify-api | 69 | 67 |
| nestjs-boilerplate | 84 | 69 |
| canvhq | 160 | 159 |
| scrape-dojo | 378 | 349 |
| openclockwork | 331 | 325 |
| **total** | **1,095** | **1,042** |

- **What went.** 68 sites (the scope report estimated 59 to 61 for this run's slices): 37 of `@nestjs/jwt` and `@nestjs/passport` (`JwtService` calls and injections, classes extending `PassportStrategy()`/`AuthGuard()`, guards, dynamic modules), 23 caught errors (18 reads of `message`, 3 `Logger` arguments, 2 other uses), 8 reads of `payload.sub`, `sort` and `search` on values typed `any`. By code, `NU0001` 37 → 31, `NU0004` 874 → 846, `NU0005` 42 → 36, `NU0007` 63 → 49.
- **What surfaced.** 15 sites the removed ones hid (22%; M10: 27%), 5 of them "this call is not supported yet". No app reaches 0, as estimated.
- **The next wall.** "This call is not supported yet" is 548 of the 1,042 (53%): the JavaScript standard library, Prisma and TypeORM; then `new` of a package's or JavaScript's class 90, functions other than the array callbacks 84, `main.ts` statements 36.
- **The other 34 apps.** The swagger argument fix took their `NU0010` from 302 to 39 (all their diagnostics 892 → 629): mdm-api 205 → 9, idenplane 93 → 53, multiwa 27 → 11. No first stop moved.

### M10: the 7 apps that reach their modules {#m10-the-7-apps}

M10 fixed the core blockers these 7 apps share and supported `@nestjs/swagger`'s decorators. Their diagnostics, from `results.json` at `1012db9` (0.3.0's measurement) to `544d7df`, counted by code, message and location:

| App | before | after |
| --- | ---: | ---: |
| e-invoice-eu | 50 | 29 |
| pwa-rss-reader | 59 | 44 |
| veganify-api | 111 | 69 |
| nestjs-boilerplate | 118 | 84 |
| canvhq | 229 | 160 |
| scrape-dojo | 601 | 378 |
| openclockwork | 824 | 331 |
| **total** | **1,992** | **1,095** |

- **What went.** 1,262 sites lost their diagnostic: 795 core sites (the scope report estimated 807), the 415 swagger decorators, and 52 uses of a guard that `extends AuthGuard('jwt')`, which is now reported once at its class and belongs to `@nestjs/passport`. By code, `NU0001` 503 → 37, `NU0003` 366 → 10, `NU0007` 104 → 63.
- **What surfaced.** `NU0004` reports only the first unsupported construct of a method body, and a rejected parameter hid a handler's whole body, so 364 sites have a diagnostic that had none, 344 of them `NU0004` (913 → 874 in all, 80% of what is left). The most frequent: "this call is not supported yet" 187 (7 apps), `new` of a package's or JavaScript's class 29, functions other than array callbacks 28, `err.message` of a caught error that is not an `HttpException` 18, an injected provider used as a value 15.
- **The next wall.** "This call is not supported yet" is 554 of the 1,095: the Prisma client 133, methods of strings, arrays, `Map`/`Set`, `Date` and `RegExp` 132, TypeORM 92, other packages 69, JavaScript and Node globals 49, Node's built-in modules 40, other 39. The JavaScript standard library and two ORMs are most of it.
- **The other 34 apps.** No first stop moved; the whole-program checks of `@nestjs/swagger`'s decorator arguments and of compiler plugins add 291 `NU0010` in 13 of them, some likely over-rejections for the next run to look at.

### The 0.3.0 round {#the-0-3-0-round}

What changed from the first measurement (`results.json` at `5858dd0`) to `1012db9`:

| Where the drop-in check stops | before | before, pass ts6-config | now |
| --- | ---: | ---: | ---: |
| install failed | 1 | 1 | 1 |
| `NU0000`, the app's own `tsc` fails too | 11 | 11 | 12 |
| `NU0000`, the app's own `tsc` passes | 13 | 4 | 1 |
| `NU0008`: project layout | 3 | 4 | 0 |
| `main.ts` diagnostics only (`NU0006`, `NU0010`) | 14 | 22 | 21 |
| module diagnostics (the modules were read) | 0 | 0 | 7 |
| `NU0006` diagnostics, in all apps | 68 | 172 | 301 |
| past the frontend, builds | 0 | 0 | 0 |

What the data says:

- **TypeScript 5 is no longer the wall.** Of the 13 apps whose own `tsc` passed but which stopped at `NU0000`, 12 now get past it (the retired pass got 9). The one left, dyrectorio, has one error that TypeScript 6's checker reports and its own 5.9.3 does not; no compiler option turns it off. The other 12 at `NU0000` fail their own `tsc` too. See [`NU0000`](./diagnostics#nu0000).
- **`NU0008` is gone.** A Nest monorepo project and two solution-style tsconfigs are read the way `nest build` reads them ([`NU0008`](./diagnostics#nu0008)).
- **`main.ts` is where most apps stop now.** 28 apps have `NU0006` diagnostics (14 before), 301 in all (68), partly because the reader now lists every statement instead of stopping at the call form. New top blockers: other code in `bootstrap()` (21 apps: Swagger setup, helper calls, conditions), Express middleware and settings (9), entry-file statements (7), the `rawBody` and `logger` create options (6), `useStaticAssets` (4), signal handling (4), `enableVersioning` (3). The 7 apps whose modules are read now meet the language subset: 15 to 43 distinct core-feature blockers each.
- **Packages dominate.** Each app imported a median of 22 packages at run time that nest-ultrafast does not reproduce (5 `@nestjs/*`, 16 other npm packages), 454 different ones in all (21 `@nestjs/*`, 23 third-party Nest integrations, 410 other npm packages). By apps blocked: `@nestjs/swagger` 32 of 41, `@nestjs/schedule` 24, `@nestjs/jwt` 22, `@nestjs/throttler` 18, `@nestjs/passport` 17. With `@nestjs/swagger`'s decorators supported since M10, the median is 21 and `@nestjs/schedule` leads; with `@nestjs/jwt` and `@nestjs/passport` too (M11, at `db01ad0`), it is 20.
- **Package by package against interop, re-estimated.** Fixing every known blocker in the order of apps blocked, no app reaches zero by the 75th fix, 1 does by the 100th and 3 by the 150th. If application code could call **any** npm package, 1 app reaches zero after 2 fixes, 2 after 12, 4 after 20, 6 after 30 and 10 after 50 (before: 1 after 11, 6 after 20). That is an **upper bound** for interop: it assumes every npm package runs, and the [JS-interop spike](./roadmap#this-round) found that an engine embedded in the binary runs only pure packages (120 of the 410 need Node's I/O, 5 are native addons; only 1 of 41 apps calls nothing but pure or shimmable ones).
- **Nest 11 apps after the bump** all install, 13 of the 22 with a fallback (`--legacy-peer-deps` or the engines check off; 2 of the 20 Nest 12 apps needed one). 20 have a dependency whose peer range excludes the installed Nest or TypeScript, and 10 fail their own `tsc` after the bump, an upper bound, since the corpus does not measure them before it. Beyond that they hit the same blockers as the Nest 12 apps.

Known blockers are a **lower bound**: a TypeScript error or a `main.ts` the frontend cannot read stops it before the rest, so the harness also counts the packages each app imports at run time from its source. The [roadmap](./roadmap#next) shows what was decided from these numbers. Every table, app by app, is in [corpus/real/README.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/corpus/real/README.md).

The corpus has no differential cases: only 3 of the 42 apps start without a database or Redis, and an app whose real Nest dies without its database cannot match. CI runs only the harness's tests; the corpus itself needs the network and about 47 GB of disk, more than a GitHub runner has, and is run by hand.

## CI

`.github/workflows/ci.yml` runs on every push to `main` and every pull request, on `ubuntu-latest` with Node.js 22, in six jobs:

1. **tests, rustfmt, clippy, native-mode difftest**: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo check -p nest-ultrafast-runtime --no-default-features --all-targets --locked` (the runtime without its `prisma`, `file-type` and `schedule` features, as `--native` compiles it for an app that does not use Prisma, since M14, a byte-reading `FileTypeValidator`, since M16b, or `@nestjs/schedule`, since M17), `cargo test --workspace --locked`, `node --test corpus/real/test.mjs` (the [real-app corpus](#the-real-app-corpus) harness's tests, no network), `node --test difftest/jwt.test.mjs` (the [JWT comparison](#json-web-tokens), since M11), then `node difftest/run.mjs --native`, `node difftest/wiring.mjs --native`, `node difftest/shutdown.mjs --native`, `node difftest/observe.mjs --native`, `node difftest/startup.mjs --native`, `node difftest/logs.mjs --native` and, since M17, `node difftest/schedule.mjs --native`, since M23 `node difftest/wire.mjs --native`, and on `main` (M24) `node difftest/ws.mjs --native` and `node difftest/io.mjs --native`;
2. **difftest (engine mode, the default)**: it builds the release engine, checks that the engine run without a program exits 1 with its "without an application" message, then runs `node difftest/run.mjs`, `node difftest/wiring.mjs`, `node difftest/shutdown.mjs`, `node difftest/observe.mjs`, `node difftest/startup.mjs`, `node difftest/logs.mjs`, `node difftest/schedule.mjs` since M23 `node difftest/wire.mjs`, and on `main` (M24) `node difftest/ws.mjs` and `node difftest/io.mjs`;
3. **corpus parity (matching apps, engine and native mode)**: every app committed as `matches` in `corpus/results.json`, per mode, is rebuilt in both modes from a fresh `results.json`, and the job fails unless each one is `matches` with every case matched in every mode it was committed as matching in;
4. **rust-version (1.89)**: `cargo check --workspace --all-targets --locked` and the runtime without its default features on Rust 1.89, the workspace's `rust-version` (1.88 until M14, whose Prisma query compiler needs 1.89);
5. **npm install, build and serve without Rust**, on Linux (`linux-x64-gnu`) and on macOS (`darwin-arm64`): the launcher's tests, then the CLI and the engine are built, packed into the npm packages, published to a throwaway local registry and installed into a fresh copy of `hello-world` with `npm i -D nest-ultrafast`; the app is built with no `cargo` or `rustc` on `PATH`, and every one of its difftest cases is compared with real NestJS;
6. **examples/docker (linux-x64-musl)**: the [Docker example](./deployment#docker) built from the packed `linux-x64-musl` package, and the image must give real NestJS's answers to `GET /` and `GET /nope`.

Before them, a `changes` job ([`scripts/ci/changes.mjs`](https://github.com/junjuny0227/nest-ultrafast/blob/main/scripts/ci/changes.mjs)) compares the commit with the last commit where CI passed on the branch (a pull request: with its merge base), not with the previous commit, since a newer push replaces a run still waiting in the queue. When every changed path is documentation (Markdown other than `npm/platform/README.md` and `corpus/real/README.md`, `site/`, `docs/`, `bench/results/`), the six jobs are skipped and the run passes after that job alone; the same job checks that `README.md` stays under the 65,536 characters npm shows. `nest-new.yml` skips its scaffold the same way, except on its daily run. Running either workflow by hand always runs everything.

`.github/workflows/nest-new.yml` (M9) checks the app a NestJS developer gets today, on every push to `main`, every pull request and daily, on Node.js 24 (the npm 10 of Node.js 22 failed to install the scaffold on CI): `scripts/ci/nest-new.mjs` scaffolds a fresh app with `npx @nestjs/cli@12 new` (the newest 12.x, nothing pinned), fails if the scaffold no longer wires `@nestjs/observe`, requires `nest-ultrafast check` to pass, builds the app in engine and native mode, and compares each binary with the app on real NestJS: every case of `difftest/cases/nest-new.json`, and Observe's startup notice. A release of `@nestjs/cli` or `@nestjs/observe` that changes the default app fails it even without a push here.

The release workflow (`.github/workflows/release.yml`) runs the same install-and-run checks on all six platforms before anything is published.

The full corpus is run by hand and its results are committed; CI runs the matching apps as a guard. Performance is measured separately, by hand, by the [benchmark](./benchmarks); the "spawn to first TCP accept" time the difftest prints for both servers is a single sample from a correctness run, not a measurement.

### The drift workflow

[`.github/workflows/drift.yml`](https://github.com/junjuny0227/nest-ultrafast/blob/main/.github/workflows/drift.yml) (since the [tested-range version policy](./packages#version-policy)) runs daily at 04:47 UTC, by hand, and on every push to `main` that changes a range or the workflow. It watches the versions the build accepts but the committed lockfile does not install: [`scripts/ci/drift.mjs`](https://github.com/junjuny0227/nest-ultrafast/blob/main/scripts/ci/drift.mjs) reads every range from the frontend's registries (Nest core, `ValidationPipe`'s packages and each supported package with what it runs, so a new package or range is picked up without touching the script), makes each one an npm `override`, and installs the newest version inside it with no lockfile. It prints, per range, the tested floor, the lockfile's version and the installed one (`tested`, `newer than tested` or `OUT OF RANGE`), also in the job summary, and then runs on that install:

1. `nest-ultrafast check` on every difftest app: any `NU0010` fails it;
2. per build mode, engine and native: `difftest/run.mjs`, `wiring.mjs`, `shutdown.mjs` and `observe.mjs` (since M16 also `startup.mjs` and `logs.mjs`, since M17 `schedule.mjs`, since M23 `wire.mjs`, on `main` (M24) `ws.mjs` and `io.mjs`);
3. `cargo test -p nest-ultrafast-runtime --test serve_static --test config --test jwt --test file_type --test file_type_inflate --test cron`, which compare the runtime's ports of npm code (send's helpers, the mime-types table, dotenv's parser, es-toolkit's `toPath`, since M11 jsonwebtoken and ms, since M16b file-type and its inflater over the newest strtok3, token-types and @tokenizer/inflate in range, since M17 cron and the newest luxon 3.x) with the installed packages.

Any difference with real Nest, or any step that fails, turns it red, the day the release is published and with no push here. The exact pins (`mime-types`, `mime-db`) get no override: a new `mime-db` fails the check step instead. Nor does a list of exact releases (since M17b, cron's 4.4.0, 4.4.1 and 4.4.2): the root's own `cron` follows the release that the newest `@nestjs/schedule` in range pins, as npm would pair them for an application, and luxon's row reads the copy cron loads. Locally, `node scripts/ci/drift.mjs` does the same in a scratch copy of the checkout (`--mode engine` for one mode, `--pin name@version` to measure one version, such as a new floor). On macOS arm64 (Apple M5, Node.js 24.21.0, 2026-12-14) it took about 4.5 minutes and installed `@nestjs/*` 12.6.3 (floor 12.6.2), `dotenv` 18.0.10 (floor 18.0.3) and `es-toolkit` 1.54.0 (floor 1.53.1), everything else at its floor; `check` reported no diagnostic, and the difftest matched 656/656 in each mode, with wiring 14/14, shutdown 3/3 and observe 6/6 in both. Pinned to `keyv` 6.2.0, above its range, it failed: one app refused and 11 `NU0010`.

**The `floor` job** (M16, since 0.10.0) runs the same script pinned to the oldest releases accepted of the packages named below, in both modes, daily, with `startup.mjs` and `logs.mjs` too (the newest-version job runs those since M16 as well). Since 0.13.0 (M18) it pins `@nestjs/core` 12.0.1, `@nestjs/common` 12.0.0 and `@nestjs/platform-express` 12.0.1 (12.0.0's JavaScript: core and the adapter at 12.0.0 install only with `--legacy-peer-deps`) with express 5.2.1 (pinned, since each range becomes an override and would put 5.3.0 under the adapter 12.0.1), `@nestjs/swagger` 12.1.2, and since M17 `@nestjs/schedule` 12.0.0 and `@nestjs/throttler` 6.6.0; every other package (zod, valibot and hbs among them) is at its newest version there too. Under a release before a fix the check refuses the forms that answer differently there, naming both versions; an app refused only by such a diagnostic is left out and named (at the M18 floors `bootstrap`, `multer`, `sample-29-file-upload`, `einvoice-nest`, `schedule-jobs` and `schedule-shutdown`, since M23 the apps on Fastify, whose floor is 12.6.2, and since M24 the apps with gateways, whose floor is 12.5.0), and two apps are left out by name below a release: `params-uuid` below common 12.1.2, whose options the older types lack, and `caught-errors` below 12.2.0, one of whose requests the binary refuses at run time. So the job stays green while any other refusal or mismatch turns it red. Measured locally at `5a21bc4` in both modes (Apple M5, Node.js 26.15.0): the only differences were that `caught-errors` request, now left out ([the run and the negative controls](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/diagnostics.md#releases-before-a-fix)). M16's run at 12.5.0 (`0c6aa64`): `bootstrap` refused, 4,327/4,327 in the other 53 apps, wiring 16/16, observe 6/6, startup 68/68, logs 10/10, in each mode; multer's release differences are checked by `tests/multer.rs` from 12.5.0 to 12.7.2.
