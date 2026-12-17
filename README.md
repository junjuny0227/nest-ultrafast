<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/banner-dark.svg">
    <img src="docs/assets/banner-light.svg" width="760" alt="nest-ultrafast — the NestJS cat with a Rust gear rs badge">
  </picture>
</p>

<p align="center"><b>The goal: turn an unchanged NestJS app into a native Rust binary by swapping one build command.</b></p>

<p align="center">
  <a href="https://github.com/junjuny0227/nest-ultrafast/actions/workflows/ci.yml"><img src="https://github.com/junjuny0227/nest-ultrafast/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI"></a>
  <a href="https://www.npmjs.com/package/nest-ultrafast"><img src="https://img.shields.io/npm/v/nest-ultrafast.svg?logo=npm" alt="npm version"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-Apache--2.0-blue.svg" alt="License: Apache-2.0"></a>
  <a href="https://doc.rust-lang.org/edition-guide/rust-2024/index.html"><img src="https://img.shields.io/badge/Rust-2024%20edition-orange.svg?logo=rust" alt="Rust 2024 edition"></a>
  <img src="https://img.shields.io/badge/status-pre--alpha-red.svg" alt="status: pre-alpha">
  <img src="https://img.shields.io/badge/NestJS-12.6.3%20tested-e0234e.svg?logo=nestjs" alt="NestJS 12.6.3 tested">
  <a href="https://github.com/junjuny0227/nest-ultrafast"><img src="https://img.shields.io/github/stars/junjuny0227/nest-ultrafast?style=social" alt="GitHub stars"></a>
</p>

