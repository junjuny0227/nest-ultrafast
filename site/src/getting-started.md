---
title: Getting started
description: Install nest-ultrafast as a devDependency of a NestJS application, check it, build it into a single executable and run it; or build the CLI from a checkout.
---

# Getting started

nest-ultrafast is a devDependency of your NestJS application. Its CLI, `nest-ultrafast`, runs the TypeScript frontend with Node.js and lowers the result once to a program of its own. By default it attaches that program to a prebuilt **engine**, installed by npm for your machine, with no Rust compiler involved; `--native` prints it as Rust and builds it with cargo instead, from a checkout of the repository.

## Prerequisites

- **Node.js 22** or newer (the `engines` minimum).
- **macOS or Linux**, on arm64 or x64; on Linux, glibc or musl ([Platforms](./deployment#platforms)). Windows is not supported yet: use WSL2 or Docker.
- A NestJS 12 application whose dependencies are installed: the frontend type-checks the program the way `nest build` does. Since 0.2.1, `@nestjs/*` must be 12.6.2 or a later 12.x (since 0.10.0, 12.5.0 or later; `@nestjs/swagger` 12.1.2 or later; since 0.13.0 (M18), any 12.x from 12.0.0, with file uploads from 12.5.0) ([versions](./compatibility#what-the-behavior-is-compared-against)); a fresh `nest new` installed 12.6.3 on 2026-12-14. To scaffold one with `nest new`, use npm 11 (Node.js 24 has it): on CI, the npm 10 of Node.js 22 failed to install today's scaffold.
- No Rust. Only `--native` builds need a Rust toolchain, and a checkout.

## Installation

```bash
npm i -D nest-ultrafast
```

The current release is 0.19.0; the first, 0.1.0, was published on npm on 2026-12-14. Since 0.2.0 the default `nest new` app and `@nestjs/config` (M9) are supported, and 0.3.0 adds `check --json`, tsconfigs written for TypeScript 5, the project layout read the way `nest build` reads it and the `main.ts` forms real apps use. 0.4.0 adds M10: the core blockers of the real apps that reach their modules, and `@nestjs/swagger`'s decorators. 0.5.0 adds M11: authentication with `@nestjs/jwt` and `@nestjs/passport`, and caught errors. 0.6.0 adds M12: the JavaScript standard library, run exactly like Node 26 or refused. 0.7.0 adds M13: Postgres through `@nestjs/typeorm` (entities, repositories, query builders and migrations at startup, typeorm 0.3.x and 1.x) on a Postgres client in the binary that behaves like node-pg, run exactly like Nest on Node or refused. 0.8.0 adds M14: Prisma 7.10.1 on Postgres through `@prisma/adapter-pg` (reads with relations and aggregates, writes and nested writes, raw SQL, `PrismaClientKnownRequestError` and interactive transactions), each query compiled by Prisma's own query compiler linked into the binary, run exactly like Nest on Node or refused. 0.9.0 adds M15: the bootstrap in `main.ts` read as application code (`app` a value that helpers take and return), Express settings, body parsers, `rawBody` and static files, the application's own LoggerService, and middleware mounted with `app.use()`, helmet 8 and cookie-parser 1.4 among it, run exactly like Nest on Node or refused. 0.10.0 adds M16, e-invoice-eu's Nest layer: Nest core from 12.5.0, `SwaggerModule.setup()` computed at build time, Nest's ExceptionsZone for a start that fails, and file uploads through multer ([roadmap](./roadmap#m16)). 0.11.0 adds M16b: `FileTypeValidator` reading the file's bytes, exactly like Nest on Node, through a Rust port of file-type 22.3.0 with its ZIP reader, accepted at exactly that version, so the official sample `29-file-upload` builds unchanged ([roadmap](./roadmap#m16b)). 0.11.1 adds a prefilled issue link to each unsupported diagnostic of a failing `check` or `build` ([reporting](./diagnostics#reporting-a-diagnostic)). 0.12.0 adds M17: `@nestjs/schedule` (jobs declared with `@Cron()`, `@Interval()` and `@Timeout()`, time zones included) and `@nestjs/throttler` (`ThrottlerGuard` with the in-memory storage), exactly like Nest on Node or refused, so the official sample `27-scheduling` builds unchanged ([roadmap](./roadmap#m17)). 0.13.0 adds M18: Nest core accepted from 12.0.0, each release's differences answered as the installed release answers them or refused naming both releases, and file uploads below 12.5.0 refused ([roadmap](./roadmap#m18)). 0.14.0 adds M17b: `@nestjs/schedule`'s jobs made at run time (`new CronJob()`, `CronJob.from()`, `SchedulerRegistry`'s `addCronJob()`, `addInterval()` and `addTimeout()` with their gets and deletes, `nextDate()`) on the application's own `cron` 4.4.0, 4.4.1 or 4.4.2, and Node's timer globals (`setTimeout()`, `setInterval()`, `clearTimeout()`, `clearInterval()`), exactly like Nest on Node or refused ([roadmap](./roadmap#m17b)). 0.15.0 refuses, with located diagnostics, the code Node runs when a file loads that the binary did not run: dotenv and its relatives outside `ConfigModule.forRoot()` ([`NU0006`](./diagnostics#nu0006)), top-level statements of files other than the entry file, module values and static fields and blocks computed only for their effect, and the application's decorators with an effect or whose result replaces the target ([`NU0004`](./diagnostics#nu0004)), checked by a default-deny rule ([roadmap](./roadmap#load-time-code)). 0.16.0 adds M19, standalone application contexts (`NestFactory.createApplicationContext()` with `get()`, `select()`, `close()` and the lifecycle hooks), so the official sample `18-context` runs like Nest ([roadmap](./roadmap#m19)), and M20, server-sent events (`@Sse()` with a closed subset of RxJS: `interval`, `timer`, `of`, `from` and `EMPTY` through `map`, `filter`, `take` and `tap`), so the official sample `28-sse` streams like Nest ([roadmap](./roadmap#m20)); with it, 14 of the 39 official samples pass `check`. 0.17.0 adds M21, Nest's Standard Schema pipe and serializer (`StandardSchemaValidationPipe` and `StandardSchemaSerializerInterceptor`) with a closed subset of zod 4 and valibot 1, so the official samples `35-zod-validation` and `36-valibot-serializer` answer like Nest ([roadmap](./roadmap#m21)), and M22, server-side views (`app.setViewEngine('hbs')` and `@Render()` with a closed subset of Handlebars), so the official sample `15-mvc` renders like Nest ([roadmap](./roadmap#m22)); with it, 17 of the 39 official samples pass `check`. Versions before 0.17.0 have a security defect in how they read request bodies ([advisory](https://github.com/junjuny0227/nest-ultrafast/security/advisories/GHSA-36jw-g5qj-89v3)): upgrade to 0.17.0 or later, then rebuild and redeploy. 0.17.1 fixes the order of database queries started together with `Promise.all` on one connection, which could give rows each other's ids without an error ([roadmap](./roadmap#m22)); upgrade and rebuild if your application does that. 0.17.2 gives back most of the database throughput that fix cost ([benchmarks](./benchmarks)). 0.18.0 adds M23, Nest on the Fastify adapter, so the official samples `10-fastify` and `17-mvc-fastify` build unchanged (19 of 39 pass `check`), and handles the HTTP server's connections and bodies as Node does, on Express too ([roadmap](./roadmap#m23), with [what changes on Express](./roadmap#m23-express)), so upgrading is recommended: rebuild and redeploy, since the runtime is in the binary. 0.19.0 adds M24, WebSocket gateways on Express, on Socket.IO and on ws, so the official samples `02-gateways` and `16-gateways-ws` build unchanged (21 of 39 pass `check`; [roadmap](./roadmap#m24)), and the `metatype` that releases up to 0.18.0 give some [custom pipes](./compatibility#pipe-metatype) wrongly is fixed: upgrade, then rebuild and redeploy. npm installs `nest-ultrafast` (a small launcher, the TypeScript frontend and the `typescript` 6.0.3 it is tested with) and one `@nest-ultrafast/<platform>` package, the one whose `os`, `cpu` and `libc` match the machine, with the CLI and the prebuilt engine. Then swap the two scripts of the Nest starter's `package.json`, `nest build` and `node dist/main`:

```json [package.json]
{
  "scripts": {
    "build": "nest-ultrafast build",
    "start:prod": "./dist/app"
  }
}
```

## Build an application

The app `nest new` scaffolds builds as it is, `@nestjs/observe` and all. Install nest-ultrafast in it and swap the scripts as [above](#installation):

```bash
npx @nestjs/cli@12 new my-app
cd my-app
npm i -D nest-ultrafast
npm pkg set scripts.build="nest-ultrafast build" scripts.start:prod="./dist/app"
```

```ts [src/main.ts (as nest new writes it)]
import { NestFactory } from '@nestjs/core';
import { AppModule, ObserveInstrument } from './app.module.js';

async function bootstrap() {
  const app = await NestFactory.create(AppModule, {
    instrument: ObserveInstrument,
  });
  await app.listen(process.env.PORT ?? 3000);
}
await bootstrap();
```

On a fresh `nest new my-app` (`@nestjs/cli` 12.0.15, which installed NestJS 12.6.3, `@nestjs/observe` 0.3.30 and TypeScript 6.0.3), with no `cargo` or `rustc` on `PATH` (macOS arm64, Apple M5, 2026-12-14), `check` reports whether it can be built, and the build writes `dist/app`. No cargo runs: `npm run build` took 0.72 s. nest-ultrafast was this repository's `main` at `4c64be3`, packed and installed from a local registry before it was released as 0.2.0.

```bash
$ npx nest-ultrafast check
nest-ultrafast: /path/to/my-app is supported (2 modules, 1 controller, 1 provider, 1 route; packages: @nestjs/observe); `nest-ultrafast build` builds it
$ npm run build
nest-ultrafast: built /path/to/my-app/dist/app (engine /path/to/my-app/node_modules/@nest-ultrafast/darwin-arm64/bin/nest-ultrafast-engine, 2390 bytes of program)
```

`check` builds nothing and needs no engine; see [Check, targets and Docker](./deployment#check-without-building).

## Run the binary

The executable is self-contained, 2,860,192 bytes here: it needs neither Node.js nor `node_modules`. It reads its port the way the app does (`process.env.PORT ?? 3000`):

```bash
$ PORT=3000 npm run start:prod
nest-ultrafast: LOG [ObserveAgentWorker] Observe is installed but not connected yet: appKey and appSecret are still the placeholders from nest new, so no telemetry is sent. Run npx @nestjs/observe link in this project to connect it, or see what this app will look like first: https://www.observe-demo.nestjs.com/dashboard
nest-ultrafast: listening on port 3000
```

```bash
$ curl -i http://localhost:3000/
HTTP/1.1 200 OK
X-Powered-By: Express
Content-Type: text/html; charset=utf-8
Content-Length: 12
Etag: W/"c-Lve95gjOVATpfV8EL5X4nxwjKHE"

Hello World!
```

The headers are Express's (`X-Powered-By`, the weak `ETag`, the content type `res.send` picks; `Date` is left out above). The `ObserveAgentWorker` line is the notice real Nest prints for the same app, written to stderr. [`@nestjs/observe`](./packages#nestjs-observe) runs unconnected only: nest-ultrafast never sends telemetry, so the keys `npx @nestjs/observe link` would write to `.env` (`OBSERVE_APP_KEY`, `OBSERVE_APP_SECRET`) stop the binary at startup with exit status 1, and keys in the source fail the build.

With [`@nestjs/config`](./packages#nestjs-config) added to the same app (`ConfigModule.forRoot({ isGlobal: true })` and a `.env` holding `PORT=3458`), `check` reported `3 modules, 1 controller, 1 provider, 1 route; packages: @nestjs/observe, @nestjs/config`, and the binary and real Nest both listened on port 3458: the binary reads `.env` from its working directory when it starts, as Nest does.

::: tip
`--emit` prints the IR and the lowered program (LIR) instead of building, so you can see what each stage produced; with `--native`, the IR and the generated Rust.
:::

## Your own application

Run the CLI in the directory that holds the application's `tsconfig.json`, or point `--app` at it:

```bash
npx nest-ultrafast check                                  # supported or not, builds nothing
npx nest-ultrafast build                                  # dist/app
npx nest-ultrafast build --emit                           # IR + LIR, no build
npx nest-ultrafast build --target linux-x64-musl          # a Linux binary, from another platform's engine
npx nest-ultrafast build --app path/to/your-app --out path/to/output
```

| Option | Meaning |
| --- | --- |
| `--app <APP>` | Application root, the directory with `tsconfig.json` (default `.`) |
| `--out <OUT>` | Where to put the executable (default `<app>/dist/app`) |
| `--target <PLATFORM>` | Build for another platform with its prebuilt engine ([`--target`](./deployment#build-for-another-platform)); not with `--native` |
| `--emit` | Print the IR and the lowered program (LIR), build nothing; with `--native`, the IR and the generated Rust |
| `--native` | Generate Rust and compile it with cargo instead of attaching the program to the prebuilt engine (needs a Rust toolchain and a [checkout](#from-source)) |
| `--debug` | With `--native`: build the generated crate without `--release` (compiles faster) |
| `--engine` | Deprecated: engine mode is the default. Accepted so existing scripts keep working; cannot be combined with `--native` or `--debug` |

`nest-ultrafast check` takes `--app` and, since 0.3.0, `--json`, which prints the outcome as one JSON document on stdout with the same exit status, for scripts and CI:

```bash
$ ./target/debug/nest-ultrafast check --json --app difftest/apps/bootstrap
{"status":"supported","modules":3,"controllers":8,"providers":3,"routes":26,"packages":[]}
```

An unsupported app gives `"status":"unsupported"`, the stage and every diagnostic with its location; see [machine-readable output](./diagnostics#machine-readable-output). The project is loaded the way `nest build` loads it: `tsconfig.build.json` (else `tsconfig.json`), plus `sourceRoot` and `entryFile` from `nest-cli.json` (defaults `src` and `main`); since 0.3.0, also `tsConfigPath`, solution-style tsconfigs, the entry mapped back from the build output and Nest monorepo projects ([`NU0008`](./diagnostics#nu0008)). It is type-checked with nest-ultrafast's own TypeScript 6.0.3; since 0.3.0, the tsconfig of an app that installs TypeScript 5 is read with TypeScript 5's defaults and rules, so an app whose own `tsc` passes gets past [`NU0000`](./diagnostics#nu0000) (in 0.2.1 it could stop there).

`main.ts` may be written the way real apps write it (since 0.3.0): a bootstrap that is a `const` arrow function or imported, `bootstrap().catch()` ending in `process.exit()`, `const`s of literals and `process.env`, the port and host from `process.env` or `ConfigService`, `app.get()`, Nest's `Logger`, `useLogger()` and `app.enableCors()`. Since 0.18.0 (M23), also without a function: `const app = await NestFactory.create(AppModule)` at the top level of the file. The full list, and what is still diagnosed, is under [`NU0006`](./diagnostics#nu0006).

An installed CLI finds the frontend in the `nest-ultrafast` package and the engine next to itself in `@nest-ultrafast/<platform>`; both must be the same version. A CLI built in a checkout finds `frontend/index.mjs`, the engine `target/release/nest-ultrafast-engine` and, for `--native`, `crates/nest-ultrafast-runtime` in that checkout. `NEST_ULTRAFAST_FRONTEND`, `NEST_ULTRAFAST_ENGINE` and `NEST_ULTRAFAST_RUNTIME` point elsewhere. `--target` from a checkout takes `target/<rust triple>/release/nest-ultrafast-engine`, what `cargo build --release -p nest-ultrafast-engine --target <triple>` writes. A missing engine, an engine of another LIR version or a file that is not an engine fails the build with a message that says which and how to fix it; there is no silent fallback to cargo.

## For Nest developers {#for-nest-developers}

**What the build reads.** The same project `nest build` reads, chosen as [above](#your-own-application) ([`NU0008`](./diagnostics#nu0008)), and the entry `nest start` would run. It runs a full type check first; a program `tsc` rejects is `NU0000`. Decorators and `NestFactory` are recognized by where their symbol is declared, not by name, so `import { Get as Read }` works and a local function called `Get` is not mistaken for Nest's.

**What stays the same.** Your source files, `package.json` and `tsconfig`. The port comes from the same expression (`app.listen(3000)`, `process.env.PORT ?? 3000` or, since 0.3.0, `app.get(ConfigService).get('PORT')`), and with `@nestjs/config` the binary reads the same `.env` files from its working directory when it starts. Responses carry the headers Express sends (`X-Powered-By: Express`, weak `ETag`, `304`s), or since 0.18.0 (M23) those Fastify sends when the application uses `new FastifyAdapter()`, and errors are Nest's JSON bodies.

**What changes.** The output is `dist/app` instead of `dist/main.js`, and it needs neither Node.js nor `node_modules` to run. Code outside the supported subset is a build error, not a runtime surprise. Nest's startup log is not reproduced (the binary writes `nest-ultrafast: listening on port N` to stderr instead, also with `logger: false`, where Node writes nothing); the Nest logger lines the supported features write, such as an exception's error and `@nestjs/observe`'s notice, and since 0.3.0 the app's own `Logger` lines (since M10 also those of its providers), go to stderr as `nest-ultrafast: LEVEL [Context] message`; the app's `console.*` output is reproduced as on Node.

**When the build fails.** Each diagnostic names the construct and its location. The [diagnostics reference](./diagnostics) lists, per code, what is supported instead. If you think something should translate, open an [issue](https://github.com/junjuny0227/nest-ultrafast/issues) with the diagnostic and a minimal app.

**TypeScript versions** (since 0.3.0). The installed TypeScript decides how the tsconfig is read: 5.x with TypeScript 5's defaults and rules (`strict`, `types`, `esModuleInterop`, module resolution, the inferred `rootDir`, no TypeScript 6 deprecations), 6.x, 7.x or none with TypeScript 6's. What no compiler option turns off, a change in TypeScript's checker between 5 and 6, stays an error, and its help names the installed TypeScript (one app of the real-app corpus, dyrectorio, has one such error). An app on TypeScript 4 gets TypeScript 6's rules: no app of the corpus installs TypeScript 4, there is no TypeScript 4 compiler to prove a table against, and TypeScript 4's default target ES3 cannot be set in TypeScript 6 ([details](./diagnostics#nu0000)).

## The native build

`--native` builds the same application the way every build worked before M7: the lowered program is printed as Rust, written to `<app>/.nest-ultrafast/` (with its own `target/`; `NEST_ULTRAFAST_CARGO_TARGET_DIR` makes every native build share one, as CI does) and compiled by cargo against the runtime crate. It needs a Rust toolchain and the runtime's sources, which the npm package does not ship: from an npm install, `--native` stops and says to build without it, or from a [checkout](#from-source).

```bash
./target/debug/nest-ultrafast build --native --app difftest/apps/hello-world
./target/debug/nest-ultrafast build --native --debug --app difftest/apps/hello-world   # without optimizations
```

The result is the same `<app>/dist/app`, run the same way, and answers the same: all 103 difftest apps match real Nest in both modes (at `1c5f27a`, M24). Both builds come from one lowering, so what the lowering cannot express fails either with [`NU0011`](./diagnostics#nu0011), and one never falls back to the other.

**When to use it.** On the [2026-12-13 benchmark](./benchmarks#history-the-2026-12-13-run-without-a-database) (apps without a database), native binaries were smaller (1.35 to 1.60 MiB against 2.65 to 2.70 MiB), used about half the memory (3.0 to 3.3 MiB idle against 6.5 to 7.1 MiB) and were ready 1.6 to 3.0 ms sooner, and the engine served 0 to 14% fewer requests per second, the most on the route with the most application code per request. The price is a Rust toolchain and a cargo build per app: 7.7 to 9.3 s the first time, 0.9 to 1.6 s after a change, against about half a second for an engine build. An app that calls Prisma also compiles Prisma's query compiler crates: a cold release build of `hello-world`'s generated project took 18 s without them and 65 s with them (Apple M5, other builds running beside it, at `1cd787d`). Since M16b the same holds for file-type's detector (the `file-type` feature, on only for an app whose `FileTypeValidator` reads the file's bytes).

## From source

For contributors and for `--native`. Clone the repository, install the Node side (TypeScript 6.0.3 for the frontend, and NestJS for the test applications), and build the CLI and the engine; this needs **Rust 1.89** or newer (the `rust-version` of the workspace, raised from 1.88 by M14's Prisma query compiler; CI checks it), once:

```bash
git clone https://github.com/junjuny0227/nest-ultrafast.git
cd nest-ultrafast
npm ci                                                    # TypeScript 6.0.3 for the frontend, NestJS for the difftest apps
cargo build --locked -p nest-ultrafast-cli                # ./target/debug/nest-ultrafast
cargo build --release --locked -p nest-ultrafast-engine   # ./target/release/nest-ultrafast-engine
```

```bash
$ ./target/debug/nest-ultrafast --version
nest-ultrafast 0.19.0
```

Building the engine compiles the runtime in release mode, once. Every application is then built by attaching its program to a copy of it:

```bash
$ ./target/debug/nest-ultrafast build --app difftest/apps/hello-world
nest-ultrafast: built /path/to/nest-ultrafast/difftest/apps/hello-world/dist/app (engine /path/to/nest-ultrafast/target/release/nest-ultrafast-engine, 8250 bytes of program)
$ PORT=3000 ./difftest/apps/hello-world/dist/app
nest-ultrafast: listening on port 3000
```

```bash
$ curl localhost:3000/        # Hello World!
$ curl localhost:3000/info    # {"10":"integer keys come first in JavaScript","name":"nest-ultrafast","version":1,"ratio":0.5,"tags":["rust","nest"],"nested":{"ok":true,"nothing":null}}
```

## When the build fails

An application that uses something nest-ultrafast cannot translate does not get a binary, in either mode. The build (and `check`, word for word) prints one rustc-style diagnostic per problem and exits with status 1. These are the first diagnostics of a real run on the test fixture `crates/nest-ultrafast-cli/tests/fixtures/unsupported` (at `4582fe2`, M15):

```txt
error[NU0006]: `app.enableVersioning()`: API versioning (`app.enableVersioning()`) is not supported yet
  --> src/main.ts:6:3
   = help: the application `NestFactory.create()` returns is a value: functions may take it and return it, and its methods `useGlobalPipes/Guards/Interceptors(new X())`, `enableCors(options)` (options computed at startup too), `setGlobalPrefix(prefix)` (known when the application is built), `enableShutdownHooks(signals)`, `get(Token)`, `useLogger(...)`, `flushLogs()`, `listen(port, host, callback)` and `getUrl()` run where the code calls them
error[NU0004]: `this.cats` is an injected provider: only its methods can be called (`this.cats.method()`)
  --> src/cats.controller.ts:10:12
   = help: M2 translates class fields, method calls on `this` and method calls on injected providers
error[NU0002]: wildcards, optional parts and parameters inside a segment are not supported yet
  --> src/cats.controller.ts:13:8
   = help: M1 translates literal segments and whole-segment parameters such as `:id`
```

The frontend keeps going after the first problem, so one run reports as many as it can find. Every code is explained in [Diagnostics](./diagnostics); the [Overview](./overview/controllers) pages list, per Nest building block, what translates and what fails the build.

::: warning
Most messages end in "not supported yet". That marks a gap in the current milestone, not a rejection of the construct. Check the [Roadmap](./roadmap) for what comes next.
:::
