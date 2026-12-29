<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/junjuny0227/nest-ultrafast/main/docs/assets/banner-dark.svg">
    <img src="https://raw.githubusercontent.com/junjuny0227/nest-ultrafast/main/docs/assets/banner-light.svg" width="760" alt="nest-ultrafast — the NestJS cat with a Rust gear rs badge">
  </picture>
</p>

<p align="center"><b>The goal: turn an unchanged NestJS app into a native Rust binary by swapping one build command.</b></p>

<p align="center">
  <a href="https://github.com/junjuny0227/nest-ultrafast/actions/workflows/ci.yml"><img src="https://github.com/junjuny0227/nest-ultrafast/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI"></a>
  <a href="https://www.npmjs.com/package/nest-ultrafast"><img src="https://img.shields.io/npm/v/nest-ultrafast.svg?logo=npm" alt="npm version"></a>
  <a href="https://github.com/junjuny0227/nest-ultrafast/blob/main/LICENSE"><img src="https://img.shields.io/badge/license-Apache--2.0-blue.svg" alt="License: Apache-2.0"></a>
  <a href="https://doc.rust-lang.org/edition-guide/rust-2024/index.html"><img src="https://img.shields.io/badge/Rust-2024%20edition-orange.svg?logo=rust" alt="Rust 2024 edition"></a>
  <img src="https://img.shields.io/badge/status-pre--alpha-red.svg" alt="status: pre-alpha">
  <img src="https://img.shields.io/badge/NestJS-12.6.3%20tested-e0234e.svg?logo=nestjs" alt="NestJS 12.6.3 tested">
  <a href="https://github.com/junjuny0227/nest-ultrafast"><img src="https://img.shields.io/github/stars/junjuny0227/nest-ultrafast?style=social" alt="GitHub stars"></a>
</p>

<p align="center"><b>Documentation:</b> <a href="https://junjuny0227.github.io/nest-ultrafast/">junjuny0227.github.io/nest-ultrafast</a> (English, <a href="https://junjuny0227.github.io/nest-ultrafast/ko/">한국어</a>)</p>

## The one-command swap

```diff
# npm i -D nest-ultrafast, then in the app directory, where tsconfig.json is:
- nest build
+ npx nest-ultrafast build

# run
- node dist/main
+ ./dist/app
```