<p align="center"><b>Documentation:</b> <a href="https://junjuny0227.github.io/nest-ultrafast/">junjuny0227.github.io/nest-ultrafast</a> (English, 한국어)</p>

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
executable to `dist/app`. It is a devDependency of the app: npm installs a prebuilt
engine for the machine, the build attaches the app's program to it, and no Rust
toolchain is involved; `--native` compiles the app with cargo instead, from a checkout.
Version **0.10.0** is on npm (0.1.0, the first, was published 2026-12-14), with prebuilt
packages for macOS and Linux ([Platforms](#platforms)). Since 0.2.0 the default app of
`nest new` (with `@nestjs/observe`) and `@nestjs/config` are supported (M9). Since 0.2.1
every supported package and Nest core accept their tested
version up to the next major instead of one exact version, checked daily against the
newest ones ([version policy](#supported-packages)). 0.3.0 adds
`check --json`, the [real-app corpus](#corpus-real-nestjs-apps-from-github), tsconfigs
written for TypeScript 5 read with TypeScript 5's rules, the tsconfig and entry file chosen
the way `nest build` chooses them, and the `main.ts` forms real apps use (CORS, the port
and host from `ConfigService`, Nest's `Logger`, `bootstrap().catch()`). **0.4.0 (M10)**
translates what the real apps that reach their modules write most:
custom parameter decorators, `ParseUUIDPipe`, `Logger` fields of providers, everyday syntax
(`?.`, destructuring, defaults, loops, `switch`), module-level `const`s, enums and
functions, constructor bodies, getters, static members and inheritance, `try`/`catch`,
`@Req()`/`@Res()`, and the decorators of `@nestjs/swagger`
([what M10 changed](#roadmap)). **0.5.0 (M11)** adds authentication:
`@nestjs/jwt` with HMAC secrets, `@nestjs/passport` with passport-jwt and passport-local
strategies and the guards that extend `AuthGuard`, factories that call methods of the
class instances they inject (`config.get()`), caught errors read and printed exactly or
refused at run time, and the `@nestjs/swagger` decorator arguments M10 rejected that only
read literal values ([what M11 changed](#roadmap)). **0.6.0 (M12)**
translates JavaScript standard library calls exactly like Node 26 or refuses them with a
located diagnostic: string, number and `Math` methods, `Date`, `Map`/`Set` and their live
iteration, array methods with callbacks (V8's sort), `Object.*`, `JSON` with replacers and
indents, and Node's `crypto` hashes, `Buffer`, `node:path`, `URL` and `URLSearchParams`
([what M12 changed](#roadmap)). **0.7.0 (M13)** runs Postgres through
TypeORM exactly like Nest on Node (the responses, every statement sent to the server and
the tables it leaves) or refuses the form precisely: `@nestjs/typeorm` with the postgres
driver, entities, repositories with their find and write methods, query builders and
migrations at startup, on a Postgres client in the binary that talks to the server as
node-pg does ([what M13 changed](#roadmap)). **0.8.0 (M14)** runs
Prisma 7.10.1 the same way, or refuses the form precisely: an application class that
extends `PrismaClient` with `@prisma/adapter-pg`, model reads with relations and
aggregates, writes, raw SQL, `PrismaClientKnownRequestError` and interactive
transactions, each query compiled by Prisma's own query compiler, linked into the binary
([what M14 changed](#roadmap)). That raised the Rust version nest-ultrafast builds with
from 1.88 to 1.89. **0.9.0 (M15)** reads the bootstrap in
`main.ts` as application code: the application `NestFactory.create()` returns is a value
that helpers take and return, with branches, `try`, `createApp()`, the listen callback
and CORS options computed at startup; Express settings (`trust proxy`, ...), body
parsers, `rawBody` and static files; the application's own LoggerService; and
application middleware with helmet and cookie-parser, each exactly like Nest on Node or
refused precisely ([what M15 changed](#roadmap)). **0.10.0 (M16)**
builds the Nest layer of e-invoice-eu, the real app closest to building:
`SwaggerModule.setup()` computed when the application is built and served byte for byte
as Nest serves it, Nest core from 12.5.0 and `@nestjs/swagger` from 12.1.2 with the forms
that answer differently before a later fix refused, Nest's ExceptionsZone for a start
that fails, file uploads through multer, and e-invoice-eu's own config, logger and
request forms ([what M16 changed](#roadmap)). On `main`, not released yet, M16b
ports file-type 22.3.0 so that `FileTypeValidator` detects an upload's type from its
bytes as Nest does ([what M16b changed](#roadmap)). If the app uses
something nest-ultrafast cannot translate yet, the build fails. Each problem is an `NUxxxx` diagnostic with its
`file:line:column` ([docs/diagnostics.md](docs/diagnostics.md)); there is never a fallback
to a partial or approximate binary. The idea comes from
[rlaope/spring-ultrafast](https://github.com/rlaope/spring-ultrafast), which does the same
for Spring Boot.

**Status: pre-alpha; not for production use.** Of the **39** sample apps in
[nestjs/nest](https://github.com/nestjs/nest/tree/41d2d064e13c48999ef71f60cbefd6e549b88012/sample),
built unchanged at a pinned commit, **8 build** and **6 match** real Nest on every corpus
case, in engine mode and with `--native` alike
([corpus/README.md](corpus/README.md#current-state-839-build-6-match-in-both-modes)); the
other 31 stop with the same located diagnostics in both modes, none crashes. M9 changed
no corpus status: the one sample that uses `@nestjs/config`, `39-file-storage`, still
needs `@nestjs/storage` and more, and the `nest new` app is not a sample
([what M9 changed](corpus/README.md#what-m9-changed)). With 0.10.0 (M16),
`check` passes for two more samples, `11-swagger` and `19-auth-jwt`, and since M16b (on
`main`, not released yet) for `29-file-upload` too: **11 of 39** at `7394b20` (Node.js
26.15.0); their sources run as difftest apps and match real Nest on every case in both
modes (22/22, 24/24 and 20/20). `corpus/results.json` was not run again for M16 or M16b
and still records 8.

**Real apps do not build yet: 0 of 42.** The
[real-app corpus](corpus/real/README.md) pins 42 NestJS applications from GitHub by
commit: 20 on Nest 12, measured as they are, and 22 on Nest 11, measured with only their
dependency versions bumped to Nest 12 and marked `upgraded`. 41 were measured and all 41
stop at `check` with located diagnostics; one cannot be installed from its repository.
The 0.3.0 round (measured at `1012db9`) moved where they stop: TypeScript errors
(`NU0000`) are no longer the wall (24 apps stopped there before, 13 now, 12 of which fail
their own `tsc` too), no app stops at the project layout (`NU0008`, 3 before), 21 apps
stop at `main.ts` and 7 get past it into their modules (0 before). M10 worked on those 7:
re-measured at `544d7df`, their diagnostics went from **1,992 to 1,095** (−45%), and
still none passes the check; what is left is mostly the JavaScript standard library and
two ORMs ([Corpus: real NestJS apps](#corpus-real-nestjs-apps-from-github)). M11 (0.5.0,
re-measured at `db01ad0`) took the 7 apps from **1,095 to 1,042**, and, with the
`@nestjs/swagger` argument fix, the other 34 from 302 `NU0010` to 39; still 0 of 42 build.
M12 (0.6.0, re-measured at `74bf5e1`) took the 7 apps from **1,042 to 905**: 265
standard library sites cleared, and the bodies they stopped now reach Prisma and TypeORM,
which lead what is left (410 of the 905). M13 (0.7.0, re-measured at `4119e9d`) took
them from **905 to 836**: all 120 TypeORM sites the scope report found went (113 cleared,
7 reported again on the same line, precisely) and 51 surfaced, 46 of them precise TypeORM
refusals; Prisma (285) then led what was left. M14 (0.8.0, re-measured at `57473f4`)
took them from **836 to 762**: canvhq, on Prisma 7.10.1, went from 149 to 82 (84 Prisma
sites cleared against an estimate of 67, 21 surfaced), and openclockwork's Prisma 6.19.3
sites are now precise version refusals (279 to 272), which lead what is left (183 of the
762). M15 (0.9.0, re-measured at `920252b`) worked on `main.ts` itself: **21** of the
41 apps now get past it into their modules (7 before), so their module diagnostics are
counted for the first time (the 40 apps without twenty: 1,211 to 11,300), and the
diagnostics of the bootstrap went from 322 to 296; Swagger setup then led them. M16
(0.10.0, re-measured at `a68bfa5`) took the 40 apps from **11,300 to 11,205**
and the bootstrap's diagnostics from 296 to 262, with Swagger setup gone in 6 apps; still
21 reach their modules, and e-invoice-eu went from **32 to 12**, every one a located
refusal of its library (`@e-invoice-eu/core`, ajv, valibot and js-yaml), none in its Nest
layer.
Behind that, packages dominate: a median of **20** packages per app that nest-ultrafast does
not reproduce (`@nestjs/schedule` in 24 of the 41 apps, `@nestjs/throttler` in 18). The
real-app corpus and `check --json` are new in 0.3.0.

The
[differential test](docs/difftest.md) runs **65** apps written for it, the default
`nest new` app and three official samples among them, against NestJS 12.6.3 on Express
5.3.0 and matches on **4708/4708** cases (the six TypeORM and four Prisma apps also on every statement sent to
Postgres and on the tables' contents afterwards), plus **93/93** `main.ts` startup scenarios (what the bootstrap prints,
its `Logger` lines, how a failed start exits), **16/16** startup wiring errors, **3/3**
shutdown signals, **6/6** checks of `@nestjs/observe`'s log lines and **11/11** runs of the
application's own `Logger` lines, in both build modes:
[engine mode](#getting-started) (the default since M7) and the native build
(`--native`). `cargo test --workspace` runs **458** tests (all at `6102550`, M16b's last
code commit, macOS arm64, Node.js 26.15.0; ten of M16's eleven new apps also under Node.js
22.24.0, CI's, and M16b's `sample-29-file-upload` and `multer` cases again).
CI checks all of it in both modes, and re-runs the 6 matching corpus apps in both modes, on every push; it also
installs the npm packages into a fresh app from a local registry and builds and serves
it with no Rust toolchain, on Linux and macOS, builds the
[Docker example](examples/docker/README.md), and, on every push and daily, scaffolds a
fresh app with the newest `@nestjs/cli` 12.x, builds it in both modes and compares it
with real Nest. A daily drift workflow installs the newest version inside every
supported range and runs the difftest in both modes, and since M16 its `floor` job does
the same at the oldest releases accepted (Nest 12.5.0, `@nestjs/swagger` 12.1.2)
([docs/difftest.md](docs/difftest.md#ci)).

[The benchmark](#benchmark) compares real Nest on Node.js with both builds on three apps
that use PostgreSQL through Prisma and TypeORM, on one machine: the default build's
12.3 MiB binary is ready in 18 to 19 ms instead of 233 to 247 ms and idles at 23 to 28 MiB
instead of 107 to 133 MiB; throughput, bounded by the database on the same machine, is
0.85 to 1.54 times Node's. Method, every number and what they do not show:
[bench/README.md](bench/README.md).

## Contents

- [The one-command swap](#the-one-command-swap)
- [What is this?](#what-is-this)
- [Getting started](#getting-started)
  - [Platforms](#platforms)
  - [Check without building](#check-without-building)
  - [Build for another platform: `--target`](#build-for-another-platform---target)
  - [Docker](#docker)
  - [From source](#from-source)
- [Looks like Nest](#looks-like-nest)
- [How it works](#how-it-works)
- [Why Rust?](#why-rust)
- [Benchmark](#benchmark)
- [Module map](#module-map)
- [Compatibility](#compatibility)
- [Roadmap](#roadmap)
- [For Nest developers](#for-nest-developers)
- [Documentation](#documentation)
- [FAQ](#faq)
- [Contributing](#contributing)
- [License](#license)
- [Trademarks](#trademarks)

## What is this?

A NestJS app is TypeScript that Nest wires together at startup: it scans the modules,
reads decorator metadata, resolves providers by constructor type, builds the route table
on Express, and then runs handler code on V8. nest-ultrafast does that wiring at **build
time** and emits a Rust program that does the rest:

- A **frontend** (Node.js, the TypeScript 6.0.3 compiler API) loads the app the way
  `nest build` does, type-checks it, and records what it finds (modules, providers,
  controllers, routes, parameters, guards, pipes, interceptors, DTO rules, and method
  bodies in a defined JavaScript subset) as a versioned JSON IR. Anything outside what is
  supported becomes a located `NUxxxx` diagnostic.
- A **translator** applies Nest's semantics to the IR (path joining, status codes, route
  order, the DI graph, checked with the same container the binary uses) once, by
  lowering it to a program of its own (LIR). By default (engine mode) the build attaches
  that program to a prebuilt engine, the runtime plus a bytecode VM, with no Rust
  compiler; `--native` prints it as one Rust source file for cargo.
- A **runtime** that the engine contains (and a `--native` build links) reproduces what
  the app observes on Node:
  Express 5 routing, body parsing and `res.send`, Nest's exception filter, pipes, guards,
  interceptors and DI container, and JavaScript values, promises, microtasks, timers and
  `console.log` with JavaScript's own semantics.

The reference for "correct" is real NestJS, never a reading of its docs. Every supported
feature is checked by sending the same requests to the app on Node and to the binary and
comparing status, headers and body byte for byte ([docs/difftest.md](docs/difftest.md)).
The [corpus](corpus/README.md) measures the same thing on nestjs/nest's own sample apps,
and the [real-app corpus](corpus/real/README.md) measures how far 42 real applications
from GitHub get today and what stops them.

## Getting started

Requirements: Node.js 22 or newer, macOS or Linux ([Platforms](#platforms)), and the
app's own dependencies installed (the frontend type-checks against them). No Rust.
A new app works as `nest new` writes it (scaffold it with npm 11, as Node.js 24 has: on
CI, the npm 10 of Node.js 22 failed to install today's scaffold):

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

(`Date` left out.) The `ObserveAgentWorker` line is the notice real Nest prints for the
same app; the binary writes it to stderr. `@nestjs/observe` is supported **unconnected
only**: nest-ultrafast never sends telemetry, so keys in the source fail the build and
keys in the environment (`OBSERVE_APP_KEY`, what `npx @nestjs/observe link` writes to
`.env`) stop the binary at startup, exit status 1
([Supported packages](#supported-packages)). Adding `@nestjs/config` 12.1.1 to the same
app (`ConfigModule.forRoot({ isGlobal: true })` and a `.env` with `PORT=3458`), `check`
reported `3 modules, ...; packages: @nestjs/observe, @nestjs/config`, and the binary and
real Nest both listened on 3458: the binary reads `.env` from its working directory when
it starts, as Nest does.

The build lowers the app's TypeScript to a program (LIR) and attaches it to a copy of the
engine, the runtime plus a bytecode VM: no cargo runs, and the build takes about as long
as the TypeScript frontend (0.72 s for `npm run build` above; 0.51 to 0.57 s for the four
apps of the [2026-12-13 benchmark](bench/README.md#earlier-run-the-http-suite-2026-12-13);
0.64 to 0.75 s for the three database apps of [the current one](#benchmark)). The output, here a
2,860,192-byte `dist/app`, needs neither Node.js nor `node_modules`.

| `nest-ultrafast build` option | Meaning |
|---|---|
| `--app <APP>` | Application root, the directory with `tsconfig.json` (default `.`) |
| `--out <OUT>` | Where to put the executable (default `<app>/dist/app`) |
| `--target <PLATFORM>` | Build for another platform, with that platform's prebuilt engine ([`--target`](#build-for-another-platform---target)); not with `--native` |
| `--emit` | Print the IR and the lowered program (LIR), build nothing; with `--native`, the IR and the generated Rust |
| `--native` | Generate Rust and compile it with cargo instead of attaching the program to the prebuilt engine (needs a Rust toolchain and a [checkout](#from-source): the npm package does not ship the runtime's sources) |
| `--debug` | With `--native`: build the generated crate without `--release` (compiles faster) |
| `--engine` | Deprecated: engine mode is the default. Accepted so existing scripts keep working; cannot be combined with `--native` or `--debug` |

`nest-ultrafast check [--app <APP>] [--json]` takes `--app` and `--json` (since
0.3.0; [below](#check-without-building)). `nest-ultrafast --version` prints the
version.

### Platforms

| Platform | npm package | Release build |
|---|---|---|
| macOS arm64 | `@nest-ultrafast/darwin-arm64` | on a macOS arm64 runner, signed ad hoc |
| macOS x64 | `@nest-ultrafast/darwin-x64` | on a macOS Intel runner, signed ad hoc |
| Linux x64, glibc | `@nest-ultrafast/linux-x64-gnu` | on Ubuntu 22.04, so glibc 2.35 or newer is enough |
| Linux arm64, glibc | `@nest-ultrafast/linux-arm64-gnu` | on Ubuntu 22.04 (arm64), likewise |
| Linux x64, musl | `@nest-ultrafast/linux-x64-musl` | static: Alpine, distroless, `FROM scratch` |
| Linux arm64, musl | `@nest-ultrafast/linux-arm64-musl` | static, likewise |

npm picks the package whose `os`, `cpu` and `libc` match the machine, and the launcher
makes the same choice when it runs. **Windows is not supported in M8**: the runtime does
not handle shutdown signals there yet, so `enableShutdownHooks()` would silently never
run the hooks. On Windows the launcher stops with that reason and points to WSL2 (where
the Linux packages work) or Docker. Installing with `--omit=optional`, or copying a
`node_modules` from another platform, leaves out the platform package; the launcher then
names the missing package and exits 2. The design is in
[docs/architecture.md](docs/architecture.md#distribution).

### Check without building

`nest-ultrafast check` runs everything `build` runs before it writes anything (the
frontend's type check and diagnostics, the DI wiring check, the lowering and the Rust
`--native` would print) and stops there: no engine, no cargo, nothing written. Exit
status 0 means `build` will succeed and prints a summary; 1 means it will not, with the
same located diagnostics a build prints, word for word; 2 is a usage or environment
error (no application at `--app`, no Node.js, no frontend). It fits a CI step or a
pre-commit hook:

```text
$ ./target/debug/nest-ultrafast check --app crates/nest-ultrafast-cli/tests/fixtures/unsupported
error[NU0006]: `app.enableVersioning()`: API versioning (`app.enableVersioning()`) is not supported yet
  --> src/main.ts:6:3
...
error: could not translate .../crates/nest-ultrafast-cli/tests/fixtures/unsupported (9 errors)
```

**`check --json`** (since 0.3.0) prints the same
outcome as one JSON document on stdout instead of text on stderr, with the same exit
status and nothing on stderr, for scripts and CI tools. A supported app gives the counts
and the supported packages it uses; an unsupported one gives the stage that reported it
(`frontend`, `wiring` or `lowering`) and every diagnostic with `code`, `message`, `file`,
`line`, `column`, and `help` when there is one; a usage or environment problem gives
`"status":"error"` and the message. Run on this checkout (`./target/debug/nest-ultrafast`
at `4582fe2`, M15, macOS arm64, 2026-12-17):

```text
$ ./target/debug/nest-ultrafast check --json --app difftest/apps/bootstrap        # exit 0
{"status":"supported","modules":3,"controllers":8,"providers":3,"routes":26,"packages":[]}
$ ./target/debug/nest-ultrafast check --json --app difftest/apps/nest-new         # exit 0
{"status":"supported","modules":2,"controllers":1,"providers":1,"routes":1,"packages":["@nestjs/observe"]}
$ ./target/debug/nest-ultrafast check --json --app crates/nest-ultrafast-cli/tests/fixtures/unsupported   # exit 1
{"status":"unsupported","stage":"frontend","diagnostics":[{"code":"NU0006","message":"`app.enableVersioning()`: API versioning (`app.enableVersioning()`) is not supported yet","file":"src/main.ts","line":6,"column":3,"help":"the application `NestFactory.create()` returns is a value: ..."},{"code":"NU0004","message":"`this.cats` is an injected provider: only its methods can be called (`this.cats.method()`)","file":"src/cats.controller.ts","line":10,"column":12,"help":"..."}, ...]}
$ ./target/debug/nest-ultrafast check --json --app /nonexistent-dir                # exit 2
{"status":"error","error":"no application at /nonexistent-dir: No such file or directory (os error 2)"}
```

The unsupported output is one line with all 9 diagnostics; two are shown here, with the
help text cut. The [real-app corpus](corpus/real/README.md) reads this output.

### Build for another platform: `--target`

A build only attaches the program to an engine, so building for another platform needs
that platform's engine and nothing else: no cross compiler, no cargo. A Mac or a glibc
Linux CI runner can make the static Linux binary a minimal container runs:

```sh
npm ci
npm i --no-save --force @nest-ultrafast/linux-x64-musl@0.10.0   # the version of your nest-ultrafast
npx nest-ultrafast build --target linux-x64-musl --out dist/app-linux
```

The engine comes from the `@nest-ultrafast/<platform>` package, which npm installs only
for the machine it runs on. `npm i -D` of another platform's package fails with
`EBADPLATFORM`, and so does adding `--os`/`--cpu`/`--libc` (npm applies those to
optional dependencies only). `npm i -D --force` installs it but saves it, and then every
later `npm install` and `npm ci` fails with `EBADPLATFORM`. `--no-save --force` leaves
`package.json` and the lockfile alone; the next plain `npm install` removes the package
again, so in CI run it after `npm ci`. When the package is missing, the CLI's error
prints this command with the exact version. `NEST_ULTRAFAST_ENGINE` can name an engine
file instead.

- The platforms are the six above; anything else is a usage error that lists them.
- The engine found must be an executable of the target (format, cpu, and glibc or musl),
  or the build stops before writing anything; a musl engine is not taken for a `-gnu`
  target.
- `darwin-*` targets need a macOS host: the output must be signed with `codesign`.
- `--target` with `--native` is refused: the cargo build compiles for this machine only.
- Choose a `-musl` target for distroless static or `scratch` images; a `-gnu` binary
  needs an image with glibc.
- Only npm was tried for the foreign package; pnpm (`supportedArchitectures`) is untested.

### Docker

[`examples/docker`](examples/docker/README.md) builds a Nest app into an image that holds
only the binary: a `node:24-alpine` stage runs `npm ci` and `npx nest-ultrafast build`
(Alpine is musl, so npm picks the static `linux-*-musl` package), and the final stage is
`gcr.io/distroless/static-debian13:nonroot` with `/app` alone, running as `nonroot`. The
`hello-world` image was 10.7 MB, with no Node.js, no shell and no package manager. As
PID 1 the binary handles `SIGTERM` only if the app calls `enableShutdownHooks()`;
otherwise `docker stop` waits for its timeout and kills it (exit 137), so run it with
`docker run --init` (in the test it then stopped in 0.13 s, exit 143).
`Dockerfile.target` is the other way: build with `--target` on the host and copy
`dist/app` into the image. A `package-lock.json` written on macOS (npm 11.20.0) lists
all six platform packages, and `npm ci` from it in `node:24-alpine` and
`node:24-bookworm-slim` (both arm64) installed exactly that image's platform package and
built and served `hello-world` with no cargo.

### From source

For contributors and `--native` builds. Building the CLI and the engine takes
Rust 1.89 or newer (`rust-version` in [Cargo.toml](Cargo.toml); 1.88 until M14), once; building an app
still needs no Rust, only `--native` builds do.

```sh
git clone https://github.com/junjuny0227/nest-ultrafast
cd nest-ultrafast
npm ci                                                    # TypeScript 6.0.3 for the frontend, NestJS for the difftest apps
cargo build --locked -p nest-ultrafast-cli                # ./target/debug/nest-ultrafast
cargo build --release --locked -p nest-ultrafast-engine   # ./target/release/nest-ultrafast-engine, the prebuilt engine
```

Build one of the difftest apps, an unchanged Nest app, and run it:

```sh
./target/debug/nest-ultrafast build --app difftest/apps/hello-world   # writes difftest/apps/hello-world/dist/app
PORT=3000 ./difftest/apps/hello-world/dist/app
curl localhost:3000/        # Hello World!
curl localhost:3000/info    # {"10":"integer keys come first in JavaScript","name":"nest-ultrafast","version":1,"ratio":0.5,"tags":["rust","nest"],"nested":{"ok":true,"nothing":null}}
```

Building the engine compiles the runtime in release mode once and takes a while. A CLI
built in a checkout finds `frontend/index.mjs`, the engine
`target/release/nest-ultrafast-engine` and, for `--native`,
`crates/nest-ultrafast-runtime` in that checkout (an installed one finds them in its npm
packages); set `NEST_ULTRAFAST_FRONTEND`, `NEST_ULTRAFAST_ENGINE` or
`NEST_ULTRAFAST_RUNTIME` to point elsewhere. A missing engine fails the build with a
message that says how to build one (or to use `--native`); there is no silent fallback
to cargo. Your own app works the same way: install its dependencies, then run the CLI
with `--app` pointing at it (or from inside it, without `--app`). `--target` from a
checkout takes `target/<rust triple>/release/nest-ultrafast-engine`, what
`cargo build --release -p nest-ultrafast-engine --target <triple>` writes.

**`--native`** is the cargo build of M0 to M6: the same lowered program printed as Rust
and compiled in `<app>/.nest-ultrafast/` (with its own `target/`) against the runtime
crate. Both builds come from one lowering, so what the lowering cannot express fails
either with `NU0011`, and one never falls back to the other; both match real Nest on the
same cases. Use `--native` when a Rust toolchain is at hand and the last few percent
matter: in the [2026-12-13 benchmark](bench/README.md#earlier-run-the-http-suite-2026-12-13) its binaries were smaller (1.35 to 1.60 MiB against
2.65 to 2.70), used about half the memory (3.0 to 3.3 MiB idle against 6.5 to 7.1) and
were ready 1.6 to 3.0 ms sooner, and the engine served 0 to 14% fewer requests per second
than the native build, the most on the route with the most application code per request.
It costs a cargo build per app: 7.7 to 9.3 s the first time, 0.9 to 1.6 s after a change
([architecture](docs/architecture.md#one-lowering-two-backends)). Since M14 an app that
calls Prisma also compiles Prisma's query compiler crates (the runtime's `prisma` feature,
which the build turns on only for such an app): a cold release build of `hello-world`'s
generated project took 18 s without the feature and 65 s with it (Apple M5, other builds
running beside it, at `1cd787d`). Since M16b the same holds for file-type's detector (the
`file-type` feature, on only for an app whose `FileTypeValidator` reads the file's bytes).

```sh
./target/debug/nest-ultrafast build --native --app difftest/apps/hello-world
```

To check everything the way CI does:

```sh
cargo test --workspace                                 # unit and end-to-end tests (needs npm ci)
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
node difftest/run.mjs                                  # = npm run difftest; all 65 apps against real Nest, engine mode
node difftest/run.mjs --native                         # the same with build --native
node difftest/run.mjs hello-world                      # one app
node difftest/wiring.mjs                               # NU0009 against Nest's startup errors (add --native for the native build)
node difftest/shutdown.mjs                             # enableShutdownHooks() against Nest, Unix (add --native too)
node difftest/observe.mjs                              # @nestjs/observe's log lines against Nest's (add --native too)
node difftest/startup.mjs                              # main.ts startup: stdout, Logger lines, exit status, hosts (add --native too)
node difftest/logs.mjs                                 # the app's Logger lines at startup and per request (add --native too)
node scripts/ci/nest-new.mjs --cli 12 --mode both      # a fresh nest new app: check, build both ways, compare with Nest (network)
node scripts/ci/drift.mjs                              # the newest in-range versions in a scratch copy, both modes (network; ~4.5 min on an M5)
node --test npm/test/launcher.test.mjs                 # = npm run npm:test; the npm launcher's platform choice and errors
npm run corpus                                         # = node corpus/run.mjs: all 39 samples in both modes (network on first run; rewrites corpus/results.json)
node corpus/run.mjs --app 01-cats-app --mode engine    # one app, one mode (engine, native or both)
node --test corpus/real/test.mjs                       # the real-app corpus harness's tests (no network)
node --test difftest/jwt.test.mjs                      # the JWT comparison and its negative controls (9 tests)
node corpus/real/run.mjs                               # the 42 real GitHub apps (network, ~47 GB of disk; rewrites corpus/real/results.json)
node corpus/real/analyze.mjs --write                   # the blocker tables of corpus/real/README.md, from results.json
```

## Looks like Nest

### The cats sample, unchanged

[`sample/01-cats-app`](https://github.com/nestjs/nest/tree/41d2d064e13c48999ef71f60cbefd6e549b88012/sample/01-cats-app)
from nestjs/nest, as it is at the corpus commit. A guard reading metadata through
`Reflector`, the sample's own `ParseIntPipe` class, a global `ValidationPipe` with a
class-validator DTO, and two `APP_INTERCEPTOR`s:

<sub>`sample/01-cats-app/src/cats/cats.controller.ts` lines 9-33</sub>

```ts
@UseGuards(RolesGuard)
@Controller('cats')
export class CatsController {
  constructor(private readonly catsService: CatsService) {}

  @Post()
  @Roles(['admin'])
  async create(@Body() createCatDto: CreateCatDto) {
    this.catsService.create(createCatDto);
  }

  @Get()
  async findAll(): Promise<Cat[]> {
    return this.catsService.findAll();
  }

  @Get(':id')
  findOne(
    @Param('id', new ParseIntPipe())
    id: number,
  ) {
    // Retrieve a Cat instance by ID
    console.log(id);
  }
}
```

<sub>`sample/01-cats-app/src/common/guards/roles.guard.ts` lines 5-21</sub>

```ts
@Injectable()
export class RolesGuard implements CanActivate {
  constructor(private readonly reflector: Reflector) {}

  canActivate(context: ExecutionContext): boolean {
    const roles = this.reflector.get(Roles, context.getHandler());
    if (!roles) {
      return true;
    }
    const request = context.switchToHttp().getRequest();
    const user = request.user;
    const hasRole = () =>
      user.roles.some((role: string) => !!roles.find(item => item === role));

    return user && user.roles && hasRole();
  }
}
```

Built with `nest-ultrafast build --app <sample>` (a 2,782,960-byte executable on macOS
arm64, Apple M5, 2026-12-14; 1,528,016 bytes with `--native`) and run, it answers as the
real app does; the corpus compares it with real Nest on 20 cases in each mode and all 20
match (the `Date` header is left out below):

```text
$ curl -i localhost:3000/cats
HTTP/1.1 200 OK
X-Powered-By: Express
Content-Type: application/json; charset=utf-8
Content-Length: 11
Etag: W/"b-EFAlOux7Kcr/ZEgGkn2r+oFAbu4"

{"data":[]}

$ curl localhost:3000/cats/abc
{"message":"Validation failed","error":"Bad Request","statusCode":400}

$ curl -X POST localhost:3000/cats -H 'content-type: application/json' -d '{"name":"Tom","age":3,"breed":"tabby"}'
{"message":"Forbidden resource","error":"Forbidden","statusCode":403}
```

The list is wrapped in `{ data }` by the sample's `TransformInterceptor`; `abc` fails the
sample's own pipe; and the create is a 403 because the sample never sets `request.user`,
so `RolesGuard` refuses every `POST` (it runs before `ValidationPipe`, as in Nest). The
logging interceptor's `Before...` / `After... 0ms` lines go to stdout, as on Node.

### What a handler becomes

<sub>[`difftest/apps/params/src/users.controller.ts`](difftest/apps/params/src/users.controller.ts) lines 26-33</sub>

```ts
@Delete(':id')
@HttpCode(204)
remove(@Param('id', new ParseIntPipe()) id: number) {
  if (id === 0) {
    throw new NotFoundException(`User ${id} not found`);
  }
  return { removed: id };
}
```

An excerpt of `./target/debug/nest-ultrafast build --native --emit --app difftest/apps/params`,
the Rust the native backend prints from the method's lowered stack code (LIR):

```rust
    /// `UsersController.remove()` (src/users.controller.ts:28)
    fn remove(self: &Arc<Self>, mut s0: Value) -> Outcome {
        let this = self;
        if (Value::Bool(js::strict_equals(&s0.clone(), &Value::Number(0.0)))).truthy() {
            return Err(Thrown::builtin(404, "Not Found", &[js::template(&["User ", " not found"], &[s0.clone()])?]));
        }
        return Ok(Value::object(vec![("removed", s0.clone())]));
    }
```

Each JavaScript operation is one call into the runtime's `js` module, which follows
JavaScript's rules: `===` on numbers, `${id}` through `String()`, the key order of
`{ removed: id }`. LIR has slots, not names, so `id` is `s0`. In engine mode, the default,
the same stack code (`build --emit` prints it) runs in the engine's VM, one call of the
same runtime functions per instruction. `ParseIntPipe` answers `x` with Nest's
`{"message":"Validation failed (numeric string is expected)","error":"Bad Request","statusCode":400}`,
and the 204 drops the body the way Express does.

### What it cannot translate yet

The CLI's test fixture [`crates/nest-ultrafast-cli/tests/fixtures/unsupported`](crates/nest-ultrafast-cli/tests/fixtures/unsupported/src/cats.controller.ts)
collects constructs that are not supported. The build stops before anything is lowered
or built, in either mode, and prints every problem it found (an excerpt of the 9, from
`./target/debug/nest-ultrafast check --app crates/nest-ultrafast-cli/tests/fixtures/unsupported`
at `4582fe2`, M15; `build` prints the same, word for word):

```text
error[NU0006]: `app.enableVersioning()`: API versioning (`app.enableVersioning()`) is not supported yet
  --> src/main.ts:6:3
   = help: the application `NestFactory.create()` returns is a value: functions may take it and return it, and its methods `useGlobalPipes/Guards/Interceptors(new X())`, `enableCors(options)` (options computed at startup too), `setGlobalPrefix(prefix)` (known when the application is built), `enableShutdownHooks(signals)`, `get(Token)`, `useLogger(...)`, `flushLogs()`, `listen(port, host, callback)` and `getUrl()` run where the code calls them
...
error[NU0002]: wildcards, optional parts and parameters inside a segment are not supported yet
  --> src/cats.controller.ts:13:8
   = help: M1 translates literal segments and whole-segment parameters such as `:id`
error[NU0003]: `ParseArrayPipe` is not supported yet
  --> src/cats.controller.ts:14:24
   = help: guards, interceptors and pipes are classes of the application (`@UseGuards(RolesGuard)`, `new RolesGuard()` without arguments), Nest's `ValidationPipe` (`new ValidationPipe({ ... })` with boolean options) or its parse pipes
error[NU0001]: `@Redirect` is not supported yet
  --> src/cats.controller.ts:19:3
error[NU0003]: `@Next` is not supported yet
  --> src/cats.controller.ts:20:9
   = help: nest-ultrafast translates `@Param`, `@Query`, `@Body`, `@Headers`, `@Req`, `@Res`, `@UploadedFile`, `@UploadedFiles` and decorators made with `createParamDecorator()`, with ParseIntPipe, ParseFloatPipe, ParseBoolPipe, ParseUUIDPipe, ParseFilePipe, ValidationPipe or a pipe class of the application
...
error: could not translate .../crates/nest-ultrafast-cli/tests/fixtures/unsupported (9 errors)
```

The exit status is 1. Codes are never reused; most messages end in "not supported yet",
which marks a gap in the current milestone rather than a rejection of the construct.
Every code, with examples, is in [docs/diagnostics.md](docs/diagnostics.md).

## How it works

```
 NestJS app (unchanged TypeScript)
        │
        ▼
 frontend/            Node + TypeScript 6.0.3 compiler API, full type check
        │             records facts: modules, providers, controllers, constructor tokens,
        │             decorators, paths, parameters, Node's load order,
        │             guards/interceptors/pipes, DTO rules, metadata,
        │             method bodies (a JavaScript subset, read into IR statements)
        │             └─ unsupported code ──► NUxxxx diagnostics, build fails
        ▼
 JSON IR              versioned (irVersion 29), crates/nest-ultrafast-translate/src/ir.rs
        │
        ▼
 nest-ultrafast-translate  Nest semantics without JS evaluation:
        │             path joining, status codes, @Header order, exceptions, route order;
        │             DI wiring checked with the runtime's container (NU0009);
        │             everything lowered once (lower.rs): routes, the DI graph, enhancers,
        │             and every method body as stack code over the runtime's operations
        │             └─ nothing to lower it to ──► NU0011, in both modes
        ▼
 LIR                  versioned (lirVersion 23), crates/nest-ultrafast-lir
        │
        ├─► engine backend      lir::encode, appended to a copy of the prebuilt engine
        │   (the default)       (the whole runtime + a bytecode VM), signed again on macOS;
        │                       no cargo, no Rust toolchain
        │                       ──► <app>/dist/app: the engine with the app's program
        │
        └─► native backend      codegen.rs prints LIR as Rust (<app>/.nest-ultrafast/),
            (--native)          cargo build links nest-ultrafast-runtime (hyper; Express 5
                                routing, body parsing and res.send; Nest pipes,
                                ValidationPipe, guards, interceptors and exceptions; the DI
                                container; packages; JavaScript values, promises, timers
                                and console.log)
                                ──► <app>/dist/app: native executable
```

Each layer owns one kind of knowledge, so a wrong behaviour has one place to be fixed: the
frontend knows TypeScript, the translator knows Nest, the runtime knows Express and
JavaScript. Supported packages plug into all three through a registry, one module per
package; the core never names a package. The reasons are in
[docs/architecture.md](docs/architecture.md) ([why an IR boundary](docs/architecture.md#why-an-ir-boundary),
[why TypeScript 6](docs/architecture.md#why-typescript-6),
[why JavaScript semantics live in the runtime](docs/architecture.md#why-javascript-semantics-live-in-the-runtime),
[packages](docs/architecture.md#packages),
[engine mode](docs/architecture.md#engine-mode)).

Two choices keep the binary faithful to Node:

- **One realm lock.** The server is hyper on a multi-threaded tokio runtime, but
  JavaScript code runs on one thread at a time, and a request holds the lock across its
  `await`s, as Node's event loop does for code that waits for no I/O. Two requests'
  handler code never interleaves ([architecture](docs/architecture.md#the-realm-lock-and-await)).
- **The build runs the binary's DI container.** The translator builds the app's module
  graph with the runtime's own container (`di.rs`), so wiring that Nest rejects at startup
  (missing provider, not exported, a cycle, an unknown export) fails the build with
  `NU0009` and Nest's own message, word for word.

## Why Rust?

Where a binary can differ from Nest on Node, and where it does not. The numbers are from
[the 2026-12-13 benchmark](bench/README.md#earlier-run-the-http-suite-2026-12-13) (apps
without a database); [the current one](#benchmark) measures apps on PostgreSQL.

- **Startup.** Nest on Node loads and compiles its modules and `node_modules`, scans the
  module graph, reads decorator metadata and resolves providers before it listens. The
  binary loads no modules and reads no decorators: the graph is data (or, with
  `--native`, generated code), which the runtime container resolves again on every start,
  before it creates the instances, runs the lifecycle hooks and opens the socket. Measured
  from spawn to the first good response: 6.0 to 6.9 ms native, 8.3 to 9.4 ms engine, 160
  to 194 ms Node.
- **Memory.** No V8 heap, no loaded `node_modules` and no JIT: idle RSS 3.0 to 3.3 MiB
  native, 6.5 to 7.1 MiB engine, 99 to 107 MiB Node. Values that handler code touches are
  still dynamic JavaScript values (`Value` in the runtime), so an app whose own data
  dominates memory gains less.
- **One artifact.** The output is a single executable, about 2.8 MB in engine mode and
  1.4 to 1.7 MB with `--native` on macOS arm64 (the 10 difftest apps there were before M9: 2,776,288 to
  2,826,448 bytes, the engine alone 2,788,672; 1,410,592 bytes for `hello-world` to
  1,677,536 for `pipeline` with `--native`; `stat -f%z` of `dist/app` on an Apple M5,
  2026-12-14), with no Node.js or `node_modules` needed at run time. An engine-mode binary
  is larger because the engine is built before any app exists: it carries the whole
  runtime and every supported package, where a native build links only what the app's
  code reaches. The engine has grown with the packages since: 4,771,552 bytes in 0.7.0,
  and 12,093,904 bytes with M14's final code, which links Prisma's query compiler into it
  (clean `cargo build --release --locked -p nest-ultrafast-engine` on an Apple M5, at
  `9bd2716`). An engine-mode binary is the engine plus the app's program, so it grew by
  the same 7.3 MB; a `--native` build links Prisma's crates only into an app that calls
  Prisma. M16b's file-type detector, with its ZIP reader and the `miniz_oxide` inflater,
  added 66,736 bytes: 12,922,672 before it was linked (`462cbb8`), 12,989,408 at
  `6102550` (the same command, Apple M5).
- **Where it does not help (yet).** Handler code runs under the realm lock, one request at
  a time as on Node, so there is no multi-core parallelism for application code: in the
  benchmark the binaries used at most 2.6 cores of 10. Every JavaScript operation goes
  through the runtime's dynamic `Value` type, and in engine mode through the VM; a hot
  loop is not expected to beat V8's JIT. On the benchmark app with three guards and three
  interceptors per request, the binaries serve no more requests per second than Node.

## Benchmark

[`bench/run.mjs`](bench/run.mjs) builds the same apps three ways (real Nest on Node.js,
`nest-ultrafast build`, the engine, and `nest-ultrafast build --native`) from the committed
revision, checks that every route answers the same in all three, and measures startup,
memory, size, build time and, under load with [oha](https://github.com/hatoo/oha) (50
connections, 5 s, 3 repeats on fresh servers), throughput, p50/p99 latency and CPU. The
apps read and write PostgreSQL: three difftest apps on Prisma 7 (`findMany`/`findUnique`
with relations) and TypeORM (query-builder joins, `getManyAndCount`, an `UPDATE`, an
`INSERT ... RETURNING`), whose answers and SQL the differential test already compares with
Nest. PostgreSQL 18.7 runs embedded on the same machine with `fsync=off`, a fresh copy of
the seeded database per server launch, 10 pooled connections per app (measured in
`pg_stat_activity`: all three builds hold 10 under load). Medians of
[one run](bench/results/2026-12-17-374c06a-db.md) at `374c06a` on an Apple M5 (10 cores,
32 GiB) with Node.js v26.13.0; ranges across the three apps:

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

<img src="bench/results/2026-12-17-374c06a-db-startup.svg" alt="Startup to the first good response: orm-prisma-relations node 247, engine 19, native 17; orm-typeorm-qb node 238, engine 19, native 16; orm-typeorm-write node 233, engine 18, native 14 ms" width="640">

<img src="bench/results/2026-12-17-374c06a-db-idle-rss.svg" alt="Idle RSS: orm-prisma-relations node 133, engine 28, native 14; orm-typeorm-qb node 109, engine 23, native 5; orm-typeorm-write node 107, engine 23, native 5 MiB" width="640">

<img src="bench/results/2026-12-17-374c06a-db-load-rss.svg" alt="Peak RSS under load: orm-prisma-relations node 290, engine 37, native 22; orm-typeorm-qb node 277, engine 32, native 15; orm-typeorm-write node 282, engine 35, native 18 MiB" width="640">

<img src="bench/results/2026-12-17-374c06a-db-size.svg" alt="Artifact size (Node: dist + node_modules): orm-prisma-relations node 96.7, engine 12.4, native 9.6; orm-typeorm-qb node 36.6, engine 12.3, native 3.1; orm-typeorm-write node 36.6, engine 12.3, native 3.1 MiB" width="640">

<img src="bench/results/2026-12-17-374c06a-db-throughput.svg" alt="Requests per second: orm-prisma-relations GET /workspaces/o1/members node 10,489, engine 12,983, native 13,250; orm-prisma-relations GET /boards/1 node 5,438, engine 8,377, native 8,313; orm-typeorm-qb GET /qb/articles/by-category/1 node 16,022, engine 13,681, native 13,905; orm-typeorm-qb GET /qb/blogs/paged node 8,208, engine 8,345, native 8,261; orm-typeorm-write GET /notes node 17,275, engine 19,651, native 19,356; orm-typeorm-write PUT /notes/1/vote node 5,830, engine 6,990, native 6,824; orm-typeorm-write POST /notes node 12,032, engine 14,873, native 14,271" width="640">

<img src="bench/results/2026-12-17-374c06a-db-latency.svg" alt="p50 / p99 latency in ms: orm-prisma-relations GET /workspaces/o1/members node 3.3/10.3, engine 3.7/6.8, native 3.7/6.7; orm-prisma-relations GET /boards/1 node 6.7/18.7, engine 5.8/10.4, native 5.8/10.4; orm-typeorm-qb GET /qb/articles/by-category/1 node 2.1/6.3, engine 3.3/6.2, native 3.2/6.1; orm-typeorm-qb GET /qb/blogs/paged node 3.9/10.9, engine 6.1/8.2, native 6.2/8.6; orm-typeorm-write GET /notes node 2.1/6.2, engine 2.4/4.9, native 2.4/5.1; orm-typeorm-write PUT /notes/1/vote node 6.0/18.5, engine 7.1/10.8, native 7.3/11.0; orm-typeorm-write POST /notes node 3.0/9.0, engine 3.3/4.7, native 3.4/4.8" width="640">

- **The default build's output** is one 12.3 MiB file, ready 18 to 19 ms after `spawn`
  (including the first database query) against Node's 233 to 247 ms, idling at 23 to 28 MiB
  against 107 to 133 MiB, and peaking at 32 to 37 MiB under load against 277 to 290 MiB;
  Node needs 37 to 97 MiB of `dist/` and `node_modules` plus Node.js.
- **Throughput is bounded by the database**: with PostgreSQL on the same machine and 10
  connections, req/s is 0.85 to 1.54 times Node's, ahead on 5 of 7 routes, level on one and
  behind on TypeORM's inner join. The binaries' gains show in startup, memory and size
  rather than in throughput.
- **Engine vs native**: within 4.2% under load; native starts 1.5 to 3 ms sooner, uses 15 to
  18 MiB less memory and is 3.1 MiB (TypeORM) or 9.6 MiB (Prisma) instead of 12.3 MiB, for a
  cargo build of 15 s (TypeORM) or 51 s (Prisma) the first time.
- p99 latency is lower in both binaries on every route; p50 is lower only on Prisma's
  `GET /boards/1`.

What this does not show: one machine shared by client, server and database (1-minute load
average 4.8 to 8.0 during the load runs), a non-durable database with small tables, one pool
size, Node with default settings in one process, and runs of 5 s that do not resolve
differences of a few percent. The method, every table and the limits are in
[bench/README.md](bench/README.md); [docs/benchmarks.md](docs/benchmarks.md) summarizes
them. The [2026-12-13 run](bench/README.md#earlier-run-the-http-suite-2026-12-13) measured
four apps without a database (`node bench/run.mjs --suite http`): ready in 6 to 9 ms against
160 to 194 ms, 3 to 7 MiB idle against 99 to 107 MiB, and 0.84 to 1.55 times Node's
throughput.

## Module map

| Path | What it is |
|---|---|
| [`crates/nest-ultrafast-cli`](crates/nest-ultrafast-cli/src/main.rs) | The `nest-ultrafast` binary: runs the frontend, renders diagnostics, calls the translator, attaches the program to the engine and signs it (`engine.rs`), or with `--native` writes `<app>/.nest-ultrafast/` and runs `cargo build` (`build.rs`); `check` (`check.rs`), the `--target` platforms (`target.rs`), and where the frontend, engine and runtime are, installed or in a checkout (`paths.rs`) |
| [`crates/nest-ultrafast-translate`](crates/nest-ultrafast-translate/src/lib.rs) | IR types (`ir.rs`), Nest semantics (`nest.rs`), DI wiring check (`wiring.rs`), lowering to LIR for both backends (`lower.rs`), the native backend's Rust printed from LIR (`codegen.rs`, bodies in `codegen/body.rs`), `packages/` |
| [`crates/nest-ultrafast-lir`](crates/nest-ultrafast-lir/src/lib.rs) | The lowered program (LIR) both backends share: types, JSON codec with a version check, `verify`, and the payload format that attaches it to the engine (`payload.rs`, with Mach-O signature handling) |
| [`crates/nest-ultrafast-engine`](crates/nest-ultrafast-engine/src/lib.rs) | The prebuilt engine of the default build: the runtime plus the bytecode VM (`vm.rs`), the assembly of the app from its LIR (`app.rs`) and the engine's side of the supported packages (`packages/`) |
| [`crates/nest-ultrafast-runtime`](crates/nest-ultrafast-runtime/src/lib.rs) | What the engine contains and `--native` apps link: `js/` (values, promises, timers, `JSON`, `util.inspect`, RxJS `map`/`tap`), `realm.rs`, `di.rs`, `router.rs`, `body.rs`, `querystring.rs`, `express.rs`, `exception.rs`, `pipeline.rs`, `pipes.rs`, `validation.rs`, `serializer.rs`, `middleware.rs`, `cors.rs` (the `cors` middleware of `app.enableCors()`), `server.rs` (hyper), `io.rs` (the one tokio runtime, database I/O), `pg/` (a Postgres client that behaves like node-pg), `signal.rs`, `env.rs` (`process.env`), `log.rs` (Nest's `Logger` and its levels, since M15 also the application's own logger), `boot.rs` (M15: the application value, `NestFactory.create()` and `app.*` as operations), `settings.rs` (M15: Express's settings, `trust proxy` with proxy-addr), `packages/` (since M15 also cookie-parser) |
| [`frontend/`](frontend/index.mjs) | TypeScript frontend (Node, typescript 6.0.3): `project.mjs` (loads like `nest build`, reads a TypeScript 5 app's tsconfig with TypeScript 5's rules), `symbols.mjs`, `collect.mjs`, `loadorder.mjs`, `handler.mjs`, `bootstrap.mjs`, `diagnostics.mjs`, `packages/` |
| [`difftest/`](docs/difftest.md) | `run.mjs` (the differential test, engine mode by default, `--native` for the cargo build), `lib.mjs` (shared with the corpus), `wiring.mjs`, `shutdown.mjs`, `observe.mjs` (`@nestjs/observe`'s log lines), `startup.mjs` (what `main.ts` does at startup), `logs.mjs` (the application's `Logger` lines), `apps/<app>/` (55 unchanged Nest apps, 54 with cases), `cases/<app>.json` and `cases/<app>.env.json` (the process's variables for an app) |
| [`corpus/`](corpus/README.md) | The 39 nestjs/nest samples: `apps.toml`, `run.mjs` (`--mode engine\|native\|both`), `cases/`, generated `results.json` |
| [`corpus/real/`](corpus/real/README.md) | The real-app corpus: 42 GitHub apps pinned by commit in `apps.toml` (fetched, since M15, into a cache outside the repository: `~/.cache/nest-ultrafast/corpus-real`, or `NEST_ULTRAFAST_REAL_CACHE`, `XDG_CACHE_HOME` or `run.mjs --cache <dir>`; `corpus/.cache/real` before), `run.mjs` (fetch, Nest 11 bump, install, `check --json`, the app's own `tsc` where the check stops at `NU0000`), `attribute.mjs`, `analyze.mjs` (the ranked blockers), `test.mjs`, generated `results.json` |
| [`bench/`](bench/README.md) | The benchmark of Node, native and engine builds: `run.mjs`, `config.json`, `results/` |
| [`compat/`](compat/README.md) | Plan for porting nestjs/nest's own tests; nothing ported yet |
| [`spikes/js-interop/`](spikes/js-interop/README.md) | The JS-interop spike's prototype: QuickJS, Boa and V8 in a Rust host against Node, its own Cargo workspace, outside CI ([report](docs/design/js-interop-spike.md)) |
| [`docs/`](docs/architecture.md) | Architecture, diagnostics, difftest, benchmarks, releasing; `design/` (the JS-interop spike) |
| [`npm/`](npm/nest-ultrafast/package.json) | The npm packages: `nest-ultrafast` (the launcher `bin/nest-ultrafast.mjs`, `lib/platform.mjs`, and `lib/platforms.json`, the one table of platforms) and the `@nest-ultrafast/<platform>` template; `test/launcher.test.mjs` |
| [`scripts/npm/`](scripts/npm/pack.mjs) | `pack.mjs` assembles and packs the seven packages from `dist-bin/<platform>/`, checking every binary; `registry.mjs` runs a throwaway local registry (verdaccio) |
| [`scripts/release/`](scripts/release/publish.mjs) | The release's steps: `stage.sh`, `version.mjs`, `publish.mjs` (a dry run unless in the release workflow), `e2e.sh` and `compare.mjs` (install, build without Rust, compare with real Nest), `docker-e2e.sh` |
| [`scripts/ci/`](scripts/ci/nest-new.mjs) | `nest-new.mjs`: scaffolds a fresh `nest new` app, checks it, builds it in both modes and compares it with real Nest; `drift.mjs`: installs the newest version inside every supported range and runs check and the difftest in both modes |
| [`examples/docker/`](examples/docker/README.md) | A Nest app as one binary on distroless: `Dockerfile` (build in the image) and `Dockerfile.target` (copy a `--target` build) |
| [`.github/workflows/`](.github/workflows/ci.yml) | `ci.yml` (every push), `nest-new.yml` (a fresh `nest new` app on every push and pull request and daily), `drift.yml` (the newest in-range versions, daily), `release.yml` (build, pack, test and publish; [docs/releasing.md](docs/releasing.md)), `pages.yml` (the documentation site) |

## Compatibility

Everything below is checked against real Nest by the difftest or the corpus. Anything not
listed fails the build with a located diagnostic.

### Supported Nest features

| Area | Supported |
|---|---|
| Application shape | `@Module` with `imports`/`exports`/`providers`/`controllers`, re-exports, `@Global()`; `@Controller`, `@Get`/`@Post`/`@Put`/`@Patch`/`@Delete`; `NestFactory.create(AppModule, options?)` + `app.listen(port, host?)`; the default app of `nest new` as it is scaffolded |
| Request input | `@Param`, `@Query`, `@Body`, `@Headers`; Express 5 query and body parsing; `ParseIntPipe`, `ParseFloatPipe`, `ParseBoolPipe`; `@HttpCode`, `@Header`. Since 0.4.0 (M10): custom parameter decorators (`createParamDecorator()`), `ParseUUIDPipe` and parse-pipe options, `@Req()` and `@Res()` with Express 5's responses. Since 0.9.0 (M15): `@Ip()` and `req.ip`/`ips`/`protocol`/`secure`/`hostname` under the application's `trust proxy`. Since 0.10.0 (M16): the request destructured (`const { method, url } = request`) or passed to an application method typed with Express's `Request`, and `response.statusCode` of `getResponse()` |
| Handler logic | A JavaScript subset with JavaScript's semantics, `HttpException` and its built-in subclasses, `console.log` and friends, `process.env.NAME`. Since 0.4.0 (M10): `?.`, destructuring, parameter defaults, spreads, loops and `switch`, `typeof`/`instanceof`; `try`/`catch`/`finally` and `throw new Error()`; module-level `const`s, enums and functions; `Logger` fields of providers and controllers. Since 0.5.0 (M11): a caught error's `message`, `name`, `String(e)` and printing it with `Logger` or `console`, exact or refused at run time. Since 0.10.0 (M16): `array[index]` reads and writes, `res.send(buffer)` |
| Classes (M10, since 0.4.0) | Constructor bodies, getters, static fields and methods, inheritance between the application's classes |
| DI | `@Injectable()`, constructor and `@Inject()` property injection, `@Optional()`, `useValue`/`useFactory`/`useClass`/`useExisting` under class, string and symbol tokens, the app's own dynamic modules; `onModuleInit`, `onApplicationBootstrap` and the shutdown hooks. Since 0.5.0 (M11): factories that call methods of the class instances they inject (`(config: ConfigService) => ...`). Since 0.10.0 (M16): `providers: [Logger]` and an injected `Logger`, a class that extends `ConfigService` |
| Async | `async`/`await`, `Promise.resolve()`, `Promise.all()`, `setTimeout` inside `new Promise`, V8's microtask order; since 0.6.0 (M12), `Promise.allSettled()` and `Promise.race()` |
| Pipeline | Pipe classes, `ValidationPipe` with class-validator DTOs, guards with `Reflector`, interceptors with RxJS `map`/`tap`, at global, class, method and parameter level, in Nest's order |
| Bootstrap | `useGlobalPipes/Guards/Interceptors`, `APP_PIPE`/`APP_GUARD`/`APP_INTERCEPTOR`, `setGlobalPrefix(prefix, { exclude })`, `enableShutdownHooks()`, `module.hot`; `NestFactory.create()` options `instrument` (`@nestjs/observe`) and Nest's defaults (`bodyParser: true`, ...). Since 0.3.0: `enableCors()` and the `cors` option, the port and host from `process.env` or `ConfigService`, `app.get()` of `ConfigService` or a provider, Nest's `Logger` with the `logger` option, `bufferLogs` and `useLogger()`, `bootstrap().catch()` that ends in `process.exit()`, a bootstrap that is a `const` arrow function or imported, `const`s in the entry file (the list is under the table). Since 0.9.0 (M15): the bootstrap as application code, `app` a value that helpers take and return, branches, `try`, `createApp()`, the listen callback, CORS options computed at startup; Express settings, body parsers, `rawBody`, `useStaticAssets()`; the application's own LoggerService; `app.use()` middleware, helmet and cookie-parser. Since 0.10.0 (M16): Nest's ExceptionsZone for a start that fails, with `abortOnError` `true` or `false` |
| Serialization | `ClassSerializerInterceptor` with `@Exclude()`, `@Expose()`, `@Transform()`; `randomUUID()` of `node:crypto` |
| OpenAPI (M10, since 0.4.0) | The decorators of `@nestjs/swagger` (metadata only). Since 0.5.0 (M11): arguments that read literal values through shorthand properties, spreads, array elements and `+`. Since 0.10.0 (M16): `DocumentBuilder`, `createDocument()` and `SwaggerModule.setup()` with arguments known when the application is built, and the compiler plugin under the tsc builder; the document, Swagger UI and its files are computed at build and served as Nest serves them |
| File uploads (M16, since 0.10.0) | `FileInterceptor`, `FilesInterceptor`, `FileFieldsInterceptor`, `AnyFilesInterceptor` and `NoFilesInterceptor` with literal `limits` (multer's memory storage), `@UploadedFile()`/`@UploadedFiles()`, `MulterModule.register()` and `registerAsync()`, `ParseFilePipe` with `MaxFileSizeValidator` and `FileTypeValidator` (`skipMagicNumbersValidation: true`; since M16b, on `main`, also the type file-type 22.3.0 detects from the file's bytes, ported); multer 2.5, busboy 1.6 and append-field ported |
| Authentication (M11, since 0.5.0) | `@nestjs/jwt` (`JwtModule`, `JwtService`, HMAC secrets); `@nestjs/passport` with passport-jwt and passport-local strategies, `AuthGuard('name')` and the guards that extend it (`canActivate` with `super.canActivate()`, `handleRequest`), `req.user` |
| JavaScript standard library (M12, since 0.6.0) | String, number and `Math` methods; `Date` (local time only in a UTC zone); `Map`, `Set`, their iterators and live iteration, `Array.from`; array methods with callbacks and V8's sort; `Object.keys`/`values`/`entries`/`fromEntries`/`hasOwn`; `JSON.parse`, `JSON.stringify` with a replacer and an indent; Node's `createHash`/`createHmac`, `randomBytes`, `Buffer`, `node:path`, `URL`, `URLSearchParams`. Matched by the callee's declaration; the rest is a located diagnostic |
| Databases (M13, since 0.7.0) | Postgres through `@nestjs/typeorm`: `TypeOrmModule.forRoot`/`forRootAsync` with the postgres driver, `DataSource.query()`, entities and their relations as metadata, `forFeature` and `@InjectRepository`, the find methods with their operators, `create`/`merge`/`save`/`insert`/`update`/`delete`, query builders with joins and paging, `migrationsRun`; typeorm 0.3.x and 1.x. Since 0.8.0 (M14): Prisma 7.10.1 on Postgres through `@prisma/adapter-pg`: a class that extends `PrismaClient`, model reads with relations and aggregates, writes with nested writes, raw SQL, `PrismaClientKnownRequestError`, interactive transactions (`$transaction(async (tx) => ...)`); Prisma 6 and older refused by version |

<details>
<summary><b>The full list, milestone by milestone</b></summary>

**M0, the application shape:**

- Controllers registered in a root module (`@Module({ controllers: [...] })`).
- Route handlers with `@Get`, `@Post`, `@Put`, `@Patch` and `@Delete`. Sync and `async`
  handlers both work.
- A bootstrap of `NestFactory.create(AppModule)` plus `app.listen(port)`, where the port
  is a number or `process.env.NAME ?? number` (or `||`).

**M1, request input and handler logic:**

- Route parameters as whole path segments (`@Get(':id')`, `@Controller('users/:userId')`),
  percent-decoded like Express.
- `@Param()`, `@Query()`, `@Body()` and `@Headers()`, with or without a property name.
  The query string is parsed like Express 5 (`querystring`), the body like Nest's default
  JSON and urlencoded parsers, including Nest's 400 for malformed JSON.
- `ParseIntPipe`, `ParseFloatPipe` and `ParseBoolPipe` (as a class or `new X()`), with
  Nest's 400 bodies.
- `@HttpCode(n)` (a number or an `HttpStatus` member) and `@Header(name, value)`.
- Handler bodies in a defined JavaScript subset: `const`, `if`/`else`, `return`,
  `throw new NotFoundException(...)` (and `HttpException` and its other built-in
  subclasses), literals, template literals, property reads, `+`, `===`, `!==`, `&&`,
  `||`, `??`, `!`, `?:`, `String()`, `Number()` and `JSON.stringify()`. They compile to
  Rust over a runtime value type that keeps JavaScript's semantics.

**M2, dependency injection:**

- `@Injectable()` class providers and constructor injection by type (the token
  TypeScript writes into `design:paramtypes`), into controllers and providers.
- Several modules with `imports` and `exports`, re-exported modules, and Nest's
  visibility rules. Singletons, one instance per declaring module.
- `onModuleInit` and `onApplicationBootstrap`, in Nest's order.
- Stateful services: class fields with initializers, `this.field` reads and writes,
  `this.method()`, `this.provider.method()`, `let`, assignment, `++`/`--`, arithmetic
  and comparisons, object spread, `push`, and `find`/`findIndex`/`filter`/`map` with
  arrow functions. Arrays and objects are shared by reference as in JavaScript, and a
  lock keeps Node's guarantee that two requests' code never interleaves.
- The resolution runs in a runtime container (`di.rs`); the build runs the same
  container on the app's graph, so wiring that Nest rejects at startup (missing
  provider, not exported, provider or module cycle, unknown export, ...) fails the
  build with `NU0009` and Nest's own message, at its source.
- Still no scopes, `forwardRef` or exception filters; using any of them is a build error
  with a located `NUxxxx` code.

**M3a, async code:**

- `async` handlers, service methods and lifecycle hooks, `await`, returned promises
  (Nest awaits a handler's result), `Promise.resolve()` and `Promise.all()` over an
  array or `array.map(...)`. Promises run on a microtask queue with V8's job order, so
  async calls that interleave at their `await`s (and lose updates, or not) do so as in
  Node. A rejection, before or after an `await`, becomes Nest's exception reply.
- The realm lock covers a request's whole run, every `await` included, as Node's event
  loop does for code that waits for no I/O: requests on different connections never
  interleave. See [docs/architecture.md](docs/architecture.md#the-realm-lock-and-await).
- `console.log`/`info`/`debug` (stdout) and `console.error`/`warn` (stderr) with Node's
  `util.format` and `util.inspect` formatting.
- A promise must be awaited, returned or passed to `Promise.all`/`Promise.resolve`;
  `.then()`, `new Promise()` (other than the timer form of M5), `Promise.race()` and
  friends, async callbacks and `for await` fail the build with `NU0004`.

**M3b, pipes, guards and interceptors:**

- Pipe classes of the application (`PipeTransform`, sync or async, with dependencies),
  `@UsePipes` on controllers and handlers, pipes on parameters, `app.useGlobalPipes()`
  and `APP_PIPE`, applied in Nest's order (global, class, method, parameter) and with
  Nest's `ArgumentMetadata` (`type`, `data`, `metatype`).
- `ValidationPipe` with class-validator DTOs: `IsString`, `IsInt`, `IsNumber`,
  `IsBoolean`, `IsNotEmpty`, `IsOptional`, `Min`, `Max` and `Length`, and the options
  `whitelist`, `forbidNonWhitelisted`, `transform`, `disableErrorMessages`,
  `forbidUnknownValues`, `skipMissingProperties` and `stopAtFirstError`. The 400 bodies
  match Nest's, message order included.
- Guards (`CanActivate`, sync or async) with `@UseGuards` on controllers and handlers,
  `app.useGlobalGuards()` and `APP_GUARD`; `context.switchToHttp().getRequest()` (read
  and write its properties, e.g. `request.user`); `Reflector` `get`,
  `getAllAndOverride` and `getAllAndMerge` over `SetMetadata`, `Reflector.createDecorator()`
  and decorator helpers such as the sample's `@Roles`; Nest's 403 `Forbidden resource`.
- Interceptors (`NestInterceptor`, `intercept()` sync or async) at every level,
  returning `next.handle()` with the RxJS operators `map` and `tap`, and `Date.now()`
  for timing. The order is Nest's: guards, interceptors before `next.handle()`, pipes,
  the handler, interceptors after it (innermost first). See
  [docs/architecture.md](docs/architecture.md#guards-interceptors-and-pipes).
- Statements after `await app.listen()` in bootstrap, such as
  ``console.log(`Application is running on: ${await app.getUrl()}`)``.
- Other RxJS operators (`catchError`, `timeout`, ...), `ExecutionContext` methods
  other than the ones above, other class-validator decorators and validation options
  fail the build with a located diagnostic.

**M4, custom providers, tokens and dynamic modules:**

- Custom providers `{ provide, useValue }`, `{ provide, useFactory, inject }` (sync and
  `async` factories, `{ token, optional: true }`), `{ provide, useClass }` and
  `{ provide, useExisting }`, under class, string and symbol tokens; exports by token.
- `@Inject(token)` on constructor parameters and on properties, and `@Optional()`.
- Dynamic modules of the application: a static method such as `register(options)` that
  returns `{ module, imports, providers, controllers, exports, global }`. Every call is a
  module of its own, with its own arguments, as in Nest; `@Global()` and `global: true`
  modules are visible everywhere and initialize first.
- `useClass` of another class than the parameter's type is called through the token:
  the build sees from the resolved graph which dependencies are not always their type's
  class and calls their methods by name on whatever instance the container made. See
  [docs/architecture.md](docs/architecture.md#how-a-class-holds-a-dependency-static-dynamic-value).
- Wiring Nest rejects with these tokens (an unknown or unexported token, a factory's or
  alias's missing dependency, an unknown property dependency, an unknown exported token)
  fails the build with Nest's message, word for word.
- Dynamic modules of packages other than the supported ones (`TypeOrmModule.forRoot()`,
  `JwtModule.register()`, ...), `forwardRef()`, `ConfigurableModuleBuilder`, async
  dynamic modules of the application, and a value injected where the code calls methods
  (`useValue: mockService` for a class type) fail the build with a located `NU0005`.

**M4 quick wins, the bootstrap calls and the serializer the corpus hit:**

- `app.setGlobalPrefix(prefix, { exclude })` with Nest's path joining and exclusions
  (paths and `{ path, method }`, path-to-regexp 8 syntax, the legacy `*` conversion).
  Unmatched requests get Nest's JSON 404 under the prefix and Express's HTML 404 page
  elsewhere, as on the real app.
- `app.enableShutdownHooks()`: on `SIGTERM`, `SIGINT`, ... the app runs
  `onModuleDestroy`, `beforeApplicationShutdown(signal)`, closes the server, runs
  `onApplicationShutdown(signal)` in Nest's order, and ends killed by the signal (Unix).
- webpack's `if (module.hot) { ... }` after `listen` behaves as under plain Node:
  skipped in CommonJS, a `ReferenceError` that ends the process in an ES module.
- `ClassSerializerInterceptor` over the application's entities with class-transformer's
  `@Exclude()`, `@Expose()` (fields and getters) and `@Transform()`; `new` of the
  application's own classes, `Object.assign()`, and `randomUUID()` of `node:crypto`.

**M5, official packages, one module per package
([docs/architecture.md](docs/architecture.md#packages)):**

- A package layer: each supported package (by import specifier) has a module in the
  frontend (which exports, which installed versions, how options are read), in the
  translator (what its modules contribute) and in the runtime (what it does), behind a
  registry in each half; the core never names a package. A version other than the
  supported ones, an unsupported method or an option that is not a literal fails the
  build with `NU0010`, naming the option.
- In the core: `await new Promise(resolve => setTimeout(resolve, ms))`, a real timer
  during which other requests run, as on Node's event loop.
- Express middleware after the routes is a runtime extension point (`middleware.rs`),
  with Express's error flow and Nest's error handler; package services, interceptors and
  decorators are extension points of the container.
- The three packages are in the table below.

**M9 (first part), the default `nest new` app and `@nestjs/config`:**

- The app `nest new` scaffolds (`@nestjs/cli` 12.0.15) builds unchanged: it wires
  `@nestjs/observe` and calls `NestFactory.create(AppModule, { instrument })`. Observe
  is reproduced unconnected: its startup notice and the `Trace ID:` suffix it adds to
  Nest's logger lines during a request, compared with real Nest by
  `difftest/observe.mjs`. Telemetry is never sent, and whatever would connect it fails
  (table below).
- `NestFactory.create(AppModule, options)` is read option by option: `instrument`, and
  Nest's options given with Nest's default value (`abortOnError: true`,
  `autoFlushLogs: true`, `bodyParser: true`, `bufferLogs: false`, `cors: false`,
  `forceCloseConnections: false`, `preview: false`, `rawBody: false`,
  `return503OnClosing: false`, `snapshot: false`), which change nothing. Any other
  value, `logger`, `httpsOptions`, an unknown option and an HTTP adapter as the second
  argument are `NU0006` at the option, each with its reason
  ([diagnostics](docs/diagnostics.md#nu0006-unsupported-bootstrap)). Since 0.3.0,
  `abortOnError`, `bufferLogs`, `cors` and `logger` take more values (below).
- `@nestjs/config`: env files read when the binary starts, with dotenv's parser and
  `process.env` semantics, and `ConfigService` over the app's configuration factories.
- `process.env.NAME` (and `process.env['NAME']`) in translated code: the environment the
  binary started with plus what `@nestjs/config` assigned. Writes and computed names are
  `NU0004`.

**M9, since 0.3.0: the `main.ts` forms and tsconfigs real apps use.** The
[real-app corpus](#corpus-real-nestjs-apps-from-github) showed which ones; each form below
is compared with real Nest 12.6.3 by the difftest's cases or by `difftest/startup.mjs`, in
both modes ([docs/diagnostics.md](docs/diagnostics.md#nu0006-unsupported-bootstrap) has
what is still diagnosed):

- **How `bootstrap()` is written and called**: `async function` or a `const` of an async
  arrow function, exported or imported from another file of the application;
  `bootstrap();`, `void bootstrap();`, `await bootstrap();` in an ES module, and
  `bootstrap().catch(handler)` whose handler may write `console` lines (`console.error`,
  `console.log`, ...) and `Logger` lines that do not read the error (its message and stack
  are Node's text; reading it is NU0006), may set `process.exitCode`, and ends with
  `process.exit()` or `process.exit(n)`. A failed start (a hook throws, a bad or taken port, a host that does
  not resolve, a throw after `listen()`) then exits with that status, as on Node.
- **Statements**: `const`s of literals, of `process.env` reads, of expressions over them
  and arrays of them, in the entry file, the bootstrap's file and the function.
- **Port and host**: `app.listen(port, host)` with the port a number, `process.env.X ??
  n` (or `||`), `Number(...)` or `parseInt(..., 10)` of one, a `const` holding one, or a
  value of `ConfigService` (`get('PORT')`, `get<number>('PORT') || 3000`,
  `getOrThrow('app.port', { infer: true })`), with Node's `server.listen()` rules for
  strings and out-of-range ports; the host a string, a `const`, `process.env.X` (alone,
  `??` or `||`) or a `ConfigService` value. `await app.getUrl()` is Nest's (`0.0.0.0`
  becomes `127.0.0.1`, `::` becomes `[::1]`).
- **`app.get()`**: `app.get(ConfigService)` (also `app.get<ConfigService<E, true>>(...)`
  and `app.get(ConfigService<E>)`) with `get` and `getOrThrow` (nested keys, defaults,
  `{ infer: true }`), and `app.get(SomeProvider)` of a class the application provides,
  calling its synchronous methods on the instance the controllers get.
- **Nest's `Logger`**: `new Logger()` and `new Logger(context)` in the entry file or the
  bootstrap, their `log`/`error`/`warn`/`debug`/`verbose`/`fatal` lines and the static
  `Logger.*` ones, read as `ConsoleLogger` reads its arguments; the `logger` option (an
  array of levels, `true`, `false`), `bufferLogs: true` (flushed by `init()`,
  `app.flushLogs()` or `Logger.flush()`), `app.useLogger(false | levels | new
  Logger(ctx))` and `NEST_LOG_LEVEL`. The lines go to stderr in the binary's form
  ([known differences](#known-differences)).
- **CORS**: `app.enableCors()`, `app.enableCors(options)` and the `cors` option of
  `NestFactory.create()` with the `cors` middleware's own semantics (2.8.6): `origin` as
  `'*'`, a string, `true` or an array of strings, `methods`, `allowedHeaders`/`headers`,
  `exposedHeaders`, `credentials`, `maxAge`, `preflightContinue` and
  `optionsSuccessStatus`.
- **Create options**: `abortOnError` and `bufferLogs` with either value; a global prefix
  computed at build time from literals and `const`s.
- **The project**: the tsconfig and entry file are chosen the way `nest build` and `nest
  start` choose them (`tsConfigPath`, a solution-style tsconfig's referenced project, the
  entry mapped back from the build output, Nest monorepo projects;
  [NU0008](docs/diagnostics.md#nu0008-project-setup)), and an app that installs
  TypeScript 5 has its tsconfig read with TypeScript 5's defaults and rules
  ([NU0000](docs/diagnostics.md#nu0000-typescript-error)).

**M10, since 0.4.0: the core blockers of the 7 real apps that reach
their modules, and `@nestjs/swagger`'s decorators.** Each form below is compared with real
Nest 12.6.3 by a difftest app of its own, in both modes; what stays a diagnostic is listed
per code in [docs/diagnostics.md](docs/diagnostics.md):

- **Route parameters** (`params-custom`): decorators of the application made with
  `createParamDecorator((data, ctx) => ...)`, run per request after the guards and
  interceptors, with pipes (`ValidationPipe` with `validateCustomDecorators`);
  `ParseUUIDPipe` (versions 1 to 8 and `all`), and the parse pipes' `errorHttpStatusCode`
  and `optional` options ([NU0003](docs/diagnostics.md#nu0003-unsupported-handler-parameter)).
- **`Logger` in providers** (`logger-providers`, `difftest/logs.mjs`): a field
  `logger = new Logger(X.name)` (or a literal, a `const`, nothing, `{ timestamp }`) of a
  provider or controller and its `log`/`error`/`warn`/`debug`/`verbose`/`fatal` lines
  with arguments typed as strings, numbers, booleans, `null` or `undefined`, through the
  same logger as the bootstrap's.
- **Everyday syntax** (`syntax`): optional chaining, destructuring in declarations,
  `for...of` and parameters, parameter defaults (route handlers too), array spreads,
  `for`/`while`/`do...while`/`for...of`, `switch`, `typeof`, `instanceof`, `== null`, with
  V8's semantics.
- **Module scope and class shape** (`module-scope`): module-level `const`s evaluated once
  at startup in Node's load order, `enum`s, `@nestjs/common` enums, top-level functions;
  constructor bodies in Nest's instantiation order, getters, static fields and methods,
  inheritance between the application's classes with `super(...)` and `super.method()`.
- **Errors** (`exceptions`): `try`/`catch`/`finally` with JavaScript's completion rules
  across `await`, `throw new Error(message)` (and the six other standard error classes)
  answered as Nest answers it, and a caught error thrown again, tested with `instanceof`,
  and read where TypeScript knows it is an `HttpException`.
- **`@Req()` and `@Res()`** (`req-res`): the request object guards get, with `path` and
  `get(name)`; the response's `status`, headers, `type`, `cookie`/`clearCookie`, and,
  when the handler owns the response, `json`, `send`, `end`, `redirect` and `sendStatus`
  with Express 5's `ETag`, freshness, `HEAD` and content negotiation.
- **`@nestjs/swagger`** (`swagger`): its decorators, which only record metadata, accepted
  where they are written and left out of the build, after checking that their arguments
  exist when the class is defined ([supported packages](#supported-packages)).

**M11, since 0.5.0: authentication, caught errors and the swagger
over-rejections.** Each form below is compared with real Nest 12.6.3 by a difftest app of
its own, in both modes ([docs/diagnostics.md](docs/diagnostics.md) has what stays a
diagnostic):

- **`@nestjs/jwt`** (`jwt`): `JwtModule.register()` and `registerAsync()`, `JwtService`'s
  `sign`, `signAsync`, `verify`, `verifyAsync` and `decode` with HS256, HS384 and HS512,
  jsonwebtoken 9's options and errors (`instanceof TokenExpiredError` too). Tokens are
  compared by verifying them, not masked ([JWT comparison](docs/difftest.md#json-web-tokens)).
- **Factories that take class instances**: a `useFactory` with `inject: [ConfigService]`
  (or an application provider) calls the instance's methods, `config.get('JWT_SECRET')`,
  in `JwtModule.registerAsync()` and in the application's own custom providers.
- **`@nestjs/passport`** (`passport`): strategies that extend `PassportStrategy()` of
  passport-jwt (every `ExtractJwt` extractor, HMAC `secretOrKey`) and passport-local, their
  `validate()`, `AuthGuard('name')` and the guards that extend it, with `canActivate` and
  `handleRequest` overrides, `req.user` and `req.authInfo`.
- **Caught errors** (`caught-errors`): `e.message`, `e.name`, `String(e)`,
  `` `${e}` ``, `e?.message`, and `this.logger.error('failed', e)`,
  `logger.error(msg, e.stack)`, `console.error(e)`: Node's text where the binary knows it
  (the application's errors, `HttpException`s, jsonwebtoken's and passport's), a 500 with a
  log line where V8 wrote it; printed as `util.inspect` prints them, without V8's stack
  frames. Of the 186 `catch` clauses in the 7 module-reaching corpus apps, 129 (69%) now
  use the caught error only in supported ways, up from 56 (30%) (static TypeScript scan
  at `37af86c`).
- **`payload.sub`** and other names that a built-in prototype also has, read on a value
  typed `any`: the property of a plain object, as in V8, or a 500 with a log line where V8
  would answer the inherited function.
- **`@nestjs/swagger` arguments**: shorthand properties, spreads of object literals, array
  elements at a literal index, a regular expression's `source`, `+` of strings, numbers and
  booleans, and spreads of array literal `const`s ([docs/diagnostics.md](docs/diagnostics.md#nu0010-unsupported-package-api-or-version)).

**M12, since 0.6.0: the JavaScript standard library.** A call is matched
by the declaration TypeScript gives its callee, never by its name, and runs as V8 and Node
26 run it, or fails the build with a located `NU0004` that names it
([docs/diagnostics.md](docs/diagnostics.md) has the full list and what stays refused,
[docs/architecture.md](docs/architecture.md#standard-library-calls-m12) the design). Each
group has a difftest app of its own, in both modes:

- **Strings, numbers and `Math`** (`stdlib-strings`): the `String.prototype` methods that
  need no locale data or regular expression (case mapping with Unicode 18.0 and the final
  sigma, `split`, `replace`/`replaceAll` with strings and `$` patterns, `padStart`, ...),
  `toFixed`, `toPrecision` and `toString(radix)` digit for digit, `Math.round` and its
  neighbours, `Number.*`, the URI functions.
- **`Date`** (`stdlib-date`): the constructors, `Date.parse` (V8's ISO parser ported),
  `Date.UTC`, the UTC getters and setters, `toISOString`, JSON, arithmetic and comparisons;
  local time exactly where the zone is UTC, else a logged 500.
- **`Map`, `Set` and iteration** (`stdlib-collections`): SameValueZero keys, insertion
  order, iteration that stays live while the collection changes, `for...of`, spreads and
  patterns over them, `Array.from`.
- **Arrays, `Object` and `JSON`** (`stdlib-arrays`): array methods with callbacks (an arrow
  or a top-level function), `sort`/`toSorted` as a port of V8's TimSort (the comparator gets
  the same pairs in the same order), `Object.keys`/`values`/`entries`/`fromEntries`/
  `hasOwn`, `JSON.stringify` with a replacer and an indent.
- **Node's built-ins** (`stdlib-node`): `createHash`/`createHmac` (md5 to sha512),
  `randomBytes`, `timingSafeEqual`, `Buffer` with Node's encodings, POSIX `node:path`, `URL`
  and `URLSearchParams`, `process.cwd()`, `Promise.allSettled` and `Promise.race`.

Regular expressions, `Intl` and the locale-dependent methods, the `Math` functions V8
computes with its own fdlibm port, and Node's I/O (`node:fs`, `fetch`) stay located
diagnostics.

**M13, since 0.7.0: Postgres and TypeORM.** The binary talks to Postgres
itself, with a client that sends what node-pg 8 sends and reads values as node-pg's type
parsers do, and the runtime builds TypeORM's SQL as TypeORM 1.1.3 or 0.3.31 builds it,
whichever the app installs ([docs/architecture.md](docs/architecture.md#nestjstypeorm-and-postgres-m13)
has the design, [docs/diagnostics.md](docs/diagnostics.md#nu0010-unsupported-package-api-or-version)
the full list). Each slice has a difftest app that runs both servers against their own copy
of one Postgres database and compares the responses, every statement each sent and the
tables afterwards ([docs/difftest.md](docs/difftest.md#a-database)), in both modes:

- **The module and raw SQL** (`orm-typeorm-basic`, `orm-typeorm-root`):
  `TypeOrmModule.forRoot()` and `forRootAsync()` with `type: 'postgres'` and a URL or
  host, port and credentials (`PG*` variables and node-pg's defaults fill the gaps),
  `DataSource` injected by type or with `@InjectDataSource()`, `dataSource.query(sql,
  parameters)` with node-pg's protocol choice, result types and parameter serialization,
  `QueryFailedError` texts, the startup statements and the pool closed at shutdown.
- **Entities and finds** (`orm-typeorm-read`): `@Entity`, `@Column` and the primary,
  create-date and update-date columns, `@ManyToOne`/`@OneToMany`/`@OneToOne` with
  `@JoinColumn`, `TypeOrmModule.forFeature()`, `@InjectRepository()`, and `find`, `findBy`,
  `findOne`, `findOneBy`, `findOneOrFail`, `findOneByOrFail`, `count`, `countBy`, `exists`,
  `existsBy` with `select`, `where` (`In`, `Not`, `IsNull`, `LessThan`, `MoreThan`, `Like`,
  `ILike`, `Between`, `Equal`, `And`, `Or`, ...), `order`, `skip` and `take`.
- **Writes and migrations** (`orm-typeorm-write`, `orm-typeorm-migrate`): `create`,
  `merge`, `save` (load, compare, `START TRANSACTION`, `INSERT`/`UPDATE ... RETURNING`,
  `COMMIT`), `insert`, `update`, `delete`; `migrationsRun` with migration classes and a
  `join(__dirname, '<glob>')` read at build time.
- **Query builders** (`orm-typeorm-qb`): `createQueryBuilder()` with selects, where
  strings and `:name`/`:...list` parameters, inner and left joins of the main alias's
  relations, ordering, `skip`/`take` (TypeORM's two-query form with joins), `getMany`,
  `getOne`, `getCount`, `getManyAndCount`, `getRawMany`, `getRawOne`, and builder inserts
  (`orIgnore()`), updates and deletes.

Other drivers, TLS, relations loaded with an entity (`relations`, `leftJoinAndSelect`),
cascades, `transaction()`, column transformers and `DataSource.getRepository()` stay
diagnostics or logged 500s.

**M14, since 0.8.0: Prisma 7.** The owner decided on 2026-12-16 to run
Prisma through its own query compiler, the Rust crate the generated client ships as
WebAssembly, linked into the runtime at the client's engine hash (`d1b3f37`), accepting
what it costs: the Rust version nest-ultrafast builds with rose from 1.88 to 1.89 (the
lowest that builds the crate, measured), and the engine from 4.8 to 12.1 MB. The client's
TypeScript around the compiler (query serialization and parameterization, the plan
interpreter, adapter-pg's conversions, the data mapper, the errors) is ported from 7.10.1,
so `@prisma/client`, `prisma` and `@prisma/adapter-pg` must be exactly 7.10.1, and Prisma
6.x and 5.x, which run another engine, are refused by version
([docs/architecture.md](docs/architecture.md#prisma-7-m14) has the design and the rejected
alternatives, [docs/diagnostics.md](docs/diagnostics.md#nu0010-unsupported-package-api-or-version)
the full list). Each slice has a database difftest app, in both modes:

- **The client and model reads** (`orm-prisma-read`): a class of the application that
  extends `PrismaClient` with `super({ adapter: new PrismaPg(...) })`, `$connect()` and
  `$disconnect()`, and `findUnique`, `findFirst` (and their `OrThrow` forms), `findMany`
  and `count` with scalar filters, `select`, `orderBy`, `take` and `skip`; DateTime, Json,
  enums and nulls.
- **Relations and the other reads** (`orm-prisma-relations`): `include`, nested `select`
  and `omit` at any depth, relation filters (`some`, `none`, `every`, `is`), `_count`,
  `aggregate`, `groupBy`, `cursor`, `distinct`, Decimal and Bytes values. Relations run as
  Prisma's plans do: one statement per level, a level's children at once.
- **Writes, errors and raw SQL** (`orm-prisma-write`): `create`, `createMany`, `update`,
  `upsert`, `delete` and their `Many`/`AndReturn` forms with nested writes and the client's
  internal transaction, its value generators (`now()`, `@updatedAt`, `uuid()`, `cuid()`),
  `PrismaClientKnownRequestError` (`code`, `meta`, `clientVersion`, `name`), and
  `$queryRaw`/`$executeRaw` (tagged or of `Prisma.sql`), their `Unsafe` forms,
  `Prisma.join` and `Prisma.raw`.
- **Interactive transactions** (`orm-prisma-tx`): `$transaction(async (tx) => ...,
  options)` with `tx` passed to other providers' methods, `isolationLevel`, `maxWait` and
  `timeout`, a rollback on a thrown error. The callback is the first function value the
  build hands to package code: it runs later, on a copy of the enclosing method's
  variables, so it may read only variables the method never assigns again
  ([docs/architecture.md](docs/architecture.md#function-values-passed-to-package-code-m14)).

The `prisma-client` (TypeScript) generator, other `PrismaClient` options, `$extends`,
`$transaction([...])`, a query inside `Promise.all([...])`, BigInt results and reading a
Prisma error's text stay diagnostics or logged 500s.

**M15, since 0.9.0: the bootstrap as application code.** The M15 scope report
counted 456 diagnostics in the bootstrap code of the real-app corpus (317 visible, the
others behind TypeScript errors), most of them code the statement reader of 0.3.0 did not
describe. M15 compiles the bootstrap like any other
code of the application, and makes the application a value
([docs/architecture.md](docs/architecture.md#the-bootstrap-as-application-code-m15) has
the design and the rejected alternatives,
[docs/diagnostics.md](docs/diagnostics.md#nu0006-unsupported-bootstrap) the full list).
Each slice has difftest apps and `difftest/startup.mjs` scenarios of its own, compared with
real Nest 12.6.3 in both modes:

- **The bootstrap as code** (`bootstrap-code`): the entry file's statements are one async
  function, `bootstrap()` and the functions it calls (in any file) are ordinary functions,
  and `NestFactory.create()` and the methods of `app` are operations of the binary, run
  where the code calls them. A helper that takes `app` (`setupApp(app)`), `createApp()`
  returning it, `let app` assigned in a `try`, `if`, loops and destructuring, a call before
  `bootstrap()`, `require.main === module`, `bootstrap().then(() => ...)`, `new
  ExpressAdapter()`, `app.listen(port, host, callback)` with any value, and
  `enableCors(options)` with options computed at startup. What shapes the routes
  (`useGlobal*()`, `setGlobalPrefix()`, `enableShutdownHooks()`) is still fixed when the
  binary is built: each such call must run exactly once, in source order, before
  `listen()`, or the start fails naming the call.
- **Express's layer** (`express-settings`, `express-defaults`): `app.set()`, `enable()`,
  `disable()` (also on `app.getHttpAdapter().getInstance()`) of `trust proxy` (a port of
  proxy-addr 2.0.8), `x-powered-by`, `etag` and `query parser`; `@Ip()`, `req.ip`,
  `req.ips`, `req.protocol`, `req.secure`, `req.hostname`; `bodyParser: false`, `rawBody:
  true`, `app.useBodyParser()` and `app.use([path, ]json|urlencoded|text|raw(options))`
  with body-parser 2's options; `app.useStaticAssets(path, options)`. They mount in call
  order, before what `init()` adds.
- **The application's own logger** (`bootstrap-app-logger`, `-routes`):
  `app.useLogger(app.get(AppLogger))` or `await app.resolve(AppLogger)`; Nest's `Logger`
  then calls its methods as `@nestjs/common` does, Nest's own startup lines included
  (`NestFactory`, `InstanceLoader`, `RoutesResolver`, `RouterExplorer`,
  `NestApplication`), also replayed from `bufferLogs` in a one-module application.
- **Application middleware** (`middleware`): `app.use([path, ]fn)` of the application's
  functions (`(req, res, next)` and `(err, req, res, next)`, `async` too, `next()` last),
  with the request object the route gets later and the headers it sets on every later
  reply; helmet 8, run when the application is built with its literal options and
  replayed on every request; cookie-parser 1.4, ported (cookies, signed cookies, `j:`
  cookies) and compared with Node on 4,000 generated headers.

Other HTTP adapters, `process.argv` and `process.on()`, Sentry and OpenTelemetry setup,
compression, express-rate-limit, pino and morgan middleware, a global prefix computed at
startup, `query parser` `'extended'`, a logger object as the `logger` option, exception
filters and versioning stay located diagnostics, each with its reason.

**M16, since 0.10.0: e-invoice-eu's Nest layer.** e-invoice-eu was the
closest real app (32 diagnostics, no services); its routes are thin Nest code over its
own library and about 110k lines of npm JavaScript, which stay located refusals. Each
slice is compared with real Nest 12.6.3 in both modes, and at the floors where the
releases differ:

- **Floors** (`bootstrap`, the `floor` drift job): `@nestjs/core`, `@nestjs/common` and
  `@nestjs/platform-express` from 12.5.0, `@nestjs/swagger` from 12.1.2 (the releases
  e-invoice-eu installs). A later release in the range that changed what the subset does
  is reproduced as the newer one, and under an older installed release each form that
  answers differently is refused, naming both versions: a global prefix `exclude` entry
  ending with `/` before core 12.6.1, `getSchemaPath()`/`refs()` arguments that throw
  before swagger 12.1.3; multer's differences (platform-express 12.6.1 and 12.7.0, common
  12.7.0) are reproduced per installed release
  ([the table](docs/diagnostics.md#releases-before-a-fix)).
- **ExceptionsZone** (`zone-abort`, `zone-rethrow`, `zone-abort-plain`,
  `zone-rethrow-plain`, `zone-load`): a constructor or factory that throws in
  `NestFactory.create()`, and a synchronous method of the application that throws
  (`app.set()`, `useBodyParser()`, ...), end the start as Nest does: with the default
  `abortOnError`, status 1, the buffered log lines flushed, and neither the `catch`
  around `create()` nor the `.catch()` handler run; with `abortOnError: false`, the
  error reaches the application's `catch`. A throw while the files load exits 1. A `try`
  around a call the binary would refuse at startup under `abortOnError: false` is an
  `NU0006`.
- **Swagger setup** (`swagger-setup`, `sample-11-swagger`): `new
  DocumentBuilder()....build()` as one chain, `SwaggerModule.createDocument(app, config,
  options)` and `SwaggerModule.setup(path, app, document, options)` with arguments known
  when the application is built, also under an `if`, and `@nestjs/swagger`'s compiler
  plugin under the tsc builder. The build runs the application's modules in Node and
  keeps what `setup()` answers; the binary serves the document, its JSON and YAML, Swagger
  UI and swagger-ui-dist's files with Nest's headers, 304, 206 and `HEAD`, and the 404
  `@nestjs/platform-express` 12.7.0 and later answer for an asset path that is not in
  plain form (`serveFiles()`, also for `app.useStaticAssets()`: the installed release
  decides; a `#` fragment is a [known difference](#known-differences)) ([how and why](docs/architecture.md#swagger-setup-m16)). A `setup()` after
  `app.listen()` is a located `NU0006`.
- **File uploads** (`multer`, `sample-29-file-upload`): the interceptors of
  `@nestjs/platform-express`, `@UploadedFile(s)`, `MulterModule` and `ParseFilePipe`,
  over ports of multer 2.5.0, busboy 1.6.0 and append-field compared with Node on 3,607
  bodies and 2,400 requests.
- **e-invoice-eu's own forms** (`einvoice-nest`, `sample-19-auth-jwt`): the request
  destructured or passed to an application method, `response.statusCode` in an
  interceptor, `array[i] = value`, `providers: [Logger]` and an injected `Logger`, a
  class that extends `ConfigService`, several `ConfigModule.forRoot()` with the same env
  options, `res.send(buffer)`. Library code is now named in its diagnostic (`` `x()` is
  code of the package js-yaml: calling it is not supported ``).

`validate` of `ConfigModule.forRoot()`, `fileFilter` and storage engines of multer, and
Swagger options that are functions (`operationIdFactory`) stay located diagnostics.

**M16b, on `main` and not released yet: `FileTypeValidator` reading the file's bytes.**

- **`FileTypeValidator` without `skipMagicNumbersValidation`** (`multer`,
  `sample-29-file-upload`, now the official sample unchanged but the port): the type
  file-type 22.3.0's `fileTypeFromBuffer()` detects from the uploaded bytes, ported to the
  runtime with its ZIP reader (every format it knows; none is refused), compared with Node
  on 92,543 generated, structured and real files, and its inflater on 150,000 deflate
  streams; `fallbackToMimetype`, `overrideMimeType` (the handler and later validators see
  the detected type), `errorMessage` and Nest's messages for a detected type, nothing
  detected and the fallback. The installed file-type must be 22.3.0 exactly, the version
  every supported `@nestjs/common` pins ([why](docs/architecture.md#version-policy)).
- **A regular expression `fileType`** in a narrow form: a literal without flags, directly
  or through a `const`, made of letters, digits, `-`, `_`, space, `.`, `\/`, `\.` and `|`,
  with `^` or `$` at the ends of an alternative (`/^image\//`). Flags, groups, character
  classes and other escapes stay refused.

</details>

### Supported packages

| Package (version) | Supported | Not yet | Checked by |
|---|---|---|---|
| `@nestjs/serve-static` `>=12.1.1 <13.0.0` (express `>=5.3.0 <6.0.0`, serve-static `>=2.2.1 <3.0.0`, send `>=1.2.1 <2.0.0`, mime-types 3.0.2 and mime-db 1.54.0 exactly) | `ServeStaticModule.forRoot(...options)` with `rootPath` (also from `__dirname` or `import.meta.url`), `serveRoot`, `useGlobalPrefix`, `exclude` and the `serveStaticOptions` of `express.static`; serve-static and `send` reproduced byte for byte (written against 2.2.1 and 1.2.1) (content types, `ETag`, `Last-Modified`, `Cache-Control`, conditional requests, ranges, `HEAD`, index files, extensions, dotfiles, directory redirects, path traversal, the `index.html` fallback, errors through Nest's filter or Express's 404) | `forRootAsync()`, `renderPath`, `setHeaders`, `transformIndexHtml`, regular expressions in `exclude` | `difftest/apps/serve-static` (60 cases), corpus `24-serve-static` (23) |
| `@nestjs/cache-manager` `>=12.0.5 <13.0.0` (cache-manager `>=7.2.9 <8.0.0`, keyv `>=5.6.0 <6.0.0`) | `CacheModule.register()` with `ttl` (ms) and `isGlobal`; the in-memory cache as `CACHE_MANAGER` or `Cache` (`get`, `set`, `del`, `clear`); `CacheInterceptor` on controllers, handlers or as `APP_INTERCEPTOR`; `@CacheTTL()`, `@CacheKey()`; keys from `request.originalUrl` of `GET`s, Keyv's TTLs and expiry, `X-Cache: HIT`/`MISS` | `registerAsync()`, cache stores | `difftest/apps/cache-manager` (60), corpus `20-cache` (15) |
| `@nestjs/event-emitter` `>=12.0.3 <13.0.0` (eventemitter2 `>=6.4.9 <7.0.0`) | `EventEmitterModule.forRoot()`; `emit` and `emitAsync` of the injected `EventEmitter2`; `@OnEvent()` in providers and controllers with `priority` and `prependListener`, subscribed in the real loader's order, each wrapped so that its error is logged and stops nothing | wildcard and async listeners | `difftest/apps/event-emitter` (42, stdout compared), corpus `30-event-emitter` (17) |
| `@nestjs/config` `>=12.1.1 <13.0.0` (dotenv `>=18.0.3 <19.0.0`, es-toolkit `>=1.53.1 <2.0.0`) | `ConfigModule.forRoot()` once, with `envFilePath` (a path or a list), `load`, `isGlobal`, `cache`, `ignoreEnvFile`, `override`, `skipProcessEnv`; `forFeature()`; `ConfigModule` imported by itself; `registerAs(name, factory)`; `get` and `getOrThrow` of `ConfigService` (property paths, defaults, `{ infer: true }`). Env files are read when the binary starts, from its working directory, with dotenv 18.0.3's parser (compared with dotenv on 1,861 generated files); a variable the process already has wins unless `override`. Configuration factories are application code, translated like a `useFactory` | `expandVariables`, `validate`/`validationSchema`/`validationOptions`, a custom `parser`, a second `forRoot()` with other env options, `set()` and the other `ConfigService` members, injecting a namespace by `KEY` (`@Inject(config.KEY)`), a computed `envFilePath`. (Since 0.10.0, M16: several `forRoot()` with the same env options, and a class that extends `ConfigService`, overriding `get`/`getOrThrow` or not; `validate` stays refused) | `difftest/apps/config` (76), `config-override` (10), `config-ignore` (6), each with variables of the process from `difftest/cases/<app>.env.json` |
| `@nestjs/swagger` `>=12.1.2 <13.0.0` (M10, since 0.4.0; setup M16, since 0.10.0; swagger-ui-dist as the installed `@nestjs/swagger` brings it) | Its decorators that only record OpenAPI metadata (`@ApiTags`, `@ApiOperation`, `@ApiResponse` and its shortcuts, `@ApiProperty` and its family, `@ApiParam`/`@ApiQuery`/`@ApiBody`/`@ApiHeader`, the security decorators, `@ApiExcludeEndpoint`, `@ApiExtraModels`, ...) and `getSchemaPath()`/`refs()`, on controllers, route handlers, DTOs and entities. Their arguments run when the class is defined, so they must be values that exist then (literals, enums, classes, `const`s; since 0.5.0, also read through shorthand properties, spreads, array elements and `+`). Since 0.10.0 (M16): `new DocumentBuilder()....build()` (one chain), `SwaggerModule.createDocument()` and `SwaggerModule.setup()` with arguments known when the application is built, under the tsc builder with or without the compiler plugin (and its options); the build runs the application's modules in Node twice, refuses a document that differs between the runs, and the binary serves what `setup()` answered (document, JSON, YAML, Swagger UI, `swagger-ui-init.js`, swagger-ui-dist's files from one zstd frame) | Arguments computed at startup (`process.env`, `npm_package_version`), a `DocumentBuilder` kept in a variable, the document read or changed by the application (`document.x = ...`, nestjs-zod's `cleanupOpenApiDoc()`), a document returned by a helper, function options (`operationIdFactory`, `patchDocumentOnRequest`), `customSwaggerUiPath`, a setup path with parameters, the swc or webpack builder or tsconfig `paths` for setup and the plugin (`NU0006`/`NU0010`), mapped types (`PartialType`, ...), `@ApiLink` | `difftest/apps/swagger` (35), `swagger-setup` (76), `sample-11-swagger` (22) |
| `@nestjs/jwt` `>=12.0.5 <13.0.0` (M11, since 0.5.0; jsonwebtoken `>=9.0.2 <10.0.0`, ms `>=2.1.3 <3.0.0`) | `JwtModule.register(options)`, `registerAsync({ imports, inject, useFactory, global })` (a factory may call `config.get()`), `JwtModule` imported by itself or re-exported; `sign`, `signAsync`, `verify`, `verifyAsync`, `decode` of `JwtService` with HMAC secrets (HS256, HS384, HS512) and jsonwebtoken 9's options, claim order and error messages, ported and compared with jsonwebtoken in Node (`tests/jwt.rs`); `instanceof` its error classes | RSA, EC and PS keys (a PEM or `KeyObject` secret is refused at run time), `secretOrKeyProvider`, `useClass`/`useExisting` | `difftest/apps/jwt` (65), jsonwebtoken 9.0.2 checked with `drift.mjs --pin` |
| `@nestjs/passport` `>=12.0.2 <13.0.0` (M11, since 0.5.0; passport `>=0.7.0 <0.8.0`, passport-jwt `>=4.0.1 <5.0.0`, passport-local `>=1.0.0 <2.0.0`) | `PassportModule` and `register({ defaultStrategy, session, property: 'user' })`; strategies `extends PassportStrategy(Strategy, name?)` of passport-jwt (`ExtractJwt` bearer, scheme, header, query parameter, body field, `fromExtractors`; `secretOrKey`, `ignoreExpiration`, `issuer`, `audience`, `algorithms`, `passReqToCallback`) and passport-local (field names, `passReqToCallback`), code before `super()`, `validate()` sync or async; `AuthGuard('name')` and classes extending it, with `canActivate` (`super.canActivate()`, `@Public()` via `Reflector`) and `handleRequest` overrides; `req.user`, `req.authInfo` | other strategies (OAuth, API keys, passport-anonymous), `AuthGuard()` without a name, `AuthGuard([...])`, `PassportModule.registerAsync()`, replacing `getRequest()` and friends | `difftest/apps/passport` (86), `difftest/startup.mjs` (2) |
| `@nestjs/typeorm` `>=12.0.3 <13.0.0` (M13, since 0.7.0; typeorm `>=0.3.31 <0.4.0` or `>=1.1.3 <2.0.0`, pg `>=8.21.0 <9.0.0`) | `TypeOrmModule.forRoot()`/`forRootAsync()` once, `type: 'postgres'`, `url` or `host`/`port`/`username`/`password`/`database`, `entities: [...]`, `migrationsRun` with migration classes or a `join(__dirname, '<glob>')`; `DataSource` (by type or `@InjectDataSource()`) and its `query()`; entity classes with columns, primary and date columns and relations; `forFeature()`, `@InjectRepository()`; `find*`, `count*`, `exists*`, `create`, `merge`, `save`, `insert`, `update`, `delete`; `createQueryBuilder()` with selects, where strings and parameters, joins of relations, ordering, paging, `getMany`/`getOne`/`getCount`/`getManyAndCount`/`getRaw*` and builder writes. Statements, values and errors as TypeORM and node-pg give them, per installed major | Other drivers, TLS, `synchronize`/`logging`, named data sources, `relations` and `*JoinAndSelect`, cascades, `transaction()`, `upsert`/`softDelete`/`remove`, column `transformer`s, `DataSource.getRepository()` | `difftest/apps/orm-typeorm-basic` (25 cases), `-root` (5), `-read` (47), `-write` (37), `-migrate` (4), `-qb` (48), each plus the statement log and the table dump; typeorm 0.3.31 and pg 8.21.0 by pair runs |
| `@prisma/client` `7.10.1` exactly (M14, since 0.8.0; `prisma`, the generated client (`clientVersion` 7.10.1, engine `d1b3f37`) and `@prisma/adapter-pg` 7.10.1 exactly, pg `>=8.21.0 <9.0.0`) | The prisma-client-js generator's client on Postgres; a class that extends `PrismaClient` with `super({ adapter: new PrismaPg(options) })`, `$connect`/`$disconnect`; `await` (or `return` from an async function) of `findUnique(OrThrow)`, `findFirst(OrThrow)`, `findMany`, `count`, `aggregate`, `groupBy`, `create`, `createMany`, `createManyAndReturn`, `update`, `updateMany`, `updateManyAndReturn`, `upsert`, `delete`, `deleteMany` with `where`, `select`, `include`, `omit`, `orderBy`, `cursor`, `distinct`, `take`, `skip` and nested writes; Decimal and Bytes values; `PrismaClientKnownRequestError`; raw SQL (`$queryRaw`, `$executeRaw`, `*Unsafe`, `Prisma.sql`/`join`/`raw`); `$transaction(callback, options)` with `tx`. Each query compiled by Prisma's query compiler and run as adapter-pg runs it | The `prisma-client` generator, other `PrismaClient` options and adapters, `$extends`/`$on`, `$transaction([...])`, nested `tx.$transaction()`, queries in `Promise.all([...])`, BigInt results, a Prisma error's text, Prisma 6 and older (refused by version) | `difftest/apps/orm-prisma-read` (34 cases), `-relations` (60), `-write` (54), `-tx` (25), each plus the statement log and the table dump |
| `@nestjs/observe` `>=0.3.30 <0.4.0` | What `nest new` writes: `export const { ObserveModule, ObserveInstrument } = createObserveModule()`, `ObserveModule.forRoot()` with `appKey`/`appSecret` the placeholders (also as the fallback of `process.env.X ?? ...`), `serviceId` and `enabled`, and `instrument: ObserveInstrument`. Reproduced **unconnected**: the startup notice (`LOG`, the production `WARN`, the disabled text), the `   Trace ID: <id>` suffix on Nest's logger lines during a request (`x-request-id` or a random UUIDv7), and without `instrument` the "produced no spans" error per routed request | Sending telemetry, ever: real keys, `appKey: process.env.X` without the placeholder, export options (`endpoint`, `otlp`, `forwardLogs`, ...), `forRootAsync()`, `TracerService`, `@Objective()` are `NU0010` at build; `OBSERVE_APP_KEY`/`OBSERVE_APP_SECRET` set to a key, or `OBSERVE_ENDPOINT`, stop the binary at startup (exit 1) | `difftest/apps/nest-new` (18), `difftest/apps/observe` (15), `difftest/observe.mjs` (6 log-line checks), the `nest new` workflow |
| multer through `@nestjs/platform-express` `>=12.5.0 <13.0.0` (M16, since 0.10.0; multer `>=2.5.0 <3.0.0`, busboy `>=1.6.0 <2.0.0`, streamsearch `>=1.1.0 <2.0.0`, append-field `>=1.0.0 <2.0.0`, type-is `>=1.6.18 <2.0.0`, media-typer `>=0.3.0 <0.4.0`; since M16b, where `FileTypeValidator` reads the file's bytes: file-type 22.3.0 exactly, strtok3 `>=10.8.0 <11.0.0`, token-types `>=6.2.0 <7.0.0`, @borewit/text-codec `>=0.2.3 <0.3.0`, @tokenizer/inflate `>=0.6.1 <0.7.0`, uint8array-extras `>=1.6.0 <2.0.0`) | `@UseInterceptors()` of `FileInterceptor(name, options?)`, `FilesInterceptor`, `FileFieldsInterceptor`, `AnyFilesInterceptor` and `NoFilesInterceptor` with literal options (`limits`, also `NaN`/`Infinity` and `const`s the build computes, `preservePath`, `defParamCharset`, `defCharset`, `storage: memoryStorage()`); `MulterModule.register()`, `registerAsync({ imports, inject, useFactory })`, `MulterModule` by itself; `@UploadedFile()`, `@UploadedFiles()`; `ParseFilePipe` (by class, `new ParseFilePipe({...})`, `ParseFilePipeBuilder`) with `MaxFileSizeValidator` and `FileTypeValidator`: with `skipMagicNumbersValidation: true` the type the client sent, and since M16b (on `main`) without it the type file-type 22.3.0 detects from the bytes (ported with its ZIP reader over the `miniz_oxide` inflater), with `fallbackToMimetype`, `overrideMimeType` and a flagless regular expression `fileType` of letters, digits, `-`, `_`, space, `.`, `\/`, `\.`, alternatives and `^`/`$` at their ends. Files are kept in memory, as multer's memory storage does; busboy's parser, multer's limits and errors, append-field's `req.body` and Nest's error replies are ported, and the release differences of platform-express 12.6.1 and 12.7.0 and common 12.7.0 follow the installed release | `dest` and storage engines (`diskStorage()`, multer-s3), `fileFilter`, `limits` computed at startup, a regular expression `fileType` with flags or other syntax, a file-type other than 22.3.0, the interceptors outside `@UseInterceptors()` | `difftest/apps/multer` (109), `sample-29-file-upload` (20); `tests/multer.rs` (busboy on 3,607 bodies, multer and Nest on 2,400 requests at six releases from 12.5.0 to 12.7.2); since M16b `tests/file_type.rs` (92,543 inputs against `fileTypeFromBuffer()`) and `tests/file_type_inflate.rs` (150,000 deflate streams against Node) |
| `helmet` `>=8.0.0 <9.0.0` (M15, since 0.9.0) | `app.use([path, ]helmet(options))` with options known when the application is built: the build runs the installed helmet with them, records the headers its middleware sets and removes, and the binary makes the same changes on every request it sees | options computed at startup or holding functions (a CSP directive computed per request), options that make helmet throw (its message is quoted), the single middlewares (`helmet.frameguard()`), helmet 9 | `difftest/apps/middleware` (part of its 38 cases) |
| `cookie-parser` `>=1.4.7 <2.0.0` (M15, since 0.9.0; cookie `>=0.7.2 <0.8.0`, cookie-signature `>=1.0.6 <1.1.0`) | `app.use([path, ]cookieParser(secret))` with a string, a list of strings or no secret, computed at startup too: `req.cookies` (cookie 0.7's `parse`), `req.signedCookies` (HMAC-SHA256 `s:` values, `false` when tampered), JSON cookies (`j:`), `req.secret`; ported, compared with Node on 4,000 generated headers (`tests/cookie_parser.rs`) | `cookieParser(secret, options)` (cookie's `decode`), `res.cookie(..., { signed: true })` | `difftest/apps/middleware` (part of its 38 cases) |

Every other package fails the build (`NU0005`, or `NU0010` for an unsupported version or
option of a supported one); Prisma 6.x and 5.x fail with `NU0010` naming the installed
version. How to add one: [docs/architecture.md](docs/architecture.md#adding-a-package).

**Version policy** (owner decision; since 0.2.1;
[docs/architecture.md](docs/architecture.md#version-policy)). Each package, each package
it runs and Nest core accept the version they were difftested against up to the next
major; for a 0.x package, up to the next minor. Nest core is checked where the app calls
`NestFactory.create()`: `@nestjs/common`, `@nestjs/core` and `@nestjs/platform-express`
`>=12.5.0 <13.0.0` (since 0.10.0, M16; `>=12.6.2` before), express `>=5.3.0 <6.0.0`, rxjs `>=7.8.2 <8.0.0`, and, at
`ValidationPipe`, class-validator `>=0.15.1 <0.16.0` and class-transformer
`>=0.5.1 <0.6.0`. Anything older, a next major or a prerelease fails the build with
`NU0010` at the call ([docs/diagnostics.md](docs/diagnostics.md#nu0010-unsupported-package-api-or-version)).
mime-types 3.0.2 and mime-db 1.54.0 stay exact: the runtime's Content-Type table is
generated from them. Since M14, `@prisma/client`, `prisma` and `@prisma/adapter-pg` are
exact too (7.10.1): the binary links the query compiler of the one engine the 7.10.1
client ships (`d1b3f37`) and a port of that client's TypeScript, and the generated client
is checked for that version and engine. Since M15, what Express runs for the
application's settings, parsers and static files is checked where the bootstrap uses it:
body-parser `>=2.4.0 <3.0.0` (bytes `>=3.1.2 <4.0.0`, raw-body `>=3.0.2 <4.0.0`, qs
`>=6.17.2 <7.0.0`), proxy-addr `>=2.0.8 <3.0.0` (forwarded `>=0.2.0 <0.3.0`, ipaddr.js
`>=1.9.1 <2.0.0`), and serve-static and send as for `@nestjs/serve-static`. A daily drift workflow
([`.github/workflows/drift.yml`](.github/workflows/drift.yml),
[`scripts/ci/drift.mjs`](scripts/ci/drift.mjs)) installs the newest version inside every
range and runs the difftest in both modes, so a release that answers differently turns
it red the day it is published. Since M16 its `floor` job runs the same at the oldest
releases accepted (Nest 12.5.0, `@nestjs/swagger` 12.1.2). The floors are where the
installed release decides behaviour: a release inside a range that changed what an
application of the subset does is listed in `frontend/lib/versions.mjs` (`FIXED_IN`), the
binary does what the fixing release does, and under an older installed release each form
that answers differently is a located diagnostic naming both versions
([Releases before a fix](docs/diagnostics.md#releases-before-a-fix)).

**What changes from 0.2.0.** A newer patch or minor of a supported package, or of what
it runs, no longer fails the build; 0.2.0 accepted one exact version of each (Observe
excepted). An app on NestJS 12.0 to 12.6.1, which 0.2.0 built without checking Nest's
version, now fails with `NU0010` at `NestFactory.create()`, because those versions were
never tested: update `@nestjs/*` to 12.6.2 or a later 12.x. (Since M16, 12.5.0 or later.)

### Known differences

Some requests the build cannot see need parsing that is not implemented yet: urlencoded
bracket keys (`a[b]=c`), compressed request bodies, UTF-16/32 JSON, and a few
`ValidationPipe` and static-file edge cases. The binary answers them with a logged 500
instead of guessing, so the difference is never silent
([requests the build cannot see](docs/diagnostics.md#requests-the-build-cannot-see)).
Behaviour it knowingly does not reproduce, such as interleaving of pipelined requests on
one connection, provider creation order inside a module, and `ValidationPipe`,
`ClassSerializerInterceptor` and serve-static being reimplementations rather than the
packages themselves, is listed in [known differences](docs/diagnostics.md#known-differences).
Among them, for M9: Nest's logger lines (Observe's notice and, since 0.3.0, the
application's own `Logger` lines included) are written to stderr in the binary's own
form, and Nest's startup log is not written; `@nestjs/config`
reads its env files before any of the application's code runs, where Node reads them
when the module that calls `forRoot()` loads; and a `ConfigService` created while the
application starts may not yet see another module's configuration, which Nest makes it
wait for. A failed start also writes the binary's own `nest-ultrafast:` line about it on
stderr, where Node writes nothing of its own when a `.catch()` handler handles it (and the
error's stack when none does); the handler's `console` and `Logger` lines are the same.
M10 adds: module-level code runs only where translated code reads it (a top-level
statement with a side effect is not reproduced); the `ExceptionsHandler` line of an error
that is no `HttpException` has no V8 stack frames; V8's own `TypeError` text for a
destructuring or iteration failure can differ for unusual expressions (the 500 is the
same); a handler with `@Res()` that never sends gets a 500 and a log line where Node leaves
the request open; the response of `@Res()` leaves when the handler settles; and header
values or request targets outside printable ASCII answer a logged 500.
M11 adds: a caught error that the application prints with `Logger` or `console` has no V8
stack frames either (its first lines and properties are Node's), and neither has Nest's
`ExceptionHandler` entry of a start that fails while the instances are created; reading
or printing a caught error whose text V8 (or a package that is not ported) wrote answers a
logged 500 instead of V8's text; `payload.sub` (or another name of a built-in prototype)
read on a string or an array, such as the payload of a JWT that is plain text, answers a
logged 500 where V8 would give the inherited function; `JwtService` refuses keys it does
not reproduce (PEM keys, `secretOrKeyProvider`) with a logged 500; and an `@OnEvent`
listener error whose text V8 wrote gets the binary's own log line instead of Nest's
`ERROR [Event]` line.
M12 adds: `Date` local time is reproduced only when the zone Node would use is UTC
(`TZ=UTC`, as most containers run), else such a request answers a logged 500; so do
`Date.parse` of a string V8 reads with its legacy parser, a `Map` or `Set` under
`ClassSerializerInterceptor`, `map()` of an array its callback shortened, nesting deeper
than 1,000, hash algorithms other than md5 to sha512, URLs whose host needs IDNA and
`file:` URLs; and `sort` calls a comparator as Node 26 does, which differs from Node 22
and 24 for fewer than 8 elements ([docs/diagnostics.md](docs/diagnostics.md#known-differences)).
M13 adds: a database that cannot be reached at startup ends the start at once with exit
status 1, where @nestjs/typeorm retries 9 times every 3 seconds; TypeORM options the build
could not read are checked at startup and refused there; `date` and `timestamp` values and
`Date` parameters are refused outside a UTC zone, as local time is; `interval`, `point` and
`circle` values answer a logged 500; a `QueryFailedError` or `EntityNotFoundError` is read
exactly but not printed; a failing migration ends the start without retries; find options,
writes and query builders beyond the subset (`relations`, cascades, joined entities)
answer a logged 500; and query parameters are read one microtask after the call.
M14 adds, for Prisma: queries beyond the subset (`select` beside `include`, a value that is
no JSON value or `Date`, plans that need the `relationJoins` preview feature) answer a
logged 500 before any statement runs; a query whose result holds a `BigInt` answers a
logged 500 (returning that row is a 500 with Node too, through `JSON.stringify`); a
Prisma error keeps its `code`, `meta`, `clientVersion` and `name` but its message names
the call site, so reading or printing it answers a logged 500 and an unhandled one gets
the binary's log line instead of Nest's `ExceptionsHandler` entry; raw SQL refuses
`int8` and array columns; and a query on a transaction whose timeout's `ROLLBACK` is on
the way is refused at once, where Node waits for the rollback first (the same P2028).
M15 adds, for the bootstrap: a call that shapes the routes (`useGlobal*()`,
`setGlobalPrefix()`, `enableShutdownHooks()`) inside a branch that does not run, or that
runs twice, ends the start with status 1 naming the call, where Nest would start with
other routes; a value Express or proxy-addr throws for (a `trust proxy` address, a body
`limit`) ends the start with the binary's own line about it as well as status 1; with the
application's own logger, Nest's `ExceptionsHandler` entry for an error that is no
`HttpException` (Nest hands the logger the error object) is the binary's own line, and a
logger that throws while a request runs is reported, not propagated; and application
middleware that waits for I/O or a timer before `next()`, never calls `next()` nor sends,
calls `next()` after sending, or is an error middleware given an Express or body-parser
error answers a logged 500 where Node would go on.
0.10.0 (M16) adds: Swagger UI's files carry the size and modification time of
the build machine's swagger-ui-dist, so their `ETag` and `Last-Modified` are those Node
shows on that machine, and the document is frozen when the binary is built (forms that
would make it depend on the environment are refused); a few malformed multipart bodies,
which busboy parses read by read, can end differently in Node when a socket read splits
them at the wrong byte (the binary parses the body as one read); and with the
application's own logger, Nest's `ExceptionHandler` entry of a start the ExceptionsZone
ends is the binary's own line, as M15's `ExceptionsHandler` line is. A request target with
a `#` fragment or in absolute-form (`GET http://host/path`, sent only by proxies and raw
clients, never by browsers, `curl` or `fetch()`) reaches the application as its path and
query alone, since the HTTP layer (hyper) drops the fragment before any code runs:
`req.url`, the text of Nest's 404 (`Cannot GET /nope#x`), the `Location` of a static
directory redirect for a target with a fragment (`/static/docs/#x` in Node,
`/static/docs/` in the binary) or an absolute-form target with user info, a host holding
`%`, `'` or `;`, or a backslash in the path (Node's `url.parse()` reads those
differently and routes another path), an absolute-form target whose port is not digits,
whose authority holds `[`, `]`, `#` or a second `:`, or whose host is empty (Node and the
binary route or refuse it differently), Swagger UI's page for `/docs#/` and, from
`@nestjs/platform-express` 12.7.0, the 404 that `serveFiles()` gives a static or
swagger-ui-dist file whose fragment is not in plain form (`/docs/swagger-ui.css#/..`)
differ from Node's; routing and everything read through `parseurl` (`req.path`,
`req.query`, parameters) are the same for other targets (a plain host, a digit or empty
port; an empty path reads as `/`), and a static directory redirect
keeps an absolute-form target's scheme and host as Node does. A raw `<` or `>` in the
request target, a backtick in its path or a `"` in its query (curl sends them as typed,
browsers percent-encode them) gets an empty `400` from the binary where Node routes the
request, since hyper refuses those bytes; a raw control or non-ASCII byte (or, in an
absolute-form authority, a printable byte both refuse) gets `400` from both, with `Content-Length: 0` from the binary only (all releases,
[known differences](docs/diagnostics.md#known-differences)).

### Differential test

Against NestJS 12.6.3 / `@nestjs/platform-express` on Express 5.3.0 (and once against
12.6.2, then the floor of the Nest core range, at 0.2.1: 656/656 in both modes,
[how](docs/architecture.md#version-policy); since M16 at the floors 12.5.0 and swagger
12.1.2 too, by the `floor` drift job: 4,327/4,327 in 53 apps in both modes at `0c6aa64`,
[Releases before a fix](docs/diagnostics.md#releases-before-a-fix)); status, headers and
body byte for byte, after the normalization in [docs/difftest.md](docs/difftest.md#normalization):

| `difftest/apps/` | Milestone | Cases matched |
|---|---|---:|
| `hello-world` | M0 | 29/29 |
| `params` | M1 | 104/104 |
| `di` | M2 | 45/45 |
| `async` | M3a | 46/46 |
| `pipeline` | M3b | 59/59 |
| `providers` | M4 | 43/43 |
| `bootstrap` | M4 quick wins | 56/56 |
| `serve-static` | M5 | 60/60 |
| `cache-manager` | M5 | 60/60 |
| `event-emitter` | M5 | 42/42 (stdout compared) |
| `nest-new` (the `nest new` scaffold, unchanged) | M9 | 18/18 |
| `observe` (`@nestjs/observe` without `instrument`) | M9 | 15/15 |
| `config` | M9 | 76/76 |
| `config-override` | M9 | 10/10 |
| `config-ignore` | M9 | 6/6 |
| `bootstrap-forms` (`const` arrow bootstrap, `const`s, `Number(PORT)`, computed prefix) | M9, 0.3.0 | 12/12 |
| `bootstrap-imported` (the bootstrap imported from another file) | M9, 0.3.0 | 6/6 |
| `cors-default` (`app.enableCors()`, host from the environment, `.catch()`) | M9, 0.3.0 | 16/16 |
| `cors-options` (the `cors` option: origins, methods, headers, credentials, max age) | M9, 0.3.0 | 19/19 |
| `cors-continue` (`origin: true`, `preflightContinue`) | M9, 0.3.0 | 16/16 |
| `cors-fixed` (one fixed origin, `optionsSuccessStatus`) | M9, 0.3.0 | 16/16 |
| `bootstrap-config` (port and host from `ConfigService`, `app.get()` of a provider, `Logger`) | M9, 0.3.0 | 7/7 |
| `bootstrap-logger` (`logger` levels, `useLogger()`, the static `Logger`) | M9, 0.3.0 | 4/4 |
| `params-custom` (`createParamDecorator()`, `ParseUUIDPipe`, parse-pipe options) | M10, 0.4.0 | 80/80 |
| `logger-providers` (`Logger` fields of providers and controllers) | M10, 0.4.0 | 10/10 |
| `syntax` (`?.`, destructuring, defaults, spreads, loops, `switch`, `typeof`, `instanceof`) | M10, 0.4.0 | 68/68 |
| `module-scope` (module `const`s, enums, functions, constructor bodies, getters, statics, inheritance) | M10, 0.4.0 | 31/31 |
| `exceptions` (`try`/`catch`/`finally`, `throw new Error()`, caught errors) | M10, 0.4.0 | 62/62 |
| `req-res` (`@Req()`, `@Res()` with and without `passthrough`) | M10, 0.4.0 | 72/72 |
| `swagger` (`@nestjs/swagger`'s decorators, DTOs under `ValidationPipe`; since 0.5.0 the M11 argument forms) | M10, 0.4.0 | 35/35 |
| `jwt` (`JwtModule`, `JwtService`, factories with `ConfigService`, `payload.sub`) | M11, 0.5.0 | 65/65 |
| `passport` (passport-jwt and passport-local strategies, `AuthGuard` and its subclasses, a JWT login) | M11, 0.5.0 | 121/121 |
| `caught-errors` (caught errors read and printed by `Logger` and `console`) | M11, 0.5.0 | 71/71 |
| `stdlib-strings` (string, number and `Math` methods, `Number.*`, the URI functions) | M12, 0.6.0 | 252/252 |
| `stdlib-date` (`Date`, under `TZ=UTC`) | M12, 0.6.0 | 317/317 |
| `stdlib-collections` (`Map`, `Set`, live iteration, `Array.from`) | M12, 0.6.0 | 387/387 |
| `stdlib-arrays` (array methods with callbacks, V8's sort, `Object.*`, `JSON`) | M12, 0.6.0 | 670/670 |
| `stdlib-node` (`node:crypto`, `Buffer`, `node:path`, `URL`, `Promise.allSettled`/`race`) | M12, 0.6.0 | 895/895 |
| `orm-typeorm-basic` (`forRootAsync()` with `ConfigService` and a URL, `DataSource.query()`, node-pg's value types) | M13, 0.7.0 | 27/27 |
| `orm-typeorm-root` (`forRoot()` from `process.env`, `@InjectDataSource()`, queries in lifecycle hooks, the pool closed at shutdown) | M13, 0.7.0 | 7/7 |
| `orm-typeorm-read` (entities, `forFeature()`, `@InjectRepository()`, the find methods and operators) | M13, 0.7.0 | 49/49 |
| `orm-typeorm-write` (`create`, `merge`, `save`, `insert`, `update`, `delete`) | M13, 0.7.0 | 39/39 |
| `orm-typeorm-migrate` (`migrationsRun` with migration classes and a `__dirname` glob) | M13, 0.7.0 | 6/6 |
| `orm-typeorm-qb` (query builders: selects, joins, paging, counts, raw results, builder writes) | M13, 0.7.0 | 50/50 |
| `orm-prisma-read` (a `PrismaClient` subclass with adapter-pg, `$connect`/`$disconnect`, model reads, filters, DateTime, Json, enums) | M14, 0.8.0 | 36/36 |
| `orm-prisma-relations` (`include`, nested `select`, relation filters, `_count`, `aggregate`, `groupBy`, Decimal, Bytes) | M14, 0.8.0 | 62/62 |
| `orm-prisma-write` (writes, nested writes, value generators, `PrismaClientKnownRequestError`, raw SQL) | M14, 0.8.0 | 56/56 |
| `orm-prisma-tx` (interactive transactions: isolation levels, `maxWait`, `timeout`, rollbacks) | M14, 0.8.0 | 27/27 |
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
| `swagger-setup` (every artifact of `setup()`: HTML, init script, JSON, YAML, swagger-ui-dist files with 304/206/416/`HEAD`, the stock-file guard, a prefixed and an env-gated setup, the compiler plugin) | M16, 0.10.0 | 76/76 |
| `sample-11-swagger` (nestjs/nest's `11-swagger`, its sources unchanged but the port) | M16, 0.10.0 | 22/22 |
| `multer` (the interceptors, module options, limits and errors, `ParseFilePipe`; since M16b `FileTypeValidator` reading the bytes) | M16, 0.10.0; M16b | 109/109 |
| `sample-29-file-upload` (nestjs/nest's `29-file-upload`; since M16b its sources unchanged but the port) | M16, 0.10.0; M16b | 20/20 |
| `einvoice-nest` (e-invoice-eu's Nest layer, its library calls replaced by application code) | M16, 0.10.0 | 28/28 |
| `sample-19-auth-jwt` (nestjs/nest's `19-auth-jwt`, its sources unchanged but the port) | M16, 0.10.0 | 24/24 |
| **total** | | **4708/4708** |

`node difftest/wiring.mjs` matches Nest's startup error on **16/16** wiring fixtures,
`node difftest/shutdown.mjs` Nest's shutdown hook output and exit on **3/3** signals,
`node difftest/observe.mjs` the log lines `@nestjs/observe` adds on **6/6** checks (its
notice, the trace ids and the "no spans" errors against real Nest, and three startup
refusals), `node difftest/startup.mjs` (since 0.3.0) what `main.ts` does on **93/93**
scenarios over 21 apps (`bootstrap-quiet` has scenarios only; M15 added 17, M16 25): whether the app listens,
on which host, the exit status of a failed start, its stdout, its stderr and its `Logger`
lines against real Nest's, and `node difftest/logs.mjs` (M10) the lines of the
application's `Logger` fields and Nest's `ExceptionsHandler` at startup and per request on
**11/11** runs (four log-level settings of `logger-providers`, `exceptions`, and, since M11,
`caught-errors`, the `@OnEvent` listener errors of `event-emitter` and the `ExceptionsHandler` lines of `passport`;
since M15 the application's own logger of `bootstrap-app-logger` and the lines of
`middleware`; since M16 `einvoice-nest`'s interceptor lines over multipart requests). All
six give the same results in engine mode, the default, and with
`--native` (4708/4708, 16/16, 3/3, 6/6, 93/93, 11/11 each, at `6102550`, macOS arm64,
Node.js 26.15.0). Each app since M10 came with negative controls: a behaviour broken on
purpose made its cases fail (for example `exceptions` 48/62 with `finally` skipped after a
`return` and `instanceof` ignoring the class itself, `req-res` 67/72 with no `304` from
`res.send`, `swagger` 24/29 with `ValidationPipe` not defining a DTO's declared fields,
`passport` 23/86 with the bearer scheme compared case-sensitively, `caught-errors` 70/71
with an error's name split at the wrong `": "`, `stdlib-collections` 338/387 with iteration
over a snapshot, `stdlib-arrays` 637/670 with TimSort's gallop threshold changed, `stdlib-node`
869/895 with HMAC-SHA256 computed with SHA-224, `orm-typeorm-basic` 22/27 with `Date`
parameters written with a `+01:00` offset, `orm-typeorm-write` 32/39 without the default
columns in `RETURNING`, `orm-typeorm-qb` 49/50 without the primary key in the order of
paginated joins, `orm-prisma-read` 8/36 with the SQL placeholders numbered from 2 and 35/36
with the literal query compiled instead of the parameterized one, `orm-prisma-relations`
59/62 with `groupBy`'s keys before the aggregates, `orm-prisma-write` 52/56 without the
client's internal transaction, `orm-prisma-tx` 21/27 with `COMMIT` instead of `ROLLBACK`
after a throw, `bootstrap-code` 0/14 with `enableCors()` not mounted and 0/14 with
`credentials` off, `express-settings` 0/47 with `x-powered-by` ignored, `express-defaults`
12/13 (at the time) with the `trust proxy` hop count off by one, `middleware` 26/36 (at the
time) with helmet's removals ignored, the mount path not stripped and falsy `j:` cookies
parsed, and `startup.mjs` 0/5 for the application's logger with `InstanceLoader`'s text
changed and a controller's line without the prefix; M16's `zone-abort` 3/7 with the
handler run instead of exit 1 and the two zone apps 5/13 without the flush, `einvoice-nest`
22/28 with `array[i] = v` a no-op and 27/28 with `send(Buffer)` as JSON, `multer`'s and
`swagger-setup`'s refused forms in `tests/multer.rs` and `tests/swagger_setup.rs`; M16b's
`sample-29-file-upload` 16/20 with the detected type's message changed and `multer` 101/109
with that and `overrideMimeType` ignored), and was restored ([docs/difftest.md](docs/difftest.md#current-result)). Responses that carry a JSON Web
Token are compared by verifying the token with the case's secret and comparing its header
and claims, `iat` aside, and its lifetime (`exp - iat`), not by masking it
([docs/difftest.md](docs/difftest.md#json-web-tokens)). The config apps run both servers in the
app's directory, with variables of the process from `difftest/cases/<app>.env.json`
([docs/difftest.md](docs/difftest.md#variables-of-the-process)); `stdlib-date` and the
ten `orm-*` apps run both under `TZ=UTC`. Each `orm-typeorm-*` and `orm-prisma-*` app
declares a database (`difftest/cases/<app>.db.json`; the Prisma apps' client is written by
`prisma generate` from the app's schema before the oracle build, and identifiers the
client generates at random, cuids and UUIDs, are masked only in their exact format): the
runner starts one PostgreSQL 18.7 per run
(npm `embedded-postgres`, the same binaries locally and in CI), gives each server a fresh
copy of the app's seeded database behind a recording proxy, and after the cases compares
the two statement logs and a dump of the tables, which count as two more cases
([docs/difftest.md](docs/difftest.md#a-database)).
`crates/nest-ultrafast-runtime/tests/js_semantics.rs` compares the runtime's JavaScript
semantics (number formatting, `JSON.parse` errors, property order, `+`, query and body
parsing, `console.log` formatting) with a real Node.js process on thousands of generated
inputs; since M12 `builtins.rs`, `dates.rs`, `collections.rs`, `arrays.rs` and `node.rs` do
the same for the standard library calls (`builtins.rs`, `arrays.rs` and `node.rs` also
under Node 22, CI's Node). Since M16b `file_type.rs` compares the file-type port with
`fileTypeFromBuffer()` on 92,543 inputs and `file_type_inflate.rs` its inflater with
Node's `DecompressionStream('deflate-raw')` on 150,000 streams, under Node.js 26.15.0 and
22.24.0, with no difference.

### Corpus: the nestjs/nest samples

All 39 apps under `sample/` in nestjs/nest at commit
[`41d2d06`](https://github.com/nestjs/nest/tree/41d2d064e13c48999ef71f60cbefd6e549b88012/sample),
built unchanged by `node corpus/run.mjs` in both modes (`--mode engine|native|both`,
default both). Recorded in [`corpus/results.json`](corpus/results.json): **8/39 build,
6 match** in engine mode and in native mode, app by app the same, with the same located
diagnostics for the 31 that do not build (5/39 and 3 before M5, 1/39 at M4 and M3b).
The M9 rerun changed no status: `@nestjs/config` now translates in `39-file-storage`,
which still needs `@nestjs/storage`, multer and more, and six apps report other
diagnostics than before ([what M9 changed](corpus/README.md#what-m9-changed)).
M16 (0.10.0) and M16b have not run the sample corpus again (it binds port 3000); `check
--json` on all 39 at `7394b20` (Node.js 26.15.0) passes for 11: the 8 below,
`11-swagger` and `19-auth-jwt` (since M16), whose sources run as the difftest apps
`sample-11-swagger` (22/22) and `sample-19-auth-jwt` (24/24) in both modes, and
`29-file-upload` (since M16b, on `main`), whose sources run unchanged but the port as
`sample-29-file-upload` (20/20). Before M16b (`56d7118`) it stopped at its two
`FileTypeValidator`s (2 `NU0003`).

| App | Status (engine and native) | Cases |
|---|---|---:|
| `01-cats-app` | matches | 20/20 |
| `20-cache` | matches | 15/15 |
| `21-serializer` | matches | 12/12 |
| `24-serve-static` | matches | 23/23 |
| `25-dynamic-modules` | matches (random ids masked) | 15/15 |
| `30-event-emitter` | matches (listener's `console.log` compared) | 17/17 |
| `08-webpack`, `34-hmr-esm` | builds; the real apps exit right after listening (`module.hot` in an ES module), so there is nothing to compare | - |
| the other 31 | unsupported: located diagnostics, none crashes | - |

Of the 31, 28 need the runtime of a package (TypeORM, Mongoose, Sequelize, GraphQL,
microservices, websockets, Fastify, Swagger, `@nestjs/jwt`, Bull, `@nestjs/schedule`,
multer, ...) and 3 need larger core features (a Babel build, a standalone application
context, server-sent events). Diagnostic codes by the number of apps that hit them:
`NU0005` 16, `NU0004` 13, `NU0006` 11, `NU0001` 10, `NU0007` 8, `NU0003` 4, `NU0000` 3,
`NU0008` 3. App by app: [corpus/README.md](corpus/README.md#what-blocks-the-31-unsupported-apps).

CI's corpus guard rebuilds every app committed as `matches` from a fresh `results.json`,
in engine mode and with `--native`, and fails unless each still matches on every case in
each mode it was committed as matching in.

### Corpus: real NestJS apps from GitHub

The samples show one feature each; the [real-app corpus](corpus/real/README.md) measures
nest-ultrafast against **42 real NestJS applications** from GitHub (products and
services, MIT 18, AGPL-3.0 14, Apache-2.0 7, GPL-3.0 1, NOASSERTION 2), pinned by
commit in [`corpus/real/apps.toml`](corpus/real/apps.toml) with their license, Nest major
and packages, and fetched into a cache outside this repository (since M15
`~/.cache/nest-ultrafast/corpus-real`; `NEST_ULTRAFAST_REAL_CACHE` or `run.mjs --cache
<dir>` move it, and a guard refuses a cache under a `node_modules` that holds types or
packages the apps import): none of their source is in this repository. The **20 Nest 12 apps** are measured as they are; the **22 Nest 11 apps** with
only their `@nestjs/*` versions bumped to Nest 12 (no source or tsconfig change), marked
`upgraded`. `node corpus/real/run.mjs` installs each app and runs
[`check --json`](#check-without-building) on it as it is, the drop-in number, and where
that stops at `NU0000` also the app's own `tsc --noEmit` on the tsconfig `nest build`
uses, to tell an app that does not type-check from one that type-checks with its own
TypeScript but not with nest-ultrafast's. It builds where the check passes. (The earlier
second pass, `ts6-config`, which edited compiler options, is retired: the frontend now
reads a TypeScript 5 tsconfig with TypeScript 5's rules itself.) Every result is in
[`corpus/real/results.json`](corpus/real/results.json), measured at `a68bfa5` (M16's last
build commit, on `main`) on 2026-12-17 on macOS arm64, Apple M5, 32 GB, Node.js 26.13.0
(4 minutes 37 seconds with cached installs, about an hour cold).

**0 of 42 build, as before.** 41 were measured and stop at `check` with located
diagnostics, all from the frontend: none reached the wiring check or the lowering, so none
was built or compared with real Nest. One (competition-factory-server) is an
`install_error`: its pnpm overrides link to sibling checkouts of the author's.

**M16 (0.10.0): 11,300 → 11,205 diagnostics, e-invoice-eu 32 → 12.** Before is
`results.json` measured at `920252b` (committed at `4582fe2`), after is `a68bfa5`, a clean
tree with the same installed versions, counted by code, message and location
([corpus/real/README.md](corpus/real/README.md#m16-e-invoice-eus-nest-layer-before--after)).
**21 apps still reach their modules**, the same 21, and the bootstrap's diagnostics went
from 296 to 262 (`NU0006` 146 to 114). 307 sites went (47 reported again on the same line,
so 260 cleared) and 212 appeared, most behind code that compiles further now:

| slice | cleared | where |
|---|---:|---|
| floors 12.5.0 / 12.1.2 | 4 | e-invoice-eu 2, kan, invoicerr |
| ExceptionsZone | 0 | behaviour only |
| Swagger setup, `array[index]` reads | 90 | setup fully cleared in 6 apps (bloom-backend, drive-server-wip, e-invoice-eu, openclockwork, orderrestro, pwa-rss-reader) |
| multer, `@UploadedFile(s)` | 33 | 7 apps |
| e-invoice-eu's Nest forms | 127 | 133 request reads went corpus-wide |
| bodies that compile further | 6 | |

782 sites changed code without moving: an `NU0004` whose callee a library declares is now
an `NU0010` naming the package (73 packages in 24 apps: sequelize 331, @shipkeep/domain 78,
nestjs-pino 59, uuid 38, ...). e-invoice-eu's 12 are all such refusals: `@e-invoice-eu/core`
8 (three `new` of its classes, three calls of its format service, two schema constants),
ajv 2 (`instanceof ValidationError`), valibot 1 (in `validate`) and js-yaml 1; its
`main.ts` has none. Swagger setup is left in 15 apps (27 diagnostics, 60 in 21 before),
for forms the build refuses on purpose: arguments computed at startup, a document a helper
returns or the application changes, and siftgate's `operationIdFactory` function. The
largest blockers now: "this call is not supported yet" (1,564 in 24 apps), library
refusals (804 in 24), package decorators (`NU0001`, 837 in 17), Prisma clients other than
7.10.1 (957), and for M17 `@nestjs/schedule` (24 apps) and `@nestjs/throttler` (18). Still
0 of 42 build.

**M15: 7 → 21 apps reach their modules.** Before is `results.json` at `969caaf` (the
cache moved outside the repository, committed at `03d825e`), after is `920252b`, a clean
tree with the same installed versions, counted by code, message and location
([corpus/real/README.md](corpus/real/README.md#m15-bootstrap-code-in-maints-before--after)).
Reading the bootstrap as application code let 14 apps past `main.ts`, and their module
diagnostics are counted for the first time:

| App | first stop | diagnostics | bootstrap-stage |
|---|---|---:|---:|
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

A "bootstrap-stage" diagnostic is an `NU0006` or any diagnostic in `main.ts`. 290 such
sites went, 109 of them reported again on the same line with a precise message, so 181
were cleared against the scope report's estimate of about 185 to 195 (B1, the bootstrap as
code, 138; B2, Express's layer, 22; B3, the application's logger, 1, since 7 of its 8 came
back as precise refusals of forms Nest's injector order decides; B4, middleware, 20); 264
appeared, 153 of them in code the old reader never reached. The 7 apps still in `main.ts`
use another HTTP adapter (bookorbit, multiwa and report-daily on Fastify, lemuria and
nest-admin on `@nestjs/platform-node`) or never call `NestFactory.create()` with a module
the build knows (invoicerr's `createApp(module = AppModule)`, goat-it-api). twenty keeps
its 70,717 `NU0000` (82,017 with it). **How "reaches its modules" is counted changed**
(a call accepted for M15): since the bootstrap and every function it calls are compiled as
application code, an `NU0004` in a helper file no longer proves the modules were read, so
`analyze.mjs` now counts only the codes the module reader alone reports (`NU0001`,
`NU0002`, `NU0003`, `NU0005`, `NU0007`) outside files with an `NU0006`. The earlier rule
would say 25 (the B nodes' recounts said 26 under it); the frontend reads the modules
exactly when the bootstrap reaches `NestFactory.create(RootModule)`, which the new rule
follows, and the before side stays 7 under either. What is left in the bootstrap, ranked
by apps: Swagger setup 61 in 22 apps (18 of the 21 module-reaching ones; M16), version
floors in `main.ts` 23 in 17 apps, other bootstrap code (Node I/O, timers, package calls)
127 in 24, logger forms 15 in 11, `process.on()`/`process.exit()` 17 in 10, provider
calls from the bootstrap 14 in 7, exception filters and versioning 9 in 8, other adapters,
views and WebSockets 17 in 7, handlers that read the error 7 in 6, middleware packages
(express-rate-limit, compression, pino) 6 in 3. In the newly reaching apps' modules,
"this call is not supported yet" leads (2,122 in 14 apps), then package decorators
(`NU0001`, 813), methods of package-created objects (`NU0007`, 614) and orderrestro's 612
Prisma 6.19.3 refusals. Still 0 of 42 build.

**M14: 836 → 762 diagnostics in the 7 apps that reach their modules (−74, −9%).**
Before is `results.json` at `4119e9d` (M13's measurement, the same file as 0.7.0's), after
is `57473f4`, counted by code, message and location
([corpus/real/README.md](corpus/real/README.md#m14-prisma-7-before--after)):

| App | before | after |
|---|---:|---:|
| e-invoice-eu | 29 | 29 |
| pwa-rss-reader | 20 | 20 |
| veganify-api | 64 | 64 |
| nestjs-boilerplate | 69 | 69 |
| canvhq | 149 | 82 |
| scrape-dojo | 226 | 226 |
| openclockwork | 279 | 272 |
| **total** | **836** | **762** |

Only the two Prisma apps changed. canvhq runs Prisma 7.10.1: 88 sites went, all Prisma
(74 model calls on `this.prisma` and `tx`, 10 `$transaction` callbacks, 3 tagged
`$queryRaw` templates and `extends PrismaClient`), 4 of them the same expression reported
again on the same line, precisely (a query inside `Promise.all([...])` or returned by a
method that is not async, which Prisma would not run), so 84 were cleared against the
scope report's estimate of 67. 21 sites surfaced (24%, within the estimated 22-27%): 14
core (5 `throw` without `new`, `in` twice, `**`, computed keys, a caught error passed to a
function, a variable a `$transaction` callback reads that its method reassigns, ...) and
3 uses of the Prisma client as a value, so canvhq's net is −67. openclockwork runs Prisma
6.19.3, which M14 refuses by version: 177 sites went and 170 appeared, 96 on the same line,
now "the generated Prisma client is from Prisma 6.19.3 ...; nest-ultrafast supports exactly
Prisma 7.10.1"; nothing of it runs (−7). The other 34 apps went from 633 to 640: 3
`@prisma/client` values at a file's top level are now refused precisely, and 4 `NU0000`
come from where the cache lived, not from nest-ultrafast: `corpus/.cache/real` was inside
this repository until M15 moved it out, TypeScript prefers a typed package in a parent `node_modules` over an
untyped one next to the app, and the M14 difftest apps added `prisma`, `@types/pg` and
lodash's types to the repository's `node_modules` (dyrectorio, tooljet and hoppscotch;
dyrectorio's own `tsc` now fails the same way). Moving the cache outside the repository
removed them (M15's first slice, re-measured at `969caaf`). What is left in the 7 apps, by what each diagnostic is about (M13's
heuristic, rewritten; on the `4119e9d` file it gives M13's Prisma, `main.ts`, regular
expression and function-value rows exactly and the others within 14): core language, Nest
and app code 265, Prisma 191 (openclockwork's Prisma 6.19.3 183, canvhq 8), other packages
83, TypeORM leftovers 46, `main.ts` 46, regular expressions 34, Node I/O 34, other
built-ins and async forms 26, function values passed to app methods 24, timers 8, `Intl`
(refused) 5. Still no app reaches 0.

**M13: 905 → 836 diagnostics in the 7 apps that reach their modules (−69, −8%).**
Before is `results.json` at `74bf5e1` (M12's measurement, the same file as 0.6.0's), after
is `4119e9d`, counted by code, message and location
([corpus/real/README.md](corpus/real/README.md#m13-postgres-and-typeorm-before--after)):

| App | before | after |
|---|---:|---:|
| e-invoice-eu | 29 | 29 |
| pwa-rss-reader | 44 | 20 |
| veganify-api | 64 | 64 |
| nestjs-boilerplate | 68 | 69 |
| canvhq | 149 | 149 |
| scrape-dojo | 272 | 226 |
| openclockwork | 279 | 279 |
| **total** | **905** | **836** |

The scope report expected the four slices to clear the 120 TypeORM diagnostics it found
(pwa-rss-reader 25, scrape-dojo 95). All 120 went and nothing else did; 7 of them are the
same expression reported again on the same line with a precise message (6
`DataSource.getRepository()`), so 113 were cleared. 51 sites surfaced (43%), 46 of them
TypeORM forms the slices refuse precisely: 26 module options (scrape-dojo's factory picks
sql.js, MySQL or Postgres options from `DB_TYPE`, and only the postgres driver is
reproduced), 12 column `transformer`s, 6 `getRepository()`, 2 non-literal column defaults.
So the net is −69 where the scope report expected about −88 to −94. scrape-dojo counts
only because the pg floor went down to 8.21.0, the version it installs. The other 34 apps
went from 629 to 633 (4 TypeORM values at a file's top level, now refused precisely), with
the same first stops. What is left in the 7 apps, by what each diagnostic is about (a
heuristic: attributed package, message and source line): Prisma 285 (canvhq 89,
openclockwork 196; then pending the owner's decision), core language, Nest and app code 238, other
packages 97, TypeORM leftovers 51, `main.ts` 46, regular expressions 34, Node I/O 30,
function values passed to app methods 24, other built-ins and async forms 18, timers 10,
`Intl` (refused) 3. Still no app reaches 0.

**M12: 1,042 → 905 diagnostics in the 7 apps that reach their modules (−137, −13%).**
Before is `results.json` at `db01ad0` (M11's measurement, the same file as 0.5.0's),
after is `74bf5e1`, counted by code, message and location
([corpus/real/README.md](corpus/real/README.md#m12-javascript-standard-library-before--after)):

| App | before | after |
|---|---:|---:|
| e-invoice-eu | 29 | 29 |
| pwa-rss-reader | 44 | 44 |
| veganify-api | 67 | 64 |
| nestjs-boilerplate | 69 | 68 |
| canvhq | 159 | 149 |
| scrape-dojo | 349 | 272 |
| openclockwork | 325 | 279 |
| **total** | **1,042** | **905** |

289 sites went; 24 of them are the same expression reported again on the same line with a
precise message (18 regular expressions), so 265 were cleared against the scope report's
estimate of 266 for the five slices built, app for app within one. 152 sites surfaced that
the removed ones hid (53%; M11: 22%): a standard library call was mostly the first stop of
a body that goes on to use Prisma (54 of the 152), regular expressions (32) and Node I/O
(13), so the net is −137 where the scope report expected about −210 to −225 for all six
slices. Every change is `NU0004` (846 → 709); the other 34 apps are unchanged (629). What
is left in the 7 apps, by what each diagnostic is about (a heuristic: attributed package,
message and source line): Prisma 285, core language, Nest and app code 232, TypeORM 125,
other packages 94, `main.ts` 46, regular expressions 34, Node I/O 29, function values
passed to app methods 24, other built-ins and async forms 23, timers 8, `Intl` (refused) 5.
"This call is not supported yet" is 397 of the 905 (44%), 270 of them Prisma and TypeORM
calls.

**M11: 1,095 → 1,042 diagnostics in the 7 apps that reach their modules (−53, −5%).**
Before is `results.json` at `544d7df` (M10's measurement, released in 0.4.0), after is
`db01ad0`, counted by code, message and location
([corpus/real/README.md](corpus/real/README.md#m11-auth-before--after)):

| App | before | after |
|---|---:|---:|
| e-invoice-eu | 29 | 29 |
| pwa-rss-reader | 44 | 44 |
| veganify-api | 69 | 67 |
| nestjs-boilerplate | 84 | 69 |
| canvhq | 160 | 159 |
| scrape-dojo | 378 | 349 |
| openclockwork | 331 | 325 |
| **total** | **1,095** | **1,042** |

68 sites went (the scope report expected 59 to 61 for this run's slices): 37 of
`@nestjs/jwt` and `@nestjs/passport` (`JwtService` calls and injections, classes that
extend `PassportStrategy()`/`AuthGuard()`, the guards, the dynamic modules), 23 caught
errors (18 reads of `message`, 3 `Logger` arguments, 2 other uses), and 8 reads of
`payload.sub`, `sort` and `search` on values typed `any`. 15 surfaced that the removed ones
hid (22%; M10: 27%), 5 of them "this call is not supported yet". No app reaches 0, as
estimated, and none passes the check. In the other 34 apps the swagger argument fix took
`NU0010` from 302 to 39 (all their diagnostics 892 → 629): mdm-api 205 → 9, idenplane
93 → 53, multiwa 27 → 11; no first stop moved. What is left in the 7 apps, ranked: "this
call is not supported yet" 548 (53%: the JavaScript standard library, Prisma and TypeORM),
`new` of a class of a package or of JavaScript 90, functions other than the callbacks of
`find`/`findIndex`/`filter`/`map` 84, `main.ts` statements 36, decorators and guards 24.

**M10: 1,992 → 1,095 diagnostics in the 7 apps that reach their modules (−45%).** Before
is `results.json` at `1012db9` (0.3.0's measurement), after is `544d7df`, counted from
every diagnostic of both files by code, message and location
([corpus/real/README.md](corpus/real/README.md#m10-before--after-for-the-7-apps-that-reach-their-modules)):

| App | before | after |
|---|---:|---:|
| e-invoice-eu | 50 | 29 |
| pwa-rss-reader | 59 | 44 |
| veganify-api | 111 | 69 |
| nestjs-boilerplate | 118 | 84 |
| canvhq | 229 | 160 |
| scrape-dojo | 601 | 378 |
| openclockwork | 824 | 331 |
| **total** | **1,992** | **1,095** |

By code: `NU0001` 503 → 37 (415 of them `@nestjs/swagger` decorators), `NU0003` 366 → 10,
`NU0007` 104 → 63, `NU0004` 913 → 874, `NU0010` 9 → 14. No other app got past `main.ts`,
and none passes the check. 1,262 sites lost their diagnostic (795 core sites against the
scope report's estimate of 807, the 415 swagger decorators, and 52 uses of a guard that
`extends AuthGuard('jwt')`, now reported once at its class for `@nestjs/passport`).

**Newly surfaced, as expected.** `NU0004` reports only the first unsupported construct of
a method body, and a rejected parameter hid a handler's whole body, so 364 sites have a
diagnostic now that had none (344 of them `NU0004`); `NU0004` is 80% of what is left. The
most frequent new ones, which the next run works from:

| # | sites | apps | message |
|---:|---:|---:|---|
| 1 | 187 | 7 | this call is not supported yet |
| 2 | 29 | 5 | `new` of a class of a package or of JavaScript |
| 3 | 28 | 2 | functions other than the callback of `find`/`findIndex`/`filter`/`map` |
| 4 | 18 | 3 | `err.message` of a caught error that is not known to be an `HttpException` |
| 5 | 15 | 2 | an injected provider used other than by calling its methods |
| 6 | 13 | 1 | methods of a class created with `new` |
| 7 | 8 | 1 | `process.env` other than `process.env.NAME` |
| 8 | 8 | 2 | iterating a `Map` or `Set` |

"This call is not supported yet" is 554 of the 1,095 (51%): the Prisma client 133,
methods of strings, arrays, `Map`/`Set`, `Date` and `RegExp` 132, TypeORM 92, other
packages 69, JavaScript and Node globals 49, Node's built-in modules 40, other 39 (a
heuristic by callee). The JavaScript standard library and the two ORMs are most of the next
wall. In the 34 other apps no first stop moved; the whole-program checks of
`@nestjs/swagger`'s decorator arguments and of compiler plugins add 291 `NU0010` there,
some of them likely over-rejections (string concatenations in a `description`, a `const`
read through an `export *` barrel) for the next run to look at.

**The 0.3.0 round.** What changed from the first measurement (`results.json` at
`5858dd0`) to `1012db9`, from
[corpus/real/README.md](corpus/real/README.md#the-030-round-1012db9-against-5858dd0):

| Where the drop-in check stops | before | before, pass ts6-config | now |
|---|---:|---:|---:|
| install failed | 1 | 1 | 1 |
| `NU0000`, the app's own `tsc` fails too | 11 | 11 | 12 |
| `NU0000`, the app's own `tsc` passes | 13 | 4 | 1 |
| `NU0008`: project layout | 3 | 4 | 0 |
| `main.ts` diagnostics only (`NU0006`, `NU0010`) | 14 | 22 | 21 |
| module diagnostics (the modules were read) | 0 | 0 | 7 |
| `NU0006` diagnostics, in all apps | 68 | 172 | 301 |
| past the frontend, builds | 0 | 0 | 0 |

What the data says, from [corpus/real/README.md](corpus/real/README.md#results):

- **TypeScript 5 is no longer the wall.** Of the 13 apps whose own `tsc` passed but which
  stopped at `NU0000`, 12 now get past it (the retired ts6-config pass got 9). The one
  left, dyrectorio, has one error (`TS2339` on `never`) that TypeScript 6's checker
  reports and its own 5.9.3 does not; no compiler option turns it off, and the
  diagnostic's help says so. The other 12 at `NU0000` fail their own `tsc` too (10
  upgraded apps after the Nest 12 bump, immich, twenty).
- **`NU0008` is gone.** swetrix (a Nest monorepo project), goat-it-api and ghostfolio
  (solution-style tsconfigs) are read the way `nest build` reads them.
- **`main.ts` is where most apps stop now**, and what the fixes uncovered is in the
  numbers: 28 apps have `NU0006` diagnostics (14 before), 301 of them (68), partly because
  the reader now lists every statement instead of stopping at the call form. New top
  blockers there: other code in `bootstrap()` (21 apps: Swagger setup, helper calls,
  conditions), Express middleware and settings (9), entry-file statements (7), the
  `rawBody` and `logger` create options (6), `useStaticAssets` (4), signal handling (4),
  `enableVersioning` (3). The 7 apps whose modules are read now meet the language subset:
  15 to 43 distinct core-feature blockers each (11 to 41 after M10) (`NU0004` statements and calls,
  `NU0007` constructor bodies and inheritance, `@Res()`/`@Req()`, `Logger` as a value).
- **Packages dominate.** At `1012db9` each app imported a median of 22 packages at run
  time that nest-ultrafast does not reproduce (5 `@nestjs/*`, 16 other npm packages), 454
  different ones in all (21 `@nestjs/*`, 23 third-party Nest integrations, 410 other npm
  packages), `@nestjs/swagger` first (32 of 41 apps). With its decorators supported since
  M10, the median is 21, and by apps blocked `@nestjs/schedule` leads with 24, then
  `@nestjs/jwt` 22, `@nestjs/throttler` 18 and `@nestjs/passport` 17. With `@nestjs/jwt`
  and `@nestjs/passport` supported (M11, at `db01ad0`) it is 20: `@nestjs/schedule` 24,
  `@nestjs/throttler` 18, `@nestjs/websockets` 13.
- **Package by package against interop, re-estimated at `544d7df`.** Fixing every known
  blocker in the order of apps blocked, no app reaches zero before the 100th fix, 1 does by
  the 100th and 3 by the 150th (the same at `1012db9`). If application code could call
  **any** npm package, 1 app reaches zero known blockers after 1 fix, 2 after 12, 2 after
  20, 3 after 30 and 8 after 50 (at `1012db9`: 1 after 2, then 2, 4, 6 and 10): the
  diagnostics M10 surfaced make the tail longer
  ([the tables](corpus/real/README.md#if-we-fixed-blockers-in-that-order-every-known-blocker)).
  At `db01ad0` (M11): still 1 app by the 100th fix and 3 by the 150th; with any npm
  package callable, 1 after 1 fix, 2 after 12, 3 after 20, 3 after 30 and 11 after 50, the
  same at `74bf5e1` (M12). At `4119e9d` (M13): still 1 by the 100th fix and 3 by the 150th;
  with any npm package callable, 1 after 1 fix, 2 after 8, 3 after 20, 3 after 30 and 10
  after 50. At `57473f4` (M14): still 1 by the 100th fix and 3 by the 150th; with any npm
  package callable, 1 after 1 fix, 2 after 7, 3 after 20, 8 after 50 and 10 after 75.
  At `920252b` (M15), with 14 more apps' module diagnostics known: no app by the 200th
  fix, 1 by the 300th; with any npm package callable, 1 after 20 fixes, 3 after 75, 4
  after 100 and 5 after 150.
  That second estimate is an **upper bound** for interop: it assumes every npm package
  runs. The [JS-interop spike](docs/design/js-interop-spike.md) found that a JavaScript
  engine embedded in the binary runs only pure packages: of those 410 npm packages, 120
  need Node's I/O (sockets, files, processes) and 5 are native addons, and only 1 of the
  41 apps calls nothing but pure or shimmable ones ([Roadmap](#roadmap)).
- **Nest 11 apps after the bump** all install, 13 of 22 with a fallback
  (`--legacy-peer-deps`, the engines check off; 2 of the 20 Nest 12 apps needed one); 20
  have a dependency whose peer range excludes the installed Nest or TypeScript, and 10
  fail their own `tsc` after the bump (an upper bound: the corpus does not measure them
  before the bump). Beyond that they hit the same blockers as the Nest 12 apps
  ([details](corpus/real/README.md#nest-11-apps-after-the-bump)).

Known blockers are a **lower bound**: `NU0000` and a `main.ts` the frontend cannot read
stop it before the rest, so the harness also counts the packages each app imports at run
time from its source. `results.json` keeps every diagnostic except TypeScript's own
errors past the first 200 per app, which it counts per TS code (the full list stays in
the cache). CI runs only the harness's tests
(`node --test corpus/real/test.mjs`, no network); the corpus itself needs the network and
about 47 GB of disk, more than a GitHub runner has, and is run by hand.

## Roadmap

1. ~~**M0**: the application shape: controllers, routes, `NestFactory.create()` +
   `listen()`.~~ Done.
2. ~~**M1**: request input (`@Param`, `@Query`, `@Body`, `@Headers`, parse pipes,
   `@HttpCode`, `@Header`) and handler logic.~~ Done.
3. ~~**M2**: dependency injection (providers, constructor injection, module imports).~~
   Done.
4. ~~**M3**: async handlers and services, `console.log` (M3a); pipes, `ValidationPipe`,
   guards and interceptors (M3b).~~ Done.
5. ~~Parity with nestjs/nest's `sample/01-cats-app`.~~ Done (20/20 corpus cases).
6. ~~**M4**: custom providers, `@Inject` tokens and dynamic modules of the application.~~
   Done.
7. ~~Bootstrap quick wins: `setGlobalPrefix`, `enableShutdownHooks`, `module.hot`,
   `ClassSerializerInterceptor` and `randomUUID()`.~~ Done (corpus 5/39 build, 3 match).
8. ~~**M5**: official packages, one module each.~~ Closed on 2026-12-15: the layer,
   `@nestjs/serve-static`, `@nestjs/cache-manager` and `@nestjs/event-emitter` (corpus
   8/39 build, 6 match). Later packages came with M10 and M11, in the order the real-app
   corpus showed; what M5 left out is under the next run below.
9. ~~**M6**: engine mode, `build --engine`: a prebuilt engine (runtime + bytecode VM) with
   the app's lowered program attached, no Rust toolchain needed.~~ Done (opt-in then):
   all ten difftest apps match in engine mode (531/531), with the wiring (14/14) and
   shutdown (3/3) checks, and the native backend prints its Rust from the same
   lowering.
10. ~~**M7**: engine mode is the default build; the cargo build stays as `--native`
    (`--engine` is accepted as a deprecated alias).~~ Done: the difftest, wiring and
    shutdown checks and the corpus run in both modes, in CI too (corpus 8/39 build,
    6 match in each), and [the benchmark](#benchmark) compares Node, native and engine.
11. ~~**M8**: distribution through npm as a devDependency: the `nest-ultrafast` package
    with a launcher and the frontend, prebuilt CLI and engine packages for six
    platforms, `nest-ultrafast check`, `build --target`, a release workflow that builds,
    packs, installs and tests every platform before publishing, and a
    [Docker example](examples/docker/README.md).~~ Done: 0.1.0 published on npm
    2026-12-14 ([docs/releasing.md](docs/releasing.md)).
12. ~~**M9**: real applications.~~ Closed on 2026-12-15 after three releases. Released in 0.2.0: the default `nest new` app builds and matches real Nest in both modes
    (`@nestjs/observe` unconnected, `NestFactory.create()` options), and
    `@nestjs/config` with `.env` files and `process.env` (difftest 15 apps, 656/656 in
    each mode; a CI workflow scaffolds a fresh app on every push and daily). The corpus
    stayed at 8/39 build, 6 match. Released in 0.2.1: the tested-range
    [version policy](#supported-packages) for every package and Nest core, and the
    daily drift workflow on the newest in-range versions. Released in 0.3.0: the
    [real-app corpus](#corpus-real-nestjs-apps-from-github), 42 GitHub
    apps pinned by commit, with `check --json` for it, and the round below. None of
    the 42 builds yet; making them build is what M10 to M14 and the next runs continue.

**This round (owner decision of 2026-12-14, from the real-app data), done and released
in 0.3.0:**

1. **Cheap fixes first, then the real-app corpus measured again.** Done:
   - tsconfigs written for TypeScript 5 are read with TypeScript 5's defaults and rules
     when the app installs TypeScript 5, and the `TS5069` bug (`declarationMap` kept under
     `composite: false`) is fixed ([NU0000](docs/diagnostics.md#nu0000-typescript-error));
   - the tsconfig and the entry file are chosen the way `nest build` and `nest start`
     choose them ([NU0008](docs/diagnostics.md#nu0008-project-setup)), and the frontend
     runs with a 16 GB heap limit (`NEST_ULTRAFAST_NODE_OPTIONS` replaces it);
   - the `main.ts` forms real apps use ([the list](#supported-nest-features)), difftested
     in both modes: 23 apps, 752/752 cases, and 49/49 startup scenarios;
   - the corpus measured again at `1012db9`: 12 of the 13 apps whose own `tsc` passes get
     past `NU0000`, none stops at `NU0008`, 7 get past `main.ts` into their modules, and
     still 0 of 42 build ([the numbers](#corpus-real-nestjs-apps-from-github)).
2. **A JavaScript-interop spike**: can a JavaScript engine inside the binary run real npm
   packages' code, and at what cost? Done, measured, and written up in
   [docs/design/js-interop-spike.md](docs/design/js-interop-spike.md) (prototype in
   [`spikes/js-interop`](spikes/js-interop/README.md), outside the workspace and CI). On
   an Apple M5 against Node 26.13.0: QuickJS, Boa and V8 embedded in a Rust host each
   matched Node on 34 of 35 differential cases with zod, uuid, bcryptjs, jsonwebtoken and
   helmet (jose needs WebCrypto, which none has), but only with shims for nine Node
   built-ins. QuickJS adds 1.9 MB and runs package code 4 to 19 times slower than Node
   (0.11 to 0.49 of Node's requests per core on package-heavy routes); V8 serves 1.1 to
   1.4 times Node's requests per core (per call up to 2.7 times slower than plain Node, a
   valid zod parse) but adds 44 MB; Boa adds 10.8 MB and is 10 to 110
   times slower. None brings Node's API: of the 410 npm packages the corpus apps call,
   120 need Node's I/O and 5 are native addons, and only 1 of 41 apps calls nothing but
   pure or shimmable packages. Shipping Node itself as a single executable (Node SEA) is
   one 148 MB file that runs everything, ready in 118 ms, idling at 96 MiB. The spike's
   recommendation: **do not make JS interop the next milestone**; if it is wanted anyway,
   the smallest milestone that pays is QuickJS for pure packages only, every other import
   a located `NU0010`.
3. **Not that round**: package-by-package support (Swagger first). `@nestjs/swagger`
   blocks the most apps (32 of 41), but one more package alone moves no app to a build.

The owner weighed the two inputs (interop would be an upper bound the spike says an
embedded engine does not reach) and decided on 2026-12-15: the core blockers the 7
module-reaching apps share first, then the official packages one by one, `@nestjs/swagger`
first. That is M10.

13. **M10: the core blockers of the 7 real apps that reach their modules, and
    `@nestjs/swagger`'s decorators.** Done and released in 0.4.0. Route parameters
    (custom decorators, `ParseUUIDPipe`, parse-pipe options), `Logger` fields of providers,
    everyday syntax, module scope and class shape (constants,
    enums, functions, constructor bodies, getters, statics, inheritance), `try`/`catch` and
    errors that are no `HttpException`, `@Req()`/`@Res()`, and the `@nestjs/swagger`
    decorators as metadata only ([the list](#supported-nest-features)). Seven new difftest
    apps: 30 apps, 1104/1104 in both modes, and `difftest/logs.mjs` compares the
    application's `Logger` lines (5/5). On the real-app corpus the 7 apps went from 1,992
    to 1,095 diagnostics; still 0 of 42 build, and 344 `NU0004` that the removed ones hid
    surfaced ([the numbers](#corpus-real-nestjs-apps-from-github)).

The owner chose the next run on 2026-12-15 from the M10 measurement: authentication
first.

14. **M11: authentication, caught errors and the swagger over-rejections.** Done and
    released in 0.5.0. `@nestjs/jwt` with HMAC
    secrets (jsonwebtoken 9 ported and compared with Node; 9.0.2 checked too),
    `@nestjs/passport` with passport-jwt and passport-local strategies and the guards that
    extend `AuthGuard`, factories that call methods of the class instances they inject,
    caught errors read and printed exactly or refused at run time (a documented
    [known difference](docs/diagnostics.md#known-differences): no V8 stack frames),
    `payload.sub` read exactly or refused, and the `@nestjs/swagger` argument forms that
    only read literal values ([the list](#supported-nest-features)). Three new difftest
    apps: 33 apps, 1379/1379 in both modes; tokens are compared by verifying them
    ([docs/difftest.md](docs/difftest.md#json-web-tokens)). On the real-app corpus the 7
    apps went from 1,095 to 1,042 diagnostics, the other 34 from 302 `NU0010` to 39; still
    0 of 42 build ([the numbers](#corpus-real-nestjs-apps-from-github)).

The owner decided on 2026-12-15 the next five runs, in order, each released on its own
once verified: the JavaScript standard library, Prisma and TypeORM, the core bootstrap
calls in `main.ts`, e-invoice-eu end to end, and `@nestjs/schedule` and `@nestjs/throttler`.

15. **M12: the JavaScript standard library.** Done and released in 0.6.0. One
    registry of standard library calls matched by the callee's declaration, one IR node
    and one LIR op for all of them ([docs/architecture.md](docs/architecture.md#standard-library-calls-m12)):
    string, number and `Math` methods, `Date` (exact in UTC, local time only in a UTC
    zone), `Map`/`Set` with live iteration, array methods with callbacks and a port of
    V8's TimSort, `Object.*`, `JSON` options, and Node's crypto hashes, `Buffer`,
    `node:path`, `URL` and `URLSearchParams` ([the list](#supported-nest-features)). Five
    new difftest apps: 38 apps, 3900/3900 in both modes. On the real-app corpus the 7 apps
    went from 1,042 to 905 diagnostics; still 0 of 42 build
    ([the numbers](#corpus-real-nestjs-apps-from-github)). Regular expressions keep a
    precise refusal.
16. **M13: Postgres and TypeORM.** Done and released in 0.7.0. A Postgres client
    in the runtime that behaves like node-pg 8 (protocol choice, SCRAM, pg-pool, pg-types'
    parsers) on the one tokio runtime, and TypeORM's SQL generation ported for both
    majors the corpus installs, 0.3.31 and 1.1.3
    ([docs/architecture.md](docs/architecture.md#nestjstypeorm-and-postgres-m13)):
    `TypeOrmModule` with the postgres driver and `DataSource.query()`, entities,
    repositories and their find methods, `save`/`insert`/`update`/`delete`, migrations at
    startup and query builders ([the list](#supported-packages)). The difftest compares
    every statement sent to Postgres and the tables' contents, not only the responses
    ([docs/difftest.md](docs/difftest.md#a-database)). Six new difftest apps: 44 apps,
    4078/4078 in both modes. On the real-app corpus the 7 apps went from 905 to 836
    diagnostics; still 0 of 42 build ([the numbers](#corpus-real-nestjs-apps-from-github)).
    Prisma was not built then: it waited for the owner's decision, which M14 carried out.

The owner decided on 2026-12-16 how to run Prisma: through its own query compiler, the
Rust crate of prisma-engines that the generated client ships as WebAssembly, linked into
the engine at the client's engine hash, accepting the higher Rust version and the larger
engine, and without a cargo feature to leave it out of the engine. A spike had shown the
crate gives byte-identical plans to the WebAssembly build Prisma 7.10.1 ships (12 of 12).
Prisma 6.x and 5.x, which run another engine, stay refused by version.

17. **M14: Prisma 7.** Done and released in 0.8.0. Prisma's `query-compiler` crate
    at engine `d1b3f37`, and ports of the 7.10.1 client's query serialization and
    parameterization, plan interpreter, adapter-pg and data mapper
    ([docs/architecture.md](docs/architecture.md#prisma-7-m14)): a `PrismaClient` subclass
    with `@prisma/adapter-pg`, model reads with relations and aggregates, writes with
    nested writes and the client's value generators, `PrismaClientKnownRequestError`, raw
    SQL and interactive transactions, whose callback is the first function value passed to
    package code (IR 23 / LIR 17) ([the list](#supported-packages)). The Rust version
    nest-ultrafast builds with rose from 1.88 to 1.89, the lowest that builds the crate
    (1.88 fails in `uuid` 1.29.3), and the engine from 4,771,552 to 12,093,904 bytes (at
    `9bd2716`); the runtime's `prisma` cargo feature only keeps `--native` builds of apps
    without Prisma fast (18 s instead of 65 s for a cold `hello-world`), the engine always
    has it. Four new difftest apps: 48 apps, 4259/4259 in both modes. On the real-app
    corpus the 7 apps went from 836 to 762 diagnostics (canvhq 149 to 82); still 0 of 42
    build
    ([the numbers](#corpus-real-nestjs-apps-from-github)).

18. **M15: the core bootstrap calls in `main.ts`.** Done and released
    in 0.9.0. The corpus cache moved outside the repository first, with a
    guard and the version check reading packages from their real path. Then the bootstrap
    became application code: the entry file's statements are one async function, the
    application is a value that helpers take and return, and `NestFactory.create()` and
    the methods of `app` run where the code calls them, with what shapes the routes still
    fixed when the binary is built and checked at `listen()`
    ([docs/architecture.md](docs/architecture.md#the-bootstrap-as-application-code-m15));
    Express settings, body parsers, `rawBody` and static files; the application's own
    LoggerService, where Nest's order of its lines is fixed; `app.use()` middleware,
    helmet (run at build time, replayed per request) and cookie-parser (ported)
    ([the list](#supported-nest-features)). IR 24 / LIR 18. Six new difftest apps: 54
    apps, 4383/4383 in both modes, 68/68 startup scenarios and 10/10 logger runs. On the
    real-app corpus 21 of 41 apps now reach their modules (7 before) and the bootstrap's
    diagnostics went from 322 to 296; still 0 of 42 build
    ([the numbers](#corpus-real-nestjs-apps-from-github)).

19. **M16: e-invoice-eu's Nest layer.** Done and released in 0.10.0. The scope
    report ran e-invoice-eu under real Node first: its routes are thin Nest code over its
    workspace library `@e-invoice-eu/core` and about 110k lines of npm JavaScript (xlsx,
    pdf-lib, xmlbuilder2, ajv with code generated at run time, js-yaml, jsonpath-plus), so
    M16 builds the Nest layer and leaves the library a located refusal (the owner's
    default, 2026-12-17). Floors at Nest 12.5.0 and `@nestjs/swagger` 12.1.2 with the
    forms that differ before their fixing release refused, and a daily `floor` drift job;
    Nest's ExceptionsZone for a start that fails; `SwaggerModule.setup()` computed at
    build time and served byte for byte
    ([docs/architecture.md](docs/architecture.md#swagger-setup-m16)); multer and
    `ParseFilePipe`; e-invoice-eu's config, logger and request forms; library code named
    in its diagnostics ([the list](#supported-nest-features)). IR 29 / LIR 23. Eleven new
    difftest apps: 65 apps, 4677/4677 in both modes, 93/93 startup scenarios and 11/11
    logger runs; the official samples `11-swagger` and `19-auth-jwt` now pass `check` (10
    of 39). On the real-app corpus the 40 apps went from 11,300 to 11,205 diagnostics and
    e-invoice-eu from 32 to 12, all in its library; still 0 of 42 build
    ([the numbers](#corpus-real-nestjs-apps-from-github)). A `setup()` costs about 1.8 MB in
    an engine binary and 2.1 MB in a native one (swagger-ui-dist packed with zstd).

**The library question.** A read-only spike compiled `@e-invoice-eu/core` as application
code (at `53df612`): it compiles with two small frontend changes, but no route runs on it,
not even startup, which builds an ajv validator (2,434 lines of ajv and 9 validators ajv
generates with `new Function`). Mapping the library to its sources takes e-invoice-eu from
32 to 52 diagnostics, 25 of the 28 new ones one core-language gap (methods of classes
created with `new`); compiling every function of the library gives 268 diagnostics there
(197 core language, 48 npm calls as a lower bound). Compiling the npm JavaScript itself
instead does not work: 194 of the 1,554 functions Node ran compile clean (12%). And the
packages pay little elsewhere: xlsx, pdf-lib and jsonpath-plus are imported by no other
corpus app, ajv by 3, js-yaml by 6. So no package ports for e-invoice-eu now: the
library's language features (methods of `new`-created classes 674 diagnostics in 9 apps,
computed keys 386 in 17, RegExp 140 in 15, class values 90 in 19) go into the core
backlog by their corpus numbers, and the library is measured again once they land (the
spike estimates the smallest step that runs startup and 7 routes at 2 to 3 milestones).

20. **M16b: `FileTypeValidator` reading the file's bytes.** Done on `main`, not
    released yet. A port of file-type 22.3.0's `fileTypeFromBuffer()` to the runtime
    (`packages/file_type/`, about 2,700 lines of Rust: the detector in file-type's order
    with its quirks, its TIFF, PNG, EBML and ASF readers, and the ZIP reader of
    @tokenizer/inflate 0.6.1 over the `miniz_oxide` inflater), compared with Node on 92,543
    inputs and 150,000 deflate streams with no difference under Node 26 and 22
    ([docs/architecture.md](docs/architecture.md#file-type-m16b)); the validator's
    `fallbackToMimetype`, `overrideMimeType` and Nest's messages, a narrow flagless regular
    expression `fileType`, and file-type accepted at exactly 22.3.0, the version every
    supported `@nestjs/common` pins ([the list](#supported-nest-features)). IR 30 / LIR 24.
    The official sample `29-file-upload` now passes `check` unchanged and its copy matches
    (20/20): **11 of 39**. 65 apps, 4708/4708 in both modes; the engine grew by 66,736
    bytes. No measured real app uses `FileTypeValidator`, so the real-app corpus was not
    measured again.

**Next, in the owner's order: real applications that build unchanged (0 of 42 so far) and
the 39 official samples (11 pass `check`).**

- Before M17, done: `FileTypeValidator` reading the file's bytes (M16b above, on `main`,
  not released yet), the last blocker of `29-file-upload`, and the benchmark again on
  apps with a database (Prisma and TypeORM on Postgres): measured at `374c06a`, see
  [Benchmark](#benchmark).
- M17: `@nestjs/schedule` (24 apps blocked) and `@nestjs/throttler` (18).

Also open:

- The HTTP layer: request-target bytes Node's parser accepts and hyper refuses (a raw
  `<`, `>`, a backtick in the path, a `"` in the query) answer an empty `400` instead of
  being routed ([known differences](docs/diagnostics.md#known-differences)); accepting
  them means handling the request line in front of hyper.
- What M16 left: `validate` of `ConfigModule.forRoot()` as application code (it needs
  `@nestjs/config`'s validated-environment layers), a pure Swagger option function such
  as siftgate's `operationIdFactory` (accepted only if two build-time runs agree), the
  `@nestjs/swagger/plugin` spelling of the plugin, `DocumentBuilder` arguments joined with
  `+`, tsconfig `paths` and a document a helper returns; multer's `fileFilter` (7 in the
  corpus) and storage engines (6).
- The bootstrap forms M15 refuses by design or left: a logger object as the `logger`
  option and the application's logger with `bufferLogs` in several modules (Nest's
  `InstanceLoader` lines come in the order its injector settles each module, which would
  need a port of that schedule), loggers that extend `ConsoleLogger`; exception filters
  (`useGlobalFilters`, `@UseFilters`, `APP_FILTER`) and `enableVersioning()`;
  `process.on()`; express-rate-limit and compression (zlib's bytes; comparing them
  decompressed would change the difftest's normalization, the owner's call); helmet 9.
- Prisma 6: openclockwork (6.19.3) and now orderrestro (612 version refusals in its
  modules). It would mean embedding Prisma 6's whole Rust engine, a second and larger one
  ([why not now](docs/architecture.md#prisma-7-m14)); until then such an app has to move to
  Prisma 7.10.1.
- TypeORM leftovers: 46 sites at M14, 45 in scrape-dojo (options of the sql.js and MySQL
  drivers its configuration can choose, column `transformer`s,
  `DataSource.getRepository()`), and, refused only when called, relations loaded with an
  entity (`relations`, `leftJoinAndSelect`) and cascades.
- Regular expressions (V8's `RegExp` semantics) and Node I/O (`node:fs`, `fetch`), which
  the newly reaching apps hit in their modules too.
- Cheap auth leftovers: passport-anonymous (registered by nestjs-boilerplate),
  `AuthGuard([...])` with several strategies (2 apps), and a caught error passed to an
  application helper or stored (`errorMessage(err)`, `{ error: e }`).
- What M5 left out: `forRootAsync()`/`registerAsync()` of its three packages,
  `renderPath`, `setHeaders`, `transformIndexHtml`, regular expressions in `exclude`,
  cache stores, wildcard or async listeners.

Later:

- Other HTTP adapters (Fastify), WebSockets and microservices, view engines, server-sent
  events and standalone application contexts.
- Growing the [corpus](corpus/README.md) of nestjs/nest sample apps that build and match,
  and starting the [compat ledger](compat/README.md) of nestjs/nest's own tests.
- Windows, once the runtime handles its shutdown signals.

## For Nest developers

**What the build reads.** The same project `nest build` reads: `nest-cli.json` (or the
Nest monorepo workspace's entry for the app's directory), its `tsConfigPath`, else
`tsconfig.build.json`, else `tsconfig.json` (for a solution-style tsconfig, the
referenced project that holds the entry), and the entry `nest start` would run, from
`sourceRoot`/`entryFile` (defaults `src` and `main`;
[NU0008](docs/diagnostics.md#nu0008-project-setup)). It runs a full type check first; a
program `tsc` rejects is `NU0000`. The type check uses nest-ultrafast's own TypeScript
6.0.3, not the app's, but since 0.3.0 an app that installs TypeScript 5 has its tsconfig
read with TypeScript 5's defaults and rules (`strict`, `types`, `esModuleInterop`, module
resolution, the inferred `rootDir`, no TypeScript 6 deprecations;
[NU0000](docs/diagnostics.md#nu0000-typescript-error)).
Decorators and `NestFactory` are recognized by where their symbol is declared, not by
name, so `import { Get as Read }` works and a local function called `Get` is not mistaken
for Nest's.

**What stays the same.** Your source files, `package.json` and `tsconfig`. The port comes
from the same expression (`app.listen(3000)`, `process.env.PORT ?? 3000` or, since 0.3.0,
`app.get(ConfigService).get('PORT')`), and with
`@nestjs/config` the binary reads the same `.env` files from its working directory when
it starts. Responses
carry the headers Express sends (`X-Powered-By: Express`, weak `ETag`, `304`s), and errors
are Nest's JSON bodies.

**What changes.** The output is `dist/app` instead of `dist/main.js`, and it needs neither
Node.js nor `node_modules` to run. Code outside the supported subset is a build error,
not a runtime surprise. Nest's startup log is not reproduced (the binary writes
`nest-ultrafast: listening on port N` to stderr instead); the Nest logger lines the
supported features write, such as an exception's error and `@nestjs/observe`'s notice,
and since 0.3.0 the app's own `Logger` lines (since M10 also those of its providers), go
to stderr as `nest-ultrafast: LEVEL [Context] message`; the app's `console.*` output is reproduced as on Node.

**When the build fails.** Each diagnostic names the construct and its location. The
[diagnostics reference](docs/diagnostics.md) lists, per code, what is supported instead.
If you think something should translate, open an issue with the diagnostic and a minimal
app.

**TypeScript versions** (since 0.3.0). The installed TypeScript decides how the tsconfig is
read: 5.x with TypeScript 5's rules, 6.x, 7.x or none with TypeScript 6's. What no
compiler option turns off, a change in TypeScript's checker between 5 and 6, stays an
error, and its help names the installed TypeScript (one app of the real-app corpus,
dyrectorio, has one such error). An app on TypeScript 4 gets TypeScript 6's rules: no app
of the corpus installs TypeScript 4, there is no TypeScript 4 compiler to prove a table
against, and TypeScript 4's default target ES3 cannot be set in TypeScript 6
([details](docs/diagnostics.md#nu0000-typescript-error)).

## Documentation

- Site: [junjuny0227.github.io/nest-ultrafast](https://junjuny0227.github.io/nest-ultrafast/) (English, 한국어)
- [`docs/architecture.md`](docs/architecture.md): the three layers, the request pipeline,
  the DI container, promises and the realm lock, the package layer, and why it is built
  this way
- [`docs/diagnostics.md`](docs/diagnostics.md): every `NUxxxx` code with examples, the
  requests the build cannot see, and the known differences
- [`docs/difftest.md`](docs/difftest.md): how the differential test compares, what each
  app covers, the two build modes, CI, and how to add cases and apps
- [`docs/benchmarks.md`](docs/benchmarks.md): the benchmark's results in short;
  [`bench/README.md`](bench/README.md): its method, every table and its limits
- [`docs/releasing.md`](docs/releasing.md): the one-time npm setup and how a version is
  tagged, built, tested and published
- [`examples/docker/README.md`](examples/docker/README.md): a Nest app as one binary in a
  distroless image
- [`corpus/README.md`](corpus/README.md): the nestjs/nest sample corpus, its statuses and
  what blocks each app
- [`corpus/real/README.md`](corpus/real/README.md): the real-app corpus, 42 GitHub apps
  pinned by commit, how they are measured, and their blockers ranked by apps blocked
- [`compat/README.md`](compat/README.md): the plan for porting nestjs/nest's own tests
- [`docs/design/js-interop-spike.md`](docs/design/js-interop-spike.md): the measured
  JS-interop spike (QuickJS, Boa and V8 against Node and Node SEA) and its recommendation

## FAQ

**Can I run my existing `dist/main.js` with it?**
No. nest-ultrafast is not a JavaScript engine. It reads the TypeScript sources and the
type checker's view of them, and lowers what it understands to a program of its own,
which it attaches to a prebuilt engine (the default) or prints as Rust (`--native`).
Whether the binary should also embed a JavaScript engine for npm packages' code is what
the [JS-interop spike](docs/design/js-interop-spike.md) measured: it can run pure
packages, at a cost in size or speed, but none of Node's I/O, and its recommendation is
not to make that the next milestone ([Roadmap](#roadmap)).

**What happens to code it does not understand?**
The build fails with a located `NUxxxx` diagnostic. It never emits a binary that silently
differs; the few request shapes the runtime cannot parse yet get a logged 500 and are
[documented](docs/diagnostics.md#requests-the-build-cannot-see).

**Which versions?**
Tested against NestJS 12.6.3 (and 12.6.2, and since M16 12.5.0) with `@nestjs/platform-express` on Express
5.3.0, TypeScript 6.0.3, class-validator 0.15.1 and class-transformer 0.5.1. Since 0.2.1
the build checks Nest core, Express, rxjs, class-validator,
class-transformer and each supported package, and accepts the tested version up to the
next major (0.x: the next minor): NestJS `>=12.5.0 <13.0.0` (since M16; `>=12.6.2` in 0.9.0), the rest as in
[Supported packages](#supported-packages); a daily workflow difftests the newest
versions inside the ranges. TypeScript is the frontend's own (6.0.3); since 0.3.0, a
tsconfig of an app on TypeScript 5 is read with TypeScript 5's rules
([TypeScript versions](#for-nest-developers)). The default app of `nest new` was checked with `@nestjs/cli`
12.0.15. CI runs on Node.js 22.24.0; the real-app corpus run used Node.js 26.13.0, the
benchmark Node.js 26.13.0 (24.21 for the 2026-12-13 run), and the difftest numbers above were taken on Node.js 26.15.0.

**Do I need Rust?**
No. `npm i -D nest-ultrafast` brings a prebuilt CLI and engine for the machine, and the
default build attaches the app to that engine. Only `--native` builds need cargo, for
every app, and a checkout.

**Does it run on Windows?**
Not in M8: the runtime does not handle shutdown signals there yet, so
`enableShutdownHooks()` would never run the hooks. Use WSL2, where the Linux packages
work, or Docker ([Docker](#docker)).

**Is it faster?**
On [the benchmark](#benchmark) (three apps on PostgreSQL through Prisma and TypeORM, one
machine): the default build is ready about 13 times sooner and uses about 4.7 times less
memory idle and 8 to 9 times less under load than Nest on Node; its throughput, bounded by
the database, ranges from 0.85 to 1.54 times Node's. Without a database (the 2026-12-13
run) it was 0.84 to 1.55 times, and not faster than Node on the app with the most guards
and interceptors per request. The method and its limits are in
[bench/README.md](bench/README.md).

**Is this affiliated with NestJS?**
No. It is an independent project. See [Trademarks](#trademarks).

**What is the license?**
Apache License 2.0. See [License](#license).

## Contributing

The most useful contributions close a gap the corpus or a diagnostic shows. Every
behaviour change comes with difftest cases that compare it with real Nest
([adding cases](docs/difftest.md#adding-cases), [adding an app](docs/difftest.md#adding-an-app));
a new package follows [adding a package](docs/architecture.md#adding-a-package). Before a
pull request, run the checks in [From source](#from-source): tests, rustfmt,
clippy, the difftest, and the wiring, shutdown, Observe log, startup and `Logger` line checks, in engine mode and with
`--native`, and `node --test npm/test/launcher.test.mjs` when the launcher changes. A
corpus run rewrites `corpus/results.json`; commit it only together with the change that
moved it (the same holds for `corpus/real/results.json`, which `node
corpus/real/run.mjs` rewrites). Releases are tagged by the maintainer ([docs/releasing.md](docs/releasing.md)).

## License

Licensed under the [Apache License, Version 2.0](LICENSE).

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
