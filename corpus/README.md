# Corpus

`apps.toml` lists the real-world apps that nest-ultrafast measures progress against. These are
the sample apps in the nestjs/nest repository, under `sample/`, pinned to commit
[`41d2d064e13c48999ef71f60cbefd6e549b88012`](https://github.com/nestjs/nest/tree/41d2d064e13c48999ef71f60cbefd6e549b88012/sample).
There are 39 apps, from `01-cats-app` to `39-file-storage`. The command that listed them
is in the header of `apps.toml`.

## Running it

```sh
npm run corpus                          # node corpus/run.mjs: all 39 apps, both modes
node corpus/run.mjs --app 01-cats-app   # one app (repeat --app for more); other results are kept
node corpus/run.mjs --mode engine       # one mode: engine, native or both (the default);
                                        # the other mode's results are kept
```

Prerequisites: `git`, `npm`, the Rust toolchain, and network access for the first run
(GitHub and the npm registry). The regular difftest (`npm run difftest`) does not use the
corpus and does not fetch nestjs/nest.

For each app, `corpus/run.mjs`:

1. **Fetches** nestjs/nest at the pinned commit into `corpus/.cache/nest` (gitignored):
   a shallow, blobless clone with a sparse checkout of `sample/`. This happens once; later
   runs reuse the checkout while it is at the pinned commit and unmodified. The sources
   are built unchanged.
2. **Installs** the app's dependencies: `npm ci` if the sample has a lockfile, otherwise
   `npm install`. If that fails, it tries once more with `--legacy-peer-deps` and records
   that it was needed. The installed `@nestjs/core` and `typescript` versions are recorded
   too, because a lockless `npm install` resolves them at run time. An install is cached
   (`node_modules/.nest-ultrafast-corpus-install.json`); delete `corpus/.cache` to start over.
3. **Builds** it in each mode with the debug CLI (built once at the start with
   `cargo build -p nest-ultrafast-cli`) and parses the `error[NUxxxx]` lines and their
   `--> file:line:column` locations:
   - **engine mode**, the CLI's default: `nest-ultrafast build --app <dir>` attaches the
     app's lowered program to the prebuilt engine, which the runner builds once at the
     start with `cargo build --release -p nest-ultrafast-engine`;
   - **native mode**: `nest-ultrafast build --native --app <dir>` prints Rust from the
     same program and compiles it with cargo in `<dir>/.nest-ultrafast/`.

   Both write `<dir>/dist/app`; engine mode runs first, and each mode's binary is
   compared before the next mode replaces it.
4. **Compares** it with real Nest if the build succeeded and `corpus/cases/<app>.json`
   exists. This uses the same code as the difftest (`difftest/lib.mjs`): the oracle is
   compiled once per app, for both modes, with the app's own
   `tsc -p tsconfig.build.json` and started as
   `node dist/main.js`. A cases file is either an array of cases as in `difftest/cases`, or
   `{ "port": 3000, "cases": [...] }` for an app that listens on a fixed port (most samples
   call `app.listen(3000)`). With a port, the oracle runs alone and answers every case,
   then the candidate does, on that port. Since M19 (on `main`), `{ "exits": true,
   "cases": [...] }` is for an app that listens to nothing and ends by itself (a
   standalone application context): each case is one run of each side with its `env`,
   compared by `difftest/startup.mjs`'s `compareExits()` as that check compares its
   `exits` scenarios (exit status, stdout, stderr without V8's frames, the application's
   logger lines; Nest's own startup lines left out). It binds no port.

It then writes `corpus/results.json` and prints, per mode, the counts per status, the
diagnostic codes by the number of apps that hit them and a line like
`corpus (engine): 8/39 build, 6 match`, then whether the two modes' recorded results
differ anywhere:

```
corpus (engine): 8/39 build, 6 match
corpus (native): 8/39 build, 6 match

engine vs native: the same on every app
```

`build` counts `builds`, `matches` and `mismatch`. The runner exits with 0 when it ran
to the end (whatever the statuses are) and 2 when it could not run (fetch failed, CLI
did not compile).

## Why `results.json` and not `apps.toml`

`apps.toml` is the hand-edited input: the pinned source and the app list. The runner
writes its output to a separate, generated `results.json` because:

- the runner needs no TOML writer (it has no dependencies) and never rewrites a file that
  people edit and comment;
- the output is structured (per-diagnostic locations, install details, case counts),
  which is plain JSON;
- the output is deterministic: no timestamps or machine paths, apps in `apps.toml` order,
  codes sorted. Two runs on the same commit give the same file, so a diff shows only
  real changes.

Each app entry has `name`, `install` (`command`, `versions`, and `error`, the last lines
of npm's output, if it failed) and one result per mode, `engine` and `native`. A mode's
result has `status`, `diagnostics` (`count`, sorted unique `codes`, and `items` with
code, file, line, column and the first line of the message), `cases` (`total`,
`matched`) after a difftest, and `error` (the last lines of output) for `build_error`
and an aborted difftest. The top records the nestjs/nest commit and, under `modes`, per
mode: the nest-ultrafast commit the CLI was built from (`+dirty` if `crates/` or
`frontend/` had uncommitted changes, `+changed-during-run` if they changed while it ran)
and the Node.js version, both of that mode's last full run, and the mode's `summary`. An
app run alone with `--app` under another revision or Node.js version carries its own
`nestUltrafast` and `node` fields in that mode's result.

The CI corpus job reads the apps whose committed status is `matches` in each mode,
reruns them in both modes and fails unless every one of them matches on every case in
each mode it was committed as matching in.

## Statuses

| Status           | Meaning                                                                                                        |
| ---------------- | -------------------------------------------------------------------------------------------------------------- |
| `install_failed` | `npm` could not install the dependencies, even with `--legacy-peer-deps` (both modes; see `install.error`).   |
| `unsupported`    | `nest-ultrafast build` stops with located `NUxxxx` diagnostics. That is the correct failure mode for missing features. |
| `build_error`    | `nest-ultrafast build` fails any other way (frontend crash, generated Rust does not compile). This is a bug.  |
| `builds`         | `nest-ultrafast build` succeeds; there is no `corpus/cases/<app>.json`, so nothing was compared.               |
| `mismatch`       | Builds, but a difftest case differs from real Nest, or the difftest could not run to the end (see `error`).    |
| `matches`        | Builds, and every case in `corpus/cases/<app>.json` matches real Nest.                                         |
| `not_run`        | Only after `--app` or `--mode` on a fresh `results.json`: the app has not been run in that mode.              |

A status is only ever set by a run, never by hand.

## Current state: 8/39 build, 6 match, in both modes

Recorded in `results.json` (nest-ultrafast at M9, with `@nestjs/observe` and
`@nestjs/config`, commit `a4f2f1a`; Node.js 24.21, macOS arm64). Engine mode and native
mode give the same result on all 39 apps: the same status, the same cases matched, and for
the 31 `unsupported` apps the same diagnostics, code, location and message alike (the
frontend, the wiring check and lowering are shared, and the diagnostics come from them).
The statuses and case counts are those of M7 and of the M5 native run before it; what M9
changed in the diagnostics is [below](#what-m9-changed):

| App | Engine mode | Native mode |
| --- | --- | --- |
| `01-cats-app` | `matches`, 20/20 | `matches`, 20/20 |
| `20-cache` | `matches`, 15/15 | `matches`, 15/15 |
| `21-serializer` | `matches`, 12/12 | `matches`, 12/12 |
| `24-serve-static` | `matches`, 23/23 | `matches`, 23/23 |
| `25-dynamic-modules` | `matches`, 15/15 | `matches`, 15/15 |
| `30-event-emitter` | `matches`, 17/17 | `matches`, 17/17 |
| `08-webpack` | `builds` | `builds` |
| `34-hmr-esm` | `builds` | `builds` |
| the other 31 | `unsupported` | `unsupported`, the same diagnostics |

Since then, `18-context` alone was run again (`node corpus/run.mjs --app 18-context` at
`3ba3037`, Node.js 26.15.0, M19 on `main`): `matches`, 1/1, in both modes, with
`cases/18-context.json` (`"exits": true`, the sample unchanged), so `results.json` now
records 9/39 build, 7 match. The full corpus was not run again: it binds port 3000.
Then `28-sse` alone (`node corpus/run.mjs --app 28-sse` at `f81c1ab`, Node.js 26.15.0, M20 on
`main`): `builds`, 0 diagnostics, in both modes (before: `unsupported`). It has no cases
file, since it listens on the fixed port 3000; its sources, unchanged but the port, run as
the difftest app `sample-28-sse` (6/6 in both modes). `results.json` recorded 10/39 build,
7 match. In the same way `35-zod-validation` and `36-valibot-serializer` (at `949683e`, M21) and
`15-mvc` (at `222cbb7`, M22), all on port 3000 without a cases file, `builds` in both modes; their
copies `sample-35-zod-validation` (20/20), `sample-36-valibot-serializer` (3/3) and
`sample-15-mvc` (9/9) match in the difftest. `results.json` recorded 13/39 build, 7 match.

At `795de70` (M23; Node.js 26.15.0) 33 apps were run again in both modes, all but
the six with cases on the fixed port 3000 (`01`, `20`, `21`, `24`, `25`, `30`), which keep the
entries above; copies of these on another port match, 102/102 cases in both modes. New in
`builds`: `10-fastify` and `17-mvc-fastify` (M23; their copies `sample-10-fastify`, 20/20, and
`sample-17-mvc-fastify`, 15/15, match in the difftest), and `11-swagger`, `19-auth-jwt`,
`27-scheduling` and `29-file-upload`, supported since M16 to M17. `results.json` recorded
19/39 build, 7 match, and 20 `unsupported` with the same diagnostics in both modes.

At `976d5ea` (M24, on `main`; Node.js 26.15.0) the same 33 apps were run again in both modes, and
copies of the other six on another port, which match 102/102 cases in both modes. New in
`builds`: `02-gateways` and `16-gateways-ws`. They listen on the fixed port 3000 and have no
cases file; as the difftest apps `sample-02-gateways` (its port changed) and
`sample-16-gateways-ws` they match in `difftest/io.mjs` and `difftest/ws.mjs`. No other status
changed. `results.json` now records 21/39 build, 7 match, and 18 `unsupported` with the same
diagnostics in both modes. Codes, by the number of apps that hit them: `NU0005` 12, `NU0010` 11, `NU0004` 7, `NU0007` 6, `NU0001` 5, `NU0008` 3, `NU0006` 2, `NU0000` 1, `NU0003` 1.

What each app's cases cover (they are the same files in both modes):

- **`01-cats-app` is `matches`: 20/20 cases** in `cases/01-cats-app.json` answer byte for
  byte like real Nest 12 (after the difftest's normalization). The sample is built
  unchanged: its global `ValidationPipe`, the two `APP_INTERCEPTOR`s (logging with
  `Date.now()`, and `TransformInterceptor`'s `map` into `{ data }`), `RolesGuard` with
  `@Roles` and `Reflector`, its own `ParseIntPipe` class, `Promise.resolve()` and the
  `console.log` after `app.listen()`. The cases cover the list wrapped as `{"data":[]}`,
  `findOne` through the app's pipe (and its `Validation failed` 400 for `abc`), the
  `RolesGuard` 403 on `POST /cats` with any body (the sample never sets `request.user`, so
  a create is always forbidden; the guard runs before `ValidationPipe`, so an invalid body
  is a 403 too), malformed JSON (the body parser answers 400 before the guard), and the
  list after the refused creates. Because the guard refuses every create, "create then
  list" can only show an empty list on this sample; `difftest/apps/pipeline` covers
  creates that pass the guard and the validation.
- **`20-cache` is `matches`: 15/15 cases**, with no masks. `CacheModule.register()` and
  `@UseInterceptors(CacheInterceptor)` on a controller whose one `GET /` handler waits
  `await new Promise(resolve => setTimeout(resolve, 3000))` before it answers. The cases
  observe the cache through `X-Cache` and the time: the first `GET /` is a miss (3 s,
  `X-Cache: MISS`), the next is a hit (at once, `X-Cache: HIT`, the same body and ETag),
  also with another `Accept` (headers are not part of the key) and with `If-None-Match`
  (a 304 that still says `HIT`); `HEAD` is not cached (it waits, no `X-Cache`); the query
  string is part of the key (`/?page=1` misses, then hits, and does not disturb `/`),
  taken as sent (`/?page=%31` is another key); three concurrent `GET`s of a new key all
  miss, since nothing is stored before the handler returns, and three after it all hit;
  `POST /` and unknown paths are 404s without `X-Cache`. The sample's
  `HttpCacheInterceptor` subclass is only imported by its spec, not by the app.
- **`21-serializer` is `matches`: 12/12 cases.** Its one route returns a `UserEntity`
  through `ClassSerializerInterceptor`: `@Exclude()` drops `password`, the `@Expose()`
  getter adds `fullName`, `@Transform(({ value }) => value.name)` turns the `RoleEntity`
  into `"admin"`. The cases cover that body, `HEAD`, the ETag of the serialized body
  (304 on a match, also inside a list, 200 on a stale one), a query string, `//`, and the
  404s of other methods and paths (a malformed JSON body on an unknown route is the body
  parser's 400 first). The sample has a single route, so most cases are about how that
  route is reached; `difftest/apps/bootstrap` covers the serializer itself in depth.
- **`24-serve-static` is `matches`: 23/23 cases**, with no masks. The sample serves
  `client/` with `ServeStaticModule.forRoot({ rootPath: join(__dirname, '..', 'client'),
  exclude: ['/api/{*test}'], serveStaticOptions: { fallthrough: false } })`, where
  `__dirname` is `dirname(fileURLToPath(import.meta.url))` (an ES module), next to
  `app.setGlobalPrefix('api')` and one `GET /api` route. Without fallthrough,
  `express.static` answers every request the route does not: the index, `index.html`,
  `//`, the 14871-byte `logo.svg` as `image/svg+xml`, `HEAD`, a range (206), an
  unsatisfiable range (`send`'s 416, answered by Nest's filter as JSON with the file's
  `ETag`, `Last-Modified` and `Content-Range` kept), `If-Range` with another ETag,
  `If-None-Match: *` and a later `If-Modified-Since` (304), a failed `If-Match` and an
  earlier `If-Unmodified-Since` (412), `POST /api` and `DELETE` on a file (405 with
  `Allow: GET, HEAD`), missing files under `/api` and at the root (the loader's
  `ENOENT` handler: `Cannot GET /x`, with the query), `..` raw and encoded (403), a
  malformed escape and a null byte (400), a path below a file (`ENOTDIR`: a 404 with
  only the status text) and an ignored dotfile. The `ETag` and `Last-Modified` come from
  the files' modification times; both sides serve the same files, so nothing is masked.
  The index links `/link-1` to `/link-3`, which the sample does not have: they are 404s
  in real Nest too. `difftest/apps/serve-static` covers the other options.
- **`25-dynamic-modules` is `matches`: 15/15 cases.** Two imports of the app's own
  `IdGeneratorModule.register({ prefix })` (`usr`, `ord`) give `UsersService` and
  `OrdersService` their own `IdGenerator`, whose ids are `` `${prefix}_${randomUUID()}` ``.
  The UUIDs differ on every run, so the cases that return one carry a `mask` (see
  [docs/difftest.md](../docs/difftest.md#masks-for-random-values)) that replaces
  `usr_`/`ord_` plus a version-4 UUID (the shape is checked: anything else is not
  replaced and mismatches) and the `etag` header, which hashes the body. Everything else
  is compared as is: creates from JSON and urlencoded bodies, a missing and a non-string
  `name`, the two lists after the creates (the services do not share state), malformed
  JSON, `HEAD`, case and trailing slash, and 404s.
- **`30-event-emitter` is `matches`: 17/17 cases**, with stdout compared on every case
  (`"stdout": true`, see [docs/difftest.md](../docs/difftest.md#normalization)).
  `EventEmitterModule.forRoot()`, an `OrdersService` that emits `order.created` with an
  `OrderCreatedEvent` from `POST /orders`, and an `@OnEvent('order.created')` listener
  that `console.log`s it. The cases compare the created orders (ids from 3, kept across
  requests) and the listener's line for each: `util.inspect` of the event with strings,
  a missing description (`undefined`), no body, extra fields (in the order, not in the
  event), a number and a boolean, `null`, quotes, a nested object below depth 2
  (`[Object]`), an array of objects, a long line broken at 80 columns, a newline and
  non-ASCII characters; a `text/plain` body; malformed JSON (the body parser's 400) and
  `GET /orders` (404) printing nothing; three concurrent orders and the next id after
  them.
- **`08-webpack` and `34-hmr-esm` are `builds`, with no cases.** Both end `bootstrap()`
  with webpack's `if (module.hot) { module.hot.accept(); ... }`. They are ES modules
  (`"type": "module"`), so under plain `node dist/main.js` `module` does not exist: real
  Nest starts, logs `Application is running on: ...`, and the process then dies of the
  uncaught `ReferenceError` (`ERR_AMBIGUOUS_MODULE_SYNTAX` on Node 26, `module is not
  defined in ES module scope` before) with exit status 1. The nest-ultrafast binary does
  the same in both modes: it listens, prints the line, prints the `ReferenceError` and
  exits with 1. (In a CommonJS entry, `module.hot` is `undefined` and the block is
  skipped.) There is no server left to send requests to, so no cases file can make them
  `matches`; they stay `builds` rather than be counted as matching.
- **The other 31 apps are `unsupported`.** None installs or builds wrongly; every one stops
  with located diagnostics.
- **Install:** 30 apps need `npm install --legacy-peer-deps`, 7 install with plain
  `npm install`, and no sample has a lockfile. (For `01-cats-app`, the plain install
  fails because `@nestjs/schematics` wants TypeScript 6 and the sample pins 5.9.3.)
- **Codes, by the number of apps that hit them:** `NU0005` (module metadata: dynamic
  modules of packages, gateways and resolvers) 16, `NU0004` (method bodies) 13, `NU0001`
  (decorators: Swagger, schedule, microservice and ORM decorators, Nest's standard-schema
  interceptors) 10, `NU0006` (bootstrap: other `app.*` calls, `NestFactory.create()`
  options, Swagger setup) 11, `NU0007` (class members: injection decorators and services
  of packages) 8, `NU0003` (handler parameters) 4, `NU0000` (TypeScript errors) 3,
  `NU0008` (project setup) 3. At M4: `NU0004` 19, `NU0006` 15, `NU0005` 19. No app
  reports `NU0010` (a package version or option the package support does not cover).
- `31-graphql-federation-code-first` and `32-graphql-federation-schema-first` hold three
  apps each in subdirectories and have no `package.json` or `tsconfig.json` at the
  sample root, so the build reports `NU0008` there. The runner builds one app per sample.
- `NU0000` is TypeScript itself: `22-graphql-prisma` needs `prisma generate` (its client
  is not generated by the install), and `23-graphql-code-first` and
  `33-graphql-mercurius` do not type-check against the `@nestjs/graphql` that a lockless
  install resolves today.

### What M9 changed

M9 added `@nestjs/observe` (the default `nest new` app), `NestFactory.create()` options read
one by one, `@nestjs/config` and `process.env` in translated code. Rerun in both modes
against the M7 `results.json`: **no app changed status** (still 8/39 build, 6 match, the
same case counts), so no cases file was added. Six apps report different diagnostics, the
same in both modes:

| App | M7 | M9 |
| --- | --- | --- |
| `39-file-storage` | 23 diagnostics, among them NU0005 ``dynamic modules of packages are not supported yet (`ConfigModule.forRoot()`)`` | 22: `ConfigModule.forRoot({ isGlobal: true, load: [configuration] })` translates; `@nestjs/storage`, multer, `@Req`/`@Res` and the rest are left |
| `37-outbox` | NU0004 `` `process` is not a parameter or a local of this method `` (`admin.guard.ts:15`) among 23 | `process.env.ADMIN_TOKEN` translates; the same guard's `typeof given === 'string'` (`admin.guard.ts:17:23`) is now the first one there, NU0004 `this expression is not supported yet`; still 23 |
| `28-sse` | NU0006 ``options to `NestFactory.create()` are not supported yet`` | NU0006 at the option: `` `forceCloseConnections: true` is not supported yet `` |
| `38-webhooks` | the same NU0006 | NU0006 at the option: `` `rawBody: true` is not supported yet `` |
| `10-fastify`, `17-mvc-fastify` | the same NU0006 | NU0006 at the second argument: ``an HTTP adapter (`NestFactory.create(AppModule, adapter)`) is not supported`` |

The `nest new` app itself is not a nestjs/nest sample, so it is not in this corpus: it is
`difftest/apps/nest-new` (the difftest, both modes), and the `nest new` workflow
(`.github/workflows/nest-new.yml`, `scripts/ci/nest-new.mjs`) scaffolds a fresh one with the
newest `@nestjs/cli` 12.x on every push and daily, checks it, builds it in both modes and
compares it with real Nest.

### What M5 changed

The package layer ([docs/architecture.md](../docs/architecture.md#packages)) and its three
packages, measured against the `results.json` of the quick wins:

| App | Before | Now |
| --- | --- | --- |
| `24-serve-static` | NU0005 ``dynamic modules of packages are not supported yet (`ServeStaticModule.forRoot()`)`` | `matches`, 23/23 |
| `20-cache` | NU0005 `CacheModule.register()`, NU0001 ``an interceptor must be a class of this application`` (`CacheInterceptor`), NU0004 `` `new Promise()` is not supported yet `` | `matches`, 15/15 |
| `30-event-emitter` | NU0005 `EventEmitterModule.forRoot()`, NU0001 `` `@OnEvent` is not supported yet `` | `matches`, 17/17 |

No other app changed status or diagnostics.

### What the quick wins changed

`app.setGlobalPrefix()` (with `exclude`), `app.enableShutdownHooks()`, the entry file's
`module.hot` block, `ClassSerializerInterceptor` with class-transformer entities,
`new` of the application's classes and `randomUUID()` of `node:crypto`, measured against
the M4 `results.json`:

| App | At M4 | Now |
| --- | --- | --- |
| `21-serializer` | NU0001 `ClassSerializerInterceptor`, NU0004 `new UserEntity(...)` | `matches`, 12/12 |
| `25-dynamic-modules` | NU0004 `randomUUID()` | `matches`, 15/15 |
| `08-webpack` | NU0006 `declare const module`, NU0004 `module.hot` | `builds` (the real app exits after listening; see above) |
| `34-hmr-esm` | the same | `builds` (the same) |
| `24-serve-static` | NU0006 `setGlobalPrefix('api')`, NU0005 `ServeStaticModule.forRoot()` | only the package's module is left |
| `28-sse`, `38-webhooks` | NU0006 `enableShutdownHooks()`, NU0006 `NestFactory.create()` options | only the options are left |
| `37-outbox` | NU0006 `enableShutdownHooks()` among 24 | 23 left, all over packages |
| `30-event-emitter` | NU0004 `new OrderCreatedEvent()` among 3 | 2 left, both `@nestjs/event-emitter` |
| `05-sql-typeorm` | 7 diagnostics | 12: `new User()` now translates, which reaches the TypeORM decorators on `User` (5 × NU0001) |

### What blocks the 31 `unsupported` apps

The 31 of the last full run, before M16; 18 are left at `976d5ea`.

Each app was classified by the diagnostics it still has: does any of them need the runtime
of a package other than Nest's core, common and Express platform (which nest-ultrafast
would have to reimplement), or are they all in the application and Nest's core?

- **Package runtime, 28 apps** (31 before M5, when `20-cache`, `24-serve-static` and
  `30-event-emitter` were among them): websockets (`02-gateways`, `16-gateways-ws`; both build since M24, on `main`),
  microservices and gRPC (`03-microservices`, `04-grpc`), TypeORM (`05-sql-typeorm`,
  `13-mongo-typeorm`), Mongoose (`06-mongoose`, `14-mongoose-base`), Sequelize
  (`07-sequelize`), Fastify (`10-fastify`, `17-mvc-fastify`; both build since M23, 0.18.0), Swagger
  (`11-swagger`; builds since M16),
  GraphQL (`12-graphql-schema-first`, `22-graphql-prisma`, `23-graphql-code-first`,
  `31-graphql-federation-code-first`, `32-graphql-federation-schema-first`,
  `33-graphql-mercurius`), the `hbs` view engine (`15-mvc`; builds since M22, 0.17.0), `@nestjs/jwt`
  (`19-auth-jwt`), Bull (`26-queues`), `@nestjs/schedule` (`27-scheduling`), multer
  (`29-file-upload`), zod and valibot
  behind Nest's standard-schema pipe and interceptor (`35-zod-validation`,
  `36-valibot-serializer`; both build since M21, 0.17.0), `@nestjs/drizzle` and `@nestjs/outbox` (`37-outbox`),
  `@nestjs/webhooks` with drizzle (`38-webhooks`), and `@nestjs/storage`
  (`39-file-storage`; its `@nestjs/config` use translates since M9).
- **Application and Nest core only, 3 apps, not small:** `09-babel-example` is built with
  Babel and has no `tsconfig.json` (the frontend reads TypeScript projects);
  `18-context` was a standalone application context (`createApplicationContext`,
  `app.get()`, no HTTP server; supported and matching since M19, 0.16.0); `28-sse`
  needed `NestFactory.create()` options (`forceCloseConnections`), a server-sent-event
  stream over RxJS `interval()`, `@Res()` and a `readFileSync` of its HTML page (it
  builds since M20, 0.16.0).

## Dependency injection blockers, measured before M4

Every `NU0005` "dynamic modules are not supported yet" and every `NU0007` in the M3b
`results.json`, opened in the sample's source and classified by what provides the module
or the injected value: a dynamic module or provider defined in the **app**, or one that a
**package** defines (and that nest-ultrafast would have to reimplement, as it does Nest's
own pipes).

| App | Diagnostics | What it is | Defined in |
| --- | --- | --- | --- |
| `03-microservices` | NU0005 `math.module.ts:8`, NU0007 `math.controller.ts:8` | `ClientsModule.register()`; `@Inject(MATH_SERVICE)` of the `ClientProxy` it provides | package (`@nestjs/microservices`) |
| `04-grpc` | NU0005 `hero.module.ts:8`, NU0007 `hero.controller.ts:25` | `ClientsModule.register()`; `@Inject('HERO_PACKAGE')` of its `ClientGrpc` | package (`@nestjs/microservices`) |
| `05-sql-typeorm` | NU0005 `app.module.ts:7`, `users.module.ts:8`; NU0007 `users.service.ts:10` | `TypeOrmModule.forRoot()`/`forFeature()`, `@InjectRepository` | package (`@nestjs/typeorm`) |
| `06-mongoose` | NU0005 `app.module.ts:7`, `cats.module.ts:8`; NU0007 `cats.service.ts:10` | `MongooseModule.forRoot()`/`forFeature()`, `@InjectModel` | package (`@nestjs/mongoose`) |
| `07-sequelize` | NU0005 `app.module.ts:7`, `users.module.ts:8`; NU0007 `users.service.ts:9` | `SequelizeModule.forRoot()`/`forFeature()`, `@InjectModel` | package (`@nestjs/sequelize`) |
| `12-graphql-schema-first` | NU0005 `app.module.ts:10` | `GraphQLModule.forRoot()` | package (`@nestjs/graphql`) |
| `13-mongo-typeorm` | NU0005 `app.module.ts:8`, `photo.module.ts:8`; NU0007 `photo.service.ts:9` | `TypeOrmModule.forRoot()`/`forFeature()`, `@InjectRepository` | package (`@nestjs/typeorm`) |
| `14-mongoose-base` | NU0007 `cats.service.ts:8` | `@Inject('CAT_MODEL')`: the app's own `useFactory` providers (spread from `cats.providers.ts`), whose factories call `mongoose.connect()` and `mongoose.model()` | app-defined providers over a package (`mongoose`) |
| `19-auth-jwt` | NU0005 `auth.module.ts:13`; NU0007 `auth.service.ts:9`, `auth.guard.ts:16` | `JwtModule.register()`, injecting its `JwtService` | package (`@nestjs/jwt`) |
| `20-cache` | NU0005 `app.module.ts:6` | `CacheModule.register()` | package (`@nestjs/cache-manager`) |
| `24-serve-static` | NU0005 `app.module.ts:11` | `ServeStaticModule.forRoot()` | package (`@nestjs/serve-static`) |
| `25-dynamic-modules` | NU0005 `users.module.ts:7`, `orders.module.ts:7` | `IdGeneratorModule.register({ prefix })`, a static method of the app's own module returning `{ module, providers: [{ provide, useValue }], exports }`, imported twice with different options | **app** |
| `26-queues` | NU0005 `app.module.ts:8`, `app.module.ts:14`; NU0007 `audio.controller.ts:7` | `BullModule.forRoot()`/`registerQueue()`, `@InjectQueue` | package (`@nestjs/bull`) |
| `27-scheduling` | NU0005 `app.module.ts:6` | `ScheduleModule.forRoot()` | package (`@nestjs/schedule`) |
| `29-file-upload` | NU0005 `app.module.ts:9` | `MulterModule.register()` | package (`@nestjs/platform-express`) |
| `30-event-emitter` | NU0005 `app.module.ts:6` | `EventEmitterModule.forRoot()` | package (`@nestjs/event-emitter`) |
| `37-outbox` | NU0005 `app.module.ts:22`, `app.module.ts:30`; NU0007 ×6 (`orders.service.ts:18`, `:19`, `stock-reservation.handler.ts:17`, `outbox-admin.controller.ts:20`, `outbox-metrics.service.ts:16`, `:17`) | `DrizzleModule.forRootAsync()`, `OutboxModule.forRootAsync()`, `@InjectDrizzle`, injecting `Outbox`, `OutboxDeadLetters`, `OutboxEvents`, `OutboxRelay` | package (`@nestjs/drizzle`, `@nestjs/outbox`) |
| `39-file-storage` | NU0005 `app.module.ts:12`, `app.module.ts:13`; NU0007 ×5 (`photos.controller.ts:34`, `photos.service.ts:33`, `:34`, `invoices.service.ts:11`, `files.controller.ts:15`) | `ConfigModule.forRoot()`, `StorageModule.forRootAsync()`, `@InjectDisk`, injecting `StorageDisk` | package (`@nestjs/config`, `@nestjs/storage`) |

Counts: 25 `NU0005` dynamic-module diagnostics in 17 apps, of which **2 in 1 app**
(`25-dynamic-modules`) are app-defined; 21 `NU0007` diagnostics in 11 apps, of which **1**
(`14-mongoose-base`) names a token the app provides itself, through factories that need
mongoose. Everything else is a module or decorator of a package. So M4's custom
providers, `@Inject` tokens and app-defined dynamic modules unblock the DI part of
`25-dynamic-modules` (its `IdGenerator` then needs `randomUUID()` of `node:crypto`, which
these diagnostics did not reach) and of `14-mongoose-base` (still blocked by mongoose).
The other `NU0005` diagnostics are not about dynamic modules: `EventsGateway`,
`CatsResolver` and `AudioProcessor` are not `@Injectable()` (gateways, resolvers and
processors of packages), spread elements in `providers` (`14-mongoose-base`) and one
`useFactory` over `@nestjs/drizzle` (`37-outbox`).

### After M4

The rerun at M4 (same nestjs/nest commit) is still **1/39 build, 1 match**: no other app
was blocked by dependency injection alone. What changed, app by app:

| App | Before M4 | After M4 |
| --- | --- | --- |
| `25-dynamic-modules` | 2 × NU0005 `dynamic modules are not supported yet` | its `IdGeneratorModule.register()` and `useValue` provider translate; the only diagnostic left is NU0004 `id-generator.ts:16`, `randomUUID()` of `node:crypto` |
| `14-mongoose-base` | NU0007 `@Inject` (`cats.service.ts:8`) | `@Inject('CAT_MODEL')` translates; still 3 × NU0005 for the spread of `catsProviders`/`databaseProviders` and 2 × NU0004 for the mongoose model calls |
| `03-microservices` | NU0005 `dynamic modules are not supported yet`, NU0007 `@Inject` | `@Inject('MATH_SERVICE')` translates; NU0005 now names the package: ``dynamic modules of packages are not supported yet (`ClientsModule.register()`)`` |
| `04-grpc` | NU0005, NU0007 `@Inject`, NU0004 `hero.controller.ts:28` | as `03`; the call on the injected client at line 28 is no longer reported, because the build stops at the package's module first |

Left after M4: 32 `NU0005` and 18 `NU0007` diagnostics. Every `NU0005` dynamic module
(23 in 16 apps) is a package's (`TypeOrmModule`, `MongooseModule`, `SequelizeModule`,
`ClientsModule`, `GraphQLModule`, `JwtModule`, `BullModule`, `CacheModule`,
`ConfigModule`, ...); the rest are 5 classes that are a package's kind of provider rather than
`@Injectable()` (`EventsGateway` ×2, `CatsResolver`, `CatOwnerResolver`,
`AudioProcessor`), the 3 spreads in `14-mongoose-base`, and 1 `inject` token that
`37-outbox` computes with a package function (`getDrizzleToken()`, `app.module.ts:71`). Every `NU0007` is a package's injection
decorator (`@InjectRepository`, `@InjectModel`, `@InjectQueue`, `@InjectDrizzle`,
`@InjectDisk`) or a service of a package (`JwtService`, `Outbox*`, `StorageDisk`).
App-defined DI blockers left: **0** (the spreads in `14-mongoose-base` are app code,
but its providers are mongoose's).

Moving to a newer nestjs/nest commit means updating `[source] commit` and the app list
in `apps.toml`, deleting `corpus/.cache`, and rerunning.