`nest-ultrafast build` reads the app's TypeScript sources unchanged and writes a native
executable to `dist/app`. It is a devDependency of the app: npm installs a prebuilt engine for
the machine, the build attaches the app's program to it, and no Rust toolchain is involved;
`--native` compiles the app with cargo instead, from a checkout. Version **0.18.0** is on npm
(0.1.0, the first, was published 2026-12-14), with prebuilt packages for macOS and Linux. It adds Nest on
the Fastify adapter ([M23](https://junjuny0227.github.io/nest-ultrafast/roadmap.html#m23)), so the official samples `10-fastify` and `17-mvc-fastify` build
unchanged, and it handles the HTTP server's connections and request bodies as Node does, which changes some answers on Express too
([the list](https://junjuny0227.github.io/nest-ultrafast/roadmap.html#m23-express)). Upgrading from an older release is recommended: rebuild and redeploy,
since the runtime is in the binary. 0.17.x added Standard Schema (zod 4, valibot 1), server-side views and Node's order
for database calls started together. What each release added is in the [roadmap table](#roadmap).

If the app uses something nest-ultrafast cannot translate yet, the build fails. Each problem
is an `NUxxxx` diagnostic with its `file:line:column` ([diagnostics](https://junjuny0227.github.io/nest-ultrafast/diagnostics.html));
there is never a fallback to a partial or approximate binary. The idea comes from
[rlaope/spring-ultrafast](https://github.com/rlaope/spring-ultrafast), which does the same for Spring Boot.

**Status: pre-alpha; not for production use.** 19 of the 39 nestjs/nest sample apps pass
`check` with 0.18.0 and 21 on `main`, and 0 of 42 real applications from GitHub build yet (Compatibility, below).

## What is this?

A NestJS app is TypeScript that Nest wires together at startup: it scans the modules,
reads decorator metadata, resolves providers by constructor type, builds the route table
on Express, and then runs handler code on V8. nest-ultrafast does that wiring at **build
time** and emits a Rust program that does the rest:

- A **frontend** (Node.js, the TypeScript 6.0.3 compiler API) loads the app the way
  `nest build` does, type-checks it, and records what it finds (modules, providers,
  routes, guards, pipes, DTO rules and method bodies in a defined JavaScript subset) as a
  versioned JSON IR. Anything outside what is supported becomes a located diagnostic.
- A **translator** applies Nest's semantics to the IR (path joining, status codes, route
  order, the DI graph, checked with the same container the binary uses) once, by
  lowering it to a program of its own (LIR). By default (engine mode) the build attaches
  that program to a prebuilt engine, the runtime plus a bytecode VM; `--native` prints it
  as one Rust source file for cargo.
- A **runtime** reproduces what the app observes on Node: Express 5, Nest's exception
  filter, pipes, guards, interceptors and DI container, and JavaScript's own semantics.

The reference for "correct" is real NestJS, never a reading of its docs: every supported
feature is checked by sending the same requests to the app on Node and to the binary and
comparing status, headers and body byte for byte. More: [how it works](https://junjuny0227.github.io/nest-ultrafast/how-it-works.html),
[why Rust](https://junjuny0227.github.io/nest-ultrafast/how-it-works.html#why-rust), [the cats sample, unchanged](https://junjuny0227.github.io/nest-ultrafast/index.html#the-cats-sample-unchanged).

## Getting started

Requirements: Node.js 22 or newer, macOS or Linux, and the app's own dependencies
installed. No Rust. Scaffold a new app with npm 11, as Node.js 24 has (on CI, the npm 10
of Node.js 22 failed to install today's scaffold):

```sh
npx @nestjs/cli@12 new my-app    # or cd into your own Nest app
cd my-app
npm i -D nest-ultrafast
```

npm installs `nest-ultrafast` (a small launcher, the TypeScript frontend and the
`typescript` 6.0.3 it is tested with) and one `@nest-ultrafast/<platform>` package with
the CLI and the prebuilt engine for this machine. Then swap the two scripts of the Nest
starter's `package.json` (`nest build` and `node dist/main`):

```json
{
  "scripts": {
    "build": "nest-ultrafast build",
    "start:prod": "./dist/app"
  }
}
```

```sh
npx nest-ultrafast check     # supported or not, with located diagnostics; builds nothing
npm run build                # writes dist/app
PORT=3000 npm run start:prod
```

On a fresh `nest new my-app` (`@nestjs/cli` 12.0.15, which installed NestJS 12.6.3,
`@nestjs/observe` 0.3.30 and TypeScript 6.0.3), with no `cargo` or `rustc` on `PATH`
(macOS arm64, Apple M5, 2026-12-14). nest-ultrafast was this repository's `main` at
`4c64be3`, packed and installed from a local registry, the code released as 0.2.0:

```text
$ npx nest-ultrafast check
nest-ultrafast: /path/to/my-app is supported (2 modules, 1 controller, 1 provider, 1 route; packages: @nestjs/observe); `nest-ultrafast build` builds it
$ npm run build
nest-ultrafast: built /path/to/my-app/dist/app (engine /path/to/my-app/node_modules/@nest-ultrafast/darwin-arm64/bin/nest-ultrafast-engine, 2390 bytes of program)
$ PORT=3000 npm run start:prod
nest-ultrafast: LOG [ObserveAgentWorker] Observe is installed but not connected yet: appKey and appSecret are still the placeholders from nest new, so no telemetry is sent. Run npx @nestjs/observe link in this project to connect it, or see what this app will look like first: https://www.observe-demo.nestjs.com/dashboard
nest-ultrafast: listening on port 3000
$ curl -i localhost:3000/
HTTP/1.1 200 OK
X-Powered-By: Express
Content-Type: text/html; charset=utf-8
Content-Length: 12
Etag: W/"c-Lve95gjOVATpfV8EL5X4nxwjKHE"

Hello World!
```

(`Date` left out.) No cargo runs: the build takes about as long as the TypeScript frontend
(0.72 s above), and the 2,860,192-byte `dist/app` needs neither Node.js nor `node_modules`.
Prebuilt packages cover macOS arm64 and x64, and Linux arm64 and x64 with glibc 2.35 or newer or
static musl. Windows is not supported yet; use WSL2 or Docker. More:
[your own app, build options, `--native`](https://junjuny0227.github.io/nest-ultrafast/getting-started.html#your-own-application),
[platforms, `check`, `--target`, Docker](https://junjuny0227.github.io/nest-ultrafast/deployment.html), [from source](https://junjuny0227.github.io/nest-ultrafast/getting-started.html#from-source).

## Benchmark

[`bench/run.mjs`](https://github.com/junjuny0227/nest-ultrafast/blob/main/bench/run.mjs)
builds three difftest apps on Prisma 7 and TypeORM three ways (real Nest on Node.js, the
engine, `--native`), checks that every route answers the same, and measures them under load
with [oha](https://github.com/hatoo/oha) (50 connections, 5 s, 3 repeats on fresh servers).
PostgreSQL 18.7 runs embedded on the same machine with `fsync=off`, a fresh copy of the
seeded database per server launch, 10 pooled connections per app. Medians of
[one run](https://github.com/junjuny0227/nest-ultrafast/blob/main/bench/results/2026-12-17-374c06a-db.md)
at `374c06a` on an Apple M5 (10 cores, 32 GiB), Node.js v26.13.0; ranges across the apps:

|  | Node.js (real Nest) | engine (`nest-ultrafast build`, default) | native (`--native`) |
| --- | ---: | ---: | ---: |
| Ready after spawn (incl. the first DB read) | 233 to 247 ms | 18 to 19 ms | 14 to 17 ms |
| Idle RSS | 107 to 133 MiB | 23 to 28 MiB | 5 to 14 MiB |
| Peak RSS under load | 277 to 290 MiB | 32 to 37 MiB | 15 to 22 MiB |
| Output size | 36.6 to 96.7 MiB (`dist/` + `node_modules`), plus Node.js | 12.30 to 12.38 MiB | 3.07 to 9.58 MiB |
| Throughput, times Node's | 1 | 0.85 to 1.54 | 0.87 to 1.53 |
| Server CPU cores under load | 1.0 to 1.1 | 1.6 to 3.0 | 1.6 to 3.0 |
| Build | `tsc` 0.47 to 0.59 s | 0.64 to 0.75 s | 15 to 51 s cold, 1.4 to 2.1 s rebuild |

| Route | Node req/s | engine req/s | native req/s | p50 / p99 ms (Node, engine, native) |
| --- | ---: | ---: | ---: | ---: |
| `orm-prisma-relations` `GET /workspaces/o1/members` | 10,489 | 12,983 | 13,250 | 3.3 / 10.3, 3.7 / 6.8, 3.7 / 6.7 |
| `orm-prisma-relations` `GET /boards/1` | 5,438 | 8,377 | 8,313 | 6.7 / 18.7, 5.8 / 10.4, 5.8 / 10.4 |
| `orm-typeorm-qb` `GET /qb/articles/by-category/1` | 16,022 | 13,681 | 13,905 | 2.1 / 6.3, 3.3 / 6.2, 3.2 / 6.1 |
| `orm-typeorm-qb` `GET /qb/blogs/paged` | 8,208 | 8,345 | 8,261 | 3.9 / 10.9, 6.1 / 8.2, 6.2 / 8.6 |
| `orm-typeorm-write` `GET /notes` | 17,275 | 19,651 | 19,356 | 2.1 / 6.2, 2.4 / 4.9, 2.4 / 5.1 |
| `orm-typeorm-write` `PUT /notes/1/vote` | 5,830 | 6,990 | 6,824 | 6.0 / 18.5, 7.1 / 10.8, 7.3 / 11.0 |
| `orm-typeorm-write` `POST /notes` | 12,032 | 14,873 | 14,271 | 3.0 / 9.0, 3.3 / 4.7, 3.4 / 4.8 |

<img src="https://raw.githubusercontent.com/junjuny0227/nest-ultrafast/main/bench/results/2026-12-17-374c06a-db-startup.svg" alt="Startup to the first good response: orm-prisma-relations node 247, engine 19, native 17; orm-typeorm-qb node 238, engine 19, native 16; orm-typeorm-write node 233, engine 18, native 14 ms" width="640">
<img src="https://raw.githubusercontent.com/junjuny0227/nest-ultrafast/main/bench/results/2026-12-17-374c06a-db-idle-rss.svg" alt="Idle RSS: orm-prisma-relations node 133, engine 28, native 14; orm-typeorm-qb node 109, engine 23, native 5; orm-typeorm-write node 107, engine 23, native 5 MiB" width="640">
<img src="https://raw.githubusercontent.com/junjuny0227/nest-ultrafast/main/bench/results/2026-12-17-374c06a-db-load-rss.svg" alt="Peak RSS under load: orm-prisma-relations node 290, engine 37, native 22; orm-typeorm-qb node 277, engine 32, native 15; orm-typeorm-write node 282, engine 35, native 18 MiB" width="640">
<img src="https://raw.githubusercontent.com/junjuny0227/nest-ultrafast/main/bench/results/2026-12-17-374c06a-db-size.svg" alt="Artifact size (Node: dist + node_modules): orm-prisma-relations node 96.7, engine 12.4, native 9.6; orm-typeorm-qb node 36.6, engine 12.3, native 3.1; orm-typeorm-write node 36.6, engine 12.3, native 3.1 MiB" width="640">
<img src="https://raw.githubusercontent.com/junjuny0227/nest-ultrafast/main/bench/results/2026-12-17-374c06a-db-throughput.svg" alt="Requests per second: orm-prisma-relations GET /workspaces/o1/members node 10,489, engine 12,983, native 13,250; orm-prisma-relations GET /boards/1 node 5,438, engine 8,377, native 8,313; orm-typeorm-qb GET /qb/articles/by-category/1 node 16,022, engine 13,681, native 13,905; orm-typeorm-qb GET /qb/blogs/paged node 8,208, engine 8,345, native 8,261; orm-typeorm-write GET /notes node 17,275, engine 19,651, native 19,356; orm-typeorm-write PUT /notes/1/vote node 5,830, engine 6,990, native 6,824; orm-typeorm-write POST /notes node 12,032, engine 14,873, native 14,271" width="640">
<img src="https://raw.githubusercontent.com/junjuny0227/nest-ultrafast/main/bench/results/2026-12-17-374c06a-db-latency.svg" alt="p50 / p99 latency in ms: orm-prisma-relations GET /workspaces/o1/members node 3.3/10.3, engine 3.7/6.8, native 3.7/6.7; orm-prisma-relations GET /boards/1 node 6.7/18.7, engine 5.8/10.4, native 5.8/10.4; orm-typeorm-qb GET /qb/articles/by-category/1 node 2.1/6.3, engine 3.3/6.2, native 3.2/6.1; orm-typeorm-qb GET /qb/blogs/paged node 3.9/10.9, engine 6.1/8.2, native 6.2/8.6; orm-typeorm-write GET /notes node 2.1/6.2, engine 2.4/4.9, native 2.4/5.1; orm-typeorm-write PUT /notes/1/vote node 6.0/18.5, engine 7.1/10.8, native 7.3/11.0; orm-typeorm-write POST /notes node 3.0/9.0, engine 3.3/4.7, native 3.4/4.8" width="640">

Throughput is bounded by the database (0.85 to 1.54 times Node's, ahead on 5 of 7 routes), and
the engine is within 4.2% of native under load. What this does not show: one machine shared by
client, server and database, a non-durable database with small tables, one pool size, and runs
of 5 s that do not resolve differences of a few percent. Method, every table, the limits and an
earlier run without a database: [Benchmarks](https://junjuny0227.github.io/nest-ultrafast/benchmarks.html),
[bench/README.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/bench/README.md).

## Compatibility

Everything below is checked against real Nest by the difftest or the corpus. Anything not
listed fails the build with a located diagnostic.

### The nestjs/nest samples

Of the **39** sample apps in nestjs/nest, built unchanged at the pinned commit
[`41d2d06`](https://github.com/nestjs/nest/tree/41d2d064e13c48999ef71f60cbefd6e549b88012/sample),
**21 pass `check`** on `main` (M24, measured at `976d5ea`) and 19 with 0.18.0. The sample corpus
(`corpus/results.json`) records 21/39 build, 7 match, in both modes; the other newer ones match as difftest apps.

| Sample | Status (engine and native) | Cases |
| --- | --- | ---: |
| `01-cats-app`, `20-cache`, `21-serializer` | matches (corpus) | 20/20, 15/15, 12/12 |
| `24-serve-static`, `25-dynamic-modules`, `30-event-emitter` | matches (corpus) | 23/23, 15/15, 17/17 |
| `08-webpack`, `34-hmr-esm` | builds; the real apps exit right after listening | - |
| `11-swagger`, `19-auth-jwt`, `29-file-upload` | build (corpus); match as difftest apps `sample-*` | 22/22, 24/24, 20/20 |
| `27-scheduling` (no routes) | builds (corpus); matches by the lines its jobs write (`difftest/schedule.mjs`) | 1/1 scenario |
| `18-context` (no HTTP server; M19, 0.16.0) | matches (corpus, the whole run compared) | 1/1 run |
| `28-sse` (server-sent events on port 3000; M20, 0.16.0) | builds (corpus); matches as difftest app `sample-28-sse` | 6/6 |
| `35-zod-validation`, `36-valibot-serializer` (Standard Schema on port 3000; M21, 0.17.0) | build (corpus); match as difftest apps `sample-*` | 20/20, 3/3 |
| `15-mvc` (server-side views on port 3000; M22, 0.17.0) | builds (corpus); matches as difftest app `sample-15-mvc` | 9/9 |
| `10-fastify`, `17-mvc-fastify` (Nest on Fastify, port 3000; M23, 0.18.0) | build (corpus); match as difftest apps `sample-*` | 20/20, 15/15 |
| `02-gateways`, `16-gateways-ws` (WebSocket gateways, port 3000; M24, on `main`) | build (corpus); match as difftest apps `sample-*` (`difftest/io.mjs`, `difftest/ws.mjs`) | 13/13, 5/5 rows |
| the other 18 | stop at `check` with located diagnostics, none crashes | - |

Per app and what blocks the rest: [Verification](https://junjuny0227.github.io/nest-ultrafast/verification.html#the-corpus).

### Real applications

**0 of 42 build.** The real-app corpus pins 42 NestJS applications from GitHub by commit; 40
were measured at the latest run (`795de70`, M23; ghostfolio no longer installs since `@nestjs/*`
12.7.x), all stop at `check` with located diagnostics (18,611 in all; 11,471 before two apps on Fastify were read), and 24 reach their
modules. Packages dominate: a median of **17** per app that nest-ultrafast does not reproduce
(`@nestjs/websockets` in 13 apps, `@nestjs/terminus` in 10). How the count moved, release by
release: [Verification](https://junjuny0227.github.io/nest-ultrafast/verification.html#the-real-app-corpus); every table:
[corpus/real/README.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/corpus/real/README.md).

### Supported Nest features

| Area | In short |
| --- | --- |
| [Application shape](https://junjuny0227.github.io/nest-ultrafast/features.html#application-shape) | `@Module`, controllers and routes, DI with custom providers and dynamic modules, lifecycle hooks, constructor bodies, getters, statics and inheritance |
| [Request input](https://junjuny0227.github.io/nest-ultrafast/features.html#request-input) | `@Param`, `@Query`, `@Body`, `@Headers`, parse pipes, custom parameter decorators, `@Req()`/`@Res()`, `@Ip()` |
| [Handler code](https://junjuny0227.github.io/nest-ultrafast/features.html#handler-code) | a JavaScript subset with JavaScript's semantics: `?.`, destructuring, loops, `switch`, `try`/`catch`, `HttpException`s, caught errors |
| [Async code](https://junjuny0227.github.io/nest-ultrafast/features.html#async-code) | `async`/`await`, `Promise.all()`/`allSettled()`/`race()`, V8's microtask order; since 0.14.0 (M17b) [`setTimeout()`/`setInterval()`](https://junjuny0227.github.io/nest-ultrafast/features.html#timers) with closures and `Timeout` values, exit 1 when a callback's error escapes |
| [Pipes, guards, interceptors](https://junjuny0227.github.io/nest-ultrafast/features.html#pipes-guards-interceptors) | `ValidationPipe` with class-validator DTOs, guards with `Reflector`, RxJS `map`/`tap`, `ClassSerializerInterceptor` |
| [The bootstrap](https://junjuny0227.github.io/nest-ultrafast/features.html#bootstrap) | `main.ts` as application code: create options, CORS, global prefix, Express settings, body parsers, static files, `app.use()`, ExceptionsZone |
| [Server-side views](https://junjuny0227.github.io/nest-ultrafast/features.html#views) | since 0.17.0 (M22): `setBaseViewsDir()`, `setViewEngine('hbs')`, `@Render()`, layouts, a closed subset of Handlebars |
| [Standard Schema](https://junjuny0227.github.io/nest-ultrafast/features.html#standard-schema) | since 0.17.0 (M21): `StandardSchemaValidationPipe` and `StandardSchemaSerializerInterceptor` with zod 4 and valibot 1 |
| [Nest on Fastify](https://junjuny0227.github.io/nest-ultrafast/packages.html#nestjs-platform-fastify) | since 0.18.0 (M23): `new FastifyAdapter()` with routing, body parsers, static files and Handlebars views; not yet `@Res()`, `@Sse()`, middleware, CORS, plugins |
| [WebSocket gateways](https://junjuny0227.github.io/nest-ultrafast/compatibility.html#gateways) | on `main` (M24), not released: `@WebSocketGateway()` on Express with Socket.IO or ws, from Nest 12.5.0 on; not yet on Fastify, with Redis adapters, or `forwardRef()` between a gateway and a service |
| [Logging](https://junjuny0227.github.io/nest-ultrafast/features.html#logging) | `console.*`, Nest's `Logger` and the application's own LoggerService |
| [Configuration](https://junjuny0227.github.io/nest-ultrafast/features.html#configuration) | `@nestjs/config` with `.env` files, `registerAs()`, `process.env.NAME` |
| [Standard library](https://junjuny0227.github.io/nest-ultrafast/features.html#standard-library) | string, number and `Math` methods, `Date`, `Map`/`Set`, array methods, `Object.*`, `JSON`, `crypto` hashes, `Buffer`, `node:path`, `URL` |
| [Databases](https://junjuny0227.github.io/nest-ultrafast/features.html#databases) | Postgres through TypeORM (0.3.x, 1.x) and Prisma 7.10.1 |
| [Authentication](https://junjuny0227.github.io/nest-ultrafast/features.html#authentication) | `@nestjs/jwt` with HMAC secrets, `@nestjs/passport` with passport-jwt and passport-local |
| [File uploads](https://junjuny0227.github.io/nest-ultrafast/features.html#file-uploads) | multer's interceptors and memory storage, `ParseFilePipe`; since 0.11.0, `FileTypeValidator` from the file's bytes |
| [OpenAPI](https://junjuny0227.github.io/nest-ultrafast/features.html#swagger) | `@nestjs/swagger` decorators, `SwaggerModule.setup()` computed at build |
| [Scheduled jobs and rate limiting](https://junjuny0227.github.io/nest-ultrafast/features.html#scheduling-and-rate-limiting) | since 0.12.0 (M17): `@Cron()` with time zones and DST, `@Interval()`, `@Timeout()`, `SchedulerRegistry`; since 0.14.0 (M17b) jobs made at run time (`new CronJob()`, `CronJob.from()`, `CronTime`, `addCronJob()`/`addInterval()`/`addTimeout()`, `nextDate()`'s `DateTime`) and `@Cron()` arguments from `process.env`; `ThrottlerGuard`, named throttlers, `@Throttle()`, the 429 with its headers |
| [Packages and versions](https://junjuny0227.github.io/nest-ultrafast/features.html#packages-and-versions) | one module per package, `nest new`'s `@nestjs/observe`, the version floors; since 0.13.0 (M18), Nest core from 12.0.0, each release's differences reproduced or refused |

Every feature with its limits: [Supported features](https://junjuny0227.github.io/nest-ultrafast/features.html), also
[release by release](https://junjuny0227.github.io/nest-ultrafast/features.html#milestone-by-milestone).

### Supported packages

| Package | Accepted versions |
| --- | --- |
| [`@nestjs/serve-static`](https://junjuny0227.github.io/nest-ultrafast/packages.html#nestjs-serve-static) | `>=12.1.1 <13.0.0` |
| [`@nestjs/cache-manager`](https://junjuny0227.github.io/nest-ultrafast/packages.html#nestjs-cache-manager) | `>=12.0.5 <13.0.0` |
| [`@nestjs/event-emitter`](https://junjuny0227.github.io/nest-ultrafast/packages.html#nestjs-event-emitter) | `>=12.0.3 <13.0.0` |
| [`@nestjs/config`](https://junjuny0227.github.io/nest-ultrafast/packages.html#nestjs-config) | `>=12.1.1 <13.0.0` |
| [`@nestjs/swagger`](https://junjuny0227.github.io/nest-ultrafast/packages.html#nestjs-swagger) | `>=12.1.2 <13.0.0` |
| [`@nestjs/jwt`](https://junjuny0227.github.io/nest-ultrafast/packages.html#nestjs-jwt) | `>=12.0.5 <13.0.0` |
| [`@nestjs/passport`](https://junjuny0227.github.io/nest-ultrafast/packages.html#nestjs-passport) | `>=12.0.2 <13.0.0` (passport-jwt, passport-local) |
| [`@nestjs/typeorm`](https://junjuny0227.github.io/nest-ultrafast/packages.html#nestjs-typeorm) | `>=12.0.3 <13.0.0` (typeorm `>=0.3.31 <0.4.0` or `>=1.1.3 <2.0.0`) |
| [`@prisma/client`](https://junjuny0227.github.io/nest-ultrafast/packages.html#prisma-client) | `7.10.1` exactly, with `prisma` and `@prisma/adapter-pg` |
| [`@nestjs/observe`](https://junjuny0227.github.io/nest-ultrafast/packages.html#nestjs-observe) | `>=0.3.30 <0.4.0`, unconnected only |
| [multer](https://junjuny0227.github.io/nest-ultrafast/packages.html#multer) via `@nestjs/platform-express` | `>=12.5.0 <13.0.0` (multer `>=2.5.0 <3.0.0`; since 0.11.0, file-type 22.3.0 exactly; refused below 12.5.0 since M18) |
| [`helmet`](https://junjuny0227.github.io/nest-ultrafast/packages.html#helmet) | `>=8.0.0 <9.0.0` |
| [`cookie-parser`](https://junjuny0227.github.io/nest-ultrafast/packages.html#cookie-parser) | `>=1.4.7 <2.0.0` |
| [`@nestjs/schedule`](https://junjuny0227.github.io/nest-ultrafast/packages.html#nestjs-schedule) | `>=12.0.0 <13.0.0` (cron 4.4.0 exactly; M17, since 0.12.0; since M17b also 4.4.1 or 4.4.2) |
| [`cron`](https://junjuny0227.github.io/nest-ultrafast/packages.html#cron), imported by the app | `4.4.0`, `4.4.1` or `4.4.2` exactly (the `DateTime`s it returns, not luxon itself; since 0.14.0, M17b) |
| [`@nestjs/throttler`](https://junjuny0227.github.io/nest-ultrafast/packages.html#nestjs-throttler) | `>=6.6.0 <7.0.0` (in-memory storage; M17, since 0.12.0) |
| [`zod`, `valibot`](https://junjuny0227.github.io/nest-ultrafast/packages.html#zod-and-valibot) | `>=4.6.7 <5.0.0`, `>=1.5.0 <2.0.0` (M21, since 0.17.0) |
| [`hbs`](https://junjuny0227.github.io/nest-ultrafast/packages.html#hbs) | `>=4.1.1 <5.0.0` with handlebars `>=4.7.6 <5.0.0` (M22, since 0.17.0) |
| [`@nestjs/platform-fastify`](https://junjuny0227.github.io/nest-ultrafast/packages.html#nestjs-platform-fastify) | `>=12.6.2 <13.0.0` with fastify `>=5.12.8 <6.0.0` (M23, since 0.18.0) |
| [`@nestjs/websockets`](https://junjuny0227.github.io/nest-ultrafast/packages.html#gateways) with `@nestjs/platform-socket.io` or `@nestjs/platform-ws` | `>=12.5.0 <13.0.0` (socket.io `>=4.8.4 <4.9.0`, ws `>=8.22.1 <9.0.0`; M24, on `main`) |

Each package and Nest core (`>=12.0.0 <13.0.0`, with express `>=5.2.1 <6.0.0`) accept the
version they were difftested against up to the next major (0.x: the next minor); mime-types,
mime-db, file-type, cron and Prisma stay exact. A daily drift workflow difftests the newest
version of every range, and the oldest of Nest core, express, swagger, schedule and throttler. Every other package fails the build (`NU0005`, or `NU0010` for
an unsupported version or option): [Packages](https://junjuny0227.github.io/nest-ultrafast/packages.html),
[version policy](https://junjuny0227.github.io/nest-ultrafast/packages.html#version-policy).

### Known differences

- Some requests the build cannot see need parsing that is not implemented yet (urlencoded
  bracket keys, compressed request bodies, UTF-16/32 JSON), and a view can change after the
  build to a template outside the subset: the binary answers with a logged 500 instead of
  guessing, so the difference is never silent.
- Interleaving of pipelined requests and provider creation order inside a module are not
  reproduced; `ValidationPipe`, `ClassSerializerInterceptor` and serve-static are
  reimplementations, not the packages themselves.
- Nest's logger lines go to stderr in the binary's own form, Nest's startup log is not
  written, and printed errors have no V8 stack frames.
- `Date` local time is reproduced only when the zone Node would use is UTC.
- A database that cannot be reached at startup ends the start at once, without retries.
- Request-target bytes Node accepts and hyper refuses (a raw `<`, `>`, a backtick in the
  path, a `"` in the query) get an empty `400`, and `//` inside a route path is collapsed.
- Releases 0.1.0 to 0.18.0 give some custom pipes a wrong `metatype`; fixed on `main`.
  [Which pipes, and what to do without upgrading](https://junjuny0227.github.io/nest-ultrafast/compatibility.html#pipe-metatype).
- The error lines and missed-deadline warnings of scheduled jobs and timers differ in form.

Every one, by release: [Known differences](https://junjuny0227.github.io/nest-ultrafast/compatibility.html).

### Differential test

**103** apps written for it (the default `nest new` app and official samples among them) run
against NestJS 12.6.3 on Express 5.3.0 or Fastify 5.12.8 and match on **6625/6625** cases (the database
apps also on every statement and the tables afterwards), **116/116** startup scenarios,
**16/16** wiring errors, **5/5** shutdown scenarios, **6/6** Observe log checks, **15/15** application
`Logger` runs, **9/9** scheduler and timer scenarios, **1,229** rows over raw connections, and for gateways
**429** rows on ws and **182** on Socket.IO, in engine mode and with
`--native`, at `1c5f27a` (M24, on `main`; macOS arm64, Node.js 26.15.0); `cargo test --workspace` runs **731** tests. CI runs all of it on every push, plus an npm install
without Rust (Linux, macOS), the Docker example, a fresh `nest new` app daily, and a daily
drift workflow with its `floor` job at the oldest Nest core, express, swagger, schedule and throttler:
[Verification](https://junjuny0227.github.io/nest-ultrafast/verification.html).

## Roadmap

| Milestone | Release | What it added |
| --- | --- | --- |
| M0 to M8 | 0.1.0 (2026-12-14) | the application shape, request input, DI, async code, pipes, guards and interceptors, custom providers, the first official packages, engine mode (the default since M7) and npm distribution |
| M9 | 0.2.0, 0.2.1, 0.3.0 | the `nest new` app with `@nestjs/observe`, `@nestjs/config`, the version policy, the real-app corpus, `check --json` and the `main.ts` forms real apps use |
| M10 | 0.4.0 | what the real apps write most: custom parameter decorators, everyday syntax, classes, `try`/`catch`, `@Req()`/`@Res()`, swagger decorators |
| M11 | 0.5.0 | authentication: `@nestjs/jwt`, `@nestjs/passport`, caught errors |
| M12 | 0.6.0 | the JavaScript standard library, exactly like Node 26 or refused |
| M13, M14 | 0.7.0, 0.8.0 | Postgres through TypeORM, then Prisma 7.10.1 |
| M15 | 0.9.0 | the bootstrap as application code, Express settings, the app's own logger, middleware with helmet and cookie-parser |
| M16 | 0.10.0 | the Nest layer of e-invoice-eu: `SwaggerModule.setup()` at build, floors 12.5.0 and swagger 12.1.2, ExceptionsZone, file uploads through multer |
| M16b | 0.11.0 | file-type 22.3.0 ported, so `FileTypeValidator` reads the file's bytes |
| M17 | 0.12.0 | `@nestjs/schedule` (cron and its time zones ported) and `@nestjs/throttler`, floors 12.0.0 and 6.6.0, sample `27-scheduling` |
| M18 | 0.13.0 | Nest core from 12.0.0: each release's differences (R1 to R13) reproduced like the installed release, file uploads below 12.5.0 and two other forms refused, the drift `floor` job at 12.0.1 |
| M17b | 0.14.0 | jobs made at run time (the app's own `cron` 4.4.0, 4.4.1 or 4.4.2, `addCronJob()`, luxon `DateTime` values), `@Cron()` arguments from `process.env`, Node's timer globals with closures and `Timeout` values |
| Load-time code | 0.15.0 | the code Node runs when a file loads that the binary did not run, refused with located diagnostics: dotenv and its relatives outside `ConfigModule.forRoot()` (`NU0006`), top-level statements of files other than the entry file, module values and static fields and blocks computed only for their effect, the application's decorators with an effect or whose result replaces the target (`NU0004`), by a default-deny check |
| M19 | 0.16.0 | standalone application contexts: `NestFactory.createApplicationContext()`, `get()`, `select()`, `resolve()`, `close()`, the lifecycle hooks; sample `18-context` |
| M20 | 0.16.0 | server-sent events: `@Sse()` with RxJS `interval`, `timer`, `of`, `from`, `EMPTY`, `map`, `filter`, `take`, `tap`, Nest's event stream at every 12.x release; `forceCloseConnections: true`, `fs.readFileSync()`, `__dirname` and `import.meta.url`; sample `28-sse` |
| M21 | 0.17.0 | Standard Schema: `StandardSchemaValidationPipe` and `StandardSchemaSerializerInterceptor` with zod 4 (`z.object/string/number/boolean/array/enum/literal`, `.int()`, `.min()`, `.max()`, `.optional()`, `.nullable()`) and valibot 1 (`v.object/string/number`, `v.pipe()` with `v.transform()`), read at build time, Nest's 400 and 500 at every 12.x release; samples `35-zod-validation`, `36-valibot-serializer` |
| M22 | 0.17.0 | server-side views: `app.setBaseViewsDir()`, `app.setViewEngine('hbs')`, `@Render()`, Express's view lookup, hbs's layouts and a closed subset of Handlebars (`{{path}}`, `{{{path}}}`, `{{#if}}`, `{{#unless}}`, `{{#each}}`, `{{else}}`, `~`); sample `15-mvc` |
| M23 | 0.18.0 | Nest on the Fastify adapter (from Nest 12.6.2), its static files and Handlebars views; connections and bodies of the HTTP server as Node handles them, on both adapters; `main.ts` without a bootstrap function; samples `10-fastify`, `17-mvc-fastify` |
| M24 | on `main`, not released | WebSocket gateways on Express, on Socket.IO (Nest's default) and on ws, from Nest 12.5.0; samples `02-gateways`, `16-gateways-ws` |

Next, in the owner's order: real applications that build unchanged (0 of 42 so far) and the 39
official samples (21 pass `check` on `main`, 19 with 0.18.0). M17c, fire-and-forget promises (`void p`), is a candidate;
the engine-js spike came out no-go
([docs/design/engine-js-spike.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/design/engine-js-spike.md)).
What is open and why: [Roadmap](https://junjuny0227.github.io/nest-ultrafast/roadmap.html).

## Documentation

- **User guide**, the site ([English](https://junjuny0227.github.io/nest-ultrafast/), [한국어](https://junjuny0227.github.io/nest-ultrafast/ko/)):
  [Getting started](https://junjuny0227.github.io/nest-ultrafast/getting-started.html), [Deployment](https://junjuny0227.github.io/nest-ultrafast/deployment.html),
  [Supported features](https://junjuny0227.github.io/nest-ultrafast/features.html), [Packages](https://junjuny0227.github.io/nest-ultrafast/packages.html),
  [Known differences](https://junjuny0227.github.io/nest-ultrafast/compatibility.html), [Diagnostics](https://junjuny0227.github.io/nest-ultrafast/diagnostics.html),
  [How it works](https://junjuny0227.github.io/nest-ultrafast/how-it-works.html), [Verification](https://junjuny0227.github.io/nest-ultrafast/verification.html),
  [Benchmarks](https://junjuny0227.github.io/nest-ultrafast/benchmarks.html), [Roadmap](https://junjuny0227.github.io/nest-ultrafast/roadmap.html), [Contributing](https://junjuny0227.github.io/nest-ultrafast/contributing.html)
- **Contributor docs** of the current state, with the design and why it is built this way:
  [architecture](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/architecture.md), [diagnostics](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/diagnostics.md),
  [difftest](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/difftest.md), [releasing](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/releasing.md), [benchmarks](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/benchmarks.md),
  [JS-interop spike](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/design/js-interop-spike.md), and
  [history](https://github.com/junjuny0227/nest-ultrafast/tree/main/docs/history) (milestone narratives, superseded measurements)
- **READMEs**: [sample corpus](https://github.com/junjuny0227/nest-ultrafast/blob/main/corpus/README.md), [real-app corpus](https://github.com/junjuny0227/nest-ultrafast/blob/main/corpus/real/README.md),
  [benchmark](https://github.com/junjuny0227/nest-ultrafast/blob/main/bench/README.md), [Docker example](https://github.com/junjuny0227/nest-ultrafast/blob/main/examples/docker/README.md), [compat plan](https://github.com/junjuny0227/nest-ultrafast/blob/main/compat/README.md)

## FAQ

**Can I run my existing `dist/main.js` with it?** No. It is not a JavaScript engine: it lowers
the TypeScript it understands to a program of its own ([JS-interop spike](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/design/js-interop-spike.md)).

**Which versions?** NestJS `>=12.0.0 <13.0.0` on Express 5 (since 0.18.0 also `>=12.6.2` on Fastify 5), TypeScript 6.0.3; tested against
NestJS 12.6.3 and every 12.x release that changed what the subset does
([what it is compared against](https://junjuny0227.github.io/nest-ultrafast/compatibility.html#what-the-behavior-is-compared-against)). CI runs on Node.js 22.24.0.

**Do I need Rust?** No. Only `--native` builds need cargo, and a checkout.

**Does it run on Windows?** Not yet: the runtime does not handle shutdown signals there. Use
WSL2, where the Linux packages work, or Docker.

**Is it faster?** On the benchmark above, the default build is ready about 13 times sooner
and uses about 4.7 times less memory idle than Nest on Node; throughput, bounded by the
database, is 0.85 to 1.54 times Node's.

**What is the license?** Apache License 2.0. Full answers to all of these:
[FAQ](https://junjuny0227.github.io/nest-ultrafast/index.html#faq).

## Contributing

The most useful contributions close a gap the corpus or a diagnostic shows. Every behaviour
change comes with difftest cases that compare it with real Nest
([adding cases](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/difftest.md#adding-cases)), checked in engine mode and with `--native`;
a corpus run's `corpus/results.json` is committed only with the change that moved it, and
releases are tagged by the maintainer. Building from source, the checks, adding an app or a
package: [Contributing](https://junjuny0227.github.io/nest-ultrafast/contributing.html).

## License

Licensed under the [Apache License, Version 2.0](https://github.com/junjuny0227/nest-ultrafast/blob/main/LICENSE).

## Trademarks

NestJS and the NestJS logo belong to their owners. NestJS is created by Kamil Mysliwiec
and released under the MIT License (Copyright (c) 2017-present Kamil Mysliwiec); the
logo is the one published at [nestjs.com](https://nestjs.com/). Rust and the Rust logo are
trademarks of the Rust Foundation. This project is not affiliated with or endorsed by
either.

The project mark combines the NestJS cat with the Rust gear from
[rust-lang/rust-artwork](https://github.com/rust-lang/rust-artwork), © the Rust Foundation,
used under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) and modified (combined
with the NestJS cat into one mark).
